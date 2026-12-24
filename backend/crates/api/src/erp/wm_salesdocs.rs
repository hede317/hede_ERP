//! Batch B-6：销售出库原版路径闭环（WmSalesIssueController 13 接口）：
//! 列表/导出/详情/新增/修改/删除/确认/完成出库/出货检验凭证（申请+查询）/拣货更正/提交审批/流程实例。
//! 状态机沿用原版：DRAFT/REJECTED → APPROVED（提交）→ CONFIRMED（确认）→ EXECUTING → COMPLETED（完成出库）；
//! 完成出库按 FEFO 扣减库存、写 SALES_OUT 与预留消费 CONSUME_RESERVE、回写销售订单行发货数量，
//! 需出货检验的行必须已取得全部批次 QUALIFIED 凭证；拣货更正退役旧 OQC 凭证并按严格序列/SKU 批次维度重选。

use axum::body::Bytes;
use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::Json;
use hede_ERP_common::i18n::Locale;
use hede_ERP_common::ApiEnvelope;
use serde_json::{json, Value};
use sqlx::PgConnection;

use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;

use super::util;
use super::wm_master::{int_of, page_json, txt, xlsx_response};
use super::wm_miscdocs::{
    body_lines, clean, insert_journal_tx, material_info, micro_of, parse_ids, qty_text, warehouse_info, DocQuery,
    JournalTx,
};
use super::wm_stockx::{batch_eligibility, Filters};

// ---------------------------------------------------------------------------
// 列与辅助
// ---------------------------------------------------------------------------

const SI_COLS: &str = "i.issue_id, i.issue_code, i.issue_name, i.so_id, i.so_no, i.client_id, i.client_code, i.client_name, \
    i.warehouse_id, i.warehouse_code, i.warehouse_name, i.issue_date, i.total_quantity, i.total_amount, i.status, i.remark, \
    i.select_flow_id, i.create_time, \
    (SELECT COUNT(*)::int FROM wm_sales_issue_line l WHERE l.issue_id = i.issue_id AND l.del_flag = '0') AS line_count";

const SI_LINE_COLS: &str = "l.line_id, l.issue_id, l.source_doc_line_id, l.line_no, l.material_id, l.material_code, \
    l.material_name, l.material_spec, l.base_uom_id, l.base_uom_name, l.batch_id, l.batch_code, \
    l.location_id, l.location_code, l.location_name, l.quantity_issue, l.quantity_ordered, l.quantity_delivered, \
    l.unit_price, l.line_amount, l.oqc_required_at_posting, l.remark";

fn sha_hex(text: &str) -> String {
    crate::minio::sha256(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// 出库行内容摘要：用于拣货更正与 OQC 范围校验，批次/库位改变即视为新版本。
fn line_detail_version(issue_id: i64, line: &Value) -> String {
    let line_id = line.get("line_id").and_then(Value::as_i64).unwrap_or(0);
    let material_id = line.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let qty = micro_of(line.get("quantity_issue"));
    let batch_id = line.get("batch_id").and_then(Value::as_i64).unwrap_or(0);
    let location_id = line.get("location_id").and_then(Value::as_i64).unwrap_or(0);
    sha_hex(&format!(
        "WM_SALES_ISSUE:{issue_id}:{line_id}:{material_id}:{qty}:{batch_id}:{location_id}"
    ))
}

async fn issue_exists_material(
    conn: &mut PgConnection,
    tenant: &str,
    material_id: i64,
) -> Result<Option<Value>, sqlx::Error> {
    util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT m.material_id, m.material_code, m.material_name, m.material_spec, \
         CAST(m.base_uom_id AS text) AS base_uom_id, u.uom_name AS base_uom_name, \
         m.standard_cost::text AS standard_cost, m.reference_price::text AS reference_price, \
         COALESCE(m.is_batch_manage, 0) AS is_batch_manage, COALESCE(m.is_serial_manage, 0) AS is_serial_manage, \
         COALESCE(m.tracking_version, 1) AS tracking_version, COALESCE(m.tracking_stage, 'AUDIT') AS tracking_stage, \
         COALESCE(m.inspection_required, 0) AS inspection_required, m.status \
         FROM bd_material m LEFT JOIN bd_unit_of_measure u ON u.uom_id = m.base_uom_id \
         WHERE m.material_id = CAST($1 AS bigint) AND m.tenant_id = $2 AND m.del_flag = '0') t",
        &[util::opt(material_id), util::opt(tenant)],
    )
    .await
}

fn line_needs_inspection(so_id: Option<i64>, material: Option<&Value>) -> bool {
    if so_id.is_none() {
        return false;
    }
    match material {
        Some(m) => m.get("inspection_required").and_then(Value::as_i64).unwrap_or(0) != 0,
        None => true,
    }
}

fn line_is_strict_serial(material: Option<&Value>) -> bool {
    match material {
        Some(m) => {
            m.get("is_serial_manage").and_then(Value::as_i64).unwrap_or(0) == 1
                && m.get("tracking_stage").and_then(Value::as_str).unwrap_or("") == "STRICT"
        }
        None => false,
    }
}

async fn si_detail(
    conn: &mut PgConnection,
    tenant: &str,
    issue_id: i64,
    locale: Locale,
) -> Result<Value, ApiError> {
    let mut row = util::one(
        conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {SI_COLS} FROM wm_sales_issue i \
             WHERE i.tenant_id = $1 AND i.del_flag = '0' AND i.issue_id = CAST($2 AS bigint)) t"
        ),
        &[util::opt(tenant), util::opt(issue_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "wm.issue_not_found"))?;
    let mut lines = util::rows(
        conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {SI_LINE_COLS} FROM wm_sales_issue_line l \
             WHERE l.tenant_id = $1 AND l.del_flag = '0' AND l.issue_id = CAST($2 AS bigint) ORDER BY l.line_id) t"
        ),
        &[util::opt(tenant), util::opt(issue_id)],
    )
    .await?;
    for line in &mut lines {
        let line_id = line.get("line_id").and_then(Value::as_i64).unwrap_or(0);
        let version = line_detail_version(issue_id, line);
        let serials = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT identity_id FROM wm_document_sn \
             WHERE tenant_id = $1 AND source_doc_type = 'WM_SALES_ISSUE' AND source_doc_id = CAST($2 AS bigint) \
               AND source_doc_line_id = CAST($3 AS bigint) ORDER BY document_sn_id) t",
            &[util::opt(tenant), util::opt(issue_id), util::opt(line_id)],
        )
        .await?;
        let serial_ids: Vec<i64> = serials
            .iter()
            .filter_map(|s| s.get("identity_id").and_then(Value::as_i64))
            .collect();
        line["detail_version"] = json!(version);
        line["serial_ids"] = json!(serial_ids);
    }
    row["lines"] = json!(lines);
    Ok(row)
}

async fn si_list_rows(
    conn: &mut PgConnection,
    tenant: &str,
    q: &DocQuery,
    limit: i64,
    offset: i64,
) -> Result<(Vec<Value>, i64), ApiError> {
    let mut f = Filters::new("i", tenant);
    f.eq("i.issue_code", clean(&q.issue_code));
    f.like("i.issue_name", clean(&q.issue_name));
    f.eq_num("i.so_id", q.so_id);
    f.eq("i.so_no", clean(&q.so_no));
    f.eq_num("i.client_id", q.client_id);
    f.eq("i.client_code", clean(&q.client_code));
    if let Some(name) = clean(&q.client_name) {
        let idx = f.bind(name);
        f.raw(format!(
            "(i.client_name ILIKE '%' || ${idx} || '%' OR (NULLIF(TRIM(i.client_name), '') IS NULL AND EXISTS (\
               SELECT 1 FROM bd_client c WHERE c.tenant_id = i.tenant_id AND c.client_id = i.client_id \
                 AND c.del_flag = '0' AND c.client_name ILIKE '%' || ${idx} || '%')))"
        ));
    }
    f.eq_num("i.warehouse_id", q.warehouse_id);
    f.eq("i.warehouse_code", clean(&q.warehouse_code));
    if let Some(name) = clean(&q.warehouse_name) {
        let idx = f.bind(name);
        f.raw(format!(
            "(i.warehouse_name ILIKE '%' || ${idx} || '%' OR (NULLIF(TRIM(i.warehouse_name), '') IS NULL AND EXISTS (\
               SELECT 1 FROM wm_warehouse w WHERE w.tenant_id = i.tenant_id AND w.warehouse_id = i.warehouse_id \
                 AND w.del_flag = '0' AND w.warehouse_name ILIKE '%' || ${idx} || '%')))"
        ));
    }
    f.date("i.issue_date", clean(&q.issue_date), "=");
    f.date("i.issue_date", clean(&q.begin_time), ">=");
    f.date("i.issue_date", clean(&q.end_time), "<=");
    f.eq("i.status", clean(&q.status));
    if let Some(kw) = clean(&q.keyword) {
        let idx = f.bind(kw);
        f.raw(format!(
            "(i.issue_code ILIKE '%' || ${idx} || '%' OR COALESCE(i.so_no, '') ILIKE '%' || ${idx} || '%' \
              OR COALESCE(i.client_name, '') ILIKE '%' || ${idx} || '%' OR COALESCE(i.warehouse_name, '') ILIKE '%' || ${idx} || '%')"
        ));
    }
    let where_sql = f.where_sql();
    let mut binds = f.binds();
    let total = util::scalar(
        conn,
        &format!("SELECT COUNT(*)::text FROM wm_sales_issue i WHERE {where_sql}"),
        &binds,
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    binds.push(Some(limit.to_string()));
    let lim_idx = binds.len();
    binds.push(Some(offset.to_string()));
    let off_idx = binds.len();
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {SI_COLS} FROM wm_sales_issue i WHERE {where_sql} \
         ORDER BY i.create_time DESC NULLS LAST, i.issue_id DESC LIMIT CAST(${lim_idx} AS bigint) OFFSET CAST(${off_idx} AS bigint)) t"
    );
    let items = util::rows(conn, &sql, &binds).await?;
    Ok((items, total))
}

