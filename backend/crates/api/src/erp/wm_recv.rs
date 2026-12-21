//! Day 18 / Batch B-3：erp/wm 第三批 1:1 复刻（原版 4 个控制器 25 个接口 + PDA 4 个控制器 13 个路由）：
//! 物料收货单（WmMaterialReceiveController 13：list/export/get/create/update/remove/submit/shelf/execute/proc/serial-location/purchase-writeback GET+PUT）、
//! 收货行（WmMaterialReceiveLineController 6）、收货上架明细（WmMaterialReceiveDetailController 6），
//! 以及 PDA 收货（AppPdaReceiveController 5）、PDA 盘点（AppPdaStocktakingController 6 路由，复用盘点计划核心）、
//! PDA 基础数据同步（AppPdaBasedataController 1）、PDA 待办汇总（AppPdaTodoController 1）。

use std::collections::HashMap;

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
use super::wm_master::{
    fetch_detail, int_of, json_array, merge_obj, page_json, parse_ids, parse_optional_json, raw_value, txt, xlsx_response,
};

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RecvQuery {
    pub lang: Option<String>,
    pub page: Option<i64>,
    pub page_num: Option<i64>,
    #[serde(alias = "page_size")]
    pub page_size: Option<i64>,
    pub keyword: Option<String>,
    pub status: Option<String>,
    #[serde(alias = "warehouse_id")]
    pub warehouse_id: Option<i64>,
    #[serde(alias = "material_id")]
    pub material_id: Option<i64>,
    #[serde(alias = "receive_id")]
    pub receive_id: Option<i64>,
    #[serde(alias = "line_id")]
    pub line_id: Option<i64>,
    #[serde(alias = "select_flow_id")]
    pub select_flow_id: Option<i64>,
}

impl RecvQuery {
    fn paging(&self) -> (i64, i64) {
        let page = self.page.or(self.page_num).unwrap_or(1).max(1);
        let size = self.page_size.unwrap_or(10).clamp(1, 200);
        (page, size)
    }
    fn kw(&self) -> Option<String> {
        self.keyword
            .as_ref()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    }
    fn st(&self) -> Option<String> {
        self.status
            .as_ref()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    }
}

fn val_text(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    }
}

fn micro_val(value: Option<&Value>) -> Option<i128> {
    val_text(value).and_then(|text| util::parse_scaled(&text, 6))
}

fn int_val(value: Option<&Value>) -> Option<i64> {
    val_text(value).and_then(|v| v.parse::<i64>().ok())
}

fn micro_row(row: &Value, key: &str) -> i128 {
    micro_val(row.get(key)).unwrap_or(0)
}

fn scale4_ok(micro: i128) -> bool {
    micro > 0 && micro % 100 == 0
}

async fn json_arr(conn: &mut PgConnection, sql: &str, binds: &[Option<String>]) -> Result<Vec<Value>, ApiError> {
    Ok(json_array(conn, sql, binds).await?)
}

// ---------------------------------------------------------------------------
// 收货单/行/明细 SQL
// ---------------------------------------------------------------------------

const RECV_COLS: &str = "r.receive_id, r.receive_code, r.receive_name, r.iqc_id, r.iqc_code, r.iqc_status, r.notice_id, r.notice_code, \
    r.pur_id, r.pur_code, r.vendor_id, r.vendor_code, r.vendor_name, r.vendor_nick, r.warehouse_id, r.warehouse_code, r.warehouse_name, \
    r.area_id, r.area_code, r.area_name, r.location_id, r.location_code, r.location_name, r.receive_date, r.status, r.select_flow_id, \
    r.attr1, r.attr2, r.remark, r.shelf_by, r.shelf_time, r.create_time, \
    (SELECT COUNT(*)::int FROM wm_material_receive_line l WHERE l.receive_id = r.receive_id AND l.del_flag = '0') AS line_count, \
    (SELECT COUNT(*)::int FROM wm_material_receive_detail d WHERE d.receive_id = r.receive_id AND d.del_flag = '0') AS detail_count, \
    (SELECT COALESCE(SUM(l.quantity_received), 0) FROM wm_material_receive_line l WHERE l.receive_id = r.receive_id AND l.del_flag = '0') AS total_qty";

const RECV_FILTER: &str = "r.del_flag = '0' AND r.tenant_id = $1 \
    AND (CAST($2 AS text) IS NULL OR r.receive_code ILIKE '%' || $2 || '%' OR r.receive_name ILIKE '%' || $2 || '%' \
         OR COALESCE(r.vendor_name, '') ILIKE '%' || $2 || '%' OR COALESCE(r.pur_code, '') ILIKE '%' || $2 || '%' \
         OR COALESCE(r.notice_code, '') ILIKE '%' || $2 || '%' OR COALESCE(r.warehouse_name, '') ILIKE '%' || $2 || '%') \
    AND (CAST($3 AS text) IS NULL OR r.status = $3)";

const RECV_DETAIL: &str = "SELECT row_to_json(t)::text FROM (SELECT r.receive_id, r.receive_code, r.receive_name, r.iqc_id, r.iqc_code, r.iqc_status, r.notice_id, r.notice_code, r.pur_id, r.pur_code, r.vendor_id, r.vendor_code, r.vendor_name, r.vendor_nick, r.warehouse_id, r.warehouse_code, r.warehouse_name, r.area_id, r.area_code, r.area_name, r.location_id, r.location_code, r.location_name, r.receive_date, r.status, r.select_flow_id, r.attr1, r.attr2, r.remark, r.shelf_by, r.shelf_time, r.create_time, (SELECT COUNT(*)::int FROM wm_material_receive_line l WHERE l.receive_id = r.receive_id AND l.del_flag = '0') AS line_count, (SELECT COUNT(*)::int FROM wm_material_receive_detail d WHERE d.receive_id = r.receive_id AND d.del_flag = '0') AS detail_count, (SELECT COALESCE(SUM(l.quantity_received), 0) FROM wm_material_receive_line l WHERE l.receive_id = r.receive_id AND l.del_flag = '0') AS total_qty FROM wm_material_receive r WHERE r.del_flag = '0' AND r.tenant_id = $1 AND r.receive_id = CAST($2 AS bigint)) t";

const LINE_COLS: &str = "l.line_id, l.receive_id, r.receive_code, l.source_doc_line_id, l.purchase_line_id, l.material_id, l.material_code, \
    l.material_name, l.material_spec, l.base_uom_id, l.base_uom_name, l.quantity_received, l.batch_id, l.batch_code, l.warehouse_id, \
    l.warehouse_code, l.warehouse_name, l.area_id, l.area_code, l.area_name, l.location_id, l.location_code, l.location_name, l.remark, \
    l.notice_line_id, l.create_time";

const LINE_FROM: &str = "wm_material_receive_line l LEFT JOIN wm_material_receive r ON r.receive_id = l.receive_id";

const LINE_DETAIL: &str = "SELECT row_to_json(t)::text FROM (SELECT l.line_id, l.receive_id, r.receive_code, l.source_doc_line_id, l.purchase_line_id, l.material_id, l.material_code, l.material_name, l.material_spec, l.base_uom_id, l.base_uom_name, l.quantity_received, l.batch_id, l.batch_code, l.warehouse_id, l.warehouse_code, l.warehouse_name, l.area_id, l.area_code, l.area_name, l.location_id, l.location_code, l.location_name, l.remark, l.notice_line_id, l.create_time FROM wm_material_receive_line l LEFT JOIN wm_material_receive r ON r.receive_id = l.receive_id WHERE l.del_flag = '0' AND l.tenant_id = $1 AND l.line_id = CAST($2 AS bigint)) t";

const DETAIL_COLS: &str = "d.detail_id, d.line_id, d.receive_id, r.receive_code, d.material_id, d.material_code, d.material_name, d.material_spec, \
    d.base_uom_id, d.base_uom_name, d.quantity, d.batch_id, d.batch_code, d.warehouse_id, d.warehouse_code, d.warehouse_name, d.area_id, \
    d.area_code, d.area_name, d.location_id, d.location_code, d.location_name, d.sn_id, d.sn_code, d.remark, d.create_time";

const DETAIL_FROM: &str = "wm_material_receive_detail d LEFT JOIN wm_material_receive r ON r.receive_id = d.receive_id";

const DETAIL_ONE: &str = "SELECT row_to_json(t)::text FROM (SELECT d.detail_id, d.line_id, d.receive_id, r.receive_code, d.material_id, d.material_code, d.material_name, d.material_spec, d.base_uom_id, d.base_uom_name, d.quantity, d.batch_id, d.batch_code, d.warehouse_id, d.warehouse_code, d.warehouse_name, d.area_id, d.area_code, d.area_name, d.location_id, d.location_code, d.location_name, d.sn_id, d.sn_code, d.remark, d.create_time FROM wm_material_receive_detail d LEFT JOIN wm_material_receive r ON r.receive_id = d.receive_id WHERE d.del_flag = '0' AND d.tenant_id = $1 AND d.detail_id = CAST($2 AS bigint)) t";

async fn recv_lines(conn: &mut PgConnection, tenant: &str, receive_id: i64) -> Result<Vec<Value>, ApiError> {
    Ok(util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, receive_id, source_doc_line_id, purchase_line_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, quantity_received, batch_id, batch_code, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, remark, notice_line_id FROM wm_material_receive_line WHERE del_flag = '0' AND tenant_id = $2 AND receive_id = CAST($1 AS bigint) ORDER BY line_id) t",
        &[util::opt(receive_id), util::opt(tenant)],
    )
    .await?)
}

async fn recv_details(conn: &mut PgConnection, tenant: &str, receive_id: i64) -> Result<Vec<Value>, ApiError> {
    Ok(util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT detail_id, line_id, receive_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, quantity, batch_id, batch_code, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, sn_id, sn_code, remark FROM wm_material_receive_detail WHERE del_flag = '0' AND tenant_id = $2 AND receive_id = CAST($1 AS bigint) ORDER BY detail_id) t",
        &[util::opt(receive_id), util::opt(tenant)],
    )
    .await?)
}

async fn recv_lines_with_details(conn: &mut PgConnection, tenant: &str, receive_id: i64) -> Result<Vec<Value>, ApiError> {
    let mut lines = recv_lines(conn, tenant, receive_id).await?;
    let details = recv_details(conn, tenant, receive_id).await?;
    let mut map: HashMap<i64, Vec<Value>> = HashMap::new();
    for detail in details {
        let lid = detail.get("line_id").and_then(Value::as_i64).unwrap_or(0);
        map.entry(lid).or_default().push(detail);
    }
    for line in lines.iter_mut() {
        let lid = line.get("line_id").and_then(Value::as_i64).unwrap_or(0);
        line["details"] = json!(map.remove(&lid).unwrap_or_default());
    }
    Ok(lines)
}

async fn recv_full(conn: &mut PgConnection, tenant: &str, locale: Locale, receive_id: i64) -> Result<Value, ApiError> {
    let mut head = fetch_detail(conn, RECV_DETAIL, tenant, receive_id, locale, "bill.not_found").await?;
    head["lines"] = json!(recv_lines_with_details(conn, tenant, receive_id).await?);
    Ok(head)
}

async fn editable_receive(conn: &mut PgConnection, tenant: &str, receive_id: i64, locale: Locale) -> Result<Value, ApiError> {
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT receive_id, receive_code, receive_name, iqc_id, iqc_code, iqc_status, notice_id, notice_code, pur_id, pur_code, vendor_id, vendor_code, vendor_name, vendor_nick, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, status, select_flow_id FROM wm_material_receive WHERE receive_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(receive_id), util::opt(tenant)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "bill.not_found"))?;
    let status = head.get("status").and_then(Value::as_str).unwrap_or("");
    if status != "DRAFT" && status != "REJECTED" {
        return Err(util::bad(locale, "bill.locked"));
    }
    Ok(head)
}

