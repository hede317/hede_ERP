//! IoT OTA 安全深化：UNKNOWN 人工核验、重试互锁与工业 OTA 回执受控重排。
//! 对齐原版 IotOtaUnknownVerificationService / IotOtaEventRetryService 的核心约束。

use serde_json::{json, Value};
use sqlx::PgConnection;
use uuid::Uuid;

use hede_ERP_common::{ApiEnvelope, AppError};

use crate::error::{ApiError, ApiResult};
use crate::erp::util;
use crate::rbac::AuthContext;
use crate::routes::AppState;

fn okv(value: Value) -> ApiResult<Value> {
    Ok(axum::Json(ApiEnvelope::ok(value)))
}

fn bad(msg: impl Into<String>) -> ApiError {
    ApiError::from(AppError::BadRequest(msg.into()))
}

fn sha256_hex(input: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    let out = hasher.finalize();
    let mut hex = String::with_capacity(out.len() * 2);
    for b in out.iter() { hex.push_str(&format!("{:02x}", b)); }
    hex
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn s(v: Option<&Value>, key: &str) -> String {
    v.and_then(|x| x.get(key)).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn i(v: Option<&Value>, key: &str) -> Option<i64> {
    v.and_then(|x| x.get(key)).and_then(|x| x.as_i64())
}

async fn binding(conn: &mut PgConnection, auth: &AuthContext, task_id: i64) -> Result<Option<Value>, sqlx::Error> {
    util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT t.task_id AS \"taskId\", t.device_id AS \"deviceId\", t.command_id AS \"commandId\", \
         t.current_version AS \"currentVersion\", t.target_version AS \"targetVersion\", t.status, t.device_code AS \"deviceCode\", \
         e.device_id AS \"execDeviceId\", e.command_id AS \"execCommandId\", e.phase AS \"execPhase\", e.attempt, e.sha256, \
         o.device_id AS \"opDeviceId\", o.command_id AS \"opCommandId\", o.phase AS \"opPhase\" \
         FROM iot_ota_task t \
         LEFT JOIN iot_ota_execution e ON e.tenant_id = t.tenant_id AND e.task_id = t.task_id AND e.firmware_id = t.firmware_id AND e.device_code = t.device_code \
         LEFT JOIN iot_control_operation o ON o.tenant_id = t.tenant_id AND o.operation_kind = 'OTA' AND o.operation_id = t.task_id \
         WHERE t.tenant_id = $1 AND t.task_id = CAST($2 AS bigint) LIMIT 1) x",
        &[Some(auth.tenant_id.clone()), Some(task_id.to_string())],
    )
    .await
}

fn binding_eligible(b: &Value) -> bool {
    let status = s(Some(b), "status");
    let op_phase = s(Some(b), "opPhase");
    let exec_phase = s(Some(b), "execPhase");
    let cur = s(Some(b), "currentVersion");
    let target = s(Some(b), "targetVersion");
    let sha = s(Some(b), "sha256");
    let dev = i(Some(b), "deviceId").unwrap_or(0);
    let cmd = i(Some(b), "commandId").unwrap_or(0);
    status == "UNKNOWN"
        && op_phase == "UNKNOWN"
        && dev > 0
        && cmd > 0
        && !cur.is_empty()
        && !target.is_empty()
        && cur != target
        && is_hex64(&sha)
        && !exec_phase.is_empty()
        && exec_phase != "COMPLETED"
        && exec_phase != "ROLLED_BACK"
        && i(Some(b), "execDeviceId") == Some(dev)
        && i(Some(b), "execCommandId") == Some(cmd)
        && i(Some(b), "opDeviceId") == Some(dev)
        && i(Some(b), "opCommandId") == Some(cmd)
}

async fn latest_manual_evidence(conn: &mut PgConnection, auth: &AuthContext, task_id: i64) -> Result<Option<Value>, sqlx::Error> {
    util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT evidence_id AS \"evidenceId\", device_id AS \"deviceId\", command_id AS \"commandId\", \
         outcome, phase, payload_sha256 AS \"payloadSha256\", payload_snapshot AS \"payloadSnapshot\", received_at_ms AS \"receivedAtMs\" \
         FROM iot_ota_execution_evidence WHERE tenant_id = $1 AND task_id = CAST($2 AS bigint) AND outcome = 'MANUAL_NOT_EXECUTED' \
         ORDER BY received_at_ms DESC, evidence_id DESC LIMIT 1) x",
        &[Some(auth.tenant_id.clone()), Some(task_id.to_string())],
    )
    .await
}

