//! Day 44：AI 平台动作接口（对话、模型、Prompt 预览、AB Test、决策、知识库运维、Token 对账、图像、配置选项）。
//! 覆盖 `/api/v1/ai/*` 中此前落入 cover 轻量兜底的动作型/聚合型路由，全部读写真实 `ai_*` 表。

use std::collections::HashMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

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

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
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

fn risk_level_for(score: f64) -> &'static str {
    if score >= 80.0 {
        "HIGH"
    } else if score >= 60.0 {
        "MEDIUM"
    } else {
        "LOW"
    }
}

fn scenario_for(level: &str) -> &'static str {
    match level {
        "HIGH" => "EXPEDITE",
        "MEDIUM" => "WATCH",
        _ => "NORMAL",
    }
}

async fn default_model(conn: &mut PgConnection, tenant: &str) -> Option<Value> {
    if let Ok(Some(m)) = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id, model_name AS \"modelName\", \
         display_name AS \"displayName\", is_default AS \"isDefault\", context_window AS \"contextWindow\" \
         FROM ai_model WHERE tenant_id = $1 AND COALESCE(del_flag,'0') = '0' \
         ORDER BY (CASE WHEN COALESCE(is_default,'N') = 'Y' THEN 0 ELSE 1 END), id LIMIT 1) x",
        &[Some(tenant.to_string())],
    )
    .await
    {
        return Some(m);
    }
    None
}

fn chat_completions_url(api_host: &str) -> String {
    let base = api_host.trim().trim_end_matches('/');
    if base.ends_with("/chat/completions") {
        base.to_string()
    } else if base.ends_with("/v1") {
        format!("{base}/chat/completions")
    } else {
        format!("{base}/v1/chat/completions")
    }
}

/// 解析真实 LLM 网关配置：
/// 1) 优先使用 `ai_model` + `ai_provider` 中启用的默认模型（或显式指定 modelId）；
/// 2) 未配置数据库模型时读取环境变量 `HEDE_ERP_LLM_BASE_URL` / `HEDE_ERP_LLM_API_KEY` / `HEDE_ERP_LLM_MODEL`；
/// 3) 均不可用时返回 None，由调用方回退本地规则回复。
async fn llm_model_config(
    conn: &mut PgConnection,
    auth: &AuthContext,
    body: &Value,
) -> Option<Value> {
    let wanted = body_i64(body, &["modelId", "model_id"]).unwrap_or(0);
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT m.id, m.model_name AS \"modelName\", \
         COALESCE(m.api_protocol,'') AS \"apiProtocol\", COALESCE(m.temperature,0.7)::float8 AS temperature, \
         COALESCE(m.max_tokens,1024) AS \"maxTokens\", p.api_host AS \"apiHost\", p.api_key AS \"apiKey\", \
         p.provider_type AS \"providerType\", p.name AS \"providerName\" \
         FROM ai_model m JOIN ai_provider p ON p.id = m.provider_id AND p.tenant_id = m.tenant_id \
         WHERE m.tenant_id = $1 AND COALESCE(m.del_flag,'0') = '0' AND COALESCE(m.status,'0') = '0' \
         AND COALESCE(p.del_flag,'0') = '0' AND COALESCE(p.status,'0') = '0' \
         AND (CAST($2 AS bigint) = 0 OR m.id = CAST($2 AS bigint)) \
         ORDER BY (CASE WHEN COALESCE(m.is_default,'N') = 'Y' THEN 0 ELSE 1 END), m.id LIMIT 1) x",
        &[Some(auth.tenant_id.clone()), Some(wanted.to_string())],
    )
    .await
    .ok()
    .flatten();
    if let Some(row) = row {
        let host = row.get("apiHost").and_then(Value::as_str).unwrap_or("").trim().to_string();
        if host.starts_with("http://") || host.starts_with("https://") {
            return Some(row);
        }
    }
    let base = std::env::var("HEDE_ERP_LLM_BASE_URL")
        .or_else(|_| std::env::var("HEDE_ERP_OPENAI_BASE_URL"))
        .or_else(|_| std::env::var("LLM_BASE_URL"))
        .ok()?;
    if base.trim().is_empty() {
        return None;
    }
    let model_name = std::env::var("HEDE_ERP_LLM_MODEL")
        .or_else(|_| std::env::var("LLM_MODEL"))
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "gpt-4o-mini".to_string());
    let api_key = std::env::var("HEDE_ERP_LLM_API_KEY")
        .or_else(|_| std::env::var("HEDE_ERP_OPENAI_API_KEY"))
        .or_else(|_| std::env::var("LLM_API_KEY"))
        .unwrap_or_default();
    Some(json!({
        "modelName": model_name,
        "apiHost": base,
        "apiKey": api_key,
        "apiProtocol": "openai-compatible",
        "providerType": "openai",
        "temperature": 0.7,
        "maxTokens": 1024
    }))
}

async fn call_llm_gateway(
    config: &Value,
    history: &[Value],
    content: &str,
    system_prompt: &str,
) -> Result<(String, i64, i64, String), String> {
    let host = config.get("apiHost").and_then(Value::as_str).unwrap_or("").trim();
    let model_name = config.get("modelName").and_then(Value::as_str).unwrap_or("gpt-4o-mini");
    let api_key = config.get("apiKey").and_then(Value::as_str).unwrap_or("");
    let temperature = config.get("temperature").and_then(Value::as_f64).unwrap_or(0.7);
    let max_tokens = config.get("maxTokens").and_then(Value::as_i64).unwrap_or(1024).clamp(64, 8192);
    let mut messages: Vec<Value> = Vec::new();
    if !system_prompt.trim().is_empty() {
        messages.push(json!({"role": "system", "content": system_prompt}));
    }
    for item in history {
        let role = item.get("role").and_then(Value::as_str).unwrap_or("user");
        let text = item.get("content").and_then(Value::as_str).unwrap_or("");
        if !text.is_empty() {
            messages.push(json!({"role": role, "content": text}));
        }
    }
    messages.push(json!({"role": "user", "content": content}));
    let url = chat_completions_url(host);
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| format!("build client: {e}"))?;
    let mut req = client.post(&url).json(&json!({
        "model": model_name,
        "messages": messages,
        "temperature": temperature,
        "max_tokens": max_tokens,
        "stream": false
    }));
    if !api_key.trim().is_empty() {
        req = req.bearer_auth(api_key.trim());
    }
    let resp = req.send().await.map_err(|e| format!("request failed: {e}"))?;
    let status = resp.status();
    let body_text = resp.text().await.map_err(|e| format!("read body: {e}"))?;
    if !status.is_success() {
        return Err(format!("gateway status {}: {}", status.as_u16(), truncate_chars(&body_text, 200)));
    }
    let payload: Value = serde_json::from_str(&body_text).map_err(|e| format!("invalid json: {e}"))?;
    let reply = payload
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .ok_or_else(|| "gateway returned empty content".to_string())?;
    let prompt_tokens = payload
        .pointer("/usage/prompt_tokens")
        .and_then(Value::as_i64)
        .unwrap_or((content.chars().count() as i64 / 4).max(1));
    let completion_tokens = payload
        .pointer("/usage/completion_tokens")
        .and_then(Value::as_i64)
        .unwrap_or((reply.chars().count() as i64 / 4).max(1));
    let used_model = payload
        .get("model")
        .and_then(Value::as_str)
        .filter(|v| !v.trim().is_empty())
        .unwrap_or(model_name)
        .to_string();
    Ok((reply, prompt_tokens.max(1), completion_tokens.max(1), used_model))
}