async fn validate_location(
    conn: &mut PgConnection,
    tenant: &str,
    warehouse_id: i64,
    location_id: i64,
    locale: Locale,
) -> Result<Value, ApiError> {
    let row = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT l.location_id, l.location_code, l.location_name, l.area_id, a.area_code, a.area_name, l.warehouse_id, l.enable_flag, l.frozen_flag FROM wm_storage_location l LEFT JOIN wm_storage_area a ON a.area_id = l.area_id AND a.tenant_id = l.tenant_id AND a.del_flag = '0' WHERE l.location_id = CAST($1 AS bigint) AND l.tenant_id = $2 AND l.del_flag = '0') t",
        &[util::opt(location_id), util::opt(tenant)],
    )
    .await?;
    let Some(row) = row else {
        return Err(util::bad(locale, "wm.receive_location_invalid"));
    };
    if row.get("warehouse_id").and_then(Value::as_i64) != Some(warehouse_id)
        || row.get("enable_flag").and_then(Value::as_i64) != Some(1)
        || row.get("frozen_flag").and_then(Value::as_i64) == Some(1)
        || row.get("area_id").map(|v| v.is_null()).unwrap_or(true)
    {
        return Err(util::bad(locale, "wm.receive_location_invalid"));
    }
    Ok(row)
}

async fn warehouse_snapshot(conn: &mut PgConnection, tenant: &str, warehouse_id: i64) -> Result<Value, sqlx::Error> {
    util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT warehouse_id, warehouse_code, warehouse_name FROM wm_warehouse WHERE warehouse_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
        &[util::opt(warehouse_id), util::opt(tenant)],
    )
    .await
    .map(|row| row.unwrap_or(Value::Null))
}

async fn material_snapshot(conn: &mut PgConnection, tenant: &str, material_id: i64) -> Result<Value, sqlx::Error> {
    util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT material_id, material_code, material_name, material_spec, base_uom_id, is_serial_manage, is_batch_manage, (SELECT u.uom_name FROM bd_unit_of_measure u WHERE CAST(u.uom_id AS text) = CAST(m.base_uom_id AS text) AND u.tenant_id = m.tenant_id AND u.del_flag = '0' LIMIT 1) AS base_uom_name FROM bd_material m WHERE material_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
        &[util::opt(material_id), util::opt(tenant)],
    )
    .await
    .map(|row| row.unwrap_or(Value::Null))
}

async fn insert_line(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    head: &Value,
    body: &Value,
    locale: Locale,
) -> Result<i64, ApiError> {
    let material_id = int_of(body, "material_id").ok_or_else(|| util::bad(locale, "bill.required"))?;
    let mat = material_snapshot(conn, tenant, material_id).await?;
    if mat.is_null() {
        return Err(util::bad(locale, "wm.material_not_found"));
    }
    let qty_raw = txt(body, "quantity_received").ok_or_else(|| util::bad(locale, "bill.required"))?;
    let qty = util::parse_scaled(&qty_raw, 6).ok_or_else(|| util::bad(locale, "wm.qty_invalid"))?;
    if !scale4_ok(qty) {
        return Err(util::bad(locale, "wm.qty_invalid"));
    }
    let wh_id = int_of(body, "warehouse_id")
        .or_else(|| int_val(head.get("warehouse_id")))
        .unwrap_or(0);
    let mut loc_id = int_of(body, "location_id").or_else(|| int_val(head.get("location_id")));
    let mut area_id = int_of(body, "area_id").or_else(|| int_val(head.get("area_id")));
    let mut area_code = txt(body, "area_code").or_else(|| head.get("area_code").and_then(Value::as_str).map(str::to_string));
    let mut area_name = txt(body, "area_name").or_else(|| head.get("area_name").and_then(Value::as_str).map(str::to_string));
    let mut loc_code = txt(body, "location_code");
    let mut loc_name = txt(body, "location_name");
    if let Some(lid) = loc_id {
        let loc = validate_location(conn, tenant, wh_id, lid, locale).await?;
        area_id = loc.get("area_id").and_then(Value::as_i64);
        area_code = loc.get("area_code").and_then(Value::as_str).map(str::to_string);
        area_name = loc.get("area_name").and_then(Value::as_str).map(str::to_string);
        loc_id = Some(lid);
        loc_code = loc.get("location_code").and_then(Value::as_str).map(str::to_string);
        loc_name = loc.get("location_name").and_then(Value::as_str).map(str::to_string);
    }
    let line_id = util::next_id(conn, "wm_material_receive_line", "line_id").await?;
    util::exec(
        conn,
        "INSERT INTO wm_material_receive_line (line_id, receive_id, source_doc_line_id, purchase_line_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, quantity_received, batch_id, batch_code, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, remark, notice_line_id, tenant_id, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), CAST($2 AS bigint), CAST($3 AS bigint), CAST($4 AS bigint), CAST($5 AS bigint), $6, $7, $8, $9, $10, CAST($11 AS numeric), CAST($12 AS bigint), $13, CAST($14 AS bigint), $15, $16, CAST($17 AS bigint), $18, $19, CAST($20 AS bigint), $21, $22, $23, CAST($24 AS bigint), $25, CAST($26 AS bigint), now(), '0')",
        &[
            util::opt(line_id),
            head.get("receive_id").and_then(Value::as_i64).map(|v| v.to_string()),
            int_of(body, "source_doc_line_id").map(|v| v.to_string()),
            int_of(body, "purchase_line_id").map(|v| v.to_string()),
            util::opt(material_id),
            mat.get("material_code").and_then(Value::as_str).map(str::to_string),
            mat.get("material_name").and_then(Value::as_str).map(str::to_string),
            mat.get("material_spec").and_then(Value::as_str).map(str::to_string),
            txt(body, "base_uom_id").or_else(|| mat.get("base_uom_id").and_then(Value::as_i64).map(|v| v.to_string())),
            txt(body, "base_uom_name").or_else(|| mat.get("base_uom_name").and_then(Value::as_str).map(str::to_string)),
            Some(util::format_scaled(qty, 6)),
            int_of(body, "batch_id").map(|v| v.to_string()),
            txt(body, "batch_code"),
            util::opt(wh_id),
            head.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
            head.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
            area_id.map(|v| v.to_string()),
            area_code,
            area_name,
            loc_id.map(|v| v.to_string()),
            loc_code,
            loc_name,
            txt(body, "remark"),
            int_of(body, "notice_line_id").map(|v| v.to_string()),
            util::opt(tenant),
            util::opt(user_id),
        ],
    )
    .await?;
    if let Some(Value::Array(details)) = body.get("details").or_else(|| body.get("wmMaterialReceiveLineDetailList")) {
        for detail in details {
            insert_detail(conn, tenant, user_id, head, None, Some(line_id), detail, locale).await?;
        }
    }
    Ok(line_id)
}

async fn insert_detail(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    head: &Value,
    line_opt: Option<&Value>,
    line_id_override: Option<i64>,
    body: &Value,
    locale: Locale,
) -> Result<i64, ApiError> {
    let line_id = line_id_override
        .or_else(|| int_of(body, "line_id"))
        .ok_or_else(|| util::bad(locale, "bill.required"))?;
    let line = match line_opt {
        Some(line) => line.clone(),
        None => util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT line_id, receive_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, batch_id, batch_code FROM wm_material_receive_line WHERE line_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
            &[util::opt(line_id), util::opt(tenant)],
        )
        .await?
        .ok_or_else(|| util::not_found(locale, "bill.not_found"))?,
    };
    let qty_raw = txt(body, "quantity").ok_or_else(|| util::bad(locale, "bill.required"))?;
    let qty = util::parse_scaled(&qty_raw, 6).ok_or_else(|| util::bad(locale, "wm.qty_invalid"))?;
    if !scale4_ok(qty) {
        return Err(util::bad(locale, "wm.qty_invalid"));
    }
    let wh_id = int_val(line.get("warehouse_id"))
        .or_else(|| int_val(head.get("warehouse_id")))
        .unwrap_or(0);
    let mut loc_id = int_of(body, "location_id");
    let mut area_id = line.get("area_id").and_then(Value::as_i64);
    let mut area_code = line.get("area_code").and_then(Value::as_str).map(str::to_string);
    let mut area_name = line.get("area_name").and_then(Value::as_str).map(str::to_string);
    let mut loc_code = txt(body, "location_code");
    let mut loc_name = txt(body, "location_name");
    if let Some(lid) = loc_id {
        let loc = validate_location(conn, tenant, wh_id, lid, locale).await?;
        area_id = loc.get("area_id").and_then(Value::as_i64);
        area_code = loc.get("area_code").and_then(Value::as_str).map(str::to_string);
        area_name = loc.get("area_name").and_then(Value::as_str).map(str::to_string);
        loc_id = Some(lid);
        loc_code = loc.get("location_code").and_then(Value::as_str).map(str::to_string);
        loc_name = loc.get("location_name").and_then(Value::as_str).map(str::to_string);
    }
    let detail_id = util::next_id(conn, "wm_material_receive_detail", "detail_id").await?;
    let receive_id = line.get("receive_id").and_then(Value::as_i64).unwrap_or(0);
    util::exec(
        conn,
        "INSERT INTO wm_material_receive_detail (detail_id, line_id, receive_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, quantity, batch_id, batch_code, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, sn_id, sn_code, remark, tenant_id, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), CAST($2 AS bigint), CAST($3 AS bigint), CAST($4 AS bigint), $5, $6, $7, $8, $9, CAST($10 AS numeric), CAST($11 AS bigint), $12, CAST($13 AS bigint), $14, $15, CAST($16 AS bigint), $17, $18, CAST($19 AS bigint), $20, $21, CAST($22 AS bigint), $23, $24, $25, CAST($26 AS bigint), now(), '0')",
        &[
            util::opt(detail_id),
            util::opt(line_id),
            util::opt(receive_id),
            line.get("material_id").and_then(Value::as_i64).map(|v| v.to_string()),
            line.get("material_code").and_then(Value::as_str).map(str::to_string),
            line.get("material_name").and_then(Value::as_str).map(str::to_string),
            line.get("material_spec").and_then(Value::as_str).map(str::to_string),
            line.get("base_uom_id").and_then(Value::as_str).map(str::to_string),
            line.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
            Some(util::format_scaled(qty, 6)),
            txt(body, "batch_id").or_else(|| line.get("batch_id").and_then(Value::as_i64).map(|v| v.to_string())),
            txt(body, "batch_code").or_else(|| line.get("batch_code").and_then(Value::as_str).map(str::to_string)),
            util::opt(wh_id),
            line.get("warehouse_code").and_then(Value::as_str).or_else(|| head.get("warehouse_code").and_then(Value::as_str)).map(str::to_string),
            line.get("warehouse_name").and_then(Value::as_str).or_else(|| head.get("warehouse_name").and_then(Value::as_str)).map(str::to_string),
            area_id.map(|v| v.to_string()),
            area_code,
            area_name,
            loc_id.map(|v| v.to_string()),
            loc_code,
            loc_name,
            int_of(body, "sn_id").map(|v| v.to_string()),
            txt(body, "sn_code"),
            txt(body, "remark"),
            util::opt(tenant),
            util::opt(user_id),
        ],
    )
    .await?;
    Ok(detail_id)
}

async fn recv_header_fields(conn: &mut PgConnection, tenant: &str, locale: Locale, body: &Value) -> Result<Vec<Option<String>>, ApiError> {
    let receive_name = txt(body, "receive_name").ok_or_else(|| util::bad(locale, "bill.required"))?;
    let warehouse_id = int_of(body, "warehouse_id").ok_or_else(|| util::bad(locale, "bill.required"))?;
    let wh = warehouse_snapshot(conn, tenant, warehouse_id).await?;
    if wh.is_null() {
        return Err(util::bad(locale, "wm.warehouse_not_found"));
    }
    let mut loc_id = int_of(body, "location_id");
    let mut area_id = int_of(body, "area_id");
    let mut area_code = txt(body, "area_code");
    let mut area_name = txt(body, "area_name");
    let mut loc_code = txt(body, "location_code");
    let mut loc_name = txt(body, "location_name");
    if let Some(lid) = loc_id {
        let loc = validate_location(conn, tenant, warehouse_id, lid, locale).await?;
        area_id = loc.get("area_id").and_then(Value::as_i64);
        area_code = loc.get("area_code").and_then(Value::as_str).map(str::to_string);
        area_name = loc.get("area_name").and_then(Value::as_str).map(str::to_string);
        loc_code = loc.get("location_code").and_then(Value::as_str).map(str::to_string);
        loc_name = loc.get("location_name").and_then(Value::as_str).map(str::to_string);
        loc_id = Some(lid);
    }
    let receive_date = util::resolve_date(locale, txt(body, "receive_date").as_deref())?;
    Ok(vec![
        Some(receive_name),
        txt(body, "receive_code"),
        int_of(body, "iqc_id").map(|v| v.to_string()),
        txt(body, "iqc_code"),
        txt(body, "iqc_status"),
        int_of(body, "notice_id").map(|v| v.to_string()),
        txt(body, "notice_code"),
        int_of(body, "pur_id").map(|v| v.to_string()),
        txt(body, "pur_code"),
        int_of(body, "vendor_id").map(|v| v.to_string()),
        txt(body, "vendor_code"),
        txt(body, "vendor_name"),
        txt(body, "vendor_nick"),
        Some(warehouse_id.to_string()),
        wh.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
        wh.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
        area_id.map(|v| v.to_string()),
        area_code,
        area_name,
        loc_id.map(|v| v.to_string()),
        loc_code,
        loc_name,
        Some(receive_date),
        int_of(body, "select_flow_id").map(|v| v.to_string()),
        txt(body, "remark"),
    ])
}

