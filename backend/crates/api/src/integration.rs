use std::collections::HashMap;

use axum::extract::{Query, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use hede_ERP_common::i18n::{t, Locale};
use hede_ERP_common::{ApiEnvelope, AppError};
use hede_ERP_infra::repositories::integration as repo;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::routes::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/webhooks", get(list_webhooks).post(create_webhook))
        .route("/webhooks/deliveries", get(list_deliveries))
        .route("/iot/telemetry", get(list_telemetry).post(ingest_telemetry))
        .route("/iot/bridge", get(iot_bridge))
        .route(
            "/ai/knowledge/documents",
            get(list_knowledge).post(create_knowledge),
        )
        .route("/ai/knowledge/search", get(search_knowledge))
        .route("/ai/chat", post(chat))
        .route("/mcp/tools", get(list_mcp_tools).post(create_mcp_tool))
        .route("/mcp/rpc", post(mcp_rpc))
        .layer(middleware::from_fn(require_api_key))
}

async fn require_api_key(req: Request, next: Next) -> Response {
    if let Ok(expected) = std::env::var("HEDE_ERP_API_KEY") {
        let expected = expected.trim();
        if !expected.is_empty() {
            let provided = req
                .headers()
                .get("x-api-key")
                .and_then(|value| value.to_str().ok());
            if provided != Some(expected) {
                return (
                    StatusCode::UNAUTHORIZED,
                    Json(ApiEnvelope::<()>::err("invalid or missing x-api-key")),
                )
                    .into_response();
            }
        }
    }
    next.run(req).await
}

/// Webhook 目标地址 SSRF 防护：只允许 http/https 公网地址；回环/私网/链路本地默认拒绝，
/// 可用 HEDE_ERP_WEBHOOK_ALLOW_PRIVATE=true 在可信内网放开。
pub(crate) fn webhook_url_allowed(url: &str) -> bool {
    if std::env::var("HEDE_ERP_WEBHOOK_ALLOW_PRIVATE").as_deref() == Ok("true") {
        return true;
    }
    let lower = url.trim().to_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("http://") {
        r
    } else if let Some(r) = lower.strip_prefix("https://") {
        r
    } else {
        return false;
    };
    let host = rest
        .split('/')
        .next()
        .unwrap_or("")
        .rsplit('@')
        .next()
        .unwrap_or("")
        .trim_start_matches('[')
        .split(']')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("");
    if host.is_empty()
        || host == "localhost"
        || host == "::1"
        || host == "0.0.0.0"
        || host.ends_with(".local")
        || host.ends_with(".internal")
    {
        return false;
    }
    let parts: Vec<&str> = host.split('.').collect();
    if parts.len() == 4 && parts.iter().all(|p| p.parse::<u8>().is_ok()) {
        let a: u8 = parts[0].parse().unwrap_or(0);
        let b: u8 = parts[1].parse().unwrap_or(0);
        if a == 10
            || a == 127
            || a == 0
            || (a == 192 && b == 168)
            || (a == 172 && (16..=31).contains(&b))
            || (a == 169 && b == 254)
        {
            return false;
        }
    }
    true
}

async fn create_webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
    Json(payload): Json<repo::WebhookCreate>,
) -> Result<(StatusCode, Json<ApiEnvelope<repo::WebhookSubscription>>), ApiError> {
    let loc = locale::resolve(&headers, params.get("lang").map(String::as_str));
    if !webhook_url_allowed(&payload.target_url) {
        return Err(ApiError::from(AppError::BadRequest(
            t(loc, "integration.url_blocked").to_string(),
        )));
    }
    let item = repo::create_webhook(&state.pool, payload, loc).await?;
    Ok((StatusCode::CREATED, Json(ApiEnvelope::ok(item))))
}

async fn list_webhooks(
    State(state): State<AppState>,
) -> ApiResult<Vec<repo::WebhookSubscription>> {
    let items = repo::list_webhooks(&state.pool).await?;
    Ok(Json(ApiEnvelope::ok(items)))
}

