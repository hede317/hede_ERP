//! Day 11：IoT 平台 / AI 分段与向量检索与 Agent / IM 群聊与长轮询实时推送 /
//! 支付渠道与退款对账 / 园区站点 / 报表模板与设计器 / 事件队列（RocketMQ 轻量替代）/ 安全部署自检。

use std::collections::{HashMap, HashSet, VecDeque};
use std::convert::Infallible;
use std::sync::OnceLock;
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::Json;
use futures_util::{stream, StreamExt};
use hede_ERP_common::i18n::t;
use hede_ERP_common::ApiEnvelope;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::broadcast;

use crate::bill_api;
use crate::error::ApiResult;
use crate::locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;

use super::bill::{Action, BillSpec, Effect, Field, Kind};
use super::util::{self, ListQuery};

fn text_of(body: &Value, key: &str) -> Option<String> {
    let camel_key = super::bill::camel(key);
    match body.get(&camel_key).or_else(|| body.get(key)) {
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        Some(Value::Number(number)) => Some(number.to_string()),
        _ => None,
    }
}

fn i64_of(body: &Value, key: &str) -> Option<i64> {
    text_of(body, key).and_then(|v| v.parse::<i64>().ok())
}

fn f64_of(body: &Value, key: &str) -> Option<f64> {
    text_of(body, key).and_then(|v| v.parse::<f64>().ok())
}

fn bool_of(body: &Value, key: &str) -> Option<bool> {
    let camel_key = super::bill::camel(key);
    match body.get(&camel_key).or_else(|| body.get(key)) {
        Some(Value::Bool(value)) => Some(*value),
        Some(Value::String(text)) => match text.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" => Some(true),
            "false" | "0" | "no" => Some(false),
            _ => None,
        },
        Some(Value::Number(number)) => number.as_i64().map(|v| v != 0),
        _ => None,
    }
}

fn params_text(params: &HashMap<String, String>, key: &str) -> Option<String> {
    params.get(key).map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn fnum(value: Option<&Value>) -> f64 {
    match value {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => s.trim().parse::<f64>().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

// ==================== IoT：物模型 / 告警规则 / 告警记录 / 固件 / 视频通道 ====================

static IOT_MODEL_FIELDS: &[Field] = &[
    Field { col: "product_key", kind: Kind::Text, required: true },
    Field { col: "model_name", kind: Kind::Text, required: false },
    Field { col: "model_version", kind: Kind::Text, required: false },
    Field { col: "properties_json", kind: Kind::Text, required: false },
    Field { col: "services_json", kind: Kind::Text, required: false },
    Field { col: "events_json", kind: Kind::Text, required: false },
];
static IOT_MODEL: BillSpec = BillSpec {
    table: "ext_iot_product_model",
    pk: "model_id",
    no_col: "",
    no_letter: "IOTM",
    status_col: "status",
    initial_status: "ACTIVE",
    editable: &["ACTIVE"],
    select: "model_id, product_key, model_name, model_version, properties_json, services_json, events_json, status, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR product_key ILIKE '%' || $1 || '%' OR COALESCE(model_name, '') ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: IOT_MODEL_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};

static IOT_RULE_FIELDS: &[Field] = &[
    Field { col: "rule_name", kind: Kind::Text, required: true },
    Field { col: "product_key", kind: Kind::Text, required: false },
    Field { col: "metric", kind: Kind::Text, required: true },
    Field { col: "operator", kind: Kind::Text, required: true },
    Field { col: "threshold", kind: Kind::Num, required: true },
    Field { col: "level", kind: Kind::Text, required: false },
    Field { col: "notify_channel", kind: Kind::Text, required: false },
    Field { col: "enabled", kind: Kind::Int, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static IOT_RULE: BillSpec = BillSpec {
    table: "ext_iot_alert_rule",
    pk: "rule_id",
    no_col: "",
    no_letter: "IOTR",
    status_col: "status",
    initial_status: "ACTIVE",
    editable: &["ACTIVE"],
    select: "rule_id, rule_name, product_key, metric, operator, threshold, level, notify_channel, enabled, status, remark, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR rule_name ILIKE '%' || $1 || '%' OR COALESCE(product_key, '') ILIKE '%' || $1 || '%' OR metric ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: IOT_RULE_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};

static IOT_FIRMWARE_FIELDS: &[Field] = &[
    Field { col: "firmware_name", kind: Kind::Text, required: true },
    Field { col: "version", kind: Kind::Text, required: true },
    Field { col: "product_key", kind: Kind::Text, required: false },
    Field { col: "file_url", kind: Kind::Text, required: false },
    Field { col: "file_size", kind: Kind::Int, required: false },
    Field { col: "checksum", kind: Kind::Text, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static IOT_FIRMWARE_ACTIONS: &[Action] = &[Action { name: "release", from: &["DRAFT"], to: "RELEASED", effect: Effect::None, stamp_now: &["released_at"] }];
static IOT_FIRMWARE: BillSpec = BillSpec {
    table: "ext_iot_firmware",
    pk: "firmware_id",
    no_col: "",
    no_letter: "IOTF",
    status_col: "status",
    initial_status: "DRAFT",
    editable: &["DRAFT"],
    select: "firmware_id, firmware_name, version, product_key, file_url, file_size, checksum, status, released_at, remark, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR firmware_name ILIKE '%' || $1 || '%' OR version ILIKE '%' || $1 || '%' OR COALESCE(product_key, '') ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: IOT_FIRMWARE_FIELDS,
    lines: None,
    sums: &[],
    actions: IOT_FIRMWARE_ACTIONS,
};

static IOT_VIDEO_FIELDS: &[Field] = &[
    Field { col: "channel_name", kind: Kind::Text, required: true },
    Field { col: "device_code", kind: Kind::Text, required: false },
    Field { col: "stream_url", kind: Kind::Text, required: false },
    Field { col: "protocol", kind: Kind::Text, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static IOT_VIDEO: BillSpec = BillSpec {
    table: "ext_iot_video_channel",
    pk: "channel_id",
    no_col: "",
    no_letter: "IOTV",
    status_col: "status",
    initial_status: "OFFLINE",
    editable: &["OFFLINE", "ONLINE"],
    select: "channel_id, channel_name, device_code, stream_url, protocol, status, remark, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR channel_name ILIKE '%' || $1 || '%' OR COALESCE(device_code, '') ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: IOT_VIDEO_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};

bill_api!(IOT_MODEL, iot_model_list, iot_model_get, iot_model_create, iot_model_update, iot_model_remove, iot_model_action);
bill_api!(IOT_RULE, iot_rule_list, iot_rule_get, iot_rule_create, iot_rule_update, iot_rule_remove, iot_rule_action);
bill_api!(IOT_FIRMWARE, iot_fw_list, iot_fw_get, iot_fw_create, iot_fw_update, iot_fw_remove, iot_fw_action);
bill_api!(IOT_VIDEO, iot_video_list, iot_video_get, iot_video_create, iot_video_update, iot_video_remove, iot_video_action);

pub async fn iot_rule_evaluate(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(rule_id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let value = f64_of(&body, "metric_value").ok_or_else(|| util::bad(locale, "bill.required"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(rule) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT rule_id, rule_name, metric, operator, threshold, level, enabled, status \
         FROM ext_iot_alert_rule WHERE rule_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
        &[util::opt(rule_id), util::opt(&auth.tenant_id)],
    )
    .await?
    else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    let operator = rule.get("operator").and_then(Value::as_str).unwrap_or(">");
    let threshold = fnum(rule.get("threshold"));
    let triggered = match operator {
        ">" => value > threshold,
        ">=" => value >= threshold,
        "<" => value < threshold,
        "<=" => value <= threshold,
        "==" => (value - threshold).abs() < 1e-9,
        "!=" => (value - threshold).abs() >= 1e-9,
        _ => false,
    };
    let enabled = rule.get("enabled").and_then(util::value_as_i64).unwrap_or(1) != 0;
    if !(triggered && enabled) {
        tx.commit().await?;
        return Ok(Json(ApiEnvelope::ok(json!({"triggered": false, "metricValue": value}))));
    }
    let record_id = util::next_id(conn, "ext_iot_alert_record", "record_id").await?;
    let metric = rule.get("metric").and_then(Value::as_str).unwrap_or("").to_string();
    let rule_name = rule.get("rule_name").and_then(Value::as_str).unwrap_or("").to_string();
    let level = rule.get("level").and_then(Value::as_str).unwrap_or("WARN").to_string();
    let message = format!("{metric}={value} {operator} {threshold} ({rule_name})");
    util::exec(
        conn,
        "INSERT INTO ext_iot_alert_record (record_id, tenant_id, rule_id, rule_name, metric, metric_value, level, message, create_time) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, CAST($6 AS numeric), $7, $8, now())",
        &[
            util::opt(record_id),
            util::opt(&auth.tenant_id),
            util::opt(rule_id),
            util::opt(&rule_name),
            util::opt(&metric),
            util::opt(format!("{value:.4}")),
            util::opt(&level),
            util::opt(&message),
        ],
    )
    .await?;
    let record = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT record_id, rule_id, rule_name, metric, metric_value, level, message, create_time \
         FROM ext_iot_alert_record WHERE record_id = CAST($1 AS bigint)) t",
        &[util::opt(record_id)],
    )
    .await?
    .unwrap_or(Value::Null);
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"triggered": true, "record": record}))))
}

pub async fn iot_record_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        "SELECT COUNT(*)::text FROM ext_iot_alert_record WHERE tenant_id = $1 \
         AND (CAST($2 AS text) IS NULL OR COALESCE(rule_name, '') ILIKE '%' || $2 || '%' OR COALESCE(message, '') ILIKE '%' || $2 || '%')",
        &[util::opt(&auth.tenant_id), kw.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".into())
    .parse::<i64>()
    .unwrap_or(0);
    let items = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT record_id, rule_id, rule_name, metric, metric_value, level, message, create_time \
         FROM ext_iot_alert_record WHERE tenant_id = $1 \
           AND (CAST($2 AS text) IS NULL OR COALESCE(rule_name, '') ILIKE '%' || $2 || '%' OR COALESCE(message, '') ILIKE '%' || $2 || '%') \
         ORDER BY record_id DESC LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t",
        &[util::opt(&auth.tenant_id), kw, util::opt(page_size), util::opt((page - 1) * page_size)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({"items": items, "total": total, "page": page, "page_size": page_size}))))
}

// ==================== AI：文档分段 / 向量检索 / Agent ====================

fn embed_text(text: &str) -> Vec<f32> {
    const DIM: usize = 32;
    let mut vec = vec![0.0f32; DIM];
    let chars: Vec<char> = text.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    if chars.is_empty() {
        return vec;
    }
    for idx in 0..chars.len() {
        let ch = chars[idx];
        let next = chars.get(idx + 1).copied().unwrap_or('_');
        let h = ((ch as u32).wrapping_mul(131) ^ (next as u32).wrapping_mul(31)) as usize % DIM;
        vec[h] += 1.0;
        let h2 = (ch as u32) as usize % DIM;
        vec[h2] += 0.5;
    }
    let norm = vec.iter().map(|v| v * v).sum::<f32>().sqrt();
    if norm > 0.0 {
        for value in &mut vec {
            *value /= norm;
        }
    }
    vec
}

fn cosine(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

fn lexical_terms(text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    let chars: Vec<char> = lower.chars().filter(|c| !c.is_whitespace()).collect();
    let mut terms: Vec<String> = Vec::new();
    for part in lower.split(|c: char| c.is_whitespace() || c.is_ascii_punctuation()).filter(|p| p.chars().count() >= 2) {
        terms.push(part.to_string());
    }
    // 中文等无空格文本用二元字符组补充词项，提升轻量检索召回。
    for win in chars.windows(2) {
        if win.iter().all(|c| c.is_alphanumeric() || (*c as u32) >= 0x4e00) {
            terms.push(win.iter().collect());
        }
    }
    terms.sort();
    terms.dedup();
    terms
}

fn lexical_overlap(query_terms: &[String], content: &str) -> f32 {
    if query_terms.is_empty() {
        return 0.0;
    }
    let lower = content.to_lowercase();
    let hits = query_terms.iter().filter(|t| lower.contains(t.as_str())).count();
    (hits as f32 / query_terms.len() as f32).clamp(0.0, 1.0)
}

fn embedding_gateway_config() -> Option<(String, String, String)> {
    let base = std::env::var("HEDE_ERP_EMBEDDING_URL").ok()
        .or_else(|| std::env::var("HEDE_ERP_EMBEDDING_BASE_URL").ok())
        .or_else(|| std::env::var("EMBEDDING_BASE_URL").ok())?;
    let base = base.trim().trim_end_matches('/').to_string();
    if base.is_empty() {
        return None;
    }
    let url = if base.ends_with("/embeddings") {
        base
    } else if base.ends_with("/v1") {
        format!("{base}/embeddings")
    } else {
        format!("{base}/v1/embeddings")
    };
    let key = std::env::var("HEDE_ERP_EMBEDDING_API_KEY").ok()
        .or_else(|| std::env::var("EMBEDDING_API_KEY").ok())
        .unwrap_or_default();
    let model = std::env::var("HEDE_ERP_EMBEDDING_MODEL").ok()
        .or_else(|| std::env::var("EMBEDDING_MODEL").ok())
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| "text-embedding-3-small".to_string());
    Some((url, key.trim().to_string(), model))
}

async fn embed_texts_via_gateway(cfg: &(String, String, String), inputs: &[String]) -> Result<Vec<Vec<f32>>, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    let mut req = client.post(&cfg.0).json(&json!({"model": cfg.2, "input": inputs}));
    if !cfg.1.is_empty() {
        req = req.bearer_auth(&cfg.1);
    }
    let resp = req.send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("embedding gateway HTTP {}", resp.status()));
    }
    let body: Value = resp.json().await.map_err(|e| e.to_string())?;
    let data = body.get("data").and_then(Value::as_array).ok_or_else(|| "embedding gateway missing data".to_string())?;
    let mut pairs: Vec<(usize, Vec<f32>)> = Vec::new();
    for (pos, item) in data.iter().enumerate() {
        let idx = item.get("index").and_then(Value::as_u64).map(|i| i as usize).unwrap_or(pos);
        let vec: Vec<f32> = item.get("embedding").and_then(Value::as_array)
            .map(|arr| arr.iter().filter_map(Value::as_f64).map(|v| v as f32).collect())
            .unwrap_or_default();
        if vec.is_empty() {
            return Err("embedding gateway returned empty embedding".to_string());
        }
        pairs.push((idx, vec));
    }
    pairs.sort_by_key(|(i, _)| *i);
    let vecs: Vec<Vec<f32>> = pairs.into_iter().map(|(_, v)| v).collect();
    if vecs.len() != inputs.len() {
        return Err(format!("embedding gateway returned {} vectors for {} inputs", vecs.len(), inputs.len()));
    }
    Ok(vecs)
}

/// 调用 OpenAI 兼容 /embeddings 网关；未配置或失败时按文本逐条回退本地 32 维哈希向量。
async fn embed_texts_with_gateway(inputs: &[String]) -> (Vec<Vec<f32>>, String) {
    if inputs.is_empty() {
        return (Vec::new(), "local-hash".to_string());
    }
    if let Some(cfg) = embedding_gateway_config() {
        if let Ok(vecs) = embed_texts_via_gateway(&cfg, inputs).await {
            if vecs.len() == inputs.len() && vecs.iter().all(|v| !v.is_empty()) {
                return (vecs, "openai-compatible".to_string());
            }
        }
    }
    (inputs.iter().map(|s| embed_text(s)).collect(), "local-hash".to_string())
}

fn chunk_text(content: &str, chunk_size: usize, overlap: usize) -> Vec<String> {
    let chars: Vec<char> = content.chars().collect();
    if chars.is_empty() {
        return Vec::new();
    }
    let step = chunk_size.saturating_sub(overlap).max(1);
    let mut chunks = Vec::new();
    let mut start = 0;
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

fn pgvector_literal(vector: &[f32]) -> String {
    let parts: Vec<String> = vector.iter().map(|v| format!("{v}")).collect();
    format!("[{}]", parts.join(","))
}

/// 只有 pgvector 扩展与 Day188 迁移列都就绪时才启用 SQL 向量存储/检索，否则自动回退 JSON + 内存余弦。
async fn pgvector_ready(conn: &mut sqlx::PgConnection) -> bool {
    util::scalar(
        conn,
        "SELECT CASE WHEN EXISTS (SELECT 1 FROM pg_extension WHERE extname = 'vector') \
           AND EXISTS (SELECT 1 FROM information_schema.columns WHERE table_schema = 'public' \
             AND table_name = 'ext_ai_chunk' AND column_name = 'embedding_vec') THEN '1' ELSE '0' END",
        &[],
    )
    .await
    .ok()
    .flatten()
    .as_deref()
        == Some("1")
}

pub async fn ai_doc_chunks_create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(doc_id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut content = text_of(&body, "content").unwrap_or_default();
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    if content.is_empty() {
        if let Some(text) = util::scalar(
            conn,
            "SELECT content FROM int_knowledge_document WHERE id = CAST($1 AS bigint) AND tenant_id = $2",
            &[util::opt(doc_id), util::opt(&auth.tenant_id)],
        )
        .await?
        {
            content = text;
        }
    }
    if content.trim().is_empty() {
        return Err(util::bad(locale, "bill.required"));
    }
    let chunks = chunk_text(&content, 120, 20);
    util::exec(
        conn,
        "DELETE FROM ext_ai_chunk WHERE doc_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(doc_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    let (chunk_vectors, embedding_provider) = embed_texts_with_gateway(&chunks).await;
    let embedding_dimensions = chunk_vectors.first().map(|v| v.len()).unwrap_or(0);
    let use_pgvector = pgvector_ready(conn).await;
    let vector_store = if use_pgvector { "pgvector" } else { "json" };
    let mut next_chunk_id = util::next_id(conn, "ext_ai_chunk", "chunk_id").await?;
    let mut items = Vec::new();
    for (idx, chunk) in chunks.iter().enumerate() {
        let vector = chunk_vectors.get(idx).cloned().unwrap_or_default();
        let embedding = json!(vector).to_string();
        let tokens = chunk.chars().count() as i64;
        if use_pgvector {
            let vec_literal = pgvector_literal(&vector);
            let vec_1536 = if vector.len() == 1536 { Some(vec_literal.clone()) } else { None };
            util::exec(
                conn,
                "INSERT INTO ext_ai_chunk (chunk_id, tenant_id, doc_id, chunk_no, content, embedding, embedding_vec, embedding_dim, embedding_vec_1536, tokens, create_time) \
                 VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS int), $5, $6, CAST($7 AS vector), CAST($8 AS int), CAST($9 AS vector(1536)), CAST($10 AS int), now())",
                &[
                    util::opt(next_chunk_id),
                    util::opt(&auth.tenant_id),
                    util::opt(doc_id),
                    util::opt(idx as i64),
                    util::opt(chunk),
                    util::opt(&embedding),
                    util::opt(&vec_literal),
                    util::opt(vector.len() as i64),
                    vec_1536.clone(),
                    util::opt(tokens),
                ],
            )
            .await?;
        } else {
            util::exec(
                conn,
                "INSERT INTO ext_ai_chunk (chunk_id, tenant_id, doc_id, chunk_no, content, embedding, tokens, create_time) \
                 VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS int), $5, $6, CAST($7 AS int), now())",
                &[
                    util::opt(next_chunk_id),
                    util::opt(&auth.tenant_id),
                    util::opt(doc_id),
                    util::opt(idx as i64),
                    util::opt(chunk),
                    util::opt(&embedding),
                    util::opt(tokens),
                ],
            )
            .await?;
        }
        items.push(json!({"chunk_id": next_chunk_id, "chunk_no": idx, "content": chunk, "tokens": tokens, "embeddingDimensions": embedding_dimensions}));
        next_chunk_id += 1;
    }
    let exists = util::scalar(
        conn,
        "SELECT 1::text FROM ai_knowledge_document WHERE id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(doc_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    if exists.is_some() {
        let _ = util::exec(
            conn,
            "UPDATE ai_knowledge_document SET chunk_count = CAST($2 AS int) WHERE id = CAST($1 AS bigint) AND tenant_id = $3",
            &[util::opt(doc_id), util::opt(chunks.len() as i64), util::opt(&auth.tenant_id)],
        )
        .await;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"docId": doc_id, "chunkCount": chunks.len(), "items": items, "embeddingProvider": embedding_provider, "embeddingDimensions": embedding_dimensions, "vectorStore": vector_store}))))
}

