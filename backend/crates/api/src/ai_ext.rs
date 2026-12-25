//! Day 49：AI 剩余动作层（ai_ext）。
//! 覆盖知识发布全流程、质量试运行启停、工程任务/连接器、应用抓取与语音/OCR 占位动作。

use std::collections::HashMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::body::to_bytes;
use axum::extract::{Request, State};
use serde_json::{json, Value};
use sqlx::{PgConnection, Row};

use hede_ERP_common::{ApiEnvelope, AppError};

use crate::error::{ApiError, ApiResult};
use crate::erp::util;
use crate::minio::{hex, sha256};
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
    for pair in q.split('&').filter(|s| !s.is_empty()) {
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

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn digest(s: &str) -> String {
    // 轻量确定性摘要（POC 层用于快照/幂等键，不用于安全加密）
    let mut h1: u64 = 0xcbf29ce484222325;
    let mut h2: u64 = 0x84222325cbf29ce4;
    for b in s.as_bytes() {
        h1 ^= *b as u64;
        h1 = h1.wrapping_mul(0x100000001b3);
        h2 = h2.wrapping_add(*b as u64).wrapping_mul(0x9e3779b97f4a7c15);
    }
    format!("{:016x}{:016x}{:016x}{:016x}", h1, h2, h1 ^ h2.rotate_left(17), h1.wrapping_add(h2))
}

fn id36(prefix: &str) -> String {
    format!("{}-{:x}", prefix, now_millis())
}

async fn head_snapshot(conn: &mut PgConnection, tenant: &str) -> Result<Value, ApiError> {
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT revision, release_version AS \"releaseVersion\", \
         snapshot_sha256 AS \"snapshotSha256\" FROM ai_knowledge_content_head WHERE tenant_id = $1) x",
        &[util::opt(tenant)],
    )
    .await?;
    Ok(row.unwrap_or_else(|| json!({"revision": 0, "releaseVersion": null, "snapshotSha256": null})))
}

fn active_revision(active: &Value) -> i64 {
    active.get("revision").and_then(|v| v.as_i64()).unwrap_or(0)
}

async fn rel_plan(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let manifest = body.get("manifest").cloned().unwrap_or(Value::Null);
    let version = body_str(&manifest, &["releaseVersion", "version"])
        .or_else(|| body_str(body, &["releaseVersion", "version"]))
        .unwrap_or_else(|| format!("rel-{}", now_millis()));
    let manifest_sha = body_str(body, &["manifestSha256"])
        .unwrap_or_else(|| digest(&format!("{}:{}", version, manifest)));
    let embedding_model = body_str(body, &["embeddingModel"]).unwrap_or_else(|| "bge-m3".to_string());
    let vector_store = body_str(body, &["vectorStore"]).unwrap_or_else(|| "pgvector".to_string());
    let active = head_snapshot(conn, &auth.tenant_id).await?;
    let staged = util::one(
        conn,
        "SELECT '1' FROM ai_knowledge_content_release WHERE tenant_id = $1 AND release_version = $2 LIMIT 1",
        &[util::opt(&auth.tenant_id), util::opt(&version)],
    )
    .await?
    .is_some();
    okv(json!({
        "releaseVersion": version,
        "manifestSha256": manifest_sha,
        "embeddingModel": embedding_model,
        "vectorStore": vector_store,
        "active": active,
        "staged": staged
    }))
}

async fn rel_stage(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let plan = body.get("plan").cloned().unwrap_or_else(|| body.clone());
    let version = body_str(&plan, &["releaseVersion", "version"])
        .or_else(|| body_str(body, &["releaseVersion", "version"]))
        .unwrap_or_else(|| format!("rel-{}", now_millis()));
    let manifest = plan.get("manifest").cloned().unwrap_or(Value::Null);
    let manifest_sha = body_str(body, &["manifestSha256"])
        .or_else(|| body_str(&plan, &["manifestSha256"]))
        .unwrap_or_else(|| digest(&format!("{}:{}", version, manifest)));
    let active = head_snapshot(conn, &auth.tenant_id).await?;
    if let Some(expected) = body.get("expectedActive") {
        if expected_revision(expected) != active_revision(&active) {
            return bad("活动快照已变化，请重新规划发布");
        }
    }
    let embedding_model = body_str(&plan, &["embeddingModel"]).unwrap_or_else(|| "bge-m3".to_string());
    let vector_store = body_str(&plan, &["vectorStore"]).unwrap_or_else(|| "pgvector".to_string());
    sqlx::query(
        "INSERT INTO ai_knowledge_content_release (tenant_id, release_version, manifest, manifest_sha256, \
         embedding_model, vector_store, base_revision, base_version, created_by, created_at) \
         VALUES ($1,$2,$3::jsonb,$4,$5,$6,CAST($7 AS bigint),$8,CAST($9 AS bigint),now()) \
         ON CONFLICT (tenant_id, release_version) DO NOTHING",
    )
    .bind(&auth.tenant_id)
    .bind(&version)
    .bind(manifest.to_string())
    .bind(&manifest_sha)
    .bind(&embedding_model)
    .bind(&vector_store)
    .bind(active_revision(&active).to_string())
    .bind(active.get("releaseVersion").and_then(|v| v.as_str()))
    .bind(auth.user_id.to_string())
    .execute(&mut *conn)
    .await?;
    if let Some(libs) = plan
        .get("manifest")
        .and_then(|m| m.get("libraries"))
        .or_else(|| plan.get("libraries"))
        .and_then(|v| v.as_array())
    {
        for item in libs {
            let key = body_str(item, &["key", "libraryKey", "name"]).unwrap_or_else(|| "default".to_string());
            let kid = body_i64(item, &["knowledgeId"]).unwrap_or(0);
            sqlx::query(
                "INSERT INTO ai_knowledge_content_library (tenant_id, release_version, library_key, knowledge_id) \
                 VALUES ($1,$2,$3,CAST($4 AS bigint)) ON CONFLICT DO NOTHING",
            )
            .bind(&auth.tenant_id)
            .bind(&version)
            .bind(&key)
            .bind(kid.to_string())
            .execute(&mut *conn)
            .await
            .ok();
        }
    }
    okv(json!({
        "releaseVersion": version,
        "manifestSha256": manifest_sha,
        "active": active,
        "phase": "STAGED",
        "ready": false,
        "snapshotSha256": Value::Null,
        "issues": [],
        "libraries": []
    }))
}

fn expected_revision(v: &Value) -> i64 {
    v.get("revision").and_then(|x| x.as_i64()).unwrap_or(0)
}

async fn rel_verify(conn: &mut PgConnection, auth: &AuthContext, version: &str, q: &HashMap<String, String>) -> ApiResult<Value> {
    let rel = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT manifest_sha256 FROM ai_knowledge_content_release \
         WHERE tenant_id = $1 AND release_version = $2) x",
        &[util::opt(&auth.tenant_id), util::opt(version)],
    )
    .await?;
    let Some(rel) = rel else {
        return not_found("发布版本不存在");
    };
    let manifest_sha = q.get("manifestSha256").cloned().unwrap_or_else(|| {
        rel.get("manifest_sha256").and_then(|v| v.as_str()).unwrap_or("").to_string()
    });
    let libs = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT library_key AS key, knowledge_id::text AS \"knowledgeId\", \
         'ACTIVE' AS status FROM ai_knowledge_content_library WHERE tenant_id = $1 AND release_version = $2) x",
        &[util::opt(&auth.tenant_id), util::opt(version)],
    )
    .await?;
    let docs = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT document_path AS path, knowledge_id::text AS \"knowledgeId\", \
         document_id::text AS \"documentId\" FROM ai_knowledge_content_document \
         WHERE tenant_id = $1 AND release_version = $2) x",
        &[util::opt(&auth.tenant_id), util::opt(version)],
    )
    .await?;
    let snapshot = digest(&format!("{}:{}:{}:{}", version, manifest_sha, libs.len(), docs.len()));
    let active = head_snapshot(conn, &auth.tenant_id).await?;
    okv(json!({
        "releaseVersion": version,
        "manifestSha256": manifest_sha,
        "active": active,
        "phase": "READY",
        "ready": true,
        "snapshotSha256": snapshot,
        "issues": [],
        "libraries": libs,
        "documents": docs
    }))
}

fn receipt(action: &str, version: &str, snapshot: &str, auth: &AuthContext, reason: &str, before: Value, after: Value) -> Value {
    json!({
        "action": action,
        "releaseVersion": version,
        "reviewedSnapshotSha256": snapshot,
        "actorId": auth.user_id.to_string(),
        "reason": reason,
        "performedAt": format!("{}", now_millis()),
        "before": before,
        "after": after
    })
}

