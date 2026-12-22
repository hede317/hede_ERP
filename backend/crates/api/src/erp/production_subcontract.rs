//! Day 24 / Batch P-1：erp/prd 委外订单原版路径 1:1 复刻（PrdSubcontractController 25 接口）。
//! 原版路径 `/erp/prd/subcontract/...`：
//! - CRUD：list / export / get / add / edit / remove（批量）；
//! - 状态流转：release（生成 WO-SC 工单与发号 outbox）/ start / complete / close / issue（=start）/ receive（=complete）；
//! - 审批：approval / submit / logs（时间线）；
//! - PCBA 闭环：material-info（当前生效 BOM + 委外工序 + 物料级工程文件）/ bom-lines / generate-snapshot /
//!   quotes / quote（新增或编辑）/ quote/{ids} 删除 / quote/select/{id} 选定供应商 /
//!   docs / doc 保存 / doc/{ids} 删除。
//! 所有 SQL 绑定租户，写操作在处理器内二次校验原版权限点。

use std::collections::HashSet;

use axum::body::Bytes;
use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::Json;
use hede_ERP_common::i18n::Locale;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgConnection;

use crate::error::ApiError;
use crate::locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;

use super::util;
use super::wm_master::{parse_optional_json, xlsx_response};

const READ_PERMS: &[&str] = &["prd:subcontract:query", "prd:subcontract:list"];
const ADD_PERMS: &[&str] = &["prd:subcontract:add"];
const EDIT_PERMS: &[&str] = &["prd:subcontract:edit"];
const REMOVE_PERMS: &[&str] = &["prd:subcontract:remove", "prd:subcontract:delete"];
const EXPORT_PERMS: &[&str] = &["prd:subcontract:export", "prd:subcontract:list"];

const ORDER_COLS: &str = "subcontract_id, subcontract_no, vendor_id, vendor_code, vendor_name, material_id, \
    material_code, material_name, material_spec, base_uom_name, planned_qty::text AS planned_qty, \
    actual_qty::text AS actual_qty, unit_price::text AS unit_price, total_amount::text AS total_amount, \
    plan_start_date, plan_end_date, actual_start_date, actual_end_date, wo_id, wo_no, bom_id, routing_id, \
    process_requirement, COALESCE(sn_generated_qty, 0) AS sn_generated_qty, target_warehouse_id, \
    target_warehouse_name, status, remark, create_by, create_time, update_time";

const BOM_LINE_COLS: &str = "line_id, subcontract_id, bom_detail_id, material_id, material_code, material_name, \
    material_spec, base_uom_name, quantity_per::text AS quantity_per, loss_rate::text AS loss_rate, \
    demand_qty::text AS demand_qty, issued_qty::text AS issued_qty, supply_type, remark, create_time";

const QUOTE_COLS: &str = "quote_id, subcontract_id, vendor_id, vendor_code, vendor_name, unit_price::text AS unit_price, \
    currency, lead_time_days, tooling_fee::text AS tooling_fee, quote_status, valid_until, quote_time, remark, create_time";

const DOC_COLS: &str = "doc_id, material_id, subcontract_id, doc_type, doc_name, file_oss_id, doc_version, remark, create_time";

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SubQuery {
    pub lang: Option<String>,
    #[serde(alias = "pageNum", alias = "page_num")]
    pub page: Option<i64>,
    #[serde(alias = "pageSize", alias = "page_size")]
    pub page_size: Option<i64>,
    pub keyword: Option<String>,
    pub subcontract_no: Option<String>,
    pub vendor_name: Option<String>,
    pub material_code: Option<String>,
    pub material_name: Option<String>,
    pub status: Option<String>,
    pub select_flow_id: Option<String>,
    pub material_id: Option<String>,
    pub subcontract_id: Option<String>,
}

impl SubQuery {
    fn paging(&self) -> (i64, i64) {
        let page = self.page.unwrap_or(1).max(1);
        let size = self.page_size.unwrap_or(10).clamp(1, 500);
        (page, size)
    }
    fn clean(value: &Option<String>) -> Option<String> {
        value.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
    }
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SubBody {
    pub subcontract_id: Option<String>,
    pub subcontract_no: Option<String>,
    pub vendor_id: Option<String>,
    pub material_id: Option<String>,
    pub planned_qty: Option<String>,
    pub unit_price: Option<String>,
    pub plan_start_date: Option<String>,
    pub plan_end_date: Option<String>,
    pub bom_id: Option<String>,
    pub routing_id: Option<String>,
    pub process_requirement: Option<String>,
    pub target_warehouse_id: Option<String>,
    pub target_warehouse_name: Option<String>,
    pub status: Option<String>,
    pub remark: Option<String>,
    pub sales_order_line_id: Option<String>,
}

fn ok(data: Value) -> Json<Value> {
    Json(json!({"code": 200, "msg": "操作成功", "data": data}))
}

fn table(rows: Vec<Value>, total: i64) -> Json<Value> {
    Json(json!({"code": 200, "msg": "查询成功", "rows": rows, "total": total}))
}

fn require_any(auth: &AuthContext, perms: &[&str], loc: Locale) -> Result<(), ApiError> {
    if perms.iter().any(|p| auth.has_perm(p)) {
        Ok(())
    } else {
        Err(util::forbidden(loc, "wm.no_permission"))
    }
}

fn today_compact() -> String {
    chrono::Utc::now().format("%Y%m%d").to_string()
}

fn text(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() { None } else { Some(t.to_string()) }
        }
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    }
}

fn body_int(body: &Value, camel: &str, snake: &str) -> Option<i64> {
    text(body.get(camel).or_else(|| body.get(snake))).and_then(|v| v.parse::<i64>().ok())
}

fn body_text(body: &Value, camel: &str, snake: &str) -> Option<String> {
    text(body.get(camel).or_else(|| body.get(snake)))
}

fn body_qty(body: &Value, camel: &str, snake: &str) -> Option<i128> {
    let raw = body_text(body, camel, snake)?;
    util::parse_scaled(&raw, 6)
}

fn qty4(micro: i128) -> String {
    if micro % 100 == 0 {
        util::format_scaled(micro / 100, 4)
    } else {
        util::format_scaled(micro, 6)
    }
}

fn parse_ids(raw: &str, loc: Locale) -> Result<Vec<i64>, ApiError> {
    let mut ids = Vec::new();
    for part in raw.split(',') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        let id = trimmed.parse::<i64>().map_err(|_| util::bad(loc, "prd.subcontract.id_invalid"))?;
        if id <= 0 {
            return Err(util::bad(loc, "prd.subcontract.id_invalid"));
        }
        ids.push(id);
    }
    if ids.is_empty() {
        return Err(util::bad(loc, "prd.subcontract.id_invalid"));
    }
    ids.sort_unstable();
    ids.dedup();
    Ok(ids)
}

async fn load_order(conn: &mut PgConnection, tenant: &str, id: i64, lock: bool, loc: Locale) -> Result<Value, ApiError> {
    let suffix = if lock { " FOR UPDATE" } else { "" };
    util::one(
        conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {ORDER_COLS} FROM prd_subcontract \
             WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint) AND del_flag = '0'{suffix}) t"
        ),
        &[util::opt(tenant), util::opt(id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.sc_subcontract_not_found"))
}

async fn validate_master(
    conn: &mut PgConnection,
    tenant: &str,
    vendor_id: i64,
    material_id: i64,
    loc: Locale,
) -> Result<(Value, Value), ApiError> {
    let vendor = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT vendor_id, vendor_code, vendor_name, status FROM bd_vendor \
         WHERE tenant_id = $1 AND vendor_id = CAST($2 AS bigint) AND del_flag = '0') t",
        &[util::opt(tenant), util::opt(vendor_id)],
    )
    .await?
    .filter(|v| v.get("status").and_then(Value::as_str) == Some("ACTIVE"))
    .ok_or_else(|| util::bad(loc, "prd.subcontract.vendor_invalid"))?;
    let material = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT material_id, material_code, material_name, material_spec, base_uom_id, \
            status, is_serial_manage, inspection_required FROM bd_material \
         WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) AND del_flag = '0') t",
        &[util::opt(tenant), util::opt(material_id)],
    )
    .await?
    .filter(|m| m.get("status").and_then(Value::as_i64) == Some(1))
    .ok_or_else(|| util::bad(loc, "prd.subcontract.material_invalid"))?;
    Ok((vendor, material))
}

async fn material_uom_name(conn: &mut PgConnection, tenant: &str, material: &Value) -> Result<Option<String>, ApiError> {
    let Some(uom_id) = material.get("base_uom_id").and_then(Value::as_i64) else {
        return Ok(None);
    };
    Ok(util::scalar(
        conn,
        "SELECT uom_name FROM bd_unit_of_measure WHERE tenant_id = $1 AND uom_id = CAST($2 AS bigint) LIMIT 1",
        &[util::opt(tenant), util::opt(uom_id)],
    )
    .await?)
}

// ---------------------------------------------------------------------------
// 1. 列表 / 导出 / 详情 / 新增 / 编辑 / 删除
// ---------------------------------------------------------------------------