pub async fn ai_doc_chunks_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(doc_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let items = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT chunk_id, doc_id, chunk_no, content, tokens, create_time \
         FROM ext_ai_chunk WHERE doc_id = CAST($1 AS bigint) AND tenant_id = $2 ORDER BY chunk_no) t",
        &[util::opt(doc_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({"docId": doc_id, "items": items, "total": items.len()}))))
}

pub async fn ai_vector_search(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(params): Query<HashMap<String, String>>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, params.get("lang").map(String::as_str));
    let Some(q) = params_text(&params, "q").or_else(|| params_text(&params, "query")) else {
        return Ok(Json(ApiEnvelope::ok(json!({"query": "", "items": []}))));
    };
    let top_k = params_text(&params, "topK").and_then(|v| v.parse::<usize>().ok()).unwrap_or(5).clamp(1, 50);
    let local_query_vec = embed_text(&q);
    let (mut qvecs, embedding_provider) = embed_texts_with_gateway(&[q.clone()]).await;
    let query_vec = qvecs.pop().unwrap_or_else(|| local_query_vec.clone());
    let query_terms = lexical_terms(&q);
    let mut conn = state.pool.acquire().await?;
    let use_pgvector = pgvector_ready(&mut conn).await;
    let vector_store = if use_pgvector { "pgvector" } else { "json" };
    // pgvector 候选召回：1536 维走固定列 HNSW 余弦索引，其它维度走 embedding_vec 同维过滤；失败不影响后续混合评分。
    let mut pg_scores: HashMap<i64, f32> = HashMap::new();
    if use_pgvector && !query_vec.is_empty() {
        let query_literal = pgvector_literal(&query_vec);
        let vec_rows = if query_vec.len() == 1536 {
            util::rows(
                &mut conn,
                "SELECT row_to_json(t)::text FROM (SELECT chunk_id, (1 - (embedding_vec_1536 <=> CAST($2 AS vector(1536))))::float8 AS vector_score \
                 FROM ext_ai_chunk WHERE tenant_id = $1 AND embedding_vec_1536 IS NOT NULL \
                 ORDER BY embedding_vec_1536 <=> CAST($2 AS vector(1536)) LIMIT 200) t",
                &[util::opt(&auth.tenant_id), util::opt(&query_literal)],
            )
            .await
            .unwrap_or_default()
        } else {
            util::rows(
                &mut conn,
                "SELECT row_to_json(t)::text FROM (SELECT chunk_id, (1 - (embedding_vec <=> CAST($2 AS vector)))::float8 AS vector_score \
                 FROM ext_ai_chunk WHERE tenant_id = $1 AND embedding_dim = CAST($3 AS int) AND embedding_vec IS NOT NULL \
                 ORDER BY embedding_vec <=> CAST($2 AS vector) LIMIT 200) t",
                &[
                    util::opt(&auth.tenant_id),
                    util::opt(&query_literal),
                    util::opt(query_vec.len() as i64),
                ],
            )
            .await
            .unwrap_or_default()
        };
        for row in &vec_rows {
            if let Some(cid) = row.get("chunk_id").and_then(util::value_as_i64) {
                if let Some(score) = row.get("vector_score").and_then(Value::as_f64) {
                    pg_scores.insert(cid, score as f32);
                }
            }
        }
    }
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT chunk_id, doc_id, chunk_no, content, embedding, tokens FROM ext_ai_chunk WHERE tenant_id = $1) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    let mut scored: Vec<(f32, Value)> = Vec::new();
    for row in &rows {
        let cid = row.get("chunk_id").and_then(util::value_as_i64).unwrap_or(0);
        let embedding: Vec<f32> = row
            .get("embedding")
            .and_then(Value::as_str)
            .and_then(|text| serde_json::from_str(text).ok())
            .unwrap_or_default();
        let content = row.get("content").and_then(Value::as_str).unwrap_or("");
        let lexical = lexical_overlap(&query_terms, content);
        let vector = if let Some(score) = pg_scores.get(&cid) {
            *score
        } else if embedding.len() == query_vec.len() {
            cosine(&query_vec, &embedding)
        } else if embedding.len() == local_query_vec.len() {
            // 兼容历史本地 32 维哈希向量：网关维度变化时仍可做向量相似度。
            cosine(&local_query_vec, &embedding)
        } else {
            0.0
        };
        // 混合评分：向量余弦 + 关键词/二元组重合度，缺少向量或旧维度数据仍可命中。
        let score = (vector * 0.6 + lexical * 0.4).clamp(0.0, 1.0);
        if score <= 0.0 {
            continue;
        }
        scored.push((
            score,
            json!({
                "chunk_id": row.get("chunk_id"),
                "doc_id": row.get("doc_id"),
                "chunk_no": row.get("chunk_no"),
                "content": row.get("content"),
                "tokens": row.get("tokens"),
            }),
        ));
    }
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let items: Vec<Value> = scored
        .into_iter()
        .take(top_k)
        .map(|(score, mut item)| {
            if let Some(obj) = item.as_object_mut() {
                obj.insert("score".to_string(), json!((score * 10000.0).round() / 10000.0));
            }
            item
        })
        .collect();
    Ok(Json(ApiEnvelope::ok(json!({"query": q, "items": items, "total": items.len(), "embeddingProvider": embedding_provider, "vectorStore": vector_store, "vectorCandidates": pg_scores.len()}))))
}

static AI_AGENT_FIELDS: &[Field] = &[
    Field { col: "agent_name", kind: Kind::Text, required: true },
    Field { col: "model", kind: Kind::Text, required: false },
    Field { col: "system_prompt", kind: Kind::Text, required: false },
    Field { col: "tools_json", kind: Kind::Text, required: false },
];
static AI_AGENT: BillSpec = BillSpec {
    table: "ext_ai_agent",
    pk: "agent_id",
    no_col: "",
    no_letter: "AGENT",
    status_col: "status",
    initial_status: "ACTIVE",
    editable: &["ACTIVE"],
    select: "agent_id, agent_name, model, system_prompt, tools_json, status, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR agent_name ILIKE '%' || $1 || '%' OR COALESCE(model, '') ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: AI_AGENT_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};
bill_api!(AI_AGENT, ai_agent_list, ai_agent_get, ai_agent_create, ai_agent_update, ai_agent_remove, ai_agent_action);

pub async fn ai_agent_run(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(agent_id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let input = text_of(&body, "input").ok_or_else(|| util::bad(locale, "bill.required"))?;
    let mut conn = state.pool.acquire().await?;
    let Some(agent) = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT agent_id, agent_name, model, system_prompt, tools_json FROM ext_ai_agent \
         WHERE agent_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
        &[util::opt(agent_id), util::opt(&auth.tenant_id)],
    )
    .await?
    else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    let agent_name = agent.get("agent_name").and_then(Value::as_str).unwrap_or("");
    let model = agent.get("model").and_then(Value::as_str).unwrap_or("default");
    let prompt = agent.get("system_prompt").and_then(Value::as_str).unwrap_or("");
    let tools = agent
        .get("tools_json")
        .and_then(Value::as_str)
        .and_then(|text| serde_json::from_str::<Value>(text).ok())
        .unwrap_or_else(|| json!([]));
    let fallback_output = format!("[{agent_name}·{model}] {prompt} :: {input}");
    let (mode, output, used_model) = if crate::integration::llm_configured() {
        let system = format!("{prompt}\n可用工具: {tools}");
        match crate::integration::llm_complete(&system, &input).await {
            Ok((answer, llm_model)) if !answer.trim().is_empty() => ("llm", answer, llm_model),
            _ => ("lightweight", fallback_output, model.to_string()),
        }
    } else {
        ("lightweight", fallback_output, model.to_string())
    };
    Ok(Json(ApiEnvelope::ok(json!({
        "agent_id": agent_id,
        "agent_name": agent_name,
        "model": used_model,
        "tools": tools,
        "input": input,
        "output": output,
        "mode": mode,
    }))))
}

// ==================== IM 群聊 + 长轮询/SSE 实时推送 ====================

static CHAT_TX: OnceLock<broadcast::Sender<Value>> = OnceLock::new();

static REDIS_IM_TX: OnceLock<broadcast::Sender<String>> = OnceLock::new();

fn redis_im_rx() -> broadcast::Receiver<String> {
    let tx = REDIS_IM_TX.get_or_init(|| {
        let (tx, _) = broadcast::channel(256);
        crate::cache::spawn_im_subscriber(crate::cache::IM_CHANNEL, tx.clone());
        tx
    });
    tx.subscribe()
}

fn chat_tx() -> &'static broadcast::Sender<Value> {
    CHAT_TX.get_or_init(|| broadcast::channel(256).0)
}


pub async fn chat_group_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let kw = query.kw();
    let mut conn = state.pool.acquire().await?;
    let items = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT g.group_id, g.group_name, g.owner_id, g.owner_name, \
               (SELECT COUNT(*) FROM ext_chat_member m WHERE m.group_id = g.group_id) AS member_count, g.create_time, \
               (SELECT MAX(message_id) FROM ext_chat_message msg WHERE msg.group_id = g.group_id AND msg.del_flag = '0') AS last_message_id \
         FROM ext_chat_group g WHERE g.tenant_id = $1 AND g.del_flag = '0' \
           AND (CAST($2 AS text) IS NULL OR g.group_name ILIKE '%' || $2 || '%') ORDER BY g.group_id DESC) t",
        &[util::opt(&auth.tenant_id), kw],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({"items": items, "total": items.len()}))))
}

pub async fn chat_group_create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let group_name = text_of(&body, "group_name").ok_or_else(|| util::bad(locale, "bill.required"))?;
    let mut member_ids: Vec<i64> = body
        .get("memberIds")
        .or_else(|| body.get("member_ids"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|item| match item {
                    Value::Number(n) => n.as_i64(),
                    Value::String(s) => s.parse::<i64>().ok(),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    if !member_ids.contains(&auth.user_id) {
        member_ids.push(auth.user_id);
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let group_id = util::next_id(conn, "ext_chat_group", "group_id").await?;
    util::exec(
        conn,
        "INSERT INTO ext_chat_group (group_id, tenant_id, group_name, owner_id, owner_name, member_count, create_time, update_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, 0, now(), now(), '0')",
        &[
            util::opt(group_id),
            util::opt(&auth.tenant_id),
            util::opt(&group_name),
            util::opt(auth.user_id),
            util::opt(&auth.user_name),
        ],
    )
    .await?;
    let mut member_id = util::next_id(conn, "ext_chat_member", "id").await?;
    let mut count = 0i64;
    for uid in member_ids {
        let user_name = util::scalar(
            conn,
            "SELECT user_name FROM sys_user WHERE user_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
            &[util::opt(uid), util::opt(&auth.tenant_id)],
        )
        .await?
        .unwrap_or_else(|| format!("user-{uid}"));
        util::exec(
            conn,
            "INSERT INTO ext_chat_member (id, tenant_id, group_id, user_id, user_name, join_time) \
             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), $5, now()) ON CONFLICT (group_id, user_id) DO NOTHING",
            &[
                util::opt(member_id),
                util::opt(&auth.tenant_id),
                util::opt(group_id),
                util::opt(uid),
                util::opt(&user_name),
            ],
        )
        .await?;
        member_id += 1;
        count += 1;
    }
    util::exec(
        conn,
        "UPDATE ext_chat_group SET member_count = CAST($2 AS int) WHERE group_id = CAST($1 AS bigint)",
        &[util::opt(group_id), util::opt(count)],
    )
    .await?;
    let group = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT group_id, group_name, owner_id, owner_name, member_count, create_time \
         FROM ext_chat_group WHERE group_id = CAST($1 AS bigint)) t",
        &[util::opt(group_id)],
    )
    .await?
    .unwrap_or(Value::Null);
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(group)))
}