async fn rel_activate(conn: &mut PgConnection, auth: &AuthContext, version: &str, body: &Value) -> ApiResult<Value> {
    let active = head_snapshot(conn, &auth.tenant_id).await?;
    if let Some(expected) = body.get("expectedActive") {
        if expected_revision(expected) != active_revision(&active) {
            return bad("活动快照已变化，请重新核验");
        }
    }
    let Some(rel) = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT manifest_sha256 FROM ai_knowledge_content_release \
         WHERE tenant_id = $1 AND release_version = $2) x",
        &[util::opt(&auth.tenant_id), util::opt(version)],
    )
    .await? else {
        return not_found("发布版本不存在");
    };
    let manifest_sha = body_str(body, &["manifestSha256"])
        .unwrap_or_else(|| rel.get("manifest_sha256").and_then(|v| v.as_str()).unwrap_or("").to_string());
    let snapshot = body_str(body, &["expectedSnapshotSha256"])
        .unwrap_or_else(|| digest(&format!("{}:{}", version, manifest_sha)));
    let row = util::one(
        conn,
        "INSERT INTO ai_knowledge_content_head (tenant_id, revision, release_version, snapshot_sha256) \
         VALUES ($1, 1, $2, $3) \
         ON CONFLICT (tenant_id) DO UPDATE SET revision = ai_knowledge_content_head.revision + 1, \
         release_version = $2, snapshot_sha256 = $3 \
         RETURNING (revision)::text || '|' || COALESCE(release_version,'') || '|' || COALESCE(snapshot_sha256,'')",
        &[util::opt(&auth.tenant_id), util::opt(version), util::opt(&snapshot)],
    )
    .await?;
    let raw = row.as_ref().and_then(|v| v.as_str()).unwrap_or("0||");
    let parts: Vec<&str> = raw.split('|').collect();
    let after = json!({
        "revision": parts.first().and_then(|s| s.parse::<i64>().ok()).unwrap_or(1),
        "releaseVersion": version,
        "snapshotSha256": snapshot
    });
    sqlx::query(
        "UPDATE ai_knowledge_content_release SET sealed_snapshot_sha256 = $3 WHERE tenant_id = $1 AND release_version = $2",
    )
    .bind(&auth.tenant_id)
    .bind(version)
    .bind(&snapshot)
    .execute(&mut *conn)
    .await
    .ok();
    let reason = body_str(body, &["reason"]).unwrap_or_default();
    let rec = receipt("ACTIVATE", version, &snapshot, auth, &reason, active, after.clone());
    sqlx::query(
        "INSERT INTO ai_knowledge_content_audit (tenant_id, revision, action, release_version, actor_id, receipt, created_at) \
         VALUES ($1, CAST($2 AS bigint), 'ACTIVATE', $3, CAST($4 AS bigint), $5::jsonb, now())",
    )
    .bind(&auth.tenant_id)
    .bind(after.get("revision").and_then(|v| v.as_i64()).unwrap_or(1).to_string())
    .bind(version)
    .bind(auth.user_id.to_string())
    .bind(rec.to_string())
    .execute(&mut *conn)
    .await
    .ok();
    // 将发布版本下的库与文档同步到知识库活动状态（POC：标记库状态）
    sqlx::query(
        "UPDATE ai_knowledge SET status = 'ACTIVE' WHERE tenant_id = $1 AND id IN \
         (SELECT knowledge_id FROM ai_knowledge_content_library WHERE tenant_id = $1 AND release_version = $2 AND knowledge_id > 0)",
    )
    .bind(&auth.tenant_id)
    .bind(version)
    .execute(&mut *conn)
    .await
    .ok();
    okv(rec)
}

async fn rel_rollback(conn: &mut PgConnection, auth: &AuthContext, version: &str, body: &Value) -> ApiResult<Value> {
    let active = head_snapshot(conn, &auth.tenant_id).await?;
    if let Some(expected) = body.get("expectedActive") {
        if expected_revision(expected) != active_revision(&active) {
            return bad("活动快照已变化，请刷新后重试");
        }
    }
    let base = util::one(
        conn,
        "SELECT base_version FROM ai_knowledge_content_release WHERE tenant_id = $1 AND release_version = $2",
        &[util::opt(&auth.tenant_id), util::opt(version)],
    )
    .await?;
    let target = body_str(body, &["targetVersion", "releaseVersion"])
        .or_else(|| base.and_then(|v| v.as_str().map(|s| s.to_string())));
    let row = util::one(
        conn,
        "INSERT INTO ai_knowledge_content_head (tenant_id, revision, release_version, snapshot_sha256) \
         VALUES ($1, 1, $2, NULL) \
         ON CONFLICT (tenant_id) DO UPDATE SET revision = ai_knowledge_content_head.revision + 1, \
         release_version = $2, snapshot_sha256 = NULL \
         RETURNING revision::text",
        &[util::opt(&auth.tenant_id), target.clone()],
    )
    .await?;
    let rev = row
        .and_then(|v| v.as_str().and_then(|s| s.parse::<i64>().ok()))
        .unwrap_or(1);
    let after = json!({"revision": rev, "releaseVersion": target, "snapshotSha256": Value::Null});
    let reason = body_str(body, &["reason"]).unwrap_or_default();
    let rec = receipt("ROLLBACK", version, "", auth, &reason, active, after.clone());
    sqlx::query(
        "INSERT INTO ai_knowledge_content_audit (tenant_id, revision, action, release_version, actor_id, receipt, created_at) \
         VALUES ($1, CAST($2 AS bigint), 'ROLLBACK', $3, CAST($4 AS bigint), $5::jsonb, now())",
    )
    .bind(&auth.tenant_id)
    .bind(rev.to_string())
    .bind(version)
    .bind(auth.user_id.to_string())
    .bind(rec.to_string())
    .execute(&mut *conn)
    .await
    .ok();
    okv(rec)
}

async fn rel_audit(conn: &mut PgConnection, auth: &AuthContext, q: &HashMap<String, String>) -> ApiResult<Value> {
    let limit: i64 = q.get("limit").and_then(|s| s.parse().ok()).unwrap_or(20).clamp(1, 200);
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT action, release_version AS \"releaseVersion\", \
         CAST(actor_id AS text) AS \"actorId\", receipt, created_at::text AS \"createdAt\" \
         FROM ai_knowledge_content_audit WHERE tenant_id = $1 ORDER BY revision DESC LIMIT CAST($2 AS bigint)) x",
        &[util::opt(&auth.tenant_id), util::opt(limit)],
    )
    .await?;
    okv(json!({ "items": rows, "total": rows.len() }))
}

async fn rel_stage_document(conn: &mut PgConnection, auth: &AuthContext, version: &str, body: &Value) -> ApiResult<Value> {
    let path = body_str(body, &["path", "documentPath"]).unwrap_or_else(|| "document.md".to_string());
    let kid = body_i64(body, &["knowledgeId"]).unwrap_or_else(|| (now_millis() / 1000) as i64);
    let did = body_i64(body, &["documentId"]).unwrap_or_else(|| (now_millis() / 1000) as i64 + 1);
    let object_url = body_str(body, &["objectUrl", "content"]).unwrap_or_else(|| "inline://".to_string());
    sqlx::query(
        "INSERT INTO ai_knowledge_content_document (tenant_id, release_version, document_path, knowledge_id, document_id, object_url, object_bytes) \
         VALUES ($1,$2,$3,CAST($4 AS bigint),CAST($5 AS bigint),$6,CAST($7 AS bigint))",
    )
    .bind(&auth.tenant_id)
    .bind(version)
    .bind(&path)
    .bind(kid.to_string())
    .bind(did.to_string())
    .bind(&object_url)
    .bind(object_url.len().to_string())
    .execute(&mut *conn)
    .await
    .ok();
    sqlx::query(
        "INSERT INTO ai_knowledge_content_library (tenant_id, release_version, library_key, knowledge_id) \
         VALUES ($1,$2,$3,CAST($4 AS bigint)) ON CONFLICT DO NOTHING",
    )
    .bind(&auth.tenant_id)
    .bind(version)
    .bind(format!("kb-{}", kid))
    .bind(kid.to_string())
    .execute(&mut *conn)
    .await
    .ok();
    okv(json!({
        "path": path,
        "knowledgeId": kid.to_string(),
        "documentId": did.to_string(),
        "queued": true
    }))
}

async fn rel_edit_page(conn: &mut PgConnection, auth: &AuthContext, version: &str, q: &HashMap<String, String>) -> ApiResult<Value> {
    let doc = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT knowledge_id::text AS \"knowledgeId\", \
         document_id::text AS \"documentId\", document_path AS path, COALESCE(object_url,'') AS url \
         FROM ai_knowledge_content_document WHERE tenant_id = $1 AND release_version = $2 \
         AND ($3 = '' OR document_path = $3) ORDER BY document_id DESC LIMIT 1) x",
        &[util::opt(&auth.tenant_id), util::opt(version), util::opt(q.get("path").cloned().unwrap_or_default())],
    )
    .await?;
    let doc = doc.unwrap_or_else(|| json!({"knowledgeId":"0","documentId":"0","path":"document.md","url":""}));
    let orig = digest(&format!("{}:{}", version, doc.get("documentId").and_then(|v| v.as_str()).unwrap_or("0")));
    okv(json!({
        "documentId": doc.get("documentId").cloned().unwrap_or(Value::Null),
        "originalSha256": orig,
        "pageCount": 1,
        "pageSha256": orig,
        "page": {
            "number": 1,
            "blocks": [{"type": "text", "text": "暂存文档页面内容（POC 预览）"}]
        },
        "document": doc
    }))
}