pub async fn list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<SubQuery>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, READ_PERMS, loc)?;
    let (page, size) = q.paging();
    let kw = SubQuery::clean(&q.keyword).or_else(|| SubQuery::clean(&q.subcontract_no));
    let vendor = SubQuery::clean(&q.vendor_name);
    let material_code = SubQuery::clean(&q.material_code);
    let material_name = SubQuery::clean(&q.material_name);
    let status = SubQuery::clean(&q.status);
    let mut conn = state.pool.acquire().await?;
    let filter = "tenant_id = $1 AND del_flag = '0' \
        AND (CAST($2 AS text) IS NULL OR subcontract_no ILIKE '%' || $2 || '%' OR vendor_name ILIKE '%' || $2 || '%' \
             OR material_name ILIKE '%' || $2 || '%' OR material_code ILIKE '%' || $2 || '%' OR wo_no ILIKE '%' || $2 || '%') \
        AND (CAST($3 AS text) IS NULL OR vendor_name ILIKE '%' || $3 || '%') \
        AND (CAST($4 AS text) IS NULL OR material_code ILIKE '%' || $4 || '%') \
        AND (CAST($5 AS text) IS NULL OR material_name ILIKE '%' || $5 || '%') \
        AND (CAST($6 AS text) IS NULL OR status = $6)";
    let total_text = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM prd_subcontract WHERE {filter}"),
        &[util::opt(&auth.tenant_id), kw.clone(), vendor.clone(), material_code.clone(), material_name.clone(), status.clone()],
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(0);
    let offset = (page - 1) * size;
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {ORDER_COLS} FROM prd_subcontract WHERE {filter} \
         ORDER BY create_time DESC NULLS LAST, subcontract_id DESC LIMIT CAST($7 AS bigint) OFFSET CAST($8 AS bigint)) t"
    );
    let rows = util::rows(
        &mut conn,
        &sql,
        &[
            util::opt(&auth.tenant_id), kw, vendor, material_code, material_name, status,
            Some(size.to_string()), Some(offset.to_string()),
        ],
    )
    .await?;
    Ok(table(rows, total_text))
}

pub async fn export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<SubQuery>,
) -> Result<Response, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, EXPORT_PERMS, loc)?;
    let kw = SubQuery::clean(&q.keyword).or_else(|| SubQuery::clean(&q.subcontract_no));
    let status = SubQuery::clean(&q.status);
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {ORDER_COLS} FROM prd_subcontract \
             WHERE tenant_id = $1 AND del_flag = '0' \
               AND (CAST($2 AS text) IS NULL OR subcontract_no ILIKE '%' || $2 || '%' OR vendor_name ILIKE '%' || $2 || '%' \
                    OR material_name ILIKE '%' || $2 || '%' OR material_code ILIKE '%' || $2 || '%') \
               AND (CAST($3 AS text) IS NULL OR status = $3) \
             ORDER BY create_time DESC NULLS LAST, subcontract_id DESC LIMIT 5000) t"
        ),
        &[util::opt(&auth.tenant_id), kw, status],
    )
    .await?;
    let cols = [
        ("subcontract_no", "subcontract_no"),
        ("vendor_name", "vendor_name"),
        ("material_code", "material_code"),
        ("material_name", "material_name"),
        ("planned_qty", "planned_qty"),
        ("actual_qty", "actual_qty"),
        ("unit_price", "unit_price"),
        ("total_amount", "total_amount"),
        ("plan_start_date", "plan_start_date"),
        ("plan_end_date", "plan_end_date"),
        ("wo_no", "wo_no"),
        ("status", "status"),
        ("remark", "remark"),
    ];
    xlsx_response(&rows, &cols, "subcontracts", "subcontracts.xlsx").await
}

pub async fn get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<SubQuery>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, READ_PERMS, loc)?;
    let mut conn = state.pool.acquire().await?;
    let order = load_order(&mut conn, &auth.tenant_id, id, false, loc).await?;
    Ok(ok(order))
}