fn decode_manual(b: &Value, stored: &Value, now: i64) -> Option<Value> {
    if !binding_eligible(b) {
        return None;
    }
    let payload = s(Some(stored), "payloadSnapshot");
    if payload.is_empty() {
        return None;
    }
    let stored_sha = s(Some(stored), "payloadSha256").trim().to_lowercase();
    if !is_hex64(&stored_sha) || sha256_hex(&payload) != stored_sha {
        return None;
    }
    let received = i(Some(stored), "receivedAtMs")?;
    if received <= 0 || received > now {
        return None;
    }
    if s(Some(stored), "outcome") != "MANUAL_NOT_EXECUTED" || s(Some(stored), "phase") != "UNKNOWN" {
        return None;
    }
    let task_id = i(Some(b), "taskId")?;
    let device_id = i(Some(b), "deviceId")?;
    let command_id = i(Some(b), "commandId")?;
    if i(Some(stored), "deviceId") != Some(device_id) || i(Some(stored), "commandId") != Some(command_id) {
        return None;
    }
    let v: Value = serde_json::from_str(&payload).ok()?;
    let obj = v.as_object()?;
    let txt = |k: &str| obj.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let num = |k: &str| obj.get(k).and_then(|x| x.as_i64().or_else(|| x.as_str().and_then(|s| s.parse::<i64>().ok())));
    let boolv = |k: &str| obj.get(k).and_then(|x| x.as_bool());
    let observed_sha = txt("observedSha256");
    let evidence_note = txt("evidenceNote");
    let evidence_ref = txt("evidenceReference");
    let operator_id = num("operatorId")?;
    let operator_name = txt("operatorName");
    if txt("schema") != "nexus.ota.manual-not-executed/v1"
        || txt("source") != "OPERATOR_ATTESTATION"
        || txt("outcome") != "MANUAL_NOT_EXECUTED"
        || txt("taskId") != task_id.to_string()
        || txt("deviceId") != device_id.to_string()
        || txt("commandId") != command_id.to_string()
        || operator_id <= 0
        || operator_name.trim().is_empty()
        || num("confirmedAtMs") != Some(received)
        || boolv("confirmed") != Some(true)
        || boolv("notExecuted") != Some(true)
        || boolv("serverVerified") != Some(false)
        || txt("observedVersion") != s(Some(b), "currentVersion")
        || txt("originalCurrentVersion") != s(Some(b), "currentVersion")
        || txt("originalTargetVersion") != s(Some(b), "targetVersion")
        || txt("targetSha256") != s(Some(b), "sha256")
        || txt("originalExecutionPhase") != s(Some(b), "execPhase")
        || !is_hex64(&observed_sha)
        || observed_sha.eq_ignore_ascii_case(&s(Some(b), "sha256"))
        || !matches!(txt("activeSlot").as_str(), "A" | "B")
        || evidence_note.trim().chars().count() < 10
        || evidence_note.chars().count() > 2000
    {
        return None;
    }
    let mut out = json!({
        "evidenceId": s(Some(stored), "evidenceId"),
        "tenantId": txt("tenantId"),
        "deviceId": device_id,
        "taskId": task_id,
        "commandId": command_id,
        "outcome": "MANUAL_NOT_EXECUTED",
        "operatorId": operator_id,
        "operatorName": operator_name,
        "confirmedAtMs": received,
        "confirmed": true,
        "notExecuted": true,
        "serverVerified": false,
        "observedVersion": txt("observedVersion"),
        "observedSha256": observed_sha,
        "activeSlot": txt("activeSlot"),
        "evidenceNote": evidence_note,
        "evidenceReference": evidence_ref,
        "interlockReleased": true
    });
    // 把核验主体租户绑定为权威租户：decode 由调用方补入 tenantId 比对。
    if let Some(o) = out.as_object_mut() {
        o.insert("_snapshotTenant".to_string(), Value::String(txt("tenantId")));
    }
    Some(out)
}