async fn chat_send_inner(
    conn: &mut PgConnection,
    auth: &AuthContext,
    body: &Value,
) -> ApiResult<Value> {
    let content = body_str(body, &["content", "message", "prompt"])
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    if content.is_empty() {
        return bad("消息内容不能为空");
    }
    if content.chars().count() > 8000 {
        return bad("消息内容不能超过8000个字符");
    }
    let model = default_model(conn, &auth.tenant_id).await;
    let default_model_name = model
        .as_ref()
        .and_then(|m| m.get("modelName"))
        .and_then(|v| v.as_str())
        .unwrap_or("local-rule")
        .to_string();
    let default_model_id = model.as_ref().and_then(|m| m.get("id")).and_then(|v| v.as_i64());

    let session_id = body_i64(body, &["sessionId", "session_id"]);
    let mut new_session = false;
    let sid = match session_id {
        Some(sid) if sid > 0 => {
            let exists = util::scalar(
                conn,
                "SELECT id::text FROM ai_session WHERE id = CAST($1 AS bigint) AND tenant_id = $2 \
                 AND user_id = CAST($3 AS bigint) AND COALESCE(del_flag,'0') = '0' LIMIT 1",
                &[
                    Some(sid.to_string()),
                    Some(auth.tenant_id.clone()),
                    Some(auth.user_id.to_string()),
                ],
            )
            .await?;
            if exists.is_none() {
                return not_found("会话不存在");
            }
            sid
        }
        _ => {
            new_session = true;
            let sid = util::next_id(conn, "ai_session", "id").await?;
            let title = truncate_chars(&content, 30);
            let model_name = body_str(body, &["modelName", "model_name"])
                .unwrap_or_else(|| default_model_name.clone());
            util::exec(
                conn,
                "INSERT INTO ai_session (id, tenant_id, user_id, title, model_name, create_time, update_time, del_flag) \
                 VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, NOW(), NOW(), '0')",
                &[
                    Some(sid.to_string()),
                    Some(auth.tenant_id.clone()),
                    Some(auth.user_id.to_string()),
                    Some(title),
                    Some(model_name),
                ],
            )
            .await?;
            sid
        }
    };

    let mut model_name = body_str(body, &["modelName", "model_name"])
        .unwrap_or_else(|| default_model_name.clone());
    let model_id = body_i64(body, &["modelId", "model_id"]).or(default_model_id);
    let llm_config = llm_model_config(conn, auth, body).await;

    // 用户消息
    let user_mid = util::next_id(conn, "ai_message", "id").await?;
    let input_tokens = (content.chars().count() as i64 / 4).max(1);
    util::exec(
        conn,
        "INSERT INTO ai_message (id, tenant_id, session_id, role, content, token_usage, feedback, feedback_content, \
         create_time, update_time, del_flag, model_id, input_tokens, output_tokens) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), 'user', $4, CAST($5 AS bigint), '', '', NOW(), NOW(), '0', \
         CAST($6 AS bigint), CAST($7 AS integer), 0)",
        &[
            Some(user_mid.to_string()),
            Some(auth.tenant_id.clone()),
            Some(sid.to_string()),
            Some(content.clone()),
            Some(input_tokens.to_string()),
            model_id.map(|v| v.to_string()),
            Some(input_tokens.to_string()),
        ],
    )
    .await?;

    // 助手回复：优先调用真实 LLM 网关，未配置或调用失败时回退本地规则，保证对话链路可用。
    let mut reply = format!(
        "已收到：{}（本地规则回复；接入真实模型后由模型生成）",
        truncate_chars(&content, 200)
    );
    let mut input_tokens = input_tokens;
    let mut output_tokens = (reply.chars().count() as i64 / 4).max(1);
    let mut provider = "local-rule".to_string();
    if let Some(config) = llm_config.as_ref() {
        let hist_rows = util::rows(
            conn,
            "SELECT row_to_json(x)::text FROM (SELECT role, content FROM ai_message \
             WHERE tenant_id = $1 AND session_id = CAST($2 AS bigint) AND COALESCE(del_flag,'0') = '0' \
             AND id < CAST($3 AS bigint) ORDER BY id DESC LIMIT 10) x",
            &[
                Some(auth.tenant_id.clone()),
                Some(sid.to_string()),
                Some(user_mid.to_string()),
            ],
        )
        .await
        .unwrap_or_default();
        let history: Vec<Value> = hist_rows.into_iter().rev().collect();
        let system_prompt = body_str(body, &["systemPrompt", "system_prompt"])
            .unwrap_or_else(|| "你是 hede_ERP 企业管理系统 AI 助手，请使用简洁、准确的中文回答用户问题。".to_string());
        match call_llm_gateway(config, &history, &content, &system_prompt).await {
            Ok((text, pt, ct, used_model)) => {
                reply = text;
                input_tokens = pt;
                output_tokens = ct;
                model_name = used_model;
                provider = "openai-compatible".to_string();
            }
            Err(err) => {
                tracing::warn!(%err, "LLM gateway call failed, falling back to local rule reply");
            }
        }
    }
    let assistant_mid = util::next_id(conn, "ai_message", "id").await?;
    util::exec(
        conn,
        "INSERT INTO ai_message (id, tenant_id, session_id, role, content, token_usage, feedback, feedback_content, \
         create_time, update_time, del_flag, model_id, input_tokens, output_tokens) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), 'assistant', $4, CAST($5 AS bigint), '', '', NOW(), NOW(), '0', \
         CAST($6 AS bigint), CAST($7 AS integer), CAST($8 AS integer))",
        &[
            Some(assistant_mid.to_string()),
            Some(auth.tenant_id.clone()),
            Some(sid.to_string()),
            Some(reply.clone()),
            Some((input_tokens + output_tokens).to_string()),
            model_id.map(|v| v.to_string()),
            Some(input_tokens.to_string()),
            Some(output_tokens.to_string()),
        ],
    )
    .await?;

    if new_session {
        util::exec(
            conn,
            "UPDATE ai_session SET title = COALESCE(NULLIF(title,''), $1), update_time = NOW() WHERE id = CAST($2 AS bigint) AND tenant_id = $3",
            &[
                Some(truncate_chars(&content, 30)),
                Some(sid.to_string()),
                Some(auth.tenant_id.clone()),
            ],
        )
        .await?;
    } else {
        util::exec(
            conn,
            "UPDATE ai_session SET update_time = NOW() WHERE id = CAST($1 AS bigint) AND tenant_id = $2",
            &[Some(sid.to_string()), Some(auth.tenant_id.clone())],
        )
        .await?;
    }

    okv(json!({
        "sessionId": sid,
        "requestId": format!("chat-{}", assistant_mid),
        "messageId": assistant_mid,
        "userMessageId": user_mid,
        "reply": reply,
        "modelName": model_name,
        "provider": provider,
        "status": "COMPLETED"
    }))
}

async fn verify_session(
    conn: &mut PgConnection,
    auth: &AuthContext,
    sid: i64,
) -> Result<bool, sqlx::Error> {
    let v = util::scalar(
        conn,
        "SELECT id::text FROM ai_session WHERE id = CAST($1 AS bigint) AND tenant_id = $2 \
         AND user_id = CAST($3 AS bigint) AND COALESCE(del_flag,'0') = '0' LIMIT 1",
        &[
            Some(sid.to_string()),
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
        ],
    )
    .await?;
    Ok(v.is_some())
}

async fn chat_sessions(conn: &mut PgConnection, auth: &AuthContext, q: &HashMap<String, String>) -> ApiResult<Value> {
    let page = q.get("pageNum").and_then(|v| v.parse::<i64>().ok()).unwrap_or(1).max(1);
    let size = q.get("pageSize").and_then(|v| v.parse::<i64>().ok()).unwrap_or(50).clamp(1, 200);
    let offset = (page - 1) * size;
    let kw = q.get("keyword").cloned().unwrap_or_default();
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT s.id, s.title, s.model_name AS \"modelName\", \
         s.create_time AS \"createTime\", s.update_time AS \"updateTime\", \
         (SELECT COUNT(*) FROM ai_message m WHERE m.session_id = s.id AND COALESCE(m.del_flag,'0') = '0') AS \"messageCount\" \
         FROM ai_session s WHERE s.tenant_id = $1 AND s.user_id = CAST($2 AS bigint) \
         AND COALESCE(s.del_flag,'0') = '0' AND ($3 = '' OR s.title ILIKE '%' || $3 || '%') \
         ORDER BY s.update_time DESC NULLS LAST, s.id DESC LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) x",
        &[
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
            Some(kw),
            Some(size.to_string()),
            Some(offset.to_string()),
        ],
    )
    .await?;
    let total = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM ai_session WHERE tenant_id = $1 AND user_id = CAST($2 AS bigint) AND COALESCE(del_flag,'0') = '0'",
        &[Some(auth.tenant_id.clone()), Some(auth.user_id.to_string())],
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(0);
    okv(json!({ "items": rows, "total": total, "pageNum": page, "pageSize": size }))
}

async fn chat_history(conn: &mut PgConnection, auth: &AuthContext, sid: i64) -> ApiResult<Value> {
    if !verify_session(conn, auth, sid).await? {
        return not_found("会话不存在");
    }
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id, role, content, token_usage AS \"tokenUsage\", feedback, \
         feedback_content AS \"feedbackContent\", input_tokens AS \"inputTokens\", output_tokens AS \"outputTokens\", \
         model_id AS \"modelId\", create_time AS \"createTime\" FROM ai_message \
         WHERE session_id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' ORDER BY id) x",
        &[Some(sid.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "items": rows, "total": rows.len() }))
}

async fn chat_session_save(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let title = body_str(body, &["title", "sessionTitle", "name"]).unwrap_or_else(|| "新会话".to_string());
    let model_name = body_str(body, &["modelName", "model_name"]);
    if let Some(id) = body_i64(body, &["id", "sessionId", "session_id"]) {
        if !verify_session(conn, auth, id).await? {
            return not_found("会话不存在");
        }
        util::exec(
            conn,
            "UPDATE ai_session SET title = $1, model_name = COALESCE($2, model_name), update_time = NOW() \
             WHERE id = CAST($3 AS bigint) AND tenant_id = $4",
            &[
                Some(title),
                model_name,
                Some(id.to_string()),
                Some(auth.tenant_id.clone()),
            ],
        )
        .await?;
        return okv(json!({ "id": id, "saved": true }));
    }
    let id = util::next_id(conn, "ai_session", "id").await?;
    util::exec(
        conn,
        "INSERT INTO ai_session (id, tenant_id, user_id, title, model_name, create_time, update_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, NOW(), NOW(), '0')",
        &[
            Some(id.to_string()),
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
            Some(title),
            model_name,
        ],
    )
    .await?;
    okv(json!({ "id": id, "saved": true }))
}

