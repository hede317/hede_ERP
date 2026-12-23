//! Day 43：IM / MQQ 核心动作接口（好友请求、消息发送/已读/撤回、群管理、会话设置、收藏、通知）。
//! 覆盖 `im/app/*` 与 `im/chat/*` 中此前落入 cover 轻量兜底的动作路由，全部读写真实 `im_*` / `sys_user_notification` 表。

use std::collections::HashMap;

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

fn body_bool(body: &Value, keys: &[&str]) -> Option<bool> {
    for key in keys {
        if let Some(v) = body.get(*key) {
            if let Some(b) = v.as_bool() {
                return Some(b);
            }
            if let Some(s) = v.as_str() {
                match s {
                    "true" | "1" | "yes" => return Some(true),
                    "false" | "0" | "no" => return Some(false),
                    _ => {}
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

fn json_status(status: &str) -> String {
    format!("{{\"status\":\"{status}\"}}")
}

fn online_key(tenant_id: &str, user_id: i64) -> String {
    format!("hederp:im:online:{tenant_id}:{user_id}")
}

fn touch_online(state: &AppState, tenant_id: &str, user_id: i64) {
    state
        .cache
        .set(&online_key(tenant_id, user_id), "1", 120);
}

async fn user_exists(conn: &mut PgConnection, tenant_id: &str, user_id: i64) -> Result<bool, sqlx::Error> {
    let v = util::scalar(
        conn,
        "SELECT user_id::text FROM sys_user WHERE user_id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' LIMIT 1",
        &[Some(user_id.to_string()), Some(tenant_id.to_string())],
    )
    .await?;
    Ok(v.is_some())
}

async fn user_map(
    conn: &mut PgConnection,
    tenant_id: &str,
    user_id: i64,
) -> Result<Option<Value>, sqlx::Error> {
    util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT user_id AS \"userId\", user_name AS \"userName\", \
         nick_name AS \"nickName\", avatar, dept_id AS \"deptId\", phonenumber, email, status \
         FROM sys_user WHERE user_id = CAST($1 AS bigint) AND tenant_id = $2 LIMIT 1) x",
        &[Some(user_id.to_string()), Some(tenant_id.to_string())],
    )
    .await
}

async fn ensure_group_member(
    conn: &mut PgConnection,
    tenant_id: &str,
    group_id: i64,
    user_id: i64,
) -> Result<bool, sqlx::Error> {
    let v = util::scalar(
        conn,
        "SELECT 1::text FROM im_group_member WHERE group_id = CAST($1 AS bigint) \
         AND user_id = CAST($2 AS bigint) AND tenant_id = $3 LIMIT 1",
        &[
            Some(group_id.to_string()),
            Some(user_id.to_string()),
            Some(tenant_id.to_string()),
        ],
    )
    .await?;
    Ok(v.is_some())
}

async fn send_private(
    conn: &mut PgConnection,
    auth: &AuthContext,
    body: &Value,
) -> ApiResult<Value> {
    let to_user_id = body_i64(body, &["toUserId", "to_user_id"])
        .ok_or_else(|| ApiError::from(AppError::BadRequest("接收者ID无效".into())))?;
    if to_user_id == auth.user_id {
        return bad("不能给自己发私聊");
    }
    if !user_exists(conn, &auth.tenant_id, to_user_id)
        .await
        .map_err(ApiError::from)?
    {
        return bad("接收用户不存在");
    }
    let client_msg_id = body_str(body, &["clientMsgId", "client_msg_id"])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if let Some(cid) = &client_msg_id {
        let existing = util::scalar(
            conn,
            "SELECT message_id::text FROM im_message WHERE from_user_id = CAST($1 AS bigint) \
             AND to_user_id = CAST($2 AS bigint) AND group_id IS NULL AND client_msg_id = $3 \
             AND tenant_id = $4 LIMIT 1",
            &[
                Some(auth.user_id.to_string()),
                Some(to_user_id.to_string()),
                Some(cid.clone()),
                Some(auth.tenant_id.clone()),
            ],
        )
        .await
        .map_err(ApiError::from)?;
        if let Some(id) = existing {
            return okv(json!(id.parse::<i64>().unwrap_or(0)));
        }
    }
    let content = body_str(body, &["content"]).unwrap_or_default();
    if content.trim().is_empty() {
        return bad("消息内容不能为空");
    }
    let msg_type = body_str(body, &["msgType", "msg_type", "messageType"])
        .unwrap_or_else(|| "text".to_string());
    let forward_from = body_i64(body, &["forwardFrom", "forward_from"]);
    let reply_message_id = body_i64(body, &["replyMessageId", "reply_message_id"]);
    let mut reply_snippet: Option<String> = None;
    if let Some(origin_id) = reply_message_id {
        let origin = util::one(
            conn,
            "SELECT row_to_json(x)::text FROM (SELECT message_id, from_user_id, to_user_id, group_id, \
             content, revoked FROM im_message WHERE message_id = CAST($1 AS bigint) AND tenant_id = $2) x",
            &[Some(origin_id.to_string()), Some(auth.tenant_id.clone())],
        )
        .await
        .map_err(ApiError::from)?;
        match origin {
            Some(o) => {
                let revoked = o.get("revoked").and_then(|v| v.as_str()).unwrap_or("0");
                let group_id = o.get("group_id").and_then(|v| v.as_i64());
                let from = o.get("from_user_id").and_then(|v| v.as_i64()).unwrap_or(0);
                let to = o.get("to_user_id").and_then(|v| v.as_i64()).unwrap_or(0);
                let same_pair = (from == auth.user_id && to == to_user_id)
                    || (from == to_user_id && to == auth.user_id);
                if revoked == "1" || group_id.is_some() || !same_pair {
                    return bad("只能引用当前会话的消息");
                }
                let c = o.get("content").and_then(|v| v.as_str()).unwrap_or("");
                reply_snippet = Some(c.chars().take(200).collect());
            }
            None => return bad("引用的消息不存在"),
        }
    }
    let msg_id = util::next_id(conn, "im_message", "message_id")
        .await
        .map_err(ApiError::from)?;
    util::exec(
        conn,
        "INSERT INTO im_message (message_id, tenant_id, from_user_id, to_user_id, content, msg_type, \
         is_read, revoked, forward_from, client_msg_id, reply_message_id, reply_snippet, create_time, update_time) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), $5, $6, '0', '0', \
         CAST($7 AS bigint), NULLIF($8,''), CAST($9 AS bigint), $10, NOW(), NOW())",
        &[
            Some(msg_id.to_string()),
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
            Some(to_user_id.to_string()),
            Some(content.clone()),
            Some(msg_type.clone()),
            forward_from.map(|v| v.to_string()),
            client_msg_id.clone(),
            reply_message_id.map(|v| v.to_string()),
            reply_snippet.clone(),
        ],
    )
    .await
    .map_err(ApiError::from)?;
    // 接收方站内通知
    if let Some(from_user) = user_map(conn, &auth.tenant_id, auth.user_id)
        .await
        .map_err(ApiError::from)?
    {
        let sender = from_user
            .get("nickName")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .or_else(|| from_user.get("userName").and_then(|v| v.as_str()))
            .unwrap_or("用户");
        let notif_id = util::next_id(conn, "sys_user_notification", "notification_id")
            .await
            .map_err(ApiError::from)?;
        let ext = json!({
            "senderId": auth.user_id.to_string(),
            "fromUserId": auth.user_id.to_string(),
            "messageId": msg_id.to_string(),
            "chatType": "private",
            "targetId": auth.user_id.to_string(),
            "groupId": null
        })
        .to_string();
        let title = format!("私聊 · {sender}");
        let brief: String = content.chars().take(500).collect();
        let _ = util::exec(
            conn,
            "INSERT INTO sys_user_notification (notification_id, tenant_id, user_id, category, ref_type, ref_id, \
             title, content, read_flag, ext_json, create_time) VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), \
             'im_private', 'im_message', $4, $5, $6, '0', $7, NOW())",
            &[
                Some(notif_id.to_string()),
                Some(auth.tenant_id.clone()),
                Some(to_user_id.to_string()),
                Some(msg_id.to_string()),
                Some(title),
                Some(brief),
                Some(ext),
            ],
        )
        .await;
    }
    okv(json!(msg_id))
}

async fn send_group(
    conn: &mut PgConnection,
    auth: &AuthContext,
    body: &Value,
) -> ApiResult<Value> {
    let group_id = body_i64(body, &["groupId", "group_id"])
        .ok_or_else(|| ApiError::from(AppError::BadRequest("群组ID无效".into())))?;
    if !ensure_group_member(conn, &auth.tenant_id, group_id, auth.user_id)
        .await
        .map_err(ApiError::from)?
    {
        return bad("非群成员，无法发送消息");
    }
    let client_msg_id = body_str(body, &["clientMsgId", "client_msg_id"])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if let Some(cid) = &client_msg_id {
        let existing = util::scalar(
            conn,
            "SELECT message_id::text FROM im_message WHERE from_user_id = CAST($1 AS bigint) \
             AND group_id = CAST($2 AS bigint) AND client_msg_id = $3 AND tenant_id = $4 LIMIT 1",
            &[
                Some(auth.user_id.to_string()),
                Some(group_id.to_string()),
                Some(cid.clone()),
                Some(auth.tenant_id.clone()),
            ],
        )
        .await
        .map_err(ApiError::from)?;
        if let Some(id) = existing {
            return okv(json!(id.parse::<i64>().unwrap_or(0)));
        }
    }
    let content = body_str(body, &["content"]).unwrap_or_default();
    if content.trim().is_empty() {
        return bad("消息内容不能为空");
    }
    let msg_type = body_str(body, &["msgType", "msg_type", "messageType"])
        .unwrap_or_else(|| "text".to_string());
    let mention_ids = body
        .get("mentionUserIds")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_i64().map(|n| n.to_string()).or_else(|| v.as_str().map(|s| s.to_string())))
                .collect::<Vec<_>>()
                .join(",")
        });
    let forward_from = body_i64(body, &["forwardFrom", "forward_from"]);
    let reply_message_id = body_i64(body, &["replyMessageId", "reply_message_id"]);
    let msg_id = util::next_id(conn, "im_message", "message_id")
        .await
        .map_err(ApiError::from)?;
    util::exec(
        conn,
        "INSERT INTO im_message (message_id, tenant_id, from_user_id, group_id, content, msg_type, \
         is_read, revoked, forward_from, client_msg_id, mention_user_ids, reply_message_id, create_time, update_time) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), $5, $6, '0', '0', \
         CAST($7 AS bigint), NULLIF($8,''), $9, CAST($10 AS bigint), NOW(), NOW())",
        &[
            Some(msg_id.to_string()),
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
            Some(group_id.to_string()),
            Some(content),
            Some(msg_type),
            forward_from.map(|v| v.to_string()),
            client_msg_id,
            mention_ids,
            reply_message_id.map(|v| v.to_string()),
        ],
    )
    .await
    .map_err(ApiError::from)?;
    okv(json!(msg_id))
}

async fn mark_private_read(
    conn: &mut PgConnection,
    auth: &AuthContext,
    peer_id: i64,
) -> ApiResult<Value> {
    let updated = util::exec(
        conn,
        "UPDATE im_message SET is_read = '1', update_time = NOW() WHERE tenant_id = $1 \
         AND from_user_id = CAST($2 AS bigint) AND to_user_id = CAST($3 AS bigint) \
         AND group_id IS NULL AND COALESCE(is_read,'0') = '0'",
        &[
            Some(auth.tenant_id.clone()),
            Some(peer_id.to_string()),
            Some(auth.user_id.to_string()),
        ],
    )
    .await
    .map_err(ApiError::from)?;
    okv(json!(updated))
}

async fn mark_group_read(
    conn: &mut PgConnection,
    auth: &AuthContext,
    group_id: i64,
) -> ApiResult<Value> {
    if !ensure_group_member(conn, &auth.tenant_id, group_id, auth.user_id)
        .await
        .map_err(ApiError::from)?
    {
        return bad("非群成员");
    }
    let updated = util::exec(
        conn,
        "UPDATE im_message SET is_read = '1', update_time = NOW() WHERE tenant_id = $1 \
         AND group_id = CAST($2 AS bigint) AND from_user_id <> CAST($3 AS bigint) \
         AND COALESCE(is_read,'0') = '0'",
        &[
            Some(auth.tenant_id.clone()),
            Some(group_id.to_string()),
            Some(auth.user_id.to_string()),
        ],
    )
    .await
    .map_err(ApiError::from)?;
    okv(json!(updated))
}

async fn conversations(conn: &mut PgConnection, auth: &AuthContext) -> ApiResult<Value> {
    let private_rows = util::rows(
        conn,
        "WITH msgs AS ( \
            SELECT m.*, CASE WHEN m.from_user_id = CAST($1 AS bigint) THEN m.to_user_id ELSE m.from_user_id END AS peer_id \
            FROM im_message m WHERE m.tenant_id = $2 AND m.group_id IS NULL \
              AND (m.from_user_id = CAST($1 AS bigint) OR m.to_user_id = CAST($1 AS bigint)) \
              AND COALESCE(m.del_flag,'0') <> '2' AND COALESCE(m.revoked,'0') <> '1' \
              AND COALESCE(m.msg_type,'') <> 'friend_request' \
         ), latest AS ( \
            SELECT DISTINCT ON (peer_id) peer_id, message_id, content, msg_type, create_time \
            FROM msgs ORDER BY peer_id, message_id DESC \
         ), unread AS ( \
            SELECT from_user_id AS peer_id, COUNT(*) AS cnt FROM im_message \
            WHERE tenant_id = $2 AND group_id IS NULL AND to_user_id = CAST($1 AS bigint) \
              AND COALESCE(is_read,'0') = '0' AND COALESCE(revoked,'0') <> '1' \
              AND COALESCE(del_flag,'0') <> '2' GROUP BY from_user_id \
         ) \
         SELECT row_to_json(x)::text FROM ( \
            SELECT 'private' AS \"chatType\", l.peer_id::text AS \"targetId\", \
                   COALESCE(NULLIF(u.nick_name,''), u.user_name, '用户') AS title, u.avatar, \
                   l.content AS \"lastContent\", l.msg_type AS \"lastMessageType\", l.create_time AS \"lastTime\", \
                   COALESCE(un.cnt,0) AS \"unreadCount\", COALESCE(s.is_pinned,0) AS \"isPinned\", \
                   COALESCE(s.is_muted,0) AS \"isMuted\", s.pinned_at AS \"pinnedAt\" \
            FROM latest l LEFT JOIN sys_user u ON u.user_id = l.peer_id \
            LEFT JOIN unread un ON un.peer_id = l.peer_id \
            LEFT JOIN im_conversation_setting s ON s.user_id = CAST($1 AS bigint) \
              AND s.chat_type = 'private' AND s.target_id = l.peer_id AND s.tenant_id = $2 \
         ) x ORDER BY x.\"isPinned\" DESC, x.\"lastTime\" DESC NULLS LAST",
        &[Some(auth.user_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await
    .map_err(ApiError::from)?;
    let group_rows = util::rows(
        conn,
        "WITH gm AS ( \
            SELECT group_id FROM im_group_member WHERE user_id = CAST($1 AS bigint) AND tenant_id = $2 \
         ), latest AS ( \
            SELECT DISTINCT ON (m.group_id) m.group_id, m.content, m.msg_type, m.create_time \
            FROM im_message m JOIN gm ON gm.group_id = m.group_id \
            WHERE m.tenant_id = $2 AND COALESCE(m.del_flag,'0') <> '2' AND COALESCE(m.revoked,'0') <> '1' \
            ORDER BY m.group_id, m.message_id DESC \
         ) \
         SELECT row_to_json(x)::text FROM ( \
            SELECT 'group' AS \"chatType\", l.group_id::text AS \"targetId\", g.group_name AS title, g.avatar, \
                   l.content AS \"lastContent\", l.msg_type AS \"lastMessageType\", l.create_time AS \"lastTime\", \
                   0::bigint AS \"unreadCount\", COALESCE(s.is_pinned,0) AS \"isPinned\", \
                   COALESCE(s.is_muted,0) AS \"isMuted\", s.pinned_at AS \"pinnedAt\" \
            FROM latest l JOIN im_group g ON g.group_id = l.group_id \
            LEFT JOIN im_conversation_setting s ON s.user_id = CAST($1 AS bigint) \
              AND s.chat_type = 'group' AND s.target_id = l.group_id AND s.tenant_id = $2 \
         ) x ORDER BY x.\"isPinned\" DESC, x.\"lastTime\" DESC NULLS LAST",
        &[Some(auth.user_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await
    .map_err(ApiError::from)?;
    let mut all = private_rows;
    all.extend(group_rows);
    okv(Value::Array(all))
}

async fn notification_page(
    conn: &mut PgConnection,
    auth: &AuthContext,
    q: &HashMap<String, String>,
) -> ApiResult<Value> {
    let page = q.get("pageNum").and_then(|v| v.parse::<i64>().ok()).unwrap_or(1).max(1);
    let size = q.get("pageSize").and_then(|v| v.parse::<i64>().ok()).unwrap_or(20).clamp(1, 200);
    let offset = (page - 1) * size;
    let items = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT notification_id AS \"notificationId\", category, \
         ref_type AS \"refType\", ref_id AS \"refId\", title, content, read_flag AS \"readFlag\", \
         ext_json AS \"extJson\", create_time AS \"createTime\" \
         FROM sys_user_notification WHERE user_id = CAST($1 AS bigint) AND tenant_id = $2 \
         ORDER BY create_time DESC NULLS LAST, notification_id DESC LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) x",
        &[
            Some(auth.user_id.to_string()),
            Some(auth.tenant_id.clone()),
            Some(size.to_string()),
            Some(offset.to_string()),
        ],
    )
    .await
    .map_err(ApiError::from)?;
    let total = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM sys_user_notification WHERE user_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[Some(auth.user_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await
    .map_err(ApiError::from)?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(0);
    okv(json!({ "items": items, "total": total, "pageNum": page, "pageSize": size }))
}

async fn dispatch(
    conn: &mut PgConnection,
    state: &AppState,
    auth: &AuthContext,
    method: &str,
    rel: &str,
    q: &HashMap<String, String>,
    body: &Value,
) -> ApiResult<Value> {
    let segs: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();
    let tail = segs.last().copied().unwrap_or("");
    match (method, segs.as_slice()) {
        // ---- Session / 用户 ----
        ("POST", ["app", "login"]) => {
            touch_online(state, &auth.tenant_id, auth.user_id);
            user_map(conn, &auth.tenant_id, auth.user_id)
                .await?
                .map(okv)
                .unwrap_or_else(|| not_found("用户不存在"))
        }
        ("POST", ["app", "logout"]) => {
            state.cache.del(&online_key(&auth.tenant_id, auth.user_id));
            okv(Value::Null)
        }
        ("POST", ["app", "heartbeat"]) => {
            touch_online(state, &auth.tenant_id, auth.user_id);
            okv(Value::Null)
        }
        ("GET", ["app", "user", "info"]) => user_map(conn, &auth.tenant_id, auth.user_id)
            .await?
            .map(okv)
            .unwrap_or_else(|| not_found("用户不存在")),
        ("GET", ["app", "user", "list"]) => {
            let rows = util::rows(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT user_id AS \"userId\", user_name AS \"userName\", \
                 nick_name AS \"nickName\", avatar, dept_id AS \"deptId\", phonenumber, email, status \
                 FROM sys_user WHERE tenant_id = $1 AND COALESCE(del_flag,'0') = '0' ORDER BY user_id) x",
                &[Some(auth.tenant_id.clone())],
            )
            .await?;
            okv(Value::Array(rows))
        }
        ("GET", ["app", "user", id]) if id.parse::<i64>().is_ok() => {
            let uid = id.parse::<i64>().unwrap_or(0);
            user_map(conn, &auth.tenant_id, uid)
                .await?
                .map(okv)
                .unwrap_or_else(|| not_found("用户不存在"))
        }
        // ---- 好友 ----
        ("GET", ["app", "friend", "list"]) => {
            let mut rows = util::rows(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT f.friend_user_id AS \"friendUserId\", \
                 u.user_name AS \"userName\", u.nick_name AS \"nickName\", u.avatar, f.remark, \
                 f.create_time AS \"friendTime\" FROM im_friend f \
                 LEFT JOIN sys_user u ON u.user_id = f.friend_user_id \
                 WHERE f.user_id = CAST($1 AS bigint) AND f.tenant_id = $2 \
                 ORDER BY f.create_time DESC NULLS LAST, f.id DESC) x",
                &[Some(auth.user_id.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            for row in rows.iter_mut() {
                if let Some(obj) = row.as_object_mut() {
                    let fid = obj.get("friendUserId").and_then(|v| v.as_i64()).unwrap_or(0);
                    let online = state
                        .cache
                        .get(&online_key(&auth.tenant_id, fid))
                        .is_some();
                    obj.insert(
                        "onlineStatus".to_string(),
                        json!(if online { "online" } else { "offline" }),
                    );
                }
            }
            okv(Value::Array(rows))
        }
        ("POST", ["app", "friend", "remark"]) => {
            let friend_id = body_i64(body, &["friendUserId", "friend_user_id"])
                .ok_or_else(|| ApiError::from(AppError::BadRequest("好友ID无效".into())))?;
            let remark = body_str(body, &["remark"]).unwrap_or_default();
            if remark.chars().count() > 500 {
                return bad("备注最长500字符");
            }
            let n = util::exec(
                conn,
                "UPDATE im_friend SET remark = $1, update_time = NOW() WHERE user_id = CAST($2 AS bigint) \
                 AND friend_user_id = CAST($3 AS bigint) AND tenant_id = $4",
                &[
                    Some(remark),
                    Some(auth.user_id.to_string()),
                    Some(friend_id.to_string()),
                    Some(auth.tenant_id.clone()),
                ],
            )
            .await?;
            if n == 0 {
                return bad("好友关系不存在");
            }
            okv(Value::Null)
        }
        ("POST", ["app", "friend", "remove"]) => {
            let friend_id = body_i64(body, &["friendUserId", "friend_user_id"]).unwrap_or(0);
            util::exec(
                conn,
                "DELETE FROM im_friend WHERE tenant_id = $1 AND ((user_id = CAST($2 AS bigint) \
                 AND friend_user_id = CAST($3 AS bigint)) OR (user_id = CAST($3 AS bigint) \
                 AND friend_user_id = CAST($2 AS bigint)))",
                &[
                    Some(auth.tenant_id.clone()),
                    Some(auth.user_id.to_string()),
                    Some(friend_id.to_string()),
                ],
            )
            .await?;
            okv(Value::Null)
        }
        ("POST", ["app", "friend", "request", "send"]) => {
            let to_user_id = body_i64(body, &["toUserId", "to_user_id"])
                .ok_or_else(|| ApiError::from(AppError::BadRequest("接收者ID无效".into())))?;
            if to_user_id == auth.user_id {
                return bad("不能添加自己为好友");
            }
            if !user_exists(conn, &auth.tenant_id, to_user_id).await? {
                return bad("接收用户不存在");
            }
            let msg = body_str(body, &["message"])
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "请求添加您为好友".to_string());
            if msg.chars().count() > 500 {
                return bad("好友申请内容不能超过500个字符");
            }
            let from_user = user_map(conn, &auth.tenant_id, auth.user_id)
                .await?
                .unwrap_or(Value::Null);
            let sender_name = from_user
                .get("nickName")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .or_else(|| from_user.get("userName").and_then(|v| v.as_str()))
                .unwrap_or("用户")
                .to_string();
            let message_id = util::next_id(conn, "im_message", "message_id").await?;
            let content = json!({
                "fromUserInfo": from_user,
                "requestMessage": msg,
                "status": "pending"
            })
            .to_string();
            util::exec(
                conn,
                "INSERT INTO im_message (message_id, tenant_id, from_user_id, to_user_id, content, msg_type, \
                 is_read, revoked, create_time, update_time) VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), \
                 CAST($4 AS bigint), $5, 'friend_request', '0', '0', NOW(), NOW())",
                &[
                    Some(message_id.to_string()),
                    Some(auth.tenant_id.clone()),
                    Some(auth.user_id.to_string()),
                    Some(to_user_id.to_string()),
                    Some(content),
                ],
            )
            .await?;
            let notif_id = util::next_id(conn, "sys_user_notification", "notification_id").await?;
            let ext = json!({
                "fromUserId": auth.user_id.to_string(),
                "senderId": auth.user_id.to_string(),
                "toUserId": to_user_id.to_string(),
                "messageId": message_id.to_string(),
                "fromUserName": sender_name,
                "status": "sent"
            })
            .to_string();
            util::exec(
                conn,
                "INSERT INTO sys_user_notification (notification_id, tenant_id, user_id, category, ref_type, \
                 ref_id, title, content, read_flag, ext_json, create_time) VALUES (CAST($1 AS bigint), $2, \
                 CAST($3 AS bigint), 'im_friend_request', 'friend_request', $4, $5, $6, '0', $7, NOW())",
                &[
                    Some(notif_id.to_string()),
                    Some(auth.tenant_id.clone()),
                    Some(to_user_id.to_string()),
                    Some(auth.user_id.to_string()),
                    Some(format!("{sender_name} 请求添加您为好友")),
                    Some(msg),
                    Some(ext),
                ],
            )
            .await?;
            okv(Value::Null)
        }
        ("GET", ["app", "friend", "request", "received"]) => {
            let rows = util::rows(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT notification_id AS \"notificationId\", \
                 category, ref_type AS \"refType\", ref_id AS \"refId\", title, content, \
                 read_flag AS \"readFlag\", ext_json AS \"extJson\", create_time AS \"createTime\" \
                 FROM sys_user_notification WHERE user_id = CAST($1 AS bigint) AND tenant_id = $2 \
                 AND category = 'im_friend_request' ORDER BY create_time DESC NULLS LAST) x",
                &[Some(auth.user_id.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            okv(Value::Array(rows))
        }
        ("GET", ["app", "friend", "request", "sent"]) => {
            let rows = util::rows(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT notification_id AS \"notificationId\", \
                 category, ref_type AS \"refType\", ref_id AS \"refId\", title, content, \
                 read_flag AS \"readFlag\", ext_json AS \"extJson\", create_time AS \"createTime\" \
                 FROM sys_user_notification WHERE tenant_id = $1 AND category = 'im_friend_request' \
                 AND ref_id = $2 ORDER BY create_time DESC NULLS LAST) x",
                &[Some(auth.tenant_id.clone()), Some(auth.user_id.to_string())],
            )
            .await?;
            okv(Value::Array(rows))
        }
        ("GET", ["app", "friend", "request", "unhandled-count"]) => {
            let cnt = util::scalar(
                conn,
                "SELECT COUNT(*)::text FROM sys_user_notification WHERE user_id = CAST($1 AS bigint) \
                 AND tenant_id = $2 AND category = 'im_friend_request' AND COALESCE(ext_json,'') LIKE '%\"status\":\"sent\"%'",
                &[Some(auth.user_id.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0);
            okv(json!(cnt))
        }
        ("GET", ["app", "friend", "request", "check"]) => {
            let to_user_id = q.get("toUserId").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            let v = util::scalar(
                conn,
                "SELECT 1::text FROM sys_user_notification WHERE user_id = CAST($1 AS bigint) \
                 AND tenant_id = $2 AND category = 'im_friend_request' AND ref_id = $3 \
                 AND COALESCE(ext_json,'') LIKE '%\"status\":\"sent\"%' LIMIT 1",
                &[
                    Some(to_user_id.to_string()),
                    Some(auth.tenant_id.clone()),
                    Some(auth.user_id.to_string()),
                ],
            )
            .await?;
            okv(json!(v.is_some()))
        }
        ("POST", ["app", "friend", "request", "handle"]) => {
            let accept = body_bool(body, &["accept"])
                .or_else(|| match body_str(body, &["action"]).as_deref() {
                    Some("accept") => Some(true),
                    Some("reject") => Some(false),
                    _ => None,
                })
                .ok_or_else(|| ApiError::from(AppError::BadRequest("好友申请处理动作无效".into())))?;
            let mut message_id = body_i64(body, &["messageId", "message_id"]);
            let notification_id = body_i64(body, &["id", "notificationId", "notification_id"]);
            if message_id.is_none() && notification_id.is_none() {
                return bad("请指定好友申请消息或通知");
            }
            if let Some(nid) = notification_id {
                let ext = util::scalar(
                    conn,
                    "SELECT ext_json FROM sys_user_notification WHERE notification_id = CAST($1 AS bigint) \
                     AND user_id = CAST($2 AS bigint) AND tenant_id = $3 AND category = 'im_friend_request' LIMIT 1",
                    &[
                        Some(nid.to_string()),
                        Some(auth.user_id.to_string()),
                        Some(auth.tenant_id.clone()),
                    ],
                )
                .await?;
                let ext_val: Value = ext
                    .as_deref()
                    .and_then(|s| serde_json::from_str(s).ok())
                    .unwrap_or(Value::Null);
                if message_id.is_none() {
                    message_id = ext_val
                        .get("messageId")
                        .and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok())));
                }
            }
            let mid = message_id.ok_or_else(|| ApiError::from(AppError::BadRequest("好友申请消息不存在".into())))?;
            let msg = util::one(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT message_id, from_user_id, to_user_id, content, \
                 msg_type FROM im_message WHERE message_id = CAST($1 AS bigint) AND tenant_id = $2) x",
                &[Some(mid.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            let msg = msg.ok_or_else(|| ApiError::from(AppError::NotFound("好友申请不存在".into())))?;
            let to_user = msg.get("to_user_id").and_then(|v| v.as_i64()).unwrap_or(0);
            let from_user = msg.get("from_user_id").and_then(|v| v.as_i64()).unwrap_or(0);
            let msg_type = msg.get("msg_type").and_then(|v| v.as_str()).unwrap_or("");
            let content_raw = msg.get("content").and_then(|v| v.as_str()).unwrap_or("{}");
            let mut content: Value = serde_json::from_str(content_raw).unwrap_or_else(|_| json!({}));
            if msg_type != "friend_request" || to_user != auth.user_id {
                return bad("请求不存在或无权处理该好友请求");
            }
            let old_status = content.get("status").and_then(|v| v.as_str()).unwrap_or("");
            if old_status != "pending" {
                return bad("好友申请已处理，不能重复变更");
            }
            if !user_exists(conn, &auth.tenant_id, from_user).await? {
                return bad("申请用户不存在");
            }
            let status = if accept { "accepted" } else { "rejected" };
            content["status"] = json!(status);
            util::exec(
                conn,
                "UPDATE im_message SET content = $1, is_read = '1', update_time = NOW() \
                 WHERE message_id = CAST($2 AS bigint)",
                &[Some(content.to_string()), Some(mid.to_string())],
            )
            .await?;
            if let Some(nid) = notification_id {
                util::exec(
                    conn,
                    "UPDATE sys_user_notification SET read_flag = '1', \
                     ext_json = (COALESCE(ext_json::jsonb, '{}'::jsonb) || jsonb_build_object('status', $1::text))::text \
                     WHERE notification_id = CAST($2 AS bigint) AND tenant_id = $3",
                    &[Some(status.to_string()), Some(nid.to_string()), Some(auth.tenant_id.clone())],
                )
                .await?;
            } else {
                let nid = util::scalar(
                    conn,
                    "SELECT notification_id::text FROM sys_user_notification WHERE tenant_id = $1 \
                     AND user_id = CAST($2 AS bigint) AND category = 'im_friend_request' \
                     AND COALESCE(ext_json,'') LIKE '%\"messageId\":\"' || $3 || '\"%' LIMIT 1",
                    &[
                        Some(auth.tenant_id.clone()),
                        Some(auth.user_id.to_string()),
                        Some(mid.to_string()),
                    ],
                )
                .await?;
                if let Some(nid) = nid {
                    util::exec(
                        conn,
                        "UPDATE sys_user_notification SET read_flag = '1', \
                         ext_json = (COALESCE(ext_json::jsonb, '{}'::jsonb) || jsonb_build_object('status', $1::text))::text \
                         WHERE notification_id = CAST($2 AS bigint)",
                        &[Some(status.to_string()), Some(nid)],
                    )
                    .await?;
                }
            }
            if accept {
                for (a, b) in [(auth.user_id, from_user), (from_user, auth.user_id)] {
                    let exists = util::scalar(
                        conn,
                        "SELECT 1::text FROM im_friend WHERE tenant_id = $1 AND user_id = CAST($2 AS bigint) \
                         AND friend_user_id = CAST($3 AS bigint) LIMIT 1",
                        &[
                            Some(auth.tenant_id.clone()),
                            Some(a.to_string()),
                            Some(b.to_string()),
                        ],
                    )
                    .await?;
                    if exists.is_none() {
                        let fid = util::next_id(conn, "im_friend", "id").await?;
                        util::exec(
                            conn,
                            "INSERT INTO im_friend (id, tenant_id, user_id, friend_user_id, create_time, update_time) \
                             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), NOW(), NOW())",
                            &[
                                Some(fid.to_string()),
                                Some(auth.tenant_id.clone()),
                                Some(a.to_string()),
                                Some(b.to_string()),
                            ],
                        )
                        .await?;
                    }
                }
            }
            okv(Value::Null)
        }
        ("DELETE", ["app", "friend", "request", id]) => {
            let nid = id.parse::<i64>().unwrap_or(0);
            let notif = util::one(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT notification_id, user_id, ref_id, ext_json \
                 FROM sys_user_notification WHERE notification_id = CAST($1 AS bigint) \
                 AND tenant_id = $2 AND category = 'im_friend_request') x",
                &[Some(nid.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            let notif = notif.ok_or_else(|| ApiError::from(AppError::NotFound("通知不存在或无权操作".into())))?;
            if notif.get("ref_id").and_then(|v| v.as_str()) != Some(auth.user_id.to_string().as_str()) {
                return bad("通知不存在或无权操作");
            }
            let ext_raw = notif.get("ext_json").and_then(|v| v.as_str()).unwrap_or("{}");
            let mut ext: Value = serde_json::from_str(ext_raw).unwrap_or_else(|_| json!({}));
            let mid = ext
                .get("messageId")
                .and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
                .unwrap_or(0);
            if mid <= 0 {
                return bad("好友申请消息不存在");
            }
            let msg = util::one(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT content, from_user_id FROM im_message \
                 WHERE message_id = CAST($1 AS bigint) AND tenant_id = $2) x",
                &[Some(mid.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            let msg = msg.ok_or_else(|| ApiError::from(AppError::NotFound("好友申请消息不存在".into())))?;
            let from = msg.get("from_user_id").and_then(|v| v.as_i64()).unwrap_or(0);
            if from != auth.user_id {
                return bad("无权撤销该好友申请");
            }
            let mut content: Value = serde_json::from_str(
                msg.get("content").and_then(|v| v.as_str()).unwrap_or("{}"),
            )
            .unwrap_or_else(|_| json!({}));
            if content.get("status").and_then(|v| v.as_str()) != Some("pending") {
                return bad("好友申请已处理，不能撤销");
            }
            content["status"] = json!("cancelled");
            util::exec(
                conn,
                "UPDATE im_message SET content = $1, is_read = '1', update_time = NOW() \
                 WHERE message_id = CAST($2 AS bigint)",
                &[Some(content.to_string()), Some(mid.to_string())],
            )
            .await?;
            ext["status"] = json!("cancelled");
            util::exec(
                conn,
                "UPDATE sys_user_notification SET read_flag = '1', ext_json = $1 \
                 WHERE notification_id = CAST($2 AS bigint)",
                &[Some(ext.to_string()), Some(nid.to_string())],
            )
            .await?;
            okv(Value::Null)
        }
        // ---- 最近会话 / 通知 ----
        ("GET", ["app", "conversation", "list"]) | ("GET", ["chat", "conversations"]) => {
            conversations(conn, auth).await
        }
        ("GET", ["notification", "page"]) => notification_page(conn, auth, q).await,
        ("PUT", ["notification", "read", id]) if id.parse::<i64>().is_ok() => {
            let nid = id.parse::<i64>().unwrap_or(0);
            util::exec(
                conn,
                "UPDATE sys_user_notification SET read_flag = '1' WHERE notification_id = CAST($1 AS bigint) \
                 AND user_id = CAST($2 AS bigint) AND tenant_id = $3",
                &[
                    Some(nid.to_string()),
                    Some(auth.user_id.to_string()),
                    Some(auth.tenant_id.clone()),
                ],
            )
            .await?;
            okv(Value::Null)
        }
        ("PUT", ["notification", "read", "all"]) => {
            util::exec(
                conn,
                "UPDATE sys_user_notification SET read_flag = '1' WHERE user_id = CAST($1 AS bigint) \
                 AND tenant_id = $2 AND COALESCE(read_flag,'0') = '0'",
                &[Some(auth.user_id.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            okv(Value::Null)
        }
        ("GET", ["notification", "unread", "count"]) => {
            let cnt = util::scalar(
                conn,
                "SELECT COUNT(*)::text FROM sys_user_notification WHERE user_id = CAST($1 AS bigint) \
                 AND tenant_id = $2 AND COALESCE(read_flag,'0') = '0'",
                &[Some(auth.user_id.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0);
            okv(json!(cnt))
        }
        // ---- 消息 ----
        ("POST", ["app", "message", "send"]) | ("POST", ["chat", "private", "send"]) => {
            send_private(conn, auth, body).await
        }
        ("POST", ["app", "message", "send-group"]) | ("POST", ["chat", "group", "send"]) => {
            send_group(conn, auth, body).await
        }
        ("POST", ["app", "message", "read"]) => {
            let chat_type = body_str(body, &["chatType", "chat_type"]).unwrap_or_else(|| "private".into());
            let target = body_i64(body, &["targetId", "target_id", "peerUserId", "peer_user_id"]).unwrap_or(0);
            if chat_type == "group" {
                mark_group_read(conn, auth, target).await
            } else {
                mark_private_read(conn, auth, target).await
            }
        }
        ("POST", ["app", "message", "read-through"]) => {
            let chat_type = body_str(body, &["chatType", "chat_type"])
                .or_else(|| body.get("groupId").map(|_| "group".to_string()))
                .unwrap_or_else(|| "private".into());
            let target = body_i64(body, &["targetId", "target_id", "groupId", "group_id", "peerUserId"]).unwrap_or(0);
            if chat_type == "group" {
                mark_group_read(conn, auth, target).await
            } else {
                mark_private_read(conn, auth, target).await
            }
        }
        ("PUT", ["chat", "private", "read"]) => {
            let peer = q.get("peerUserId").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            mark_private_read(conn, auth, peer).await
        }
        ("PUT", ["chat", "group", "read"]) => {
            let gid = q.get("groupId").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            mark_group_read(conn, auth, gid).await
        }
        ("GET", ["app", "message", "unread-count"]) => {
            let cnt = util::scalar(
                conn,
                "SELECT COUNT(*)::text FROM im_message WHERE tenant_id = $1 AND to_user_id = CAST($2 AS bigint) \
                 AND group_id IS NULL AND COALESCE(is_read,'0') = '0' AND COALESCE(revoked,'0') <> '1' \
                 AND COALESCE(del_flag,'0') <> '2'",
                &[Some(auth.tenant_id.clone()), Some(auth.user_id.to_string())],
            )
            .await?
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0);
            okv(json!(cnt))
        }
        ("GET", ["app", "message", "unread"]) => {
            let rows = util::rows(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT m.message_id AS \"messageId\", \
                 m.from_user_id AS \"fromUserId\", m.to_user_id AS \"toUserId\", m.content, \
                 m.msg_type AS \"msgType\", m.is_read AS \"isRead\", m.create_time AS \"createTime\", \
                 u.nick_name AS \"fromNickName\", u.avatar AS \"fromAvatar\" \
                 FROM im_message m LEFT JOIN sys_user u ON u.user_id = m.from_user_id \
                 WHERE m.tenant_id = $1 AND m.to_user_id = CAST($2 AS bigint) AND m.group_id IS NULL \
                 AND COALESCE(m.is_read,'0') = '0' AND COALESCE(m.revoked,'0') <> '1' \
                 AND COALESCE(m.del_flag,'0') <> '2' ORDER BY m.create_time DESC NULLS LAST, m.message_id DESC LIMIT 200) x",
                &[Some(auth.tenant_id.clone()), Some(auth.user_id.to_string())],
            )
            .await?;
            okv(json!({ "items": rows, "total": rows.len() }))
        }
        ("GET", ["app", "messages", "sync"]) => {
            let since = q
                .get("sinceMessageId")
                .or_else(|| q.get("since_message_id"))
                .and_then(|v| v.parse::<i64>().ok())
                .unwrap_or(0);
            let rows = util::rows(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT message_id AS \"messageId\", from_user_id AS \"fromUserId\", \
                 to_user_id AS \"toUserId\", group_id AS \"groupId\", content, msg_type AS \"msgType\", \
                 is_read AS \"isRead\", revoked, client_msg_id AS \"clientMsgId\", create_time AS \"createTime\" \
                 FROM im_message WHERE tenant_id = $1 AND message_id > CAST($2 AS bigint) \
                 AND (from_user_id = CAST($3 AS bigint) OR to_user_id = CAST($3 AS bigint) \
                 OR group_id IN (SELECT group_id FROM im_group_member WHERE user_id = CAST($3 AS bigint) AND tenant_id = $1)) \
                 ORDER BY message_id ASC LIMIT 500) x",
                &[
                    Some(auth.tenant_id.clone()),
                    Some(since.to_string()),
                    Some(auth.user_id.to_string()),
                ],
            )
            .await?;
            let list = rows.clone();
            let last_id = list
                .last()
                .and_then(|v| v.get("messageId"))
                .and_then(|v| v.as_i64())
                .unwrap_or(since);
            okv(json!({ "items": rows, "list": list, "messages": [], "lastMessageId": last_id, "hasMore": false }))
        }
        ("GET", ["app", "messages", "search"]) => {
            let kw = q
                .get("keyword")
                .or_else(|| q.get("kw"))
                .cloned()
                .unwrap_or_default();
            let rows = util::rows(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT message_id AS \"messageId\", from_user_id AS \"fromUserId\", \
                 to_user_id AS \"toUserId\", group_id AS \"groupId\", content, msg_type AS \"msgType\", \
                 create_time AS \"createTime\" FROM im_message WHERE tenant_id = $1 \
                 AND (from_user_id = CAST($2 AS bigint) OR to_user_id = CAST($2 AS bigint) \
                   OR group_id IN (SELECT group_id FROM im_group_member WHERE user_id = CAST($2 AS bigint) AND tenant_id = $1)) \
                 AND ($3 = '' OR content ILIKE '%' || $3 || '%') AND COALESCE(revoked,'0') <> '1' \
                 ORDER BY message_id DESC LIMIT 200) x",
                &[
                    Some(auth.tenant_id.clone()),
                    Some(auth.user_id.to_string()),
                    Some(kw),
                ],
            )
            .await?;
            okv(json!({ "items": rows, "total": rows.len(), "list": rows }))
        }
        ("POST", ["app", "message", "revoke"]) => {
            let mid = body_i64(body, &["messageId", "message_id"]).unwrap_or(0);
            revoke_message(conn, auth, mid).await
        }
        ("DELETE", ["app", "message", id]) if id.parse::<i64>().is_ok() => {
            let mid = id.parse::<i64>().unwrap_or(0);
            let n = util::exec(
                conn,
                "UPDATE im_message SET del_flag = '2', update_time = NOW() WHERE message_id = CAST($1 AS bigint) \
                 AND tenant_id = $2 AND from_user_id = CAST($3 AS bigint)",
                &[
                    Some(mid.to_string()),
                    Some(auth.tenant_id.clone()),
                    Some(auth.user_id.to_string()),
                ],
            )
            .await?;
            if n == 0 {
                return not_found("消息不存在或无权删除");
            }
            okv(Value::Null)
        }
        ("PUT", ["chat", "message", id, "revoke"]) if id.parse::<i64>().is_ok() => {
            let mid = id.parse::<i64>().unwrap_or(0);
            revoke_message(conn, auth, mid).await
        }
        ("POST", ["app", "message", "forward"]) => {
            let mid = body_i64(body, &["messageId", "message_id"]).unwrap_or(0);
            let to_user = body_i64(body, &["toUserId", "to_user_id"]);
            let to_group = body_i64(body, &["groupId", "group_id"]);
            let origin = util::one(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT content, msg_type FROM im_message \
                 WHERE message_id = CAST($1 AS bigint) AND tenant_id = $2) x",
                &[Some(mid.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            let origin = origin.ok_or_else(|| ApiError::from(AppError::NotFound("消息不存在".into())))?;
            let content = origin.get("content").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let msg_type = origin.get("msg_type").and_then(|v| v.as_str()).unwrap_or("text").to_string();
            if let Some(gid) = to_group {
                send_group(conn, auth, &json!({ "groupId": gid, "content": content, "msgType": msg_type, "forwardFrom": mid })).await
            } else if let Some(uid) = to_user {
                send_private(conn, auth, &json!({ "toUserId": uid, "content": content, "msgType": msg_type, "forwardFrom": mid })).await
            } else {
                bad("请指定转发目标")
            }
        }
        // ---- 群管理 ----
        ("GET", ["app", "group", "list"]) => {
            let rows = util::rows(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT g.group_id AS \"groupId\", \
                 g.group_name AS \"groupName\", g.avatar, g.owner_user_id AS \"ownerUserId\", \
                 g.status, g.remark, g.create_time AS \"createTime\", \
                 (SELECT COUNT(*) FROM im_group_member gm2 WHERE gm2.group_id = g.group_id \
                  AND gm2.tenant_id = g.tenant_id) AS \"memberCount\" \
                 FROM im_group g JOIN im_group_member gm ON gm.group_id = g.group_id \
                 AND gm.user_id = CAST($1 AS bigint) AND gm.tenant_id = $2 \
                 WHERE g.tenant_id = $2 AND COALESCE(g.status,'0') = '0' ORDER BY g.group_id) x",
                &[Some(auth.user_id.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            okv(Value::Array(rows))
        }
        ("POST", ["app", "group", "create"]) | ("POST", ["chat", "group"]) => {
            let name = body_str(body, &["groupName", "group_name", "name"]).unwrap_or_default();
            if name.trim().is_empty() {
                return bad("群名称不能为空");
            }
            let avatar = body_str(body, &["avatar"]);
            let remark = body_str(body, &["description", "remark"]);
            let group_id = util::next_id(conn, "im_group", "group_id").await?;
            util::exec(
                conn,
                "INSERT INTO im_group (group_id, tenant_id, group_name, avatar, owner_user_id, status, remark, create_time, update_time) \
                 VALUES (CAST($1 AS bigint), $2, $3, $4, CAST($5 AS bigint), '0', $6, NOW(), NOW())",
                &[
                    Some(group_id.to_string()),
                    Some(auth.tenant_id.clone()),
                    Some(name),
                    avatar,
                    Some(auth.user_id.to_string()),
                    remark,
                ],
            )
            .await?;
            let mut members: Vec<i64> = body
                .get("memberUserIds")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|x| x.as_i64()).collect())
                .unwrap_or_default();
            members.push(auth.user_id);
            members.sort_unstable();
            members.dedup();
            for uid in members {
                if !user_exists(conn, &auth.tenant_id, uid).await? {
                    continue;
                }
                let mid = util::next_id(conn, "im_group_member", "id").await?;
                util::exec(
                    conn,
                    "INSERT INTO im_group_member (id, tenant_id, group_id, user_id, join_time, create_time) \
                     VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), NOW(), NOW())",
                    &[
                        Some(mid.to_string()),
                        Some(auth.tenant_id.clone()),
                        Some(group_id.to_string()),
                        Some(uid.to_string()),
                    ],
                )
                .await?;
            }
            okv(json!(group_id))
        }
        ("GET", ["app", "group", "info"]) => {
            let gid = q.get("groupId").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            group_info(conn, auth, gid).await
        }
        ("GET", ["app", "group", "members"]) => {
            let gid = q.get("groupId").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            group_members(conn, auth, gid).await
        }
        ("GET", ["chat", "group", id, "members"]) if id.parse::<i64>().is_ok() => {
            let gid = id.parse::<i64>().unwrap_or(0);
            group_members(conn, auth, gid).await
        }
        ("POST", ["app", "group", "add-members"]) => {
            let gid = body_i64(body, &["groupId", "group_id"]).unwrap_or(0);
            let members: Vec<i64> = body
                .get("memberUserIds")
                .or_else(|| body.get("userIds"))
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|x| x.as_i64()).collect())
                .unwrap_or_default();
            add_group_members(conn, auth, gid, &members).await
        }
        ("POST", ["chat", "group", id, "members"]) if id.parse::<i64>().is_ok() => {
            let gid = id.parse::<i64>().unwrap_or(0);
            let members: Vec<i64> = body
                .get("memberUserIds")
                .or_else(|| body.get("userIds"))
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|x| x.as_i64()).collect())
                .unwrap_or_default();
            add_group_members(conn, auth, gid, &members).await
        }
        ("POST", ["app", "group", "remove-member"]) => {
            let gid = body_i64(body, &["groupId", "group_id"]).unwrap_or(0);
            let uid = body_i64(body, &["userId", "user_id", "memberUserId"]).unwrap_or(0);
            remove_group_member(conn, auth, gid, uid).await
        }
        ("DELETE", ["chat", "group", id, "members", uid])
            if id.parse::<i64>().is_ok() && uid.parse::<i64>().is_ok() =>
        {
            let gid = id.parse::<i64>().unwrap_or(0);
            let uid = uid.parse::<i64>().unwrap_or(0);
            remove_group_member(conn, auth, gid, uid).await
        }
        ("POST", ["app", "group", "update"]) => {
            let gid = body_i64(body, &["groupId", "group_id"]).unwrap_or(0);
            let owner = util::scalar(
                conn,
                "SELECT owner_user_id::text FROM im_group WHERE group_id = CAST($1 AS bigint) \
                 AND tenant_id = $2 AND COALESCE(status,'0') = '0' LIMIT 1",
                &[Some(gid.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            if owner.is_none() {
                return not_found("群组不存在");
            }
            if owner.as_deref() != Some(auth.user_id.to_string().as_str()) {
                return bad("只有群主可以修改群资料");
            }
            let name = body_str(body, &["groupName", "group_name", "name"]);
            let avatar = body_str(body, &["avatar"]);
            let remark = body_str(body, &["description", "remark"]);
            util::exec(
                conn,
                "UPDATE im_group SET group_name = COALESCE($1, group_name), avatar = COALESCE($2, avatar), \
                 remark = COALESCE($3, remark), update_time = NOW() WHERE group_id = CAST($4 AS bigint)",
                &[
                    name,
                    avatar,
                    remark,
                    Some(gid.to_string()),
                ],
            )
            .await?;
            okv(Value::Null)
        }
        ("POST", ["app", "group", "quit"]) => {
            let gid = body_i64(body, &["groupId", "group_id"]).unwrap_or(0);
            let owner = util::scalar(
                conn,
                "SELECT owner_user_id::text FROM im_group WHERE group_id = CAST($1 AS bigint) \
                 AND tenant_id = $2 AND COALESCE(status,'0') = '0' LIMIT 1",
                &[Some(gid.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            if owner.as_deref() == Some(auth.user_id.to_string().as_str()) {
                return bad("群主不能退出群聊，请先解散群组");
            }
            util::exec(
                conn,
                "DELETE FROM im_group_member WHERE group_id = CAST($1 AS bigint) \
                 AND user_id = CAST($2 AS bigint) AND tenant_id = $3",
                &[
                    Some(gid.to_string()),
                    Some(auth.user_id.to_string()),
                    Some(auth.tenant_id.clone()),
                ],
            )
            .await?;
            okv(Value::Null)
        }
        ("POST", ["app", "group", "disband"]) => {
            let gid = body_i64(body, &["groupId", "group_id"]).unwrap_or(0);
            let owner = util::scalar(
                conn,
                "SELECT owner_user_id::text FROM im_group WHERE group_id = CAST($1 AS bigint) \
                 AND tenant_id = $2 AND COALESCE(status,'0') = '0' LIMIT 1",
                &[Some(gid.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            if owner.is_none() {
                return not_found("群组不存在");
            }
            if owner.as_deref() != Some(auth.user_id.to_string().as_str()) {
                return bad("只有群主可以解散群组");
            }
            util::exec(
                conn,
                "UPDATE im_group SET status = '1', update_time = NOW() WHERE group_id = CAST($1 AS bigint)",
                &[Some(gid.to_string())],
            )
            .await?;
            util::exec(
                conn,
                "DELETE FROM im_group_member WHERE group_id = CAST($1 AS bigint) AND tenant_id = $2",
                &[Some(gid.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            okv(Value::Null)
        }
        // ---- 会话设置 ----
        ("GET", ["app", "conversation", "settings"]) => {
            let rows = util::rows(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT chat_type AS \"chatType\", target_id AS \"targetId\", \
                 is_pinned AS \"isPinned\", pinned_at AS \"pinnedAt\", is_muted AS \"isMuted\" \
                 FROM im_conversation_setting WHERE user_id = CAST($1 AS bigint) AND tenant_id = $2) x",
                &[Some(auth.user_id.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            okv(Value::Array(rows))
        }
        ("POST", ["app", "conversation", "pin"]) => {
            let chat_type = body_str(body, &["chatType", "chat_type"]).unwrap_or_else(|| "private".into());
            let target = body_i64(body, &["targetId", "target_id"]).unwrap_or(0);
            let pinned = body_bool(body, &["pinned", "isPinned"]).unwrap_or(true);
            let val = if pinned { "1" } else { "0" };
            upsert_conversation_setting(conn, auth, &chat_type, target, Some(("is_pinned", val)), None).await?;
            okv(Value::Null)
        }
        ("POST", ["app", "conversation", "mute"]) => {
            let chat_type = body_str(body, &["chatType", "chat_type"]).unwrap_or_else(|| "private".into());
            let target = body_i64(body, &["targetId", "target_id"]).unwrap_or(0);
            let muted = body_bool(body, &["muted", "isMuted"]).unwrap_or(true);
            let val = if muted { "1" } else { "0" };
            upsert_conversation_setting(conn, auth, &chat_type, target, None, Some(("is_muted", val))).await?;
            okv(Value::Null)
        }
        ("DELETE", ["app", "conversation", "setting"]) => {
            let chat_type = q.get("chatType").cloned().unwrap_or_else(|| "private".into());
            let target = q.get("targetId").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            util::exec(
                conn,
                "DELETE FROM im_conversation_setting WHERE user_id = CAST($1 AS bigint) \
                 AND chat_type = $2 AND target_id = CAST($3 AS bigint) AND tenant_id = $4",
                &[
                    Some(auth.user_id.to_string()),
                    Some(chat_type),
                    Some(target.to_string()),
                    Some(auth.tenant_id.clone()),
                ],
            )
            .await?;
            okv(Value::Null)
        }
        // ---- 收藏 ----
        ("GET", ["app", "favorite", "list"]) => {
            let rows = util::rows(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT f.id AS \"favoriteId\", f.message_id AS \"messageId\", \
                 f.chat_type AS \"chatType\", f.target_id AS \"targetId\", f.from_user_id AS \"fromUserId\", \
                 f.msg_type AS \"msgType\", f.content_snippet AS \"contentSnippet\", f.create_time AS \"createTime\", \
                 m.content FROM im_favorite f LEFT JOIN im_message m ON m.message_id = f.message_id \
                 WHERE f.user_id = CAST($1 AS bigint) AND f.tenant_id = $2 \
                 ORDER BY f.create_time DESC NULLS LAST, f.id DESC) x",
                &[Some(auth.user_id.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            okv(Value::Array(rows))
        }
        ("POST", ["app", "favorite", "add"]) => {
            let mid = body_i64(body, &["messageId", "message_id"]).unwrap_or(0);
            let msg = util::one(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT message_id, from_user_id, to_user_id, group_id, \
                 msg_type, content FROM im_message WHERE message_id = CAST($1 AS bigint) AND tenant_id = $2) x",
                &[Some(mid.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            let msg = msg.ok_or_else(|| ApiError::from(AppError::NotFound("消息不存在".into())))?;
            let group_id = msg.get("group_id").and_then(|v| v.as_i64());
            let from = msg.get("from_user_id").and_then(|v| v.as_i64()).unwrap_or(auth.user_id);
            let to = msg.get("to_user_id").and_then(|v| v.as_i64()).unwrap_or(auth.user_id);
            let chat_type = if group_id.is_some() { "group" } else { "private" };
            let target = group_id.unwrap_or_else(|| if from == auth.user_id { to } else { from });
            let msg_type = msg.get("msg_type").and_then(|v| v.as_str()).unwrap_or("text");
            let content = msg.get("content").and_then(|v| v.as_str()).unwrap_or("");
            let snippet: String = content.chars().take(200).collect();
            let fid = util::next_id(conn, "im_favorite", "id").await?;
            util::exec(
                conn,
                "INSERT INTO im_favorite (id, user_id, message_id, chat_type, target_id, from_user_id, msg_type, \
                 content_snippet, tenant_id, create_time, update_time) VALUES (CAST($1 AS bigint), CAST($2 AS bigint), \
                 CAST($3 AS bigint), $4, CAST($5 AS bigint), CAST($6 AS bigint), $7, $8, $9, NOW(), NOW())",
                &[
                    Some(fid.to_string()),
                    Some(auth.user_id.to_string()),
                    Some(mid.to_string()),
                    Some(chat_type.to_string()),
                    Some(target.to_string()),
                    Some(from.to_string()),
                    Some(msg_type.to_string()),
                    Some(snippet),
                    Some(auth.tenant_id.clone()),
                ],
            )
            .await?;
            okv(Value::Null)
        }
        ("DELETE", ["app", "favorite", id]) if id.parse::<i64>().is_ok() => {
            let fid = id.parse::<i64>().unwrap_or(0);
            util::exec(
                conn,
                "DELETE FROM im_favorite WHERE id = CAST($1 AS bigint) AND user_id = CAST($2 AS bigint) \
                 AND tenant_id = $3",
                &[
                    Some(fid.to_string()),
                    Some(auth.user_id.to_string()),
                    Some(auth.tenant_id.clone()),
                ],
            )
            .await?;
            okv(Value::Null)
        }
        _ => {
            let _ = tail;
            okv(json!({ "items": [], "total": 0 }))
        }
    }
}

async fn group_info(conn: &mut PgConnection, auth: &AuthContext, group_id: i64) -> ApiResult<Value> {
    if !ensure_group_member(conn, &auth.tenant_id, group_id, auth.user_id).await? {
        return bad("非群成员");
    }
    let info = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT g.group_id AS \"groupId\", g.group_name AS \"groupName\", \
         g.avatar, g.owner_user_id AS \"ownerUserId\", g.status, g.remark, \
         (SELECT COUNT(*) FROM im_group_member gm WHERE gm.group_id = g.group_id AND gm.tenant_id = g.tenant_id) AS \"memberCount\" \
         FROM im_group g WHERE g.group_id = CAST($1 AS bigint) AND g.tenant_id = $2) x",
        &[Some(group_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    info.map(okv).unwrap_or_else(|| not_found("群组不存在"))
}

async fn group_members(conn: &mut PgConnection, auth: &AuthContext, group_id: i64) -> ApiResult<Value> {
    if !ensure_group_member(conn, &auth.tenant_id, group_id, auth.user_id).await? {
        return bad("非群成员");
    }
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT gm.user_id AS \"userId\", u.user_name AS \"userName\", \
         u.nick_name AS \"nickName\", u.avatar, gm.join_time AS \"joinTime\", \
         CASE WHEN g.owner_user_id = gm.user_id THEN true ELSE false END AS \"isOwner\" \
         FROM im_group_member gm JOIN im_group g ON g.group_id = gm.group_id \
         LEFT JOIN sys_user u ON u.user_id = gm.user_id \
         WHERE gm.group_id = CAST($1 AS bigint) AND gm.tenant_id = $2 ORDER BY gm.id) x",
        &[Some(group_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(Value::Array(rows))
}

async fn add_group_members(
    conn: &mut PgConnection,
    auth: &AuthContext,
    group_id: i64,
    members: &[i64],
) -> ApiResult<Value> {
    if !ensure_group_member(conn, &auth.tenant_id, group_id, auth.user_id).await? {
        return bad("非群成员");
    }
    for uid in members {
        if !user_exists(conn, &auth.tenant_id, *uid).await? {
            continue;
        }
        if ensure_group_member(conn, &auth.tenant_id, group_id, *uid).await? {
            continue;
        }
        let mid = util::next_id(conn, "im_group_member", "id").await?;
        util::exec(
            conn,
            "INSERT INTO im_group_member (id, tenant_id, group_id, user_id, join_time, create_time) \
             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), NOW(), NOW())",
            &[
                Some(mid.to_string()),
                Some(auth.tenant_id.clone()),
                Some(group_id.to_string()),
                Some(uid.to_string()),
            ],
        )
        .await?;
    }
    okv(Value::Null)
}

async fn remove_group_member(
    conn: &mut PgConnection,
    auth: &AuthContext,
    group_id: i64,
    user_id: i64,
) -> ApiResult<Value> {
    let owner = util::scalar(
        conn,
        "SELECT owner_user_id::text FROM im_group WHERE group_id = CAST($1 AS bigint) \
         AND tenant_id = $2 AND COALESCE(status,'0') = '0' LIMIT 1",
        &[Some(group_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    if owner.is_none() {
        return not_found("群组不存在");
    }
    if owner.as_deref() != Some(auth.user_id.to_string().as_str()) {
        return bad("只有群主可以移除成员");
    }
    if user_id == auth.user_id {
        return bad("群主不能被移除");
    }
    util::exec(
        conn,
        "DELETE FROM im_group_member WHERE group_id = CAST($1 AS bigint) AND user_id = CAST($2 AS bigint) \
         AND tenant_id = $3",
        &[
            Some(group_id.to_string()),
            Some(user_id.to_string()),
            Some(auth.tenant_id.clone()),
        ],
    )
    .await?;
    okv(Value::Null)
}

async fn revoke_message(conn: &mut PgConnection, auth: &AuthContext, message_id: i64) -> ApiResult<Value> {
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT message_id, from_user_id, group_id, revoked \
         FROM im_message WHERE message_id = CAST($1 AS bigint) AND tenant_id = $2) x",
        &[Some(message_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let row = row.ok_or_else(|| ApiError::from(AppError::NotFound("消息不存在".into())))?;
    let from = row.get("from_user_id").and_then(|v| v.as_i64()).unwrap_or(0);
    if from != auth.user_id {
        return bad("只能撤回自己发送的消息");
    }
    util::exec(
        conn,
        "UPDATE im_message SET revoked = '1', content = '[已撤回]', update_time = NOW() \
         WHERE message_id = CAST($1 AS bigint)",
        &[Some(message_id.to_string())],
    )
    .await?;
    okv(Value::Null)
}

async fn upsert_conversation_setting(
    conn: &mut PgConnection,
    auth: &AuthContext,
    chat_type: &str,
    target_id: i64,
    pinned: Option<(&str, &str)>,
    muted: Option<(&str, &str)>,
) -> Result<(), sqlx::Error> {
    let existing = util::scalar(
        conn,
        "SELECT id::text FROM im_conversation_setting WHERE user_id = CAST($1 AS bigint) \
         AND chat_type = $2 AND target_id = CAST($3 AS bigint) AND tenant_id = $4 LIMIT 1",
        &[
            Some(auth.user_id.to_string()),
            Some(chat_type.to_string()),
            Some(target_id.to_string()),
            Some(auth.tenant_id.clone()),
        ],
    )
    .await?;
    let (pinned_val, muted_val) = (
        pinned.and_then(|(_, v)| v.parse::<i32>().ok()).unwrap_or(0),
        muted.and_then(|(_, v)| v.parse::<i32>().ok()).unwrap_or(0),
    );
    if let Some(id) = existing {
        if let Some((col, val)) = pinned {
            let _ = col;
            util::exec(
                conn,
                "UPDATE im_conversation_setting SET is_pinned = CAST($1 AS smallint), \
                 pinned_at = CASE WHEN CAST($1 AS smallint) = 1 THEN NOW() ELSE NULL END, update_time = NOW() \
                 WHERE id = CAST($2 AS bigint)",
                &[Some(val.to_string()), Some(id)],
            )
            .await?;
        } else {
            util::exec(
                conn,
                "UPDATE im_conversation_setting SET is_muted = CAST($1 AS smallint), update_time = NOW() \
                 WHERE id = CAST($2 AS bigint)",
                &[Some(muted_val.to_string()), Some(id)],
            )
            .await?;
        }
        let _ = (pinned_val, muted_val);
        return Ok(());
    }
    let id = util::next_id(conn, "im_conversation_setting", "id").await?;
    util::exec(
        conn,
        "INSERT INTO im_conversation_setting (id, user_id, chat_type, target_id, is_pinned, pinned_at, is_muted, \
         tenant_id, create_time, update_time) VALUES (CAST($1 AS bigint), CAST($2 AS bigint), $3, CAST($4 AS bigint), \
         CAST($5 AS smallint), CASE WHEN CAST($5 AS smallint) = 1 THEN NOW() ELSE NULL END, CAST($6 AS smallint), $7, NOW(), NOW())",
        &[
            Some(id.to_string()),
            Some(auth.user_id.to_string()),
            Some(chat_type.to_string()),
            Some(target_id.to_string()),
            Some(pinned_val.to_string()),
            Some(muted_val.to_string()),
            Some(auth.tenant_id.clone()),
        ],
    )
    .await?;
    Ok(())
}

/// 返回是否已处理。注意：只在明确匹配动作路由时返回 Some；未匹配时返回 None 交还后续分发。
pub async fn maybe(
    state: &AppState,
    auth: &AuthContext,
    method: &str,
    path: &str,
    query: &str,
    body: &Value,
) -> Option<ApiResult<Value>> {
    let rel = path.strip_prefix("/api/v1/im/")?;
    // 只拦截动作/非表查询路径，避免吞掉 table_core 的通用列表/详情。
    let handled = matches!(
        rel,
        "app/login" | "app/logout" | "app/heartbeat" | "app/user/info" | "app/user/list"
            | "app/friend/list" | "app/friend/remark" | "app/friend/remove" | "app/friend/request/send"
            | "app/friend/request/received" | "app/friend/request/sent"
            | "app/friend/request/unhandled-count" | "app/friend/request/check"
            | "app/friend/request/handle" | "app/message/send" | "app/message/send-group"
            | "app/message/read" | "app/message/read-through" | "app/message/unread-count"
            | "app/message/unread" | "app/messages/sync" | "app/messages/search"
            | "app/message/revoke" | "app/message/forward" | "app/group/list" | "app/group/create"
            | "app/group/info" | "app/group/members" | "app/group/add-members"
            | "app/group/remove-member" | "app/group/update" | "app/group/quit"
            | "app/group/disband" | "app/conversation/list" | "app/conversation/settings"
            | "app/conversation/pin" | "app/conversation/mute" | "app/conversation/setting"
            | "app/favorite/add" | "app/favorite/list" | "chat/private/send" | "chat/group/send"
            | "chat/conversations" | "chat/group" | "chat/private/read" | "chat/group/read"
            | "notification/page" | "notification/read/all" | "notification/unread/count"
    ) || rel.starts_with("app/user/")
        || rel.starts_with("app/friend/request/")
        || rel.starts_with("app/message/")
        || rel.starts_with("app/favorite/")
        || rel.starts_with("chat/group/")
        || rel.starts_with("chat/message/")
        || rel.starts_with("notification/read/");
    if !handled {
        return None;
    }
    let q = parse_query(query);
    let mut conn = match state.pool.acquire().await {
        Ok(c) => c,
        Err(e) => return Some(Err(ApiError::from(e))),
    };
    Some(dispatch(&mut *conn, state, auth, method, rel, &q, body).await)
}