#[derive(Debug, Deserialize)]
struct DeliveryQuery {
    limit: Option<i64>,
}

async fn list_deliveries(
    State(state): State<AppState>,
    Query(query): Query<DeliveryQuery>,
) -> ApiResult<Vec<repo::WebhookDelivery>> {
    let items = repo::list_deliveries(&state.pool, query.limit.unwrap_or(50)).await?;
    Ok(Json(ApiEnvelope::ok(items)))
}

async fn ingest_telemetry(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
    Json(payload): Json<repo::IotIngest>,
) -> Result<(StatusCode, Json<ApiEnvelope<repo::IotTelemetry>>), ApiError> {
    let loc = locale::resolve(&headers, params.get("lang").map(String::as_str));
    let item = repo::insert_telemetry(&state.pool, payload, "HTTP", loc).await?;
    let _ = repo::enqueue_event(
        &state.pool,
        "iot.telemetry.received",
        json!({
            "id": item.id,
            "deviceCode": &item.device_code,
            "metric": &item.metric,
            "value": item.value,
        }),
    )
    .await;
    Ok((StatusCode::CREATED, Json(ApiEnvelope::ok(item))))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TelemetryQuery {
    device_code: Option<String>,
    limit: Option<i64>,
}

async fn list_telemetry(
    State(state): State<AppState>,
    Query(query): Query<TelemetryQuery>,
) -> ApiResult<Vec<repo::IotTelemetry>> {
    let items = repo::list_telemetry(
        &state.pool,
        query.device_code.as_deref(),
        query.limit.unwrap_or(100),
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(items)))
}

async fn iot_bridge() -> Json<ApiEnvelope<Value>> {
    let enabled = std::env::var("MQTT_ENABLED")
        .map(|value| matches!(value.as_str(), "1" | "true" | "TRUE"))
        .unwrap_or(false);
    Json(ApiEnvelope::ok(json!({
        "mqttEnabled": enabled,
        "brokerUrl": std::env::var("MQTT_BROKER_URL").unwrap_or_else(|_| "tcp://127.0.0.1:18883".to_string()),
        "topic": std::env::var("MQTT_TOPIC").unwrap_or_else(|_| "hede_ERP/iot/#".to_string()),
        "httpIngest": "/api/v1/integration/iot/telemetry",
    })))
}

async fn create_knowledge(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
    Json(payload): Json<repo::KnowledgeCreate>,
) -> Result<(StatusCode, Json<ApiEnvelope<repo::KnowledgeDocument>>), ApiError> {
    let loc = locale::resolve(&headers, params.get("lang").map(String::as_str));
    let item = repo::create_knowledge(&state.pool, payload, loc).await?;
    Ok((StatusCode::CREATED, Json(ApiEnvelope::ok(item))))
}

#[derive(Debug, Deserialize)]
struct KnowledgeQuery {
    keyword: Option<String>,
}

async fn list_knowledge(
    State(state): State<AppState>,
    Query(query): Query<KnowledgeQuery>,
) -> ApiResult<Vec<repo::KnowledgeDocument>> {
    let items = repo::list_knowledge(&state.pool, query.keyword.as_deref()).await?;
    Ok(Json(ApiEnvelope::ok(items)))
}

#[derive(Debug, Deserialize)]
struct SearchQuery {
    q: Option<String>,
    keyword: Option<String>,
    limit: Option<i64>,
}