async fn save_si_lines(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    issue_id: i64,
    lines: &[Value],
    locale: Locale,
) -> Result<(i128, i64), ApiError> {
    let mut next_line_id = util::next_id(conn, "wm_sales_issue_line", "line_id").await?;
    let mut total_qty: i128 = 0;
    let mut total_cents: i64 = 0;
    for (index, line) in lines.iter().enumerate() {
        let material_id = int_of(line, "material_id")
            .filter(|v| *v > 0)
            .ok_or_else(|| util::bad(locale, "wm.line_invalid"))?;
        let material = material_info(conn, tenant, material_id, locale).await?;
        let qty = line
            .get("quantity_issue")
            .or_else(|| line.get("quantityIssue"))
            .or_else(|| line.get("quantity"))
            .and_then(util::parse_qty)
            .filter(|v| *v > 0)
            .ok_or_else(|| util::bad(locale, "wm.line_invalid"))?;
        let price_cents = match line.get("unitPrice").or_else(|| line.get("unit_price")) {
            Some(Value::Null) | None => material
                .get("reference_price")
                .and_then(Value::as_str)
                .and_then(|text| util::parse_scaled(text.trim(), 2))
                .map(|v| v as i64)
                .unwrap_or(0),
            Some(v) => util::parse_price_cents(v).ok_or_else(|| util::bad(locale, "wm.line_invalid"))?,
        };
        if price_cents < 0 {
            return Err(util::bad(locale, "wm.line_invalid"));
        }
        let amount = util::line_amount_cents(qty, price_cents);
        let line_no = txt(line, "line_no").unwrap_or_else(|| format!("{:04}", index + 1));
        util::exec(
            conn,
            "INSERT INTO wm_sales_issue_line \
             (line_id, issue_id, source_doc_line_id, line_no, material_id, material_code, material_name, material_spec, \
              base_uom_id, base_uom_name, batch_id, batch_code, location_id, location_code, location_name, \
              quantity_issue, quantity_ordered, quantity_delivered, unit_price, line_amount, remark, \
              tenant_id, create_by, create_time, update_time, del_flag) \
             VALUES (CAST($1 AS bigint), CAST($2 AS bigint), CAST($3 AS bigint), $4, CAST($5 AS bigint), $6, $7, $8, \
              $9, $10, CAST($11 AS bigint), $12, CAST($13 AS bigint), $14, $15, \
              CAST($16 AS numeric), 0, 0, CAST($17 AS numeric), CAST($18 AS numeric), $19, \
              $20, CAST($21 AS bigint), now(), now(), '0')",
            &[
                util::opt(next_line_id),
                util::opt(issue_id),
                int_of(line, "source_doc_line_id").filter(|v| *v > 0).map(|v| v.to_string()),
                util::opt(&line_no),
                util::opt(material_id),
                material.get("material_code").and_then(Value::as_str).map(str::to_string),
                material.get("material_name").and_then(Value::as_str).map(str::to_string),
                material.get("material_spec").and_then(Value::as_str).map(str::to_string),
                material.get("base_uom_id").and_then(Value::as_str).map(str::to_string),
                material.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
                int_of(line, "batch_id").filter(|v| *v > 0).map(|v| v.to_string()),
                txt(line, "batch_code"),
                int_of(line, "location_id").filter(|v| *v > 0).map(|v| v.to_string()),
                txt(line, "location_code"),
                txt(line, "location_name"),
                util::opt(qty_text(qty)),
                util::opt(util::cents_str(price_cents)),
                util::opt(util::cents_str(amount)),
                txt(line, "remark"),
                util::opt(tenant),
                util::opt(user_id),
            ],
        )
        .await?;
        next_line_id += 1;
        total_qty += qty;
        total_cents += amount;
    }
    Ok((total_qty, total_cents))
}

/// 草稿来源校验：订单已确认、客户一致、明细来源行有效且物料一致。
async fn validate_si_draft(
    conn: &mut PgConnection,
    tenant: &str,
    so_id: Option<i64>,
    client_id: Option<i64>,
    lines: &[Value],
    locale: Locale,
) -> Result<Option<Value>, ApiError> {
    if let Some(so_id) = so_id {
        let header = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT so_id, so_no, client_id, client_name, order_status \
             FROM so_sales_order_header WHERE tenant_id = $1 AND so_id = CAST($2 AS bigint) AND del_flag = '0') t",
            &[util::opt(tenant), util::opt(so_id)],
        )
        .await?
        .ok_or_else(|| util::bad(locale, "wm.sales_issue_source_invalid"))?;
        if header.get("order_status").and_then(Value::as_str) != Some("CONFIRMED") {
            return Err(util::bad(locale, "wm.sales_issue_source_invalid"));
        }
        if let Some(cid) = client_id {
            if header.get("client_id").and_then(Value::as_i64) != Some(cid) {
                return Err(util::bad(locale, "wm.sales_issue_client_mismatch"));
            }
        }
        let sources = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT line_id, material_id, line_status FROM so_sales_order_line \
             WHERE tenant_id = $1 AND so_id = CAST($2 AS bigint) AND del_flag = '0') t",
            &[util::opt(tenant), util::opt(so_id)],
        )
        .await?;
        for line in lines {
            let source_id = int_of(line, "source_doc_line_id").filter(|v| *v > 0);
            let material_id = int_of(line, "material_id");
            let Some(source_id) = source_id else {
                return Err(util::bad(locale, "wm.sales_issue_line_source_invalid"));
            };
            let source = sources
                .iter()
                .find(|s| s.get("line_id").and_then(Value::as_i64) == Some(source_id))
                .ok_or_else(|| util::bad(locale, "wm.sales_issue_line_source_invalid"))?;
            if source.get("line_status").and_then(Value::as_str) == Some("CANCELLED")
                || source.get("material_id").and_then(Value::as_i64) != material_id
            {
                return Err(util::bad(locale, "wm.sales_issue_line_source_invalid"));
            }
        }
        Ok(Some(header))
    } else {
        for line in lines {
            if int_of(line, "source_doc_line_id").filter(|v| *v > 0).is_some() {
                return Err(util::bad(locale, "wm.sales_issue_line_source_invalid"));
            }
        }
        Ok(None)
    }
}

async fn client_info(
    conn: &mut PgConnection,
    tenant: &str,
    client_id: i64,
    locale: Locale,
) -> Result<Value, ApiError> {
    util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT client_id, client_code, client_name FROM bd_client \
         WHERE tenant_id = $1 AND client_id = CAST($2 AS bigint) AND del_flag = '0') t",
        &[util::opt(tenant), util::opt(client_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "wm.client_not_found"))
}

// ---------------------------------------------------------------------------
// 库存分配（数量或严格序列）
// ---------------------------------------------------------------------------

async fn si_allocate_stocks(
    conn: &mut PgConnection,
    tenant: &str,
    head: &Value,
    line: &Value,
    material: &Value,
    locale: Locale,
) -> Result<Vec<Value>, ApiError> {
    let issue_id = head.get("issue_id").and_then(Value::as_i64).unwrap_or(0);
    let line_id = line.get("line_id").and_then(Value::as_i64).unwrap_or(0);
    let material_id = line.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let warehouse_id = head.get("warehouse_id").and_then(Value::as_i64).unwrap_or(0);
    let qty = micro_of(line.get("quantity_issue"));
    if qty <= 0 {
        return Err(util::bad(locale, "wm.line_invalid"));
    }
    let detail = format!(
        "{} {}",
        line.get("material_code").and_then(Value::as_str).unwrap_or(""),
        line.get("material_name").and_then(Value::as_str).unwrap_or("")
    );
    if line_is_strict_serial(Some(material)) {
        if qty % 1_000_000 != 0 {
            return Err(util::bad_msg(locale, "wm.sales_issue_serial_missing", &detail));
        }
        let rows = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT s.tenant_id, s.stock_id, s.material_id, s.material_code, \
             s.material_name, s.material_spec, s.base_uom_id, s.base_uom_name, s.batch_id, s.batch_code, \
             s.warehouse_id, s.warehouse_code, s.warehouse_name, s.area_id, s.area_code, s.area_name, \
             s.location_id, s.location_code, s.location_name, COALESCE(s.stock_quantity, 0)::text AS stock_qty, \
             COALESCE(s.reserved_quantity, 0)::text AS reserved_qty, COALESCE(s.unit_cost, 0)::text AS unit_cost, \
             COALESCE(s.total_cost, 0)::text AS total_cost, COALESCE(s.version, 0) AS version, \
             COALESCE(s.tracking_version, 1) AS tracking_version, s.recpt_date::text AS recpt_date, \
             d.identity_id AS sn_id, n.sn_code AS sn_code, '1.000000' AS take \
             FROM wm_document_sn d \
             JOIN wm_sn n ON n.sn_id = d.identity_id AND n.tenant_id = d.tenant_id AND n.del_flag = '0' \
             JOIN wm_material_stock s ON s.stock_id = d.source_stock_id AND s.tenant_id = d.tenant_id AND s.del_flag = '0' \
             WHERE d.tenant_id = $1 AND d.source_doc_type = 'WM_SALES_ISSUE' AND d.source_doc_id = CAST($2 AS bigint) \
               AND d.source_doc_line_id = CAST($3 AS bigint) \
             ORDER BY d.document_sn_id FOR UPDATE OF s) t",
            &[
                util::opt(tenant),
                util::opt(issue_id),
                util::opt(line_id),
            ],
        )
        .await?;
        if rows.len() as i128 != qty / 1_000_000 {
            return Err(util::bad_msg(locale, "wm.sales_issue_serial_missing", &detail));
        }
        return Ok(rows);
    }
    let stocks = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT s.tenant_id, s.stock_id, s.material_id, s.material_code, \
         s.material_name, s.material_spec, s.base_uom_id, s.base_uom_name, s.batch_id, s.batch_code, \
         s.warehouse_id, s.warehouse_code, s.warehouse_name, s.area_id, s.area_code, s.area_name, \
         s.location_id, s.location_code, s.location_name, COALESCE(s.stock_quantity, 0)::text AS stock_qty, \
         COALESCE(s.reserved_quantity, 0)::text AS reserved_qty, COALESCE(s.unit_cost, 0)::text AS unit_cost, \
         COALESCE(s.total_cost, 0)::text AS total_cost, COALESCE(s.version, 0) AS version, \
         COALESCE(s.tracking_version, 1) AS tracking_version, s.recpt_date::text AS recpt_date, \
         b.batch_id AS bound_batch_id, b.batch_code AS bound_batch_code, b.material_id AS bound_material_id, \
         b.tenant_id AS bound_tenant_id, b.del_flag AS bound_del_flag, b.status AS bound_status, \
         b.expiry_date::text AS bound_expiry_date, b.qc_status AS bound_qc_status, \
         (b.expiry_date IS NOT NULL AND b.expiry_date < (now() AT TIME ZONE 'Asia/Shanghai')::date) AS bound_expired \
         FROM wm_material_stock s LEFT JOIN wm_batch b ON b.batch_id = s.batch_id AND b.tenant_id = s.tenant_id \
         WHERE s.tenant_id = $1 AND s.del_flag = '0' AND s.material_id = CAST($2 AS bigint) \
           AND s.warehouse_id = CAST($3 AS bigint) AND COALESCE(s.frozen_flag, 0) = 0 \
           AND COALESCE(s.stock_quantity, 0) - COALESCE(s.reserved_quantity, 0) > 0 \
           AND s.sn_id IS NULL AND COALESCE(s.tracking_version, 1) < 2 \
           AND (s.expire_date IS NULL OR s.expire_date >= (now() AT TIME ZONE 'Asia/Shanghai')::date) \
           AND (CAST($4 AS bigint) IS NULL OR s.batch_id = CAST($4 AS bigint)) \
           AND (CAST($5 AS bigint) IS NULL OR s.location_id = CAST($5 AS bigint)) \
         ORDER BY s.expire_date ASC NULLS LAST, s.recpt_date ASC NULLS LAST, s.stock_id ASC FOR UPDATE OF s) t",
        &[
            util::opt(tenant),
            util::opt(material_id),
            util::opt(warehouse_id),
            line.get("batch_id").and_then(Value::as_i64).filter(|v| *v > 0).map(|v| v.to_string()),
            line.get("location_id").and_then(Value::as_i64).filter(|v| *v > 0).map(|v| v.to_string()),
        ],
    )
    .await?;
    let mut remaining = qty;
    let mut result = Vec::new();
    for mut stock in stocks {
        if remaining <= 0 {
            break;
        }
        if batch_eligibility(&stock) != "ELIGIBLE" {
            continue;
        }
        let stock_qty = micro_of(stock.get("stock_qty"));
        let reserved = micro_of(stock.get("reserved_qty"));
        let available = (stock_qty - reserved).max(0);
        if available <= 0 {
            continue;
        }
        let take = available.min(remaining);
        stock["take"] = json!(qty_text(take));
        result.push(stock);
        remaining -= take;
    }
    if remaining > 0 {
        return Err(util::bad_msg(locale, "wm.stock_insufficient", &detail));
    }
    Ok(result)
}

