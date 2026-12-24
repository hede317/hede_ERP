//! 采购订单（pu_purchase_order / pu_purchase_order_line）：
//! 分页查询、详情、草稿新增/修改/删除、确认、取消、关闭、收货入库（写库存台账与库存流水）。

use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use hede_ERP_common::i18n::Locale;
use hede_ERP_common::ApiEnvelope;
use serde_json::{json, Value};
use sqlx::PgConnection;

use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::rbac::{self, AuthContext};
use crate::routes::AppState;

use super::util::{self, ListQuery};

const ORDER_SELECT: &str = "SELECT row_to_json(t)::text FROM ( \
    SELECT o.order_id, o.order_no, o.vendor_id, o.vendor_code, o.vendor_name, o.order_date, o.expected_arrival_date, \
           o.currency, o.total_amount, o.status, o.remark, o.create_time, \
           (SELECT COUNT(*) FROM pu_purchase_order_line l WHERE l.order_id = o.order_id AND l.del_flag = '0') AS line_count \
    FROM pu_purchase_order o \
    WHERE o.del_flag = '0' \
      AND (CAST($1 AS text) IS NULL OR o.order_id = CAST(CAST($1 AS text) AS bigint)) \
      AND (CAST($2 AS text) IS NULL OR o.status = $2) \
      AND (CAST($3 AS text) IS NULL OR o.order_no ILIKE '%' || $3 || '%' OR o.vendor_name ILIKE '%' || $3 || '%' OR o.remark ILIKE '%' || $3 || '%') \
    ORDER BY o.order_date DESC NULLS LAST, o.order_no DESC \
    LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) t";

const ORDER_LIST_SELECT: &str = "SELECT row_to_json(t)::text FROM ( \
    SELECT o.order_id, o.order_no, o.vendor_id, o.vendor_code, o.vendor_name, o.order_date, o.expected_arrival_date, \
           o.currency, o.total_amount, o.status, o.remark, o.create_time, \
           (SELECT COUNT(*) FROM pu_purchase_order_line l WHERE l.order_id = o.order_id AND l.del_flag = '0') AS line_count \
    FROM pu_purchase_order o \
    WHERE o.del_flag = '0' AND o.tenant_id = $6 \
      AND (CAST($1 AS text) IS NULL OR o.order_id = CAST(CAST($1 AS text) AS bigint)) \
      AND (CAST($2 AS text) IS NULL OR o.status = $2) \
      AND (CAST($3 AS text) IS NULL OR o.order_no ILIKE '%' || $3 || '%' OR o.vendor_name ILIKE '%' || $3 || '%' OR o.remark ILIKE '%' || $3 || '%') \
      AND (CAST($7 AS bigint[]) IS NULL OR o.buyer_id = ANY(CAST($7 AS bigint[])) OR (CAST($8 AS bigint[]) IS NOT NULL AND o.dept_id = ANY(CAST($8 AS bigint[])))) \
    ORDER BY o.order_date DESC NULLS LAST, o.order_no DESC \
    LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) t";

const LINE_SELECT: &str = "SELECT row_to_json(t)::text FROM ( \
    SELECT l.line_id, l.order_id, l.material_id, \
           COALESCE(l.material_code, m.material_code) AS material_code, \
           COALESCE(l.material_name, m.material_name) AS material_name, \
           COALESCE(l.material_spec, m.material_spec) AS material_spec, \
           COALESCE(l.unit, u.uom_name) AS unit, \
           l.order_quantity, l.received_quantity, l.invoiced_qty, l.returned_quantity, l.receive_status, \
           l.unit_price, l.line_amount, l.sort_order, l.remark \
    FROM pu_purchase_order_line l LEFT JOIN bd_material m ON m.material_id = l.material_id \
    LEFT JOIN bd_unit_of_measure u ON u.uom_id = m.base_uom_id \
    WHERE l.order_id = CAST($1 AS bigint) AND l.del_flag = '0' \
    ORDER BY l.sort_order NULLS LAST, l.line_id) t";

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
    .ok_or_else(|| util::bad(locale, "pu.material_not_found"))
}

async fn detail(conn: &mut PgConnection, locale: Locale, order_id: i64) -> Result<Value, ApiError> {
    let mut order = util::one(
        conn,
        ORDER_SELECT,
        &[util::opt(order_id), None, None, util::opt(1), util::opt(0)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "pu.order_not_found"))?;
    order["lines"] = Value::Array(util::rows(conn, LINE_SELECT, &[util::opt(order_id)]).await?);
    Ok(order)
}

