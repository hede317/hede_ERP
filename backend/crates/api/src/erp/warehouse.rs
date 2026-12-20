//! 仓储：库存台账（wm_material_stock）、库存流水（wm_material_stock_tx）与
//! 销售出库单（wm_sales_issue / wm_sales_issue_line）：草稿、修改、确认出库（扣减库存并写流水）、完成、取消、删除。

use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use hede_ERP_common::i18n::Locale;
use hede_ERP_common::ApiEnvelope;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgConnection;

use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;

use super::util::{self, ListQuery};

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct StockQuery {
    pub lang: Option<String>,
    pub page: Option<i64>,
    #[serde(alias = "pageNum")]
    pub page_num: Option<i64>,
    pub page_size: Option<i64>,
    pub keyword: Option<String>,
    pub warehouse_id: Option<i64>,
    pub in_stock: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TxQuery {
    pub lang: Option<String>,
    pub page: Option<i64>,
    #[serde(alias = "pageNum")]
    pub page_num: Option<i64>,
    pub page_size: Option<i64>,
    pub keyword: Option<String>,
    pub tx_type: Option<String>,
}

fn paging(page: Option<i64>, page_num: Option<i64>, page_size: Option<i64>) -> (i64, i64) {
    let page = page.or(page_num).unwrap_or(1).max(1);
    let size = page_size.unwrap_or(10).clamp(1, 200);
    (page, size)
}

fn clean(value: Option<String>) -> Option<String> {
    value
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
}

// ---------------------------------------------------------------------------
// 库存台账
// ---------------------------------------------------------------------------

fn stock_where(tenant: &str) -> String {
    let tenant = tenant.replace('\'', "''");
    format!(
        "FROM wm_material_stock s WHERE s.del_flag = '0' AND s.tenant_id = '{tenant}' \
    AND (CAST($1 AS text) IS NULL OR s.material_code ILIKE '%' || $1 || '%' OR s.material_name ILIKE '%' || $1 || '%' OR s.warehouse_name ILIKE '%' || $1 || '%') \
    AND (CAST($2 AS text) IS NULL OR s.warehouse_id = CAST(CAST($2 AS text) AS bigint)) \
    AND (CAST($3 AS text) IS NULL OR s.stock_quantity > 0)"
    )
}

pub async fn stock_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<StockQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let _ = locale;
    let (page, page_size) = paging(query.page, query.page_num, query.page_size);
    let kw = clean(query.keyword);
    let warehouse = query.warehouse_id.map(|value| value.to_string());
    let in_stock = if query.in_stock.as_deref() == Some("1") {
        Some("1".to_string())
    } else {
        None
    };
    let mut conn = state.pool.acquire().await?;
    let where_sql = stock_where(&auth.tenant_id);
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text {where_sql}"),
        &[kw.clone(), warehouse.clone(), in_stock.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let sql = format!("SELECT row_to_json(t)::text FROM ( \
        SELECT s.stock_id, s.material_id, s.material_code, s.material_name, s.material_spec, s.base_uom_name, \
               s.warehouse_id, s.warehouse_name, s.location_code, s.location_name, s.batch_code, \
               s.stock_quantity, COALESCE(s.reserved_quantity, 0) AS reserved_quantity, \
               (s.stock_quantity - COALESCE(s.reserved_quantity, 0)) AS available_quantity, s.frozen_flag \
        {where_sql} \
        ORDER BY s.stock_quantity DESC, s.stock_id \
        LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) t");
    let items = util::rows(
        &mut conn,
        &sql,
        &[
            kw,
            warehouse,
            in_stock,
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

// ---------------------------------------------------------------------------
// 库存流水
// ---------------------------------------------------------------------------

const TX_WHERE: &str = "FROM wm_material_stock_tx x WHERE COALESCE(x.del_flag, '0') = '0' \
    AND (CAST($1 AS text) IS NULL OR x.material_code ILIKE '%' || $1 || '%' OR x.material_name ILIKE '%' || $1 || '%' OR x.source_doc_code ILIKE '%' || $1 || '%') \
    AND (CAST($2 AS text) IS NULL OR x.tx_type = $2)";

pub async fn stock_tx_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<TxQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let _ = locale;
    let (page, page_size) = paging(query.page, query.page_num, query.page_size);
    let kw = clean(query.keyword);
    let tx_type = clean(query.tx_type);
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text {TX_WHERE}"),
        &[kw.clone(), tx_type.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let sql = "SELECT row_to_json(t)::text FROM ( \
        SELECT x.tx_id, x.tx_type, x.material_id, x.material_code, x.material_name, x.material_spec, x.base_uom_name, \
               x.warehouse_name, x.location_code, x.source_doc_type, x.source_doc_code, x.tx_flag, \
               x.tx_quantity, x.before_quantity, x.after_quantity, x.tx_date \
        FROM wm_material_stock_tx x WHERE COALESCE(x.del_flag, '0') = '0' \
          AND (CAST($1 AS text) IS NULL OR x.material_code ILIKE '%' || $1 || '%' OR x.material_name ILIKE '%' || $1 || '%' OR x.source_doc_code ILIKE '%' || $1 || '%') \
          AND (CAST($2 AS text) IS NULL OR x.tx_type = $2) \
        ORDER BY x.tx_date DESC NULLS LAST, x.tx_id DESC \
        LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t";
    let items = util::rows(
        &mut conn,
        sql,
        &[
            kw,
            tx_type,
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

// ---------------------------------------------------------------------------
// 销售出库单
// ---------------------------------------------------------------------------

const ISSUE_SELECT: &str = "SELECT row_to_json(t)::text FROM ( \
    SELECT i.issue_id, i.issue_code, i.issue_name, i.so_id, i.so_no, i.client_id, i.client_code, i.client_name, \
           i.warehouse_id, i.warehouse_code, i.warehouse_name, i.issue_date, i.total_quantity, i.total_amount, \
           i.status, i.remark, i.create_time, \
           (SELECT COUNT(*) FROM wm_sales_issue_line l WHERE l.issue_id = i.issue_id AND l.del_flag = '0') AS line_count \
    FROM wm_sales_issue i WHERE i.del_flag = '0' \
      AND (CAST($1 AS text) IS NULL OR i.issue_id = CAST(CAST($1 AS text) AS bigint)) \
      AND (CAST($2 AS text) IS NULL OR i.status = $2) \
      AND (CAST($3 AS text) IS NULL OR i.issue_code ILIKE '%' || $3 || '%' OR i.so_no ILIKE '%' || $3 || '%' OR i.client_name ILIKE '%' || $3 || '%' OR i.warehouse_name ILIKE '%' || $3 || '%') \
    ORDER BY i.issue_date DESC NULLS LAST, i.issue_code DESC \
    LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) t";

const ISSUE_LINE_SELECT: &str = "SELECT row_to_json(t)::text FROM ( \
    SELECT l.line_id, l.issue_id, l.line_no, l.material_id, l.material_code, l.material_name, l.material_spec, \
           l.base_uom_name, l.quantity_issue, l.quantity_ordered, l.unit_price, l.line_amount, l.remark \
    FROM wm_sales_issue_line l WHERE l.issue_id = CAST($1 AS bigint) AND l.del_flag = '0' \
    ORDER BY l.line_no NULLS LAST, l.line_id) t";

async fn detail(conn: &mut PgConnection, locale: Locale, issue_id: i64) -> Result<Value, ApiError> {
    let mut issue = util::one(
        conn,
        ISSUE_SELECT,
        &[util::opt(issue_id), None, None, util::opt(1), util::opt(0)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "wm.issue_not_found"))?;
    issue["lines"] = Value::Array(util::rows(conn, ISSUE_LINE_SELECT, &[util::opt(issue_id)]).await?);
    Ok(issue)
}

async fn status_of(conn: &mut PgConnection, locale: Locale, issue_id: i64) -> Result<String, ApiError> {
    util::scalar(
        conn,
        "SELECT status::text FROM wm_sales_issue WHERE issue_id = CAST($1 AS bigint) AND del_flag = '0'",
        &[util::opt(issue_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "wm.issue_not_found"))
}

async fn material_row(conn: &mut PgConnection, locale: Locale, material_id: i64) -> Result<Value, ApiError> {
    util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT m.material_id, m.material_code, m.material_name, m.material_spec, \
                u.uom_name AS unit, m.reference_price::text AS reference_price \
         FROM bd_material m LEFT JOIN bd_unit_of_measure u ON u.uom_id = m.base_uom_id \
         WHERE m.material_id = CAST($1 AS bigint) AND m.del_flag = '0') t",
        &[util::opt(material_id)],
    )
    .await?
    .ok_or_else(|| util::bad(locale, "wm.material_not_found"))
}

async fn save_lines(
    conn: &mut PgConnection,
    locale: Locale,
    issue_id: i64,
    lines_value: &Value,
    tenant: &str,
) -> Result<(i128, i64), ApiError> {
    let Some(lines) = lines_value.as_array() else {
        return Err(util::bad(locale, "wm.lines_required"));
    };
    if lines.is_empty() {
        return Err(util::bad(locale, "wm.lines_required"));
    }
    let mut next_line_id = util::next_id(conn, "wm_sales_issue_line", "line_id").await?;
    let mut total_qty: i128 = 0;
    let mut total_cents: i64 = 0;
    for (index, line) in lines.iter().enumerate() {
        let material_id = line
            .get("materialId")
            .and_then(util::value_as_i64)
            .ok_or_else(|| util::bad(locale, "wm.line_invalid"))?;
        let material = material_row(conn, locale, material_id).await?;
        let qty = line.get("quantity").and_then(util::parse_qty).unwrap_or(0);
        if qty <= 0 {
            return Err(util::bad(locale, "wm.line_invalid"));
        }
        let price_cents = match line.get("unitPrice").filter(|value| !value.is_null()) {
            Some(value) => {
                util::parse_price_cents(value).ok_or_else(|| util::bad(locale, "wm.line_invalid"))?
            }
            None => material
                .get("reference_price")
                .and_then(Value::as_str)
                .and_then(|text| util::parse_scaled(text, 2))
                .map(|value| value as i64)
                .unwrap_or(0),
        };
        if price_cents < 0 {
            return Err(util::bad(locale, "wm.line_invalid"));
        }
        let amount_cents = util::line_amount_cents(qty, price_cents);
        util::exec(
            conn,
            "INSERT INTO wm_sales_issue_line \
             (line_id, issue_id, line_no, material_id, material_code, material_name, material_spec, base_uom_name, \
              quantity_issue, quantity_ordered, unit_price, line_amount, tenant_id, create_by, create_time, update_time, del_flag) \
             VALUES (CAST($1 AS bigint), CAST($2 AS bigint), $3, CAST($4 AS bigint), $5, $6, $7, $8, \
              CAST($9 AS numeric), 0, CAST($10 AS numeric), CAST($11 AS numeric), $12, 1, now(), now(), '0')",
            &[
                util::opt(next_line_id),
                util::opt(issue_id),
                util::opt(format!("{:04}", index + 1)),
                util::opt(material_id),
                material
                    .get("material_code")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                material
                    .get("material_name")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                material
                    .get("material_spec")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                material
                    .get("unit")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                util::opt(util::format_scaled(qty, 6)),
                util::opt(util::cents_str(price_cents)),
                util::opt(util::cents_str(amount_cents)),
                util::opt(tenant),
            ],
        )
        .await?;
        next_line_id += 1;
        total_qty += qty;
        total_cents += amount_cents;
    }
    Ok((total_qty, total_cents))
}

pub async fn issues(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let _ = locale;
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let status = query.status();
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        "SELECT COUNT(*)::text FROM wm_sales_issue i WHERE i.del_flag = '0' \
         AND (CAST($1 AS text) IS NULL OR i.status = $1) \
         AND (CAST($2 AS text) IS NULL OR i.issue_code ILIKE '%' || $2 || '%' OR i.so_no ILIKE '%' || $2 || '%' OR i.client_name ILIKE '%' || $2 || '%' OR i.warehouse_name ILIKE '%' || $2 || '%')",
        &[status.clone(), kw.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let items = util::rows(
        &mut conn,
        ISSUE_SELECT,
        &[
            None,
            status,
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

pub async fn issue_get(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(issue_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    Ok(Json(ApiEnvelope::ok(detail(&mut conn, locale, issue_id).await?)))
}

async fn load_people(
    conn: &mut PgConnection,
    locale: Locale,
    body: &Value,
) -> Result<(Value, Value), ApiError> {
    let client_id = body
        .get("clientId")
        .and_then(util::value_as_i64)
        .ok_or_else(|| util::bad(locale, "wm.client_required"))?;
    let warehouse_id = body
        .get("warehouseId")
        .and_then(util::value_as_i64)
        .ok_or_else(|| util::bad(locale, "wm.warehouse_required"))?;
    let client = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT client_id, client_code, client_name \
         FROM bd_client WHERE client_id = CAST($1 AS bigint) AND del_flag = '0') t",
        &[util::opt(client_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "wm.client_not_found"))?;
    let warehouse = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT warehouse_id, warehouse_code, warehouse_name \
         FROM wm_warehouse WHERE warehouse_id = CAST($1 AS bigint) AND del_flag = '0') t",
        &[util::opt(warehouse_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "wm.warehouse_not_found"))?;
    Ok((client, warehouse))
}

pub async fn issue_create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let issue_date = util::resolve_date(locale, body.get("issueDate").and_then(Value::as_str))?;
    let so_no = body
        .get("soNo")
        .and_then(Value::as_str)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let remark = body
        .get("remark")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let (client, warehouse) = load_people(conn, locale, &body).await?;
    let issue_id = util::next_id(conn, "wm_sales_issue", "issue_id").await?;
    let prefix = format!("XSCK{}", issue_date.replace('-', ""));
    let issue_code = util::next_doc_no(conn, "wm_sales_issue", "issue_code", &prefix).await?;
    let (total_qty, total_cents) =
        save_lines(conn, locale, issue_id, body.get("lines").unwrap_or(&Value::Null), &auth.tenant_id).await?;
    util::exec(
        conn,
        "INSERT INTO wm_sales_issue \
         (issue_id, issue_code, issue_name, so_no, client_id, client_code, client_name, warehouse_id, warehouse_code, warehouse_name, \
          issue_date, total_quantity, total_amount, status, remark, tenant_id, create_dept, create_by, create_time, update_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, $2, $3, CAST($4 AS bigint), $5, $6, CAST($7 AS bigint), $8, $9, \
          CAST($10 AS date), CAST($11 AS numeric), CAST($12 AS numeric), 'DRAFT', $13, $14, 103, 1, now(), now(), '0')",
        &[
            util::opt(issue_id),
            util::opt(&issue_code),
            so_no,
            client.get("client_id").and_then(util::value_as_i64).map(util::opt).unwrap_or(None),
            client.get("client_code").and_then(Value::as_str).map(str::to_string),
            client.get("client_name").and_then(Value::as_str).map(str::to_string),
            warehouse.get("warehouse_id").and_then(util::value_as_i64).map(util::opt).unwrap_or(None),
            warehouse.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
            warehouse.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
            util::opt(&issue_date),
            util::opt(util::format_scaled(total_qty, 6)),
            util::opt(util::cents_str(total_cents)),
            util::opt(remark),
            util::opt(&auth.tenant_id),
        ],
    )
    .await?;
    let result = detail(conn, locale, issue_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn issue_update(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(issue_id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let issue_date = util::resolve_date(locale, body.get("issueDate").and_then(Value::as_str))?;
    let so_no = body
        .get("soNo")
        .and_then(Value::as_str)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let remark = body
        .get("remark")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let status = status_of(conn, locale, issue_id).await?;
    if status != "DRAFT" {
        return Err(util::bad(locale, "wm.issue_locked"));
    }
    let (client, warehouse) = load_people(conn, locale, &body).await?;
    util::exec(
        conn,
        "DELETE FROM wm_sales_issue_line WHERE issue_id = CAST($1 AS bigint)",
        &[util::opt(issue_id)],
    )
    .await?;
    let (total_qty, total_cents) =
        save_lines(conn, locale, issue_id, body.get("lines").unwrap_or(&Value::Null), &auth.tenant_id).await?;
    util::exec(
        conn,
        "UPDATE wm_sales_issue SET so_no = $2, client_id = CAST($3 AS bigint), client_code = $4, client_name = $5, \
         warehouse_id = CAST($6 AS bigint), warehouse_code = $7, warehouse_name = $8, issue_date = CAST($9 AS date), \
         total_quantity = CAST($10 AS numeric), total_amount = CAST($11 AS numeric), remark = $12, update_time = now() \
         WHERE issue_id = CAST($1 AS bigint)",
        &[
            util::opt(issue_id),
            so_no,
            client.get("client_id").and_then(util::value_as_i64).map(util::opt).unwrap_or(None),
            client.get("client_code").and_then(Value::as_str).map(str::to_string),
            client.get("client_name").and_then(Value::as_str).map(str::to_string),
            warehouse.get("warehouse_id").and_then(util::value_as_i64).map(util::opt).unwrap_or(None),
            warehouse.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
            warehouse.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
            util::opt(&issue_date),
            util::opt(util::format_scaled(total_qty, 6)),
            util::opt(util::cents_str(total_cents)),
            util::opt(remark),
        ],
    )
    .await?;
    let result = detail(conn, locale, issue_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn issue_remove(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(issue_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let status = status_of(conn, locale, issue_id).await?;
    if status != "DRAFT" {
        return Err(util::bad(locale, "wm.issue_locked"));
    }
    util::exec(
        conn,
        "UPDATE wm_sales_issue SET del_flag = '1', update_time = now() WHERE issue_id = CAST($1 AS bigint)",
        &[util::opt(issue_id)],
    )
    .await?;
    util::exec(
        conn,
        "UPDATE wm_sales_issue_line SET del_flag = '1', update_time = now() WHERE issue_id = CAST($1 AS bigint)",
        &[util::opt(issue_id)],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": 1}))))
}

async fn issue_transition(
    state: &AppState,
    locale: Locale,
    issue_id: i64,
    from: &[&str],
    to: &str,
) -> Result<Value, ApiError> {
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let status = status_of(conn, locale, issue_id).await?;
    if !from.contains(&status.as_str()) {
        return Err(util::bad(locale, "wm.invalid_status"));
    }
    util::exec(
        conn,
        "UPDATE wm_sales_issue SET status = $2, update_time = now() WHERE issue_id = CAST($1 AS bigint)",
        &[util::opt(issue_id), util::opt(to)],
    )
    .await?;
    let result = detail(conn, locale, issue_id).await?;
    tx.commit().await?;
    Ok(result)
}

pub async fn issue_complete(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(issue_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let result = issue_transition(&state, locale, issue_id, &["CONFIRMED"], "COMPLETED").await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn issue_cancel(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(issue_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let result = issue_transition(&state, locale, issue_id, &["DRAFT"], "CANCELLED").await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

/// 确认出库：校验并扣减库存台账，写入 SALES_OUT 流水，状态置为 CONFIRMED。
pub async fn issue_confirm(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(issue_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let status = status_of(conn, locale, issue_id).await?;
    if status != "DRAFT" {
        return Err(util::bad(locale, "wm.invalid_status"));
    }
    let issue = util::one(
        conn,
        ISSUE_SELECT,
        &[util::opt(issue_id), None, None, util::opt(1), util::opt(0)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "wm.issue_not_found"))?;
    let issue_code = issue
        .get("issue_code")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let warehouse_id = issue
        .get("warehouse_id")
        .and_then(util::value_as_i64)
        .unwrap_or(0);
    let warehouse_code = issue
        .get("warehouse_code")
        .and_then(Value::as_str)
        .map(str::to_string);
    let warehouse_name = issue
        .get("warehouse_name")
        .and_then(Value::as_str)
        .map(str::to_string);
    let lines = util::rows(conn, ISSUE_LINE_SELECT, &[util::opt(issue_id)]).await?;
    if lines.is_empty() {
        return Err(util::bad(locale, "wm.lines_required"));
    }
    for line in &lines {
        let line_id = line.get("line_id").and_then(util::value_as_i64).unwrap_or(0);
        let material_id = line.get("material_id").and_then(util::value_as_i64).unwrap_or(0);
        let material_code = line
            .get("material_code")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let material_name = line
            .get("material_name")
            .and_then(Value::as_str)
            .map(str::to_string);
        let material_spec = line
            .get("material_spec")
            .and_then(Value::as_str)
            .map(str::to_string);
        let base_uom_name = line
            .get("base_uom_name")
            .and_then(Value::as_str)
            .map(str::to_string);
        let qty = line
            .get("quantity_issue")
            .and_then(util::parse_qty)
            .unwrap_or(0);
        if qty <= 0 {
            return Err(util::bad(locale, "wm.line_invalid"));
        }
        let available_text = util::scalar(
            conn,
            "SELECT COALESCE(SUM(stock_quantity - COALESCE(reserved_quantity, 0)), 0)::text \
             FROM wm_material_stock WHERE del_flag = '0' AND material_id = CAST($1 AS bigint) AND warehouse_id = CAST($2 AS bigint)",
            &[util::opt(material_id), util::opt(warehouse_id)],
        )
        .await?
        .unwrap_or_else(|| "0".to_string());
        let available = util::parse_scaled(&available_text, 6).unwrap_or(0);
        if available < qty {
            return Err(util::bad_msg(
                locale,
                "wm.stock_insufficient",
                &format!("{material_code} {material_name}", material_name = material_name.clone().unwrap_or_default()),
            ));
        }
        let stocks = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM ( \
                SELECT stock_id, COALESCE(stock_quantity, 0)::text AS stock_quantity, \
                       COALESCE(reserved_quantity, 0)::text AS reserved_quantity, \
                       COALESCE(location_code, '') AS location_code \
                FROM wm_material_stock WHERE del_flag = '0' AND material_id = CAST($1 AS bigint) \
                  AND warehouse_id = CAST($2 AS bigint) AND stock_quantity > 0 ORDER BY stock_id) t",
            &[util::opt(material_id), util::opt(warehouse_id)],
        )
        .await?;
        let mut remaining = qty;
        for stock in &stocks {
            if remaining <= 0 {
                break;
            }
            let stock_id = stock.get("stock_id").and_then(util::value_as_i64).unwrap_or(0);
            let before = stock
                .get("stock_quantity")
                .and_then(Value::as_str)
                .and_then(|text| util::parse_scaled(text, 6))
                .unwrap_or(0);
            let reserved = stock
                .get("reserved_quantity")
                .and_then(Value::as_str)
                .and_then(|text| util::parse_scaled(text, 6))
                .unwrap_or(0);
            let usable = before - reserved;
            if usable <= 0 {
                continue;
            }
            let take = if usable < remaining { usable } else { remaining };
            let after = before - take;
            util::exec(
                conn,
                "UPDATE wm_material_stock SET stock_quantity = CAST($2 AS numeric), update_time = now() WHERE stock_id = CAST($1 AS bigint)",
                &[util::opt(stock_id), util::opt(util::format_scaled(after, 6))],
            )
            .await?;
            let tx_id = util::next_id(conn, "wm_material_stock_tx", "tx_id").await?;
            util::exec(
                conn,
                "INSERT INTO wm_material_stock_tx \
                 (tx_id, tx_type, material_id, material_code, material_name, material_spec, base_uom_name, \
                  warehouse_id, warehouse_code, warehouse_name, location_code, source_doc_type, source_doc_id, source_doc_code, \
                  source_doc_line_id, material_stock_id, tx_flag, tx_quantity, before_quantity, after_quantity, \
                  tx_date, erp_date, tenant_id, create_by, create_time, del_flag) \
                 VALUES (CAST($1 AS bigint), 'SALES_OUT', CAST($2 AS bigint), $3, $4, $5, $6, CAST($7 AS bigint), $8, $9, $10, \
                  'WM_SALES_ISSUE', CAST($11 AS bigint), $12, CAST($13 AS bigint), CAST($14 AS bigint), -1, \
                  CAST($15 AS numeric), CAST($16 AS numeric), CAST($17 AS numeric), now(), now(), $18, 1, now(), '0')",
                &[
                    util::opt(tx_id),
                    util::opt(material_id),
                    util::opt(&material_code),
                    material_name.clone(),
                    material_spec.clone(),
                    base_uom_name.clone(),
                    util::opt(warehouse_id),
                    warehouse_code.clone(),
                    warehouse_name.clone(),
                    stock.get("location_code").and_then(Value::as_str).map(|v| v.to_string()).filter(|v| !v.is_empty()),
                    util::opt(issue_id),
                    util::opt(&issue_code),
                    util::opt(line_id),
                    util::opt(stock_id),
                    util::opt(util::format_scaled(take, 6)),
                    util::opt(util::format_scaled(before, 6)),
                    util::opt(util::format_scaled(after, 6)),
                    util::opt(&auth.tenant_id),
                ],
            )
            .await?;
            remaining -= take;
        }
    }
    util::exec(
        conn,
        "UPDATE wm_sales_issue SET status = 'CONFIRMED', update_time = now() WHERE issue_id = CAST($1 AS bigint)",
        &[util::opt(issue_id)],
    )
    .await?;
    let result = detail(conn, locale, issue_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}