// ---------------------------------------------------------------------------
// OQC 凭证
// ---------------------------------------------------------------------------

async fn oqc_receipts(
    conn: &mut PgConnection,
    tenant: &str,
    issue_id: i64,
) -> Result<Vec<Value>, sqlx::Error> {
    let rows = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT o.*, \
         (SELECT l.base_uom_name FROM wm_sales_issue_line l WHERE l.line_id = o.issue_line_id) AS base_uom_name \
         FROM wm_sales_issue_oqc o WHERE o.tenant_id = $1 AND o.issue_id = CAST($2 AS bigint) \
         ORDER BY o.scope_id) t",
        &[util::opt(tenant), util::opt(issue_id)],
    )
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let active = row.get("active").and_then(Value::as_i64) == Some(1);
            let inspect_result = row.get("inspect_result").and_then(Value::as_str).unwrap_or("").to_string();
            let status = if active {
                inspect_result.clone()
            } else {
                "SUPERSEDED".to_string()
            };
            json!({
                "scope": {
                    "id": row.get("scope_id").and_then(Value::as_i64).map(|v| v.to_string()),
                    "issue_id": row.get("issue_id").and_then(Value::as_i64).map(|v| v.to_string()),
                    "issue_line_id": row.get("issue_line_id").and_then(Value::as_i64).map(|v| v.to_string()),
                    "issue_code": row.get("issue_code"),
                    "version": row.get("scope_version"),
                    "round": row.get("inspect_round"),
                    "hash": row.get("scope_hash"),
                    "batch_id": row.get("batch_id").and_then(Value::as_i64).map(|v| v.to_string()),
                    "batch_code": row.get("batch_code"),
                },
                "quantity": row.get("quantity"),
                "base_uom": row.get("base_uom"),
                "base_uom_name": row.get("base_uom_name"),
                "status": status,
                "inspection_result": inspect_result,
                "oqc_code": row.get("oqc_code"),
                "used_time": row.get("used_time"),
            })
        })
        .collect())
}

#[allow(clippy::too_many_arguments)]
async fn insert_oqc_row(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    head: &Value,
    line: &Value,
    draft: &Value,
    version: i64,
    round: i64,
) -> Result<(), sqlx::Error> {
    let scope_id = util::next_id(conn, "wm_sales_issue_oqc", "scope_id").await?;
    util::exec(
        conn,
        "INSERT INTO wm_sales_issue_oqc \
         (scope_id, tenant_id, issue_id, issue_line_id, issue_code, so_id, so_line_id, client_id, material_id, \
          material_code, material_name, scope_version, inspect_round, scope_hash, batch_id, batch_code, base_uom, \
          quantity, allocation_json, active, inspect_result, create_sent, create_dept, create_by, create_time) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), $5, CAST($6 AS bigint), \
          CAST($7 AS bigint), CAST($8 AS bigint), CAST($9 AS bigint), $10, $11, CAST($12 AS integer), CAST($13 AS integer), \
          $14, CAST($15 AS bigint), $16, $17, CAST($18 AS numeric), CAST($19 AS jsonb), 1, 'PENDING', 0, 103, CAST($20 AS bigint), now())",
        &[
            util::opt(scope_id),
            util::opt(tenant),
            head.get("issue_id").and_then(Value::as_i64).map(|v| v.to_string()),
            line.get("line_id").and_then(Value::as_i64).map(|v| v.to_string()),
            head.get("issue_code").and_then(Value::as_str).map(str::to_string),
            head.get("so_id").and_then(Value::as_i64).map(|v| v.to_string()),
            line.get("source_doc_line_id").and_then(Value::as_i64).map(|v| v.to_string()),
            head.get("client_id").and_then(Value::as_i64).map(|v| v.to_string()),
            line.get("material_id").and_then(Value::as_i64).map(|v| v.to_string()),
            line.get("material_code").and_then(Value::as_str).map(str::to_string),
            line.get("material_name").and_then(Value::as_str).map(str::to_string),
            util::opt(version),
            util::opt(round),
            draft.get("hash").and_then(Value::as_str).map(str::to_string),
            draft.get("batch_id").and_then(Value::as_i64).map(|v| v.to_string()),
            draft.get("batch_code").and_then(Value::as_str).map(str::to_string),
            line.get("base_uom_id").and_then(Value::as_str).map(str::to_string),
            draft.get("quantity").and_then(Value::as_str).map(str::to_string),
            draft.get("payload").and_then(Value::as_str).map(str::to_string),
            util::opt(user_id),
        ],
    )
    .await?;
    Ok(())
}

async fn retire_oqc_row(
    conn: &mut PgConnection,
    tenant: &str,
    scope_id: i64,
    locale: Locale,
) -> Result<(), ApiError> {
    let rows = util::exec(
        conn,
        "UPDATE wm_sales_issue_oqc SET active = 0, update_time = now() \
         WHERE tenant_id = $1 AND scope_id = CAST($2 AS bigint) AND active = 1 AND used_time IS NULL",
        &[util::opt(tenant), util::opt(scope_id)],
    )
    .await?;
    if rows != 1 {
        return Err(util::bad(locale, "wm.sales_issue_oqc_conflict"));
    }
    Ok(())
}

/// 按当前拣货范围生成批次级送检草稿（payload 摘要与批次主键绑定）。
fn oqc_drafts(head: &Value, line: &Value, allocations: &[Value]) -> Vec<Value> {
    let mut groups: Vec<(Option<i64>, String, Vec<Value>, i128)> = Vec::new();
    for stock in allocations {
        let batch_id = stock.get("batch_id").and_then(Value::as_i64);
        let batch_code = stock.get("batch_code").and_then(Value::as_str).unwrap_or("").to_string();
        let take = micro_of(stock.get("take"));
        let entry = json!({
            "stock_id": stock.get("stock_id").and_then(Value::as_i64).map(|v| v.to_string()),
            "location_id": stock.get("location_id").and_then(Value::as_i64).map(|v| v.to_string()),
            "batch_id": batch_id.map(|v| v.to_string()),
            "batch_code": batch_code,
            "sn_id": stock.get("sn_id").and_then(Value::as_i64).map(|v| v.to_string()),
            "sn_code": stock.get("sn_code"),
            "base_uom": stock.get("base_uom_id"),
            "quantity": qty_text(take),
        });
        if let Some(item) = groups.iter_mut().find(|(bid, _, _, _)| *bid == batch_id) {
            item.1 = batch_code;
            item.2.push(entry);
            item.3 += take;
        } else {
            groups.push((batch_id, batch_code, vec![entry], take));
        }
    }
    let mut drafts = Vec::new();
    for (batch_id, batch_code, mut stocks, qty) in groups {
        stocks.sort_by(|a, b| {
            let ka = a.get("stock_id").and_then(Value::as_str).unwrap_or("");
            let kb = b.get("stock_id").and_then(Value::as_str).unwrap_or("");
            ka.cmp(kb)
        });
        let payload = Value::Array(stocks).to_string();
        let tenant = head.get("tenant_id").and_then(Value::as_str).unwrap_or("");
        let hash = sha_hex(&format!(
            "{tenant}|{}|{}|{}|{}|{}|{}|{}|{}",
            head.get("issue_id").and_then(Value::as_i64).unwrap_or(0),
            line.get("line_id").and_then(Value::as_i64).unwrap_or(0),
            head.get("so_id").and_then(Value::as_i64).unwrap_or(0),
            line.get("source_doc_line_id").and_then(Value::as_i64).unwrap_or(0),
            head.get("warehouse_id").and_then(Value::as_i64).unwrap_or(0),
            line.get("material_id").and_then(Value::as_i64).unwrap_or(0),
            line.get("base_uom_id").and_then(Value::as_str).unwrap_or(""),
            payload
        ));
        drafts.push(json!({
            "batch_id": batch_id,
            "batch_code": batch_code,
            "quantity": qty_text(qty),
            "payload": payload,
            "hash": hash,
        }));
    }
    drafts
}

// ---------------------------------------------------------------------------
// 端点实现（13）
// ---------------------------------------------------------------------------

pub async fn sales_issue_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<DocQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let mut conn = state.pool.acquire().await?;
    let (items, total) =
        si_list_rows(&mut conn, &auth.tenant_id, &q, size, (page - 1) * size).await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn sales_issue_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<DocQuery>,
) -> Result<Response, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let (rows, _) = si_list_rows(&mut conn, &auth.tenant_id, &q, 5000, 0).await?;
    let cols = [
        ("issue_code", "issue_code"),
        ("so_no", "so_no"),
        ("client_name", "client_name"),
        ("warehouse_name", "warehouse_name"),
        ("issue_date", "issue_date"),
        ("total_quantity", "total_quantity"),
        ("total_amount", "total_amount"),
        ("status", "status"),
        ("remark", "remark"),
    ];
    xlsx_response(&rows, &cols, "salesIssue", "salesIssue.xlsx").await
}