// ---------------------------------------------------------------------------
// 收货单头：13 个接口
// ---------------------------------------------------------------------------

pub async fn receive_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<RecvQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let kw = q.kw();
    let st = q.st();
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM wm_material_receive r WHERE {RECV_FILTER}"),
        &[util::opt(&auth.tenant_id), kw.clone(), st.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let items = util::rows(
        &mut conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT {RECV_COLS} FROM wm_material_receive r WHERE {RECV_FILTER} ORDER BY r.receive_id DESC LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) t"),
        &[util::opt(&auth.tenant_id), kw, st, util::opt(size), util::opt((page - 1) * size)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn receive_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<RecvQuery>,
) -> Result<Response, ApiError> {
    let kw = q.kw();
    let st = q.st();
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT {RECV_COLS} FROM wm_material_receive r WHERE {RECV_FILTER} ORDER BY r.receive_id DESC LIMIT 5000) t"),
        &[util::opt(&auth.tenant_id), kw, st],
    )
    .await?;
    let cols = [
        ("receive_code", "receive_code"),
        ("receive_name", "receive_name"),
        ("vendor_name", "vendor_name"),
        ("pur_code", "pur_code"),
        ("warehouse_name", "warehouse_name"),
        ("receive_date", "receive_date"),
        ("status", "status"),
        ("line_count", "line_count"),
        ("total_qty", "total_qty"),
        ("remark", "remark"),
    ];
    xlsx_response(&rows, &cols, "receives", "receives.xlsx").await
}

pub async fn receive_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RecvQuery>,
    Path(receive_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    Ok(Json(ApiEnvelope::ok(recv_full(&mut conn, &auth.tenant_id, loc, receive_id).await?)))
}