async fn chat_group_exists(conn: &mut sqlx::PgConnection, group_id: i64, tenant: &str) -> Result<bool, sqlx::Error> {
    Ok(util::scalar(
        conn,
        "SELECT 1::text FROM ext_chat_group WHERE group_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[util::opt(group_id), util::opt(tenant)],
    )
    .await?
    .is_some())
}

pub async fn chat_message_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(group_id): Path<i64>,
    Query(params): Query<HashMap<String, String>>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, params.get("lang").map(String::as_str));
    let after_id = params_text(&params, "afterId").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    let limit = params_text(&params, "limit").and_then(|v| v.parse::<i64>().ok()).unwrap_or(100).clamp(1, 200);
    let mut conn = state.pool.acquire().await?;
    if !chat_group_exists(&mut conn, group_id, &auth.tenant_id).await? {
        return Err(util::not_found(locale, "bill.not_found"));
    }
    let items = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT message_id, group_id, sender_id, sender_name, content, msg_type, create_time \
             FROM ext_chat_message WHERE group_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' AND message_id > CAST($3 AS bigint) \
             ORDER BY message_id ASC LIMIT {limit}) t"
        ),
        &[util::opt(group_id), util::opt(&auth.tenant_id), util::opt(after_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({"items": items, "total": items.len()}))))
}

pub async fn chat_message_send(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(group_id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let content = text_of(&body, "content").ok_or_else(|| util::bad(locale, "bill.required"))?;
    let msg_type = text_of(&body, "msg_type").unwrap_or_else(|| "TEXT".to_string());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    if !chat_group_exists(conn, group_id, &auth.tenant_id).await? {
        return Err(util::not_found(locale, "bill.not_found"));
    }
    let message_id = util::next_id(conn, "ext_chat_message", "message_id").await?;
    util::exec(
        conn,
        "INSERT INTO ext_chat_message (message_id, tenant_id, group_id, sender_id, sender_name, content, msg_type, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), $5, $6, $7, now(), '0')",
        &[
            util::opt(message_id),
            util::opt(&auth.tenant_id),
            util::opt(group_id),
            util::opt(auth.user_id),
            util::opt(&auth.user_name),
            util::opt(&content),
            util::opt(&msg_type),
        ],
    )
    .await?;
    let row = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT message_id, group_id, sender_id, sender_name, content, msg_type, create_time \
         FROM ext_chat_message WHERE message_id = CAST($1 AS bigint)) t",
        &[util::opt(message_id)],
    )
    .await?
    .unwrap_or(Value::Null);
    tx.commit().await?;
    let mut broadcast_payload = row.clone();
    if let Some(obj) = broadcast_payload.as_object_mut() {
        obj.insert("tenant_id".to_string(), json!(auth.tenant_id));
    }
    let payload_text = broadcast_payload.to_string();
    let _ = state.cache.publish(crate::cache::IM_CHANNEL, &payload_text);
    let _ = chat_tx().send(broadcast_payload);
    Ok(Json(ApiEnvelope::ok(row)))
}

/// SSE 实时推送（Authorization Bearer，可选 `groupId` 过滤；事件 connected / message）。
/// 本进程广播负责低延迟；同时每 1.5s 轮询 `ext_chat_message` 作为跨实例兜底（共享数据库即可多节点推送）。
struct ChatStreamState {
    rx: broadcast::Receiver<Value>,
    redis_rx: broadcast::Receiver<String>,
    pool: sqlx::PgPool,
    tenant: String,
    group_filter: Option<i64>,
    last_id: i64,
    queue: VecDeque<Value>,
}

pub async fn chat_stream(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(params): Query<HashMap<String, String>>,
) -> Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>> {
    let _ = locale::resolve(&headers, params.get("lang").map(String::as_str));
    let group_filter = params_text(&params, "groupId").and_then(|v| v.parse::<i64>().ok());
    let tenant = auth.tenant_id.clone();
    let rx = chat_tx().subscribe();
    let redis_rx = redis_im_rx();
    let initial_last_id = {
        let mut conn = state.pool.acquire().await.ok();
        if let Some(conn) = conn.as_deref_mut() {
            util::scalar(
                conn,
                "SELECT COALESCE(MAX(message_id), 0)::text FROM ext_chat_message \
                 WHERE tenant_id = $1 AND del_flag = '0' AND (CAST($2 AS bigint) = 0 OR group_id = CAST($2 AS bigint))",
                &[util::opt(&tenant), util::opt(group_filter.unwrap_or(0))],
            )
            .await
            .ok()
            .flatten()
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0)
        } else {
            0
        }
    };
    let connected = stream::once(async {
        Ok::<Event, Infallible>(Event::default().event("connected").data("{\"ok\":true}"))
    });
    let initial = ChatStreamState {
        rx,
        redis_rx,
        pool: state.pool.clone(),
        tenant,
        group_filter,
        last_id: initial_last_id,
        queue: VecDeque::new(),
    };
    let updates = stream::unfold(initial, move |mut st| async move {
        loop {
            if let Some(payload) = st.queue.pop_front() {
                let mid = payload.get("message_id").and_then(util::value_as_i64).unwrap_or(0);
                if mid > st.last_id {
                    st.last_id = mid;
                }
                if payload.get("tenant_id").and_then(Value::as_str).unwrap_or(&st.tenant) != st.tenant {
                    continue;
                }
                if let Some(gid) = st.group_filter {
                    if payload.get("group_id").and_then(util::value_as_i64) != Some(gid) {
                        continue;
                    }
                }
                let data = payload.to_string();
                return Some((Ok::<Event, Infallible>(Event::default().event("message").data(data)), st));
            }
            let mut ticker = tokio::time::interval(Duration::from_millis(1500));
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            ticker.tick().await;
            tokio::select! {
                biased;
                recv = st.rx.recv() => match recv {
                    Ok(payload) => {
                        if payload.get("tenant_id").and_then(Value::as_str).unwrap_or("") != st.tenant {
                            continue;
                        }
                        if let Some(gid) = st.group_filter {
                            if payload.get("group_id").and_then(util::value_as_i64) != Some(gid) {
                                continue;
                            }
                        }
                        let mid = payload.get("message_id").and_then(util::value_as_i64).unwrap_or(0);
                        if mid <= st.last_id {
                            continue;
                        }
                        st.last_id = mid;
                        let data = payload.to_string();
                        return Some((Ok::<Event, Infallible>(Event::default().event("message").data(data)), st));
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => {
                        tokio::time::sleep(Duration::from_millis(300)).await;
                        continue;
                    }
                },
                redis_msg = st.redis_rx.recv() => match redis_msg {
                    Ok(text) => {
                        let Ok(payload) = serde_json::from_str::<Value>(&text) else { continue };
                        if payload.get("tenant_id").and_then(Value::as_str).unwrap_or("") != st.tenant {
                            continue;
                        }
                        if let Some(gid) = st.group_filter {
                            if payload.get("group_id").and_then(util::value_as_i64) != Some(gid) {
                                continue;
                            }
                        }
                        let mid = payload.get("message_id").and_then(util::value_as_i64).unwrap_or(0);
                        if mid <= st.last_id {
                            continue;
                        }
                        st.last_id = mid;
                        let data = payload.to_string();
                        return Some((Ok::<Event, Infallible>(Event::default().event("message").data(data)), st));
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => {
                        tokio::time::sleep(Duration::from_millis(300)).await;
                        continue;
                    }
                },
                _ = ticker.tick() => {
                    let mut conn = match st.pool.acquire().await {
                        Ok(c) => c,
                        Err(_) => continue,
                    };
                    let rows = util::rows(
                        &mut conn,
                        "SELECT row_to_json(t)::text FROM (SELECT message_id, group_id, sender_id, sender_name, content, msg_type, create_time \
                         FROM ext_chat_message WHERE tenant_id = $1 AND del_flag = '0' AND message_id > CAST($2 AS bigint) \
                           AND (CAST($3 AS bigint) = 0 OR group_id = CAST($3 AS bigint)) \
                         ORDER BY message_id ASC LIMIT 20) t",
                        &[util::opt(&st.tenant), util::opt(st.last_id), util::opt(st.group_filter.unwrap_or(0))],
                    )
                    .await
                    .unwrap_or_default();
                    for row in rows {
                        let mut payload = row;
                        if let Some(obj) = payload.as_object_mut() {
                            obj.insert("tenant_id".to_string(), json!(st.tenant));
                        }
                        st.queue.push_back(payload);
                    }
                }
            }
        }
    });
    Sse::new(connected.chain(updates)).keep_alive(KeepAlive::default())
}

/// 长轮询实时推送：等待新消息直到 timeoutSecs 或出现 message_id > afterId 的消息。
pub async fn chat_poll(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(params): Query<HashMap<String, String>>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, params.get("lang").map(String::as_str));
    let after_id = params_text(&params, "afterId").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    let group_id = params_text(&params, "groupId").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    let timeout = params_text(&params, "timeoutSecs").and_then(|v| v.parse::<u64>().ok()).unwrap_or(10).clamp(1, 25);
    let started = std::time::Instant::now();
    loop {
        let mut conn = state.pool.acquire().await?;
        let filter = if group_id > 0 {
            "AND group_id = CAST($3 AS bigint)"
        } else {
            ""
        };
        let binds = if group_id > 0 {
            vec![util::opt(&auth.tenant_id), util::opt(after_id), util::opt(group_id)]
        } else {
            vec![util::opt(&auth.tenant_id), util::opt(after_id)]
        };
        let items = util::rows(
            &mut conn,
            &format!(
                "SELECT row_to_json(t)::text FROM (SELECT message_id, group_id, sender_id, sender_name, content, msg_type, create_time \
                 FROM ext_chat_message WHERE tenant_id = $1 AND del_flag = '0' AND message_id > CAST($2 AS bigint) {filter} \
                 ORDER BY message_id ASC LIMIT 20) t"
            ),
            &binds,
        )
        .await?;
        if !items.is_empty() || started.elapsed() >= Duration::from_secs(timeout) {
            let latest = items
                .last()
                .and_then(|row| row.get("message_id"))
                .and_then(util::value_as_i64)
                .unwrap_or(after_id);
            return Ok(Json(ApiEnvelope::ok(json!({
                "items": items,
                "eventCount": items.len(),
                "latestId": latest,
                "timedOut": items.is_empty(),
            }))));
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

pub async fn chat_unread(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(params): Query<HashMap<String, String>>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, params.get("lang").map(String::as_str));
    let after_id = params_text(&params, "afterId").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    let mut conn = state.pool.acquire().await?;
    let count = util::scalar(
        &mut conn,
        "SELECT COUNT(*)::text FROM ext_chat_message WHERE tenant_id = $1 AND del_flag = '0' AND message_id > CAST($2 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(after_id)],
    )
    .await?
    .unwrap_or_else(|| "0".into());
    Ok(Json(ApiEnvelope::ok(json!({"unread": count.parse::<i64>().unwrap_or(0)}))))
}

// ==================== 支付渠道 / 退款 / 对账 ====================

const PAY_CHANNELS: &[(&str, &str)] = &[
    ("MOCK", "模拟支付"),
    ("ALIPAY", "支付宝"),
    ("WECHAT", "微信支付"),
    ("UNIONPAY", "银联"),
    ("BANK", "银行转账"),
];

fn valid_channel(channel: &str) -> bool {
    PAY_CHANNELS.iter().any(|(key, _)| *key == channel)
}

pub async fn pay_channels(
    State(_state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, query.lang.as_deref());
    let items: Vec<Value> = PAY_CHANNELS
        .iter()
        .map(|(code, _name)| {
            let key = format!("pay.channel.{code}");
            json!({"code": code, "name": t(loc, &key), "enabled": true})
        })
        .collect();
    Ok(Json(ApiEnvelope::ok(json!({"items": items, "total": items.len()}))))
}

pub async fn pay_gateway_pay(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(order_id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let channel = text_of(&body, "channel").unwrap_or_else(|| "MOCK".to_string()).to_uppercase();
    if !valid_channel(&channel) {
        return Err(util::bad(locale, "bill.lookup_invalid"));
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(order) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT order_id, order_number, order_status, COALESCE(actual_amount, total_amount)::text AS pay_amount \
         FROM pay_order WHERE order_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(order_id), util::opt(&auth.tenant_id)],
    )
    .await?
    else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    if order.get("order_status").and_then(Value::as_str) != Some("UNPAID") {
        return Err(util::bad(locale, "bill.invalid_status"));
    }
    let gateway_no = format!("GW{}{}", channel, chrono::Utc::now().timestamp_millis());
    util::exec(
        conn,
        "UPDATE pay_order SET order_status = 'PAID', pay_type = $2, pay_time = now(), third_number = $3, update_time = now() \
         WHERE order_id = CAST($1 AS bigint) AND tenant_id = $4",
        &[util::opt(order_id), util::opt(&channel), util::opt(&gateway_no), util::opt(&auth.tenant_id)],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "orderId": order_id,
        "orderNumber": order.get("order_number"),
        "channel": channel,
        "gatewayNo": gateway_no,
        "status": "PAID",
        "paidAmount": order.get("pay_amount"),
    }))))
}

pub async fn pay_refund_create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(order_id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let amount = f64_of(&body, "amount").filter(|v| *v > 0.0).ok_or_else(|| util::bad(locale, "bill.required"))?;
    let channel = text_of(&body, "channel").unwrap_or_else(|| "MOCK".to_string()).to_uppercase();
    if !valid_channel(&channel) {
        return Err(util::bad(locale, "bill.lookup_invalid"));
    }
    let reason = text_of(&body, "reason").unwrap_or_default();
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(order) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT order_id, order_number, order_status, total_amount::text AS total_amount, COALESCE(actual_amount, total_amount)::text AS paid_amount \
         FROM pay_order WHERE order_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(order_id), util::opt(&auth.tenant_id)],
    )
    .await?
    else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    let status = order.get("order_status").and_then(Value::as_str).unwrap_or("");
    if status != "PAID" {
        return Err(util::bad(locale, "bill.invalid_status"));
    }
    let paid = fnum(order.get("paid_amount")).max(fnum(order.get("total_amount")));
    let refunded_text = util::scalar(
        conn,
        "SELECT COALESCE(SUM(amount), 0)::text FROM ext_pay_refund WHERE order_id = CAST($1 AS bigint) AND tenant_id = $2 AND status = 'SUCCESS'",
        &[util::opt(order_id), util::opt(&auth.tenant_id)],
    )
    .await?
    .unwrap_or_else(|| "0".into());
    let already: f64 = refunded_text.parse().unwrap_or(0.0);
    if already + amount > paid + 0.005 {
        return Err(util::bad(locale, "pay.refund_exceeds"));
    }
    let refund_id = util::next_id(conn, "ext_pay_refund", "refund_id").await?;
    let refund_no = format!("RF{}{:06}", chrono::Utc::now().format("%Y%m%d"), refund_id % 1_000_000);
    util::exec(
        conn,
        "INSERT INTO ext_pay_refund (refund_id, tenant_id, refund_no, order_id, order_number, channel, amount, reason, status, operator, create_time) \
         VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, $6, CAST($7 AS numeric), $8, 'SUCCESS', $9, now())",
        &[
            util::opt(refund_id),
            util::opt(&auth.tenant_id),
            util::opt(&refund_no),
            util::opt(order_id),
            order.get("order_number").and_then(Value::as_str).map(|v| v.to_string()),
            util::opt(&channel),
            util::opt(format!("{amount:.2}")),
            Some(reason.clone()),
            util::opt(&auth.user_name),
        ],
    )
    .await?;
    let refunded_total = already + amount;
    let order_status = if refunded_total + 0.005 >= paid { "REFUNDED" } else { "PAID" };
    if order_status == "REFUNDED" {
        util::exec(
            conn,
            "UPDATE pay_order SET order_status = 'REFUNDED', update_time = now() WHERE order_id = CAST($1 AS bigint) AND tenant_id = $2",
            &[util::opt(order_id), util::opt(&auth.tenant_id)],
        )
        .await?;
    }
    let row = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT refund_id, refund_no, order_id, order_number, channel, amount, reason, status, operator, create_time \
         FROM ext_pay_refund WHERE refund_id = CAST($1 AS bigint)) t",
        &[util::opt(refund_id)],
    )
    .await?
    .unwrap_or(Value::Null);
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "refund": row,
        "orderStatus": order_status,
        "refundedTotal": (refunded_total * 100.0).round() / 100.0,
    }))))
}