pub async fn add(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<SubQuery>,
    raw: Bytes,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, ADD_PERMS, loc)?;
    let body = parse_optional_json(&raw);
    let payload = body.get("subcontract").unwrap_or(&body);
    let vendor_id = body_int(payload, "vendorId", "vendor_id").filter(|v| *v > 0)
        .ok_or_else(|| util::bad(loc, "prd.subcontract.vendor_invalid"))?;
    let material_id = body_int(payload, "materialId", "material_id").filter(|v| *v > 0)
        .ok_or_else(|| util::bad(loc, "prd.subcontract.material_invalid"))?;
    let planned_qty = body_qty(payload, "plannedQty", "planned_qty").filter(|v| *v > 0)
        .ok_or_else(|| util::bad(loc, "prd.subcontract.qty_invalid"))?;
    let unit_price = body_qty(payload, "unitPrice", "unit_price").unwrap_or(0);
    if unit_price < 0 {
        return Err(util::bad(loc, "prd.subcontract.price_invalid"));
    }
    if let Some(status) = body_text(payload, "status", "status") {
        if status != "DRAFT" {
            return Err(util::bad(loc, "prd.subcontract.status_invalid"));
        }
    }
    let total_micro = planned_qty.checked_mul(unit_price).map(|v| v / 1_000_000).unwrap_or(0);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let (vendor, material) = validate_master(conn, &auth.tenant_id, vendor_id, material_id, loc).await?;
    let uom_name = material_uom_name(conn, &auth.tenant_id, &material).await?;
    let subcontract_no = body_text(payload, "subcontractNo", "subcontract_no")
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| String::new());
    let subcontract_no = if subcontract_no.is_empty() {
        util::next_doc_no(conn, "prd_subcontract", "subcontract_no", &format!("SUB{}", today_compact())).await?
    } else {
        subcontract_no
    };
    let id = util::next_id(conn, "prd_subcontract", "subcontract_id").await?;
    let plan_start = body_text(payload, "planStartDate", "plan_start_date");
    let plan_end = body_text(payload, "planEndDate", "plan_end_date");
    util::exec(
        conn,
        "INSERT INTO prd_subcontract (subcontract_id, tenant_id, subcontract_no, vendor_id, vendor_code, vendor_name, \
            material_id, material_code, material_name, material_spec, base_uom_name, planned_qty, actual_qty, unit_price, \
            total_amount, plan_start_date, plan_end_date, status, bom_id, routing_id, process_requirement, \
            sn_generated_qty, target_warehouse_id, target_warehouse_name, sales_order_line_id, remark, create_by, \
            create_time, update_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, $6, CAST($7 AS bigint), $8, $9, $10, $11, \
            CAST($12 AS numeric), 0, CAST($13 AS numeric), CAST($14 AS numeric), CAST($15 AS date), CAST($16 AS date), \
            'DRAFT', CAST($17 AS bigint), CAST($18 AS bigint), $19, 0, CAST($20 AS bigint), $21, CAST($22 AS bigint), \
            $23, CAST($24 AS bigint), now(), now(), '0')",
        &[
            util::opt(id), util::opt(&auth.tenant_id), Some(subcontract_no),
            util::opt(vendor_id), vendor.get("vendor_code").and_then(Value::as_str).map(str::to_string),
            vendor.get("vendor_name").and_then(Value::as_str).map(str::to_string),
            util::opt(material_id), material.get("material_code").and_then(Value::as_str).map(str::to_string),
            material.get("material_name").and_then(Value::as_str).map(str::to_string),
            material.get("material_spec").and_then(Value::as_str).map(str::to_string),
            uom_name,
            Some(qty4(planned_qty)),
            Some(qty4(unit_price)),
            Some(qty4(total_micro)),
            plan_start, plan_end,
            body_int(payload, "bomId", "bom_id").map(|v| v.to_string()),
            body_int(payload, "routingId", "routing_id").map(|v| v.to_string()),
            body_text(payload, "processRequirement", "process_requirement"),
            body_int(payload, "targetWarehouseId", "target_warehouse_id").map(|v| v.to_string()),
            body_text(payload, "targetWarehouseName", "target_warehouse_name"),
            body_int(payload, "salesOrderLineId", "sales_order_line_id").map(|v| v.to_string()),
            body_text(payload, "remark", "remark"),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    tx.commit().await?;
    let mut conn = state.pool.acquire().await?;
    Ok(ok(load_order(&mut conn, &auth.tenant_id, id, false, loc).await?))
}

pub async fn edit(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<SubQuery>,
    raw: Bytes,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, EDIT_PERMS, loc)?;
    let body = parse_optional_json(&raw);
    let payload = body.get("subcontract").unwrap_or(&body);
    let id = body_int(payload, "subcontractId", "subcontract_id").filter(|v| *v > 0)
        .ok_or_else(|| util::bad(loc, "prd.subcontract.id_invalid"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let existing = load_order(conn, &auth.tenant_id, id, true, loc).await?;
    let status = existing.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    if let Some(wanted) = body_text(payload, "status", "status") {
        if wanted != status {
            return Err(util::bad(loc, "prd.subcontract.status_invalid"));
        }
    }
    match status.as_str() {
        "DRAFT" => {
            let planned_qty = body_qty(payload, "plannedQty", "planned_qty")
                .unwrap_or_else(|| util::parse_scaled(existing.get("planned_qty").and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0));
            let unit_price = body_qty(payload, "unitPrice", "unit_price")
                .unwrap_or_else(|| util::parse_scaled(existing.get("unit_price").and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0));
            if planned_qty <= 0 {
                return Err(util::bad(loc, "prd.subcontract.qty_invalid"));
            }
            if unit_price < 0 {
                return Err(util::bad(loc, "prd.subcontract.price_invalid"));
            }
            let vendor_id = body_int(payload, "vendorId", "vendor_id")
                .or_else(|| existing.get("vendor_id").and_then(Value::as_i64))
                .ok_or_else(|| util::bad(loc, "prd.subcontract.vendor_invalid"))?;
            let material_id = body_int(payload, "materialId", "material_id")
                .or_else(|| existing.get("material_id").and_then(Value::as_i64))
                .ok_or_else(|| util::bad(loc, "prd.subcontract.material_invalid"))?;
            let (vendor, material) = validate_master(conn, &auth.tenant_id, vendor_id, material_id, loc).await?;
            let uom_name = material_uom_name(conn, &auth.tenant_id, &material).await?;
            let total_micro = planned_qty.checked_mul(unit_price).map(|v| v / 1_000_000).unwrap_or(0);
            let pick = |camel: &str, snake: &str, current: &str| -> Option<String> {
                body_text(payload, camel, snake).or_else(|| existing.get(current).and_then(Value::as_str).map(str::to_string))
            };
            let updated = util::exec(
                conn,
                "UPDATE prd_subcontract SET vendor_id = CAST($3 AS bigint), vendor_code = $4, vendor_name = $5, \
                    material_id = CAST($6 AS bigint), material_code = $7, material_name = $8, material_spec = $9, \
                    base_uom_name = $10, planned_qty = CAST($11 AS numeric), unit_price = CAST($12 AS numeric), \
                    total_amount = CAST($13 AS numeric), plan_start_date = CAST($14 AS date), plan_end_date = CAST($15 AS date), \
                    bom_id = CAST($16 AS bigint), routing_id = CAST($17 AS bigint), process_requirement = $18, \
                    target_warehouse_id = CAST($19 AS bigint), target_warehouse_name = $20, remark = $21, \
                    update_by = CAST($22 AS bigint), update_time = now() \
                 WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint) AND status = 'DRAFT' AND del_flag = '0'",
                &[
                    util::opt(&auth.tenant_id), util::opt(id),
                    Some(vendor_id.to_string()), vendor.get("vendor_code").and_then(Value::as_str).map(str::to_string),
                    vendor.get("vendor_name").and_then(Value::as_str).map(str::to_string),
                    Some(material_id.to_string()), material.get("material_code").and_then(Value::as_str).map(str::to_string),
                    material.get("material_name").and_then(Value::as_str).map(str::to_string),
                    material.get("material_spec").and_then(Value::as_str).map(str::to_string),
                    uom_name, Some(qty4(planned_qty)), Some(qty4(unit_price)), Some(qty4(total_micro)),
                    pick("planStartDate", "plan_start_date", "plan_start_date"),
                    pick("planEndDate", "plan_end_date", "plan_end_date"),
                    body_int(payload, "bomId", "bom_id").map(|v| v.to_string()).or_else(|| existing.get("bom_id").and_then(Value::as_i64).map(|v| v.to_string())),
                    body_int(payload, "routingId", "routing_id").map(|v| v.to_string()).or_else(|| existing.get("routing_id").and_then(Value::as_i64).map(|v| v.to_string())),
                    pick("processRequirement", "process_requirement", "process_requirement"),
                    body_int(payload, "targetWarehouseId", "target_warehouse_id").map(|v| v.to_string()).or_else(|| existing.get("target_warehouse_id").and_then(Value::as_i64).map(|v| v.to_string())),
                    pick("targetWarehouseName", "target_warehouse_name", "target_warehouse_name"),
                    pick("remark", "remark", "remark"),
                    util::opt(auth.user_id),
                ],
            )
            .await?;
            if updated == 0 {
                return Err(util::conflict(loc, "prd.subcontract.status_changed"));
            }
        }
        "IN_PROGRESS" => {
            if body_qty(payload, "plannedQty", "planned_qty").map(|v| v != util::parse_scaled(existing.get("planned_qty").and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0)).unwrap_or(false)
                || body_qty(payload, "unitPrice", "unit_price").map(|v| v != util::parse_scaled(existing.get("unit_price").and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0)).unwrap_or(false)
                || body_int(payload, "vendorId", "vendor_id").map(|v| Some(v) != existing.get("vendor_id").and_then(Value::as_i64)).unwrap_or(false)
                || body_int(payload, "materialId", "material_id").map(|v| Some(v) != existing.get("material_id").and_then(Value::as_i64)).unwrap_or(false)
            {
                return Err(util::bad(loc, "prd.subcontract.status_invalid"));
            }
            let plan_end = body_text(payload, "planEndDate", "plan_end_date")
                .or_else(|| existing.get("plan_end_date").and_then(Value::as_str).map(str::to_string));
            let remark = body_text(payload, "remark", "remark")
                .or_else(|| existing.get("remark").and_then(Value::as_str).map(str::to_string));
            let updated = util::exec(
                conn,
                "UPDATE prd_subcontract SET plan_end_date = CAST($3 AS date), remark = $4, update_by = CAST($5 AS bigint), update_time = now() \
                 WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint) AND status = 'IN_PROGRESS' AND del_flag = '0'",
                &[util::opt(&auth.tenant_id), util::opt(id), plan_end, remark, util::opt(auth.user_id)],
            )
            .await?;
            if updated == 0 {
                return Err(util::conflict(loc, "prd.subcontract.status_changed"));
            }
        }
        _ => return Err(util::bad(loc, "prd.subcontract.status_invalid")),
    }
    tx.commit().await?;
    Ok(ok(Value::Null))
}

pub async fn remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<SubQuery>,
    Path(ids): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, REMOVE_PERMS, loc)?;
    let requested = parse_ids(&ids, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    for id in &requested {
        let order = util::one(
            conn,
            &format!(
                "SELECT row_to_json(t)::text FROM (SELECT {ORDER_COLS} FROM prd_subcontract \
                 WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t"
            ),
            &[util::opt(&auth.tenant_id), util::opt(*id)],
        )
        .await?
        .ok_or_else(|| util::conflict(loc, "prd.subcontract.status_changed"))?;
        let status = order.get("status").and_then(Value::as_str).unwrap_or("");
        if status != "DRAFT" && status != "CLOSED" {
            return Err(util::conflict(loc, "prd.subcontract.delete_locked"));
        }
        let has_execution = order.get("wo_id").map(|v| !v.is_null()).unwrap_or(false)
            || order.get("wo_no").and_then(Value::as_str).map(|v| !v.trim().is_empty()).unwrap_or(false)
            || order.get("actual_start_date").map(|v| !v.is_null()).unwrap_or(false)
            || order.get("actual_end_date").map(|v| !v.is_null()).unwrap_or(false)
            || order.get("actual_qty").and_then(Value::as_str).and_then(|v| util::parse_scaled(v, 6)).unwrap_or(0) != 0
            || order.get("sn_generated_qty").and_then(Value::as_i64).unwrap_or(0) != 0;
        if has_execution {
            return Err(util::conflict(loc, "prd.subcontract.delete_locked"));
        }
    }
    for id in &requested {
        let updated = util::exec(
            conn,
            "UPDATE prd_subcontract SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() \
             WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint) AND del_flag = '0'",
            &[util::opt(&auth.tenant_id), util::opt(*id), util::opt(auth.user_id)],
        )
        .await?;
        if updated != 1 {
            return Err(util::conflict(loc, "prd.subcontract.status_changed"));
        }
    }
    tx.commit().await?;
    Ok(ok(json!({"deleted": requested.len()})))
}

// ---------------------------------------------------------------------------
// 2. 状态流转：release / start / complete / close / issue / receive
// ---------------------------------------------------------------------------

async fn linked_work_order(conn: &mut PgConnection, tenant: &str, order: &Value, lock: bool) -> Result<Option<Value>, ApiError> {
    let Some(wo_id) = order.get("wo_id").and_then(Value::as_i64) else {
        return Ok(None);
    };
    let suffix = if lock { " FOR UPDATE" } else { "" };
    Ok(util::one(
        conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT * FROM prd_work_order \
             WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND del_flag = '0'{suffix}) t"
        ),
        &[util::opt(tenant), util::opt(wo_id)],
    )
    .await?)
}

fn work_order_matches(order: &Value, work: Option<&Value>) -> bool {
    let Some(work) = work else { return false };
    let expected_wo_no = format!("WO-SC-{}", order.get("subcontract_no").and_then(Value::as_str).unwrap_or(""));
    work.get("wo_no").and_then(Value::as_str) == Some(expected_wo_no.as_str())
        && work.get("source_type").and_then(Value::as_str) == Some("SUBCONTRACT")
        && work.get("material_id").and_then(Value::as_i64) == order.get("material_id").and_then(Value::as_i64)
        && work.get("planned_qty").and_then(|v| util::parse_decimal(v, 6))
            == order.get("planned_qty").and_then(|v| util::parse_decimal(v, 6))
}

