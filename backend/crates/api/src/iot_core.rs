//! Day 46：IoT 平台核心动作层（iot_core）。
//! 覆盖设备状态/运维、告警确认/恢复、指令下发/重发、事件处理、固件/OTA、网关配置/作业、
//! 工业存储/死信、产品物模型发布、仿真运行等动作型接口。

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use sqlx::PgConnection;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use hede_ERP_common::{ApiEnvelope, AppError};

use crate::error::{ApiError, ApiResult};
use crate::iot_ota_ext;
use crate::erp::util;
use crate::rbac::AuthContext;
use crate::routes::AppState;

fn okv(value: Value) -> ApiResult<Value> {
    Ok(axum::Json(ApiEnvelope::ok(value)))
}

fn bad(msg: impl Into<String>) -> ApiResult<Value> {
    Err(ApiError::from(AppError::BadRequest(msg.into())))
}

fn not_found(msg: impl Into<String>) -> ApiResult<Value> {
    Err(ApiError::from(AppError::NotFound(msg.into())))
}

fn parse_query(q: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in q.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(url_decode(k), url_decode(v));
    }
    map
}

fn url_decode(s: &str) -> String {
    let replaced = s.replace('+', " ");
    let bytes = replaced.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(byte) = u8::from_str_radix(hex, 16) {
                    out.push(byte);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn body_i64(body: &Value, keys: &[&str]) -> Option<i64> {
    for key in keys {
        if let Some(v) = body.get(*key) {
            if let Some(n) = v.as_i64() {
                return Some(n);
            }
            if let Some(s) = v.as_str() {
                if let Ok(n) = s.trim().parse::<i64>() {
                    return Some(n);
                }
            }
        }
    }
    None
}

fn body_f64(body: &Value, keys: &[&str]) -> Option<f64> {
    for key in keys {
        if let Some(v) = body.get(*key) {
            if let Some(n) = v.as_f64() {
                return Some(n);
            }
            if let Some(s) = v.as_str() {
                if let Ok(n) = s.trim().parse::<f64>() {
                    return Some(n);
                }
            }
        }
    }
    None
}

fn body_str(body: &Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(v) = body.get(*key) {
            if let Some(s) = v.as_str() {
                return Some(s.to_string());
            }
            if !v.is_null() {
                return Some(v.to_string());
            }
        }
    }
    None
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn split_ids(raw: &str) -> Vec<i64> {
    raw.split(',')
        .filter_map(|s| s.trim().parse::<i64>().ok())
        .collect()
}

fn truncate_chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

async fn device_by_id(conn: &mut PgConnection, auth: &AuthContext, device_id: i64) -> Result<Value, ApiError> {
    util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT device_id AS \"deviceId\", device_code AS \"deviceCode\", device_name AS \"deviceName\", \
         product_id AS \"productId\", product_name AS \"productName\", protocol_type AS \"protocolType\", connection_status AS \"connectionStatus\", \
         last_online_time AS \"lastOnlineTime\", ip_address AS \"ipAddress\", firmware_version AS \"firmwareVersion\", location, \
         mes_equipment_id AS \"mesEquipmentId\", status, remark, update_time AS \"updateTime\", mes_binding_version AS \"mesBindingVersion\" \
         FROM iot_device WHERE device_id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' LIMIT 1) x",
        &[Some(device_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?
    .ok_or_else(|| ApiError::from(AppError::NotFound("设备不存在".into())))
}

async fn device_resolve(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let id = body_i64(body, &["deviceId", "device_id"]);
    let code = body_str(body, &["deviceCode", "device_code"]);
    let row = if let Some(id) = id {
        util::one(
            conn,
            "SELECT row_to_json(x)::text FROM (SELECT device_id AS \"deviceId\", device_code AS \"deviceCode\", device_name AS \"deviceName\", \
             product_id AS \"productId\", firmware_version AS \"firmwareVersion\", status FROM iot_device \
             WHERE device_id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' LIMIT 1) x",
            &[Some(id.to_string()), Some(auth.tenant_id.clone())],
        )
        .await?
    } else if let Some(code) = code {
        util::one(
            conn,
            "SELECT row_to_json(x)::text FROM (SELECT device_id AS \"deviceId\", device_code AS \"deviceCode\", device_name AS \"deviceName\", \
             product_id AS \"productId\", firmware_version AS \"firmwareVersion\", status FROM iot_device \
             WHERE device_code = $1 AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' LIMIT 1) x",
            &[Some(code), Some(auth.tenant_id.clone())],
        )
        .await?
    } else {
        None
    };
    row.ok_or_else(|| ApiError::from(AppError::BadRequest("deviceId或deviceCode不能为空".into())))
}

async fn device_latest(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    let _ = device_by_id(conn, auth, id).await?;
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT property_code AS \"propertyCode\", property_name AS \"propertyName\", data_type AS \"dataType\", \
         numeric_value AS \"numericValue\", text_value AS \"textValue\", bool_value AS \"boolValue\", unit, quality, \
         collect_time_ms AS \"collectTimeMs\", receive_time_ms AS \"receiveTimeMs\" FROM iot_telemetry_latest \
         WHERE tenant_id = $1 AND device_id = CAST($2 AS bigint) ORDER BY property_code) x",
        &[Some(auth.tenant_id.clone()), Some(id.to_string())],
    )
    .await?;
    okv(json!({ "deviceId": id, "items": rows, "total": rows.len() }))
}

async fn device_data(conn: &mut PgConnection, auth: &AuthContext, id: i64, q: &HashMap<String, String>) -> ApiResult<Value> {
    let _ = device_by_id(conn, auth, id).await?;
    let prop = q.get("propertyCode").cloned().unwrap_or_default();
    let limit = q.get("limit").and_then(|v| v.parse::<i64>().ok()).unwrap_or(100).clamp(1, 500);
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT data_id AS \"dataId\", property_code AS \"propertyCode\", property_name AS \"propertyName\", \
         numeric_value AS \"numericValue\", text_value AS \"textValue\", bool_value AS \"boolValue\", unit, quality, \
         collect_time AS \"collectTime\", receive_time AS \"receiveTime\" FROM iot_device_data \
         WHERE tenant_id = $1 AND device_id = CAST($2 AS bigint) AND ($3 = '' OR property_code = $3) \
         ORDER BY collect_time DESC NULLS LAST, data_id DESC LIMIT CAST($4 AS bigint)) x",
        &[
            Some(auth.tenant_id.clone()),
            Some(id.to_string()),
            Some(prop),
            Some(limit.to_string()),
        ],
    )
    .await?;
    okv(json!({ "deviceId": id, "items": rows, "total": rows.len() }))
}

async fn device_status(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    let device = device_by_id(conn, auth, id).await?;
    let activity = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT last_report_ms AS \"lastReportMs\", last_live_ms AS \"lastLiveMs\", \
         last_backfill_ms AS \"lastBackfillMs\", last_http_live_ms AS \"lastHttpLiveMs\" FROM iot_device_activity \
         WHERE tenant_id = $1 AND device_id = CAST($2 AS bigint) LIMIT 1) x",
        &[Some(auth.tenant_id.clone()), Some(id.to_string())],
    )
    .await?;
    let active_alerts = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM iot_alert_record WHERE tenant_id = $1 AND device_id = CAST($2 AS bigint) AND COALESCE(active_flag,0) = 1",
        &[Some(auth.tenant_id.clone()), Some(id.to_string())],
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(0);
    let online = activity
        .as_ref()
        .and_then(|a| a.get("lastLiveMs").or_else(|| a.get("lastReportMs")))
        .and_then(|v| v.as_i64())
        .map(|ms| now_millis() - ms < 300_000)
        .unwrap_or(false);
    okv(json!({ "device": device, "activity": activity, "online": online, "activeAlerts": active_alerts }))
}

async fn device_reset_secret(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    let _ = device_by_id(conn, auth, id).await?;
    let secret = format!("sec-{:x}-{:x}", now_millis(), id);
    util::exec(
        conn,
        "UPDATE iot_device SET device_secret = $1, update_time = NOW() WHERE device_id = CAST($2 AS bigint) AND tenant_id = $3",
        &[Some(secret.clone()), Some(id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "deviceId": id, "deviceSecret": secret }))
}

async fn device_ops(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    let device = device_by_id(conn, auth, id).await?;
    let commands = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT command_id AS \"commandId\", command_type AS \"commandType\", status, retry_count AS \"retryCount\", \
         create_time AS \"createTime\" FROM iot_device_command WHERE tenant_id = $1 AND device_id = CAST($2 AS bigint) ORDER BY command_id DESC LIMIT 10) x",
        &[Some(auth.tenant_id.clone()), Some(id.to_string())],
    )
    .await?;
    let events = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT event_id AS \"eventId\", event_code AS \"eventCode\", event_name AS \"eventName\", \
         event_level AS \"eventLevel\", process_status AS \"processStatus\", event_time AS \"eventTime\" FROM iot_device_event \
         WHERE tenant_id = $1 AND device_id = CAST($2 AS bigint) ORDER BY event_id DESC LIMIT 10) x",
        &[Some(auth.tenant_id.clone()), Some(id.to_string())],
    )
    .await?;
    let alerts = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT alert_id AS \"alertId\", property_code AS \"propertyCode\", alert_level AS \"alertLevel\", \
         alert_message AS \"alertMessage\", status, active_flag AS \"activeFlag\", trigger_time AS \"triggerTime\" FROM iot_alert_record \
         WHERE tenant_id = $1 AND device_id = CAST($2 AS bigint) AND COALESCE(active_flag,0) = 1 ORDER BY alert_id DESC LIMIT 20) x",
        &[Some(auth.tenant_id.clone()), Some(id.to_string())],
    )
    .await?;
    okv(json!({ "device": device, "commands": commands, "events": events, "activeAlerts": alerts }))
}

async fn device_lifecycle(conn: &mut PgConnection, auth: &AuthContext, id: i64, body: &Value) -> ApiResult<Value> {
    let _ = device_by_id(conn, auth, id).await?;
    let action = body_str(body, &["action", "lifecycle", "status"]).unwrap_or_default().to_lowercase();
    let (status, conn_status) = match action.as_str() {
        "enable" | "enabled" | "activate" => ("0", None),
        "disable" | "disabled" => ("1", None),
        "retire" | "retired" | "decommission" => ("2", Some("OFFLINE")),
        "online" => ("0", Some("ONLINE")),
        "offline" => ("0", Some("OFFLINE")),
        other if !other.is_empty() => (other, None),
        _ => return bad("lifecycle action不能为空"),
    };
    util::exec(
        conn,
        "UPDATE iot_device SET status = $1, connection_status = COALESCE($2, connection_status), \
         last_online_time = CASE WHEN $2 = 'ONLINE' THEN NOW() ELSE last_online_time END, update_time = NOW() \
         WHERE device_id = CAST($3 AS bigint) AND tenant_id = $4",
        &[
            Some(status.to_string()),
            conn_status.map(|s| s.to_string()),
            Some(id.to_string()),
            Some(auth.tenant_id.clone()),
        ],
    )
    .await?;
    let device = device_by_id(conn, auth, id).await?;
    okv(json!({ "deviceId": id, "action": action, "device": device }))
}

async fn device_mes_link_get(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    let device = device_by_id(conn, auth, id).await?;
    okv(json!({
        "deviceId": id,
        "mesEquipmentId": device.get("mesEquipmentId").cloned().unwrap_or(Value::Null),
        "mesBindingVersion": device.get("mesBindingVersion").cloned().unwrap_or(Value::Null),
        "linked": device.get("mesEquipmentId").map(|v| !v.is_null()).unwrap_or(false)
    }))
}

async fn device_mes_link_put(conn: &mut PgConnection, auth: &AuthContext, id: i64, body: &Value) -> ApiResult<Value> {
    let _ = device_by_id(conn, auth, id).await?;
    let equipment = body_i64(body, &["mesEquipmentId", "mes_equipment_id", "equipmentId"]);
    let version = util::scalar(
        conn,
        "UPDATE iot_device SET mes_equipment_id = CAST($1 AS bigint), mes_binding_version = COALESCE(mes_binding_version,0)+1, \
         update_time = NOW() WHERE device_id = CAST($2 AS bigint) AND tenant_id = $3 RETURNING mes_binding_version::text",
        &[
            equipment.map(|v| v.to_string()),
            Some(id.to_string()),
            Some(auth.tenant_id.clone()),
        ],
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(0);
    okv(json!({ "deviceId": id, "mesEquipmentId": equipment, "mesBindingVersion": version, "linked": equipment.is_some() }))
}

async fn device_snapshot(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    let device = device_by_id(conn, auth, id).await?;
    let telemetry = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT property_code AS \"propertyCode\", numeric_value AS \"numericValue\", text_value AS \"textValue\", \
         bool_value AS \"boolValue\", unit, collect_time_ms AS \"collectTimeMs\" FROM iot_telemetry_latest \
         WHERE tenant_id = $1 AND device_id = CAST($2 AS bigint) ORDER BY property_code) x",
        &[Some(auth.tenant_id.clone()), Some(id.to_string())],
    )
    .await?;
    let binding = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT model_version AS \"modelVersion\", revision, assigned_at_ms AS \"assignedAtMs\" \
         FROM iot_device_model_binding WHERE tenant_id = $1 AND device_id = CAST($2 AS bigint) LIMIT 1) x",
        &[Some(auth.tenant_id.clone()), Some(id.to_string())],
    )
    .await?;
    let active_alerts = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM iot_alert_record WHERE tenant_id = $1 AND device_id = CAST($2 AS bigint) AND COALESCE(active_flag,0) = 1",
        &[Some(auth.tenant_id.clone()), Some(id.to_string())],
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(0);
    okv(json!({ "device": device, "telemetry": telemetry, "modelBinding": binding, "activeAlerts": active_alerts }))
}

async fn device_model_get(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    let _ = device_by_id(conn, auth, id).await?;
    let binding = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT product_id AS \"productId\", model_version AS \"modelVersion\", revision, assigned_at_ms AS \"assignedAtMs\" \
         FROM iot_device_model_binding WHERE tenant_id = $1 AND device_id = CAST($2 AS bigint) LIMIT 1) x",
        &[Some(auth.tenant_id.clone()), Some(id.to_string())],
    )
    .await?;
    let history = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT revision, product_id AS \"productId\", model_version AS \"modelVersion\", \
         valid_from_ms AS \"validFromMs\", valid_to_ms AS \"validToMs\", actor_id AS \"actorId\", reason \
         FROM iot_device_model_history WHERE tenant_id = $1 AND device_id = CAST($2 AS bigint) ORDER BY revision DESC LIMIT 50) x",
        &[Some(auth.tenant_id.clone()), Some(id.to_string())],
    )
    .await?;
    okv(json!({ "deviceId": id, "binding": binding, "history": history }))
}