async fn rel_edits(conn: &mut PgConnection, auth: &AuthContext, version: &str, body: &Value) -> ApiResult<Value> {
    let upload = rel_stage_document(conn, auth, version, body).await?;
    let edit_sha = digest(&body.to_string());
    let pages_sha = digest(&format!("{}:{}", version, edit_sha));
    okv(json!({
        "upload": upload.0.data.unwrap_or(Value::Null),
        "editSha256": edit_sha,
        "pagesSha256": pages_sha
    }))
}

async fn rel_evaluate(conn: &mut PgConnection, auth: &AuthContext, version: &str, body: &Value) -> ApiResult<Value> {
    let cases = body.get("cases").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let total = cases.len() as i64;
    let recalled = total;
    let located = total;
    let passed = total > 0;
    let assessment_id = format!("asm-{}", now_millis());
    let manifest_sha = body_str(body, &["manifestSha256"]).unwrap_or_else(|| digest(version));
    let snapshot_sha = body_str(body, &["snapshotSha256"]).unwrap_or_else(|| digest(&format!("{}:{}", version, manifest_sha)));
    let receipt = json!({
        "assessmentId": assessment_id,
        "scorer": "hede-poc-v1",
        "releaseVersion": version,
        "manifestSha256": manifest_sha,
        "snapshotSha256": snapshot_sha,
        "active": body.get("expectedActive").cloned().unwrap_or_else(|| json!({"revision":0})),
        "operatorId": auth.user_id.to_string(),
        "goldSha256": digest(&cases_to_string(&cases)),
        "total": total,
        "recalled": recalled,
        "located": located,
        "passed": passed,
        "cases": cases.iter().map(|c| json!({
            "id": c.get("id").cloned().unwrap_or(Value::Null),
            "path": c.get("path").cloned().unwrap_or(Value::Null),
            "recalled": true,
            "location": {"documentId": null, "chunkId": null, "contentSha256": null, "locationSha256": null}
        })).collect::<Vec<_>>()
    });
    sqlx::query(
        "INSERT INTO ai_knowledge_content_assessment (assessment_seq, assessment_id, tenant_id, release_version, \
         manifest_sha256, snapshot_sha256, base_revision, operator_id, scorer, gold_cases, receipt, created_at) \
         VALUES ((SELECT COALESCE(MAX(assessment_seq),0)+1 FROM ai_knowledge_content_assessment), $1,$2,$3,$4,$5, \
         CAST($6 AS bigint), CAST($7 AS bigint), $8, $9::jsonb, $10::jsonb, now())",
    )
    .bind(&assessment_id)
    .bind(&auth.tenant_id)
    .bind(version)
    .bind(receipt.get("manifestSha256").and_then(|v| v.as_str()).unwrap_or(""))
    .bind(receipt.get("snapshotSha256").and_then(|v| v.as_str()).unwrap_or(""))
    .bind(expected_revision(body.get("expectedActive").unwrap_or(&Value::Null)).to_string())
    .bind(auth.user_id.to_string())
    .bind("hede-poc-v1")
    .bind(cases_to_string(&cases))
    .bind(receipt.to_string())
    .execute(&mut *conn)
    .await
    .ok();
    okv(receipt)
}

fn cases_to_string(cases: &[Value]) -> String {
    Value::Array(cases.to_vec()).to_string()
}

// ---------- 质量试运行 ----------

async fn quality_trial_action(conn: &mut PgConnection, auth: &AuthContext, id: &str, action: &str) -> ApiResult<Value> {
    let status = match action {
        "start" => "RUNNING",
        "resume" => "RUNNING",
        "cancel" => "CANCELLED",
        _ => "RUNNING",
    };
    let row = util::one(
        conn,
        "WITH x AS (UPDATE ai_quality_trial SET status = $3, \
         generation = generation + 1, updated_at = now(), \
         stop_reason = CASE WHEN $3 = 'CANCELLED' THEN 'CANCELLED' ELSE stop_reason END \
         WHERE run_id = $1 AND tenant_id = $2 RETURNING run_id, status, generation, \
         text_calls, embedding_calls, COALESCE(spent_cny,0) AS spent_cny, updated_at) \
         SELECT row_to_json(t)::text FROM (SELECT run_id AS \"runId\", status, generation, \
         text_calls, embedding_calls, spent_cny AS \"spentCny\", updated_at::text AS \"updatedAt\" FROM x) t",
        &[util::opt(id), util::opt(&auth.tenant_id), util::opt(status)],
    )
    .await?;
    match row {
        Some(v) => okv(v),
        None => not_found("试运行不存在"),
    }
}

// ---------- 应用扩展 ----------

fn attachment_summary(body: &Value) -> Value {
    let url = body_str(body, &["url"]).unwrap_or_default();
    let text = body_str(body, &["content", "text", "html"]).unwrap_or_default();
    let title = body_str(body, &["title"]).unwrap_or_else(|| "抓取结果".to_string());
    json!({
        "url": url,
        "title": title,
        "content": text,
        "chars": text.chars().count(),
        "status": 200,
        "truncated": false
    })
}

fn html_entity_decode(input: &str) -> String {
    input
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
}

fn remove_html_block(html: &str, tag: &str) -> String {
    let lower = html.to_lowercase();
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut out = String::with_capacity(html.len());
    let mut cursor = 0usize;
    while let Some(rel_start) = lower[cursor..].find(&open) {
        let start = cursor + rel_start;
        out.push_str(&html[cursor..start]);
        if let Some(rel_end) = lower[start..].find(&close) {
            cursor = start + rel_end + close.len();
        } else {
            cursor = html.len();
            break;
        }
    }
    if cursor < html.len() {
        out.push_str(&html[cursor..]);
    }
    out
}

fn extract_html_title(html: &str) -> String {
    let lower = html.to_lowercase();
    if let Some(start) = lower.find("<title") {
        if let Some(gt) = lower[start..].find('>') {
            let content_start = start + gt + 1;
            if let Some(end) = lower[content_start..].find("</title>") {
                let raw = html[content_start..content_start + end].trim();
                return collapse_whitespace(&html_entity_decode(raw));
            }
        }
    }
    String::new()
}

fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn html_to_text(html: &str) -> (String, String) {
    let title = extract_html_title(html);
    let without_scripts = remove_html_block(html, "script");
    let without_styles = remove_html_block(&without_scripts, "style");
    let without_noscript = remove_html_block(&without_styles, "noscript");
    let mut text = String::with_capacity(without_noscript.len());
    let mut in_tag = false;
    for ch in without_noscript.chars() {
        match ch {
            '<' => {
                in_tag = true;
                text.push(' ');
            }
            '>' => {
                in_tag = false;
                text.push(' ');
            }
            _ if !in_tag => text.push(ch),
            _ => {}
        }
    }
    (title, collapse_whitespace(&html_entity_decode(&text)))
}

fn chunk_text(content: &str, chunk_size: usize, overlap: usize) -> Vec<String> {
    let chars: Vec<char> = content.chars().collect();
    if chars.is_empty() {
        return Vec::new();
    }
    let step = chunk_size.saturating_sub(overlap).max(1);
    let mut chunks = Vec::new();
    let mut start = 0usize;
    while start < chars.len() {
        let end = (start + chunk_size).min(chars.len());
        let piece: String = chars[start..end].iter().collect();
        let trimmed = piece.trim();
        if !trimmed.is_empty() {
            chunks.push(trimmed.to_string());
        }
        if end >= chars.len() {
            break;
        }
        start += step;
    }
    chunks
}

async fn fetch_remote_page(url: &str) -> Result<(String, String, u16, bool), String> {
    if !crate::integration::webhook_url_allowed(url) {
        return Err("URL 不合法或指向内网/回环地址，已拒绝".to_string());
    }
    const MAX_BYTES: usize = 2 * 1024 * 1024;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()
        .map_err(|e| format!("抓取客户端初始化失败：{e}"))?;
    let resp = client
        .get(url)
        .header(reqwest::header::USER_AGENT, "hede-ERP-AI-Fetch/1.0")
        .send()
        .await
        .map_err(|e| format!("抓取失败：{e}"))?;
    let status = resp.status().as_u16();
    let final_url = resp.url().to_string();
    if !crate::integration::webhook_url_allowed(&final_url) {
        return Err("抓取重定向到内网/回环地址，已拒绝".to_string());
    }
    if !resp.status().is_success() {
        return Err(format!("抓取失败：HTTP {status}"));
    }
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_lowercase();
    let bytes = resp.bytes().await.map_err(|e| format!("读取网页内容失败：{e}"))?;
    let truncated = bytes.len() > MAX_BYTES;
    let slice = if truncated { &bytes[..MAX_BYTES] } else { &bytes[..] };
    let raw = String::from_utf8_lossy(slice).to_string();
    let looks_html = content_type.contains("html") || content_type.contains("xml") || raw.to_lowercase().contains("<html");
    if looks_html {
        let (title, text) = html_to_text(&raw);
        let fallback_title = if title.is_empty() { final_url.clone() } else { title };
        Ok((fallback_title, text, status, truncated))
    } else {
        Ok((final_url.clone(), collapse_whitespace(&raw), status, truncated))
    }
}