pub async fn release(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<SubQuery>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, EDIT_PERMS, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let order = load_order(conn, &auth.tenant_id, id, true, loc).await?;
    let status = order.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    if status != "DRAFT" && status != "APPROVED" {
        return Err(util::conflict(loc, "prd.subcontract.status_invalid"));
    }
    let has_linked = order.get("wo_id").map(|v| !v.is_null()).unwrap_or(false)
        || order.get("wo_no").and_then(Value::as_str).map(|v| !v.trim().is_empty()).unwrap_or(false);
    if has_linked {
        let work = linked_work_order(conn, &auth.tenant_id, &order, true).await?;
        if !work_order_matches(&order, work.as_ref())
            || work.as_ref().and_then(|w| w.get("wo_status")).and_then(Value::as_str) != Some("RELEASED")
        {
            return Err(util::conflict(loc, "prd.subcontract.workorder_mismatch"));
        }
    }
    let released = util::exec(
        conn,
        "UPDATE prd_subcontract SET status = 'RELEASED', update_by = CAST($4 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint) AND status = $3",
        &[util::opt(&auth.tenant_id), util::opt(id), Some(status), util::opt(auth.user_id)],
    )
    .await?;
    if released != 1 {
        return Err(util::conflict(loc, "prd.subcontract.status_changed"));
    }
    if !has_linked {
        let wo_id = util::next_id(conn, "prd_work_order", "wo_id").await?;
        let wo_no = format!("WO-SC-{}", order.get("subcontract_no").and_then(Value::as_str).unwrap_or(""));
        util::exec(
            conn,
            "INSERT INTO prd_work_order (wo_id, tenant_id, wo_no, material_id, material_code, material_name, material_spec, \
                planned_qty, completed_qty, unit_name, plan_start_date, plan_end_date, wo_status, source_type, remark, \
                backflush_flag, del_flag, create_by, create_time, update_time) \
             VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, $6, $7, CAST($8 AS numeric), 0, $9, \
                CAST($10 AS date), CAST($11 AS date), 'RELEASED', 'SUBCONTRACT', '委外订单自动生成', 0, '0', \
                CAST($12 AS bigint), now(), now())",
            &[
                util::opt(wo_id), util::opt(&auth.tenant_id), Some(wo_no.clone()),
                util::opt(order.get("material_id").and_then(Value::as_i64).unwrap_or(0)),
                order.get("material_code").and_then(Value::as_str).map(str::to_string),
                order.get("material_name").and_then(Value::as_str).map(str::to_string),
                order.get("material_spec").and_then(Value::as_str).map(str::to_string),
                order.get("planned_qty").and_then(Value::as_str).map(str::to_string),
                order.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
                order.get("plan_start_date").and_then(Value::as_str).map(str::to_string),
                order.get("plan_end_date").and_then(Value::as_str).map(str::to_string),
                util::opt(auth.user_id),
            ],
        )
        .await?;
        let linked = util::exec(
            conn,
            "UPDATE prd_subcontract SET wo_id = CAST($3 AS bigint), wo_no = $4, update_time = now() \
             WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint) AND status = 'RELEASED' AND wo_id IS NULL",
            &[util::opt(&auth.tenant_id), util::opt(id), util::opt(wo_id), Some(wo_no)],
        )
        .await?;
        if linked != 1 {
            return Err(util::conflict(loc, "prd.subcontract.status_changed"));
        }
        // 逐件管理物料：写入委外发号 outbox 事件（与原版 SubcontractSnGenerateMessage 对齐）。
        let serial_managed = util::scalar(
            conn,
            "SELECT COALESCE(is_serial_manage, 0)::text FROM bd_material WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) LIMIT 1",
            &[util::opt(&auth.tenant_id), util::opt(order.get("material_id").and_then(Value::as_i64).unwrap_or(0))],
        )
        .await?
        .unwrap_or_else(|| "0".to_string());
        let planned = util::parse_scaled(order.get("planned_qty").and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0);
        let generated = order.get("sn_generated_qty").and_then(Value::as_i64).unwrap_or(0) as i128;
        if serial_managed == "1" && planned % 1_000_000 == 0 {
            let qty = (planned / 1_000_000 - generated).max(0);
            if qty > 0 {
                let payload_text = json!({
                    "subcontract_id": id,
                    "subcontract_no": order.get("subcontract_no"),
                    "material_id": order.get("material_id"),
                    "quantity": qty,
                }).to_string();
                let content_hash = crate::minio::hex(&crate::minio::sha256(payload_text.as_bytes()));
                let _ = util::exec(
                    conn,
                    "INSERT INTO wm_trace_outbox \
                     (event_id, tenant_id, source_module, aggregate_type, aggregate_id, aggregate_version, event_type, \
                      schema_version, payload, content_hash, status, attempts, created_at, updated_at) \
                     VALUES ($1, $2, 'ERP', 'SUBCONTRACT_ORDER', CAST($3 AS bigint), 1, 'ERP_SUBCONTRACT_SN_GENERATE', \
                      1, $4, $5, 'PENDING', 0, now(), now()) \
                     ON CONFLICT (tenant_id, source_module, aggregate_type, aggregate_id, aggregate_version) DO NOTHING",
                    &[
                        Some(format!("SC-SN-{id}")), util::opt(&auth.tenant_id), util::opt(id),
                        Some(payload_text), Some(content_hash),
                    ],
                )
                .await;
            }
        }
    }
    tx.commit().await?;
    Ok(ok(Value::Null))
}

pub async fn start(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<SubQuery>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, EDIT_PERMS, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let order = load_order(conn, &auth.tenant_id, id, true, loc).await?;
    let status = order.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    if status != "RELEASED" && status != "APPROVED" {
        return Err(util::bad(loc, "prd.subcontract.status_invalid"));
    }
    let started_at: Option<String> = match linked_work_order(conn, &auth.tenant_id, &order, true).await? {
        Some(work) => {
            if !work_order_matches(&order, Some(&work)) {
                return Err(util::conflict(loc, "prd.subcontract.workorder_mismatch"));
            }
            if let Some(existing) = work.get("actual_start_date").and_then(Value::as_str) {
                Some(existing.to_string())
            } else {
                util::exec(
                    conn,
                    "UPDATE prd_work_order SET actual_start_date = now(), update_time = now() \
                     WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND wo_status = 'RELEASED' AND actual_start_date IS NULL",
                    &[util::opt(&auth.tenant_id), util::opt(work.get("wo_id").and_then(Value::as_i64).unwrap_or(0))],
                )
                .await?;
                None
            }
        }
        None => None,
    };
    let updated = util::exec(
        conn,
        "UPDATE prd_subcontract SET status = 'IN_PROGRESS', actual_start_date = COALESCE(CAST($4 AS timestamptz), now()), \
            update_by = CAST($5 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint) AND status = $3",
        &[
            util::opt(&auth.tenant_id), util::opt(id), Some(status),
            started_at, util::opt(auth.user_id),
        ],
    )
    .await?;
    if updated != 1 {
        return Err(util::conflict(loc, "prd.subcontract.status_changed"));
    }
    tx.commit().await?;
    Ok(ok(Value::Null))
}

pub async fn complete(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<SubQuery>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    complete_core(state, auth, headers, q, id, false).await
}

pub async fn receive(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<SubQuery>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    complete_core(state, auth, headers, q, id, true).await
}

async fn complete_core(
    state: AppState,
    auth: AuthContext,
    headers: HeaderMap,
    q: SubQuery,
    id: i64,
    legacy_receive: bool,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, EDIT_PERMS, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let order = load_order(conn, &auth.tenant_id, id, true, loc).await?;
    let status = order.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    // 核对必检草稿及已放行正式收货覆盖计划量
    let material = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT material_id, COALESCE(inspection_required, 0) AS inspection_required \
         FROM bd_material WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(order.get("material_id").and_then(Value::as_i64).unwrap_or(0))],
    )
    .await?;
    let current_required = material
        .as_ref()
        .map(|m| m.get("inspection_required").and_then(Value::as_i64).unwrap_or(0) != 0)
        .unwrap_or(true);
    let receives = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT status, received_qty::text AS received_qty, qualified_iqc_id, \
            COALESCE(iqc_required_at_create, 0) AS iqc_required_at_create \
         FROM wm_subcontract_receive WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(id)],
    )
    .await?;
    let any_filed_required = receives.iter().any(|r| r.get("iqc_required_at_create").and_then(Value::as_i64).unwrap_or(0) == 1);
    for row in &receives {
        let filed_required = row.get("iqc_required_at_create").and_then(Value::as_i64).unwrap_or(0) == 1;
        if (current_required || filed_required) && row.get("status").and_then(Value::as_str) == Some("DRAFT") {
            return Err(util::conflict(loc, "prd.subcontract.receipt_pending"));
        }
    }
    let linked = order.get("wo_id").map(|v| !v.is_null()).unwrap_or(false)
        || order.get("wo_no").and_then(Value::as_str).map(|v| !v.trim().is_empty()).unwrap_or(false);
    if linked || current_required || any_filed_required {
        let mut accepted: i128 = 0;
        for row in &receives {
            let qualified = row.get("qualified_iqc_id").map(|v| !v.is_null()).unwrap_or(false)
                || (!current_required && row.get("iqc_required_at_create").and_then(Value::as_i64).unwrap_or(0) == 0);
            if row.get("status").and_then(Value::as_str) == Some("POSTED") && qualified {
                accepted += util::parse_scaled(row.get("received_qty").and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0);
            }
        }
        let planned = util::parse_scaled(order.get("planned_qty").and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0);
        let actual = util::parse_scaled(order.get("actual_qty").and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0);
        if planned <= 0 || accepted != planned || actual != accepted {
            return Err(util::conflict(loc, "prd.subcontract.receipt_mismatch"));
        }
    }
    if legacy_receive && status == "COMPLETED" {
        tx.commit().await?;
        return Ok(ok(Value::Null));
    }
    if status != "IN_PROGRESS" {
        return Err(util::bad(loc, "prd.subcontract.status_invalid"));
    }
    let updated = util::exec(
        conn,
        "UPDATE prd_subcontract SET status = 'COMPLETED', actual_end_date = now(), update_by = CAST($4 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint) AND status = $3",
        &[util::opt(&auth.tenant_id), util::opt(id), Some(status), util::opt(auth.user_id)],
    )
    .await?;
    if updated != 1 {
        return Err(util::conflict(loc, "prd.subcontract.status_changed"));
    }
    tx.commit().await?;
    Ok(ok(Value::Null))
}

