//! 销售完整版：客户信用额度占用（so_credit_usage）。
//! 冻结（FROZEN，新建默认，frozen_amount=amount）→ 使用（USED，used_amount=amount，used_time 记当前）或 释放（RELEASED，release_time 记当前）；
//! 仅 FROZEN 状态允许修改金额/销售订单或删除。表无 del_flag，删除为物理删除。

use std::collections::HashMap;

use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use hede_ERP_common::i18n::Locale;
use hede_ERP_common::ApiEnvelope;
use serde_json::{json, Value};

use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::rbac::AuthContext;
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
    Extension(auth): Extension<AuthContext>,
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
        "SELECT 1::text FROM bd_client WHERE client_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(client_id), util::opt(&auth.tenant_id)],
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
         VALUES (CAST($1 AS bigint), $5, CAST($2 AS bigint), CAST($3 AS bigint), CAST($4 AS numeric), 'FROZEN', now(), CAST($4 AS numeric), 0, 103, 1, now())",
        &[util::opt(usage_id), util::opt(client_id), util::opt(so_id), util::opt(&amount_str), util::opt(&auth.tenant_id)],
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

// ---------------------------------------------------------------------------
// Day 13：客户信用额度配置（bd_client_credit）与信用占用汇总
// ---------------------------------------------------------------------------