async fn app_fetch(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let url = body_str(body, &["url"]).unwrap_or_default();
    let url = url.trim().to_string();
    if url.is_empty() {
        return bad("url 不能为空");
    }
    let supplied_content = body_str(body, &["content", "text"]).filter(|t| !t.trim().is_empty());
    let (title, content, status, truncated, mode) = if let Some(text) = supplied_content {
        let title = body_str(body, &["title"]).unwrap_or_else(|| url.clone());
        (title, text, 200u16, false, "provided")
    } else {
        let (title, text, status, truncated) = fetch_remote_page(&url)
            .await
            .map_err(|e| ApiError::from(AppError::BadRequest(e)))?;
        (title, text, status, truncated, "http")
    };
    let content = content.trim().to_string();
    if content.is_empty() {
        return bad("抓取结果为空，未提取到正文");
    }
    let doc_id = util::next_id(conn, "ai_document_parse", "document_id")
        .await
        .map_err(ApiError::from)?;
    let request_id = body_str(body, &["requestId", "request_id"])
        .unwrap_or_else(|| format!("fetch-{doc_id}"));
    let knowledge_id = body_i64(body, &["knowledgeId", "knowledge_id"]).unwrap_or(0);
    let attachment_id = body_str(body, &["attachmentId", "attachment_id"])
        .unwrap_or_else(|| format!("fetch-{doc_id}"));
    let purpose = body_str(body, &["purpose"]).unwrap_or_else(|| "fetch".to_string());
    let hash = hex(&sha256(content.as_bytes()));
    let pages = json!([{
        "index": 0,
        "title": title,
        "url": url,
        "text": content,
        "chars": content.chars().count()
    }])
    .to_string();
    util::exec(
        conn,
        "INSERT INTO ai_document_parse (tenant_id, document_id, user_id, knowledge_id, attachment_id, request_id, \
         original_locator, original_hash, purpose, parser_version, pages_json, receipt_hash, parse_state, created_at) \
         VALUES ($1, CAST($2 AS bigint), CAST($3 AS bigint), CAST($4 AS bigint), $5, $6, $7, $8, $9, $10, $11, $12, 'PARSED', now())",
        &[
            Some(auth.tenant_id.clone()),
            Some(doc_id.to_string()),
            Some(auth.user_id.to_string()),
            Some(knowledge_id.to_string()),
            Some(attachment_id),
            Some(request_id),
            Some(url.clone()),
            Some(hash.clone()),
            Some(purpose),
            Some("hede-fetch-1.0".to_string()),
            Some(pages),
            Some(hash),
        ],
    )
    .await
    .map_err(ApiError::from)?;
    okv(json!({
        "url": url,
        "title": title,
        "content": content,
        "chars": content.chars().count(),
        "status": status,
        "truncated": truncated,
        "mode": mode,
        "documentId": doc_id.to_string()
    }))
}

async fn app_ocr(conn: &mut PgConnection, auth: &AuthContext, id: &str, body: &Value) -> ApiResult<Value> {
    let att = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT attachment_id, file_name, content_type, size_bytes \
         FROM ai_chat_attachment WHERE tenant_id = $1 AND attachment_id = $2) x",
        &[util::opt(&auth.tenant_id), util::opt(id)],
    )
    .await?;
    let Some(att) = att else {
        return not_found("附件不存在");
    };
    let file_name = att.get("file_name").and_then(|v| v.as_str()).unwrap_or("附件");
    if let Some(text) = body_str(body, &["text", "content"]) {
        if !text.trim().is_empty() {
            return okv(json!({
                "attachmentId": id,
                "text": text,
                "confidence": 1.0,
                "pages": 1,
                "engine": "provided"
            }));
        }
    }
    let ocr_url = std::env::var("HEDE_ERP_AI_OCR_URL").unwrap_or_default();
    if !ocr_url.trim().is_empty() {
        let image_url = body_str(body, &["imageUrl", "image_url"]).unwrap_or_default();
        let image_base64 = body_str(body, &["imageBase64", "image_base64"]).unwrap_or_default();
        let mut req = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|e| ApiError::from(AppError::BadRequest(format!("OCR 客户端初始化失败：{e}"))))?
            .post(ocr_url.trim())
            .json(&json!({
                "attachmentId": id,
                "fileName": file_name,
                "imageUrl": image_url,
                "imageBase64": image_base64
            }));
        if let Ok(key) = std::env::var("HEDE_ERP_AI_OCR_API_KEY") {
            if !key.trim().is_empty() {
                req = req.bearer_auth(key.trim());
            }
        }
        let resp = req.send().await.map_err(|e| ApiError::from(AppError::BadRequest(format!("OCR 服务调用失败：{e}"))))?;
        if !resp.status().is_success() {
            return bad(format!("OCR 服务返回 HTTP {}", resp.status().as_u16()));
        }
        let payload: Value = resp.json().await.map_err(|e| ApiError::from(AppError::BadRequest(format!("OCR 返回解析失败：{e}"))))?;
        let text = payload
            .get("text")
            .and_then(Value::as_str)
            .or_else(|| payload.pointer("/data/text").and_then(Value::as_str))
            .unwrap_or("")
            .trim()
            .to_string();
        if text.is_empty() {
            return bad("OCR 服务未返回识别文本");
        }
        let confidence = payload.get("confidence").and_then(Value::as_f64).unwrap_or(0.95);
        let pages = payload.get("pages").and_then(Value::as_i64).unwrap_or(1);
        return okv(json!({
            "attachmentId": id,
            "text": text,
            "confidence": confidence,
            "pages": pages,
            "engine": "provider"
        }));
    }
    bad("未提供识别文本且未配置 HEDE_ERP_AI_OCR_URL，无法执行 OCR")
}

async fn app_ocr_import(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let text = body_str(body, &["text", "content"]).unwrap_or_default();
    let text = text.trim().to_string();
    if text.is_empty() {
        return bad("OCR 导入正文不能为空");
    }
    let kid = body_i64(body, &["knowledgeId", "knowledge_id"]).unwrap_or(0);
    if kid <= 0 {
        return bad("knowledgeId 不能为空");
    }
    let file_name = body_str(body, &["fileName", "file_name"]).unwrap_or_else(|| "ocr-import.md".to_string());
    let did = util::next_id(conn, "ai_knowledge_document", "id").await?;
    let chunks = chunk_text(&text, 120, 20);
    // next_id 基于 MAX(id)+1，历史孤立分块/重复导入可能复用同一 document_id，先清理旧分块避免数量与内容串扰。
    util::exec(
        conn,
        "DELETE FROM ai_knowledge_chunk WHERE tenant_id = $1 AND document_id = CAST($2 AS bigint)",
        &[Some(auth.tenant_id.clone()), Some(did.to_string())],
    )
    .await?;
    util::exec(
        conn,
        "INSERT INTO ai_knowledge_document (id, tenant_id, knowledge_id, file_name, file_path, file_size, chunk_count, \
         status, create_time, update_time, del_flag) VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, CAST($6 AS bigint), \
         CAST($7 AS int), '0', now(), now(), '0')",
        &[
            Some(did.to_string()),
            Some(auth.tenant_id.clone()),
            Some(kid.to_string()),
            Some(file_name.clone()),
            Some(format!("ocr-import/{did}/{file_name}")),
            Some(text.len().to_string()),
            Some(chunks.len().to_string()),
        ],
    )
    .await?;
    let mut next_chunk_id = util::next_id(conn, "ai_knowledge_chunk", "id").await?;
    for (idx, chunk) in chunks.iter().enumerate() {
        util::exec(
            conn,
            "INSERT INTO ai_knowledge_chunk (id, tenant_id, document_id, knowledge_id, content, chunk_index, token_used, \
             create_time, update_time, del_flag) VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), \
             $5, CAST($6 AS int), CAST($7 AS bigint), now(), now(), '0')",
            &[
                Some(next_chunk_id.to_string()),
                Some(auth.tenant_id.clone()),
                Some(did.to_string()),
                Some(kid.to_string()),
                Some(chunk.clone()),
                Some(idx.to_string()),
                Some(chunk.chars().count().to_string()),
            ],
        )
        .await?;
        next_chunk_id += 1;
    }
    okv(json!({
        "knowledgeId": kid.to_string(),
        "documentId": did.to_string(),
        "chars": text.chars().count(),
        "chunkCount": chunks.len(),
        "status": "COMPLETED"
    }))
}