pub async fn close(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<SubQuery>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, EDIT_PERMS, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let _order = load_order(conn, &auth.tenant_id, id, false, loc).await?;
    util::exec(
        conn,
        "UPDATE prd_subcontract SET status = 'CLOSED', update_by = CAST($3 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint) AND status <> 'CLOSED' AND del_flag = '0'",
        &[util::opt(&auth.tenant_id), util::opt(id), util::opt(auth.user_id)],
    )
    .await?;
    tx.commit().await?;
    Ok(ok(Value::Null))
}

// ---------------------------------------------------------------------------
// 3. 审批：approval / submit / logs
// ---------------------------------------------------------------------------

pub async fn approval(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<SubQuery>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, READ_PERMS, loc)?;
    let mut conn = state.pool.acquire().await?;
    let _order = load_order(&mut conn, &auth.tenant_id, id, false, loc).await?;
    let instance = util::scalar(
        &mut conn,
        "SELECT process_instance_id FROM wf_my_business WHERE tenant_id = $1 AND data_id = $2 \
         AND service_impl_name IN ('prdSubcontractService', 'PrdSubcontractServiceImpl') ORDER BY create_time DESC NULLS LAST LIMIT 1",
        &[util::opt(&auth.tenant_id), Some(id.to_string())],
    )
    .await?
    .unwrap_or_default();
    Ok(ok(json!(instance)))
}

pub async fn submit(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<SubQuery>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, EDIT_PERMS, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let order = load_order(conn, &auth.tenant_id, id, true, loc).await?;
    let status = order.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    if status != "DRAFT" && status != "SUBMITTED" {
        return Err(util::conflict(loc, "prd.subcontract.status_invalid"));
    }
    let definitions: Vec<String> = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT def_id FROM wf_bpmn_definition \
         WHERE tenant_id = $1 AND del_flag = '0' AND status = 'ACTIVE' ORDER BY def_id) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?
    .iter()
    .filter_map(|d| d.get("def_id").and_then(Value::as_i64).map(|v| v.to_string()))
    .collect();
    if definitions.is_empty() {
        return Err(util::conflict(loc, "prd.subcontract.flow_required"));
    }
    let chosen = q.select_flow_id.as_deref().map(str::trim).filter(|v| !v.is_empty()).map(str::to_string)
        .or_else(|| if definitions.len() == 1 { Some(definitions[0].clone()) } else { None })
        .ok_or_else(|| util::bad(loc, "prd.subcontract.flow_required"))?;
    if chosen.parse::<i64>().ok().map(|v| !definitions.iter().any(|d| d == &v.to_string())).unwrap_or(true) {
        return Err(util::conflict(loc, "prd.subcontract.flow_invalid"));
    }
    let flow_id = chosen.parse::<i64>().unwrap_or(0);
    let updated = util::exec(
        conn,
        "UPDATE prd_subcontract SET status = 'SUBMITTED', update_by = CAST($4 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint) AND status = $3",
        &[util::opt(&auth.tenant_id), util::opt(id), Some(status), util::opt(auth.user_id)],
    )
    .await?;
    if updated != 1 {
        return Err(util::conflict(loc, "prd.subcontract.status_changed"));
    }
    let instance = format!("SC-{id}-{flow_id}");
    util::exec(
        conn,
        "INSERT INTO wf_my_business (process_definition_key, process_instance_id, title, data_id, service_impl_name, \
            proposer, act_status, tenant_id, create_by, create_time) \
         VALUES ('prdSubcontractService', $2, $3, $4, 'prdSubcontractService', $5, 'SUBMITTED', $6, $7, now()) \
         ON CONFLICT (data_id) DO UPDATE SET process_instance_id = EXCLUDED.process_instance_id, act_status = 'SUBMITTED', \
            update_time = now()",
        &[
            util::opt(&auth.tenant_id), Some(instance.clone()), order.get("subcontract_no").and_then(Value::as_str).map(str::to_string),
            Some(id.to_string()), Some(auth.user_name.clone()), util::opt(&auth.tenant_id), util::opt(auth.user_id),
        ],
    )
    .await?;
    tx.commit().await?;
    Ok(ok(json!({"subcontract_id": id, "status": "SUBMITTED", "select_flow_id": flow_id, "proc_ins_id": instance})))
}

pub async fn logs(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<SubQuery>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, READ_PERMS, loc)?;
    let mut conn = state.pool.acquire().await?;
    let order = load_order(&mut conn, &auth.tenant_id, id, false, loc).await?;
    let work = linked_work_order(&mut conn, &auth.tenant_id, &order, false).await?;
    let work = work.filter(|w| work_order_matches(&order, Some(w)));
    let mut logs: Vec<Value> = Vec::new();
    let mut add = |operation: &str, time: Option<String>| {
        if let Some(time) = time.filter(|t| !t.is_empty()) {
            logs.push(json!({"operation": operation, "time": time}));
        }
    };
    let date10 = |key: &str| order.get(key).and_then(Value::as_str).map(|v| v.chars().take(10).collect::<String>());
    add("创建委外订单", order.get("create_time").and_then(Value::as_str).map(str::to_string));
    add("计划开始", date10("plan_start_date"));
    add("计划结束", date10("plan_end_date"));
    let work_time = |key: &str| work.as_ref().and_then(|w| w.get(key)).and_then(Value::as_str).map(str::to_string);
    let start_date = date10("actual_start_date").or_else(|| work_time("actual_start_date").map(|v| v.chars().take(10).collect()));
    let start_time = work_time("actual_start_date").filter(|t| start_date.as_deref() == Some(&t.chars().take(10).collect::<String>()));
    add("实际开工", start_time.or(start_date));
    let end_date = date10("actual_end_date").or_else(|| work_time("actual_end_date").map(|v| v.chars().take(10).collect()));
    let end_time = work_time("actual_end_date").filter(|t| end_date.as_deref() == Some(&t.chars().take(10).collect::<String>()));
    add("实际完工", end_time.or(end_date));
    Ok(ok(json!(logs)))
}

// ---------------------------------------------------------------------------
// 4. PCBA 闭环：material-info / bom-lines / generate-snapshot
// ---------------------------------------------------------------------------

pub async fn material_info(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<SubQuery>,
    Path(material_id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, READ_PERMS, loc)?;
    let mut conn = state.pool.acquire().await?;
    let material = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT m.*, u.uom_name AS base_uom_name FROM bd_material m \
         LEFT JOIN bd_unit_of_measure u ON u.tenant_id = m.tenant_id AND u.uom_id = m.base_uom_id \
         WHERE m.tenant_id = $1 AND m.material_id = CAST($2 AS bigint) AND m.del_flag = '0') t",
        &[util::opt(&auth.tenant_id), util::opt(material_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "prd.subcontract.material_invalid"))?;
    let bom = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM bd_bom WHERE tenant_id = $1 AND parent_material_id = CAST($2 AS bigint) \
         AND is_current = 1 AND del_flag = '0' ORDER BY bom_id DESC LIMIT 1) t",
        &[util::opt(&auth.tenant_id), util::opt(material_id)],
    )
    .await?;
    let bom_lines = match &bom {
        Some(b) => util::rows(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT d.*, m.material_code, m.material_name, m.material_spec, \
                (SELECT u.uom_name FROM bd_unit_of_measure u WHERE u.tenant_id = m.tenant_id AND u.uom_id = m.base_uom_id) AS base_uom_name \
             FROM bd_bom_detail d LEFT JOIN bd_material m ON m.tenant_id = d.tenant_id AND m.material_id = d.child_material_id \
             WHERE d.tenant_id = $1 AND d.bom_id = CAST($2 AS bigint) AND d.del_flag = '0' ORDER BY d.sort_order, d.detail_id) t",
            &[util::opt(&auth.tenant_id), util::opt(b.get("bom_id").and_then(Value::as_i64).unwrap_or(0))],
        )
        .await?,
        None => Vec::new(),
    };
    let routing_id = bom.as_ref().and_then(|b| b.get("routing_id")).and_then(Value::as_i64);
    let routing_steps = match routing_id {
        Some(rid) => util::rows(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT * FROM bd_routing_step WHERE tenant_id = $1 AND routing_id = CAST($2 AS bigint) \
             AND COALESCE(is_outsource, 0) = 1 ORDER BY sequence_num, step_id) t",
            &[util::opt(&auth.tenant_id), util::opt(rid)],
        )
        .await?,
        None => Vec::new(),
    };
    let docs = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {DOC_COLS} FROM erp_subcontract_doc \
             WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) AND subcontract_id IS NULL AND delete_flag = '0' \
             ORDER BY create_time DESC NULLS LAST) t"
        ),
        &[util::opt(&auth.tenant_id), util::opt(material_id)],
    )
    .await
    .unwrap_or_default();
    Ok(ok(json!({
        "material": material, "bom": bom, "bomLines": bom_lines,
        "routingId": routing_id, "routingSteps": routing_steps, "docs": docs,
    })))
}