pub async fn receive_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RecvQuery>,
    Json(mut body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    if txt(&body, "receive_code").is_none() {
        let prefix = format!("RC{}", chrono::Utc::now().format("%Y%m%d"));
        let code = util::next_doc_no(conn, "wm_material_receive", "receive_code", &prefix).await?;
        body["receive_code"] = json!(code);
    }
    let f = recv_header_fields(conn, &auth.tenant_id, loc, &body).await?;
    let id = util::next_id(conn, "wm_material_receive", "receive_id").await?;
    util::exec(
        conn,
        "INSERT INTO wm_material_receive (receive_id, receive_code, receive_name, iqc_id, iqc_code, iqc_status, notice_id, notice_code, pur_id, pur_code, vendor_id, vendor_code, vendor_name, vendor_nick, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, receive_date, status, select_flow_id, remark, tenant_id, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, $6, CAST($7 AS bigint), $8, CAST($9 AS bigint), $10, CAST($11 AS bigint), $12, $13, $14, CAST($15 AS bigint), $16, $17, CAST($18 AS bigint), $19, $20, CAST($21 AS bigint), $22, $23, CAST($24 AS timestamptz), 'DRAFT', CAST($25 AS bigint), $26, $27, CAST($28 AS bigint), now(), '0')",
        &[
            util::opt(id),
            f[1].clone(),
            f[0].clone(),
            f[2].clone(),
            f[3].clone(),
            f[4].clone(),
            f[5].clone(),
            f[6].clone(),
            f[7].clone(),
            f[8].clone(),
            f[9].clone(),
            f[10].clone(),
            f[11].clone(),
            f[12].clone(),
            f[13].clone(),
            f[14].clone(),
            f[15].clone(),
            f[16].clone(),
            f[17].clone(),
            f[18].clone(),
            f[19].clone(),
            f[20].clone(),
            f[21].clone(),
            f[22].clone(),
            f[23].clone(),
            f[24].clone(),
            util::opt(&auth.tenant_id),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let head = json!({"receive_id": id, "warehouse_id": f[13], "warehouse_code": f[14], "warehouse_name": f[15], "area_id": f[16], "area_code": f[17], "area_name": f[18], "location_id": f[19], "location_code": f[20], "location_name": f[21]});
    if let Some(Value::Array(lines)) = body.get("lines").or_else(|| body.get("wmMaterialReceiveLineList")) {
        for line in lines {
            insert_line(conn, &auth.tenant_id, auth.user_id, &head, line, loc).await?;
        }
    }
    let row = recv_full(conn, &auth.tenant_id, loc, id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn receive_update(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RecvQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let id = int_of(&body, "receive_id").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let current = editable_receive(conn, &auth.tenant_id, id, loc).await?;
    let merged = merge_obj(
        &body,
        &current,
        &[
            "receive_code", "receive_name", "iqc_id", "iqc_code", "iqc_status", "notice_id", "notice_code", "pur_id", "pur_code",
            "vendor_id", "vendor_code", "vendor_name", "vendor_nick", "warehouse_id", "area_id", "area_code", "area_name", "location_id",
            "location_code", "location_name", "receive_date", "select_flow_id", "remark",
        ],
    );
    let f = recv_header_fields(conn, &auth.tenant_id, loc, &merged).await?;
    util::exec(
        conn,
        "UPDATE wm_material_receive SET receive_code = $3, receive_name = $4, iqc_id = CAST($5 AS bigint), iqc_code = $6, iqc_status = $7, notice_id = CAST($8 AS bigint), notice_code = $9, pur_id = CAST($10 AS bigint), pur_code = $11, vendor_id = CAST($12 AS bigint), vendor_code = $13, vendor_name = $14, vendor_nick = $15, warehouse_id = CAST($16 AS bigint), warehouse_code = $17, warehouse_name = $18, area_id = CAST($19 AS bigint), area_code = $20, area_name = $21, location_id = CAST($22 AS bigint), location_code = $23, location_name = $24, receive_date = CAST($25 AS timestamptz), select_flow_id = CAST($26 AS bigint), remark = $27, update_by = CAST($28 AS bigint), update_time = now() WHERE receive_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[
            util::opt(id),
            util::opt(&auth.tenant_id),
            f[1].clone(),
            f[0].clone(),
            f[2].clone(),
            f[3].clone(),
            f[4].clone(),
            f[5].clone(),
            f[6].clone(),
            f[7].clone(),
            f[8].clone(),
            f[9].clone(),
            f[10].clone(),
            f[11].clone(),
            f[12].clone(),
            f[13].clone(),
            f[14].clone(),
            f[15].clone(),
            f[16].clone(),
            f[17].clone(),
            f[18].clone(),
            f[19].clone(),
            f[20].clone(),
            f[21].clone(),
            f[22].clone(),
            f[23].clone(),
            f[24].clone(),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    if let Some(Value::Array(lines)) = body.get("lines").or_else(|| body.get("wmMaterialReceiveLineList")) {
        util::exec(conn, "DELETE FROM wm_material_receive_detail WHERE receive_id = CAST($1 AS bigint) AND tenant_id = $2", &[util::opt(id), util::opt(&auth.tenant_id)]).await?;
        util::exec(conn, "DELETE FROM wm_material_receive_line WHERE receive_id = CAST($1 AS bigint) AND tenant_id = $2", &[util::opt(id), util::opt(&auth.tenant_id)]).await?;
        let head = json!({"receive_id": id, "warehouse_id": f[13], "warehouse_code": f[14], "warehouse_name": f[15], "area_id": f[16], "area_code": f[17], "area_name": f[18], "location_id": f[19], "location_code": f[20], "location_name": f[21]});
        for line in lines {
            insert_line(conn, &auth.tenant_id, auth.user_id, &head, line, loc).await?;
        }
    }
    let row = recv_full(conn, &auth.tenant_id, loc, id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn receive_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RecvQuery>,
    Path(ids): Path<String>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let ids = parse_ids(&ids, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    for id in &ids {
        editable_receive(conn, &auth.tenant_id, *id, loc).await?;
    }
    let mut deleted = 0u64;
    for id in &ids {
        util::exec(conn, "UPDATE wm_material_receive_detail SET del_flag = '1', update_time = now() WHERE receive_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'", &[util::opt(id), util::opt(&auth.tenant_id)]).await?;
        util::exec(conn, "UPDATE wm_material_receive_line SET del_flag = '1', update_time = now() WHERE receive_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'", &[util::opt(id), util::opt(&auth.tenant_id)]).await?;
        deleted += util::exec(
            conn,
            "UPDATE wm_material_receive SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() WHERE receive_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
            &[util::opt(id), util::opt(&auth.tenant_id), util::opt(auth.user_id)],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": deleted}))))
}

pub async fn receive_submit(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RecvQuery>,
    Path(receive_id): Path<i64>,
    raw: Bytes,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let body = parse_optional_json(&raw);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT receive_id, receive_code, status, select_flow_id FROM wm_material_receive WHERE receive_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(receive_id), util::opt(&auth.tenant_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    let status = head.get("status").and_then(Value::as_str).unwrap_or("");
    if status != "DRAFT" && status != "REJECTED" {
        return Err(util::bad(loc, "bill.locked"));
    }
    let flow = int_of(&body, "select_flow_id")
        .or(q.select_flow_id)
        .or_else(|| head.get("select_flow_id").and_then(Value::as_i64))
        .ok_or_else(|| util::bad(loc, "wm.flow_required"))?;
    let proc_id = format!("RC-{receive_id}-{flow}");
    util::exec(
        conn,
        "UPDATE wm_material_receive SET status = 'APPROVED', select_flow_id = CAST($3 AS bigint), attr1 = $4, update_by = CAST($5 AS bigint), update_time = now() WHERE receive_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[
            util::opt(receive_id),
            util::opt(&auth.tenant_id),
            util::opt(flow),
            util::opt(&proc_id),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "receive_id": receive_id,
        "status": "APPROVED",
        "select_flow_id": flow,
        "proc_ins_id": proc_id,
    }))))
}

fn shelf_line_map(body: &Value) -> (Option<i64>, HashMap<i64, i64>) {
    let default_location = int_of(body, "location_id").or_else(|| int_of(body, "locationId"));
    let mut map = HashMap::new();
    if let Some(Value::Array(lines)) = body.get("lines").or_else(|| body.get("lineLocations")) {
        for line in lines {
            if let (Some(lid), Some(loc)) = (int_of(line, "line_id").or_else(|| int_of(line, "lineId")), int_of(line, "location_id").or_else(|| int_of(line, "locationId"))) {
                map.insert(lid, loc);
            }
        }
    }
    (default_location, map)
}

async fn receive_shelf_core(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    receive_id: i64,
    body: &Value,
    locale: Locale,
) -> Result<Value, ApiError> {
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT receive_id, receive_code, notice_id, iqc_id, iqc_status, warehouse_id, warehouse_code, warehouse_name, status FROM wm_material_receive WHERE receive_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(receive_id), util::opt(tenant)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "bill.not_found"))?;
    if head.get("status").and_then(Value::as_str) != Some("APPROVED") {
        return Err(util::bad(locale, "bill.locked"));
    }
    let wh_id = head.get("warehouse_id").and_then(Value::as_i64).unwrap_or(0);
    let lines = recv_lines(conn, tenant, receive_id).await?;
    if lines.is_empty() {
        return Err(util::bad(locale, "bill.lines_required"));
    }
    let (default_loc, loc_map) = shelf_line_map(body);
    let mut first_location: Option<Value> = None;
    for line in &lines {
        let line_id = line.get("line_id").and_then(Value::as_i64).unwrap_or(0);
        let qty = micro_row(line, "quantity_received");
        if qty <= 0 || qty % 100 != 0 {
            return Err(util::bad(locale, "wm.qty_invalid"));
        }
        let mut details = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT detail_id, line_id, receive_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, quantity, batch_id, batch_code, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, sn_id, sn_code FROM wm_material_receive_detail WHERE line_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' ORDER BY detail_id FOR UPDATE) t",
            &[util::opt(line_id), util::opt(tenant)],
        )
        .await?;
        if details.is_empty() {
            let Some(loc_id) = loc_map.get(&line_id).copied().or(default_loc) else {
                return Err(util::bad(locale, "wm.receive_detail_required"));
            };
            let location = validate_location(conn, tenant, wh_id, loc_id, locale).await?;
            let detail_id = util::next_id(conn, "wm_material_receive_detail", "detail_id").await?;
            util::exec(
                conn,
                "INSERT INTO wm_material_receive_detail (detail_id, line_id, receive_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, quantity, batch_id, batch_code, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, tenant_id, create_by, create_time, del_flag) \
                 VALUES (CAST($1 AS bigint), CAST($2 AS bigint), CAST($3 AS bigint), CAST($4 AS bigint), $5, $6, $7, $8, $9, CAST($10 AS numeric), CAST($11 AS bigint), $12, CAST($13 AS bigint), $14, $15, CAST($16 AS bigint), $17, $18, CAST($19 AS bigint), $20, $21, $22, CAST($23 AS bigint), now(), '0')",
                &[
                    util::opt(detail_id),
                    util::opt(line_id),
                    util::opt(receive_id),
                    line.get("material_id").and_then(Value::as_i64).map(|v| v.to_string()),
                    line.get("material_code").and_then(Value::as_str).map(str::to_string),
                    line.get("material_name").and_then(Value::as_str).map(str::to_string),
                    line.get("material_spec").and_then(Value::as_str).map(str::to_string),
                    line.get("base_uom_id").and_then(Value::as_str).map(str::to_string),
                    line.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
                    Some(util::format_scaled(qty, 6)),
                    line.get("batch_id").and_then(Value::as_i64).map(|v| v.to_string()),
                    line.get("batch_code").and_then(Value::as_str).map(str::to_string),
                    util::opt(wh_id),
                    head.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
                    head.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
                    location.get("area_id").and_then(Value::as_i64).map(|v| v.to_string()),
                    location.get("area_code").and_then(Value::as_str).map(str::to_string),
                    location.get("area_name").and_then(Value::as_str).map(str::to_string),
                    util::opt(loc_id),
                    location.get("location_code").and_then(Value::as_str).map(str::to_string),
                    location.get("location_name").and_then(Value::as_str).map(str::to_string),
                    util::opt(tenant),
                    util::opt(user_id),
                ],
            )
            .await?;
            first_location.get_or_insert(location);
        } else {
            let mut sum = 0i128;
            for detail in details.iter_mut() {
                let dq = micro_row(detail, "quantity");
                sum += dq;
                let detail_id = detail.get("detail_id").and_then(Value::as_i64).unwrap_or(0);
                let existing_loc = detail.get("location_id").and_then(Value::as_i64);
                let target_loc = match existing_loc {
                    Some(lid) => lid,
                    None => loc_map.get(&line_id).copied().or(default_loc).ok_or_else(|| util::bad(locale, "wm.receive_detail_required"))?,
                };
                let location = validate_location(conn, tenant, wh_id, target_loc, locale).await?;
                if existing_loc.is_none() {
                    util::exec(
                        conn,
                        "UPDATE wm_material_receive_detail SET area_id = CAST($3 AS bigint), area_code = $4, area_name = $5, location_id = CAST($6 AS bigint), location_code = $7, location_name = $8, update_by = CAST($9 AS bigint), update_time = now() WHERE detail_id = CAST($1 AS bigint) AND tenant_id = $2",
                        &[
                            util::opt(detail_id),
                            util::opt(tenant),
                            location.get("area_id").and_then(Value::as_i64).map(|v| v.to_string()),
                            location.get("area_code").and_then(Value::as_str).map(str::to_string),
                            location.get("area_name").and_then(Value::as_str).map(str::to_string),
                            util::opt(target_loc),
                            location.get("location_code").and_then(Value::as_str).map(str::to_string),
                            location.get("location_name").and_then(Value::as_str).map(str::to_string),
                            util::opt(user_id),
                        ],
                    )
                    .await?;
                }
                first_location.get_or_insert(location);
            }
            if sum != qty {
                return Err(util::bad(locale, "wm.receive_detail_qty_mismatch"));
            }
        }
    }
    // IQC 拦截
    if let Some(notice_id) = head.get("notice_id").and_then(Value::as_i64) {
        let blocked = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM wm_arrival_notice_line WHERE notice_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' AND iqc_check = '1' AND COALESCE(iqc_status, '') <> 'QUALIFIED'",
            &[util::opt(notice_id), util::opt(tenant)],
        )
        .await?
        .unwrap_or_else(|| "0".to_string());
        if blocked != "0" {
            return Err(util::bad(locale, "wm.receive_iqc_blocked"));
        }
    } else if head.get("iqc_id").map(|v| !v.is_null()).unwrap_or(false)
        || txt_of_value(head.get("iqc_status")).map(|s| !s.is_empty()).unwrap_or(false)
    {
        if head.get("iqc_status").and_then(Value::as_str) != Some("QUALIFIED") {
            return Err(util::bad(locale, "wm.receive_iqc_blocked"));
        }
    }
    if let Some(location) = first_location {
        util::exec(
            conn,
            "UPDATE wm_material_receive SET status = 'SHELVED', shelf_by = CAST($3 AS bigint), shelf_time = now(), area_id = CAST($4 AS bigint), area_code = $5, area_name = $6, location_id = CAST($7 AS bigint), location_code = $8, location_name = $9, update_by = CAST($3 AS bigint), update_time = now() WHERE receive_id = CAST($1 AS bigint) AND tenant_id = $2",
            &[
                util::opt(receive_id),
                util::opt(tenant),
                util::opt(user_id),
                location.get("area_id").and_then(Value::as_i64).map(|v| v.to_string()),
                location.get("area_code").and_then(Value::as_str).map(str::to_string),
                location.get("area_name").and_then(Value::as_str).map(str::to_string),
                location.get("location_id").and_then(Value::as_i64).map(|v| v.to_string()),
                location.get("location_code").and_then(Value::as_str).map(str::to_string),
                location.get("location_name").and_then(Value::as_str).map(str::to_string),
            ],
        )
        .await?;
    } else {
        util::exec(
            conn,
            "UPDATE wm_material_receive SET status = 'SHELVED', shelf_by = CAST($3 AS bigint), shelf_time = now(), update_by = CAST($3 AS bigint), update_time = now() WHERE receive_id = CAST($1 AS bigint) AND tenant_id = $2",
            &[util::opt(receive_id), util::opt(tenant), util::opt(user_id)],
        )
        .await?;
    }
    Ok(json!({"receive_id": receive_id, "status": "SHELVED"}))
}

fn txt_of_value(value: Option<&Value>) -> Option<String> {
    val_text(value).map(|v| v.trim().to_string())
}

pub async fn receive_shelf(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RecvQuery>,
    Path(receive_id): Path<i64>,
    raw: Bytes,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let body = parse_optional_json(&raw);
    let mut tx = state.pool.begin().await?;
    let result = receive_shelf_core(&mut tx, &auth.tenant_id, auth.user_id, receive_id, &body, loc).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

async fn writeback_apply(
    conn: &mut PgConnection,
    tenant: &str,
    receive: &Value,
) -> Result<Value, ApiError> {
    let receive_id = receive.get("receive_id").and_then(Value::as_i64).unwrap_or(0);
    let pur_id = receive.get("pur_id").and_then(Value::as_i64);
    let Some(order_id) = pur_id else {
        return Ok(json!({"receiveId": receive_id, "purId": null, "state": "NOT_APPLICABLE"}));
    };
    let existing = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT receive_id, order_id, state, attempt_count, applied_at, last_error_code FROM wm_purchase_receive_writeback WHERE tenant_id = $1 AND receive_id = CAST($2 AS bigint) AND state = 'COMPLETED' ORDER BY applied_at DESC NULLS LAST LIMIT 1) t",
        &[util::opt(tenant), util::opt(receive_id)],
    )
    .await?;
    if let Some(row) = existing {
        return Ok(json!({
            "receiveId": receive_id,
            "purId": row.get("order_id"),
            "state": row.get("state"),
            "attemptCount": row.get("attempt_count"),
            "appliedAt": row.get("applied_at"),
            "lastErrorCode": row.get("last_error_code"),
        }));
    }
    let lines = recv_lines(conn, tenant, receive_id).await?;
    for line in &lines {
        let Some(pline_id) = line.get("purchase_line_id").and_then(Value::as_i64) else {
            continue;
        };
        let qty = util::format_scaled(micro_row(line, "quantity_received"), 6);
        util::exec(
            conn,
            "UPDATE pu_purchase_order_line SET received_quantity = COALESCE(received_quantity, 0) + CAST($3 AS numeric), receive_status = CASE WHEN COALESCE(received_quantity, 0) + CAST($3 AS numeric) >= COALESCE(order_quantity, 0) AND COALESCE(order_quantity, 0) > 0 THEN 'FULL' ELSE 'PARTIAL' END, update_time = now() WHERE line_id = CAST($1 AS bigint) AND order_id = CAST($2 AS bigint) AND tenant_id = $4 AND del_flag = '0'",
            &[util::opt(pline_id), util::opt(order_id), Some(qty), util::opt(tenant)],
        )
        .await?;
    }
    util::exec(
        conn,
        "UPDATE pu_purchase_order SET status = CASE WHEN NOT EXISTS (SELECT 1 FROM pu_purchase_order_line l WHERE l.order_id = pu_purchase_order.order_id AND l.tenant_id = $2 AND l.del_flag = '0' AND COALESCE(l.received_quantity, 0) < COALESCE(l.order_quantity, 0)) THEN 'RECEIVED' ELSE 'PARTIAL_RECEIVED' END, update_time = now() WHERE order_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[util::opt(order_id), util::opt(tenant)],
    )
    .await?;
    util::exec(
        conn,
        "DELETE FROM wm_purchase_receive_writeback WHERE tenant_id = $1 AND receive_id = CAST($2 AS bigint)",
        &[util::opt(tenant), util::opt(receive_id)],
    )
    .await?;
    util::exec(
        conn,
        "INSERT INTO wm_purchase_receive_writeback (tenant_id, receive_id, order_id, state, attempt_count, next_attempt_at, applied_at) VALUES ($1, CAST($2 AS bigint), CAST($3 AS bigint), 'COMPLETED', 1, now(), now())",
        &[util::opt(tenant), util::opt(receive_id), util::opt(order_id)],
    )
    .await?;
    Ok(json!({"receiveId": receive_id, "purId": order_id, "state": "COMPLETED", "attemptCount": 1, "appliedAt": chrono::Utc::now().to_rfc3339()}))
}

pub async fn receive_writeback_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RecvQuery>,
    Path(receive_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let head = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT receive_id, pur_id, status FROM wm_material_receive WHERE receive_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
        &[util::opt(receive_id), util::opt(&auth.tenant_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    let pur_id = head.get("pur_id").and_then(Value::as_i64);
    if pur_id.is_none() {
        return Ok(Json(ApiEnvelope::ok(json!({"receiveId": receive_id, "purId": null, "state": "NOT_APPLICABLE"}))));
    }
    let row = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT receive_id, order_id, state, attempt_count, applied_at, last_error_code FROM wm_purchase_receive_writeback WHERE tenant_id = $1 AND receive_id = CAST($2 AS bigint) ORDER BY applied_at DESC NULLS LAST LIMIT 1) t",
        &[util::opt(&auth.tenant_id), util::opt(receive_id)],
    )
    .await?;
    let data = match row {
        Some(row) => json!({
            "receiveId": receive_id,
            "purId": row.get("order_id"),
            "state": row.get("state"),
            "attemptCount": row.get("attempt_count"),
            "appliedAt": row.get("applied_at"),
            "lastErrorCode": row.get("last_error_code"),
        }),
        None => json!({"receiveId": receive_id, "purId": pur_id, "state": "PENDING", "attemptCount": 0, "appliedAt": null, "lastErrorCode": null}),
    };
    Ok(Json(ApiEnvelope::ok(data)))
}

pub async fn receive_writeback_retry(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RecvQuery>,
    Path(receive_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT receive_id, receive_code, pur_id, status FROM wm_material_receive WHERE receive_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(receive_id), util::opt(&auth.tenant_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    let pur_id = head.get("pur_id").and_then(Value::as_i64);
    if pur_id.is_none() {
        return Err(util::bad(loc, "wm.receive_no_purchase"));
    }
    if head.get("status").and_then(Value::as_str) != Some("FINISHED") {
        return Err(util::bad(loc, "bill.locked"));
    }
    let result = writeback_apply(conn, &auth.tenant_id, &head).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

async fn post_receive_item(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    head: &Value,
    line: &Value,
    item: &Value,
    is_line: bool,
    qty: i128,
    unit_cost: &str,
    locale: Locale,
) -> Result<(), ApiError> {
    let pick = |key: &str| -> Option<String> {
        item.get(key)
            .and_then(|v| if v.is_null() { None } else { val_text(Some(v)) })
            .or_else(|| line.get(key).and_then(|v| if v.is_null() { None } else { val_text(Some(v)) }))
            .or_else(|| head.get(key).and_then(|v| if v.is_null() { None } else { val_text(Some(v)) }))
    };
    let material_id = pick("material_id").and_then(|v| v.parse::<i64>().ok()).ok_or_else(|| util::bad(locale, "bill.required"))?;
    let mat = material_snapshot(conn, tenant, material_id).await?;
    let serial_managed = mat.get("is_serial_manage").and_then(Value::as_i64).unwrap_or(0) == 1
        || mat.get("is_serial_manage").and_then(Value::as_bool).unwrap_or(false);
    let sn_id = pick("sn_id").and_then(|v| v.parse::<i64>().ok());
    let sn_code = pick("sn_code");
    if serial_managed && (sn_id.is_none() && sn_code.is_none()) {
        return Err(util::bad(locale, "wm.serial_required"));
    }
    if serial_managed && qty != 1_000_000 {
        return Err(util::bad(locale, "wm.qty_invalid"));
    }
    let wh_id = pick("warehouse_id").and_then(|v| v.parse::<i64>().ok())
        .or_else(|| head.get("warehouse_id").and_then(Value::as_i64))
        .unwrap_or(0);
    let loc_id = pick("location_id").and_then(|v| v.parse::<i64>().ok());
    let batch_id = pick("batch_id").and_then(|v| v.parse::<i64>().ok());
    let batch_code = pick("batch_code");
    let material_code = pick("material_code");
    let material_name = pick("material_name");
    let material_spec = pick("material_spec");
    let base_uom_id = pick("base_uom_id");
    let base_uom_name = pick("base_uom_name");
    let wh_code = pick("warehouse_code");
    let wh_name = pick("warehouse_name");
    let area_id = pick("area_id").and_then(|v| v.parse::<i64>().ok());
    let area_code = pick("area_code");
    let area_name = pick("area_name");
    let loc_code = pick("location_code");
    let loc_name = pick("location_name");
    let qty_text = util::format_scaled(qty, 6);
    let stock = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT stock_id, stock_quantity, version FROM wm_material_stock WHERE tenant_id = $1 AND del_flag = '0' AND material_id = CAST($2 AS bigint) AND warehouse_id = CAST($3 AS bigint) AND COALESCE(batch_id, 0) = COALESCE(CAST($4 AS bigint), 0) AND COALESCE(batch_code, '') = COALESCE($5, '') AND COALESCE(location_id, 0) = COALESCE(CAST($6 AS bigint), 0) AND COALESCE(sn_id, 0) = COALESCE(CAST($7 AS bigint), 0) AND COALESCE(sn_code, '') = COALESCE($8, '') FOR UPDATE) t",
        &[
            util::opt(tenant),
            util::opt(material_id),
            util::opt(wh_id),
            batch_id.map(|v| v.to_string()),
            batch_code.clone(),
            loc_id.map(|v| v.to_string()),
            sn_id.map(|v| v.to_string()),
            sn_code.clone(),
        ],
    )
    .await?;
    let (stock_id, before) = match stock {
        Some(row) => {
            let sid = row.get("stock_id").and_then(Value::as_i64).unwrap_or(0);
            let before_qty = micro_row(&row, "stock_quantity");
            util::exec(
                conn,
                "UPDATE wm_material_stock SET unit_cost = CASE WHEN COALESCE(stock_quantity, 0) + CAST($2 AS numeric) > 0 THEN ROUND((COALESCE(stock_quantity, 0) * COALESCE(unit_cost, 0) + CAST($2 AS numeric) * CAST($3 AS numeric)) / (COALESCE(stock_quantity, 0) + CAST($2 AS numeric)), 4) ELSE COALESCE(unit_cost, 0) END, total_cost = COALESCE(total_cost, 0) + ROUND(CAST($2 AS numeric) * CAST($3 AS numeric), 2), stock_quantity = COALESCE(stock_quantity, 0) + CAST($2 AS numeric), version = COALESCE(version, 0) + 1, update_time = now() WHERE stock_id = CAST($1 AS bigint) AND tenant_id = $4",
                &[util::opt(sid), Some(qty_text.clone()), Some(unit_cost.to_string()), util::opt(tenant)],
            )
            .await?;
            (sid, before_qty)
        }
        None => {
            let sid = util::next_id(conn, "wm_material_stock", "stock_id").await?;
            util::exec(
                conn,
                "INSERT INTO wm_material_stock (stock_id, tenant_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, batch_id, batch_code, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, sn_id, sn_code, stock_quantity, reserved_quantity, unit_cost, total_cost, frozen_flag, version, tracking_version, create_time, del_flag) \
                 VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, $7, $8, CAST($9 AS bigint), $10, CAST($11 AS bigint), $12, $13, CAST($14 AS bigint), $15, $16, CAST($17 AS bigint), $18, $19, CAST($20 AS bigint), $21, CAST($22 AS numeric), 0, CAST($23 AS numeric), ROUND(CAST($22 AS numeric) * CAST($23 AS numeric), 2), 0, 1, 1, now(), '0')",
                &[
                    util::opt(sid),
                    util::opt(tenant),
                    util::opt(material_id),
                    material_code.clone().or_else(|| mat.get("material_code").and_then(Value::as_str).map(str::to_string)),
                    material_name.clone().or_else(|| mat.get("material_name").and_then(Value::as_str).map(str::to_string)),
                    material_spec.clone().or_else(|| mat.get("material_spec").and_then(Value::as_str).map(str::to_string)),
                    base_uom_id.clone().or_else(|| mat.get("base_uom_id").and_then(Value::as_i64).map(|v| v.to_string())),
                    base_uom_name.clone().or_else(|| mat.get("base_uom_name").and_then(Value::as_str).map(str::to_string)),
                    batch_id.map(|v| v.to_string()),
                    batch_code.clone(),
                    util::opt(wh_id),
                    wh_code.clone(),
                    wh_name.clone(),
                    area_id.map(|v| v.to_string()),
                    area_code.clone(),
                    area_name.clone(),
                    loc_id.map(|v| v.to_string()),
                    loc_code.clone(),
                    loc_name.clone(),
                    sn_id.map(|v| v.to_string()),
                    sn_code.clone(),
                    Some(qty_text.clone()),
                    Some(unit_cost.to_string()),
                ],
            )
            .await?;
            (sid, 0)
        }
    };
    let after = before + qty;
    let tx_id = util::next_id(conn, "wm_material_stock_tx", "tx_id").await?;
    util::exec(
        conn,
        "INSERT INTO wm_material_stock_tx (tx_id, tx_type, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, batch_id, batch_code, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, sn_id, sn_code, source_doc_type, source_doc_id, source_doc_code, source_doc_line_id, material_stock_id, tx_flag, tx_quantity, before_quantity, after_quantity, tx_date, erp_date, unit_cost, tx_amount, tenant_id, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), 'RECEIVE_IN', CAST($2 AS bigint), $3, $4, $5, $6, $7, CAST($8 AS bigint), $9, CAST($10 AS bigint), $11, $12, CAST($13 AS bigint), $14, $15, CAST($16 AS bigint), $17, $18, CAST($19 AS bigint), $20, 'WM_MATERIAL_RECEIVE', CAST($21 AS bigint), $22, CAST($23 AS bigint), CAST($24 AS bigint), 1, CAST($25 AS numeric), CAST($26 AS numeric), CAST($27 AS numeric), now(), now(), CAST($28 AS numeric), ROUND(CAST($25 AS numeric) * CAST($28 AS numeric), 2), $29, CAST($30 AS bigint), now(), '0')",
        &[
            util::opt(tx_id),
            util::opt(material_id),
            material_code.clone().or_else(|| mat.get("material_code").and_then(Value::as_str).map(str::to_string)),
            material_name.clone().or_else(|| mat.get("material_name").and_then(Value::as_str).map(str::to_string)),
            material_spec.clone().or_else(|| mat.get("material_spec").and_then(Value::as_str).map(str::to_string)),
            base_uom_id.clone().or_else(|| mat.get("base_uom_id").and_then(Value::as_i64).map(|v| v.to_string())),
            base_uom_name.clone().or_else(|| mat.get("base_uom_name").and_then(Value::as_str).map(str::to_string)),
            batch_id.map(|v| v.to_string()),
            batch_code.clone(),
            util::opt(wh_id),
            wh_code.clone(),
            wh_name.clone(),
            area_id.map(|v| v.to_string()),
            area_code.clone(),
            area_name.clone(),
            loc_id.map(|v| v.to_string()),
            loc_code.clone(),
            loc_name.clone(),
            sn_id.map(|v| v.to_string()),
            sn_code.clone(),
            head.get("receive_id").and_then(Value::as_i64).map(|v| v.to_string()),
            head.get("receive_code").and_then(Value::as_str).map(str::to_string),
            line.get("line_id").and_then(Value::as_i64).map(|v| v.to_string()),
            util::opt(stock_id),
            Some(qty_text.clone()),
            Some(util::format_scaled(before, 6)),
            Some(util::format_scaled(after, 6)),
            Some(unit_cost.to_string()),
            util::opt(tenant),
            util::opt(user_id),
        ],
    )
    .await?;
    if let Some(sid) = sn_id.or_else(|| sn_code.as_ref().map(|_| 0)) {
        let sn = if sid > 0 {
            util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT sn_id FROM wm_sn WHERE sn_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
                &[util::opt(sid), util::opt(tenant)],
            )
            .await?
        } else {
            util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT sn_id FROM wm_sn WHERE sn_code = $1 AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
                &[sn_code.clone(), util::opt(tenant)],
            )
            .await?
        };
        let sn = sn.ok_or_else(|| util::bad(locale, "wm.sn_not_found"))?;
        let real_sn_id = sn.get("sn_id").and_then(Value::as_i64).unwrap_or(0);
        util::exec(
            conn,
            "UPDATE wm_sn SET stock_id = CAST($3 AS bigint), warehouse_id = CAST($4 AS bigint), warehouse_code = $5, warehouse_name = $6, location_id = CAST($7 AS bigint), location_code = $8, status = 'IN_STOCK', identity_version = COALESCE(identity_version, 0) + 1, update_by = CAST($9 AS bigint), update_time = now() WHERE sn_id = CAST($1 AS bigint) AND tenant_id = $2",
            &[
                util::opt(real_sn_id),
                util::opt(tenant),
                util::opt(stock_id),
                util::opt(wh_id),
                wh_code.clone(),
                wh_name.clone(),
                loc_id.map(|v| v.to_string()),
                loc_code.clone(),
                util::opt(user_id),
            ],
        )
        .await?;
    }
    let _ = is_line;
    Ok(())
}