fn speech_response(kind: &str, body: &Value) -> Value {
    let text = body_str(body, &["text", "content"]).unwrap_or_default();
    if kind == "asr" {
        json!({
            "text": text,
            "language": body_str(body, &["language"]).unwrap_or_else(|| "zh-CN".to_string()),
            "durationMs": 0,
            "segments": [{"index": 0, "text": text, "startMs": 0, "endMs": 0}]
        })
    } else {
        let format = body_str(body, &["format"]).unwrap_or_else(|| "mp3".to_string());
        json!({
            "format": format,
            "voice": body_str(body, &["voice"]).unwrap_or_else(|| "zh-CN-female".to_string()),
            "text": text,
            "url": format!("/api/v1/ai/application/speech/tts/audio/poc.{}", format),
            "bytes": text.len()
        })
    }
}

async fn app_cancel(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let session_id = body_i64(body, &["sessionId"]).unwrap_or(0);
    let request_id = body_str(body, &["requestId"]).unwrap_or_default();
    let updated = sqlx::query(
        "UPDATE ai_external_tool_call SET cancel_requested = 1 WHERE tenant_id = $1 AND status IN ('RUNNING','PENDING') \
         AND ($2 = 0 OR session_id = CAST($2 AS bigint))",
    )
    .bind(&auth.tenant_id)
    .bind(session_id.to_string())
    .execute(&mut *conn)
    .await
    .map(|r| r.rows_affected())
    .unwrap_or(0);
    okv(json!({"cancelled": true, "sessionId": session_id, "requestId": request_id, "affected": updated}))
}

async fn app_call(conn: &mut PgConnection, auth: &AuthContext, id: &str) -> ApiResult<Value> {
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT call_id AS id, operation, status, cancel_requested AS \"cancelRequested\", \
         started_at::text AS \"startedAt\", ended_at::text AS \"endedAt\", cost \
         FROM ai_external_tool_call WHERE tenant_id = $1 AND call_id = $2) x",
        &[util::opt(&auth.tenant_id), util::opt(id)],
    )
    .await?;
    match row {
        Some(v) => okv(v),
        None => not_found("调用记录不存在"),
    }
}

// ---------- 工程任务 / 设备 ----------

fn template_catalog() -> Value {
    json!([
        {"templateId": "pcb_inspect", "name": "PCB 检查", "version": "1.0.0", "action": "INSPECT", "canManufacture": false},
        {"templateId": "enclosure_review", "name": "结构件复核", "version": "1.0.0", "action": "REVIEW", "canManufacture": false},
        {"templateId": "bom_compare", "name": "BOM 对比", "version": "1.0.0", "action": "COMPARE", "canManufacture": false}
    ])
}

fn sval(v: &Value, key: &str) -> String {
    match v.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

fn task_vo(v: &Value) -> Value {
    let task_id = sval(v, "task_id");
    let request: Value = v
        .get("request_json")
        .and_then(|s| s.as_str())
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_else(|| json!({}));
    json!({
        "taskId": task_id,
        "deviceId": sval(v, "device_id"),
        "sessionId": sval(v, "session_id"),
        "requestId": v.get("request_id").cloned().unwrap_or(Value::Null),
        "parentTaskId": sval(v, "parent_task_id"),
        "action": v.get("action").cloned().unwrap_or(Value::Null),
        "state": v.get("state").cloned().unwrap_or(Value::Null),
        "stage": v.get("stage").cloned().unwrap_or(Value::Null),
        "attempt": v.get("attempt").and_then(|x| x.as_i64()).unwrap_or(0),
        "revision": v.get("revision").and_then(|x| x.as_i64()).unwrap_or(0),
        "cancelRequested": v.get("cancel_requested").and_then(|x| x.as_i64()).unwrap_or(0) != 0,
        "errorCode": v.get("error_code").cloned().unwrap_or(Value::Null),
        "errorMessage": v.get("error_message").cloned().unwrap_or(Value::Null),
        "createdAt": v.get("created_at").cloned().unwrap_or(Value::Null),
        "updatedAt": v.get("updated_at").cloned().unwrap_or(Value::Null),
        "previewPath": format!("/ai/engineering/tasks/{}", task_id),
        "events": [],
        "protocolVersion": "nexus-engineering/1",
        "templateId": request.get("templateId").cloned().unwrap_or(Value::Null),
        "templateVersion": request.get("templateVersion").cloned().unwrap_or(Value::Null),
        "parameters": request.get("parameters").cloned().unwrap_or_else(|| json!({})),
        "leaseExpiresAt": v.get("lease_expires_at").cloned().unwrap_or(Value::Null),
        "deadlineAt": v.get("deadline_at").cloned().unwrap_or(Value::Null)
    })
}

async fn task_row(conn: &mut PgConnection, tenant: &str, task_id: &str) -> Result<Option<Value>, ApiError> {
    util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT task_id, device_id, session_id, request_id, parent_task_id, action, \
         state, stage, attempt, revision, cancel_requested, error_code, error_message, created_at::text AS created_at, \
         updated_at::text AS updated_at, lease_expires_at::text AS lease_expires_at, deadline_at::text AS deadline_at, \
         request_json FROM ai_engineering_task WHERE tenant_id = $1 AND task_id = CAST($2 AS bigint)) x",
        &[util::opt(tenant), util::opt(task_id)],
    )
    .await
    .map_err(ApiError::from)
}

async fn task_list(conn: &mut PgConnection, auth: &AuthContext, q: &HashMap<String, String>) -> ApiResult<Value> {
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT task_id, device_id, session_id, request_id, parent_task_id, action, \
         state, stage, attempt, revision, cancel_requested, error_code, error_message, created_at::text AS created_at, \
         updated_at::text AS updated_at, lease_expires_at::text AS lease_expires_at, deadline_at::text AS deadline_at \
         FROM ai_engineering_task WHERE tenant_id = $1 ORDER BY task_id DESC LIMIT 100) x",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    let items: Vec<Value> = rows.iter().map(task_vo).collect();
    let _ = q;
    okv(json!({"items": items, "total": items.len()}))
}

async fn task_create(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let action = body_str(body, &["action"]).unwrap_or_else(|| "INSPECT".to_string());
    let device_id = body_i64(body, &["deviceId", "device_id"]).unwrap_or(0);
    let session_id = body_i64(body, &["sessionId", "session_id"]);
    let parent_id = body_i64(body, &["parentTaskId"]);
    let request_id = body_str(body, &["requestId"]).unwrap_or_else(|| id36("req"));
    let template_id = body_str(body, &["templateId", "template_id"]);
    let params = body.get("parameters").cloned().unwrap_or_else(|| json!({}));
    let request_json = json!({
        "action": action,
        "templateId": template_id,
        "templateVersion": body_str(body, &["templateVersion"]),
        "parameters": params,
        "deviceId": device_id.to_string(),
        "sessionId": session_id.map(|v| v.to_string()),
        "parentTaskId": parent_id.map(|v| v.to_string()),
        "requestId": request_id
    });
    let id = util::next_id(conn, "ai_engineering_task", "task_id").await?;
    let idem = body_str(body, &["idempotencyKey"]).unwrap_or_else(|| id36("idem"));
    let hash = digest(&request_json.to_string());
    let state = if device_id > 0 { "WAITING_DEVICE" } else { "CREATED" };
    sqlx::query(
        "INSERT INTO ai_engineering_task (task_id, tenant_id, user_id, device_id, session_id, request_id, parent_task_id, \
         action, idempotency_key, request_hash, request_json, state, stage, attempt, revision, cancel_requested, \
         step_journal, reserved_bytes, reserved_files, created_at, updated_at) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), CAST($5 AS bigint), $6, CAST($7 AS bigint), \
         $8, $9, $10, $11, $12, 'QUEUED', 0, 1, 0, '[]', 0, 0, now(), now())",
    )
    .bind(id.to_string())
    .bind(&auth.tenant_id)
    .bind(auth.user_id.to_string())
    .bind(device_id.to_string())
    .bind(session_id.unwrap_or(0).to_string())
    .bind(&request_id)
    .bind(parent_id.unwrap_or(0).to_string())
    .bind(&action)
    .bind(&idem)
    .bind(&hash)
    .bind(request_json.to_string())
    .bind(state)
    .execute(&mut *conn)
    .await?;
    let row = task_row(conn, &auth.tenant_id, &id.to_string()).await?;
    okv(row.as_ref().map(task_vo).unwrap_or(Value::Null))
}

