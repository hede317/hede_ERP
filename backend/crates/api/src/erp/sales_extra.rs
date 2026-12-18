//! 销售完整版：客户信用额度占用（so_credit_usage）。
//! 冻结（FROZEN，新建默认，frozen_amount=amount）→ 使用（USED，used_amount=amount，used_time 记当前）或 释放（RELEASED，release_time 记当前）；
//! 仅 FROZEN 状态允许修改金额/销售订单或删除。表无 del_flag，删除为物理删除。

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use hede_ERP_common::i18n::Locale;
use hede_ERP_common::ApiEnvelope;
use serde_json::{json, Value};

use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::routes::AppState;

use super::bill::camel;
use super::util::{self, ListQuery};

fn body_text(body: &Value, key: &str) -> Option<String> {
    let camel_key = camel(key);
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

const CREDIT_ROW: &str = "SELECT row_to_json(t)::text FROM ( \
    SELECT u.usage_id, u.client_id, \
           (SELECT c.client_name FROM bd_client c WHERE c.client_id = u.client_id) AS client_name, \
           u.so_id, u.amount, u.status, u.freeze_time, u.used_time, u.release_time, \
           u.frozen_amount, u.used_amount, u.create_time \
    FROM so_credit_usage u WHERE u.usage_id = CAST($1 AS bigint)) t";

async fn credit_row(conn: &mut sqlx::PgConnection, locale: Locale, usage_id: i64) -> Result<Value, ApiError> {
    util::one(conn, CREDIT_ROW, &[util::opt(usage_id)])
        .await?
        .ok_or_else(|| util::not_found(locale, "bill.not_found"))
}

pub async fn credit_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let status = query.status();
    let mut conn = state.pool.acquire().await?;
    const FILTER: &str = "(CAST($1 AS text) IS NULL OR CAST(u.usage_id AS text) ILIKE '%' || $1 || '%' OR u.status ILIKE '%' || $1 || '%' \
        OR EXISTS (SELECT 1 FROM bd_client c WHERE c.client_id = u.client_id AND (c.client_name ILIKE '%' || $1 || '%' OR c.client_code ILIKE '%' || $1 || '%'))) \
        AND (CAST($2 AS text) IS NULL OR u.status = $2)";
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM so_credit_usage u WHERE {FILTER}"),
        &[kw.clone(), status.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT u.usage_id, u.client_id, \
            (SELECT c.client_name FROM bd_client c WHERE c.client_id = u.client_id) AS client_name, \
            u.so_id, u.amount, u.status, u.freeze_time, u.used_time, u.release_time, u.frozen_amount, u.used_amount, u.create_time \
         FROM so_credit_usage u WHERE {FILTER} ORDER BY u.usage_id DESC \
         LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t"
    );
    let items = util::rows(
        &mut conn,
        &sql,
        &[kw, status, util::opt(page_size), util::opt((page - 1) * page_size)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "items": items,
        "total": total,
        "page": page,
        "page_size": page_size,
    }))))
}