async fn receive_execute_core(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    receive_id: i64,
    locale: Locale,
) -> Result<Value, ApiError> {
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT receive_id, receive_code, notice_id, pur_id, warehouse_id, warehouse_code, warehouse_name, status FROM wm_material_receive WHERE receive_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(receive_id), util::opt(tenant)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "bill.not_found"))?;
    let status = head.get("status").and_then(Value::as_str).unwrap_or("");
    if status == "FINISHED" {
        return Err(util::bad(locale, "bill.locked"));
    }
    if status != "SHELVED" {
        return Err(util::bad(locale, "bill.locked"));
    }
    let lines = recv_lines(conn, tenant, receive_id).await?;
    if lines.is_empty() {
        return Err(util::bad(locale, "bill.lines_required"));
    }
    let details = recv_details(conn, tenant, receive_id).await?;
    let mut by_line: HashMap<i64, Vec<Value>> = HashMap::new();
    for detail in details {
        by_line.entry(detail.get("line_id").and_then(Value::as_i64).unwrap_or(0)).or_default().push(detail);
    }
    let mut posted = 0i64;
    let mut notice_updates: Vec<(i64, i128)> = Vec::new();
    for line in &lines {
        let line_id = line.get("line_id").and_then(Value::as_i64).unwrap_or(0);
        let line_details = by_line.remove(&line_id).unwrap_or_default();
        let mut unit_cost = String::from("0");
        if let Some(plid) = line.get("purchase_line_id").and_then(Value::as_i64) {
            if let Some(price) = util::scalar(
                conn,
                "SELECT unit_price::text FROM pu_purchase_order_line WHERE line_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
                &[util::opt(plid), util::opt(tenant)],
            )
            .await?
            {
                unit_cost = price;
            }
        }
        if unit_cost == "0" {
            if let Some(mid) = line.get("material_id").and_then(Value::as_i64) {
                if let Some(avg) = util::scalar(
                    conn,
                    "SELECT COALESCE(MAX(unit_cost), 0)::text FROM wm_material_stock WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) AND stock_quantity > 0 AND del_flag = '0'",
                    &[util::opt(tenant), util::opt(mid)],
                )
                .await?
                {
                    unit_cost = avg;
                }
            }
        }
        if line_details.is_empty() {
            let qty = micro_row(line, "quantity_received");
            if qty <= 0 {
                return Err(util::bad(locale, "wm.qty_invalid"));
            }
            post_receive_item(conn, tenant, user_id, &head, line, line, true, qty, &unit_cost, locale).await?;
            if let Some(nlid) = line.get("notice_line_id").and_then(Value::as_i64) {
                notice_updates.push((nlid, qty));
            }
            posted += 1;
        } else {
            let mut line_qty = 0i128;
            for detail in &line_details {
                let qty = micro_row(detail, "quantity");
                line_qty += qty;
                post_receive_item(conn, tenant, user_id, &head, line, detail, false, qty, &unit_cost, locale).await?;
                posted += 1;
            }
            if let Some(nlid) = line.get("notice_line_id").and_then(Value::as_i64) {
                notice_updates.push((nlid, line_qty));
            }
        }
    }
    if let Some(notice_id) = head.get("notice_id").and_then(Value::as_i64) {
        for (nlid, qty) in &notice_updates {
            util::exec(
                conn,
                "UPDATE wm_arrival_notice_line SET received_qty = COALESCE(received_qty, 0) + CAST($3 AS numeric), update_time = now() WHERE line_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
                &[util::opt(nlid), util::opt(tenant), Some(util::format_scaled(*qty, 6))],
            )
            .await?;
        }
        let pending = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM wm_arrival_notice_line WHERE notice_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' AND COALESCE(received_qty, 0) < quantity_arrival",
            &[util::opt(notice_id), util::opt(tenant)],
        )
        .await?
        .unwrap_or_else(|| "0".to_string());
        let notice_status = if pending == "0" { "RECEIVED" } else { "PARTIAL_RECEIVED" };
        util::exec(
            conn,
            "UPDATE wm_arrival_notice SET status = $3, update_by = CAST($4 AS bigint), update_time = now() WHERE notice_id = CAST($1 AS bigint) AND tenant_id = $2 AND status IN ('APPROVED', 'PARTIAL_RECEIVED')",
            &[util::opt(notice_id), util::opt(tenant), Some(notice_status.to_string()), util::opt(user_id)],
        )
        .await?;
    }
    if head.get("pur_id").and_then(Value::as_i64).is_some() {
        let _ = writeback_apply(conn, tenant, &head).await?;
    }
    util::exec(
        conn,
        "UPDATE wm_material_receive SET status = 'FINISHED', update_by = CAST($3 AS bigint), update_time = now() WHERE receive_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(receive_id), util::opt(tenant), util::opt(user_id)],
    )
    .await?;
    Ok(json!({"receive_id": receive_id, "status": "FINISHED", "posted_items": posted}))
}