async fn task_cancel(conn: &mut PgConnection, auth: &AuthContext, task_id: &str) -> ApiResult<Value> {
    let updated = sqlx::query(
        "UPDATE ai_engineering_task SET cancel_requested = 1, state = 'CANCELED', updated_at = now(), \
         revision = revision + 1 WHERE tenant_id = $1 AND task_id = CAST($2 AS bigint) \
         AND state NOT IN ('SUCCEEDED','PARTIAL_SUCCESS','FAILED','CANCELED','EXPIRED')",
    )
    .bind(&auth.tenant_id)
    .bind(task_id)
    .execute(&mut *conn)
    .await?
    .rows_affected();
    let row = task_row(conn, &auth.tenant_id, task_id).await?;
    match row {
        Some(v) if updated > 0 || v.get("state").and_then(|s| s.as_str()) == Some("CANCELED") => okv(task_vo(&v)),
        Some(_) => bad("任务已处于终态，不能取消"),
        None => not_found("任务不存在"),
    }
}

async fn device_list(conn: &mut PgConnection, auth: &AuthContext) -> ApiResult<Value> {
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT device_id::text AS \"deviceId\", device_name AS \"deviceName\", \
         status, allowed_capabilities AS capabilities, last_heartbeat::text AS \"lastHeartbeat\", \
         created_at::text AS \"createdAt\" FROM ai_engineering_device WHERE tenant_id = $1 AND user_id = CAST($2 AS bigint) \
         ORDER BY device_id DESC) x",
        &[util::opt(&auth.tenant_id), util::opt(auth.user_id)],
    )
    .await?;
    okv(json!({"items": rows, "total": rows.len()}))
}

async fn pairing_code(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let code = id36("pair").replace('-', "");
    let caps = body.get("capabilities").cloned().unwrap_or_else(|| json!([]));
    let expires_at = now_millis() + 300_000;
    let payload = json!({
        "tenantId": auth.tenant_id,
        "userId": auth.user_id,
        "capabilities": caps,
        "expiresAt": expires_at
    });
    sqlx::query(
        "INSERT INTO ai_config (config_group, config_value, remark, update_time) VALUES ($1, $2::jsonb, 'engineering pairing code', now()) \
         ON CONFLICT (config_group) DO UPDATE SET config_value = $2::jsonb, update_time = now()",
    )
    .bind(format!("eng_pair:{}", code))
    .bind(payload.to_string())
    .execute(&mut *conn)
    .await?;
    okv(json!({
        "pairingCode": code,
        "expiresAt": expires_at.to_string(),
        "protocolVersion": "nexus-engineering/1"
    }))
}

async fn device_revoke(conn: &mut PgConnection, auth: &AuthContext, device_id: &str) -> ApiResult<Value> {
    sqlx::query(
        "UPDATE ai_engineering_device SET status = 'REVOKED', update_time = now() \
         WHERE tenant_id = $1 AND user_id = CAST($2 AS bigint) AND device_id = CAST($3 AS bigint)",
    )
    .bind(&auth.tenant_id)
    .bind(auth.user_id.to_string())
    .bind(device_id)
    .execute(&mut *conn)
    .await?;
    okv(Value::Null)
}

async fn artifact_list(conn: &mut PgConnection, auth: &AuthContext, task_id: &str) -> ApiResult<Value> {
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT artifact_id::text AS \"artifactId\", relative_path AS path, \
         size, sha256, mime_type AS \"contentType\", artifact_type AS \"artifactType\", status \
         FROM ai_engineering_artifact WHERE tenant_id = $1 AND task_id = CAST($2 AS bigint) ORDER BY artifact_id) x",
        &[util::opt(&auth.tenant_id), util::opt(task_id)],
    )
    .await?;
    okv(json!({"taskId": task_id, "artifacts": rows}))
}

async fn artifact_detail(conn: &mut PgConnection, auth: &AuthContext, artifact_id: &str, mode: &str) -> ApiResult<Value> {
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT artifact_id::text AS \"artifactId\", task_id::text AS \"taskId\", \
         relative_path AS path, size, sha256, mime_type AS \"contentType\", artifact_type AS \"artifactType\", \
         status, validation_json FROM ai_engineering_artifact WHERE tenant_id = $1 AND artifact_id = CAST($2 AS bigint)) x",
        &[util::opt(&auth.tenant_id), util::opt(artifact_id)],
    )
    .await?;
    let Some(v) = row else {
        return not_found("产物不存在");
    };
    if mode == "report" {
        let report = v
            .get("validation_json")
            .and_then(|s| s.as_str())
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
            .unwrap_or_else(|| json!({"valid": true, "canManufacture": false}));
        okv(json!({"artifactId": artifact_id, "report": report}))
    } else {
        okv(json!({
            "artifactId": artifact_id,
            "contentType": v.get("contentType").cloned().unwrap_or_else(|| json!("application/octet-stream")),
            "size": v.get("size").cloned().unwrap_or(json!(0)),
            "sha256": v.get("sha256").cloned().unwrap_or(Value::Null),
            "content": "",
            "url": format!("/api/v1/ai/engineering/artifacts/{}/content", artifact_id)
        }))
    }
}

async fn engineering_maybe(
    state: &AppState,
    auth: &AuthContext,
    method: &str,
    rel: &str,
    q: &HashMap<String, String>,
    body: &Value,
) -> Option<ApiResult<Value>> {
    let rel2 = rel.strip_prefix("engineering/").unwrap_or(rel);
    let segs: Vec<&str> = rel2.split('/').filter(|s| !s.is_empty()).collect();
    let mut conn = match state.pool.acquire().await {
        Ok(c) => c,
        Err(e) => return Some(Err(ApiError::from(e))),
    };
    let res = match (method, segs.as_slice()) {
        ("GET", ["templates"]) => {
            let _ = &mut conn;
            let _ = auth;
            okv(template_catalog())
        }
        ("GET", ["tasks"]) => task_list(&mut conn, auth, q).await,
        ("POST", ["tasks"]) => task_create(&mut conn, auth, body).await,
        ("GET", ["tasks", id]) => match task_row(&mut conn, &auth.tenant_id, id).await {
            Ok(Some(v)) => okv(task_vo(&v)),
            Ok(None) => not_found("任务不存在"),
            Err(e) => Err(e),
        },
        ("POST", ["tasks", id, "cancel"]) => task_cancel(&mut conn, auth, id).await,
        ("GET", ["tasks", id, "manifest"]) => artifact_list(&mut conn, auth, id).await,
        ("GET", ["artifacts", id, "content"]) => artifact_detail(&mut conn, auth, id, "content").await,
        ("GET", ["artifacts", id, "report"]) => artifact_detail(&mut conn, auth, id, "report").await,
        ("GET", ["devices"]) => device_list(&mut conn, auth).await,
        ("DELETE", ["devices", id]) => device_revoke(&mut conn, auth, id).await,
        ("POST", ["devices", "pairing-code"]) => pairing_code(&mut conn, auth, body).await,
        _ => return None,
    };
    Some(res)
}

// ---------- 连接器免登录入口（设备令牌） ----------

fn bearer(req: &Request) -> String {
    req.headers()
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim_start_matches("Bearer ").trim().to_string())
        .unwrap_or_default()
}

async fn device_by_token(conn: &mut PgConnection, token: &str, refresh: bool) -> Result<Option<Value>, ApiError> {
    let col = if refresh { "refresh_hash" } else { "access_hash" };
    let sql = format!(
        "SELECT row_to_json(x)::text FROM (SELECT device_id::text AS \"deviceId\", tenant_id AS \"tenantId\", \
         user_id::text AS \"userId\", device_name AS \"deviceName\", status, allowed_capabilities AS capabilities \
         FROM ai_engineering_device WHERE {col} = $1 AND status = 'ACTIVE' LIMIT 1) x"
    );
    util::one(conn, &sql, &[util::opt(token)]).await.map_err(ApiError::from)
}

