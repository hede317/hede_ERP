//! Day 30 / Batch S-1：erp/so 销售全量原版路径复刻（9 Controller / 72 接口）。
//! 销售订单/客户订单/报价/合同/价格表/退货/发票 + 销售报表与价格解析；
//! 标准 CRUD 复用 bill 引擎与 sales_docs 配置，报价转订单、订单履约、发票草稿为轻量闭环。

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

use super::bill::{self, BillSpec, Field, Kind};
use super::sales_docs::{PRICELIST, QUOTATION, SCONTRACT, SINVOICE, SRETURN};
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

fn tenant_and(table: &str, tenant: &str) -> String {
    if table == "sys_tenant" { String::new() } else { format!(" AND tenant_id = '{}'", tenant.replace('\'', "''")) }
}

fn body_id(body: &Value, keys: &[&str]) -> Option<i64> {
    for key in keys {
        if let Some(value) = body.get(*key).and_then(util::value_as_i64) {
            return Some(value);
        }
        if let Some(value) = body.get(&bill::camel(key)).and_then(util::value_as_i64) {
            return Some(value);
        }
    }
    None
}

async fn set_status(conn: &mut PgConnection, table: &str, pk: &str, id: i64, tenant: &str, status: &str) -> Result<(), ApiError> {
    util::exec(
        conn,
        &format!("UPDATE {} SET status = $2, update_time = now() WHERE {} = CAST($1 AS bigint){}", table, pk, tenant_and(table, tenant)),
        &[util::opt(id), util::opt(status)],
    )
    .await?;
    Ok(())
}

async fn status_of(conn: &mut PgConnection, table: &str, pk: &str, id: i64, tenant: &str) -> Result<String, ApiError> {
    Ok(util::scalar(
        conn,
        &format!("SELECT status::text FROM {} WHERE {} = CAST($1 AS bigint){}", table, pk, tenant_and(table, tenant)),
        &[util::opt(id)],
    )
    .await?
    .unwrap_or_default())
}


async fn ensure_so_doc(state: &AppState, auth: &AuthContext, table: &str, pk: &str, id: i64, owner: &str) -> Result<(), ApiError> {
    bill::ensure_doc_action_scoped(state, auth, locale::resolve(&HeaderMap::new(), None), table, table, pk, id, owner, "create_dept").await
}

// ---------------------------------------------------------------------------
// 报价 / 合同 / 价格表 / 退货 / 发票（BillSpec）
// ---------------------------------------------------------------------------

scoped_doc_api!(QUOTATION, so_quotation_list, so_quotation_get, so_quotation_create,
    so_quotation_update, so_quotation_remove, so_quotation_export, "so_quotation", "sales_rep_id");
scoped_doc_api!(SCONTRACT, so_contract_list, so_contract_get, so_contract_create,
    so_contract_update, so_contract_remove, so_contract_export, "so_contract", "sales_rep_id");
crate::master_api!(PRICELIST, so_price_list_list, so_price_list_get, so_price_list_create,
    so_price_list_update, so_price_list_remove, so_price_list_export);
scoped_doc_api!(SRETURN, so_return_list, so_return_get, so_return_create,
    so_return_update, so_return_remove, so_return_export, "so_return", "sales_rep_id");
scoped_doc_api!(SINVOICE, so_invoice_list, so_invoice_get, so_invoice_create,
    so_invoice_update, so_invoice_remove, so_invoice_export, "so_invoice", "create_by");

// ---------------------------------------------------------------------------
// 客户订单
// ---------------------------------------------------------------------------