pub async fn receive_execute(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RecvQuery>,
    Path(receive_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let result = receive_execute_core(&mut tx, &auth.tenant_id, auth.user_id, receive_id, loc).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn receive_proc(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RecvQuery>,
    Path(receive_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let proc = util::scalar(
        &mut conn,
        "SELECT COALESCE(attr1, '') FROM wm_material_receive WHERE receive_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[util::opt(receive_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    match proc {
        Some(value) => Ok(Json(ApiEnvelope::ok(json!(value)))),
        None => Err(util::not_found(loc, "bill.not_found")),
    }
}

pub async fn receive_serial_location(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RecvQuery>,
    Path(receive_id): Path<i64>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT receive_id, warehouse_id, status FROM wm_material_receive WHERE receive_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(receive_id), util::opt(&auth.tenant_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    if head.get("status").and_then(Value::as_str) != Some("FINISHED") {
        return Err(util::bad(loc, "bill.locked"));
    }
    let wh_id = head.get("warehouse_id").and_then(Value::as_i64).unwrap_or(0);
    let detail_id = int_of(&body, "detail_id").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let location_id = int_of(&body, "location_id").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let location = validate_location(conn, &auth.tenant_id, wh_id, location_id, loc).await?;
    let detail = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT detail_id, line_id, material_id, batch_id, location_id, sn_id, sn_code FROM wm_material_receive_detail WHERE detail_id = CAST($1 AS bigint) AND receive_id = CAST($2 AS bigint) AND tenant_id = $3 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(detail_id), util::opt(receive_id), util::opt(&auth.tenant_id)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "bill.lookup_invalid"))?;
    let sn_id = detail.get("sn_id").and_then(Value::as_i64);
    let sn_code = detail.get("sn_code").and_then(Value::as_str).map(str::to_string);
    if sn_id.is_none() && sn_code.is_none() {
        return Err(util::bad(loc, "wm.serial_required"));
    }
    util::exec(
        conn,
        "UPDATE wm_material_receive_detail SET area_id = CAST($3 AS bigint), area_code = $4, area_name = $5, location_id = CAST($6 AS bigint), location_code = $7, location_name = $8, update_by = CAST($9 AS bigint), update_time = now() WHERE detail_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[
            util::opt(detail_id),
            util::opt(&auth.tenant_id),
            location.get("area_id").and_then(Value::as_i64).map(|v| v.to_string()),
            location.get("area_code").and_then(Value::as_str).map(str::to_string),
            location.get("area_name").and_then(Value::as_str).map(str::to_string),
            util::opt(location_id),
            location.get("location_code").and_then(Value::as_str).map(str::to_string),
            location.get("location_name").and_then(Value::as_str).map(str::to_string),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let sn_row = if let Some(sid) = sn_id {
        util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT sn_id, stock_id FROM wm_sn WHERE sn_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
            &[util::opt(sid), util::opt(&auth.tenant_id)],
        )
        .await?
    } else {
        util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT sn_id, stock_id FROM wm_sn WHERE sn_code = $1 AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
            &[sn_code.clone(), util::opt(&auth.tenant_id)],
        )
        .await?
    }
    .ok_or_else(|| util::bad(loc, "wm.sn_not_found"))?;
    let real_sn = sn_row.get("sn_id").and_then(Value::as_i64).unwrap_or(0);
    let stock_id = sn_row.get("stock_id").and_then(Value::as_i64);
    util::exec(
        conn,
        "UPDATE wm_sn SET location_id = CAST($3 AS bigint), location_code = $4, identity_version = COALESCE(identity_version, 0) + 1, update_by = CAST($5 AS bigint), update_time = now() WHERE sn_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[
            util::opt(real_sn),
            util::opt(&auth.tenant_id),
            util::opt(location_id),
            location.get("location_code").and_then(Value::as_str).map(str::to_string),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    if let Some(sid) = stock_id {
        util::exec(
            conn,
            "UPDATE wm_material_stock SET area_id = CAST($3 AS bigint), area_code = $4, area_name = $5, location_id = CAST($6 AS bigint), location_code = $7, location_name = $8, version = COALESCE(version, 0) + 1, update_time = now() WHERE stock_id = CAST($1 AS bigint) AND tenant_id = $2",
            &[
                util::opt(sid),
                util::opt(&auth.tenant_id),
                location.get("area_id").and_then(Value::as_i64).map(|v| v.to_string()),
                location.get("area_code").and_then(Value::as_str).map(str::to_string),
                location.get("area_name").and_then(Value::as_str).map(str::to_string),
                util::opt(location_id),
                location.get("location_code").and_then(Value::as_str).map(str::to_string),
                location.get("location_name").and_then(Value::as_str).map(str::to_string),
            ],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"receive_id": receive_id, "detail_id": detail_id, "location_id": location_id, "sn_id": real_sn}))))
}

// ---------------------------------------------------------------------------
// 收货行 WmMaterialReceiveLineController（6）
// ---------------------------------------------------------------------------

const LINE_FILTER: &str = "l.del_flag = '0' AND l.tenant_id = $1 \
    AND (CAST($2 AS text) IS NULL OR l.material_code ILIKE '%' || $2 || '%' OR COALESCE(l.material_name, '') ILIKE '%' || $2 || '%' \
         OR COALESCE(l.batch_code, '') ILIKE '%' || $2 || '%' OR COALESCE(r.receive_code, '') ILIKE '%' || $2 || '%') \
    AND (CAST($3 AS text) IS NULL OR l.receive_id = CAST($3 AS bigint))";

pub async fn receive_line_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<RecvQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let kw = q.kw();
    let rid = q.receive_id.map(|v| v.to_string());
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM {LINE_FROM} WHERE {LINE_FILTER}"),
        &[util::opt(&auth.tenant_id), kw.clone(), rid.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let items = util::rows(
        &mut conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT {LINE_COLS} FROM {LINE_FROM} WHERE {LINE_FILTER} ORDER BY l.line_id DESC LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) t"),
        &[util::opt(&auth.tenant_id), kw, rid, util::opt(size), util::opt((page - 1) * size)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn receive_line_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<RecvQuery>,
) -> Result<Response, ApiError> {
    let kw = q.kw();
    let rid = q.receive_id.map(|v| v.to_string());
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT {LINE_COLS} FROM {LINE_FROM} WHERE {LINE_FILTER} ORDER BY l.line_id DESC LIMIT 5000) t"),
        &[util::opt(&auth.tenant_id), kw, rid],
    )
    .await?;
    let cols = [
        ("receive_code", "receive_code"),
        ("material_code", "material_code"),
        ("material_name", "material_name"),
        ("material_spec", "material_spec"),
        ("base_uom_name", "base_uom_name"),
        ("quantity_received", "quantity_received"),
        ("batch_code", "batch_code"),
        ("location_code", "location_code"),
        ("remark", "remark"),
    ];
    xlsx_response(&rows, &cols, "receive_lines", "receive-lines.xlsx").await
}

