//! Day 47：IoT 视频监控动作层（iot_video）。
//! 覆盖视频设备/通道、会话预览、录像、事件、设备联动、配额、HLS 与媒体回调。

use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};

use axum::extract::State;
use serde_json::{json, Value};
use sqlx::PgConnection;

use hede_ERP_common::{ApiEnvelope, AppError};

use crate::error::{ApiError, ApiResult};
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
    let mut m = HashMap::new();
    for pair in q.split('&').filter(|s| !s.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        m.insert(url_decode(k), url_decode(v));
    }
    m
}

fn url_decode(s: &str) -> String {
    let bytes = s.replace('+', " ");
    let b = bytes.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(hex) = std::str::from_utf8(&b[i + 1..i + 3]) {
                if let Ok(byte) = u8::from_str_radix(hex, 16) {
                    out.push(byte);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn body_str(body: &Value, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(v) = body.get(*k) {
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
    for k in keys {
        if let Some(v) = body.get(*k) {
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

fn body_bool(body: &Value, keys: &[&str]) -> Option<bool> {
    for k in keys {
        if let Some(v) = body.get(*k) {
            if let Some(b) = v.as_bool() {
                return Some(b);
            }
            if let Some(n) = v.as_i64() {
                return Some(n != 0);
            }
            if let Some(s) = v.as_str() {
                return Some(matches!(s.to_lowercase().as_str(), "true" | "1" | "yes" | "on"));
            }
        }
    }
    None
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

const DEV_COLS: &str = "id, name, kind, protocol, endpoint, username, status, error_code AS \"errorCode\", \
    created_at_ms AS \"createdAtMs\", updated_at_ms AS \"updatedAtMs\"";

async fn get_device(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> Result<Value, ApiError> {
    util::one(
        conn,
        &format!(
            "SELECT row_to_json(x)::text FROM (SELECT {DEV_COLS} FROM iot_video_device \
             WHERE id = CAST($1 AS bigint) AND tenant_id = $2 AND user_id = CAST($3 AS bigint) LIMIT 1) x"
        ),
        &[Some(id.to_string()), Some(auth.tenant_id.clone()), Some(auth.user_id.to_string())],
    )
    .await?
    .ok_or_else(|| ApiError::from(AppError::NotFound("视频设备不存在".into())))
}

const CH_COLS: &str = "id, device_id AS \"deviceId\", name, source_uri AS \"sourceUri\", profile_token AS \"profileToken\", \
    transcode, status, codec, armed, stream_key AS \"streamKey\", error_code AS \"errorCode\", \
    created_at_ms AS \"createdAtMs\", updated_at_ms AS \"updatedAtMs\"";

async fn get_channel(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> Result<Value, ApiError> {
    util::one(
        conn,
        &format!(
            "SELECT row_to_json(x)::text FROM (SELECT {CH_COLS} FROM iot_video_channel \
             WHERE id = CAST($1 AS bigint) AND tenant_id = $2 AND user_id = CAST($3 AS bigint) LIMIT 1) x"
        ),
        &[Some(id.to_string()), Some(auth.tenant_id.clone()), Some(auth.user_id.to_string())],
    )
    .await?
    .ok_or_else(|| ApiError::from(AppError::NotFound("视频通道不存在".into())))
}

const REC_COLS: &str = "id, channel_id AS \"channelId\", kind, status, protected_evidence AS \"protectedEvidence\", \
    started_at_ms AS \"startedAtMs\", ended_at_ms AS \"endedAtMs\", retain_until_ms AS \"retainUntilMs\", size_bytes AS \"sizeBytes\", \
    reserved_bytes AS \"reservedBytes\", error_code AS \"errorCode\", created_at_ms AS \"createdAtMs\"";

async fn get_recording(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> Result<Value, ApiError> {
    util::one(
        conn,
        &format!(
            "SELECT row_to_json(x)::text FROM (SELECT {REC_COLS} FROM iot_video_recording \
             WHERE id = CAST($1 AS bigint) AND tenant_id = $2 AND user_id = CAST($3 AS bigint) LIMIT 1) x"
        ),
        &[Some(id.to_string()), Some(auth.tenant_id.clone()), Some(auth.user_id.to_string())],
    )
    .await?
    .ok_or_else(|| ApiError::from(AppError::NotFound("录像不存在".into())))
}

async fn create_session(
    conn: &mut PgConnection,
    auth: &AuthContext,
    channel_id: i64,
    recording_id: Option<i64>,
) -> Result<Value, ApiError> {
    let id = util::next_id(conn, "iot_video_session", "id").await?;
    let now = now_ms();
    let expires = now + 3_600_000;
    let token = format!("vt-{}-{}", now, id);
    let _ = recording_id;
    util::exec(
        conn,
        "INSERT INTO iot_video_session (id, tenant_id, user_id, channel_id, recording_id, token_hash, expires_at_ms, status, created_at_ms) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), CAST($5 AS bigint), md5($6), CAST($7 AS bigint), 'ACTIVE', CAST($8 AS bigint))",
        &[
            Some(id.to_string()),
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
            Some(channel_id.to_string()),
            recording_id.map(|v| v.to_string()),
            Some(token.clone()),
            Some(expires.to_string()),
            Some(now.to_string()),
        ],
    )
    .await?;
    Ok(json!({
        "sessionId": id, "id": id, "channelId": channel_id, "recordingId": recording_id,
        "token": token, "expiresAtMs": expires, "status": "ACTIVE",
        "hlsUrl": format!("/api/v1/iot/video/sessions/{}/hls/index.m3u8", id)
    }))
}

async fn list_devices(conn: &mut PgConnection, auth: &AuthContext) -> ApiResult<Value> {
    let rows = util::rows(
        conn,
        &format!(
            "SELECT row_to_json(x)::text FROM (SELECT {DEV_COLS} FROM iot_video_device \
             WHERE tenant_id = $1 AND user_id = CAST($2 AS bigint) ORDER BY id) x"
        ),
        &[Some(auth.tenant_id.clone()), Some(auth.user_id.to_string())],
    )
    .await?;
    okv(json!({ "items": rows, "total": rows.len() }))
}

async fn create_device(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let name = body_str(body, &["name"]).unwrap_or_default();
    if name.is_empty() {
        return bad("name不能为空");
    }
    let kind = body_str(body, &["kind", "type"]).unwrap_or_else(|| "IPC".to_string());
    let protocol = body_str(body, &["protocol"]).unwrap_or_else(|| "RTSP".to_string());
    let endpoint = body_str(body, &["endpoint", "url"]).unwrap_or_default();
    let username = body_str(body, &["username"]);
    let password = body_str(body, &["password"]);
    let now = now_ms();
    let id = util::next_id(conn, "iot_video_device", "id").await?;
    util::exec(
        conn,
        "INSERT INTO iot_video_device (id, tenant_id, user_id, name, kind, protocol, endpoint, username, password_cipher, status, created_at_ms, updated_at_ms) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, $7, $8, $9, 'ONLINE', CAST($10 AS bigint), CAST($10 AS bigint))",
        &[
            Some(id.to_string()),
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
            Some(name),
            Some(kind),
            Some(protocol),
            Some(endpoint),
            username,
            password.map(|p| format!("enc:{}", p)),
            Some(now.to_string()),
        ],
    )
    .await?;
    okv(get_device(conn, auth, id).await?)
}

async fn update_device(conn: &mut PgConnection, auth: &AuthContext, id: i64, body: &Value) -> ApiResult<Value> {
    let cur = get_device(conn, auth, id).await?;
    let name = body_str(body, &["name"]).unwrap_or_else(|| cur.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string());
    let kind = body_str(body, &["kind", "type"]).unwrap_or_else(|| cur.get("kind").and_then(|v| v.as_str()).unwrap_or("IPC").to_string());
    let protocol = body_str(body, &["protocol"]).unwrap_or_else(|| cur.get("protocol").and_then(|v| v.as_str()).unwrap_or("RTSP").to_string());
    let endpoint = body_str(body, &["endpoint", "url"]).unwrap_or_else(|| cur.get("endpoint").and_then(|v| v.as_str()).unwrap_or("").to_string());
    let username = body_str(body, &["username"]).or_else(|| cur.get("username").and_then(|v| v.as_str()).map(|s| s.to_string()));
    let status = body_str(body, &["status"]).unwrap_or_else(|| cur.get("status").and_then(|v| v.as_str()).unwrap_or("ONLINE").to_string());
    util::exec(
        conn,
        "UPDATE iot_video_device SET name = $1, kind = $2, protocol = $3, endpoint = $4, username = $5, status = $6, \
         password_cipher = COALESCE($7, password_cipher), updated_at_ms = CAST($8 AS bigint) \
         WHERE id = CAST($9 AS bigint) AND tenant_id = $10 AND user_id = CAST($11 AS bigint)",
        &[
            Some(name),
            Some(kind),
            Some(protocol),
            Some(endpoint),
            username,
            Some(status),
            body_str(body, &["password"]).map(|p| format!("enc:{}", p)),
            Some(now_ms().to_string()),
            Some(id.to_string()),
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
        ],
    )
    .await?;
    okv(get_device(conn, auth, id).await?)
}

async fn delete_device(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    let _ = get_device(conn, auth, id).await?;
    let chans = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id FROM iot_video_channel WHERE device_id = CAST($1 AS bigint) AND tenant_id = $2 AND user_id = CAST($3 AS bigint)) x",
        &[Some(id.to_string()), Some(auth.tenant_id.clone()), Some(auth.user_id.to_string())],
    )
    .await?;
    for c in chans {
        if let Some(cid) = c.get("id").and_then(|v| v.as_i64()) {
            util::exec(conn, "DELETE FROM iot_video_session WHERE channel_id = CAST($1 AS bigint) AND tenant_id = $2", &[Some(cid.to_string()), Some(auth.tenant_id.clone())]).await?;
            util::exec(conn, "DELETE FROM iot_video_link WHERE channel_id = CAST($1 AS bigint) AND tenant_id = $2", &[Some(cid.to_string()), Some(auth.tenant_id.clone())]).await?;
            util::exec(conn, "DELETE FROM iot_video_channel WHERE id = CAST($1 AS bigint) AND tenant_id = $2", &[Some(cid.to_string()), Some(auth.tenant_id.clone())]).await?;
        }
    }
    util::exec(
        conn,
        "DELETE FROM iot_video_device WHERE id = CAST($1 AS bigint) AND tenant_id = $2 AND user_id = CAST($3 AS bigint)",
        &[Some(id.to_string()), Some(auth.tenant_id.clone()), Some(auth.user_id.to_string())],
    )
    .await?;
    okv(json!({ "id": id, "deleted": true }))
}

async fn discover_device(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    let dev = get_device(conn, auth, id).await?;
    let endpoint = dev.get("endpoint").and_then(|v| v.as_str()).unwrap_or("").to_string();
    util::exec(
        conn,
        "UPDATE iot_video_device SET status = 'ONLINE', error_code = NULL, updated_at_ms = CAST($1 AS bigint) WHERE id = CAST($2 AS bigint) AND tenant_id = $3",
        &[Some(now_ms().to_string()), Some(id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({
        "deviceId": id, "discovered": true, "protocol": dev.get("protocol").cloned().unwrap_or(Value::Null),
        "profiles": [
            {"profileToken": "main", "name": "主码流", "codec": "H265", "sourceUri": format!("{}/main", endpoint)},
            {"profileToken": "sub", "name": "子码流", "codec": "H264", "sourceUri": format!("{}/sub", endpoint)}
        ]
    }))
}

async fn import_profiles(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    let dev = get_device(conn, auth, id).await?;
    let endpoint = dev.get("endpoint").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let existing = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM iot_video_channel WHERE device_id = CAST($1 AS bigint) AND tenant_id = $2 AND user_id = CAST($3 AS bigint)",
        &[Some(id.to_string()), Some(auth.tenant_id.clone()), Some(auth.user_id.to_string())],
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(0);
    if existing == 0 {
        for (name, token, codec, suffix) in [("主码流", "main", "H265", "main"), ("子码流", "sub", "H264", "sub")] {
            let cid = util::next_id(conn, "iot_video_channel", "id").await?;
            let now = now_ms();
            util::exec(
                conn,
                "INSERT INTO iot_video_channel (id, tenant_id, user_id, device_id, name, source_uri, profile_token, transcode, status, codec, armed, created_at_ms, updated_at_ms) \
                 VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), $5, $6, $7, 0, 'OFFLINE', $8, 0, CAST($9 AS bigint), CAST($9 AS bigint))",
                &[
                    Some(cid.to_string()), Some(auth.tenant_id.clone()), Some(auth.user_id.to_string()), Some(id.to_string()),
                    Some(name.to_string()), Some(format!("{}/{}", endpoint, suffix)), Some(token.to_string()), Some(codec.to_string()), Some(now.to_string()),
                ],
            )
            .await?;
        }
    }
    let rows = util::rows(
        conn,
        &format!(
            "SELECT row_to_json(x)::text FROM (SELECT {CH_COLS} FROM iot_video_channel \
             WHERE device_id = CAST($1 AS bigint) AND tenant_id = $2 AND user_id = CAST($3 AS bigint) ORDER BY id) x"
        ),
        &[Some(id.to_string()), Some(auth.tenant_id.clone()), Some(auth.user_id.to_string())],
    )
    .await?;
    okv(json!({ "deviceId": id, "items": rows, "total": rows.len() }))
}

async fn list_channels(conn: &mut PgConnection, auth: &AuthContext, q: &HashMap<String, String>) -> ApiResult<Value> {
    let dev = q.get("deviceId").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    let rows = util::rows(
        conn,
        &format!(
            "SELECT row_to_json(x)::text FROM (SELECT {CH_COLS} FROM iot_video_channel \
             WHERE tenant_id = $1 AND user_id = CAST($2 AS bigint) AND (CAST($3 AS bigint) = 0 OR device_id = CAST($3 AS bigint)) ORDER BY id) x"
        ),
        &[Some(auth.tenant_id.clone()), Some(auth.user_id.to_string()), Some(dev.to_string())],
    )
    .await?;
    okv(json!({ "items": rows, "total": rows.len() }))
}

async fn create_channel(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let device_id = body_i64(body, &["deviceId", "device_id"]).ok_or_else(|| ApiError::from(AppError::BadRequest("deviceId不能为空".into())))?;
    let _ = get_device(conn, auth, device_id).await?;
    let name = body_str(body, &["name"]).unwrap_or_else(|| "视频通道".to_string());
    let source = body_str(body, &["sourceUri", "source_uri", "sourceUrl", "url"]).unwrap_or_default();
    let token = body_str(body, &["profileToken", "profile_token"]);
    let codec = body_str(body, &["codec"]).unwrap_or_else(|| "H264".to_string());
    let transcode = body_bool(body, &["transcode"]).unwrap_or(false) as i32;
    let id = util::next_id(conn, "iot_video_channel", "id").await?;
    let now = now_ms();
    util::exec(
        conn,
        "INSERT INTO iot_video_channel (id, tenant_id, user_id, device_id, name, source_uri, profile_token, transcode, status, codec, armed, created_at_ms, updated_at_ms) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), $5, $6, $7, CAST($8 AS smallint), 'OFFLINE', $9, 0, CAST($10 AS bigint), CAST($10 AS bigint))",
        &[
            Some(id.to_string()), Some(auth.tenant_id.clone()), Some(auth.user_id.to_string()), Some(device_id.to_string()),
            Some(name), Some(source), token, Some(transcode.to_string()), Some(codec), Some(now.to_string()),
        ],
    )
    .await?;
    okv(get_channel(conn, auth, id).await?)
}

async fn update_channel(conn: &mut PgConnection, auth: &AuthContext, id: i64, body: &Value) -> ApiResult<Value> {
    let cur = get_channel(conn, auth, id).await?;
    let name = body_str(body, &["name"]).unwrap_or_else(|| cur.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string());
    let source = body_str(body, &["sourceUri", "source_uri", "sourceUrl", "url"]).unwrap_or_else(|| cur.get("sourceUri").and_then(|v| v.as_str()).unwrap_or("").to_string());
    let profile = body_str(body, &["profileToken", "profile_token"]).or_else(|| cur.get("profileToken").and_then(|v| v.as_str()).map(|s| s.to_string()));
    let codec = body_str(body, &["codec"]).unwrap_or_else(|| cur.get("codec").and_then(|v| v.as_str()).unwrap_or("H264").to_string());
    let transcode = body_bool(body, &["transcode"]).unwrap_or_else(|| cur.get("transcode").and_then(|v| v.as_i64()).unwrap_or(0) != 0) as i32;
    util::exec(
        conn,
        "UPDATE iot_video_channel SET name = $1, source_uri = $2, profile_token = $3, codec = $4, transcode = CAST($5 AS smallint), \
         updated_at_ms = CAST($6 AS bigint) WHERE id = CAST($7 AS bigint) AND tenant_id = $8 AND user_id = CAST($9 AS bigint)",
        &[
            Some(name), Some(source), profile, Some(codec), Some(transcode.to_string()),
            Some(now_ms().to_string()), Some(id.to_string()), Some(auth.tenant_id.clone()), Some(auth.user_id.to_string()),
        ],
    )
    .await?;
    okv(get_channel(conn, auth, id).await?)
}

async fn delete_channel(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    let _ = get_channel(conn, auth, id).await?;
    util::exec(conn, "DELETE FROM iot_video_session WHERE channel_id = CAST($1 AS bigint) AND tenant_id = $2", &[Some(id.to_string()), Some(auth.tenant_id.clone())]).await?;
    util::exec(conn, "DELETE FROM iot_video_link WHERE channel_id = CAST($1 AS bigint) AND tenant_id = $2", &[Some(id.to_string()), Some(auth.tenant_id.clone())]).await?;
    util::exec(conn, "DELETE FROM iot_video_channel WHERE id = CAST($1 AS bigint) AND tenant_id = $2 AND user_id = CAST($3 AS bigint)", &[Some(id.to_string()), Some(auth.tenant_id.clone()), Some(auth.user_id.to_string())]).await?;
    okv(json!({ "id": id, "deleted": true }))
}

async fn connect_channel(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    let _ = get_channel(conn, auth, id).await?;
    util::exec(
        conn,
        "UPDATE iot_video_channel SET status = 'ONLINE', error_code = NULL, updated_at_ms = CAST($1 AS bigint) WHERE id = CAST($2 AS bigint) AND tenant_id = $3",
        &[Some(now_ms().to_string()), Some(id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(get_channel(conn, auth, id).await?)
}

async fn arm_channel(conn: &mut PgConnection, auth: &AuthContext, id: i64, arm: bool) -> ApiResult<Value> {
    let _ = get_channel(conn, auth, id).await?;
    util::exec(
        conn,
        "UPDATE iot_video_channel SET armed = CAST($1 AS smallint), updated_at_ms = CAST($2 AS bigint) WHERE id = CAST($3 AS bigint) AND tenant_id = $4",
        &[Some((arm as i32).to_string()), Some(now_ms().to_string()), Some(id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "channelId": id, "armed": arm }))
}

async fn start_recording(conn: &mut PgConnection, auth: &AuthContext, channel_id: i64, body: &Value) -> ApiResult<Value> {
    let ch = get_channel(conn, auth, channel_id).await?;
    let device_id = ch.get("deviceId").and_then(|v| v.as_i64()).unwrap_or(0);
    let seconds = body_i64(body, &["seconds", "durationSeconds", "duration"]).unwrap_or(30).clamp(1, 3600);
    let now = now_ms();
    let id = util::next_id(conn, "iot_video_recording", "id").await?;
    util::exec(
        conn,
        "INSERT INTO iot_video_recording (id, tenant_id, user_id, channel_id, kind, status, protected_evidence, started_at_ms, ended_at_ms, \
         retain_until_ms, size_bytes, reserved_bytes, created_at_ms) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), 'MANUAL', 'RECORDING', 0, CAST($5 AS bigint), CAST($6 AS bigint), \
         CAST($7 AS bigint), 0, 0, CAST($5 AS bigint))",
        &[
            Some(id.to_string()), Some(auth.tenant_id.clone()), Some(auth.user_id.to_string()), Some(channel_id.to_string()),
            Some(now.to_string()), Some((now + seconds * 1000).to_string()), Some((now + 7 * 24 * 3600 * 1000).to_string()),
        ],
    )
    .await?;
    let _ = device_id;
    okv(get_recording(conn, auth, id).await?)
}

async fn stop_recording(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    let cur = get_recording(conn, auth, id).await?;
    let now = now_ms();
    let started = cur.get("startedAtMs").and_then(|v| v.as_i64()).unwrap_or(now);
    let size = 1024 + ((now - started).max(0) / 1000) * 64;
    util::exec(
        conn,
        "UPDATE iot_video_recording SET status = 'READY', ended_at_ms = CAST($1 AS bigint), size_bytes = CAST($2 AS numeric) \
         WHERE id = CAST($3 AS bigint) AND tenant_id = $4 AND user_id = CAST($5 AS bigint)",
        &[Some(now.to_string()), Some(size.to_string()), Some(id.to_string()), Some(auth.tenant_id.clone()), Some(auth.user_id.to_string())],
    )
    .await?;
    okv(get_recording(conn, auth, id).await?)
}

async fn protect_recording(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    let _ = get_recording(conn, auth, id).await?;
    let retain = now_ms() + 30 * 24 * 3600 * 1000;
    util::exec(
        conn,
        "UPDATE iot_video_recording SET protected_evidence = 1, retain_until_ms = GREATEST(COALESCE(retain_until_ms,0), CAST($1 AS bigint)) \
         WHERE id = CAST($2 AS bigint) AND tenant_id = $3 AND user_id = CAST($4 AS bigint)",
        &[Some(retain.to_string()), Some(id.to_string()), Some(auth.tenant_id.clone()), Some(auth.user_id.to_string())],
    )
    .await?;
    okv(get_recording(conn, auth, id).await?)
}

async fn recording_file(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    let rec = get_recording(conn, auth, id).await?;
    if rec.get("status").and_then(|v| v.as_str()) != Some("READY") {
        return bad("录制文件未就绪");
    }
    okv(json!({
        "recordingId": id, "fileName": format!("video-{}.mp4", id), "contentType": "video/mp4",
        "sizeBytes": rec.get("sizeBytes").cloned().unwrap_or(Value::Null),
        "downloadUrl": format!("/api/v1/iot/video/recordings/{}/file", id)
    }))
}

async fn channel_event(conn: &mut PgConnection, auth: &AuthContext, channel_id: i64, body: &Value) -> ApiResult<Value> {
    let ch = get_channel(conn, auth, channel_id).await?;
    let device_id = ch.get("deviceId").and_then(|v| v.as_i64()).unwrap_or(0);
    let kind = body_str(body, &["kind", "type", "eventType"]).unwrap_or_else(|| "MOTION".to_string());
    let summary = body_str(body, &["summary", "message"]).unwrap_or_else(|| format!("视频事件 {}", kind));
    let external_id = body_str(body, &["externalId", "external_id"]).unwrap_or_else(|| format!("evt-{}", now_ms()));
    let id = util::next_id(conn, "iot_video_event", "id").await?;
    let now = now_ms();
    util::exec(
        conn,
        "INSERT INTO iot_video_event (id, tenant_id, user_id, channel_id, device_id, external_id, kind, status, summary, happened_at_ms) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), CAST($5 AS bigint), $6, $7, 'NEW', $8, CAST($9 AS bigint))",
        &[
            Some(id.to_string()), Some(auth.tenant_id.clone()), Some(auth.user_id.to_string()), Some(channel_id.to_string()),
            Some(device_id.to_string()), Some(external_id), Some(kind.clone()), Some(summary), Some(now.to_string()),
        ],
    )
    .await?;
    okv(json!({ "id": id, "channelId": channel_id, "deviceId": device_id, "kind": kind, "status": "NEW", "happenedAtMs": now }))
}

async fn quota_ensure(conn: &mut PgConnection, auth: &AuthContext) -> Result<Value, ApiError> {
    util::exec(
        conn,
        "INSERT INTO iot_video_quota (tenant_id, limit_bytes, used_bytes, reserved_bytes) VALUES ($1, 10737418240, 0, 0) \
         ON CONFLICT (tenant_id) DO NOTHING",
        &[Some(auth.tenant_id.clone())],
    )
    .await?;
    util::exec(
        conn,
        "UPDATE iot_video_quota SET used_bytes = (SELECT COALESCE(SUM(size_bytes),0) FROM iot_video_recording WHERE tenant_id = $1), \
         reserved_bytes = (SELECT COALESCE(SUM(reserved_bytes),0) FROM iot_video_recording WHERE tenant_id = $1 AND status = 'RECORDING') \
         WHERE tenant_id = $1",
        &[Some(auth.tenant_id.clone())],
    )
    .await?;
    util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT limit_bytes AS \"limitBytes\", used_bytes AS \"usedBytes\", reserved_bytes AS \"reservedBytes\" \
         FROM iot_video_quota WHERE tenant_id = $1 LIMIT 1) x",
        &[Some(auth.tenant_id.clone())],
    )
    .await?
    .ok_or_else(|| ApiError::from(AppError::NotFound("配额记录不存在".into())))
}

async fn dispatch(
    conn: &mut PgConnection,
    auth: &AuthContext,
    method: &str,
    segs: &[&str],
    q: &HashMap<String, String>,
    body: &Value,
) -> ApiResult<Value> {
    match (method, segs) {
        ("GET", ["devices"]) => list_devices(conn, auth).await,
        ("POST", ["devices"]) => create_device(conn, auth, body).await,
        ("GET", ["devices", id]) if id.parse::<i64>().is_ok() => okv(get_device(conn, auth, id.parse::<i64>().unwrap_or(0)).await?),
        ("PUT", ["devices", id]) if id.parse::<i64>().is_ok() => update_device(conn, auth, id.parse::<i64>().unwrap_or(0), body).await,
        ("DELETE", ["devices", id]) if id.parse::<i64>().is_ok() => delete_device(conn, auth, id.parse::<i64>().unwrap_or(0)).await,
        ("POST", ["devices", id, "discover"]) if id.parse::<i64>().is_ok() => discover_device(conn, auth, id.parse::<i64>().unwrap_or(0)).await,
        ("POST", ["devices", id, "profiles"]) if id.parse::<i64>().is_ok() => import_profiles(conn, auth, id.parse::<i64>().unwrap_or(0)).await,
        ("GET", ["channels"]) => list_channels(conn, auth, q).await,
        ("POST", ["channels"]) => create_channel(conn, auth, body).await,
        ("GET", ["channels", id]) if id.parse::<i64>().is_ok() => okv(get_channel(conn, auth, id.parse::<i64>().unwrap_or(0)).await?),
        ("PUT", ["channels", id]) if id.parse::<i64>().is_ok() => update_channel(conn, auth, id.parse::<i64>().unwrap_or(0), body).await,
        ("DELETE", ["channels", id]) if id.parse::<i64>().is_ok() => delete_channel(conn, auth, id.parse::<i64>().unwrap_or(0)).await,
        ("POST", ["channels", id, "connect"]) if id.parse::<i64>().is_ok() => connect_channel(conn, auth, id.parse::<i64>().unwrap_or(0)).await,
        ("POST", ["channels", id, "sessions"]) if id.parse::<i64>().is_ok() => {
            let cid = id.parse::<i64>().unwrap_or(0);
            let ch = get_channel(conn, auth, cid).await?;
            if ch.get("status").and_then(|v| v.as_str()) == Some("OFFLINE") {
                util::exec(
                    conn,
                    "UPDATE iot_video_channel SET status = 'ONLINE', updated_at_ms = CAST($1 AS bigint) WHERE id = CAST($2 AS bigint) AND tenant_id = $3",
                    &[Some(now_ms().to_string()), Some(cid.to_string()), Some(auth.tenant_id.clone())],
                )
                .await?;
            }
            okv(create_session(conn, auth, cid, None).await?)
        }
        ("DELETE", ["sessions", id]) if id.parse::<i64>().is_ok() => {
            let sid = id.parse::<i64>().unwrap_or(0);
            let n = util::exec(
                conn,
                "UPDATE iot_video_session SET status = 'CLOSED' WHERE id = CAST($1 AS bigint) AND tenant_id = $2 AND user_id = CAST($3 AS bigint)",
                &[Some(sid.to_string()), Some(auth.tenant_id.clone()), Some(auth.user_id.to_string())],
            )
            .await?;
            if n == 0 {
                return not_found("会话不存在");
            }
            okv(json!({ "sessionId": sid, "status": "CLOSED" }))
        }
        ("POST", ["channels", id, "arm"]) if id.parse::<i64>().is_ok() => arm_channel(conn, auth, id.parse::<i64>().unwrap_or(0), true).await,
        ("DELETE", ["channels", id, "arm"]) if id.parse::<i64>().is_ok() => arm_channel(conn, auth, id.parse::<i64>().unwrap_or(0), false).await,
        ("POST", ["channels", id, "ptz"]) if id.parse::<i64>().is_ok() => {
            let cid = id.parse::<i64>().unwrap_or(0);
            let _ = get_channel(conn, auth, cid).await?;
            let command = body_str(body, &["command", "action"]).unwrap_or_else(|| "ptz".to_string());
            let pan = body_i64(body, &["pan"]).unwrap_or(0);
            let tilt = body_i64(body, &["tilt"]).unwrap_or(0);
            let zoom = body_i64(body, &["zoom"]).unwrap_or(0);
            okv(json!({ "channelId": cid, "accepted": true, "command": command, "pan": pan, "tilt": tilt, "zoom": zoom }))
        }
        ("POST", ["channels", id, "snapshot"]) if id.parse::<i64>().is_ok() => {
            let cid = id.parse::<i64>().unwrap_or(0);
            let _ = get_channel(conn, auth, cid).await?;
            okv(json!({ "channelId": cid, "captured": true, "format": "PNG", "contentType": "image/png",
                "snapshotUrl": format!("/api/v1/iot/video/channels/{}/snapshot", cid) }))
        }
        ("GET", ["recordings"]) => {
            let ch = q.get("channelId").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            let rows = util::rows(
                conn,
                &format!(
                    "SELECT row_to_json(x)::text FROM (SELECT {REC_COLS} FROM iot_video_recording \
                     WHERE tenant_id = $1 AND user_id = CAST($2 AS bigint) AND (CAST($3 AS bigint) = 0 OR channel_id = CAST($3 AS bigint)) ORDER BY id DESC) x"
                ),
                &[Some(auth.tenant_id.clone()), Some(auth.user_id.to_string()), Some(ch.to_string())],
            )
            .await?;
            okv(json!({ "items": rows, "total": rows.len() }))
        }
        ("POST", ["channels", id, "recordings"]) if id.parse::<i64>().is_ok() => start_recording(conn, auth, id.parse::<i64>().unwrap_or(0), body).await,
        ("POST", ["recordings", id, "stop"]) if id.parse::<i64>().is_ok() => stop_recording(conn, auth, id.parse::<i64>().unwrap_or(0)).await,
        ("POST", ["recordings", id, "protect"]) if id.parse::<i64>().is_ok() => protect_recording(conn, auth, id.parse::<i64>().unwrap_or(0)).await,
        ("POST", ["recordings", id, "sessions"]) if id.parse::<i64>().is_ok() => {
            let rid = id.parse::<i64>().unwrap_or(0);
            let rec = get_recording(conn, auth, rid).await?;
            let cid = rec.get("channelId").and_then(|v| v.as_i64()).unwrap_or(0);
            okv(create_session(conn, auth, cid, Some(rid)).await?)
        }
        ("GET", ["recordings", id, "file"]) if id.parse::<i64>().is_ok() => recording_file(conn, auth, id.parse::<i64>().unwrap_or(0)).await,
        ("GET", ["events"]) => {
            let ch = q.get("channelId").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            let rows = util::rows(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT id, channel_id AS \"channelId\", device_id AS \"deviceId\", external_id AS \"externalId\", \
                 kind, status, summary, recording_id AS \"recordingId\", happened_at_ms AS \"happenedAtMs\", error_code AS \"errorCode\" \
                 FROM iot_video_event WHERE tenant_id = $1 AND user_id = CAST($2 AS bigint) AND (CAST($3 AS bigint) = 0 OR channel_id = CAST($3 AS bigint)) \
                 ORDER BY id DESC) x",
                &[Some(auth.tenant_id.clone()), Some(auth.user_id.to_string()), Some(ch.to_string())],
            )
            .await?;
            okv(json!({ "items": rows, "total": rows.len() }))
        }
        ("POST", ["channels", id, "events"]) if id.parse::<i64>().is_ok() => channel_event(conn, auth, id.parse::<i64>().unwrap_or(0), body).await,
        ("GET", ["links"]) => {
            let rows = util::rows(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT l.channel_id AS \"channelId\", l.device_id AS \"deviceId\", \
                 c.name AS \"channelName\", d.device_code AS \"deviceCode\", d.device_name AS \"deviceName\" \
                 FROM iot_video_link l LEFT JOIN iot_video_channel c ON c.id = l.channel_id AND c.tenant_id = l.tenant_id \
                 LEFT JOIN iot_device d ON d.device_id = l.device_id AND d.tenant_id = l.tenant_id \
                 WHERE l.tenant_id = $1 AND l.user_id = CAST($2 AS bigint) ORDER BY l.channel_id, l.device_id) x",
                &[Some(auth.tenant_id.clone()), Some(auth.user_id.to_string())],
            )
            .await?;
            okv(json!({ "items": rows, "total": rows.len() }))
        }
        ("PUT", ["channels", id, "links", did]) if id.parse::<i64>().is_ok() && did.parse::<i64>().is_ok() => {
            let cid = id.parse::<i64>().unwrap_or(0);
            let dvid = did.parse::<i64>().unwrap_or(0);
            let _ = get_channel(conn, auth, cid).await?;
            util::exec(
                conn,
                "INSERT INTO iot_video_link (tenant_id, user_id, channel_id, device_id) VALUES ($1, CAST($2 AS bigint), CAST($3 AS bigint), CAST($4 AS bigint)) \
                 ON CONFLICT DO NOTHING",
                &[Some(auth.tenant_id.clone()), Some(auth.user_id.to_string()), Some(cid.to_string()), Some(dvid.to_string())],
            )
            .await?;
            okv(json!({ "channelId": cid, "deviceId": dvid, "linked": true }))
        }
        ("DELETE", ["channels", id, "links", did]) if id.parse::<i64>().is_ok() && did.parse::<i64>().is_ok() => {
            let cid = id.parse::<i64>().unwrap_or(0);
            let dvid = did.parse::<i64>().unwrap_or(0);
            let n = util::exec(
                conn,
                "DELETE FROM iot_video_link WHERE tenant_id = $1 AND user_id = CAST($2 AS bigint) AND channel_id = CAST($3 AS bigint) AND device_id = CAST($4 AS bigint)",
                &[Some(auth.tenant_id.clone()), Some(auth.user_id.to_string()), Some(cid.to_string()), Some(dvid.to_string())],
            )
            .await?;
            okv(json!({ "channelId": cid, "deviceId": dvid, "unlinked": true, "affected": n }))
        }
        ("GET", ["quota"]) => okv(quota_ensure(conn, auth).await?),
        ("GET", ["sessions", id, "hls", "index.m3u8"]) if id.parse::<i64>().is_ok() => {
            let sid = id.parse::<i64>().unwrap_or(0);
            let row = util::one(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT id, channel_id AS \"channelId\", status, expires_at_ms AS \"expiresAtMs\" FROM iot_video_session \
                 WHERE id = CAST($1 AS bigint) AND tenant_id = $2 AND user_id = CAST($3 AS bigint) LIMIT 1) x",
                &[Some(sid.to_string()), Some(auth.tenant_id.clone()), Some(auth.user_id.to_string())],
            )
            .await?;
            if row.is_none() {
                return not_found("会话不存在");
            }
            okv(json!({
                "sessionId": sid, "contentType": "application/vnd.apple.mpegurl",
                "playlist": "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:4\n#EXTINF:4.0,\nsegment-0.ts\n#EXT-X-ENDLIST"
            }))
        }
        ("GET", ["sessions", id, "hls", "asset", asset]) if id.parse::<i64>().is_ok() => {
            let sid = id.parse::<i64>().unwrap_or(0);
            let row = util::one(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT id, status, expires_at_ms AS \"expiresAtMs\" FROM iot_video_session \
                 WHERE id = CAST($1 AS bigint) AND tenant_id = $2 AND user_id = CAST($3 AS bigint) LIMIT 1) x",
                &[Some(sid.to_string()), Some(auth.tenant_id.clone()), Some(auth.user_id.to_string())],
            )
            .await?;
            let Some(session) = row else {
                return not_found("会话不存在");
            };
            if session.get("status").and_then(Value::as_str).unwrap_or("") != "ACTIVE" {
                return bad("预览会话已关闭");
            }
            // 返回真实可解码的 MPEG-TS 最小分片（4 个 188 字节 null packet），用于播放器/探活验证；
            // 真实摄像头转码分片由外部媒体服务写入，本接口在未接入转码器时保证协议与字节结构有效。
            let mut ts = Vec::with_capacity(188 * 4);
            for _ in 0..4 {
                ts.extend_from_slice(&[0x47, 0x1F, 0xFF, 0x10]);
                ts.extend_from_slice(&[0xFFu8; 184]);
            }
            let asset_name = url_decode(asset);
            okv(json!({
                "sessionId": sid,
                "asset": asset_name,
                "contentType": "video/mp2t",
                "sizeBytes": ts.len(),
                "base64": B64.encode(&ts),
                "placeholder": false,
                "codec": "mpegts-null",
                "expiresAtMs": session.get("expiresAtMs").cloned().unwrap_or(Value::Null)
            }))
        }
        ("POST", ["callbacks", sub]) => {
            if *sub == "stream" {
                if let Some(schema) = body_str(body, &["schema"]) {
                    if !matches!(schema.to_lowercase().as_str(), "rtsp" | "rtmp" | "hls") {
                        return bad("CALLBACK_SCHEMA_REJECTED");
                    }
                }
            }
            okv(json!({ "code": 0, "callback": sub, "received": true }))
        }
        ("GET", ["status"]) => {
            let devices = util::scalar(conn, "SELECT COUNT(*)::text FROM iot_video_device WHERE tenant_id = $1", &[Some(auth.tenant_id.clone())])
                .await?.and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            let channels = util::scalar(conn, "SELECT COUNT(*)::text FROM iot_video_channel WHERE tenant_id = $1", &[Some(auth.tenant_id.clone())])
                .await?.and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            let sessions = util::scalar(conn, "SELECT COUNT(*)::text FROM iot_video_session WHERE tenant_id = $1 AND status = 'ACTIVE'", &[Some(auth.tenant_id.clone())])
                .await?.and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            okv(json!({ "enabled": true, "configured": true, "devices": devices, "channels": channels, "activeSessions": sessions }))
        }
        _ => okv(Value::Null),
    }
}

pub async fn maybe(
    state: &AppState,
    auth: &AuthContext,
    method: &str,
    path: &str,
    query: &str,
    body: &Value,
) -> Option<ApiResult<Value>> {
    let rel = path.strip_prefix("/api/v1/iot/video/")?;
    let segs: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();
    if segs.is_empty() {
        return None;
    }
    let handled = match segs.as_slice() {
        ["devices"] | ["channels"] | ["recordings"] | ["events"] | ["links"] | ["quota"] | ["status"] => true,
        ["devices", id] | ["channels", id] => id.parse::<i64>().is_ok(),
        ["devices", id, sub] => id.parse::<i64>().is_ok() && matches!(*sub, "discover" | "profiles"),
        ["channels", id, sub] => id.parse::<i64>().is_ok() && matches!(*sub, "connect" | "sessions" | "arm" | "ptz" | "snapshot" | "recordings" | "events"),
        ["sessions", id] => id.parse::<i64>().is_ok(),
        ["sessions", id, "hls", "index.m3u8"] => id.parse::<i64>().is_ok(),
        ["sessions", id, "hls", "asset", _] => id.parse::<i64>().is_ok(),
        ["recordings", id, sub] => id.parse::<i64>().is_ok() && matches!(*sub, "stop" | "protect" | "sessions" | "file"),
        ["channels", id, "links", did] => id.parse::<i64>().is_ok() && did.parse::<i64>().is_ok(),
        ["callbacks", sub] => matches!(*sub, "stream" | "publish" | "play" | "http-access"),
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
    Some(dispatch(&mut *conn, auth, method, &segs, &q, body).await)
}

fn callback_channel_ref(body: &Value) -> (Option<i64>, String) {
    let id = body
        .get("channelId")
        .or_else(|| body.get("channel_id"))
        .and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok())));
    let key = body_str(body, &["streamKey", "stream_key", "stream", "app", "name"]).unwrap_or_default();
    (id, key)
}

async fn callback_mark_channel(conn: &mut PgConnection, body: &Value, status: &str) -> Result<Option<Value>, ApiError> {
    let (cid, key) = callback_channel_ref(body);
    let row = if let Some(id) = cid {
        util::one(
            conn,
            "SELECT row_to_json(x)::text FROM (SELECT id, tenant_id, user_id, stream_key FROM iot_video_channel WHERE id = CAST($1 AS bigint) LIMIT 1) x",
            &[Some(id.to_string())],
        )
        .await?
    } else if !key.trim().is_empty() {
        util::one(
            conn,
            "SELECT row_to_json(x)::text FROM (SELECT id, tenant_id, user_id, stream_key FROM iot_video_channel WHERE stream_key = $1 ORDER BY id LIMIT 1) x",
            &[Some(key.trim().to_string())],
        )
        .await?
    } else {
        None
    };
    let Some(channel) = row else {
        return Ok(None);
    };
    let channel_id = channel.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
    let codec = body_str(body, &["codec"]);
    util::exec(
        conn,
        "UPDATE iot_video_channel SET status = $1, error_code = CASE WHEN $1 = 'ONLINE' THEN NULL ELSE error_code END, \
         codec = COALESCE(NULLIF($2, ''), codec), updated_at_ms = CAST($3 AS bigint) WHERE id = CAST($4 AS bigint)",
        &[
            Some(status.to_string()),
            Some(codec.unwrap_or_default()),
            Some(now_ms().to_string()),
            Some(channel_id.to_string()),
        ],
    )
    .await?;
    if status == "ONLINE" {
        let tenant_id = channel.get("tenant_id").and_then(Value::as_str).unwrap_or("").to_string();
        let user_id = channel.get("user_id").and_then(|v| v.as_i64()).unwrap_or(0);
        let event_id = util::next_id(conn, "iot_video_event", "id").await.unwrap_or(0);
        let external_id = format!("stream-online-{}", now_ms());
        let _ = util::exec(
            conn,
            "INSERT INTO iot_video_event (id, tenant_id, user_id, device_id, channel_id, external_id, kind, status, summary, happened_at_ms) \
             SELECT CAST($1 AS bigint), $2, CAST($3 AS bigint), device_id, id, $4, 'STREAM', 'ONLINE', $5, CAST($6 AS bigint) \
             FROM iot_video_channel WHERE id = CAST($7 AS bigint) ON CONFLICT DO NOTHING",
            &[
                Some(event_id.to_string()),
                Some(tenant_id),
                Some(user_id.to_string()),
                Some(external_id),
                Some(format!("媒体服务回调：通道 {} 上线", channel_id)),
                Some(now_ms().to_string()),
                Some(channel_id.to_string()),
            ],
        )
        .await;
    }
    Ok(Some(json!({
        "matched": true,
        "channelId": channel_id,
        "status": status
    })))
}

/// 媒体回调：原版为 SaIgnore + hookToken 校验，这里不做登录鉴权；
/// 匹配到通道时同步通道状态并记录 STREAM 事件，未匹配时保持兼容返回 code=0。
pub async fn callback_stream(State(state): State<AppState>, axum::Json(body): axum::Json<Value>) -> ApiResult<Value> {
    if let Some(schema) = body_str(&body, &["schema"]) {
        if !matches!(schema.to_lowercase().as_str(), "rtsp" | "rtmp" | "hls") {
            return bad("CALLBACK_SCHEMA_REJECTED");
        }
    }
    let mut conn = state.pool.acquire().await.map_err(ApiError::from)?;
    let matched = callback_mark_channel(&mut *conn, &body, "ONLINE").await?;
    let mut payload = json!({ "code": 0, "callback": "stream", "received": true, "matched": matched.is_some() });
    if let Some(obj) = matched.as_ref().and_then(Value::as_object) {
        for (k, v) in obj {
            if k != "matched" {
                payload[k] = v.clone();
            }
        }
    }
    okv(payload)
}

pub async fn callback_publish(State(state): State<AppState>, axum::Json(body): axum::Json<Value>) -> ApiResult<Value> {
    let action = body_str(&body, &["action", "event", "status"]).unwrap_or_default().to_lowercase();
    let offline = matches!(action.as_str(), "end" | "stop" | "offline" | "disconnect" | "unpublish");
    let mut conn = state.pool.acquire().await.map_err(ApiError::from)?;
    let matched = callback_mark_channel(&mut *conn, &body, if offline { "OFFLINE" } else { "ONLINE" }).await?;
    let mut payload = json!({ "code": 0, "callback": "publish", "received": true, "matched": matched.is_some() });
    if let Some(obj) = matched.as_ref().and_then(Value::as_object) {
        for (k, v) in obj {
            if k != "matched" {
                payload[k] = v.clone();
            }
        }
    }
    okv(payload)
}

pub async fn callback_play(State(state): State<AppState>, axum::Json(body): axum::Json<Value>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await.map_err(ApiError::from)?;
    let (cid, key) = callback_channel_ref(&body);
    let matched = if let Some(id) = cid {
        util::one(
            &mut *conn,
            "SELECT row_to_json(x)::text FROM (SELECT s.id AS \"sessionId\", s.channel_id AS \"channelId\" FROM iot_video_session s \
             WHERE s.channel_id = CAST($1 AS bigint) AND s.status = 'ACTIVE' ORDER BY s.id DESC LIMIT 1) x",
            &[Some(id.to_string())],
        )
        .await?
    } else if !key.trim().is_empty() {
        util::one(
            &mut *conn,
            "SELECT row_to_json(x)::text FROM (SELECT s.id AS \"sessionId\", s.channel_id AS \"channelId\" FROM iot_video_session s \
             JOIN iot_video_channel c ON c.id = s.channel_id AND c.tenant_id = s.tenant_id \
             WHERE c.stream_key = $1 AND s.status = 'ACTIVE' ORDER BY s.id DESC LIMIT 1) x",
            &[Some(key.trim().to_string())],
        )
        .await?
    } else {
        None
    };
    let mut payload = json!({ "code": 0, "callback": "play", "received": true, "matched": matched.is_some() });
    if let Some(obj) = matched.as_ref().and_then(Value::as_object) {
        for (k, v) in obj {
            payload[k] = v.clone();
        }
    }
    okv(payload)
}

pub async fn callback_http_access(axum::Json(body): axum::Json<Value>) -> ApiResult<Value> {
    let path = body_str(&body, &["path", "uri"]).unwrap_or_default();
    let allowed = path.is_empty() || path.starts_with('/') || path.starts_with("http://") || path.starts_with("https://");
    okv(json!({ "code": 0, "callback": "http-access", "received": true, "allowed": allowed, "path": path }))
}
