//! 采购申请（pu_purchase_requisition / pu_purchase_requisition_line）：
//! 草稿新增/修改/删除、提交（SUBMITTED）、审批（APPROVED，可逐行调整批准数量）、驳回（REJECTED）、
//! 转采购订单（CONVERTED，调用采购订单内部创建逻辑生成 PO 草稿）、取消（CANCELLED）。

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

use super::purchase;
use super::util::{self, ListQuery};

const REQ_SELECT: &str = "SELECT row_to_json(t)::text FROM ( \
    SELECT r.requisition_id, r.requisition_no, r.requisition_name, r.applicant_id, r.applicant_name, \
           r.requisition_date, r.required_date, r.source_type, r.status, r.remark, r.create_time, \
           r.attr1 AS converted_order_no, r.attr3 AS converted_order_id, \
           (SELECT COUNT(*) FROM pu_purchase_requisition_line l WHERE l.requisition_id = r.requisition_id AND l.del_flag = '0') AS line_count \
    FROM pu_purchase_requisition r WHERE r.del_flag = '0' \
      AND (CAST($1 AS text) IS NULL OR r.requisition_id = CAST(CAST($1 AS text) AS bigint)) \
      AND (CAST($2 AS text) IS NULL OR r.status = $2) \
      AND (CAST($3 AS text) IS NULL OR r.requisition_no ILIKE '%' || $3 || '%' OR r.requisition_name ILIKE '%' || $3 || '%' OR r.applicant_name ILIKE '%' || $3 || '%' OR r.remark ILIKE '%' || $3 || '%') \
      AND (CAST($6 AS bigint[]) IS NULL OR r.create_by = ANY(CAST($6 AS bigint[])) OR (CAST($7 AS bigint[]) IS NOT NULL AND r.dept_id = ANY(CAST($7 AS bigint[])))) \
    ORDER BY r.requisition_date DESC NULLS LAST, r.requisition_no DESC \
    LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) t";

const LINE_SELECT: &str = "SELECT row_to_json(t)::text FROM ( \
    SELECT l.line_id, l.requisition_id, l.material_id, \
           COALESCE(l.material_code, m.material_code) AS material_code, \
           COALESCE(l.material_name, m.material_name) AS material_name, \
           COALESCE(l.material_spec, m.material_spec) AS material_spec, \
           COALESCE(l.unit, u.uom_name) AS unit, \
           l.apply_quantity, COALESCE(l.approved_quantity, 0) AS approved_quantity, \
           COALESCE(l.shortage_quantity, 0) AS shortage_quantity, l.required_date, l.remark \
    FROM pu_purchase_requisition_line l \
    LEFT JOIN bd_material m ON m.material_id = l.material_id \
    LEFT JOIN bd_unit_of_measure u ON u.uom_id = m.base_uom_id \
    WHERE l.requisition_id = CAST($1 AS bigint) AND l.del_flag = '0' \
    ORDER BY l.line_id) t";

async fn detail(conn: &mut PgConnection, locale: Locale, req_id: i64) -> Result<Value, ApiError> {
    let mut row = util::one(
        conn,
        REQ_SELECT,
        &[util::opt(req_id), None, None, util::opt(1), util::opt(0), None, None],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "pu.req_not_found"))?;
    row["lines"] = Value::Array(util::rows(conn, LINE_SELECT, &[util::opt(req_id)]).await?);
    Ok(row)
}