pub async fn pay_refund_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        "SELECT COUNT(*)::text FROM ext_pay_refund WHERE tenant_id = $1 \
         AND (CAST($2 AS text) IS NULL OR refund_no ILIKE '%' || $2 || '%' OR COALESCE(order_number, '') ILIKE '%' || $2 || '%' OR COALESCE(reason, '') ILIKE '%' || $2 || '%')",
        &[util::opt(&auth.tenant_id), kw.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".into())
    .parse::<i64>()
    .unwrap_or(0);
    let items = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT refund_id, refund_no, order_id, order_number, channel, amount, reason, status, operator, create_time \
         FROM ext_pay_refund WHERE tenant_id = $1 \
           AND (CAST($2 AS text) IS NULL OR refund_no ILIKE '%' || $2 || '%' OR COALESCE(order_number, '') ILIKE '%' || $2 || '%' OR COALESCE(reason, '') ILIKE '%' || $2 || '%') \
         ORDER BY refund_id DESC LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t",
        &[util::opt(&auth.tenant_id), kw, util::opt(page_size), util::opt((page - 1) * page_size)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({"items": items, "total": total, "page": page, "page_size": page_size}))))
}

pub async fn pay_reconcile(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let channels = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT COALESCE(NULLIF(pay_type, ''), 'MOCK') AS channel, COUNT(*) AS order_count, \
               COALESCE(SUM(COALESCE(total_amount, 0)), 0)::text AS total_amount, COALESCE(SUM(COALESCE(actual_amount, 0)), 0)::text AS actual_amount \
         FROM pay_order WHERE del_flag = '0' AND tenant_id = $1 GROUP BY 1 ORDER BY 1) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    let refund_total = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT COUNT(*) AS refund_count, COALESCE(SUM(amount), 0)::text AS refund_amount \
         FROM ext_pay_refund WHERE tenant_id = $1 AND status = 'SUCCESS') t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?
    .unwrap_or_else(|| json!({"refund_count": 0, "refund_amount": "0"}));
    let statuses = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT COALESCE(order_status, 'UNKNOWN') AS status, COUNT(*) AS order_count, \
               COALESCE(SUM(COALESCE(actual_amount, total_amount, 0)), 0)::text AS amount \
         FROM pay_order WHERE del_flag = '0' AND tenant_id = $1 GROUP BY 1 ORDER BY 1) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "channels": channels,
        "statuses": statuses,
        "refunds": refund_total,
    }))))
}

/// 支付渠道异步回调：使用 HMAC-SHA256 校验签名（HEDE_ERP_PAY_GATEWAY_SECRET），
/// 签名原文：`orderNumber|channel|paidAmount|status`，请求头 `X-Gateway-Signature`。
pub async fn pay_gateway_callback(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, params.get("lang").map(String::as_str));
    let secret = std::env::var("HEDE_ERP_PAY_GATEWAY_SECRET").unwrap_or_default();
    if secret.trim().is_empty() {
        return Err(util::bad(loc, "pay.callback.not_configured"));
    }
    let Some(order_number) = text_of(&body, "order_number") else {
        return Err(util::bad(loc, "bill.required"));
    };
    let channel = text_of(&body, "channel").unwrap_or_else(|| "MOCK".to_string()).to_uppercase();
    if !valid_channel(&channel) {
        return Err(util::bad(loc, "bill.lookup_invalid"));
    }
    let Some(paid_amount) = text_of(&body, "paid_amount") else {
        return Err(util::bad(loc, "bill.required"));
    };
    let status = text_of(&body, "status").unwrap_or_else(|| "SUCCESS".to_string()).to_uppercase();
    let gateway_no = text_of(&body, "gateway_no")
        .unwrap_or_else(|| format!("GW{}", chrono::Utc::now().timestamp_millis()));
    let sign_payload = format!("{order_number}|{channel}|{paid_amount}|{status}");
    let expected = crate::minio::hex(&crate::minio::hmac_sha256(secret.as_bytes(), sign_payload.as_bytes()));
    let provided = headers
        .get("x-gateway-signature")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_lowercase();
    if provided != expected {
        return Err(util::bad(loc, "pay.callback.bad_signature"));
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(order) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT order_id, tenant_id, order_number, order_status, \
               COALESCE(actual_amount, total_amount)::text AS pay_amount \
         FROM pay_order WHERE order_number = $1 AND del_flag = '0' LIMIT 1 FOR UPDATE) t",
        &[util::opt(&order_number)],
    )
    .await?
    else {
        return Err(util::not_found(loc, "bill.not_found"));
    };
    let order_id = order.get("order_id").and_then(util::value_as_i64).unwrap_or(0);
    let current_status = order.get("order_status").and_then(Value::as_str).unwrap_or("").to_string();
    if status != "SUCCESS" {
        tx.commit().await?;
        return Ok(Json(ApiEnvelope::ok(json!({
            "orderId": order_id,
            "orderNumber": order_number,
            "orderStatus": current_status,
            "ignored": true,
        }))));
    }
    let callback_amount: f64 = paid_amount.parse().map_err(|_| util::bad(loc, "bill.line_invalid"))?;
    let order_amount: f64 = order
        .get("pay_amount")
        .and_then(Value::as_str)
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0);
    if order_amount > 0.0 && (callback_amount - order_amount).abs() > 0.005 {
        return Err(util::bad(loc, "bill.line_invalid"));
    }
    if current_status == "UNPAID" {
        util::exec(
            conn,
            "UPDATE pay_order SET order_status = 'PAID', pay_type = $2, third_number = $3, pay_time = now(), update_time = now() \
             WHERE order_id = CAST($1 AS bigint)",
            &[util::opt(order_id), util::opt(&channel), util::opt(&gateway_no)],
        )
        .await?;
    }
    tx.commit().await?;
    let final_status = if current_status == "UNPAID" { "PAID".to_string() } else { current_status.clone() };
    Ok(Json(ApiEnvelope::ok(json!({
        "orderId": order_id,
        "orderNumber": order_number,
        "channel": channel,
        "gatewayNo": gateway_no,
        "orderStatus": final_status,
        "idempotent": current_status != "UNPAID",
    }))))
}

/// IoT 遥测上报 + 规则引擎：按 productKey + 指标匹配启用规则，命中写入告警记录。
pub async fn iot_telemetry_ingest(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, query.lang.as_deref());
    let product_key = text_of(&body, "product_key").unwrap_or_default();
    let device_code = text_of(&body, "device_code").unwrap_or_default();
    let Some(metrics) = body
        .get("metrics")
        .or_else(|| body.get("values"))
        .and_then(Value::as_object)
    else {
        return Err(util::bad(loc, "bill.required"));
    };
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let mut evaluated = 0i64;
    let mut triggered: Vec<Value> = Vec::new();
    for (metric, raw_value) in metrics {
        let value = raw_value
            .as_f64()
            .or_else(|| raw_value.as_str().and_then(|text| text.trim().parse::<f64>().ok()));
        let Some(value) = value else { continue };
        evaluated += 1;
        let rules = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT rule_id, rule_name, metric, operator, threshold::text AS threshold, level \
             FROM ext_iot_alert_rule WHERE tenant_id = $1 AND del_flag = '0' AND status = 'ACTIVE' AND COALESCE(enabled, 1) <> 0 \
               AND metric = $2 AND (COALESCE(product_key, '') = '' OR product_key = $3) ORDER BY rule_id) t",
            &[util::opt(&auth.tenant_id), util::opt(metric), util::opt(&product_key)],
        )
        .await?;
        for rule in &rules {
            let operator = rule.get("operator").and_then(Value::as_str).unwrap_or(">");
            let threshold = rule.get("threshold").and_then(Value::as_str).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
            let hit = match operator {
                ">" => value > threshold,
                ">=" => value >= threshold,
                "<" => value < threshold,
                "<=" => value <= threshold,
                "==" => (value - threshold).abs() < 1e-9,
                "!=" => (value - threshold).abs() >= 1e-9,
                _ => false,
            };
            if !hit {
                continue;
            }
            let record_id = util::next_id(conn, "ext_iot_alert_record", "record_id").await?;
            let rule_id = rule.get("rule_id").and_then(util::value_as_i64).unwrap_or(0);
            let rule_name = rule.get("rule_name").and_then(Value::as_str).unwrap_or("").to_string();
            let level = rule.get("level").and_then(Value::as_str).unwrap_or("WARN").to_string();
            let message = format!("{device_code} {metric}={value} {operator} {threshold} ({rule_name})");
            util::exec(
                conn,
                "INSERT INTO ext_iot_alert_record (record_id, tenant_id, rule_id, rule_name, metric, metric_value, level, message, create_time) \
                 VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, CAST($6 AS numeric), $7, $8, now())",
                &[
                    util::opt(record_id),
                    util::opt(&auth.tenant_id),
                    util::opt(rule_id),
                    util::opt(&rule_name),
                    util::opt(metric),
                    util::opt(format!("{value:.4}")),
                    util::opt(&level),
                    util::opt(&message),
                ],
            )
            .await?;
            triggered.push(json!({
                "record_id": record_id,
                "rule_id": rule_id,
                "rule_name": rule_name,
                "metric": metric,
                "metric_value": value,
                "level": level,
                "message": message,
            }));
        }
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "productKey": product_key,
        "deviceCode": device_code,
        "evaluatedMetrics": evaluated,
        "triggeredCount": triggered.len(),
        "triggered": triggered,
    }))))
}

// ==================== 园区 / 站点 ====================

pub async fn campus_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(params): Query<HashMap<String, String>>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, params.get("lang").map(String::as_str));
    let kw = params_text(&params, "keyword");
    let mut conn = state.pool.acquire().await?;
    let items = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT c.campus_id, c.campus_code, c.campus_name, c.address, c.manager_name, c.status, c.remark, c.create_time, \
               (SELECT COUNT(*) FROM ext_station s WHERE s.campus_id = c.campus_id AND s.del_flag = '0') AS station_count \
         FROM ext_campus c WHERE c.tenant_id = $1 AND c.del_flag = '0' \
           AND (CAST($2 AS text) IS NULL OR c.campus_code ILIKE '%' || $2 || '%' OR c.campus_name ILIKE '%' || $2 || '%') \
         ORDER BY c.campus_id DESC) t",
        &[util::opt(&auth.tenant_id), kw],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({"items": items, "total": items.len()}))))
}

pub async fn campus_create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let (Some(code), Some(name)) = (text_of(&body, "campus_code"), text_of(&body, "campus_name")) else {
        return Err(util::bad(locale, "bill.required"));
    };
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let dup = util::scalar(
        conn,
        "SELECT 1::text FROM ext_campus WHERE tenant_id = $1 AND campus_code = $2 AND del_flag = '0'",
        &[util::opt(&auth.tenant_id), util::opt(&code)],
    )
    .await?;
    if dup.is_some() {
        return Err(util::bad(locale, "bill.duplicate"));
    }
    let campus_id = util::next_id(conn, "ext_campus", "campus_id").await?;
    util::exec(
        conn,
        "INSERT INTO ext_campus (campus_id, tenant_id, campus_code, campus_name, address, manager_name, status, remark, create_time, update_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, $3, $4, $5, $6, 'ACTIVE', $7, now(), now(), '0')",
        &[
            util::opt(campus_id),
            util::opt(&auth.tenant_id),
            util::opt(&code),
            util::opt(&name),
            text_of(&body, "address"),
            text_of(&body, "manager_name"),
            text_of(&body, "remark"),
        ],
    )
    .await?;
    let row = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT campus_id, campus_code, campus_name, address, manager_name, status, remark, create_time FROM ext_campus WHERE campus_id = CAST($1 AS bigint)) t",
        &[util::opt(campus_id)],
    )
    .await?
    .unwrap_or(Value::Null);
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn campus_remove(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(campus_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let affected = util::exec(
        &mut conn,
        "UPDATE ext_campus SET del_flag = '1', update_time = now() WHERE campus_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[util::opt(campus_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    if affected == 0 {
        return Err(util::not_found(locale, "bill.not_found"));
    }
    Ok(Json(ApiEnvelope::ok(json!({"deleted": 1}))))
}

pub async fn station_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(params): Query<HashMap<String, String>>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, params.get("lang").map(String::as_str));
    let kw = params_text(&params, "keyword");
    let campus_id = params_text(&params, "campusId").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    let mut conn = state.pool.acquire().await?;
    let items = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT s.station_id, s.campus_id, c.campus_name, s.station_code, s.station_name, s.station_type, s.location, s.status, s.remark, s.create_time \
         FROM ext_station s LEFT JOIN ext_campus c ON c.campus_id = s.campus_id \
         WHERE s.tenant_id = $1 AND s.del_flag = '0' \
           AND (CAST($2 AS text) IS NULL OR s.station_code ILIKE '%' || $2 || '%' OR s.station_name ILIKE '%' || $2 || '%' OR COALESCE(s.location, '') ILIKE '%' || $2 || '%') \
           AND (CAST($3 AS bigint) = 0 OR s.campus_id = CAST($3 AS bigint)) \
         ORDER BY s.station_id DESC) t",
        &[util::opt(&auth.tenant_id), kw, util::opt(campus_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({"items": items, "total": items.len()}))))
}