async fn status_of(conn: &mut PgConnection, locale: Locale, order_id: i64) -> Result<String, ApiError> {
    util::scalar(
        conn,
        "SELECT status::text FROM pu_purchase_order WHERE order_id = CAST($1 AS bigint) AND del_flag = '0'",
        &[util::opt(order_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "pu.order_not_found"))
}

async fn save_lines(
    conn: &mut PgConnection,
    locale: Locale,
    order_id: i64,
    lines_value: &Value,
    tenant: &str,
) -> Result<(i128, i64), ApiError> {
    let Some(lines) = lines_value.as_array() else {
        return Err(util::bad(locale, "pu.lines_required"));
    };
    if lines.is_empty() {
        return Err(util::bad(locale, "pu.lines_required"));
    }
    let mut next_line_id = util::next_id(conn, "pu_purchase_order_line", "line_id").await?;
    let mut total_qty: i128 = 0;
    let mut total_cents: i64 = 0;
    for (index, line) in lines.iter().enumerate() {
        let material_id = line
            .get("materialId")
            .and_then(util::value_as_i64)
            .ok_or_else(|| util::bad(locale, "pu.line_invalid"))?;
        let material = material_row(conn, locale, material_id).await?;
        let qty = line.get("quantity").or_else(|| line.get("orderQuantity")).and_then(util::parse_qty).unwrap_or(0);
        if qty <= 0 {
            return Err(util::bad(locale, "pu.line_invalid"));
        }
        let price_cents = match line.get("unitPrice").or_else(|| line.get("price")).filter(|value| !value.is_null()) {
            Some(value) => {
                util::parse_price_cents(value).ok_or_else(|| util::bad(locale, "pu.line_invalid"))?
            }
            None => material
                .get("reference_price")
                .and_then(Value::as_str)
                .and_then(|text| util::parse_scaled(text, 2))
                .map(|value| value as i64)
                .unwrap_or(0),
        };
        if price_cents < 0 {
            return Err(util::bad(locale, "pu.line_invalid"));
        }
        let amount_cents = util::line_amount_cents(qty, price_cents);
        let remark = line
            .get("remark")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        util::exec(
            conn,
            "INSERT INTO pu_purchase_order_line \
             (line_id, order_id, material_id, material_code, material_name, material_spec, unit, \
              order_quantity, received_quantity, invoiced_qty, returned_quantity, receive_status, \
              unit_price, line_amount, sort_order, remark, tenant_id, create_by, create_time, update_time, del_flag) \
             VALUES (CAST($1 AS bigint), CAST($2 AS bigint), CAST($3 AS bigint), $4, $5, $6, $7, \
              CAST($8 AS numeric), 0, 0, 0, 'PENDING', CAST($9 AS numeric), CAST($10 AS numeric), \
              CAST($11 AS int), $12, $13, 1, now(), now(), '0')",
            &[
                util::opt(next_line_id),
                util::opt(order_id),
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
                util::opt(index + 1),
                util::opt(remark),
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

async fn vendor_row(conn: &mut PgConnection, locale: Locale, vendor_id: i64) -> Result<Value, ApiError> {
    util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT vendor_id, vendor_code, vendor_name \
         FROM bd_vendor WHERE vendor_id = CAST($1 AS bigint) AND del_flag = '0') t",
        &[util::opt(vendor_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "pu.vendor_not_found"))
}


pub(crate) async fn check_order_scope(state: &AppState, auth: &AuthContext, locale: Locale, order_id: i64) -> Result<(), ApiError> {
    let mut conn = state.pool.acquire().await?;
    super::bill::ensure_table_scoped_access(
        &mut conn, &state.pool, locale, "pu_purchase_order", "order_id", order_id,
        &auth.tenant_id, auth, "pu_purchase_order", "buyer_id", "dept_id",
    ).await
}

pub async fn list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let _ = locale;
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let status = query.status();
    // Day 103：采购订单行级数据权限（资源 pu_purchase_order：ALL / SELF / DEPT / CUSTOM，归属 buyer_id / dept_id）
    let (user_filter, dept_filter) = rbac::scoped_owners(&state.pool, &auth, "pu_purchase_order").await;
    let (user_filter, dept_filter) = (rbac::ids_literal(user_filter), rbac::ids_literal(dept_filter));
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        "SELECT COUNT(*)::text FROM pu_purchase_order o WHERE o.del_flag = '0' AND o.tenant_id = $5 \
         AND (CAST($1 AS text) IS NULL OR o.status = $1) \
         AND (CAST($2 AS text) IS NULL OR o.order_no ILIKE '%' || $2 || '%' OR o.vendor_name ILIKE '%' || $2 || '%' OR o.remark ILIKE '%' || $2 || '%') \
         AND (CAST($3 AS bigint[]) IS NULL OR o.buyer_id = ANY(CAST($3 AS bigint[])) OR (CAST($4 AS bigint[]) IS NOT NULL AND o.dept_id = ANY(CAST($4 AS bigint[]))))",
        &[
            status.clone(),
            kw.clone(),
            user_filter.clone(),
            dept_filter.clone(),
            util::opt(&auth.tenant_id),
        ],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let items = util::rows(
        &mut conn,
        ORDER_LIST_SELECT,
        &[
            None,
            status,
            kw,
            util::opt(page_size),
            util::opt((page - 1) * page_size),
            util::opt(&auth.tenant_id),
            user_filter,
            dept_filter,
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

pub async fn get(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(order_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    check_order_scope(&state, &auth, locale, order_id).await?;
    let mut conn = state.pool.acquire().await?;
    Ok(Json(ApiEnvelope::ok(detail(&mut conn, locale, order_id).await?)))
}

pub async fn create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let result = create_order_in_conn(conn, locale, &body, &auth.tenant_id, auth.user_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

/// 在已有事务连接中按请求体创建采购订单草稿（供下单接口与「采购申请转订单」复用）。
pub(crate) async fn create_order_in_conn(
    conn: &mut PgConnection,
    locale: Locale,
    body: &Value,
    tenant: &str,
    user_id: i64,
) -> Result<Value, ApiError> {
    let vendor_id = body
        .get("vendorId")
        .and_then(util::value_as_i64)
        .ok_or_else(|| util::bad(locale, "pu.vendor_required"))?;
    let order_date = util::resolve_date(locale, body.get("orderDate").and_then(Value::as_str))?;
    let expected = util::optional_date(
        locale,
        body.get("expectedArrivalDate").and_then(Value::as_str),
    )?;
    let remark = body
        .get("remark")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let vendor = vendor_row(conn, locale, vendor_id).await?;
    let order_id = util::next_id(conn, "pu_purchase_order", "order_id").await?;
    let prefix = format!("CGDD{}", order_date.replace('-', ""));
    let order_no = util::next_doc_no(conn, "pu_purchase_order", "order_no", &prefix).await?;
    let (_, total_cents) =
        save_lines(conn, locale, order_id, body.get("lines").unwrap_or(&Value::Null), tenant).await?;
    util::exec(
        conn,
        "INSERT INTO pu_purchase_order \
         (order_id, order_no, vendor_id, vendor_code, vendor_name, order_date, expected_arrival_date, currency, exchange_rate, \
          total_amount, amount_excluding_tax, tax_amount, discount_amount, freight_amount, status, remark, \
          tenant_id, create_dept, create_by, buyer_id, dept_id, create_time, update_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, CAST($6 AS timestamptz), CAST($7 AS timestamptz), 'CNY', 1, \
          CAST($8 AS numeric), CAST($8 AS numeric), 0, 0, 0, 'DRAFT', $9, $10, \
          COALESCE((SELECT dept_id FROM sys_user WHERE user_id = CAST($11 AS bigint)), 103), CAST($11 AS bigint), CAST($11 AS bigint), \
          (SELECT dept_id FROM sys_user WHERE user_id = CAST($11 AS bigint)), now(), now(), '0')",
        &[
            util::opt(order_id),
            util::opt(&order_no),
            util::opt(vendor_id),
            vendor
                .get("vendor_code")
                .and_then(Value::as_str)
                .map(str::to_string),
            vendor
                .get("vendor_name")
                .and_then(Value::as_str)
                .map(str::to_string),
            util::opt(&order_date),
            expected,
            util::opt(util::cents_str(total_cents)),
            util::opt(remark),
            util::opt(tenant),
            util::opt(user_id),
        ],
    )
    .await?;
    let result = detail(conn, locale, order_id).await?;
    Ok(result)
}

pub async fn update(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(order_id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    check_order_scope(&state, &auth, locale, order_id).await?;
    let vendor_id = body
        .get("vendorId")
        .and_then(util::value_as_i64)
        .ok_or_else(|| util::bad(locale, "pu.vendor_required"))?;
    let order_date = util::resolve_date(locale, body.get("orderDate").and_then(Value::as_str))?;
    let expected = util::optional_date(
        locale,
        body.get("expectedArrivalDate").and_then(Value::as_str),
    )?;
    let remark = body
        .get("remark")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let status = status_of(conn, locale, order_id).await?;
    if status != "DRAFT" {
        return Err(util::bad(locale, "pu.order_locked"));
    }
    let vendor = vendor_row(conn, locale, vendor_id).await?;
    util::exec(
        conn,
        "DELETE FROM pu_purchase_order_line WHERE order_id = CAST($1 AS bigint)",
        &[util::opt(order_id)],
    )
    .await?;
    let (_, total_cents) =
        save_lines(conn, locale, order_id, body.get("lines").unwrap_or(&Value::Null), &auth.tenant_id).await?;
    util::exec(
        conn,
        "UPDATE pu_purchase_order SET vendor_id = CAST($2 AS bigint), vendor_code = $3, vendor_name = $4, \
         order_date = CAST($5 AS timestamptz), expected_arrival_date = CAST($6 AS timestamptz), \
         total_amount = CAST($7 AS numeric), amount_excluding_tax = CAST($7 AS numeric), remark = $8, update_time = now() \
         WHERE order_id = CAST($1 AS bigint)",
        &[
            util::opt(order_id),
            util::opt(vendor_id),
            vendor
                .get("vendor_code")
                .and_then(Value::as_str)
                .map(str::to_string),
            vendor
                .get("vendor_name")
                .and_then(Value::as_str)
                .map(str::to_string),
            util::opt(&order_date),
            expected,
            util::opt(util::cents_str(total_cents)),
            util::opt(remark),
        ],
    )
    .await?;
    let result = detail(conn, locale, order_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn remove(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(order_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    check_order_scope(&state, &auth, locale, order_id).await?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let status = status_of(conn, locale, order_id).await?;
    if status != "DRAFT" {
        return Err(util::bad(locale, "pu.order_locked"));
    }
    util::exec(
        conn,
        "UPDATE pu_purchase_order SET del_flag = '1', update_time = now() WHERE order_id = CAST($1 AS bigint)",
        &[util::opt(order_id)],
    )
    .await?;
    util::exec(
        conn,
        "UPDATE pu_purchase_order_line SET del_flag = '1', update_time = now() WHERE order_id = CAST($1 AS bigint)",
        &[util::opt(order_id)],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": 1}))))
}

async fn transition(
    state: &AppState,
    auth: &AuthContext,
    locale: Locale,
    order_id: i64,
    from: &[&str],
    to: &str,
    error_key: &str,
) -> Result<Value, ApiError> {
    check_order_scope(state, auth, locale, order_id).await?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let status = status_of(conn, locale, order_id).await?;
    if !from.contains(&status.as_str()) {
        return Err(util::bad(locale, error_key));
    }
    util::exec(
        conn,
        "UPDATE pu_purchase_order SET status = $2, update_time = now() WHERE order_id = CAST($1 AS bigint)",
        &[util::opt(order_id), util::opt(to)],
    )
    .await?;
    let result = detail(conn, locale, order_id).await?;
    tx.commit().await?;
    Ok(result)
}

pub async fn confirm(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(order_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let order = transition(&state, &auth, locale, order_id, &["DRAFT"], "CONFIRMED", "pu.invalid_status").await?;
    Ok(Json(ApiEnvelope::ok(order)))
}

pub async fn cancel(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(order_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    check_order_scope(&state, &auth, locale, order_id).await?;
    let mut conn = state.pool.acquire().await?;
    let received = util::scalar(
        &mut conn,
        "SELECT COUNT(*)::text FROM pu_purchase_order_line WHERE order_id = CAST($1 AS bigint) AND del_flag = '0' AND COALESCE(received_quantity, 0) > 0",
        &[util::opt(order_id)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    if received != "0" {
        return Err(util::bad(locale, "pu.invalid_status"));
    }
    drop(conn);
    let order = transition(
        &state,
        &auth,
        locale,
        order_id,
        &["DRAFT", "CONFIRMED"],
        "CANCELLED",
        "pu.invalid_status",
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(order)))
}

pub async fn close(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(order_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let order = transition(
        &state,
        &auth,
        locale,
        order_id,
        &["CONFIRMED", "PARTIALLY_RECEIVED", "RECEIVED"],
        "CLOSED",
        "pu.invalid_status",
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(order)))
}

pub async fn receive(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(order_id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    check_order_scope(&state, &auth, locale, order_id).await?;
    let warehouse_id = body
        .get("warehouseId")
        .and_then(util::value_as_i64)
        .ok_or_else(|| util::bad(locale, "wm.warehouse_required"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let status = status_of(conn, locale, order_id).await?;
    if status != "CONFIRMED" && status != "PARTIALLY_RECEIVED" {
        return Err(util::bad(locale, "pu.invalid_status"));
    }
    let order = util::one(
        conn,
        ORDER_SELECT,
        &[util::opt(order_id), None, None, util::opt(1), util::opt(0)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "pu.order_not_found"))?;
    let order_no = order
        .get("order_no")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let warehouse = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT warehouse_id, warehouse_code, warehouse_name \
         FROM wm_warehouse WHERE warehouse_id = CAST($1 AS bigint) AND del_flag = '0') t",
        &[util::opt(warehouse_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "wm.warehouse_not_found"))?;
    let warehouse_code = warehouse
        .get("warehouse_code")
        .and_then(Value::as_str)
        .map(str::to_string);
    let warehouse_name = warehouse
        .get("warehouse_name")
        .and_then(Value::as_str)
        .map(str::to_string);
    let lines = body
        .get("lines")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if lines.is_empty() {
        return Err(util::bad(locale, "pu.receive_nothing"));
    }
    let mut received_any = false;
    for item in &lines {
        let line_id = item
            .get("lineId")
            .and_then(util::value_as_i64)
            .ok_or_else(|| util::bad(locale, "pu.line_invalid"))?;
        let qty = item.get("quantity").and_then(util::parse_qty).unwrap_or(0);
        if qty <= 0 {
            continue;
        }
        received_any = true;
        let line = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM ( \
                SELECT l.line_id, l.order_id, l.material_id, \
                       COALESCE(l.material_code, m.material_code) AS material_code, \
                       COALESCE(l.material_name, m.material_name) AS material_name, \
                       COALESCE(l.material_spec, m.material_spec) AS material_spec, \
                       COALESCE(l.unit, u.uom_name) AS unit, \
                       l.order_quantity::text AS order_quantity, l.received_quantity::text AS received_quantity \
                FROM pu_purchase_order_line l LEFT JOIN bd_material m ON m.material_id = l.material_id \
    LEFT JOIN bd_unit_of_measure u ON u.uom_id = m.base_uom_id \
                WHERE l.line_id = CAST($1 AS bigint) AND l.order_id = CAST($2 AS bigint) AND l.del_flag = '0') t",
            &[util::opt(line_id), util::opt(order_id)],
        )
        .await?
        .ok_or_else(|| util::bad(locale, "pu.line_invalid"))?;
        let material_id = line
            .get("material_id")
            .and_then(util::value_as_i64)
            .unwrap_or(0);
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
        let unit = line.get("unit").and_then(Value::as_str).map(str::to_string);
        let ordered = line
            .get("order_quantity")
            .and_then(Value::as_str)
            .and_then(|text| util::parse_scaled(text, 6))
            .unwrap_or(0);
        let received = line
            .get("received_quantity")
            .and_then(Value::as_str)
            .and_then(|text| util::parse_scaled(text, 6))
            .unwrap_or(0);
        if qty > ordered - received {
            return Err(util::bad_msg(locale, "pu.receive_exceeds", &material_code));
        }
        let new_received = received + qty;
        let receive_status = if new_received >= ordered {
            "FULL_RECEIVED"
        } else {
            "PARTIAL_RECEIVED"
        };
        util::exec(
            conn,
            "UPDATE pu_purchase_order_line SET received_quantity = CAST($2 AS numeric), receive_status = $3, update_time = now() \
             WHERE line_id = CAST($1 AS bigint)",
            &[
                util::opt(line_id),
                util::opt(util::format_scaled(new_received, 6)),
                util::opt(receive_status),
            ],
        )
        .await?;
        let stock = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT stock_id, stock_quantity::text AS stock_quantity \
             FROM wm_material_stock WHERE material_id = CAST($1 AS bigint) AND warehouse_id = CAST($2 AS bigint) \
               AND del_flag = '0' ORDER BY stock_id LIMIT 1) t",
            &[util::opt(material_id), util::opt(warehouse_id)],
        )
        .await?;
        let (stock_id, before, after) = match stock {
            Some(row) => {
                let stock_id = row.get("stock_id").and_then(util::value_as_i64).unwrap_or(0);
                let before = row
                    .get("stock_quantity")
                    .and_then(Value::as_str)
                    .and_then(|text| util::parse_scaled(text, 6))
                    .unwrap_or(0);
                let after = before + qty;
                util::exec(
                    conn,
                    "UPDATE wm_material_stock SET stock_quantity = CAST($2 AS numeric), update_time = now() \
                     WHERE stock_id = CAST($1 AS bigint)",
                    &[
                        util::opt(stock_id),
                        util::opt(util::format_scaled(after, 6)),
                    ],
                )
                .await?;
                (stock_id, before, after)
            }
            None => {
                let stock_id = util::next_id(conn, "wm_material_stock", "stock_id").await?;
                util::exec(
                    conn,
                    "INSERT INTO wm_material_stock \
                     (stock_id, material_id, material_code, material_name, material_spec, base_uom_name, \
                      warehouse_id, warehouse_code, warehouse_name, stock_quantity, reserved_quantity, \
                      tenant_id, create_dept, create_by, create_time, update_time, del_flag) \
                     VALUES (CAST($1 AS bigint), CAST($2 AS bigint), $3, $4, $5, $6, CAST($7 AS bigint), $8, $9, \
                      CAST($10 AS numeric), 0, $11, 103, 1, now(), now(), '0')",
                    &[
                        util::opt(stock_id),
                        util::opt(material_id),
                        util::opt(&material_code),
                        material_name.clone(),
                        material_spec.clone(),
                        unit.clone(),
                        util::opt(warehouse_id),
                        warehouse_code.clone(),
                        warehouse_name.clone(),
                        util::opt(util::format_scaled(qty, 6)),
                        util::opt(&auth.tenant_id),
                    ],
                )
                .await?;
                (stock_id, 0i128, qty)
            }
        };
        let tx_id = util::next_id(conn, "wm_material_stock_tx", "tx_id").await?;
        util::exec(
            conn,
            "INSERT INTO wm_material_stock_tx \
             (tx_id, tx_type, material_id, material_code, material_name, material_spec, base_uom_name, \
              warehouse_id, warehouse_code, warehouse_name, source_doc_type, source_doc_id, source_doc_code, \
              source_doc_line_id, material_stock_id, tx_flag, tx_quantity, before_quantity, after_quantity, \
              tx_date, erp_date, tenant_id, create_by, create_time, del_flag) \
             VALUES (CAST($1 AS bigint), 'RECEIVE_IN', CAST($2 AS bigint), $3, $4, $5, $6, CAST($7 AS bigint), $8, $9, \
              'PU_PURCHASE_ORDER', CAST($10 AS bigint), $11, CAST($12 AS bigint), CAST($13 AS bigint), 1, \
              CAST($14 AS numeric), CAST($15 AS numeric), CAST($16 AS numeric), now(), now(), $17, 1, now(), '0')",
            &[
                util::opt(tx_id),
                util::opt(material_id),
                util::opt(&material_code),
                material_name,
                material_spec,
                unit,
                util::opt(warehouse_id),
                warehouse_code.clone(),
                warehouse_name.clone(),
                util::opt(order_id),
                util::opt(&order_no),
                util::opt(line_id),
                util::opt(stock_id),
                util::opt(util::format_scaled(qty, 6)),
                util::opt(util::format_scaled(before, 6)),
                util::opt(util::format_scaled(after, 6)),
                util::opt(&auth.tenant_id),
            ],
        )
        .await?;
    }
    if !received_any {
        return Err(util::bad(locale, "pu.receive_nothing"));
    }
    let pending = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM pu_purchase_order_line WHERE order_id = CAST($1 AS bigint) AND del_flag = '0' \
         AND COALESCE(received_quantity, 0) < order_quantity",
        &[util::opt(order_id)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    let new_status = if pending == "0" { "RECEIVED" } else { "PARTIALLY_RECEIVED" };
    util::exec(
        conn,
        "UPDATE pu_purchase_order SET status = $2, update_time = now() WHERE order_id = CAST($1 AS bigint)",
        &[util::opt(order_id), util::opt(new_status)],
    )
    .await?;
    let result = detail(conn, locale, order_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}