static CUSTOMER_ORDER_FIELDS: &[Field] = &[
    Field { col: "client_id", kind: Kind::Int, required: true },
    Field { col: "client_code", kind: Kind::Text, required: false },
    Field { col: "client_name", kind: Kind::Text, required: false },
    Field { col: "contact_name", kind: Kind::Text, required: false },
    Field { col: "contact_phone", kind: Kind::Text, required: false },
    Field { col: "order_date", kind: Kind::Date, required: false },
    Field { col: "requested_date", kind: Kind::OptDate, required: false },
    Field { col: "currency", kind: Kind::Text, required: false },
    Field { col: "total_amount", kind: Kind::Num, required: false },
    Field { col: "priority", kind: Kind::Int, required: false },
    Field { col: "customer_po_no", kind: Kind::Text, required: false },
    Field { col: "source_channel", kind: Kind::Text, required: false },
    Field { col: "sales_rep_id", kind: Kind::Int, required: false },
    Field { col: "sales_rep_name", kind: Kind::Text, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static CUSTOMER_ORDER: BillSpec = BillSpec {
    table: "so_customer_order",
    pk: "co_id",
    no_col: "co_no",
    no_letter: "KH",
    status_col: "status",
    initial_status: "DRAFT",
    editable: &[],
    select: "co_id, co_no, client_id, client_code, client_name, contact_name, contact_phone, order_date, requested_date, currency, total_amount, priority, customer_po_no, source_channel, sales_rep_id, sales_rep_name, status, remark, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR co_no ILIKE '%' || $1 || '%' OR client_name ILIKE '%' || $1 || '%' OR COALESCE(customer_po_no, '') ILIKE '%' || $1 || '%' OR COALESCE(remark, '') ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: CUSTOMER_ORDER_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};
crate::master_api!(CUSTOMER_ORDER, so_customer_order_list, so_customer_order_get, so_customer_order_create,
    so_customer_order_update, so_customer_order_remove, so_customer_order_export);

// ---------------------------------------------------------------------------
// 销售订单补充
// ---------------------------------------------------------------------------

pub async fn so_order_export(
    State(state): State<AppState>,
    Query(query): Query<ListQuery>,
    Extension(auth): Extension<AuthContext>,
) -> Result<Response, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT so_no, client_name, order_date, promise_date, total_amount, order_status, sales_rep_name, remark, create_time FROM so_sales_order_header WHERE tenant_id = $1 AND del_flag = '0' AND (CAST($2 AS text) IS NULL OR so_no ILIKE '%' || $2 || '%' OR client_name ILIKE '%' || $2 || '%') ORDER BY so_id DESC LIMIT 5000) t",
        &[util::opt(&auth.tenant_id), query.keyword],
    )
    .await?;
    let cols = [("so_no", "so_no"), ("client_name", "client_name"), ("order_date", "order_date"), ("total_amount", "total_amount"), ("order_status", "order_status"), ("sales_rep_name", "sales_rep_name"), ("remark", "remark")];
    super::wm_master::xlsx_response(&rows, &cols, "sales_orders", "sales_orders.xlsx").await
}

pub async fn so_order_delete(
    State(state): State<AppState>,
    Path(ids): Path<String>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let parsed: Vec<i64> = ids.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::parse::<i64>).collect::<Result<_, _>>()
        .map_err(|_| util::bad(locale::resolve(&HeaderMap::new(), None), "bill.required"))?;
    let mut conn = state.pool.acquire().await?;
    let mut deleted = 0u64;
    for id in parsed {
        util::exec(&mut conn, "UPDATE so_sales_order_line SET del_flag = '1', update_time = now() WHERE tenant_id = $1 AND so_id = CAST($2 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(id)]).await?;
        deleted += util::exec(&mut conn, "UPDATE so_sales_order_header SET del_flag = '1', update_time = now() WHERE tenant_id = $1 AND so_id = CAST($2 AS bigint) AND del_flag = '0'", &[util::opt(&auth.tenant_id), util::opt(id)]).await?;
    }
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": deleted }))))
}