pub async fn receive_line_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RecvQuery>,
    Path(line_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let row = fetch_detail(&mut conn, LINE_DETAIL, &auth.tenant_id, line_id, loc, "bill.not_found").await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn receive_line_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RecvQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let receive_id = int_of(&body, "receive_id").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = editable_receive(conn, &auth.tenant_id, receive_id, loc).await?;
    let line_id = insert_line(conn, &auth.tenant_id, auth.user_id, &head, &body, loc).await?;
    let row = fetch_detail(conn, LINE_DETAIL, &auth.tenant_id, line_id, loc, "bill.not_found").await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn receive_line_update(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RecvQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let line_id = int_of(&body, "line_id").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let current = fetch_detail(conn, LINE_DETAIL, &auth.tenant_id, line_id, loc, "bill.not_found").await?;
    let receive_id = current.get("receive_id").and_then(Value::as_i64).unwrap_or(0);
    let head = editable_receive(conn, &auth.tenant_id, receive_id, loc).await?;
    let merged = merge_obj(
        &body,
        &current,
        &["material_id", "material_code", "material_name", "material_spec", "base_uom_id", "base_uom_name", "quantity_received", "batch_id", "batch_code", "warehouse_id", "area_id", "area_code", "area_name", "location_id", "location_code", "location_name", "remark", "purchase_line_id", "notice_line_id", "source_doc_line_id"],
    );
    let material_id = int_of(&merged, "material_id").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let mat = material_snapshot(conn, &auth.tenant_id, material_id).await?;
    if mat.is_null() {
        return Err(util::bad(loc, "wm.material_not_found"));
    }
    let qty_raw = txt(&merged, "quantity_received").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let qty = util::parse_scaled(&qty_raw, 6).ok_or_else(|| util::bad(loc, "wm.qty_invalid"))?;
    if !scale4_ok(qty) {
        return Err(util::bad(loc, "wm.qty_invalid"));
    }
    let wh_id = head.get("warehouse_id").and_then(Value::as_i64).unwrap_or(0);
    let mut loc_id = int_of(&merged, "location_id");
    let mut area_id = int_of(&merged, "area_id").or_else(|| head.get("area_id").and_then(Value::as_i64));
    let mut area_code = txt(&merged, "area_code").or_else(|| head.get("area_code").and_then(Value::as_str).map(str::to_string));
    let mut area_name = txt(&merged, "area_name").or_else(|| head.get("area_name").and_then(Value::as_str).map(str::to_string));
    let mut loc_code = txt(&merged, "location_code");
    let mut loc_name = txt(&merged, "location_name");
    if let Some(lid) = loc_id {
        let location = validate_location(conn, &auth.tenant_id, wh_id, lid, loc).await?;
        area_id = location.get("area_id").and_then(Value::as_i64);
        area_code = location.get("area_code").and_then(Value::as_str).map(str::to_string);
        area_name = location.get("area_name").and_then(Value::as_str).map(str::to_string);
        loc_code = location.get("location_code").and_then(Value::as_str).map(str::to_string);
        loc_name = location.get("location_name").and_then(Value::as_str).map(str::to_string);
        loc_id = Some(lid);
    }
    util::exec(
        conn,
        "UPDATE wm_material_receive_line SET material_id = CAST($3 AS bigint), material_code = $4, material_name = $5, material_spec = $6, base_uom_id = $7, base_uom_name = $8, quantity_received = CAST($9 AS numeric), batch_id = CAST($10 AS bigint), batch_code = $11, warehouse_id = CAST($12 AS bigint), warehouse_code = $13, warehouse_name = $14, area_id = CAST($15 AS bigint), area_code = $16, area_name = $17, location_id = CAST($18 AS bigint), location_code = $19, location_name = $20, remark = $21, purchase_line_id = CAST($22 AS bigint), notice_line_id = CAST($23 AS bigint), source_doc_line_id = CAST($24 AS bigint), update_by = CAST($25 AS bigint), update_time = now() WHERE line_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[
            util::opt(line_id),
            util::opt(&auth.tenant_id),
            util::opt(material_id),
            mat.get("material_code").and_then(Value::as_str).map(str::to_string),
            mat.get("material_name").and_then(Value::as_str).map(str::to_string),
            mat.get("material_spec").and_then(Value::as_str).map(str::to_string),
            txt(&merged, "base_uom_id").or_else(|| mat.get("base_uom_id").and_then(Value::as_i64).map(|v| v.to_string())),
            txt(&merged, "base_uom_name").or_else(|| mat.get("base_uom_name").and_then(Value::as_str).map(str::to_string)),
            Some(util::format_scaled(qty, 6)),
            int_of(&merged, "batch_id").map(|v| v.to_string()),
            txt(&merged, "batch_code"),
            util::opt(wh_id),
            head.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
            head.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
            area_id.map(|v| v.to_string()),
            area_code,
            area_name,
            loc_id.map(|v| v.to_string()),
            loc_code,
            loc_name,
            txt(&merged, "remark"),
            int_of(&merged, "purchase_line_id").map(|v| v.to_string()),
            int_of(&merged, "notice_line_id").map(|v| v.to_string()),
            int_of(&merged, "source_doc_line_id").map(|v| v.to_string()),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let row = fetch_detail(conn, LINE_DETAIL, &auth.tenant_id, line_id, loc, "bill.not_found").await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn receive_line_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RecvQuery>,
    Path(ids): Path<String>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let ids = parse_ids(&ids, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let mut deleted = 0u64;
    for id in &ids {
        let receive_id = util::scalar(
            conn,
            "SELECT receive_id::text FROM wm_material_receive_line WHERE line_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
            &[util::opt(id), util::opt(&auth.tenant_id)],
        )
        .await?
        .ok_or_else(|| util::not_found(loc, "bill.not_found"))?
        .parse::<i64>()
        .unwrap_or(0);
        editable_receive(conn, &auth.tenant_id, receive_id, loc).await?;
        util::exec(conn, "UPDATE wm_material_receive_detail SET del_flag = '1', update_time = now() WHERE line_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'", &[util::opt(id), util::opt(&auth.tenant_id)]).await?;
        deleted += util::exec(
            conn,
            "UPDATE wm_material_receive_line SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() WHERE line_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
            &[util::opt(id), util::opt(&auth.tenant_id), util::opt(auth.user_id)],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": deleted}))))
}

// ---------------------------------------------------------------------------
// 收货上架明细 WmMaterialReceiveDetailController（6）
// ---------------------------------------------------------------------------

const DETAIL_FILTER: &str = "d.del_flag = '0' AND d.tenant_id = $1 \
    AND (CAST($2 AS text) IS NULL OR d.material_code ILIKE '%' || $2 || '%' OR COALESCE(d.material_name, '') ILIKE '%' || $2 || '%' \
         OR COALESCE(d.sn_code, '') ILIKE '%' || $2 || '%' OR COALESCE(d.batch_code, '') ILIKE '%' || $2 || '%' OR COALESCE(r.receive_code, '') ILIKE '%' || $2 || '%') \
    AND (CAST($3 AS text) IS NULL OR d.receive_id = CAST($3 AS bigint)) \
    AND (CAST($4 AS text) IS NULL OR d.line_id = CAST($4 AS bigint))";

pub async fn receive_detail_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<RecvQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let kw = q.kw();
    let rid = q.receive_id.map(|v| v.to_string());
    let lid = q.line_id.map(|v| v.to_string());
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM {DETAIL_FROM} WHERE {DETAIL_FILTER}"),
        &[util::opt(&auth.tenant_id), kw.clone(), rid.clone(), lid.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let items = util::rows(
        &mut conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT {DETAIL_COLS} FROM {DETAIL_FROM} WHERE {DETAIL_FILTER} ORDER BY d.detail_id DESC LIMIT CAST($5 AS bigint) OFFSET CAST($6 AS bigint)) t"),
        &[util::opt(&auth.tenant_id), kw, rid, lid, util::opt(size), util::opt((page - 1) * size)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn receive_detail_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<RecvQuery>,
) -> Result<Response, ApiError> {
    let kw = q.kw();
    let rid = q.receive_id.map(|v| v.to_string());
    let lid = q.line_id.map(|v| v.to_string());
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT {DETAIL_COLS} FROM {DETAIL_FROM} WHERE {DETAIL_FILTER} ORDER BY d.detail_id DESC LIMIT 5000) t"),
        &[util::opt(&auth.tenant_id), kw, rid, lid],
    )
    .await?;
    let cols = [
        ("receive_code", "receive_code"),
        ("material_code", "material_code"),
        ("material_name", "material_name"),
        ("quantity", "quantity"),
        ("batch_code", "batch_code"),
        ("sn_code", "sn_code"),
        ("location_code", "location_code"),
        ("remark", "remark"),
    ];
    xlsx_response(&rows, &cols, "receive_details", "receive-details.xlsx").await
}

pub async fn receive_detail_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RecvQuery>,
    Path(detail_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let row = fetch_detail(&mut conn, DETAIL_ONE, &auth.tenant_id, detail_id, loc, "bill.not_found").await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn receive_detail_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RecvQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let line_id = int_of(&body, "line_id").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let line = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, receive_id FROM wm_material_receive_line WHERE line_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
        &[util::opt(line_id), util::opt(&auth.tenant_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    let receive_id = line.get("receive_id").and_then(Value::as_i64).unwrap_or(0);
    let head = editable_receive(conn, &auth.tenant_id, receive_id, loc).await?;
    let detail_id = insert_detail(conn, &auth.tenant_id, auth.user_id, &head, None, Some(line_id), &body, loc).await?;
    let row = fetch_detail(conn, DETAIL_ONE, &auth.tenant_id, detail_id, loc, "bill.not_found").await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn receive_detail_update(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RecvQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let detail_id = int_of(&body, "detail_id").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let current = fetch_detail(conn, DETAIL_ONE, &auth.tenant_id, detail_id, loc, "bill.not_found").await?;
    let receive_id = current.get("receive_id").and_then(Value::as_i64).unwrap_or(0);
    let head = editable_receive(conn, &auth.tenant_id, receive_id, loc).await?;
    let merged = merge_obj(
        &body,
        &current,
        &["line_id", "material_id", "material_code", "material_name", "material_spec", "base_uom_id", "base_uom_name", "quantity", "batch_id", "batch_code", "warehouse_id", "area_id", "area_code", "area_name", "location_id", "location_code", "location_name", "sn_id", "sn_code", "remark"],
    );
    let line_id = int_of(&merged, "line_id").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let line = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, receive_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, batch_id, batch_code FROM wm_material_receive_line WHERE line_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
        &[util::opt(line_id), util::opt(&auth.tenant_id)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "bill.lookup_invalid"))?;
    if line.get("receive_id").and_then(Value::as_i64) != Some(receive_id) {
        return Err(util::bad(loc, "bill.line_invalid"));
    }
    let qty_raw = txt(&merged, "quantity").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let qty = util::parse_scaled(&qty_raw, 6).ok_or_else(|| util::bad(loc, "wm.qty_invalid"))?;
    if !scale4_ok(qty) {
        return Err(util::bad(loc, "wm.qty_invalid"));
    }
    let wh_id = head.get("warehouse_id").and_then(Value::as_i64).unwrap_or(0);
    let mut loc_id = int_of(&merged, "location_id");
    let mut area_id = line.get("area_id").and_then(Value::as_i64);
    let mut area_code = line.get("area_code").and_then(Value::as_str).map(str::to_string);
    let mut area_name = line.get("area_name").and_then(Value::as_str).map(str::to_string);
    let mut loc_code = txt(&merged, "location_code");
    let mut loc_name = txt(&merged, "location_name");
    if let Some(lid) = loc_id {
        let location = validate_location(conn, &auth.tenant_id, wh_id, lid, loc).await?;
        area_id = location.get("area_id").and_then(Value::as_i64);
        area_code = location.get("area_code").and_then(Value::as_str).map(str::to_string);
        area_name = location.get("area_name").and_then(Value::as_str).map(str::to_string);
        loc_code = location.get("location_code").and_then(Value::as_str).map(str::to_string);
        loc_name = location.get("location_name").and_then(Value::as_str).map(str::to_string);
        loc_id = Some(lid);
    }
    util::exec(
        conn,
        "UPDATE wm_material_receive_detail SET material_id = CAST($3 AS bigint), material_code = $4, material_name = $5, material_spec = $6, base_uom_id = $7, base_uom_name = $8, quantity = CAST($9 AS numeric), batch_id = CAST($10 AS bigint), batch_code = $11, warehouse_id = CAST($12 AS bigint), warehouse_code = $13, warehouse_name = $14, area_id = CAST($15 AS bigint), area_code = $16, area_name = $17, location_id = CAST($18 AS bigint), location_code = $19, location_name = $20, sn_id = CAST($21 AS bigint), sn_code = $22, remark = $23, update_by = CAST($24 AS bigint), update_time = now() WHERE detail_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[
            util::opt(detail_id),
            util::opt(&auth.tenant_id),
            line.get("material_id").and_then(Value::as_i64).map(|v| v.to_string()),
            line.get("material_code").and_then(Value::as_str).map(str::to_string),
            line.get("material_name").and_then(Value::as_str).map(str::to_string),
            line.get("material_spec").and_then(Value::as_str).map(str::to_string),
            line.get("base_uom_id").and_then(Value::as_str).map(str::to_string),
            line.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
            Some(util::format_scaled(qty, 6)),
            txt(&merged, "batch_id").or_else(|| line.get("batch_id").and_then(Value::as_i64).map(|v| v.to_string())),
            txt(&merged, "batch_code").or_else(|| line.get("batch_code").and_then(Value::as_str).map(str::to_string)),
            util::opt(wh_id),
            head.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
            head.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
            area_id.map(|v| v.to_string()),
            area_code,
            area_name,
            loc_id.map(|v| v.to_string()),
            loc_code,
            loc_name,
            int_of(&merged, "sn_id").map(|v| v.to_string()),
            txt(&merged, "sn_code"),
            txt(&merged, "remark"),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let row = fetch_detail(conn, DETAIL_ONE, &auth.tenant_id, detail_id, loc, "bill.not_found").await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn receive_detail_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RecvQuery>,
    Path(ids): Path<String>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let ids = parse_ids(&ids, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let mut deleted = 0u64;
    for id in &ids {
        let receive_id = util::scalar(
            conn,
            "SELECT receive_id::text FROM wm_material_receive_detail WHERE detail_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
            &[util::opt(id), util::opt(&auth.tenant_id)],
        )
        .await?
        .ok_or_else(|| util::not_found(loc, "bill.not_found"))?
        .parse::<i64>()
        .unwrap_or(0);
        editable_receive(conn, &auth.tenant_id, receive_id, loc).await?;
        deleted += util::exec(
            conn,
            "UPDATE wm_material_receive_detail SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() WHERE detail_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
            &[util::opt(id), util::opt(&auth.tenant_id), util::opt(auth.user_id)],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": deleted}))))
}

// ---------------------------------------------------------------------------
// PDA：收货（5）、基础数据同步（1）、待办汇总（1）、盘点行计数与待办（2）
// ---------------------------------------------------------------------------

pub async fn pda_receive_todo(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<RecvQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let kw = q.kw();
    let status = q.st();
    let mut conn = state.pool.acquire().await?;
    let filter = "r.del_flag = '0' AND r.tenant_id = $1 AND (CAST($2 AS text) IS NULL OR r.receive_code ILIKE '%' || $2 || '%' OR r.receive_name ILIKE '%' || $2 || '%' OR COALESCE(r.vendor_name, '') ILIKE '%' || $2 || '%') AND ((CAST($3 AS text) IS NULL AND r.status IN ('APPROVED', 'SHELVED')) OR r.status = $3)";
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM wm_material_receive r WHERE {filter}"),
        &[util::opt(&auth.tenant_id), kw.clone(), status.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let items = util::rows(
        &mut conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT {RECV_COLS} FROM wm_material_receive r WHERE {filter} ORDER BY r.receive_id DESC LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) t"),
        &[util::opt(&auth.tenant_id), kw, status, util::opt(size), util::opt((page - 1) * size)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn pda_receive_line_confirm(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RecvQuery>,
    Path(receive_id): Path<i64>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let line_id = int_of(&body, "line_id").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let qty_raw = txt(&body, "quantity_received").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let qty = util::parse_scaled(&qty_raw, 6).ok_or_else(|| util::bad(loc, "wm.qty_invalid"))?;
    if !scale4_ok(qty) {
        return Err(util::bad(loc, "wm.qty_invalid"));
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT receive_id, receive_code, notice_id, warehouse_id, warehouse_code, warehouse_name, status FROM wm_material_receive WHERE receive_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(receive_id), util::opt(&auth.tenant_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    let status = head.get("status").and_then(Value::as_str).unwrap_or("");
    if !matches!(status, "DRAFT" | "REJECTED" | "APPROVED") {
        return Err(util::bad(loc, "bill.locked"));
    }
    let line = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, receive_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, batch_id, batch_code FROM wm_material_receive_line WHERE line_id = CAST($1 AS bigint) AND receive_id = CAST($2 AS bigint) AND tenant_id = $3 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(line_id), util::opt(receive_id), util::opt(&auth.tenant_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    util::exec(
        conn,
        "UPDATE wm_material_receive_line SET quantity_received = CAST($3 AS numeric), batch_id = COALESCE(CAST($4 AS bigint), batch_id), batch_code = COALESCE($5, batch_code), update_by = CAST($6 AS bigint), update_time = now() WHERE line_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[
            util::opt(line_id),
            util::opt(&auth.tenant_id),
            Some(util::format_scaled(qty, 6)),
            int_of(&body, "batch_id").map(|v| v.to_string()),
            txt(&body, "batch_code"),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    if let Some(Value::Array(details)) = body.get("details") {
        util::exec(conn, "DELETE FROM wm_material_receive_detail WHERE line_id = CAST($1 AS bigint) AND tenant_id = $2", &[util::opt(line_id), util::opt(&auth.tenant_id)]).await?;
        let mut sum = 0i128;
        for detail in details {
            insert_detail(conn, &auth.tenant_id, auth.user_id, &head, Some(&line), Some(line_id), detail, loc).await?;
            sum += micro_val(raw_value(detail, "quantity")).unwrap_or(0);
        }
        if sum != qty {
            return Err(util::bad(loc, "wm.receive_detail_qty_mismatch"));
        }
    }
    let row = recv_full(conn, &auth.tenant_id, loc, receive_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn pda_stocktaking_todo(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<RecvQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let kw = q.kw();
    let status = q.st();
    let mut conn = state.pool.acquire().await?;
    let filter = "p.del_flag = '0' AND p.tenant_id = $1 AND (CAST($2 AS text) IS NULL OR p.plan_code ILIKE '%' || $2 || '%' OR p.plan_name ILIKE '%' || $2 || '%' OR COALESCE(p.warehouse_name, '') ILIKE '%' || $2 || '%') AND (CAST($3 AS text) IS NULL OR p.status = $3) AND p.status IN ('DRAFT', 'GENERATED', 'RECOUNT_REQUIRED', 'APPROVING', 'REJECTED')";
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM wm_stock_taking_plan p WHERE {filter}"),
        &[util::opt(&auth.tenant_id), kw.clone(), status.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let items = util::rows(
        &mut conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT p.plan_id, p.plan_code, p.plan_name, p.warehouse_id, p.warehouse_code, p.warehouse_name, p.area_id, p.area_code, p.area_name, p.planned_date, p.status, p.count_mode, (SELECT COUNT(*)::int FROM wm_stock_taking_line l WHERE l.plan_id = p.plan_id AND l.del_flag = '0') AS line_count, (SELECT COUNT(*)::int FROM wm_stock_taking_line l WHERE l.plan_id = p.plan_id AND l.del_flag = '0' AND l.actual_quantity IS NOT NULL) AS counted_count FROM wm_stock_taking_plan p WHERE {filter} ORDER BY p.plan_id DESC LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) t"),
        &[util::opt(&auth.tenant_id), kw, status, util::opt(size), util::opt((page - 1) * size)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn pda_stocktaking_line_count(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RecvQuery>,
    Path(plan_id): Path<i64>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let line_id = int_of(&body, "line_id").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let qty_raw = txt(&body, "actual_quantity").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let actual = util::parse_scaled(&qty_raw, 6).ok_or_else(|| util::bad(loc, "wm.qty_invalid"))?;
    if !scale4_ok(actual) {
        return Err(util::bad(loc, "wm.qty_invalid"));
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let plan = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT plan_id, status FROM wm_stock_taking_plan WHERE plan_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(plan_id), util::opt(&auth.tenant_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    let pstatus = plan.get("status").and_then(Value::as_str).unwrap_or("");
    if !matches!(pstatus, "GENERATED" | "RECOUNT_REQUIRED" | "APPROVING") {
        return Err(util::bad(loc, "bill.locked"));
    }
    let line = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, status, count_revision, book_quantity FROM wm_stock_taking_line WHERE line_id = CAST($1 AS bigint) AND plan_id = CAST($2 AS bigint) AND tenant_id = $3 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(line_id), util::opt(plan_id), util::opt(&auth.tenant_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    let lstatus = line.get("status").and_then(Value::as_str).unwrap_or("");
    let rev = line.get("count_revision").and_then(Value::as_i64).unwrap_or(0);
    let editable = if pstatus == "GENERATED" {
        lstatus == "PENDING"
    } else {
        rev > 0 && matches!(lstatus, "RECOUNT_REQUIRED" | "RECOUNT_OPEN")
    };
    let input_rev = int_of(&body, "count_revision").unwrap_or(0);
    if !editable || input_rev != rev {
        return Err(util::bad(loc, "wm.stocktaking_line_locked"));
    }
    let book = micro_row(&line, "book_quantity");
    let diff = actual - book;
    util::exec(
        conn,
        "UPDATE wm_stock_taking_line SET actual_quantity = CAST($3 AS numeric), difference_quantity = CAST($4 AS numeric), update_by = CAST($5 AS bigint), update_time = now() WHERE line_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[
            util::opt(line_id),
            util::opt(&auth.tenant_id),
            Some(util::format_scaled(actual, 6)),
            Some(util::format_scaled(diff, 6)),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "plan_id": plan_id,
        "line_id": line_id,
        "actual_quantity": util::format_scaled(actual, 6),
        "difference_quantity": util::format_scaled(diff, 6),
    }))))
}

pub async fn pda_basedata_sync(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let tenant = util::opt(&auth.tenant_id);
    let materials = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT m.material_id, m.material_code, m.material_name, m.material_spec, m.base_uom_id, (SELECT u.uom_name FROM bd_unit_of_measure u WHERE CAST(u.uom_id AS text) = CAST(m.base_uom_id AS text) AND u.tenant_id = m.tenant_id AND u.del_flag = '0' LIMIT 1) AS base_uom_name, m.is_serial_manage, m.is_batch_manage, m.category_id FROM bd_material m WHERE m.tenant_id = $1 AND m.del_flag = '0' AND m.status = 1 ORDER BY m.material_id LIMIT 2000) t",
        &[tenant.clone()],
    )
    .await?;
    let warehouses = json_arr(
        &mut conn,
        "SELECT COALESCE(json_agg(t), '[]'::json)::text FROM (SELECT warehouse_id, warehouse_code, warehouse_name, location, manager FROM wm_warehouse WHERE tenant_id = $1 AND del_flag = '0' AND status = 1 ORDER BY warehouse_id LIMIT 500) t",
        &[tenant.clone()],
    )
    .await?;
    let locations = json_arr(
        &mut conn,
        "SELECT COALESCE(json_agg(t), '[]'::json)::text FROM (SELECT l.location_id, l.location_code, l.location_name, l.warehouse_id, l.area_id, a.area_code, a.area_name, l.location_type FROM wm_storage_location l LEFT JOIN wm_storage_area a ON a.area_id = l.area_id AND a.del_flag = '0' WHERE l.tenant_id = $1 AND l.del_flag = '0' AND l.enable_flag = 1 AND l.frozen_flag = 0 ORDER BY l.location_id LIMIT 3000) t",
        &[tenant],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "server_time": chrono::Utc::now().to_rfc3339(),
        "material_count": materials.len(),
        "warehouse_count": warehouses.len(),
        "location_count": locations.len(),
        "materials": materials,
        "warehouses": warehouses,
        "locations": locations,
    }))))
}

pub async fn pda_todo_summary(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let tenant = util::opt(&auth.tenant_id);
    let receive = scalar_i64(&mut conn, "SELECT COUNT(*)::text FROM wm_material_receive WHERE tenant_id = $1 AND del_flag = '0' AND status IN ('APPROVED', 'SHELVED')", &[tenant.clone()]).await?;
    let stocktaking = scalar_i64(&mut conn, "SELECT COUNT(*)::text FROM wm_stock_taking_plan WHERE tenant_id = $1 AND del_flag = '0' AND status IN ('GENERATED', 'RECOUNT_REQUIRED')", &[tenant.clone()]).await?;
    let material_return = scalar_i64(&mut conn, "SELECT COUNT(*)::text FROM wm_material_return WHERE tenant_id = $1 AND status = 'DRAFT'", &[tenant.clone()]).await?;
    let handover = scalar_i64(&mut conn, "SELECT COUNT(*)::text FROM wm_material_handover WHERE tenant_id = $1 AND del_flag = '0' AND status = 'DRAFT'", &[tenant.clone()]).await?;
    let production_issue = scalar_i64(&mut conn, "SELECT COUNT(*)::text FROM wm_production_issue WHERE tenant_id = $1 AND del_flag = '0' AND status IN ('DRAFT', 'APPROVED')", &[tenant.clone()]).await?;
    let total = receive + stocktaking + material_return + handover + production_issue;
    Ok(Json(ApiEnvelope::ok(json!({
        "receive": receive,
        "stocktaking": stocktaking,
        "materialReturn": material_return,
        "handover": handover,
        "productionIssue": production_issue,
        "total": total,
    }))))
}

async fn scalar_i64(conn: &mut PgConnection, sql: &str, binds: &[Option<String>]) -> Result<i64, sqlx::Error> {
    let text = util::scalar(conn, sql, binds).await?.unwrap_or_else(|| "0".to_string());
    Ok(text.parse().unwrap_or(0))
}