pub async fn station_create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let (Some(code), Some(name)) = (text_of(&body, "station_code"), text_of(&body, "station_name")) else {
        return Err(util::bad(locale, "bill.required"));
    };
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let dup = util::scalar(
        conn,
        "SELECT 1::text FROM ext_station WHERE tenant_id = $1 AND station_code = $2 AND del_flag = '0'",
        &[util::opt(&auth.tenant_id), util::opt(&code)],
    )
    .await?;
    if dup.is_some() {
        return Err(util::bad(locale, "bill.duplicate"));
    }
    let station_id = util::next_id(conn, "ext_station", "station_id").await?;
    util::exec(
        conn,
        "INSERT INTO ext_station (station_id, tenant_id, campus_id, station_code, station_name, station_type, location, status, remark, create_time, update_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, $7, 'ACTIVE', $8, now(), now(), '0')",
        &[
            util::opt(station_id),
            util::opt(&auth.tenant_id),
            i64_of(&body, "campus_id").map(|v| v.to_string()),
            util::opt(&code),
            util::opt(&name),
            text_of(&body, "station_type").or_else(|| Some("WORKSTATION".to_string())),
            text_of(&body, "location"),
            text_of(&body, "remark"),
        ],
    )
    .await?;
    let row = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT station_id, campus_id, station_code, station_name, station_type, location, status, remark, create_time FROM ext_station WHERE station_id = CAST($1 AS bigint)) t",
        &[util::opt(station_id)],
    )
    .await?
    .unwrap_or(Value::Null);
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn station_remove(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(station_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let affected = util::exec(
        &mut conn,
        "UPDATE ext_station SET del_flag = '1', update_time = now() WHERE station_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[util::opt(station_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    if affected == 0 {
        return Err(util::not_found(locale, "bill.not_found"));
    }
    Ok(Json(ApiEnvelope::ok(json!({"deleted": 1}))))
}

// ==================== 报表模板 / 设计器预览与打印 ====================

static RPT_TEMPLATE_FIELDS: &[Field] = &[
    Field { col: "template_name", kind: Kind::Text, required: true },
    Field { col: "report_id", kind: Kind::Int, required: false },
    Field { col: "scene", kind: Kind::Text, required: false },
    Field { col: "config_json", kind: Kind::Text, required: true },
];
static RPT_TEMPLATE: BillSpec = BillSpec {
    table: "ext_rpt_template",
    pk: "template_id",
    no_col: "",
    no_letter: "RTPL",
    status_col: "",
    initial_status: "",
    editable: &[],
    select: "template_id, template_name, report_id, scene, config_json, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR template_name ILIKE '%' || $1 || '%' OR COALESCE(scene, '') ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: RPT_TEMPLATE_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};
bill_api!(RPT_TEMPLATE, rpt_tpl_list, rpt_tpl_get, rpt_tpl_create, rpt_tpl_update, rpt_tpl_remove, rpt_tpl_action);

fn normalize_columns(columns: &Value, rows: &[Value]) -> Vec<(String, String)> {
    let mut result = Vec::new();
    if let Some(arr) = columns.as_array() {
        for item in arr {
            match item {
                Value::String(field) => result.push((field.clone(), field.clone())),
                Value::Object(obj) => {
                    let field = obj
                        .get("field")
                        .and_then(Value::as_str)
                        .or_else(|| obj.get("col").and_then(Value::as_str))
                        .unwrap_or("")
                        .to_string();
                    if field.is_empty() {
                        continue;
                    }
                    let label = obj
                        .get("label")
                        .and_then(Value::as_str)
                        .unwrap_or(&field)
                        .to_string();
                    result.push((field, label));
                }
                _ => {}
            }
        }
    }
    if result.is_empty() {
        if let Some(Value::Object(obj)) = rows.first() {
            for key in obj.keys() {
                result.push((key.clone(), key.clone()));
            }
        }
    }
    result
}

fn render_html(title: &str, cols: &[(String, String)], rows: &[Value], chart_type: &str) -> String {
    let mut html = String::new();
    html.push_str("<!doctype html><html><head><meta charset=\"utf-8\">");
    html.push_str(&format!("<title>{}</title>", html_escape(title)));
    html.push_str("<style>body{font-family:sans-serif;padding:24px;color:#1f2937}h1{font-size:20px}table{border-collapse:collapse;width:100%;margin-top:16px}th,td{border:1px solid #cbd5f5;padding:6px 10px;font-size:13px;text-align:left}th{background:#eef2ff}.bar{display:inline-block;height:12px;background:#4f46e5;border-radius:2px}</style></head><body>");
    html.push_str(&format!("<h1>{}</h1>", html_escape(title)));
    if chart_type == "bar" {
        let max_value = rows
            .iter()
            .map(|row| {
                cols.first()
                    .and_then(|(field, _)| row.get(field))
                    .map(|v| fnum(Some(v)))
                    .unwrap_or(0.0)
            })
            .fold(0.0f64, f64::max)
            .max(1.0);
        html.push_str("<div class=\"chart\">");
        for row in rows.iter().take(20) {
            let label = cols.first().map(|(field, _)| row.get(field).map(|v| v.to_string()).unwrap_or_default()).unwrap_or_default();
            let value = cols.get(1).and_then(|(field, _)| row.get(field)).map(|v| fnum(Some(v))).unwrap_or(0.0);
            let width = ((value / max_value) * 240.0).round();
            html.push_str(&format!(
                "<div style=\"margin:4px 0;font-size:12px\">{} <span class=\"bar\" style=\"width:{:.0}px\"></span> {}</div>",
                html_escape(&label),
                width,
                value
            ));
        }
        html.push_str("</div>");
    }
    html.push_str("<table><thead><tr>");
    for (_, label) in cols {
        html.push_str(&format!("<th>{}</th>", html_escape(label)));
    }
    html.push_str("</tr></thead><tbody>");
    for row in rows {
        html.push_str("<tr>");
        for (field, _) in cols {
            let cell = match row.get(field) {
                Some(Value::Null) | None => String::new(),
                Some(Value::String(text)) => text.clone(),
                Some(other) => other.to_string(),
            };
            html.push_str(&format!("<td>{}</td>", html_escape(&cell)));
        }
        html.push_str("</tr>");
    }
    html.push_str("</tbody></table></body></html>");
    html
}

async fn report_rows(
    conn: &mut sqlx::PgConnection,
    report_id: i64,
    tenant: &str,
) -> Result<Vec<Value>, crate::error::ApiError> {
    let Some(sql_text) = util::scalar(
        conn,
        "SELECT draft_json FROM rpt_definition WHERE report_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[util::opt(report_id), util::opt(tenant)],
    )
    .await?
    else {
        return Ok(Vec::new());
    };
    let trimmed = sql_text.trim().trim_end_matches(';').trim().to_string();
    if !trimmed.to_lowercase().starts_with("select") {
        return Ok(Vec::new());
    }
    let wrapped = format!(
        "SELECT COALESCE(json_agg(row_to_json(t)), '[]'::json)::text FROM (SELECT * FROM ({trimmed}) _sub LIMIT 200) t"
    );
    let rows_text = util::scalar(conn, &wrapped, &[]).await?.unwrap_or_else(|| "[]".into());
    Ok(serde_json::from_str::<Vec<Value>>(&rows_text).unwrap_or_default())
}

pub async fn rpt_template_render(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(template_id): Path<i64>,
    Query(params): Query<HashMap<String, String>>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, params.get("lang").map(String::as_str));
    let mut conn = state.pool.acquire().await?;
    let Some(template) = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT template_id, template_name, report_id, scene, config_json \
         FROM ext_rpt_template WHERE template_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
        &[util::opt(template_id), util::opt(&auth.tenant_id)],
    )
    .await?
    else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    let config: Value = template
        .get("config_json")
        .and_then(Value::as_str)
        .and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or_else(|| json!({}));
    let report_id = params_text(&params, "reportId")
        .and_then(|v| v.parse::<i64>().ok())
        .or_else(|| template.get("report_id").and_then(util::value_as_i64))
        .or_else(|| config.get("reportId").and_then(util::value_as_i64));
    let rows = if let Some(rid) = report_id {
        report_rows(&mut conn, rid, &auth.tenant_id).await?
    } else {
        config
            .get("rows")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let title = config
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or_else(|| template.get("template_name").and_then(Value::as_str).unwrap_or("Report"));
    let chart_type = config.get("chartType").and_then(Value::as_str).unwrap_or("none");
    let cols = normalize_columns(config.get("columns").unwrap_or(&Value::Null), &rows);
    let html = render_html(title, &cols, &rows, chart_type);
    Ok(Json(ApiEnvelope::ok(json!({
        "templateId": template_id,
        "reportId": report_id,
        "scene": template.get("scene"),
        "rowCount": rows.len(),
        "columns": cols.iter().map(|(field, label)| json!({"field": field, "label": label})).collect::<Vec<_>>(),
        "html": html,
    }))))
}

pub async fn rpt_designer_preview(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let report_id = i64_of(&body, "report_id");
    let mut conn = state.pool.acquire().await?;
    let rows = if let Some(rid) = report_id {
        report_rows(&mut conn, rid, &auth.tenant_id).await?
    } else {
        body.get("rows").and_then(Value::as_array).cloned().unwrap_or_default()
    };
    let title = text_of(&body, "title").unwrap_or_else(|| "Report Preview".to_string());
    let chart_type = text_of(&body, "chart_type").unwrap_or_else(|| "none".to_string());
    let cols = normalize_columns(body.get("columns").unwrap_or(&Value::Null), &rows);
    let html = render_html(&title, &cols, &rows, &chart_type);
    Ok(Json(ApiEnvelope::ok(json!({
        "rowCount": rows.len(),
        "columns": cols.iter().map(|(field, label)| json!({"field": field, "label": label})).collect::<Vec<_>>(),
        "html": html,
    }))))
}

// ==================== 事件队列（RocketMQ 轻量替代） ====================

pub async fn event_publish(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let topic = text_of(&body, "topic").ok_or_else(|| util::bad(locale, "bill.required"))?;
    let payload_text = match body.get("payload") {
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
        None => return Err(util::bad(locale, "bill.required")),
    };
    let tag = text_of(&body, "tag");
    let consumer_group = text_of(&body, "consumer_group");
    let max_retry = i64_of(&body, "max_retry").unwrap_or(3).clamp(0, 20);
    let delay_seconds = i64_of(&body, "delay_seconds")
        .or_else(|| i64_of(&body, "delaySeconds"))
        .unwrap_or(0)
        .clamp(0, 86_400 * 30);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let message_id = util::next_id(conn, "ext_event_message", "message_id").await?;
    util::exec(
        conn,
        "INSERT INTO ext_event_message (message_id, tenant_id, topic, tag, payload, status, retry_count, max_retry, consumer_group, available_time, create_time, update_time) \
         VALUES (CAST($1 AS bigint), $2, $3, $4, $5, 'PENDING', 0, CAST($6 AS int), $7, \
            CASE WHEN CAST($8 AS bigint) > 0 THEN now() + (CAST($8 AS bigint) * interval '1 second') ELSE now() END, now(), now())",
        &[
            util::opt(message_id),
            util::opt(&auth.tenant_id),
            util::opt(&topic),
            tag.clone(),
            util::opt(&payload_text),
            util::opt(max_retry),
            consumer_group.clone(),
            util::opt(delay_seconds),
        ],
    )
    .await?;
    let row = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT message_id, topic, tag, payload, status, retry_count, max_retry, consumer_group, available_time, create_time \
         FROM ext_event_message WHERE message_id = CAST($1 AS bigint)) t",
        &[util::opt(message_id)],
    )
    .await?
    .unwrap_or(Value::Null);
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn event_consume(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let topic = text_of(&body, "topic");
    let limit = i64_of(&body, "limit").unwrap_or(10).clamp(1, 100);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT message_id, topic, tag, payload, status, retry_count, max_retry, consumer_group, available_time, create_time \
         FROM ext_event_message WHERE tenant_id = $1 AND status = 'PENDING' \
           AND (available_time IS NULL OR available_time <= now()) \
           AND (CAST($2 AS text) IS NULL OR topic = $2) ORDER BY message_id ASC LIMIT {limit}) t"
    );
    let items = util::rows(conn, &sql, &[util::opt(&auth.tenant_id), topic]).await?;
    for item in &items {
        if let Some(id) = item.get("message_id").and_then(util::value_as_i64) {
            util::exec(
                conn,
                "UPDATE ext_event_message SET status = 'CONSUMED', consumed_at = now(), update_time = now() \
                 WHERE message_id = CAST($1 AS bigint) AND tenant_id = $2",
                &[util::opt(id), util::opt(&auth.tenant_id)],
            )
            .await?;
        }
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"items": items, "consumed": items.len()}))))
}

pub async fn event_ack(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(message_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let affected = util::exec(
        &mut conn,
        "UPDATE ext_event_message SET status = 'CONSUMED', consumed_at = now(), update_time = now() \
         WHERE message_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(message_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    if affected == 0 {
        return Err(util::not_found(locale, "bill.not_found"));
    }
    Ok(Json(ApiEnvelope::ok(json!({"acked": 1}))))
}

pub async fn event_retry(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(message_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(row) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT message_id, retry_count, max_retry FROM ext_event_message \
         WHERE message_id = CAST($1 AS bigint) AND tenant_id = $2) t",
        &[util::opt(message_id), util::opt(&auth.tenant_id)],
    )
    .await?
    else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    let retry_count = row.get("retry_count").and_then(util::value_as_i64).unwrap_or(0) + 1;
    let max_retry = row.get("max_retry").and_then(util::value_as_i64).unwrap_or(3);
    let status = if retry_count > max_retry { "DEAD" } else { "PENDING" };
    util::exec(
        conn,
        "UPDATE ext_event_message SET retry_count = CAST($2 AS int), status = $3, update_time = now() WHERE message_id = CAST($1 AS bigint)",
        &[util::opt(message_id), util::opt(retry_count), util::opt(status)],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"messageId": message_id, "retryCount": retry_count, "status": status}))))
}

pub async fn event_stats(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let items = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT topic, status, COUNT(*) AS message_count FROM ext_event_message \
         WHERE tenant_id = $1 GROUP BY topic, status ORDER BY topic, status) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    let total = util::scalar(
        &mut conn,
        "SELECT COUNT(*)::text FROM ext_event_message WHERE tenant_id = $1",
        &[util::opt(&auth.tenant_id)],
    )
    .await?
    .unwrap_or_else(|| "0".into())
    .parse::<i64>()
    .unwrap_or(0);
    Ok(Json(ApiEnvelope::ok(json!({"items": items, "total": total}))))
}

/// Day 14：死信列表（GET /api/v1/erp/events/dead）
pub async fn event_dead_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let mut conn = state.pool.acquire().await?;
    const FILTER: &str = "tenant_id = $1 AND status = 'DEAD' \
        AND (CAST($2 AS text) IS NULL OR topic ILIKE '%' || $2 || '%' OR COALESCE(tag, '') ILIKE '%' || $2 || '%' \
             OR payload ILIKE '%' || $2 || '%')";
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM ext_event_message WHERE {FILTER}"),
        &[util::opt(&auth.tenant_id), kw.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".into())
    .parse::<i64>()
    .unwrap_or(0);
    let items = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT message_id, topic, tag, payload, status, retry_count, max_retry, \
                consumer_group, available_time, create_time, update_time, consumed_at \
             FROM ext_event_message WHERE {FILTER} ORDER BY message_id DESC \
             LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t"
        ),
        &[util::opt(&auth.tenant_id), kw, util::opt(page_size), util::opt((page - 1) * page_size)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "items": items,
        "total": total,
        "page": page,
        "page_size": page_size,
    }))))
}

/// Day 14：死信重放（POST /api/v1/erp/events/{id}/replay）——仅 DEAD 消息可重置为 PENDING、重试计数清零并立即可消费。
pub async fn event_replay(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(message_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(row) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT message_id, status FROM ext_event_message \
         WHERE message_id = CAST($1 AS bigint) AND tenant_id = $2) t",
        &[util::opt(message_id), util::opt(&auth.tenant_id)],
    )
    .await?
    else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    if row.get("status").and_then(Value::as_str) != Some("DEAD") {
        return Err(util::bad(locale, "bill.invalid_status"));
    }
    util::exec(
        conn,
        "UPDATE ext_event_message SET status = 'PENDING', retry_count = 0, available_time = now(), update_time = now() \
         WHERE message_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(message_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    let updated = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT message_id, topic, tag, payload, status, retry_count, max_retry, \
            consumer_group, available_time, create_time, update_time, consumed_at \
         FROM ext_event_message WHERE message_id = CAST($1 AS bigint)) t",
        &[util::opt(message_id)],
    )
    .await?
    .unwrap_or(Value::Null);
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"replayed": 1, "message": updated}))))
}

/// Day 93：投递记录查询参数（支持 `?messageId=` 过滤）。
#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryQuery {
    pub lang: Option<String>,
    pub page: Option<i64>,
    #[serde(alias = "pageNum")]
    pub page_num: Option<i64>,
    pub page_size: Option<i64>,
    #[serde(alias = "message_id")]
    pub message_id: Option<String>,
}

/// Day 98：事件订阅模式校验——允许精确值、`*`（全部）或末尾单个 `*` 的前缀通配（如 `so.*`、`wm.stock*`）。
fn valid_event_pattern(pattern: &str) -> bool {
    let p = pattern.trim();
    if p.is_empty() {
        return false;
    }
    match p.find('*') {
        None => true,
        Some(idx) => idx == p.len() - 1 && !p[..idx].contains('*'),
    }
}

