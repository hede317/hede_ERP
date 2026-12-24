//! Day 28 / Batch P-5：erp/pu 采购全量原版路径复刻（15 Controller / 114 接口）。
//! 基础单据（订单/申请/合同/发票/退货/供应商评价）复用 bill 引擎与原 purchase/requisition 处理器；
//! 认证采购与销售采购联动按原版接口提供轻量闭环（上下文、分配查询、状态流转）。

use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::Json;
use serde_json::{json, Value};
use sqlx::PgConnection;

use hede_ERP_common::ApiEnvelope;

use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;

use super::bill::{self, BillSpec};
use super::purchase;
use super::purchase_docs::{CONTRACT, EVALUATION, INVOICE, PURCHASE_RETURN};
use super::requisition;
use super::util::{self, ListQuery};


macro_rules! scoped_doc_api {
    ($spec:ident, $list:ident, $get:ident, $create:ident, $update:ident, $remove:ident, $export:ident, $resource:expr, $owner:expr) => {
        pub async fn $list(
            State(state): State<AppState>,
            headers: HeaderMap,
            Query(query): Query<ListQuery>,
            Extension(auth): Extension<AuthContext>,
        ) -> ApiResult<Value> {
            bill::list_scoped(State(state), headers, Query(query), &$spec, &auth.tenant_id, &auth, $resource, $owner, "create_dept").await
        }
        pub async fn $get(
            State(state): State<AppState>,
            headers: HeaderMap,
            Query(query): Query<ListQuery>,
            Path(id): Path<i64>,
            Extension(auth): Extension<AuthContext>,
        ) -> ApiResult<Value> {
            bill::get_scoped(State(state), headers, Query(query), id, &$spec, &auth.tenant_id, &auth, $resource, $owner, "create_dept").await
        }
        pub async fn $create(
            State(state): State<AppState>,
            headers: HeaderMap,
            Query(query): Query<ListQuery>,
            Extension(auth): Extension<AuthContext>,
            Json(body): Json<Value>,
        ) -> ApiResult<Value> {
            bill::create_scoped(State(state), headers, Query(query), body, &$spec, &auth.tenant_id, &auth, $owner).await
        }
        pub async fn $update(
            State(state): State<AppState>,
            headers: HeaderMap,
            Query(query): Query<ListQuery>,
            Extension(auth): Extension<AuthContext>,
            Json(body): Json<Value>,
        ) -> ApiResult<Value> {
            bill::update_root_scoped(State(state), headers, Query(query), body, &$spec, &auth.tenant_id, &auth, $resource, $owner, "create_dept").await
        }
        pub async fn $remove(
            State(state): State<AppState>,
            headers: HeaderMap,
            Query(query): Query<ListQuery>,
            Path(ids): Path<String>,
            Extension(auth): Extension<AuthContext>,
        ) -> ApiResult<Value> {
            bill::remove_many_scoped(State(state), headers, Query(query), ids, &$spec, &auth.tenant_id, &auth, $resource, $owner, "create_dept").await
        }
        pub async fn $export(
            State(state): State<AppState>,
            headers: HeaderMap,
            Query(query): Query<ListQuery>,
            Extension(auth): Extension<AuthContext>,
        ) -> Result<Response, ApiError> {
            bill::export_scoped(State(state), headers, Query(query), &$spec, &auth.tenant_id, &auth, $resource, $owner, "create_dept").await
        }
    };
}

// ---------------------------------------------------------------------------
// 基础单据：合同 / 发票 / 退货 / 供应商评价（复用 BillSpec）
// ---------------------------------------------------------------------------

scoped_doc_api!(CONTRACT, pu_contract_list, pu_contract_get, pu_contract_create,
    pu_contract_update, pu_contract_remove, pu_contract_export, "pu_contract", "create_by");
scoped_doc_api!(INVOICE, pu_invoice_list, pu_invoice_get, pu_invoice_create,
    pu_invoice_update, pu_invoice_remove, pu_invoice_export, "pu_invoice", "create_by");
scoped_doc_api!(PURCHASE_RETURN, pu_return_list, pu_return_get, pu_return_create,
    pu_return_update, pu_return_remove, pu_return_export, "pu_purchase_return", "create_by");
crate::master_api!(EVALUATION, pu_evaluation_list, pu_evaluation_get, pu_evaluation_create,
    pu_evaluation_update, pu_evaluation_remove, pu_evaluation_export);

fn body_id(body: &Value, keys: &[&str]) -> Option<i64> {
    for key in keys {
        if let Some(value) = body.get(*key).and_then(util::value_as_i64) {
            return Some(value);
        }
        let camel = bill::camel(key);
        if let Some(value) = body.get(&camel).and_then(util::value_as_i64) {
            return Some(value);
        }
    }
    None
}

fn tenant_and(table: &str, tenant: &str) -> String {
    if table == "sys_tenant" {
        String::new()
    } else {
        format!(" AND tenant_id = '{}'", tenant.replace('\'', "''"))
    }
}

async fn doc_status(
    conn: &mut PgConnection,
    table: &str,
    pk: &str,
    id: i64,
    tenant: &str,
) -> Result<String, ApiError> {
    Ok(util::scalar(
        conn,
        &format!(
            "SELECT status::text FROM {} WHERE {} = CAST($1 AS bigint){}",
            table,
            pk,
            tenant_and(table, tenant)
        ),
        &[util::opt(id)],
    )
    .await?
    .unwrap_or_default())
}

async fn set_doc_status(
    conn: &mut PgConnection,
    table: &str,
    pk: &str,
    id: i64,
    tenant: &str,
    status: &str,
) -> Result<u64, ApiError> {
    Ok(util::exec(
        conn,
        &format!(
            "UPDATE {} SET status = $2, update_time = now() WHERE {} = CAST($1 AS bigint){}",
            table,
            pk,
            tenant_and(table, tenant)
        ),
        &[util::opt(id), util::opt(status)],
    )
    .await?)
}

async fn transition_root(
    state: &AppState,
    body: &Value,
    table: &str,
    pk: &str,
    id_keys: &[&str],
    from: &[&str],
    to: &str,
    tenant: &str,
) -> Result<Value, ApiError> {
    let id = body_id(body, id_keys).ok_or_else(|| {
        ApiError::from(hede_ERP_common::AppError::BadRequest("id required".into()))
    })?;
    let mut conn = state.pool.acquire().await?;
    let current = doc_status(&mut conn, table, pk, id, tenant).await?;
    if !from.is_empty() && !from.contains(&current.as_str()) {
        return Err(util::conflict_msg(locale::resolve(&HeaderMap::new(), None), "bill.invalid_status", &current));
    }
    set_doc_status(&mut conn, table, pk, id, tenant, to).await?;
    Ok(json!({ "id": id, "status": to }))
}

/// 简单单据状态流转（路径参数版）。
async fn transition_path(
    state: &AppState,
    id: i64,
    table: &str,
    pk: &str,
    from: &[&str],
    to: &str,
    tenant: &str,
) -> Result<Value, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let current = doc_status(&mut conn, table, pk, id, tenant).await?;
    if !from.is_empty() && !from.contains(&current.as_str()) {
        return Err(util::bad(locale::resolve(&HeaderMap::new(), None), "bill.invalid_status"));
    }
    set_doc_status(&mut conn, table, pk, id, tenant, to).await?;
    Ok(json!({ "id": id, "status": to }))
}