async fn search_knowledge(
    State(state): State<AppState>,
    Query(query): Query<SearchQuery>,
) -> ApiResult<Vec<repo::KnowledgeDocument>> {
    let q = query.q.or(query.keyword).unwrap_or_default();
    let items = repo::search_knowledge(&state.pool, &q, query.limit.unwrap_or(5)).await?;
    Ok(Json(ApiEnvelope::ok(items)))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChatRequest {
    message: String,
    system_prompt: Option<String>,
}

pub(crate) enum LlmError {
    NotConfigured,
    Call(String),
    Http(u16, String),
    Parse(String),
}

pub(crate) fn llm_configured() -> bool {
    let base = std::env::var("LLM_BASE_URL").unwrap_or_default();
    let key = std::env::var("LLM_API_KEY").unwrap_or_default();
    !base.trim().is_empty() && !key.trim().is_empty()
}

/// 供 AI Agent 等模块复用的 OpenAI 兼容对话调用。
pub(crate) async fn llm_complete(system_prompt: &str, user_message: &str) -> Result<(String, String), LlmError> {
    let base = std::env::var("LLM_BASE_URL").unwrap_or_default();
    let key = std::env::var("LLM_API_KEY").unwrap_or_default();
    let model = std::env::var("LLM_MODEL").unwrap_or_else(|_| "deepseek-chat".to_string());
    if base.trim().is_empty() || key.trim().is_empty() {
        return Err(LlmError::NotConfigured);
    }
    let url = format!("{}/chat/completions", base.trim().trim_end_matches('/'));
    let client = reqwest::Client::new();
    let response = client
        .post(&url)
        .bearer_auth(key.trim())
        .json(&json!({
            "model": model,
            "messages": [
                {"role": "system", "content": system_prompt},
                {"role": "user", "content": user_message},
            ],
            "stream": false,
        }))
        .send()
        .await
        .map_err(|err| LlmError::Call(err.to_string()))?;
    if !response.status().is_success() {
        let status = response.status().as_u16();
        let text = response.text().await.unwrap_or_default();
        return Err(LlmError::Http(status, text));
    }
    let body: Value = response
        .json()
        .await
        .map_err(|err| LlmError::Parse(err.to_string()))?;
    let answer = body["choices"][0]["message"]["content"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    Ok((answer, model))
}

async fn chat(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
    Json(payload): Json<ChatRequest>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, params.get("lang").map(String::as_str));
    let message = payload.message.trim().to_string();
    if message.is_empty() {
        return Err(AppError::BadRequest(t(loc, "integration.msg_required").to_string()).into());
    }

    let mut docs = repo::search_knowledge(&state.pool, &message, 3)
        .await
        .unwrap_or_default();
    if docs.is_empty() {
        docs = repo::list_knowledge(&state.pool, None)
            .await
            .unwrap_or_default()
            .into_iter()
            .take(3)
            .collect();
    }

    let model = std::env::var("LLM_MODEL").unwrap_or_else(|_| "deepseek-chat".to_string());
    if !llm_configured() {
        return Err(AppError::Unavailable(t(loc, "integration.llm_not_configured").to_string()).into());
    }

    let context = docs
        .iter()
        .map(|doc| format!("[{}] {}", doc.title, doc.content))
        .collect::<Vec<_>>()
        .join("\n");
    let base_prompt = payload
        .system_prompt
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| t(loc, "integration.default_prompt"));
    let system = format!(
        "{base_prompt}\n{}",
        if context.is_empty() {
            t(loc, "integration.no_knowledge").to_string()
        } else {
            context
        }
    );

    let (answer, used_model) = match llm_complete(&system, &message).await {
        Ok(result) => result,
        Err(LlmError::NotConfigured) => {
            return Err(AppError::Unavailable(t(loc, "integration.llm_not_configured").to_string()).into());
        }
        Err(LlmError::Call(detail)) => {
            return Err(AppError::Unavailable(format!("{}: {detail}", t(loc, "integration.llm_call_failed"))).into());
        }
        Err(LlmError::Http(status, text)) => {
            return Err(AppError::Unavailable(format!("{} {status}: {text}", t(loc, "integration.llm_http_error"))).into());
        }
        Err(LlmError::Parse(detail)) => {
            return Err(AppError::Unavailable(format!("{}: {detail}", t(loc, "integration.llm_parse_failed"))).into());
        }
    };
    let references: Vec<Value> = docs
        .iter()
        .map(|doc| json!({"id": doc.id, "title": doc.title}))
        .collect();

    Ok(Json(ApiEnvelope::ok(json!({
        "answer": answer,
        "model": if used_model.is_empty() { model } else { used_model },
        "references": references,
    }))))
}

