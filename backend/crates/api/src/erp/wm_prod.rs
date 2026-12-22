//! Day 19 / Batch B-4：erp/wm 第四批——生产发料与生产入库（原版 3 个控制器 18 接口）：
//! `WmProductionIssueController` 10（CRUD/execute/FEFO 可用量/批量可用量/工单 BOM 带出领料行）、
//! `WmProductionRecptController` 7（CRUD/execute 完工入库）、`WmProductionRecptOrdinaryController` 1（普通原单执行，拒绝非空载荷）。
//! 关键语义对齐原版：生产发料支持工单物料需求绑定、多次部分领料（current_qty/issued_qty/short_qty/line_status）、
//! FEFO 跨批次扣减与 `PRODUCTION_ISSUE` 流水；生产入库按工单完成量/已审核报工推导本次待入库量，
//! 校验一工单唯一入库单、自动登记成品批次并过账 `PRODUCTION_IN` 流水、严格追踪产品要求经 MES 完工清单（本实现拒绝普通入口）。

use axum::body::Bytes;
use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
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

use super::util;
use super::wm_batch::register_batch;
use super::wm_master::{int_of, page_json, parse_ids, raw_value, txt, xlsx_response};

const ISSUE_COLS: &str = "i.issue_id, i.issue_code, i.wo_id, i.wo_no, i.warehouse_id, i.warehouse_code, i.warehouse_name, \
    i.issue_date, i.status, i.issue_type, i.issuer_id, i.issuer_name, i.total_qty, i.total_amount, i.remark, \
    i.attr1, i.attr2, i.attr3, i.attr4, i.create_time, i.update_time, \
    (SELECT COUNT(*)::int FROM wm_production_issue_line l WHERE l.issue_id = i.issue_id AND l.del_flag = '0') AS line_count";

const ISSUE_LINE_COLS: &str = "line_id, issue_id, warehouse_id, warehouse_code, warehouse_name, material_id, material_code, \
    material_name, material_spec, base_uom_id, base_uom_name, batch_id, batch_code, location_id, location_code, location_name, \
    quantity, bom_qty, loss_rate, required_qty, issued_qty, current_qty, short_qty, requirement_detail_id, line_status, \
    shortage_reason, unit_price, amount, remark, attr1, attr2, attr3, attr4";

const RECPT_COLS: &str = "r.recpt_id, r.recpt_code, r.wo_id, r.wo_no, r.material_id, r.material_code, r.material_name, r.material_spec, \
    r.quantity, r.warehouse_id, r.warehouse_code, r.warehouse_name, r.location_id, r.location_code, r.location_name, \
    r.recpt_date, r.status, r.batch_id, r.batch_code, r.stage_source_id, r.remark, r.create_time, r.update_time";

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProdQuery {
    pub lang: Option<String>,
    pub page: Option<i64>,
    #[serde(alias = "pageNum")]
    pub page_num: Option<i64>,
    pub page_size: Option<i64>,
    pub keyword: Option<String>,
    pub status: Option<String>,
    #[serde(alias = "issue_code")]
    pub issue_code: Option<String>,
    #[serde(alias = "recpt_code")]
    pub recpt_code: Option<String>,
    #[serde(alias = "wo_id")]
    pub wo_id: Option<i64>,
    #[serde(alias = "wo_no")]
    pub wo_no: Option<String>,
    #[serde(alias = "warehouse_id")]
    pub warehouse_id: Option<i64>,
    #[serde(alias = "material_id")]
    pub material_id: Option<i64>,
    #[serde(alias = "material_ids")]
    pub material_ids: Option<String>,
    #[serde(alias = "issue_type")]
    pub issue_type: Option<String>,
}

impl ProdQuery {
    fn paging(&self) -> (i64, i64) {
        let page = self.page.or(self.page_num).unwrap_or(1).max(1);
        let size = self.page_size.unwrap_or(10).clamp(1, 200);
        (page, size)
    }
}

fn clean(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

fn val_text(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() { None } else { Some(t.to_string()) }
        }
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    }
}

fn dec_micro(value: Option<&Value>) -> Option<i128> {
    val_text(value).and_then(|t| util::parse_scaled(&t, 6))
}

fn json_dec(value: Option<&Value>, key: &str) -> Option<i128> {
    dec_micro(raw_value(value.unwrap_or(&Value::Null), key))
}

fn num_or_none(input: Option<&Value>, key: &str) -> Option<String> {
    dec_micro(raw_value(input.unwrap_or(&Value::Null), key)).map(|v| util::format_scaled(v, 6))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn sha_hex(text: &str) -> String {
    hex(&crate::minio::sha256(text.as_bytes()))
}

fn pos(v: Option<i128>) -> bool {
    matches!(v, Some(x) if x > 0)
}

async fn material_row(conn: &mut PgConnection, tenant: &str, material_id: i64, loc: Locale) -> Result<Value, ApiError> {
    util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT m.material_id, m.material_code, m.material_name, m.material_spec, m.base_uom_id, \
            COALESCE(m.is_serial_manage, 0) AS is_serial_manage, COALESCE(m.is_batch_manage, 0) AS is_batch_manage, m.batch_rule_id, \
            COALESCE(m.standard_cost, 0) AS standard_cost, \
            (SELECT u.uom_name FROM bd_unit_of_measure u WHERE CAST(u.uom_id AS text) = CAST(m.base_uom_id AS text) AND u.tenant_id = m.tenant_id AND u.del_flag = '0' LIMIT 1) AS base_uom_name \
            FROM bd_material m WHERE m.material_id = CAST($1 AS bigint) AND m.tenant_id = $2 AND m.del_flag = '0' AND m.status = 1 LIMIT 1) t",
        &[util::opt(material_id), util::opt(tenant)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "wm.material_not_found"))
}

async fn warehouse_snap(conn: &mut PgConnection, tenant: &str, warehouse_id: i64, loc: Locale) -> Result<Value, ApiError> {
    util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT warehouse_id, warehouse_code, warehouse_name FROM wm_warehouse WHERE warehouse_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' AND COALESCE(status, 1) = 1 LIMIT 1) t",
        &[util::opt(warehouse_id), util::opt(tenant)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "wm.issue_invalid"))
}

async fn location_snap(conn: &mut PgConnection, tenant: &str, warehouse_id: i64, location_id: i64, loc: Locale) -> Result<Value, ApiError> {
    let row = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT l.location_id, l.location_code, l.location_name, l.area_id, a.area_code, a.area_name, l.warehouse_id \
            FROM wm_storage_location l LEFT JOIN wm_storage_area a ON a.area_id = l.area_id AND a.tenant_id = l.tenant_id AND a.del_flag = '0' \
            WHERE l.location_id = CAST($1 AS bigint) AND l.tenant_id = $2 AND l.del_flag = '0' AND l.enable_flag = 1 AND COALESCE(l.frozen_flag, 0) = 0) t",
        &[util::opt(location_id), util::opt(tenant)],
    )
    .await?;
    let Some(row) = row else { return Err(util::bad(loc, "wm.receive_location_invalid")); };
    if row.get("warehouse_id").and_then(Value::as_i64) != Some(warehouse_id) || row.get("area_id").map(Value::is_null).unwrap_or(true) {
        return Err(util::bad(loc, "wm.receive_location_invalid"));
    }
    Ok(row)
}

async fn batch_snap(conn: &mut PgConnection, tenant: &str, batch_id: i64, loc: Locale) -> Result<Value, ApiError> {
    util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT batch_id, batch_code, material_id, quantity, received_qty, issued_qty \n            FROM wm_batch WHERE batch_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' LIMIT 1) t",
        &[util::opt(batch_id), util::opt(tenant)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "wm.issue_invalid"))
}

async fn resolve_wo_requirement(
    conn: &mut PgConnection,
    tenant: &str,
    wo: &Value,
    locale: Locale,
) -> Result<Option<Value>, ApiError> {
    let wo_id = wo.get("wo_id").and_then(Value::as_i64).unwrap_or(0);
    let independent = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT requirement_id, material_id, plan_id FROM prd_material_requirement WHERE tenant_id = $1 AND issue_wo_id = CAST($2 AS bigint) AND del_flag = '0' LIMIT 1) t",
        &[util::opt(tenant), util::opt(wo_id)],
    )
    .await?;
    if let Some(req) = independent {
        return Ok(Some(req));
    }
    if wo.get("source_type").and_then(Value::as_str) != Some("MATERIAL_REQUIREMENT") {
        return Ok(None);
    }
    if wo.get("backflush_flag").and_then(Value::as_i64).unwrap_or(0) == 1 {
        return Err(util::bad(locale, "wm.issue_wo_invalid"));
    }
    let source_id = wo.get("source_id").and_then(Value::as_i64).unwrap_or(0);
    let plan_id = wo.get("plan_id").and_then(Value::as_i64).unwrap_or(0);
    let material_id = wo.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    if source_id <= 0 || plan_id <= 0 || material_id <= 0 {
        return Err(util::bad(locale, "wm.issue_wo_invalid"));
    }
    let plan_ok = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM prd_production_plan WHERE tenant_id = $1 AND plan_id = CAST($2 AS bigint) AND del_flag = '0'",
        &[util::opt(tenant), util::opt(plan_id)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    if plan_ok == "0" {
        return Err(util::bad(locale, "wm.issue_wo_invalid"));
    }
    let req = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT requirement_id, material_id, plan_id FROM prd_material_requirement \
            WHERE requirement_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' AND issue_wo_id IS NULL \
              AND CAST(plan_id AS text) = $3 AND CAST(material_id AS text) = $4 LIMIT 1) t",
        &[util::opt(source_id), util::opt(tenant), Some(plan_id.to_string()), Some(material_id.to_string())],
    )
    .await?
    .ok_or_else(|| util::bad(locale, "wm.issue_wo_invalid"))?;
    Ok(Some(req))
}

async fn lock_wo(conn: &mut PgConnection, tenant: &str, wo_id: i64, locale: Locale) -> Result<Value, ApiError> {
    util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT wo_id, wo_no, material_id, material_code, material_name, material_spec, planned_qty, completed_qty, scrap_qty, wo_status, backflush_flag, source_type, source_id, plan_id, unit_id, actual_end_date, quality_status \
            FROM prd_work_order WHERE wo_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(wo_id), util::opt(tenant)],
    )
    .await?
    .ok_or_else(|| util::bad(locale, "wm.issue_wo_invalid"))
}

pub(crate) async fn issue_full(conn: &mut PgConnection, tenant: &str, locale: Locale, issue_id: i64) -> Result<Value, ApiError> {
    let mut head = util::one(
        conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT {ISSUE_COLS} FROM wm_production_issue i WHERE i.issue_id = CAST($1 AS bigint) AND i.tenant_id = $2 AND i.del_flag = '0') t"),
        &[util::opt(issue_id), util::opt(tenant)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "bill.not_found"))?;
    let lines = util::rows(
        conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT {ISSUE_LINE_COLS} FROM wm_production_issue_line WHERE issue_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' ORDER BY line_id) t"),
        &[util::opt(issue_id), util::opt(tenant)],
    )
    .await?;
    head["lines"] = json!(lines);
    head["wmProductionIssueLineList"] = json!(lines);
    Ok(head)
}

pub(crate) async fn recalc_issue_totals(conn: &mut PgConnection, tenant: &str, issue_id: i64) -> Result<(), ApiError> {
    let lines = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT current_qty::text AS current_qty, issued_qty::text AS issued_qty, unit_price::text AS unit_price, amount::text AS amount FROM wm_production_issue_line WHERE issue_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
        &[util::opt(issue_id), util::opt(tenant)],
    )
    .await?;
    let mut total_qty: i128 = 0;
    let mut total_amount: i128 = 0;
    let mut amount_known = true;
    for line in &lines {
        let current = dec_micro(line.get("current_qty")).unwrap_or(0);
        let issued = dec_micro(line.get("issued_qty")).unwrap_or(0);
        let qty = if current > 0 { current } else { issued };
        total_qty += qty.max(0);
        if let Some(amount) = dec_micro(line.get("amount")) {
            total_amount += amount;
        } else if let Some(price) = dec_micro(line.get("unit_price")) {
            total_amount += (qty * price + 500_000) / 1_000_000;
        } else {
            amount_known = false;
        }
    }
    util::exec(
        conn,
        "UPDATE wm_production_issue SET total_qty = CAST($3 AS numeric), total_amount = CASE WHEN CAST($4 AS boolean) THEN CAST($5 AS numeric) ELSE NULL END, update_time = now() WHERE issue_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[
            util::opt(issue_id),
            util::opt(tenant),
            Some(util::format_scaled(total_qty, 6)),
            Some(if amount_known { "true" } else { "false" }.to_string()),
            Some(util::format_scaled(total_amount, 6)),
        ],
    )
    .await?;
    Ok(())
}