pub async fn sales_issue_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Path(issue_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    Ok(Json(ApiEnvelope::ok(
        si_detail(&mut conn, &auth.tenant_id, issue_id, loc).await?,
    )))
}

pub async fn sales_issue_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let lines = body_lines(&body);
    if lines.is_empty() {
        return Err(util::bad(loc, "wm.lines_required"));
    }
    let so_id = int_of(&body, "so_id").filter(|v| *v > 0);
    let client_id = int_of(&body, "client_id").filter(|v| *v > 0);
    let warehouse_id = int_of(&body, "warehouse_id")
        .filter(|v| *v > 0)
        .ok_or_else(|| util::bad(loc, "wm.warehouse_required"))?;
    let issue_date = util::resolve_date(loc, txt(&body, "issue_date").as_deref())?;
    let remark = txt(&body, "remark");
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let source_header = validate_si_draft(conn, &auth.tenant_id, so_id, client_id, &lines, loc).await?;
    let warehouse = warehouse_info(conn, &auth.tenant_id, warehouse_id, loc).await?;
    let client = match client_id {
        Some(cid) => Some(client_info(conn, &auth.tenant_id, cid, loc).await?),
        None => None,
    };
    let so_no = txt(&body, "so_no").or_else(|| {
        source_header
            .as_ref()
            .and_then(|h| h.get("so_no").and_then(Value::as_str).map(str::to_string))
    });
    let issue_id = util::next_id(conn, "wm_sales_issue", "issue_id").await?;
    let issue_code = match txt(&body, "issue_code") {
        Some(code) => code,
        None => {
            let prefix = format!("XSCK{}", issue_date.replace('-', ""));
            util::next_doc_no(conn, "wm_sales_issue", "issue_code", &prefix).await?
        }
    };
    let issue_name = txt(&body, "issue_name").unwrap_or_else(|| issue_code.clone());
    let (total_qty, total_cents) =
        save_si_lines(conn, &auth.tenant_id, auth.user_id, issue_id, &lines, loc).await?;
    util::exec(
        conn,
        "INSERT INTO wm_sales_issue \
         (issue_id, issue_code, issue_name, so_id, so_no, client_id, client_code, client_name, warehouse_id, \
          warehouse_code, warehouse_name, issue_date, total_quantity, total_amount, status, remark, select_flow_id, \
          tenant_id, create_dept, create_by, create_time, update_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, CAST($6 AS bigint), $7, $8, CAST($9 AS bigint), \
          $10, $11, CAST($12 AS date), CAST($13 AS numeric), CAST($14 AS numeric), 'DRAFT', $15, CAST($16 AS bigint), \
          $17, 103, CAST($18 AS bigint), now(), now(), '0')",
        &[
            util::opt(issue_id),
            util::opt(&issue_code),
            util::opt(&issue_name),
            so_id.map(|v| v.to_string()),
            so_no,
            client_id.map(|v| v.to_string()),
            client.as_ref().and_then(|c| c.get("client_code").and_then(Value::as_str)).map(str::to_string),
            client.as_ref().and_then(|c| c.get("client_name").and_then(Value::as_str)).map(str::to_string),
            util::opt(warehouse_id),
            warehouse.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
            warehouse.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
            util::opt(&issue_date),
            util::opt(qty_text(total_qty)),
            util::opt(util::cents_str(total_cents)),
            remark,
            int_of(&body, "select_flow_id").filter(|v| *v > 0).map(|v| v.to_string()),
            util::opt(&auth.tenant_id),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let result = si_detail(conn, &auth.tenant_id, issue_id, loc).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn sales_issue_update(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let issue_id = int_of(&body, "issue_id")
        .filter(|v| *v > 0)
        .ok_or_else(|| util::bad(loc, "wm.issue_not_found"))?;
    let lines = body_lines(&body);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let existing = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT issue_id, issue_code, issue_name, so_id, so_no, client_id, \
         client_code, client_name, warehouse_id, warehouse_code, warehouse_name, issue_date, total_quantity, \
         total_amount, status, remark, select_flow_id FROM wm_sales_issue \
         WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(issue_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.issue_not_found"))?;
    let status = existing.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    if status != "DRAFT" && status != "REJECTED" {
        return Err(util::bad(loc, "wm.sales_issue_edit_locked"));
    }
    if lines.is_empty() {
        return Err(util::bad(loc, "wm.lines_required"));
    }
    let so_id = int_of(&body, "so_id")
        .filter(|v| *v > 0)
        .or_else(|| existing.get("so_id").and_then(Value::as_i64));
    let client_id = int_of(&body, "client_id")
        .filter(|v| *v > 0)
        .or_else(|| existing.get("client_id").and_then(Value::as_i64));
    let warehouse_id = int_of(&body, "warehouse_id")
        .filter(|v| *v > 0)
        .or_else(|| existing.get("warehouse_id").and_then(Value::as_i64))
        .filter(|v| *v > 0)
        .ok_or_else(|| util::bad(loc, "wm.warehouse_required"))?;
    let source_header = validate_si_draft(conn, &auth.tenant_id, so_id, client_id, &lines, loc).await?;
    let warehouse = warehouse_info(conn, &auth.tenant_id, warehouse_id, loc).await?;
    let client = match client_id {
        Some(cid) => Some(client_info(conn, &auth.tenant_id, cid, loc).await?),
        None => None,
    };
    let so_no = txt(&body, "so_no")
        .or_else(|| existing.get("so_no").and_then(Value::as_str).map(str::to_string))
        .or_else(|| {
            source_header
                .as_ref()
                .and_then(|h| h.get("so_no").and_then(Value::as_str).map(str::to_string))
        });
    let issue_date = util::resolve_date(
        loc,
        txt(&body, "issue_date")
            .as_deref()
            .or_else(|| existing.get("issue_date").and_then(Value::as_str)),
    )?;
    let issue_code = txt(&body, "issue_code")
        .or_else(|| existing.get("issue_code").and_then(Value::as_str).map(str::to_string));
    let issue_name = txt(&body, "issue_name")
        .or_else(|| existing.get("issue_name").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default();
    let remark = txt(&body, "remark")
        .or_else(|| existing.get("remark").and_then(Value::as_str).map(str::to_string));
    let select_flow = int_of(&body, "select_flow_id")
        .filter(|v| *v > 0)
        .or_else(|| existing.get("select_flow_id").and_then(Value::as_i64));
    util::exec(
        conn,
        "UPDATE wm_sales_issue SET issue_code = $3, issue_name = $4, so_id = CAST($5 AS bigint), so_no = $6, \
         client_id = CAST($7 AS bigint), client_code = $8, client_name = $9, warehouse_id = CAST($10 AS bigint), \
         warehouse_code = $11, warehouse_name = $12, issue_date = CAST($13 AS date), remark = $14, \
         select_flow_id = CAST($15 AS bigint), update_by = CAST($16 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) AND del_flag = '0' AND status IN ('DRAFT', 'REJECTED')",
        &[
            util::opt(&auth.tenant_id),
            util::opt(issue_id),
            issue_code,
            util::opt(&issue_name),
            so_id.map(|v| v.to_string()),
            so_no,
            client_id.map(|v| v.to_string()),
            client.as_ref().and_then(|c| c.get("client_code").and_then(Value::as_str)).map(str::to_string),
            client.as_ref().and_then(|c| c.get("client_name").and_then(Value::as_str)).map(str::to_string),
            util::opt(warehouse_id),
            warehouse.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
            warehouse.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
            util::opt(&issue_date),
            remark,
            select_flow.map(|v| v.to_string()),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    util::exec(
        conn,
        "DELETE FROM wm_sales_issue_line WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(issue_id)],
    )
    .await?;
    let (total_qty, total_cents) =
        save_si_lines(conn, &auth.tenant_id, auth.user_id, issue_id, &lines, loc).await?;
    util::exec(
        conn,
        "UPDATE wm_sales_issue SET total_quantity = CAST($3 AS numeric), total_amount = CAST($4 AS numeric) \
         WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint)",
        &[
            util::opt(&auth.tenant_id),
            util::opt(issue_id),
            util::opt(qty_text(total_qty)),
            util::opt(util::cents_str(total_cents)),
        ],
    )
    .await?;
    let result = si_detail(conn, &auth.tenant_id, issue_id, loc).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn sales_issue_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Path(raw_ids): Path<String>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let ids = parse_ids(&raw_ids, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    for id in &ids {
        let status = util::scalar(
            conn,
            "SELECT status::text FROM wm_sales_issue WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE",
            &[util::opt(&auth.tenant_id), util::opt(id)],
        )
        .await?;
        match status.as_deref() {
            None => return Err(util::not_found(loc, "wm.issue_not_found")),
            Some("DRAFT") => {}
            Some(_) => return Err(util::bad(loc, "wm.sales_issue_delete_locked")),
        }
    }
    for id in &ids {
        util::exec(
            conn,
            "UPDATE wm_sales_issue_line SET del_flag = '1', update_time = now() WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint)",
            &[util::opt(&auth.tenant_id), util::opt(id)],
        )
        .await?;
        util::exec(
            conn,
            "UPDATE wm_sales_issue SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() \
             WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint)",
            &[util::opt(&auth.tenant_id), util::opt(id), util::opt(auth.user_id)],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": ids.len()}))))
}

pub async fn sales_issue_confirm(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Path(issue_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let rows = util::exec(
        conn,
        "UPDATE wm_sales_issue SET status = 'CONFIRMED', update_by = CAST($3 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) AND del_flag = '0' AND status = 'APPROVED'",
        &[util::opt(&auth.tenant_id), util::opt(issue_id), util::opt(auth.user_id)],
    )
    .await?;
    if rows == 0 {
        let exists = util::scalar(
            conn,
            "SELECT status::text FROM wm_sales_issue WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) AND del_flag = '0'",
            &[util::opt(&auth.tenant_id), util::opt(issue_id)],
        )
        .await?;
        if exists.is_none() {
            return Err(util::not_found(loc, "wm.issue_not_found"));
        }
        return Err(util::bad(loc, "wm.sales_issue_confirm_locked"));
    }
    let result = si_detail(conn, &auth.tenant_id, issue_id, loc).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}


/// Day 109：销售出库过账核销销售订单预留。
/// 按 SO 单号 + 物料 + 仓库匹配 ACTIVE 的 `source_doc_type='SALES_ORDER'` 预留（先到期早的），
/// 按本次已消耗的库存预留量 qty_micro 逐条核销：部分核销扣减 quantity 并累计 consumed_quantity，
/// 剩余为 0 时置 status='CONSUMED' 并记录 consumed_time / consumed_by_doc_*；不重复回退库存占用。
async fn write_off_sales_reservations(
    conn: &mut PgConnection,
    tenant: &str,
    so_no: &str,
    material_id: i64,
    warehouse_id: i64,
    qty_micro: i128,
    issue_id: i64,
    issue_code: &str,
) -> Result<(Vec<Value>, i128), ApiError> {
    if qty_micro <= 0 || so_no.trim().is_empty() {
        return Ok((Vec::new(), 0));
    }
    let rows = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT reservation_id, reservation_no, quantity::text AS quantity, \
         COALESCE(consumed_quantity, 0)::text AS consumed_quantity FROM wm_stock_reservation \
         WHERE tenant_id = $1 AND del_flag = '0' AND status = 'ACTIVE' AND source_doc_type = 'SALES_ORDER' \
           AND source_doc_no = $2 AND material_id = CAST($3 AS bigint) AND warehouse_id = CAST($4 AS bigint) \
         ORDER BY expire_time ASC NULLS LAST, reservation_id ASC FOR UPDATE) t",
        &[
            util::opt(tenant),
            util::opt(so_no),
            util::opt(material_id),
            util::opt(warehouse_id),
        ],
    )
    .await?;
    let mut remaining = qty_micro;
    let mut records: Vec<Value> = Vec::new();
    let mut total_consumed: i128 = 0;
    for row in rows {
        if remaining <= 0 {
            break;
        }
        let reservation_id = row.get("reservation_id").and_then(util::value_as_i64).unwrap_or(0);
        let before = row
            .get("quantity")
            .and_then(Value::as_str)
            .and_then(|text| util::parse_scaled(text, 6))
            .unwrap_or(0);
        let already = row
            .get("consumed_quantity")
            .and_then(Value::as_str)
            .and_then(|text| util::parse_scaled(text, 6))
            .unwrap_or(0);
        if before <= 0 {
            continue;
        }
        let take = before.min(remaining);
        let after = before - take;
        let consumed_after = already + take;
        if after <= 0 {
            util::exec(
                conn,
                "UPDATE wm_stock_reservation SET quantity = 0, consumed_quantity = CAST($2 AS numeric), \
                 status = 'CONSUMED', consumed_time = now(), consumed_by_doc_type = 'WM_SALES_ISSUE', \
                 consumed_by_doc_id = CAST($3 AS bigint), consumed_by_doc_no = $4, update_time = now() \
                 WHERE reservation_id = CAST($1 AS bigint) AND tenant_id = $5",
                &[
                    util::opt(reservation_id),
                    util::opt(util::format_scaled(consumed_after, 6)),
                    util::opt(issue_id),
                    util::opt(issue_code),
                    util::opt(tenant),
                ],
            )
            .await?;
        } else {
            util::exec(
                conn,
                "UPDATE wm_stock_reservation SET quantity = CAST($2 AS numeric), consumed_quantity = CAST($3 AS numeric), \
                 consumed_time = now(), consumed_by_doc_type = 'WM_SALES_ISSUE', consumed_by_doc_id = CAST($4 AS bigint), \
                 consumed_by_doc_no = $5, update_time = now() \
                 WHERE reservation_id = CAST($1 AS bigint) AND tenant_id = $6",
                &[
                    util::opt(reservation_id),
                    util::opt(util::format_scaled(after, 6)),
                    util::opt(util::format_scaled(consumed_after, 6)),
                    util::opt(issue_id),
                    util::opt(issue_code),
                    util::opt(tenant),
                ],
            )
            .await?;
        }
        remaining -= take;
        total_consumed += take;
        records.push(json!({
            "reservationId": reservation_id,
            "reservationNo": row.get("reservation_no"),
            "quantityBefore": util::format_scaled(before, 6),
            "consumedQuantity": util::format_scaled(take, 6),
            "remainingQuantity": util::format_scaled(after, 6),
            "status": if after <= 0 { "CONSUMED" } else { "ACTIVE" },
            "issueId": issue_id,
            "issueCode": issue_code,
        }));
    }
    Ok((records, total_consumed))
}

pub async fn sales_issue_complete(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Path(issue_id): Path<i64>,
    raw: Bytes,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let _body: Value = if raw.is_empty() {
        json!({})
    } else {
        serde_json::from_slice(&raw).unwrap_or_else(|_| json!({}))
    };
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT i.issue_id, i.tenant_id, i.issue_code, i.so_id, i.so_no, i.client_id, \
         i.warehouse_id, i.warehouse_code, i.warehouse_name, i.status FROM wm_sales_issue i \
         WHERE i.tenant_id = $1 AND i.issue_id = CAST($2 AS bigint) AND i.del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(issue_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.issue_not_found"))?;
    if head.get("status").and_then(Value::as_str) != Some("CONFIRMED") {
        return Err(util::bad(loc, "wm.sales_issue_complete_locked"));
    }
    let existing_tx = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM wm_material_stock_tx WHERE tenant_id = $1 \
         AND source_doc_type = 'WM_SALES_ISSUE' AND source_doc_id = CAST($2 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(issue_id)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    if existing_tx > 0 {
        return Err(util::bad(loc, "wm.sales_issue_duplicate_tx"));
    }
    let lines = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, source_doc_line_id, line_no, material_id, material_code, \
         material_name, material_spec, base_uom_id, base_uom_name, batch_id, batch_code, location_id, location_code, \
         location_name, quantity_issue::text AS quantity_issue FROM wm_sales_issue_line \
         WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY line_id FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(issue_id)],
    )
    .await?;
    if lines.is_empty() {
        return Err(util::bad(loc, "wm.lines_required"));
    }
    let so_id = head.get("so_id").and_then(Value::as_i64);
    let so_no = head.get("so_no").and_then(Value::as_str).unwrap_or("").to_string();
    let issue_code = head.get("issue_code").and_then(Value::as_str).unwrap_or("").to_string();
    let issue_warehouse_id = head.get("warehouse_id").and_then(util::value_as_i64).unwrap_or(0);
    let mut inspection_map: Vec<(i64, bool, Value)> = Vec::new();
    for line in &lines {
        let line_id = line.get("line_id").and_then(Value::as_i64).unwrap_or(0);
        let material_id = line.get("material_id").and_then(Value::as_i64).unwrap_or(0);
        let material = issue_exists_material(conn, &auth.tenant_id, material_id).await?;
        let inspection = line_needs_inspection(so_id, material.as_ref());
        inspection_map.push((line_id, inspection, material.unwrap_or(Value::Null)));
    }
    // 需检验行必须已完成该出货范围的批级检验并全部合格
    let mut used_receipt_ids: Vec<(i64, i64)> = Vec::new();
    for (line_id, inspection, _) in &inspection_map {
        if !*inspection {
            continue;
        }
        let receipts = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT scope_id, inspect_result, oqc_id, oqc_code, used_time \
             FROM wm_sales_issue_oqc WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) \
               AND issue_line_id = CAST($3 AS bigint) AND active = 1 ORDER BY scope_id FOR UPDATE) t",
            &[
                util::opt(&auth.tenant_id),
                util::opt(issue_id),
                util::opt(line_id),
            ],
        )
        .await?;
        if receipts.is_empty() {
            return Err(util::bad(loc, "wm.sales_issue_oqc_pending"));
        }
        for receipt in &receipts {
            let qualified = receipt.get("inspect_result").and_then(Value::as_str) == Some("QUALIFIED");
            let has_oqc = receipt.get("oqc_id").map(|v| !v.is_null()).unwrap_or(false);
            let used = receipt.get("used_time").map(|v| !v.is_null()).unwrap_or(false);
            if !qualified || !has_oqc || used {
                return Err(util::bad(loc, "wm.sales_issue_oqc_required"));
            }
            if let Some(scope_id) = receipt.get("scope_id").and_then(Value::as_i64) {
                used_receipt_ids.push((scope_id, *line_id));
            }
        }
    }
    let claimed = util::exec(
        conn,
        "UPDATE wm_sales_issue SET status = 'EXECUTING', update_by = CAST($3 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) AND status = 'CONFIRMED'",
        &[util::opt(&auth.tenant_id), util::opt(issue_id), util::opt(auth.user_id)],
    )
    .await?;
    if claimed != 1 {
        return Err(util::bad(loc, "wm.sales_issue_complete_locked"));
    }
    let mut writeoff_records: Vec<Value> = Vec::new();
    let mut writeoff_total: i128 = 0;
    for (line, (line_id, inspection, material)) in lines.iter().zip(inspection_map.iter()) {
        let line_id = *line_id;
        let line_material_id = line.get("material_id").and_then(util::value_as_i64).unwrap_or(0);
        let qty = micro_of(line.get("quantity_issue"));
        if qty <= 0 {
            return Err(util::bad(loc, "wm.line_invalid"));
        }
        let strict = line_is_strict_serial(if material.is_null() { None } else { Some(material) });
        let mut reserved_consumed = 0i128;
        if strict {
            let allocations = si_allocate_stocks(conn, &auth.tenant_id, &head, line, material, loc).await?;
            for stock in &allocations {
                let stock_id = stock.get("stock_id").and_then(Value::as_i64).unwrap_or(0);
                let stock_qty = micro_of(stock.get("stock_qty"));
                if stock_qty < 1_000_000 {
                    return Err(util::bad(loc, "wm.stock_insufficient"));
                }
                let before_total = micro_of(stock.get("total_cost"));
                let amount_out = if stock_qty > 0 {
                    (before_total * 1_000_000 + stock_qty / 2) / stock_qty
                } else {
                    0
                };
                let after_qty = stock_qty - 1_000_000;
                let after_total = (before_total - amount_out).max(0);
                let new_unit = if after_qty > 0 {
                    (after_total * 1_000_000 + after_qty / 2) / after_qty
                } else {
                    0
                };
                let version = stock.get("version").and_then(Value::as_i64).unwrap_or(0);
                let updated = util::exec(
                    conn,
                    "UPDATE wm_material_stock SET stock_quantity = CAST($2 AS numeric), total_cost = CAST($3 AS numeric), \
                     unit_cost = CAST($4 AS numeric), version = COALESCE(version, 0) + 1, update_time = now() \
                     WHERE stock_id = CAST($1 AS bigint) AND tenant_id = $5 AND del_flag = '0' \
                       AND COALESCE(version, 0) = CAST($6 AS integer) AND stock_quantity >= 1",
                    &[
                        util::opt(stock_id),
                        util::opt(qty_text(after_qty)),
                        util::opt(qty_text(after_total)),
                        util::opt(qty_text(new_unit)),
                        util::opt(&auth.tenant_id),
                        util::opt(version),
                    ],
                )
                .await?;
                if updated != 1 {
                    return Err(util::bad(loc, "wm.stock_conflict"));
                }
                insert_journal_tx(
                    conn,
                    &auth.tenant_id,
                    auth.user_id,
                    stock,
                    &JournalTx {
                        tx_type: "SALES_OUT",
                        flag: -1,
                        qty: 1_000_000,
                        before: stock_qty,
                        after: after_qty,
                        unit_cost: amount_out,
                        amount: amount_out,
                        doc_type: "WM_SALES_ISSUE",
                        doc_id: issue_id,
                        doc_code: &issue_code,
                        line_id,
                    },
                )
                .await?;
                if let Some(sn_id) = stock.get("sn_id").and_then(Value::as_i64) {
                    util::exec(
                        conn,
                        "UPDATE wm_sn SET status = 'ISSUED', stock_id = NULL, location_id = NULL, \
                         update_by = CAST($3 AS bigint), update_time = now() \
                         WHERE tenant_id = $1 AND sn_id = CAST($2 AS bigint) AND del_flag = '0'",
                        &[util::opt(&auth.tenant_id), util::opt(sn_id), util::opt(auth.user_id)],
                    )
                    .await?;
                }
                if let Some(bid) = stock.get("batch_id").and_then(Value::as_i64) {
                    util::exec(
                        conn,
                        "UPDATE wm_batch SET issued_qty = COALESCE(issued_qty, 0) + 1, update_time = now() \
                         WHERE batch_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
                        &[util::opt(bid), util::opt(&auth.tenant_id)],
                    )
                    .await?;
                }
            }
        } else {
            let allocations = si_allocate_stocks(conn, &auth.tenant_id, &head, line, material, loc).await?;
            for stock in &allocations {
                let take = micro_of(stock.get("take"));
                let stock_id = stock.get("stock_id").and_then(Value::as_i64).unwrap_or(0);
                let stock_qty = micro_of(stock.get("stock_qty"));
                let reserved = micro_of(stock.get("reserved_qty"));
                let reserved_take = reserved.min(take).max(0);
                let before_total = micro_of(stock.get("total_cost"));
                let amount_out = if stock_qty > 0 {
                    (before_total * take + stock_qty / 2) / stock_qty
                } else {
                    0
                };
                let after_qty = stock_qty - take;
                let after_reserved = reserved - reserved_take;
                let after_total = (before_total - amount_out).max(0);
                let new_unit = if after_qty > 0 {
                    (after_total * 1_000_000 + after_qty / 2) / after_qty
                } else {
                    0
                };
                let out_unit_cost = if take > 0 {
                    (amount_out * 1_000_000 + take / 2) / take
                } else {
                    0
                };
                let version = stock.get("version").and_then(Value::as_i64).unwrap_or(0);
                let updated = util::exec(
                    conn,
                    "UPDATE wm_material_stock SET stock_quantity = CAST($2 AS numeric), reserved_quantity = CAST($3 AS numeric), \
                     total_cost = CAST($4 AS numeric), unit_cost = CAST($5 AS numeric), version = COALESCE(version, 0) + 1, update_time = now() \
                     WHERE stock_id = CAST($1 AS bigint) AND tenant_id = $6 AND del_flag = '0' \
                       AND COALESCE(frozen_flag, 0) = 0 AND COALESCE(version, 0) = CAST($7 AS integer) \
                       AND COALESCE(reserved_quantity, 0) >= CAST($3 AS numeric) \
                       AND COALESCE(stock_quantity, 0) - COALESCE(reserved_quantity, 0) >= CAST($8 AS numeric) \
                       AND COALESCE(stock_quantity, 0) >= CAST($2 AS numeric)",
                    &[
                        util::opt(stock_id),
                        util::opt(qty_text(after_qty)),
                        util::opt(qty_text(after_reserved)),
                        util::opt(qty_text(after_total)),
                        util::opt(qty_text(new_unit)),
                        util::opt(&auth.tenant_id),
                        util::opt(version),
                        util::opt(qty_text(take)),
                    ],
                )
                .await?;
                if updated != 1 {
                    return Err(util::bad(loc, "wm.stock_conflict"));
                }
                if let Some(so_id) = so_id {
                    if reserved_take > 0 {
                        insert_journal_tx(
                            conn,
                            &auth.tenant_id,
                            auth.user_id,
                            &stock,
                            &JournalTx {
                                tx_type: "CONSUME_RESERVE",
                                flag: 0,
                                qty: reserved_take,
                                before: stock_qty,
                                after: stock_qty,
                                unit_cost: 0,
                                amount: 0,
                                doc_type: "SALES_ORDER",
                                doc_id: so_id,
                                doc_code: &so_no,
                                line_id: line
                                    .get("source_doc_line_id")
                                    .and_then(Value::as_i64)
                                    .unwrap_or(line_id),
                            },
                        )
                        .await?;
                    }
                }
                insert_journal_tx(
                    conn,
                    &auth.tenant_id,
                    auth.user_id,
                    stock,
                    &JournalTx {
                        tx_type: "SALES_OUT",
                        flag: -1,
                        qty: take,
                        before: stock_qty,
                        after: after_qty,
                        unit_cost: out_unit_cost,
                        amount: amount_out,
                        doc_type: "WM_SALES_ISSUE",
                        doc_id: issue_id,
                        doc_code: &issue_code,
                        line_id,
                    },
                )
                .await?;
                if let Some(bid) = stock.get("batch_id").and_then(Value::as_i64) {
                    util::exec(
                        conn,
                        "UPDATE wm_batch SET issued_qty = COALESCE(issued_qty, 0) + CAST($2 AS numeric), update_time = now() \
                         WHERE batch_id = CAST($1 AS bigint) AND tenant_id = $3 AND del_flag = '0'",
                        &[
                            util::opt(bid),
                            util::opt(qty_text(take)),
                            util::opt(&auth.tenant_id),
                        ],
                    )
                    .await?;
                }
                reserved_consumed += reserved_take;
            }
        }
        if let Some(so_id) = so_id {
            if reserved_consumed > 0 {
                let (records, consumed) = write_off_sales_reservations(
                    conn,
                    &auth.tenant_id,
                    &so_no,
                    line_material_id,
                    issue_warehouse_id,
                    reserved_consumed,
                    issue_id,
                    &issue_code,
                )
                .await?;
                writeoff_total += consumed;
                writeoff_records.extend(records);
            }
        }
        if let (Some(so_id), Some(source_line_id)) =
            (so_id, line.get("source_doc_line_id").and_then(Value::as_i64))
        {
            util::exec(
                conn,
                "UPDATE so_sales_order_line SET \
                 reserved_qty = GREATEST(COALESCE(reserved_qty, 0) - CAST($3 AS numeric), 0), \
                 delivered_qty = COALESCE(delivered_qty, 0) + CAST($4 AS numeric), \
                 fulfilled_qty = COALESCE(fulfilled_qty, 0) + CAST($4 AS numeric), \
                 line_status = CASE WHEN COALESCE(ordered_qty, 0) > 0 \
                    AND COALESCE(delivered_qty, 0) + CAST($4 AS numeric) >= ordered_qty THEN 'FULFILLED' \
                    ELSE 'PARTIALLY_FULFILLED' END, update_time = now() \
                 WHERE tenant_id = $5 AND so_id = CAST($2 AS bigint) AND line_id = CAST($1 AS bigint)",
                &[
                    util::opt(source_line_id),
                    util::opt(so_id),
                    util::opt(qty_text(reserved_consumed)),
                    util::opt(qty_text(qty)),
                    util::opt(&auth.tenant_id),
                ],
            )
            .await?;
        }
        util::exec(
            conn,
            "UPDATE wm_sales_issue_line SET oqc_required_at_posting = CAST($3 AS smallint), update_time = now() \
             WHERE tenant_id = $1 AND line_id = CAST($2 AS bigint)",
            &[
                util::opt(&auth.tenant_id),
                util::opt(line_id),
                Some(if *inspection { "1".to_string() } else { "0".to_string() }),
            ],
        )
        .await?;
    }
    for (scope_id, _line_id) in &used_receipt_ids {
        util::exec(
            conn,
            "UPDATE wm_sales_issue_oqc SET used_time = now(), update_time = now() \
             WHERE tenant_id = $1 AND scope_id = CAST($2 AS bigint) AND active = 1 AND inspect_result = 'QUALIFIED' AND used_time IS NULL",
            &[util::opt(&auth.tenant_id), util::opt(scope_id)],
        )
        .await?;
    }
    util::exec(
        conn,
        "UPDATE wm_sales_issue SET status = 'COMPLETED', update_by = CAST($3 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) AND status = 'EXECUTING'",
        &[util::opt(&auth.tenant_id), util::opt(issue_id), util::opt(auth.user_id)],
    )
    .await?;
    let mut result = si_detail(conn, &auth.tenant_id, issue_id, loc).await?;
    if let Some(obj) = result.as_object_mut() {
        obj.insert(
            "reservationWriteoff".to_string(),
            json!({
                "consumedCount": writeoff_records.len(),
                "consumedQuantity": util::format_scaled(writeoff_total, 6),
                "records": writeoff_records,
            }),
        );
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn sales_issue_oqc_prepare(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Path(issue_id): Path<i64>,
    raw: Bytes,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let body: Value = if raw.is_empty() {
        json!({})
    } else {
        serde_json::from_slice(&raw).unwrap_or_else(|_| json!({}))
    };
    let _ = &body;
    let repeat = q
        .repeat
        .as_deref()
        .map(|v| v.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT i.issue_id, i.tenant_id, i.issue_code, i.so_id, i.so_no, i.client_id, \
         i.warehouse_id, i.status FROM wm_sales_issue i \
         WHERE i.tenant_id = $1 AND i.issue_id = CAST($2 AS bigint) AND i.del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(issue_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.issue_not_found"))?;
    let status = head.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    if status != "APPROVED" && status != "CONFIRMED" {
        return Err(util::bad(loc, "wm.sales_issue_oqc_status"));
    }
    let lines = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, source_doc_line_id, line_no, material_id, material_code, \
         material_name, material_spec, base_uom_id, base_uom_name, batch_id, batch_code, location_id, location_code, \
         location_name, quantity_issue::text AS quantity_issue FROM wm_sales_issue_line \
         WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY line_id FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(issue_id)],
    )
    .await?;
    let so_id = head.get("so_id").and_then(Value::as_i64);
    for line in &lines {
        let line_id = line.get("line_id").and_then(Value::as_i64).unwrap_or(0);
        let material_id = line.get("material_id").and_then(Value::as_i64).unwrap_or(0);
        let material = issue_exists_material(conn, &auth.tenant_id, material_id).await?;
        if !line_needs_inspection(so_id, material.as_ref()) {
            continue;
        }
        let allocations = si_allocate_stocks(conn, &auth.tenant_id, &head, line, material.as_ref().unwrap_or(&Value::Null), loc).await?;
        let drafts = oqc_drafts(&head, line, &allocations);
        let history = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT scope_id, scope_version, inspect_round, scope_hash, inspect_result, \
             disposal_time, active FROM wm_sales_issue_oqc WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) \
               AND issue_line_id = CAST($3 AS bigint) ORDER BY scope_id FOR UPDATE) t",
            &[
                util::opt(&auth.tenant_id),
                util::opt(issue_id),
                util::opt(line_id),
            ],
        )
        .await?;
        let active: Vec<&Value> = history
            .iter()
            .filter(|row| row.get("active").and_then(Value::as_i64) == Some(1))
            .collect();
        let active_versions: std::collections::HashSet<i64> = active
            .iter()
            .filter_map(|r| r.get("scope_version").and_then(Value::as_i64))
            .collect();
        let mut active_hashes: Vec<String> = active
            .iter()
            .filter_map(|r| r.get("scope_hash").and_then(Value::as_str).map(str::to_string))
            .collect();
        active_hashes.sort();
        let mut draft_hashes: Vec<String> = drafts
            .iter()
            .filter_map(|r| r.get("hash").and_then(Value::as_str).map(str::to_string))
            .collect();
        draft_hashes.sort();
        let same = active.len() == drafts.len() && active_versions.len() <= 1 && active_hashes == draft_hashes;
        if same {
            if repeat {
                for prior in &active {
                    if prior.get("inspect_result").and_then(Value::as_str) != Some("UNQUALIFIED") {
                        continue;
                    }
                    if prior.get("disposal_time").map(|v| v.is_null()).unwrap_or(true) {
                        return Err(util::bad(loc, "wm.sales_issue_oqc_disposal_required"));
                    }
                    let scope_id = prior.get("scope_id").and_then(Value::as_i64).unwrap_or(0);
                    retire_oqc_row(conn, &auth.tenant_id, scope_id, loc).await?;
                    let prior_hash = prior.get("scope_hash").and_then(Value::as_str).unwrap_or("");
                    let draft = drafts
                        .iter()
                        .find(|d| d.get("hash").and_then(Value::as_str) == Some(prior_hash))
                        .ok_or_else(|| util::bad(loc, "wm.sales_issue_oqc_conflict"))?;
                    let version = prior.get("scope_version").and_then(Value::as_i64).unwrap_or(1);
                    let round = prior.get("inspect_round").and_then(Value::as_i64).unwrap_or(1) + 1;
                    insert_oqc_row(conn, &auth.tenant_id, auth.user_id, &head, line, draft, version, round).await?;
                }
            }
            continue;
        }
        if repeat {
            return Err(util::bad(loc, "wm.sales_issue_oqc_scope_changed"));
        }
        for prior in &active {
            let scope_id = prior.get("scope_id").and_then(Value::as_i64).unwrap_or(0);
            retire_oqc_row(conn, &auth.tenant_id, scope_id, loc).await?;
        }
        let version = history
            .iter()
            .filter_map(|r| r.get("scope_version").and_then(Value::as_i64))
            .max()
            .unwrap_or(0)
            + 1;
        for draft in &drafts {
            insert_oqc_row(conn, &auth.tenant_id, auth.user_id, &head, line, draft, version, 1).await?;
        }
    }
    let receipts = oqc_receipts(conn, &auth.tenant_id, issue_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!(receipts))))
}

pub async fn sales_issue_oqc_receipts(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Path(issue_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let exists = util::scalar(
        &mut conn,
        "SELECT COUNT(*)::text FROM wm_sales_issue WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) AND del_flag = '0'",
        &[util::opt(&auth.tenant_id), util::opt(issue_id)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    if exists == "0" {
        return Err(util::not_found(loc, "wm.issue_not_found"));
    }
    let receipts = oqc_receipts(&mut conn, &auth.tenant_id, issue_id).await?;
    Ok(Json(ApiEnvelope::ok(json!(receipts))))
}

pub async fn sales_issue_picking(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Path(issue_id): Path<i64>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT issue_id, issue_code, so_id, so_no, warehouse_id, status \
         FROM wm_sales_issue WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(issue_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.issue_not_found"))?;
    let status = head.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    if head.get("so_id").and_then(Value::as_i64).is_none()
        || (status != "APPROVED" && status != "CONFIRMED")
    {
        return Err(util::bad(loc, "wm.sales_issue_pick_locked"));
    }
    let posted = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM wm_material_stock_tx WHERE tenant_id = $1 \
         AND source_doc_type = 'WM_SALES_ISSUE' AND source_doc_id = CAST($2 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(issue_id)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    if posted != "0" {
        return Err(util::bad(loc, "wm.sales_issue_pick_posted"));
    }
    let lines = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, source_doc_line_id, material_id, material_code, material_name, \
         material_spec, base_uom_id, base_uom_name, batch_id, batch_code, location_id, location_code, location_name, \
         quantity_issue::text AS quantity_issue FROM wm_sales_issue_line \
         WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY line_id FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(issue_id)],
    )
    .await?;
    let line_id = int_of(&body, "line_id").filter(|v| *v > 0).ok_or_else(|| util::bad(loc, "wm.line_invalid"))?;
    let line = lines
        .iter()
        .find(|l| l.get("line_id").and_then(Value::as_i64) == Some(line_id))
        .cloned()
        .ok_or_else(|| util::bad(loc, "wm.sales_issue_line_missing"))?;
    let detail_version = txt(&body, "detail_version").ok_or_else(|| util::bad(loc, "wm.sales_issue_pick_stale"))?;
    let current_version = line_detail_version(issue_id, &line);
    if detail_version != current_version {
        return Err(util::bad(loc, "wm.sales_issue_pick_stale"));
    }
    let keep_coordinates = body
        .get("keepCoordinates")
        .or_else(|| body.get("keep_coordinates"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let stock_id = int_of(&body, "stock_id").filter(|v| *v > 0);
    if keep_coordinates && stock_id.is_some() {
        return Err(util::bad(loc, "wm.sales_issue_pick_conflict"));
    }
    let material_id = line.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let material = issue_exists_material(conn, &auth.tenant_id, material_id).await?;
    let strict = line_is_strict_serial(material.as_ref());
    let read_ids = |key: &str, alt: &str| -> Vec<i64> {
        body.get(key)
            .or_else(|| body.get(alt))
            .and_then(Value::as_array)
            .map(|arr| arr.iter().filter_map(util::value_as_i64).collect())
            .unwrap_or_default()
    };
    let requested_ids = read_ids("serialIds", "serial_ids");
    let original_ids = read_ids("originalSerialIds", "original_serial_ids");
    if !strict && !requested_ids.is_empty() {
        return Err(util::bad(loc, "wm.sales_issue_pick_qty_only"));
    }
    let selected = match stock_id {
        Some(sid) => {
            let stock = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT stock_id, material_id, base_uom_id, warehouse_id, batch_id, \
                 batch_code, location_id, location_code, location_name, COALESCE(stock_quantity, 0)::text AS stock_qty, \
                 COALESCE(reserved_quantity, 0)::text AS reserved_qty, COALESCE(frozen_flag, 0) AS frozen_flag \
                 FROM wm_material_stock WHERE tenant_id = $1 AND stock_id = CAST($2 AS bigint) AND del_flag = '0') t",
                &[util::opt(&auth.tenant_id), util::opt(sid)],
            )
            .await?
            .ok_or_else(|| util::bad(loc, "wm.sales_issue_pick_stock_invalid"))?;
            let ok = stock.get("warehouse_id").and_then(Value::as_i64)
                == head.get("warehouse_id").and_then(Value::as_i64)
                && stock.get("material_id").and_then(Value::as_i64) == Some(material_id)
                && (line.get("base_uom_id").map(|v| v.is_null()).unwrap_or(true)
                    || stock.get("base_uom_id").and_then(Value::as_str)
                        == line.get("base_uom_id").and_then(Value::as_str));
            if !ok {
                return Err(util::bad(loc, "wm.sales_issue_pick_stock_invalid"));
            }
            Some(stock)
        }
        None => None,
    };
    let current_ids = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT identity_id FROM wm_document_sn \
         WHERE tenant_id = $1 AND source_doc_type = 'WM_SALES_ISSUE' AND source_doc_id = CAST($2 AS bigint) \
           AND source_doc_line_id = CAST($3 AS bigint) ORDER BY identity_id) t",
        &[util::opt(&auth.tenant_id), util::opt(issue_id), util::opt(line_id)],
    )
    .await?
    .into_iter()
    .filter_map(|r| r.get("identity_id").and_then(Value::as_i64))
    .collect::<Vec<i64>>();
    let mut new_batch_id = line.get("batch_id").cloned().unwrap_or(Value::Null);
    let mut new_batch_code = line.get("batch_code").cloned().unwrap_or(Value::Null);
    let mut new_location_id = line.get("location_id").cloned().unwrap_or(Value::Null);
    let mut new_location_code = line.get("location_code").cloned().unwrap_or(Value::Null);
    let mut new_location_name = line.get("location_name").cloned().unwrap_or(Value::Null);
    if !keep_coordinates {
        match &selected {
            Some(stock) => {
                new_batch_id = stock.get("batch_id").cloned().unwrap_or(Value::Null);
                new_batch_code = stock.get("batch_code").cloned().unwrap_or(Value::Null);
                new_location_id = stock.get("location_id").cloned().unwrap_or(Value::Null);
                new_location_code = stock.get("location_code").cloned().unwrap_or(Value::Null);
                new_location_name = stock.get("location_name").cloned().unwrap_or(Value::Null);
            }
            None => {
                new_batch_id = Value::Null;
                new_batch_code = Value::Null;
                new_location_id = Value::Null;
                new_location_code = Value::Null;
                new_location_name = Value::Null;
            }
        }
    }
    let same_coordinates = line.get("batch_id") == Some(&new_batch_id) && line.get("location_id") == Some(&new_location_id);
    let mut sorted_requested = requested_ids.clone();
    sorted_requested.sort();
    sorted_requested.dedup();
    let mut sorted_original = original_ids.clone();
    sorted_original.sort();
    sorted_original.dedup();
    let serial_same = !strict || sorted_requested == {
        let mut c = current_ids.clone();
        c.sort();
        c
    };
    if same_coordinates && serial_same {
        let result = si_detail(conn, &auth.tenant_id, issue_id, loc).await?;
        tx.commit().await?;
        return Ok(Json(ApiEnvelope::ok(result)));
    }
    if strict {
        if sorted_original != {
            let mut c = current_ids.clone();
            c.sort();
            c
        } {
            return Err(util::bad(loc, "wm.sales_issue_pick_stale"));
        }
        if sorted_requested.len() != requested_ids.len() {
            return Err(util::bad(loc, "wm.sales_issue_pick_serial_invalid"));
        }
        let qty = micro_of(line.get("quantity_issue"));
        if qty % 1_000_000 != 0 || sorted_requested.len() as i128 != qty / 1_000_000 {
            return Err(util::bad(loc, "wm.sales_issue_pick_serial_invalid"));
        }
        if !sorted_requested.is_empty() {
            // 校验序列号属于当前物料、当前仓库且未被本单其他行占用
            for sn_id in &sorted_requested {
                let sn = util::one(
                    conn,
                    "SELECT row_to_json(t)::text FROM (SELECT n.sn_id, n.stock_id, n.material_id, n.warehouse_id, \
                     n.status, s.stock_id AS real_stock_id, s.warehouse_id AS stock_warehouse_id, \
                     s.material_id AS stock_material_id, s.stock_quantity::text AS stock_qty, \
                     s.batch_id AS stock_batch_id, COALESCE(s.frozen_flag, 0) AS frozen_flag, \
                     COALESCE(s.tracking_version, 1) AS tracking_version \
                     FROM wm_sn n LEFT JOIN wm_material_stock s ON s.stock_id = n.stock_id AND s.tenant_id = n.tenant_id \
                       AND s.del_flag = '0' \
                     WHERE n.tenant_id = $1 AND n.sn_id = CAST($2 AS bigint) AND n.del_flag = '0') t",
                    &[util::opt(&auth.tenant_id), util::opt(sn_id)],
                )
                .await?
                .ok_or_else(|| util::bad(loc, "wm.sales_issue_pick_serial_invalid"))?;
                let ok = sn.get("status").and_then(Value::as_str) == Some("IN_STOCK")
                    && sn.get("material_id").and_then(Value::as_i64) == Some(material_id)
                    && sn.get("warehouse_id").and_then(Value::as_i64)
                        == head.get("warehouse_id").and_then(Value::as_i64)
                    && sn.get("real_stock_id").is_some()
                    && sn.get("stock_warehouse_id").and_then(Value::as_i64)
                        == head.get("warehouse_id").and_then(Value::as_i64)
                    && sn.get("stock_material_id").and_then(Value::as_i64) == Some(material_id)
                    && micro_of(sn.get("stock_qty")) >= 1_000_000
                    && sn.get("frozen_flag").and_then(Value::as_i64).unwrap_or(0) == 0;
                if !ok {
                    return Err(util::bad(loc, "wm.sales_issue_pick_serial_invalid"));
                }
                let taken = util::scalar(
                    conn,
                    "SELECT COUNT(*)::text FROM wm_document_sn WHERE tenant_id = $1 \
                     AND source_doc_type = 'WM_SALES_ISSUE' AND source_doc_id = CAST($2 AS bigint) \
                     AND source_doc_line_id <> CAST($3 AS bigint) AND identity_id = CAST($4 AS bigint)",
                    &[
                        util::opt(&auth.tenant_id),
                        util::opt(issue_id),
                        util::opt(line_id),
                        util::opt(sn_id),
                    ],
                )
                .await?
                .unwrap_or_else(|| "0".to_string());
                if taken != "0" {
                    return Err(util::bad(loc, "wm.sales_issue_pick_serial_invalid"));
                }
            }
            // 清空并重写本行序列选择
            util::exec(
                conn,
                "DELETE FROM wm_document_sn WHERE tenant_id = $1 AND source_doc_type = 'WM_SALES_ISSUE' \
                 AND source_doc_id = CAST($2 AS bigint) AND source_doc_line_id = CAST($3 AS bigint)",
                &[util::opt(&auth.tenant_id), util::opt(issue_id), util::opt(line_id)],
            )
            .await?;
            for (index, sn_id) in sorted_requested.iter().enumerate() {
                let sn = util::one(
                    conn,
                    "SELECT row_to_json(t)::text FROM (SELECT n.sn_id, n.stock_id, n.batch_id, s.batch_id AS stock_batch_id \
                     FROM wm_sn n LEFT JOIN wm_material_stock s ON s.stock_id = n.stock_id AND s.tenant_id = n.tenant_id \
                       AND s.del_flag = '0' \
                     WHERE n.tenant_id = $1 AND n.sn_id = CAST($2 AS bigint) AND n.del_flag = '0') t",
                    &[util::opt(&auth.tenant_id), util::opt(sn_id)],
                )
                .await?
                .ok_or_else(|| util::bad(loc, "wm.sales_issue_pick_serial_invalid"))?;
                let doc_sn_id = util::next_id(conn, "wm_document_sn", "document_sn_id").await?;
                let command = sha_hex(&format!(
                    "WM_SALES_ISSUE:{issue_id}:{line_id}:{current_version}:{sn_id}"
                ));
                util::exec(
                    conn,
                    "INSERT INTO wm_document_sn \
                     (document_sn_id, tenant_id, command_id, line_no, source_doc_type, source_doc_id, source_doc_line_id, \
                      detail_version, identity_id, material_id, batch_id, source_stock_id, target_location_id, quantity, created_at) \
                     VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), 'WM_SALES_ISSUE', CAST($5 AS bigint), CAST($6 AS bigint), \
                      CAST($7 AS bigint), CAST($8 AS bigint), CAST($9 AS bigint), CAST($10 AS bigint), CAST($11 AS bigint), CAST($12 AS bigint), 1, now())",
                    &[
                        util::opt(doc_sn_id),
                        util::opt(&auth.tenant_id),
                        util::opt(&command),
                        util::opt((index + 1).to_string()),
                        util::opt(issue_id),
                        util::opt(line_id),
                        Some("1".to_string()),
                        util::opt(sn_id),
                        util::opt(material_id),
                        sn.get("batch_id")
                            .and_then(Value::as_i64)
                            .or_else(|| sn.get("stock_batch_id").and_then(Value::as_i64))
                            .map(|v| v.to_string()),
                        sn.get("stock_id").and_then(Value::as_i64).map(|v| v.to_string()),
                        sn.get("stock_id").map(|v| v.to_string()),
                    ],
                )
                .await?;
            }
        } else {
            util::exec(
                conn,
                "DELETE FROM wm_document_sn WHERE tenant_id = $1 AND source_doc_type = 'WM_SALES_ISSUE' \
                 AND source_doc_id = CAST($2 AS bigint) AND source_doc_line_id = CAST($3 AS bigint)",
                &[util::opt(&auth.tenant_id), util::opt(issue_id), util::opt(line_id)],
            )
            .await?;
        }
    } else if !current_ids.is_empty() {
        util::exec(
            conn,
            "DELETE FROM wm_document_sn WHERE tenant_id = $1 AND source_doc_type = 'WM_SALES_ISSUE' \
             AND source_doc_id = CAST($2 AS bigint) AND source_doc_line_id = CAST($3 AS bigint)",
            &[util::opt(&auth.tenant_id), util::opt(issue_id), util::opt(line_id)],
        )
        .await?;
    }
    if !same_coordinates {
        let changed = util::exec(
            conn,
            "UPDATE wm_sales_issue_line SET batch_id = CAST($3 AS bigint), batch_code = $4, \
             location_id = CAST($5 AS bigint), location_code = $6, location_name = $7, update_time = now() \
             WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) AND line_id = CAST($8 AS bigint)",
            &[
                util::opt(&auth.tenant_id),
                util::opt(issue_id),
                new_batch_id.as_i64().map(|v| v.to_string()),
                new_batch_code.as_str().map(str::to_string),
                new_location_id.as_i64().map(|v| v.to_string()),
                new_location_code.as_str().map(str::to_string),
                new_location_name.as_str().map(str::to_string),
                util::opt(line_id),
            ],
        )
        .await?;
        if changed != 1 {
            return Err(util::bad(loc, "wm.sales_issue_pick_stale"));
        }
    }
    // 拣货范围变化后退役本行旧的待出库 OQC 凭证
    util::exec(
        conn,
        "UPDATE wm_sales_issue_oqc SET active = 0, update_time = now() \
         WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) AND issue_line_id = CAST($3 AS bigint) \
           AND active = 1 AND used_time IS NULL",
        &[util::opt(&auth.tenant_id), util::opt(issue_id), util::opt(line_id)],
    )
    .await?;
    let result = si_detail(conn, &auth.tenant_id, issue_id, loc).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn sales_issue_submit(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Path(issue_id): Path<i64>,
    raw: Bytes,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let body: Value = if raw.is_empty() {
        json!({})
    } else {
        serde_json::from_slice(&raw).unwrap_or_else(|_| json!({}))
    };
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT issue_id, status, select_flow_id FROM wm_sales_issue \
         WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(issue_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.issue_not_found"))?;
    let status = head.get("status").and_then(Value::as_str).unwrap_or("");
    if status != "DRAFT" && status != "REJECTED" {
        return Err(util::bad(loc, "wm.sales_issue_submit_locked"));
    }
    let flow = int_of(&body, "select_flow_id")
        .or(q.select_flow_id)
        .or_else(|| head.get("select_flow_id").and_then(Value::as_i64));
    let Some(flow) = flow else {
        return Err(util::bad(loc, "wm.flow_required"));
    };
    util::exec(
        conn,
        "UPDATE wm_sales_issue SET status = 'APPROVED', select_flow_id = CAST($3 AS bigint), \
         update_by = CAST($4 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) AND status IN ('DRAFT', 'REJECTED')",
        &[
            util::opt(&auth.tenant_id),
            util::opt(issue_id),
            util::opt(flow),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "issue_id": issue_id,
        "status": "APPROVED",
        "select_flow_id": flow,
    }))))
}

pub async fn sales_issue_proc(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Path(issue_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let flow = util::scalar(
        &mut conn,
        "SELECT COALESCE(CAST(select_flow_id AS text), '') FROM wm_sales_issue \
         WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) AND del_flag = '0'",
        &[util::opt(&auth.tenant_id), util::opt(issue_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.issue_not_found"))?;
    Ok(Json(ApiEnvelope::ok(json!(flow))))
}
