//! 多语言特色：翻译工作台后端（`/api/v1/system/i18n/*`，权限 `system:translation:manage` 或 admin）。
//!
//! - `GET  /coverage`：六语言 × 各命名空间的词条覆盖率（缺失数、总条数）
//! - `GET  /entries` ：按命名空间分页列出词条，每个键返回六语言文本（缺失为 null），支持关键字搜索
//! - `PUT  /entries` ：新增或更新单条译文（upsert，写入 `sys_i18n_entry`）

use std::collections::HashMap;

use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::routing::get;
use axum::{Json, Router};
use hede_ERP_common::i18n::{t, Locale};
use hede_ERP_common::ApiEnvelope;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use sqlx::Row;

use crate::erp::util;
use crate::error::ApiResult;
use crate::locale;
use crate::routes::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/coverage", get(coverage))
        .route(
            "/entries",
            get(list_entries).put(upsert_entry).delete(delete_entry),
        )
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct EntryQuery {
    pub lang: Option<String>,
    pub namespace: Option<String>,
    pub keyword: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

pub async fn coverage(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<EntryQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let rows = sqlx::query(
        "SELECT locale, namespace, COUNT(*)::bigint AS cnt FROM sys_i18n_entry GROUP BY locale, namespace",
    )
    .fetch_all(&mut *conn)
    .await?;
    let key_rows = sqlx::query(
        "SELECT namespace, COUNT(DISTINCT entity_key)::bigint AS keys FROM sys_i18n_entry \
         GROUP BY namespace ORDER BY namespace",
    )
    .fetch_all(&mut *conn)
    .await?;

    let mut counts: HashMap<(String, String), i64> = HashMap::new();
    let mut totals: HashMap<String, i64> = HashMap::new();
    let mut grand: i64 = 0;
    for row in rows {
        let loc: String = row.try_get("locale").unwrap_or_default();
        let ns: String = row.try_get("namespace").unwrap_or_default();
        let cnt: i64 = row.try_get("cnt").unwrap_or(0);
        counts.insert((ns, loc.clone()), cnt);
        *totals.entry(loc).or_insert(0) += cnt;
        grand += cnt;
    }
    let mut namespaces = Vec::new();
    for row in key_rows {
        let ns: String = row.try_get("namespace").unwrap_or_default();
        let keys: i64 = row.try_get("keys").unwrap_or(0);
        let mut locale_map = Map::new();
        for item in Locale::ALL {
            let cnt = counts
                .get(&(ns.clone(), item.code().to_string()))
                .copied()
                .unwrap_or(0);
            locale_map.insert(item.code().to_string(), json!(cnt));
        }
        namespaces.push(json!({"namespace": ns, "keys": keys, "locales": Value::Object(locale_map)}));
    }
    let total_keys: i64 = namespaces
        .iter()
        .map(|item| item.get("keys").and_then(Value::as_i64).unwrap_or(0))
        .sum();
    let mut locale_totals = Map::new();
    let mut locale_missing = Map::new();
    for item in Locale::ALL {
        let total = totals.get(item.code()).copied().unwrap_or(0);
        locale_totals.insert(item.code().to_string(), json!(total));
        locale_missing.insert(item.code().to_string(), json!((total_keys - total).max(0)));
    }
    Ok(Json(ApiEnvelope::ok(json!({
        "namespaces": namespaces,
        "totals": Value::Object(locale_totals),
        "missing": Value::Object(locale_missing),
        "keyCount": total_keys,
        "entriesTotal": grand,
        "locales": Locale::ALL
            .iter()
            .map(|item| json!({
                "code": item.code(),
                "short": item.short(),
                "native": item.native_name(),
                "english": item.english_name(),
                "rtl": item.is_rtl(),
            }))
            .collect::<Vec<_>>(),
    }))))
}

const KEY_FILTER: &str = "namespace = $1 AND (CAST($2 AS text) IS NULL \
    OR entity_key ILIKE '%' || $2 || '%' \
    OR EXISTS (SELECT 1 FROM sys_i18n_entry e2 WHERE e2.namespace = sys_i18n_entry.namespace \
               AND e2.entity_key = sys_i18n_entry.entity_key AND e2.text ILIKE '%' || $2 || '%'))";

pub async fn list_entries(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<EntryQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let namespace = query.namespace.unwrap_or_default().trim().to_string();
    if namespace.is_empty() {
        return Err(util::bad(locale, "sys.i18n_required"));
    }
    let keyword = query
        .keyword
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).clamp(1, 100);
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(DISTINCT entity_key)::text FROM sys_i18n_entry WHERE {KEY_FILTER}"),
        &[util::opt(&namespace), keyword.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let key_sql = format!(
        "SELECT DISTINCT entity_key FROM sys_i18n_entry WHERE {KEY_FILTER} \
         ORDER BY entity_key LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)"
    );
    let key_rows = sqlx::query(sqlx::AssertSqlSafe(key_sql))
        .bind(&namespace)
        .bind(&keyword)
        .bind(page_size)
        .bind((page - 1) * page_size)
        .fetch_all(&mut *conn)
        .await?;
    let keys: Vec<String> = key_rows
        .into_iter()
        .filter_map(|row| row.try_get::<String, _>("entity_key").ok())
        .collect();
    let mut items: Vec<Value> = keys
        .iter()
        .map(|key| {
            let mut texts = Map::new();
            for item in Locale::ALL {
                texts.insert(item.code().to_string(), Value::Null);
            }
            json!({"namespace": namespace, "entityKey": key, "texts": Value::Object(texts)})
        })
        .collect();
    if !keys.is_empty() {
        let entries = sqlx::query(
            "SELECT entity_key, locale, text FROM sys_i18n_entry WHERE namespace = $1 AND entity_key = ANY($2)",
        )
        .bind(&namespace)
        .bind(&keys)
        .fetch_all(&mut *conn)
        .await?;
        for row in entries {
            let key: String = row.try_get("entity_key").unwrap_or_default();
            let loc: String = row.try_get("locale").unwrap_or_default();
            let text: String = row.try_get("text").unwrap_or_default();
            if let Some(item) = items
                .iter_mut()
                .find(|item| item.get("entityKey").and_then(Value::as_str) == Some(key.as_str()))
            {
                if let Some(texts) = item.get_mut("texts").and_then(Value::as_object_mut) {
                    texts.insert(loc, Value::String(text));
                }
            }
        }
    }
    Ok(Json(ApiEnvelope::ok(json!({
        "namespace": namespace,
        "items": items,
        "total": total,
        "page": page,
        "page_size": page_size,
    }))))
}

pub async fn upsert_entry(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<EntryQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let namespace = body
        .get("namespace")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let entity_key = body
        .get("entityKey")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let locale_raw = body
        .get("locale")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let text = body
        .get("text")
        .and_then(Value::as_str)
        .map(|value| value.trim().to_string())
        .unwrap_or_default();
    if namespace.is_empty() || entity_key.is_empty() || locale_raw.is_empty() || text.is_empty() {
        return Err(util::bad(locale, "sys.i18n_required"));
    }
    if namespace.len() > 40
        || !namespace
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    {
        return Err(util::bad(locale, "sys.i18n_bad_namespace"));
    }
    let Some(target) = Locale::from_code(&locale_raw) else {
        return Err(util::bad(locale, "sys.i18n_bad_locale"));
    };
    if entity_key.chars().count() > 120 || text.chars().count() > 500 {
        return Err(util::bad(locale, "sys.i18n_too_long"));
    }
    let mut conn = state.pool.acquire().await?;
    util::exec(
        &mut conn,
        "INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES ($1, $2, $3, $4) \
         ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text",
        &[
            util::opt(&namespace),
            util::opt(&entity_key),
            util::opt(target.code()),
            util::opt(&text),
        ],
    )
    .await?;
    let _ = t;
    Ok(Json(ApiEnvelope::ok(json!({
        "namespace": namespace,
        "entityKey": entity_key,
        "locale": target.code(),
        "text": text,
    }))))
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DeleteQuery {
    pub lang: Option<String>,
    pub namespace: Option<String>,
    pub entity_key: Option<String>,
    pub locale: Option<String>,
}

/// 删除某条译文（`?namespace=&entityKey=&locale=`），返回受影响行数。
pub async fn delete_entry(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<DeleteQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let namespace = query.namespace.unwrap_or_default().trim().to_string();
    let entity_key = query.entity_key.unwrap_or_default().trim().to_string();
    let locale_raw = query.locale.unwrap_or_default().trim().to_string();
    if namespace.is_empty() || entity_key.is_empty() || locale_raw.is_empty() {
        return Err(util::bad(locale, "sys.i18n_required"));
    }
    let Some(target) = Locale::from_code(&locale_raw) else {
        return Err(util::bad(locale, "sys.i18n_bad_locale"));
    };
    let mut conn = state.pool.acquire().await?;
    let affected = util::exec(
        &mut conn,
        "DELETE FROM sys_i18n_entry WHERE namespace = $1 AND entity_key = $2 AND locale = $3",
        &[
            util::opt(&namespace),
            util::opt(&entity_key),
            util::opt(target.code()),
        ],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": affected}))))
}


pub async fn public_locales() -> ApiResult<Value> {
    Ok(Json(ApiEnvelope::ok(json!({
        "locales": Locale::ALL
            .iter()
            .map(|item| json!({
                "code": item.code(),
                "short": item.short(),
                "native": item.native_name(),
                "english": item.english_name(),
                "rtl": item.is_rtl(),
            }))
            .collect::<Vec<_>>(),
    }))))
}