/// 规整一条领料行（新建/新增行）：完成物料、仓库、批次/库位、来源需求校验与默认值补齐。
async fn prepare_new_issue_line(
    conn: &mut PgConnection,
    tenant: &str,
    wo_opt: Option<&Value>,
    requirement: Option<&Value>,
    head: &Value,
    line: &Value,
    locale: Locale,
) -> Result<Value, ApiError> {
    let material_id = int_of(line, "material_id").ok_or_else(|| util::bad(locale, "wm.issue_invalid"))?;
    let mat = material_row(conn, tenant, material_id, locale).await?;
    if let Some(issued) = json_dec(Some(line), "issued_qty") {
        if issued != 0 {
            return Err(util::bad(locale, "wm.issue_invalid"));
        }
    }
    let req_detail_id = int_of(line, "requirement_detail_id");
    let (quantity, required_qty, short_qty, bom_qty, loss_rate);
    let mut base_uom_id = txt(line, "base_uom_id")
        .or_else(|| mat.get("base_uom_id").and_then(Value::as_i64).map(|v| v.to_string()))
        .unwrap_or_else(|| "26".to_string());
    let mut base_uom_name = txt(line, "base_uom_name")
        .or_else(|| mat.get("base_uom_name").and_then(Value::as_str).map(str::to_string))
        .or_else(|| base_uom_id.clone().into());
    let mut current_qty = json_dec(Some(line), "current_qty").unwrap_or(0);
    let mut material_code = mat.get("material_code").and_then(Value::as_str).map(str::to_string);
    let mut material_name = mat.get("material_name").and_then(Value::as_str).map(str::to_string);
    let mut material_spec = mat.get("material_spec").and_then(Value::as_str).map(str::to_string);

    if wo_opt.is_none() {
        if req_detail_id.is_some() {
            return Err(util::bad(locale, "wm.issue_wo_invalid"));
        }
        let qty = json_dec(Some(line), "quantity").or_else(|| if current_qty > 0 { Some(current_qty) } else { None })
            .ok_or_else(|| util::bad(locale, "wm.issue_line_required"))?;
        if qty <= 0 {
            return Err(util::bad(locale, "wm.issue_line_required"));
        }
        quantity = util::format_scaled(qty, 6);
        required_qty = json_dec(Some(line), "required_qty").map(|v| util::format_scaled(v, 6)).unwrap_or_else(|| quantity.clone());
        let req_micro = dec_micro(Some(&json!(required_qty.clone()))).unwrap_or(0);
        short_qty = json_dec(Some(line), "short_qty").map(|v| util::format_scaled(v, 6)).unwrap_or_else(|| util::format_scaled(req_micro, 6));
        if current_qty <= 0 {
            current_qty = qty;
        }
        bom_qty = num_or_none(Some(line), "bom_qty");
        loss_rate = num_or_none(Some(line), "loss_rate");
    } else {
        let detail_id = req_detail_id.ok_or_else(|| util::bad(locale, "wm.issue_wo_invalid"))?;
        let requirement = requirement.ok_or_else(|| util::bad(locale, "wm.issue_wo_invalid"))?;
        let req_id = requirement.get("requirement_id").and_then(Value::as_i64).unwrap_or(0);
        let detail = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT detail_id, material_id, material_code, material_name, material_spec, unit, bom_quantity, loss_rate, required_quantity, COALESCE(issued_quantity, 0) AS issued_quantity, COALESCE(backflush_flag, 0) AS backflush_flag FROM prd_material_requirement_detail WHERE detail_id = CAST($1 AS bigint) AND requirement_id = CAST($2 AS bigint) AND tenant_id = $3 AND del_flag = '0' FOR UPDATE) t",
            &[util::opt(detail_id), util::opt(req_id), util::opt(tenant)],
        )
        .await?
        .ok_or_else(|| util::bad(locale, "wm.issue_wo_invalid"))?;
        if detail.get("backflush_flag").and_then(Value::as_i64).unwrap_or(0) == 1
            || detail.get("material_id").and_then(Value::as_i64) != Some(material_id)
        {
            return Err(util::bad(locale, "wm.issue_wo_invalid"));
        }
        let detail_unit = detail.get("unit").and_then(Value::as_str).unwrap_or("").to_string();
        if !detail_unit.is_empty() && txt(line, "base_uom_id").is_some() && txt(line, "base_uom_id").as_deref() != Some(detail_unit.as_str()) {
            return Err(util::bad(locale, "wm.issue_wo_invalid"));
        }
        base_uom_id = detail_unit;
        base_uom_name = txt(line, "base_uom_name").or_else(|| mat.get("base_uom_name").and_then(Value::as_str).map(str::to_string)).or(Some(base_uom_id.clone()));
        material_code = detail.get("material_code").and_then(Value::as_str).map(str::to_string).or(material_code);
        material_name = detail.get("material_name").and_then(Value::as_str).map(str::to_string).or(material_name);
        material_spec = detail.get("material_spec").and_then(Value::as_str).map(str::to_string).or(material_spec);
        let required = dec_micro(detail.get("required_quantity")).unwrap_or(0);
        let issued = dec_micro(detail.get("issued_quantity")).unwrap_or(0);
        let remaining = (required - issued).max(0);
        if current_qty < 0 || current_qty > remaining {
            return Err(util::bad(locale, "wm.issue_line_required"));
        }
        quantity = util::format_scaled(remaining, 6);
        required_qty = quantity.clone();
        short_qty = quantity.clone();
        bom_qty = num_or_none(Some(&detail), "bom_quantity");
        loss_rate = num_or_none(Some(&detail), "loss_rate");
    }

    let wh_id = int_of(line, "warehouse_id").or_else(|| int_of(head, "warehouse_id"));
    let (wh_id_out, wh_code, wh_name) = if let Some(wid) = wh_id {
        let w = warehouse_snap(conn, tenant, wid, locale).await?;
        (
            Some(wid),
            w.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
            w.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
        )
    } else {
        (None, None, None)
    };
    let batch_id = int_of(line, "batch_id");
    let batch_code = if let Some(bid) = batch_id {
        let b = batch_snap(conn, tenant, bid, locale).await?;
        if b.get("material_id").and_then(Value::as_i64) != Some(material_id) {
            return Err(util::bad(locale, "wm.issue_invalid"));
        }
        b.get("batch_code").and_then(Value::as_str).map(str::to_string)
    } else {
        None
    };
    let location_id = int_of(line, "location_id");
    let (loc_code, loc_name) = if let Some(lid) = location_id {
        let wid = wh_id_out.ok_or_else(|| util::bad(locale, "wm.issue_invalid"))?;
        let l = location_snap(conn, tenant, wid, lid, locale).await?;
        (
            l.get("location_code").and_then(Value::as_str).map(str::to_string),
            l.get("location_name").and_then(Value::as_str).map(str::to_string),
        )
    } else {
        (None, None)
    };
    Ok(json!({
        "warehouse_id": wh_id_out,
        "warehouse_code": wh_code,
        "warehouse_name": wh_name,
        "material_id": material_id,
        "material_code": material_code,
        "material_name": material_name,
        "material_spec": material_spec,
        "base_uom_id": base_uom_id,
        "base_uom_name": base_uom_name,
        "batch_id": batch_id,
        "batch_code": batch_code,
        "location_id": location_id,
        "location_code": loc_code,
        "location_name": loc_name,
        "quantity": quantity,
        "bom_qty": bom_qty,
        "loss_rate": loss_rate,
        "required_qty": required_qty,
        "issued_qty": "0.000000",
        "current_qty": util::format_scaled(current_qty, 6),
        "short_qty": short_qty,
        "requirement_detail_id": req_detail_id,
        "line_status": "PENDING",
        "shortage_reason": Value::Null,
        "unit_price": num_or_none(Some(line), "unit_price"),
        "amount": num_or_none(Some(line), "amount"),
        "remark": txt(line, "remark"),
        "attr1": txt(line, "attr1"),
        "attr2": txt(line, "attr2"),
        "attr3": txt(line, "attr3"),
        "attr4": txt(line, "attr4"),
    }))
}

async fn insert_issue_line(conn: &mut PgConnection, tenant: &str, user_id: i64, issue_id: i64, line: &Value) -> Result<i64, ApiError> {
    let line_id = util::next_id(conn, "wm_production_issue_line", "line_id").await?;
    util::exec(
        conn,
        "INSERT INTO wm_production_issue_line (line_id, issue_id, warehouse_id, warehouse_code, warehouse_name, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, batch_id, batch_code, location_id, location_code, location_name, quantity, bom_qty, loss_rate, required_qty, issued_qty, current_qty, short_qty, requirement_detail_id, line_status, shortage_reason, unit_price, amount, remark, attr1, attr2, attr3, attr4, tenant_id, del_flag, create_by, create_time) \
         VALUES (CAST($1 AS bigint), CAST($2 AS bigint), CAST($3 AS bigint), $4, $5, CAST($6 AS bigint), $7, $8, $9, $10, $11, CAST($12 AS bigint), $13, CAST($14 AS bigint), $15, $16, CAST($17 AS numeric), CAST($18 AS numeric), CAST($19 AS numeric), CAST($20 AS numeric), CAST($21 AS numeric), CAST($22 AS numeric), CAST($23 AS numeric), CAST($24 AS bigint), $25, $26, CAST($27 AS numeric), CAST($28 AS numeric), $29, $30, $31, CAST($32 AS bigint), CAST($33 AS bigint), $34, '0', CAST($35 AS bigint), now())",
        &[
            util::opt(line_id),
            util::opt(issue_id),
            line.get("warehouse_id").and_then(Value::as_i64).map(|v| v.to_string()),
            line.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
            line.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
            line.get("material_id").and_then(Value::as_i64).map(|v| v.to_string()),
            line.get("material_code").and_then(Value::as_str).map(str::to_string),
            line.get("material_name").and_then(Value::as_str).map(str::to_string),
            line.get("material_spec").and_then(Value::as_str).map(str::to_string),
            line.get("base_uom_id").and_then(Value::as_str).map(str::to_string),
            line.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
            line.get("batch_id").and_then(Value::as_i64).map(|v| v.to_string()),
            line.get("batch_code").and_then(Value::as_str).map(str::to_string),
            line.get("location_id").and_then(Value::as_i64).map(|v| v.to_string()),
            line.get("location_code").and_then(Value::as_str).map(str::to_string),
            line.get("location_name").and_then(Value::as_str).map(str::to_string),
            line.get("quantity").and_then(Value::as_str).map(str::to_string),
            line.get("bom_qty").and_then(Value::as_str).map(str::to_string),
            line.get("loss_rate").and_then(Value::as_str).map(str::to_string),
            line.get("required_qty").and_then(Value::as_str).map(str::to_string),
            Some("0".to_string()),
            line.get("current_qty").and_then(Value::as_str).map(str::to_string),
            line.get("short_qty").and_then(Value::as_str).map(str::to_string),
            line.get("requirement_detail_id").and_then(Value::as_i64).map(|v| v.to_string()),
            line.get("line_status").and_then(Value::as_str).map(str::to_string),
            line.get("shortage_reason").and_then(Value::as_str).map(str::to_string),
            line.get("unit_price").and_then(Value::as_str).map(str::to_string),
            line.get("amount").and_then(Value::as_str).map(str::to_string),
            line.get("remark").and_then(Value::as_str).map(str::to_string),
            line.get("attr1").and_then(Value::as_str).map(str::to_string),
            line.get("attr2").and_then(Value::as_str).map(str::to_string),
            line.get("attr3").and_then(Value::as_str).map(str::to_string),
            line.get("attr4").and_then(Value::as_str).map(str::to_string),
            util::opt(tenant),
            util::opt(user_id),
        ],
    )
    .await?;
    Ok(line_id)
}

fn lines_of(body: &Value) -> Option<Vec<Value>> {
    for key in ["wm_production_issue_line_list", "lines", "wmProductionIssueLineList"] {
        if let Some(v) = raw_value(body, key) {
            if let Some(arr) = v.as_array() {
                return Some(arr.clone());
            }
        }
    }
    None
}

// ==================== 生产发料接口 ====================

pub async fn prodissue_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<ProdQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let kw = q.keyword.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let st = q.status.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let issue_code = q.issue_code.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let issue_type = q.issue_type.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let filter = "i.del_flag = '0' AND i.tenant_id = $1 \
        AND (CAST($2 AS text) IS NULL OR i.issue_code ILIKE '%' || $2 || '%' OR COALESCE(i.wo_no, '') ILIKE '%' || $2 || '%' OR COALESCE(i.warehouse_name, '') ILIKE '%' || $2 || '%' OR COALESCE(i.issuer_name, '') ILIKE '%' || $2 || '%' OR COALESCE(i.remark, '') ILIKE '%' || $2 || '%') \
        AND (CAST($3 AS text) IS NULL OR i.status = $3) \
        AND (CAST($4 AS text) IS NULL OR i.issue_code = $4) \
        AND (CAST($5 AS text) IS NULL OR i.issue_type = $5) \
        AND (CAST($6 AS bigint) IS NULL OR i.wo_id = CAST($6 AS bigint)) \
        AND (CAST($7 AS bigint) IS NULL OR i.warehouse_id = CAST($7 AS bigint))";
    let base_binds = vec![
        util::opt(&auth.tenant_id),
        kw,
        st,
        issue_code,
        issue_type,
        q.wo_id.map(|v| v.to_string()),
        q.warehouse_id.map(|v| v.to_string()),
    ];
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(&mut conn, &format!("SELECT COUNT(*)::text FROM wm_production_issue i WHERE {filter}"), &base_binds)
        .await?
        .unwrap_or_else(|| "0".to_string())
        .parse::<i64>()
        .unwrap_or(0);
    let mut binds = base_binds;
    binds.push(util::opt(size));
    binds.push(util::opt((page - 1) * size));
    let items = util::rows(
        &mut conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT {ISSUE_COLS} FROM wm_production_issue i WHERE {filter} ORDER BY i.create_time DESC, i.issue_id DESC LIMIT CAST($8 AS bigint) OFFSET CAST($9 AS bigint)) t"),
        &binds,
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn prodissue_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<ProdQuery>,
) -> Result<Response, ApiError> {
    let kw = q.keyword.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let st = q.status.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT {ISSUE_COLS} FROM wm_production_issue i WHERE i.del_flag = '0' AND i.tenant_id = $1 AND (CAST($2 AS text) IS NULL OR i.issue_code ILIKE '%' || $2 || '%' OR COALESCE(i.wo_no, '') ILIKE '%' || $2 || '%' OR COALESCE(i.warehouse_name, '') ILIKE '%' || $2 || '%' OR COALESCE(i.issuer_name, '') ILIKE '%' || $2 || '%' OR COALESCE(i.remark, '') ILIKE '%' || $2 || '%') AND (CAST($3 AS text) IS NULL OR i.status = $3) ORDER BY i.create_time DESC, i.issue_id DESC LIMIT 5000) t"),
        &[util::opt(&auth.tenant_id), kw, st],
    )
    .await?;
    let cols = [
        ("issue_code", "issue_code"), ("wo_no", "wo_no"), ("warehouse_name", "warehouse_name"),
        ("issue_date", "issue_date"), ("status", "status"), ("issue_type", "issue_type"),
        ("issuer_name", "issuer_name"), ("total_qty", "total_qty"), ("total_amount", "total_amount"),
        ("line_count", "line_count"), ("remark", "remark"),
    ];
    xlsx_response(&rows, &cols, "production_issues", "production-issues.xlsx").await
}