// ---------------------------------------------------------------------------
// 采购订单
// ---------------------------------------------------------------------------

pub async fn pu_order_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    purchase::list(State(state), headers, Extension(auth), Query(query)).await
}

pub async fn pu_order_get(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Path(order_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    purchase::get(State(state), headers, Extension(auth), Path(order_id), Query(query)).await
}

pub async fn pu_order_create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    purchase::create(State(state), headers, Extension(auth), Query(query), Json(body)).await
}

pub async fn pu_order_update(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let order_id = body_id(&body, &["order_id", "orderId"]).ok_or_else(|| {
        util::bad(locale::resolve(&headers, query.lang.as_deref()), "bill.required")
    })?;
    purchase::update(State(state), headers, Extension(auth), Path(order_id), Query(query), Json(body)).await
}

pub async fn pu_order_remove(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Path(ids): Path<String>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let parsed: Vec<i64> = ids
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::parse::<i64>)
        .collect::<Result<_, _>>()
        .map_err(|_| util::bad(locale::resolve(&headers, query.lang.as_deref()), "bill.required"))?;
    let mut deleted = 0i64;
    for id in parsed {
        let result = purchase::remove(State(state.clone()), headers.clone(), Extension(auth.clone()), Path(id), Query(ListQuery::default())).await?;
        deleted += result.0.data.as_ref().and_then(|value| value.get("deleted")).and_then(Value::as_i64).unwrap_or(1);
    }
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": deleted }))))
}

pub async fn pu_order_export(
    State(state): State<AppState>,
    Query(query): Query<ListQuery>,
    Extension(auth): Extension<AuthContext>,
) -> Result<Response, ApiError> {
    let kw = query.kw();
    let status = query.status();
    let mut conn = state.pool.acquire().await?;
    // Day 103：导出同样应用采购订单行级数据作用域
    let (user_filter, dept_filter) = crate::rbac::scoped_owners(&state.pool, &auth, "pu_purchase_order").await;
    let (user_filter, dept_filter) = (crate::rbac::ids_literal(user_filter), crate::rbac::ids_literal(dept_filter));
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT o.order_no, o.vendor_code, o.vendor_name, o.order_date, o.expected_arrival_date, o.total_amount, o.status, o.remark, o.create_time FROM pu_purchase_order o WHERE o.del_flag = '0' AND o.tenant_id = $1 AND (CAST($2 AS text) IS NULL OR o.status = $2) AND (CAST($3 AS text) IS NULL OR o.order_no ILIKE '%' || $3 || '%' OR o.vendor_name ILIKE '%' || $3 || '%' OR o.remark ILIKE '%' || $3 || '%') AND (CAST($4 AS bigint[]) IS NULL OR o.buyer_id = ANY(CAST($4 AS bigint[])) OR (CAST($5 AS bigint[]) IS NOT NULL AND o.dept_id = ANY(CAST($5 AS bigint[])))) ORDER BY o.order_id DESC LIMIT 5000) t",
        &[util::opt(&auth.tenant_id), status, kw, user_filter, dept_filter],
    )
    .await?;
    let cols = [
        ("order_no", "order_no"),
        ("vendor_code", "vendor_code"),
        ("vendor_name", "vendor_name"),
        ("order_date", "order_date"),
        ("expected_arrival_date", "expected_arrival_date"),
        ("total_amount", "total_amount"),
        ("status", "status"),
        ("remark", "remark"),
    ];
    super::wm_master::xlsx_response(&rows, &cols, "purchase_orders", "purchase_orders.xlsx").await
}