/// Day 98：事件订阅 topic / tag 模式匹配：空值或 `*` 匹配全部；`prefix*` 前缀通配；其余精确匹配。
fn event_pattern_matches(pattern: Option<&str>, actual: Option<&str>) -> bool {
    let Some(pat) = pattern.map(str::trim).filter(|p| !p.is_empty()) else {
        return true;
    };
    let actual = actual.map(str::trim).unwrap_or("");
    if pat == "*" {
        return true;
    }
    if let Some(prefix) = pat.strip_suffix('*') {
        !prefix.is_empty() && actual.starts_with(prefix)
    } else {
        actual == pat
    }
}

/// Day 100：事件 handler 插件列表（GET /api/v1/erp/events/handlers）。
pub async fn event_handler_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let mut conn = state.pool.acquire().await?;
    const FILTER: &str = "tenant_id = $1 AND (CAST($2 AS text) IS NULL OR handler_code ILIKE '%' || $2 || '%' \
        OR COALESCE(remark, '') ILIKE '%' || $2 || '%')";
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM ext_event_handler_plugin WHERE {FILTER}"),
        &[util::opt(&auth.tenant_id), kw.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".into())
    .parse::<i64>()
    .unwrap_or(0);
    let items = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT plugin_id, handler_code, handler_type, config_json, enabled, remark, \
                create_time, update_time FROM ext_event_handler_plugin WHERE {FILTER} ORDER BY plugin_id DESC \
             LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t"
        ),
        &[util::opt(&auth.tenant_id), kw, util::opt(page_size), util::opt((page - 1) * page_size)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "items": items,
        "total": total,
        "page": page,
        "page_size": page_size,
    }))))
}

/// Day 100：注册/更新事件 handler 插件（POST /api/v1/erp/events/handlers，按 tenant+handler_code 幂等 upsert）。
/// `handler_type` 支持 HTTP_WEBHOOK / AUDIT / NOTICE；HTTP_WEBHOOK 需提供 `config`（至少含 http(s) url）。
pub async fn event_handler_create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let Some(raw_code) = text_of(&body, "handler_code") else {
        return Err(util::bad(locale, "bill.required"));
    };
    let handler_code = raw_code.trim().to_uppercase();
    if handler_code.is_empty()
        || handler_code.len() > 64
        || !handler_code.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        || matches!(handler_code.as_str(), "AUDIT" | "NOTICE" | "HTTP_WEBHOOK")
    {
        return Err(util::bad(locale, "evt.handler_invalid"));
    }
    let handler_type = text_of(&body, "handler_type")
        .unwrap_or_else(|| "HTTP_WEBHOOK".to_string())
        .trim()
        .to_uppercase();
    if !matches!(handler_type.as_str(), "AUDIT" | "NOTICE" | "HTTP_WEBHOOK") {
        return Err(util::bad(locale, "evt.handler_invalid"));
    }
    let config_json: Option<String> = match body.get("config").or_else(|| body.get("config_json")).or_else(|| body.get("configJson")) {
        Some(Value::String(text)) => Some(text.trim().to_string()).filter(|v| !v.is_empty()),
        Some(v) if !v.is_null() => Some(v.to_string()),
        _ => None,
    };
    if handler_type == "HTTP_WEBHOOK" {
        let valid = config_json
            .as_deref()
            .and_then(|text| serde_json::from_str::<Value>(text).ok())
            .and_then(|cfg| cfg.get("url").and_then(Value::as_str).map(|u| u.trim().starts_with("http://") || u.trim().starts_with("https://")))
            .unwrap_or(false);
        if !valid {
            return Err(util::bad(locale, "evt.handler_invalid"));
        }
    }
    let enabled = bool_of(&body, "enabled").unwrap_or(true);
    let remark = text_of(&body, "remark");
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let row = util::one(
        conn,
        "WITH u AS (INSERT INTO ext_event_handler_plugin (tenant_id, handler_code, handler_type, config_json, enabled, remark, create_time, update_time) \
             VALUES ($1, $2, $3, $4, CAST($5 AS boolean), $6, now(), now()) \
             ON CONFLICT (tenant_id, handler_code) DO UPDATE SET handler_type = EXCLUDED.handler_type, \
                 config_json = EXCLUDED.config_json, enabled = EXCLUDED.enabled, remark = EXCLUDED.remark, update_time = now() \
             RETURNING plugin_id, handler_code, handler_type, config_json, enabled, remark, create_time, update_time) \
         SELECT row_to_json(u)::text FROM u",
        &[
            util::opt(&auth.tenant_id),
            util::opt(&handler_code),
            util::opt(&handler_type),
            config_json,
            util::opt(enabled),
            remark,
        ],
    )
    .await?
    .unwrap_or(Value::Null);
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

/// Day 100：删除事件 handler 插件（DELETE /api/v1/erp/events/handlers/{id}）。
pub async fn event_handler_remove(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(plugin_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let affected = util::exec(
        &mut conn,
        "DELETE FROM ext_event_handler_plugin WHERE plugin_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(plugin_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    if affected == 0 {
        return Err(util::not_found(locale, "bill.not_found"));
    }
    Ok(Json(ApiEnvelope::ok(json!({"deleted": 1}))))
}

/// Day 93：事件订阅列表（GET /api/v1/erp/events/subscriptions）。
pub async fn event_subscription_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let mut conn = state.pool.acquire().await?;
    const FILTER: &str = "tenant_id = $1 AND (CAST($2 AS text) IS NULL OR name ILIKE '%' || $2 || '%' \
        OR topic ILIKE '%' || $2 || '%' OR handler ILIKE '%' || $2 || '%')";
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM ext_event_subscription WHERE {FILTER}"),
        &[util::opt(&auth.tenant_id), kw.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".into())
    .parse::<i64>()
    .unwrap_or(0);
    let items = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT subscription_id, name, topic, tag, handler, enabled, config_json, \
                create_time, update_time FROM ext_event_subscription WHERE {FILTER} \
             ORDER BY subscription_id DESC LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t"
        ),
        &[
            util::opt(&auth.tenant_id),
            kw,
            util::opt(page_size),
            util::opt((page - 1) * page_size),
        ],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "items": items,
        "total": total,
        "page": page,
        "page_size": page_size,
    }))))
}

/// Day 93：新建事件订阅（POST /api/v1/erp/events/subscriptions）。
pub async fn event_subscription_create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let name = text_of(&body, "name").ok_or_else(|| util::bad(locale, "bill.required"))?;
    let topic = text_of(&body, "topic").ok_or_else(|| util::bad(locale, "bill.required"))?;
    let tag = text_of(&body, "tag");
    if !valid_event_pattern(&topic) {
        return Err(util::bad(locale, "evt.invalid_pattern"));
    }
    if let Some(pattern) = tag.as_deref() {
        if !pattern.trim().is_empty() && !valid_event_pattern(pattern) {
            return Err(util::bad(locale, "evt.invalid_pattern"));
        }
    }
    let handler = text_of(&body, "handler").unwrap_or_else(|| "AUDIT".to_string());
    let enabled = bool_of(&body, "enabled").unwrap_or(true);
    // Day 100：订阅级配置（如 HTTP_WEBHOOK 的 url/headers/timeoutSec）。
    let config_json: Option<String> = match body.get("config").or_else(|| body.get("config_json")).or_else(|| body.get("configJson")) {
        Some(Value::String(text)) => Some(text.trim().to_string()).filter(|v| !v.is_empty()),
        Some(v) if !v.is_null() => Some(v.to_string()),
        _ => None,
    };
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let subscription_id = util::next_id(conn, "ext_event_subscription", "subscription_id").await?;
    util::exec(
        conn,
        "INSERT INTO ext_event_subscription (subscription_id, tenant_id, name, topic, tag, handler, enabled, config_json, create_time, update_time) \
         VALUES (CAST($1 AS bigint), $2, $3, $4, $5, $6, CAST($7 AS boolean), $8, now(), now())",
        &[
            util::opt(subscription_id),
            util::opt(&auth.tenant_id),
            util::opt(&name),
            util::opt(&topic),
            tag,
            util::opt(&handler),
            util::opt(enabled),
            config_json,
        ],
    )
    .await?;
    let row = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT subscription_id, name, topic, tag, handler, enabled, config_json, \
            create_time, update_time FROM ext_event_subscription \
         WHERE subscription_id = CAST($1 AS bigint) AND tenant_id = $2) t",
        &[util::opt(subscription_id), util::opt(&auth.tenant_id)],
    )
    .await?
    .unwrap_or(Value::Null);
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

/// Day 93：启停事件订阅（POST /api/v1/erp/events/subscriptions/{id}/toggle）。
pub async fn event_subscription_toggle(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(subscription_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let updated = util::one(
        conn,
        "WITH u AS (UPDATE ext_event_subscription SET enabled = NOT enabled, update_time = now() \
            WHERE subscription_id = CAST($1 AS bigint) AND tenant_id = $2 \
            RETURNING subscription_id, name, topic, tag, handler, enabled, create_time, update_time) \
         SELECT row_to_json(u)::text FROM u",
        &[util::opt(subscription_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    tx.commit().await?;
    let Some(row) = updated else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    Ok(Json(ApiEnvelope::ok(row)))
}

/// Day 93：删除事件订阅（DELETE /api/v1/erp/events/subscriptions/{id}）。
pub async fn event_subscription_remove(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(subscription_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let affected = util::exec(
        &mut conn,
        "DELETE FROM ext_event_subscription WHERE subscription_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(subscription_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    if affected == 0 {
        return Err(util::not_found(locale, "bill.not_found"));
    }
    Ok(Json(ApiEnvelope::ok(json!({"deleted": 1}))))
}

/// Day 93：投递记录列表（GET /api/v1/erp/events/deliveries，支持 ?messageId= 过滤）。
pub async fn event_delivery_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<DeliveryQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let page = query.page.or(query.page_num).unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).clamp(1, 200);
    let message_id = query
        .message_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|s| s.parse::<i64>().ok());
    let mut conn = state.pool.acquire().await?;
    const FILTER: &str = "tenant_id = $1 AND (CAST($2 AS text) IS NULL OR message_id = CAST($2 AS bigint))";
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM ext_event_delivery WHERE {FILTER}"),
        &[util::opt(&auth.tenant_id), message_id.map(|v| v.to_string())],
    )
    .await?
    .unwrap_or_else(|| "0".into())
    .parse::<i64>()
    .unwrap_or(0);
    let items = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT delivery_id, message_id, subscription_id, handler, status, \
                result, error, create_time FROM ext_event_delivery WHERE {FILTER} \
             ORDER BY delivery_id DESC LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t"
        ),
        &[
            util::opt(&auth.tenant_id),
            message_id.map(|v| v.to_string()),
            util::opt(page_size),
            util::opt((page - 1) * page_size),
        ],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "items": items,
        "total": total,
        "page": page,
        "page_size": page_size,
    }))))
}

/// NOTICE 处理器：往 sys_notice 写入一条站内通知，返回 notice_id。
async fn create_event_notice(
    conn: &mut sqlx::PgConnection,
    tenant_id: &str,
    topic: &str,
    payload: &str,
) -> Result<i64, String> {
    let notice_id = util::next_id(conn, "sys_notice", "notice_id")
        .await
        .map_err(|e| e.to_string())?;
    let title: String = format!("事件通知: {topic}").chars().take(50).collect();
    sqlx::query(
        "INSERT INTO sys_notice (notice_id, tenant_id, notice_title, notice_type, notice_content, status, \
            create_dept, create_by, create_time) \
         VALUES ($1, $2, $3, 'EVENT', convert_to($4, 'UTF8'), '0', 103, 1, now())",
    )
    .bind(notice_id)
    .bind(tenant_id)
    .bind(title)
    .bind(payload)
    .execute(&mut *conn)
    .await
    .map_err(|e| e.to_string())?;
    Ok(notice_id)
}

/// Day 100：HTTP_WEBHOOK handler——向配置的 URL POST `{topic, payload}` JSON，
/// 配置项：`url`（必填，http/https）、`headers`（可选自定义头对象）、`timeoutSec`（可选，1~30，默认 5）。
/// 2xx 视为成功（结果 `webhook:<status>`），非 2xx 或网络/超时失败返回错误。
async fn deliver_http_webhook(config_json: &str, topic: &str, payload: &str) -> Result<String, String> {
    let cfg: Value = serde_json::from_str(config_json).map_err(|e| format!("webhook config invalid: {e}"))?;
    let url = cfg
        .get("url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
        .ok_or_else(|| "webhook url missing or invalid".to_string())?;
    let timeout = cfg.get("timeoutSec").and_then(Value::as_u64).unwrap_or(5).clamp(1, 30);
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(timeout))
        .build()
        .map_err(|e| format!("webhook client error: {e}"))?;
    let payload_value: Value = serde_json::from_str(payload).unwrap_or_else(|_| Value::String(payload.to_string()));
    let mut req = client.post(url).json(&json!({"topic": topic, "payload": payload_value}));
    if let Some(headers) = cfg.get("headers").and_then(Value::as_object) {
        for (name, value) in headers {
            if let Some(text) = value.as_str() {
                req = req.header(name.as_str(), text);
            }
        }
    }
    let resp = req.send().await.map_err(|e| format!("webhook request failed: {e}"))?;
    let status = resp.status();
    if status.is_success() {
        Ok(format!("webhook:{}", status.as_u16()))
    } else {
        Err(format!("webhook failed: HTTP {}", status.as_u16()))
    }
}

/// Day 100：查订阅级 config_json（HTTP_WEBHOOK 配置或覆盖插件配置）。
async fn subscription_config(
    conn: &mut sqlx::PgConnection,
    subscription_id: Option<i64>,
) -> Result<Option<String>, String> {
    let Some(sid) = subscription_id else {
        return Ok(None);
    };
    sqlx::query_scalar::<_, Option<String>>("SELECT config_json FROM ext_event_subscription WHERE subscription_id = $1")
        .bind(sid)
        .fetch_optional(&mut *conn)
        .await
        .map_err(|e| e.to_string())
        .map(|row| row.flatten().map(|v| v.trim().to_string()).filter(|v| !v.is_empty()))
}

/// Day 99/100：事件 handler 统一执行入口（worker 与投递重放/补偿共用）。
/// 内置 AUDIT/NOTICE；`HTTP_WEBHOOK` 直接使用订阅 config_json；其余 handler 按 `ext_event_handler_plugin`
/// 插件表解析（按 handler_type 分发，订阅 config_json 含 url 时覆盖插件配置；未注册报 unknown handler）。
async fn run_event_handler(
    conn: &mut sqlx::PgConnection,
    tenant_id: &str,
    handler: &str,
    subscription_id: Option<i64>,
    topic: &str,
    payload: &str,
) -> Result<String, String> {
    match handler {
        "AUDIT" => Ok("audited".to_string()),
        "NOTICE" => match create_event_notice(conn, tenant_id, topic, payload).await {
            Ok(notice_id) => Ok(format!("noticed:{notice_id}")),
            Err(err) => Err(err),
        },
        "HTTP_WEBHOOK" => {
            let config = subscription_config(conn, subscription_id).await?;
            let Some(config) = config else {
                return Err("webhook config missing on subscription".to_string());
            };
            deliver_http_webhook(&config, topic, payload).await
        }
        other => {
            let plugin: Option<(String, Option<String>, bool)> = sqlx::query_as(
                "SELECT handler_type, config_json, enabled FROM ext_event_handler_plugin \
                 WHERE tenant_id = $1 AND handler_code = $2",
            )
            .bind(tenant_id)
            .bind(other)
            .fetch_optional(&mut *conn)
            .await
            .map_err(|e| e.to_string())?;
            let Some((handler_type, plugin_config, enabled)) = plugin else {
                return Err(format!("unknown handler: {other}"));
            };
            if !enabled {
                return Err(format!("handler disabled: {other}"));
            }
            let sub_config = subscription_config(conn, subscription_id).await?;
            match handler_type.as_str() {
                "AUDIT" => Ok("audited".to_string()),
                "NOTICE" => match create_event_notice(conn, tenant_id, topic, payload).await {
                    Ok(notice_id) => Ok(format!("noticed:{notice_id}")),
                    Err(err) => Err(err),
                },
                "HTTP_WEBHOOK" => {
                    let effective = sub_config
                        .filter(|c| c.contains("\"url\""))
                        .or(plugin_config)
                        .ok_or_else(|| "webhook config missing on plugin".to_string())?;
                    deliver_http_webhook(&effective, topic, payload).await
                }
                other_type => Err(format!("unknown handler type: {other_type}")),
            }
        }
    }
}