fn body_i64(body: &Value, key: &str) -> Option<i64> {
    body_text(body, key).and_then(|text| text.parse::<i64>().ok())
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn value_f64(row: &Value, key: &str) -> f64 {
    match row.get(key) {
        Some(Value::String(text)) => text.trim().parse::<f64>().unwrap_or(0.0),
        Some(Value::Number(number)) => number.as_f64().unwrap_or(0.0),
        _ => 0.0,
    }
}

const LIMIT_ROW: &str = "SELECT row_to_json(t)::text FROM ( \
    SELECT credit_id, client_id, client_code, client_name, client_credit, client_time, client_level, client_score, create_time, update_time \
    FROM bd_client_credit WHERE credit_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t";

async fn credit_limit_row(
    conn: &mut sqlx::PgConnection,
    locale: Locale,
    credit_id: i64,
    tenant: &str,
) -> Result<Value, ApiError> {
    util::one(conn, LIMIT_ROW, &[util::opt(credit_id), util::opt(tenant)])
        .await?
        .ok_or_else(|| util::not_found(locale, "bill.not_found"))
}

/// 信用额度列表：GET /api/v1/erp/so/credit-limits
pub async fn credit_limit_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let mut conn = state.pool.acquire().await?;
    const FILTER: &str = "tenant_id = $1 AND del_flag = '0' AND (CAST($2 AS text) IS NULL \
        OR client_code ILIKE '%' || $2 || '%' OR client_name ILIKE '%' || $2 || '%')";
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM bd_client_credit WHERE {FILTER}"),
        &[util::opt(&auth.tenant_id), kw.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT credit_id, client_id, client_code, client_name, client_credit, \
            client_time, client_level, client_score, create_time, update_time \
         FROM bd_client_credit WHERE {FILTER} ORDER BY credit_id DESC LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t"
    );
    let items = util::rows(
        &mut conn,
        &sql,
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

/// 新增客户信用额度配置：POST /api/v1/erp/so/credit-limits
pub async fn credit_limit_create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let Some(client_id) = body_i64(&body, "client_id") else {
        return Err(util::bad(locale, "bill.required"));
    };
    let Some(limit) = body_i64(&body, "client_credit") else {
        return Err(util::bad(locale, "bill.required"));
    };
    if limit < 0 {
        return Err(util::bad(locale, "bill.line_invalid"));
    }
    let client_time = body_i64(&body, "client_time").unwrap_or(30);
    let client_level = body_text(&body, "client_level").unwrap_or_else(|| "NORMAL".to_string());
    let client_score = body_i64(&body, "client_score").unwrap_or(60);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(client) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT client_code, client_name FROM bd_client WHERE client_id = CAST($1 AS bigint) LIMIT 1) t",
        &[util::opt(client_id)],
    )
    .await?
    else {
        return Err(util::bad(locale, "bill.lookup_invalid"));
    };
    let client_code = client.get("client_code").and_then(Value::as_str).unwrap_or("").to_string();
    let client_name = client.get("client_name").and_then(Value::as_str).unwrap_or("").to_string();
    let existing = util::scalar(
        conn,
        "SELECT credit_id::text FROM bd_client_credit WHERE tenant_id = $1 AND client_id = CAST($2 AS bigint) LIMIT 1",
        &[util::opt(&auth.tenant_id), util::opt(client_id)],
    )
    .await?;
    let credit_id = if let Some(id_text) = existing {
        let credit_id = id_text.parse::<i64>().unwrap_or(0);
        let active = util::scalar(
            conn,
            "SELECT 1::text FROM bd_client_credit WHERE credit_id = CAST($1 AS bigint) AND del_flag = '0' LIMIT 1",
            &[util::opt(credit_id)],
        )
        .await?;
        if active.is_some() {
            return Err(util::bad(locale, "bill.duplicate"));
        }
        // 唯一约束 (client_id, tenant_id)：复用已软删记录重新启用
        util::exec(
            conn,
            "UPDATE bd_client_credit SET client_code = $2, client_name = $3, client_credit = CAST($4 AS integer), \
                client_time = CAST($5 AS integer), client_level = $6, client_score = CAST($7 AS integer), \
                del_flag = '0', update_by = CAST($8 AS bigint), update_time = now() \
             WHERE credit_id = CAST($1 AS bigint)",
            &[
                util::opt(credit_id),
                util::opt(&client_code),
                util::opt(&client_name),
                util::opt(limit),
                util::opt(client_time),
                util::opt(&client_level),
                util::opt(client_score),
                util::opt(auth.user_id),
            ],
        )
        .await?;
        credit_id
    } else {
        let credit_id = util::next_id(conn, "bd_client_credit", "credit_id").await?;
        util::exec(
            conn,
            "INSERT INTO bd_client_credit (credit_id, tenant_id, client_id, client_code, client_name, client_credit, client_time, \
                client_level, client_score, create_dept, create_by, create_time, update_time, del_flag) \
             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, CAST($6 AS integer), CAST($7 AS integer), \
                $8, CAST($9 AS integer), NULL, CAST($10 AS bigint), now(), now(), '0')",
            &[
                util::opt(credit_id),
                util::opt(&auth.tenant_id),
                util::opt(client_id),
                util::opt(&client_code),
                util::opt(&client_name),
                util::opt(limit),
                util::opt(client_time),
                util::opt(&client_level),
                util::opt(client_score),
                util::opt(auth.user_id),
            ],
        )
        .await?;
        credit_id
    };
    let row = credit_limit_row(conn, locale, credit_id, &auth.tenant_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

/// 修改客户信用额度配置：PUT /api/v1/erp/so/credit-limits/{id}
pub async fn credit_limit_update(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(credit_id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let current = credit_limit_row(conn, locale, credit_id, &auth.tenant_id).await?;
    let limit = match body_i64(&body, "client_credit") {
        Some(value) if value >= 0 => value,
        Some(_) => return Err(util::bad(locale, "bill.line_invalid")),
        None => current.get("client_credit").and_then(util::value_as_i64).unwrap_or(0),
    };
    let client_time = body_i64(&body, "client_time")
        .unwrap_or_else(|| current.get("client_time").and_then(util::value_as_i64).unwrap_or(30));
    let client_level = body_text(&body, "client_level")
        .unwrap_or_else(|| current.get("client_level").and_then(Value::as_str).unwrap_or("NORMAL").to_string());
    let client_score = body_i64(&body, "client_score")
        .unwrap_or_else(|| current.get("client_score").and_then(util::value_as_i64).unwrap_or(60));
    util::exec(
        conn,
        "UPDATE bd_client_credit SET client_credit = CAST($2 AS integer), client_time = CAST($3 AS integer), \
            client_level = $4, client_score = CAST($5 AS integer), update_by = CAST($6 AS bigint), update_time = now() \
         WHERE credit_id = CAST($1 AS bigint) AND tenant_id = $7 AND del_flag = '0'",
        &[
            util::opt(credit_id),
            util::opt(limit),
            util::opt(client_time),
            util::opt(&client_level),
            util::opt(client_score),
            util::opt(auth.user_id),
            util::opt(&auth.tenant_id),
        ],
    )
    .await?;
    let row = credit_limit_row(conn, locale, credit_id, &auth.tenant_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

/// 删除客户信用额度配置（软删）：DELETE /api/v1/erp/so/credit-limits/{id}
pub async fn credit_limit_remove(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(credit_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let affected = util::exec(
        &mut conn,
        "UPDATE bd_client_credit SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() \
         WHERE credit_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[util::opt(credit_id), util::opt(&auth.tenant_id), util::opt(auth.user_id)],
    )
    .await?;
    if affected == 0 {
        return Err(util::not_found(locale, "bill.not_found"));
    }
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": 1 }))))
}

/// 客户信用汇总：GET /api/v1/erp/so/credit-summary?clientId=1
/// 返回信用额度、冻结中金额、已使用金额、可用额度及占用笔数。
pub async fn credit_summary(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(params): Query<HashMap<String, String>>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, params.get("lang").map(String::as_str));
    let Some(client_id) = params
        .get("clientId")
        .or_else(|| params.get("client_id"))
        .and_then(|text| text.trim().parse::<i64>().ok())
    else {
        return Err(util::bad(locale, "bill.required"));
    };
    let mut conn = state.pool.acquire().await?;
    let Some(client) = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT client_id, client_code, client_name FROM bd_client WHERE client_id = CAST($1 AS bigint) LIMIT 1) t",
        &[util::opt(client_id)],
    )
    .await?
    else {
        return Err(util::bad(locale, "bill.lookup_invalid"));
    };
    let limit_row = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT credit_id, client_credit, client_time, client_level, client_score \
         FROM bd_client_credit WHERE tenant_id = $1 AND client_id = CAST($2 AS bigint) AND del_flag = '0' LIMIT 1) t",
        &[util::opt(&auth.tenant_id), util::opt(client_id)],
    )
    .await?;
    let usage = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT \
            COALESCE(SUM(CASE WHEN status = 'FROZEN' THEN amount ELSE 0 END), 0)::text AS frozen_amount, \
            COALESCE(SUM(CASE WHEN status = 'USED' THEN amount ELSE 0 END), 0)::text AS used_amount, \
            COUNT(*) FILTER (WHERE status IN ('FROZEN', 'USED'))::text AS usage_count \
         FROM so_credit_usage WHERE tenant_id = $1 AND client_id = CAST($2 AS bigint)) t",
        &[util::opt(&auth.tenant_id), util::opt(client_id)],
    )
    .await?
    .unwrap_or_else(|| json!({}));
    let frozen = value_f64(&usage, "frozen_amount");
    let used = value_f64(&usage, "used_amount");
    let usage_count = usage
        .get("usage_count")
        .and_then(|v| match v {
            Value::String(text) => text.parse::<i64>().ok(),
            Value::Number(number) => number.as_i64(),
            _ => None,
        })
        .unwrap_or(0);
    let limit: Option<i64> = limit_row.as_ref().and_then(|row| row.get("client_credit").and_then(util::value_as_i64));
    let available = limit.map(|value| round2(value as f64 - frozen - used));
    let credit_status = match (limit, available) {
        (None, _) => "NO_LIMIT",
        (Some(_), Some(amount)) if amount < 0.0 => "EXCEEDED",
        _ => "OK",
    };
    Ok(Json(ApiEnvelope::ok(json!({
        "clientId": client.get("client_id"),
        "clientCode": client.get("client_code"),
        "clientName": client.get("client_name"),
        "creditId": limit_row.as_ref().and_then(|row| row.get("credit_id")),
        "creditLimit": limit,
        "limitConfigured": limit.is_some(),
        "clientTime": limit_row.as_ref().and_then(|row| row.get("client_time")),
        "clientLevel": limit_row.as_ref().and_then(|row| row.get("client_level")),
        "frozenAmount": round2(frozen),
        "usedAmount": round2(used),
        "availableAmount": available,
        "usageCount": usage_count,
        "creditStatus": credit_status,
    }))))
}