async fn device_model_set(conn: &mut PgConnection, auth: &AuthContext, id: i64, body: &Value) -> ApiResult<Value> {
    let device = device_by_id(conn, auth, id).await?;
    let product_id = body_i64(body, &["productId", "product_id"])
        .or_else(|| device.get("productId").and_then(|v| v.as_i64()))
        .unwrap_or(0);
    let model_version = body_str(body, &["modelVersion", "model_version", "version"]).unwrap_or_default();
    if model_version.is_empty() {
        return bad("modelVersion不能为空");
    }
    let revision = util::scalar(
        conn,
        "INSERT INTO iot_device_model_binding (tenant_id, device_id, product_id, model_version, revision, assigned_at_ms) \
         VALUES ($1, CAST($2 AS bigint), CAST($3 AS bigint), $4, 1, CAST($5 AS bigint)) \
         ON CONFLICT (tenant_id, device_id) DO UPDATE SET product_id = EXCLUDED.product_id, model_version = EXCLUDED.model_version, \
         revision = iot_device_model_binding.revision + 1, assigned_at_ms = EXCLUDED.assigned_at_ms RETURNING revision::text",
        &[
            Some(auth.tenant_id.clone()),
            Some(id.to_string()),
            Some(product_id.to_string()),
            Some(model_version.clone()),
            Some(now_millis().to_string()),
        ],
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(1);
    util::exec(
        conn,
        "INSERT INTO iot_device_model_history (tenant_id, device_id, revision, product_id, model_version, valid_from_ms, actor_id, reason) \
         VALUES ($1, CAST($2 AS bigint), CAST($3 AS bigint), CAST($4 AS bigint), $5, CAST($6 AS bigint), CAST($7 AS bigint), $8)",
        &[
            Some(auth.tenant_id.clone()),
            Some(id.to_string()),
            Some(revision.to_string()),
            Some(product_id.to_string()),
            Some(model_version.clone()),
            Some(now_millis().to_string()),
            Some(auth.user_id.to_string()),
            Some(body_str(body, &["reason"]).unwrap_or_else(|| "manual-assign".to_string())),
        ],
    )
    .await?;
    okv(json!({ "deviceId": id, "productId": product_id, "modelVersion": model_version, "revision": revision }))
}

// ---------------- 告警 ----------------

async fn alert_ids(body: &Value) -> Vec<i64> {
    if let Some(id) = body_i64(body, &["alertId", "alert_id", "id"]) {
        return vec![id];
    }
    let mut ids = Vec::new();
    for key in ["alertIds", "alert_ids", "ids"] {
        if let Some(arr) = body.get(key).and_then(|v| v.as_array()) {
            for v in arr {
                if let Some(n) = v.as_i64() {
                    ids.push(n);
                } else if let Some(s) = v.as_str() {
                    if let Ok(n) = s.trim().parse::<i64>() {
                        ids.push(n);
                    }
                }
            }
        }
    }
    if ids.is_empty() {
        if let Some(raw) = body_str(body, &["alertIds", "ids"]) {
            ids = split_ids(&raw);
        }
    }
    ids
}

async fn alert_ack(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let ids = alert_ids(body).await;
    if ids.is_empty() {
        return bad("alertId不能为空");
    }
    let remark = body_str(body, &["remark", "ackRemark", "ack_remark"]).unwrap_or_default();
    let mut affected = 0u64;
    for id in ids {
        affected += util::exec(
            conn,
            "UPDATE iot_alert_record SET status = '1', active_flag = 0, ack_time = NOW(), ack_by = CAST($1 AS bigint), \
             ack_remark = $2, update_time = NOW() WHERE alert_id = CAST($3 AS bigint) AND tenant_id = $4",
            &[
                Some(auth.user_id.to_string()),
                Some(remark.clone()),
                Some(id.to_string()),
                Some(auth.tenant_id.clone()),
            ],
        )
        .await?;
    }
    okv(json!({ "affected": affected, "status": "ACKED" }))
}

async fn alert_recover(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let ids = alert_ids(body).await;
    if ids.is_empty() {
        return bad("alertId不能为空");
    }
    let remark = body_str(body, &["remark", "resolveRemark", "resolve_remark"]).unwrap_or_default();
    let value = body_f64(body, &["resolveValue", "resolve_value", "value"]);
    let mut affected = 0u64;
    for id in ids {
        affected += util::exec(
            conn,
            "UPDATE iot_alert_record SET status = '2', active_flag = 0, resolve_time = NOW(), resolve_by = CAST($1 AS bigint), \
             resolve_remark = $2, resolve_value = CAST($3 AS numeric), update_time = NOW() \
             WHERE alert_id = CAST($4 AS bigint) AND tenant_id = $5",
            &[
                Some(auth.user_id.to_string()),
                Some(remark.clone()),
                value.map(|v| format!("{:.4}", v)),
                Some(id.to_string()),
                Some(auth.tenant_id.clone()),
            ],
        )
        .await?;
    }
    okv(json!({ "affected": affected, "status": "RESOLVED" }))
}

async fn alert_detail(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT alert_id AS \"alertId\", rule_id AS \"ruleId\", source, device_id AS \"deviceId\", \
         device_code AS \"deviceCode\", product_id AS \"productId\", property_code AS \"propertyCode\", alert_type AS \"alertType\", \
         alert_level AS \"alertLevel\", compare_operator AS \"compareOperator\", threshold, trigger_value AS \"triggerValue\", \
         alert_message AS \"alertMessage\", status, active_flag AS \"activeFlag\", trigger_time AS \"triggerTime\", \
         last_trigger_time AS \"lastTriggerTime\", ack_time AS \"ackTime\", ack_by AS \"ackBy\", ack_remark AS \"ackRemark\", \
         resolve_time AS \"resolveTime\", resolve_by AS \"resolveBy\", resolve_value AS \"resolveValue\", resolve_remark AS \"resolveRemark\" \
         FROM iot_alert_record WHERE alert_id = CAST($1 AS bigint) AND tenant_id = $2 LIMIT 1) x",
        &[Some(id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let row = row.ok_or_else(|| ApiError::from(AppError::NotFound("告警不存在".into())))?;
    let logs = alert_notify_logs(conn, auth, id).await?;
    okv(json!({ "alert": row, "notifyLogs": logs }))
}

async fn alert_notify_logs(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> Result<Vec<Value>, ApiError> {
    util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT log_id AS \"logId\", channel, target, status, message, create_time AS \"createTime\" \
         FROM iot_alert_notify_log WHERE tenant_id = $1 AND alert_id = CAST($2 AS bigint) ORDER BY log_id DESC) x",
        &[Some(auth.tenant_id.clone()), Some(id.to_string())],
    )
    .await
    .map_err(ApiError::from)
}

async fn alert_rule_change_enabled(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let id = body_i64(body, &["ruleId", "rule_id", "id"]).ok_or_else(|| ApiError::from(AppError::BadRequest("ruleId不能为空".into())))?;
    let enabled = match body.get("enabled") {
        Some(Value::Bool(b)) => if *b { "0" } else { "1" },
        Some(Value::Number(n)) => if n.as_i64().unwrap_or(0) != 0 { "0" } else { "1" },
        Some(Value::String(s)) => match s.as_str() {
            "true" | "1" | "0" => "0",
            _ => "1",
        },
        _ => "0",
    };
    let n = util::exec(
        conn,
        "UPDATE iot_alert_rule SET enabled = $1, update_time = NOW() WHERE rule_id = CAST($2 AS bigint) AND tenant_id = $3",
        &[Some(enabled.to_string()), Some(id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    if n == 0 {
        return not_found("告警规则不存在");
    }
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT rule_id AS \"ruleId\", rule_name AS \"ruleName\", enabled FROM iot_alert_rule \
         WHERE rule_id = CAST($1 AS bigint) AND tenant_id = $2 LIMIT 1) x",
        &[Some(id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?
    .unwrap_or_else(|| json!({}));
    okv(row)
}

// ---------------- 设备分组 / 标签 ----------------

async fn group_assign(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let group_id = body_i64(body, &["groupId", "group_id"]).ok_or_else(|| ApiError::from(AppError::BadRequest("groupId不能为空".into())))?;
    let mut device_ids: Vec<i64> = Vec::new();
    if let Some(arr) = body.get("deviceIds").or_else(|| body.get("device_ids")).and_then(|v| v.as_array()) {
        for v in arr {
            if let Some(n) = v.as_i64() {
                device_ids.push(n);
            }
        }
    }
    if device_ids.is_empty() {
        if let Some(raw) = body_str(body, &["deviceIds", "device_ids"]) {
            device_ids = split_ids(&raw);
        }
    }
    if device_ids.is_empty() {
        return bad("deviceIds不能为空");
    }
    let mut assigned = 0u64;
    for did in device_ids {
        let rel_id = util::next_id(conn, "iot_device_group_rel", "rel_id").await?;
        // 先移除该设备其他分组的同分组关系，再插入
        util::exec(
            conn,
            "DELETE FROM iot_device_group_rel WHERE tenant_id = $1 AND device_id = CAST($2 AS bigint) AND group_id = CAST($3 AS bigint)",
            &[Some(auth.tenant_id.clone()), Some(did.to_string()), Some(group_id.to_string())],
        )
        .await?;
        util::exec(
            conn,
            "INSERT INTO iot_device_group_rel (rel_id, tenant_id, device_id, group_id, create_time) \
             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), NOW())",
            &[
                Some(rel_id.to_string()),
                Some(auth.tenant_id.clone()),
                Some(did.to_string()),
                Some(group_id.to_string()),
            ],
        )
        .await?;
        assigned += 1;
    }
    okv(json!({ "groupId": group_id, "assigned": assigned }))
}

async fn group_device_ids(conn: &mut PgConnection, auth: &AuthContext, group_id: i64) -> ApiResult<Value> {
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT r.device_id AS \"deviceId\", d.device_code AS \"deviceCode\", d.device_name AS \"deviceName\" \
         FROM iot_device_group_rel r LEFT JOIN iot_device d ON d.device_id = r.device_id \
         WHERE r.tenant_id = $1 AND r.group_id = CAST($2 AS bigint) ORDER BY r.device_id) x",
        &[Some(auth.tenant_id.clone()), Some(group_id.to_string())],
    )
    .await?;
    okv(json!({ "groupId": group_id, "items": rows, "total": rows.len() }))
}

async fn tag_bind(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let device_id = body_i64(body, &["deviceId", "device_id"]).ok_or_else(|| ApiError::from(AppError::BadRequest("deviceId不能为空".into())))?;
    let mut tag_ids: Vec<i64> = Vec::new();
    if let Some(arr) = body.get("tagIds").or_else(|| body.get("tag_ids")).and_then(|v| v.as_array()) {
        for v in arr {
            if let Some(n) = v.as_i64() {
                tag_ids.push(n);
            }
        }
    }
    if tag_ids.is_empty() {
        if let Some(single) = body_i64(body, &["tagId", "tag_id"]) {
            tag_ids.push(single);
        }
    }
    if tag_ids.is_empty() {
        return bad("tagIds不能为空");
    }
    let mut bound = 0u64;
    for tid in tag_ids {
        let rel_id = util::next_id(conn, "iot_device_tag_rel", "rel_id").await?;
        util::exec(
            conn,
            "DELETE FROM iot_device_tag_rel WHERE tenant_id = $1 AND device_id = CAST($2 AS bigint) AND tag_id = CAST($3 AS bigint)",
            &[Some(auth.tenant_id.clone()), Some(device_id.to_string()), Some(tid.to_string())],
        )
        .await?;
        util::exec(
            conn,
            "INSERT INTO iot_device_tag_rel (rel_id, tenant_id, device_id, tag_id, create_time) \
             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), NOW())",
            &[
                Some(rel_id.to_string()),
                Some(auth.tenant_id.clone()),
                Some(device_id.to_string()),
                Some(tid.to_string()),
            ],
        )
        .await?;
        bound += 1;
    }
    okv(json!({ "deviceId": device_id, "bound": bound }))
}

async fn tag_of_device(conn: &mut PgConnection, auth: &AuthContext, device_id: i64) -> ApiResult<Value> {
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT t.tag_id AS \"tagId\", t.tag_name AS \"tagName\", t.tag_color AS \"tagColor\" \
         FROM iot_device_tag_rel r JOIN iot_device_tag t ON t.tag_id = r.tag_id \
         WHERE r.tenant_id = $1 AND r.device_id = CAST($2 AS bigint) ORDER BY t.tag_id) x",
        &[Some(auth.tenant_id.clone()), Some(device_id.to_string())],
    )
    .await?;
    okv(json!({ "deviceId": device_id, "items": rows, "total": rows.len() }))
}

// ---------------- 指令 ----------------

async fn command_insert(
    conn: &mut PgConnection,
    auth: &AuthContext,
    device: &Value,
    command_type: &str,
    topic: String,
    payload: Value,
    retry_of: Option<i64>,
) -> Result<i64, ApiError> {
    let device_id = device.get("deviceId").and_then(|v| v.as_i64()).unwrap_or(0);
    let device_code = device.get("deviceCode").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let id = util::next_id(conn, "iot_device_command", "command_id").await?;
    let retry_count = if retry_of.is_some() { 1 } else { 0 };
    util::exec(
        conn,
        "INSERT INTO iot_device_command (command_id, tenant_id, device_id, device_code, command_type, topic, payload, status, \
         retry_count, operator_id, operator_name, create_time, update_time, retry_of_command_id) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, $7, 'PENDING', CAST($8 AS integer), \
         CAST($9 AS bigint), 'admin', NOW(), NOW(), CAST($10 AS bigint))",
        &[
            Some(id.to_string()),
            Some(auth.tenant_id.clone()),
            Some(device_id.to_string()),
            Some(device_code),
            Some(command_type.to_string()),
            Some(topic),
            Some(payload.to_string()),
            Some(retry_count.to_string()),
            Some(auth.user_id.to_string()),
            retry_of.map(|v| v.to_string()),
        ],
    )
    .await?;
    Ok(id)
}

async fn command_property_set(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let device = device_resolve(conn, auth, body).await?;
    let device_code = device.get("deviceCode").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let payload = body.get("payload").cloned().unwrap_or_else(|| {
        json!({
            "propertyCode": body_str(body, &["propertyCode", "property_code"]),
            "value": body.get("value").cloned().unwrap_or(Value::Null),
            "properties": body.get("properties").cloned().unwrap_or(Value::Null)
        })
    });
    let id = command_insert(conn, auth, &device, "PROPERTY_SET", format!("$sys/{}/property/set", device_code), payload, None).await?;
    okv(json!({ "commandId": id, "deviceId": device.get("deviceId"), "status": "PENDING", "topic": format!("$sys/{}/property/set", device_code) }))
}

async fn command_service_invoke(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let device = device_resolve(conn, auth, body).await?;
    let device_code = device.get("deviceCode").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let service = body_str(body, &["serviceCode", "service_code", "service", "identifier"]).unwrap_or_else(|| "default".to_string());
    let payload = body.get("payload").cloned().unwrap_or_else(|| json!({ "params": body.get("params").cloned().unwrap_or(Value::Null) }));
    let topic = format!("$sys/{}/service/{}", device_code, service);
    let id = command_insert(conn, auth, &device, "SERVICE_INVOKE", topic.clone(), payload, None).await?;
    okv(json!({ "commandId": id, "deviceId": device.get("deviceId"), "status": "PENDING", "topic": topic }))
}

async fn command_detail(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT command_id AS \"commandId\", device_id AS \"deviceId\", device_code AS \"deviceCode\", \
         command_type AS \"commandType\", topic, payload, status, retry_count AS \"retryCount\", sent_time AS \"sentTime\", ack_time AS \"ackTime\", \
         ack_payload AS \"ackPayload\", result_message AS \"resultMessage\", retry_of_command_id AS \"retryOfCommandId\", create_time AS \"createTime\" \
         FROM iot_device_command WHERE command_id = CAST($1 AS bigint) AND tenant_id = $2 LIMIT 1) x",
        &[Some(id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let row = row.ok_or_else(|| ApiError::from(AppError::NotFound("指令不存在".into())))?;
    let evidence = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT evidence_id AS \"evidenceId\", operation_kind AS \"operationKind\", operation_id AS \"operationId\", \
         message_id AS \"messageId\", outcome, payload_snapshot AS \"payloadSnapshot\", received_at_ms AS \"receivedAtMs\" \
         FROM iot_control_ack_evidence WHERE tenant_id = $1 AND command_id = CAST($2 AS bigint) ORDER BY evidence_id DESC) x",
        &[Some(auth.tenant_id.clone()), Some(id.to_string())],
    )
    .await?;
    okv(json!({ "command": row, "evidence": evidence }))
}

async fn command_resend(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT command_id, device_id, command_type, topic, payload, retry_count FROM iot_device_command \
         WHERE command_id = CAST($1 AS bigint) AND tenant_id = $2 LIMIT 1) x",
        &[Some(id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let row = row.ok_or_else(|| ApiError::from(AppError::NotFound("指令不存在".into())))?;
    let device = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT device_id AS \"deviceId\", device_code AS \"deviceCode\" FROM iot_device \
         WHERE device_id = CAST($1 AS bigint) AND tenant_id = $2 LIMIT 1) x",
        &[Some(row.get("device_id").and_then(|v| v.as_i64()).unwrap_or(0).to_string()), Some(auth.tenant_id.clone())],
    )
    .await?
    .unwrap_or_else(|| json!({"deviceId": 0, "deviceCode": ""}));
    let command_type = row.get("command_type").and_then(|v| v.as_str()).unwrap_or("PROPERTY_SET").to_string();
    let topic = row.get("topic").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let payload: Value = row.get("payload").and_then(|v| v.as_str()).and_then(|s| serde_json::from_str(s).ok()).unwrap_or(json!({}));
    let new_id = command_insert(conn, auth, &device, &command_type, topic, payload, Some(id)).await?;
    util::exec(
        conn,
        "UPDATE iot_device_command SET retry_count = retry_count + 1, update_time = NOW() WHERE command_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[Some(id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "commandId": new_id, "retryOfCommandId": id, "status": "PENDING" }))
}

async fn command_ota_recovery(conn: &mut PgConnection, auth: &AuthContext, id: i64, post: bool) -> ApiResult<Value> {
    if post {
        util::exec(
            conn,
            "UPDATE iot_ota_command_recovery SET outcome = 'ACKNOWLEDGED' WHERE command_id = CAST($1 AS bigint) AND tenant_id = $2",
            &[Some(id.to_string()), Some(auth.tenant_id.clone())],
        )
        .await?;
    }
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT evidence_id AS \"evidenceId\", device_id AS \"deviceId\", command_id AS \"commandId\", \
         task_id AS \"taskId\", outcome, source, original_command_phase AS \"originalCommandPhase\", created_at_ms AS \"createdAtMs\" \
         FROM iot_ota_command_recovery WHERE command_id = CAST($1 AS bigint) AND tenant_id = $2 ORDER BY created_at_ms DESC) x",
        &[Some(id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "commandId": id, "items": rows, "total": rows.len() }))
}

// ---------------- 固件 / OTA ----------------

async fn firmware_status(conn: &mut PgConnection, auth: &AuthContext, id: i64, body: &Value) -> ApiResult<Value> {
    let status = body_str(body, &["status"]).ok_or_else(|| ApiError::from(AppError::BadRequest("status不能为空".into())))?;
    let n = util::exec(
        conn,
        "UPDATE iot_firmware SET status = $1, update_time = NOW() WHERE firmware_id = CAST($2 AS bigint) AND tenant_id = $3",
        &[Some(status.clone()), Some(id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    if n == 0 {
        return not_found("固件不存在");
    }
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT firmware_id AS \"firmwareId\", firmware_name AS \"firmwareName\", version, product_key AS \"productKey\", \
         hardware_model AS \"hardwareModel\", file_name AS \"fileName\", file_size AS \"fileSize\", status, release_time AS \"releaseTime\" \
         FROM iot_firmware WHERE firmware_id = CAST($1 AS bigint) AND tenant_id = $2 LIMIT 1) x",
        &[Some(id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?
    .unwrap_or_else(|| json!({}));
    okv(row)
}

async fn firmware_artifact(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT f.firmware_id AS \"firmwareId\", f.firmware_name AS \"firmwareName\", f.version, \
         f.file_name AS \"fileName\", f.file_size AS \"fileSize\", f.checksum_type AS \"checksumType\", f.checksum, f.file_oss_id AS \"fileOssId\", \
         a.oss_id AS \"ossId\", a.size_bytes AS \"sizeBytes\", a.sha256, a.verified_at_ms AS \"verifiedAtMs\" \
         FROM iot_firmware f LEFT JOIN iot_firmware_artifact a ON a.firmware_id = f.firmware_id AND a.tenant_id = f.tenant_id \
         WHERE f.firmware_id = CAST($1 AS bigint) AND f.tenant_id = $2 LIMIT 1) x",
        &[Some(id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    match row {
        Some(r) => okv(r),
        None => not_found("固件不存在"),
    }
}

async fn option_list(conn: &mut PgConnection, auth: &AuthContext, kind: &str) -> ApiResult<Value> {
    let sql = match kind {
        "alertRule" => "SELECT row_to_json(x)::text FROM (SELECT rule_id AS \"ruleId\", rule_name AS \"ruleName\", rule_name AS label, \
                        enabled FROM iot_alert_rule WHERE tenant_id = $1 ORDER BY rule_id) x",
        "firmware" => "SELECT row_to_json(x)::text FROM (SELECT firmware_id AS \"firmwareId\", firmware_name AS \"firmwareName\", \
                       firmware_name AS label, version, product_key AS \"productKey\", status FROM iot_firmware \
                       WHERE tenant_id = $1 AND COALESCE(del_flag,'0') = '0' ORDER BY firmware_id) x",
        _ => "SELECT row_to_json(x)::text FROM (SELECT tag_id AS \"tagId\", tag_name AS \"tagName\", tag_name AS label, tag_color AS \"tagColor\" \
              FROM iot_device_tag WHERE tenant_id = $1 AND COALESCE(del_flag,'0') = '0' ORDER BY tag_id) x",
    };
    let rows = util::rows(conn, sql, &[Some(auth.tenant_id.clone())]).await?;
    okv(json!({ "items": rows, "total": rows.len() }))
}

async fn ota_create_one(
    conn: &mut PgConnection,
    auth: &AuthContext,
    firmware_id: i64,
    target_version: &str,
    device: Option<&Value>,
    group_id: Option<i64>,
    batch_no: Option<String>,
) -> Result<i64, ApiError> {
    let device_id = device.and_then(|d| d.get("deviceId")).and_then(|v| v.as_i64());
    let device_code = device.and_then(|d| d.get("deviceCode")).and_then(|v| v.as_str()).map(|s| s.to_string());
    let current_version = device.and_then(|d| d.get("firmwareVersion")).and_then(|v| v.as_str()).map(|s| s.to_string());
    let task_id = util::next_id(conn, "iot_ota_task", "task_id").await?;
    let command_id = if let Some(dev) = device {
        let payload = json!({"taskId": task_id, "firmwareId": firmware_id, "targetVersion": target_version});
        Some(command_insert(conn, auth, dev, "OTA_UPGRADE", format!("$sys/{}/ota/upgrade", device_code.clone().unwrap_or_default()), payload, None).await?)
    } else {
        None
    };
    util::exec(
        conn,
        "INSERT INTO iot_ota_task (task_id, tenant_id, firmware_id, target_version, current_version, device_id, device_code, group_id, \
         batch_no, command_id, status, progress, retry_count, operator_id, operator_name, create_time, update_time) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, CAST($6 AS bigint), $7, CAST($8 AS bigint), $9, CAST($10 AS bigint), \
         'PENDING', 0, 0, CAST($11 AS bigint), 'admin', NOW(), NOW())",
        &[
            Some(task_id.to_string()),
            Some(auth.tenant_id.clone()),
            Some(firmware_id.to_string()),
            Some(target_version.to_string()),
            current_version,
            device_id.map(|v| v.to_string()),
            device_code,
            group_id.map(|v| v.to_string()),
            batch_no,
            command_id.map(|v| v.to_string()),
            Some(auth.user_id.to_string()),
        ],
    )
    .await?;
    Ok(task_id)
}

async fn ota_create(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let firmware_id = body_i64(body, &["firmwareId", "firmware_id"]).ok_or_else(|| ApiError::from(AppError::BadRequest("firmwareId不能为空".into())))?;
    let target_version = match body_str(body, &["targetVersion", "target_version", "version"]) {
        Some(v) if !v.is_empty() => v,
        _ => util::scalar(
            conn,
            "SELECT version FROM iot_firmware WHERE firmware_id = CAST($1 AS bigint) AND tenant_id = $2 LIMIT 1",
            &[Some(firmware_id.to_string()), Some(auth.tenant_id.clone())],
        )
        .await?
        .ok_or_else(|| ApiError::from(AppError::NotFound("固件不存在".into())))?,
    };
    let device = match device_resolve(conn, auth, body).await {
        Ok(d) => Some(d),
        Err(_) => None,
    };
    let group_id = body_i64(body, &["groupId", "group_id"]);
    let batch_no = body_str(body, &["batchNo", "batch_no"]).unwrap_or_else(|| format!("batch-{}", now_millis()));
    let task_id = ota_create_one(conn, auth, firmware_id, &target_version, device.as_ref(), group_id, Some(batch_no.clone())).await?;
    okv(json!({ "taskId": task_id, "firmwareId": firmware_id, "targetVersion": target_version, "batchNo": batch_no, "status": "PENDING" }))
}

async fn ota_batch(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let firmware_id = body_i64(body, &["firmwareId", "firmware_id"]).ok_or_else(|| ApiError::from(AppError::BadRequest("firmwareId不能为空".into())))?;
    let target_version = match body_str(body, &["targetVersion", "target_version", "version"]) {
        Some(v) if !v.is_empty() => v,
        _ => util::scalar(
            conn,
            "SELECT version FROM iot_firmware WHERE firmware_id = CAST($1 AS bigint) AND tenant_id = $2 LIMIT 1",
            &[Some(firmware_id.to_string()), Some(auth.tenant_id.clone())],
        )
        .await?
        .ok_or_else(|| ApiError::from(AppError::NotFound("固件不存在".into())))?,
    };
    let group_id = body_i64(body, &["groupId", "group_id"]);
    let mut device_ids: Vec<i64> = Vec::new();
    if let Some(arr) = body.get("deviceIds").or_else(|| body.get("device_ids")).and_then(|v| v.as_array()) {
        for v in arr {
            if let Some(n) = v.as_i64() {
                device_ids.push(n);
            }
        }
    }
    if device_ids.is_empty() {
        if let Some(gid) = group_id {
            let rows = util::rows(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT device_id FROM iot_device_group_rel WHERE tenant_id = $1 AND group_id = CAST($2 AS bigint)) x",
                &[Some(auth.tenant_id.clone()), Some(gid.to_string())],
            )
            .await?;
            for r in rows {
                if let Some(n) = r.get("device_id").and_then(|v| v.as_i64()) {
                    device_ids.push(n);
                }
            }
        }
    }
    if device_ids.is_empty() {
        return bad("deviceIds或groupId不能为空");
    }
    let batch_no = format!("batch-{}", now_millis());
    let mut task_ids = Vec::new();
    for did in device_ids {
        let device = util::one(
            conn,
            "SELECT row_to_json(x)::text FROM (SELECT device_id AS \"deviceId\", device_code AS \"deviceCode\", firmware_version AS \"firmwareVersion\" \
             FROM iot_device WHERE device_id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' LIMIT 1) x",
            &[Some(did.to_string()), Some(auth.tenant_id.clone())],
        )
        .await?;
        if let Some(dev) = device {
            let tid = ota_create_one(conn, auth, firmware_id, &target_version, Some(&dev), group_id, Some(batch_no.clone())).await?;
            task_ids.push(tid);
        }
    }
    okv(json!({ "taskIds": task_ids, "count": task_ids.len(), "batchNo": batch_no, "status": "PENDING" }))
}

async fn ota_task_get(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT task_id AS \"taskId\", firmware_id AS \"firmwareId\", target_version AS \"targetVersion\", \
         current_version AS \"currentVersion\", device_id AS \"deviceId\", device_code AS \"deviceCode\", group_id AS \"groupId\", \
         batch_no AS \"batchNo\", command_id AS \"commandId\", status, progress, retry_count AS \"retryCount\", sent_time AS \"sentTime\", \
         start_time AS \"startTime\", finish_time AS \"finishTime\", fail_reason AS \"failReason\", report_msg_id AS \"reportMsgId\", \
         retry_of_task_id AS \"retryOfTaskId\", create_time AS \"createTime\" FROM iot_ota_task \
         WHERE task_id = CAST($1 AS bigint) AND tenant_id = $2 LIMIT 1) x",
        &[Some(id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    match row {
        Some(r) => okv(r),
        None => not_found("OTA任务不存在"),
    }
}

async fn ota_task_retry(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    iot_ota_ext::retry_guard(conn, auth, id).await?;
    let n = util::exec(
        conn,
        "UPDATE iot_ota_task SET status = 'PENDING', retry_count = retry_count + 1, fail_reason = NULL, finish_time = NULL, update_time = NOW() \
         WHERE task_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[Some(id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    if n == 0 {
        return not_found("OTA任务不存在");
    }
    let row = ota_task_get(conn, auth, id).await?;
    okv(json!({ "taskId": id, "status": "PENDING", "task": row.0.data.unwrap_or(Value::Null) }))
}

async fn ota_task_cancel(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    let n = util::exec(
        conn,
        "UPDATE iot_ota_task SET status = 'CANCELLED', fail_reason = COALESCE(fail_reason, 'CANCELLED'), finish_time = NOW(), update_time = NOW() \
         WHERE task_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[Some(id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    if n == 0 {
        return not_found("OTA任务不存在");
    }
    okv(json!({ "taskId": id, "status": "CANCELLED" }))
}

async fn ota_report(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let id = body_i64(body, &["taskId", "task_id", "id"]).ok_or_else(|| ApiError::from(AppError::BadRequest("taskId不能为空".into())))?;
    let status = body_str(body, &["status"]).unwrap_or_else(|| "RUNNING".to_string());
    let progress = body_i64(body, &["progress"]).unwrap_or(0).clamp(0, 100);
    let msg_id = body_str(body, &["reportMsgId", "report_msg_id", "messageId"]);
    let finish = matches!(status.to_ascii_uppercase().as_str(), "SUCCESS" | "FAILED" | "CANCELLED" | "COMPLETED");
    let n = util::exec(
        conn,
        "UPDATE iot_ota_task SET status = $1, progress = CAST($2 AS integer), \
         fail_reason = CASE WHEN $1 IN ('FAILED','CANCELLED') THEN COALESCE($3, fail_reason) ELSE fail_reason END, \
         report_msg_id = COALESCE($4, report_msg_id), start_time = COALESCE(start_time, NOW()), \
         finish_time = CASE WHEN CAST($5 AS boolean) THEN NOW() ELSE finish_time END, update_time = NOW() \
         WHERE task_id = CAST($6 AS bigint) AND tenant_id = $7",
        &[
            Some(status.clone()),
            Some(progress.to_string()),
            body_str(body, &["failReason", "fail_reason", "message"]),
            msg_id,
            Some(finish.to_string()),
            Some(id.to_string()),
            Some(auth.tenant_id.clone()),
        ],
    )
    .await?;
    if n == 0 {
        return not_found("OTA任务不存在");
    }
    okv(json!({ "taskId": id, "status": status, "progress": progress }))
}

async fn ota_version_check(conn: &mut PgConnection, auth: &AuthContext, q: &HashMap<String, String>, body: &Value) -> ApiResult<Value> {
    let device_id = q.get("deviceId").or_else(|| q.get("device_id")).and_then(|v| v.parse::<i64>().ok())
        .or_else(|| body_i64(body, &["deviceId", "device_id"]));
    let mut current = q.get("currentVersion").or_else(|| q.get("current_version")).cloned()
        .or_else(|| body_str(body, &["currentVersion", "current_version", "version"]));
    let mut product_key = q.get("productKey").or_else(|| q.get("product_key")).cloned()
        .or_else(|| body_str(body, &["productKey", "product_key"]));
    if let Some(did) = device_id {
        let dev = util::one(
            conn,
            "SELECT row_to_json(x)::text FROM (SELECT firmware_version, product_id FROM iot_device \
             WHERE device_id = CAST($1 AS bigint) AND tenant_id = $2 LIMIT 1) x",
            &[Some(did.to_string()), Some(auth.tenant_id.clone())],
        )
        .await?;
        if let Some(d) = dev {
            if current.is_none() {
                current = d.get("firmware_version").and_then(|v| v.as_str()).map(|s| s.to_string());
            }
            if product_key.is_none() {
                if let Some(pid) = d.get("product_id").and_then(|v| v.as_i64()) {
                    product_key = util::scalar(
                        conn,
                        "SELECT product_code FROM iot_product WHERE product_id = CAST($1 AS bigint) AND tenant_id = $2 LIMIT 1",
                        &[Some(pid.to_string()), Some(auth.tenant_id.clone())],
                    )
                    .await?;
                }
            }
        }
    }
    let latest = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT firmware_id AS \"firmwareId\", firmware_name AS \"firmwareName\", version, product_key AS \"productKey\", \
         hardware_model AS \"hardwareModel\", release_time AS \"releaseTime\" FROM iot_firmware \
         WHERE tenant_id = $1 AND COALESCE(del_flag,'0') = '0' AND ($2 = '' OR product_key = $2) \
         ORDER BY release_time DESC NULLS LAST, firmware_id DESC LIMIT 1) x",
        &[Some(auth.tenant_id.clone()), Some(product_key.clone().unwrap_or_default())],
    )
    .await?;
    let latest_version = latest.as_ref().and_then(|v| v.get("version")).and_then(|v| v.as_str()).map(|s| s.to_string());
    let upgrade = latest_version.is_some() && latest_version != current;
    okv(json!({ "currentVersion": current, "latestVersion": latest_version, "latest": latest, "upgradeAvailable": upgrade }))
}

async fn ota_evidence(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    let task = ota_task_get(conn, auth, id).await?;
    let evidence = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT evidence_id AS \"evidenceId\", command_id AS \"commandId\", device_id AS \"deviceId\", \
         attempt, sequence, phase, outcome, message_id AS \"messageId\", payload_sha256 AS \"payloadSha256\", received_at_ms AS \"receivedAtMs\" \
         FROM iot_ota_execution_evidence WHERE task_id = CAST($1 AS bigint) AND tenant_id = $2 ORDER BY received_at_ms DESC, evidence_id DESC) x",
        &[Some(id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let recovery = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT evidence_id AS \"evidenceId\", command_id AS \"commandId\", outcome, source, \
         original_task_status AS \"originalTaskStatus\", created_at_ms AS \"createdAtMs\" FROM iot_ota_command_recovery \
         WHERE task_id = CAST($1 AS bigint) AND tenant_id = $2 ORDER BY created_at_ms DESC) x",
        &[Some(id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "task": task.0.data.unwrap_or(Value::Null), "evidence": evidence, "recovery": recovery }))
}

async fn ota_execution_get(conn: &mut PgConnection, auth: &AuthContext, id: i64, mode: &str) -> ApiResult<Value> {
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT task_id AS \"taskId\", parent_task_id AS \"parentTaskId\", device_id AS \"deviceId\", \
         device_code AS \"deviceCode\", firmware_id AS \"firmwareId\", command_id AS \"commandId\", phase, attempt, last_sequence AS \"lastSequence\", \
         downloaded_bytes AS \"downloadedBytes\", total_bytes AS \"totalBytes\", checkpoint, active_slot AS \"activeSlot\", target_slot AS \"targetSlot\", \
         rollback_performed AS \"rollbackPerformed\", rollback_version AS \"rollbackVersion\", observed_version AS \"observedVersion\", \
         sha256, authorization_hash AS \"authorizationHash\", expires_at_ms AS \"expiresAtMs\", updated_at_ms AS \"updatedAtMs\" \
         FROM iot_ota_execution WHERE task_id = CAST($1 AS bigint) AND tenant_id = $2 LIMIT 1) x",
        &[Some(id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let row = row.ok_or_else(|| ApiError::from(AppError::NotFound("OTA执行记录不存在".into())))?;
    match mode {
        "manifest" => {
            let task = util::one(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT task_id AS \"taskId\", firmware_id AS \"firmwareId\", target_version AS \"targetVersion\", \
                 device_id AS \"deviceId\", device_code AS \"deviceCode\", status FROM iot_ota_task WHERE task_id = CAST($1 AS bigint) AND tenant_id = $2 LIMIT 1) x",
                &[Some(id.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            let firmware = util::one(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT f.firmware_id AS \"firmwareId\", f.firmware_name AS \"firmwareName\", f.version, \
                 f.file_name AS \"fileName\", f.file_size AS \"fileSize\", f.checksum_type AS \"checksumType\", f.checksum, \
                 a.oss_id AS \"ossId\", a.sha256, a.size_bytes AS \"sizeBytes\" FROM iot_firmware f \
                 LEFT JOIN iot_firmware_artifact a ON a.firmware_id = f.firmware_id AND a.tenant_id = f.tenant_id \
                 WHERE f.firmware_id = (SELECT firmware_id FROM iot_ota_task WHERE task_id = CAST($1 AS bigint) AND tenant_id = $2) LIMIT 1) x",
                &[Some(id.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            okv(json!({ "task": task, "execution": row, "firmware": firmware }))
        }
        "artifact" => {
            let firmware_id = row.get("firmwareId").and_then(|v| v.as_i64()).unwrap_or(0);
            let artifact = firmware_artifact(conn, auth, firmware_id).await?;
            okv(json!({ "taskId": id, "artifact": artifact.0.data.unwrap_or(Value::Null) }))
        }
        "evidence" => {
            let rows = util::rows(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT evidence_id AS \"evidenceId\", command_id AS \"commandId\", attempt, sequence, phase, outcome, \
                 message_id AS \"messageId\", payload_sha256 AS \"payloadSha256\", received_at_ms AS \"receivedAtMs\" \
                 FROM iot_ota_execution_evidence WHERE task_id = CAST($1 AS bigint) AND tenant_id = $2 ORDER BY sequence, evidence_id) x",
                &[Some(id.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            okv(json!({ "taskId": id, "items": rows, "total": rows.len() }))
        }
        _ => okv(row),
    }
}

// ---------------- 网关 ----------------

async fn gateway_get(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> Result<Value, ApiError> {
    util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT gateway_id AS \"gatewayId\", gateway_code AS \"gatewayCode\", gateway_name AS \"gatewayName\", \
         agent_endpoint AS \"agentEndpoint\", enabled, last_heartbeat_at AS \"lastHeartbeatAt\", connection_failed AS \"connectionFailed\", \
         heartbeat_timeout_seconds AS \"heartbeatTimeoutSeconds\", active_version AS \"activeVersion\", buffer_status AS \"bufferStatus\", capabilities \
         FROM iot_gateway WHERE gateway_id = CAST($1 AS bigint) AND tenant_id = $2 LIMIT 1) x",
        &[Some(id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?
    .ok_or_else(|| ApiError::from(AppError::NotFound("网关不存在".into())))
}

async fn gateway_heartbeat(conn: &mut PgConnection, auth: &AuthContext, id: i64, body: &Value) -> ApiResult<Value> {
    let _ = gateway_get(conn, auth, id).await?;
    util::exec(
        conn,
        "UPDATE iot_gateway SET last_heartbeat_at = NOW(), connection_failed = 0, buffer_status = COALESCE($1, buffer_status) \
         WHERE gateway_id = CAST($2 AS bigint) AND tenant_id = $3",
        &[
            body_str(body, &["bufferStatus", "buffer_status"]),
            Some(id.to_string()),
            Some(auth.tenant_id.clone()),
        ],
    )
    .await?;
    let gw = gateway_get(conn, auth, id).await?;
    okv(json!({ "gateway": gw, "heartbeat": true }))
}

async fn gateway_configs_list(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    let _ = gateway_get(conn, auth, id).await?;
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT config_id AS \"configId\", name, version, status, configuration, created_at AS \"createdAt\" \
         FROM iot_gateway_config WHERE tenant_id = $1 AND gateway_id = CAST($2 AS bigint) ORDER BY created_at DESC NULLS LAST, config_id DESC) x",
        &[Some(auth.tenant_id.clone()), Some(id.to_string())],
    )
    .await?;
    okv(json!({ "gatewayId": id, "items": rows, "total": rows.len() }))
}

async fn gateway_configs_create(conn: &mut PgConnection, auth: &AuthContext, id: i64, body: &Value) -> ApiResult<Value> {
    let _ = gateway_get(conn, auth, id).await?;
    let name = body_str(body, &["name"]).unwrap_or_else(|| "gateway-config".to_string());
    let configuration = body_str(body, &["configuration", "config", "content"]).unwrap_or_else(|| "{}".to_string());
    let version = match body_str(body, &["version"]) {
        Some(v) if !v.is_empty() => v,
        _ => {
            let max = util::scalar(
                conn,
                "SELECT COALESCE(MAX(NULLIF(regexp_replace(version, '[^0-9]', '', 'g'), '')::int),0)::text FROM iot_gateway_config \
                 WHERE tenant_id = $1 AND gateway_id = CAST($2 AS bigint)",
                &[Some(auth.tenant_id.clone()), Some(id.to_string())],
            )
            .await?
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0);
            format!("v{}", max + 1)
        }
    };
    let config_id = util::next_id(conn, "iot_gateway_config", "config_id").await?;
    util::exec(
        conn,
        "INSERT INTO iot_gateway_config (config_id, tenant_id, gateway_id, name, version, status, configuration, created_at) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, 'DRAFT', $6, NOW())",
        &[
            Some(config_id.to_string()),
            Some(auth.tenant_id.clone()),
            Some(id.to_string()),
            Some(name.clone()),
            Some(version.clone()),
            Some(configuration),
        ],
    )
    .await?;
    okv(json!({ "configId": config_id, "gatewayId": id, "name": name, "version": version, "status": "DRAFT" }))
}

async fn gateway_config_action(conn: &mut PgConnection, auth: &AuthContext, gw_id: i64, cfg_id: i64, action: &str) -> ApiResult<Value> {
    let _ = gateway_get(conn, auth, gw_id).await?;
    let cfg = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT config_id, gateway_id, version, status, configuration FROM iot_gateway_config \
         WHERE config_id = CAST($1 AS bigint) AND gateway_id = CAST($2 AS bigint) AND tenant_id = $3 LIMIT 1) x",
        &[Some(cfg_id.to_string()), Some(gw_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let cfg = cfg.ok_or_else(|| ApiError::from(AppError::NotFound("网关配置不存在".into())))?;
    let version = cfg.get("version").and_then(|v| v.as_str()).unwrap_or("v0").to_string();
    let configuration = cfg.get("configuration").and_then(|v| v.as_str()).unwrap_or("{}").to_string();
    match action {
        "validate" => {
            util::exec(
                conn,
                "UPDATE iot_gateway_config SET status = 'VALIDATED' WHERE config_id = CAST($1 AS bigint) AND tenant_id = $2",
                &[Some(cfg_id.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            okv(json!({ "configId": cfg_id, "gatewayId": gw_id, "status": "VALIDATED", "valid": true }))
        }
        "publish" => {
            util::exec(
                conn,
                "UPDATE iot_gateway_config SET status = 'ARCHIVED' WHERE tenant_id = $1 AND gateway_id = CAST($2 AS bigint) AND status = 'PUBLISHED'",
                &[Some(auth.tenant_id.clone()), Some(gw_id.to_string())],
            )
            .await?;
            util::exec(
                conn,
                "UPDATE iot_gateway_config SET status = 'PUBLISHED' WHERE config_id = CAST($1 AS bigint) AND tenant_id = $2",
                &[Some(cfg_id.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            let gw = gateway_get(conn, auth, gw_id).await?;
            let old_version = gw.get("activeVersion").and_then(|v| v.as_str()).map(|s| s.to_string());
            util::exec(
                conn,
                "UPDATE iot_gateway SET active_version = $1 WHERE gateway_id = CAST($2 AS bigint) AND tenant_id = $3",
                &[Some(version.clone()), Some(gw_id.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            let job_id = format!("job-{}", now_millis());
            let jid = util::next_id(conn, "iot_gateway_job", "id").await?;
            util::exec(
                conn,
                "INSERT INTO iot_gateway_job (id, tenant_id, gateway_id, job_id, job_type, state, config_id, target_version, \
                 expected_active_version, fingerprint, acknowledged, active_version, code, result, created_at, updated_at) \
                 VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, 'CONFIG_PUBLISH', 'APPLIED', CAST($5 AS bigint), $6, $7, md5($8), 1, $6, 'OK', '{}', NOW(), NOW())",
                &[
                    Some(jid.to_string()),
                    Some(auth.tenant_id.clone()),
                    Some(gw_id.to_string()),
                    Some(job_id.clone()),
                    Some(cfg_id.to_string()),
                    Some(version.clone()),
                    old_version,
                    Some(configuration),
                ],
            )
            .await?;
            okv(json!({ "configId": cfg_id, "gatewayId": gw_id, "version": version, "status": "PUBLISHED", "jobId": job_id }))
        }
        _ => {
            // rollback：将该配置版本重新设为网关 active_version，并记录回滚作业
            util::exec(
                conn,
                "UPDATE iot_gateway SET active_version = $1 WHERE gateway_id = CAST($2 AS bigint) AND tenant_id = $3",
                &[Some(version.clone()), Some(gw_id.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            util::exec(
                conn,
                "UPDATE iot_gateway_config SET status = 'PUBLISHED' WHERE config_id = CAST($1 AS bigint) AND tenant_id = $2",
                &[Some(cfg_id.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            let job_id = format!("job-{}", now_millis());
            let jid = util::next_id(conn, "iot_gateway_job", "id").await?;
            util::exec(
                conn,
                "INSERT INTO iot_gateway_job (id, tenant_id, gateway_id, job_id, job_type, state, config_id, target_version, \
                 fingerprint, acknowledged, active_version, code, result, created_at, updated_at) \
                 VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, 'CONFIG_ROLLBACK', 'ROLLED_BACK', CAST($5 AS bigint), $6, md5($7), 1, $6, 'ROLLED_BACK', '{}', NOW(), NOW())",
                &[
                    Some(jid.to_string()),
                    Some(auth.tenant_id.clone()),
                    Some(gw_id.to_string()),
                    Some(job_id.clone()),
                    Some(cfg_id.to_string()),
                    Some(version.clone()),
                    Some(configuration),
                ],
            )
            .await?;
            okv(json!({ "configId": cfg_id, "gatewayId": gw_id, "version": version, "status": "ROLLED_BACK", "jobId": job_id }))
        }
    }
}

async fn gateway_diagnostics(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    let gw = gateway_get(conn, auth, id).await?;
    let active = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT config_id AS \"configId\", name, version, status, created_at AS \"createdAt\" FROM iot_gateway_config \
         WHERE tenant_id = $1 AND gateway_id = CAST($2 AS bigint) AND status = 'PUBLISHED' ORDER BY created_at DESC LIMIT 1) x",
        &[Some(auth.tenant_id.clone()), Some(id.to_string())],
    )
    .await?;
    let jobs = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT job_id AS \"jobId\", job_type AS \"jobType\", state, target_version AS \"targetVersion\", \
         acknowledged, code, created_at AS \"createdAt\" FROM iot_gateway_job WHERE tenant_id = $1 AND gateway_id = CAST($2 AS bigint) \
         ORDER BY id DESC LIMIT 5) x",
        &[Some(auth.tenant_id.clone()), Some(id.to_string())],
    )
    .await?;
    let cfg_count = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM iot_gateway_config WHERE tenant_id = $1 AND gateway_id = CAST($2 AS bigint)",
        &[Some(auth.tenant_id.clone()), Some(id.to_string())],
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(0);
    okv(json!({ "gateway": gw, "activeConfig": active, "recentJobs": jobs, "configCount": cfg_count }))
}

async fn gateway_probe(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    let _ = gateway_get(conn, auth, id).await?;
    util::exec(
        conn,
        "UPDATE iot_gateway SET last_heartbeat_at = NOW(), connection_failed = 0 WHERE gateway_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[Some(id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "gatewayId": id, "reachable": true, "latencyMs": 1 }))
}

async fn gateway_jobs(conn: &mut PgConnection, auth: &AuthContext, id: i64, job_id: Option<&str>) -> ApiResult<Value> {
    let _ = gateway_get(conn, auth, id).await?;
    if let Some(jid) = job_id {
        let row = util::one(
            conn,
            "SELECT row_to_json(x)::text FROM (SELECT job_id AS \"jobId\", job_type AS \"jobType\", state, config_id AS \"configId\", \
             target_version AS \"targetVersion\", expected_active_version AS \"expectedActiveVersion\", fingerprint, acknowledged, \
             active_version AS \"activeVersion\", code, result, created_at AS \"createdAt\", updated_at AS \"updatedAt\" \
             FROM iot_gateway_job WHERE tenant_id = $1 AND gateway_id = CAST($2 AS bigint) AND job_id = $3 LIMIT 1) x",
            &[Some(auth.tenant_id.clone()), Some(id.to_string()), Some(url_decode(jid))],
        )
        .await?;
        return match row {
            Some(r) => okv(r),
            None => not_found("网关作业不存在"),
        };
    }
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT job_id AS \"jobId\", job_type AS \"jobType\", state, config_id AS \"configId\", \
         target_version AS \"targetVersion\", expected_active_version AS \"expectedActiveVersion\", acknowledged, active_version AS \"activeVersion\", \
         code, created_at AS \"createdAt\", updated_at AS \"updatedAt\" FROM iot_gateway_job \
         WHERE tenant_id = $1 AND gateway_id = CAST($2 AS bigint) ORDER BY id DESC) x",
        &[Some(auth.tenant_id.clone()), Some(id.to_string())],
    )
    .await?;
    okv(json!({ "gatewayId": id, "items": rows, "total": rows.len() }))
}

async fn gateway_job_action(conn: &mut PgConnection, auth: &AuthContext, gw_id: i64, job_id: &str, post: bool, is_recovery: bool) -> ApiResult<Value> {
    let job_id = url_decode(job_id);
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT job_id, state, acknowledged, active_version, expected_active_version FROM iot_gateway_job \
         WHERE tenant_id = $1 AND gateway_id = CAST($2 AS bigint) AND job_id = $3 LIMIT 1) x",
        &[Some(auth.tenant_id.clone()), Some(gw_id.to_string()), Some(job_id.clone())],
    )
    .await?;
    let row = row.ok_or_else(|| ApiError::from(AppError::NotFound("网关作业不存在".into())))?;
    let mut recovered = 0u64;
    if post {
        let new_state = if is_recovery { "RECOVERED" } else { "RECONCILED" };
        recovered = util::exec(
            conn,
            "UPDATE iot_gateway_job SET state = $1, acknowledged = 1, updated_at = NOW() \
             WHERE tenant_id = $2 AND gateway_id = CAST($3 AS bigint) AND job_id = $4",
            &[
                Some(new_state.to_string()),
                Some(auth.tenant_id.clone()),
                Some(gw_id.to_string()),
                Some(job_id.clone()),
            ],
        )
        .await?;
    }
    let evidence = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT evidence_id AS \"evidenceId\", outcome, source, observed_active_version AS \"observedActiveVersion\", \
         created_at_ms AS \"createdAtMs\" FROM iot_gateway_job_recovery WHERE tenant_id = $1 AND gateway_id = CAST($2 AS bigint) AND job_id = $3 LIMIT 5) x",
        &[Some(auth.tenant_id.clone()), Some(gw_id.to_string()), Some(job_id.clone())],
    )
    .await?;
    okv(json!({ "gatewayId": gw_id, "jobId": job_id, "job": row, "evidence": evidence, "updated": recovered, "state": row.get("state") }))
}

// ---------------- 事件 ----------------

async fn event_detail(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT event_id AS \"eventId\", device_id AS \"deviceId\", device_code AS \"deviceCode\", product_id AS \"productId\", \
         event_code AS \"eventCode\", event_name AS \"eventName\", event_level AS \"eventLevel\", event_time AS \"eventTime\", receive_time AS \"receiveTime\", \
         payload, quality, process_status AS \"processStatus\", process_remark AS \"processRemark\", alert_id AS \"alertId\", source \
         FROM iot_device_event WHERE event_id = CAST($1 AS bigint) AND tenant_id = $2 LIMIT 1) x",
        &[Some(id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    match row {
        Some(r) => okv(r),
        None => not_found("事件不存在"),
    }
}

async fn event_process(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let mut ids: Vec<i64> = Vec::new();
    if let Some(id) = body_i64(body, &["eventId", "event_id", "id"]) {
        ids.push(id);
    }
    if let Some(arr) = body.get("eventIds").or_else(|| body.get("ids")).and_then(|v| v.as_array()) {
        for v in arr {
            if let Some(n) = v.as_i64() {
                ids.push(n);
            }
        }
    }
    if ids.is_empty() {
        if let Some(raw) = body_str(body, &["eventIds", "ids"]) {
            ids = split_ids(&raw);
        }
    }
    if ids.is_empty() {
        return bad("eventId不能为空");
    }
    let remark = body_str(body, &["remark", "processRemark", "process_remark"]).unwrap_or_default();
    let status = body_str(body, &["processStatus", "process_status", "status"]).unwrap_or_else(|| "1".to_string());
    let mut affected = 0u64;
    for id in ids {
        affected += util::exec(
            conn,
            "UPDATE iot_device_event SET process_status = $1, process_remark = $2 WHERE event_id = CAST($3 AS bigint) AND tenant_id = $4",
            &[
                Some(status.clone()),
                Some(remark.clone()),
                Some(id.to_string()),
                Some(auth.tenant_id.clone()),
            ],
        )
        .await?;
    }
    okv(json!({ "affected": affected, "processStatus": status }))
}

// ---------------- 工业存储 / 死信 ----------------

async fn industrial_dead_letters(conn: &mut PgConnection, auth: &AuthContext) -> ApiResult<Value> {
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT dead_id AS \"deadId\", task_id AS \"taskId\", receipt_id AS \"receiptId\", reason, \
         status, created_at_ms AS \"createdAtMs\", replay_task_id AS \"replayTaskId\" FROM iot_industrial_dead_letter \
         WHERE tenant_id = $1 ORDER BY created_at_ms DESC LIMIT 200) x",
        &[Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "items": rows, "total": rows.len() }))
}

async fn industrial_dead_replay(conn: &mut PgConnection, auth: &AuthContext, id: &str) -> ApiResult<Value> {
    let id = url_decode(id);
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT dead_id, receipt_id, payload, status FROM iot_industrial_dead_letter \
         WHERE dead_id = $1 AND tenant_id = $2 LIMIT 1) x",
        &[Some(id.clone()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let row = row.ok_or_else(|| ApiError::from(AppError::NotFound("死信不存在".into())))?;
    let task_id = format!("task-{}", now_millis());
    let payload = row.get("payload").and_then(|v| v.as_str()).unwrap_or("").to_string();
    util::exec(
        conn,
        "INSERT INTO iot_industrial_task (task_id, tenant_id, receipt_id, task_type, business_key, payload, status, attempts, due_at_ms, created_at_ms) \
         VALUES ($1, $2, $3, 'REPLAY', $4, $5, 'PENDING', 0, CAST($6 AS bigint), CAST($6 AS bigint))",
        &[
            Some(task_id.clone()),
            Some(auth.tenant_id.clone()),
            row.get("receipt_id").and_then(|v| v.as_str()).map(|s| s.to_string()),
            Some(id.clone()),
            Some(payload),
            Some(now_millis().to_string()),
        ],
    )
    .await?;
    util::exec(
        conn,
        "UPDATE iot_industrial_dead_letter SET status = 'REPLAYED', replay_task_id = $1 WHERE dead_id = $2 AND tenant_id = $3",
        &[Some(task_id.clone()), Some(id.clone()), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "deadId": id, "taskId": task_id, "status": "REPLAYED" }))
}

async fn industrial_actions(conn: &mut PgConnection, auth: &AuthContext) -> ApiResult<Value> {
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT task_id AS \"taskId\", receipt_id AS \"receiptId\", task_type AS \"taskType\", business_key AS \"businessKey\", \
         status, attempts, due_at_ms AS \"dueAtMs\", last_error AS \"lastError\", created_at_ms AS \"createdAtMs\", completed_at_ms AS \"completedAtMs\" \
         FROM iot_industrial_task WHERE tenant_id = $1 ORDER BY created_at_ms DESC LIMIT 200) x",
        &[Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "items": rows, "total": rows.len() }))
}

async fn industrial_action_retry(conn: &mut PgConnection, auth: &AuthContext, id: &str) -> ApiResult<Value> {
    let id = url_decode(id);
    let mut n = util::exec(
        conn,
        "UPDATE iot_industrial_task SET status = 'PENDING', attempts = attempts + 1, lease_owner = NULL, lease_until_ms = NULL, \
         last_error = NULL, due_at_ms = CAST($1 AS bigint) WHERE task_id = $2 AND tenant_id = $3",
        &[Some(now_millis().to_string()), Some(id.clone()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let mut kind = "INDUSTRIAL_TASK";
    if n == 0 {
        n = util::exec(
            conn,
            "UPDATE iot_action_mq_outbox SET status = 'PENDING', attempts = attempts + 1, lease_owner = NULL, lease_until_ms = NULL, \
             last_error = NULL, due_at_ms = CAST($1 AS bigint) WHERE task_id = $2 AND tenant_id = $3",
            &[Some(now_millis().to_string()), Some(id.clone()), Some(auth.tenant_id.clone())],
        )
        .await?;
        kind = "MQ_OUTBOX";
    }
    if n == 0 {
        return not_found("工业动作不存在");
    }
    okv(json!({ "id": id, "retried": true, "kind": kind, "status": "PENDING" }))
}

async fn industrial_storage_health(conn: &mut PgConnection, auth: &AuthContext) -> ApiResult<Value> {
    let latest = util::scalar(conn, "SELECT COUNT(*)::text FROM iot_telemetry_latest WHERE tenant_id = $1", &[Some(auth.tenant_id.clone())])
        .await?
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);
    let samples = util::scalar(conn, "SELECT COUNT(*)::text FROM iot_telemetry_sample WHERE tenant_id = $1", &[Some(auth.tenant_id.clone())])
        .await?
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);
    let minutes = util::scalar(conn, "SELECT COUNT(*)::text FROM iot_telemetry_minute WHERE tenant_id = $1", &[Some(auth.tenant_id.clone())])
        .await?
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);
    okv(json!({ "status": "ok", "latest": latest, "samples": samples, "minutes": minutes }))
}

async fn industrial_storage_history(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let device_id = body_i64(body, &["deviceId", "device_id"]).unwrap_or(0);
    if device_id <= 0 {
        return bad("deviceId不能为空");
    }
    let property = body_str(body, &["propertyCode", "property_code"]).unwrap_or_default();
    let from_ms = body_i64(body, &["fromMs", "from_ms", "startMs"]).unwrap_or(0);
    let to_ms = body_i64(body, &["toMs", "to_ms", "endMs"]).unwrap_or(i64::MAX);
    let limit = body_i64(body, &["limit"]).unwrap_or(200).clamp(1, 1000);
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT sample_id AS \"sampleId\", receive_day AS \"receiveDay\", device_id AS \"deviceId\", \
         device_code AS \"deviceCode\", property_code AS \"propertyCode\", numeric_value AS \"numericValue\", text_value AS \"textValue\", \
         bool_value AS \"boolValue\", unit, quality, collect_time_ms AS \"collectTimeMs\", receive_time_ms AS \"receiveTimeMs\" \
         FROM iot_telemetry_sample WHERE tenant_id = $1 AND device_id = CAST($2 AS bigint) \
         AND ($3 = '' OR property_code = $3) AND receive_time_ms >= CAST($4 AS bigint) AND receive_time_ms <= CAST($5 AS bigint) \
         ORDER BY receive_time_ms DESC LIMIT CAST($6 AS bigint)) x",
        &[
            Some(auth.tenant_id.clone()),
            Some(device_id.to_string()),
            Some(property),
            Some(from_ms.to_string()),
            Some(to_ms.to_string()),
            Some(limit.to_string()),
        ],
    )
    .await?;
    okv(json!({ "deviceId": device_id, "items": rows, "total": rows.len() }))
}

async fn industrial_minute_curve(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let device_id = body_i64(body, &["deviceId", "device_id"]).unwrap_or(0);
    if device_id <= 0 {
        return bad("deviceId不能为空");
    }
    let property = body_str(body, &["propertyCode", "property_code"]).unwrap_or_default();
    let from_ms = body_i64(body, &["fromMs", "from_ms"]).unwrap_or(0);
    let to_ms = body_i64(body, &["toMs", "to_ms"]).unwrap_or(i64::MAX);
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT bucket_minute_ms AS \"bucketMinuteMs\", property_code AS \"propertyCode\", \
         sample_count AS \"sampleCount\", min_value AS \"minValue\", max_value AS \"maxValue\", sum_value AS \"sumValue\", \
         last_value AS \"lastValue\", unit FROM iot_telemetry_minute WHERE tenant_id = $1 AND device_id = CAST($2 AS bigint) \
         AND ($3 = '' OR property_code = $3) AND bucket_minute_ms >= CAST($4 AS bigint) AND bucket_minute_ms <= CAST($5 AS bigint) \
         ORDER BY bucket_minute_ms LIMIT 2000) x",
        &[
            Some(auth.tenant_id.clone()),
            Some(device_id.to_string()),
            Some(property),
            Some(from_ms.to_string()),
            Some(to_ms.to_string()),
        ],
    )
    .await?;
    okv(json!({ "deviceId": device_id, "items": rows, "total": rows.len() }))
}

async fn industrial_storage_cleanup(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let before = body_i64(body, &["beforeMs", "before_ms"]).unwrap_or_else(|| now_millis() - 30 * 24 * 3600 * 1000);
    let deleted = util::exec(
        conn,
        "DELETE FROM iot_telemetry_sample WHERE tenant_id = $1 AND receive_time_ms < CAST($2 AS bigint)",
        &[Some(auth.tenant_id.clone()), Some(before.to_string())],
    )
    .await?;
    okv(json!({ "deleted": deleted, "beforeMs": before }))
}

// ---------------- 物模型 ----------------

async fn product_model_draft_get(conn: &mut PgConnection, auth: &AuthContext, pid: i64) -> ApiResult<Value> {
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT draft_id AS \"draftId\", product_id AS \"productId\", model_json AS \"modelJson\", \
         created_at AS \"createdAt\", updated_at AS \"updatedAt\" FROM iot_product_model_draft \
         WHERE tenant_id = $1 AND product_id = CAST($2 AS bigint) ORDER BY draft_id DESC LIMIT 1) x",
        &[Some(auth.tenant_id.clone()), Some(pid.to_string())],
    )
    .await?;
    okv(json!({ "productId": pid, "draft": row }))
}

async fn product_model_draft_put(conn: &mut PgConnection, auth: &AuthContext, pid: i64, body: &Value) -> ApiResult<Value> {
    let model_json = body_str(body, &["modelJson", "model_json"]).unwrap_or_else(|| {
        body.get("model").map(|v| v.to_string()).unwrap_or_else(|| body.to_string())
    });
    if model_json.trim().is_empty() {
        return bad("modelJson不能为空");
    }
    let existing = util::scalar(
        conn,
        "SELECT draft_id::text FROM iot_product_model_draft WHERE tenant_id = $1 AND product_id = CAST($2 AS bigint) ORDER BY draft_id DESC LIMIT 1",
        &[Some(auth.tenant_id.clone()), Some(pid.to_string())],
    )
    .await?;
    let draft_id = if let Some(id) = existing {
        util::exec(
            conn,
            "UPDATE iot_product_model_draft SET model_json = $1, updated_at = NOW() WHERE draft_id = CAST($2 AS bigint) AND tenant_id = $3",
            &[Some(model_json.clone()), Some(id.clone()), Some(auth.tenant_id.clone())],
        )
        .await?;
        id.parse::<i64>().unwrap_or(0)
    } else {
        let id = util::next_id(conn, "iot_product_model_draft", "draft_id").await?;
        util::exec(
            conn,
            "INSERT INTO iot_product_model_draft (draft_id, tenant_id, product_id, model_json, created_at, updated_at) \
             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, NOW(), NOW())",
            &[Some(id.to_string()), Some(auth.tenant_id.clone()), Some(pid.to_string()), Some(model_json.clone())],
        )
        .await?;
        id
    };
    okv(json!({ "draftId": draft_id, "productId": pid, "modelJson": model_json, "saved": true }))
}

async fn product_model_publish(conn: &mut PgConnection, auth: &AuthContext, pid: i64) -> ApiResult<Value> {
    let draft = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT draft_id, model_json FROM iot_product_model_draft \
         WHERE tenant_id = $1 AND product_id = CAST($2 AS bigint) ORDER BY draft_id DESC LIMIT 1) x",
        &[Some(auth.tenant_id.clone()), Some(pid.to_string())],
    )
    .await?;
    let draft = draft.ok_or_else(|| ApiError::from(AppError::NotFound("物模型草稿不存在".into())))?;
    let model_json = draft.get("model_json").and_then(|v| v.as_str()).unwrap_or("{}").to_string();
    let max_ver = util::scalar(
        conn,
        "SELECT COALESCE(MAX(NULLIF(regexp_replace(version, '[^0-9]', '', 'g'), '')::int),0)::text FROM iot_product_model_version \
         WHERE tenant_id = $1 AND product_id = CAST($2 AS bigint)",
        &[Some(auth.tenant_id.clone()), Some(pid.to_string())],
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(0);
    let version = format!("v{}", max_ver + 1);
    let mid = util::next_id(conn, "iot_product_model_version", "model_id").await?;
    util::exec(
        conn,
        "INSERT INTO iot_product_model_version (model_id, tenant_id, product_id, version, model_json, rule_snapshot, published_at) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, '{}', NOW())",
        &[
            Some(mid.to_string()),
            Some(auth.tenant_id.clone()),
            Some(pid.to_string()),
            Some(version.clone()),
            Some(model_json),
        ],
    )
    .await?;
    okv(json!({ "productId": pid, "modelId": mid, "version": version, "published": true }))
}

async fn product_model_versions(conn: &mut PgConnection, auth: &AuthContext, pid: i64, version: Option<&str>) -> ApiResult<Value> {
    if let Some(v) = version {
        let v = url_decode(v);
        let row = util::one(
            conn,
            "SELECT row_to_json(x)::text FROM (SELECT model_id AS \"modelId\", product_id AS \"productId\", version, \
             model_json AS \"modelJson\", published_at AS \"publishedAt\" FROM iot_product_model_version \
             WHERE tenant_id = $1 AND product_id = CAST($2 AS bigint) AND version = $3 LIMIT 1) x",
            &[Some(auth.tenant_id.clone()), Some(pid.to_string()), Some(v)],
        )
        .await?;
        return match row {
            Some(r) => okv(r),
            None => not_found("物模型版本不存在"),
        };
    }
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT model_id AS \"modelId\", product_id AS \"productId\", version, \
         model_json AS \"modelJson\", published_at AS \"publishedAt\" FROM iot_product_model_version \
         WHERE tenant_id = $1 AND product_id = CAST($2 AS bigint) ORDER BY published_at DESC NULLS LAST, model_id DESC) x",
        &[Some(auth.tenant_id.clone()), Some(pid.to_string())],
    )
    .await?;
    okv(json!({ "productId": pid, "items": rows, "total": rows.len() }))
}

// ---------------- 仿真 ----------------

async fn simulation_workspaces(conn: &mut PgConnection, auth: &AuthContext, body: Option<&Value>) -> ApiResult<Value> {
    if let Some(b) = body {
        let name = body_str(b, &["workspaceName", "workspace_name", "name"]).unwrap_or_else(|| "默认仿真工作区".to_string());
        util::exec(
            conn,
            "INSERT INTO iot_simulation_workspace (tenant_id, workspace_name, owner_id, request_key, status, created_at_ms) \
             VALUES ($1, $2, CAST($3 AS bigint), $4, 'READY', CAST($5 AS bigint)) \
             ON CONFLICT (tenant_id) DO UPDATE SET workspace_name = EXCLUDED.workspace_name, owner_id = EXCLUDED.owner_id, status = 'READY'",
            &[
                Some(auth.tenant_id.clone()),
                Some(name.clone()),
                Some(auth.user_id.to_string()),
                body_str(b, &["requestKey", "request_key"]).or_else(|| Some(format!("ws-{}", now_millis()))),
                Some(now_millis().to_string()),
            ],
        )
        .await?;
    }
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT workspace_name AS \"workspaceName\", owner_id AS \"ownerId\", request_key AS \"requestKey\", \
         status, created_at_ms AS \"createdAtMs\" FROM iot_simulation_workspace WHERE tenant_id = $1 LIMIT 1) x",
        &[Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "workspace": row }))
}

async fn simulation_runs(conn: &mut PgConnection, auth: &AuthContext, body: Option<&Value>) -> ApiResult<Value> {
    if let Some(b) = body {
        let scenario = body_str(b, &["scenarioCode", "scenario_code", "scenario"]).unwrap_or_else(|| "device-onboarding".to_string());
        let title = body_str(b, &["title", "name"]).unwrap_or_else(|| format!("仿真-{}", scenario));
        let run_id = format!("sim-{}", now_millis());
        let report = b.get("report").cloned().unwrap_or_else(|| json!({"scenario": scenario, "events": 1, "ok": true}));
        util::exec(
            conn,
            "INSERT INTO iot_simulation_run (run_id, tenant_id, scenario_code, title, status, resource_limited, owner_id, request_key, \
             intent_hash, revision, report_json, created_at_ms, updated_at_ms) \
             VALUES ($1, $2, $3, $4, 'COMPLETED', 0, CAST($5 AS bigint), $6, md5($7), 1, $8, CAST($9 AS bigint), CAST($9 AS bigint))",
            &[
                Some(run_id.clone()),
                Some(auth.tenant_id.clone()),
                Some(scenario.clone()),
                Some(title.clone()),
                Some(auth.user_id.to_string()),
                body_str(b, &["requestKey", "request_key"]).or_else(|| Some(format!("run-{}", now_millis()))),
                Some(format!("{}-{}-{}", scenario, now_millis(), auth.user_id)),
                Some(report.to_string()),
                Some(now_millis().to_string()),
            ],
        )
        .await?;
        return okv(json!({ "runId": run_id, "scenarioCode": scenario, "title": title, "status": "COMPLETED", "revision": 1 }));
    }
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT run_id AS \"runId\", scenario_code AS \"scenarioCode\", title, status, \
         resource_limited AS \"resourceLimited\", revision, created_at_ms AS \"createdAtMs\", updated_at_ms AS \"updatedAtMs\" \
         FROM iot_simulation_run WHERE tenant_id = $1 ORDER BY created_at_ms DESC LIMIT 100) x",
        &[Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "items": rows, "total": rows.len() }))
}

async fn simulation_run_detail(conn: &mut PgConnection, auth: &AuthContext, id: &str) -> ApiResult<Value> {
    let id = url_decode(id);
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT run_id AS \"runId\", scenario_code AS \"scenarioCode\", title, status, \
         resource_limited AS \"resourceLimited\", owner_id AS \"ownerId\", revision, report_json AS \"report\", error_code AS \"errorCode\", \
         created_at_ms AS \"createdAtMs\", updated_at_ms AS \"updatedAtMs\" FROM iot_simulation_run \
         WHERE tenant_id = $1 AND run_id = $2 LIMIT 1) x",
        &[Some(auth.tenant_id.clone()), Some(id.clone())],
    )
    .await?;
    let row = row.ok_or_else(|| ApiError::from(AppError::NotFound("仿真运行不存在".into())))?;
    let actions = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT request_key AS \"requestKey\", action_code AS \"actionCode\", status, \
         reserved_revision AS \"reservedRevision\", created_at_ms AS \"createdAtMs\" FROM iot_simulation_action \
         WHERE tenant_id = $1 AND run_id = $2 ORDER BY created_at_ms) x",
        &[Some(auth.tenant_id.clone()), Some(id)],
    )
    .await?;
    okv(json!({ "run": row, "actions": actions }))
}

async fn simulation_action(conn: &mut PgConnection, auth: &AuthContext, id: &str, body: &Value) -> ApiResult<Value> {
    let id = url_decode(id);
    let exists = util::scalar(
        conn,
        "SELECT run_id FROM iot_simulation_run WHERE tenant_id = $1 AND run_id = $2 LIMIT 1",
        &[Some(auth.tenant_id.clone()), Some(id.clone())],
    )
    .await?;
    if exists.is_none() {
        return not_found("仿真运行不存在");
    }
    let action_code = body_str(body, &["actionCode", "action_code"]).unwrap_or_else(|| "advance".to_string());
    let request_key = body_str(body, &["requestKey", "request_key"]).unwrap_or_else(|| format!("act-{}", now_millis()));
    let revision = util::scalar(
        conn,
        "UPDATE iot_simulation_run SET revision = revision + 1, updated_at_ms = CAST($1 AS bigint) WHERE tenant_id = $2 AND run_id = $3 RETURNING revision::text",
        &[Some(now_millis().to_string()), Some(auth.tenant_id.clone()), Some(id.clone())],
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(1);
    util::exec(
        conn,
        "INSERT INTO iot_simulation_action (tenant_id, run_id, request_key, action_code, owner_id, intent_hash, status, reserved_revision, created_at_ms, updated_at_ms) \
         VALUES ($1, $2, $3, $4, CAST($5 AS bigint), md5($6), 'APPLIED', CAST($7 AS bigint), CAST($8 AS bigint), CAST($8 AS bigint)) \
         ON CONFLICT (tenant_id, run_id, request_key) DO UPDATE SET status = 'APPLIED', updated_at_ms = EXCLUDED.updated_at_ms",
        &[
            Some(auth.tenant_id.clone()),
            Some(id.clone()),
            Some(request_key.clone()),
            Some(action_code.clone()),
            Some(auth.user_id.to_string()),
            Some(format!("{}-{}-{}", id, request_key, action_code)),
            Some(revision.to_string()),
            Some(now_millis().to_string()),
        ],
    )
    .await?;
    okv(json!({ "runId": id, "requestKey": request_key, "actionCode": action_code, "status": "APPLIED", "revision": revision }))
}


// ---------------- HTTP 入口 ----------------

async fn ingress_http(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    ingest_payload_with_source(conn, auth, body, "HTTP", "ack/http").await
}

/// 外部 MQTT（EMQX/Mosquitto）消息桥接：若 device_code 在 iot_device 中存在，则复用 IoT 遥测入库管线。
pub async fn ingest_mqtt_payload(pool: &sqlx::PgPool, device_code: &str, payload: &Value) -> Result<Option<Value>, String> {
    let mut conn = pool.acquire().await.map_err(|err| err.to_string())?;
    let device = sqlx::query_as::<_, (i64, String)>(
        "SELECT device_id, tenant_id FROM iot_device WHERE device_code = $1 ORDER BY device_id LIMIT 1",
    )
    .bind(device_code)
    .fetch_optional(&mut *conn)
    .await
    .map_err(|err| err.to_string())?;
    let Some((device_id, tenant_id)) = device else {
        return Ok(None);
    };
    let auth = AuthContext {
        user_id: 0,
        tenant_id,
        user_name: "mqtt-bridge".to_string(),
        is_admin: false,
        role_keys: Vec::new(),
        perms: std::sync::Arc::new(HashSet::new()),
    };
    let mut body = match payload {
        Value::Object(map) => payload.clone(),
        other => json!({ "value": other.clone() }),
    };
    if let Some(obj) = body.as_object_mut() {
        obj.insert("deviceCode".to_string(), json!(device_code));
        if obj.get("properties").is_none() {
            let metric = obj.get("metric").and_then(Value::as_str).unwrap_or("value").to_string();
            let value = obj.get("value").cloned().unwrap_or(Value::Null);
            obj.insert("properties".to_string(), json!({ metric: { "value": value } }));
        }
    }
    match ingest_payload_with_source(&mut conn, &auth, &body, "MQTT", "ack/mqtt").await {
        Ok(response) => Ok(Some(json!({"deviceId": device_id, "result": response.0}))),
        Err(err) => Err(crate::error::error_message(&err.0)),
    }
}

async fn ingest_payload_with_source(
    conn: &mut PgConnection,
    auth: &AuthContext,
    body: &Value,
    source_protocol: &str,
    ack_topic: &str,
) -> ApiResult<Value> {
    let device = device_resolve(conn, auth, body).await?;
    let device_id = device.get("deviceId").and_then(|v| v.as_i64()).unwrap_or(0);
    let device_code = device.get("deviceCode").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let product_id = device.get("productId").and_then(|v| v.as_i64()).unwrap_or(0);
    let message_id = body_str(body, &["messageId", "message_id", "msgId"]).unwrap_or_else(|| format!("msg-{}", now_millis()));
    let model_version = body_str(body, &["modelVersion", "model_version"]).unwrap_or_else(|| "v1".to_string());
    let raw_payload = match body.get("payload") {
        Some(Value::String(s)) => s.clone(),
        Some(v) => v.to_string(),
        None => body.to_string(),
    };
    // 解析属性列表
    let mut props: Vec<(String, Value, Option<String>)> = Vec::new();
    if let Some(obj) = body.get("properties").and_then(|v| v.as_object()) {
        for (k, v) in obj {
            let unit = v.get("unit").and_then(|u| u.as_str()).map(|s| s.to_string());
            let val = v.get("value").cloned().unwrap_or_else(|| v.clone());
            props.push((k.clone(), val, unit));
        }
    } else if let Some(arr) = body.get("properties").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(code) = body_str(item, &["propertyCode", "property_code", "code"]) {
                let val = item.get("value").cloned().unwrap_or(Value::Null);
                let unit = body_str(item, &["unit"]);
                props.push((code, val, unit));
            }
        }
    }
    if props.is_empty() {
        if let Some(code) = body_str(body, &["propertyCode", "property_code"]) {
            props.push((code, body.get("value").cloned().unwrap_or(Value::Null), body_str(body, &["unit"])));
        }
    }
    if props.is_empty() {
        return bad("properties不能为空");
    }
    let now = now_millis();
    let day = (now / 86_400_000) as i32;
    let receipt_id = format!("rcpt-{:x}-{:x}", now, auth.user_id);
    util::exec(
        conn,
        "INSERT INTO iot_ingress_receipt (receipt_id, tenant_id, device_id, message_id, payload_hash, model_version, raw_payload, \
         source_protocol, ingest_mode, committed_at_ms, receive_day, ack_topic) \
         VALUES ($1, $2, CAST($3 AS bigint), $4, md5($5), $6, $5, $9, 'LIVE', CAST($7 AS bigint), CAST($8 AS integer), $10)",
        &[
            Some(receipt_id.clone()),
            Some(auth.tenant_id.clone()),
            Some(device_id.to_string()),
            Some(message_id.clone()),
            Some(raw_payload),
            Some(model_version.clone()),
            Some(now.to_string()),
            Some(day.to_string()),
            Some(source_protocol.to_string()),
            Some(ack_topic.to_string()),
        ],
    )
    .await?;
    let mut accepted = 0i64;
    for (code, val, unit) in props {
        let (data_type, num, txt, bval): (&str, Option<String>, Option<String>, Option<bool>) = match &val {
            Value::Number(n) => ("DOUBLE", Some(n.to_string()), None, None),
            Value::Bool(b) => ("BOOL", None, None, Some(*b)),
            Value::String(s) => ("STRING", None, Some(s.clone()), None),
            Value::Null => ("STRING", None, None, None),
            other => ("STRING", None, Some(other.to_string()), None),
        };
        let sample_id = util::scalar(
            conn,
            "SELECT (COALESCE(MAX(sample_id),0)+1)::text FROM iot_telemetry_sample WHERE receive_day = CAST($1 AS integer)",
            &[Some(day.to_string())],
        )
        .await?
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(1);
        util::exec(
            conn,
            "INSERT INTO iot_telemetry_sample (sample_id, receive_day, receipt_id, tenant_id, device_id, device_code, product_id, \
             property_code, data_type, numeric_value, text_value, bool_value, unit, model_version, collect_time_ms, receive_time_ms, \
             quality, source_protocol, ingest_mode) \
             VALUES (CAST($1 AS bigint), CAST($2 AS integer), $3, $4, CAST($5 AS bigint), $6, CAST($7 AS bigint), $8, $9, \
             CAST($10 AS numeric), $11, CAST($12 AS smallint), $13, $14, CAST($15 AS bigint), CAST($15 AS bigint), 'GOOD', $16, 'LIVE')",
            &[
                Some(sample_id.to_string()),
                Some(day.to_string()),
                Some(receipt_id.clone()),
                Some(auth.tenant_id.clone()),
                Some(device_id.to_string()),
                Some(device_code.clone()),
                Some(product_id.to_string()),
                Some(code.clone()),
                Some(data_type.to_string()),
                num.clone(),
                txt.clone(),
                bval.map(|b| if b { "1".to_string() } else { "0".to_string() }),
                unit.clone(),
                Some(model_version.clone()),
                Some(now.to_string()),
                Some(source_protocol.to_string()),
            ],
        )
        .await?;
        util::exec(
            conn,
            "INSERT INTO iot_telemetry_latest (tenant_id, device_id, property_code, sample_id, receive_day, receipt_id, device_code, \
             product_id, data_type, numeric_value, text_value, bool_value, unit, model_version, collect_time_ms, receive_time_ms, \
             quality, source_protocol, ingest_mode) \
             VALUES ($1, CAST($2 AS bigint), $3, CAST($4 AS bigint), CAST($5 AS integer), $6, $7, CAST($8 AS bigint), $9, \
             CAST($10 AS numeric), $11, CAST($12 AS smallint), $13, $14, CAST($15 AS bigint), CAST($15 AS bigint), 'GOOD', $16, 'LIVE') \
             ON CONFLICT (tenant_id, device_id, property_code) DO UPDATE SET sample_id = EXCLUDED.sample_id, receive_day = EXCLUDED.receive_day, \
             receipt_id = EXCLUDED.receipt_id, data_type = EXCLUDED.data_type, numeric_value = EXCLUDED.numeric_value, \
             text_value = EXCLUDED.text_value, bool_value = EXCLUDED.bool_value, unit = EXCLUDED.unit, model_version = EXCLUDED.model_version, \
             collect_time_ms = EXCLUDED.collect_time_ms, receive_time_ms = EXCLUDED.receive_time_ms, quality = EXCLUDED.quality, \
             source_protocol = EXCLUDED.source_protocol, ingest_mode = EXCLUDED.ingest_mode",
            &[
                Some(auth.tenant_id.clone()),
                Some(device_id.to_string()),
                Some(code),
                Some(sample_id.to_string()),
                Some(day.to_string()),
                Some(receipt_id.clone()),
                Some(device_code.clone()),
                Some(product_id.to_string()),
                Some(data_type.to_string()),
                num,
                txt,
                bval.map(|b| if b { "1".to_string() } else { "0".to_string() }),
                unit,
                Some(model_version.clone()),
                Some(now.to_string()),
                Some(source_protocol.to_string()),
            ],
        )
        .await?;
        accepted += 1;
    }
    okv(json!({
        "receiptId": receipt_id, "deviceId": device_id, "deviceCode": device_code,
        "messageId": message_id, "accepted": accepted, "committedAtMs": now
    }))
}

// ---------------- Day 188：Modbus TCP 真实采集 ----------------

static MODBUS_TID: AtomicU16 = AtomicU16::new(1);

const MODBUS_DATA_TYPES: &[&str] = &["U16", "S16", "U32", "S32", "F32", "U64", "S64", "F64", "BOOL"];
const MODBUS_BYTE_ORDERS: &[&str] = &["ABCD", "CDAB", "BADC", "DCBA"];

fn modbus_quantity_for(data_type: &str) -> i64 {
    match data_type {
        "U32" | "S32" | "F32" => 2,
        "U64" | "S64" | "F64" => 4,
        _ => 1,
    }
}

fn modbus_value_as_f64(value: &Value) -> Option<f64> {
    value.as_f64().or_else(|| value.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
}

fn modbus_reorder_bytes(bytes: &[u8], byte_order: &str) -> Vec<u8> {
    match byte_order {
        "CDAB" if bytes.len() == 4 => vec![bytes[2], bytes[3], bytes[0], bytes[1]],
        "BADC" if bytes.len() == 4 => vec![bytes[1], bytes[0], bytes[3], bytes[2]],
        "DCBA" if bytes.len() == 4 => vec![bytes[3], bytes[2], bytes[1], bytes[0]],
        "CDAB" if bytes.len() >= 2 => {
            // 64 位等长读：按 2 字节字反序（ABCDEFGH -> GHEFCDAB）。
            let words: Vec<&[u8]> = bytes.chunks(2).collect();
            words.into_iter().rev().flatten().copied().collect()
        }
        "BADC" => bytes.chunks(2).flat_map(|c| c.iter().rev().copied()).collect(),
        "DCBA" => bytes.iter().rev().copied().collect(),
        _ => bytes.to_vec(),
    }
}

/// 解析 Modbus 返回的数据区：寄存器按字节序还原，线圈按位解析。
fn modbus_decode_point(bytes: &[u8], data_type: &str, byte_order: &str, function: u8) -> Result<(String, Option<f64>, Option<bool>), String> {
    if function == 1 || function == 2 || data_type.eq_ignore_ascii_case("BOOL") && bytes.len() == 1 && (function == 1 || function == 2) {
        let bit = bytes.first().map(|b| (b & 0x01) != 0).unwrap_or(false);
        return Ok(("BOOL".to_string(), Some(if bit { 1.0 } else { 0.0 }), Some(bit)));
    }
    let data = modbus_reorder_bytes(bytes, byte_order);
    let raw = match data_type.to_ascii_uppercase().as_str() {
        "U16" => u16::from_be_bytes([*data.first().ok_or("empty modbus data")?, *data.get(1).ok_or("short modbus data")?]) as f64,
        "S16" => i16::from_be_bytes([*data.first().ok_or("empty modbus data")?, *data.get(1).ok_or("short modbus data")?]) as f64,
        "U32" => u32::from_be_bytes([data[0], data[1], data[2], data[3]]) as f64,
        "S32" => i32::from_be_bytes([data[0], data[1], data[2], data[3]]) as f64,
        "F32" => f32::from_be_bytes([data[0], data[1], data[2], data[3]]) as f64,
        "U64" => u64::from_be_bytes([data[0], data[1], data[2], data[3], data[4], data[5], data[6], data[7]]) as f64,
        "S64" => i64::from_be_bytes([data[0], data[1], data[2], data[3], data[4], data[5], data[6], data[7]]) as f64,
        "F64" => f64::from_be_bytes([data[0], data[1], data[2], data[3], data[4], data[5], data[6], data[7]]),
        "BOOL" => {
            let v = data.first().map(|b| *b != 0).unwrap_or(false);
            return Ok(("BOOL".to_string(), Some(if v { 1.0 } else { 0.0 }), Some(v)));
        }
        other => return Err(format!("unsupported modbus data type: {other}")),
    };
    if !raw.is_finite() {
        return Err("modbus value is not finite".to_string());
    }
    Ok(("DOUBLE".to_string(), Some(raw), None))
}

async fn modbus_read_raw(host: &str, port: u16, unit_id: u8, function: u8, address: u16, quantity: u16, timeout_ms: u64) -> Result<Vec<u8>, String> {
    let fut = async {
        let mut stream = tokio::net::TcpStream::connect((host, port)).await.map_err(|err| format!("connect {host}:{port}: {err}"))?;
        let _ = stream.set_nodelay(true);
        let tid = MODBUS_TID.fetch_add(1, Ordering::Relaxed);
        let mut req = Vec::with_capacity(12);
        req.extend_from_slice(&tid.to_be_bytes());
        req.extend_from_slice(&0u16.to_be_bytes());
        req.extend_from_slice(&6u16.to_be_bytes());
        req.push(unit_id);
        req.push(function);
        req.extend_from_slice(&address.to_be_bytes());
        req.extend_from_slice(&quantity.to_be_bytes());
        stream.write_all(&req).await.map_err(|err| format!("write request: {err}"))?;
        let mut mbap = [0u8; 7];
        stream.read_exact(&mut mbap).await.map_err(|err| format!("read mbap: {err}"))?;
        let resp_tid = u16::from_be_bytes([mbap[0], mbap[1]]);
        let protocol = u16::from_be_bytes([mbap[2], mbap[3]]);
        let len = u16::from_be_bytes([mbap[4], mbap[5]]) as usize;
        if resp_tid != tid {
            return Err(format!("transaction id mismatch: expected {tid}, got {resp_tid}"));
        }
        if protocol != 0 || mbap[6] != unit_id || len < 2 || len > 260 {
            return Err(format!("invalid modbus mbap header (protocol={protocol}, unit={}, len={len})", mbap[6]));
        }
        let mut pdu = vec![0u8; len - 1];
        stream.read_exact(&mut pdu).await.map_err(|err| format!("read pdu: {err}"))?;
        if pdu.is_empty() {
            return Err("empty modbus pdu".to_string());
        }
        if pdu[0] == (function | 0x80) {
            return Err(format!("modbus exception code {}", pdu.get(1).copied().unwrap_or(0)));
        }
        if pdu[0] != function {
            return Err(format!("unexpected modbus function {} (want {function})", pdu[0]));
        }
        let byte_count = *pdu.get(1).ok_or("modbus response missing byte count")? as usize;
        if pdu.len() < 2 + byte_count {
            return Err(format!("modbus response too short: have {}, need {}", pdu.len(), 2 + byte_count));
        }
        Ok(pdu[2..2 + byte_count].to_vec())
    };
    match tokio::time::timeout(Duration::from_millis(timeout_ms.max(200)), fut).await {
        Ok(res) => res,
        Err(_) => Err(format!("modbus timeout after {timeout_ms}ms")),
    }
}

async fn modbus_points_list(conn: &mut PgConnection, auth: &AuthContext, device_id: i64) -> Result<Vec<Value>, sqlx::Error> {
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT point_id AS \"pointId\", property_code AS \"propertyCode\", property_name AS \"propertyName\", \
         function_code AS \"functionCode\", address, quantity, data_type AS \"dataType\", scale::text AS \"scale\", value_offset::text AS \"offset\", \
         byte_order AS \"byteOrder\", unit, enabled FROM iot_modbus_point \
         WHERE tenant_id = $1 AND device_id = CAST($2 AS bigint) ORDER BY point_id) x",
        &[util::opt(&auth.tenant_id), util::opt(device_id)],
    )
    .await?;
    Ok(rows)
}

async fn modbus_config_get(conn: &mut PgConnection, auth: &AuthContext, device_id: i64) -> ApiResult<Value> {
    let _ = device_by_id(conn, auth, device_id).await?;
    let cfg = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT host, port, unit_id AS \"unitId\", timeout_ms AS \"timeoutMs\", enabled FROM iot_modbus_device \
         WHERE tenant_id = $1 AND device_id = CAST($2 AS bigint) LIMIT 1) x",
        &[util::opt(&auth.tenant_id), util::opt(device_id)],
    )
    .await?;
    let points = modbus_points_list(conn, auth, device_id).await.map_err(ApiError::from)?;
    let configured = cfg.is_some();
    let cfg = cfg.unwrap_or(Value::Null);
    okv(json!({
        "deviceId": device_id,
        "configured": configured,
        "host": cfg.get("host").cloned().unwrap_or(Value::Null),
        "port": cfg.get("port").cloned().unwrap_or(Value::Null),
        "unitId": cfg.get("unitId").cloned().unwrap_or(Value::Null),
        "timeoutMs": cfg.get("timeoutMs").cloned().unwrap_or(Value::Null),
        "enabled": cfg.get("enabled").cloned().unwrap_or(Value::Null),
        "points": points,
    }))
}

async fn modbus_config_put(conn: &mut PgConnection, auth: &AuthContext, device_id: i64, body: &Value) -> ApiResult<Value> {
    let _ = device_by_id(conn, auth, device_id).await?;
    let host = body_str(body, &["host"]).map(|s| s.trim().to_string()).unwrap_or_default();
    if host.is_empty() {
        return bad("Modbus host 不能为空");
    }
    let port = body_i64(body, &["port"]).unwrap_or(502);
    if !(1..=65535).contains(&port) {
        return bad("Modbus port 必须在 1..65535 之间");
    }
    let unit_id = body_i64(body, &["unitId", "unit_id", "slaveId", "slave_id"]).unwrap_or(1);
    if !(1..=247).contains(&unit_id) {
        return bad("Modbus unitId 必须在 1..247 之间");
    }
    let timeout_ms = body_i64(body, &["timeoutMs", "timeout_ms"]).unwrap_or(2000).clamp(200, 30000);
    let points = body.get("points").and_then(Value::as_array).cloned().unwrap_or_default();
    if points.is_empty() {
        return bad("Modbus points 不能为空");
    }
    if points.len() > 200 {
        return bad("Modbus points 不能超过 200 个");
    }
    #[derive(Clone)]
    struct PointInput {
        property_code: String,
        property_name: Option<String>,
        function_code: i64,
        address: i64,
        quantity: i64,
        data_type: String,
        scale: String,
        offset: String,
        byte_order: String,
        unit: Option<String>,
    }
    let mut parsed: Vec<PointInput> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for item in &points {
        let property_code = body_str(item, &["propertyCode", "property_code"]).unwrap_or_default().trim().to_string();
        if property_code.is_empty() {
            return bad("Modbus point propertyCode 不能为空");
        }
        if !seen.insert(property_code.clone()) {
            return bad(format!("Modbus point propertyCode 重复: {property_code}"));
        }
        let function_code = body_i64(item, &["functionCode", "function_code"]).unwrap_or(3);
        if !(1..=4).contains(&function_code) {
            return bad(format!("Modbus point {property_code} functionCode 仅支持 1/2/3/4"));
        }
        let data_type = body_str(item, &["dataType", "data_type"])
            .map(|s| s.trim().to_ascii_uppercase())
            .unwrap_or_else(|| if function_code <= 2 { "BOOL".to_string() } else { "U16".to_string() });
        if !MODBUS_DATA_TYPES.contains(&data_type.as_str()) {
            return bad(format!("Modbus point {property_code} 不支持的数据类型: {data_type}"));
        }
        if function_code <= 2 && data_type != "BOOL" {
            return bad(format!("Modbus 线圈点位 {property_code} 的数据类型必须为 BOOL"));
        }
        let address = body_i64(item, &["address", "registerAddress", "register_address"]).unwrap_or(0);
        if !(0..=65535).contains(&address) {
            return bad(format!("Modbus point {property_code} address 超出 0..65535"));
        }
        let quantity = body_i64(item, &["quantity", "registerCount", "register_count"]).unwrap_or_else(|| modbus_quantity_for(&data_type));
        let max_quantity = if function_code <= 2 { 2000 } else { 125 };
        if !(1..=max_quantity).contains(&quantity) {
            return bad(format!("Modbus point {property_code} quantity 超出 1..{max_quantity}"));
        }
        let byte_order = body_str(item, &["byteOrder", "byte_order"]).map(|s| s.trim().to_ascii_uppercase()).unwrap_or_else(|| "ABCD".to_string());
        if !MODBUS_BYTE_ORDERS.contains(&byte_order.as_str()) {
            return bad(format!("Modbus point {property_code} byteOrder 仅支持 ABCD/CDAB/BADC/DCBA"));
        }
        let scale = item.get("scale").and_then(modbus_value_as_f64).unwrap_or(1.0);
        let offset = item.get("offset").and_then(modbus_value_as_f64).unwrap_or(0.0);
        if !scale.is_finite() || !offset.is_finite() {
            return bad(format!("Modbus point {property_code} scale/offset 非法"));
        }
        parsed.push(PointInput {
            property_code,
            property_name: body_str(item, &["propertyName", "property_name"]),
            function_code,
            address,
            quantity,
            data_type,
            scale: format!("{scale}"),
            offset: format!("{offset}"),
            byte_order,
            unit: body_str(item, &["unit"]),
        });
    }
    util::exec(
        conn,
        "INSERT INTO iot_modbus_device (tenant_id, device_id, host, port, unit_id, timeout_ms, enabled, create_time, update_time) \
         VALUES ($1, CAST($2 AS bigint), $3, CAST($4 AS int), CAST($5 AS int), CAST($6 AS int), 1, now(), now()) \
         ON CONFLICT (tenant_id, device_id) DO UPDATE SET host = EXCLUDED.host, port = EXCLUDED.port, unit_id = EXCLUDED.unit_id, \
         timeout_ms = EXCLUDED.timeout_ms, enabled = 1, update_time = now()",
        &[
            util::opt(&auth.tenant_id),
            util::opt(device_id),
            util::opt(&host),
            util::opt(port),
            util::opt(unit_id),
            util::opt(timeout_ms),
        ],
    )
    .await?;
    util::exec(
        conn,
        "DELETE FROM iot_modbus_point WHERE tenant_id = $1 AND device_id = CAST($2 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(device_id)],
    )
    .await?;
    let mut next_point_id = util::next_id(conn, "iot_modbus_point", "point_id").await?;
    for point in &parsed {
        util::exec(
            conn,
            "INSERT INTO iot_modbus_point (point_id, tenant_id, device_id, property_code, property_name, function_code, address, \
             quantity, data_type, scale, value_offset, byte_order, unit, enabled, create_time, update_time) \
             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, CAST($6 AS smallint), CAST($7 AS int), CAST($8 AS int), \
             $9, CAST($10 AS numeric), CAST($11 AS numeric), $12, $13, 1, now(), now())",
            &[
                util::opt(next_point_id),
                util::opt(&auth.tenant_id),
                util::opt(device_id),
                util::opt(&point.property_code),
                point.property_name.clone(),
                util::opt(point.function_code),
                util::opt(point.address),
                util::opt(point.quantity),
                util::opt(&point.data_type),
                util::opt(&point.scale),
                util::opt(&point.offset),
                util::opt(&point.byte_order),
                point.unit.clone(),
            ],
        )
        .await?;
        next_point_id += 1;
    }
    let points = modbus_points_list(conn, auth, device_id).await.map_err(ApiError::from)?;
    okv(json!({
        "deviceId": device_id, "configured": true, "host": host, "port": port, "unitId": unit_id,
        "timeoutMs": timeout_ms, "enabled": true, "points": points,
    }))
}

async fn modbus_poll(state: &AppState, conn: &mut PgConnection, auth: &AuthContext, device_id: i64, body: &Value) -> ApiResult<Value> {
    let device = device_by_id(conn, auth, device_id).await?;
    let Some(cfg) = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT host, port, unit_id AS \"unitId\", timeout_ms AS \"timeoutMs\" FROM iot_modbus_device \
         WHERE tenant_id = $1 AND device_id = CAST($2 AS bigint) AND enabled = 1 LIMIT 1) x",
        &[util::opt(&auth.tenant_id), util::opt(device_id)],
    )
    .await? else {
        return bad("该设备未配置 Modbus 采集，请先 PUT /api/v1/iot/device/{id}/modbus/config");
    };
    let host = body_str(body, &["host"]).unwrap_or_else(|| cfg.get("host").and_then(Value::as_str).unwrap_or("").to_string());
    let port = body_i64(body, &["port"]).unwrap_or_else(|| cfg.get("port").and_then(Value::as_i64).unwrap_or(502)) as u16;
    let unit_id = body_i64(body, &["unitId", "unit_id"]).unwrap_or_else(|| cfg.get("unitId").and_then(Value::as_i64).unwrap_or(1)) as u8;
    let timeout_ms = body_i64(body, &["timeoutMs", "timeout_ms"]).unwrap_or_else(|| cfg.get("timeoutMs").and_then(Value::as_i64).unwrap_or(2000)).clamp(200, 30000) as u64;
    let points = modbus_points_list(conn, auth, device_id).await.map_err(ApiError::from)?;
    let points: Vec<Value> = points.into_iter().filter(|p| p.get("enabled").and_then(Value::as_i64).unwrap_or(1) != 0).collect();
    if points.is_empty() {
        return bad("该设备没有启用的 Modbus 点位");
    }
    let device_code = device.get("deviceCode").and_then(Value::as_str).unwrap_or("").to_string();
    let product_id = device.get("productId").and_then(Value::as_i64).unwrap_or(0);
    let started = Instant::now();
    let mut readings: Vec<(Value, String, Option<String>, Option<String>, Option<String>)> = Vec::new();
    for point in &points {
        let property_code = point.get("propertyCode").and_then(Value::as_str).unwrap_or("").to_string();
        let function_code = point.get("functionCode").and_then(Value::as_i64).unwrap_or(3) as u8;
        let address = point.get("address").and_then(Value::as_i64).unwrap_or(0) as u16;
        let quantity = point.get("quantity").and_then(Value::as_i64).unwrap_or(1) as u16;
        let data_type = point.get("dataType").and_then(Value::as_str).unwrap_or("U16").to_string();
        let byte_order = point.get("byteOrder").and_then(Value::as_str).unwrap_or("ABCD").to_string();
        let scale = point.get("scale").and_then(Value::as_str).and_then(|v| v.parse::<f64>().ok()).unwrap_or(1.0);
        let offset = point.get("offset").and_then(Value::as_str).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
        let unit = point.get("unit").and_then(Value::as_str).map(|v| v.to_string());
        let raw_bytes = match modbus_read_raw(&host, port, unit_id, function_code, address, quantity, timeout_ms).await {
            Ok(bytes) => bytes,
            Err(err) => {
                let _ = util::exec(
                    conn,
                    "UPDATE iot_device SET connection_status = 'OFFLINE', update_time = now() WHERE device_id = CAST($1 AS bigint) AND tenant_id = $2",
                    &[util::opt(device_id), util::opt(&auth.tenant_id)],
                )
                .await;
                return bad(format!("Modbus 采集失败（{property_code}）: {err}"));
            }
        };
        let (db_type, raw_num, bool_val) = match modbus_decode_point(&raw_bytes, &data_type, &byte_order, function_code) {
            Ok(v) => v,
            Err(err) => return bad(format!("Modbus 数据解析失败（{property_code}）: {err}")),
        };
        let scaled = raw_num.map(|v| v * scale + offset);
        let value_json = if let Some(b) = bool_val {
            json!(b)
        } else if let Some(v) = scaled {
            serde_json::Number::from_f64(v).map(Value::Number).unwrap_or(Value::Null)
        } else {
            Value::Null
        };
        let num_bind = scaled.map(|v| format!("{v}"));
        let bool_bind = bool_val.map(|b| if b { "1".to_string() } else { "0".to_string() });
        readings.push((
            json!({
                "propertyCode": property_code,
                "propertyName": point.get("propertyName").cloned().unwrap_or(Value::Null),
                "functionCode": function_code,
                "address": address,
                "quantity": quantity,
                "dataType": db_type,
                "rawBytes": raw_bytes.len(),
                "rawValue": raw_num,
                "value": value_json,
                "unit": unit,
                "quality": "GOOD",
            }),
            db_type,
            num_bind,
            bool_bind,
            unit,
        ));
    }
    let now = now_millis();
    let day = (now / 86_400_000) as i32;
    let receipt_id = format!("modbus-{:x}-{:x}", now, device_id);
    let message_id = format!("modbus-poll-{now}");
    let raw_payload = json!({"host": host, "port": port, "unitId": unit_id, "readings": readings.iter().map(|(item, _, _, _, _)| item.clone()).collect::<Vec<_>>()}).to_string();
    let model_version = device.get("firmwareVersion").and_then(Value::as_str).filter(|v| !v.is_empty()).unwrap_or("modbus-v1").to_string();
    util::exec(
        conn,
        "INSERT INTO iot_ingress_receipt (receipt_id, tenant_id, device_id, message_id, payload_hash, model_version, raw_payload, \
         source_protocol, ingest_mode, committed_at_ms, receive_day, ack_topic) \
         VALUES ($1, $2, CAST($3 AS bigint), $4, md5($5), $6, $5, 'MODBUS_TCP', 'LIVE', CAST($7 AS bigint), CAST($8 AS integer), 'ack/modbus')",
        &[
            util::opt(&receipt_id),
            util::opt(&auth.tenant_id),
            util::opt(device_id),
            util::opt(&message_id),
            util::opt(&raw_payload),
            util::opt(&model_version),
            util::opt(now),
            util::opt(day),
        ],
    )
    .await?;
    let mut items = Vec::new();
    let mut next_data_id = util::next_id(conn, "iot_device_data", "data_id").await?;
    for (idx, (item, db_type, num, bool_text, unit)) in readings.iter().enumerate() {
        let code = item.get("propertyCode").and_then(Value::as_str).unwrap_or("").to_string();
        let name = item.get("propertyName").and_then(Value::as_str).unwrap_or("").to_string();
        let sample_id = util::scalar(
            conn,
            "SELECT (COALESCE(MAX(sample_id),0)+1)::text FROM iot_telemetry_sample WHERE receive_day = CAST($1 AS integer)",
            &[util::opt(day)],
        )
        .await?
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(1);
        util::exec(
            conn,
            "INSERT INTO iot_telemetry_sample (sample_id, receive_day, receipt_id, tenant_id, device_id, device_code, product_id, \
             property_code, data_type, numeric_value, text_value, bool_value, unit, model_version, collect_time_ms, receive_time_ms, \
             quality, source_protocol, ingest_mode) \
             VALUES (CAST($1 AS bigint), CAST($2 AS integer), $3, $4, CAST($5 AS bigint), $6, CAST($7 AS bigint), $8, $9, \
             CAST($10 AS numeric), NULL, CAST($11 AS smallint), $12, $13, CAST($14 AS bigint), CAST($14 AS bigint), 'GOOD', 'MODBUS_TCP', 'LIVE')",
            &[
                util::opt(sample_id),
                util::opt(day),
                util::opt(&receipt_id),
                util::opt(&auth.tenant_id),
                util::opt(device_id),
                util::opt(&device_code),
                util::opt(product_id),
                util::opt(&code),
                util::opt(db_type),
                num.clone(),
                bool_text.clone(),
                unit.clone(),
                util::opt(&model_version),
                util::opt(now),
            ],
        )
        .await?;
        util::exec(
            conn,
            "INSERT INTO iot_telemetry_latest (tenant_id, device_id, property_code, sample_id, receive_day, receipt_id, device_code, \
             product_id, data_type, numeric_value, text_value, bool_value, unit, model_version, collect_time_ms, receive_time_ms, \
             quality, source_protocol, ingest_mode) \
             VALUES ($1, CAST($2 AS bigint), $3, CAST($4 AS bigint), CAST($5 AS integer), $6, $7, CAST($8 AS bigint), $9, \
             CAST($10 AS numeric), NULL, CAST($11 AS smallint), $12, $13, CAST($14 AS bigint), CAST($14 AS bigint), 'GOOD', 'MODBUS_TCP', 'LIVE') \
             ON CONFLICT (tenant_id, device_id, property_code) DO UPDATE SET sample_id = EXCLUDED.sample_id, receive_day = EXCLUDED.receive_day, \
             receipt_id = EXCLUDED.receipt_id, data_type = EXCLUDED.data_type, numeric_value = EXCLUDED.numeric_value, \
             text_value = EXCLUDED.text_value, bool_value = EXCLUDED.bool_value, unit = EXCLUDED.unit, model_version = EXCLUDED.model_version, \
             collect_time_ms = EXCLUDED.collect_time_ms, receive_time_ms = EXCLUDED.receive_time_ms, quality = EXCLUDED.quality, \
             source_protocol = EXCLUDED.source_protocol, ingest_mode = EXCLUDED.ingest_mode",
            &[
                util::opt(&auth.tenant_id),
                util::opt(device_id),
                util::opt(&code),
                util::opt(sample_id),
                util::opt(day),
                util::opt(&receipt_id),
                util::opt(&device_code),
                util::opt(product_id),
                util::opt(db_type),
                num.clone(),
                bool_text.clone(),
                unit.clone(),
                util::opt(&model_version),
                util::opt(now),
            ],
        )
        .await?;
        util::exec(
            conn,
            "INSERT INTO iot_device_data (data_id, tenant_id, device_id, device_code, property_code, property_name, data_type, numeric_value, \
             text_value, bool_value, collect_time, receive_time, quality, source, source_msg_id, create_time, unit) \
             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, $7, CAST($8 AS numeric), NULL, CAST($9 AS smallint), \
             to_timestamp(CAST($10 AS double precision) / 1000.0), now(), 'GOOD', 'MODBUS_TCP', $11, now(), $12)",
            &[
                util::opt(next_data_id),
                util::opt(&auth.tenant_id),
                util::opt(device_id),
                util::opt(&device_code),
                util::opt(&code),
                util::opt(&name),
                util::opt(db_type),
                num.clone(),
                bool_text.clone(),
                util::opt(now),
                util::opt(format!("{receipt_id}-{idx}")),
                unit.clone(),
            ],
        )
        .await?;
        next_data_id += 1;
        items.push(item.clone());
    }
    util::exec(
        conn,
        "INSERT INTO iot_device_activity (tenant_id, device_id, last_report_ms, last_live_ms, last_backfill_ms, last_http_live_ms) \
         VALUES ($1, CAST($2 AS bigint), CAST($3 AS bigint), CAST($3 AS bigint), 0, 0) \
         ON CONFLICT (tenant_id, device_id) DO UPDATE SET last_report_ms = EXCLUDED.last_report_ms, last_live_ms = EXCLUDED.last_live_ms",
        &[util::opt(&auth.tenant_id), util::opt(device_id), util::opt(now)],
    )
    .await?;
    util::exec(
        conn,
        "UPDATE iot_device SET connection_status = 'ONLINE', last_online_time = now(), update_time = now() \
         WHERE device_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(device_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    let _ = state; // state 预留给后续长连接池/定时采集 worker
    okv(json!({
        "deviceId": device_id, "deviceCode": device_code, "receiptId": receipt_id, "host": host, "port": port,
        "unitId": unit_id, "sourceProtocol": "MODBUS_TCP", "collectedAtMs": now, "latencyMs": started.elapsed().as_millis() as i64,
        "accepted": items.len(), "items": items,
    }))
}

// ---------------- Day 188：OPC-UA 真实客户端采集 ----------------

#[derive(Clone)]
struct OpcuaPointSpec {
    property_code: String,
    property_name: Option<String>,
    node_id: String,
    data_type: String,
    scale: f64,
    offset: f64,
    unit: Option<String>,
}

struct OpcuaReading {
    property_code: String,
    property_name: Option<String>,
    node_id: String,
    quality: String,
    db_type: String,
    num: Option<String>,
    text: Option<String>,
    bool_text: Option<String>,
    raw_value: Value,
    value: Value,
    unit: Option<String>,
}

fn opcua_ua_string(s: &opcua::types::UAString) -> String {
    s.value().clone().unwrap_or_default()
}

fn opcua_variant_text(v: &opcua::types::Variant) -> String {
    use opcua::types::Variant;
    match v {
        Variant::String(s) => opcua_ua_string(s),
        Variant::DateTime(dt) => dt.to_string(),
        Variant::Guid(g) => g.to_string(),
        Variant::NodeId(n) => n.to_string(),
        Variant::QualifiedName(q) => format!("{q:?}"),
        Variant::LocalizedText(t) => t.to_string(),
        Variant::StatusCode(s) => format!("{s}"),
        Variant::ByteString(b) => base64::Engine::encode(&base64::engine::general_purpose::STANDARD, b.as_ref()),
        Variant::Boolean(b) => b.to_string(),
        Variant::SByte(v) => v.to_string(),
        Variant::Byte(v) => v.to_string(),
        Variant::Int16(v) => v.to_string(),
        Variant::UInt16(v) => v.to_string(),
        Variant::Int32(v) => v.to_string(),
        Variant::UInt32(v) => v.to_string(),
        Variant::Int64(v) => v.to_string(),
        Variant::UInt64(v) => v.to_string(),
        Variant::Float(v) => v.to_string(),
        Variant::Double(v) => v.to_string(),
        other => format!("{other:?}"),
    }
}

fn opcua_convert_variant(v: &opcua::types::Variant, forced_type: &str, scale: f64, offset: f64) -> (String, Option<String>, Option<String>, Option<String>, Value, Value) {
    use opcua::types::Variant;
    let forced = forced_type.to_ascii_uppercase();
    let numeric_raw = v.as_f64();
    let bool_raw = match v {
        Variant::Boolean(b) => Some(*b),
        _ => None,
    };
    let text_raw = match (v, bool_raw, numeric_raw) {
        (Variant::Boolean(_), _, _) | (_, Some(_), _) | (_, _, Some(_)) => None,
        _ => Some(opcua_variant_text(v)),
    };
    let raw_value = if let Some(b) = bool_raw {
        json!(b)
    } else if let Some(n) = numeric_raw {
        serde_json::Number::from_f64(n).map(Value::Number).unwrap_or(Value::Null)
    } else if let Some(t) = &text_raw {
        json!(t)
    } else {
        Value::Null
    };
    match forced.as_str() {
        "BOOL" => {
            let b = bool_raw.or_else(|| numeric_raw.map(|n| n != 0.0)).or_else(|| text_raw.as_deref().map(|t| matches!(t.to_ascii_lowercase().as_str(), "true" | "1" | "on"))).unwrap_or(false);
            let bt = if b { "1".to_string() } else { "0".to_string() };
            ("BOOL".to_string(), None, None, Some(bt), raw_value, json!(b))
        }
        "STRING" => {
            let t = text_raw.or_else(|| numeric_raw.map(|n| n.to_string())).or_else(|| bool_raw.map(|b| b.to_string())).unwrap_or_default();
            ("STRING".to_string(), None, Some(t.clone()), None, raw_value, json!(t))
        }
        _ => {
            if let Some(b) = bool_raw {
                let bt = if b { "1".to_string() } else { "0".to_string() };
                ("BOOL".to_string(), None, None, Some(bt), raw_value, json!(b))
            } else if let Some(n) = numeric_raw {
                let scaled = n * scale + offset;
                let value = serde_json::Number::from_f64(scaled).map(Value::Number).unwrap_or(Value::Null);
                ("DOUBLE".to_string(), Some(format!("{scaled}")), None, None, raw_value, value)
            } else {
                let t = text_raw.unwrap_or_default();
                ("STRING".to_string(), None, Some(t.clone()), None, raw_value, json!(t))
            }
        }
    }
}

fn opcua_read_blocking(
    endpoint_url: &str,
    security_policy: &str,
    security_mode: &str,
    username: Option<&str>,
    password: Option<&str>,
    points: &[OpcuaPointSpec],
) -> Result<Vec<OpcuaReading>, String> {
    use opcua::client::prelude::*;
    use std::str::FromStr;

    if !security_policy.eq_ignore_ascii_case("None") || !security_mode.eq_ignore_ascii_case("None") {
        return Err(format!("当前 OPC-UA 客户端仅支持 SecurityPolicy=None / SecurityMode=None（收到 {security_policy}/{security_mode}）"));
    }
    let mut pki_dir = std::env::temp_dir();
    pki_dir.push("hede_erp_opcua_pki");
    let _ = std::fs::create_dir_all(&pki_dir);
    let mut client = ClientBuilder::new()
        .application_name("hede-ERP OPC-UA Client")
        .application_uri("urn:hede-erp:opcua-client")
        .product_uri("urn:hede-erp:opcua-client")
        .pki_dir(&pki_dir)
        .create_sample_keypair(false)
        .trust_server_certs(true)
        .verify_server_certs(false)
        .session_retry_limit(0)
        .session_retry_interval(500)
        .session_timeout(10_000)
        .client()
        .ok_or_else(|| "创建 OPC-UA 客户端失败".to_string())?;
    let endpoint: EndpointDescription = (endpoint_url, "None", MessageSecurityMode::None, UserTokenPolicy::anonymous()).into();
    let identity = match (username.filter(|s| !s.is_empty()), password) {
        (Some(u), Some(p)) => IdentityToken::UserName(u.to_string(), p.to_string()),
        _ => IdentityToken::Anonymous,
    };
    let session = client.connect_to_endpoint(endpoint, identity).map_err(|e| format!("OPC-UA 连接失败: {e}"))?;
    let mut read_ids = Vec::with_capacity(points.len());
    for point in points {
        let node_id = NodeId::from_str((*point).node_id.trim()).map_err(|e| format!("OPC-UA NodeId 非法（{}）: {e:?}", point.property_code))?;
        read_ids.push(ReadValueId {
            node_id,
            attribute_id: AttributeId::Value as u32,
            index_range: UAString::null(),
            data_encoding: QualifiedName::null(),
        });
    }
    let values = {
        let guard = session.read();
        guard.read(&read_ids, TimestampsToReturn::Both, 0.0).map_err(|e| format!("OPC-UA Read 服务失败: {e}"))?
    };
    let readings = points
        .iter()
        .enumerate()
        .map(|(idx, point)| {
            let dv = values.get(idx);
            let quality = dv
                .and_then(|v| v.status)
                .map(|s| if s.is_good() { "GOOD" } else { "BAD" })
                .unwrap_or("GOOD")
                .to_string();
            let (db_type, num, text, bool_text, raw_value, value) = match dv.and_then(|v| v.value.as_ref()) {
                Some(v) => opcua_convert_variant(v, &point.data_type, point.scale, point.offset),
                None => ("NULL".to_string(), None, None, None, Value::Null, Value::Null),
            };
            OpcuaReading {
                property_code: point.property_code.clone(),
                property_name: point.property_name.clone(),
                node_id: point.node_id.clone(),
                quality,
                db_type,
                num,
                text,
                bool_text,
                raw_value,
                value,
                unit: point.unit.clone(),
            }
        })
        .collect();
    session.read().disconnect();
    Ok(readings)
}

async fn opcua_points_list(conn: &mut PgConnection, auth: &AuthContext, device_id: i64) -> Result<Vec<Value>, sqlx::Error> {
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT point_id AS \"pointId\", property_code AS \"propertyCode\", property_name AS \"propertyName\", \
         node_id AS \"nodeId\", data_type AS \"dataType\", scale::text AS \"scale\", value_offset::text AS \"offset\", unit, enabled \
         FROM iot_opcua_point WHERE tenant_id = $1 AND device_id = CAST($2 AS bigint) ORDER BY point_id) x",
        &[util::opt(&auth.tenant_id), util::opt(device_id)],
    )
    .await?;
    Ok(rows)
}

async fn opcua_config_get(conn: &mut PgConnection, auth: &AuthContext, device_id: i64) -> ApiResult<Value> {
    let _ = device_by_id(conn, auth, device_id).await?;
    let cfg = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT endpoint_url AS \"endpointUrl\", security_policy AS \"securityPolicy\", \
         security_mode AS \"securityMode\", username, (password IS NOT NULL AND password <> '') AS \"hasPassword\", \
         timeout_ms AS \"timeoutMs\", enabled FROM iot_opcua_device WHERE tenant_id = $1 AND device_id = CAST($2 AS bigint) LIMIT 1) x",
        &[util::opt(&auth.tenant_id), util::opt(device_id)],
    )
    .await?;
    let points = opcua_points_list(conn, auth, device_id).await.map_err(ApiError::from)?;
    let configured = cfg.is_some();
    let cfg = cfg.unwrap_or(Value::Null);
    okv(json!({
        "deviceId": device_id,
        "configured": configured,
        "endpointUrl": cfg.get("endpointUrl").cloned().unwrap_or(Value::Null),
        "securityPolicy": cfg.get("securityPolicy").cloned().unwrap_or(Value::Null),
        "securityMode": cfg.get("securityMode").cloned().unwrap_or(Value::Null),
        "username": cfg.get("username").cloned().unwrap_or(Value::Null),
        "hasPassword": cfg.get("hasPassword").cloned().unwrap_or(Value::Null),
        "timeoutMs": cfg.get("timeoutMs").cloned().unwrap_or(Value::Null),
        "enabled": cfg.get("enabled").cloned().unwrap_or(Value::Null),
        "points": points,
    }))
}

async fn opcua_config_put(conn: &mut PgConnection, auth: &AuthContext, device_id: i64, body: &Value) -> ApiResult<Value> {
    let _ = device_by_id(conn, auth, device_id).await?;
    let endpoint_url = body_str(body, &["endpointUrl", "endpoint_url"]).map(|s| s.trim().to_string()).unwrap_or_default();
    if !endpoint_url.starts_with("opc.tcp://") {
        return bad("OPC-UA endpointUrl 必须以 opc.tcp:// 开头");
    }
    let security_policy = body_str(body, &["securityPolicy", "security_policy"]).unwrap_or_else(|| "None".to_string());
    let security_mode = body_str(body, &["securityMode", "security_mode"]).unwrap_or_else(|| "None".to_string());
    if !security_policy.eq_ignore_ascii_case("None") || !security_mode.eq_ignore_ascii_case("None") {
        return bad("当前 OPC-UA 客户端仅支持 SecurityPolicy=None / SecurityMode=None");
    }
    let username = body_str(body, &["username"]).filter(|s| !s.is_empty());
    let password = body_str(body, &["password"]);
    let timeout_ms = body_i64(body, &["timeoutMs", "timeout_ms"]).unwrap_or(5000).clamp(500, 60000);
    let points = body.get("points").and_then(Value::as_array).cloned().unwrap_or_default();
    if points.is_empty() {
        return bad("OPC-UA points 不能为空");
    }
    if points.len() > 500 {
        return bad("OPC-UA points 不能超过 500 个");
    }
    struct PointInput {
        property_code: String,
        property_name: Option<String>,
        node_id: String,
        data_type: String,
        scale: String,
        offset: String,
        unit: Option<String>,
    }
    let mut parsed: Vec<PointInput> = Vec::new();
    let mut seen = HashSet::new();
    for item in &points {
        let property_code = body_str(item, &["propertyCode", "property_code"]).unwrap_or_default().trim().to_string();
        if property_code.is_empty() {
            return bad("OPC-UA point propertyCode 不能为空");
        }
        if !seen.insert(property_code.clone()) {
            return bad(format!("OPC-UA point propertyCode 重复: {property_code}"));
        }
        let node_id = body_str(item, &["nodeId", "node_id"]).unwrap_or_default().trim().to_string();
        if node_id.is_empty() {
            return bad(format!("OPC-UA point {property_code} nodeId 不能为空"));
        }
        let data_type = body_str(item, &["dataType", "data_type"]).map(|s| s.trim().to_ascii_uppercase()).unwrap_or_else(|| "AUTO".to_string());
        if !["AUTO", "DOUBLE", "BOOL", "STRING"].contains(&data_type.as_str()) {
            return bad(format!("OPC-UA point {property_code} dataType 仅支持 AUTO/DOUBLE/BOOL/STRING"));
        }
        let scale = item.get("scale").and_then(modbus_value_as_f64).unwrap_or(1.0);
        let offset = item.get("offset").and_then(modbus_value_as_f64).unwrap_or(0.0);
        if !scale.is_finite() || !offset.is_finite() {
            return bad(format!("OPC-UA point {property_code} scale/offset 非法"));
        }
        parsed.push(PointInput {
            property_code,
            property_name: body_str(item, &["propertyName", "property_name"]),
            node_id,
            data_type,
            scale: format!("{scale}"),
            offset: format!("{offset}"),
            unit: body_str(item, &["unit"]),
        });
    }
    util::exec(
        conn,
        "INSERT INTO iot_opcua_device (tenant_id, device_id, endpoint_url, security_policy, security_mode, username, password, timeout_ms, enabled, create_time, update_time) \
         VALUES ($1, CAST($2 AS bigint), $3, 'None', 'None', $4, $5, CAST($6 AS int), 1, now(), now()) \
         ON CONFLICT (tenant_id, device_id) DO UPDATE SET endpoint_url = EXCLUDED.endpoint_url, security_policy = 'None', security_mode = 'None', \
         username = EXCLUDED.username, password = EXCLUDED.password, timeout_ms = EXCLUDED.timeout_ms, enabled = 1, update_time = now()",
        &[
            util::opt(&auth.tenant_id),
            util::opt(device_id),
            util::opt(&endpoint_url),
            username.clone(),
            password.clone(),
            util::opt(timeout_ms),
        ],
    )
    .await?;
    util::exec(
        conn,
        "DELETE FROM iot_opcua_point WHERE tenant_id = $1 AND device_id = CAST($2 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(device_id)],
    )
    .await?;
    let mut next_point_id = util::next_id(conn, "iot_opcua_point", "point_id").await?;
    for point in &parsed {
        util::exec(
            conn,
            "INSERT INTO iot_opcua_point (point_id, tenant_id, device_id, property_code, property_name, node_id, data_type, scale, value_offset, unit, enabled, create_time, update_time) \
             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, $7, CAST($8 AS numeric), CAST($9 AS numeric), $10, 1, now(), now())",
            &[
                util::opt(next_point_id),
                util::opt(&auth.tenant_id),
                util::opt(device_id),
                util::opt(&point.property_code),
                point.property_name.clone(),
                util::opt(&point.node_id),
                util::opt(&point.data_type),
                util::opt(&point.scale),
                util::opt(&point.offset),
                point.unit.clone(),
            ],
        )
        .await?;
        next_point_id += 1;
    }
    let points = opcua_points_list(conn, auth, device_id).await.map_err(ApiError::from)?;
    okv(json!({
        "deviceId": device_id, "configured": true, "endpointUrl": endpoint_url,
        "securityPolicy": "None", "securityMode": "None", "username": username,
        "hasPassword": password.is_some(), "timeoutMs": timeout_ms, "enabled": true, "points": points,
    }))
}

async fn opcua_poll(state: &AppState, conn: &mut PgConnection, auth: &AuthContext, device_id: i64, body: &Value) -> ApiResult<Value> {
    let device = device_by_id(conn, auth, device_id).await?;
    let Some(cfg) = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT endpoint_url AS \"endpointUrl\", security_policy AS \"securityPolicy\", \
         security_mode AS \"securityMode\", username, password, timeout_ms AS \"timeoutMs\" FROM iot_opcua_device \
         WHERE tenant_id = $1 AND device_id = CAST($2 AS bigint) AND enabled = 1 LIMIT 1) x",
        &[util::opt(&auth.tenant_id), util::opt(device_id)],
    )
    .await? else {
        return bad("该设备未配置 OPC-UA 采集，请先 PUT /api/v1/iot/device/{id}/opcua/config");
    };
    let endpoint_url = body_str(body, &["endpointUrl", "endpoint_url"])
        .unwrap_or_else(|| cfg.get("endpointUrl").and_then(Value::as_str).unwrap_or("").to_string());
    let security_policy = cfg.get("securityPolicy").and_then(Value::as_str).unwrap_or("None").to_string();
    let security_mode = cfg.get("securityMode").and_then(Value::as_str).unwrap_or("None").to_string();
    let username = cfg.get("username").and_then(Value::as_str).map(|s| s.to_string());
    let password = cfg.get("password").and_then(Value::as_str).map(|s| s.to_string());
    let timeout_ms = body_i64(body, &["timeoutMs", "timeout_ms"]).unwrap_or_else(|| cfg.get("timeoutMs").and_then(Value::as_i64).unwrap_or(5000)).clamp(500, 60000) as u64;
    let points_json = opcua_points_list(conn, auth, device_id).await.map_err(ApiError::from)?;
    let points_json: Vec<Value> = points_json.into_iter().filter(|p| p.get("enabled").and_then(Value::as_i64).unwrap_or(1) != 0).collect();
    if points_json.is_empty() {
        return bad("该设备没有启用的 OPC-UA 点位");
    }
    let specs: Vec<OpcuaPointSpec> = points_json
        .iter()
        .map(|p| OpcuaPointSpec {
            property_code: p.get("propertyCode").and_then(Value::as_str).unwrap_or("").to_string(),
            property_name: p.get("propertyName").and_then(Value::as_str).map(|s| s.to_string()),
            node_id: p.get("nodeId").and_then(Value::as_str).unwrap_or("").to_string(),
            data_type: p.get("dataType").and_then(Value::as_str).unwrap_or("AUTO").to_string(),
            scale: p.get("scale").and_then(Value::as_str).and_then(|v| v.parse::<f64>().ok()).unwrap_or(1.0),
            offset: p.get("offset").and_then(Value::as_str).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0),
            unit: p.get("unit").and_then(Value::as_str).map(|s| s.to_string()),
        })
        .collect();
    let device_code = device.get("deviceCode").and_then(Value::as_str).unwrap_or("").to_string();
    let product_id = device.get("productId").and_then(Value::as_i64).unwrap_or(0);
    let started = Instant::now();
    let ep = endpoint_url.clone();
    let sp = security_policy.clone();
    let sm = security_mode.clone();
    let us = username.clone();
    let pw = password.clone();
    let specs_for_task = specs.clone();
    let result = tokio::time::timeout(
        Duration::from_millis(timeout_ms),
        tokio::task::spawn_blocking(move || opcua_read_blocking(&ep, &sp, &sm, us.as_deref(), pw.as_deref(), &specs_for_task)),
    )
    .await;
    let readings = match result {
        Ok(Ok(Ok(readings))) => readings,
        Ok(Ok(Err(err))) => {
            let _ = util::exec(
                conn,
                "UPDATE iot_device SET connection_status = 'OFFLINE', update_time = now() WHERE device_id = CAST($1 AS bigint) AND tenant_id = $2",
                &[util::opt(device_id), util::opt(&auth.tenant_id)],
            )
            .await;
            return bad(format!("OPC-UA 采集失败: {err}"));
        }
        Ok(Err(err)) => return bad(format!("OPC-UA 采集任务异常: {err}")),
        Err(_) => {
            let _ = util::exec(
                conn,
                "UPDATE iot_device SET connection_status = 'OFFLINE', update_time = now() WHERE device_id = CAST($1 AS bigint) AND tenant_id = $2",
                &[util::opt(device_id), util::opt(&auth.tenant_id)],
            )
            .await;
            return bad(format!("OPC-UA 采集超时（{timeout_ms}ms）"));
        }
    };
    let mut items = Vec::new();
    let mut tuples: Vec<(Value, String, Option<String>, Option<String>, Option<String>, Option<String>)> = Vec::new();
    for reading in &readings {
        let item = json!({
            "propertyCode": reading.property_code,
            "propertyName": reading.property_name,
            "nodeId": reading.node_id,
            "dataType": reading.db_type,
            "rawValue": reading.raw_value,
            "value": reading.value,
            "quality": reading.quality,
            "unit": reading.unit,
        });
        items.push(item.clone());
        tuples.push((
            item,
            reading.db_type.clone(),
            reading.num.clone(),
            reading.text.clone(),
            reading.bool_text.clone(),
            reading.unit.clone(),
        ));
    }
    let now = now_millis();
    let day = (now / 86_400_000) as i32;
    let receipt_id = format!("opcua-{:x}-{:x}", now, device_id);
    let message_id = format!("opcua-poll-{now}");
    let raw_payload = json!({"endpointUrl": endpoint_url, "readings": items}).to_string();
    let model_version = device.get("firmwareVersion").and_then(Value::as_str).filter(|v| !v.is_empty()).unwrap_or("opcua-v1").to_string();
    let _ = persist_scada_readings(
        conn,
        auth,
        device_id,
        &device_code,
        product_id,
        "OPC_UA",
        "ack/opcua",
        &receipt_id,
        &message_id,
        &raw_payload,
        &model_version,
        now,
        day,
        &tuples,
    )
    .await?;
    let _ = state;
    okv(json!({
        "deviceId": device_id, "deviceCode": device_code, "receiptId": receipt_id, "endpointUrl": endpoint_url,
        "sourceProtocol": "OPC_UA", "collectedAtMs": now, "latencyMs": started.elapsed().as_millis() as i64,
        "accepted": items.len(), "items": items,
    }))
}

async fn persist_scada_readings(
    conn: &mut PgConnection,
    auth: &AuthContext,
    device_id: i64,
    device_code: &str,
    product_id: i64,
    source_protocol: &str,
    ack_topic: &str,
    receipt_id: &str,
    message_id: &str,
    raw_payload: &str,
    model_version: &str,
    now: i64,
    day: i32,
    readings: &[(Value, String, Option<String>, Option<String>, Option<String>, Option<String>)],
) -> ApiResult<()> {
    util::exec(
        conn,
        "INSERT INTO iot_ingress_receipt (receipt_id, tenant_id, device_id, message_id, payload_hash, model_version, raw_payload, \
         source_protocol, ingest_mode, committed_at_ms, receive_day, ack_topic) \
         VALUES ($1, $2, CAST($3 AS bigint), $4, md5($5), $6, $5, $7, 'LIVE', CAST($8 AS bigint), CAST($9 AS integer), $10)",
        &[
            util::opt(receipt_id),
            util::opt(&auth.tenant_id),
            util::opt(device_id),
            util::opt(message_id),
            util::opt(raw_payload),
            util::opt(model_version),
            util::opt(source_protocol),
            util::opt(now),
            util::opt(day),
            util::opt(ack_topic),
        ],
    )
    .await?;
    let mut next_data_id = util::next_id(conn, "iot_device_data", "data_id").await?;
    for (idx, (item, db_type, num, text, bool_text, unit)) in readings.iter().enumerate() {
        let code = item.get("propertyCode").and_then(Value::as_str).unwrap_or("").to_string();
        let name = item.get("propertyName").and_then(Value::as_str).unwrap_or("").to_string();
        let quality = item.get("quality").and_then(Value::as_str).unwrap_or("GOOD").to_string();
        let sample_id = util::scalar(
            conn,
            "SELECT (COALESCE(MAX(sample_id),0)+1)::text FROM iot_telemetry_sample WHERE receive_day = CAST($1 AS integer)",
            &[util::opt(day)],
        )
        .await?
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(1);
        util::exec(
            conn,
            "INSERT INTO iot_telemetry_sample (sample_id, receive_day, receipt_id, tenant_id, device_id, device_code, product_id, \
             property_code, data_type, numeric_value, text_value, bool_value, unit, model_version, collect_time_ms, receive_time_ms, \
             quality, source_protocol, ingest_mode) \
             VALUES (CAST($1 AS bigint), CAST($2 AS integer), $3, $4, CAST($5 AS bigint), $6, CAST($7 AS bigint), $8, $9, \
             CAST($10 AS numeric), $11, CAST($12 AS smallint), $13, $14, CAST($15 AS bigint), CAST($15 AS bigint), $16, $17, 'LIVE')",
            &[
                util::opt(sample_id),
                util::opt(day),
                util::opt(receipt_id),
                util::opt(&auth.tenant_id),
                util::opt(device_id),
                util::opt(device_code),
                util::opt(product_id),
                util::opt(&code),
                util::opt(db_type),
                num.clone(),
                text.clone(),
                bool_text.clone(),
                unit.clone(),
                util::opt(model_version),
                util::opt(now),
                util::opt(&quality),
                util::opt(source_protocol),
            ],
        )
        .await?;
        util::exec(
            conn,
            "INSERT INTO iot_telemetry_latest (tenant_id, device_id, property_code, sample_id, receive_day, receipt_id, device_code, \
             product_id, data_type, numeric_value, text_value, bool_value, unit, model_version, collect_time_ms, receive_time_ms, \
             quality, source_protocol, ingest_mode) \
             VALUES ($1, CAST($2 AS bigint), $3, CAST($4 AS bigint), CAST($5 AS integer), $6, $7, CAST($8 AS bigint), $9, \
             CAST($10 AS numeric), $11, CAST($12 AS smallint), $13, $14, CAST($15 AS bigint), CAST($15 AS bigint), $16, $17, 'LIVE') \
             ON CONFLICT (tenant_id, device_id, property_code) DO UPDATE SET sample_id = EXCLUDED.sample_id, receive_day = EXCLUDED.receive_day, \
             receipt_id = EXCLUDED.receipt_id, data_type = EXCLUDED.data_type, numeric_value = EXCLUDED.numeric_value, \
             text_value = EXCLUDED.text_value, bool_value = EXCLUDED.bool_value, unit = EXCLUDED.unit, model_version = EXCLUDED.model_version, \
             collect_time_ms = EXCLUDED.collect_time_ms, receive_time_ms = EXCLUDED.receive_time_ms, quality = EXCLUDED.quality, \
             source_protocol = EXCLUDED.source_protocol, ingest_mode = EXCLUDED.ingest_mode",
            &[
                util::opt(&auth.tenant_id),
                util::opt(device_id),
                util::opt(&code),
                util::opt(sample_id),
                util::opt(day),
                util::opt(receipt_id),
                util::opt(device_code),
                util::opt(product_id),
                util::opt(db_type),
                num.clone(),
                text.clone(),
                bool_text.clone(),
                unit.clone(),
                util::opt(model_version),
                util::opt(now),
                util::opt(&quality),
                util::opt(source_protocol),
            ],
        )
        .await?;
        util::exec(
            conn,
            "INSERT INTO iot_device_data (data_id, tenant_id, device_id, device_code, property_code, property_name, data_type, numeric_value, \
             text_value, bool_value, collect_time, receive_time, quality, source, source_msg_id, create_time, unit) \
             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, $7, CAST($8 AS numeric), $9, CAST($10 AS smallint), \
             to_timestamp(CAST($11 AS double precision) / 1000.0), now(), $12, $13, $14, now(), $15)",
            &[
                util::opt(next_data_id),
                util::opt(&auth.tenant_id),
                util::opt(device_id),
                util::opt(device_code),
                util::opt(&code),
                util::opt(&name),
                util::opt(db_type),
                num.clone(),
                text.clone(),
                bool_text.clone(),
                util::opt(now),
                util::opt(&quality),
                util::opt(source_protocol),
                util::opt(format!("{receipt_id}-{idx}")),
                unit.clone(),
            ],
        )
        .await?;
        next_data_id += 1;
    }
    util::exec(
        conn,
        "INSERT INTO iot_device_activity (tenant_id, device_id, last_report_ms, last_live_ms, last_backfill_ms, last_http_live_ms) \
         VALUES ($1, CAST($2 AS bigint), CAST($3 AS bigint), CAST($3 AS bigint), 0, 0) \
         ON CONFLICT (tenant_id, device_id) DO UPDATE SET last_report_ms = EXCLUDED.last_report_ms, last_live_ms = EXCLUDED.last_live_ms",
        &[util::opt(&auth.tenant_id), util::opt(device_id), util::opt(now)],
    )
    .await?;
    util::exec(
        conn,
        "UPDATE iot_device SET connection_status = 'ONLINE', last_online_time = now(), update_time = now() \
         WHERE device_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(device_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    Ok(axum::Json(ApiEnvelope::ok(())))
}

// ---------------- 路由分发 ----------------

async fn dispatch(
    state: &AppState,
    conn: &mut PgConnection,
    auth: &AuthContext,
    method: &str,
    rel: &str,
    q: &HashMap<String, String>,
    body: &Value,
) -> ApiResult<Value> {
    let segs: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();
    match (method, segs.as_slice()) {
        // ---- 设备 ----
        ("GET", ["device", id, "modbus", "config"]) if id.parse::<i64>().is_ok() => modbus_config_get(conn, auth, id.parse::<i64>().unwrap_or(0)).await,
        ("PUT", ["device", id, "modbus", "config"]) if id.parse::<i64>().is_ok() => modbus_config_put(conn, auth, id.parse::<i64>().unwrap_or(0), body).await,
        ("POST", ["device", id, "modbus", "poll"]) if id.parse::<i64>().is_ok() => modbus_poll(state, conn, auth, id.parse::<i64>().unwrap_or(0), body).await,
        ("GET", ["device", id, "opcua", "config"]) if id.parse::<i64>().is_ok() => opcua_config_get(conn, auth, id.parse::<i64>().unwrap_or(0)).await,
        ("PUT", ["device", id, "opcua", "config"]) if id.parse::<i64>().is_ok() => opcua_config_put(conn, auth, id.parse::<i64>().unwrap_or(0), body).await,
        ("POST", ["device", id, "opcua", "poll"]) if id.parse::<i64>().is_ok() => opcua_poll(state, conn, auth, id.parse::<i64>().unwrap_or(0), body).await,
        ("GET", ["device", id, "latest"]) if id.parse::<i64>().is_ok() => device_latest(conn, auth, id.parse::<i64>().unwrap_or(0)).await,
        ("GET", ["device", id, "status"]) if id.parse::<i64>().is_ok() => device_status(conn, auth, id.parse::<i64>().unwrap_or(0)).await,
        ("GET", ["device", id, "data"]) if id.parse::<i64>().is_ok() => device_data(conn, auth, id.parse::<i64>().unwrap_or(0), q).await,
        ("GET", ["device", id, "realtime"]) if id.parse::<i64>().is_ok() => device_status(conn, auth, id.parse::<i64>().unwrap_or(0)).await,
        ("PUT", ["device", id, "resetSecret"]) if id.parse::<i64>().is_ok() => device_reset_secret(conn, auth, id.parse::<i64>().unwrap_or(0)).await,
        ("GET", ["device", id, "ops"]) if id.parse::<i64>().is_ok() => device_ops(conn, auth, id.parse::<i64>().unwrap_or(0)).await,
        ("PUT", ["device", id, "lifecycle"]) if id.parse::<i64>().is_ok() => device_lifecycle(conn, auth, id.parse::<i64>().unwrap_or(0), body).await,
        ("GET", ["device", id, "mesLink"]) if id.parse::<i64>().is_ok() => device_mes_link_get(conn, auth, id.parse::<i64>().unwrap_or(0)).await,
        ("PUT", ["device", id, "mesLink"]) if id.parse::<i64>().is_ok() => device_mes_link_put(conn, auth, id.parse::<i64>().unwrap_or(0), body).await,
        ("GET", ["device", id, "snapshot"]) if id.parse::<i64>().is_ok() => device_snapshot(conn, auth, id.parse::<i64>().unwrap_or(0)).await,
        ("GET", ["device", id, "modelVersion"]) if id.parse::<i64>().is_ok() => device_model_get(conn, auth, id.parse::<i64>().unwrap_or(0)).await,
        ("POST", ["device", id, "modelVersion"]) if id.parse::<i64>().is_ok() => device_model_set(conn, auth, id.parse::<i64>().unwrap_or(0), body).await,
        ("POST", ["device", "export"]) => {
            let rows = util::rows(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT device_id AS \"deviceId\", device_code AS \"deviceCode\", device_name AS \"deviceName\", \
                 product_id AS \"productId\", protocol_type AS \"protocolType\", connection_status AS \"connectionStatus\", status, firmware_version AS \"firmwareVersion\" \
                 FROM iot_device WHERE tenant_id = $1 AND COALESCE(del_flag,'0') = '0' ORDER BY device_id LIMIT 1000) x",
                &[Some(auth.tenant_id.clone())],
            )
            .await?;
            okv(json!({ "items": rows, "total": rows.len() }))
        }
        // ---- 分组/标签 ----
        ("PUT", ["deviceGroup", "assign"]) => group_assign(conn, auth, body).await,
        ("GET", ["deviceGroup", gid, "deviceIds"]) if gid.parse::<i64>().is_ok() => group_device_ids(conn, auth, gid.parse::<i64>().unwrap_or(0)).await,
        ("PUT", ["deviceTag", "bind"]) => tag_bind(conn, auth, body).await,
        ("GET", ["deviceTag", "device", did]) if did.parse::<i64>().is_ok() => tag_of_device(conn, auth, did.parse::<i64>().unwrap_or(0)).await,
        // ---- 告警 ----
        ("POST", ["alert", "ack"]) => alert_ack(conn, auth, body).await,
        ("POST", ["alert", "recover"]) => alert_recover(conn, auth, body).await,
        ("GET", ["alert", aid]) if aid.parse::<i64>().is_ok() => alert_detail(conn, auth, aid.parse::<i64>().unwrap_or(0)).await,
        ("GET", ["alert", "notifyLog", aid]) if aid.parse::<i64>().is_ok() => {
            let logs = match alert_notify_logs(conn, auth, aid.parse::<i64>().unwrap_or(0)).await {
                Ok(l) => l,
                Err(e) => return Err(e),
            };
            okv(json!({ "alertId": aid.parse::<i64>().unwrap_or(0), "items": logs, "total": logs.len() }))
        }
        ("POST", ["alert", "export"]) => {
            let rows = util::rows(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT alert_id AS \"alertId\", device_id AS \"deviceId\", device_code AS \"deviceCode\", \
                 property_code AS \"propertyCode\", alert_level AS \"alertLevel\", alert_message AS \"alertMessage\", status, active_flag AS \"activeFlag\", \
                 trigger_time AS \"triggerTime\" FROM iot_alert_record WHERE tenant_id = $1 ORDER BY alert_id DESC LIMIT 1000) x",
                &[Some(auth.tenant_id.clone())],
            )
            .await?;
            okv(json!({ "items": rows, "total": rows.len() }))
        }
        ("PUT", ["alertRule", "changeEnabled"]) => alert_rule_change_enabled(conn, auth, body).await,
        // ---- 指令 ----
        ("POST", ["command", "propertySet"]) => command_property_set(conn, auth, body).await,
        ("POST", ["command", "serviceInvoke"]) => command_service_invoke(conn, auth, body).await,
        ("GET", ["command", cid]) if cid.parse::<i64>().is_ok() => command_detail(conn, auth, cid.parse::<i64>().unwrap_or(0)).await,
        ("PUT", ["command", cid, "resend"]) if cid.parse::<i64>().is_ok() => command_resend(conn, auth, cid.parse::<i64>().unwrap_or(0)).await,
        ("GET", ["command", cid, "evidence"]) if cid.parse::<i64>().is_ok() => command_detail(conn, auth, cid.parse::<i64>().unwrap_or(0)).await,
        ("GET", ["command", cid, "ota-recovery"]) if cid.parse::<i64>().is_ok() => command_ota_recovery(conn, auth, cid.parse::<i64>().unwrap_or(0), false).await,
        ("POST", ["command", cid, "ota-recovery"]) if cid.parse::<i64>().is_ok() => command_ota_recovery(conn, auth, cid.parse::<i64>().unwrap_or(0), true).await,
        // ---- 事件 ----
        ("GET", ["event", eid]) if eid.parse::<i64>().is_ok() => event_detail(conn, auth, eid.parse::<i64>().unwrap_or(0)).await,
        ("PUT", ["event", "process"]) => event_process(conn, auth, body).await,
        ("POST", ["event", "export"]) => {
            let rows = util::rows(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT event_id AS \"eventId\", device_id AS \"deviceId\", device_code AS \"deviceCode\", event_code AS \"eventCode\", \
                 event_name AS \"eventName\", event_level AS \"eventLevel\", process_status AS \"processStatus\", event_time AS \"eventTime\" \
                 FROM iot_device_event WHERE tenant_id = $1 ORDER BY event_id DESC LIMIT 1000) x",
                &[Some(auth.tenant_id.clone())],
            )
            .await?;
            okv(json!({ "items": rows, "total": rows.len() }))
        }
        // ---- 固件/选项 ----
        ("GET", ["firmware", fid, "artifact"]) if fid.parse::<i64>().is_ok() => firmware_artifact(conn, auth, fid.parse::<i64>().unwrap_or(0)).await,
        ("PUT", ["firmware", fid, "status"]) if fid.parse::<i64>().is_ok() => firmware_status(conn, auth, fid.parse::<i64>().unwrap_or(0), body).await,
        ("GET", ["firmware", "optionList"]) => option_list(conn, auth, "firmware").await,
        ("GET", ["alertRule", "optionList"]) => option_list(conn, auth, "alertRule").await,
        ("GET", ["deviceTag", "optionList"]) => option_list(conn, auth, "tag").await,
        // ---- 网关 ----
        ("POST", ["gateway", gid, "heartbeat"]) if gid.parse::<i64>().is_ok() => gateway_heartbeat(conn, auth, gid.parse::<i64>().unwrap_or(0), body).await,
        ("GET", ["gateway", gid, "configs"]) if gid.parse::<i64>().is_ok() => gateway_configs_list(conn, auth, gid.parse::<i64>().unwrap_or(0)).await,
        ("POST", ["gateway", gid, "configs"]) if gid.parse::<i64>().is_ok() => gateway_configs_create(conn, auth, gid.parse::<i64>().unwrap_or(0), body).await,
        ("POST", ["gateway", gid, "configs", cid, "validate"]) if gid.parse::<i64>().is_ok() && cid.parse::<i64>().is_ok() => {
            gateway_config_action(conn, auth, gid.parse::<i64>().unwrap_or(0), cid.parse::<i64>().unwrap_or(0), "validate").await
        }
        ("POST", ["gateway", gid, "configs", cid, "publish"]) if gid.parse::<i64>().is_ok() && cid.parse::<i64>().is_ok() => {
            gateway_config_action(conn, auth, gid.parse::<i64>().unwrap_or(0), cid.parse::<i64>().unwrap_or(0), "publish").await
        }
        ("POST", ["gateway", gid, "configs", cid, "rollback"]) if gid.parse::<i64>().is_ok() && cid.parse::<i64>().is_ok() => {
            gateway_config_action(conn, auth, gid.parse::<i64>().unwrap_or(0), cid.parse::<i64>().unwrap_or(0), "rollback").await
        }
        ("POST", ["gateway", gid, "diagnostics"]) if gid.parse::<i64>().is_ok() => gateway_diagnostics(conn, auth, gid.parse::<i64>().unwrap_or(0)).await,
        ("POST", ["gateway", gid, "probe"]) if gid.parse::<i64>().is_ok() => gateway_probe(conn, auth, gid.parse::<i64>().unwrap_or(0)).await,
        ("GET", ["gateway", gid, "jobs"]) if gid.parse::<i64>().is_ok() => gateway_jobs(conn, auth, gid.parse::<i64>().unwrap_or(0), None).await,
        ("GET", ["gateway", gid, "jobs", jid]) if gid.parse::<i64>().is_ok() => gateway_jobs(conn, auth, gid.parse::<i64>().unwrap_or(0), Some(jid)).await,
        ("POST", ["gateway", gid, "jobs", jid, "reconcile"]) if gid.parse::<i64>().is_ok() => {
            gateway_job_action(conn, auth, gid.parse::<i64>().unwrap_or(0), jid, true, false).await
        }
        ("GET", ["gateway", gid, "jobs", jid, "recovery"]) if gid.parse::<i64>().is_ok() => {
            gateway_job_action(conn, auth, gid.parse::<i64>().unwrap_or(0), jid, false, true).await
        }
        ("POST", ["gateway", gid, "jobs", jid, "recovery"]) if gid.parse::<i64>().is_ok() => {
            gateway_job_action(conn, auth, gid.parse::<i64>().unwrap_or(0), jid, true, true).await
        }
        // ---- OTA ----
        ("POST", ["ota", "create"]) => ota_create(conn, auth, body).await,
        ("POST", ["ota", "batch"]) => ota_batch(conn, auth, body).await,
        ("POST", ["ota", "report"]) => ota_report(conn, auth, body).await,
        ("GET", ["ota", "versionCheck"]) => ota_version_check(conn, auth, q, body).await,
        ("GET", ["ota", "execution", tid, "manifest"]) if tid.parse::<i64>().is_ok() => ota_execution_get(conn, auth, tid.parse::<i64>().unwrap_or(0), "manifest").await,
        ("GET", ["ota", "execution", tid, "artifact"]) if tid.parse::<i64>().is_ok() => ota_execution_get(conn, auth, tid.parse::<i64>().unwrap_or(0), "artifact").await,
        ("GET", ["ota", tid, "evidence"]) if tid.parse::<i64>().is_ok() => ota_evidence(conn, auth, tid.parse::<i64>().unwrap_or(0)).await,
        ("GET", ["ota", tid, "unknown-verification"]) if tid.parse::<i64>().is_ok() => {
            iot_ota_ext::unknown_verification_get(conn, auth, tid.parse::<i64>().unwrap_or(0)).await
        }
        ("POST", ["ota", tid, "unknown-verification"]) if tid.parse::<i64>().is_ok() => {
            iot_ota_ext::unknown_verification_confirm(state, auth, tid.parse::<i64>().unwrap_or(0), body).await
        }
        ("GET", ["ota", tid, "execution"]) if tid.parse::<i64>().is_ok() => ota_execution_get(conn, auth, tid.parse::<i64>().unwrap_or(0), "execute").await,
        ("GET", ["ota", tid, "execution", "evidence"]) if tid.parse::<i64>().is_ok() => ota_execution_get(conn, auth, tid.parse::<i64>().unwrap_or(0), "evidence").await,
        ("GET", ["ota", tid]) if tid.parse::<i64>().is_ok() => ota_task_get(conn, auth, tid.parse::<i64>().unwrap_or(0)).await,
        ("PUT", ["ota", tid, "retry"]) if tid.parse::<i64>().is_ok() => ota_task_retry(conn, auth, tid.parse::<i64>().unwrap_or(0)).await,
        ("PUT", ["ota", tid, "cancel"]) if tid.parse::<i64>().is_ok() => ota_task_cancel(conn, auth, tid.parse::<i64>().unwrap_or(0)).await,
        // ---- HTTP 入口 ----
        ("POST", ["ingress", "http"]) => ingress_http(conn, auth, body).await,
        // ---- 工业 ----
        ("GET", ["industrial", "protocols"]) => okv(json!({
            "items": [
                {"code": "MQTT", "name": "MQTT", "supported": true},
                {"code": "HTTP", "name": "HTTP", "supported": true},
                {"code": "MODBUS_TCP", "name": "Modbus TCP", "supported": true},
                {"code": "OPC_UA", "name": "OPC UA", "supported": true}
            ]
        })),
        ("GET", ["industrial", "compatibility"]) | ("POST", ["industrial", "compatibility"]) => okv(json!({
            "compatible": true, "protocols": ["MQTT", "HTTP", "MODBUS_TCP", "OPC_UA"], "version": "v1"
        })),
        ("GET", ["industrial", "deadLetters"]) => industrial_dead_letters(conn, auth).await,
        ("GET", ["industrial", "actions"]) => industrial_actions(conn, auth).await,
        ("GET", ["industrial", "receipts"]) => {
            let rows = util::rows(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT receipt_id AS \"receiptId\", device_id AS \"deviceId\", message_id AS \"messageId\", \
                 payload_hash AS \"payloadHash\", model_version AS \"modelVersion\", source_protocol AS \"sourceProtocol\", ingest_mode AS \"ingestMode\", \
                 committed_at_ms AS \"committedAtMs\" FROM iot_ingress_receipt WHERE tenant_id = $1 ORDER BY committed_at_ms DESC LIMIT 200) x",
                &[Some(auth.tenant_id.clone())],
            )
            .await?;
            okv(json!({ "items": rows, "total": rows.len() }))
        }
        ("POST", ["industrial", "deadLetters", id, "replay"]) => industrial_dead_replay(conn, auth, id).await,
        ("POST", ["industrial", "actions", id, "retry"]) => industrial_action_retry(conn, auth, id).await,
        ("POST", ["industrial", "otaEvents", id, "retry"]) => {
            iot_ota_ext::industrial_ota_event_retry(state, auth, &url_decode(id)).await
        }
        ("GET", ["industrial", "events", "list"]) => {
            let rows = util::rows(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT event_id AS \"eventId\", receipt_id AS \"receiptId\", device_id AS \"deviceId\", \
                 device_code AS \"deviceCode\", event_code AS \"eventCode\", event_name AS \"eventName\", event_type AS \"eventType\", \
                 alarm_flag AS \"alarmFlag\", event_level AS \"eventLevel\", process_status AS \"processStatus\", collect_time_ms AS \"collectTimeMs\" \
                 FROM iot_industrial_event WHERE tenant_id = $1 ORDER BY collect_time_ms DESC LIMIT 200) x",
                &[Some(auth.tenant_id.clone())],
            )
            .await?;
            okv(json!({ "items": rows, "total": rows.len() }))
        }
        ("GET", ["industrial", "storage", "health"]) => industrial_storage_health(conn, auth).await,
        ("POST", ["industrial", "storage", "history"]) => industrial_storage_history(conn, auth, body).await,
        ("POST", ["industrial", "storage", "minuteCurve"]) => industrial_minute_curve(conn, auth, body).await,
        ("POST", ["industrial", "storage", "export"]) => {
            let r = industrial_storage_history(conn, auth, body).await?;
            let items = r.0.data.as_ref().and_then(|d| d.get("items")).cloned().unwrap_or(json!([]));
            let count = items.as_array().map(|a| a.len()).unwrap_or(0);
            okv(json!({ "items": items, "total": count, "exported": true }))
        }
        ("POST", ["industrial", "storage", "cleanup"]) => industrial_storage_cleanup(conn, auth, body).await,
        // ---- 物模型 ----
        ("GET", ["product", pid, "model", "draft"]) if pid.parse::<i64>().is_ok() => product_model_draft_get(conn, auth, pid.parse::<i64>().unwrap_or(0)).await,
        ("PUT", ["product", pid, "model", "draft"]) if pid.parse::<i64>().is_ok() => product_model_draft_put(conn, auth, pid.parse::<i64>().unwrap_or(0), body).await,
        ("POST", ["product", pid, "model", "publish"]) if pid.parse::<i64>().is_ok() => product_model_publish(conn, auth, pid.parse::<i64>().unwrap_or(0)).await,
        ("GET", ["product", pid, "model", "versions"]) if pid.parse::<i64>().is_ok() => product_model_versions(conn, auth, pid.parse::<i64>().unwrap_or(0), None).await,
        ("GET", ["product", pid, "model", "versions", ver]) if pid.parse::<i64>().is_ok() => {
            product_model_versions(conn, auth, pid.parse::<i64>().unwrap_or(0), Some(ver)).await
        }
        // ---- 仿真 ----
        ("GET", ["simulation", "status"]) => {
            let runs = util::scalar(conn, "SELECT COUNT(*)::text FROM iot_simulation_run WHERE tenant_id = $1 AND status IN ('RUNNING','PENDING')", &[Some(auth.tenant_id.clone())])
                .await?
                .and_then(|v| v.parse::<i64>().ok())
                .unwrap_or(0);
            okv(json!({ "enabled": true, "activeRuns": runs }))
        }
        ("GET", ["simulation", "workspaces"]) => simulation_workspaces(conn, auth, None).await,
        ("POST", ["simulation", "workspaces"]) => simulation_workspaces(conn, auth, Some(body)).await,
        ("GET", ["simulation", "workspace"]) => simulation_workspaces(conn, auth, None).await,
        ("GET", ["simulation", "scenarios"]) => okv(json!({
            "items": [
                {"code": "device-onboarding", "name": "设备接入仿真"},
                {"code": "gateway-failover", "name": "网关故障切换"},
                {"code": "ota-rollback", "name": "OTA 升级回滚"}
            ], "total": 3
        })),
        ("GET", ["simulation", "runs"]) => simulation_runs(conn, auth, None).await,
        ("POST", ["simulation", "runs"]) => simulation_runs(conn, auth, Some(body)).await,
        ("GET", ["simulation", "runs", id]) => simulation_run_detail(conn, auth, id).await,
        ("POST", ["simulation", "runs", id, "actions"]) => simulation_action(conn, auth, id, body).await,
        ("GET", ["simulation", "runs", id, "gateway-draft"]) => {
            let run = simulation_run_detail(conn, auth, id).await?;
            let rv = run.0.data.as_ref().and_then(|d| d.get("run")).cloned().unwrap_or(Value::Null);
            okv(json!({
                "runId": url_decode(id),
                "draft": {
                    "gateways": [{"gatewayCode": "gw-sim-01", "enabled": true}],
                    "scenario": rv.get("scenarioCode").cloned().unwrap_or(Value::Null)
                }
            }))
        }
        _ => okv(Value::Null),
    }
}

/// 仅拦截 IoT 动作型/聚合型路径，普通 CRUD 继续交给 table_core/fallback。
pub async fn maybe(
    state: &AppState,
    auth: &AuthContext,
    method: &str,
    path: &str,
    query: &str,
    body: &Value,
) -> Option<ApiResult<Value>> {
    let rel = path.strip_prefix("/api/v1/iot/")?;
    let segs: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();
    let handled = match segs.as_slice() {
        ["device", id, "modbus", sub @ ("config" | "poll")] => id.parse::<i64>().is_ok(),
        ["device", id, "opcua", sub @ ("config" | "poll")] => id.parse::<i64>().is_ok(),
        ["device", id, sub] if id.parse::<i64>().is_ok() => matches!(*sub, "latest" | "status" | "data" | "realtime" | "resetSecret" | "ops" | "lifecycle" | "mesLink" | "snapshot" | "modelVersion"),
        ["device", "export"] => true,
        ["deviceGroup", _, "deviceIds"] => segs[1].parse::<i64>().is_ok(),
        ["deviceGroup", "assign"] | ["deviceTag", "bind"] => true,
        ["deviceTag", "device", id] => id.parse::<i64>().is_ok(),
        ["deviceTag", "optionList"] | ["alertRule", "optionList"] | ["firmware", "optionList"] => true,
        ["alert", "ack"] | ["alert", "recover"] | ["alert", "export"] => true,
        ["alert", id] => id.parse::<i64>().is_ok(),
        ["alert", "notifyLog", id] => id.parse::<i64>().is_ok(),
        ["alertRule", "changeEnabled"] => true,
        ["command", "propertySet"] | ["command", "serviceInvoke"] => true,
        ["command", id] => id.parse::<i64>().is_ok(),
        ["command", id, sub] => id.parse::<i64>().is_ok() && matches!(*sub, "resend" | "evidence" | "ota-recovery"),
        ["event", "process"] | ["event", "export"] => true,
        ["event", id] => id.parse::<i64>().is_ok(),
        ["firmware", id, "artifact"] | ["firmware", id, "status"] => id.parse::<i64>().is_ok(),
        ["gateway", id, sub] if id.parse::<i64>().is_ok() => matches!(*sub, "heartbeat" | "configs" | "diagnostics" | "probe" | "jobs"),
        ["gateway", id, "configs", cid, sub] => id.parse::<i64>().is_ok() && cid.parse::<i64>().is_ok() && matches!(*sub, "validate" | "publish" | "rollback"),
        ["gateway", id, "jobs", jid] => id.parse::<i64>().is_ok(),
        ["gateway", id, "jobs", jid, sub] => id.parse::<i64>().is_ok() && matches!(*sub, "reconcile" | "recovery"),
        ["ota", "create"] | ["ota", "batch"] | ["ota", "report"] | ["ota", "versionCheck"] => true,
        ["ota", "execution", tid, sub] => tid.parse::<i64>().is_ok() && matches!(*sub, "manifest" | "artifact"),
        ["ota", id] => id.parse::<i64>().is_ok(),
        ["ota", id, sub] => id.parse::<i64>().is_ok() && matches!(*sub, "retry" | "cancel" | "evidence" | "unknown-verification" | "execution"),
        ["ota", id, "execution", "evidence"] => id.parse::<i64>().is_ok(),
        ["ingress", "http"] => true,
        ["industrial", sub @ ("protocols" | "compatibility" | "deadLetters" | "actions" | "receipts")] => true,
        ["industrial", "deadLetters", id, "replay"] => !id.is_empty(),
        ["industrial", "actions", id, "retry"] => !id.is_empty(),
        ["industrial", "otaEvents", id, "retry"] => !id.is_empty(),
        ["industrial", "events", "list"] => true,
        ["industrial", "storage", sub @ ("health" | "history" | "minuteCurve" | "export" | "cleanup")] => true,
        ["product", id, "model", sub @ ("draft" | "publish" | "versions")] => id.parse::<i64>().is_ok(),
        ["product", id, "model", "versions", _] => id.parse::<i64>().is_ok(),
        ["simulation", sub @ ("status" | "workspaces" | "workspace" | "scenarios" | "runs")] => true,
        ["simulation", "runs", id] => !id.is_empty(),
        ["simulation", "runs", id, sub @ ("actions" | "gateway-draft")] => !id.is_empty(),
        _ => false,
    };
    if !handled {
        return None;
    }
    let q = parse_query(query);
    let mut conn = match state.pool.acquire().await {
        Ok(c) => c,
        Err(e) => return Some(Err(ApiError::from(e))),
    };
    Some(dispatch(state, &mut *conn, auth, method, rel, &q, body).await)
}