pub async fn prodissue_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ProdQuery>,
    Path(issue_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    Ok(Json(ApiEnvelope::ok(issue_full(&mut conn, &auth.tenant_id, loc, issue_id).await?)))
}

pub async fn prodissue_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ProdQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    if int_of(&body, "issue_id").is_some() || int_of(&body, "issueId").is_some() {
        return Err(util::bad(loc, "wm.issue_invalid"));
    }
    if let Some(st) = txt(&body, "status") {
        if st != "CREATED" && st != "DRAFT" {
            return Err(util::bad(loc, "wm.issue_invalid"));
        }
    }
    let issue_type = txt(&body, "issue_type").unwrap_or_else(|| "NORMAL".to_string());
    if issue_type == "SUPPLEMENT" {
        return Err(util::bad(loc, "wm.issue_invalid"));
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let wo_id = int_of(&body, "wo_id");
    let wo = match wo_id {
        Some(id) => Some(lock_wo(conn, &auth.tenant_id, id, loc).await.map_err(|_| util::bad(loc, "wm.issue_wo_invalid"))?),
        None => None,
    };
    let requirement = match wo.as_ref() {
        Some(wo) => resolve_wo_requirement(conn, &auth.tenant_id, wo, loc).await?,
        None => None,
    };
    if wo.is_some() && requirement.is_none() && wo.as_ref().and_then(|w| w.get("source_type").and_then(Value::as_str)) != Some("MATERIAL_REQUIREMENT") {
        // 允许没有 MRP 来源的历史手工工单（原版手工入口）；仅在存在 requirement_detail_id 时拒绝
    }
    let (today, _y, _m, _d) = today_text(conn, loc).await?;
    let issue_date = util::resolve_date(loc, txt(&body, "issue_date").as_deref()).unwrap_or(today.clone());
    let issue_code = match txt(&body, "issue_code") {
        Some(code) => code,
        None => {
            let prefix = format!("PI{}", today.replace('-', ""));
            util::next_doc_no(conn, "wm_production_issue", "issue_code", &prefix).await?
        }
    };
    let warehouse_id = int_of(&body, "warehouse_id");
    let (wh_code, wh_name) = if let Some(wid) = warehouse_id {
        let w = warehouse_snap(conn, &auth.tenant_id, wid, loc).await?;
        (
            w.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
            w.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
        )
    } else {
        (txt(&body, "warehouse_code"), txt(&body, "warehouse_name"))
    };
    let issue_id = util::next_id(conn, "wm_production_issue", "issue_id").await?;
    let issuer_id = int_of(&body, "issuer_id").unwrap_or(auth.user_id);
    let issuer_name = txt(&body, "issuer_name").unwrap_or_else(|| auth.user_name.clone());
    let wo_no = txt(&body, "wo_no")
        .or_else(|| wo.as_ref().and_then(|w| w.get("wo_no").and_then(Value::as_str).map(str::to_string)));
    util::exec(
        conn,
        "INSERT INTO wm_production_issue (issue_id, issue_code, wo_id, wo_no, warehouse_id, warehouse_code, warehouse_name, issue_date, status, issue_type, issuer_id, issuer_name, total_qty, total_amount, remark, attr1, attr2, attr3, attr4, tenant_id, del_flag, create_by, create_time) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, CAST($5 AS bigint), $6, $7, CAST($8 AS date)::timestamptz, 'CREATED', $9, CAST($10 AS bigint), $11, NULL, NULL, $12, $13, $14, CAST($15 AS bigint), CAST($16 AS bigint), $17, '0', CAST($18 AS bigint), now())",
        &[
            util::opt(issue_id), Some(issue_code.clone()), wo_id.map(|v| v.to_string()), wo_no,
            warehouse_id.map(|v| v.to_string()), wh_code, wh_name, Some(issue_date),
            Some(issue_type), util::opt(issuer_id), Some(issuer_name), txt(&body, "remark"),
            txt(&body, "attr1"), txt(&body, "attr2"), txt(&body, "attr3"), txt(&body, "attr4"),
            util::opt(&auth.tenant_id), util::opt(auth.user_id),
        ],
    )
    .await?;
    let head = json!({"warehouse_id": warehouse_id});
    if let Some(lines) = lines_of(&body) {
        for line in &lines {
            if !line.is_object() {
                return Err(util::bad(loc, "wm.issue_invalid"));
            }
            let prepared = prepare_new_issue_line(conn, &auth.tenant_id, wo.as_ref(), requirement.as_ref(), &head, line, loc).await?;
            insert_issue_line(conn, &auth.tenant_id, auth.user_id, issue_id, &prepared).await?;
        }
    }
    recalc_issue_totals(conn, &auth.tenant_id, issue_id).await?;
    let result = issue_full(conn, &auth.tenant_id, loc, issue_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn prodissue_update(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ProdQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let issue_id = int_of(&body, "issue_id").ok_or_else(|| util::bad(loc, "wm.issue_invalid"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let current = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT issue_id, issue_code, wo_id, wo_no, warehouse_id, warehouse_code, warehouse_name, issue_date, status, issue_type, issuer_id, issuer_name FROM wm_production_issue WHERE issue_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(issue_id), util::opt(&auth.tenant_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    let status = current.get("status").and_then(Value::as_str).unwrap_or("");
    if status != "CREATED" && status != "PARTIAL" {
        return Err(util::bad(loc, "wm.prod_issue_locked"));
    }
    if let Some(given) = txt(&body, "status") {
        if given != status {
            return Err(util::bad(loc, "wm.prod_issue_locked"));
        }
    }
    if let Some(given) = txt(&body, "issue_code") {
        if Some(given.as_str()) != current.get("issue_code").and_then(Value::as_str) {
            return Err(util::bad(loc, "wm.prod_issue_locked"));
        }
    }
    if let Some(given_wo) = int_of(&body, "wo_id") {
        if current.get("wo_id").and_then(Value::as_i64) != Some(given_wo) {
            return Err(util::bad(loc, "wm.prod_issue_locked"));
        }
    }
    if current.get("issue_type").and_then(Value::as_str) == Some("SUPPLEMENT") {
        return Err(util::bad(loc, "wm.prod_issue_locked"));
    }
    let wo_id = current.get("wo_id").and_then(Value::as_i64);
    let wo = match wo_id {
        Some(id) => Some(lock_wo(conn, &auth.tenant_id, id, loc).await.map_err(|_| util::bad(loc, "wm.issue_wo_invalid"))?),
        None => None,
    };
    let requirement = match wo.as_ref() {
        Some(wo) => resolve_wo_requirement(conn, &auth.tenant_id, wo, loc).await?,
        None => None,
    };
    let head_wh_id = int_of(&body, "warehouse_id").or_else(|| current.get("warehouse_id").and_then(Value::as_i64));
    let head = json!({"warehouse_id": head_wh_id});

    let existing = util::rows(
        conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT {ISSUE_LINE_COLS} FROM wm_production_issue_line WHERE issue_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' ORDER BY line_id FOR UPDATE) t"),
        &[util::opt(issue_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    if let Some(lines) = lines_of(&body) {
        let mut existing_map = std::collections::HashMap::new();
        for row in &existing {
            if let Some(lid) = row.get("line_id").and_then(Value::as_i64) {
                existing_map.insert(lid, row.clone());
            }
        }
        let mut keep_ids: Vec<i64> = Vec::new();
        for line in &lines {
            if !line.is_object() {
                return Err(util::bad(loc, "wm.issue_invalid"));
            }
            if let Some(lid) = int_of(line, "line_id") {
                let Some(db) = existing_map.get(&lid) else {
                    return Err(util::bad(loc, "wm.issue_invalid"));
                };
                if keep_ids.contains(&lid) {
                    return Err(util::bad(loc, "wm.issue_invalid"));
                }
                if let Some(mid) = int_of(line, "material_id") {
                    if db.get("material_id").and_then(Value::as_i64) != Some(mid) {
                        return Err(util::bad(loc, "wm.prod_issue_locked"));
                    }
                }
                if let Some(unit) = txt(line, "base_uom_id") {
                    if db.get("base_uom_id").and_then(Value::as_str) != Some(unit.as_str()) {
                        return Err(util::bad(loc, "wm.prod_issue_locked"));
                    }
                }
                if let Some(rd) = int_of(line, "requirement_detail_id") {
                    if db.get("requirement_detail_id").and_then(Value::as_i64) != Some(rd) {
                        return Err(util::bad(loc, "wm.prod_issue_locked"));
                    }
                }
                keep_ids.push(lid);
                // 更新可编辑字段（保留后端已领/欠领/状态/需求来源）
                let wh_id = int_of(line, "warehouse_id").or_else(|| db.get("warehouse_id").and_then(Value::as_i64));
                let (wh_code, wh_name) = if let Some(wid) = wh_id {
                    let w = warehouse_snap(conn, &auth.tenant_id, wid, loc).await?;
                    (
                        w.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
                        w.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
                    )
                } else {
                    (None, None)
                };
                let batch_id = if raw_value(line, "batch_id").is_some() {
                    int_of(line, "batch_id")
                } else {
                    db.get("batch_id").and_then(Value::as_i64)
                };
                let batch_code = if let Some(bid) = batch_id {
                    let b = batch_snap(conn, &auth.tenant_id, bid, loc).await?;
                    if b.get("material_id").and_then(Value::as_i64) != db.get("material_id").and_then(Value::as_i64) {
                        return Err(util::bad(loc, "wm.issue_invalid"));
                    }
                    b.get("batch_code").and_then(Value::as_str).map(str::to_string)
                } else {
                    None
                };
                let location_id = if raw_value(line, "location_id").is_some() {
                    int_of(line, "location_id")
                } else {
                    db.get("location_id").and_then(Value::as_i64)
                };
                let (loc_code, loc_name) = if let Some(lid) = location_id {
                    let wid = wh_id.ok_or_else(|| util::bad(loc, "wm.issue_invalid"))?;
                    let l = location_snap(conn, &auth.tenant_id, wid, lid, loc).await?;
                    (
                        l.get("location_code").and_then(Value::as_str).map(str::to_string),
                        l.get("location_name").and_then(Value::as_str).map(str::to_string),
                    )
                } else {
                    (None, None)
                };
                let quantity = if raw_value(line, "quantity").is_some() {
                    num_or_none(Some(line), "quantity")
                } else {
                    db.get("quantity").and_then(Value::as_str).map(str::to_string)
                };
                let current_qty = if raw_value(line, "current_qty").is_some() {
                    num_or_none(Some(line), "current_qty")
                } else {
                    db.get("current_qty").and_then(Value::as_str).map(str::to_string)
                };
                let unit_price = if raw_value(line, "unit_price").is_some() {
                    num_or_none(Some(line), "unit_price")
                } else {
                    db.get("unit_price").and_then(Value::as_str).map(str::to_string)
                };
                let amount = if raw_value(line, "amount").is_some() {
                    num_or_none(Some(line), "amount")
                } else {
                    db.get("amount").and_then(Value::as_str).map(str::to_string)
                };
                util::exec(
                    conn,
                    "UPDATE wm_production_issue_line SET warehouse_id = CAST($3 AS bigint), warehouse_code = $4, warehouse_name = $5, batch_id = CAST($6 AS bigint), batch_code = $7, location_id = CAST($8 AS bigint), location_code = $9, location_name = $10, quantity = COALESCE(CAST($11 AS numeric), quantity), current_qty = COALESCE(CAST($12 AS numeric), current_qty), unit_price = CAST($13 AS numeric), amount = CAST($14 AS numeric), remark = COALESCE($15, remark), update_by = CAST($16 AS bigint), update_time = now() WHERE line_id = CAST($1 AS bigint) AND issue_id = CAST($2 AS bigint) AND tenant_id = $17 AND del_flag = '0'",
                    &[
                        util::opt(lid), util::opt(issue_id), wh_id.map(|v| v.to_string()), wh_code, wh_name,
                        batch_id.map(|v| v.to_string()), batch_code, location_id.map(|v| v.to_string()), loc_code, loc_name,
                        quantity, current_qty, unit_price, amount, txt(line, "remark"), util::opt(auth.user_id), util::opt(&auth.tenant_id),
                    ],
                )
                .await?;
            } else {
                if let Some(issued) = json_dec(Some(line), "issued_qty") {
                    if issued != 0 {
                        return Err(util::bad(loc, "wm.issue_invalid"));
                    }
                }
                let prepared = prepare_new_issue_line(conn, &auth.tenant_id, wo.as_ref(), requirement.as_ref(), &head, line, loc).await?;
                let new_id = insert_issue_line(conn, &auth.tenant_id, auth.user_id, issue_id, &prepared).await?;
                keep_ids.push(new_id);
            }
        }
        for row in &existing {
            let lid = row.get("line_id").and_then(Value::as_i64).unwrap_or(0);
            if keep_ids.contains(&lid) {
                continue;
            }
            let issued = dec_micro(row.get("issued_qty")).unwrap_or(0);
            if issued > 0 {
                return Err(util::bad(loc, "wm.prod_issue_locked"));
            }
            util::exec(
                conn,
                "UPDATE wm_production_issue_line SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() WHERE line_id = CAST($1 AS bigint) AND issue_id = CAST($2 AS bigint) AND tenant_id = $4",
                &[util::opt(lid), util::opt(issue_id), util::opt(auth.user_id), util::opt(&auth.tenant_id)],
            )
            .await?;
        }
    }
    // 头部可编辑字段
    let new_wh_id = int_of(&body, "warehouse_id").or_else(|| current.get("warehouse_id").and_then(Value::as_i64));
    let (new_wh_code, new_wh_name) = if raw_value(&body, "warehouse_id").is_some() {
        if let Some(wid) = new_wh_id {
            let w = warehouse_snap(conn, &auth.tenant_id, wid, loc).await?;
            (
                w.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
                w.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
            )
        } else {
            (None, None)
        }
    } else {
        (
            current.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
            current.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
        )
    };
    let issue_date = if raw_value(&body, "issue_date").is_some() {
        Some(util::resolve_date(loc, txt(&body, "issue_date").as_deref())?)
    } else {
        current.get("issue_date").and_then(Value::as_str).map(|v| v.chars().take(10).collect::<String>())
    };
    let issuer_id = int_of(&body, "issuer_id").or_else(|| current.get("issuer_id").and_then(Value::as_i64));
    let issuer_name = txt(&body, "issuer_name").or_else(|| current.get("issuer_name").and_then(Value::as_str).map(str::to_string));
    let remark = if raw_value(&body, "remark").is_some() { txt(&body, "remark") } else { None };
    util::exec(
        conn,
        "UPDATE wm_production_issue SET warehouse_id = CAST($3 AS bigint), warehouse_code = $4, warehouse_name = $5, issue_date = COALESCE(CAST($6 AS date)::timestamptz, issue_date), issuer_id = CAST($7 AS bigint), issuer_name = COALESCE($8, issuer_name), remark = CASE WHEN CAST($9 AS boolean) THEN $10 ELSE remark END, attr1 = COALESCE($11, attr1), attr2 = COALESCE($12, attr2), update_by = CAST($13 AS bigint), update_time = now() WHERE issue_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[
            util::opt(issue_id), util::opt(&auth.tenant_id), new_wh_id.map(|v| v.to_string()), new_wh_code, new_wh_name,
            issue_date, issuer_id.map(|v| v.to_string()), issuer_name,
            Some(if raw_value(&body, "remark").is_some() { "true" } else { "false" }.to_string()),
            remark.or(Some(String::new())), txt(&body, "attr1"), txt(&body, "attr2"), util::opt(auth.user_id),
        ],
    )
    .await?;
    recalc_issue_totals(conn, &auth.tenant_id, issue_id).await?;
    let result = issue_full(conn, &auth.tenant_id, loc, issue_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn prodissue_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ProdQuery>,
    Path(ids): Path<String>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let issue_ids = parse_ids(&ids, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    for id in &issue_ids {
        let current = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT issue_id, status, issue_type FROM wm_production_issue WHERE issue_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
            &[util::opt(*id), util::opt(&auth.tenant_id)],
        )
        .await?
        .ok_or_else(|| util::bad(loc, "wm.prod_issue_locked"))?;
        if current.get("status").and_then(Value::as_str) != Some("CREATED") {
            return Err(util::bad(loc, "wm.prod_issue_locked"));
        }
        if current.get("issue_type").and_then(Value::as_str) == Some("SUPPLEMENT") {
            return Err(util::bad(loc, "wm.prod_issue_locked"));
        }
        let issued = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM wm_production_issue_line WHERE issue_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' AND COALESCE(issued_qty, 0) > 0",
            &[util::opt(*id), util::opt(&auth.tenant_id)],
        )
        .await?
        .unwrap_or_else(|| "0".to_string());
        if issued != "0" {
            return Err(util::bad(loc, "wm.prod_issue_locked"));
        }
        util::exec(
            conn,
            "UPDATE wm_production_issue SET status = 'DELETING' WHERE issue_id = CAST($1 AS bigint) AND tenant_id = $2 AND status = 'CREATED'",
            &[util::opt(*id), util::opt(&auth.tenant_id)],
        )
        .await?;
        util::exec(
            conn,
            "UPDATE wm_production_issue_line SET del_flag = '1', update_by = CAST($2 AS bigint), update_time = now() WHERE issue_id = CAST($1 AS bigint) AND tenant_id = $3",
            &[util::opt(*id), util::opt(auth.user_id), util::opt(&auth.tenant_id)],
        )
        .await?;
        util::exec(
            conn,
            "UPDATE wm_production_issue SET del_flag = '1', update_by = CAST($2 AS bigint), update_time = now() WHERE issue_id = CAST($1 AS bigint) AND tenant_id = $3",
            &[util::opt(*id), util::opt(auth.user_id), util::opt(&auth.tenant_id)],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": issue_ids.len()}))))
}

pub async fn prodissue_execute(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ProdQuery>,
    Path(issue_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let result = execute_issue_core(&mut tx, &auth.tenant_id, auth.user_id, issue_id, None, loc).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

/// 生产发料执行核心（PC 整单执行与 PDA 指定行共用；事务由调用方提交/回滚）。
pub(crate) async fn execute_issue_core(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    issue_id: i64,
    only_line: Option<i64>,
    loc: Locale,
) -> Result<Value, ApiError> {
    let issue = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT issue_id, issue_code, wo_id, wo_no, warehouse_id, warehouse_code, warehouse_name, status, issue_type FROM wm_production_issue WHERE issue_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(issue_id), util::opt(tenant)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    let status = issue.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    if status == "COMPLETED" || status == "EXECUTED" || status == "EXECUTING" || status == "DELETING" {
        return Err(util::bad(loc, "wm.prod_issue_locked"));
    }
    if status != "CREATED" && status != "PARTIAL" {
        return Err(util::bad(loc, "wm.prod_issue_locked"));
    }
    let claimed = util::exec(
        conn,
        "UPDATE wm_production_issue SET status = 'EXECUTING', update_time = now() WHERE issue_id = CAST($1 AS bigint) AND tenant_id = $2 AND status IN ('CREATED', 'PARTIAL')",
        &[util::opt(issue_id), util::opt(tenant)],
    )
    .await?;
    if claimed != 1 {
        return Err(util::bad(loc, "wm.prod_issue_locked"));
    }
    let all_lines = util::rows(
        conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT {ISSUE_LINE_COLS} FROM wm_production_issue_line WHERE issue_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' ORDER BY line_id FOR UPDATE) t"),
        &[util::opt(issue_id), util::opt(tenant)],
    )
    .await?;
    if all_lines.is_empty() {
        return Err(util::bad(loc, "wm.issue_line_required"));
    }
    let lines: Vec<Value> = match only_line {
        Some(lid) => all_lines.into_iter().filter(|l| l.get("line_id").and_then(Value::as_i64) == Some(lid)).collect(),
        None => all_lines,
    };
    if lines.is_empty() {
        return Err(util::bad(loc, "wm.issue_line_required"));
    }
    let wo = match issue.get("wo_id").and_then(Value::as_i64) {
        Some(wid) => Some(lock_wo(conn, tenant, wid, loc).await.map_err(|_| util::bad(loc, "wm.issue_wo_invalid"))?),
        None => None,
    };
    let requirement = match wo.as_ref() {
        Some(wo) => resolve_wo_requirement(conn, tenant, wo, loc).await?,
        None => None,
    };
    let mut has_pick = false;
    let mut detail_usage: std::collections::HashMap<i64, (i128, i64)> = std::collections::HashMap::new();
    let (today_date, _y, _m, _d) = today_text(conn, loc).await?;
    let _ = today_date;
    for line in &lines {
        let current_qty = dec_micro(line.get("current_qty")).unwrap_or(0);
        let required_qty = dec_micro(line.get("required_qty")).unwrap_or(0);
        let issued_qty = dec_micro(line.get("issued_qty")).unwrap_or(0);
        if current_qty <= 0 {
            continue;
        }
        has_pick = true;
        let short = if let Some(s) = dec_micro(line.get("short_qty")) {
            s
        } else if required_qty > 0 {
            (required_qty - issued_qty).max(0)
        } else {
            current_qty
        };
        let allowed = short.max(0);
        if dec_micro(line.get("short_qty")).is_some() && current_qty > allowed {
            return Err(util::bad(loc, "wm.issue_invalid"));
        }
        let line_id = line.get("line_id").and_then(Value::as_i64).unwrap_or(0);
        let material_id = line.get("material_id").and_then(Value::as_i64).unwrap_or(0);
        let material_name = line.get("material_name").and_then(Value::as_str).unwrap_or("").to_string();
        let base_uom_id = line.get("base_uom_id").and_then(Value::as_str).unwrap_or("").to_string();
        if let Some(detail_id) = line.get("requirement_detail_id").and_then(Value::as_i64) {
            let req = requirement.as_ref().ok_or_else(|| util::bad(loc, "wm.issue_wo_invalid"))?;
            let req_id = req.get("requirement_id").and_then(Value::as_i64).unwrap_or(0);
            let detail = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT detail_id, material_id, unit, COALESCE(backflush_flag, 0) AS backflush_flag, required_quantity::text AS required_quantity, COALESCE(issued_quantity, 0)::text AS issued_quantity FROM prd_material_requirement_detail WHERE detail_id = CAST($1 AS bigint) AND requirement_id = CAST($2 AS bigint) AND tenant_id = $3 AND del_flag = '0' FOR UPDATE) t",
                &[util::opt(detail_id), util::opt(req_id), util::opt(tenant)],
            )
            .await?
            .ok_or_else(|| util::bad(loc, "wm.issue_wo_invalid"))?;
            if detail.get("material_id").and_then(Value::as_i64) != Some(material_id)
                || detail.get("unit").and_then(Value::as_str).unwrap_or("") != base_uom_id
                || detail.get("backflush_flag").and_then(Value::as_i64).unwrap_or(0) == 1
            {
                return Err(util::bad(loc, "wm.issue_wo_invalid"));
            }
            let required = dec_micro(detail.get("required_quantity")).unwrap_or(0);
            let issued = dec_micro(detail.get("issued_quantity")).unwrap_or(0);
            let remaining = (required - issued).max(0);
            let entry = detail_usage.entry(detail_id).or_insert((0, req_id));
            entry.0 += current_qty;
            if entry.0 > remaining {
                return Err(util::bad(loc, "wm.issue_wo_invalid"));
            }
        }
        let wh_id = line
            .get("warehouse_id")
            .and_then(Value::as_i64)
            .or_else(|| issue.get("warehouse_id").and_then(Value::as_i64))
            .ok_or_else(|| util::bad(loc, "wm.issue_invalid"))?;
        let wh = warehouse_snap(conn, tenant, wh_id, loc).await.map_err(|_| util::bad(loc, "wm.issue_invalid"))?;
        let wh_code = wh.get("warehouse_code").and_then(Value::as_str).map(str::to_string);
        let wh_name = wh.get("warehouse_name").and_then(Value::as_str).map(str::to_string);
        let batch_id = line.get("batch_id").and_then(Value::as_i64);
        let location_id = line.get("location_id").and_then(Value::as_i64);
        let stocks = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT s.stock_id, s.material_id, s.material_code, s.material_name, s.material_spec, s.base_uom_id, s.base_uom_name, s.batch_id, s.batch_code, s.warehouse_id, s.warehouse_code, s.warehouse_name, s.area_id, s.area_code, s.area_name, s.location_id, s.location_code, s.location_name, s.stock_quantity::text AS stock_quantity, COALESCE(s.reserved_quantity, 0)::text AS reserved_quantity, COALESCE(s.unit_cost, 0)::text AS unit_cost, COALESCE(s.version, 0) AS version, s.expire_date::text AS expire_date \
                FROM wm_material_stock s LEFT JOIN wm_batch b ON b.batch_id = s.batch_id AND b.tenant_id = s.tenant_id AND b.del_flag = '0' \
                WHERE s.tenant_id = $1 AND s.material_id = CAST($2 AS bigint) AND s.warehouse_id = CAST($3 AS bigint) AND s.del_flag = '0' AND COALESCE(s.frozen_flag, 0) = 0 \
                  AND COALESCE(s.reserved_quantity, 0) >= 0 AND s.stock_quantity - COALESCE(s.reserved_quantity, 0) > 0 \
                  AND (s.expire_date IS NULL OR s.expire_date >= CURRENT_DATE) \
                  AND (s.batch_id IS NULL OR (b.batch_id IS NOT NULL AND b.status = 'ACTIVE' AND b.material_id = s.material_id)) \
                  AND (CAST($4 AS bigint) IS NULL OR s.batch_id = CAST($4 AS bigint)) \
                  AND (CAST($5 AS bigint) IS NULL OR s.location_id = CAST($5 AS bigint)) \
                ORDER BY s.expire_date IS NULL ASC, s.expire_date ASC, s.recpt_date ASC, s.stock_id ASC LIMIT 500) t",
            &[util::opt(tenant), util::opt(material_id), util::opt(wh_id), batch_id.map(|v| v.to_string()), location_id.map(|v| v.to_string())],
        )
        .await?;
        let mut remaining = current_qty;
        for stock in &stocks {
            if remaining <= 0 {
                break;
            }
            let stock_qty = dec_micro(stock.get("stock_quantity")).unwrap_or(0);
            let reserved = dec_micro(stock.get("reserved_quantity")).unwrap_or(0);
            let available = (stock_qty - reserved).max(0);
            if available <= 0 {
                continue;
            }
            let take = available.min(remaining);
            let take_text = util::format_scaled(take, 6);
            let stock_id = stock.get("stock_id").and_then(Value::as_i64).unwrap_or(0);
            let version = stock.get("version").and_then(Value::as_i64).unwrap_or(0);
            let updated = util::exec(
                conn,
                "UPDATE wm_material_stock SET stock_quantity = stock_quantity - CAST($2 AS numeric), total_cost = GREATEST(COALESCE(total_cost, 0) - COALESCE(unit_cost, 0) * CAST($2 AS numeric), 0), version = COALESCE(version, 0) + 1, update_time = now() \
                 WHERE stock_id = CAST($1 AS bigint) AND del_flag = '0' AND COALESCE(frozen_flag, 0) = 0 AND COALESCE(reserved_quantity, 0) >= 0 \
                   AND stock_quantity - COALESCE(reserved_quantity, 0) >= CAST($2 AS numeric) \
                   AND COALESCE(version, 0) = CAST($3 AS integer) \
                   AND (expire_date IS NULL OR expire_date >= CURRENT_DATE) \
                   AND (batch_id IS NULL OR EXISTS (SELECT 1 FROM wm_batch b WHERE b.batch_id = wm_material_stock.batch_id AND b.tenant_id = wm_material_stock.tenant_id AND b.material_id = wm_material_stock.material_id AND b.del_flag = '0' AND b.status = 'ACTIVE'))",
                &[util::opt(stock_id), Some(take_text.clone()), util::opt(version)],
            )
            .await?;
            if updated != 1 {
                return Err(util::bad(loc, "wm.issue_stock_shortage"));
            }
            let stock_batch = stock.get("batch_id").and_then(Value::as_i64);
            if let Some(bid) = stock_batch {
                let batch_updated = util::exec(
                    conn,
                    "UPDATE wm_batch SET issued_qty = COALESCE(issued_qty, 0) + CAST($2 AS numeric), update_time = now() WHERE batch_id = CAST($1 AS bigint) AND tenant_id = $3 AND material_id = CAST($4 AS bigint) AND del_flag = '0' AND status = 'ACTIVE' AND COALESCE(issued_qty, 0) + CAST($2 AS numeric) <= COALESCE(quantity, 0)",
                    &[util::opt(bid), Some(take_text.clone()), util::opt(tenant), util::opt(material_id)],
                )
                .await?;
                if batch_updated != 1 {
                    return Err(util::bad(loc, "wm.issue_stock_shortage"));
                }
            }
            let unit_cost = dec_micro(stock.get("unit_cost")).unwrap_or(0);
            let amount = (take * unit_cost + 500_000) / 1_000_000;
            let before = stock_qty;
            let after = before - take;
            let tx_id = util::next_id(conn, "wm_material_stock_tx", "tx_id").await?;
            util::exec(
                conn,
                "INSERT INTO wm_material_stock_tx (tx_id, tx_type, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, batch_id, batch_code, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, source_doc_type, source_doc_id, source_doc_code, source_doc_line_id, material_stock_id, tx_flag, tx_quantity, before_quantity, after_quantity, tx_date, erp_date, unit_cost, tx_amount, remark, tenant_id, create_by, create_time, del_flag) \
                 VALUES (CAST($1 AS bigint), 'PRODUCTION_ISSUE', CAST($2 AS bigint), $3, $4, $5, $6, $7, CAST($8 AS bigint), $9, CAST($10 AS bigint), $11, $12, CAST($13 AS bigint), $14, $15, CAST($16 AS bigint), $17, $18, 'WM_PRODUCTION_ISSUE', CAST($19 AS bigint), $20, CAST($21 AS bigint), CAST($22 AS bigint), -1, CAST($23 AS numeric), CAST($24 AS numeric), CAST($25 AS numeric), now(), now(), CAST($26 AS numeric), CAST($27 AS numeric), '生产领料', $28, CAST($29 AS bigint), now(), '0')",
                &[
                    util::opt(tx_id), util::opt(material_id),
                    stock.get("material_code").and_then(Value::as_str).map(str::to_string),
                    stock.get("material_name").and_then(Value::as_str).map(str::to_string),
                    stock.get("material_spec").and_then(Value::as_str).map(str::to_string),
                    stock.get("base_uom_id").and_then(Value::as_str).map(str::to_string),
                    stock.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
                    stock_batch.map(|v| v.to_string()),
                    stock.get("batch_code").and_then(Value::as_str).map(str::to_string),
                    util::opt(wh_id), wh_code.clone(), wh_name.clone(),
                    stock.get("area_id").and_then(Value::as_i64).map(|v| v.to_string()),
                    stock.get("area_code").and_then(Value::as_str).map(str::to_string),
                    stock.get("area_name").and_then(Value::as_str).map(str::to_string),
                    stock.get("location_id").and_then(Value::as_i64).map(|v| v.to_string()),
                    stock.get("location_code").and_then(Value::as_str).map(str::to_string),
                    stock.get("location_name").and_then(Value::as_str).map(str::to_string),
                    util::opt(issue_id),
                    issue.get("issue_code").and_then(Value::as_str).map(str::to_string),
                    util::opt(line_id),
                    util::opt(stock_id),
                    Some(take_text.clone()),
                    Some(util::format_scaled(before, 6)),
                    Some(util::format_scaled(after, 6)),
                    Some(util::format_scaled(unit_cost, 6)),
                    Some(util::format_scaled(amount, 6)),
                    util::opt(tenant),
                    util::opt(user_id),
                ],
            )
            .await?;
            remaining -= take;
        }
        if remaining > 0 {
            return Err(util::bad_msg(loc, "wm.issue_stock_shortage", &material_name));
        }
        let new_issued = issued_qty + current_qty;
        let new_short = if required_qty > 0 { (required_qty - new_issued).max(0) } else { 0 };
        let fully = required_qty > 0 && new_short <= 0;
        let line_status = if fully { "ISSUED" } else { "PARTIAL" };
        util::exec(
            conn,
            "UPDATE wm_production_issue_line SET issued_qty = CAST($3 AS numeric), short_qty = CAST($4 AS numeric), current_qty = 0, line_status = $5, update_by = CAST($6 AS bigint), update_time = now() WHERE line_id = CAST($1 AS bigint) AND issue_id = CAST($2 AS bigint) AND tenant_id = $7",
            &[
                util::opt(line_id), util::opt(issue_id), Some(util::format_scaled(new_issued, 6)),
                Some(util::format_scaled(new_short, 6)), Some(line_status.to_string()), util::opt(user_id), util::opt(tenant),
            ],
        )
        .await?;
        if let Some(detail_id) = line.get("requirement_detail_id").and_then(Value::as_i64) {
            let req_id = requirement.as_ref().and_then(|r| r.get("requirement_id").and_then(Value::as_i64)).unwrap_or(0);
            let changed = util::exec(
                conn,
                "UPDATE prd_material_requirement_detail SET shortage_quantity = GREATEST(required_quantity - COALESCE(issued_quantity, 0) - CAST($2 AS numeric), 0), issued_quantity = COALESCE(issued_quantity, 0) + CAST($2 AS numeric), update_time = now() \
                 WHERE tenant_id = $1 AND detail_id = CAST($3 AS bigint) AND requirement_id = CAST($4 AS bigint) AND material_id = CAST($5 AS bigint) AND unit = $6 AND del_flag = '0' AND COALESCE(issued_quantity, 0) >= 0 AND required_quantity - COALESCE(issued_quantity, 0) >= CAST($2 AS numeric)",
                &[
                    util::opt(tenant), Some(util::format_scaled(current_qty, 6)), util::opt(detail_id),
                    util::opt(req_id), util::opt(material_id), Some(base_uom_id.clone()),
                ],
            )
            .await?;
            if changed != 1 {
                return Err(util::bad(loc, "wm.issue_wo_invalid"));
            }
        }
    }
    if !has_pick {
        return Err(util::bad(loc, "wm.issue_line_required"));
    }
    let unfinished_text = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM wm_production_issue_line WHERE issue_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' AND line_status IN ('PENDING', 'PARTIAL')",
        &[util::opt(issue_id), util::opt(tenant)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    let next_status = if unfinished_text == "0" { "COMPLETED" } else { "PARTIAL" };
    util::exec(
        conn,
        "UPDATE wm_production_issue SET status = $3, update_time = now() WHERE issue_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(issue_id), util::opt(tenant), Some(next_status.to_string())],
    )
    .await?;
    recalc_issue_totals(conn, tenant, issue_id).await?;
    let result = issue_full(conn, tenant, loc, issue_id).await?;
    Ok(result)
}

pub async fn prodissue_available_stock(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ProdQuery>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let material_id = q.material_id.ok_or_else(|| util::bad(loc, "wm.issue_invalid"))?;
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT s.stock_id, s.material_id, s.material_code, s.material_name, s.material_spec, s.base_uom_id, s.base_uom_name, s.warehouse_id, s.warehouse_code, s.warehouse_name, s.batch_id, s.batch_code, s.location_id, s.location_code, s.location_name, s.stock_quantity, s.reserved_quantity, GREATEST(s.stock_quantity - COALESCE(s.reserved_quantity, 0), 0) AS available_quantity, s.unit_cost, s.total_cost, s.expire_date, s.recpt_date \
            FROM wm_material_stock s LEFT JOIN wm_batch b ON b.batch_id = s.batch_id AND b.tenant_id = s.tenant_id AND b.del_flag = '0' \
            WHERE s.tenant_id = $1 AND s.material_id = CAST($2 AS bigint) AND s.del_flag = '0' AND COALESCE(s.frozen_flag, 0) = 0 \
              AND COALESCE(s.reserved_quantity, 0) >= 0 AND s.stock_quantity - COALESCE(s.reserved_quantity, 0) > 0 \
              AND (s.expire_date IS NULL OR s.expire_date >= CURRENT_DATE) \
              AND (s.batch_id IS NULL OR (b.batch_id IS NOT NULL AND b.status = 'ACTIVE' AND b.material_id = s.material_id)) \
              AND (CAST($3 AS bigint) IS NULL OR s.warehouse_id = CAST($3 AS bigint)) \
            ORDER BY s.expire_date IS NULL ASC, s.expire_date ASC, s.recpt_date ASC, s.stock_id ASC LIMIT 500) t",
        &[util::opt(&auth.tenant_id), util::opt(material_id), q.warehouse_id.map(|v| v.to_string())],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn prodissue_available_stock_batch(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<ProdQuery>,
) -> ApiResult<Value> {
    let raw = q.material_ids.clone().unwrap_or_default();
    let ids: Vec<i64> = raw.split(',').filter_map(|s| s.trim().parse::<i64>().ok()).collect();
    let mut conn = state.pool.acquire().await?;
    let mut map = serde_json::Map::new();
    for id in ids {
        let total = util::scalar(
            &mut conn,
            "SELECT COALESCE(SUM(GREATEST(s.stock_quantity - COALESCE(s.reserved_quantity, 0), 0)), 0)::text \
             FROM wm_material_stock s LEFT JOIN wm_batch b ON b.batch_id = s.batch_id AND b.tenant_id = s.tenant_id AND b.del_flag = '0' \
             WHERE s.tenant_id = $1 AND s.material_id = CAST($2 AS bigint) AND s.del_flag = '0' AND COALESCE(s.frozen_flag, 0) = 0 \
               AND COALESCE(s.reserved_quantity, 0) >= 0 AND s.stock_quantity - COALESCE(s.reserved_quantity, 0) > 0 \
               AND (s.expire_date IS NULL OR s.expire_date >= CURRENT_DATE) \
               AND (s.batch_id IS NULL OR (b.batch_id IS NOT NULL AND b.status = 'ACTIVE' AND b.material_id = s.material_id))",
            &[util::opt(&auth.tenant_id), util::opt(id)],
        )
        .await?
        .unwrap_or_else(|| "0".to_string());
        let value = serde_json::from_str::<Value>(&total).unwrap_or(Value::String(total));
        map.insert(id.to_string(), value);
    }
    Ok(Json(ApiEnvelope::ok(Value::Object(map))))
}

pub async fn prodissue_work_order_lines(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ProdQuery>,
    Path(wo_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let wo = match lock_wo_ro(&mut conn, &auth.tenant_id, wo_id).await? {
        Some(w) => w,
        None => return Err(util::bad(loc, "wm.issue_wo_invalid")),
    };
    let requirement = resolve_wo_requirement(&mut conn, &auth.tenant_id, &wo, loc).await?;
    let Some(req) = requirement else {
        return Ok(Json(ApiEnvelope::ok(json!([]))));
    };
    let req_id = req.get("requirement_id").and_then(Value::as_i64).unwrap_or(0);
    let details = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT detail_id, material_id, material_code, material_name, material_spec, unit, bom_quantity, loss_rate, required_quantity, COALESCE(issued_quantity, 0) AS issued_quantity, COALESCE(backflush_flag, 0) AS backflush_flag FROM prd_material_requirement_detail WHERE requirement_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' ORDER BY detail_id) t",
        &[util::opt(req_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    let mut lines = Vec::new();
    for detail in details {
        if detail.get("backflush_flag").and_then(Value::as_i64).unwrap_or(0) == 1 {
            continue;
        }
        let emitted = util::scalar(
            &mut conn,
            "SELECT (COALESCE(SUM(current_qty), 0))::text FROM wm_production_issue_line WHERE tenant_id = $1 AND requirement_detail_id = CAST($2 AS bigint) AND del_flag = '0' AND line_status IN ('PENDING', 'PARTIAL')",
            &[util::opt(&auth.tenant_id), detail.get("detail_id").and_then(Value::as_i64).map(|v| v.to_string())],
        )
        .await?
        .unwrap_or_else(|| "0".to_string());
        let _ = emitted;
        let required = dec_micro(detail.get("required_quantity")).unwrap_or(0);
        let issued = dec_micro(detail.get("issued_quantity")).unwrap_or(0);
        let remaining = (required - issued).max(0);
        if remaining <= 0 {
            continue;
        }
        let remaining_text = util::format_scaled(remaining, 6);
        lines.push(json!({
            "materialId": detail.get("material_id"),
            "material_id": detail.get("material_id"),
            "materialCode": detail.get("material_code"),
            "material_code": detail.get("material_code"),
            "materialName": detail.get("material_name"),
            "material_name": detail.get("material_name"),
            "materialSpec": detail.get("material_spec"),
            "material_spec": detail.get("material_spec"),
            "baseUomId": detail.get("unit"),
            "base_uom_id": detail.get("unit"),
            "bomQty": detail.get("bom_quantity"),
            "bom_qty": detail.get("bom_quantity"),
            "lossRate": detail.get("loss_rate"),
            "loss_rate": detail.get("loss_rate"),
            "quantity": remaining_text,
            "requiredQty": remaining_text,
            "required_qty": remaining_text,
            "issuedQty": "0.000000",
            "issued_qty": "0.000000",
            "currentQty": remaining_text,
            "current_qty": remaining_text,
            "shortQty": remaining_text,
            "short_qty": remaining_text,
            "requirementDetailId": detail.get("detail_id"),
            "requirement_detail_id": detail.get("detail_id"),
            "lineStatus": "PENDING",
            "line_status": "PENDING",
        }));
    }
    Ok(Json(ApiEnvelope::ok(json!(lines))))
}

async fn lock_wo_ro(conn: &mut PgConnection, tenant: &str, wo_id: i64) -> Result<Option<Value>, ApiError> {
    Ok(util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT wo_id, wo_no, material_id, material_code, material_name, material_spec, planned_qty, completed_qty, scrap_qty, wo_status, backflush_flag, source_type, source_id, plan_id, unit_id, actual_end_date, quality_status FROM prd_work_order WHERE wo_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' LIMIT 1) t",
        &[util::opt(wo_id), util::opt(tenant)],
    )
    .await?)
}

async fn today_text(conn: &mut PgConnection, locale: Locale) -> Result<(String, i64, i64, i64), ApiError> {
    let text = util::scalar(conn, "SELECT CURRENT_DATE::text", &[])
        .await?
        .ok_or_else(|| util::bad(locale, "sys.bad_request"))?;
    let mut it = text.split('-');
    let y = it.next().and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    let m = it.next().and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    let d = it.next().and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    Ok((text, y, m, d))
}

// ==================== 生产入库 ====================

async fn recpt_row(conn: &mut PgConnection, tenant: &str, recpt_id: i64, locale: Locale) -> Result<Value, ApiError> {
    util::one(
        conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT {RECPT_COLS} FROM wm_production_recpt r WHERE r.recpt_id = CAST($1 AS bigint) AND r.tenant_id = $2 AND r.del_flag = '0') t"),
        &[util::opt(recpt_id), util::opt(tenant)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "bill.not_found"))
}

async fn recpt_tx_count(conn: &mut PgConnection, tenant: &str, wo_id: i64) -> Result<i64, ApiError> {
    let text = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM wm_material_stock_tx WHERE tenant_id = $1 AND source_doc_type = 'PRD_WORK_ORDER' AND source_doc_id = CAST($2 AS bigint) AND COALESCE(del_flag, '0') = '0'",
        &[util::opt(tenant), util::opt(wo_id)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    Ok(text.parse::<i64>().unwrap_or(0))
}

async fn ready_receipt_quantity(conn: &mut PgConnection, tenant: &str, wo: &Value, locale: Locale) -> Result<i128, ApiError> {
    let status = wo.get("wo_status").and_then(Value::as_str).unwrap_or("");
    if status != "COMPLETED" && status != "CLOSED" {
        return Err(util::bad(locale, "wm.recpt_not_ready"));
    }
    if wo.get("quality_status").and_then(Value::as_str) == Some("UNQUALIFIED") {
        return Err(util::bad(locale, "wm.recpt_not_ready"));
    }
    let completed = dec_micro(wo.get("completed_qty")).unwrap_or(0);
    let planned = dec_micro(wo.get("planned_qty")).unwrap_or(0);
    if completed < 0 || planned <= 0 {
        return Err(util::bad(locale, "wm.recpt_not_ready"));
    }
    let wo_id = wo.get("wo_id").and_then(Value::as_i64).unwrap_or(0);
    let reports = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT COALESCE(reported_qty, 0)::text AS reported_qty, COALESCE(good_qty, 0)::text AS good_qty, COALESCE(scrap_qty, 0)::text AS scrap_qty FROM prd_work_report WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND report_status = 'APPROVED' AND COALESCE(del_flag, '0') = '0') t",
        &[util::opt(tenant), util::opt(wo_id)],
    )
    .await?;
    let mut reported = 0i128;
    let mut good = 0i128;
    let mut scrap = 0i128;
    for row in &reports {
        reported += dec_micro(row.get("reported_qty")).unwrap_or(0);
        good += dec_micro(row.get("good_qty")).unwrap_or(0);
        scrap += dec_micro(row.get("scrap_qty")).unwrap_or(0);
    }
    if completed < reported || reported > planned {
        return Err(util::bad(locale, "wm.recpt_not_ready"));
    }
    let increment = completed - reported;
    let receipt_qty = if reported > 0 && increment == 0 {
        let wo_scrap = dec_micro(wo.get("scrap_qty")).unwrap_or(0);
        if scrap != wo_scrap {
            return Err(util::bad(locale, "wm.recpt_not_ready"));
        }
        good
    } else if increment > 0 {
        increment
    } else {
        return Err(util::bad(locale, "wm.recpt_not_ready"));
    };
    if receipt_qty <= 0 || receipt_qty > planned {
        return Err(util::bad(locale, "wm.recpt_not_ready"));
    }
    Ok(receipt_qty)
}

/// 校验并补齐生产入库草稿字段（同时用于新建/编辑/执行前复核）。
async fn validate_recpt_draft(
    conn: &mut PgConnection,
    tenant: &str,
    wo: &Value,
    payload: &Value,
    executing: bool,
    locale: Locale,
) -> Result<Value, ApiError> {
    let status = wo.get("wo_status").and_then(Value::as_str).unwrap_or("");
    let allowed = matches!(status, "CREATED" | "APPROVING" | "APPROVED" | "RELEASED" | "IN_PROGRESS" | "COMPLETED")
        || (executing && status == "CLOSED");
    if !allowed {
        return Err(util::bad(locale, "wm.recpt_invalid"));
    }
    let qty = dec_micro(payload.get("quantity")).ok_or_else(|| util::bad(locale, "wm.recpt_invalid"))?;
    let planned = dec_micro(wo.get("planned_qty")).unwrap_or(0);
    if qty <= 0 || qty % 100 != 0 || (planned > 0 && qty > planned) {
        return Err(util::bad(locale, "wm.recpt_invalid"));
    }
    let material_id = wo.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let mat = material_row(conn, tenant, material_id, locale)
        .await
        .map_err(|_| util::bad(locale, "wm.recpt_invalid"))?;
    if wo.get("material_code").and_then(Value::as_str).is_some()
        && mat.get("material_code").and_then(Value::as_str) != wo.get("material_code").and_then(Value::as_str)
    {
        return Err(util::bad(locale, "wm.recpt_invalid"));
    }
    if let (Some(unit), Some(base)) = (wo.get("unit_id").and_then(Value::as_i64), mat.get("base_uom_id").and_then(Value::as_i64)) {
        if unit != base {
            return Err(util::bad(locale, "wm.recpt_invalid"));
        }
    }
    let warehouse_id = int_of(payload, "warehouse_id").ok_or_else(|| util::bad(locale, "wm.recpt_invalid"))?;
    let location_id = int_of(payload, "location_id").ok_or_else(|| util::bad(locale, "wm.recpt_invalid"))?;
    if warehouse_id <= 0 || location_id <= 0 {
        return Err(util::bad(locale, "wm.recpt_invalid"));
    }
    let wh = warehouse_snap(conn, tenant, warehouse_id, locale)
        .await
        .map_err(|_| util::bad(locale, "wm.recpt_invalid"))?;
    let loc = location_snap(conn, tenant, warehouse_id, location_id, locale).await?;
    let recpt_date = util::resolve_date(locale, txt(payload, "recpt_date").as_deref())?;
    let (today, _y, _m, _d) = today_text(conn, locale).await?;
    if recpt_date > today {
        return Err(util::bad(locale, "wm.recpt_invalid"));
    }
    let batch_id = int_of(payload, "batch_id");
    let batch_code = txt(payload, "batch_code");
    if batch_id.is_some() != batch_code.is_some() {
        return Err(util::bad(locale, "wm.recpt_invalid"));
    }
    if let Some(bid) = batch_id {
        let b = batch_snap(conn, tenant, bid, locale).await.map_err(|_| util::bad(locale, "wm.recpt_invalid"))?;
        if b.get("material_id").and_then(Value::as_i64) != Some(material_id)
            || b.get("batch_code").and_then(Value::as_str) != batch_code.as_deref()
        {
            return Err(util::bad(locale, "wm.recpt_invalid"));
        }
    }
    Ok(json!({
        "wo_id": wo.get("wo_id"),
        "wo_no": wo.get("wo_no"),
        "material_id": material_id,
        "material_code": mat.get("material_code"),
        "material_name": mat.get("material_name"),
        "material_spec": mat.get("material_spec"),
        "quantity": util::format_scaled(qty, 6),
        "warehouse_id": warehouse_id,
        "warehouse_code": wh.get("warehouse_code"),
        "warehouse_name": wh.get("warehouse_name"),
        "location_id": location_id,
        "location_code": loc.get("location_code"),
        "location_name": loc.get("location_name"),
        "recpt_date": recpt_date,
        "batch_id": batch_id,
        "batch_code": batch_code,
        "remark": txt(payload, "remark"),
    }))
}

async fn post_production_in(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    wo: &Value,
    receipt: &Value,
    batch_id: i64,
    batch_code: &str,
    locale: Locale,
) -> Result<(), ApiError> {
    let material_id = receipt.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let warehouse_id = receipt.get("warehouse_id").and_then(Value::as_i64).unwrap_or(0);
    let location_id = receipt.get("location_id").and_then(Value::as_i64).unwrap_or(0);
    let qty = dec_micro(receipt.get("quantity")).unwrap_or(0);
    let mat = material_row(conn, tenant, material_id, locale).await.map_err(|_| util::bad(locale, "wm.recpt_invalid"))?;
    let loc = location_snap(conn, tenant, warehouse_id, location_id, locale).await.map_err(|_| util::bad(locale, "wm.recpt_invalid"))?;
    let existing = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT stock_id, stock_quantity::text AS stock_quantity, COALESCE(unit_cost, 0)::text AS unit_cost, COALESCE(version, 0) AS version FROM wm_material_stock WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) AND warehouse_id = CAST($3 AS bigint) AND location_id = CAST($4 AS bigint) AND COALESCE(batch_id, 0) = CAST($5 AS bigint) AND sn_id IS NULL AND COALESCE(frozen_flag, 0) = 0 AND del_flag = '0' ORDER BY stock_id LIMIT 1 FOR UPDATE) t",
        &[util::opt(tenant), util::opt(material_id), util::opt(warehouse_id), util::opt(location_id), util::opt(batch_id)],
    )
    .await?;
    let (stock_id, before, unit_cost_micro, version) = if let Some(row) = existing {
        (
            row.get("stock_id").and_then(Value::as_i64).unwrap_or(0),
            dec_micro(row.get("stock_quantity")).unwrap_or(0),
            dec_micro(row.get("unit_cost")).unwrap_or(0),
            row.get("version").and_then(Value::as_i64).unwrap_or(0),
        )
    } else {
        let sid = util::next_id(conn, "wm_material_stock", "stock_id").await?;
        let unit_cost = dec_micro(mat.get("standard_cost")).unwrap_or(0);
        util::exec(
            conn,
            "INSERT INTO wm_material_stock (stock_id, tenant_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, batch_id, batch_code, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, stock_quantity, reserved_quantity, unit_cost, total_cost, frozen_flag, version, tracking_version, del_flag, create_by, create_time) \
             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, $7, $8, CAST($9 AS bigint), $10, CAST($11 AS bigint), $12, $13, CAST($14 AS bigint), $15, $16, CAST($17 AS bigint), $18, $19, 0, 0, CAST($20 AS numeric), 0, 0, 0, 1, '0', CAST($21 AS bigint), now())",
            &[
                util::opt(sid), util::opt(tenant), util::opt(material_id),
                mat.get("material_code").and_then(Value::as_str).map(str::to_string),
                mat.get("material_name").and_then(Value::as_str).map(str::to_string),
                mat.get("material_spec").and_then(Value::as_str).map(str::to_string),
                mat.get("base_uom_id").and_then(Value::as_i64).map(|v| v.to_string()),
                mat.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
                util::opt(batch_id), Some(batch_code.to_string()), util::opt(warehouse_id),
                receipt.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
                receipt.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
                loc.get("area_id").and_then(Value::as_i64).map(|v| v.to_string()),
                loc.get("area_code").and_then(Value::as_str).map(str::to_string),
                loc.get("area_name").and_then(Value::as_str).map(str::to_string),
                util::opt(location_id),
                receipt.get("location_code").and_then(Value::as_str).map(str::to_string),
                receipt.get("location_name").and_then(Value::as_str).map(str::to_string),
                Some(util::format_scaled(unit_cost, 6)),
                util::opt(user_id),
            ],
        )
        .await?;
        (sid, 0, unit_cost, 0)
    };
    let after = before + qty;
    let amount = (qty * unit_cost_micro.max(0) + 500_000) / 1_000_000;
    let updated = util::exec(
        conn,
        "UPDATE wm_material_stock SET stock_quantity = stock_quantity + CAST($2 AS numeric), total_cost = COALESCE(total_cost, 0) + CAST($3 AS numeric), version = COALESCE(version, 0) + 1, update_time = now() WHERE stock_id = CAST($1 AS bigint) AND COALESCE(version, 0) = CAST($4 AS integer)",
        &[util::opt(stock_id), Some(util::format_scaled(qty, 6)), Some(util::format_scaled(amount, 6)), util::opt(version)],
    )
    .await?;
    if updated != 1 {
        return Err(util::bad(locale, "wm.recpt_locked"));
    }
    let batch_updated = util::exec(
        conn,
        "UPDATE wm_batch SET received_qty = COALESCE(received_qty, 0) + CAST($2 AS numeric), update_time = now() WHERE batch_id = CAST($1 AS bigint) AND tenant_id = $3 AND material_id = CAST($4 AS bigint) AND del_flag = '0'",
        &[util::opt(batch_id), Some(util::format_scaled(qty, 6)), util::opt(tenant), util::opt(material_id)],
    )
    .await?;
    if batch_updated != 1 {
        return Err(util::bad(locale, "wm.recpt_invalid"));
    }
    let tx_id = util::next_id(conn, "wm_material_stock_tx", "tx_id").await?;
    let wo_id = wo.get("wo_id").and_then(Value::as_i64).unwrap_or(0);
    util::exec(
        conn,
        "INSERT INTO wm_material_stock_tx (tx_id, tx_type, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, batch_id, batch_code, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, source_doc_type, source_doc_id, source_doc_code, material_stock_id, tx_flag, tx_quantity, before_quantity, after_quantity, tx_date, erp_date, unit_cost, tx_amount, remark, tenant_id, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), 'PRODUCTION_IN', CAST($2 AS bigint), $3, $4, $5, $6, $7, CAST($8 AS bigint), $9, CAST($10 AS bigint), $11, $12, CAST($13 AS bigint), $14, $15, CAST($16 AS bigint), $17, $18, 'PRD_WORK_ORDER', CAST($19 AS bigint), $20, CAST($21 AS bigint), 1, CAST($22 AS numeric), CAST($23 AS numeric), CAST($24 AS numeric), now(), now(), CAST($25 AS numeric), CAST($26 AS numeric), '工单完工入库', $27, CAST($28 AS bigint), now(), '0')",
        &[
            util::opt(tx_id), util::opt(material_id),
            mat.get("material_code").and_then(Value::as_str).map(str::to_string),
            mat.get("material_name").and_then(Value::as_str).map(str::to_string),
            mat.get("material_spec").and_then(Value::as_str).map(str::to_string),
            mat.get("base_uom_id").and_then(Value::as_i64).map(|v| v.to_string()),
            mat.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
            util::opt(batch_id), Some(batch_code.to_string()), util::opt(warehouse_id),
            receipt.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
            receipt.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
            loc.get("area_id").and_then(Value::as_i64).map(|v| v.to_string()),
            loc.get("area_code").and_then(Value::as_str).map(str::to_string),
            loc.get("area_name").and_then(Value::as_str).map(str::to_string),
            util::opt(location_id),
            receipt.get("location_code").and_then(Value::as_str).map(str::to_string),
            receipt.get("location_name").and_then(Value::as_str).map(str::to_string),
            util::opt(wo_id), wo.get("wo_no").and_then(Value::as_str).map(str::to_string),
            util::opt(stock_id), Some(util::format_scaled(qty, 6)),
            Some(util::format_scaled(before, 6)), Some(util::format_scaled(after, 6)),
            Some(util::format_scaled(unit_cost_micro, 6)), Some(util::format_scaled(amount, 6)),
            util::opt(tenant), util::opt(user_id),
        ],
    )
    .await?;
    Ok(())
}

pub async fn recpt_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<ProdQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let kw = q.keyword.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let st = q.status.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let recpt_code = q.recpt_code.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let wo_no = q.wo_no.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let filter = "r.del_flag = '0' AND r.tenant_id = $1 \
        AND (CAST($2 AS text) IS NULL OR r.recpt_code ILIKE '%' || $2 || '%' OR COALESCE(r.wo_no, '') ILIKE '%' || $2 || '%' OR COALESCE(r.material_code, '') ILIKE '%' || $2 || '%' OR COALESCE(r.material_name, '') ILIKE '%' || $2 || '%' OR COALESCE(r.warehouse_name, '') ILIKE '%' || $2 || '%' OR COALESCE(r.remark, '') ILIKE '%' || $2 || '%') \
        AND (CAST($3 AS text) IS NULL OR r.status = $3) \
        AND (CAST($4 AS text) IS NULL OR r.recpt_code = $4) \
        AND (CAST($5 AS text) IS NULL OR COALESCE(r.wo_no, '') ILIKE '%' || $5 || '%') \
        AND (CAST($6 AS bigint) IS NULL OR r.wo_id = CAST($6 AS bigint)) \
        AND (CAST($7 AS bigint) IS NULL OR r.material_id = CAST($7 AS bigint)) \
        AND (CAST($8 AS bigint) IS NULL OR r.warehouse_id = CAST($8 AS bigint))";
    let base_binds = vec![
        util::opt(&auth.tenant_id), kw, st, recpt_code, wo_no,
        q.wo_id.map(|v| v.to_string()), q.material_id.map(|v| v.to_string()), q.warehouse_id.map(|v| v.to_string()),
    ];
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(&mut conn, &format!("SELECT COUNT(*)::text FROM wm_production_recpt r WHERE {filter}"), &base_binds)
        .await?
        .unwrap_or_else(|| "0".to_string())
        .parse::<i64>()
        .unwrap_or(0);
    let mut binds = base_binds;
    binds.push(util::opt(size));
    binds.push(util::opt((page - 1) * size));
    let items = util::rows(
        &mut conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT {RECPT_COLS} FROM wm_production_recpt r WHERE {filter} ORDER BY r.create_time DESC, r.recpt_id DESC LIMIT CAST($9 AS bigint) OFFSET CAST($10 AS bigint)) t"),
        &binds,
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn recpt_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<ProdQuery>,
) -> Result<Response, ApiError> {
    let kw = q.keyword.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let st = q.status.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT {RECPT_COLS} FROM wm_production_recpt r WHERE r.del_flag = '0' AND r.tenant_id = $1 AND (CAST($2 AS text) IS NULL OR r.recpt_code ILIKE '%' || $2 || '%' OR COALESCE(r.wo_no, '') ILIKE '%' || $2 || '%' OR COALESCE(r.material_code, '') ILIKE '%' || $2 || '%' OR COALESCE(r.material_name, '') ILIKE '%' || $2 || '%' OR COALESCE(r.warehouse_name, '') ILIKE '%' || $2 || '%' OR COALESCE(r.remark, '') ILIKE '%' || $2 || '%') AND (CAST($3 AS text) IS NULL OR r.status = $3) ORDER BY r.create_time DESC, r.recpt_id DESC LIMIT 5000) t"),
        &[util::opt(&auth.tenant_id), kw, st],
    )
    .await?;
    let cols = [
        ("recpt_code", "recpt_code"), ("wo_no", "wo_no"), ("material_code", "material_code"),
        ("material_name", "material_name"), ("quantity", "quantity"), ("warehouse_name", "warehouse_name"),
        ("location_name", "location_name"), ("recpt_date", "recpt_date"), ("status", "status"),
        ("batch_code", "batch_code"), ("remark", "remark"),
    ];
    xlsx_response(&rows, &cols, "production_receipts", "production-receipts.xlsx").await
}

pub async fn recpt_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ProdQuery>,
    Path(recpt_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    Ok(Json(ApiEnvelope::ok(recpt_row(&mut conn, &auth.tenant_id, recpt_id, loc).await?)))
}

pub async fn recpt_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ProdQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    if int_of(&body, "recpt_id").is_some() || int_of(&body, "recptId").is_some() {
        return Err(util::bad(loc, "wm.recpt_invalid"));
    }
    if let Some(st) = txt(&body, "status") {
        if st != "DRAFT" {
            return Err(util::bad(loc, "wm.recpt_invalid"));
        }
    }
    let wo_id = int_of(&body, "wo_id").ok_or_else(|| util::bad(loc, "wm.recpt_invalid"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let wo = lock_wo(conn, &auth.tenant_id, wo_id, loc).await.map_err(|_| util::bad(loc, "wm.recpt_invalid"))?;
    let others = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM wm_production_recpt WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND del_flag = '0'",
        &[util::opt(&auth.tenant_id), util::opt(wo_id)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    if others != "0" {
        return Err(util::bad(loc, "wm.recpt_invalid"));
    }
    if recpt_tx_count(conn, &auth.tenant_id, wo_id).await? > 0 {
        return Err(util::bad(loc, "wm.recpt_invalid"));
    }
    if let Some(wo_no) = txt(&body, "wo_no") {
        if wo.get("wo_no").and_then(Value::as_str) != Some(wo_no.as_str()) {
            return Err(util::bad(loc, "wm.recpt_invalid"));
        }
    }
    if let Some(code) = txt(&body, "material_code") {
        if wo.get("material_code").and_then(Value::as_str) != Some(code.as_str()) {
            return Err(util::bad(loc, "wm.recpt_invalid"));
        }
    }
    if let Some(mid) = int_of(&body, "material_id") {
        if wo.get("material_id").and_then(Value::as_i64) != Some(mid) {
            return Err(util::bad(loc, "wm.recpt_invalid"));
        }
    }
    let (today, _y, _m, _d) = today_text(conn, loc).await?;
    let recpt_code = match txt(&body, "recpt_code") {
        Some(code) => code,
        None => {
            let prefix = format!("PR{}", today.replace('-', ""));
            util::next_doc_no(conn, "wm_production_recpt", "recpt_code", &prefix).await?
        }
    };
    let payload = json!({
        "quantity": raw_value(&body, "quantity").cloned().unwrap_or(Value::Null),
        "warehouse_id": raw_value(&body, "warehouse_id").cloned().unwrap_or(Value::Null),
        "location_id": raw_value(&body, "location_id").cloned().unwrap_or(Value::Null),
        "recpt_date": txt(&body, "recpt_date"),
        "batch_id": raw_value(&body, "batch_id").cloned().unwrap_or(Value::Null),
        "batch_code": txt(&body, "batch_code"),
        "remark": txt(&body, "remark"),
    });
    let validated = validate_recpt_draft(conn, &auth.tenant_id, &wo, &payload, false, loc).await?;
    let recpt_id = util::next_id(conn, "wm_production_recpt", "recpt_id").await?;
    util::exec(
        conn,
        "INSERT INTO wm_production_recpt (recpt_id, tenant_id, recpt_code, wo_id, wo_no, material_id, material_code, material_name, material_spec, quantity, warehouse_id, warehouse_code, warehouse_name, location_id, location_code, location_name, recpt_date, status, batch_id, batch_code, remark, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, CAST($6 AS bigint), $7, $8, $9, CAST($10 AS numeric), CAST($11 AS bigint), $12, $13, CAST($14 AS bigint), $15, $16, CAST($17 AS date), 'DRAFT', CAST($18 AS bigint), $19, $20, CAST($21 AS bigint), now(), '0')",
        &[
            util::opt(recpt_id), util::opt(&auth.tenant_id), Some(recpt_code),
            validated.get("wo_id").and_then(Value::as_i64).map(|v| v.to_string()),
            validated.get("wo_no").and_then(Value::as_str).map(str::to_string),
            validated.get("material_id").and_then(Value::as_i64).map(|v| v.to_string()),
            validated.get("material_code").and_then(Value::as_str).map(str::to_string),
            validated.get("material_name").and_then(Value::as_str).map(str::to_string),
            validated.get("material_spec").and_then(Value::as_str).map(str::to_string),
            validated.get("quantity").and_then(Value::as_str).map(str::to_string),
            validated.get("warehouse_id").and_then(Value::as_i64).map(|v| v.to_string()),
            validated.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
            validated.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
            validated.get("location_id").and_then(Value::as_i64).map(|v| v.to_string()),
            validated.get("location_code").and_then(Value::as_str).map(str::to_string),
            validated.get("location_name").and_then(Value::as_str).map(str::to_string),
            validated.get("recpt_date").and_then(Value::as_str).map(str::to_string),
            validated.get("batch_id").and_then(Value::as_i64).map(|v| v.to_string()),
            validated.get("batch_code").and_then(Value::as_str).map(str::to_string),
            validated.get("remark").and_then(Value::as_str).map(str::to_string),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let result = recpt_row(conn, &auth.tenant_id, recpt_id, loc).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn recpt_update(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ProdQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let recpt_id = int_of(&body, "recpt_id").ok_or_else(|| util::bad(loc, "wm.recpt_invalid"))?;
    if let Some(st) = txt(&body, "status") {
        if st != "DRAFT" {
            return Err(util::bad(loc, "wm.recpt_locked"));
        }
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let current = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT recpt_id, recpt_code, wo_id, wo_no, material_id, material_code, material_name, material_spec, quantity::text AS quantity, warehouse_id, warehouse_code, warehouse_name, location_id, location_code, location_name, recpt_date::text AS recpt_date, status, batch_id, batch_code, remark FROM wm_production_recpt WHERE recpt_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(recpt_id), util::opt(&auth.tenant_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    if current.get("status").and_then(Value::as_str) != Some("DRAFT") {
        return Err(util::bad(loc, "wm.recpt_locked"));
    }
    if let Some(v) = txt(&body, "recpt_code") {
        if current.get("recpt_code").and_then(Value::as_str) != Some(v.as_str()) {
            return Err(util::bad(loc, "wm.recpt_locked"));
        }
    }
    if let Some(v) = int_of(&body, "wo_id") {
        if current.get("wo_id").and_then(Value::as_i64) != Some(v) {
            return Err(util::bad(loc, "wm.recpt_locked"));
        }
    }
    if let Some(v) = txt(&body, "wo_no") {
        if current.get("wo_no").and_then(Value::as_str) != Some(v.as_str()) {
            return Err(util::bad(loc, "wm.recpt_locked"));
        }
    }
    if let Some(v) = int_of(&body, "material_id") {
        if current.get("material_id").and_then(Value::as_i64) != Some(v) {
            return Err(util::bad(loc, "wm.recpt_locked"));
        }
    }
    if let Some(v) = txt(&body, "material_code") {
        if current.get("material_code").and_then(Value::as_str) != Some(v.as_str()) {
            return Err(util::bad(loc, "wm.recpt_locked"));
        }
    }
    let wo_id = current.get("wo_id").and_then(Value::as_i64).unwrap_or(0);
    let wo = lock_wo(conn, &auth.tenant_id, wo_id, loc).await.map_err(|_| util::bad(loc, "wm.recpt_invalid"))?;
    if recpt_tx_count(conn, &auth.tenant_id, wo_id).await? > 0 {
        return Err(util::bad(loc, "wm.recpt_locked"));
    }
    let pick = |key: &str, db_key: &str| -> Value {
        raw_value(&body, key).cloned().unwrap_or_else(|| current.get(db_key).cloned().unwrap_or(Value::Null))
    };
    let payload = json!({
        "quantity": pick("quantity", "quantity"),
        "warehouse_id": pick("warehouse_id", "warehouse_id"),
        "location_id": pick("location_id", "location_id"),
        "recpt_date": match raw_value(&body, "recpt_date") { Some(_) => txt(&body, "recpt_date"), None => current.get("recpt_date").and_then(Value::as_str).map(str::to_string) },
        "batch_id": pick("batch_id", "batch_id"),
        "batch_code": match raw_value(&body, "batch_code") { Some(_) => txt(&body, "batch_code"), None => current.get("batch_code").and_then(Value::as_str).map(str::to_string) },
        "remark": match raw_value(&body, "remark") { Some(_) => txt(&body, "remark"), None => current.get("remark").and_then(Value::as_str).map(str::to_string) },
    });
    let validated = validate_recpt_draft(conn, &auth.tenant_id, &wo, &payload, false, loc).await?;
    util::exec(
        conn,
        "UPDATE wm_production_recpt SET material_name = $3, material_spec = $4, quantity = CAST($5 AS numeric), warehouse_id = CAST($6 AS bigint), warehouse_code = $7, warehouse_name = $8, location_id = CAST($9 AS bigint), location_code = $10, location_name = $11, recpt_date = CAST($12 AS date), batch_id = CAST($13 AS bigint), batch_code = $14, remark = $15, update_by = CAST($16 AS bigint), update_time = now() WHERE recpt_id = CAST($1 AS bigint) AND tenant_id = $2 AND status = 'DRAFT' AND del_flag = '0'",
        &[
            util::opt(recpt_id), util::opt(&auth.tenant_id),
            validated.get("material_name").and_then(Value::as_str).map(str::to_string),
            validated.get("material_spec").and_then(Value::as_str).map(str::to_string),
            validated.get("quantity").and_then(Value::as_str).map(str::to_string),
            validated.get("warehouse_id").and_then(Value::as_i64).map(|v| v.to_string()),
            validated.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
            validated.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
            validated.get("location_id").and_then(Value::as_i64).map(|v| v.to_string()),
            validated.get("location_code").and_then(Value::as_str).map(str::to_string),
            validated.get("location_name").and_then(Value::as_str).map(str::to_string),
            validated.get("recpt_date").and_then(Value::as_str).map(str::to_string),
            validated.get("batch_id").and_then(Value::as_i64).map(|v| v.to_string()),
            validated.get("batch_code").and_then(Value::as_str).map(str::to_string),
            validated.get("remark").and_then(Value::as_str).map(str::to_string),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let result = recpt_row(conn, &auth.tenant_id, recpt_id, loc).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn recpt_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ProdQuery>,
    Path(ids): Path<String>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let recpt_ids = parse_ids(&ids, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    for id in &recpt_ids {
        let current = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT recpt_id, wo_id, status FROM wm_production_recpt WHERE recpt_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
            &[util::opt(*id), util::opt(&auth.tenant_id)],
        )
        .await?
        .ok_or_else(|| util::bad(loc, "wm.recpt_locked"))?;
        if current.get("status").and_then(Value::as_str) != Some("DRAFT") {
            return Err(util::bad(loc, "wm.recpt_locked"));
        }
        let wo_id = current.get("wo_id").and_then(Value::as_i64).unwrap_or(0);
        if recpt_tx_count(conn, &auth.tenant_id, wo_id).await? > 0 {
            return Err(util::bad(loc, "wm.recpt_locked"));
        }
        util::exec(
            conn,
            "UPDATE wm_production_recpt SET del_flag = '1', update_by = CAST($2 AS bigint), update_time = now() WHERE recpt_id = CAST($1 AS bigint) AND tenant_id = $3 AND status = 'DRAFT'",
            &[util::opt(*id), util::opt(auth.user_id), util::opt(&auth.tenant_id)],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": recpt_ids.len()}))))
}

async fn execute_recpt_inner(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    recpt_id: i64,
    ordinary: bool,
    locale: Locale,
) -> Result<Value, ApiError> {
    let mut receipt = util::one(
        conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT {RECPT_COLS} FROM wm_production_recpt r WHERE r.recpt_id = CAST($1 AS bigint) AND r.tenant_id = $2 AND r.del_flag = '0' FOR UPDATE) t"),
        &[util::opt(recpt_id), util::opt(tenant)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "bill.not_found"))?;
    let wo_id = receipt.get("wo_id").and_then(Value::as_i64).unwrap_or(0);
    let wo = lock_wo(conn, tenant, wo_id, locale).await.map_err(|_| util::bad(locale, "wm.recpt_invalid"))?;
    let status = receipt.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    if status == "EXECUTED" {
        if recpt_tx_count(conn, tenant, wo_id).await? == 0 {
            return Err(util::bad(locale, "wm.recpt_locked"));
        }
        return Ok(json!({
            "recpt_id": recpt_id, "recpt_code": receipt.get("recpt_code"),
            "status": "EXECUTED", "batch_id": receipt.get("batch_id"), "batch_code": receipt.get("batch_code"), "replayed": true
        }));
    }
    if status != "DRAFT" {
        return Err(util::bad(locale, "wm.recpt_locked"));
    }
    if receipt.get("stage_source_id").map(|v| !v.is_null()).unwrap_or(false) {
        return Err(util::bad(locale, "wm.recpt_locked"));
    }
    let material_id = receipt.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let mat = material_row(conn, tenant, material_id, locale).await.map_err(|_| util::bad(locale, "wm.recpt_invalid"))?;
    if mat.get("is_serial_manage").and_then(Value::as_i64).unwrap_or(0) == 1 {
        return Err(util::bad(locale, "wm.recpt_strict_manifest"));
    }
    if ordinary {
        // 普通入口仅用于非严格追踪产品；上方已拒绝严格追踪
    }
    let ready = ready_receipt_quantity(conn, tenant, &wo, locale).await?;
    if recpt_tx_count(conn, tenant, wo_id).await? > 0 {
        return Err(util::bad(locale, "wm.recpt_locked"));
    }
    let current_qty = dec_micro(receipt.get("quantity")).unwrap_or(0);
    let payload = json!({
        "quantity": receipt.get("quantity"),
        "warehouse_id": receipt.get("warehouse_id"),
        "location_id": receipt.get("location_id"),
        "recpt_date": receipt.get("recpt_date"),
        "batch_id": receipt.get("batch_id"),
        "batch_code": receipt.get("batch_code"),
        "remark": receipt.get("remark"),
    });
    let validated = validate_recpt_draft(conn, tenant, &wo, &payload, true, locale).await?;
    if current_qty != ready {
        return Err(util::bad(locale, "wm.recpt_quantity_mismatch"));
    }
    let claimed = util::exec(
        conn,
        "UPDATE wm_production_recpt SET status = 'EXECUTING', update_by = CAST($3 AS bigint), update_time = now() WHERE recpt_id = CAST($1 AS bigint) AND tenant_id = $2 AND status = 'DRAFT' AND del_flag = '0'",
        &[util::opt(recpt_id), util::opt(tenant), util::opt(user_id)],
    )
    .await?;
    if claimed != 1 {
        return Err(util::bad(locale, "wm.recpt_locked"));
    }
    let (batch_id, batch_code) = match (receipt.get("batch_id").and_then(Value::as_i64), receipt.get("batch_code").and_then(Value::as_str).map(str::to_string)) {
        (Some(bid), Some(code)) => (bid, code),
        _ => {
            let key = format!("DOC-LOT:{}", sha_hex(&format!("PRD_WORK_ORDER|{wo_id}|RECEIPT:{recpt_id}")));
            let body = json!({
                "commandId": key,
                "materialId": material_id,
                "sourceDocType": "PRD_WORK_ORDER",
                "sourceDocId": wo_id,
                "sourceDocNo": wo.get("wo_no"),
                "warehouseId": validated.get("warehouse_id"),
            });
            let (row, _replayed) = register_batch(conn, tenant, user_id, &body, locale).await?;
            let bid = row.get("batch_id").and_then(Value::as_i64).unwrap_or(0);
            let code = row.get("batch_code").and_then(Value::as_str).unwrap_or("").to_string();
            (bid, code)
        }
    };
    receipt["batch_id"] = json!(batch_id);
    receipt["batch_code"] = json!(batch_code);
    receipt["warehouse_code"] = validated.get("warehouse_code").cloned().unwrap_or(Value::Null);
    receipt["warehouse_name"] = validated.get("warehouse_name").cloned().unwrap_or(Value::Null);
    receipt["location_code"] = validated.get("location_code").cloned().unwrap_or(Value::Null);
    receipt["location_name"] = validated.get("location_name").cloned().unwrap_or(Value::Null);
    receipt["material_name"] = validated.get("material_name").cloned().unwrap_or(Value::Null);
    post_production_in(conn, tenant, user_id, &wo, &receipt, batch_id, &batch_code, locale).await?;
    let finished = util::exec(
        conn,
        "UPDATE wm_production_recpt SET status = 'EXECUTED', batch_id = CAST($3 AS bigint), batch_code = $4, update_by = CAST($5 AS bigint), update_time = now() WHERE recpt_id = CAST($1 AS bigint) AND tenant_id = $2 AND status = 'EXECUTING'",
        &[util::opt(recpt_id), util::opt(tenant), util::opt(batch_id), Some(batch_code.clone()), util::opt(user_id)],
    )
    .await?;
    if finished != 1 {
        return Err(util::bad(locale, "wm.recpt_locked"));
    }
    Ok(json!({
        "recpt_id": recpt_id,
        "recpt_code": receipt.get("recpt_code"),
        "status": "EXECUTED",
        "batch_id": batch_id,
        "batch_code": batch_code,
        "replayed": false
    }))
}

pub async fn recpt_execute(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ProdQuery>,
    Path(recpt_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let result = execute_recpt_inner(&mut tx, &auth.tenant_id, auth.user_id, recpt_id, false, loc).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn recpt_ordinary_execute(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ProdQuery>,
    Path(recpt_id): Path<i64>,
    body: Bytes,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let text = String::from_utf8_lossy(&body).trim().to_string();
    if !text.is_empty() && text != "null" {
        let parsed: Value = serde_json::from_str(&text).map_err(|_| util::bad(loc, "wm.recpt_ordinary_payload"))?;
        match &parsed {
            Value::Null => {}
            Value::Object(map) if map.is_empty() => {}
            _ => return Err(util::bad(loc, "wm.recpt_ordinary_payload")),
        }
    }
    let mut tx = state.pool.begin().await?;
    let result = execute_recpt_inner(&mut tx, &auth.tenant_id, auth.user_id, recpt_id, true, loc).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}