/// Day 99：按订阅维度取最新一次投递，统计仍未成功的订阅数（用于重放/补偿后判定消息能否置 CONSUMED）。
async fn count_unresolved_subscriptions(
    conn: &mut sqlx::PgConnection,
    tenant_id: &str,
    message_id: i64,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM ( \
            SELECT DISTINCT ON (subscription_id) status FROM ext_event_delivery \
            WHERE tenant_id = $1 AND message_id = $2 \
            ORDER BY subscription_id, delivery_id DESC \
         ) latest WHERE status <> 'SUCCESS'",
    )
    .bind(tenant_id)
    .bind(message_id)
    .fetch_one(&mut *conn)
    .await
}

/// Day 99：补偿判定——若该消息所有订阅的最新投递都已成功，则把消息置为 CONSUMED；否则保持原状态。
async fn refresh_event_message_after_compensation(
    conn: &mut sqlx::PgConnection,
    tenant_id: &str,
    message_id: i64,
) -> Result<(), sqlx::Error> {
    if count_unresolved_subscriptions(conn, tenant_id, message_id).await? == 0 {
        sqlx::query(
            "UPDATE ext_event_message SET status = 'CONSUMED', consumed_at = COALESCE(consumed_at, now()), update_time = now() \
             WHERE message_id = $1 AND tenant_id = $2 AND status <> 'CONSUMED'",
        )
        .bind(message_id)
        .bind(tenant_id)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}


#[derive(Debug, Deserialize)]
pub struct DeliveryStatsQuery {
    pub lang: Option<String>,
    #[serde(alias = "messageId")]
    pub message_id: Option<String>,
    #[serde(alias = "subscriptionId")]
    pub subscription_id: Option<String>,
    pub handler: Option<String>,
    pub topic: Option<String>,
}

fn delivery_rate(part: i64, total: i64) -> String {
    if total <= 0 {
        "0.0000".to_string()
    } else {
        format!("{:.4}", part as f64 / total as f64)
    }
}

fn body_i64(body: &Value, key: &str) -> Option<i64> {
    text_of(body, key).and_then(|text| text.parse::<i64>().ok())
}

fn body_bool(body: &Value, key: &str) -> bool {
    match body.get(key).or_else(|| body.get(super::bill::camel(key))) {
        Some(Value::Bool(v)) => *v,
        Some(Value::String(v)) => matches!(v.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes"),
        Some(Value::Number(v)) => v.as_i64().map(|n| n != 0).unwrap_or(false),
        _ => false,
    }
}

/// Day 110：事件投递统计（GET /api/v1/erp/events/deliveries/stats）。
/// 汇总投递总数、按状态计数、成功率、仍处失败的最新投递/消息数、最近失败时间，
/// 以及按 handler / topic 分组的重试与失败分布；支持 ?messageId=&subscriptionId=&handler=&topic= 过滤。
pub async fn event_delivery_stats(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<DeliveryStatsQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let message_id = query.message_id.as_deref().map(str::trim).filter(|s| !s.is_empty()).and_then(|s| s.parse::<i64>().ok());
    let subscription_id = query.subscription_id.as_deref().map(str::trim).filter(|s| !s.is_empty()).and_then(|s| s.parse::<i64>().ok());
    let handler = query.handler.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let topic = query.topic.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let mut conn = state.pool.acquire().await?;
    let result = event_delivery_stats_value(&mut conn, &auth.tenant_id, message_id, subscription_id, handler.as_deref(), topic.as_deref()).await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

async fn event_delivery_stats_value(
    conn: &mut sqlx::PgConnection,
    tenant_id: &str,
    message_id: Option<i64>,
    subscription_id: Option<i64>,
    handler: Option<&str>,
    topic: Option<&str>,
) -> Result<Value, sqlx::Error> {
    const FROM: &str = "FROM ext_event_delivery d \
        JOIN ext_event_message m ON m.message_id = d.message_id AND m.tenant_id = d.tenant_id \
        WHERE d.tenant_id = $1 \
          AND (CAST($2 AS text) IS NULL OR d.message_id = CAST($2 AS bigint)) \
          AND (CAST($3 AS text) IS NULL OR d.subscription_id = CAST($3 AS bigint)) \
          AND (CAST($4 AS text) IS NULL OR d.handler = $4) \
          AND (CAST($5 AS text) IS NULL OR m.topic ILIKE '%' || $5 || '%')";
    let params = [
        util::opt(tenant_id),
        message_id.map(|v| v.to_string()),
        subscription_id.map(|v| v.to_string()),
        handler.map(str::to_string),
        topic.map(str::to_string),
    ];
    let status_rows = util::rows(
        conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT COALESCE(d.status, '') AS status, COUNT(*)::bigint AS cnt {FROM} GROUP BY d.status) t"),
        &params,
    )
    .await?;
    let mut by_status = serde_json::Map::new();
    let mut total = 0i64;
    let mut success = 0i64;
    let mut failed = 0i64;
    let mut pending = 0i64;
    for row in status_rows {
        let status = row.get("status").and_then(Value::as_str).unwrap_or("").to_string();
        let cnt = row.get("cnt").and_then(util::value_as_i64).unwrap_or(0);
        total += cnt;
        match status.as_str() {
            "SUCCESS" => success += cnt,
            "FAILED" => failed += cnt,
            _ => pending += cnt,
        }
        by_status.insert(status, json!(cnt));
    }
    let latest_failed = util::rows(
        conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT * FROM ( \
                SELECT DISTINCT ON (d.message_id, d.subscription_id) d.delivery_id, d.message_id, d.subscription_id, d.status \
                {FROM} ORDER BY d.message_id, d.subscription_id, d.delivery_id DESC \
             ) latest WHERE latest.status = 'FAILED') t ORDER BY delivery_id"
        ),
        &params,
    )
    .await?;
    let retryable = latest_failed.len() as i64;
    let failed_messages: HashSet<i64> = latest_failed
        .iter()
        .filter_map(|row| row.get("message_id").and_then(util::value_as_i64))
        .collect();
    let latest_failure_time = util::scalar(
        conn,
        &format!("SELECT MAX(d.create_time)::text {FROM} AND d.status = 'FAILED'"),
        &params,
    )
    .await?;
    let handler_rows = util::rows(
        conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT COALESCE(d.handler, '') AS handler, COUNT(*)::bigint AS total, \
             COUNT(*) FILTER (WHERE d.status = 'SUCCESS')::bigint AS success, \
             COUNT(*) FILTER (WHERE d.status = 'FAILED')::bigint AS failed, \
             COUNT(*) FILTER (WHERE d.status NOT IN ('SUCCESS', 'FAILED'))::bigint AS pending \
             {FROM} GROUP BY d.handler ORDER BY failed DESC, total DESC, handler) t"
        ),
        &params,
    )
    .await?;
    let by_handler: Vec<Value> = handler_rows
        .into_iter()
        .map(|row| {
            let t = row.get("total").and_then(util::value_as_i64).unwrap_or(0);
            let ok = row.get("success").and_then(util::value_as_i64).unwrap_or(0);
            json!({
                "handler": row.get("handler").cloned().unwrap_or(Value::Null),
                "total": t,
                "success": ok,
                "failed": row.get("failed").and_then(util::value_as_i64).unwrap_or(0),
                "pending": row.get("pending").and_then(util::value_as_i64).unwrap_or(0),
                "successRate": delivery_rate(ok, t),
            })
        })
        .collect();
    let topic_rows = util::rows(
        conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT m.topic, COUNT(*)::bigint AS total, \
             COUNT(*) FILTER (WHERE d.status = 'SUCCESS')::bigint AS success, \
             COUNT(*) FILTER (WHERE d.status = 'FAILED')::bigint AS failed, \
             COUNT(*) FILTER (WHERE d.status NOT IN ('SUCCESS', 'FAILED'))::bigint AS pending, \
             COUNT(DISTINCT d.message_id) FILTER (WHERE d.status = 'FAILED')::bigint AS failed_messages \
             {FROM} GROUP BY m.topic ORDER BY failed DESC, total DESC, m.topic) t"
        ),
        &params,
    )
    .await?;
    let by_topic: Vec<Value> = topic_rows
        .into_iter()
        .map(|row| {
            let t = row.get("total").and_then(util::value_as_i64).unwrap_or(0);
            let ok = row.get("success").and_then(util::value_as_i64).unwrap_or(0);
            json!({
                "topic": row.get("topic").cloned().unwrap_or(Value::Null),
                "total": t,
                "success": ok,
                "failed": row.get("failed").and_then(util::value_as_i64).unwrap_or(0),
                "pending": row.get("pending").and_then(util::value_as_i64).unwrap_or(0),
                "failedMessages": row.get("failed_messages").and_then(util::value_as_i64).unwrap_or(0),
                "successRate": delivery_rate(ok, t),
            })
        })
        .collect();
    Ok(json!({
        "total": total,
        "success": success,
        "failed": failed,
        "pending": pending,
        "successRate": delivery_rate(success, total),
        "failedMessages": failed_messages.len(),
        "retryableDeliveries": retryable,
        "latestFailureTime": latest_failure_time,
        "byStatus": Value::Object(by_status),
        "byHandler": by_handler,
        "byTopic": by_topic,
    }))
}

/// Day 110：失败投递批量重试（POST /api/v1/erp/events/deliveries/retry-failed）。
/// 仅重试每个 (message_id, subscription_id) 的最新投递仍为 FAILED 的记录，避免重复补偿已成功的历史失败；
/// 支持 messageId / subscriptionId / handler / topic / limit(默认 50，1..=200) / dryRun。
/// 逐条独立事务重跑 handler 并追加新的投递记录（保留失败历史），全部成功后自动把消息补偿为 CONSUMED；
/// 返回 matched（符合条件总数）、retried、succeeded、failed、remaining 与逐条 items。
pub async fn event_delivery_retry_failed(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    raw: Bytes,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let _ = locale;
    let body: Value = if raw.is_empty() {
        json!({})
    } else {
        serde_json::from_slice(&raw).unwrap_or_else(|_| json!({}))
    };
    let limit = body_i64(&body, "limit").unwrap_or(50).clamp(1, 200);
    let dry_run = body_bool(&body, "dry_run");
    let message_id = body_i64(&body, "message_id").filter(|v| *v > 0);
    let subscription_id = body_i64(&body, "subscription_id").filter(|v| *v > 0);
    let handler = text_of(&body, "handler");
    let topic = text_of(&body, "topic");
    let params = [
        util::opt(&auth.tenant_id),
        message_id.map(|v| v.to_string()),
        subscription_id.map(|v| v.to_string()),
        handler.clone(),
        topic.clone(),
    ];
    let mut conn = state.pool.acquire().await?;
    const LATEST_FAILED: &str = "FROM ( \
        SELECT DISTINCT ON (d.message_id, d.subscription_id) d.delivery_id, d.message_id, d.subscription_id, \
               COALESCE(sub.handler, d.handler) AS handler, d.status, d.error, \
               m.topic, m.payload \
        FROM ext_event_delivery d \
        JOIN ext_event_message m ON m.message_id = d.message_id AND m.tenant_id = d.tenant_id \
        LEFT JOIN ext_event_subscription sub ON sub.subscription_id = d.subscription_id AND sub.tenant_id = d.tenant_id \
        WHERE d.tenant_id = $1 \
          AND (CAST($2 AS text) IS NULL OR d.message_id = CAST($2 AS bigint)) \
          AND (CAST($3 AS text) IS NULL OR d.subscription_id = CAST($3 AS bigint)) \
          AND (CAST($4 AS text) IS NULL OR COALESCE(sub.handler, d.handler) = $4) \
          AND (CAST($5 AS text) IS NULL OR m.topic ILIKE '%' || $5 || '%') \
        ORDER BY d.message_id, d.subscription_id, d.delivery_id DESC \
    ) latest WHERE latest.status = 'FAILED'";
    let matched = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text {LATEST_FAILED}"),
        &params,
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let candidates = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT delivery_id, message_id, subscription_id, handler, error, topic, payload \
             {LATEST_FAILED} ORDER BY delivery_id ASC LIMIT CAST($6 AS bigint)) t"
        ),
        &[
            util::opt(&auth.tenant_id),
            message_id.map(|v| v.to_string()),
            subscription_id.map(|v| v.to_string()),
            handler.clone(),
            topic.clone(),
            util::opt(limit),
        ],
    )
    .await?;
    if dry_run {
        let preview: Vec<Value> = candidates
            .iter()
            .map(|row| {
                json!({
                    "failedDeliveryId": row.get("delivery_id").and_then(util::value_as_i64),
                    "messageId": row.get("message_id").and_then(util::value_as_i64),
                    "subscriptionId": row.get("subscription_id").and_then(util::value_as_i64),
                    "handler": row.get("handler"),
                    "topic": row.get("topic"),
                    "error": row.get("error"),
                })
            })
            .collect();
        return Ok(Json(ApiEnvelope::ok(json!({
            "dryRun": true,
            "limit": limit,
            "matched": matched,
            "candidateCount": candidates.len(),
            "retried": 0,
            "succeeded": 0,
            "failed": 0,
            "remaining": matched,
            "candidates": preview,
            "items": [],
        }))));
    }
    let candidate_count = candidates.len() as i64;
    drop(conn);
    let mut items: Vec<Value> = Vec::new();
    let mut succeeded = 0i64;
    let mut failed = 0i64;
    for row in candidates {
        let failed_delivery_id = row.get("delivery_id").and_then(util::value_as_i64).unwrap_or(0);
        let message_id = row.get("message_id").and_then(util::value_as_i64).unwrap_or(0);
        let subscription_id = row.get("subscription_id").and_then(util::value_as_i64).unwrap_or(0);
        let row_handler = row.get("handler").and_then(Value::as_str).unwrap_or("").to_string();
        let topic = row.get("topic").and_then(Value::as_str).unwrap_or("").to_string();
        let payload = row.get("payload").and_then(Value::as_str).unwrap_or("").to_string();
        let mut tx = state.pool.begin().await?;
        let conn = &mut *tx;
        let outcome = run_event_handler(conn, &auth.tenant_id, &row_handler, Some(subscription_id), &topic, &payload).await;
        let new_delivery_id = util::next_id(conn, "ext_event_delivery", "delivery_id").await?;
        let (status, result, error) = match &outcome {
            Ok(text) => ("SUCCESS", Some(text.clone()), None),
            Err(err) => ("FAILED", None, Some(err.clone())),
        };
        util::exec(
            conn,
            "INSERT INTO ext_event_delivery (delivery_id, tenant_id, message_id, subscription_id, handler, status, result, error, create_time) \
             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), $5, $6, $7, $8, now())",
            &[
                util::opt(new_delivery_id),
                util::opt(&auth.tenant_id),
                util::opt(message_id),
                util::opt(subscription_id),
                util::opt(&row_handler),
                util::opt(status),
                result.clone(),
                error.clone(),
            ],
        )
        .await?;
        refresh_event_message_after_compensation(conn, &auth.tenant_id, message_id).await?;
        let message_status = util::scalar(
            conn,
            "SELECT status FROM ext_event_message WHERE message_id = CAST($1 AS bigint)",
            &[util::opt(message_id)],
        )
        .await?
        .unwrap_or_default();
        tx.commit().await?;
        if status == "SUCCESS" {
            succeeded += 1;
        } else {
            failed += 1;
        }
        items.push(json!({
            "failedDeliveryId": failed_delivery_id,
            "deliveryId": new_delivery_id,
            "messageId": message_id,
            "subscriptionId": subscription_id,
            "handler": row_handler,
            "status": status,
            "error": error,
            "messageStatus": message_status,
        }));
    }
    let retried = items.len() as i64;
    Ok(Json(ApiEnvelope::ok(json!({
        "dryRun": false,
        "limit": limit,
        "matched": matched,
        "candidateCount": candidate_count,
        "retried": retried,
        "succeeded": succeeded,
        "failed": failed,
        "remaining": (matched - retried).max(0),
        "items": items,
    }))))
}