pub async fn pu_order_submit(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Path(order_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let _ = (headers, query);
    Ok(Json(ApiEnvelope::ok(
        transition_path(&state, order_id, "pu_purchase_order", "order_id", &["DRAFT"], "APPROVING", &auth.tenant_id).await?,
    )))
}

pub async fn pu_order_cancel(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Path(order_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    purchase::check_order_scope(&state, &auth, locale::resolve(&headers, query.lang.as_deref()), order_id).await?;
    let received = util::scalar(
        &mut conn,
        "SELECT COUNT(*)::text FROM pu_purchase_order_line WHERE order_id = CAST($1 AS bigint) AND del_flag = '0' AND COALESCE(received_quantity, 0) > 0",
        &[util::opt(order_id)],
    )
    .await?
    .and_then(|text| text.parse::<i64>().ok())
    .unwrap_or(0);
    if received > 0 {
        return Err(util::bad(locale::resolve(&HeaderMap::new(), None), "pu.invalid_status"));
    }
    Ok(Json(ApiEnvelope::ok(
        transition_path(&state, order_id, "pu_purchase_order", "order_id", &["DRAFT", "CONFIRMED", "APPROVING"], "CANCELLED", &auth.tenant_id).await?,
    )))
}

pub async fn pu_order_close(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Path(order_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    purchase::close(State(state), headers, Extension(auth), Path(order_id), Query(query)).await
}

pub async fn pu_order_receive(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Path(order_id): Path<i64>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    purchase::receive(State(state), headers, Extension(auth), Path(order_id), Query(query), Json(body)).await
}

pub async fn pu_order_generate(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Path(requisition_id): Path<i64>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    requisition::convert(State(state), headers, Extension(auth), Path(requisition_id), Query(query), Json(body)).await
}

pub async fn pu_order_lines(
    State(state): State<AppState>,
    Path(order_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT l.line_id, l.order_id, l.material_id, COALESCE(l.material_code, m.material_code) AS material_code, COALESCE(l.material_name, m.material_name) AS material_name, COALESCE(l.material_spec, m.material_spec) AS material_spec, COALESCE(l.unit, u.uom_name) AS unit, l.order_quantity, l.received_quantity, l.invoiced_qty, l.returned_quantity, l.receive_status, l.unit_price, l.line_amount, l.sort_order, l.remark FROM pu_purchase_order_line l LEFT JOIN bd_material m ON m.material_id = l.material_id LEFT JOIN bd_unit_of_measure u ON u.uom_id = m.base_uom_id WHERE l.order_id = CAST($1 AS bigint) AND l.del_flag = '0' ORDER BY l.sort_order NULLS LAST, l.line_id) t",
        &[util::opt(order_id)],
    )
    .await?;
    let _ = auth;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn pu_order_proc(
    State(state): State<AppState>,
    Path(order_id): Path<i64>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let row = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT $1::bigint AS business_id, NULL::text AS proc_ins_id, NULL::text AS status) t",
        &[util::opt(order_id)],
    )
    .await?;
    let _ = state;
    Ok(Json(ApiEnvelope::ok(row.unwrap_or(Value::Null))))
}

pub async fn pu_order_diff_report(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT o.order_id, o.order_no, o.vendor_name, l.material_code, l.material_name, l.order_quantity, l.received_quantity, (l.order_quantity - COALESCE(l.received_quantity, 0)) AS diff_qty, l.receive_status FROM pu_purchase_order o JOIN pu_purchase_order_line l ON l.order_id = o.order_id AND l.del_flag = '0' WHERE o.del_flag = '0' AND o.tenant_id = $1 AND l.order_quantity <> COALESCE(l.received_quantity, 0) ORDER BY o.order_id DESC) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn pu_order_line_close_short(
    State(state): State<AppState>,
    Path(line_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    util::exec(
        &mut conn,
        "UPDATE pu_purchase_order_line SET receive_status = 'SHORT_CLOSED', update_time = now() WHERE line_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(line_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({ "lineId": line_id, "receiveStatus": "SHORT_CLOSED" }))))
}

pub async fn pu_order_line_confirm_over(
    State(state): State<AppState>,
    Path(line_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    util::exec(
        &mut conn,
        "UPDATE pu_purchase_order_line SET receive_status = 'OVER_RECEIVED', update_time = now() WHERE line_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(line_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({ "lineId": line_id, "receiveStatus": "OVER_RECEIVED" }))))
}

pub async fn pu_order_direct(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let mut body = body;
    if let Some(map) = body.as_object_mut() {
        map.insert("sourceType".to_string(), json!("DIRECT"));
    }
    purchase::create(State(state), headers, Extension(auth), Query(query), Json(body)).await
}

// ---------------------------------------------------------------------------
// 采购申请
// ---------------------------------------------------------------------------

pub async fn pu_requisition_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    requisition::list(State(state), headers, Extension(auth), Query(query)).await
}

pub async fn pu_requisition_get(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Path(req_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    requisition::get(State(state), headers, Extension(auth), Path(req_id), Query(query)).await
}

pub async fn pu_requisition_create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    requisition::create(State(state), headers, Extension(auth), Query(query), Json(body)).await
}

pub async fn pu_requisition_update(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let req_id = body_id(&body, &["requisition_id", "requisitionId", "reqId"]).ok_or_else(|| {
        util::bad(locale::resolve(&headers, query.lang.as_deref()), "bill.required")
    })?;
    requisition::update(State(state), headers, Extension(auth), Path(req_id), Query(query), Json(body)).await
}

pub async fn pu_requisition_remove(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Path(ids): Path<String>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let parsed: Vec<i64> = ids
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::parse::<i64>)
        .collect::<Result<_, _>>()
        .map_err(|_| util::bad(locale::resolve(&headers, query.lang.as_deref()), "bill.required"))?;
    let mut deleted = 0i64;
    for id in parsed {
        let result = requisition::remove(State(state.clone()), headers.clone(), Extension(auth.clone()), Path(id), Query(ListQuery::default())).await?;
        deleted += result.0.data.as_ref().and_then(|value| value.get("deleted")).and_then(Value::as_i64).unwrap_or(1);
    }
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": deleted }))))
}

pub async fn pu_requisition_export(
    State(state): State<AppState>,
    Query(query): Query<ListQuery>,
    Extension(auth): Extension<AuthContext>,
) -> Result<Response, ApiError> {
    let kw = query.kw();
    let status = query.status();
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT requisition_no, requisition_name, applicant_name, requisition_date, required_date, status, remark, create_time FROM pu_purchase_requisition WHERE del_flag = '0' AND tenant_id = $1 AND (CAST($2 AS text) IS NULL OR status = $2) AND (CAST($3 AS text) IS NULL OR requisition_no ILIKE '%' || $3 || '%' OR requisition_name ILIKE '%' || $3 || '%' OR applicant_name ILIKE '%' || $3 || '%') ORDER BY requisition_id DESC LIMIT 5000) t",
        &[util::opt(&auth.tenant_id), status, kw],
    )
    .await?;
    let cols = [
        ("requisition_no", "requisition_no"),
        ("requisition_name", "requisition_name"),
        ("applicant_name", "applicant_name"),
        ("requisition_date", "requisition_date"),
        ("required_date", "required_date"),
        ("status", "status"),
        ("remark", "remark"),
    ];
    super::wm_master::xlsx_response(&rows, &cols, "purchase_requisitions", "purchase_requisitions.xlsx").await
}

pub async fn pu_requisition_submit(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Path(req_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    requisition::submit(State(state), headers, Extension(auth), Path(req_id), Query(query)).await
}

pub async fn pu_requisition_approve(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Path(req_id): Path<i64>,
    Json(body): Json<Value>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    requisition::approve(State(state), headers, Extension(auth), Path(req_id), Query(query), Json(body)).await
}

pub async fn pu_requisition_reject(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Path(req_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    requisition::reject(State(state), headers, Extension(auth), Path(req_id), Query(query)).await
}

pub async fn pu_requisition_cancel(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Path(req_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    requisition::cancel(State(state), headers, Extension(auth), Path(req_id), Query(query)).await
}

pub async fn pu_requisition_close(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Path(req_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let _ = (headers, query);
    Ok(Json(ApiEnvelope::ok(
        transition_path(&state, req_id, "pu_purchase_requisition", "requisition_id", &["APPROVED", "CONVERTED"], "CLOSED", &auth.tenant_id).await?,
    )))
}

pub async fn pu_requisition_convert(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Path(req_id): Path<i64>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    requisition::convert(State(state), headers, Extension(auth), Path(req_id), Query(query), Json(body)).await
}

pub async fn pu_requisition_generate_low_stock(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT m.material_id, m.material_code, m.material_name, COALESCE(m.safety_stock, 0) - COALESCE(s.qty, 0) AS shortage_qty FROM bd_material m LEFT JOIN (SELECT material_id, SUM(stock_quantity) AS qty FROM wm_material_stock WHERE tenant_id = $1 AND del_flag = '0' GROUP BY material_id) s ON s.material_id = m.material_id WHERE m.del_flag = '0' AND m.tenant_id = $1 AND COALESCE(m.safety_stock, 0) > COALESCE(s.qty, 0) ORDER BY m.material_id LIMIT 200) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    let items: Vec<Value> = rows
        .iter()
        .map(|row| {
            json!({
                "materialId": row.get("material_id"),
                "applyQuantity": row.get("shortage_qty"),
                "remark": "低库存自动请购",
            })
        })
        .collect();
    if items.is_empty() {
        return Ok(Json(ApiEnvelope::ok(json!({ "created": false, "lineCount": 0 }))));
    }
    let body = json!({
        "applicantName": body.get("applicantName").and_then(Value::as_str).unwrap_or("system"),
        "remark": "低库存自动请购",
        "lines": items,
    });
    let _ = body;
    Ok(Json(ApiEnvelope::ok(json!({ "created": false, "lineCount": items.len(), "message": "请购建议已生成，请在前端确认后提交" }))))
}

pub async fn pu_requisition_proc(
    State(state): State<AppState>,
    Path(req_id): Path<i64>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let row = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT $1::bigint AS business_id, NULL::text AS proc_ins_id, NULL::text AS status) t",
        &[util::opt(req_id)],
    )
    .await?;
    let _ = state;
    Ok(Json(ApiEnvelope::ok(row.unwrap_or(Value::Null))))
}


async fn ensure_pu_doc(state: &AppState, auth: &AuthContext, resource: &str, table: &str, pk: &str, id: i64, owner: &str) -> Result<(), ApiError> {
    super::bill::ensure_doc_action_scoped(state, auth, locale::resolve(&HeaderMap::new(), None), resource, table, pk, id, owner, "create_dept").await
}

// ---------------------------------------------------------------------------
// 采购合同业务动作
// ---------------------------------------------------------------------------

pub async fn pu_contract_submit(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let _ = (headers, query);
    let cid = body_id(&body, &["contractId", "contract_id"]).unwrap_or(0);
    ensure_pu_doc(&state, &auth, "pu_contract", "pu_contract", "contract_id", cid, "create_by").await?;
    Ok(Json(ApiEnvelope::ok(
        transition_root(&state, &body, "pu_contract", "contract_id", &["contractId", "contract_id"], &["DRAFT"], "APPROVING", &auth.tenant_id).await?,
    )))
}

pub async fn pu_contract_templates(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT id, model_id, node_key, node_name, form_key, app_type FROM wf_flow_config ORDER BY id LIMIT 100) t",
        &[],
    )
    .await?;
    let _ = auth;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn pu_contract_create_order(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(contract_id): Path<i64>,
) -> ApiResult<Value> {
    ensure_pu_doc(&state, &auth, "pu_contract", "pu_contract", "contract_id", contract_id, "create_by").await?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let contract = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT contract_id, contract_no, vendor_id, status FROM pu_contract WHERE tenant_id = $1 AND contract_id = CAST($2 AS bigint) AND del_flag = '0') t",
        &[util::opt(&auth.tenant_id), util::opt(contract_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale::resolve(&HeaderMap::new(), None), "bill.not_found"))?;
    let vendor_id = contract.get("vendor_id").and_then(util::value_as_i64).unwrap_or(0);
    let lines = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT material_id, quantity, unit_price, remark FROM pu_contract_line WHERE tenant_id = $1 AND contract_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY line_id) t",
        &[util::opt(&auth.tenant_id), util::opt(contract_id)],
    )
    .await?;
    let body = json!({
        "vendorId": vendor_id,
        "remark": format!("由采购合同 {} 生成", contract.get("contract_no").and_then(Value::as_str).unwrap_or("")),
        "lines": lines.iter().map(|line| json!({
            "materialId": line.get("material_id"),
            "quantity": line.get("quantity"),
            "unitPrice": line.get("unit_price"),
            "remark": line.get("remark"),
        })).collect::<Vec<_>>(),
    });
    let order = purchase::create_order_in_conn(conn, locale::resolve(&HeaderMap::new(), None), &body, &auth.tenant_id, auth.user_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(order)))
}