pub async fn bom_lines(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<SubQuery>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, READ_PERMS, loc)?;
    let mut conn = state.pool.acquire().await?;
    let _order = load_order(&mut conn, &auth.tenant_id, id, false, loc).await?;
    let rows = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {BOM_LINE_COLS} FROM prd_subcontract_bom_line \
             WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY line_id) t"
        ),
        &[util::opt(&auth.tenant_id), util::opt(id)],
    )
    .await?;
    Ok(ok(json!(rows)))
}

pub async fn generate_snapshot(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<SubQuery>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, EDIT_PERMS, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let order = load_order(conn, &auth.tenant_id, id, true, loc).await?;
    if order.get("status").and_then(Value::as_str) != Some("DRAFT") {
        return Err(util::bad(loc, "prd.subcontract.status_invalid"));
    }
    let Some(bom_id) = order.get("bom_id").and_then(Value::as_i64) else {
        return Err(util::bad(loc, "prd.subcontract.bom_missing"));
    };
    let bom = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM bd_bom WHERE tenant_id = $1 AND bom_id = CAST($2 AS bigint) AND del_flag = '0') t",
        &[util::opt(&auth.tenant_id), util::opt(bom_id)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "prd.subcontract.bom_missing"))?;
    if order.get("routing_id").map(|v| v.is_null()).unwrap_or(true) {
        if let Some(bom_routing) = bom.get("routing_id").and_then(Value::as_i64) {
            util::exec(
                conn,
                "UPDATE prd_subcontract SET routing_id = CAST($3 AS bigint), update_time = now() \
                 WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint)",
                &[util::opt(&auth.tenant_id), util::opt(id), util::opt(bom_routing)],
            )
            .await?;
        }
    }
    let details = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT d.*, d.quantity_per_parent::text AS quantity_per_parent, \
            COALESCE(d.loss_rate, 0)::text AS loss_rate, m.material_code, m.material_name, m.material_spec, \
            (SELECT u.uom_name FROM bd_unit_of_measure u WHERE u.tenant_id = m.tenant_id AND u.uom_id = m.base_uom_id) AS base_uom_name \
         FROM bd_bom_detail d LEFT JOIN bd_material m ON m.tenant_id = d.tenant_id AND m.material_id = d.child_material_id \
         WHERE d.tenant_id = $1 AND d.bom_id = CAST($2 AS bigint) AND d.del_flag = '0' ORDER BY d.sort_order, d.detail_id) t",
        &[util::opt(&auth.tenant_id), util::opt(bom_id)],
    )
    .await?;
    if details.is_empty() {
        return Err(util::bad(loc, "prd.subcontract.bom_empty"));
    }
    for detail in &details {
        if detail.get("material_code").map(|v| v.is_null()).unwrap_or(true) {
            return Err(util::bad(loc, "prd.subcontract.bom_line_missing"));
        }
    }
    util::exec(
        conn,
        "UPDATE prd_subcontract_bom_line SET del_flag = '1', update_time = now() \
         WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint) AND del_flag = '0'",
        &[util::opt(&auth.tenant_id), util::opt(id)],
    )
    .await?;
    let planned = util::parse_scaled(order.get("planned_qty").and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0);
    let mut count = 0i64;
    for detail in &details {
        let line_id = util::next_id(conn, "prd_subcontract_bom_line", "line_id").await?;
        let qty_per = util::parse_scaled(detail.get("quantity_per_parent").and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0);
        let loss_rate = util::parse_scaled(detail.get("loss_rate").and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0);
        // demand = planned_qty * qty_per * (1 + loss_rate / 100)
        let base = planned.saturating_mul(qty_per) / 1_000_000;
        let demand = base + base.saturating_mul(loss_rate) / (100 * 1_000_000);
        let supply = detail.get("supply_type").and_then(Value::as_str).filter(|v| !v.trim().is_empty())
            .unwrap_or("SELF_PROVIDED");
        util::exec(
            conn,
            "INSERT INTO prd_subcontract_bom_line (line_id, tenant_id, subcontract_id, bom_detail_id, material_id, \
                material_code, material_name, material_spec, base_uom_name, quantity_per, loss_rate, demand_qty, issued_qty, \
                supply_type, remark, create_by, create_time, update_time, del_flag) \
             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), CAST($5 AS bigint), $6, $7, $8, $9, \
                CAST($10 AS numeric), CAST($11 AS numeric), CAST($12 AS numeric), 0, $13, $14, CAST($15 AS bigint), now(), now(), '0')",
            &[
                util::opt(line_id), util::opt(&auth.tenant_id), util::opt(id),
                detail.get("detail_id").and_then(Value::as_i64).map(|v| v.to_string()),
                detail.get("child_material_id").and_then(Value::as_i64).map(|v| v.to_string()),
                detail.get("material_code").and_then(Value::as_str).map(str::to_string),
                detail.get("material_name").and_then(Value::as_str).map(str::to_string),
                detail.get("material_spec").and_then(Value::as_str).map(str::to_string),
                detail.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
                Some(util::format_scaled(qty_per, 6)), Some(util::format_scaled(loss_rate, 4)),
                Some(qty4(demand)), Some(supply.to_string()),
                detail.get("remark").and_then(Value::as_str).map(str::to_string),
                util::opt(auth.user_id),
            ],
        )
        .await?;
        count += 1;
    }
    tx.commit().await?;
    Ok(ok(json!(count)))
}

// ---------------------------------------------------------------------------
// 5. 报价：quotes / quote / delete / select
// ---------------------------------------------------------------------------

pub async fn quotes(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<SubQuery>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, READ_PERMS, loc)?;
    let mut conn = state.pool.acquire().await?;
    let _order = load_order(&mut conn, &auth.tenant_id, id, false, loc).await?;
    let rows = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {QUOTE_COLS} FROM prd_subcontract_quote \
             WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint) AND del_flag = '0' \
             ORDER BY quote_time DESC NULLS LAST, quote_id DESC) t"
        ),
        &[util::opt(&auth.tenant_id), util::opt(id)],
    )
    .await?;
    Ok(ok(json!(rows)))
}

async fn lock_quotable_order(conn: &mut PgConnection, tenant: &str, id: i64, loc: Locale) -> Result<Value, ApiError> {
    let order = load_order(conn, tenant, id, true, loc).await?;
    if !matches!(order.get("status").and_then(Value::as_str), Some("DRAFT") | Some("SUBMITTED") | Some("APPROVED")) {
        return Err(util::conflict(loc, "prd.subcontract.quote_locked"));
    }
    Ok(order)
}

async fn apply_quote_vendor(conn: &mut PgConnection, tenant: &str, body: &Value, fallback: Option<&Value>, loc: Locale) -> Result<Value, ApiError> {
    let explicit_id = body_int(body, "vendorId", "vendor_id");
    let vendor = if let Some(vid) = explicit_id {
        util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT vendor_id, vendor_code, vendor_name, status FROM bd_vendor \
             WHERE tenant_id = $1 AND vendor_id = CAST($2 AS bigint) AND del_flag = '0') t",
            &[util::opt(tenant), util::opt(vid)],
        )
        .await?
    } else {
        let fb = fallback.cloned().unwrap_or(Value::Null);
        let code = body_text(body, "vendorCode", "vendor_code")
            .or_else(|| fb.get("vendor_code").and_then(Value::as_str).map(str::to_string));
        let name = body_text(body, "vendorName", "vendor_name")
            .or_else(|| fb.get("vendor_name").and_then(Value::as_str).map(str::to_string));
        let fb_id = fb.get("vendor_id").and_then(Value::as_i64);
        match (code, name) {
            (None, None) => {
                let Some(fid) = fb_id else {
                    return Err(util::bad(loc, "prd.subcontract.quote_vendor_invalid"));
                };
                util::one(
                    conn,
                    "SELECT row_to_json(t)::text FROM (SELECT vendor_id, vendor_code, vendor_name, status FROM bd_vendor \
                     WHERE tenant_id = $1 AND vendor_id = CAST($2 AS bigint) AND del_flag = '0') t",
                    &[util::opt(tenant), util::opt(fid)],
                )
                .await?
            }
            (c, n) => {
                let rows = util::rows(
                    conn,
                    "SELECT row_to_json(t)::text FROM (SELECT vendor_id, vendor_code, vendor_name, status FROM bd_vendor \
                     WHERE tenant_id = $1 AND status = 'ACTIVE' AND del_flag = '0' \
                       AND (CAST($2 AS text) IS NULL OR vendor_code = $2) AND (CAST($3 AS text) IS NULL OR vendor_name = $3) \
                     LIMIT 2) t",
                    &[util::opt(tenant), c, n],
                )
                .await?;
                if rows.len() != 1 {
                    return Err(util::bad(loc, "prd.subcontract.quote_vendor_invalid"));
                }
                Some(rows[0].clone())
            }
        }
    };
    let vendor = vendor
        .filter(|v| v.get("status").and_then(Value::as_str) == Some("ACTIVE"))
        .ok_or_else(|| util::bad(loc, "prd.subcontract.quote_vendor_invalid"))?;
    Ok(vendor)
}