async fn list_mcp_tools(State(state): State<AppState>) -> ApiResult<Vec<repo::McpTool>> {
    let items = repo::list_mcp_tools(&state.pool).await?;
    Ok(Json(ApiEnvelope::ok(items)))
}

async fn create_mcp_tool(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
    Json(payload): Json<repo::McpToolCreate>,
) -> Result<(StatusCode, Json<ApiEnvelope<repo::McpTool>>), ApiError> {
    let loc: Locale = locale::resolve(&headers, params.get("lang").map(String::as_str));
    let item = repo::create_mcp_tool(&state.pool, payload, loc).await?;
    Ok((StatusCode::CREATED, Json(ApiEnvelope::ok(item))))
}

async fn mcp_rpc(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(qparams): Query<HashMap<String, String>>,
    Json(body): Json<Value>,
) -> Json<Value> {
    let loc = locale::resolve(&headers, qparams.get("lang").map(String::as_str));
    let id = body.get("id").cloned().unwrap_or(Value::Null);
    let method = body.get("method").and_then(Value::as_str).unwrap_or("");
    let params = body.get("params").cloned().unwrap_or_else(|| json!({}));

    let outcome: Result<Value, (i64, String)> = match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2024-11-05",
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "hede_ERP", "version": "0.1.0"},
        })),
        "notifications/initialized" | "ping" => Ok(json!({})),
        "tools/list" => match repo::list_mcp_tools(&state.pool).await {
            Ok(tools) => Ok(json!({
                "tools": tools
                    .into_iter()
                    .filter(|tool| tool.enabled)
                    .map(|tool| json!({
                        "name": tool.name,
                        "description": tool.description,
                        "inputSchema": tool.input_schema.unwrap_or_else(|| json!({"type": "object"})),
                    }))
                    .collect::<Vec<_>>()
            })),
            Err(err) => Err((-32603, err.to_string())),
        },
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let arguments = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match repo::get_mcp_tool(&state.pool, name).await {
                Ok(Some(tool)) => match tool.endpoint {
                    Some(endpoint) => {
                        call_mcp_tool(&endpoint, &arguments).await.map_err(|err| (-32603, err))
                    }
                    None => Err((-32602, t(loc, "integration.tool_endpoint_missing").to_string())),
                },
                Ok(None) => Err((-32602, format!("{}: {name}", t(loc, "integration.tool_not_found")))),
                Err(err) => Err((-32603, err.to_string())),
            }
        }
        other => Err((-32601, format!("Method not found: {other}"))),
    };

    match outcome {
        Ok(result) => Json(json!({"jsonrpc": "2.0", "id": id, "result": result})),
        Err((code, message)) => {
            Json(json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}))
        }
    }
}

async fn call_mcp_tool(endpoint: &str, arguments: &Value) -> Result<Value, String> {
    let base = std::env::var("HEDE_ERP_SELF_BASE_URL")
        .unwrap_or_else(|_| "http://127.0.0.1:8082".to_string());
    let url = format!("{}{}", base.trim_end_matches('/'), endpoint);
    let client = reqwest::Client::new();
    let args = if arguments.is_object() {
        arguments.clone()
    } else {
        json!({})
    };

    let mut request = if endpoint.contains("telemetry") {
        client.post(&url).json(&args)
    } else {
        client.get(&url).query(&args)
    };
    if let Ok(key) = std::env::var("HEDE_ERP_API_KEY") {
        if !key.trim().is_empty() {
            request = request.header("x-api-key", key.trim());
        }
    }

    let response = request.send().await.map_err(|err| err.to_string())?;
    let ok = response.status().is_success();
    let text = response.text().await.map_err(|err| err.to_string())?;
    Ok(json!({
        "content": [{"type": "text", "text": text}],
        "isError": !ok,
    }))
}