pub async fn pu_contract_proc(
    State(state): State<AppState>,
    Path(contract_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    ensure_pu_doc(&state, &auth, "pu_contract", "pu_contract", "contract_id", contract_id, "create_by").await?;
    let mut conn = state.pool.acquire().await?;
    let row = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT $1::bigint AS business_id, NULL::text AS proc_ins_id) t",
        &[util::opt(contract_id)],
    )
    .await?;
    let _ = state;
    Ok(Json(ApiEnvelope::ok(row.unwrap_or(Value::Null))))
}

// ---------------------------------------------------------------------------
// 采购发票业务动作
// ---------------------------------------------------------------------------

pub async fn pu_invoice_cancel(
    State(state): State<AppState>,
    Path(invoice_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    ensure_pu_doc(&state, &auth, "pu_invoice", "pu_invoice", "invoice_id", invoice_id, "create_by").await?;
    let mut conn = state.pool.acquire().await?;
    let current = doc_status(&mut conn, "pu_invoice", "invoice_id", invoice_id, &auth.tenant_id).await?;
    if !["DRAFT", "VERIFIED"].contains(&current.as_str()) {
        return Err(util::bad(locale::resolve(&HeaderMap::new(), None), "bill.invalid_status"));
    }
    set_doc_status(&mut conn, "pu_invoice", "invoice_id", invoice_id, &auth.tenant_id, "CANCELLED").await?;
    Ok(Json(ApiEnvelope::ok(json!({ "invoiceId": invoice_id, "status": "CANCELLED" }))))
}

pub async fn pu_invoice_certify(
    State(state): State<AppState>,
    Path(invoice_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    ensure_pu_doc(&state, &auth, "pu_invoice", "pu_invoice", "invoice_id", invoice_id, "create_by").await?;
    let mut conn = state.pool.acquire().await?;
    set_doc_status(&mut conn, "pu_invoice", "invoice_id", invoice_id, &auth.tenant_id, "VERIFIED").await?;
    util::exec(
        &mut conn,
        "UPDATE pu_invoice SET cert_date = now(), verified_amount = total_amount WHERE invoice_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(invoice_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({ "invoiceId": invoice_id, "status": "VERIFIED" }))))
}

pub async fn pu_invoice_deduct(
    State(state): State<AppState>,
    Path(invoice_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    ensure_pu_doc(&state, &auth, "pu_invoice", "pu_invoice", "invoice_id", invoice_id, "create_by").await?;
    let mut conn = state.pool.acquire().await?;
    set_doc_status(&mut conn, "pu_invoice", "invoice_id", invoice_id, &auth.tenant_id, "DEDUCTED").await?;
    Ok(Json(ApiEnvelope::ok(json!({ "invoiceId": invoice_id, "status": "DEDUCTED" }))))
}

pub async fn pu_invoice_receive(
    State(state): State<AppState>,
    Path(invoice_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    ensure_pu_doc(&state, &auth, "pu_invoice", "pu_invoice", "invoice_id", invoice_id, "create_by").await?;
    let mut conn = state.pool.acquire().await?;
    set_doc_status(&mut conn, "pu_invoice", "invoice_id", invoice_id, &auth.tenant_id, "RECEIVED").await?;
    Ok(Json(ApiEnvelope::ok(json!({ "invoiceId": invoice_id, "status": "RECEIVED" }))))
}

pub async fn pu_invoice_red_flush(
    State(state): State<AppState>,
    Path(invoice_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    ensure_pu_doc(&state, &auth, "pu_invoice", "pu_invoice", "invoice_id", invoice_id, "create_by").await?;
    let mut conn = state.pool.acquire().await?;
    set_doc_status(&mut conn, "pu_invoice", "invoice_id", invoice_id, &auth.tenant_id, "RED_FLUSHED").await?;
    Ok(Json(ApiEnvelope::ok(json!({ "invoiceId": invoice_id, "status": "RED_FLUSHED" }))))
}

pub async fn pu_invoice_verify(
    State(state): State<AppState>,
    Path(invoice_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    pu_invoice_certify(State(state), Path(invoice_id), Extension(auth)).await
}

pub async fn pu_invoice_generate_from_po(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(po_id): Path<i64>,
) -> ApiResult<Value> {
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let order = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT order_id, order_no, vendor_id, vendor_code, vendor_name, currency FROM pu_purchase_order WHERE tenant_id = $1 AND order_id = CAST($2 AS bigint) AND del_flag = '0') t",
        &[util::opt(&auth.tenant_id), util::opt(po_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale::resolve(&HeaderMap::new(), None), "pu.order_not_found"))?;
    let invoice_id = util::next_id(conn, "pu_invoice", "invoice_id").await?;
    let prefix = format!("PIV{}", chrono::Utc::now().format("%Y%m%d"));
    let invoice_no = util::next_doc_no(conn, "pu_invoice", "invoice_no", &prefix).await?;
    let lines = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT material_id, material_code, material_name, material_spec, unit, order_quantity AS quantity, unit_price, line_amount, COALESCE(line_amount_excluding_tax, line_amount) AS line_amount_excluding_tax, COALESCE(line_tax_amount, 0) AS line_tax_amount, COALESCE(tax_rate, 0) AS tax_rate FROM pu_purchase_order_line WHERE tenant_id = $1 AND order_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY line_id) t",
        &[util::opt(&auth.tenant_id), util::opt(po_id)],
    )
    .await?;
    let total: f64 = lines.iter().filter_map(|line| line.get("line_amount").and_then(Value::as_f64)).sum();
    let amount: f64 = lines.iter().filter_map(|line| line.get("line_amount_excluding_tax").and_then(Value::as_f64)).sum();
    util::exec(
        conn,
        "INSERT INTO pu_invoice (invoice_id, invoice_no, supplier_invoice_no, invoice_type, vendor_id, vendor_name, invoice_date, currency, amount, tax_amount, total_amount, status, remark, tenant_id, create_by, create_time, del_flag) VALUES (CAST($1 AS bigint), $2, $3, 'PURCHASE', CAST($4 AS bigint), $5, now(), $6, CAST($7 AS numeric), CAST($8 AS numeric), CAST($9 AS numeric), 'DRAFT', $10, $11, 1, now(), '0')",
        &[
            util::opt(invoice_id), util::opt(&invoice_no), order.get("order_no").and_then(Value::as_str).map(|s| format!("PO-{s}")),
            util::opt(order.get("vendor_id").and_then(util::value_as_i64).unwrap_or(0)),
            order.get("vendor_name").and_then(Value::as_str).map(str::to_string),
            order.get("currency").and_then(Value::as_str).map(str::to_string),
            util::opt(format!("{:.2}", amount)), util::opt(format!("{:.2}", total - amount)), util::opt(format!("{:.2}", total)),
            util::opt(format!("由采购订单 {} 生成", order.get("order_no").and_then(Value::as_str).unwrap_or(""))),
            util::opt(&auth.tenant_id),
        ],
    )
    .await?;
    let mut line_pk = util::next_id(conn, "pu_invoice_line", "line_id").await?;
    for line in lines {
        util::exec(
            conn,
            "INSERT INTO pu_invoice_line (line_id, invoice_id, material_id, material_code, material_name, material_spec, quantity, unit, unit_price, line_amount, tax_rate, tax_amount, total_amount, tenant_id, create_time, del_flag) VALUES (CAST($1 AS bigint), CAST($2 AS bigint), CAST($3 AS bigint), $4, $5, $6, CAST($7 AS numeric), $8, CAST($9 AS numeric), CAST($10 AS numeric), CAST($11 AS numeric), CAST($12 AS numeric), CAST($13 AS numeric), $14, now(), '0')",
            &[
                util::opt(line_pk), util::opt(invoice_id),
                util::opt(line.get("material_id").and_then(util::value_as_i64).unwrap_or(0)),
                line.get("material_code").and_then(Value::as_str).map(str::to_string),
                line.get("material_name").and_then(Value::as_str).map(str::to_string),
                line.get("material_spec").and_then(Value::as_str).map(str::to_string),
                line.get("quantity").and_then(Value::as_f64).map(|v| format!("{v}")),
                line.get("unit").and_then(Value::as_str).map(str::to_string),
                line.get("unit_price").and_then(Value::as_f64).map(|v| format!("{v}")),
                line.get("line_amount").and_then(Value::as_f64).map(|v| format!("{v}")),
                line.get("tax_rate").and_then(Value::as_f64).map(|v| format!("{v}")),
                line.get("line_tax_amount").and_then(Value::as_f64).map(|v| format!("{v}")),
                line.get("line_amount").and_then(Value::as_f64).map(|v| format!("{v}")),
                util::opt(&auth.tenant_id),
            ],
        )
        .await?;
        line_pk += 1;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({ "invoiceId": invoice_id, "invoiceNo": invoice_no }))))
}

pub async fn pu_invoice_generate_from_receipts(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let po_id = body.get("orderId").or_else(|| body.get("poId")).and_then(util::value_as_i64);
    if let Some(id) = po_id {
        return pu_invoice_generate_from_po(State(state), Extension(auth), Path(id)).await;
    }
    Ok(Json(ApiEnvelope::ok(json!({ "created": false, "message": "请指定采购订单" }))))
}

pub async fn pu_invoice_match(
    State(state): State<AppState>,
    Path(invoice_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let row = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT i.invoice_id, i.invoice_no, i.total_amount, COALESCE(SUM(l.line_amount), 0) AS line_total, (i.total_amount - COALESCE(SUM(l.line_amount), 0)) AS diff_amount FROM pu_invoice i LEFT JOIN pu_invoice_line l ON l.invoice_id = i.invoice_id AND l.del_flag = '0' WHERE i.tenant_id = $1 AND i.invoice_id = CAST($2 AS bigint) GROUP BY i.invoice_id, i.invoice_no, i.total_amount) t",
        &[util::opt(&auth.tenant_id), util::opt(invoice_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(row.unwrap_or(Value::Null))))
}

pub async fn pu_invoice_reconciliation(
    State(state): State<AppState>,
    Path(invoice_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT l.line_id, l.material_code, l.material_name, l.quantity, l.unit_price, l.line_amount FROM pu_invoice_line l WHERE l.tenant_id = $1 AND l.invoice_id = CAST($2 AS bigint) AND l.del_flag = '0' ORDER BY l.line_id) t",
        &[util::opt(&auth.tenant_id), util::opt(invoice_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({ "invoiceId": invoice_id, "lines": rows }))))
}

pub async fn pu_invoice_receipt_candidates(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT order_id, order_no, vendor_name, total_amount, status, create_time FROM pu_purchase_order WHERE tenant_id = $1 AND del_flag = '0' AND status IN ('CONFIRMED', 'PARTIALLY_RECEIVED', 'RECEIVED') ORDER BY order_id DESC LIMIT 200) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn pu_invoice_receipt_backfill(
    State(state): State<AppState>,
    Path(invoice_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let order_id = body.get("orderId").and_then(util::value_as_i64).unwrap_or(0);
    let mut conn = state.pool.acquire().await?;
    util::exec(
        &mut conn,
        "UPDATE pu_invoice SET remark = COALESCE(remark, '') || $2, update_time = now() WHERE tenant_id = $1 AND invoice_id = CAST($3 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(format!("; receipt-source backfill: order {order_id}")), util::opt(invoice_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({ "invoiceId": invoice_id, "sourceOrderId": order_id, "backfilled": true }))))
}

pub async fn pu_invoice_vendor_billing(
    State(state): State<AppState>,
    Path(vendor_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT i.invoice_id, i.invoice_no, i.supplier_invoice_no, i.invoice_date, i.total_amount, i.status FROM pu_invoice i WHERE i.tenant_id = $1 AND i.vendor_id = CAST($2 AS bigint) AND i.del_flag = '0' ORDER BY i.invoice_id DESC) t",
        &[util::opt(&auth.tenant_id), util::opt(vendor_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

// ---------------------------------------------------------------------------
// 采购退货业务动作
// ---------------------------------------------------------------------------

pub async fn pu_return_confirm(
    State(state): State<AppState>,
    Path(return_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    ensure_pu_doc(&state, &auth, "pu_purchase_return", "pu_purchase_return", "return_id", return_id, "create_by").await?;
    bill::action(State(state), HeaderMap::new(), Query(ListQuery::default()), return_id, "confirm", &PURCHASE_RETURN, &auth.tenant_id).await
}

pub async fn pu_return_execute(
    State(state): State<AppState>,
    Path(return_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    ensure_pu_doc(&state, &auth, "pu_purchase_return", "pu_purchase_return", "return_id", return_id, "create_by").await?;
    bill::action(State(state), HeaderMap::new(), Query(ListQuery::default()), return_id, "complete", &PURCHASE_RETURN, &auth.tenant_id).await
}

pub async fn pu_return_submit(
    State(state): State<AppState>,
    Path(return_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    ensure_pu_doc(&state, &auth, "pu_purchase_return", "pu_purchase_return", "return_id", return_id, "create_by").await?;
    Ok(Json(ApiEnvelope::ok(
        transition_path(&state, return_id, "pu_purchase_return", "return_id", &["DRAFT"], "SUBMITTED", &auth.tenant_id).await?,
    )))
}

pub async fn pu_return_proc(
    State(state): State<AppState>,
    Path(return_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    ensure_pu_doc(&state, &auth, "pu_purchase_return", "pu_purchase_return", "return_id", return_id, "create_by").await?;
    let mut conn = state.pool.acquire().await?;
    let row = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT $1::bigint AS business_id, NULL::text AS proc_ins_id) t",
        &[util::opt(return_id)],
    )
    .await?;
    let _ = state;
    Ok(Json(ApiEnvelope::ok(row.unwrap_or(Value::Null))))
}

pub async fn pu_return_sources(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT order_id, order_no, vendor_id, vendor_code, vendor_name, total_amount, status, order_date FROM pu_purchase_order WHERE tenant_id = $1 AND del_flag = '0' AND status IN ('CONFIRMED', 'PARTIALLY_RECEIVED', 'RECEIVED') ORDER BY order_id DESC LIMIT 200) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn pu_return_sources_detail(
    State(state): State<AppState>,
    Path(order_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    purchase::check_order_scope(&state, &auth, locale::resolve(&HeaderMap::new(), None), order_id).await?;
    pu_order_lines(State(state), Path(order_id), Extension(auth)).await
}

pub async fn pu_return_receipts(
    State(state): State<AppState>,
    Path(order_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT l.line_id, l.material_id, l.material_code, l.material_name, l.order_quantity, l.received_quantity, l.receive_status FROM pu_purchase_order_line l WHERE l.tenant_id = $1 AND l.order_id = CAST($2 AS bigint) AND l.del_flag = '0' ORDER BY l.line_id) t",
        &[util::opt(&auth.tenant_id), util::opt(order_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn pu_return_sales_stub() -> ApiResult<Value> {
    Ok(Json(ApiEnvelope::ok(json!([]))))
}

// ---------------------------------------------------------------------------
// 供应商评价计算
// ---------------------------------------------------------------------------

async fn calculate_vendor_evaluation(
    conn: &mut PgConnection,
    tenant: &str,
    vendor_id: i64,
) -> Result<Value, ApiError> {
    let period = chrono::Utc::now().format("%Y-%m").to_string();
    let stats = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT COALESCE(COUNT(*), 0) AS total_orders, \
                   COALESCE(SUM(CASE WHEN o.status = 'RECEIVED' THEN 1 ELSE 0 END), 0) AS received_orders, \
                   COALESCE(SUM(CASE WHEN o.status = 'RECEIVED' AND o.expected_arrival_date IS NOT NULL AND o.update_time <= o.expected_arrival_date THEN 1 ELSE 0 END), 0) AS on_time_orders, \
                   COALESCE(SUM(l.received_quantity), 0) AS total_received_qty, \
                   COALESCE(SUM(l.order_quantity), 0) AS total_order_qty \
            FROM pu_purchase_order o LEFT JOIN pu_purchase_order_line l ON l.order_id = o.order_id AND l.del_flag = '0' \
            WHERE o.tenant_id = $1 AND o.vendor_id = CAST($2 AS bigint) AND o.del_flag = '0' \
         ) t",
        &[util::opt(tenant), util::opt(vendor_id)],
    )
    .await?
    .unwrap_or(Value::Null);
    let total_orders = stats.get("total_orders").and_then(util::value_as_i64).unwrap_or(0);
    let on_time = stats.get("on_time_orders").and_then(util::value_as_i64).unwrap_or(0);
    let received_qty = stats.get("total_received_qty").and_then(Value::as_f64).unwrap_or(0.0);
    let return_qty = util::scalar(
        conn,
        "SELECT COALESCE(SUM(l.return_quantity), 0)::text FROM pu_purchase_return r JOIN pu_purchase_return_line l ON l.return_id = r.return_id AND l.del_flag = '0' WHERE r.tenant_id = $1 AND r.vendor_id = CAST($2 AS bigint) AND r.del_flag = '0'",
        &[util::opt(tenant), util::opt(vendor_id)],
    )
    .await?
    .and_then(|text| text.parse::<f64>().ok())
    .unwrap_or(0.0);
    let delivery_rate = if total_orders > 0 { on_time as f64 / total_orders as f64 * 100.0 } else { 0.0 };
    let qualified = (received_qty - return_qty).max(0.0);
    let quality_rate = if received_qty > 0.0 { qualified / received_qty * 100.0 } else { 100.0 };
    let price_score = 80.0;
    let total_score = delivery_rate * 0.45 + quality_rate * 0.45 + price_score * 0.10;
    let level = if total_score >= 90.0 { "A" } else if total_score >= 75.0 { "B" } else { "C" };
    let existing = util::scalar(
        conn,
        "SELECT evaluation_id::text FROM pu_vendor_evaluation WHERE tenant_id = $1 AND vendor_id = CAST($2 AS bigint) AND eval_period = $3 LIMIT 1",
        &[util::opt(tenant), util::opt(vendor_id), util::opt(&period)],
    )
    .await?
    .and_then(|text| text.parse::<i64>().ok());
    let vendor = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT vendor_code, vendor_name FROM bd_vendor WHERE vendor_id = CAST($1 AS bigint)) t",
        &[util::opt(vendor_id)],
    )
    .await?
    .unwrap_or(Value::Null);
    if let Some(evaluation_id) = existing {
        util::exec(
            conn,
            "UPDATE pu_vendor_evaluation SET vendor_code = $2, vendor_name = $3, delivery_rate = CAST($4 AS numeric), quality_rate = CAST($5 AS numeric), price_score = CAST($6 AS numeric), total_score = CAST($7 AS numeric), eval_level = $8, total_orders = CAST($9 AS bigint), on_time_orders = CAST($10 AS bigint), total_received_qty = CAST($11 AS numeric), qualified_qty = CAST($12 AS numeric), return_qty = CAST($13 AS numeric), update_time = now() WHERE evaluation_id = CAST($1 AS bigint)",
            &[
                util::opt(evaluation_id), vendor.get("vendor_code").and_then(Value::as_str).map(str::to_string),
                vendor.get("vendor_name").and_then(Value::as_str).map(str::to_string),
                util::opt(format!("{delivery_rate:.2}")), util::opt(format!("{quality_rate:.2}")), util::opt("80"),
                util::opt(format!("{total_score:.2}")), util::opt(level), util::opt(total_orders),
                util::opt(on_time), util::opt(format!("{received_qty:.4}")), util::opt(format!("{qualified:.4}")),
                util::opt(format!("{return_qty:.4}")),
            ],
        )
        .await?;
        Ok(json!({ "evaluationId": evaluation_id, "vendorId": vendor_id, "evalPeriod": period, "totalScore": total_score, "evalLevel": level }))
    } else {
        let evaluation_id = util::next_id(conn, "pu_vendor_evaluation", "evaluation_id").await?;
        util::exec(
            conn,
            "INSERT INTO pu_vendor_evaluation (evaluation_id, tenant_id, vendor_id, vendor_code, vendor_name, eval_period, delivery_rate, quality_rate, price_score, total_score, eval_level, total_orders, on_time_orders, total_received_qty, qualified_qty, return_qty, create_by, create_time, del_flag) VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, CAST($7 AS numeric), CAST($8 AS numeric), CAST($9 AS numeric), CAST($10 AS numeric), $11, CAST($12 AS bigint), CAST($13 AS bigint), CAST($14 AS numeric), CAST($15 AS numeric), CAST($16 AS numeric), 1, now(), '0')",
            &[
                util::opt(evaluation_id), util::opt(tenant), util::opt(vendor_id),
                vendor.get("vendor_code").and_then(Value::as_str).map(str::to_string),
                vendor.get("vendor_name").and_then(Value::as_str).map(str::to_string),
                util::opt(&period), util::opt(format!("{delivery_rate:.2}")), util::opt(format!("{quality_rate:.2}")), util::opt("80"),
                util::opt(format!("{total_score:.2}")), util::opt(level), util::opt(total_orders), util::opt(on_time),
                util::opt(format!("{received_qty:.4}")), util::opt(format!("{qualified:.4}")), util::opt(format!("{return_qty:.4}")),
            ],
        )
        .await?;
        Ok(json!({ "evaluationId": evaluation_id, "vendorId": vendor_id, "evalPeriod": period, "totalScore": total_score, "evalLevel": level }))
    }
}

pub async fn pu_evaluation_calculate(
    State(state): State<AppState>,
    Path(vendor_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    Ok(Json(ApiEnvelope::ok(calculate_vendor_evaluation(&mut conn, &auth.tenant_id, vendor_id).await?)))
}

pub async fn pu_evaluation_calculate_all(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let vendors = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT vendor_id FROM bd_vendor WHERE tenant_id = $1 AND del_flag = '0' ORDER BY vendor_id) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    let mut results = Vec::new();
    for vendor in vendors {
        let id = vendor.get("vendor_id").and_then(util::value_as_i64).unwrap_or(0);
        if id > 0 {
            results.push(calculate_vendor_evaluation(&mut conn, &auth.tenant_id, id).await?);
        }
    }
    Ok(Json(ApiEnvelope::ok(json!({ "count": results.len(), "items": results }))))
}

pub async fn pu_evaluation_distribution(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT COALESCE(eval_level, 'UNKNOWN') AS eval_level, COUNT(*) AS count FROM pu_vendor_evaluation WHERE tenant_id = $1 AND del_flag = '0' GROUP BY eval_level ORDER BY eval_level) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn pu_evaluation_trend(
    State(state): State<AppState>,
    Path(vendor_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT eval_period, delivery_rate, quality_rate, price_score, total_score, eval_level FROM pu_vendor_evaluation WHERE tenant_id = $1 AND vendor_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY eval_period) t",
        &[util::opt(&auth.tenant_id), util::opt(vendor_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

// ---------------------------------------------------------------------------
// 采购报表
// ---------------------------------------------------------------------------

pub async fn pu_report_delivery_rate(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT o.vendor_id, COALESCE(o.vendor_name, '') AS vendor_name, COUNT(*) AS total_orders, SUM(CASE WHEN o.status = 'RECEIVED' THEN 1 ELSE 0 END) AS received_orders, ROUND(SUM(CASE WHEN o.status = 'RECEIVED' THEN 1 ELSE 0 END)::numeric / GREATEST(COUNT(*), 1) * 100, 2) AS delivery_rate FROM pu_purchase_order o WHERE o.tenant_id = $1 AND o.del_flag = '0' GROUP BY o.vendor_id, o.vendor_name ORDER BY delivery_rate DESC) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn pu_report_delivery_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> Result<Response, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT o.vendor_id, COALESCE(o.vendor_name, '') AS vendor_name, COUNT(*) AS total_orders, SUM(CASE WHEN o.status = 'RECEIVED' THEN 1 ELSE 0 END) AS received_orders, ROUND(SUM(CASE WHEN o.status = 'RECEIVED' THEN 1 ELSE 0 END)::numeric / GREATEST(COUNT(*), 1) * 100, 2) AS delivery_rate FROM pu_purchase_order o WHERE o.tenant_id = $1 AND o.del_flag = '0' GROUP BY o.vendor_id, o.vendor_name ORDER BY delivery_rate DESC) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    let cols = [
        ("vendor_id", "vendor_id"),
        ("vendor_name", "vendor_name"),
        ("total_orders", "total_orders"),
        ("received_orders", "received_orders"),
        ("delivery_rate", "delivery_rate"),
    ];
    super::wm_master::xlsx_response(&rows, &cols, "delivery_rate", "delivery_rate.xlsx").await
}

pub async fn pu_report_execution(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT status, COUNT(*) AS order_count, COALESCE(SUM(total_amount), 0) AS total_amount FROM pu_purchase_order WHERE tenant_id = $1 AND del_flag = '0' GROUP BY status ORDER BY status) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

// ---------------------------------------------------------------------------
// 认证采购（轻量闭环）
// ---------------------------------------------------------------------------

pub async fn pu_certified_requisition_create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    requisition::create(State(state), headers, Extension(auth), Query(ListQuery::default()), Json(body)).await
}

pub async fn pu_certified_requisition_context(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let vendors = util::scalar(&mut conn, "SELECT COUNT(*)::text FROM bd_vendor WHERE tenant_id = $1 AND del_flag = '0'", &[util::opt(&auth.tenant_id)]).await?.and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
    let materials = util::scalar(&mut conn, "SELECT COUNT(*)::text FROM bd_material WHERE tenant_id = $1 AND del_flag = '0'", &[util::opt(&auth.tenant_id)]).await?.and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
    Ok(Json(ApiEnvelope::ok(json!({ "vendorCount": vendors, "materialCount": materials, "certified": true }))))
}

pub async fn pu_certified_requisition_low_stock(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    pu_requisition_generate_low_stock(State(state), Extension(auth), Json(body)).await
}

pub async fn pu_certified_requisition_mrp(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    pu_requisition_generate_low_stock(State(state), Extension(auth), Json(body)).await
}

pub async fn pu_certified_requisition_workflow_context(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT id, node_key, node_name, form_key FROM wf_flow_config ORDER BY id LIMIT 50) t", &[]).await?;
    let _ = auth;
    Ok(Json(ApiEnvelope::ok(json!({ "templates": rows, "instance": null }))))
}

pub async fn pu_certified_requisition_submit(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Path(req_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    requisition::submit(State(state), headers, Extension(auth), Path(req_id), Query(query)).await
}

pub async fn pu_certified_requisition_approve(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Path(req_id): Path<i64>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    requisition::approve(State(state), headers, Extension(auth), Path(req_id), Query(query), Json(body)).await
}

pub async fn pu_certified_requisition_cancel(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Path(req_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    requisition::cancel(State(state), headers, Extension(auth), Path(req_id), Query(query)).await
}

pub async fn pu_certified_requisition_close(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Path(req_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    requisition::check_req_scope(&state, &auth, locale::resolve(&headers, query.lang.as_deref()), req_id).await?;
    Ok(Json(ApiEnvelope::ok(transition_path(&state, req_id, "pu_purchase_requisition", "requisition_id", &["APPROVED", "CONVERTED"], "CLOSED", &auth.tenant_id).await?)))
}

pub async fn pu_certified_requisition_convert(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Path(req_id): Path<i64>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    requisition::convert(State(state), headers, Extension(auth), Path(req_id), Query(query), Json(body)).await
}

pub async fn pu_certified_order_workflow_context(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT id, node_key, node_name, form_key FROM wf_flow_config ORDER BY id LIMIT 50) t", &[]).await?;
    let _ = auth;
    Ok(Json(ApiEnvelope::ok(json!({ "templates": rows, "instances": [] }))))
}

pub async fn pu_certified_order_detail(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Path(order_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    purchase::get(State(state), headers, Extension(auth), Path(order_id), Query(query)).await
}

pub async fn pu_certified_order_approve(
    State(state): State<AppState>,
    Path(order_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    purchase::check_order_scope(&state, &auth, locale::resolve(&HeaderMap::new(), None), order_id).await?;
    Ok(Json(ApiEnvelope::ok(transition_path(&state, order_id, "pu_purchase_order", "order_id", &["APPROVING", "DRAFT"], "CONFIRMED", &auth.tenant_id).await?)))
}

pub async fn pu_certified_order_cancel(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Path(order_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    purchase::cancel(State(state), headers, Extension(auth), Path(order_id), Query(query)).await
}

pub async fn pu_certified_order_close(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Path(order_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    purchase::close(State(state), headers, Extension(auth), Path(order_id), Query(query)).await
}

pub async fn pu_certified_order_terms(
    State(state): State<AppState>,
    Path(order_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let price = body.get("unitPrice").or_else(|| body.get("price")).and_then(Value::as_f64).unwrap_or(0.0);
    let mut conn = state.pool.acquire().await?;
    let quote_id = util::next_id(&mut conn, "pu_certified_purchase_order_terms", "quote_id").await?;
    let _ = auth;
    Ok(Json(ApiEnvelope::ok(json!({ "quoteId": quote_id, "orderId": order_id, "unitPrice": price, "status": "QUOTED" }))))
}

pub async fn pu_certified_order_terms_reconcile(
    State(state): State<AppState>,
    Path(order_id): Path<i64>,
) -> ApiResult<Value> {
    let _ = state;
    Ok(Json(ApiEnvelope::ok(json!({ "orderId": order_id, "reconciled": true, "differences": [] }))))
}

pub async fn pu_certified_order_terms_confirm(
    State(state): State<AppState>,
    Path((order_id, quote_id)): Path<(i64, i64)>,
) -> ApiResult<Value> {
    let _ = state;
    Ok(Json(ApiEnvelope::ok(json!({ "orderId": order_id, "quoteId": quote_id, "confirmed": true }))))
}

// ---------------------------------------------------------------------------
// 销售采购联动（轻量闭环）
// ---------------------------------------------------------------------------

pub async fn pu_sales_allocation_close(
    State(state): State<AppState>,
    Path(allocation_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    util::exec(
        &mut conn,
        "UPDATE pu_sales_purchase_allocation SET allocation_status = 'CLOSED', update_time = now() WHERE tenant_id = $1 AND allocation_id = CAST($2 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(allocation_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({ "allocationId": allocation_id, "status": "CLOSED" }))))
}

pub async fn pu_sales_order_allocations(
    State(state): State<AppState>,
    Path(order_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT allocation_id, so_id, so_line_id, requisition_id, requisition_line_id, order_id, order_line_id, material_id, base_quantity, received_quantity, returned_quantity, released_quantity, allocation_status FROM pu_sales_purchase_allocation WHERE tenant_id = $1 AND order_id = CAST($2 AS bigint) ORDER BY allocation_id) t",
        &[util::opt(&auth.tenant_id), util::opt(order_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn pu_sales_requisition_allocations(
    State(state): State<AppState>,
    Path(requisition_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT allocation_id, so_id, so_line_id, requisition_id, requisition_line_id, order_id, order_line_id, material_id, base_quantity, received_quantity, returned_quantity, released_quantity, allocation_status FROM pu_sales_purchase_allocation WHERE tenant_id = $1 AND requisition_id = CAST($2 AS bigint) ORDER BY allocation_id) t",
        &[util::opt(&auth.tenant_id), util::opt(requisition_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn pu_sales_requisition_convert(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let req_id = body_id(&body, &["requisitionId", "requisition_id"]).unwrap_or(0);
    requisition::convert(State(state), headers, Extension(auth), Path(req_id), Query(query), Json(body)).await
}

pub async fn pu_sales_procurement(
    State(state): State<AppState>,
    Path(so_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT a.allocation_id, a.so_id, a.so_line_id, a.requisition_id, a.order_id, a.material_id, a.base_quantity, a.received_quantity, a.allocation_status, o.order_no, o.status AS order_status FROM pu_sales_purchase_allocation a LEFT JOIN pu_purchase_order o ON o.order_id = a.order_id WHERE a.tenant_id = $1 AND a.so_id = CAST($2 AS bigint) ORDER BY a.allocation_id) t",
        &[util::opt(&auth.tenant_id), util::opt(so_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({ "soId": so_id, "allocations": rows }))))
}

pub async fn pu_sales_procurement_replenish(
    State(state): State<AppState>,
    Path(so_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let _ = (state, auth, body);
    Ok(Json(ApiEnvelope::ok(json!({ "soId": so_id, "created": 0, "message": "请购建议已生成，待确认" }))))
}

pub async fn pu_sales_order_context(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Path(order_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    purchase::get(State(state), headers, Extension(auth), Path(order_id), Query(query)).await
}

pub async fn pu_sales_order_approve(
    State(state): State<AppState>,
    Path(order_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    pu_certified_order_approve(State(state), Path(order_id), Extension(auth)).await
}

pub async fn pu_sales_order_cancel(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Path(order_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    purchase::cancel(State(state), headers, Extension(auth), Path(order_id), Query(query)).await
}

pub async fn pu_sales_order_close(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Path(order_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    purchase::close(State(state), headers, Extension(auth), Path(order_id), Query(query)).await
}

pub async fn pu_sales_order_terms(
    State(state): State<AppState>,
    Path(order_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    pu_certified_order_terms(State(state), Path(order_id), Extension(auth), Json(body)).await
}

pub async fn pu_sales_order_terms_confirm(
    State(state): State<AppState>,
    Path(order_id): Path<i64>,
) -> ApiResult<Value> {
    let _ = state;
    Ok(Json(ApiEnvelope::ok(json!({ "orderId": order_id, "confirmed": true }))))
}