async fn status_of(conn: &mut PgConnection, locale: Locale, req_id: i64) -> Result<String, ApiError> {
    util::scalar(
        conn,
        "SELECT status::text FROM pu_purchase_requisition WHERE requisition_id = CAST($1 AS bigint) AND del_flag = '0'",
        &[util::opt(req_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "pu.req_not_found"))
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
    .ok_or_else(|| util::bad(locale, "pu.material_not_found"))
}

async fn save_lines(
    conn: &mut PgConnection,
    locale: Locale,
    req_id: i64,
    lines_value: &Value,
    tenant: &str,
) -> Result<(), ApiError> {
    let Some(lines) = lines_value.as_array() else {
        return Err(util::bad(locale, "pu.req_lines_required"));
    };
    if lines.is_empty() {
        return Err(util::bad(locale, "pu.req_lines_required"));
    }
    let mut next_line_id = util::next_id(conn, "pu_purchase_requisition_line", "line_id").await?;
    for line in lines {
        let material_id = line
            .get("materialId")
            .and_then(util::value_as_i64)
            .ok_or_else(|| util::bad(locale, "pu.req_line_invalid"))?;
        let material = material_row(conn, locale, material_id).await?;
        let qty = line.get("quantity").or_else(|| line.get("applyQuantity")).and_then(util::parse_qty).unwrap_or(0);
        if qty <= 0 {
            return Err(util::bad(locale, "pu.req_line_invalid"));
        }
        let required_date = util::optional_date(locale, line.get("requiredDate").and_then(Value::as_str))?;
        let remark = line.get("remark").and_then(Value::as_str).unwrap_or("").trim().to_string();
        util::exec(
            conn,
            "INSERT INTO pu_purchase_requisition_line \
             (line_id, requisition_id, material_id, material_code, material_name, material_spec, unit, \
              apply_quantity, approved_quantity, shortage_quantity, required_date, remark, tenant_id, create_by, create_time, update_time, del_flag) \
             VALUES (CAST($1 AS bigint), CAST($2 AS bigint), CAST($3 AS bigint), $4, $5, $6, $7, \
              CAST($8 AS numeric), 0, 0, CAST($9 AS timestamptz), $10, $11, 1, now(), now(), '0')",
            &[
                util::opt(next_line_id),
                util::opt(req_id),
                util::opt(material_id),
                material.get("material_code").and_then(Value::as_str).map(str::to_string),
                material.get("material_name").and_then(Value::as_str).map(str::to_string),
                material.get("material_spec").and_then(Value::as_str).map(str::to_string),
                material.get("unit").and_then(Value::as_str).map(str::to_string),
                util::opt(util::format_scaled(qty, 6)),
                required_date,
                util::opt(remark),
                util::opt(tenant),
            ],
        )
        .await?;
        next_line_id += 1;
    }
    Ok(())
}

struct ReqInput {
    name: Option<String>,
    applicant: Option<String>,
    req_date: String,
    required_date: Option<String>,
    remark: String,
}

fn parse_input(locale: Locale, body: &Value) -> Result<ReqInput, ApiError> {
    let name = body
        .get("requisitionName")
        .and_then(Value::as_str)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let applicant = body
        .get("applicantName")
        .and_then(Value::as_str)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let req_date = util::resolve_date(locale, body.get("requisitionDate").and_then(Value::as_str))?;
    let required_date = util::optional_date(locale, body.get("requiredDate").and_then(Value::as_str))?;
    let remark = body.get("remark").and_then(Value::as_str).unwrap_or("").trim().to_string();
    Ok(ReqInput { name, applicant, req_date, required_date, remark })
}


pub(crate) async fn check_req_scope(state: &AppState, auth: &AuthContext, locale: Locale, req_id: i64) -> Result<(), ApiError> {
    let mut conn = state.pool.acquire().await?;
    super::bill::ensure_table_scoped_access(
        &mut conn, &state.pool, locale, "pu_purchase_requisition", "requisition_id", req_id,
        &auth.tenant_id, auth, "pu_purchase_requisition", "create_by", "dept_id",
    ).await
}

pub async fn list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let status = query.status();
    // Day 103：采购申请行级数据权限（资源 pu_purchase_requisition，归属 create_by / dept_id）
    let (user_filter, dept_filter) = rbac::scoped_owners(&state.pool, &auth, "pu_purchase_requisition").await;
    let (user_filter, dept_filter) = (rbac::ids_literal(user_filter), rbac::ids_literal(dept_filter));
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        "SELECT COUNT(*)::text FROM pu_purchase_requisition r WHERE r.del_flag = '0' \
         AND (CAST($1 AS text) IS NULL OR r.status = $1) \
         AND (CAST($2 AS text) IS NULL OR r.requisition_no ILIKE '%' || $2 || '%' OR r.requisition_name ILIKE '%' || $2 || '%' OR r.applicant_name ILIKE '%' || $2 || '%' OR r.remark ILIKE '%' || $2 || '%') \
         AND (CAST($3 AS bigint[]) IS NULL OR r.create_by = ANY(CAST($3 AS bigint[])) OR (CAST($4 AS bigint[]) IS NOT NULL AND r.dept_id = ANY(CAST($4 AS bigint[]))))",
        &[status.clone(), kw.clone(), user_filter.clone(), dept_filter.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let items = util::rows(
        &mut conn,
        REQ_SELECT,
        &[None, status, kw, util::opt(page_size), util::opt((page - 1) * page_size), user_filter, dept_filter],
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
    Path(req_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    check_req_scope(&state, &auth, locale, req_id).await?;
    let mut conn = state.pool.acquire().await?;
    Ok(Json(ApiEnvelope::ok(detail(&mut conn, locale, req_id).await?)))
}

pub async fn create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let input = parse_input(locale, &body)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let req_id = util::next_id(conn, "pu_purchase_requisition", "requisition_id").await?;
    let prefix = format!("CGSQ{}", input.req_date.replace('-', ""));
    let req_no = util::next_doc_no(conn, "pu_purchase_requisition", "requisition_no", &prefix).await?;
    let name = input.name.unwrap_or_else(|| format!("采购申请 {req_no}"));
    save_lines(conn, locale, req_id, body.get("lines").unwrap_or(&Value::Null), &auth.tenant_id).await?;
    util::exec(
        conn,
        "INSERT INTO pu_purchase_requisition \
         (requisition_id, requisition_no, requisition_name, applicant_name, requisition_date, required_date, source_type, status, remark, \
          tenant_id, create_dept, create_by, dept_id, create_time, update_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, $3, $4, CAST($5 AS timestamptz), CAST($6 AS timestamptz), 'MANUAL', 'DRAFT', $7, \
          $8, COALESCE((SELECT dept_id FROM sys_user WHERE user_id = CAST($9 AS bigint)), 103), CAST($9 AS bigint), (SELECT dept_id FROM sys_user WHERE user_id = CAST($9 AS bigint)), now(), now(), '0')",
        &[
            util::opt(req_id),
            util::opt(&req_no),
            util::opt(&name),
            input.applicant,
            util::opt(&input.req_date),
            input.required_date,
            util::opt(input.remark),
            util::opt(&auth.tenant_id),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let result = detail(conn, locale, req_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn update(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(req_id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    check_req_scope(&state, &auth, locale, req_id).await?;
    let input = parse_input(locale, &body)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let status = status_of(conn, locale, req_id).await?;
    if status != "DRAFT" {
        return Err(util::bad(locale, "pu.req_locked"));
    }
    util::exec(
        conn,
        "DELETE FROM pu_purchase_requisition_line WHERE requisition_id = CAST($1 AS bigint)",
        &[util::opt(req_id)],
    )
    .await?;
    save_lines(conn, locale, req_id, body.get("lines").unwrap_or(&Value::Null), &auth.tenant_id).await?;
    util::exec(
        conn,
        "UPDATE pu_purchase_requisition SET requisition_name = COALESCE(CAST($2 AS text), requisition_name), \
         applicant_name = CAST($3 AS text), requisition_date = CAST($4 AS timestamptz), required_date = CAST($5 AS timestamptz), \
         remark = $6, update_time = now() WHERE requisition_id = CAST($1 AS bigint)",
        &[
            util::opt(req_id),
            input.name,
            input.applicant,
            util::opt(&input.req_date),
            input.required_date,
            util::opt(input.remark),
        ],
    )
    .await?;
    let result = detail(conn, locale, req_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn remove(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(req_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    check_req_scope(&state, &auth, locale, req_id).await?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let status = status_of(conn, locale, req_id).await?;
    if status != "DRAFT" {
        return Err(util::bad(locale, "pu.req_locked"));
    }
    util::exec(
        conn,
        "UPDATE pu_purchase_requisition SET del_flag = '1', update_time = now() WHERE requisition_id = CAST($1 AS bigint)",
        &[util::opt(req_id)],
    )
    .await?;
    util::exec(
        conn,
        "UPDATE pu_purchase_requisition_line SET del_flag = '1', update_time = now() WHERE requisition_id = CAST($1 AS bigint)",
        &[util::opt(req_id)],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": 1}))))
}

async fn transition(
    state: &AppState,
    auth: &AuthContext,
    locale: Locale,
    req_id: i64,
    from: &[&str],
    to: &str,
) -> Result<Value, ApiError> {
    check_req_scope(state, auth, locale, req_id).await?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let status = status_of(conn, locale, req_id).await?;
    if !from.contains(&status.as_str()) {
        return Err(util::bad(locale, "pu.req_invalid_status"));
    }
    util::exec(
        conn,
        "UPDATE pu_purchase_requisition SET status = $2, update_time = now() WHERE requisition_id = CAST($1 AS bigint)",
        &[util::opt(req_id), util::opt(to)],
    )
    .await?;
    let result = detail(conn, locale, req_id).await?;
    tx.commit().await?;
    Ok(result)
}

pub async fn submit(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(req_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let result = transition(&state, &auth, locale, req_id, &["DRAFT"], "SUBMITTED").await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn reject(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(req_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let result = transition(&state, &auth, locale, req_id, &["SUBMITTED"], "REJECTED").await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn cancel(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(req_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let result = transition(&state, &auth, locale, req_id, &["DRAFT", "SUBMITTED", "APPROVED"], "CANCELLED").await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

/// 审批：SUBMITTED → APPROVED。可传入 `lines: [{lineId, approvedQuantity}]` 逐行调整批准数量；
/// 未提供时默认按申请数量全额批准；批准数量必须在 [0, 申请数量] 之间且至少一行 > 0。
pub async fn approve(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(req_id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    check_req_scope(&state, &auth, locale, req_id).await?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let status = status_of(conn, locale, req_id).await?;
    if status != "SUBMITTED" {
        return Err(util::bad(locale, "pu.req_invalid_status"));
    }
    match body.get("lines").and_then(Value::as_array) {
        Some(lines) if !lines.is_empty() => {
            for item in lines {
                let line_id = item
                    .get("lineId")
                    .and_then(util::value_as_i64)
                    .ok_or_else(|| util::bad(locale, "pu.req_line_invalid"))?;
                let approved = item
                    .get("approvedQuantity")
                    .and_then(util::parse_qty)
                    .unwrap_or(-1);
                let line = util::one(
                    conn,
                    "SELECT row_to_json(t)::text FROM (SELECT line_id, material_code, apply_quantity::text AS apply_quantity \
                     FROM pu_purchase_requisition_line WHERE line_id = CAST($1 AS bigint) AND requisition_id = CAST($2 AS bigint) AND del_flag = '0') t",
                    &[util::opt(line_id), util::opt(req_id)],
                )
                .await?
                .ok_or_else(|| util::bad(locale, "pu.req_line_invalid"))?;
                let apply = line
                    .get("apply_quantity")
                    .and_then(Value::as_str)
                    .and_then(|text| util::parse_scaled(text, 6))
                    .unwrap_or(0);
                if approved < 0 || approved > apply {
                    let code = line.get("material_code").and_then(Value::as_str).unwrap_or("");
                    return Err(util::bad_msg(locale, "pu.req_approve_invalid", code));
                }
                util::exec(
                    conn,
                    "UPDATE pu_purchase_requisition_line SET approved_quantity = CAST($2 AS numeric), update_time = now() \
                     WHERE line_id = CAST($1 AS bigint)",
                    &[util::opt(line_id), util::opt(util::format_scaled(approved, 6))],
                )
                .await?;
            }
        }
        _ => {
            util::exec(
                conn,
                "UPDATE pu_purchase_requisition_line SET approved_quantity = apply_quantity, update_time = now() \
                 WHERE requisition_id = CAST($1 AS bigint) AND del_flag = '0'",
                &[util::opt(req_id)],
            )
            .await?;
        }
    }
    let positive = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM pu_purchase_requisition_line WHERE requisition_id = CAST($1 AS bigint) AND del_flag = '0' AND approved_quantity > 0",
        &[util::opt(req_id)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    if positive == "0" {
        return Err(util::bad(locale, "pu.req_nothing_approved"));
    }
    util::exec(
        conn,
        "UPDATE pu_purchase_requisition SET status = 'APPROVED', update_time = now() WHERE requisition_id = CAST($1 AS bigint)",
        &[util::opt(req_id)],
    )
    .await?;
    let result = detail(conn, locale, req_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

/// 转采购订单：APPROVED → CONVERTED；按批准数量（approved_quantity > 0 的行）生成采购订单草稿，
/// 单价取物料参考价（参考价为 0/空的按 0），并在申请单 attr1/attr3 记录生成的订单号与订单 ID。
pub async fn convert(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(req_id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    check_req_scope(&state, &auth, locale, req_id).await?;
    let vendor_id = body
        .get("vendorId")
        .and_then(util::value_as_i64)
        .ok_or_else(|| util::bad(locale, "pu.vendor_required"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let status = status_of(conn, locale, req_id).await?;
    if status != "APPROVED" {
        return Err(util::bad(locale, "pu.req_invalid_status"));
    }
    let req = detail(conn, locale, req_id).await?;
    let req_no = req.get("requisition_no").and_then(Value::as_str).unwrap_or("").to_string();
    let mut order_lines = Vec::new();
    for line in req.get("lines").and_then(Value::as_array).cloned().unwrap_or_default() {
        let approved = line
            .get("approved_quantity")
            .and_then(util::parse_qty)
            .unwrap_or(0);
        if approved <= 0 {
            continue;
        }
        let material_id = line.get("material_id").and_then(util::value_as_i64).unwrap_or(0);
        if material_id <= 0 {
            continue;
        }
        order_lines.push(json!({
            "materialId": material_id.to_string(),
            "quantity": util::format_scaled(approved, 6),
            "remark": line.get("remark").and_then(Value::as_str).unwrap_or(""),
        }));
    }
    if order_lines.is_empty() {
        return Err(util::bad(locale, "pu.req_nothing_approved"));
    }
    let order_date = body
        .get("orderDate")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .map(str::to_string);
    let expected = body
        .get("expectedArrivalDate")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .map(str::to_string)
        .or_else(|| req.get("required_date").and_then(Value::as_str).map(|text| text.chars().take(10).collect()));
    let remark = body
        .get("remark")
        .and_then(Value::as_str)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| format!("由采购申请 {req_no} 生成"));
    let mut order_body = json!({
        "vendorId": vendor_id.to_string(),
        "remark": remark,
        "lines": order_lines,
    });
    if let Some(date) = order_date {
        order_body["orderDate"] = json!(date);
    }
    if let Some(date) = expected {
        order_body["expectedArrivalDate"] = json!(date);
    }
    let order = purchase::create_order_in_conn(conn, locale, &order_body, &auth.tenant_id, auth.user_id).await?;
    let order_id = order.get("order_id").and_then(util::value_as_i64).unwrap_or(0);
    let order_no = order.get("order_no").and_then(Value::as_str).unwrap_or("").to_string();
    util::exec(
        conn,
        "UPDATE pu_purchase_requisition SET status = 'CONVERTED', attr1 = $2, attr3 = CAST($3 AS bigint), update_time = now() \
         WHERE requisition_id = CAST($1 AS bigint)",
        &[util::opt(req_id), util::opt(&order_no), util::opt(order_id)],
    )
    .await?;
    let result = detail(conn, locale, req_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"requisition": result, "order": order}))))
}