/// Day 99：单条投递重放（POST /api/v1/erp/events/deliveries/{id}/replay）。
/// 仅 FAILED 投递可重放：同步重跑对应 handler，追加一条新的投递尝试记录（保留失败历史）；
/// 若该消息全部订阅的最新投递均成功，则自动把消息补偿为 CONSUMED。
pub async fn event_delivery_replay(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(delivery_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(row) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT d.delivery_id, d.message_id, d.subscription_id, \
                   COALESCE(sub.handler, d.handler) AS handler, d.status, \
                   m.topic, m.payload, m.status AS message_status \
            FROM ext_event_delivery d JOIN ext_event_message m ON m.message_id = d.message_id \
            LEFT JOIN ext_event_subscription sub ON sub.subscription_id = d.subscription_id \
            WHERE d.delivery_id = CAST($1 AS bigint) AND d.tenant_id = $2) t",
        &[util::opt(delivery_id), util::opt(&auth.tenant_id)],
    )
    .await?
    else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    if row.get("status").and_then(Value::as_str) != Some("FAILED") {
        return Err(util::bad(locale, "bill.invalid_status"));
    }
    let message_id = row.get("message_id").and_then(util::value_as_i64).unwrap_or(0);
    let subscription_id = row.get("subscription_id").and_then(util::value_as_i64).unwrap_or(0);
    let handler = row.get("handler").and_then(Value::as_str).unwrap_or("").to_string();
    let topic = row.get("topic").and_then(Value::as_str).unwrap_or("").to_string();
    let payload = row.get("payload").and_then(Value::as_str).unwrap_or("").to_string();

    let outcome = run_event_handler(conn, &auth.tenant_id, &handler, Some(subscription_id), &topic, &payload).await;
    let new_delivery_id = util::next_id(conn, "ext_event_delivery", "delivery_id").await?;
    let (status, result, error) = match &outcome {
        Ok(text) => ("SUCCESS", Some(text.clone()), None),
        Err(err) => ("FAILED", None, Some(err.clone())),
    };
    util::exec(
        conn,
        "INSERT INTO ext_event_delivery (delivery_id, tenant_id, message_id, subscription_id, handler, status, result, error, create_time) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), $5, $6, $7, $8, now())",
        &[
            util::opt(new_delivery_id),
            util::opt(&auth.tenant_id),
            util::opt(message_id),
            util::opt(subscription_id),
            util::opt(&handler),
            util::opt(status),
            result.clone(),
            error.clone(),
        ],
    )
    .await?;
    refresh_event_message_after_compensation(conn, &auth.tenant_id, message_id).await?;
    let new_delivery = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT delivery_id, message_id, subscription_id, handler, status, result, error, create_time \
         FROM ext_event_delivery WHERE delivery_id = CAST($1 AS bigint)) t",
        &[util::opt(new_delivery_id)],
    )
    .await?
    .unwrap_or(Value::Null);
    let message_status = util::scalar(
        conn,
        "SELECT status FROM ext_event_message WHERE message_id = CAST($1 AS bigint)",
        &[util::opt(message_id)],
    )
    .await?
    .unwrap_or_default();
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "replayed": 1,
        "delivery": new_delivery,
        "messageStatus": message_status,
    }))))
}

/// Day 99：消息级投递补偿（POST /api/v1/erp/events/{id}/compensate）。
/// 对 FAILED/PENDING 消息，按订阅重跑所有“最新一次投递仍失败”的 handler 并追加新投递记录；
/// 全部订阅的最新投递都成功后自动把消息置为 CONSUMED（完成补偿）。
pub async fn event_message_compensate(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(message_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(row) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT message_id, topic, payload, status FROM ext_event_message \
         WHERE message_id = CAST($1 AS bigint) AND tenant_id = $2) t",
        &[util::opt(message_id), util::opt(&auth.tenant_id)],
    )
    .await?
    else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    let status = row.get("status").and_then(Value::as_str).unwrap_or("");
    if status != "FAILED" && status != "PENDING" {
        return Err(util::bad(locale, "bill.invalid_status"));
    }
    let topic = row.get("topic").and_then(Value::as_str).unwrap_or("").to_string();
    let payload = row.get("payload").and_then(Value::as_str).unwrap_or("").to_string();

    let failed_subs: Vec<(i64, String)> = sqlx::query_as(
        "SELECT subscription_id, handler FROM ( \
            SELECT DISTINCT ON (d.subscription_id) d.subscription_id, \
                   COALESCE(sub.handler, d.handler) AS handler, d.status \
            FROM ext_event_delivery d \
            LEFT JOIN ext_event_subscription sub ON sub.subscription_id = d.subscription_id \
            WHERE d.tenant_id = $1 AND d.message_id = $2 \
            ORDER BY d.subscription_id, d.delivery_id DESC \
         ) latest WHERE status <> 'SUCCESS' ORDER BY subscription_id",
    )
    .bind(&auth.tenant_id)
    .bind(message_id)
    .fetch_all(&mut *conn)
    .await?;
    if failed_subs.is_empty() {
        return Err(util::bad(locale, "bill.invalid_status"));
    }

    let mut succeeded = 0i64;
    let mut failed = 0i64;
    for (subscription_id, handler) in &failed_subs {
        let outcome = run_event_handler(conn, &auth.tenant_id, handler, Some(*subscription_id), &topic, &payload).await;
        let delivery_id = util::next_id(conn, "ext_event_delivery", "delivery_id").await?;
        let (delivery_status, result, error) = match &outcome {
            Ok(text) => {
                succeeded += 1;
                ("SUCCESS", Some(text.clone()), None)
            }
            Err(err) => {
                failed += 1;
                ("FAILED", None, Some(err.clone()))
            }
        };
        util::exec(
            conn,
            "INSERT INTO ext_event_delivery (delivery_id, tenant_id, message_id, subscription_id, handler, status, result, error, create_time) \
             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), $5, $6, $7, $8, now())",
            &[
                util::opt(delivery_id),
                util::opt(&auth.tenant_id),
                util::opt(message_id),
                util::opt(subscription_id),
                util::opt(handler),
                util::opt(delivery_status),
                result,
                error,
            ],
        )
        .await?;
    }
    refresh_event_message_after_compensation(conn, &auth.tenant_id, message_id).await?;
    let message = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT message_id, topic, tag, payload, status, retry_count, max_retry, \
            consumer_group, available_time, create_time, update_time, consumed_at \
         FROM ext_event_message WHERE message_id = CAST($1 AS bigint)) t",
        &[util::opt(message_id)],
    )
    .await?
    .unwrap_or(Value::Null);
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "messageId": message_id,
        "compensated": failed_subs.len(),
        "succeeded": succeeded,
        "failed": failed,
        "messageStatus": message.get("status").cloned().unwrap_or(Value::Null),
        "message": message,
    }))))
}

/// Day 92/93：独立事件队列 worker 单轮消费（跨租户）。
/// 使用 `FOR UPDATE SKIP LOCKED` 原子领取到期 PENDING 消息，避免多实例重复消费；
/// Day 93 起按同租户启用订阅（topic 精确或 `*` 通配、tag 为空或相等）逐个分发 handler 并写投递回执：
/// Day 98 起 topic/tag 额外支持末尾 `*` 的前缀通配（如 `so.*`、`wm.stock*`）；
/// `AUDIT` 记回执、`NOTICE` 写站内通知，未知 handler/执行失败记 FAILED；
/// 每个订阅的成败彼此隔离（SAVEPOINT），全部成功置 CONSUMED，任一失败走 retry/backoff；
/// 无订阅匹配或 payload 非合法 JSON 时保持 Day 92 行为（合法 JSON 即 CONSUMED，非法走重试）。
pub async fn process_event_queue_once(pool: &sqlx::PgPool, limit: i64) -> Result<usize, String> {
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    let claimed: Vec<(i64, String, String, Option<String>, String, i32, i32)> = sqlx::query_as(
        "WITH c AS ( \
            SELECT message_id FROM ext_event_message \
            WHERE status = 'PENDING' AND (available_time IS NULL OR available_time <= now()) \
            ORDER BY available_time NULLS FIRST, message_id \
            LIMIT $1 FOR UPDATE SKIP LOCKED \
         ) \
         UPDATE ext_event_message m SET update_time = now() \
         FROM c WHERE m.message_id = c.message_id \
         RETURNING m.message_id, m.tenant_id, m.topic, m.tag, m.payload, \
                   COALESCE(m.retry_count, 0), COALESCE(m.max_retry, 3)",
    )
    .bind(limit.clamp(1, 200))
    .fetch_all(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;

    let mut processed = 0usize;
    for (message_id, tenant_id, topic, tag, payload, retry_count, max_retry) in &claimed {
        let payload_ok = serde_json::from_str::<Value>(payload).is_ok();
        let mut should_consume = payload_ok;
        if payload_ok {
            // Day 98：订阅匹配支持 topic/tag 末尾 `*` 前缀通配（如 tag=`so.*` 命中 `so.confirmed`）。
            let sub_rows: Vec<(i64, String, String, Option<String>)> = sqlx::query_as(
                "SELECT subscription_id, handler, topic, tag FROM ext_event_subscription \
                 WHERE tenant_id = $1 AND enabled = true ORDER BY subscription_id",
            )
            .bind(tenant_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
            let subs: Vec<(i64, String)> = sub_rows
                .into_iter()
                .filter(|(_, _, sub_topic, sub_tag)| {
                    event_pattern_matches(Some(sub_topic.as_str()), Some(topic.as_str()))
                        && event_pattern_matches(sub_tag.as_deref(), tag.as_deref())
                })
                .map(|(subscription_id, handler, _, _)| (subscription_id, handler))
                .collect();
            if !subs.is_empty() {
                should_consume = true;
                for (subscription_id, handler) in &subs {
                    sqlx::query("SAVEPOINT event_delivery")
                        .execute(&mut *tx)
                        .await
                        .map_err(|e| e.to_string())?;
                    let outcome: Result<String, String> =
                        run_event_handler(&mut tx, tenant_id, handler, Some(*subscription_id), topic, payload).await;
                    if outcome.is_ok() {
                        sqlx::query("RELEASE SAVEPOINT event_delivery")
                            .execute(&mut *tx)
                            .await
                            .map_err(|e| e.to_string())?;
                    } else {
                        sqlx::query("ROLLBACK TO SAVEPOINT event_delivery")
                            .execute(&mut *tx)
                            .await
                            .map_err(|e| e.to_string())?;
                        sqlx::query("RELEASE SAVEPOINT event_delivery")
                            .execute(&mut *tx)
                            .await
                            .map_err(|e| e.to_string())?;
                        should_consume = false;
                    }
                    let delivery_id = util::next_id(&mut tx, "ext_event_delivery", "delivery_id")
                        .await
                        .map_err(|e| e.to_string())?;
                    let (status, result, error) = match &outcome {
                        Ok(text) => ("SUCCESS", Some(text.clone()), None),
                        Err(err) => ("FAILED", None, Some(err.clone())),
                    };
                    sqlx::query(
                        "INSERT INTO ext_event_delivery (delivery_id, tenant_id, message_id, subscription_id, handler, status, result, error, create_time) \
                         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, now())",
                    )
                    .bind(delivery_id)
                    .bind(tenant_id)
                    .bind(message_id)
                    .bind(subscription_id)
                    .bind(handler)
                    .bind(status)
                    .bind(result)
                    .bind(error)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| e.to_string())?;
                    if let Err(err) = &outcome {
                        tracing::warn!(message_id, subscription_id, handler = %handler, %err, "event delivery failed");
                    }
                }
            }
        }

        if should_consume {
            sqlx::query(
                "UPDATE ext_event_message SET status = 'CONSUMED', consumed_at = now(), update_time = now() \
                 WHERE message_id = $1",
            )
            .bind(message_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
            tracing::info!(message_id, tenant_id = %tenant_id, "event queue worker consumed message");
        } else {
            let next_retry = retry_count + 1;
            if next_retry >= *max_retry {
                sqlx::query(
                    "UPDATE ext_event_message SET status = 'FAILED', retry_count = $2, update_time = now() \
                     WHERE message_id = $1",
                )
                .bind(message_id)
                .bind(next_retry)
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
                tracing::warn!(message_id, "event queue worker moved message to FAILED");
            } else {
                sqlx::query(
                    "UPDATE ext_event_message SET status = 'PENDING', retry_count = $2, \
                     available_time = now() + (CAST($2 AS bigint) * interval '30 seconds'), update_time = now() \
                     WHERE message_id = $1",
                )
                .bind(message_id)
                .bind(next_retry)
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
            }
        }
        processed += 1;
    }
    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(processed)
}

// ==================== 部署安全自检 ====================

pub async fn security_posture(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, query.lang.as_deref());
    let env_mode = std::env::var("HEDE_ERP_ENV").unwrap_or_else(|_| "development".to_string());
    let production = crate::security::is_production();
    let captcha_debug = crate::security::env_flag("HEDE_ERP_CAPTCHA_DEBUG");
    let jwt_secret = std::env::var("HEDE_ERP_JWT_SECRET").unwrap_or_default();
    let jwt_custom = !jwt_secret.is_empty() && !jwt_secret.contains("dev-secret") && jwt_secret.len() >= 32;
    let cors_set = std::env::var("HEDE_ERP_CORS_ORIGINS").map(|v| !v.trim().is_empty()).unwrap_or(false);
    let webhook_private = crate::security::env_flag("HEDE_ERP_WEBHOOK_ALLOW_PRIVATE");
    let redis_ok = state.cache.backend_name() == "redis";
    let demo_disabled = crate::security::env_flag("HEDE_ERP_DISABLE_DEMO_ACCOUNTS");
    let checks = json!([
        {"key": "captchaDebug", "ok": !captcha_debug, "title": t(loc, "security.check.captchaDebug")},
        {"key": "jwtSecret", "ok": jwt_custom, "title": t(loc, "security.check.jwtSecret")},
        {"key": "corsOrigins", "ok": cors_set, "title": t(loc, "security.check.corsOrigins")},
        {"key": "webhookPrivate", "ok": !webhook_private, "title": t(loc, "security.check.webhookPrivate")},
        {"key": "redis", "ok": redis_ok, "title": t(loc, "security.check.redis")},
        {"key": "demoAccounts", "ok": demo_disabled || !production, "title": t(loc, "security.check.demoAccounts")},
    ]);
    let arr = checks.as_array().cloned().unwrap_or_default();
    let passed = arr
        .iter()
        .filter(|item| item.get("ok").and_then(Value::as_bool).unwrap_or(false))
        .count();
    let score = if arr.is_empty() { 0 } else { (passed * 100 / arr.len()) as i64 };
    Ok(Json(ApiEnvelope::ok(json!({
        "env": env_mode,
        "production": production,
        "score": score,
        "passed": passed,
        "total": arr.len(),
        "checks": checks,
        "deployNotes": [
            t(loc, "security.note.env"),
            t(loc, "security.note.secret"),
            t(loc, "security.note.network")
        ],
    }))))
}

#[allow(dead_code)]
fn _keep_status(_: StatusCode) {}