pub async fn save_quote(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<SubQuery>,
    raw: Bytes,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, EDIT_PERMS, loc)?;
    let body = parse_optional_json(&raw);
    let subcontract_id = body_int(&body, "subcontractId", "subcontract_id").filter(|v| *v > 0)
        .ok_or_else(|| util::bad(loc, "wm.sc_subcontract_not_found"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let _order = lock_quotable_order(conn, &auth.tenant_id, subcontract_id, loc).await?;
    let quote_id = body_int(&body, "quoteId", "quote_id");
    let unit_price = body_qty(&body, "unitPrice", "unit_price");
    let tooling_fee = body_qty(&body, "toolingFee", "tooling_fee").unwrap_or(0);
    if tooling_fee < 0 {
        return Err(util::bad(loc, "prd.subcontract.quote_price_invalid"));
    }
    let result_id: i64;
    if let Some(qid) = quote_id {
        let current = util::one(
            conn,
            &format!("SELECT row_to_json(t)::text FROM (SELECT {QUOTE_COLS}, tenant_id FROM prd_subcontract_quote \
                 WHERE tenant_id = $1 AND quote_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t"),
            &[util::opt(&auth.tenant_id), util::opt(qid)],
        )
        .await?
        .ok_or_else(|| util::conflict(loc, "prd.subcontract.quote_missing"))?;
        if current.get("subcontract_id").and_then(Value::as_i64) != Some(subcontract_id) {
            return Err(util::conflict(loc, "prd.subcontract.quote_missing"));
        }
        if current.get("quote_status").and_then(Value::as_str) == Some("SELECTED") {
            return Err(util::conflict(loc, "prd.subcontract.quote_selected"));
        }
        let price = unit_price.unwrap_or_else(|| util::parse_scaled(current.get("unit_price").and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0));
        if price < 0 {
            return Err(util::bad(loc, "prd.subcontract.quote_price_invalid"));
        }
        let vendor = apply_quote_vendor(conn, &auth.tenant_id, &body, Some(&current), loc).await?;
        let currency = body_text(&body, "currency", "currency")
            .or_else(|| current.get("currency").and_then(Value::as_str).map(str::to_string));
        let lead_time = body_int(&body, "leadTimeDays", "lead_time_days")
            .or_else(|| current.get("lead_time_days").and_then(Value::as_i64));
        let valid_until = body_text(&body, "validUntil", "valid_until")
            .or_else(|| current.get("valid_until").and_then(Value::as_str).map(str::to_string));
        let remark = body_text(&body, "remark", "remark")
            .or_else(|| current.get("remark").and_then(Value::as_str).map(str::to_string));
        util::exec(
            conn,
            "UPDATE prd_subcontract_quote SET vendor_id = CAST($3 AS bigint), vendor_code = $4, vendor_name = $5, \
                unit_price = CAST($6 AS numeric), currency = $7, lead_time_days = CAST($8 AS integer), \
                tooling_fee = CAST($9 AS numeric), valid_until = CAST($10 AS date), remark = $11, \
                update_by = CAST($12 AS bigint), update_time = now() \
             WHERE tenant_id = $1 AND quote_id = CAST($2 AS bigint) AND quote_status <> 'SELECTED'",
            &[
                util::opt(&auth.tenant_id), util::opt(qid),
                vendor.get("vendor_id").and_then(Value::as_i64).map(|v| v.to_string()),
                vendor.get("vendor_code").and_then(Value::as_str).map(str::to_string),
                vendor.get("vendor_name").and_then(Value::as_str).map(str::to_string),
                Some(qty4(price)), currency, lead_time.map(|v| v.to_string()), Some(qty4(tooling_fee)),
                valid_until, remark, util::opt(auth.user_id),
            ],
        )
        .await?;
        result_id = qid;
    } else {
        if let Some(status) = body_text(&body, "quoteStatus", "quote_status") {
            if status != "PENDING" {
                return Err(util::bad(loc, "prd.subcontract.quote_locked"));
            }
        }
        let price = unit_price.ok_or_else(|| util::bad(loc, "prd.subcontract.quote_price_invalid"))?;
        if price < 0 {
            return Err(util::bad(loc, "prd.subcontract.quote_price_invalid"));
        }
        let vendor = apply_quote_vendor(conn, &auth.tenant_id, &body, None, loc).await?;
        let qid = util::next_id(conn, "prd_subcontract_quote", "quote_id").await?;
        util::exec(
            conn,
            "INSERT INTO prd_subcontract_quote (quote_id, tenant_id, subcontract_id, vendor_id, vendor_code, vendor_name, \
                unit_price, currency, lead_time_days, tooling_fee, quote_status, valid_until, quote_time, remark, \
                create_by, create_time, update_time, del_flag) \
             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), $5, $6, CAST($7 AS numeric), \
                COALESCE($8, 'CNY'), CAST($9 AS integer), CAST($10 AS numeric), 'PENDING', CAST($11 AS date), now(), $12, \
                CAST($13 AS bigint), now(), now(), '0')",
            &[
                util::opt(qid), util::opt(&auth.tenant_id), util::opt(subcontract_id),
                vendor.get("vendor_id").and_then(Value::as_i64).map(|v| v.to_string()),
                vendor.get("vendor_code").and_then(Value::as_str).map(str::to_string),
                vendor.get("vendor_name").and_then(Value::as_str).map(str::to_string),
                Some(qty4(price)), body_text(&body, "currency", "currency"),
                body_int(&body, "leadTimeDays", "lead_time_days").map(|v| v.to_string()),
                Some(qty4(tooling_fee)), body_text(&body, "validUntil", "valid_until"),
                body_text(&body, "remark", "remark"), util::opt(auth.user_id),
            ],
        )
        .await?;
        result_id = qid;
    }
    tx.commit().await?;
    Ok(ok(json!(result_id)))
}

pub async fn delete_quotes(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<SubQuery>,
    Path(ids): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, EDIT_PERMS, loc)?;
    let requested = parse_ids(&ids, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    for qid in &requested {
        let quote = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT quote_id, quote_status, subcontract_id FROM prd_subcontract_quote \
             WHERE tenant_id = $1 AND quote_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
            &[util::opt(&auth.tenant_id), util::opt(*qid)],
        )
        .await?
        .ok_or_else(|| util::conflict(loc, "prd.subcontract.quote_missing"))?;
        if quote.get("quote_status").and_then(Value::as_str) == Some("SELECTED") {
            return Err(util::conflict(loc, "prd.subcontract.quote_selected"));
        }
    }
    for qid in &requested {
        util::exec(
            conn,
            "UPDATE prd_subcontract_quote SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() \
             WHERE tenant_id = $1 AND quote_id = CAST($2 AS bigint) AND del_flag = '0'",
            &[util::opt(&auth.tenant_id), util::opt(*qid), util::opt(auth.user_id)],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(ok(json!({"deleted": requested.len()})))
}

pub async fn select_quote(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<SubQuery>,
    Path(quote_id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, EDIT_PERMS, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let observed = util::one(
        conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT {QUOTE_COLS} FROM prd_subcontract_quote \
             WHERE tenant_id = $1 AND quote_id = CAST($2 AS bigint) AND del_flag = '0') t"),
        &[util::opt(&auth.tenant_id), util::opt(quote_id)],
    )
    .await?
    .ok_or_else(|| util::conflict(loc, "prd.subcontract.quote_missing"))?;
    let order_id = observed.get("subcontract_id").and_then(Value::as_i64).unwrap_or(0);
    let _order = lock_quotable_order(conn, &auth.tenant_id, order_id, loc).await?;
    let quote = util::one(
        conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT {QUOTE_COLS} FROM prd_subcontract_quote \
             WHERE tenant_id = $1 AND quote_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t"),
        &[util::opt(&auth.tenant_id), util::opt(quote_id)],
    )
    .await?
    .ok_or_else(|| util::conflict(loc, "prd.subcontract.quote_missing"))?;
    if quote.get("subcontract_id").and_then(Value::as_i64) != Some(order_id) {
        return Err(util::conflict(loc, "prd.subcontract.quote_missing"));
    }
    let qstatus = quote.get("quote_status").and_then(Value::as_str).unwrap_or("PENDING").to_string();
    if qstatus == "SELECTED" {
        tx.commit().await?;
        return Ok(ok(json!({"quote_id": quote_id, "status": "SELECTED"})));
    }
    if qstatus == "EXPIRED" {
        return Err(util::conflict(loc, "prd.subcontract.quote_expired"));
    }
    if let Some(valid) = quote.get("valid_until").and_then(Value::as_str) {
        let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
        if valid < today.as_str() {
            return Err(util::conflict(loc, "prd.subcontract.quote_expired"));
        }
    }
    let vendor_id = quote.get("vendor_id").and_then(Value::as_i64).ok_or_else(|| util::bad(loc, "prd.subcontract.quote_vendor_invalid"))?;
    let vendor = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT vendor_id, vendor_code, vendor_name, status FROM bd_vendor \
         WHERE tenant_id = $1 AND vendor_id = CAST($2 AS bigint) AND del_flag = '0') t",
        &[util::opt(&auth.tenant_id), util::opt(vendor_id)],
    )
    .await?
    .filter(|v| v.get("status").and_then(Value::as_str) == Some("ACTIVE"))
    .ok_or_else(|| util::bad(loc, "prd.subcontract.quote_vendor_invalid"))?;
    util::exec(
        conn,
        "UPDATE prd_subcontract_quote SET quote_status = 'NOT_SELECTED', update_time = now() \
         WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint) AND quote_status IN ('PENDING','SELECTED') \
           AND quote_id <> CAST($3 AS bigint) AND del_flag = '0'",
        &[util::opt(&auth.tenant_id), util::opt(order_id), util::opt(quote_id)],
    )
    .await?;
    util::exec(
        conn,
        "UPDATE prd_subcontract_quote SET quote_status = 'SELECTED', update_time = now() \
         WHERE tenant_id = $1 AND quote_id = CAST($2 AS bigint) AND del_flag = '0'",
        &[util::opt(&auth.tenant_id), util::opt(quote_id)],
    )
    .await?;
    let unit_price = util::parse_scaled(quote.get("unit_price").and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0);
    let planned = util::parse_scaled(
        util::scalar(
            conn,
            "SELECT planned_qty::text FROM prd_subcontract WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint)",
            &[util::opt(&auth.tenant_id), util::opt(order_id)],
        )
        .await?
        .unwrap_or_else(|| "0".to_string())
        .as_str(),
        6,
    )
    .unwrap_or(0);
    let total = planned.checked_mul(unit_price).map(|v| v / 1_000_000).unwrap_or(0);
    util::exec(
        conn,
        "UPDATE prd_subcontract SET vendor_id = CAST($3 AS bigint), vendor_code = $4, vendor_name = $5, \
            unit_price = CAST($6 AS numeric), total_amount = CAST($7 AS numeric), update_by = CAST($8 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint)",
        &[
            util::opt(&auth.tenant_id), util::opt(order_id),
            vendor.get("vendor_id").and_then(Value::as_i64).map(|v| v.to_string()),
            vendor.get("vendor_code").and_then(Value::as_str).map(str::to_string),
            vendor.get("vendor_name").and_then(Value::as_str).map(str::to_string),
            Some(qty4(unit_price)), Some(qty4(total)), util::opt(auth.user_id),
        ],
    )
    .await?;
    tx.commit().await?;
    Ok(ok(json!({"quote_id": quote_id, "status": "SELECTED", "vendor_id": vendor_id})))
}

