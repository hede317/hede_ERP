use chrono::{DateTime, Utc};
use hede_ERP_common::i18n::{t, Locale};
use hede_ERP_common::AppError;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgPool;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct WebhookSubscription {
    pub id: i64,
    pub name: String,
    pub target_url: String,
    pub event_types: Vec<String>,
    pub enabled: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebhookCreate {
    pub name: String,
    pub target_url: String,
    pub event_types: Option<Vec<String>>,
    pub enabled: Option<bool>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct WebhookDelivery {
    pub id: i64,
    pub subscription_id: i64,
    pub event_type: String,
    pub payload: Value,
    pub status: String,
    pub attempts: i32,
    pub last_error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub delivered_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct PendingDelivery {
    pub id: i64,
    pub target_url: String,
    pub event_type: String,
    pub payload: Value,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct IotTelemetry {
    pub id: i64,
    pub tenant_id: String,
    pub device_code: String,
    pub metric: String,
    pub value: Option<Decimal>,
    pub payload: Option<Value>,
    pub source: String,
    pub received_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IotIngest {
    pub device_code: String,
    pub metric: Option<String>,
    pub value: Option<Decimal>,
    pub payload: Option<Value>,
    pub tenant_id: Option<String>,
    pub source: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeDocument {
    pub id: i64,
    pub tenant_id: String,
    pub title: String,
    pub content: String,
    pub source_uri: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeCreate {
    pub title: String,
    pub content: String,
    pub source_uri: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct McpTool {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub endpoint: Option<String>,
    pub input_schema: Option<Value>,
    pub enabled: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpToolCreate {
    pub name: String,
    pub description: Option<String>,
    pub endpoint: Option<String>,
    pub input_schema: Option<Value>,
    pub enabled: Option<bool>,
}

pub async fn create_webhook(
    pool: &PgPool,
    input: WebhookCreate,
    locale: Locale,
) -> Result<WebhookSubscription, AppError> {
    let name = input.name.trim();
    let target_url = input.target_url.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest(t(locale, "integration.webhook_name_required").to_string()));
    }
    if !(target_url.starts_with("http://") || target_url.starts_with("https://")) {
        return Err(AppError::BadRequest(t(locale, "integration.webhook_url_scheme").to_string()));
    }
    let event_types = input.event_types.unwrap_or_default();
    let enabled = input.enabled.unwrap_or(true);
    let row = sqlx::query_as::<_, WebhookSubscription>(
        "INSERT INTO int_webhook_subscription (name, target_url, event_types, enabled) \
         VALUES ($1, $2, $3, $4) \
         RETURNING id, name, target_url, event_types, enabled, created_at",
    )
    .bind(name)
    .bind(target_url)
    .bind(&event_types)
    .bind(enabled)
    .fetch_one(pool)
    .await?;
    Ok(row)
}

pub async fn list_webhooks(pool: &PgPool) -> Result<Vec<WebhookSubscription>, sqlx::Error> {
    sqlx::query_as::<_, WebhookSubscription>(
        "SELECT id, name, target_url, event_types, enabled, created_at \
         FROM int_webhook_subscription ORDER BY id DESC",
    )
    .fetch_all(pool)
    .await
}

pub async fn enqueue_event(
    pool: &PgPool,
    event_type: &str,
    payload: Value,
) -> Result<u64, sqlx::Error> {
    let done = sqlx::query(
        "INSERT INTO int_webhook_delivery (subscription_id, event_type, payload) \
         SELECT id, $1, $2 FROM int_webhook_subscription \
         WHERE enabled AND (cardinality(event_types) = 0 OR $1 = ANY(event_types))",
    )
    .bind(event_type)
    .bind(payload)
    .execute(pool)
    .await?;
    Ok(done.rows_affected())
}

pub async fn list_deliveries(
    pool: &PgPool,
    limit: i64,
) -> Result<Vec<WebhookDelivery>, sqlx::Error> {
    sqlx::query_as::<_, WebhookDelivery>(
        "SELECT id, subscription_id, event_type, payload, status, attempts, last_error, \
         created_at, delivered_at FROM int_webhook_delivery ORDER BY id DESC LIMIT $1",
    )
    .bind(limit.clamp(1, 200))
    .fetch_all(pool)
    .await
}

pub async fn pending_deliveries(
    pool: &PgPool,
    limit: i64,
) -> Result<Vec<PendingDelivery>, sqlx::Error> {
    sqlx::query_as::<_, PendingDelivery>(
        "SELECT d.id, s.target_url, d.event_type, d.payload \
         FROM int_webhook_delivery d \
         JOIN int_webhook_subscription s ON s.id = d.subscription_id \
         WHERE d.status = 'PENDING' AND s.enabled \
         ORDER BY d.id LIMIT $1",
    )
    .bind(limit.clamp(1, 100))
    .fetch_all(pool)
    .await
}

pub async fn mark_delivery(
    pool: &PgPool,
    id: i64,
    delivered: bool,
    error: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE int_webhook_delivery SET \
         status = CASE WHEN $2 THEN 'DELIVERED' ELSE 'FAILED' END, \
         attempts = attempts + 1, \
         last_error = $3, \
         delivered_at = CASE WHEN $2 THEN now() ELSE delivered_at END \
         WHERE id = $1",
    )
    .bind(id)
    .bind(delivered)
    .bind(error)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn insert_telemetry(
    pool: &PgPool,
    input: IotIngest,
    default_source: &str,
    locale: Locale,
) -> Result<IotTelemetry, AppError> {
    let device_code = input.device_code.trim();
    if device_code.is_empty() {
        return Err(AppError::BadRequest(t(locale, "integration.device_code_required").to_string()));
    }
    let tenant_id = input.tenant_id.unwrap_or_else(|| "000000".to_string());
    let metric = input
        .metric
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "value".to_string());
    let source = input
        .source
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| default_source.to_string());

    let row = sqlx::query_as::<_, IotTelemetry>(
        "INSERT INTO int_iot_telemetry (tenant_id, device_code, metric, value, payload, source) \
         VALUES ($1, $2, $3, $4, $5, $6) \
         RETURNING id, tenant_id, device_code, metric, value, payload, source, received_at",
    )
    .bind(tenant_id)
    .bind(device_code)
    .bind(metric)
    .bind(input.value)
    .bind(input.payload)
    .bind(source)
    .fetch_one(pool)
    .await?;
    Ok(row)
}

pub async fn list_telemetry(
    pool: &PgPool,
    device_code: Option<&str>,
    limit: i64,
) -> Result<Vec<IotTelemetry>, sqlx::Error> {
    sqlx::query_as::<_, IotTelemetry>(
        "SELECT id, tenant_id, device_code, metric, value, payload, source, received_at \
         FROM int_iot_telemetry \
         WHERE ($1::text IS NULL OR device_code = $1) \
         ORDER BY id DESC LIMIT $2",
    )
    .bind(device_code)
    .bind(limit.clamp(1, 500))
    .fetch_all(pool)
    .await
}

pub async fn create_knowledge(
    pool: &PgPool,
    input: KnowledgeCreate,
    locale: Locale,
) -> Result<KnowledgeDocument, AppError> {
    let title = input.title.trim();
    let content = input.content.trim();
    if title.is_empty() || content.is_empty() {
        return Err(AppError::BadRequest(t(locale, "integration.knowledge_required").to_string()));
    }
    let row = sqlx::query_as::<_, KnowledgeDocument>(
        "INSERT INTO int_knowledge_document (title, content, source_uri) \
         VALUES ($1, $2, $3) \
         RETURNING id, tenant_id, title, content, source_uri, created_at",
    )
    .bind(title)
    .bind(content)
    .bind(&input.source_uri)
    .fetch_one(pool)
    .await?;
    Ok(row)
}

pub async fn list_knowledge(
    pool: &PgPool,
    keyword: Option<&str>,
) -> Result<Vec<KnowledgeDocument>, sqlx::Error> {
    sqlx::query_as::<_, KnowledgeDocument>(
        "SELECT id, tenant_id, title, content, source_uri, created_at \
         FROM int_knowledge_document \
         WHERE ($1::text IS NULL OR title ILIKE '%' || $1 || '%' OR content ILIKE '%' || $1 || '%') \
         ORDER BY id DESC LIMIT 200",
    )
    .bind(keyword)
    .fetch_all(pool)
    .await
}

pub async fn search_knowledge(
    pool: &PgPool,
    query: &str,
    limit: i64,
) -> Result<Vec<KnowledgeDocument>, sqlx::Error> {
    let q = query.trim();
    sqlx::query_as::<_, KnowledgeDocument>(
        "SELECT id, tenant_id, title, content, source_uri, created_at \
         FROM int_knowledge_document \
         WHERE $1 = '' OR title ILIKE '%' || $1 || '%' OR content ILIKE '%' || $1 || '%' \
         ORDER BY id DESC LIMIT $2",
    )
    .bind(q)
    .bind(limit.clamp(1, 20))
    .fetch_all(pool)
    .await
}

pub async fn create_mcp_tool(
    pool: &PgPool,
    input: McpToolCreate,
    locale: Locale,
) -> Result<McpTool, AppError> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest(t(locale, "integration.tool_name_required").to_string()));
    }
    let result = sqlx::query_as::<_, McpTool>(
        "INSERT INTO int_mcp_tool (name, description, endpoint, input_schema, enabled) \
         VALUES ($1, $2, $3, $4, $5) \
         RETURNING id, name, description, endpoint, input_schema, enabled, created_at",
    )
    .bind(name)
    .bind(&input.description)
    .bind(&input.endpoint)
    .bind(&input.input_schema)
    .bind(input.enabled.unwrap_or(true))
    .fetch_one(pool)
    .await;
    match result {
        Ok(row) => Ok(row),
        Err(sqlx::Error::Database(db)) if db.code().as_deref() == Some("23505") => {
            Err(AppError::BadRequest(t(locale, "integration.tool_exists").to_string()))
        }
        Err(err) => Err(err.into()),
    }
}

pub async fn list_mcp_tools(pool: &PgPool) -> Result<Vec<McpTool>, sqlx::Error> {
    sqlx::query_as::<_, McpTool>(
        "SELECT id, name, description, endpoint, input_schema, enabled, created_at \
         FROM int_mcp_tool ORDER BY id",
    )
    .fetch_all(pool)
    .await
}

pub async fn get_mcp_tool(pool: &PgPool, name: &str) -> Result<Option<McpTool>, sqlx::Error> {
    sqlx::query_as::<_, McpTool>(
        "SELECT id, name, description, endpoint, input_schema, enabled, created_at \
         FROM int_mcp_tool WHERE name = $1",
    )
    .bind(name)
    .fetch_optional(pool)
    .await
}