fn decode_manual_for(b: &Value, stored: &Value, auth: &AuthContext, now: i64) -> Option<Value> {
    let mut out = decode_manual(b, stored, now)?;
    let snapshot_tenant = out.get("_snapshotTenant").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if snapshot_tenant != auth.tenant_id {
        return None;
    }
    if let Some(o) = out.as_object_mut() {
        o.remove("_snapshotTenant");
        o.insert("tenantId".to_string(), Value::String(auth.tenant_id.clone()));
    }
    Some(out)
}

pub async fn unknown_released(conn: &mut PgConnection, auth: &AuthContext, task_id: i64, device_id: i64, command_id: i64) -> Result<bool, ApiError> {
    let Some(b) = binding(conn, auth, task_id).await? else { return Ok(false) };
    if !binding_eligible(&b) || i(Some(&b), "deviceId") != Some(device_id) || i(Some(&b), "commandId") != Some(command_id) {
        return Ok(false);
    }
    let Some(row) = latest_manual_evidence(conn, auth, task_id).await? else { return Ok(false) };
    Ok(decode_manual_for(&b, &row, auth, now_ms()).is_some())
}

pub async fn unknown_verification_get(conn: &mut PgConnection, auth: &AuthContext, task_id: i64) -> ApiResult<Value> {
    let Some(b) = binding(conn, auth, task_id).await? else {
        return Err(bad("升级任务不存在或不属于当前租户"));
    };
    let row = latest_manual_evidence(conn, auth, task_id).await?;
    let verification = row.as_ref().and_then(|r| decode_manual_for(&b, r, auth, now_ms()));
    if let Some(v) = verification.clone() {
        let mut out = v;
        if let Some(o) = out.as_object_mut() {
            o.insert("taskId".to_string(), Value::from(task_id));
            o.insert("verified".to_string(), Value::Bool(true));
            let snap = v_clone_without_self(&Value::Object(o.clone()));
            o.insert("verification".to_string(), snap);
        }
        return okv(out);
    }
    okv(json!({
        "taskId": task_id,
        "deviceId": i(Some(&b), "deviceId"),
        "commandId": i(Some(&b), "commandId"),
        "status": s(Some(&b), "status"),
        "verified": false,
        "interlockReleased": false,
        "verification": Value::Null
    }))
}

fn v_clone_without_self(out: &Value) -> Value {
    let mut m = out.as_object().cloned().unwrap_or_default();
    m.remove("verification");
    Value::Object(m)
}