pub async fn credit_create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let Some(client_id) = body_text(&body, "client_id").and_then(|t| t.parse::<i64>().ok()) else {
        return Err(util::bad(locale, "bill.required"));
    };
    let Some(amount_text) = body_text(&body, "amount") else {
        return Err(util::bad(locale, "bill.required"));
    };
    let Some(amount) = util::parse_scaled(&amount_text, 6) else {
        return Err(util::bad(locale, "bill.required"));
    };
    if amount <= 0 {
        return Err(util::bad(locale, "bill.required"));
    }
    // so_credit_usage.so_id 为 NOT NULL：未关联销售订单时写 0
    let so_id = body_text(&body, "so_id").and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let exists = util::scalar(
        conn,
        "SELECT 1::text FROM bd_client WHERE client_id = CAST($1 AS bigint)",
        &[util::opt(client_id)],
    )
    .await?;
    if exists.is_none() {
        return Err(util::bad(locale, "bill.lookup_invalid"));
    }
    let usage_id = util::next_id(conn, "so_credit_usage", "usage_id").await?;
    let amount_str = util::format_scaled(amount, 6);
    util::exec(
        conn,
        "INSERT INTO so_credit_usage (usage_id, tenant_id, client_id, so_id, amount, status, freeze_time, frozen_amount, used_amount, create_dept, create_by, create_time) \
         VALUES (CAST($1 AS bigint), '000000', CAST($2 AS bigint), CAST($3 AS bigint), CAST($4 AS numeric), 'FROZEN', now(), CAST($4 AS numeric), 0, 103, 1, now())",
        &[util::opt(usage_id), util::opt(client_id), util::opt(so_id), util::opt(&amount_str)],
    )
    .await?;
    let row = credit_row(conn, locale, usage_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

async fn credit_status(conn: &mut sqlx::PgConnection, locale: Locale, usage_id: i64) -> Result<String, ApiError> {
    util::scalar(
        conn,
        "SELECT status::text FROM so_credit_usage WHERE usage_id = CAST($1 AS bigint)",
        &[util::opt(usage_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "bill.not_found"))
}

pub async fn credit_update(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(usage_id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    if credit_status(conn, locale, usage_id).await? != "FROZEN" {
        return Err(util::bad(locale, "bill.locked"));
    }
    let current = credit_row(conn, locale, usage_id).await?;
    let amount_text = match body_text(&body, "amount") {
        Some(text) => Some(text),
        None => current.get("amount").map(|v| v.to_string()),
    };
    let amount = amount_text
        .as_deref()
        .and_then(|t| util::parse_scaled(t, 6))
        .filter(|v| *v > 0)
        .ok_or_else(|| util::bad(locale, "bill.line_invalid"))?;
    let amount_str = util::format_scaled(amount, 6);
    let so_id = match body_text(&body, "so_id") {
        Some(text) => text.parse::<i64>().ok().unwrap_or(0),
        None => current.get("so_id").and_then(util::value_as_i64).unwrap_or(0),
    };
    util::exec(
        conn,
        "UPDATE so_credit_usage SET amount = CAST($2 AS numeric), frozen_amount = CAST($2 AS numeric), so_id = CAST($3 AS bigint), update_time = now() WHERE usage_id = CAST($1 AS bigint)",
        &[util::opt(usage_id), util::opt(&amount_str), util::opt(so_id)],
    )
    .await?;
    let row = credit_row(conn, locale, usage_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn credit_action(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((usage_id, action)): Path<(i64, String)>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let status = credit_status(conn, locale, usage_id).await?;
    if status != "FROZEN" {
        return Err(util::bad(locale, "bill.invalid_status"));
    }
    match action.as_str() {
        "use" => {
            util::exec(
                conn,
                "UPDATE so_credit_usage SET status = 'USED', used_time = now(), used_amount = amount, frozen_amount = 0, update_time = now() WHERE usage_id = CAST($1 AS bigint)",
                &[util::opt(usage_id)],
            )
            .await?;
        }
        "release" => {
            util::exec(
                conn,
                "UPDATE so_credit_usage SET status = 'RELEASED', release_time = now(), frozen_amount = 0, update_time = now() WHERE usage_id = CAST($1 AS bigint)",
                &[util::opt(usage_id)],
            )
            .await?;
        }
        _ => return Err(util::bad(locale, "bill.invalid_status")),
    }
    let row = credit_row(conn, locale, usage_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn credit_remove(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(usage_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    if credit_status(conn, locale, usage_id).await? != "FROZEN" {
        return Err(util::bad(locale, "bill.locked"));
    }
    util::exec(
        conn,
        "DELETE FROM so_credit_usage WHERE usage_id = CAST($1 AS bigint)",
        &[util::opt(usage_id)],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": 1 }))))
}