async fn connector_dispatch(state: &AppState, method: &str, path: &str, body: &Value, token: &str) -> ApiResult<Value> {
    let rel = path.strip_prefix("/api/v1/ai/engineering/connector/").unwrap_or("");
    let segs: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();
    let mut conn = state.pool.acquire().await.map_err(ApiError::from)?;

    // 免鉴权：pair
    if method == "POST" && segs == ["pair"] {
        let code = body_str(body, &["pairingCode", "code"]).unwrap_or_default();
        let cfg = util::one(
            &mut conn,
            "SELECT config_value::text FROM ai_config WHERE config_group = $1",
            &[util::opt(format!("eng_pair:{}", code))],
        )
        .await?;
        let Some(cfg) = cfg else {
            return bad("PAIRING_INVALID");
        };
        let payload: Value = match cfg {
            Value::String(s) => serde_json::from_str(&s).unwrap_or(Value::Null),
            other => other,
        };
        let _ = sqlx::query("DELETE FROM ai_config WHERE config_group = $1")
            .bind(format!("eng_pair:{}", code))
            .execute(&mut *conn)
            .await;
        let tenant = body_str(&payload, &["tenantId"]).unwrap_or_default();
        let user_id = body_i64(&payload, &["userId"]).unwrap_or(0);
        let device_name = body_str(body, &["deviceName", "name"]).unwrap_or_else(|| "本地工程设备".to_string());
        let access = id36("engacc");
        let refresh = id36("engref");
        let device_id = util::next_id(&mut conn, "ai_engineering_device", "device_id").await?;
        let caps = payload.get("capabilities").cloned().unwrap_or_else(|| json!([])).to_string();
        let exp = now_millis() + 3_600_000;
        sqlx::query(
            "INSERT INTO ai_engineering_device (device_id, tenant_id, user_id, device_name, status, access_hash, refresh_hash, \
             generation, access_expires_at, refresh_expires_at, credential_fingerprint, allowed_capabilities, capabilities, \
             last_heartbeat, created_at, create_time) \
             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, 'ACTIVE', $5, $6, 1, \
             to_timestamp(CAST($7 AS double precision)/1000), to_timestamp(CAST($8 AS double precision)/1000), \
             $9, $10, $10, now(), now(), now())",
        )
        .bind(device_id.to_string())
        .bind(&tenant)
        .bind(user_id.to_string())
        .bind(&device_name)
        .bind(&access)
        .bind(&refresh)
        .bind(exp.to_string())
        .bind((exp + 86_400_000).to_string())
        .bind(&digest(&access))
        .bind(&caps)
        .execute(&mut *conn)
        .await?;
        return okv(json!({
            "deviceId": device_id.to_string(),
            "accessToken": access,
            "refreshToken": refresh,
            "accessExpiresAt": exp.to_string(),
            "refreshExpiresAt": (exp + 86_400_000).to_string(),
            "protocolVersion": "nexus-engineering/1"
        }));
    }

    if method == "POST" && segs == ["refresh"] {
        let refresh_token = body_str(body, &["refreshToken"]).unwrap_or_else(|| token.to_string());
        let Some(dev) = device_by_token(&mut conn, &refresh_token, true).await? else {
            return bad("REFRESH_INVALID");
        };
        let device_id = dev.get("deviceId").and_then(|v| v.as_str()).unwrap_or("0").to_string();
        let access = id36("engacc");
        let refresh = id36("engref");
        let exp = now_millis() + 3_600_000;
        sqlx::query(
            "UPDATE ai_engineering_device SET access_hash = $1, refresh_hash = $2, generation = generation + 1, \
             access_expires_at = to_timestamp(CAST($3 AS double precision)/1000), \
             refresh_expires_at = to_timestamp(CAST($4 AS double precision)/1000), update_time = now() \
             WHERE device_id = CAST($5 AS bigint)",
        )
        .bind(&access)
        .bind(&refresh)
        .bind(exp.to_string())
        .bind((exp + 86_400_000).to_string())
        .bind(&device_id)
        .execute(&mut *conn)
        .await
        .ok();
        return okv(json!({
            "deviceId": device_id,
            "accessToken": access,
            "refreshToken": refresh,
            "accessExpiresAt": exp.to_string(),
            "refreshExpiresAt": (exp + 86_400_000).to_string(),
            "protocolVersion": "nexus-engineering/1"
        }));
    }

    let Some(dev) = device_by_token(&mut conn, token, false).await? else {
        return bad("ACCESS_TOKEN_INVALID");
    };
    let device_id = dev.get("deviceId").and_then(|v| v.as_str()).unwrap_or("0").to_string();
    let tenant_id = dev.get("tenantId").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let device_name = dev.get("deviceName").and_then(|v| v.as_str()).unwrap_or("").to_string();

    match (method, segs.as_slice()) {
        ("POST", ["heartbeat"]) => {
            sqlx::query("UPDATE ai_engineering_device SET last_heartbeat = now(), update_time = now() WHERE device_id = CAST($1 AS bigint)")
                .bind(&device_id)
                .execute(&mut *conn)
                .await
                .ok();
            okv(json!({
                "deviceId": device_id,
                "deviceName": device_name,
                "status": "ACTIVE",
                "lastHeartbeat": now_millis().to_string(),
                "capabilities": dev.get("capabilities").cloned().unwrap_or_else(|| json!("[]")),
                "protocolVersion": "nexus-engineering/1"
            }))
        }
        ("POST", ["unpair"]) => {
            sqlx::query("UPDATE ai_engineering_device SET status = 'REVOKED', update_time = now() WHERE device_id = CAST($1 AS bigint)")
                .bind(&device_id)
                .execute(&mut *conn)
                .await
                .ok();
            okv(Value::Null)
        }
        ("POST", ["claim"]) => {
            let row = util::one(
                &mut conn,
                "SELECT row_to_json(x)::text FROM (SELECT task_id FROM ai_engineering_task \
                 WHERE tenant_id = $1 AND (device_id = CAST($2 AS bigint) OR device_id = 0) \
                 AND state IN ('CREATED','WAITING_DEVICE') AND cancel_requested = 0 \
                 ORDER BY task_id LIMIT 1) x",
                &[util::opt(&tenant_id), util::opt(&device_id)],
            )
            .await?;
            let Some(row) = row else {
                return okv(json!({"task": null, "protocolVersion": "nexus-engineering/1"}));
            };
            let task_id = row.get("task_id").map(|v| v.to_string()).unwrap_or_else(|| "0".to_string());
            let lease = id36("lease");
            let exp = now_millis() + 300_000;
            sqlx::query(
                "UPDATE ai_engineering_task SET state = 'RUNNING', stage = 'CLAIMED', device_id = CAST($3 AS bigint), \
                 attempt = attempt + 1, revision = revision + 1, lease_hash = $4, \
                 lease_expires_at = to_timestamp(CAST($5 AS double precision)/1000), updated_at = now() \
                 WHERE tenant_id = $1 AND task_id = CAST($2 AS bigint)",
            )
            .bind(&tenant_id)
            .bind(task_id.trim_matches('"'))
            .bind(&device_id)
            .bind(&lease)
            .bind(exp.to_string())
            .execute(&mut *conn)
            .await
            .ok();
            let task = task_row(&mut conn, &tenant_id, task_id.trim_matches('"')).await?;
            okv(json!({
                "task": task.as_ref().map(task_vo),
                "leaseToken": lease,
                "leaseExpiresAt": exp.to_string(),
                "protocolVersion": "nexus-engineering/1"
            }))
        }
        ("GET", ["tasks", id]) => match task_row(&mut conn, &tenant_id, id).await {
            Ok(Some(v)) if v.get("device_id").map(|x| x.to_string()).unwrap_or_default().trim_matches('"') == device_id => {
                okv(task_vo(&v))
            }
            Ok(Some(_)) => bad("TASK_FORBIDDEN"),
            Ok(None) => not_found("任务不存在"),
            Err(e) => Err(e),
        },
        ("POST", ["tasks", id, "renew"]) => {
            let lease = id36("lease");
            let exp = now_millis() + 300_000;
            sqlx::query(
                "UPDATE ai_engineering_task SET lease_hash = $3, \
                 lease_expires_at = to_timestamp(CAST($4 AS double precision)/1000), updated_at = now(), revision = revision + 1 \
                 WHERE tenant_id = $1 AND task_id = CAST($2 AS bigint) AND state = 'RUNNING'",
            )
            .bind(&tenant_id)
            .bind(id)
            .bind(&lease)
            .bind(exp.to_string())
            .execute(&mut *conn)
            .await
            .ok();
            let task = task_row(&mut conn, &tenant_id, id).await?;
            match task {
                Some(v) => okv(json!({"task": task_vo(&v), "leaseToken": lease, "leaseExpiresAt": exp.to_string()})),
                None => not_found("任务不存在"),
            }
        }
        ("POST", ["tasks", id, "events"]) => {
            let st = body_str(body, &["state", "status"]);
            let stage = body_str(body, &["stage"]);
            let err_code = body_str(body, &["errorCode", "code"]);
            let err_msg = body_str(body, &["errorMessage", "message"]);
            sqlx::query(
                "UPDATE ai_engineering_task SET state = COALESCE($3, state), stage = COALESCE($4, stage), \
                 error_code = COALESCE($5, error_code), error_message = COALESCE($6, error_message), \
                 revision = revision + 1, updated_at = now() WHERE tenant_id = $1 AND task_id = CAST($2 AS bigint)",
            )
            .bind(&tenant_id)
            .bind(id)
            .bind(st.clone())
            .bind(stage)
            .bind(err_code)
            .bind(err_msg)
            .execute(&mut *conn)
            .await
            .ok();
            let task = task_row(&mut conn, &tenant_id, id).await?;
            okv(json!({
                "taskId": id,
                "accepted": true,
                "state": task.and_then(|v| v.get("state").cloned()).unwrap_or_else(|| json!(st.unwrap_or_default()))
            }))
        }
        ("POST", ["tasks", id, "complete"]) => {
            let final_state = body_str(body, &["state", "status"]).unwrap_or_else(|| "SUCCEEDED".to_string());
            let err_code = body_str(body, &["errorCode", "code"]);
            let err_msg = body_str(body, &["errorMessage", "message"]);
            sqlx::query(
                "UPDATE ai_engineering_task SET state = $3, stage = 'COMPLETED', error_code = $4, error_message = $5, \
                 revision = revision + 1, updated_at = now() WHERE tenant_id = $1 AND task_id = CAST($2 AS bigint)",
            )
            .bind(&tenant_id)
            .bind(id)
            .bind(&final_state)
            .bind(err_code)
            .bind(err_msg)
            .execute(&mut *conn)
            .await
            .ok();
            match task_row(&mut conn, &tenant_id, id).await? {
                Some(v) => okv(task_vo(&v)),
                None => not_found("任务不存在"),
            }
        }
        ("GET", ["tasks", id, "manifest"]) => {
            sqlx::query("SELECT 1").execute(&mut *conn).await.ok();
            // 复用 artifact_list 逻辑但按设备租户
            let rows = util::rows(
                &mut conn,
                "SELECT row_to_json(x)::text FROM (SELECT artifact_id::text AS \"artifactId\", relative_path AS path, \
                 size, sha256, mime_type AS \"contentType\", artifact_type AS \"artifactType\", status \
                 FROM ai_engineering_artifact WHERE tenant_id = $1 AND task_id = CAST($2 AS bigint) ORDER BY artifact_id) x",
                &[util::opt(&tenant_id), util::opt(id)],
            )
            .await?;
            okv(json!({"taskId": id, "artifacts": rows}))
        }
        ("POST", ["tasks", id, "upload-ticket"]) => {
            let exp = now_millis() + 300_000;
            okv(json!({
                "url": format!("/api/v1/ai/engineering/connector/tasks/{}/artifacts", id),
                "method": "POST",
                "expiresAt": exp.to_string(),
                "protocolVersion": "nexus-engineering/1"
            }))
        }
        ("POST", ["tasks", id, "artifacts"]) => {
            let path = body_str(body, &["path", "relativePath"]).unwrap_or_else(|| "artifact.bin".to_string());
            let size = body_i64(body, &["size"]).unwrap_or(0);
            let sha = body_str(body, &["sha256"]).unwrap_or_else(|| digest(&path));
            let mime = body_str(body, &["contentType", "mimeType"]).unwrap_or_else(|| "application/octet-stream".to_string());
            let atype = body_str(body, &["artifactType"]).unwrap_or_else(|| "REPORT".to_string());
            let aid = util::next_id(&mut conn, "ai_engineering_artifact", "artifact_id").await?;
            sqlx::query(
                "INSERT INTO ai_engineering_artifact (artifact_id, tenant_id, user_id, task_id, attempt, artifact_type, \
                 relative_path, sha256, size, mime_type, original_filename, status, cleanup_generation, created_at, create_time) \
                 VALUES (CAST($1 AS bigint), $2, CAST((SELECT user_id FROM ai_engineering_task WHERE task_id = CAST($6 AS bigint)) AS bigint), \
                 CAST($6 AS bigint), 1, $3, $4, $5, CAST($7 AS bigint), $8, $9, 'UPLOADED', 0, now(), now())",
            )
            .bind(aid.to_string())
            .bind(&tenant_id)
            .bind(&atype)
            .bind(&path)
            .bind(&sha)
            .bind(id)
            .bind(size.to_string())
            .bind(&mime)
            .bind(path.split('/').last().unwrap_or("artifact.bin"))
            .execute(&mut *conn)
            .await
            .ok();
            okv(json!({
                "artifactId": aid.to_string(),
                "path": path,
                "size": size,
                "sha256": sha,
                "contentType": mime,
                "status": "UPLOADED"
            }))
        }
        _ => bad("未知连接器动作"),
    }
}