pub async fn unknown_verification_confirm(state: &AppState, auth: &AuthContext, task_id: i64, body: &Value) -> ApiResult<Value> {
    let device_id = body_i64(body, "deviceId").ok_or_else(|| bad("须明确提交 deviceId、commandId、confirmed、notExecuted 及现场核验证据"))?;
    let command_id = body_i64(body, "commandId").ok_or_else(|| bad("须明确提交 deviceId、commandId、confirmed、notExecuted 及现场核验证据"))?;
    let confirmed = body.get("confirmed").and_then(|v| v.as_bool()) == Some(true);
    let not_executed = body.get("notExecuted").and_then(|v| v.as_bool()) == Some(true);
    let observed_version = body_str(body, "observedVersion").unwrap_or_default();
    let observed_sha_raw = body_str(body, "observedSha256").unwrap_or_default();
    let observed_sha = observed_sha_raw.to_ascii_lowercase();
    let active_slot = body_str(body, "activeSlot").unwrap_or_default();
    let evidence_note = body_str(body, "evidenceNote").unwrap_or_default();
    let evidence_note_trim = evidence_note.trim().to_string();
    let evidence_reference = body_str(body, "evidenceReference").unwrap_or_default().trim().to_string();
    if !confirmed
        || !not_executed
        || observed_version.is_empty()
        || observed_version.chars().count() > 64
        || !is_hex64(&observed_sha_raw)
        || !matches!(active_slot.as_str(), "A" | "B")
        || evidence_note_trim.chars().count() < 10
        || evidence_note.chars().count() > 2000
        || evidence_reference.chars().count() > 1000
    {
        return Err(bad("须明确人工确认未执行，并填写实际版本、64位 SHA256、A/B活动槽及至少10字核验说明"));
    }

    let mut tx = state.pool.begin().await.map_err(ApiError::from)?;
    let _ = sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(format!("ota-unknown:{}:{}", auth.tenant_id, task_id))
        .execute(&mut *tx)
        .await;
    let Some(b) = binding(&mut *tx, auth, task_id).await? else {
        return Err(ApiError::from(AppError::NotFound("升级任务不存在或不属于当前租户".into())));
    };
    if !binding_eligible(&b)
        || i(Some(&b), "deviceId") != Some(device_id)
        || i(Some(&b), "commandId") != Some(command_id)
    {
        return Err(bad("仅允许核验绑定完整的原 UNKNOWN 任务"));
    }
    if observed_version != s(Some(&b), "currentVersion")
        || observed_version == s(Some(&b), "targetVersion")
        || observed_sha.eq_ignore_ascii_case(&s(Some(&b), "sha256"))
    {
        return Err(bad("必须核验原版本仍在运行且活动槽摘要不同于目标包，不能据此确认未执行"));
    }
    if let Some(existing) = latest_manual_evidence(&mut *tx, auth, task_id).await? {
        let Some(prior) = decode_manual_for(&b, &existing, auth, now_ms()) else {
            return Err(bad("该原任务已有异常的人工核验记录，请先核对证据"));
        };
        let same = i(Some(&prior), "operatorId") == Some(auth.user_id)
            && s(Some(&prior), "observedVersion") == observed_version
            && s(Some(&prior), "observedSha256") == observed_sha
            && s(Some(&prior), "activeSlot") == active_slot
            && s(Some(&prior), "evidenceNote") == evidence_note_trim
            && s(Some(&prior), "evidenceReference") == evidence_reference;
        if !same {
            return Err(bad("该原任务已有不同或异常的人工核验记录，请先核对证据"));
        }
        tx.commit().await.map_err(ApiError::from)?;
        return ok_verification(task_id, prior);
    }

    let now = now_ms();
    let evidence_id = Uuid::new_v4().to_string();
    let snapshot = json!({
        "schema": "nexus.ota.manual-not-executed/v1",
        "source": "OPERATOR_ATTESTATION",
        "outcome": "MANUAL_NOT_EXECUTED",
        "tenantId": auth.tenant_id,
        "deviceId": device_id.to_string(),
        "taskId": task_id.to_string(),
        "commandId": command_id.to_string(),
        "operatorId": auth.user_id.to_string(),
        "operatorName": auth.user_name,
        "confirmedAtMs": now,
        "confirmed": true,
        "notExecuted": true,
        "serverVerified": false,
        "observedVersion": observed_version,
        "observedSha256": observed_sha,
        "activeSlot": active_slot,
        "evidenceNote": evidence_note_trim,
        "evidenceReference": evidence_reference,
        "originalCurrentVersion": s(Some(&b), "currentVersion"),
        "originalTargetVersion": s(Some(&b), "targetVersion"),
        "targetSha256": s(Some(&b), "sha256"),
        "originalExecutionPhase": s(Some(&b), "execPhase")
    });
    let payload = snapshot.to_string();
    let digest = sha256_hex(&payload);
    let attempt = i(Some(&b), "attempt");
    util::exec(
        &mut *tx,
        "INSERT INTO iot_ota_execution_evidence (evidence_id, tenant_id, task_id, command_id, device_id, attempt, phase, outcome, payload_sha256, payload_snapshot, received_at_ms) \
         VALUES ($1, $2, CAST($3 AS bigint), CAST($4 AS bigint), CAST($5 AS bigint), CAST($6 AS integer), 'UNKNOWN', 'MANUAL_NOT_EXECUTED', $7, $8, CAST($9 AS bigint))",
        &[
            Some(evidence_id.clone()),
            Some(auth.tenant_id.clone()),
            Some(task_id.to_string()),
            Some(command_id.to_string()),
            Some(device_id.to_string()),
            attempt.map(|v| v.to_string()),
            Some(digest.clone()),
            Some(payload.clone()),
            Some(now.to_string()),
        ],
    )
    .await?;
    let stored = json!({
        "evidenceId": evidence_id,
        "deviceId": device_id,
        "commandId": command_id,
        "outcome": "MANUAL_NOT_EXECUTED",
        "phase": "UNKNOWN",
        "payloadSha256": digest,
        "payloadSnapshot": payload,
        "receivedAtMs": now
    });
    let prior = decode_manual_for(&b, &stored, auth, now)
        .ok_or_else(|| bad("人工核验证据未通过完整绑定校验，未解除互锁"))?;
    tx.commit().await.map_err(ApiError::from)?;
    ok_verification(task_id, prior)
}