pub async fn so_order_fulfill(
    State(state): State<AppState>,
    Path(so_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    util::exec(&mut conn, "UPDATE so_sales_order_header SET order_status = 'FULFILLED', fulfilled_time = now(), update_time = now() WHERE tenant_id = $1 AND so_id = CAST($2 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(so_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "soId": so_id, "orderStatus": "FULFILLED" }))))
}

pub async fn so_order_proc(
    State(state): State<AppState>,
    Path(so_id): Path<i64>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let row = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT $1::bigint AS business_id, select_flow_id AS proc_ins_id FROM so_sales_order_header WHERE so_id = CAST($1 AS bigint)) t", &[util::opt(so_id)]).await?;
    let _ = state;
    Ok(Json(ApiEnvelope::ok(row.unwrap_or(Value::Null))))
}

pub async fn so_order_submit(
    State(state): State<AppState>,
    Path(so_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    set_status(&mut conn, "so_sales_order_header", "so_id", so_id, &auth.tenant_id, "APPROVING").await?;
    Ok(Json(ApiEnvelope::ok(json!({ "soId": so_id, "orderStatus": "APPROVING" }))))
}

pub async fn so_order_resolve_price(
    State(state): State<AppState>,
    Query(query): Query<ListQuery>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT pl.list_code, pl.list_name, pl.list_type, pll.material_id, pll.unit_price, pll.min_qty, pll.max_qty, pll.discount_rate FROM so_price_list pl JOIN so_price_list_line pll ON pll.price_list_id = pl.price_list_id AND pll.del_flag = '0' WHERE pl.tenant_id = $1 AND pl.del_flag = '0' AND pl.status = 'ACTIVE' ORDER BY pl.priority NULLS LAST, pll.min_qty LIMIT 500) t",
        &[util::opt(&auth.tenant_id)],
    ).await?;
    let _ = query;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn so_order_resolve_price_details(
    State(state): State<AppState>,
    Query(query): Query<ListQuery>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    so_order_resolve_price(State(state), Query(query), Extension(auth)).await
}

// ---------------------------------------------------------------------------
// 报价 / 合同业务动作
// ---------------------------------------------------------------------------

pub async fn so_quotation_confirm(
    State(state): State<AppState>,
    Path(quotation_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    ensure_so_doc(&state, &auth, "so_quotation", "quotation_id", quotation_id, "sales_rep_id").await?;
    let mut conn = state.pool.acquire().await?;
    set_status(&mut conn, "so_quotation", "quotation_id", quotation_id, &auth.tenant_id, "CONFIRMED").await?;
    Ok(Json(ApiEnvelope::ok(json!({ "quotationId": quotation_id, "status": "CONFIRMED" }))))
}

pub async fn so_quotation_convert(
    State(state): State<AppState>,
    Path(quotation_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    ensure_so_doc(&state, &auth, "so_quotation", "quotation_id", quotation_id, "sales_rep_id").await?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let quote = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT quotation_id, quotation_no, client_id, client_name, currency, total_amount FROM so_quotation WHERE tenant_id = $1 AND quotation_id = CAST($2 AS bigint) AND del_flag = '0') t",
        &[util::opt(&auth.tenant_id), util::opt(quotation_id)],
    ).await?.ok_or_else(|| util::not_found(locale::resolve(&HeaderMap::new(), None), "bill.not_found"))?;
    let so_id = util::next_id(conn, "so_sales_order_header", "so_id").await?;
    let so_no = util::next_doc_no(conn, "so_sales_order_header", "so_no", "XSDD").await?;
    util::exec(
        conn,
        "INSERT INTO so_sales_order_header (so_id, tenant_id, so_no, client_id, client_name, order_date, currency, total_amount, order_status, remark, create_by, create_time, del_flag) VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, now(), $6, CAST($7 AS numeric), 'DRAFT', $8, 1, now(), '0')",
        &[
            util::opt(so_id), util::opt(&auth.tenant_id), util::opt(&so_no),
            util::opt(quote.get("client_id").and_then(util::value_as_i64).unwrap_or(0)),
            quote.get("client_name").and_then(Value::as_str).map(str::to_string),
            quote.get("currency").and_then(Value::as_str).map(str::to_string),
            util::opt(quote.get("total_amount").and_then(Value::as_f64).unwrap_or(0.0)),
            util::opt(format!("由报价单 {} 转单", quote.get("quotation_no").and_then(Value::as_str).unwrap_or(""))),
        ],
    ).await?;
    let lines = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT material_id, material_code, material_name, material_spec, base_uom_name AS unit, quantity, unit_price, amount AS line_amount, tax_rate, sort_order, remark FROM so_quotation_line WHERE tenant_id = $1 AND quotation_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY line_id) t", &[util::opt(&auth.tenant_id), util::opt(quotation_id)]).await?;
    let mut line_id = util::next_id(conn, "so_sales_order_line", "line_id").await?;
    for line in lines {
        util::exec(
            conn,
            "INSERT INTO so_sales_order_line (line_id, tenant_id, so_id, material_id, material_code, material_name, material_spec, unit, ordered_qty, unit_price, line_amount, tax_rate, sort_order, remark, create_by, create_time, del_flag) VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), $5, $6, $7, $8, CAST($9 AS numeric), CAST($10 AS numeric), CAST($11 AS numeric), CAST($12 AS numeric), CAST($13 AS bigint), $14, 1, now(), '0')",
            &[
                util::opt(line_id), util::opt(&auth.tenant_id), util::opt(so_id),
                util::opt(line.get("material_id").and_then(util::value_as_i64).unwrap_or(0)),
                line.get("material_code").and_then(Value::as_str).map(str::to_string),
                line.get("material_name").and_then(Value::as_str).map(str::to_string),
                line.get("material_spec").and_then(Value::as_str).map(str::to_string),
                line.get("unit").and_then(Value::as_str).map(str::to_string),
                util::opt(line.get("quantity").and_then(Value::as_f64).unwrap_or(0.0)),
                util::opt(line.get("unit_price").and_then(Value::as_f64).unwrap_or(0.0)),
                util::opt(line.get("line_amount").and_then(Value::as_f64).unwrap_or(0.0)),
                util::opt(line.get("tax_rate").and_then(Value::as_f64).unwrap_or(0.0)),
                util::opt(line.get("sort_order").and_then(util::value_as_i64).unwrap_or(0)),
                line.get("remark").and_then(Value::as_str).map(str::to_string),
            ],
        ).await?;
        line_id += 1;
    }
    let _ = body;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({ "quotationId": quotation_id, "soId": so_id, "soNo": so_no }))))
}