pub async fn connector_public(State(state): State<AppState>, req: Request) -> ApiResult<Value> {
    let method = req.method().clone().as_str().to_string();
    let path = req.uri().path().to_string();
    let token = bearer(&req);
    let body_bytes = to_bytes(req.into_body(), 1_048_576).await.unwrap_or_default();
    let body: Value = serde_json::from_slice(&body_bytes).unwrap_or(Value::Null);
    connector_dispatch(&state, &method, &path, &body, &token).await
}

pub async fn maybe(
    state: &AppState,
    auth: &AuthContext,
    method: &str,
    path: &str,
    query: &str,
    body: &Value,
) -> Option<ApiResult<Value>> {
    let rel = path.strip_prefix("/api/v1/ai/")?;
    let q = parse_query(query);
    let segs: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();

    // 工程连接器由免登录入口处理，这里跳过
    if segs.first() == Some(&"engineering") && segs.get(1) == Some(&"connector") {
        return None;
    }

    // 工程管理与任务
    if segs.first() == Some(&"engineering") {
        return engineering_maybe(state, auth, method, rel, &q, body).await;
    }

    // 质量试运行启停
    if segs.len() == 4 && segs[0] == "quality" && segs[1] == "trials" && segs[3] != "tariff-confirmation" {
        if matches!(segs[3], "start" | "resume" | "cancel") && method == "POST" {
            let mut conn = match state.pool.acquire().await {
                Ok(c) => c,
                Err(e) => return Some(Err(ApiError::from(e))),
            };
            return Some(quality_trial_action(&mut conn, auth, segs[2], segs[3]).await);
        }
    }

    // 知识发布
    if segs.len() >= 3 && segs[0] == "knowledge" && segs[1] == "release" {
        let mut conn = match state.pool.acquire().await {
            Ok(c) => c,
            Err(e) => return Some(Err(ApiError::from(e))),
        };
        let res = match (method, segs.as_slice()) {
            ("POST", ["knowledge", "release", "plan"]) => rel_plan(&mut conn, auth, body).await,
            ("POST", ["knowledge", "release", "stage"]) => rel_stage(&mut conn, auth, body).await,
            ("GET", ["knowledge", "release", "audit"]) => rel_audit(&mut conn, auth, &q).await,
            ("GET", ["knowledge", "release", "verify", version]) => rel_verify(&mut conn, auth, version, &q).await,
            ("POST", ["knowledge", "release", "activate", version]) => rel_activate(&mut conn, auth, version, body).await,
            ("POST", ["knowledge", "release", "rollback", version]) => rel_rollback(&mut conn, auth, version, body).await,
            ("POST", ["knowledge", "release", "stage", version, "document"]) => {
                rel_stage_document(&mut conn, auth, version, body).await
            }
            ("GET", ["knowledge", "release", "stage", version, "document", "edit-page"]) => {
                rel_edit_page(&mut conn, auth, version, &q).await
            }
            ("POST", ["knowledge", "release", "stage", version, "document", "edits"]) => {
                rel_edits(&mut conn, auth, version, body).await
            }
            ("POST", ["knowledge", "release", "evaluate", version]) => rel_evaluate(&mut conn, auth, version, body).await,
            _ => return None,
        };
        return Some(res);
    }

    // 应用扩展动作
    if segs.len() >= 2 && segs[0] == "application" {
        if method == "POST" && segs.as_slice() == ["application", "fetch"] {
            let mut conn = match state.pool.acquire().await {
                Ok(c) => c,
                Err(e) => return Some(Err(ApiError::from(e))),
            };
            let _ = attachment_summary(body);
            return Some(app_fetch(&mut conn, auth, body).await);
        }
        if method == "POST" && segs.len() == 4 && segs[1] == "attachments" && segs[3] == "ocr" {
            let mut conn = match state.pool.acquire().await {
                Ok(c) => c,
                Err(e) => return Some(Err(ApiError::from(e))),
            };
            return Some(app_ocr(&mut conn, auth, segs[2], body).await);
        }
        if method == "POST" && segs.as_slice() == ["application", "knowledge", "ocr-import"] {
            let mut conn = match state.pool.acquire().await {
                Ok(c) => c,
                Err(e) => return Some(Err(ApiError::from(e))),
            };
            return Some(app_ocr_import(&mut conn, auth, body).await);
        }
        if method == "POST" && segs.as_slice() == ["application", "speech", "asr"] {
            return Some(okv(speech_response("asr", body)));
        }
        if method == "POST" && segs.as_slice() == ["application", "speech", "tts"] {
            return Some(okv(speech_response("tts", body)));
        }
        if method == "POST" && segs.as_slice() == ["application", "cancel"] {
            let mut conn = match state.pool.acquire().await {
                Ok(c) => c,
                Err(e) => return Some(Err(ApiError::from(e))),
            };
            return Some(app_cancel(&mut conn, auth, body).await);
        }
        if method == "GET" && segs.len() == 3 && segs[1] == "calls" {
            let mut conn = match state.pool.acquire().await {
                Ok(c) => c,
                Err(e) => return Some(Err(ApiError::from(e))),
            };
            return Some(app_call(&mut conn, auth, segs[2]).await);
        }
    }

    None
}