fn ok_verification(task_id: i64, vo: Value) -> ApiResult<Value> {
    let mut out = vo;
    if let Some(o) = out.as_object_mut() {
        o.insert("taskId".to_string(), Value::from(task_id));
        o.insert("verified".to_string(), Value::Bool(true));
        let clone = o.clone();
        o.insert("verification".to_string(), Value::Object(clone));
    }
    okv(out)
}

pub async fn retry_guard(conn: &mut PgConnection, auth: &AuthContext, task_id: i64) -> Result<(), ApiError> {
    let Some(b) = binding(conn, auth, task_id).await? else {
        return Err(ApiError::from(AppError::NotFound("OTA任务不存在".into())));
    };
    if s(Some(&b), "status") != "UNKNOWN" {
        return Ok(());
    }
    let device_id = i(Some(&b), "deviceId").unwrap_or(0);
    let command_id = i(Some(&b), "commandId").unwrap_or(0);
    if unknown_released(conn, auth, task_id, device_id, command_id).await? {
        return Ok(());
    }
    Err(bad("该升级任务结果不确定，须先完成人工核验未执行并解除互锁后再重试"))
}

/// 工业 OTA 回执受控重排：校验原收据、事件、升级任务/控制期限完整绑定后，
/// 将原失败任务重新置为 PENDING 并追加不可变证据，不改写升级终态。
pub async fn industrial_ota_event_retry(state: &AppState, auth: &AuthContext, raw_id: &str) -> ApiResult<Value> {
    let task_id = raw_id.trim();
    if task_id.is_empty() || task_id.len() > 64 || !task_id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
        return Err(bad("该任务不是可受控恢复的时限内升级回执，请核验原始证据和关联"));
    }
    let now = now_ms();
    let mut tx = state.pool.begin().await.map_err(ApiError::from)?;
    let _ = sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(format!("ota-event-retry:{}:{}", auth.tenant_id, task_id))
        .execute(&mut *tx)
        .await;
    let task = util::one(
        &mut *tx,
        "SELECT row_to_json(x)::text FROM (SELECT task_id AS \"taskId\", receipt_id AS \"receiptId\", task_type AS \"taskType\", \
         payload, status, created_at_ms AS \"createdAtMs\" FROM iot_industrial_task \
         WHERE tenant_id = $1 AND task_id = $2 LIMIT 1) x",
        &[Some(auth.tenant_id.clone()), Some(task_id.to_string())],
    )
    .await?
    .ok_or_else(|| bad("该任务不是可受控恢复的时限内升级回执，请核验原始证据和关联"))?;
    let status = s(Some(&task), "status");
    let created = i(Some(&task), "createdAtMs").unwrap_or(0);
    if s(Some(&task), "taskType") != "EVENT_EVALUATE"
        || !matches!(status.as_str(), "DEAD" | "RETRY")
        || created <= 0
        || created > now
        || now - created > 86_400_000
    {
        return Err(bad("该任务不是可受控恢复的时限内升级回执，请核验原始证据和关联"));
    }
    let payload_text = s(Some(&task), "payload");
    if payload_text.is_empty() || payload_text.len() > 16384 {
        return Err(bad("该任务不是可受控恢复的时限内升级回执，请核验原始证据和关联"));
    }
    let payload: Value = serde_json::from_str(&payload_text).map_err(|_| bad("该任务不是可受控恢复的时限内升级回执，请核验原始证据和关联"))?;
    let receipt_id = s(Some(&task), "receiptId");
    let body_receipt = s(Some(&payload), "receiptId");
    let mode = s(Some(&payload), "mode");
    let replay = payload.get("replay").and_then(|v| v.as_bool()).unwrap_or(false);
    let event_count = payload.get("eventCount").and_then(|v| v.as_i64()).unwrap_or(-1);
    if receipt_id.is_empty()
        || body_receipt != receipt_id
        || replay
        || !matches!(mode.as_str(), "LIVE" | "SIMULATOR")
        || event_count <= 0
        || event_count > 200
    {
        return Err(bad("该任务不是可受控恢复的时限内升级回执，请核验原始证据和关联"));
    }
    let receipt = util::one(
        &mut *tx,
        "SELECT row_to_json(x)::text FROM (SELECT receipt_id AS \"receiptId\", device_id AS \"deviceId\", ingest_mode AS \"ingestMode\", \
         committed_at_ms AS \"committedAtMs\" FROM iot_ingress_receipt WHERE tenant_id = $1 AND receipt_id = $2 LIMIT 1) x",
        &[Some(auth.tenant_id.clone()), Some(receipt_id.clone())],
    )
    .await?
    .ok_or_else(|| bad("该任务不是可受控恢复的时限内升级回执，请核验原始证据和关联"))?;
    if s(Some(&receipt), "ingestMode") != mode {
        return Err(bad("该任务不是可受控恢复的时限内升级回执，请核验原始证据和关联"));
    }
    let receipt_device = i(Some(&receipt), "deviceId").unwrap_or(0);
    let received = i(Some(&receipt), "committedAtMs").unwrap_or(0);
    if receipt_device <= 0 || received <= 0 || received > now {
        return Err(bad("该任务不是可受控恢复的时限内升级回执，请核验原始证据和关联"));
    }
    let events = util::rows(
        &mut *tx,
        "SELECT row_to_json(x)::text FROM (SELECT event_id AS \"eventId\", device_id AS \"deviceId\", device_code AS \"deviceCode\", \
         event_code AS \"eventCode\", quality, ingest_mode AS \"ingestMode\", receive_time_ms AS \"receiveTimeMs\", raw_payload AS \"rawPayload\" \
         FROM iot_industrial_event WHERE tenant_id = $1 AND receipt_id = $2 ORDER BY event_index) x",
        &[Some(auth.tenant_id.clone()), Some(receipt_id.clone())],
    )
    .await?;
    if events.is_empty() || events.len() as i64 > 200 || events.len() as i64 != event_count {
        return Err(bad("该任务不是可受控恢复的时限内升级回执，请核验原始证据和关联"));
    }
    let invalid = || bad("该任务不是可受控恢复的时限内升级回执，请核验原始证据和关联");
    for ev in &events {
        if !matches!(s(Some(ev), "eventCode").as_str(), "OTA_PROGRESS" | "OTA_RESULT")
            || s(Some(ev), "quality") != "GOOD"
            || s(Some(ev), "ingestMode") != mode
            || i(Some(ev), "deviceId") != Some(receipt_device)
            || i(Some(ev), "receiveTimeMs") != Some(received)
            || s(Some(ev), "deviceCode").is_empty()
        {
            return Err(invalid());
        }
        let raw = s(Some(ev), "rawPayload");
        if raw.is_empty() || raw.len() > 16384 {
            return Err(invalid());
        }
        let p: Value = serde_json::from_str(&raw).map_err(|_| invalid())?;
        let ota_id = p.get("otaTaskId").and_then(|v| v.as_i64()).or_else(|| p.get("taskId").and_then(|v| v.as_i64())).filter(|v| *v > 0).ok_or_else(invalid)?;
        let command_id = p.get("commandId").and_then(|v| v.as_i64()).filter(|v| *v > 0).ok_or_else(invalid)?;
        let target = util::one(
            &mut *tx,
            "SELECT row_to_json(x)::text FROM (SELECT t.device_id AS \"deviceId\", t.device_code AS \"deviceCode\", t.command_id AS \"commandId\", \
             o.device_id AS \"opDeviceId\", o.command_id AS \"opCommandId\", o.confirmed_at_ms AS \"confirmedAtMs\", o.expires_at_ms AS \"expiresAtMs\", \
             e.device_id AS \"execDeviceId\", e.command_id AS \"execCommandId\", e.issued_at_ms AS \"issuedAtMs\" \
             FROM iot_ota_task t \
             JOIN iot_control_operation o ON o.tenant_id = t.tenant_id AND o.operation_kind = 'OTA' AND o.operation_id = t.task_id \
             JOIN iot_ota_execution e ON e.tenant_id = t.tenant_id AND e.task_id = t.task_id \
             WHERE t.tenant_id = $1 AND t.task_id = CAST($2 AS bigint) LIMIT 1) x",
            &[Some(auth.tenant_id.clone()), Some(ota_id.to_string())],
        )
        .await?
        .ok_or_else(invalid)?;
        let confirmed = i(Some(&target), "confirmedAtMs").unwrap_or(0);
        let expires = i(Some(&target), "expiresAtMs").unwrap_or(0);
        let issued = i(Some(&target), "issuedAtMs").unwrap_or(0);
        let exec_cmd = i(Some(&target), "execCommandId");
        if i(Some(&target), "deviceId") != Some(receipt_device)
            || i(Some(&target), "opDeviceId") != Some(receipt_device)
            || i(Some(&target), "execDeviceId") != Some(receipt_device)
            || s(Some(&target), "deviceCode") != s(Some(ev), "deviceCode")
            || i(Some(&target), "commandId") != Some(command_id)
            || i(Some(&target), "opCommandId") != Some(command_id)
            || exec_cmd.is_some() && exec_cmd != Some(command_id)
            || confirmed <= 0
            || received < issued
            || received >= expires
        {
            return Err(invalid());
        }
    }
    let updated = util::exec(
        &mut *tx,
        "UPDATE iot_industrial_task SET status = 'PENDING', attempts = 0, due_at_ms = CAST($1 AS bigint), \
         lease_owner = NULL, lease_until_ms = NULL, last_error = NULL \
         WHERE tenant_id = $2 AND task_id = $3 AND status IN ('DEAD','RETRY')",
        &[Some(now.to_string()), Some(auth.tenant_id.clone()), Some(task_id.to_string())],
    )
    .await?;
    if updated != 1 {
        return Err(bad("该任务状态已变化，未重新排队"));
    }
    let retain_until = now + 3 * 365 * 86_400_000i64;
    let evidence = json!({
        "operation": "OTA_EVENT_TASK_RETRY",
        "taskId": task_id,
        "receiptId": receipt_id,
        "operatorId": auth.user_id.to_string(),
        "previousStatus": status,
        "originalPayloadPreserved": true
    });
    let evidence_id = format!("ota-retry:{}", Uuid::new_v4());
    util::exec(
        &mut *tx,
        "INSERT INTO iot_industrial_evidence (evidence_id, tenant_id, alert_id, receipt_id, evidence_json, created_at_ms, expires_at_ms) \
         VALUES ($1, $2, NULL, $3, $4, CAST($5 AS bigint), CAST($6 AS bigint))",
        &[
            Some(evidence_id),
            Some(auth.tenant_id.clone()),
            Some(receipt_id.clone()),
            Some(evidence.to_string()),
            Some(now.to_string()),
            Some(retain_until.to_string()),
        ],
    )
    .await?;
    tx.commit().await.map_err(ApiError::from)?;
    okv(json!({
        "id": task_id,
        "receiptId": receipt_id,
        "retried": true,
        "status": "PENDING",
        "evidence": evidence,
        "evidenceRetainUntilMs": retain_until
    }))
}

fn body_i64(body: &Value, key: &str) -> Option<i64> {
    body.get(key).and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse::<i64>().ok())))
}

fn body_str(body: &Value, key: &str) -> Option<String> {
    body.get(key).and_then(|v| v.as_str()).map(|s| s.to_string())
}