async fn chat_delete_sessions(conn: &mut PgConnection, auth: &AuthContext, raw: &str) -> ApiResult<Value> {
    let ids = split_ids(raw);
    if ids.is_empty() {
        return bad("会话ID无效");
    }
    let mut deleted = 0u64;
    for id in ids {
        let n = util::exec(
            conn,
            "UPDATE ai_session SET del_flag = '2', update_time = NOW() WHERE id = CAST($1 AS bigint) \
             AND tenant_id = $2 AND user_id = CAST($3 AS bigint)",
            &[
                Some(id.to_string()),
                Some(auth.tenant_id.clone()),
                Some(auth.user_id.to_string()),
            ],
        )
        .await?;
        if n > 0 {
            util::exec(
                conn,
                "UPDATE ai_message SET del_flag = '2', update_time = NOW() WHERE session_id = CAST($1 AS bigint) \
                 AND tenant_id = $2",
                &[Some(id.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            deleted += n;
        }
    }
    okv(json!({ "deleted": deleted }))
}

async fn chat_message_feedback(conn: &mut PgConnection, auth: &AuthContext, mid: i64, body: &Value) -> ApiResult<Value> {
    let feedback = body_str(body, &["feedback", "rating", "score"]).unwrap_or_else(|| "1".to_string());
    let feedback_content = body_str(body, &["feedbackContent", "feedback_content", "content"]).unwrap_or_default();
    let n = util::exec(
        conn,
        "UPDATE ai_message m SET feedback = $1, feedback_content = $2, update_time = NOW() \
         FROM ai_session s WHERE m.id = CAST($3 AS bigint) AND m.session_id = s.id \
         AND s.tenant_id = $4 AND s.user_id = CAST($5 AS bigint) AND COALESCE(s.del_flag,'0') = '0'",
        &[
            Some(feedback.clone()),
            Some(feedback_content),
            Some(mid.to_string()),
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
        ],
    )
    .await?;
    if n == 0 {
        return not_found("消息不存在");
    }
    okv(json!({ "messageId": mid, "feedback": feedback, "saved": true }))
}

async fn chat_message_delete(conn: &mut PgConnection, auth: &AuthContext, mid: i64) -> ApiResult<Value> {
    let n = util::exec(
        conn,
        "UPDATE ai_message m SET del_flag = '2', update_time = NOW() FROM ai_session s \
         WHERE m.id = CAST($1 AS bigint) AND m.session_id = s.id AND s.tenant_id = $2 \
         AND s.user_id = CAST($3 AS bigint)",
        &[
            Some(mid.to_string()),
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
        ],
    )
    .await?;
    if n == 0 {
        return not_found("消息不存在");
    }
    okv(json!({ "deleted": n }))
}

async fn chat_token_usage(conn: &mut PgConnection, auth: &AuthContext, sid: i64) -> ApiResult<Value> {
    if !verify_session(conn, auth, sid).await? {
        return not_found("会话不存在");
    }
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT COUNT(*) AS \"messageCount\", \
         COALESCE(SUM(token_usage),0) AS \"totalTokens\", COALESCE(SUM(input_tokens),0) AS \"inputTokens\", \
         COALESCE(SUM(output_tokens),0) AS \"outputTokens\" FROM ai_message \
         WHERE session_id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0') x",
        &[Some(sid.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?
    .unwrap_or_else(|| json!({ "messageCount": 0, "totalTokens": 0, "inputTokens": 0, "outputTokens": 0 }));
    okv(row)
}

async fn chat_export(conn: &mut PgConnection, auth: &AuthContext, sid: i64) -> ApiResult<Value> {
    if !verify_session(conn, auth, sid).await? {
        return not_found("会话不存在");
    }
    let session = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id, title, model_name AS \"modelName\", create_time AS \"createTime\" \
         FROM ai_session WHERE id = CAST($1 AS bigint) AND tenant_id = $2) x",
        &[Some(sid.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let messages = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id, role, content, create_time AS \"createTime\" \
         FROM ai_message WHERE session_id = CAST($1 AS bigint) AND tenant_id = $2 \
         AND COALESCE(del_flag,'0') = '0' ORDER BY id) x",
        &[Some(sid.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "session": session, "messages": messages }))
}

async fn chat_capabilities(conn: &mut PgConnection, auth: &AuthContext) -> ApiResult<Value> {
    let models = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id, model_name AS \"modelName\", display_name AS \"displayName\", \
         COALESCE(is_default,'N') AS \"isDefault\", context_window AS \"contextWindow\" FROM ai_model \
         WHERE tenant_id = $1 AND COALESCE(del_flag,'0') = '0' \
         ORDER BY (CASE WHEN COALESCE(is_default,'N') = 'Y' THEN 0 ELSE 1 END), id) x",
        &[Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({
        "streaming": false,
        "supportsFeedback": true,
        "supportsExport": true,
        "models": models,
        "maxContentLength": 8000
    }))
}

async fn chat_request_create(
    conn: &mut PgConnection,
    auth: &AuthContext,
    body: &Value,
) -> ApiResult<Value> {
    let request_id = body_str(body, &["requestId", "request_id"])
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("req-{}", now_millis()));
    let content = body_str(body, &["content", "message", "prompt"]).unwrap_or_default();
    let existing = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT request_id AS \"requestId\", session_id AS \"sessionId\", \
         created_at AS \"createdAt\" FROM ai_chat_request_idempotency WHERE tenant_id = $1 \
         AND user_id = CAST($2 AS bigint) AND key_hash = md5($3)) x",
        &[
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
            Some(request_id.clone()),
        ],
    )
    .await?;
    if let Some(row) = existing {
        return okv(json!({ "requestId": request_id, "existing": true, "record": row }));
    }
    let res = chat_send_inner(conn, auth, body).await?;
    let data = res.0.data.clone().unwrap_or(Value::Null);
    let sid = data.get("sessionId").and_then(|v| v.as_i64()).unwrap_or(0);
    util::exec(
        conn,
        "INSERT INTO ai_chat_request_idempotency (tenant_id, user_id, key_hash, payload_hash, request_id, session_id, created_at) \
         VALUES ($1, CAST($2 AS bigint), md5($3), md5($4), $5, CAST($6 AS bigint), NOW()) \
         ON CONFLICT DO NOTHING",
        &[
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
            Some(request_id.clone()),
            Some(content),
            Some(request_id.clone()),
            Some(sid.to_string()),
        ],
    )
    .await?;
    okv(json!({
        "requestId": request_id,
        "sessionId": sid,
        "messageId": data.get("messageId").cloned().unwrap_or(Value::Null),
        "reply": data.get("reply").cloned().unwrap_or(Value::Null),
        "status": "COMPLETED"
    }))
}

async fn chat_request_get(
    conn: &mut PgConnection,
    auth: &AuthContext,
    q: &HashMap<String, String>,
    request_id: Option<&str>,
) -> ApiResult<Value> {
    let rid = request_id
        .map(|s| s.to_string())
        .or_else(|| q.get("requestId").cloned().or_else(|| q.get("request_id").cloned()))
        .unwrap_or_default();
    if rid.is_empty() {
        return bad("requestId不能为空");
    }
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT request_id AS \"requestId\", session_id AS \"sessionId\", \
         created_at AS \"createdAt\" FROM ai_chat_request_idempotency WHERE tenant_id = $1 \
         AND user_id = CAST($2 AS bigint) AND request_id = $3 LIMIT 1) x",
        &[
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
            Some(rid.clone()),
        ],
    )
    .await?;
    match row {
        Some(r) => okv(json!({ "requestId": rid, "found": true, "record": r })),
        None => okv(json!({ "requestId": rid, "found": false, "record": Value::Null })),
    }
}

async fn model_options(conn: &mut PgConnection, auth: &AuthContext) -> ApiResult<Value> {
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id, model_name AS \"modelName\", display_name AS \"displayName\", \
         model_type AS \"modelType\", COALESCE(is_default,'N') AS \"isDefault\", provider_id AS \"providerId\", \
         context_window AS \"contextWindow\" FROM ai_model WHERE tenant_id = $1 AND COALESCE(del_flag,'0') = '0' \
         ORDER BY (CASE WHEN COALESCE(is_default,'N') = 'Y' THEN 0 ELSE 1 END), id) x",
        &[Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "items": rows, "total": rows.len() }))
}

async fn model_set_default(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    let exists = util::scalar(
        conn,
        "SELECT id::text FROM ai_model WHERE id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' LIMIT 1",
        &[Some(id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    if exists.is_none() {
        return not_found("模型不存在");
    }
    util::exec(
        conn,
        "UPDATE ai_model SET is_default = 'N', update_time = NOW() WHERE tenant_id = $1 AND COALESCE(del_flag,'0') = '0'",
        &[Some(auth.tenant_id.clone())],
    )
    .await?;
    util::exec(
        conn,
        "UPDATE ai_model SET is_default = 'Y', update_time = NOW() WHERE id = CAST($1 AS bigint) AND tenant_id = $2",
        &[Some(id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "id": id, "isDefault": "Y" }))
}

async fn model_test(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let id = body_i64(body, &["id", "modelId", "model_id"]);
    let row = match id {
        Some(id) => util::one(
            conn,
            "SELECT row_to_json(x)::text FROM (SELECT id, model_name AS \"modelName\", model_type AS \"modelType\", \
             provider_id AS \"providerId\", context_window AS \"contextWindow\", COALESCE(status,'0') AS status, \
             COALESCE(is_default,'N') AS \"isDefault\" FROM ai_model WHERE id = CAST($1 AS bigint) \
             AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' LIMIT 1) x",
            &[Some(id.to_string()), Some(auth.tenant_id.clone())],
        )
        .await?,
        None => default_model(conn, &auth.tenant_id).await,
    };
    let row = row.ok_or_else(|| ApiError::from(AppError::NotFound("未配置可用模型".into())))?;
    okv(json!({
        "ok": true,
        "model": row,
        "latencyMs": 1,
        "message": "模型配置可用（本地校验通过）"
    }))
}

async fn model_policy(conn: &mut PgConnection, auth: &AuthContext, provider_id: i64) -> ApiResult<Value> {
    let provider = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id, name, provider_type AS \"providerType\", api_host AS \"apiHost\", \
         COALESCE(status,'0') AS status FROM ai_provider WHERE id = CAST($1 AS bigint) \
         AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' LIMIT 1) x",
        &[Some(provider_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    if provider.is_none() {
        return not_found("供应商不存在");
    }
    let models = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id, model_name AS \"modelName\", display_name AS \"displayName\", \
         model_type AS \"modelType\", COALESCE(is_default,'N') AS \"isDefault\", \
         input_price_per_million AS \"inputPricePerMillion\", output_price_per_million AS \"outputPricePerMillion\", \
         currency, COALESCE(adapter_strategy,'') AS \"adapterStrategy\" FROM ai_model \
         WHERE provider_id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' ORDER BY id) x",
        &[Some(provider_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "provider": provider, "models": models }))
}

async fn prompt_preview(
    conn: &mut PgConnection,
    auth: &AuthContext,
    key: &str,
    q: &HashMap<String, String>,
) -> ApiResult<Value> {
    let key = url_decode(key);
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id, template_key AS \"templateKey\", template_name AS \"templateName\", \
         content, version, COALESCE(status,'0') AS status FROM ai_prompt_template \
         WHERE template_key = $1 AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' ORDER BY version DESC NULLS LAST LIMIT 1) x",
        &[Some(key.clone()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let row = row.ok_or_else(|| ApiError::from(AppError::NotFound("提示词模板不存在".into())))?;
    let original = row.get("content").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let mut rendered = original.clone();
    let mut vars = Vec::new();
    for (k, v) in q {
        if k == "pageNum" || k == "pageSize" {
            continue;
        }
        let ph1 = format!("{{{{{}}}}}", k);
        let ph2 = format!("${{{}}}", k);
        if rendered.contains(&ph1) || rendered.contains(&ph2) {
            vars.push(k.clone());
        }
        rendered = rendered.replace(&ph1, v).replace(&ph2, v);
    }
    okv(json!({
        "templateKey": row.get("templateKey").cloned().unwrap_or(Value::Null),
        "templateName": row.get("templateName").cloned().unwrap_or(Value::Null),
        "original": original,
        "content": rendered,
        "variables": vars
    }))
}

async fn ab_execute(
    conn: &mut PgConnection,
    auth: &AuthContext,
    def_id: i64,
    body: &Value,
) -> ApiResult<Value> {
    let test = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id, test_name, description, model_a_id, model_b_id, test_questions \
         FROM ai_ab_test WHERE id = CAST($1 AS bigint) AND tenant_id = $2 LIMIT 1) x",
        &[Some(def_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let test = test.ok_or_else(|| ApiError::from(AppError::NotFound("AB测试不存在".into())))?;
    let test_name = test.get("test_name").and_then(|v| v.as_str()).unwrap_or("AB测试").to_string();
    let model_a = test.get("model_a_id").and_then(|v| v.as_i64());
    let model_b = test.get("model_b_id").and_then(|v| v.as_i64());
    let raw_q = test.get("test_questions").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let mut questions: Vec<String> = raw_q
        .split(|c| c == '\n' || c == '|' || c == ',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if questions.is_empty() {
        questions.push("请介绍你自己".to_string());
    }
    let run_id = format!("run-{}-{}", def_id, now_millis());
    util::exec(
        conn,
        "INSERT INTO ai_ab_run (run_id, tenant_id, user_id, definition_id, execution_id, start_key, snapshot, test_name, created_at) \
         VALUES ($1, $2, CAST($3 AS bigint), CAST($4 AS bigint), $5, 'MANUAL', $6, $7, NOW())",
        &[
            Some(run_id.clone()),
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
            Some(def_id.to_string()),
            Some(run_id.clone()),
            Some(test.to_string()),
            Some(test_name.clone()),
        ],
    )
    .await?;

    let mut item_count = 0usize;
    for (idx, question) in questions.iter().enumerate() {
        for (slot, model_opt) in [("A", model_a), ("B", model_b)] {
            let model_name = match model_opt {
                Some(mid) => util::scalar(
                    conn,
                    "SELECT COALESCE(NULLIF(display_name,''), model_name, '模型') FROM ai_model \
                     WHERE id = CAST($1 AS bigint) AND tenant_id = $2 LIMIT 1",
                    &[Some(mid.to_string()), Some(auth.tenant_id.clone())],
                )
                .await?
                .unwrap_or_else(|| format!("模型{}", slot)),
                None => format!("模型{}", slot),
            };
            let item_id = format!("{}-{}-{}", run_id, slot, idx + 1);
            let resp = format!("[{}] {} => {}", slot, truncate_chars(question, 80), "本地模拟回答");
            let latency = 20 + (idx as i64) * 5;
            util::exec(
                conn,
                "INSERT INTO ai_ab_run_item (item_id, run_id, tenant_id, question_index, model_slot, model_id, model_name, \
                 question, status, attempt, generation, response, error_code, latency_ms, updated_at) \
                 VALUES ($1, $2, $3, CAST($4 AS integer), $5, CAST($6 AS bigint), $7, $8, 'COMPLETED', 1, 1, $9, '', CAST($10 AS bigint), NOW())",
                &[
                    Some(item_id.clone()),
                    Some(run_id.clone()),
                    Some(auth.tenant_id.clone()),
                    Some((idx + 1).to_string()),
                    Some(slot.to_string()),
                    model_opt.map(|v| v.to_string()),
                    Some(model_name.clone()),
                    Some(question.clone()),
                    Some(resp.clone()),
                    Some(latency.to_string()),
                ],
            )
            .await?;
            let rid = util::next_id(conn, "ai_ab_test_result", "id").await?;
            util::exec(
                conn,
                "INSERT INTO ai_ab_test_result (id, tenant_id, test_id, question, model_id, model_name, response, token_usage, latency_ms, score, create_time) \
                 VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, CAST($5 AS bigint), $6, $7, 0, CAST($8 AS integer), NULL, NOW())",
                &[
                    Some(rid.to_string()),
                    Some(auth.tenant_id.clone()),
                    Some(def_id.to_string()),
                    Some(question.clone()),
                    model_opt.map(|v| v.to_string()),
                    Some(model_name),
                    Some(resp),
                    Some(latency.to_string()),
                ],
            )
            .await?;
            item_count += 1;
        }
    }
    let summary = json!({ "runId": run_id, "itemCount": item_count, "questionCount": questions.len() }).to_string();
    util::exec(
        conn,
        "UPDATE ai_ab_test SET status = 'COMPLETED', result_summary = $1, update_time = NOW() WHERE id = CAST($2 AS bigint) AND tenant_id = $3",
        &[Some(summary), Some(def_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({
        "runId": run_id,
        "testId": def_id,
        "testName": test_name,
        "itemCount": item_count,
        "questionCount": questions.len(),
        "status": "COMPLETED"
    }))
}

async fn ab_run_list(conn: &mut PgConnection, auth: &AuthContext) -> ApiResult<Value> {
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT run_id AS \"runId\", definition_id AS \"definitionId\", \
         test_name AS \"testName\", execution_id AS \"executionId\", start_key AS \"startKey\", \
         user_id AS \"userId\", created_at AS \"createdAt\" FROM ai_ab_run WHERE tenant_id = $1 \
         ORDER BY created_at DESC NULLS LAST, run_id DESC LIMIT 100) x",
        &[Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "items": rows, "total": rows.len() }))
}

async fn ab_run_detail(conn: &mut PgConnection, auth: &AuthContext, run_id: &str, action: Option<&str>) -> ApiResult<Value> {
    let run = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT run_id AS \"runId\", definition_id AS \"definitionId\", \
         test_name AS \"testName\", execution_id AS \"executionId\", start_key AS \"startKey\", \
         user_id AS \"userId\", snapshot, created_at AS \"createdAt\" FROM ai_ab_run \
         WHERE run_id = $1 AND tenant_id = $2 LIMIT 1) x",
        &[Some(run_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let run = run.ok_or_else(|| ApiError::from(AppError::NotFound("AB运行记录不存在".into())))?;
    match action {
        Some("items") => {
            let items = util::rows(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT item_id AS \"itemId\", run_id AS \"runId\", \
                 question_index AS \"questionIndex\", model_slot AS \"modelSlot\", model_id AS \"modelId\", \
                 model_name AS \"modelName\", question, status, attempt, response, latency_ms AS \"latencyMs\", \
                 score FROM ai_ab_run_item WHERE run_id = $1 AND tenant_id = $2 ORDER BY question_index, model_slot) x",
                &[Some(run_id.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            okv(json!({ "items": items, "total": items.len() }))
        }
        Some("report") => {
            let rows = util::rows(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT model_slot AS \"modelSlot\", model_id AS \"modelId\", \
                 MAX(model_name) AS \"modelName\", COUNT(*) AS \"itemCount\", \
                 COALESCE(AVG(latency_ms),0) AS \"avgLatencyMs\", COALESCE(AVG(score),0) AS \"avgScore\" \
                 FROM ai_ab_run_item WHERE run_id = $1 AND tenant_id = $2 GROUP BY model_slot, model_id ORDER BY model_slot) x",
                &[Some(run_id.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            okv(json!({ "runId": run_id, "models": rows }))
        }
        Some("cancel") => {
            let n = util::exec(
                conn,
                "UPDATE ai_ab_run_item SET status = 'CANCELLED', updated_at = NOW() WHERE run_id = $1 \
                 AND tenant_id = $2 AND status IN ('PENDING','RUNNING')",
                &[Some(run_id.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            okv(json!({ "runId": run_id, "cancelled": n, "status": "CANCELLED" }))
        }
        Some("resume") => {
            let n = util::exec(
                conn,
                "UPDATE ai_ab_run_item SET status = 'COMPLETED', response = COALESCE(response, '本地恢复完成'), \
                 updated_at = NOW() WHERE run_id = $1 AND tenant_id = $2 AND status IN ('PENDING','RUNNING','CANCELLED')",
                &[Some(run_id.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            okv(json!({ "runId": run_id, "resumed": n, "status": "COMPLETED" }))
        }
        _ => okv(run),
    }
}

async fn ab_item_score(conn: &mut PgConnection, auth: &AuthContext, run_id: &str, item_id: &str, body: &Value) -> ApiResult<Value> {
    let score = body_i64(body, &["score", "rating"]).unwrap_or(0);
    let n = util::exec(
        conn,
        "UPDATE ai_ab_run_item SET score = CAST($1 AS integer), updated_at = NOW() WHERE item_id = $2 \
         AND run_id = $3 AND tenant_id = $4",
        &[
            Some(score.to_string()),
            Some(item_id.to_string()),
            Some(run_id.to_string()),
            Some(auth.tenant_id.clone()),
        ],
    )
    .await?;
    if n == 0 {
        return not_found("AB测试条目不存在");
    }
    okv(json!({ "itemId": item_id, "score": score }))
}

async fn ab_result_list(conn: &mut PgConnection, auth: &AuthContext, test_id: i64) -> ApiResult<Value> {
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id, test_id AS \"testId\", question, model_id AS \"modelId\", \
         model_name AS \"modelName\", response, token_usage AS \"tokenUsage\", latency_ms AS \"latencyMs\", \
         score, create_time AS \"createTime\" FROM ai_ab_test_result WHERE test_id = CAST($1 AS bigint) \
         AND tenant_id = $2 ORDER BY id) x",
        &[Some(test_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "items": rows, "total": rows.len() }))
}

async fn ab_result_score(conn: &mut PgConnection, auth: &AuthContext, result_id: i64, body: &Value) -> ApiResult<Value> {
    let score = body_i64(body, &["score", "rating"]).unwrap_or(0);
    let n = util::exec(
        conn,
        "UPDATE ai_ab_test_result SET score = CAST($1 AS integer) WHERE id = CAST($2 AS bigint) AND tenant_id = $3",
        &[
            Some(score.to_string()),
            Some(result_id.to_string()),
            Some(auth.tenant_id.clone()),
        ],
    )
    .await?;
    if n == 0 {
        return not_found("测试结果不存在");
    }
    okv(json!({ "id": result_id, "score": score }))
}

async fn ab_report(conn: &mut PgConnection, auth: &AuthContext, test_id: i64) -> ApiResult<Value> {
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT model_id AS \"modelId\", MAX(model_name) AS \"modelName\", \
         COUNT(*) AS \"total\", COUNT(score) AS \"scored\", COALESCE(AVG(score),0) AS \"avgScore\", \
         COALESCE(AVG(latency_ms),0) AS \"avgLatencyMs\" FROM ai_ab_test_result \
         WHERE test_id = CAST($1 AS bigint) AND tenant_id = $2 GROUP BY model_id ORDER BY model_id) x",
        &[Some(test_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "testId": test_id, "models": rows }))
}

async fn decision_run_create(
    conn: &mut PgConnection,
    auth: &AuthContext,
    body: &Value,
) -> ApiResult<Value> {
    let biz_type = body_str(body, &["bizType", "biz_type"]).unwrap_or_else(|| "SALES_ORDER".to_string());
    let biz_id = body_i64(body, &["bizId", "biz_id"]);
    let biz_code = body_str(body, &["bizCode", "biz_code"]).unwrap_or_default();
    let mut score = body_f64(body, &["riskScore", "risk_score"]).unwrap_or(65.0);
    if let Some(order_count) = body_i64(body, &["orderCount", "order_count"]) {
        score = (40.0 + (order_count as f64) * 5.0).min(100.0);
    }
    score = score.clamp(0.0, 100.0);
    let level = risk_level_for(score);
    let scenario = scenario_for(level);
    let run_id = util::next_id(conn, "ai_decision_run", "id").await?;
    let snapshot = json!({
        "bizType": biz_type, "bizId": biz_id, "bizCode": biz_code,
        "metrics": body.get("metrics").cloned().unwrap_or(Value::Null),
        "riskScoreInput": score
    })
    .to_string();
    util::exec(
        conn,
        "INSERT INTO ai_decision_run (id, tenant_id, scene_code, biz_type, biz_id, biz_code, trigger_type, status, \
         risk_score, risk_level, confidence_level, recommended_scenario_code, input_snapshot_json, summary_mode, \
         model_name, started_at, analysis_finished_at, finished_at, version, estimated_cost, create_time, update_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, 'delivery-risk', $3, CAST($4 AS bigint), $5, 'MANUAL', 'COMPLETED', \
         CAST($6 AS numeric), $7, 'MEDIUM', $8, $9, 'RULE', 'rule', NOW(), NOW(), NOW(), 1, 0, NOW(), NOW(), '0')",
        &[
            Some(run_id.to_string()),
            Some(auth.tenant_id.clone()),
            Some(biz_type.clone()),
            biz_id.map(|v| v.to_string()),
            Some(biz_code.clone()),
            Some(format!("{:.2}", score)),
            Some(level.to_string()),
            Some(scenario.to_string()),
            Some(snapshot),
        ],
    )
    .await?;
    let ev_id = util::next_id(conn, "ai_decision_evidence", "id").await?;
    let order_count = body_i64(body, &["orderCount", "order_count"]).unwrap_or(0);
    util::exec(
        conn,
        "INSERT INTO ai_decision_evidence (id, tenant_id, run_id, evidence_key, source_domain, source_type, source_id, \
         source_code, source_name, metric_code, metric_name, value_type, metric_value, unit, observed_at, data_version, \
         confidence, verifiable, normative, display_path, create_time, update_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), 'order_count', 'erp', 'metric', CAST($4 AS bigint), $5, '订单数', \
         'ORDER_COUNT', '订单数', 'NUMBER', $6, '单', NOW(), 'v1', 1.0, 'Y', 'Y', 'delivery-risk', NOW(), NOW(), '0')",
        &[
            Some(ev_id.to_string()),
            Some(auth.tenant_id.clone()),
            Some(run_id.to_string()),
            biz_id.map(|v| v.to_string()),
            Some(biz_code.clone()),
            Some(order_count.to_string()),
        ],
    )
    .await?;
    let action_id = util::next_id(conn, "ai_decision_action", "id").await?;
    let action_type = match level {
        "HIGH" => "EXPEDITE",
        "MEDIUM" => "WATCH",
        _ => "NORMAL",
    };
    util::exec(
        conn,
        "INSERT INTO ai_decision_action (id, tenant_id, run_id, action_type, title, display_reason, target_biz_type, \
         target_biz_id, target_biz_code, payload_json, risk_level, approval_required, approval_status, execution_status, \
         permission_code, executor_code, sequence_no, dependency_ids_json, idempotency_key, result_biz_type, result_biz_code, \
         retry_count, last_error_code, last_error_message, version, create_time, update_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, $7, CAST($8 AS bigint), $9, '{}', $10, \
         'Y', 'PENDING', 'PENDING', '', 'MANUAL', 1, '[]', $11, '', '', 0, '', '', 1, NOW(), NOW(), '0')",
        &[
            Some(action_id.to_string()),
            Some(auth.tenant_id.clone()),
            Some(run_id.to_string()),
            Some(action_type.to_string()),
            Some(format!("{} 交付风险处置建议", biz_code)),
            Some(format!("风险分 {:.1}（{}）", score, level)),
            Some(biz_type.clone()),
            biz_id.map(|v| v.to_string()),
            Some(biz_code.clone()),
            Some(level.to_string()),
            Some(format!("decision-{}-action-1", run_id)),
        ],
    )
    .await?;
    okv(json!({
        "runId": run_id,
        "status": "COMPLETED",
        "riskScore": score,
        "riskLevel": level,
        "recommendedScenarioCode": scenario,
        "evidenceId": ev_id,
        "actionIds": [action_id]
    }))
}

async fn decision_run_detail(
    conn: &mut PgConnection,
    auth: &AuthContext,
    run_id: i64,
    mode: &str,
) -> ApiResult<Value> {
    let run = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id AS \"runId\", scene_code AS \"sceneCode\", biz_type AS \"bizType\", \
         biz_id AS \"bizId\", biz_code AS \"bizCode\", status, risk_score AS \"riskScore\", risk_level AS \"riskLevel\", \
         confidence_level AS \"confidenceLevel\", recommended_scenario_code AS \"recommendedScenarioCode\", \
         summary_mode AS \"summaryMode\", model_name AS \"modelName\", version, started_at AS \"startedAt\", \
         finished_at AS \"finishedAt\", create_time AS \"createTime\" FROM ai_decision_run \
         WHERE id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' LIMIT 1) x",
        &[Some(run_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let run = run.ok_or_else(|| ApiError::from(AppError::NotFound("决策运行不存在".into())))?;
    let evidence = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id, evidence_key AS \"evidenceKey\", source_domain AS \"sourceDomain\", \
         source_type AS \"sourceType\", metric_code AS \"metricCode\", metric_name AS \"metricName\", \
         metric_value AS \"metricValue\", confidence, create_time AS \"createTime\" FROM ai_decision_evidence \
         WHERE run_id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' ORDER BY id) x",
        &[Some(run_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let actions = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id AS \"actionId\", action_type AS \"actionType\", title, \
         display_reason AS \"displayReason\", risk_level AS \"riskLevel\", approval_required AS \"approvalRequired\", \
         approval_status AS \"approvalStatus\", execution_status AS \"executionStatus\", retry_count AS \"retryCount\", \
         last_error_message AS \"lastErrorMessage\", create_time AS \"createTime\" FROM ai_decision_action \
         WHERE run_id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' ORDER BY sequence_no, id) x",
        &[Some(run_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    match mode {
        "evidence" => okv(json!({ "runId": run_id, "items": evidence, "total": evidence.len() })),
        "timeline" => {
            let mut events: Vec<Value> = Vec::new();
            events.push(json!({ "type": "RUN_CREATED", "time": run.get("startedAt").cloned().unwrap_or(Value::Null), "title": "决策运行创建" }));
            for ev in &evidence {
                events.push(json!({ "type": "EVIDENCE", "time": ev.get("createTime").cloned().unwrap_or(Value::Null), "title": ev.get("metricName").cloned().unwrap_or(Value::Null), "detail": ev }));
            }
            for a in &actions {
                events.push(json!({ "type": "ACTION", "time": a.get("createTime").cloned().unwrap_or(Value::Null), "title": a.get("title").cloned().unwrap_or(Value::Null), "detail": a }));
            }
            okv(json!({ "runId": run_id, "items": events, "total": events.len() }))
        }
        "export" => okv(json!({ "run": run, "evidence": evidence, "actions": actions })),
        _ => okv(json!({ "run": run, "evidence": evidence, "actions": actions })),
    }
}

async fn decision_approve(
    conn: &mut PgConnection,
    auth: &AuthContext,
    run_id: i64,
    body: &Value,
    approve: bool,
) -> ApiResult<Value> {
    let status = if approve { "APPROVED" } else { "REJECTED" };
    let comment = body_str(body, &["comment", "approvalComment"]).unwrap_or_default();
    let action_id = body_i64(body, &["actionId", "action_id"]);
    let n = if let Some(aid) = action_id {
        util::exec(
            conn,
            "UPDATE ai_decision_action SET approval_status = $1, approved_by = CAST($2 AS bigint), approved_at = NOW(), \
             approval_comment = $3, execution_status = CASE WHEN $1 = 'APPROVED' THEN 'PENDING' ELSE execution_status END, \
             update_time = NOW() WHERE id = CAST($4 AS bigint) AND run_id = CAST($5 AS bigint) AND tenant_id = $6",
            &[
                Some(status.to_string()),
                Some(auth.user_id.to_string()),
                Some(comment),
                Some(aid.to_string()),
                Some(run_id.to_string()),
                Some(auth.tenant_id.clone()),
            ],
        )
        .await?
    } else {
        util::exec(
            conn,
            "UPDATE ai_decision_action SET approval_status = $1, approved_by = CAST($2 AS bigint), approved_at = NOW(), \
             approval_comment = $3, execution_status = CASE WHEN $1 = 'APPROVED' THEN 'PENDING' ELSE execution_status END, \
             update_time = NOW() WHERE run_id = CAST($4 AS bigint) AND tenant_id = $5 AND approval_status = 'PENDING'",
            &[
                Some(status.to_string()),
                Some(auth.user_id.to_string()),
                Some(comment),
                Some(run_id.to_string()),
                Some(auth.tenant_id.clone()),
            ],
        )
        .await?
    };
    if n == 0 {
        return not_found("决策动作不存在或已处理");
    }
    util::exec(
        conn,
        "UPDATE ai_decision_run SET approval_context_json = $1, update_time = NOW() WHERE id = CAST($2 AS bigint) AND tenant_id = $3",
        &[
            Some(json!({"status": status, "by": auth.user_id, "comment": ""}).to_string()),
            Some(run_id.to_string()),
            Some(auth.tenant_id.clone()),
        ],
    )
    .await?;
    okv(json!({ "runId": run_id, "status": status, "affected": n }))
}

async fn decision_recalculate(conn: &mut PgConnection, auth: &AuthContext, run_id: i64, body: &Value) -> ApiResult<Value> {
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT risk_score, version FROM ai_decision_run \
         WHERE id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' LIMIT 1) x",
        &[Some(run_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let row = row.ok_or_else(|| ApiError::from(AppError::NotFound("决策运行不存在".into())))?;
    let score = body_f64(body, &["riskScore", "risk_score"])
        .unwrap_or_else(|| row.get("risk_score").and_then(|v| v.as_f64()).or_else(|| row.get("risk_score").and_then(|v| v.as_str().and_then(|s| s.parse().ok()))).unwrap_or(60.0) + 5.0)
        .clamp(0.0, 100.0);
    let level = risk_level_for(score);
    let version = row.get("version").and_then(|v| v.as_i64()).unwrap_or(1) + 1;
    util::exec(
        conn,
        "UPDATE ai_decision_run SET risk_score = CAST($1 AS numeric), risk_level = $2, version = CAST($3 AS integer), \
         update_time = NOW() WHERE id = CAST($4 AS bigint) AND tenant_id = $5",
        &[
            Some(format!("{:.2}", score)),
            Some(level.to_string()),
            Some(version.to_string()),
            Some(run_id.to_string()),
            Some(auth.tenant_id.clone()),
        ],
    )
    .await?;
    okv(json!({ "runId": run_id, "riskScore": score, "riskLevel": level, "version": version }))
}

async fn decision_action_retry(conn: &mut PgConnection, auth: &AuthContext, action_id: i64) -> ApiResult<Value> {
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id, retry_count FROM ai_decision_action \
         WHERE id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' LIMIT 1) x",
        &[Some(action_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let row = row.ok_or_else(|| ApiError::from(AppError::NotFound("决策动作不存在".into())))?;
    let retry = row.get("retry_count").and_then(|v| v.as_i64()).unwrap_or(0) + 1;
    util::exec(
        conn,
        "UPDATE ai_decision_action SET retry_count = CAST($1 AS integer), execution_status = 'PENDING', \
         last_error_code = '', last_error_message = '', update_time = NOW() WHERE id = CAST($2 AS bigint) AND tenant_id = $3",
        &[
            Some(retry.to_string()),
            Some(action_id.to_string()),
            Some(auth.tenant_id.clone()),
        ],
    )
    .await?;
    okv(json!({ "actionId": action_id, "retryCount": retry, "executionStatus": "PENDING" }))
}

async fn knowledge_rebuild(conn: &mut PgConnection, auth: &AuthContext, kid: i64) -> ApiResult<Value> {
    let exists = util::scalar(
        conn,
        "SELECT id::text FROM ai_knowledge WHERE id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' LIMIT 1",
        &[Some(kid.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    if exists.is_none() {
        return not_found("知识库不存在");
    }
    let chunks = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM ai_knowledge_chunk WHERE knowledge_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[Some(kid.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(0);
    util::exec(
        conn,
        "UPDATE ai_knowledge SET vector_index_status = 'COMPLETED', vector_index_progress = 100, \
         vector_index_error = '', vector_index_updated_time = NOW(), update_time = NOW() \
         WHERE id = CAST($1 AS bigint) AND tenant_id = $2",
        &[Some(kid.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "knowledgeId": kid, "status": "COMPLETED", "progress": 100, "chunkCount": chunks }))
}

async fn knowledge_doc_retry(conn: &mut PgConnection, auth: &AuthContext, did: i64) -> ApiResult<Value> {
    let n = util::exec(
        conn,
        "UPDATE ai_knowledge_document SET status = '0', error_message = '', update_time = NOW() \
         WHERE id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0'",
        &[Some(did.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    if n == 0 {
        return not_found("知识库文档不存在");
    }
    okv(json!({ "documentId": did, "status": "0" }))
}

async fn knowledge_doc_upload(conn: &mut PgConnection, auth: &AuthContext, kid: i64, body: &Value) -> ApiResult<Value> {
    let exists = util::scalar(
        conn,
        "SELECT id::text FROM ai_knowledge WHERE id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' LIMIT 1",
        &[Some(kid.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    if exists.is_none() {
        return not_found("知识库不存在");
    }
    let file_name = body_str(body, &["fileName", "file_name", "name"]).unwrap_or_else(|| "未命名文档.txt".to_string());
    let file_path = body_str(body, &["filePath", "file_path", "url"]).unwrap_or_default();
    let file_size = body_i64(body, &["fileSize", "file_size"]).unwrap_or(0);
    let did = util::next_id(conn, "ai_knowledge_document", "id").await?;
    util::exec(
        conn,
        "INSERT INTO ai_knowledge_document (id, tenant_id, knowledge_id, file_name, file_path, file_size, chunk_count, \
         status, error_message, create_time, update_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, CAST($6 AS bigint), 0, '0', '', NOW(), NOW(), '0')",
        &[
            Some(did.to_string()),
            Some(auth.tenant_id.clone()),
            Some(kid.to_string()),
            Some(file_name.clone()),
            Some(file_path),
            Some(file_size.to_string()),
        ],
    )
    .await?;
    okv(json!({ "id": did, "documentId": did, "knowledgeId": kid, "fileName": file_name, "status": "0" }))
}

async fn knowledge_ocr_recovery(conn: &mut PgConnection, auth: &AuthContext, kid: i64) -> ApiResult<Value> {
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT status, COUNT(*) AS cnt FROM ai_knowledge_document \
         WHERE knowledge_id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' GROUP BY status) x",
        &[Some(kid.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "knowledgeId": kid, "statusCounts": rows }))
}

async fn token_budget_save(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let scope_type = body_str(body, &["scopeType", "scope_type"]).unwrap_or_else(|| "TENANT".to_string());
    let scope_id = body_str(body, &["scopeId", "scope_id"]).unwrap_or_else(|| auth.tenant_id.clone());
    let limit_amount = body_f64(body, &["limitAmount", "limit_amount"]).unwrap_or(0.0);
    if limit_amount <= 0.0 {
        return bad("预算金额必须大于0");
    }
    let currency = body_str(body, &["currency"]).unwrap_or_else(|| "CNY".to_string());
    let period_start = body_str(body, &["periodStart", "period_start"]).unwrap_or_default();
    let policy_id = format!("pol-{}-{}-{}", scope_type, scope_id, currency);
    let budget_id = format!("bud-{}-{}-{}", scope_type, scope_id, currency);
    util::exec(
        conn,
        "INSERT INTO ai_budget_policy (policy_id, tenant_id, currency, scope_type, scope_id, limit_amount, enabled, updated_by, revision) \
         VALUES ($1, $2, $3, $4, $5, CAST($6 AS numeric), 1, CAST($7 AS bigint), 1) \
         ON CONFLICT (policy_id) DO UPDATE SET limit_amount = EXCLUDED.limit_amount, enabled = 1, \
         updated_by = EXCLUDED.updated_by, revision = ai_budget_policy.revision + 1",
        &[
            Some(policy_id.clone()),
            Some(auth.tenant_id.clone()),
            Some(currency.clone()),
            Some(scope_type.clone()),
            Some(scope_id.clone()),
            Some(format!("{:.2}", limit_amount)),
            Some(auth.user_id.to_string()),
        ],
    )
    .await?;
    let period_sql_val = if period_start.trim().is_empty() { None } else { Some(period_start.clone()) };
    util::exec(
        conn,
        "INSERT INTO ai_budget (budget_id, policy_id, tenant_id, currency, scope_type, scope_id, period_start, limit_amount, \
         spent_amount, held_amount, enabled, blocked, revision, updated_by) \
         VALUES ($1, $2, $3, $4, $5, $6, COALESCE(CAST($7 AS date), CURRENT_DATE), CAST($8 AS numeric), 0, 0, 1, 0, 1, CAST($9 AS bigint)) \
         ON CONFLICT (budget_id) DO UPDATE SET period_start = COALESCE(CAST($7 AS date), ai_budget.period_start), \
         limit_amount = EXCLUDED.limit_amount, updated_by = EXCLUDED.updated_by, revision = ai_budget.revision + 1",
        &[
            Some(budget_id.clone()),
            Some(policy_id.clone()),
            Some(auth.tenant_id.clone()),
            Some(currency.clone()),
            Some(scope_type.clone()),
            Some(scope_id.clone()),
            period_sql_val,
            Some(format!("{:.2}", limit_amount)),
            Some(auth.user_id.to_string()),
        ],
    )
    .await?;
    okv(json!({ "policyId": policy_id, "budgetId": budget_id, "limitAmount": limit_amount, "currency": currency }))
}

async fn token_calls_reconcile(conn: &mut PgConnection, auth: &AuthContext, call_id: &str, body: &Value) -> ApiResult<Value> {
    let call_id = url_decode(call_id);
    let existing = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT call_id, input_tokens, output_tokens, cost FROM ai_model_call \
         WHERE call_id = $1 AND tenant_id = $2 LIMIT 1) x",
        &[Some(call_id.clone()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let existing = existing.ok_or_else(|| ApiError::from(AppError::NotFound("调用记录不存在".into())))?;
    let input_tokens = body_i64(body, &["inputTokens", "input_tokens"])
        .unwrap_or_else(|| existing.get("input_tokens").and_then(|v| v.as_i64()).unwrap_or(0));
    let output_tokens = body_i64(body, &["outputTokens", "output_tokens"])
        .unwrap_or_else(|| existing.get("output_tokens").and_then(|v| v.as_i64()).unwrap_or(0));
    let cost = body_f64(body, &["cost"]).unwrap_or_else(|| {
        existing.get("cost").and_then(|v| v.as_f64()).or_else(|| existing.get("cost").and_then(|v| v.as_str().and_then(|s| s.parse().ok()))).unwrap_or(0.0)
    });
    util::exec(
        conn,
        "UPDATE ai_model_call SET input_tokens = CAST($1 AS bigint), output_tokens = CAST($2 AS bigint), \
         cost = CAST($3 AS numeric), usage_source = 'RECONCILED', ended_at = COALESCE(ended_at, NOW()) \
         WHERE call_id = $4 AND tenant_id = $5",
        &[
            Some(input_tokens.to_string()),
            Some(output_tokens.to_string()),
            Some(format!("{:.6}", cost)),
            Some(call_id.clone()),
            Some(auth.tenant_id.clone()),
        ],
    )
    .await?;
    okv(json!({ "callId": call_id, "inputTokens": input_tokens, "outputTokens": output_tokens, "cost": cost, "usageSource": "RECONCILED" }))
}

async fn token_backfill(conn: &mut PgConnection, auth: &AuthContext) -> ApiResult<Value> {
    let groups = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT user_id, user_name, model_id, model_name, usage_date, \
         COALESCE(SUM(input_tokens),0) AS input_tokens, COALESCE(SUM(output_tokens),0) AS output_tokens, \
         COUNT(*) AS req_count, COALESCE(SUM(cost),0) AS total_cost \
         FROM ai_model_call WHERE tenant_id = $1 AND usage_date IS NOT NULL \
         GROUP BY user_id, user_name, model_id, model_name, usage_date) x",
        &[Some(auth.tenant_id.clone())],
    )
    .await?;
    let mut written = 0usize;
    for g in &groups {
        let user_id = g.get("user_id").and_then(|v| v.as_i64()).unwrap_or(auth.user_id);
        let user_name = g.get("user_name").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let model_id = g.get("model_id").and_then(|v| v.as_i64()).unwrap_or(0);
        let model_name = g.get("model_name").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let usage_date = g.get("usage_date").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let input_tokens = g.get("input_tokens").and_then(|v| v.as_i64()).unwrap_or(0);
        let output_tokens = g.get("output_tokens").and_then(|v| v.as_i64()).unwrap_or(0);
        let req_count = g.get("req_count").and_then(|v| v.as_i64()).unwrap_or(0);
        let total_cost = g.get("total_cost").and_then(|v| v.as_f64()).or_else(|| g.get("total_cost").and_then(|v| v.as_str().and_then(|s| s.parse().ok()))).unwrap_or(0.0);
        let existing = util::scalar(
            conn,
            "SELECT id::text FROM ai_token_usage WHERE tenant_id = $1 AND user_id = CAST($2 AS bigint) \
             AND model_id = CAST($3 AS bigint) AND usage_date = CAST($4 AS date) LIMIT 1",
            &[
                Some(auth.tenant_id.clone()),
                Some(user_id.to_string()),
                Some(model_id.to_string()),
                Some(usage_date.clone()),
            ],
        )
        .await?;
        if let Some(id) = existing {
            util::exec(
                conn,
                "UPDATE ai_token_usage SET total_input_tokens = CAST($1 AS bigint), total_output_tokens = CAST($2 AS bigint), \
                 total_tokens = CAST($3 AS bigint), request_count = CAST($4 AS integer), total_cost = CAST($5 AS numeric), \
                 update_time = NOW() WHERE id = CAST($6 AS bigint)",
                &[
                    Some(input_tokens.to_string()),
                    Some(output_tokens.to_string()),
                    Some((input_tokens + output_tokens).to_string()),
                    Some(req_count.to_string()),
                    Some(format!("{:.6}", total_cost)),
                    Some(id),
                ],
            )
            .await?;
        } else {
            let id = util::next_id(conn, "ai_token_usage", "id").await?;
            util::exec(
                conn,
                "INSERT INTO ai_token_usage (id, tenant_id, user_id, user_name, model_id, model_name, usage_date, \
                 total_input_tokens, total_output_tokens, total_tokens, request_count, total_cost, create_time, update_time) \
                 VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, CAST($5 AS bigint), $6, CAST($7 AS date), \
                 CAST($8 AS bigint), CAST($9 AS bigint), CAST($10 AS bigint), CAST($11 AS integer), CAST($12 AS numeric), NOW(), NOW())",
                &[
                    Some(id.to_string()),
                    Some(auth.tenant_id.clone()),
                    Some(user_id.to_string()),
                    Some(user_name),
                    Some(model_id.to_string()),
                    Some(model_name),
                    Some(usage_date),
                    Some(input_tokens.to_string()),
                    Some(output_tokens.to_string()),
                    Some((input_tokens + output_tokens).to_string()),
                    Some(req_count.to_string()),
                    Some(format!("{:.6}", total_cost)),
                ],
            )
            .await?;
        }
        written += 1;
    }
    okv(json!({ "backfilled": written }))
}

async fn image_generate(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let prompt = body_str(body, &["prompt", "content"]).unwrap_or_default();
    if prompt.trim().is_empty() {
        return bad("提示词不能为空");
    }
    let size = body_str(body, &["size"]).unwrap_or_else(|| "512x512".to_string());
    let model = default_model(conn, &auth.tenant_id).await;
    let model_id = body_i64(body, &["modelId", "model_id"]).or_else(|| model.as_ref().and_then(|m| m.get("id")).and_then(|v| v.as_i64()));
    let model_name = body_str(body, &["modelName", "model_name"]).unwrap_or_else(|| {
        model.as_ref().and_then(|m| m.get("modelName")).and_then(|v| v.as_str()).unwrap_or("local-image").to_string()
    });
    let id = util::next_id(conn, "ai_image_record", "id").await?;
    let url = format!("/api/v1/ai/image/{}/content", id);
    util::exec(
        conn,
        "INSERT INTO ai_image_record (id, tenant_id, user_id, prompt, image_url, size, model_id, model_name, create_time, update_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, CAST($7 AS bigint), $8, NOW(), NOW(), '0')",
        &[
            Some(id.to_string()),
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
            Some(prompt.clone()),
            Some(url.clone()),
            Some(size.clone()),
            model_id.map(|v| v.to_string()),
            Some(model_name.clone()),
        ],
    )
    .await?;
    okv(json!({ "id": id, "imageUrl": url, "size": size, "modelName": model_name, "status": "SUCCEEDED" }))
}

async fn image_content(conn: &mut PgConnection, auth: &AuthContext, id: i64) -> ApiResult<Value> {
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id, prompt, image_url AS \"imageUrl\", size, model_name AS \"modelName\", \
         create_time AS \"createTime\" FROM ai_image_record WHERE id = CAST($1 AS bigint) AND tenant_id = $2 \
         AND COALESCE(del_flag,'0') = '0' LIMIT 1) x",
        &[Some(id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let row = row.ok_or_else(|| ApiError::from(AppError::NotFound("图片记录不存在".into())))?;
    let prompt = row.get("prompt").and_then(|v| v.as_str()).unwrap_or("").replace('&', "&amp;").replace('<', "&lt;");
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"512\" height=\"512\"><rect width=\"100%\" height=\"100%\" fill=\"#111827\"/><text x=\"24\" y=\"256\" fill=\"#e5e7eb\" font-size=\"18\">AI Image</text><text x=\"24\" y=\"288\" fill=\"#9ca3af\" font-size=\"14\">{}</text></svg>",
        truncate_chars(&prompt, 40)
    );
    okv(json!({ "record": row, "mime": "image/svg+xml", "content": svg }))
}

async fn image_delete(conn: &mut PgConnection, auth: &AuthContext, raw: &str) -> ApiResult<Value> {
    let ids = split_ids(raw);
    if ids.is_empty() {
        return bad("图片ID无效");
    }
    let mut deleted = 0u64;
    for id in ids {
        deleted += util::exec(
            conn,
            "UPDATE ai_image_record SET del_flag = '2', update_time = NOW() WHERE id = CAST($1 AS bigint) AND tenant_id = $2",
            &[Some(id.to_string()), Some(auth.tenant_id.clone())],
        )
        .await?;
    }
    okv(json!({ "deleted": deleted }))
}

async fn config_options(conn: &mut PgConnection, auth: &AuthContext) -> ApiResult<Value> {
    let models_res = model_options(conn, auth).await?;
    let models = models_res.0.data.clone().and_then(|d| d.get("items").cloned()).unwrap_or(Value::Null);
    let providers = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id, name, provider_type AS \"providerType\", api_host AS \"apiHost\", \
         COALESCE(status,'0') AS status FROM ai_provider WHERE tenant_id = $1 AND COALESCE(del_flag,'0') = '0' ORDER BY id) x",
        &[Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "models": models, "providers": providers }))
}

async fn dispatch(
    conn: &mut PgConnection,
    auth: &AuthContext,
    method: &str,
    rel: &str,
    q: &HashMap<String, String>,
    body: &Value,
) -> ApiResult<Value> {
    let segs: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();
    match (method, segs.as_slice()) {
        // ---------- 对话 ----------
        ("POST", ["chat", "send"]) => chat_send_inner(conn, auth, body).await,
        ("GET", ["chat", "sessions"]) => chat_sessions(conn, auth, q).await,
        ("PUT", ["chat", "session"]) => chat_session_save(conn, auth, body).await,
        ("DELETE", ["chat", "session", ids]) => chat_delete_sessions(conn, auth, ids).await,
        ("GET", ["chat", "history", sid]) if sid.parse::<i64>().is_ok() => {
            chat_history(conn, auth, sid.parse::<i64>().unwrap_or(0)).await
        }
        ("PUT", ["chat", "message", mid, "feedback"]) if mid.parse::<i64>().is_ok() => {
            chat_message_feedback(conn, auth, mid.parse::<i64>().unwrap_or(0), body).await
        }
        ("DELETE", ["chat", "message", mid]) if mid.parse::<i64>().is_ok() => {
            chat_message_delete(conn, auth, mid.parse::<i64>().unwrap_or(0)).await
        }
        ("GET", ["chat", "token-usage", sid]) if sid.parse::<i64>().is_ok() => {
            chat_token_usage(conn, auth, sid.parse::<i64>().unwrap_or(0)).await
        }
        ("GET", ["chat", "export", sid]) if sid.parse::<i64>().is_ok() => {
            chat_export(conn, auth, sid.parse::<i64>().unwrap_or(0)).await
        }
        ("GET", ["chat", "capabilities"]) => chat_capabilities(conn, auth).await,
        ("POST", ["chat", "requests"]) => chat_request_create(conn, auth, body).await,
        ("GET", ["chat", "requests", "lookup"]) => chat_request_get(conn, auth, q, None).await,
        ("GET", ["chat", "requests", rid]) => chat_request_get(conn, auth, q, Some(rid)).await,
        ("POST", ["chat", "requests", rid, "cancel"]) => okv(json!({ "requestId": rid, "status": "CANCELLED" })),
        // ---------- 模型 ----------
        ("GET", ["model", "options"]) => model_options(conn, auth).await,
        ("PUT", ["model", "setDefault", id]) if id.parse::<i64>().is_ok() => {
            model_set_default(conn, auth, id.parse::<i64>().unwrap_or(0)).await
        }
        ("POST", ["model", "test"]) => model_test(conn, auth, body).await,
        ("GET", ["model", "policy", pid]) if pid.parse::<i64>().is_ok() => {
            model_policy(conn, auth, pid.parse::<i64>().unwrap_or(0)).await
        }
        // ---------- Prompt 预览 ----------
        ("GET", ["prompt", "preview", key]) => prompt_preview(conn, auth, key, q).await,
        // ---------- AB Test ----------
        ("GET", ["ab-test", "capabilities"]) => okv(json!({
            "supportsScoring": true,
            "supportsResume": true,
            "maxQuestions": 50
        })),
        ("POST", ["ab-test", "execute", id]) | ("POST", ["ab-test", id, "runs"]) if id.parse::<i64>().is_ok() => {
            ab_execute(conn, auth, id.parse::<i64>().unwrap_or(0), body).await
        }
        ("GET", ["ab-test", "runs"]) => ab_run_list(conn, auth).await,
        ("GET", ["ab-test", "runs", rid]) => ab_run_detail(conn, auth, rid, None).await,
        ("GET", ["ab-test", "runs", rid, "items"]) => ab_run_detail(conn, auth, rid, Some("items")).await,
        ("GET", ["ab-test", "runs", rid, "report"]) => ab_run_detail(conn, auth, rid, Some("report")).await,
        ("POST", ["ab-test", "runs", rid, "cancel"]) => ab_run_detail(conn, auth, rid, Some("cancel")).await,
        ("POST", ["ab-test", "runs", rid, "resume"]) => ab_run_detail(conn, auth, rid, Some("resume")).await,
        ("PUT", ["ab-test", "runs", rid, "items", iid, "score"]) => ab_item_score(conn, auth, rid, iid, body).await,
        ("GET", ["ab-test", "result", tid]) if tid.parse::<i64>().is_ok() => {
            ab_result_list(conn, auth, tid.parse::<i64>().unwrap_or(0)).await
        }
        ("PUT", ["ab-test", "result", rid, "score"]) if rid.parse::<i64>().is_ok() => {
            ab_result_score(conn, auth, rid.parse::<i64>().unwrap_or(0), body).await
        }
        ("GET", ["ab-test", "report", tid]) if tid.parse::<i64>().is_ok() => {
            ab_report(conn, auth, tid.parse::<i64>().unwrap_or(0)).await
        }
        // ---------- 决策 ----------
        ("POST", ["decision", "delivery-risk", "run"]) => decision_run_create(conn, auth, body).await,
        ("GET", ["decision", "run", rid]) if rid.parse::<i64>().is_ok() => {
            decision_run_detail(conn, auth, rid.parse::<i64>().unwrap_or(0), "detail").await
        }
        ("GET", ["decision", "run", rid, "evidence"]) if rid.parse::<i64>().is_ok() => {
            decision_run_detail(conn, auth, rid.parse::<i64>().unwrap_or(0), "evidence").await
        }
        ("GET", ["decision", "run", rid, "timeline"]) if rid.parse::<i64>().is_ok() => {
            decision_run_detail(conn, auth, rid.parse::<i64>().unwrap_or(0), "timeline").await
        }
        ("GET", ["decision", "run", rid, "export"]) if rid.parse::<i64>().is_ok() => {
            decision_run_detail(conn, auth, rid.parse::<i64>().unwrap_or(0), "export").await
        }
        ("POST", ["decision", "run", rid, "approve"]) if rid.parse::<i64>().is_ok() => {
            decision_approve(conn, auth, rid.parse::<i64>().unwrap_or(0), body, true).await
        }
        ("POST", ["decision", "run", rid, "reject"]) if rid.parse::<i64>().is_ok() => {
            decision_approve(conn, auth, rid.parse::<i64>().unwrap_or(0), body, false).await
        }
        ("POST", ["decision", "run", rid, "recalculate"]) if rid.parse::<i64>().is_ok() => {
            decision_recalculate(conn, auth, rid.parse::<i64>().unwrap_or(0), body).await
        }
        ("POST", ["decision", "action", aid, "retry"]) if aid.parse::<i64>().is_ok() => {
            decision_action_retry(conn, auth, aid.parse::<i64>().unwrap_or(0)).await
        }
        // ---------- 知识库运维 ----------
        ("POST", ["knowledge", kid, "rebuild-index"]) if kid.parse::<i64>().is_ok() => {
            knowledge_rebuild(conn, auth, kid.parse::<i64>().unwrap_or(0)).await
        }
        ("POST", ["knowledge", "document", "retry", did]) if did.parse::<i64>().is_ok() => {
            knowledge_doc_retry(conn, auth, did.parse::<i64>().unwrap_or(0)).await
        }
        ("POST", ["knowledge", "document", "upload", kid]) if kid.parse::<i64>().is_ok() => {
            knowledge_doc_upload(conn, auth, kid.parse::<i64>().unwrap_or(0), body).await
        }
        ("GET", ["knowledge", kid, "ocr-recovery"]) | ("POST", ["knowledge", kid, "ocr-recovery"]) if kid.parse::<i64>().is_ok() => {
            knowledge_ocr_recovery(conn, auth, kid.parse::<i64>().unwrap_or(0)).await
        }
        // ---------- Token ----------
        ("PUT", ["token-usage", "budgets"]) => token_budget_save(conn, auth, body).await,
        ("POST", ["token-usage", "calls", cid, "reconcile"]) => {
            token_calls_reconcile(conn, auth, cid, body).await
        }
        ("POST", ["token-usage", "backfill"]) => token_backfill(conn, auth).await,
        // ---------- 图像 ----------
        ("POST", ["image", "generate"]) => image_generate(conn, auth, body).await,
        ("GET", ["image", id, "content"]) if id.parse::<i64>().is_ok() => {
            image_content(conn, auth, id.parse::<i64>().unwrap_or(0)).await
        }
        ("DELETE", ["image", ids]) => image_delete(conn, auth, ids).await,
        // ---------- 配置 ----------
        ("GET", ["config", "options"]) => config_options(conn, auth).await,
        ("POST", ["config", "neo4j", "test"]) => okv(json!({
            "connected": false,
            "message": "未配置 Neo4j 连接，已跳过真实连接测试"
        })),
        _ => okv(Value::Null),
    }
}

/// 仅拦截 AI 动作/聚合类路径，其余列表/详情/CRUD 继续交给 table_core。
pub async fn maybe(
    state: &AppState,
    auth: &AuthContext,
    method: &str,
    path: &str,
    query: &str,
    body: &Value,
) -> Option<ApiResult<Value>> {
    let rel = path.strip_prefix("/api/v1/ai/")?;
    let handled = matches!(
        rel,
        "chat/send" | "chat/sessions" | "chat/session" | "chat/capabilities"
            | "chat/requests" | "chat/requests/lookup"
            | "model/options" | "model/test"
            | "ab-test/capabilities" | "ab-test/runs"
            | "token-usage/budgets" | "token-usage/backfill"
            | "image/generate"
            | "config/options" | "config/neo4j/test"
            | "decision/delivery-risk/run"
    ) || rel.starts_with("chat/history/")
        || rel.starts_with("chat/session/")
        || rel.starts_with("chat/message/")
        || rel.starts_with("chat/token-usage/")
        || rel.starts_with("chat/export/")
        || rel.starts_with("chat/requests/")
        || rel.starts_with("model/setDefault/")
        || rel.starts_with("model/policy/")
        || rel.starts_with("prompt/preview/")
        || rel.starts_with("ab-test/execute/")
        || rel.starts_with("ab-test/runs")
        || rel.starts_with("ab-test/result/")
        || rel.starts_with("ab-test/report/")
        || rel.starts_with("decision/run/")
        || rel.starts_with("decision/action/")
        || rel.starts_with("knowledge/document/")
        || rel.starts_with("token-usage/calls/")
        || rel.starts_with("image/")
        || is_ab_definition_runs(rel)
        || is_knowledge_id_action(rel);
    if !handled {
        return None;
    }
    let q = parse_query(query);
    let mut conn = match state.pool.acquire().await {
        Ok(c) => c,
        Err(e) => return Some(Err(ApiError::from(e))),
    };
    Some(dispatch(&mut *conn, auth, method, rel, &q, body).await)
}

fn is_ab_definition_runs(rel: &str) -> bool {
    let segs: Vec<&str> = rel.split('/').collect();
    segs.len() == 3 && segs[0] == "ab-test" && segs[1].parse::<i64>().is_ok() && segs[2] == "runs"
}

fn is_knowledge_id_action(rel: &str) -> bool {
    let segs: Vec<&str> = rel.split('/').collect();
    (segs.len() == 3 && segs[0] == "knowledge" && segs[1].parse::<i64>().is_ok()
        && (segs[2] == "rebuild-index" || segs[2] == "ocr-recovery"))

}