pub async fn so_contract_submit(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let id = body_id(&body, &["contractId", "contract_id"]).unwrap_or(0);
    ensure_so_doc(&state, &auth, "so_contract", "contract_id", id, "sales_rep_id").await?;
    let mut conn = state.pool.acquire().await?;
    set_status(&mut conn, "so_contract", "contract_id", id, &auth.tenant_id, "APPROVING").await?;
    Ok(Json(ApiEnvelope::ok(json!({ "contractId": id, "status": "APPROVING" }))))
}
pub async fn so_contract_terminate(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let id = body_id(&body, &["contractId", "contract_id"]).unwrap_or(0);
    ensure_so_doc(&state, &auth, "so_contract", "contract_id", id, "sales_rep_id").await?;
    let mut conn = state.pool.acquire().await?;
    set_status(&mut conn, "so_contract", "contract_id", id, &auth.tenant_id, "TERMINATED").await?;
    Ok(Json(ApiEnvelope::ok(json!({ "contractId": id, "status": "TERMINATED" }))))
}
pub async fn so_contract_proc(State(state): State<AppState>, Path(contract_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    ensure_so_doc(&state, &auth, "so_contract", "contract_id", contract_id, "sales_rep_id").await?;
    let mut conn = state.pool.acquire().await?;
    let row = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT $1::bigint AS business_id, NULL::text AS proc_ins_id) t", &[util::opt(contract_id)]).await?;
    let _ = state;
    Ok(Json(ApiEnvelope::ok(row.unwrap_or(Value::Null))))
}

// ---------------------------------------------------------------------------
// 销售发票业务动作
// ---------------------------------------------------------------------------