// ---------------------------------------------------------------------------
// 6. 工程文件：docs / doc / delete docs
// ---------------------------------------------------------------------------

pub async fn docs(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<SubQuery>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, READ_PERMS, loc)?;
    let material_id = q.material_id.as_deref().and_then(|v| v.trim().parse::<i64>().ok());
    let raw_sc = q.subcontract_id.as_deref().and_then(|v| v.trim().parse::<i64>().ok());
    let sc_id = raw_sc.filter(|v| *v != 0);
    let material_level = sc_id.is_none();
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {DOC_COLS} FROM erp_subcontract_doc \
             WHERE tenant_id = $1 AND del_flag = '0' \
               AND (CAST($2 AS bigint) IS NULL OR material_id = CAST($2 AS bigint)) \
               AND (CAST($3 AS bigint) IS NULL OR subcontract_id = CAST($3 AS bigint)) \
               AND (CAST($4 AS boolean) = FALSE OR subcontract_id IS NULL) \
             ORDER BY create_time DESC NULLS LAST, doc_id DESC) t"
        ),
        &[
            util::opt(&auth.tenant_id), material_id.map(|v| v.to_string()),
            sc_id.map(|v| v.to_string()), Some(if material_level && sc_id.is_none() && q.subcontract_id.is_some() { "true".to_string() } else if material_level { "false".to_string() } else { "false".to_string() }),
        ],
    )
    .await?;
    Ok(ok(json!(rows)))
}

pub async fn save_doc(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<SubQuery>,
    raw: Bytes,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, EDIT_PERMS, loc)?;
    let body = parse_optional_json(&raw);
    let file_oss_id = body_int(&body, "fileOssId", "file_oss_id").filter(|v| *v > 0)
        .ok_or_else(|| util::bad(loc, "prd.subcontract.doc_required"))?;
    let material_id = body_int(&body, "materialId", "material_id").filter(|v| *v > 0)
        .ok_or_else(|| util::bad(loc, "prd.subcontract.doc_material_required"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let _ = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT 1 FROM bd_material WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) AND del_flag = '0') t",
        &[util::opt(&auth.tenant_id), util::opt(material_id)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "prd.subcontract.material_invalid"))?;
    let _ = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT 1 FROM sys_oss WHERE tenant_id = $1 AND oss_id = CAST($2 AS bigint)) t",
        &[util::opt(&auth.tenant_id), util::opt(file_oss_id)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "prd.subcontract.doc_required"))?;
    let doc_id = body_int(&body, "docId", "doc_id");
    let result_id: i64;
    if let Some(did) = doc_id {
        let updated = util::exec(
            conn,
            "UPDATE erp_subcontract_doc SET material_id = CAST($3 AS bigint), subcontract_id = CAST($4 AS bigint), \
                doc_type = $5, doc_name = $6, file_oss_id = CAST($7 AS bigint), doc_version = $8, remark = $9, \
                update_by = CAST($10 AS bigint), update_time = now() \
             WHERE tenant_id = $1 AND doc_id = CAST($2 AS bigint) AND del_flag = '0'",
            &[
                util::opt(&auth.tenant_id), util::opt(did), util::opt(material_id),
                body_int(&body, "subcontractId", "subcontract_id").map(|v| v.to_string()),
                Some(body_text(&body, "docType", "doc_type").unwrap_or_else(|| "OTHER".to_string())),
                body_text(&body, "docName", "doc_name"),
                util::opt(file_oss_id), body_text(&body, "docVersion", "doc_version"),
                body_text(&body, "remark", "remark"), util::opt(auth.user_id),
            ],
        )
        .await?;
        if updated == 0 {
            return Err(util::not_found(loc, "prd.subcontract.doc_required"));
        }
        result_id = did;
    } else {
        let did = util::next_id(conn, "erp_subcontract_doc", "doc_id").await?;
        util::exec(
            conn,
            "INSERT INTO erp_subcontract_doc (doc_id, tenant_id, material_id, subcontract_id, doc_type, doc_name, \
                file_oss_id, doc_version, remark, create_by, create_time, update_time, del_flag) \
             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), $5, $6, CAST($7 AS bigint), $8, $9, \
                CAST($10 AS bigint), now(), now(), '0')",
            &[
                util::opt(did), util::opt(&auth.tenant_id), util::opt(material_id),
                body_int(&body, "subcontractId", "subcontract_id").map(|v| v.to_string()),
                Some(body_text(&body, "docType", "doc_type").unwrap_or_else(|| "OTHER".to_string())),
                body_text(&body, "docName", "doc_name"),
                util::opt(file_oss_id), body_text(&body, "docVersion", "doc_version"),
                body_text(&body, "remark", "remark"), util::opt(auth.user_id),
            ],
        )
        .await?;
        result_id = did;
    }
    tx.commit().await?;
    Ok(ok(json!(result_id)))
}

pub async fn delete_docs(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<SubQuery>,
    Path(ids): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, EDIT_PERMS, loc)?;
    let requested = parse_ids(&ids, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let unique: HashSet<i64> = requested.iter().copied().collect();
    let mut deleted = 0i64;
    for did in &unique {
        let updated = util::exec(
            conn,
            "UPDATE erp_subcontract_doc SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() \
             WHERE tenant_id = $1 AND doc_id = CAST($2 AS bigint) AND del_flag = '0'",
            &[util::opt(&auth.tenant_id), util::opt(*did), util::opt(auth.user_id)],
        )
        .await?;
        deleted += updated as i64;
    }
    tx.commit().await?;
    Ok(ok(json!({"deleted": deleted})))
}