pub async fn so_invoice_cancel(State(state): State<AppState>, Path(invoice_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    ensure_so_doc(&state, &auth, "so_invoice", "invoice_id", invoice_id, "create_by").await?;
    let mut conn = state.pool.acquire().await?;
    set_status(&mut conn, "so_invoice", "invoice_id", invoice_id, &auth.tenant_id, "CANCELLED").await?;
    Ok(Json(ApiEnvelope::ok(json!({ "invoiceId": invoice_id, "status": "CANCELLED" }))))
}
pub async fn so_invoice_verify(State(state): State<AppState>, Path(invoice_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    ensure_so_doc(&state, &auth, "so_invoice", "invoice_id", invoice_id, "create_by").await?;
    let mut conn = state.pool.acquire().await?;
    set_status(&mut conn, "so_invoice", "invoice_id", invoice_id, &auth.tenant_id, "VERIFIED").await?;
    Ok(Json(ApiEnvelope::ok(json!({ "invoiceId": invoice_id, "status": "VERIFIED" }))))
}
pub async fn so_invoice_red_flush(State(state): State<AppState>, Path(invoice_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    ensure_so_doc(&state, &auth, "so_invoice", "invoice_id", invoice_id, "create_by").await?;
    let mut conn = state.pool.acquire().await?;
    set_status(&mut conn, "so_invoice", "invoice_id", invoice_id, &auth.tenant_id, "RED_FLUSHED").await?;
    Ok(Json(ApiEnvelope::ok(json!({ "invoiceId": invoice_id, "status": "RED_FLUSHED" }))))
}
pub async fn so_invoice_submit(State(state): State<AppState>, Path(invoice_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    ensure_so_doc(&state, &auth, "so_invoice", "invoice_id", invoice_id, "create_by").await?;
    let mut conn = state.pool.acquire().await?;
    set_status(&mut conn, "so_invoice", "invoice_id", invoice_id, &auth.tenant_id, "APPROVING").await?;
    Ok(Json(ApiEnvelope::ok(json!({ "invoiceId": invoice_id, "status": "APPROVING" }))))
}
pub async fn so_invoice_proc(State(state): State<AppState>, Path(invoice_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    ensure_so_doc(&state, &auth, "so_invoice", "invoice_id", invoice_id, "create_by").await?;
    let mut conn = state.pool.acquire().await?;
    let row = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT $1::bigint AS business_id, NULL::text AS proc_ins_id) t", &[util::opt(invoice_id)]).await?;
    let _ = state;
    Ok(Json(ApiEnvelope::ok(row.unwrap_or(Value::Null))))
}
pub async fn so_invoice_draft_from_order(State(state): State<AppState>, Path(so_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let order = util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT so_id, so_no, client_id, client_name, currency, total_amount FROM so_sales_order_header WHERE tenant_id = $1 AND so_id = CAST($2 AS bigint) AND del_flag = '0') t", &[util::opt(&auth.tenant_id), util::opt(so_id)]).await?
        .ok_or_else(|| util::not_found(locale::resolve(&HeaderMap::new(), None), "bill.not_found"))?;
    let invoice_id = util::next_id(conn, "so_invoice", "invoice_id").await?;
    let invoice_no = util::next_doc_no(conn, "so_invoice", "invoice_no", "XSFP").await?;
    util::exec(
        conn,
        "INSERT INTO so_invoice (invoice_id, tenant_id, invoice_no, invoice_type, client_id, client_name, invoice_date, currency, amount, tax_amount, total_amount, status, remark, create_by, create_time, del_flag) VALUES (CAST($1 AS bigint), $2, $3, 'SALES', CAST($4 AS bigint), $5, now(), $6, CAST($7 AS numeric), 0, CAST($7 AS numeric), 'DRAFT', $8, 1, now(), '0')",
        &[util::opt(invoice_id), util::opt(&auth.tenant_id), util::opt(&invoice_no),
          util::opt(order.get("client_id").and_then(util::value_as_i64).unwrap_or(0)),
          order.get("client_name").and_then(Value::as_str).map(str::to_string),
          order.get("currency").and_then(Value::as_str).map(str::to_string),
          util::opt(order.get("total_amount").and_then(Value::as_f64).unwrap_or(0.0)),
          util::opt(format!("由销售订单 {} 生成", order.get("so_no").and_then(Value::as_str).unwrap_or("")))],
    ).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({ "invoiceId": invoice_id, "invoiceNo": invoice_no }))))
}

// ---------------------------------------------------------------------------
// 销售退货业务动作
// ---------------------------------------------------------------------------

pub async fn so_return_confirm(State(state): State<AppState>, Path(return_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    ensure_so_doc(&state, &auth, "so_return", "return_id", return_id, "sales_rep_id").await?;
    bill::action(State(state), HeaderMap::new(), Query(ListQuery::default()), return_id, "confirm", &SRETURN, &auth.tenant_id).await
}
pub async fn so_return_execute(State(state): State<AppState>, Path(return_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    ensure_so_doc(&state, &auth, "so_return", "return_id", return_id, "sales_rep_id").await?;
    bill::action(State(state), HeaderMap::new(), Query(ListQuery::default()), return_id, "complete", &SRETURN, &auth.tenant_id).await
}
pub async fn so_return_submit(State(state): State<AppState>, Path(return_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    ensure_so_doc(&state, &auth, "so_return", "return_id", return_id, "sales_rep_id").await?;
    let mut conn = state.pool.acquire().await?;
    set_status(&mut conn, "so_return", "return_id", return_id, &auth.tenant_id, "SUBMITTED").await?;
    Ok(Json(ApiEnvelope::ok(json!({ "returnId": return_id, "status": "SUBMITTED" }))))
}
pub async fn so_return_proc(State(state): State<AppState>, Path(return_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    ensure_so_doc(&state, &auth, "so_return", "return_id", return_id, "sales_rep_id").await?;
    let mut conn = state.pool.acquire().await?;
    let row = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT $1::bigint AS business_id, NULL::text AS proc_ins_id) t", &[util::opt(return_id)]).await?;
    let _ = state;
    Ok(Json(ApiEnvelope::ok(row.unwrap_or(Value::Null))))
}
pub async fn so_return_source_outs(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT so_id, so_no, client_name, order_date, total_amount, order_status FROM so_sales_order_header WHERE tenant_id = $1 AND del_flag = '0' AND order_status IN ('CONFIRMED', 'PARTIALLY_SHIPPED', 'FULFILLED') ORDER BY so_id DESC LIMIT 300) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn so_return_source_sn(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT sn_id, sn_code, material_id, status FROM wm_sn WHERE tenant_id = $1 AND del_flag = '0' ORDER BY sn_id DESC LIMIT 500) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}

// ---------------------------------------------------------------------------
// 销售报表 / 价格解析
// ---------------------------------------------------------------------------

pub async fn so_report_customer_ranking(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT client_id, client_name, COUNT(*) AS order_count, COALESCE(SUM(total_amount), 0) AS total_amount FROM so_sales_order_header WHERE tenant_id = $1 AND del_flag = '0' GROUP BY client_id, client_name ORDER BY total_amount DESC) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}
pub async fn so_report_execution(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT order_status, COUNT(*) AS order_count, COALESCE(SUM(total_amount), 0) AS total_amount FROM so_sales_order_header WHERE tenant_id = $1 AND del_flag = '0' GROUP BY order_status ORDER BY order_status) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}
pub async fn so_pricing_resolve(
    State(state): State<AppState>,
    Query(query): Query<ListQuery>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT pl.list_code, pl.list_name, pl.list_type, pll.material_id, pll.unit_price, pll.discount_rate FROM so_price_list pl JOIN so_price_list_line pll ON pll.price_list_id = pl.price_list_id AND pll.del_flag = '0' WHERE pl.tenant_id = $1 AND pl.del_flag = '0' AND pl.status = 'ACTIVE' ORDER BY pl.priority NULLS LAST LIMIT 500) t", &[util::opt(&auth.tenant_id)]).await?;
    let _ = query;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}