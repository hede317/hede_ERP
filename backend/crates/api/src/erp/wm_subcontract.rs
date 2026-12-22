//! Batch B-8：erp/wm 委外发料 / 委外收货（PCBA 委外闭环，2 Controller / 19 接口）：
//! - WmSubcontractIssueController 6：列表/详情/备料建议（FEFO-FIFO 可用库存）/创建（BOM快照行校验、超发守卫、单号自动生成）/
//!   删除（仅草稿）/过账（订单维度加锁、CAS DRAFT→POSTED、按分配或自动扣库存写 SUBCONTRACT_ISSUE 流水、快照已发量守卫、
//!   自供行全部发齐推进委外订单 RELEASED 并自动生成委外工单）
//! - WmSubcontractReceiveController 13：列表/详情/可选库位/处置视图/登记拒收处置/处置后续收货/补货正式SN/
//!   创建收货草稿（默认订单目标仓、入库资格校验、必检自动建 IQC）/删除草稿/补建 IQC/实物序列读取与保存/收货过账
//!   （锁序 订单→收货单、IQC 合格门禁与范围核对、CAS 认领、自动建批次或严格单件逐件入库、订单实收累加与达量完工）
//! 所有 SQL 参数绑定并按 AuthContext.tenant_id 隔离；委外原版权限点 `prd:subcontract:query/issue/receive`
//! 兼容本系统既有 `prd:subcontract:list/edit` 权限点。

use std::collections::{HashMap, HashSet};

use axum::body::Bytes;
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

use super::util;
use super::wm_batch;
use super::wm_master::{int_of, txt};
use super::wm_miscdocs::{insert_journal_tx, micro_of, qty_text, warehouse_info, JournalTx};

// ---------------------------------------------------------------------------
// 常量与公共辅助
// ---------------------------------------------------------------------------

const ISSUE_COLS: &str = "i.issue_id, i.tenant_id, i.issue_no, i.subcontract_id, i.subcontract_no, i.issue_date, \
    i.status, i.issuer_name, i.total_qty::text AS total_qty, i.remark, i.create_by, i.create_time, i.update_by, i.update_time";

const ISSUE_LINE_COLS: &str = "l.line_id, l.issue_id, l.subcontract_id, l.subcontract_no, l.bom_line_id, l.material_id, \
    l.material_code, l.material_name, l.material_spec, l.base_uom_name, l.issue_qty::text AS issue_qty, \
    l.alloc_json, l.remark, l.create_time";

const RECEIVE_COLS: &str = "r.receive_id, r.tenant_id, r.receive_no, r.subcontract_id, r.subcontract_no, \
    r.material_id, r.material_code, r.material_name, r.material_spec, r.base_uom_name, \
    r.vendor_id, r.vendor_code, r.vendor_name, r.target_warehouse_id, r.target_warehouse_code, \
    r.target_warehouse_name, r.target_location_id, r.received_qty::text AS received_qty, \
    r.vendor_batch_code, r.sn_scope, r.receive_date, r.status, r.receiver_name, r.receipt_base_uom_id, \
    r.iqc_required_at_create, r.qualified_iqc_id, r.qualified_iqc_no, r.qualified_iqc_sn_hash, \
    r.remark, r.create_by, r.create_time, r.update_by, r.update_time";

/// 库存行投影（与 `insert_journal_tx` 期望的字段一致）。
const STOCK_COLS: &str = "s.stock_id, s.material_id, s.material_code, s.material_name, s.material_spec, \
    CAST(s.base_uom_id AS text) AS base_uom_id, s.base_uom_name, s.batch_id, s.batch_code, s.sn_id, s.sn_code, \
    s.warehouse_id, s.warehouse_code, s.warehouse_name, s.area_id, s.area_code, s.area_name, \
    s.location_id, s.location_code, s.location_name, s.stock_quantity::text AS stock_quantity, \
    COALESCE(s.reserved_quantity, 0)::text AS reserved_quantity, COALESCE(s.unit_cost, 0)::text AS unit_cost, \
    COALESCE(s.total_cost, 0)::text AS total_cost, COALESCE(s.version, 0) AS version, \
    COALESCE(s.tracking_version, 1) AS tracking_version, COALESCE(s.frozen_flag, 0) AS frozen_flag, \
    s.expire_date::text AS expire_date, s.recpt_date::text AS recpt_date, s.tenant_id";

const ISSUE_READ_PERMS: &[&str] = &[
    "prd:subcontract:query",
    "prd:subcontract:list",
    "wm:subcontractIssue:query",
    "wm:subcontractIssue:list",
];
const ISSUE_WRITE_PERMS: &[&str] = &[
    "prd:subcontract:issue",
    "prd:subcontract:edit",
    "wm:subcontractIssue:edit",
    "wm:subcontractIssue:add",
];
const RECEIVE_READ_PERMS: &[&str] = &[
    "prd:subcontract:query",
    "prd:subcontract:list",
    "wm:subcontractReceive:query",
    "wm:subcontractReceive:list",
];
const RECEIVE_WRITE_PERMS: &[&str] = &[
    "prd:subcontract:receive",
    "prd:subcontract:edit",
    "wm:subcontractReceive:edit",
    "wm:subcontractReceive:add",
];

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ScQuery {
    pub lang: Option<String>,
    #[serde(alias = "snCode")]
    pub sn_code: Option<String>,
}

fn today_compact() -> String {
    chrono::Utc::now().format("%Y%m%d").to_string()
}

fn sha_hex(text: &str) -> String {
    crate::minio::sha256(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// 原版 TraceHashes.fingerprint：逐值 `length:value`（null 为 `-1:`）拼接后 SHA-256。
fn fp(values: &[Option<String>]) -> String {
    let mut framed = String::new();
    for value in values {
        match value {
            None => framed.push_str("-1:"),
            Some(text) => framed.push_str(&format!("{}:{}", text.chars().count(), text)),
        }
    }
    sha_hex(&framed)
}

/// 去掉多余尾零的数量文本（用于提示与哈希指纹）。
fn trim_qty(micro: i128) -> String {
    let text = util::format_scaled(micro, 6);
    if text.contains('.') {
        let trimmed = text.trim_end_matches('0').trim_end_matches('.');
        if trimmed.is_empty() || trimmed == "-" {
            "0".to_string()
        } else {
            trimmed.to_string()
        }
    } else {
        text
    }
}

async fn require_any(auth: &AuthContext, perms: &[&str], loc: Locale) -> Result<(), ApiError> {
    if perms.iter().any(|p| auth.has_perm(p)) {
        Ok(())
    } else {
        Err(util::forbidden(loc, "wm.no_permission"))
    }
}

/// 委外处置数量规则：>0、最多 4 位小数、最多 14 位整数，禁止截断舍入。
fn parse_qty4(value: Option<&Value>, loc: Locale, key: &str) -> Result<i128, ApiError> {
    let raw = match value {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        _ => return Err(util::bad(loc, key)),
    };
    if raw.is_empty() {
        return Err(util::bad(loc, key));
    }
    if let Some((_, frac)) = raw.split_once('.') {
        if frac.trim_end_matches('0').chars().count() > 4 {
            return Err(util::bad(loc, "wm.sc_qty_precision"));
        }
    }
    let micro = util::parse_scaled(&raw, 6).ok_or_else(|| util::bad(loc, key))?;
    if micro <= 0 {
        return Err(util::bad(loc, key));
    }
    if micro / 1_000_000 > 99_999_999_999_999 {
        return Err(util::bad(loc, "wm.sc_qty_precision"));
    }
    if micro % 100 != 0 {
        return Err(util::bad(loc, "wm.sc_qty_precision"));
    }
    Ok(micro)
}

fn payload_ids(value: Option<&Value>) -> Vec<i64> {
    match value {
        Some(Value::Array(items)) => items.iter().filter_map(util::value_as_i64).collect(),
        Some(Value::String(text)) => text
            .split(',')
            .filter_map(|part| part.trim().parse::<i64>().ok())
            .collect(),
        _ => Vec::new(),
    }
}

fn raw_ids(body: &Value, camel: &str, snake: &str) -> Option<Vec<i64>> {
    body.get(camel)
        .or_else(|| body.get(snake))
        .map(|v| payload_ids(Some(v)))
}

async fn lock_order(
    conn: &mut PgConnection,
    tenant: &str,
    subcontract_id: i64,
    loc: Locale,
) -> Result<Value, ApiError> {
    util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM prd_subcontract \
         WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(tenant), util::opt(subcontract_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.sc_subcontract_not_found"))
}

async fn find_order(
    conn: &mut PgConnection,
    tenant: &str,
    subcontract_id: i64,
) -> Result<Option<Value>, ApiError> {
    Ok(util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM prd_subcontract \
         WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint) AND del_flag = '0') t",
        &[util::opt(tenant), util::opt(subcontract_id)],
    )
    .await?)
}

/// 读取委外产出物料档案；`lock` 为真时在过账事务内锁定。
async fn load_material(
    conn: &mut PgConnection,
    tenant: &str,
    material_id: i64,
    lock: bool,
    loc: Locale,
    not_found_key: &str,
) -> Result<Value, ApiError> {
    let sql = if lock {
        "SELECT row_to_json(t)::text FROM (SELECT m.material_id, m.material_code, m.material_name, m.material_spec, \
         m.category_id, CAST(m.base_uom_id AS text) AS base_uom_id, u.uom_name AS base_uom_name, \
         m.standard_cost::text AS standard_cost, COALESCE(m.is_batch_manage, 0) AS is_batch_manage, \
         COALESCE(m.is_serial_manage, 0) AS is_serial_manage, COALESCE(m.tracking_version, 1) AS tracking_version, \
         COALESCE(m.tracking_stage, 'AUDIT') AS tracking_stage, COALESCE(m.inspection_required, 0) AS inspection_required, \
         m.sn_rule_id, m.batch_rule_id, m.status, m.tenant_id \
         FROM bd_material m LEFT JOIN bd_unit_of_measure u ON u.uom_id = m.base_uom_id \
         WHERE m.material_id = CAST($1 AS bigint) AND m.tenant_id = $2 AND m.del_flag = '0' FOR UPDATE OF m) t"
    } else {
        "SELECT row_to_json(t)::text FROM (SELECT m.material_id, m.material_code, m.material_name, m.material_spec, \
         m.category_id, CAST(m.base_uom_id AS text) AS base_uom_id, u.uom_name AS base_uom_name, \
         m.standard_cost::text AS standard_cost, COALESCE(m.is_batch_manage, 0) AS is_batch_manage, \
         COALESCE(m.is_serial_manage, 0) AS is_serial_manage, COALESCE(m.tracking_version, 1) AS tracking_version, \
         COALESCE(m.tracking_stage, 'AUDIT') AS tracking_stage, COALESCE(m.inspection_required, 0) AS inspection_required, \
         m.sn_rule_id, m.batch_rule_id, m.status, m.tenant_id \
         FROM bd_material m LEFT JOIN bd_unit_of_measure u ON u.uom_id = m.base_uom_id \
         WHERE m.material_id = CAST($1 AS bigint) AND m.tenant_id = $2 AND m.del_flag = '0') t"
    };
    util::one(conn, sql, &[util::opt(material_id), util::opt(tenant)])
        .await?
        .ok_or_else(|| util::bad(loc, not_found_key))
}

fn requires_inspection(material: &Value) -> bool {
    material.get("inspection_required").and_then(Value::as_i64).unwrap_or(0) == 1
}

fn strict_serial(material: &Value) -> bool {
    material.get("tracking_stage").and_then(Value::as_str) == Some("STRICT")
        && material.get("is_serial_manage").and_then(Value::as_i64).unwrap_or(0) == 1
}

fn needs_inspection(receive: &Value, material: &Value) -> bool {
    receive.get("iqc_required_at_create").and_then(Value::as_i64) == Some(1) || requires_inspection(material)
}

// ---------------------------------------------------------------------------
// 一、委外发料单 WmSubcontractIssueController（6）
// ---------------------------------------------------------------------------

pub async fn sc_issue_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ScQuery>,
    Path(subcontract_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, ISSUE_READ_PERMS, loc).await?;
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {ISSUE_COLS} FROM wm_subcontract_issue i \
             WHERE i.tenant_id = $1 AND i.subcontract_id = CAST($2 AS bigint) AND i.del_flag = '0' \
             ORDER BY i.create_time DESC NULLS LAST, i.issue_id DESC) t"
        ),
        &[util::opt(&auth.tenant_id), util::opt(subcontract_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn sc_issue_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ScQuery>,
    Path(issue_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, ISSUE_READ_PERMS, loc).await?;
    let mut conn = state.pool.acquire().await?;
    let issue = util::one(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {ISSUE_COLS} FROM wm_subcontract_issue i \
             WHERE i.tenant_id = $1 AND i.issue_id = CAST($2 AS bigint) AND i.del_flag = '0') t"
        ),
        &[util::opt(&auth.tenant_id), util::opt(issue_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.sc_issue_not_found"))?;
    let lines = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {ISSUE_LINE_COLS} FROM wm_subcontract_issue_line l \
             WHERE l.tenant_id = $1 AND l.issue_id = CAST($2 AS bigint) AND l.del_flag = '0' ORDER BY l.line_id) t"
        ),
        &[util::opt(&auth.tenant_id), util::opt(issue_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({"issue": issue, "lines": lines}))))
}

pub async fn sc_issue_suggest(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ScQuery>,
    Path(subcontract_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, ISSUE_READ_PERMS, loc).await?;
    let mut conn = state.pool.acquire().await?;
    let order = find_order(&mut conn, &auth.tenant_id, subcontract_id)
        .await?
        .ok_or_else(|| util::bad(loc, "wm.sc_subcontract_not_found"))?;
    let _ = order;
    let bom_lines = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, material_id, material_code, material_name, material_spec, \
         base_uom_name, demand_qty::text AS demand_qty, issued_qty::text AS issued_qty \
         FROM prd_subcontract_bom_line WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint) \
           AND supply_type = 'SELF_PROVIDED' AND del_flag = '0' ORDER BY line_id) t",
        &[util::opt(&auth.tenant_id), util::opt(subcontract_id)],
    )
    .await?;
    let mut result = Vec::with_capacity(bom_lines.len());
    for bl in &bom_lines {
        let material_id = bl.get("material_id").and_then(Value::as_i64).unwrap_or(0);
        let demand = micro_of(bl.get("demand_qty"));
        let issued = micro_of(bl.get("issued_qty"));
        let remaining = (demand - issued).max(0);
        let mut allocations = Vec::new();
        let mut total = 0i128;
        if remaining > 0 && material_id > 0 {
            let stocks = util::rows(
                &mut conn,
                "SELECT row_to_json(t)::text FROM (SELECT stock_id, warehouse_id, warehouse_name, location_id, \
                 batch_id, batch_code, (COALESCE(stock_quantity, 0) - COALESCE(reserved_quantity, 0))::text AS available_qty \
                 FROM wm_material_stock WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) AND del_flag = '0' \
                   AND COALESCE(frozen_flag, 0) = 0 \
                   AND (COALESCE(stock_quantity, 0) - COALESCE(reserved_quantity, 0)) > 0 \
                 ORDER BY expire_date ASC NULLS LAST, recpt_date ASC NULLS LAST, stock_id ASC) t",
                &[util::opt(&auth.tenant_id), util::opt(material_id)],
            )
            .await?;
            let mut need = remaining;
            for stock in &stocks {
                if need <= 0 {
                    break;
                }
                let available = micro_of(stock.get("available_qty"));
                if available <= 0 {
                    continue;
                }
                let deduct = available.min(need);
                allocations.push(json!({
                    "stock_id": stock.get("stock_id"),
                    "warehouse_id": stock.get("warehouse_id"),
                    "warehouse_name": stock.get("warehouse_name"),
                    "location_id": stock.get("location_id"),
                    "batch_id": stock.get("batch_id"),
                    "batch_code": stock.get("batch_code"),
                    "available_qty": qty_text(available),
                    "deduct_qty": qty_text(deduct),
                }));
                total += deduct;
                need -= deduct;
            }
        }
        result.push(json!({
            "bom_line_id": bl.get("line_id"),
            "material_id": bl.get("material_id"),
            "material_code": bl.get("material_code"),
            "material_name": bl.get("material_name"),
            "material_spec": bl.get("material_spec"),
            "base_uom_name": bl.get("base_uom_name"),
            "demand_qty": qty_text(demand),
            "issued_qty": qty_text(issued),
            "remaining_qty": qty_text(remaining),
            "allocations": allocations,
            "allocated_qty": qty_text(total),
            "shortage": qty_text((remaining - total).max(0)),
        }));
    }
    Ok(Json(ApiEnvelope::ok(json!(result))))
}

pub async fn sc_issue_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ScQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, ISSUE_WRITE_PERMS, loc).await?;
    let subcontract_id = int_of(&body, "subcontract_id")
        .filter(|v| *v > 0)
        .ok_or_else(|| util::bad(loc, "wm.sc_subcontract_not_found"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let order = find_order(conn, &auth.tenant_id, subcontract_id)
        .await?
        .ok_or_else(|| util::bad(loc, "wm.sc_subcontract_not_found"))?;
    let status = order.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    if status != "SUBMITTED" && status != "APPROVED" {
        return Err(util::bad_msg(loc, "wm.sc_issue_status_invalid", &status));
    }
    let lines = body
        .get("lines")
        .or_else(|| body.get("wmSubcontractIssueLineList"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if lines.is_empty() {
        return Err(util::bad(loc, "wm.sc_issue_lines_required"));
    }
    // 先逐行校验 BOM 快照归属、发料量与累计需求量
    let mut validated: Vec<(Value, i64, i128, i64)> = Vec::with_capacity(lines.len());
    for line in &lines {
        let bom_line_id = int_of(line, "bom_line_id").ok_or_else(|| util::bad(loc, "wm.sc_issue_bom_line_required"))?;
        let qty_raw = line.get("issueQty").or_else(|| line.get("issue_qty"));
        let issue_qty = match qty_raw {
            Some(v) => util::parse_qty(v).unwrap_or(0),
            None => 0,
        };
        if issue_qty <= 0 {
            return Err(util::bad(loc, "wm.sc_issue_qty_invalid"));
        }
        let bom = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT * FROM prd_subcontract_bom_line \
             WHERE tenant_id = $1 AND line_id = CAST($2 AS bigint) AND del_flag = '0') t",
            &[util::opt(&auth.tenant_id), util::opt(bom_line_id)],
        )
        .await?;
        let Some(bom) = bom else {
            return Err(util::bad(loc, "wm.sc_issue_bom_mismatch"));
        };
        if bom.get("subcontract_id").and_then(Value::as_i64) != Some(subcontract_id) {
            return Err(util::bad(loc, "wm.sc_issue_bom_mismatch"));
        }
        let issued = micro_of(bom.get("issued_qty"));
        let demand = micro_of(bom.get("demand_qty"));
        if issued + issue_qty > demand {
            return Err(util::bad(loc, "wm.sc_issue_over_demand"));
        }
        let material_id = int_of(line, "material_id")
            .or_else(|| bom.get("material_id").and_then(Value::as_i64))
            .unwrap_or(0);
        if material_id <= 0 {
            return Err(util::bad(loc, "wm.line_invalid"));
        }
        let material = load_material(conn, &auth.tenant_id, material_id, false, loc, "wm.material_not_found").await?;
        let _ = material;
        validated.push((bom, material_id, issue_qty, bom_line_id));
    }
    let issue_id = util::next_id(conn, "wm_subcontract_issue", "issue_id").await?;
    let issue_no = util::next_doc_no(conn, "wm_subcontract_issue", "issue_no", &format!("SCO{}", today_compact())).await?;
    let subcontract_no = order.get("subcontract_no").and_then(Value::as_str).map(str::to_string);
    let total_qty: i128 = validated.iter().map(|(_, _, qty, _)| *qty).sum();
    let issuer = txt(&body, "issuer_name").or_else(|| Some(auth.user_name.clone()));
    util::exec(
        conn,
        "INSERT INTO wm_subcontract_issue \
         (issue_id, tenant_id, issue_no, subcontract_id, subcontract_no, issue_date, status, issuer_name, total_qty, \
          remark, create_by, create_time, update_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, NULL, 'DRAFT', $6, CAST($7 AS numeric), \
          $8, CAST($9 AS bigint), now(), now(), '0')",
        &[
            util::opt(issue_id),
            util::opt(&auth.tenant_id),
            util::opt(&issue_no),
            util::opt(subcontract_id),
            subcontract_no.clone(),
            issuer,
            util::opt(qty_text(total_qty)),
            txt(&body, "remark"),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let mut next_line_id = util::next_id(conn, "wm_subcontract_issue_line", "line_id").await?;
    for (line, (bom, material_id, issue_qty, bom_line_id)) in lines.iter().zip(validated.iter()) {
        let alloc_json = match line.get("allocJson").or_else(|| line.get("alloc_json")) {
            Some(Value::String(s)) => {
                let trimmed = s.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed.to_string())
                }
            }
            Some(Value::Array(_)) | Some(Value::Object(_)) => {
                Some(line.get("allocJson").or_else(|| line.get("alloc_json")).unwrap().to_string())
            }
            _ => None,
        };
        let material_code = txt(line, "material_code")
            .or_else(|| bom.get("material_code").and_then(Value::as_str).map(str::to_string));
        let material_name = txt(line, "material_name")
            .or_else(|| bom.get("material_name").and_then(Value::as_str).map(str::to_string));
        let material_spec = txt(line, "material_spec")
            .or_else(|| bom.get("material_spec").and_then(Value::as_str).map(str::to_string));
        let base_uom_name = txt(line, "base_uom_name")
            .or_else(|| bom.get("base_uom_name").and_then(Value::as_str).map(str::to_string));
        util::exec(
            conn,
            "INSERT INTO wm_subcontract_issue_line \
             (line_id, tenant_id, issue_id, subcontract_id, subcontract_no, bom_line_id, material_id, material_code, \
              material_name, material_spec, base_uom_name, issue_qty, alloc_json, remark, create_by, create_time, \
              update_time, del_flag) \
             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), $5, CAST($6 AS bigint), \
              CAST($7 AS bigint), $8, $9, $10, $11, CAST($12 AS numeric), $13, $14, CAST($15 AS bigint), now(), now(), '0')",
            &[
                util::opt(next_line_id),
                util::opt(&auth.tenant_id),
                util::opt(issue_id),
                util::opt(subcontract_id),
                subcontract_no.clone(),
                Some(bom_line_id.to_string()),
                util::opt(*material_id),
                material_code,
                material_name,
                material_spec,
                base_uom_name,
                util::opt(qty_text(*issue_qty)),
                alloc_json,
                txt(line, "remark"),
                util::opt(auth.user_id),
            ],
        )
        .await?;
        next_line_id += 1;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!(issue_id))))
}

pub async fn sc_issue_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ScQuery>,
    Path(issue_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, ISSUE_WRITE_PERMS, loc).await?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let status = util::scalar(
        conn,
        "SELECT status::text FROM wm_subcontract_issue WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) \
         AND del_flag = '0' FOR UPDATE",
        &[util::opt(&auth.tenant_id), util::opt(issue_id)],
    )
    .await?;
    match status.as_deref() {
        None => {
            tx.commit().await?;
            return Ok(Json(ApiEnvelope::ok(json!({"deleted": false}))));
        }
        Some("DRAFT") => {}
        Some(_) => return Err(util::bad(loc, "wm.sc_issue_locked")),
    }
    util::exec(
        conn,
        "UPDATE wm_subcontract_issue_line SET del_flag = '1', update_time = now() \
         WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(issue_id)],
    )
    .await?;
    util::exec(
        conn,
        "UPDATE wm_subcontract_issue SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(issue_id), util::opt(auth.user_id)],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": true}))))
}

async fn lock_stock_for_deduct(
    conn: &mut PgConnection,
    tenant: &str,
    stock_id: i64,
    loc: Locale,
) -> Result<Value, ApiError> {
    util::one(
        conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {STOCK_COLS} FROM wm_material_stock s \
             WHERE s.tenant_id = $1 AND s.stock_id = CAST($2 AS bigint) AND s.del_flag = '0' FOR UPDATE) t"
        ),
        &[util::opt(tenant), util::opt(stock_id)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "wm.sc_issue_stock_insufficient"))
}

/// 委外发料按分配（或自动 FEFO/FIFO）扣减一行库存并写入 SUBCONTRACT_ISSUE 流水。
async fn deduct_issue_line(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    issue_id: i64,
    issue_no: &str,
    line: &Value,
    loc: Locale,
) -> Result<(), ApiError> {
    let line_id = line.get("line_id").and_then(Value::as_i64).unwrap_or(0);
    let material_id = line.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let material_name = line.get("material_name").and_then(Value::as_str).unwrap_or("").to_string();
    let issue_qty = micro_of(line.get("issue_qty"));
    if issue_qty <= 0 {
        return Err(util::bad(loc, "wm.sc_issue_qty_invalid"));
    }
    let alloc_raw = line.get("alloc_json").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let mut allocations: Vec<Value> = Vec::new();
    if !alloc_raw.is_empty() {
        let parsed: Value = serde_json::from_str(&alloc_raw).map_err(|_| util::bad(loc, "wm.sc_issue_alloc_json_invalid"))?;
        let Some(arr) = parsed.as_array() else {
            return Err(util::bad(loc, "wm.sc_issue_alloc_json_invalid"));
        };
        allocations = arr.clone();
    }
    if allocations.is_empty() {
        let candidates = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT s.stock_id, (COALESCE(s.stock_quantity, 0) - COALESCE(s.reserved_quantity, 0))::text AS available_qty \
             FROM wm_material_stock s \
             WHERE s.tenant_id = $1 AND s.material_id = CAST($2 AS bigint) AND s.del_flag = '0' \
               AND COALESCE(s.frozen_flag, 0) = 0 AND s.sn_id IS NULL AND COALESCE(s.sn_code, '') = '' \
               AND (COALESCE(s.stock_quantity, 0) - COALESCE(s.reserved_quantity, 0)) > 0 \
               AND (s.expire_date IS NULL OR s.expire_date >= now()) \
             ORDER BY s.expire_date ASC NULLS LAST, s.recpt_date ASC NULLS LAST, s.stock_id ASC) t",
            &[util::opt(tenant), util::opt(material_id)],
        )
        .await?;
        let mut remaining = issue_qty;
        for cand in &candidates {
            if remaining <= 0 {
                break;
            }
            let available = micro_of(cand.get("available_qty"));
            if available <= 0 {
                continue;
            }
            let deduct = available.min(remaining);
            allocations.push(json!({
                "stock_id": cand.get("stock_id"),
                "deduct_qty": qty_text(deduct),
            }));
            remaining -= deduct;
        }
        if remaining > 0 {
            return Err(util::bad_msg(
                loc,
                "wm.sc_issue_stock_insufficient",
                &format!("{} shortage {}", material_name, trim_qty(remaining)),
            ));
        }
    }
    // 显式分配同样必须精确匹配发料量
    let mut total_alloc = 0i128;
    for alloc in &allocations {
        let dq = alloc
            .get("deductQty")
            .or_else(|| alloc.get("deduct_qty"))
            .and_then(util::parse_qty)
            .unwrap_or(0);
        if dq <= 0 || int_of(alloc, "stock_id").is_none() {
            return Err(util::bad(loc, "wm.sc_issue_alloc_invalid"));
        }
        total_alloc += dq;
    }
    if total_alloc != issue_qty {
        return Err(util::bad_msg(
            loc,
            "wm.sc_issue_alloc_mismatch",
            &format!("{} alloc {} qty {}", material_name, trim_qty(total_alloc), trim_qty(issue_qty)),
        ));
    }
    let mut batch_updated: HashMap<i64, i128> = HashMap::new();
    for alloc in &allocations {
        let stock_id = int_of(alloc, "stock_id").unwrap_or(0);
        let deduct = alloc
            .get("deductQty")
            .or_else(|| alloc.get("deduct_qty"))
            .and_then(util::parse_qty)
            .unwrap_or(0);
        let stock = lock_stock_for_deduct(conn, tenant, stock_id, loc).await?;
        let stock_material = stock.get("material_id").and_then(Value::as_i64);
        if stock_material != Some(material_id)
            || stock.get("sn_id").map(|v| !v.is_null()).unwrap_or(false)
            || stock.get("sn_code").and_then(Value::as_str).map(|v| !v.trim().is_empty()).unwrap_or(false)
        {
            return Err(util::bad(loc, "wm.sc_issue_alloc_invalid"));
        }
        for key in ["material_id", "warehouse_id", "location_id", "batch_id"] {
            if let Some(want) = int_of(alloc, key) {
                if stock.get(key).and_then(Value::as_i64) != Some(want) {
                    return Err(util::bad(loc, "wm.sc_issue_alloc_invalid"));
                }
            }
        }
        if let Some(code) = txt(alloc, "batch_code") {
            if stock.get("batch_code").and_then(Value::as_str) != Some(code.as_str()) {
                return Err(util::bad(loc, "wm.sc_issue_alloc_invalid"));
            }
        }
        let before_qty = micro_of(stock.get("stock_quantity"));
        let reserved = micro_of(stock.get("reserved_quantity"));
        let available = before_qty - reserved;
        if available < deduct {
            return Err(util::bad_msg(
                loc,
                "wm.sc_issue_stock_insufficient",
                &format!(
                    "{} stock {} available {} need {}",
                    material_name,
                    trim_qty(before_qty),
                    trim_qty(available.max(0)),
                    trim_qty(deduct)
                ),
            ));
        }
        let before_total = micro_of(stock.get("total_cost"));
        let out_amount = if before_qty > 0 {
            (before_total * deduct + before_qty / 2) / before_qty
        } else {
            0
        };
        let after_qty = before_qty - deduct;
        let after_total = (before_total - out_amount).max(0);
        let new_unit = if after_qty > 0 {
            (after_total * 1_000_000 + after_qty / 2) / after_qty
        } else {
            0
        };
        let out_unit_cost = if deduct > 0 {
            (out_amount * 1_000_000 + deduct / 2) / deduct
        } else {
            0
        };
        let version = stock.get("version").and_then(Value::as_i64).unwrap_or(0);
        let updated = util::exec(
            conn,
            "UPDATE wm_material_stock SET stock_quantity = CAST($2 AS numeric), total_cost = CAST($3 AS numeric), \
             unit_cost = CAST($4 AS numeric), version = COALESCE(version, 0) + 1, update_time = now() \
             WHERE stock_id = CAST($1 AS bigint) AND tenant_id = $5 AND del_flag = '0' \
               AND COALESCE(version, 0) = CAST($6 AS integer) AND COALESCE(frozen_flag, 0) = 0 \
               AND (COALESCE(stock_quantity, 0) - COALESCE(reserved_quantity, 0)) >= CAST($7 AS numeric)",
            &[
                util::opt(stock_id),
                util::opt(qty_text(after_qty)),
                util::opt(qty_text(after_total)),
                util::opt(qty_text(new_unit)),
                util::opt(tenant),
                util::opt(version),
                util::opt(qty_text(deduct)),
            ],
        )
        .await?;
        if updated != 1 {
            return Err(util::bad(loc, "wm.sc_issue_stock_conflict"));
        }
        insert_journal_tx(
            conn,
            tenant,
            user_id,
            &stock,
            &JournalTx {
                tx_type: "SUBCONTRACT_ISSUE",
                flag: -1,
                qty: deduct,
                before: before_qty,
                after: after_qty,
                unit_cost: out_unit_cost,
                amount: out_amount,
                doc_type: "WM_SUBCONTRACT_ISSUE",
                doc_id: issue_id,
                doc_code: issue_no,
                line_id,
            },
        )
        .await?;
        if let Some(bid) = stock.get("batch_id").and_then(Value::as_i64) {
            *batch_updated.entry(bid).or_insert(0) += deduct;
        }
    }
    for (bid, qty) in batch_updated {
        util::exec(
            conn,
            "UPDATE wm_batch SET issued_qty = COALESCE(issued_qty, 0) + CAST($2 AS numeric), update_time = now() \
             WHERE batch_id = CAST($1 AS bigint) AND tenant_id = $3 AND del_flag = '0'",
            &[util::opt(bid), util::opt(qty_text(qty)), util::opt(tenant)],
        )
        .await?;
    }
    Ok(())
}

/// 严格单件物料委外发料：按已冻结的 SN 明细逐件扣减在库库存。
async fn post_issue_serial_line(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    issue_id: i64,
    issue_no: &str,
    line: &Value,
    material: &Value,
    loc: Locale,
) -> Result<bool, ApiError> {
    if material.get("is_serial_manage").and_then(Value::as_i64).unwrap_or(0) != 1
        || material.get("tracking_stage").and_then(Value::as_str) == Some("AUDIT")
    {
        return Ok(false);
    }
    let line_id = line.get("line_id").and_then(Value::as_i64).unwrap_or(0);
    let material_id = line.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let issue_qty = micro_of(line.get("issue_qty"));
    let group = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT posting_group_id, status, content_hash, policy_version, command_id \
         FROM wm_trace_posting_group WHERE tenant_id = $1 AND source_doc_type = 'WM_SUBCONTRACT_ISSUE' \
           AND source_doc_id = CAST($2 AS bigint) AND source_doc_line_id = CAST($3 AS bigint) \
         ORDER BY detail_version DESC LIMIT 1 FOR UPDATE) t",
        &[util::opt(tenant), util::opt(issue_id), util::opt(line_id)],
    )
    .await?;
    let Some(group) = group else {
        return Err(util::bad(loc, "wm.sc_serial_freeze_required"));
    };
    let group_id = group.get("posting_group_id").and_then(Value::as_i64).unwrap_or(0);
    let status = group.get("status").and_then(Value::as_str).unwrap_or("");
    if status == "POSTED" {
        return Ok(true);
    }
    if status != "PREPARED" {
        return Err(util::bad(loc, "wm.sc_serial_posting_mismatch"));
    }
    let items = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT identity_id, source_stock_id, target_location_id, original_tx_id, batch_id \
         FROM wm_document_sn WHERE tenant_id = $1 AND posting_group_id = CAST($2 AS bigint) ORDER BY line_no) t",
        &[util::opt(tenant), util::opt(group_id)],
    )
    .await?;
    if items.len() as i128 != issue_qty / 1_000_000 || issue_qty % 1_000_000 != 0 || items.is_empty() {
        return Err(util::bad(loc, "wm.sc_serial_posting_mismatch"));
    }
    let content_hash = group.get("content_hash").and_then(Value::as_str).unwrap_or("").trim_end().to_string();
    if content_hash != selection_hash_items(&items) {
        return Err(util::bad(loc, "wm.sc_serial_posting_mismatch"));
    }
    let mut sorted = items.clone();
    sorted.sort_by_key(|i| i.get("identity_id").and_then(Value::as_i64).unwrap_or(0));
    for item in &sorted {
        let identity_id = item.get("identity_id").and_then(Value::as_i64).unwrap_or(0);
        let sn = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT sn_id, sn_code, material_id, batch_id, status, stock_id \
             FROM wm_sn WHERE tenant_id = $1 AND sn_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
            &[util::opt(tenant), util::opt(identity_id)],
        )
        .await?
        .ok_or_else(|| util::bad(loc, "wm.sc_serial_not_found"))?;
        if sn.get("material_id").and_then(Value::as_i64) != Some(material_id) {
            return Err(util::bad(loc, "wm.sc_serial_identity_mismatch"));
        }
        if sn.get("status").and_then(Value::as_str) != Some("IN_STOCK") {
            return Err(util::bad(loc, "wm.sc_serial_status_invalid"));
        }
        let source_stock_id = item.get("source_stock_id").and_then(Value::as_i64);
        let mut stock: Option<Value> = None;
        if let Some(sid) = source_stock_id {
            let row = lock_stock_for_deduct(conn, tenant, sid, loc).await?;
            if row.get("sn_id").and_then(Value::as_i64) == Some(identity_id)
                && row.get("material_id").and_then(Value::as_i64) == Some(material_id)
            {
                stock = Some(row);
            }
        }
        let stock = match stock {
            Some(s) => s,
            None => util::one(
                conn,
                &format!(
                    "SELECT row_to_json(t)::text FROM (SELECT {STOCK_COLS} FROM wm_material_stock s \
                     WHERE s.tenant_id = $1 AND s.sn_id = CAST($2 AS bigint) AND s.del_flag = '0' \
                       AND s.stock_quantity > 0 FOR UPDATE) t"
                ),
                &[util::opt(tenant), util::opt(identity_id)],
            )
            .await?
            .ok_or_else(|| util::bad(loc, "wm.sc_serial_stock_missing"))?,
        };
        let stock_id = stock.get("stock_id").and_then(Value::as_i64).unwrap_or(0);
        let before_qty = micro_of(stock.get("stock_quantity"));
        if before_qty != 1_000_000 {
            return Err(util::bad(loc, "wm.sc_serial_posting_mismatch"));
        }
        let before_total = micro_of(stock.get("total_cost"));
        let version = stock.get("version").and_then(Value::as_i64).unwrap_or(0);
        let updated = util::exec(
            conn,
            "UPDATE wm_material_stock SET stock_quantity = 0, total_cost = 0, unit_cost = 0, \
             version = COALESCE(version, 0) + 1, update_time = now() \
             WHERE stock_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' \
               AND COALESCE(version, 0) = CAST($3 AS integer) AND stock_quantity >= 1",
            &[util::opt(stock_id), util::opt(tenant), util::opt(version)],
        )
        .await?;
        if updated != 1 {
            return Err(util::bad(loc, "wm.sc_issue_stock_conflict"));
        }
        util::exec(
            conn,
            "UPDATE wm_sn SET status = 'ISSUED', stock_id = NULL, location_id = NULL, location_code = NULL, \
             identity_version = COALESCE(identity_version, 0) + 1, \
             update_by = CAST($3 AS bigint), update_time = now() \
             WHERE tenant_id = $1 AND sn_id = CAST($2 AS bigint)",
            &[util::opt(tenant), util::opt(identity_id), util::opt(user_id)],
        )
        .await?;
        insert_journal_tx(
            conn,
            tenant,
            user_id,
            &stock,
            &JournalTx {
                tx_type: "SUBCONTRACT_ISSUE",
                flag: -1,
                qty: 1_000_000,
                before: before_qty,
                after: 0,
                unit_cost: before_total,
                amount: before_total,
                doc_type: "WM_SUBCONTRACT_ISSUE",
                doc_id: issue_id,
                doc_code: issue_no,
                line_id,
            },
        )
        .await?;
    }
    util::exec(
        conn,
        "UPDATE wm_trace_posting_group SET status = 'POSTED', updated_at = now() \
         WHERE tenant_id = $1 AND posting_group_id = CAST($2 AS bigint)",
        &[util::opt(tenant), util::opt(group_id)],
    )
    .await?;
    Ok(true)
}

/// 委外发料齐套后下达委外订单：生成工单、推进 RELEASED 并预留逐件发号数量。
async fn advance_to_released(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    subcontract_id: i64,
    loc: Locale,
) -> Result<(), ApiError> {
    let order = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM prd_subcontract \
         WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(tenant), util::opt(subcontract_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.sc_subcontract_not_found"))?;
    let status = order.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    if status != "DRAFT" && status != "SUBMITTED" && status != "APPROVED" {
        return Ok(());
    }
    let wo_id_existing = order.get("wo_id").and_then(Value::as_i64);
    let wo_no_existing = order.get("wo_no").and_then(Value::as_str).map(str::to_string);
    let linked = wo_id_existing.is_some() || wo_no_existing.as_deref().map(|v| !v.trim().is_empty()).unwrap_or(false);
    let subcontract_no = order.get("subcontract_no").and_then(Value::as_str).unwrap_or("").to_string();
    let material_id = order.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let mut to_generate: i64 = 0;
    let (wo_id, wo_no, started_at_sql): (i64, String, String) = if linked {
        let wo_id = wo_id_existing.ok_or_else(|| util::conflict(loc, "wm.sc_workorder_conflict"))?;
        let wo = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT wo_id, wo_no, wo_status, actual_start_date, material_id, \
             planned_qty, source_type, tenant_id FROM prd_work_order \
             WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) FOR UPDATE) t",
            &[util::opt(tenant), util::opt(wo_id)],
        )
        .await?
        .ok_or_else(|| util::conflict(loc, "wm.sc_workorder_conflict"))?;
        let expected_no = format!("WO-SC-{subcontract_no}");
        let matches = wo.get("wo_no").and_then(Value::as_str) == Some(expected_no.as_str())
            && order.get("wo_no").and_then(Value::as_str) == Some(expected_no.as_str())
            && wo.get("material_id").and_then(Value::as_i64) == Some(material_id)
            && wo.get("source_type").and_then(Value::as_str) == Some("SUBCONTRACT")
            && micro_of(wo.get("planned_qty")) == micro_of(order.get("planned_qty"))
            && wo.get("wo_status").and_then(Value::as_str) == Some("RELEASED");
        if !matches {
            return Err(util::conflict(loc, "wm.sc_workorder_conflict"));
        }
        let start = if wo.get("actual_start_date").map(|v| !v.is_null()).unwrap_or(false) {
            wo.get("actual_start_date").and_then(Value::as_str).unwrap_or("").to_string()
        } else {
            let updated = util::exec(
                conn,
                "UPDATE prd_work_order SET actual_start_date = now(), update_time = now() \
                 WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND wo_status = 'RELEASED' \
                   AND actual_start_date IS NULL",
                &[util::opt(tenant), util::opt(wo_id)],
            )
            .await?;
            if updated != 1 {
                return Err(util::conflict(loc, "wm.sc_workorder_conflict"));
            }
            String::new()
        };
        (wo_id, expected_no, start)
    } else {
        let material = load_material(conn, tenant, material_id, false, loc, "wm.sc_workorder_missing_material").await?;
        let planned_micro = micro_of(order.get("planned_qty"));
        if planned_micro <= 0 {
            return Err(util::bad(loc, "wm.sc_workorder_plan_invalid"));
        }
        if material.get("is_serial_manage").and_then(Value::as_i64).unwrap_or(0) == 1 {
            if planned_micro % 1_000_000 != 0 {
                return Err(util::bad(loc, "wm.sc_workorder_integer_required"));
            }
            let planned = (planned_micro / 1_000_000) as i64;
            let generated = order.get("sn_generated_qty").and_then(Value::as_i64).unwrap_or(0);
            if generated < 0 || generated > planned {
                return Err(util::conflict(loc, "wm.sc_workorder_qty_invalid"));
            }
            to_generate = planned - generated;
        }
        let wo_id = util::next_id(conn, "prd_work_order", "wo_id").await?;
        let wo_no = format!("WO-SC-{subcontract_no}");
        let planned_plain = trim_qty(micro_of(order.get("planned_qty")));
        util::exec(
            conn,
            "INSERT INTO prd_work_order \
             (wo_id, tenant_id, wo_no, material_id, material_code, material_name, material_spec, planned_qty, completed_qty, \
              unit_name, plan_start_date, plan_end_date, actual_start_date, wo_status, source_type, remark, backflush_flag, \
              del_flag, create_by, create_time, update_time) \
             VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, $6, $7, CAST($8 AS numeric), 0, $9, \
              CAST($10 AS timestamptz), CAST($11 AS timestamptz), now(), 'RELEASED', 'SUBCONTRACT', '委外订单自动生成', 0, \
              '0', CAST($12 AS bigint), now(), now())",
            &[
                util::opt(wo_id),
                util::opt(tenant),
                util::opt(&wo_no),
                util::opt(material_id),
                order.get("material_code").and_then(Value::as_str).map(str::to_string),
                order.get("material_name").and_then(Value::as_str).map(str::to_string),
                order.get("material_spec").and_then(Value::as_str).map(str::to_string),
                Some(planned_plain),
                order.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
                order.get("plan_start_date").and_then(Value::as_str).map(str::to_string),
                order.get("plan_end_date").and_then(Value::as_str).map(str::to_string),
                util::opt(user_id),
            ],
        )
        .await?;
        // 再次读取以回写订单开工时刻（新工单 actual_start_date 已确定为 now()）
        let started = util::scalar(
            conn,
            "SELECT actual_start_date::text FROM prd_work_order WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint)",
            &[util::opt(tenant), util::opt(wo_id)],
        )
        .await?
        .unwrap_or_default();
        (wo_id, wo_no, started)
    };
    let started_bind = if started_at_sql.is_empty() {
        None
    } else {
        Some(started_at_sql)
    };
    let updated = util::exec(
        conn,
        "UPDATE prd_subcontract SET status = 'RELEASED', actual_start_date = COALESCE(actual_start_date, now()), \
         wo_id = CAST($3 AS bigint), wo_no = $4, update_by = CAST($5 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint) AND status = $6",
        &[
            util::opt(tenant),
            util::opt(subcontract_id),
            util::opt(wo_id),
            Some(wo_no),
            util::opt(user_id),
            Some(status),
        ],
    )
    .await?;
    let _ = started_bind;
    if updated != 1 {
        return Err(util::conflict(loc, "wm.sc_order_changed"));
    }
    if to_generate > 0 {
        // 无 MES 消息通道时在追溯发件箱登记委外逐件发号请求，保持可审计。
        let payload_text = json!({
            "subcontract_id": subcontract_id,
            "subcontract_no": subcontract_no,
            "material_id": material_id,
            "quantity": to_generate,
        })
        .to_string();
        let event_id = format!("SC-SN-{subcontract_id}");
        let content_hash = sha_hex(&payload_text);
        let _ = util::exec(
            conn,
            "INSERT INTO wm_trace_outbox \
             (event_id, tenant_id, source_module, aggregate_type, aggregate_id, aggregate_version, event_type, \
              schema_version, payload, content_hash, status, attempts, created_at, updated_at) \
             VALUES ($1, $2, 'ERP', 'SUBCONTRACT_ORDER', CAST($3 AS bigint), 1, 'ERP_SUBCONTRACT_SN_GENERATE', \
              1, $4, $5, 'PENDING', 0, now(), now()) ON CONFLICT (tenant_id, source_module, aggregate_type, aggregate_id, aggregate_version) DO NOTHING",
            &[
                Some(event_id),
                util::opt(tenant),
                util::opt(subcontract_id),
                Some(payload_text),
                Some(content_hash),
            ],
        )
        .await?;
    }
    Ok(())
}

pub async fn sc_issue_post(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ScQuery>,
    Path(issue_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, ISSUE_WRITE_PERMS, loc).await?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let issue = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT issue_id, issue_no, subcontract_id, subcontract_no, status \
         FROM wm_subcontract_issue WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(issue_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.sc_issue_not_found"))?;
    let status = issue.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    if status == "POSTED" {
        tx.commit().await?;
        return Ok(Json(ApiEnvelope::ok(json!({"posted": true, "replayed": true}))));
    }
    if status != "DRAFT" {
        return Err(util::bad(loc, "wm.sc_issue_locked"));
    }
    let subcontract_id = issue.get("subcontract_id").and_then(Value::as_i64).unwrap_or(0);
    let _order = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT subcontract_id, subcontract_no, status FROM prd_subcontract \
         WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(subcontract_id)],
    )
    .await?;
    let claimed = util::exec(
        conn,
        "UPDATE wm_subcontract_issue SET status = 'POSTED', issue_date = now(), update_by = CAST($3 AS bigint), \
         update_time = now() WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) AND status = 'DRAFT'",
        &[util::opt(&auth.tenant_id), util::opt(issue_id), util::opt(auth.user_id)],
    )
    .await?;
    if claimed != 1 {
        tx.commit().await?;
        return Ok(Json(ApiEnvelope::ok(json!({"posted": true, "replayed": true}))));
    }
    let lines = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, bom_line_id, material_id, material_code, material_name, \
         material_spec, base_uom_name, issue_qty::text AS issue_qty, alloc_json, subcontract_no \
         FROM wm_subcontract_issue_line WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) AND del_flag = '0' \
         ORDER BY line_id FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(issue_id)],
    )
    .await?;
    let issue_no = issue.get("issue_no").and_then(Value::as_str).unwrap_or("").to_string();
    for line in &lines {
        let material_id = line.get("material_id").and_then(Value::as_i64).unwrap_or(0);
        let material = load_material(conn, &auth.tenant_id, material_id, false, loc, "wm.material_not_found").await?;
        let serial_posted =
            post_issue_serial_line(conn, &auth.tenant_id, auth.user_id, issue_id, &issue_no, line, &material, loc).await?;
        if !serial_posted {
            deduct_issue_line(conn, &auth.tenant_id, auth.user_id, issue_id, &issue_no, line, loc).await?;
        }
        if let Some(bom_line_id) = line.get("bom_line_id").and_then(Value::as_i64) {
            let issue_qty = micro_of(line.get("issue_qty"));
            let rows = util::exec(
                conn,
                "UPDATE prd_subcontract_bom_line \
                 SET issued_qty = COALESCE(issued_qty, 0) + CAST($3 AS numeric), update_time = now() \
                 WHERE tenant_id = $1 AND line_id = CAST($2 AS bigint) AND del_flag = '0' \
                   AND COALESCE(issued_qty, 0) + CAST($3 AS numeric) <= COALESCE(demand_qty, 0)",
                &[
                    util::opt(&auth.tenant_id),
                    util::opt(bom_line_id),
                    util::opt(qty_text(issue_qty)),
                ],
            )
            .await?;
            if rows == 0 {
                return Err(util::bad(loc, "wm.sc_issue_bom_over_demand"));
            }
        }
    }
    // 自供行是否全部发齐（无自供行视为纯 turnkey 已齐套）
    let unfulfilled = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM prd_subcontract_bom_line \
         WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint) AND supply_type = 'SELF_PROVIDED' \
           AND del_flag = '0' AND COALESCE(issued_qty, 0) < COALESCE(demand_qty, 0)",
        &[util::opt(&auth.tenant_id), util::opt(subcontract_id)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    if unfulfilled == "0" {
        advance_to_released(conn, &auth.tenant_id, auth.user_id, subcontract_id, loc).await?;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"posted": true}))))
}

// ---------------------------------------------------------------------------
// 二、委外收货单 WmSubcontractReceiveController（13）
// ---------------------------------------------------------------------------

async fn require_receive(
    conn: &mut PgConnection,
    tenant: &str,
    receive_id: i64,
    loc: Locale,
) -> Result<Value, ApiError> {
    util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM wm_subcontract_receive \
         WHERE tenant_id = $1 AND receive_id = CAST($2 AS bigint) AND del_flag = '0') t",
        &[util::opt(tenant), util::opt(receive_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.sc_receive_not_found"))
}

async fn lock_receive(
    conn: &mut PgConnection,
    tenant: &str,
    receive_id: i64,
    loc: Locale,
) -> Result<Value, ApiError> {
    util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM wm_subcontract_receive \
         WHERE tenant_id = $1 AND receive_id = CAST($2 AS bigint) FOR UPDATE) t",
        &[util::opt(tenant), util::opt(receive_id)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "wm.sc_receive_withdrawn"))
}

/// 读取租户下委外检验事实（键为接收单 ID）。
async fn read_iqc_facts(
    conn: &mut PgConnection,
    tenant: &str,
    receive_ids: &[i64],
) -> Result<HashMap<i64, Value>, ApiError> {
    if receive_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let ids_json = Value::Array(receive_ids.iter().map(|v| json!(v)).collect()).to_string();
    let rows = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT b.tenant_id, b.receive_id, b.receive_no, b.subcontract_id, \
         b.material_id, b.vendor_id, b.base_uom_id, b.quantity::text AS quantity, b.vendor_batch_code, \
         b.serial_hash, b.iqc_id, q.iqc_no, q.status, q.inspect_result, \
         (SELECT n.ncr_code FROM ncr_order n WHERE n.tenant_id = b.tenant_id AND n.source_type = 'IQC' \
            AND n.source_id = q.iqc_id AND n.del_flag = '0' ORDER BY n.ncr_id LIMIT 1) AS ncr_no \
         FROM qc_subcontract_iqc b \
         JOIN qc_iqc q ON q.tenant_id = b.tenant_id AND q.iqc_id = b.iqc_id AND q.del_flag = '0' \
           AND q.receive_id IS NULL AND q.material_id = b.material_id AND q.vendor_id = b.vendor_id \
           AND q.quantity = b.quantity \
         WHERE b.tenant_id = $1 AND b.receive_id IN (SELECT json_array_elements_text(CAST($2 AS json))::bigint)) t",
        &[util::opt(tenant), Some(ids_json)],
    )
    .await?;
    let mut map = HashMap::new();
    for row in rows {
        if let Some(id) = row.get("receive_id").and_then(Value::as_i64) {
            map.insert(id, row);
        }
    }
    Ok(map)
}

async fn iqc_status_for(
    conn: &mut PgConnection,
    tenant: &str,
    row: &Value,
) -> Result<String, ApiError> {
    let receive_id = row.get("receive_id").and_then(Value::as_i64).unwrap_or(0);
    let facts = read_iqc_facts(conn, tenant, &[receive_id]).await?;
    let fact = facts.get(&receive_id);
    let material_id = row.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let material = load_material(conn, tenant, material_id, false, Locale::Zh, "wm.sc_receive_material_missing")
        .await
        .unwrap_or(Value::Null);
    Ok(compute_iqc_status(row, fact, &material))
}

fn compute_iqc_status(row: &Value, fact: Option<&Value>, material: &Value) -> String {
    if let Some(fact) = fact {
        let status = fact.get("status").and_then(Value::as_str).unwrap_or("");
        if status == "COMPLETED" {
            fact.get("inspect_result")
                .and_then(Value::as_str)
                .unwrap_or("PENDING")
                .to_string()
        } else {
            "PENDING".to_string()
        }
    } else if row.get("status").and_then(Value::as_str) == Some("DISPOSED") {
        "UNQUALIFIED".to_string()
    } else if row.get("qualified_iqc_id").map(|v| !v.is_null()).unwrap_or(false) {
        "QUALIFIED".to_string()
    } else if row.get("status").and_then(Value::as_str) == Some("POSTED")
        && row.get("iqc_required_at_create").map(|v| v.is_null()).unwrap_or(true)
    {
        "HISTORICAL_REVIEW".to_string()
    } else {
        let must = row.get("iqc_required_at_create").and_then(Value::as_i64) == Some(1)
            || (material.is_object() && requires_inspection(material));
        if must {
            "NEEDS_IQC".to_string()
        } else {
            "EXEMPT".to_string()
        }
    }
}

/// 回填委外收货列表/详情的 IQC 状态、严格单件标记、处置来源与实际库位编码。
async fn populate_receive_rows(
    conn: &mut PgConnection,
    tenant: &str,
    rows: &mut [Value],
) -> Result<(), ApiError> {
    if rows.is_empty() {
        return Ok(());
    }
    let receive_ids: Vec<i64> = rows
        .iter()
        .filter_map(|r| r.get("receive_id").and_then(Value::as_i64))
        .collect();
    let facts = read_iqc_facts(conn, tenant, &receive_ids).await?;
    let ids_json = Value::Array(receive_ids.iter().map(|v| json!(v)).collect()).to_string();
    // 处置来源
    let origins = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT l.receive_id, r.receive_id AS original_id, r.receive_no, \
         d.disposition_id, d.action, d.reference_no \
         FROM wm_subcontract_disposition_receipt l \
         JOIN wm_subcontract_disposition d ON d.tenant_id = l.tenant_id AND d.disposition_id = l.disposition_id \
         JOIN wm_subcontract_receive r ON r.tenant_id = d.tenant_id AND r.receive_id = d.original_receive_id \
         WHERE l.tenant_id = $1 AND l.receive_id IN (SELECT json_array_elements_text(CAST($2 AS json))::bigint)) t",
        &[util::opt(tenant), Some(ids_json.clone())],
    )
    .await?;
    let mut origin_map: HashMap<i64, Value> = HashMap::new();
    for o in origins {
        if let Some(id) = o.get("receive_id").and_then(Value::as_i64) {
            origin_map.insert(
                id,
                json!({
                    "receive_id": o.get("original_id"),
                    "receive_no": o.get("receive_no"),
                    "disposition_id": o.get("disposition_id"),
                    "action": o.get("action"),
                    "reference": o.get("reference_no"),
                }),
            );
        }
    }
    // 库位编码
    let loc_rows = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT location_id, location_code, warehouse_id FROM wm_storage_location \
         WHERE tenant_id = $1 AND del_flag = '0' AND location_id IN (SELECT json_array_elements_text(CAST($2 AS json))::bigint)) t",
        &[
            util::opt(tenant),
            Some(
                Value::Array(
                    rows.iter()
                        .filter_map(|r| r.get("target_location_id").and_then(Value::as_i64))
                        .map(|v| json!(v))
                        .collect(),
                )
                .to_string(),
            ),
        ],
    )
    .await?;
    let mut loc_map: HashMap<i64, (String, Option<i64>)> = HashMap::new();
    for l in loc_rows {
        if let Some(id) = l.get("location_id").and_then(Value::as_i64) {
            loc_map.insert(
                id,
                (
                    l.get("location_code").and_then(Value::as_str).unwrap_or("").to_string(),
                    l.get("warehouse_id").and_then(Value::as_i64),
                ),
            );
        }
    }
    let mut material_profiles: HashMap<i64, Value> = HashMap::new();
    for row in rows.iter() {
        let material_id = row.get("material_id").and_then(Value::as_i64).unwrap_or(0);
        if material_id > 0 && !material_profiles.contains_key(&material_id) {
            let material = load_material(conn, tenant, material_id, false, Locale::Zh, "wm.sc_receive_material_missing")
                .await
                .unwrap_or(Value::Null);
            material_profiles.insert(material_id, material);
        }
    }
    for row in rows.iter_mut() {
        let receive_id = row.get("receive_id").and_then(Value::as_i64).unwrap_or(0);
        let material_id = row.get("material_id").and_then(Value::as_i64).unwrap_or(0);
        let material = material_profiles.get(&material_id).cloned().unwrap_or(Value::Null);
        let fact = facts.get(&receive_id);
        let iqc_status = compute_iqc_status(row, fact, &material);
        let strict = material.is_object() && strict_serial(&material);
        row["strict_serial"] = json!(strict);
        row["iqc_status"] = json!(iqc_status);
        if let Some(fact) = fact {
            row["iqc_id"] = fact.get("iqc_id").cloned().unwrap_or(Value::Null);
            row["iqc_no"] = fact.get("iqc_no").cloned().unwrap_or(Value::Null);
            row["ncr_no"] = fact.get("ncr_no").cloned().unwrap_or(Value::Null);
        } else if let Some(qid) = row.get("qualified_iqc_id").and_then(Value::as_i64) {
            row["iqc_id"] = json!(qid);
            row["iqc_no"] = row.get("qualified_iqc_no").cloned().unwrap_or(Value::Null);
            row["ncr_no"] = Value::Null;
        } else {
            row["iqc_id"] = Value::Null;
            row["iqc_no"] = Value::Null;
            row["ncr_no"] = Value::Null;
        }
        row["disposition_origin"] = origin_map.get(&receive_id).cloned().unwrap_or(Value::Null);
        if let Some(loc_id) = row.get("target_location_id").and_then(Value::as_i64) {
            if let Some((code, wh)) = loc_map.get(&loc_id) {
                let same_wh = row.get("target_warehouse_id").and_then(Value::as_i64) == *wh;
                row["target_location_code"] = if same_wh { json!(code) } else { Value::Null };
            } else {
                row["target_location_code"] = Value::Null;
            }
        } else {
            row["target_location_code"] = Value::Null;
        }
    }
    Ok(())
}

pub async fn sc_receive_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ScQuery>,
    Path(subcontract_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, RECEIVE_READ_PERMS, loc).await?;
    let mut conn = state.pool.acquire().await?;
    let mut rows = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {RECEIVE_COLS} FROM wm_subcontract_receive r \
             WHERE r.tenant_id = $1 AND r.subcontract_id = CAST($2 AS bigint) AND r.del_flag = '0' \
             ORDER BY r.create_time DESC NULLS LAST, r.receive_id DESC) t"
        ),
        &[util::opt(&auth.tenant_id), util::opt(subcontract_id)],
    )
    .await?;
    populate_receive_rows(&mut conn, &auth.tenant_id, &mut rows).await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn sc_receive_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ScQuery>,
    Path(receive_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, RECEIVE_READ_PERMS, loc).await?;
    let mut conn = state.pool.acquire().await?;
    let row = util::one(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {RECEIVE_COLS} FROM wm_subcontract_receive r \
             WHERE r.tenant_id = $1 AND r.receive_id = CAST($2 AS bigint) AND r.del_flag = '0') t"
        ),
        &[util::opt(&auth.tenant_id), util::opt(receive_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.sc_receive_not_found"))?;
    let mut rows = vec![row];
    populate_receive_rows(&mut conn, &auth.tenant_id, &mut rows).await?;
    Ok(Json(ApiEnvelope::ok(rows.into_iter().next().unwrap())))
}

pub async fn sc_receive_locations(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ScQuery>,
    Path(warehouse_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, RECEIVE_WRITE_PERMS, loc).await?;
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT l.location_id, l.location_code, l.location_name \
         FROM wm_storage_location l \
         JOIN wm_storage_area a ON a.tenant_id = l.tenant_id AND a.area_id = l.area_id AND a.warehouse_id = l.warehouse_id \
         JOIN wm_warehouse w ON w.tenant_id = l.tenant_id AND w.warehouse_id = l.warehouse_id \
         WHERE l.tenant_id = $1 AND l.warehouse_id = CAST($2 AS bigint) \
           AND w.del_flag = '0' AND w.status = 1 \
           AND a.del_flag = '0' AND a.enable_flag = 1 AND a.frozen_flag = 0 \
           AND l.del_flag = '0' AND l.enable_flag = 1 AND l.frozen_flag = 0 \
           AND (l.status IS NULL OR l.status <> 2) \
           AND (l.location_type IS NULL OR l.location_type <> 'QUARANTINE') \
         ORDER BY l.location_code, l.location_id) t",
        &[util::opt(&auth.tenant_id), util::opt(warehouse_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

async fn disposition_records(
    conn: &mut PgConnection,
    tenant: &str,
    receive_id: i64,
    lock: bool,
) -> Result<Vec<Value>, ApiError> {
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT disposition_id, tenant_id, original_receive_id, iqc_id, iqc_no, \
         ncr_no, action, quantity::text AS quantity, reference_no, reason, operator_id, operator_name, recorded_at \
         FROM wm_subcontract_disposition WHERE tenant_id = $1 AND original_receive_id = CAST($2 AS bigint) \
         ORDER BY disposition_id{} ) t",
        if lock { " FOR UPDATE" } else { "" }
    );
    Ok(util::rows(conn, &sql, &[util::opt(tenant), util::opt(receive_id)]).await?)
}

async fn assigned_serials(
    conn: &mut PgConnection,
    tenant: &str,
    disposition_id: i64,
) -> Result<Vec<Value>, ApiError> {
    Ok(util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT d.identity_id, s.sn_code \
         FROM wm_subcontract_disposition_sn d \
         LEFT JOIN wm_sn s ON s.tenant_id = d.tenant_id AND s.sn_id = d.identity_id \
         WHERE d.tenant_id = $1 AND d.disposition_id = CAST($2 AS bigint) \
         ORDER BY s.sn_code NULLS LAST, d.identity_id) t",
        &[util::opt(tenant), util::opt(disposition_id)],
    )
    .await?)
}

async fn original_serials(
    conn: &mut PgConnection,
    tenant: &str,
    receive_id: i64,
) -> Result<Vec<Value>, ApiError> {
    Ok(util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT DISTINCT d.identity_id, s.sn_code \
         FROM wm_document_sn d \
         JOIN wm_sn s ON s.tenant_id = d.tenant_id AND s.sn_id = d.identity_id \
         WHERE d.tenant_id = $1 AND d.source_doc_type = 'WM_SUBCONTRACT_RECEIVE' \
           AND d.source_doc_id = CAST($2 AS bigint) \
         ORDER BY s.sn_code, d.identity_id) t",
        &[util::opt(tenant), util::opt(receive_id)],
    )
    .await?)
}

async fn followups_of(
    conn: &mut PgConnection,
    tenant: &str,
    disposition_id: i64,
    lock: bool,
) -> Result<Vec<Value>, ApiError> {
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT r.receive_id, r.receive_no, l.reference_no, \
         r.received_qty::text AS received_qty, r.vendor_batch_code, \
         CASE WHEN r.del_flag = '0' THEN r.status ELSE 'WITHDRAWN' END AS status \
         FROM wm_subcontract_disposition_receipt l \
         JOIN wm_subcontract_receive r ON r.tenant_id = l.tenant_id AND r.receive_id = l.receive_id \
         WHERE l.tenant_id = $1 AND l.disposition_id = CAST($2 AS bigint) \
         ORDER BY r.receive_id{} ) t",
        if lock { " FOR UPDATE OF r" } else { "" }
    );
    Ok(util::rows(conn, &sql, &[util::opt(tenant), util::opt(disposition_id)]).await?)
}

async fn followup_by_reference(
    conn: &mut PgConnection,
    tenant: &str,
    disposition_id: i64,
    reference: &str,
) -> Result<Option<Value>, ApiError> {
    Ok(util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT r.receive_id, r.receive_no, l.reference_no, \
         r.received_qty::text AS received_qty, r.vendor_batch_code, \
         CASE WHEN r.del_flag = '0' THEN r.status ELSE 'WITHDRAWN' END AS status \
         FROM wm_subcontract_disposition_receipt l \
         JOIN wm_subcontract_receive r ON r.tenant_id = l.tenant_id AND r.receive_id = l.receive_id \
         WHERE l.tenant_id = $1 AND l.disposition_id = CAST($2 AS bigint) AND l.reference_no = $3 \
         FOR UPDATE OF r) t",
        &[util::opt(tenant), util::opt(disposition_id), util::opt(reference)],
    )
    .await?)
}

/// 同订单其他后续草稿占用的实物基本数量（扣除已再次处置）。
async fn reserved_quantity(
    conn: &mut PgConnection,
    tenant: &str,
    order_id: i64,
    except_receive_id: i64,
) -> Result<i128, ApiError> {
    let rows = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT r.receive_id, r.received_qty::text AS received_qty, \
         (SELECT COALESCE(SUM(d.quantity), 0)::text FROM wm_subcontract_disposition d \
            WHERE d.tenant_id = r.tenant_id AND d.original_receive_id = r.receive_id) AS disposed_qty \
         FROM wm_subcontract_receive r \
         WHERE r.tenant_id = $1 AND r.subcontract_id = CAST($2 AS bigint) \
           AND r.receive_id <> CAST($3 AS bigint) AND r.del_flag = '0' AND r.status = 'DRAFT' \
           AND EXISTS (SELECT 1 FROM wm_subcontract_disposition_receipt l \
             WHERE l.tenant_id = r.tenant_id AND l.receive_id = r.receive_id)) t",
        &[
            util::opt(tenant),
            util::opt(order_id),
            util::opt(except_receive_id),
        ],
    )
    .await?;
    let mut total = 0i128;
    for row in &rows {
        let base = micro_of(row.get("received_qty"));
        let disposed = micro_of(row.get("disposed_qty"));
        total += (base - disposed).max(0);
    }
    Ok(total)
}

async fn disposition_origins(
    conn: &mut PgConnection,
    tenant: &str,
    receive_ids: &[i64],
) -> Result<HashMap<i64, Value>, ApiError> {
    if receive_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let ids_json = Value::Array(receive_ids.iter().map(|v| json!(v)).collect()).to_string();
    let rows = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT l.receive_id, r.receive_id AS original_id, r.receive_no, \
         d.disposition_id, d.action, d.reference_no \
         FROM wm_subcontract_disposition_receipt l \
         JOIN wm_subcontract_disposition d ON d.tenant_id = l.tenant_id AND d.disposition_id = l.disposition_id \
         JOIN wm_subcontract_receive r ON r.tenant_id = d.tenant_id AND r.receive_id = d.original_receive_id \
         WHERE l.tenant_id = $1 AND l.receive_id IN (SELECT json_array_elements_text(CAST($2 AS json))::bigint)) t",
        &[util::opt(tenant), Some(ids_json)],
    )
    .await?;
    let mut map = HashMap::new();
    for row in rows {
        if let Some(id) = row.get("receive_id").and_then(Value::as_i64) {
            map.insert(id, row);
        }
    }
    Ok(map)
}

pub async fn sc_receive_dispositions(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ScQuery>,
    Path(receive_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, RECEIVE_READ_PERMS, loc).await?;
    let mut conn = state.pool.acquire().await?;
    let receive = require_receive(&mut conn, &auth.tenant_id, receive_id, loc).await?;
    let subcontract_id = receive.get("subcontract_id").and_then(Value::as_i64).unwrap_or(0);
    let order = find_order(&mut conn, &auth.tenant_id, subcontract_id).await?;
    let records = disposition_records(&mut conn, &auth.tenant_id, receive_id, false).await?;
    let received_qty = micro_of(receive.get("received_qty"));
    let handled: i128 = records.iter().map(|r| micro_of(r.get("quantity"))).sum();
    let remaining = received_qty - handled;
    let mut entries = Vec::with_capacity(records.len());
    let mut assigned_set: HashSet<i64> = HashSet::new();
    for record in &records {
        let disposition_id = record.get("disposition_id").and_then(Value::as_i64).unwrap_or(0);
        let action = record.get("action").and_then(Value::as_str).unwrap_or("").to_string();
        let flow = followups_of(&mut conn, &auth.tenant_id, disposition_id, false).await?;
        let arrived: i128 = flow
            .iter()
            .filter(|f| f.get("status").and_then(Value::as_str) != Some("WITHDRAWN"))
            .map(|f| micro_of(f.get("received_qty")))
            .sum();
        let qty = micro_of(record.get("quantity"));
        let available_followup = if action == "RETURN" { 0 } else { (qty - arrived).max(0) };
        let serials = assigned_serials(&mut conn, &auth.tenant_id, disposition_id).await?;
        for s in &serials {
            if let Some(id) = s.get("identity_id").and_then(Value::as_i64) {
                assigned_set.insert(id);
            }
        }
        entries.push(json!({
            "disposition_id": record.get("disposition_id"),
            "action": record.get("action"),
            "quantity": record.get("quantity"),
            "reference": record.get("reference_no"),
            "reason": record.get("reason"),
            "iqc_no": record.get("iqc_no"),
            "ncr_no": record.get("ncr_no"),
            "operator": record.get("operator_name"),
            "recorded_at": record.get("recorded_at"),
            "followup_remaining_qty": qty_text(available_followup),
            "serials": serials.iter().map(|s| json!({
                "identity_id": s.get("identity_id"),
                "sn_code": s.get("sn_code"),
            })).collect::<Vec<_>>(),
            "followups": flow.iter().map(|f| json!({
                "receive_id": f.get("receive_id"),
                "receive_no": f.get("receive_no"),
                "reference": f.get("reference_no"),
                "quantity": f.get("received_qty"),
                "vendor_batch_code": f.get("vendor_batch_code"),
                "status": f.get("status"),
            })).collect::<Vec<_>>(),
        }));
    }
    let iqc_status = iqc_status_for(&mut conn, &auth.tenant_id, &receive).await?;
    let can_record = receive.get("status").and_then(Value::as_str) == Some("DRAFT")
        && remaining > 0
        && iqc_status == "UNQUALIFIED";
    let available_serials: Vec<Value> = if can_record {
        original_serials(&mut conn, &auth.tenant_id, receive_id)
            .await?
            .into_iter()
            .filter(|s| {
                s.get("identity_id")
                    .and_then(Value::as_i64)
                    .map(|id| !assigned_set.contains(&id))
                    .unwrap_or(false)
            })
            .map(|s| json!({"identity_id": s.get("identity_id"), "sn_code": s.get("sn_code")}))
            .collect()
    } else {
        Vec::new()
    };
    let (can_receive, available_order) = match &order {
        Some(order) => {
            let status = order.get("status").and_then(Value::as_str).unwrap_or("");
            let can_receive = status == "RELEASED" || status == "IN_PROGRESS";
            let available = if can_receive {
                let order_remaining =
                    (micro_of(order.get("planned_qty")) - micro_of(order.get("actual_qty"))).max(0);
                let reserved =
                    reserved_quantity(&mut conn, &auth.tenant_id, subcontract_id, 0).await?;
                (order_remaining - reserved).max(0)
            } else {
                0
            };
            (can_receive, available)
        }
        None => (false, 0),
    };
    Ok(Json(ApiEnvelope::ok(json!({
        "remaining_qty": qty_text(remaining.max(0)),
        "can_record": can_record,
        "order_remaining_qty": qty_text(available_order),
        "can_receive": can_receive,
        "available_serials": available_serials,
        "entries": entries,
    }))))
}

async fn material_for_receive(
    conn: &mut PgConnection,
    tenant: &str,
    material_id: i64,
    lock: bool,
    loc: Locale,
) -> Result<Value, ApiError> {
    load_material(conn, tenant, material_id, lock, loc, "wm.sc_receive_material_missing").await
}

/// 根据锁内收货草稿与物料档案计算整笔 IQC 范围。
async fn scope_for_receive(
    conn: &mut PgConnection,
    tenant: &str,
    receive: &Value,
    material: &Value,
    loc: Locale,
) -> Result<Value, ApiError> {
    let unit = material.get("base_uom_id").and_then(Value::as_str).and_then(|v| v.parse::<i64>().ok());
    let vendor_id = receive.get("vendor_id").and_then(Value::as_i64);
    let receipt_unit = receive.get("receipt_base_uom_id").and_then(Value::as_i64);
    let (Some(unit), Some(_vendor_id)) = (unit, vendor_id) else {
        return Err(util::bad(loc, "wm.sc_iqc_scope_unit_invalid"));
    };
    if let Some(ru) = receipt_unit {
        if ru != unit {
            return Err(util::bad(loc, "wm.sc_iqc_scope_unit_invalid"));
        }
    }
    let receive_id = receive.get("receive_id").and_then(Value::as_i64).unwrap_or(0);
    let qty = micro_of(receive.get("received_qty"));
    let serial_hash = if strict_serial(material) {
        let items = subcontract_receipt_items(conn, tenant, receive_id, loc).await?;
        if items.is_empty() || qty % 1_000_000 != 0 || qty / 1_000_000 != items.len() as i128 {
            return Err(util::bad(loc, "wm.sc_iqc_serial_required"));
        }
        Some(selection_hash_items(&items))
    } else {
        None
    };
    Ok(json!({
        "tenant_id": receive.get("tenant_id"),
        "receive_id": receive.get("receive_id"),
        "receive_no": receive.get("receive_no"),
        "subcontract_id": receive.get("subcontract_id"),
        "material_id": receive.get("material_id"),
        "material_code": receive.get("material_code"),
        "material_name": receive.get("material_name"),
        "vendor_id": receive.get("vendor_id"),
        "vendor_name": receive.get("vendor_name"),
        "base_uom_id": unit,
        "quantity": qty_text(qty),
        "vendor_batch_code": receive.get("vendor_batch_code"),
        "serial_hash": serial_hash,
    }))
}

fn opt_text(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::String(s)) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    }
}

fn scopes_match(scope: &Value, fact: &Value) -> bool {
    let same_text = |key: &str| opt_text(scope.get(key)) == opt_text(fact.get(key));
    let same_int = |key: &str| scope.get(key).and_then(Value::as_i64) == fact.get(key).and_then(Value::as_i64);
    same_text("tenant_id")
        && same_int("receive_id")
        && same_text("receive_no")
        && same_int("subcontract_id")
        && same_int("material_id")
        && same_int("vendor_id")
        && same_int("base_uom_id")
        && micro_of(scope.get("quantity")) == micro_of(fact.get("quantity"))
        && same_text("vendor_batch_code")
        && same_text("serial_hash")
}

async fn validate_source(order: &Value, receive: &Value, loc: Locale) -> Result<(), ApiError> {
    let ok = order.get("subcontract_id").and_then(Value::as_i64) == receive.get("subcontract_id").and_then(Value::as_i64)
        && order.get("material_id").and_then(Value::as_i64) == receive.get("material_id").and_then(Value::as_i64)
        && order.get("vendor_id").and_then(Value::as_i64) == receive.get("vendor_id").and_then(Value::as_i64)
        && opt_text(order.get("base_uom_name")) == opt_text(receive.get("base_uom_name"))
        && opt_text(order.get("tenant_id")) == opt_text(receive.get("tenant_id"));
    if !ok {
        let no = receive.get("receive_no").and_then(Value::as_str).unwrap_or("");
        return Err(util::bad_msg(loc, "wm.sc_receive_source_changed", no));
    }
    Ok(())
}

async fn validate_followup_tracking(
    conn: &mut PgConnection,
    tenant: &str,
    receive: &Value,
    material: &Value,
    loc: Locale,
) -> Result<(), ApiError> {
    let receive_id = receive.get("receive_id").and_then(Value::as_i64).unwrap_or(0);
    let origins = disposition_origins(conn, tenant, &[receive_id]).await?;
    if let Some(origin) = origins.get(&receive_id) {
        let disposition_id = origin.get("disposition_id").and_then(Value::as_i64).unwrap_or(0);
        let assigned = assigned_serials(conn, tenant, disposition_id).await?;
        if strict_serial(material) != !assigned.is_empty() {
            return Err(util::bad(loc, "wm.sc_tracking_mismatch"));
        }
    }
    Ok(())
}

/// 校验目标仓库/库位归属与普通入库资格。
async fn validate_destination(
    conn: &mut PgConnection,
    tenant: &str,
    warehouse_id: Option<i64>,
    location_id: Option<i64>,
    loc: Locale,
) -> Result<(), ApiError> {
    if let Some(location_id) = location_id {
        if location_id <= 0 {
            return Err(util::bad(loc, "wm.sc_receive_destination_invalid"));
        }
        let Some(warehouse_id) = warehouse_id.filter(|w| *w > 0) else {
            return Err(util::bad(loc, "wm.sc_receive_destination_invalid"));
        };
        let row = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT l.location_id, l.location_code, l.area_id, l.enable_flag, \
             l.frozen_flag, l.status AS location_status, l.location_type, l.warehouse_id AS location_warehouse, \
             a.area_id AS area_id2, a.enable_flag AS area_enable, a.frozen_flag AS area_frozen, \
             a.location_flag AS area_location_flag, a.warehouse_id AS area_warehouse, \
             w.warehouse_id, w.status AS warehouse_status \
             FROM wm_storage_location l \
             LEFT JOIN wm_storage_area a ON a.tenant_id = l.tenant_id AND a.area_id = l.area_id AND a.del_flag = '0' \
             LEFT JOIN wm_warehouse w ON w.tenant_id = l.tenant_id AND w.warehouse_id = l.warehouse_id AND w.del_flag = '0' \
             WHERE l.tenant_id = $1 AND l.location_id = CAST($2 AS bigint) AND l.del_flag = '0' FOR UPDATE OF l) t",
            &[util::opt(tenant), util::opt(location_id)],
        )
        .await?
        .ok_or_else(|| util::bad(loc, "wm.sc_receive_destination_invalid"))?;
        let ok = row.get("warehouse_id").and_then(Value::as_i64) == Some(warehouse_id)
            && row.get("warehouse_status").and_then(Value::as_i64) == Some(1)
            && row.get("location_warehouse").and_then(Value::as_i64) == Some(warehouse_id)
            && row.get("area_warehouse").and_then(Value::as_i64) == Some(warehouse_id)
            && row.get("area_id2").and_then(Value::as_i64).map(|v| v > 0).unwrap_or(false)
            && row.get("enable_flag").and_then(Value::as_i64) == Some(1)
            && row.get("frozen_flag").and_then(Value::as_i64).unwrap_or(0) == 0
            && row.get("location_status").and_then(Value::as_i64) != Some(2)
            && row.get("area_enable").and_then(Value::as_i64) == Some(1)
            && row.get("area_frozen").and_then(Value::as_i64).unwrap_or(0) == 0
            && row.get("location_type").and_then(Value::as_str) != Some("QUARANTINE");
        if !ok {
            return Err(util::bad(loc, "wm.sc_receive_destination_invalid"));
        }
    }
    Ok(())
}

fn receivable_status(order: &Value) -> bool {
    matches!(
        order.get("status").and_then(Value::as_str),
        Some("RELEASED") | Some("IN_PROGRESS")
    )
}

fn order_remaining(order: &Value) -> i128 {
    (micro_of(order.get("planned_qty")) - micro_of(order.get("actual_qty"))).max(0)
}

/// 委外订单可收货校验：状态仅 RELEASED/IN_PROGRESS，数量符合精度且不超剩余可收量。
async fn validate_receivable(order: &Value, quantity_micro: i128, loc: Locale) -> Result<(), ApiError> {
    let no = order.get("subcontract_no").and_then(Value::as_str).unwrap_or("").to_string();
    if !receivable_status(order) {
        let status = order.get("status").and_then(Value::as_str).unwrap_or("");
        return Err(util::bad_msg(loc, "wm.sc_receive_status_invalid", &format!("{no} {status}")));
    }
    let remaining = order_remaining(order);
    if quantity_micro > remaining {
        return Err(util::bad_msg(
            loc,
            "wm.sc_receive_exceeds_order",
            &format!("{no} balance {}", trim_qty(remaining)),
        ));
    }
    Ok(())
}

/// 新建委外收货草稿（创建收货与处置后续收货共用）。
async fn insert_receive_draft(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    order: &Value,
    material: &Value,
    target_warehouse_id: Option<i64>,
    target_location_id: Option<i64>,
    received_qty: i128,
    vendor_batch_code: Option<String>,
    receiver_name: Option<String>,
    remark: Option<String>,
    force_inspection: bool,
    loc: Locale,
) -> Result<i64, ApiError> {
    let order_warehouse = order.get("target_warehouse_id").and_then(Value::as_i64);
    let warehouse_id = target_warehouse_id.or(order_warehouse);
    validate_destination(conn, tenant, warehouse_id, target_location_id, loc).await?;
    let mut warehouse_code: Option<String> = None;
    let mut warehouse_name: Option<String> = None;
    if let Some(wid) = warehouse_id {
        if let Ok(wh) = warehouse_info(conn, tenant, wid, loc).await {
            warehouse_code = wh.get("warehouse_code").and_then(Value::as_str).map(str::to_string);
            warehouse_name = wh.get("warehouse_name").and_then(Value::as_str).map(str::to_string);
        }
    }
    let receive_id = util::next_id(conn, "wm_subcontract_receive", "receive_id").await?;
    let receive_no =
        util::next_doc_no(conn, "wm_subcontract_receive", "receive_no", &format!("SCR{}", today_compact())).await?;
    let subcontract_id = order.get("subcontract_id").and_then(Value::as_i64).unwrap_or(0);
    let subcontract_no = order.get("subcontract_no").and_then(Value::as_str).map(str::to_string);
    let required = if force_inspection || requires_inspection(material) { 1 } else { 0 };
    let base_uom_id = material
        .get("base_uom_id")
        .and_then(Value::as_str)
        .and_then(|v| v.parse::<i64>().ok());
    let inserted = util::exec(
        conn,
        "INSERT INTO wm_subcontract_receive \
         (receive_id, tenant_id, receive_no, subcontract_id, subcontract_no, material_id, material_code, material_name, \
          material_spec, base_uom_name, vendor_id, vendor_code, vendor_name, target_warehouse_id, target_warehouse_code, \
          target_warehouse_name, target_location_id, received_qty, vendor_batch_code, status, receiver_name, \
          receipt_base_uom_id, iqc_required_at_create, remark, create_by, create_time, update_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, CAST($6 AS bigint), $7, $8, \
          $9, $10, CAST($11 AS bigint), $12, $13, CAST($14 AS bigint), $15, \
          $16, CAST($17 AS bigint), CAST($18 AS numeric), $19, 'DRAFT', $20, \
          CAST($21 AS bigint), CAST($22 AS smallint), $23, CAST($24 AS bigint), now(), now(), '0')",
        &[
            util::opt(receive_id),
            util::opt(tenant),
            util::opt(&receive_no),
            util::opt(subcontract_id),
            subcontract_no,
            order.get("material_id").and_then(Value::as_i64).map(util::opt).unwrap_or(None),
            order.get("material_code").and_then(Value::as_str).map(str::to_string),
            order.get("material_name").and_then(Value::as_str).map(str::to_string),
            order.get("material_spec").and_then(Value::as_str).map(str::to_string),
            order.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
            order.get("vendor_id").and_then(Value::as_i64).map(util::opt).unwrap_or(None),
            order.get("vendor_code").and_then(Value::as_str).map(str::to_string),
            order.get("vendor_name").and_then(Value::as_str).map(str::to_string),
            warehouse_id.map(util::opt).unwrap_or(None),
            warehouse_code,
            warehouse_name,
            target_location_id.map(util::opt).unwrap_or(None),
            Some(qty_text(received_qty)),
            vendor_batch_code,
            receiver_name,
            base_uom_id.map(util::opt).unwrap_or(None),
            Some(required.to_string()),
            remark,
            util::opt(user_id),
        ],
    )
    .await?;
    if inserted != 1 {
        return Err(util::bad(loc, "wm.sc_receive_insert_failed"));
    }
    if (force_inspection || requires_inspection(material)) && !strict_serial(material) {
        let _ = ensure_iqc_inner(conn, tenant, user_id, receive_id, loc).await?;
    }
    Ok(receive_id)
}

pub async fn sc_receive_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ScQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, RECEIVE_WRITE_PERMS, loc).await?;
    let subcontract_id = int_of(&body, "subcontract_id")
        .filter(|v| *v > 0)
        .ok_or_else(|| util::bad(loc, "wm.sc_subcontract_not_found"))?;
    let qty = parse_qty4(
        body.get("receivedQty").or_else(|| body.get("received_qty")),
        loc,
        "wm.sc_receive_qty_invalid",
    )?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let order = lock_order(conn, &auth.tenant_id, subcontract_id, loc).await?;
    validate_receivable(&order, qty, loc).await?;
    let material_id = order.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let material = material_for_receive(conn, &auth.tenant_id, material_id, true, loc).await?;
    let receive_id = insert_receive_draft(
        conn,
        &auth.tenant_id,
        auth.user_id,
        &order,
        &material,
        int_of(&body, "target_warehouse_id").filter(|v| *v > 0),
        int_of(&body, "target_location_id").filter(|v| *v > 0),
        qty,
        txt(&body, "vendor_batch_code"),
        txt(&body, "receiver_name"),
        txt(&body, "remark"),
        false,
        loc,
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!(receive_id))))
}

pub async fn sc_receive_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ScQuery>,
    Path(receive_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, RECEIVE_WRITE_PERMS, loc).await?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let observed = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT receive_id, subcontract_id FROM wm_subcontract_receive \
         WHERE tenant_id = $1 AND receive_id = CAST($2 AS bigint) AND del_flag = '0') t",
        &[util::opt(&auth.tenant_id), util::opt(receive_id)],
    )
    .await?;
    let Some(observed) = observed else {
        tx.commit().await?;
        return Ok(Json(ApiEnvelope::ok(json!({"deleted": false}))));
    };
    let subcontract_id = observed.get("subcontract_id").and_then(Value::as_i64).unwrap_or(0);
    let _order = lock_order(conn, &auth.tenant_id, subcontract_id, loc).await?;
    let receive = lock_receive(conn, &auth.tenant_id, receive_id, loc).await?;
    if receive.get("status").and_then(Value::as_str) != Some("DRAFT") {
        return Err(util::bad(loc, "wm.sc_receive_locked"));
    }
    let records = disposition_records(conn, &auth.tenant_id, receive_id, true).await?;
    if !records.is_empty() {
        return Err(util::bad(loc, "wm.sc_disposition_retained"));
    }
    let material_id = receive.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let material = material_for_receive(conn, &auth.tenant_id, material_id, false, loc).await?;
    if needs_inspection(&receive, &material) {
        let facts = read_iqc_facts(conn, &auth.tenant_id, &[receive_id]).await?;
        if let Some(fact) = facts.get(&receive_id) {
            let rejected = fact.get("status").and_then(Value::as_str) == Some("COMPLETED")
                && fact.get("inspect_result").and_then(Value::as_str) == Some("UNQUALIFIED");
            if rejected {
                return Err(util::bad(loc, "wm.sc_iqc_rejected_dispose"));
            }
        }
    }
    let deleted = util::exec(
        conn,
        "UPDATE wm_subcontract_receive SET del_flag = '2', update_by = CAST($3 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND receive_id = CAST($2 AS bigint) AND status = 'DRAFT'",
        &[util::opt(&auth.tenant_id), util::opt(receive_id), util::opt(auth.user_id)],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": deleted == 1}))))
}

pub async fn sc_receive_record_disposition(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ScQuery>,
    Path(receive_id): Path<i64>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, RECEIVE_WRITE_PERMS, loc).await?;
    let action = txt(&body, "action").ok_or_else(|| util::bad(loc, "wm.sc_disposition_required"))?;
    if !matches!(action.as_str(), "RETURN" | "REWORK" | "REPLACEMENT" | "REINSPECT") {
        return Err(util::bad(loc, "wm.sc_disposition_required"));
    }
    let qty = parse_qty4(
        body.get("quantity").or_else(|| body.get("qty")),
        loc,
        "wm.sc_receive_qty_invalid",
    )?;
    let reference = txt(&body, "reference").ok_or_else(|| util::bad(loc, "wm.sc_reference_invalid"))?;
    if reference.chars().count() > 80 {
        return Err(util::bad(loc, "wm.sc_reference_invalid"));
    }
    let reason = txt(&body, "reason").ok_or_else(|| util::bad(loc, "wm.sc_reason_invalid"))?;
    if reason.chars().count() > 500 {
        return Err(util::bad(loc, "wm.sc_reason_invalid"));
    }
    let mut identity_ids = raw_ids(&body, "identityIds", "identity_ids").unwrap_or_default();
    if identity_ids.iter().any(|id| *id <= 0) {
        return Err(util::bad(loc, "wm.sc_disposition_sn_invalid"));
    }
    identity_ids.sort();
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let order_id = {
        let row = require_receive(conn, &auth.tenant_id, receive_id, loc).await?;
        row.get("subcontract_id").and_then(Value::as_i64).unwrap_or(0)
    };
    let order = lock_order(conn, &auth.tenant_id, order_id, loc).await?;
    let receive = lock_receive(conn, &auth.tenant_id, receive_id, loc).await?;
    validate_source(&order, &receive, loc).await?;
    let tenant = auth.tenant_id.clone();
    // 同凭证幂等：相同内容返回原处置，否则拒绝
    let prior = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM wm_subcontract_disposition \
         WHERE tenant_id = $1 AND original_receive_id = CAST($2 AS bigint) AND reference_no = $3 FOR UPDATE) t",
        &[util::opt(&tenant), util::opt(receive_id), util::opt(&reference)],
    )
    .await?;
    if let Some(prior) = prior {
        let prior_id = prior.get("disposition_id").and_then(Value::as_i64).unwrap_or(0);
        let existing_ids: Vec<i64> = assigned_serials(conn, &tenant, prior_id)
            .await?
            .iter()
            .filter_map(|s| s.get("identity_id").and_then(Value::as_i64))
            .collect();
        let same = prior.get("action").and_then(Value::as_str) == Some(action.as_str())
            && micro_of(prior.get("quantity")) == qty
            && opt_text(prior.get("reason")) == Some(reason.clone())
            && existing_ids == identity_ids;
        if !same {
            return Err(util::conflict(loc, "wm.sc_disposition_reference_conflict"));
        }
        tx.commit().await?;
        return Ok(Json(ApiEnvelope::ok(json!(prior_id))));
    }
    let facts = read_iqc_facts(conn, &tenant, &[receive_id]).await?;
    let fact = facts.get(&receive_id);
    let rejected = fact
        .map(|f| {
            f.get("status").and_then(Value::as_str) == Some("COMPLETED")
                && f.get("inspect_result").and_then(Value::as_str) == Some("UNQUALIFIED")
        })
        .unwrap_or(false);
    if receive.get("status").and_then(Value::as_str) != Some("DRAFT") || fact.is_none() || !rejected {
        return Err(util::bad(loc, "wm.sc_disposition_not_allowed"));
    }
    let fact = fact.unwrap();
    let material_id = receive.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let material = material_for_receive(conn, &tenant, material_id, true, loc).await?;
    let scope = scope_for_receive(conn, &tenant, &receive, &material, loc).await?;
    if !scopes_match(&scope, &fact) {
        return Err(util::bad(loc, "wm.sc_iqc_scope_mismatch"));
    }
    let records = disposition_records(conn, &tenant, receive_id, true).await?;
    let received_qty = micro_of(receive.get("received_qty"));
    let handled: i128 = records.iter().map(|r| micro_of(r.get("quantity"))).sum();
    let remaining = received_qty - handled;
    if qty > remaining {
        return Err(util::bad_msg(loc, "wm.sc_disposition_exceeds_remaining", &trim_qty(remaining.max(0))));
    }
    let strict = strict_serial(&material);
    let original_ids: HashSet<i64> = original_serials(conn, &tenant, receive_id)
        .await?
        .iter()
        .filter_map(|s| s.get("identity_id").and_then(Value::as_i64))
        .collect();
    let mut assigned_ids: HashSet<i64> = HashSet::new();
    for record in &records {
        let id = record.get("disposition_id").and_then(Value::as_i64).unwrap_or(0);
        for s in assigned_serials(conn, &tenant, id).await? {
            if let Some(v) = s.get("identity_id").and_then(Value::as_i64) {
                assigned_ids.insert(v);
            }
        }
    }
    let selection = identity_ids.iter().copied().collect::<HashSet<i64>>();
    let selection_ok = if !strict {
        identity_ids.is_empty()
    } else {
        selection.len() == identity_ids.len()
            && qty == (identity_ids.len() as i128) * 1_000_000
            && selection.iter().all(|id| original_ids.contains(id))
            && !assigned_ids.iter().any(|id| selection.contains(id))
    };
    if !selection_ok {
        return Err(util::bad(loc, "wm.sc_disposition_strict_selection"));
    }
    let disposition_id = util::next_id(conn, "wm_subcontract_disposition", "disposition_id").await?;
    util::exec(
        conn,
        "INSERT INTO wm_subcontract_disposition \
         (disposition_id, tenant_id, original_receive_id, iqc_id, iqc_no, ncr_no, action, quantity, reference_no, \
          reason, operator_id, operator_name, recorded_at) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), $5, $6, $7, CAST($8 AS numeric), \
          $9, $10, CAST($11 AS bigint), $12, now())",
        &[
            util::opt(disposition_id),
            util::opt(&tenant),
            util::opt(receive_id),
            fact.get("iqc_id").and_then(Value::as_i64).map(util::opt).unwrap_or(None),
            fact.get("iqc_no").and_then(Value::as_str).map(str::to_string),
            fact.get("ncr_no").and_then(Value::as_str).map(str::to_string),
            Some(action.clone()),
            util::opt(qty_text(qty)),
            Some(reference.clone()),
            Some(reason.clone()),
            util::opt(auth.user_id),
            Some(auth.user_name.clone()),
        ],
    )
    .await?;
    for identity_id in &identity_ids {
        util::exec(
            conn,
            "INSERT INTO wm_subcontract_disposition_sn (tenant_id, original_receive_id, disposition_id, identity_id) \
             VALUES ($1, CAST($2 AS bigint), CAST($3 AS bigint), CAST($4 AS bigint))",
            &[
                util::opt(&tenant),
                util::opt(receive_id),
                util::opt(disposition_id),
                util::opt(identity_id),
            ],
        )
        .await?;
    }
    if remaining == qty {
        let updated = util::exec(
            conn,
            "UPDATE wm_subcontract_receive SET status = 'DISPOSED', update_by = CAST($3 AS bigint), update_time = now() \
             WHERE tenant_id = $1 AND receive_id = CAST($2 AS bigint) AND status = 'DRAFT'",
            &[util::opt(&tenant), util::opt(receive_id), util::opt(auth.user_id)],
        )
        .await?;
        if updated != 1 {
            return Err(util::conflict(loc, "wm.sc_receive_status_changed"));
        }
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!(disposition_id))))
}

/// 委外补货正式发号：`SC_REPLACEMENT/{receiveId}` 命令，来源 WM_SUBCONTRACT_RECEIVE。
async fn reserve_subcontract_replacement(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    receive_id: i64,
    loc: Locale,
) -> Result<Value, ApiError> {
    let source = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT r.material_id, r.received_qty::text AS received_qty \
         FROM wm_subcontract_disposition_receipt l \
         JOIN wm_subcontract_receive r ON r.tenant_id = l.tenant_id AND r.receive_id = l.receive_id \
         JOIN wm_subcontract_disposition d ON d.tenant_id = l.tenant_id AND d.disposition_id = l.disposition_id \
         WHERE l.tenant_id = $1 AND l.receive_id = CAST($2 AS bigint) AND d.action = 'REPLACEMENT' \
           AND r.del_flag = '0' AND r.status = 'DRAFT' FOR UPDATE OF r) t",
        &[util::opt(tenant), util::opt(receive_id)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "wm.sc_replacement_source_invalid"))?;
    let qty = micro_of(source.get("received_qty"));
    if qty <= 0 || qty % 1_000_000 != 0 || qty / 1_000_000 > 10_000 {
        return Err(util::bad(loc, "wm.sc_replacement_qty_invalid"));
    }
    let quantity = (qty / 1_000_000) as i64;
    let material_id = source.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let command_id = format!("SC_REPLACEMENT/{receive_id}");
    let fingerprint = fp(&[
        Some(material_id.to_string()),
        Some(quantity.to_string()),
        None,
        Some("WM_SUBCONTRACT_RECEIVE".to_string()),
        Some(receive_id.to_string()),
        None,
    ]);
    super::wm_trace::reserve_identities(
        conn,
        tenant,
        user_id,
        &command_id,
        material_id,
        quantity,
        None,
        "WM_SUBCONTRACT_RECEIVE",
        Some(receive_id),
        None,
        &fingerprint,
        loc,
    )
    .await
}

pub async fn sc_receive_followup(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ScQuery>,
    Path((receive_id, disposition_id)): Path<(i64, i64)>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, RECEIVE_WRITE_PERMS, loc).await?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let snapshot = require_receive(conn, &auth.tenant_id, receive_id, loc).await?;
    let subcontract_id = snapshot.get("subcontract_id").and_then(Value::as_i64).unwrap_or(0);
    let order = lock_order(conn, &auth.tenant_id, subcontract_id, loc).await?;
    let original = lock_receive(conn, &auth.tenant_id, receive_id, loc).await?;
    validate_source(&order, &original, loc).await?;
    let tenant = auth.tenant_id.clone();
    let record = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM wm_subcontract_disposition \
         WHERE tenant_id = $1 AND original_receive_id = CAST($2 AS bigint) AND disposition_id = CAST($3 AS bigint) \
         FOR UPDATE) t",
        &[util::opt(&tenant), util::opt(receive_id), util::opt(disposition_id)],
    )
    .await?;
    let Some(record) = record else {
        return Err(util::bad(loc, "wm.sc_followup_quota_missing"));
    };
    let action = record.get("action").and_then(Value::as_str).unwrap_or("").to_string();
    if action == "RETURN" {
        return Err(util::bad(loc, "wm.sc_followup_quota_missing"));
    }
    if body.is_null() {
        return Err(util::bad(loc, "wm.sc_followup_required"));
    }
    let received_qty = parse_qty4(
        body.get("quantity").or_else(|| body.get("qty")),
        loc,
        "wm.sc_receive_qty_invalid",
    )?;
    let reference = txt(&body, "reference").ok_or_else(|| util::bad(loc, "wm.sc_reference_invalid"))?;
    if reference.chars().count() > 80 {
        return Err(util::bad(loc, "wm.sc_reference_invalid"));
    }
    let batch = if action == "REINSPECT" {
        original.get("vendor_batch_code").and_then(Value::as_str).map(str::to_string)
    } else {
        let code = txt(&body, "vendor_batch_code").ok_or_else(|| util::bad(loc, "wm.sc_followup_batch_invalid"))?;
        if code.chars().count() > 64 {
            return Err(util::bad(loc, "wm.sc_followup_batch_invalid"));
        }
        Some(code)
    };
    if let Some(prior) = followup_by_reference(conn, &tenant, disposition_id, &reference).await? {
        let prior_qty = micro_of(prior.get("received_qty"));
        let same_batch = opt_text(prior.get("vendor_batch_code")) == batch;
        if prior_qty != received_qty || !same_batch {
            return Err(util::conflict(loc, "wm.sc_followup_reference_conflict"));
        }
        if prior.get("status").and_then(Value::as_str) == Some("WITHDRAWN") {
            return Err(util::conflict(loc, "wm.sc_followup_withdrawn"));
        }
        let prior_receive_id = prior.get("receive_id").and_then(Value::as_i64).unwrap_or(0);
        tx.commit().await?;
        return Ok(Json(ApiEnvelope::ok(json!(prior_receive_id))));
    }
    validate_receivable(&order, received_qty, loc).await?;
    let reserved = reserved_quantity(conn, &tenant, subcontract_id, 0).await?;
    let order_avail = (order_remaining(&order) - reserved).max(0);
    if received_qty > order_avail {
        return Err(util::bad_msg(loc, "wm.sc_followup_exceeds_order", &trim_qty(order_avail)));
    }
    let flow = followups_of(conn, &tenant, disposition_id, true).await?;
    let arrived: i128 = flow
        .iter()
        .filter(|f| f.get("status").and_then(Value::as_str) != Some("WITHDRAWN"))
        .map(|f| micro_of(f.get("received_qty")))
        .sum();
    let record_qty = micro_of(record.get("quantity"));
    let disposal_avail = (record_qty - arrived).max(0);
    if received_qty > disposal_avail {
        return Err(util::bad_msg(loc, "wm.sc_followup_exceeds_disposal", &trim_qty(disposal_avail)));
    }
    let material_id = original.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let material = material_for_receive(conn, &tenant, material_id, true, loc).await?;
    let serial = strict_serial(&material);
    if serial && received_qty % 1_000_000 != 0 {
        return Err(util::bad(loc, "wm.sc_serial_integer_required"));
    }
    let assigned = assigned_serials(conn, &tenant, disposition_id).await?;
    if serial != !assigned.is_empty() {
        return Err(util::bad(loc, "wm.sc_tracking_mismatch"));
    }
    let followup_id = insert_receive_draft(
        conn,
        &tenant,
        auth.user_id,
        &order,
        &material,
        original.get("target_warehouse_id").and_then(Value::as_i64),
        original.get("target_location_id").and_then(Value::as_i64),
        received_qty,
        batch,
        None,
        None,
        true,
        loc,
    )
    .await?;
    util::exec(
        conn,
        "INSERT INTO wm_subcontract_disposition_receipt (tenant_id, receive_id, disposition_id, reference_no) \
         VALUES ($1, CAST($2 AS bigint), CAST($3 AS bigint), $4)",
        &[
            util::opt(&tenant),
            util::opt(followup_id),
            util::opt(disposition_id),
            Some(reference),
        ],
    )
    .await?;
    if serial && action == "REPLACEMENT" {
        reserve_subcontract_replacement(conn, &tenant, auth.user_id, followup_id, loc).await?;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!(followup_id))))
}

pub async fn sc_receive_replacement_serials(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ScQuery>,
    Path(receive_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, RECEIVE_WRITE_PERMS, loc).await?;
    let mut conn = state.pool.acquire().await?;
    let _row = require_receive(&mut conn, &auth.tenant_id, receive_id, loc).await?;
    let origins = disposition_origins(&mut conn, &auth.tenant_id, &[receive_id]).await?;
    let is_replacement = origins
        .get(&receive_id)
        .and_then(|o| o.get("action").and_then(Value::as_str))
        == Some("REPLACEMENT");
    if !is_replacement {
        return Ok(Json(ApiEnvelope::ok(json!([]))));
    }
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT sn_id, sn_code FROM wm_sn \
         WHERE tenant_id = $1 AND source_doc_type = 'WM_SUBCONTRACT_RECEIVE' AND source_doc_id = CAST($2 AS bigint) \
           AND del_flag = '0' ORDER BY sn_code, sn_id) t",
        &[util::opt(&auth.tenant_id), util::opt(receive_id)],
    )
    .await?;
    let mapped: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({
                "identity_id": r.get("sn_id"),
                "sn_code": r.get("sn_code"),
            })
        })
        .collect();
    Ok(Json(ApiEnvelope::ok(json!(mapped))))
}

fn inspection_view(fact: &Value) -> Value {
    let scope = json!({
        "tenant_id": fact.get("tenant_id"),
        "receive_id": fact.get("receive_id"),
        "receive_no": fact.get("receive_no"),
        "subcontract_id": fact.get("subcontract_id"),
        "material_id": fact.get("material_id"),
        "vendor_id": fact.get("vendor_id"),
        "base_uom_id": fact.get("base_uom_id"),
        "quantity": fact.get("quantity"),
        "vendor_batch_code": fact.get("vendor_batch_code"),
        "serial_hash": fact.get("serial_hash").and_then(Value::as_str).map(|s| s.trim_end().to_string()),
    });
    json!({
        "id": fact.get("iqc_id"),
        "number": fact.get("iqc_no"),
        "status": fact.get("status"),
        "result": fact.get("inspect_result"),
        "ncr_no": fact.get("ncr_no"),
        "scope": scope,
    })
}

/// 为已保存的必检委外收货草稿补建或回读同一检验单。
async fn ensure_iqc_inner(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    receive_id: i64,
    loc: Locale,
) -> Result<Value, ApiError> {
    let observed = require_receive(conn, tenant, receive_id, loc).await?;
    let subcontract_id = observed.get("subcontract_id").and_then(Value::as_i64).unwrap_or(0);
    let order = lock_order(conn, tenant, subcontract_id, loc).await?;
    let receive = lock_receive(conn, tenant, receive_id, loc).await?;
    if receive.get("status").and_then(Value::as_str) != Some("DRAFT") {
        return Err(util::bad(loc, "wm.sc_iqc_only_draft"));
    }
    let qty = micro_of(receive.get("received_qty"));
    validate_receivable(&order, qty, loc).await?;
    validate_source(&order, &receive, loc).await?;
    let material_id = receive.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let material = material_for_receive(conn, tenant, material_id, true, loc).await?;
    if !needs_inspection(&receive, &material) {
        return Err(util::bad(loc, "wm.sc_iqc_exempt"));
    }
    validate_followup_tracking(conn, tenant, &receive, &material, loc).await?;
    let scope = scope_for_receive(conn, tenant, &receive, &material, loc).await?;
    let facts = read_iqc_facts(conn, tenant, &[receive_id]).await?;
    if let Some(fact) = facts.get(&receive_id) {
        if !scopes_match(&scope, fact) {
            return Err(util::bad(loc, "wm.sc_iqc_scope_mismatch"));
        }
        return Ok(inspection_view(fact));
    }
    if qty <= 0 || qty % 100 != 0 || qty >= 10_000_000_000i128 * 1_000_000 {
        return Err(util::bad(loc, "wm.sc_iqc_quantity_invalid"));
    }
    let iqc_id = util::next_id(conn, "qc_iqc", "iqc_id").await?;
    let iqc_no = util::next_doc_no(conn, "qc_iqc", "iqc_no", &format!("IQC{}", today_compact())).await?;
    util::exec(
        conn,
        "INSERT INTO qc_iqc (iqc_id, tenant_id, iqc_no, material_id, material_code, material_name, vendor_id, \
         vendor_name, quantity, status, inspect_result, del_flag, create_by, create_time) \
         VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, $6, CAST($7 AS bigint), $8, CAST($9 AS numeric), \
          'PENDING', 'PENDING', '0', CAST($10 AS bigint), now())",
        &[
            util::opt(iqc_id),
            util::opt(tenant),
            util::opt(&iqc_no),
            util::opt(material_id),
            receive.get("material_code").and_then(Value::as_str).map(str::to_string),
            receive.get("material_name").and_then(Value::as_str).map(str::to_string),
            receive.get("vendor_id").and_then(Value::as_i64).map(util::opt).unwrap_or(None),
            receive.get("vendor_name").and_then(Value::as_str).map(str::to_string),
            Some(qty_text(qty)),
            util::opt(user_id),
        ],
    )
    .await?;
    util::exec(
        conn,
        "INSERT INTO qc_subcontract_iqc (tenant_id, receive_id, receive_no, subcontract_id, iqc_id, material_id, \
         vendor_id, base_uom_id, quantity, vendor_batch_code, serial_hash, created_at) \
         VALUES ($1, CAST($2 AS bigint), $3, CAST($4 AS bigint), CAST($5 AS bigint), CAST($6 AS bigint), \
          CAST($7 AS bigint), CAST($8 AS bigint), CAST($9 AS numeric), $10, $11, now())",
        &[
            util::opt(tenant),
            util::opt(receive_id),
            receive.get("receive_no").and_then(Value::as_str).map(str::to_string),
            util::opt(subcontract_id),
            util::opt(iqc_id),
            util::opt(material_id),
            scope.get("vendor_id").and_then(Value::as_i64).map(util::opt).unwrap_or(None),
            scope.get("base_uom_id").and_then(Value::as_i64).map(util::opt).unwrap_or(None),
            Some(qty_text(qty)),
            scope.get("vendor_batch_code").and_then(Value::as_str).map(str::to_string),
            scope.get("serial_hash").and_then(Value::as_str).map(str::to_string),
        ],
    )
    .await?;
    let mut fact = scope.clone();
    fact["iqc_id"] = json!(iqc_id);
    fact["iqc_no"] = json!(iqc_no);
    fact["status"] = json!("PENDING");
    fact["inspect_result"] = json!("PENDING");
    fact["ncr_no"] = Value::Null;
    Ok(inspection_view(&fact))
}

pub async fn sc_receive_ensure_iqc(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ScQuery>,
    Path(receive_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, RECEIVE_WRITE_PERMS, loc).await?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let view = ensure_iqc_inner(conn, &auth.tenant_id, auth.user_id, receive_id, loc).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(view)))
}

// ---------------------------------------------------------------------------
// 严格单件收货：草稿/冻结/明细/过账
// ---------------------------------------------------------------------------

fn normalize_item(row: &Value) -> Value {
    json!({
        "identity_id": row.get("identity_id").and_then(Value::as_i64),
        "source_stock_id": row.get("source_stock_id").and_then(Value::as_i64),
        "target_location_id": row.get("target_location_id").and_then(Value::as_i64),
        "original_tx_id": row.get("original_tx_id").and_then(Value::as_i64),
        "batch_id": row.get("batch_id").and_then(Value::as_i64),
    })
}

fn item_canonical(item: &Value) -> String {
    let opt = |key: &str| match item.get(key).and_then(Value::as_i64) {
        Some(v) => v.to_string(),
        None => "-".to_string(),
    };
    format!(
        "{}|{}|{}|{}|{}",
        item.get("identity_id").and_then(Value::as_i64).unwrap_or(0),
        opt("source_stock_id"),
        opt("target_location_id"),
        opt("original_tx_id"),
        opt("batch_id")
    )
}

fn selection_hash_items(items: &[Value]) -> String {
    let mut sorted: Vec<&Value> = items.iter().collect();
    sorted.sort_by_key(|i| i.get("identity_id").and_then(Value::as_i64).unwrap_or(0));
    let values: Vec<Option<String>> = sorted.iter().map(|i| Some(item_canonical(i))).collect();
    fp(&values)
}

fn same_items(a: &[Value], b: &[Value]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let set_a: HashSet<String> = a.iter().map(item_canonical).collect();
    let set_b: HashSet<String> = b.iter().map(item_canonical).collect();
    set_a == set_b
}

async fn group_items(
    conn: &mut PgConnection,
    tenant: &str,
    posting_group_id: i64,
) -> Result<Vec<Value>, ApiError> {
    let rows = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT identity_id, source_stock_id, target_location_id, original_tx_id, batch_id \
         FROM wm_document_sn WHERE tenant_id = $1 AND posting_group_id = CAST($2 AS bigint) ORDER BY line_no) t",
        &[util::opt(tenant), util::opt(posting_group_id)],
    )
    .await?;
    Ok(rows.iter().map(normalize_item).collect())
}

async fn draft_items(
    conn: &mut PgConnection,
    tenant: &str,
    receive_id: i64,
) -> Result<Vec<Value>, ApiError> {
    let rows = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT identity_id, source_stock_id, target_location_id, original_tx_id, batch_id \
         FROM wm_document_sn WHERE tenant_id = $1 AND source_doc_type = 'WM_SUBCONTRACT_RECEIVE' \
           AND source_doc_id = CAST($2 AS bigint) AND source_doc_line_id = 0 AND detail_version = 0 \
           AND posting_group_id IS NULL ORDER BY line_no FOR UPDATE) t",
        &[util::opt(tenant), util::opt(receive_id)],
    )
    .await?;
    Ok(rows.iter().map(normalize_item).collect())
}

async fn latest_group(
    conn: &mut PgConnection,
    tenant: &str,
    receive_id: i64,
    lock: bool,
) -> Result<Option<Value>, ApiError> {
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT posting_group_id, command_id, status, detail_version, content_hash, \
         policy_version, source_hash, fingerprint FROM wm_trace_posting_group \
         WHERE tenant_id = $1 AND source_doc_type = 'WM_SUBCONTRACT_RECEIVE' AND source_doc_id = CAST($2 AS bigint) \
           AND source_doc_line_id = 0 ORDER BY detail_version DESC LIMIT 1{} ) t",
        if lock { " FOR UPDATE" } else { "" }
    );
    Ok(util::one(conn, &sql, &[util::opt(tenant), util::opt(receive_id)]).await?)
}

/// 读取原收货单的正式实物明细：已冻结优先，否则返回草稿。
async fn subcontract_receipt_items(
    conn: &mut PgConnection,
    tenant: &str,
    receive_id: i64,
    loc: Locale,
) -> Result<Vec<Value>, ApiError> {
    let group = latest_group(conn, tenant, receive_id, false).await?;
    let draft = draft_items(conn, tenant, receive_id).await?;
    if let Some(group) = group {
        let group_id = group.get("posting_group_id").and_then(Value::as_i64).unwrap_or(0);
        let frozen = group_items(conn, tenant, group_id).await?;
        if !draft.is_empty() && !same_items(&draft, &frozen) {
            return Err(util::bad(loc, "wm.sc_serial_draft_mismatch"));
        }
        return Ok(frozen);
    }
    Ok(draft)
}

/// 当前收货单原单内容摘要（绑定数量、物料、批次与目标仓）。
fn receive_source_hash(receive: &Value, tenant: &str) -> String {
    fp(&[
        Some(tenant.to_string()),
        Some("WM_SUBCONTRACT_RECEIVE".to_string()),
        receive.get("receive_id").and_then(Value::as_i64).map(|v| v.to_string()),
        receive.get("received_qty").and_then(Value::as_str).map(str::to_string),
        receive.get("material_id").and_then(Value::as_i64).map(|v| v.to_string()),
        receive.get("vendor_batch_code").and_then(Value::as_str).map(str::to_string),
        receive.get("target_warehouse_id").and_then(Value::as_i64).map(|v| v.to_string()),
        receive.get("target_location_id").and_then(Value::as_i64).map(|v| v.to_string()),
    ])
}

/// 冻结收货单逐件选择（同原版 `WmSerialBusinessStore.freezeSubcontractReceipt`）。
async fn freeze_receive_items(
    conn: &mut PgConnection,
    tenant: &str,
    receive: &Value,
    material: &Value,
    items: &[Value],
    loc: Locale,
) -> Result<i64, ApiError> {
    let receive_id = receive.get("receive_id").and_then(Value::as_i64).unwrap_or(0);
    if let Some(group) = latest_group(conn, tenant, receive_id, true).await? {
        let group_id = group.get("posting_group_id").and_then(Value::as_i64).unwrap_or(0);
        let frozen = group_items(conn, tenant, group_id).await?;
        if !same_items(items, &frozen) {
            return Err(util::bad(loc, "wm.sc_serial_frozen_locked"));
        }
        return Ok(group_id);
    }
    let material_id = receive.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let qty = micro_of(receive.get("received_qty"));
    let policy_version = material.get("tracking_version").and_then(Value::as_i64).unwrap_or(1);
    let content_hash = selection_hash_items(items);
    let source_hash = receive_source_hash(receive, tenant);
    let fingerprint = fp(&[
        Some("2".to_string()),
        Some(policy_version.to_string()),
        Some("WM_SUBCONTRACT_RECEIVE".to_string()),
        Some(receive_id.to_string()),
        Some("0".to_string()),
        Some("SUBCONTRACT_RECEIVE".to_string()),
        Some(material_id.to_string()),
        Some(trim_qty(qty)),
        Some("1".to_string()),
        Some(content_hash.clone()),
    ]);
    let posting_group_id = util::next_id(conn, "wm_trace_posting_group", "posting_group_id").await?;
    util::exec(
        conn,
        "INSERT INTO wm_trace_posting_group \
         (posting_group_id, tenant_id, command_id, source_doc_type, source_doc_id, source_doc_line_id, detail_version, \
          tx_type, material_id, valuation_group_id, quantity, amount, fingerprint, content_hash, source_hash, \
          policy_version, original_posting_group_id, status, created_at, updated_at) \
         VALUES (CAST($1 AS bigint), $2, $3, 'WM_SUBCONTRACT_RECEIVE', CAST($4 AS bigint), 0, 1, \
          'SUBCONTRACT_RECEIVE', CAST($5 AS bigint), NULL, CAST($6 AS numeric), 0, $7, $8, $9, \
          CAST($10 AS bigint), NULL, 'PREPARED', now(), now())",
        &[
            util::opt(posting_group_id),
            util::opt(tenant),
            Some(format!("SUBCONTRACT-SN/{receive_id}")),
            util::opt(receive_id),
            util::opt(material_id),
            Some(trim_qty(qty)),
            util::opt(&fingerprint),
            util::opt(&content_hash),
            util::opt(&source_hash),
            util::opt(policy_version),
        ],
    )
    .await?;
    let mut sorted: Vec<&Value> = items.iter().collect();
    sorted.sort_by_key(|i| i.get("identity_id").and_then(Value::as_i64).unwrap_or(0));
    for (index, item) in sorted.iter().enumerate() {
        let doc_id = util::next_id(conn, "wm_document_sn", "document_sn_id").await?;
        util::exec(
            conn,
            "INSERT INTO wm_document_sn \
             (document_sn_id, tenant_id, command_id, line_no, source_doc_type, source_doc_id, source_doc_line_id, \
              detail_version, identity_id, material_id, batch_id, source_stock_id, target_location_id, original_tx_id, \
              posting_group_id, quantity, created_at) \
             VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), 'WM_SUBCONTRACT_RECEIVE', CAST($5 AS bigint), 0, \
              1, CAST($6 AS bigint), CAST($7 AS bigint), CAST($8 AS bigint), CAST($9 AS bigint), CAST($10 AS bigint), \
              CAST($11 AS bigint), CAST($12 AS bigint), 1, now())",
            &[
                util::opt(doc_id),
                util::opt(tenant),
                Some(format!("SUBCONTRACT-SN/{receive_id}")),
                util::opt((index as i64) + 1),
                util::opt(receive_id),
                item.get("identity_id").and_then(Value::as_i64).map(|v| v.to_string()),
                util::opt(material_id),
                item.get("batch_id").and_then(Value::as_i64).map(|v| v.to_string()),
                item.get("source_stock_id").and_then(Value::as_i64).map(|v| v.to_string()),
                item.get("target_location_id").and_then(Value::as_i64).map(|v| v.to_string()),
                item.get("original_tx_id").and_then(Value::as_i64).map(|v| v.to_string()),
                util::opt(posting_group_id),
            ],
        )
        .await?;
    }
    util::exec(
        conn,
        "DELETE FROM wm_document_sn WHERE tenant_id = $1 AND source_doc_type = 'WM_SUBCONTRACT_RECEIVE' \
         AND source_doc_id = CAST($2 AS bigint) AND source_doc_line_id = 0 AND detail_version = 0 \
         AND posting_group_id IS NULL",
        &[util::opt(tenant), util::opt(receive_id)],
    )
    .await?;
    Ok(posting_group_id)
}

async fn display_items(
    conn: &mut PgConnection,
    tenant: &str,
    items: &[Value],
) -> Result<Vec<Value>, ApiError> {
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let identity = item.get("identity_id").and_then(Value::as_i64).unwrap_or(0);
        let sn = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT sn_id, sn_code, material_id, batch_id, batch_code FROM wm_sn \
             WHERE tenant_id = $1 AND sn_id = CAST($2 AS bigint) AND del_flag = '0') t",
            &[util::opt(tenant), util::opt(identity)],
        )
        .await?;
        let batch_id = item.get("batch_id").and_then(Value::as_i64);
        out.push(json!({
            "identity_id": identity.to_string(),
            "local_sn_id": identity.to_string(),
            "sn_code": sn.as_ref().and_then(|s| s.get("sn_code")).cloned().unwrap_or(Value::Null),
            "canonical_sn_code": sn.as_ref().and_then(|s| s.get("sn_code")).cloned().unwrap_or(Value::Null),
            "material_id": sn.as_ref().and_then(|s| s.get("material_id")).map(|v| json!(v.to_string())).unwrap_or(Value::Null),
            "batch_id": batch_id.map(|v| v.to_string()),
            "batch_code": if batch_id.is_some() { sn.as_ref().and_then(|s| s.get("batch_code")).cloned().unwrap_or(Value::Null) } else { Value::Null },
            "source_stock_id": item.get("source_stock_id").and_then(Value::as_i64).map(|v| v.to_string()),
            "target_location_id": item.get("target_location_id").and_then(Value::as_i64).map(|v| v.to_string()),
            "original_tx_id": item.get("original_tx_id").and_then(Value::as_i64).map(|v| v.to_string()),
        }));
    }
    Ok(out)
}

/// 收货单正式实物明细视图（对应原版 `WmSerialBusinessStore.Detail`）。
async fn detail_view(
    conn: &mut PgConnection,
    tenant: &str,
    receive_id: i64,
    material: &Value,
    loc: Locale,
) -> Result<Value, ApiError> {
    let receive = require_receive(conn, tenant, receive_id, loc).await?;
    let _ = load_material(conn, tenant, receive.get("material_id").and_then(Value::as_i64).unwrap_or(0), false, loc, "wm.sc_receive_material_missing").await?;
    let source_hash = receive_source_hash(&receive, tenant);
    let group = latest_group(conn, tenant, receive_id, false).await?;
    let revision = match &group {
        Some(g) => {
            let dv = g.get("detail_version").and_then(Value::as_i64).unwrap_or(1);
            if g.get("status").and_then(Value::as_str) == Some("POSTED") { dv + 1 } else { dv }
        }
        None => 1,
    };
    let draft = draft_items(conn, tenant, receive_id).await?;
    let previous = match &group {
        Some(g) => group_items(conn, tenant, g.get("posting_group_id").and_then(Value::as_i64).unwrap_or(0)).await?,
        None => Vec::new(),
    };
    let has_draft = !draft.is_empty();
    let current: Vec<Value> = if has_draft { draft } else { previous.clone() };
    let selection_status = if has_draft {
        "DRAFT".to_string()
    } else {
        match &group {
            None => "EMPTY".to_string(),
            Some(g) => g.get("status").and_then(Value::as_str).unwrap_or("PREPARED").to_string(),
        }
    };
    let policy = json!({
        "batch_managed": material.get("is_batch_manage").and_then(Value::as_i64).unwrap_or(0) == 1,
        "serial_managed": material.get("is_serial_manage").and_then(Value::as_i64).unwrap_or(0) == 1,
        "allow_mixed_lot": true,
        "version": material.get("tracking_version").and_then(Value::as_i64).unwrap_or(1).to_string(),
        "stage": material.get("tracking_stage").and_then(Value::as_str).unwrap_or("AUDIT"),
    });
    let submission = match &group {
        Some(g) if g.get("status").and_then(Value::as_str) == Some("POSTED") => json!({
            "submission_state": "SERVER_COMMITTED",
            "command_id": g.get("command_id"),
            "posting_group_ids": [g.get("posting_group_id").map(|v| v.to_string())],
            "submission_warnings": [],
        }),
        _ => json!({}),
    };
    Ok(json!({
        "detail_version": source_hash,
        "detail_revision": revision.to_string(),
        "policy": policy,
        "sn_items": display_items(conn, tenant, &current).await?,
        "selection_status": selection_status,
        "previous_sn_items": Vec::<Value>::new(),
        "submission_snapshot": submission,
    }))
}

/// 解析原委外订单/收货单可收货的正式、未入库序列身份。
async fn resolve_receive_serial(
    conn: &mut PgConnection,
    tenant: &str,
    receive: &Value,
    material_id: i64,
    sn_code: Option<&str>,
    identity_id: Option<i64>,
    loc: Locale,
) -> Result<Value, ApiError> {
    let receive_id = receive.get("receive_id").and_then(Value::as_i64).unwrap_or(0);
    let subcontract_id = receive.get("subcontract_id").and_then(Value::as_i64).unwrap_or(0);
    let links = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT d.disposition_id, d.action \
         FROM wm_subcontract_disposition_receipt l \
         JOIN wm_subcontract_disposition d ON d.tenant_id = l.tenant_id AND d.disposition_id = l.disposition_id \
         WHERE l.tenant_id = $1 AND l.receive_id = CAST($2 AS bigint) FOR UPDATE OF d) t",
        &[util::opt(tenant), util::opt(receive_id)],
    )
    .await?;
    let link = links.first();
    let disposition_id = link.and_then(|l| l.get("disposition_id").and_then(Value::as_i64));
    let link_action = link.and_then(|l| l.get("action").and_then(Value::as_str)).unwrap_or("");
    let returned = link_action == "REWORK" || link_action == "REINSPECT";
    let matches = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT sn_id, sn_code, batch_id, source_doc_type, source_doc_id FROM wm_sn \
         WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) \
           AND ((CAST($3 AS bigint) IS NOT NULL AND sn_id = CAST($3 AS bigint)) \
             OR (CAST($4 AS text) IS NOT NULL AND sn_code = $4)) \
           AND status IN ('REGISTERED', 'CREATED') AND stock_id IS NULL AND del_flag = '0' \
           AND ((source_doc_type IN ('SUBCONTRACT', 'PRD_SUBCONTRACT_ORDER') AND source_doc_id = CAST($5 AS bigint)) \
             OR (source_doc_type = 'WM_SUBCONTRACT_RECEIVE' AND (source_doc_id = CAST($6 AS bigint) \
               OR (CAST($7 AS boolean) AND source_doc_id = CAST($6 AS bigint))))) \
         FOR UPDATE) t",
        &[
            util::opt(tenant),
            util::opt(material_id),
            identity_id.map(|v| v.to_string()),
            sn_code.map(str::to_string),
            util::opt(subcontract_id),
            util::opt(receive_id),
            Some(if returned { "true" } else { "false" }.to_string()),
        ],
    )
    .await?;
    if matches.len() != 1 {
        return Err(util::conflict(loc, "wm.sc_serial_not_found"));
    }
    let serial = &matches[0];
    let sn_id = serial.get("sn_id").and_then(Value::as_i64).unwrap_or(0);
    if returned {
        if let Some(did) = disposition_id {
            let in_scope = util::scalar(
                conn,
                "SELECT COUNT(*)::text FROM wm_subcontract_disposition_sn \
                 WHERE tenant_id = $1 AND disposition_id = CAST($2 AS bigint) AND identity_id = CAST($3 AS bigint)",
                &[util::opt(tenant), util::opt(did), util::opt(sn_id)],
            )
            .await?
            .unwrap_or_else(|| "0".to_string());
            if in_scope == "0" {
                return Err(util::conflict(loc, "wm.sc_serial_disposition_range"));
            }
        }
    }
    if link_action == "REPLACEMENT" {
        let same_receipt = serial.get("source_doc_type").and_then(Value::as_str) == Some("WM_SUBCONTRACT_RECEIVE")
            && serial.get("source_doc_id").and_then(Value::as_i64) == Some(receive_id);
        if !same_receipt {
            return Err(util::conflict(loc, "wm.sc_serial_replacement_label"));
        }
    }
    let claims = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM wm_document_sn d \
         JOIN wm_subcontract_receive r ON r.tenant_id = d.tenant_id AND r.receive_id = d.source_doc_id \
         LEFT JOIN wm_subcontract_disposition_sn x ON x.tenant_id = d.tenant_id \
           AND x.original_receive_id = d.source_doc_id AND x.identity_id = d.identity_id \
         LEFT JOIN wm_subcontract_disposition_receipt sibling ON sibling.tenant_id = d.tenant_id \
           AND sibling.receive_id = d.source_doc_id \
         WHERE d.tenant_id = $1 AND d.identity_id = CAST($2 AS bigint) \
           AND d.source_doc_type = 'WM_SUBCONTRACT_RECEIVE' AND d.source_doc_id <> CAST($3 AS bigint) \
           AND r.del_flag = '0' \
           AND (CAST($4 AS boolean) = FALSE OR x.identity_id IS NULL OR r.status = 'POSTED' \
             OR sibling.disposition_id = CAST($5 AS bigint))",
        &[
            util::opt(tenant),
            util::opt(sn_id),
            util::opt(receive_id),
            Some(if returned { "true" } else { "false" }.to_string()),
            disposition_id.map(|v| v.to_string()),
        ],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    if claims != "0" {
        return Err(util::conflict(loc, "wm.sc_serial_claimed"));
    }
    Ok(json!({
        "identity_id": sn_id,
        "sn_code": serial.get("sn_code"),
        "batch_id": serial.get("batch_id"),
    }))
}

async fn require_serial_draft(
    conn: &mut PgConnection,
    tenant: &str,
    order: &Value,
    receive: &Value,
    loc: Locale,
) -> Result<Value, ApiError> {
    let receive_id = receive.get("receive_id").and_then(Value::as_i64).unwrap_or(0);
    if receive.get("status").and_then(Value::as_str) != Some("DRAFT") {
        return Err(util::bad(loc, "wm.sc_serial_only_draft"));
    }
    let records = disposition_records(conn, tenant, receive_id, true).await?;
    if !records.is_empty() {
        return Err(util::bad(loc, "wm.sc_serial_only_draft"));
    }
    let qty = micro_of(receive.get("received_qty"));
    validate_receivable(order, qty, loc).await?;
    validate_source(order, receive, loc).await?;
    let material_id = receive.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let material = material_for_receive(conn, tenant, material_id, true, loc).await?;
    let has_warehouse = receive.get("target_warehouse_id").map(|v| !v.is_null()).unwrap_or(false);
    if !strict_serial(&material) || !has_warehouse {
        return Err(util::bad(loc, "wm.sc_serial_strict_required"));
    }
    Ok(material)
}

pub async fn sc_receive_serials_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ScQuery>,
    Path(receive_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, RECEIVE_WRITE_PERMS, loc).await?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    if let Some(sn_code) = q.sn_code.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
        if sn_code.chars().count() > 128 {
            return Err(util::bad(loc, "wm.sc_serial_scan_invalid"));
        }
        let observed = require_receive(conn, &auth.tenant_id, receive_id, loc).await?;
        let subcontract_id = observed.get("subcontract_id").and_then(Value::as_i64).unwrap_or(0);
        let order = lock_order(conn, &auth.tenant_id, subcontract_id, loc).await?;
        let receive = lock_receive(conn, &auth.tenant_id, receive_id, loc).await?;
        let material = require_serial_draft(conn, &auth.tenant_id, &order, &receive, loc).await?;
        let material_id = receive.get("material_id").and_then(Value::as_i64).unwrap_or(0);
        let serial = resolve_receive_serial(conn, &auth.tenant_id, &receive, material_id, Some(sn_code), None, loc).await?;
        let _ = material;
        tx.commit().await?;
        return Ok(Json(ApiEnvelope::ok(serial)));
    }
    let observed = require_receive(conn, &auth.tenant_id, receive_id, loc).await?;
    let subcontract_id = observed.get("subcontract_id").and_then(Value::as_i64).unwrap_or(0);
    let _order = lock_order(conn, &auth.tenant_id, subcontract_id, loc).await?;
    let _receive = lock_receive(conn, &auth.tenant_id, receive_id, loc).await?;
    let material_id = observed.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let material = material_for_receive(conn, &auth.tenant_id, material_id, false, loc).await?;
    let view = detail_view(conn, &auth.tenant_id, receive_id, &material, loc).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(view)))
}

pub async fn sc_receive_serials_put(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ScQuery>,
    Path(receive_id): Path<i64>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, RECEIVE_WRITE_PERMS, loc).await?;
    let receive_no = {
        let mut conn = state.pool.acquire().await?;
        let row = require_receive(&mut conn, &auth.tenant_id, receive_id, loc).await?;
        row.get("receive_no").and_then(Value::as_str).unwrap_or("").to_string()
    };
    let receipt = format!("委外收货单 {receive_no}");
    let identity_ids = raw_ids(&body, "identityIds", "identity_ids").unwrap_or_default();
    if identity_ids.is_empty() {
        return Err(util::bad_msg(loc, "wm.sc_serial_items_empty", &receipt));
    }
    if identity_ids.iter().any(|id| *id <= 0) {
        return Err(util::bad_msg(loc, "wm.sc_serial_items_invalid", &receipt));
    }
    let unique: HashSet<i64> = identity_ids.iter().copied().collect();
    if unique.len() != identity_ids.len() {
        return Err(util::bad_msg(loc, "wm.sc_serial_items_duplicate", &receipt));
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let observed = require_receive(conn, &auth.tenant_id, receive_id, loc).await?;
    let subcontract_id = observed.get("subcontract_id").and_then(Value::as_i64).unwrap_or(0);
    let order = lock_order(conn, &auth.tenant_id, subcontract_id, loc).await?;
    let receive = lock_receive(conn, &auth.tenant_id, receive_id, loc).await?;
    let material = require_serial_draft(conn, &auth.tenant_id, &order, &receive, loc).await?;
    let qty = micro_of(receive.get("received_qty"));
    if qty != (identity_ids.len() as i128) * 1_000_000 {
        return Err(util::bad_msg(
            loc,
            "wm.sc_serial_count_mismatch",
            &format!("{} {} {}", receipt, trim_qty(qty), identity_ids.len()),
        ));
    }
    let saved = subcontract_receipt_items(conn, &auth.tenant_id, receive_id, loc).await?;
    if !saved.is_empty() {
        let mut previously: Vec<i64> = saved.iter().filter_map(|i| i.get("identity_id").and_then(Value::as_i64)).collect();
        previously.sort();
        let mut requested = identity_ids.clone();
        requested.sort();
        if previously != requested {
            return Err(util::bad(loc, "wm.sc_serial_frozen_locked"));
        }
        freeze_receive_items(conn, &auth.tenant_id, &receive, &material, &saved, loc).await?;
    } else {
        let material_id = receive.get("material_id").and_then(Value::as_i64).unwrap_or(0);
        let batch_id = if material.get("is_batch_manage").and_then(Value::as_i64).unwrap_or(0) == 1 {
            Some(reserve_serial_batch(conn, &auth.tenant_id, auth.user_id, &receive, &material, loc).await?)
        } else {
            None
        };
        let mut items = Vec::with_capacity(identity_ids.len());
        let mut sorted_ids = identity_ids.clone();
        sorted_ids.sort();
        for identity in sorted_ids {
            let serial = resolve_receive_serial(conn, &auth.tenant_id, &receive, material_id, None, Some(identity), loc).await?;
            let existing_batch = serial.get("batch_id").and_then(Value::as_i64);
            if let (Some(existing), Some(want)) = (existing_batch, batch_id) {
                if existing != want {
                    return Err(util::bad(loc, "wm.sc_serial_batch_conflict"));
                }
            }
            items.push(json!({
                "identity_id": identity,
                "source_stock_id": null,
                "target_location_id": receive.get("target_location_id"),
                "original_tx_id": null,
                "batch_id": batch_id,
            }));
        }
        freeze_receive_items(conn, &auth.tenant_id, &receive, &material, &items, loc).await?;
    }
    if needs_inspection(&receive, &material) {
        let _ = ensure_iqc_inner(conn, &auth.tenant_id, auth.user_id, receive_id, loc).await?;
    }
    let view = detail_view(conn, &auth.tenant_id, receive_id, &material, loc).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(view)))
}

/// 为严格单件收货草稿预留锁定批次（`SUBCONTRACT-RECEIVE-SN:{receiveId}`）。
async fn reserve_serial_batch(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    receive: &Value,
    material: &Value,
    loc: Locale,
) -> Result<i64, ApiError> {
    let receive_id = receive.get("receive_id").and_then(Value::as_i64).unwrap_or(0);
    let warehouse_id = receive.get("target_warehouse_id").and_then(Value::as_i64).unwrap_or(0);
    if warehouse_id <= 0 {
        return Err(util::bad(loc, "wm.sc_serial_strict_required"));
    }
    let command_id = format!("SUBCONTRACT-RECEIVE-SN:{receive_id}");
    let material_id = receive.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let qty = micro_of(receive.get("received_qty"));
    let vendor_batch_code = receive.get("vendor_batch_code").and_then(Value::as_str).map(str::to_string);
    let fingerprint = fp(&[
        Some(material_id.to_string()),
        Some(receive.get("vendor_id").and_then(Value::as_i64).map(|v| v.to_string()).unwrap_or_default()),
        vendor_batch_code.clone(),
        Some(warehouse_id.to_string()),
        Some("SUBCONTRACT_RECEIVE".to_string()),
        Some(receive_id.to_string()),
        Some(receive.get("receive_no").and_then(Value::as_str).unwrap_or("").to_string()),
        None,
        None,
        Some(trim_qty(qty)),
    ]);
    // 锁定登记回执
    let mut receipt = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT fingerprint, batch_id FROM wm_batch_number_receipt \
         WHERE tenant_id = $1 AND command_id = $2 FOR UPDATE) t",
        &[util::opt(tenant), Some(command_id.clone())],
    )
    .await?;
    if receipt.is_none() {
        util::exec(
            conn,
            "INSERT INTO wm_batch_number_receipt (tenant_id, command_id, fingerprint) VALUES ($1, $2, $3) \
             ON CONFLICT (tenant_id, command_id) DO NOTHING",
            &[util::opt(tenant), Some(command_id.clone()), Some(fingerprint.clone())],
        )
        .await?;
        receipt = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT fingerprint, batch_id FROM wm_batch_number_receipt \
             WHERE tenant_id = $1 AND command_id = $2 FOR UPDATE) t",
            &[util::opt(tenant), Some(command_id.clone())],
        )
        .await?;
    }
    let receipt = receipt.ok_or_else(|| util::bad(loc, "wm.sc_batch_missing"))?;
    let stored_fp = receipt.get("fingerprint").and_then(Value::as_str).unwrap_or("").trim_end().to_string();
    if stored_fp != fingerprint {
        return Err(util::conflict(loc, "wm.sc_batch_receipt_conflict"));
    }
    if let Some(batch_id) = receipt.get("batch_id").and_then(Value::as_i64) {
        return Ok(batch_id);
    }
    // 解析批次发号规则并分配编码
    let rule = wm_batch::resolve_rule(conn, tenant, material, Some("SUBCONTRACT_RECEIVE"), Some(receive_id), None, loc).await?;
    let (_today, y, m, d) = wm_batch::today_parts(conn, loc).await?;
    let batch_code = wm_batch::allocate_code(conn, tenant, &rule, y, m, d, loc).await?;
    let batch_id = util::next_id(conn, "wm_batch", "batch_id").await?;
    let warehouse = if warehouse_id > 0 {
        warehouse_info(conn, tenant, warehouse_id, loc).await.ok()
    } else {
        None
    };
    util::exec(
        conn,
        "INSERT INTO wm_batch \
         (batch_id, tenant_id, batch_code, material_id, material_code, material_name, material_spec, vendor_id, \
          vendor_code, vendor_name, vendor_batch_code, warehouse_id, warehouse_code, warehouse_name, production_date, \
          expiry_date, quantity, received_qty, issued_qty, status, source_doc_type, source_doc_id, source_doc_no, \
          rule_id, rule_version, del_flag, create_by, create_time, update_time) \
         VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, $6, $7, CAST($8 AS bigint), \
          $9, $10, $11, CAST($12 AS bigint), $13, $14, NULL, \
          NULL, CAST($15 AS numeric), 0, 0, 'LOCKED', 'SUBCONTRACT_RECEIVE', CAST($16 AS bigint), $17, \
          CAST($18 AS bigint), CAST($19 AS bigint), '0', CAST($20 AS bigint), now(), now())",
        &[
            util::opt(batch_id),
            util::opt(tenant),
            util::opt(&batch_code),
            util::opt(material_id),
            material.get("material_code").and_then(Value::as_str).map(str::to_string),
            material.get("material_name").and_then(Value::as_str).map(str::to_string),
            material.get("material_spec").and_then(Value::as_str).map(str::to_string),
            receive.get("vendor_id").and_then(Value::as_i64).map(util::opt).unwrap_or(None),
            receive.get("vendor_code").and_then(Value::as_str).map(str::to_string),
            receive.get("vendor_name").and_then(Value::as_str).map(str::to_string),
            vendor_batch_code,
            util::opt(warehouse_id),
            warehouse.as_ref().and_then(|w| w.get("warehouse_code")).and_then(Value::as_str).map(str::to_string),
            warehouse.as_ref().and_then(|w| w.get("warehouse_name")).and_then(Value::as_str).map(str::to_string),
            Some(trim_qty(qty)),
            util::opt(receive_id),
            receive.get("receive_no").and_then(Value::as_str).map(str::to_string),
            rule.id().map(|v| v.to_string()),
            Some(rule.version().to_string()),
            util::opt(user_id),
        ],
    )
    .await?;
    let completed = util::exec(
        conn,
        "UPDATE wm_batch_number_receipt SET batch_id = CAST($1 AS bigint) \
         WHERE tenant_id = $2 AND command_id = $3 AND batch_id IS NULL",
        &[util::opt(batch_id), util::opt(tenant), Some(command_id)],
    )
    .await?;
    if completed != 1 {
        return Err(util::bad(loc, "wm.sc_batch_missing"));
    }
    Ok(batch_id)
}

/// 创建委外收货正式批次（非逐件路径），使用当前物料批次发号规则。
#[allow(clippy::too_many_arguments)]
async fn create_receive_batch(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    receive: &Value,
    material: &Value,
    warehouse: &Value,
    quantity: i128,
    qualified_iqc_id: Option<i64>,
    loc: Locale,
) -> Result<Value, ApiError> {
    let receive_id = receive.get("receive_id").and_then(Value::as_i64).unwrap_or(0);
    let material_id = receive.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let command_id = format!("SUBCONTRACT-RECEIVE:{receive_id}:{material_id}");
    let warehouse_id = receive.get("target_warehouse_id").and_then(Value::as_i64).unwrap_or(0);
    let vendor_batch_code = receive.get("vendor_batch_code").and_then(Value::as_str).map(str::to_string);
    let fingerprint = fp(&[
        Some(material_id.to_string()),
        Some(receive.get("vendor_id").and_then(Value::as_i64).map(|v| v.to_string()).unwrap_or_default()),
        vendor_batch_code.clone(),
        Some(warehouse_id.to_string()),
        Some("SUBCONTRACT_RECEIVE".to_string()),
        Some(receive_id.to_string()),
        Some(receive.get("receive_no").and_then(Value::as_str).unwrap_or("").to_string()),
        None,
        None,
        Some(trim_qty(quantity)),
    ]);
    let mut receipt = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT fingerprint, batch_id FROM wm_batch_number_receipt \
         WHERE tenant_id = $1 AND command_id = $2 FOR UPDATE) t",
        &[util::opt(tenant), Some(command_id.clone())],
    )
    .await?;
    if receipt.is_none() {
        util::exec(
            conn,
            "INSERT INTO wm_batch_number_receipt (tenant_id, command_id, fingerprint) VALUES ($1, $2, $3) \
             ON CONFLICT (tenant_id, command_id) DO NOTHING",
            &[util::opt(tenant), Some(command_id.clone()), Some(fingerprint.clone())],
        )
        .await?;
        receipt = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT fingerprint, batch_id FROM wm_batch_number_receipt \
             WHERE tenant_id = $1 AND command_id = $2 FOR UPDATE) t",
            &[util::opt(tenant), Some(command_id.clone())],
        )
        .await?;
    }
    let receipt = receipt.ok_or_else(|| util::bad(loc, "wm.sc_batch_missing"))?;
    let stored_fp = receipt.get("fingerprint").and_then(Value::as_str).unwrap_or("").trim_end().to_string();
    if stored_fp != fingerprint {
        return Err(util::conflict(loc, "wm.sc_batch_receipt_conflict"));
    }
    if let Some(batch_id) = receipt.get("batch_id").and_then(Value::as_i64) {
        if let Some(row) = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT * FROM wm_batch WHERE tenant_id = $1 AND batch_id = CAST($2 AS bigint)) t",
            &[util::opt(tenant), util::opt(batch_id)],
        )
        .await?
        {
            if qualified_iqc_id.is_some() && row.get("qc_status").and_then(Value::as_str) != Some("QUALIFIED") {
                return Err(util::conflict(loc, "wm.sc_batch_receipt_conflict"));
            }
            return Ok(row);
        }
        return Err(util::conflict(loc, "wm.sc_batch_receipt_conflict"));
    }
    let rule = wm_batch::resolve_rule(conn, tenant, material, Some("SUBCONTRACT_RECEIVE"), Some(receive_id), None, loc).await?;
    let (_today, y, m, d) = wm_batch::today_parts(conn, loc).await?;
    let batch_code = wm_batch::allocate_code(conn, tenant, &rule, y, m, d, loc).await?;
    let batch_id = util::next_id(conn, "wm_batch", "batch_id").await?;
    let qc_status = if qualified_iqc_id.is_some() { Some("QUALIFIED".to_string()) } else { None };
    util::exec(
        conn,
        "INSERT INTO wm_batch \
         (batch_id, tenant_id, batch_code, material_id, material_code, material_name, material_spec, vendor_id, \
          vendor_code, vendor_name, vendor_batch_code, warehouse_id, warehouse_code, warehouse_name, production_date, \
          expiry_date, quantity, received_qty, issued_qty, status, qc_status, source_doc_type, source_doc_id, source_doc_no, \
          rule_id, rule_version, del_flag, create_by, create_time, update_time) \
         VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, $6, $7, CAST($8 AS bigint), \
          $9, $10, $11, CAST($12 AS bigint), $13, $14, CURRENT_DATE, \
          NULL, CAST($15 AS numeric), CAST($15 AS numeric), 0, 'ACTIVE', $16, 'SUBCONTRACT_RECEIVE', \
          CAST($17 AS bigint), $18, CAST($19 AS bigint), CAST($20 AS bigint), '0', CAST($21 AS bigint), now(), now())",
        &[
            util::opt(batch_id),
            util::opt(tenant),
            util::opt(&batch_code),
            util::opt(material_id),
            material.get("material_code").and_then(Value::as_str).map(str::to_string),
            material.get("material_name").and_then(Value::as_str).map(str::to_string),
            material.get("material_spec").and_then(Value::as_str).map(str::to_string),
            receive.get("vendor_id").and_then(Value::as_i64).map(util::opt).unwrap_or(None),
            receive.get("vendor_code").and_then(Value::as_str).map(str::to_string),
            receive.get("vendor_name").and_then(Value::as_str).map(str::to_string),
            vendor_batch_code,
            util::opt(warehouse_id),
            warehouse.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
            warehouse.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
            Some(qty_text(quantity)),
            qc_status,
            util::opt(receive_id),
            receive.get("receive_no").and_then(Value::as_str).map(str::to_string),
            rule.id().map(|v| v.to_string()),
            Some(rule.version().to_string()),
            util::opt(user_id),
        ],
    )
    .await?;
    let completed = util::exec(
        conn,
        "UPDATE wm_batch_number_receipt SET batch_id = CAST($1 AS bigint) \
         WHERE tenant_id = $2 AND command_id = $3 AND batch_id IS NULL",
        &[util::opt(batch_id), util::opt(tenant), Some(command_id)],
    )
    .await?;
    if completed != 1 {
        return Err(util::bad(loc, "wm.sc_batch_missing"));
    }
    util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM wm_batch WHERE tenant_id = $1 AND batch_id = CAST($2 AS bigint)) t",
        &[util::opt(tenant), util::opt(batch_id)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "wm.sc_batch_missing"))
}

/// 非逐件委外收货入库：建批次、精确库存行、原子加数量与 SUPPLIER 流水。
#[allow(clippy::too_many_arguments)]
async fn post_receive_batch(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    receive: &Value,
    material: &Value,
    qualified_iqc_id: Option<i64>,
    loc: Locale,
) -> Result<(), ApiError> {
    let receive_id = receive.get("receive_id").and_then(Value::as_i64).unwrap_or(0);
    let receive_no = receive.get("receive_no").and_then(Value::as_str).unwrap_or("").to_string();
    let qty = micro_of(receive.get("received_qty"));
    if qty <= 0 {
        return Err(util::bad(loc, "wm.sc_receive_qty_invalid"));
    }
    let warehouse_id = receive
        .get("target_warehouse_id")
        .and_then(Value::as_i64)
        .filter(|v| *v > 0)
        .ok_or_else(|| util::bad(loc, "wm.sc_receive_destination_invalid"))?;
    // 已过账守卫
    let posted = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM wm_material_stock_tx WHERE tenant_id = $1 \
         AND source_doc_type = 'WM_SUBCONTRACT_RECEIVE' AND source_doc_id = CAST($2 AS bigint) \
         AND COALESCE(del_flag, '0') = '0'",
        &[util::opt(tenant), util::opt(receive_id)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    if posted != "0" {
        return Ok(());
    }
    let warehouse = warehouse_info(conn, tenant, warehouse_id, loc).await?;
    let batch = create_receive_batch(conn, tenant, user_id, receive, material, &warehouse, qty, qualified_iqc_id, loc).await?;
    let batch_id = batch.get("batch_id").and_then(Value::as_i64).unwrap_or(0);
    let batch_code = batch.get("batch_code").and_then(Value::as_str).unwrap_or("").to_string();
    let material_id = receive.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let location_id = receive.get("target_location_id").and_then(Value::as_i64);
    // 库位与库区信息
    let mut location: Option<Value> = None;
    if let Some(lid) = location_id {
        location = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT l.location_id, l.location_code, l.location_name, l.area_id, \
             a.area_code, a.area_name FROM wm_storage_location l \
             LEFT JOIN wm_storage_area a ON a.tenant_id = l.tenant_id AND a.area_id = l.area_id AND a.del_flag = '0' \
             WHERE l.tenant_id = $1 AND l.location_id = CAST($2 AS bigint) AND l.del_flag = '0') t",
            &[util::opt(tenant), util::opt(lid)],
        )
        .await?;
    }
    // 精确查找或新建库存行
    let existing = util::one(
        conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {STOCK_COLS} FROM wm_material_stock s \
             WHERE s.tenant_id = $1 AND s.material_id = CAST($2 AS bigint) AND s.warehouse_id = CAST($3 AS bigint) \
               AND COALESCE(s.location_id, 0) = COALESCE(CAST($4 AS bigint), 0) \
               AND COALESCE(s.batch_id, 0) = CAST($5 AS bigint) AND COALESCE(s.frozen_flag, 0) = 0 \
               AND s.sn_id IS NULL AND s.del_flag = '0' LIMIT 1 FOR UPDATE) t"
        ),
        &[
            util::opt(tenant),
            util::opt(material_id),
            util::opt(warehouse_id),
            location_id.map(|v| v.to_string()),
            util::opt(batch_id),
        ],
    )
    .await?;
    let stock = match existing {
        Some(stock) => stock,
        None => {
            let stock_id = util::next_id(conn, "wm_material_stock", "stock_id").await?;
            util::exec(
                conn,
                "INSERT INTO wm_material_stock \
                 (stock_id, tenant_id, category_id, material_id, material_code, material_name, material_spec, \
                  base_uom_id, base_uom_name, batch_id, batch_code, warehouse_id, warehouse_code, warehouse_name, \
                  area_id, area_code, area_name, location_id, location_code, location_name, stock_quantity, \
                  reserved_quantity, unit_cost, total_cost, frozen_flag, version, tracking_version, production_date, \
                  recpt_date, del_flag, create_by, create_time, update_time) \
                 VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), $5, $6, $7, \
                  $8, $9, CAST($10 AS bigint), $11, CAST($12 AS bigint), $13, $14, \
                  CAST($15 AS bigint), $16, $17, CAST($18 AS bigint), $19, $20, 0, \
                  0, 0, 0, 0, 0, 1, now(), \
                  now(), '0', CAST($21 AS bigint), now(), now())",
                &[
                    util::opt(stock_id),
                    util::opt(tenant),
                    material.get("category_id").and_then(Value::as_i64).map(util::opt).unwrap_or(None),
                    util::opt(material_id),
                    material.get("material_code").and_then(Value::as_str).map(str::to_string),
                    material.get("material_name").and_then(Value::as_str).map(str::to_string),
                    material.get("material_spec").and_then(Value::as_str).map(str::to_string),
                    material.get("base_uom_id").and_then(Value::as_str).map(str::to_string),
                    material.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
                    util::opt(batch_id),
                    Some(batch_code.clone()),
                    util::opt(warehouse_id),
                    warehouse.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
                    warehouse.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
                    location.as_ref().and_then(|l| l.get("area_id")).and_then(Value::as_i64).map(util::opt).unwrap_or(None),
                    location.as_ref().and_then(|l| l.get("area_code")).and_then(Value::as_str).map(str::to_string),
                    location.as_ref().and_then(|l| l.get("area_name")).and_then(Value::as_str).map(str::to_string),
                    location_id.map(util::opt).unwrap_or(None),
                    location.as_ref().and_then(|l| l.get("location_code")).and_then(Value::as_str).map(str::to_string),
                    location.as_ref().and_then(|l| l.get("location_name")).and_then(Value::as_str).map(str::to_string),
                    util::opt(user_id),
                ],
            )
            .await?;
            util::one(
                conn,
                &format!(
                    "SELECT row_to_json(t)::text FROM (SELECT {STOCK_COLS} FROM wm_material_stock s \
                     WHERE s.tenant_id = $1 AND s.stock_id = CAST($2 AS bigint) AND s.del_flag = '0' FOR UPDATE) t"
                ),
                &[util::opt(tenant), util::opt(stock_id)],
            )
            .await?
            .ok_or_else(|| util::bad(loc, "wm.sc_receive_insert_failed"))?
        }
    };
    let stock_id = stock.get("stock_id").and_then(Value::as_i64).unwrap_or(0);
    let before_qty = micro_of(stock.get("stock_quantity"));
    let before_total = micro_of(stock.get("total_cost"));
    let unit_cost = material
        .get("standard_cost")
        .and_then(Value::as_str)
        .and_then(|v| util::parse_scaled(v.trim(), 6))
        .unwrap_or(0)
        .max(0);
    let amount = (qty * unit_cost + 500_000) / 1_000_000;
    let after_qty = before_qty + qty;
    let after_total = before_total + amount;
    let new_unit = if after_qty > 0 {
        (after_total * 1_000_000 + after_qty / 2) / after_qty
    } else {
        0
    };
    let version = stock.get("version").and_then(Value::as_i64).unwrap_or(0);
    let updated = util::exec(
        conn,
        "UPDATE wm_material_stock SET stock_quantity = CAST($2 AS numeric), total_cost = CAST($3 AS numeric), \
         unit_cost = CAST($4 AS numeric), recpt_date = now(), version = COALESCE(version, 0) + 1, update_time = now() \
         WHERE stock_id = CAST($1 AS bigint) AND tenant_id = $5 AND del_flag = '0' \
           AND COALESCE(version, 0) = CAST($6 AS integer) AND COALESCE(frozen_flag, 0) = 0",
        &[
            util::opt(stock_id),
            util::opt(qty_text(after_qty)),
            util::opt(qty_text(after_total)),
            util::opt(qty_text(new_unit)),
            util::opt(tenant),
            util::opt(version),
        ],
    )
    .await?;
    if updated != 1 {
        return Err(util::conflict(loc, "wm.sc_issue_stock_conflict"));
    }
    let refreshed = util::one(
        conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {STOCK_COLS} FROM wm_material_stock s \
             WHERE s.tenant_id = $1 AND s.stock_id = CAST($2 AS bigint)) t"
        ),
        &[util::opt(tenant), util::opt(stock_id)],
    )
    .await?
    .unwrap_or(stock);
    let subcontract_no = receive.get("subcontract_no").and_then(Value::as_str).unwrap_or("");
    let remark = format!("委外收货入库-{}-{}", subcontract_no, receive_no);
    insert_journal_tx(
        conn,
        tenant,
        user_id,
        &refreshed,
        &JournalTx {
            tx_type: "SUBCONTRACT_RECEIVE",
            flag: 1,
            qty,
            before: before_qty,
            after: after_qty,
            unit_cost,
            amount,
            doc_type: "WM_SUBCONTRACT_RECEIVE",
            doc_id: receive_id,
            doc_code: &receive_no,
            line_id: 0,
        },
    )
    .await?;
    let _ = remark;
    Ok(())
}

/// 严格单件委外收货逐件入库：校验冻结选择并按 SN 建库存行、写流水、更新正式身份。
async fn post_receive_serial(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    receive: &Value,
    material: &Value,
    loc: Locale,
) -> Result<bool, ApiError> {
    if material.get("is_serial_manage").and_then(Value::as_i64).unwrap_or(0) != 1
        || material.get("tracking_stage").and_then(Value::as_str) == Some("AUDIT")
    {
        return Ok(false);
    }
    let receive_id = receive.get("receive_id").and_then(Value::as_i64).unwrap_or(0);
    let receive_no = receive.get("receive_no").and_then(Value::as_str).unwrap_or("").to_string();
    let material_id = receive.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let qty = micro_of(receive.get("received_qty"));
    let group = latest_group(conn, tenant, receive_id, true)
        .await?
        .ok_or_else(|| util::bad(loc, "wm.sc_serial_freeze_required"))?;
    let group_id = group.get("posting_group_id").and_then(Value::as_i64).unwrap_or(0);
    let items = group_items(conn, tenant, group_id).await?;
    if qty % 1_000_000 != 0 || items.len() as i128 != qty / 1_000_000 || items.is_empty() {
        return Err(util::bad(loc, "wm.sc_serial_posting_mismatch"));
    }
    let hash = selection_hash_items(&items);
    let stored_hash = group.get("content_hash").and_then(Value::as_str).unwrap_or("").trim_end().to_string();
    if hash != stored_hash {
        return Err(util::bad(loc, "wm.sc_serial_posting_mismatch"));
    }
    let policy_version = material.get("tracking_version").and_then(Value::as_i64).unwrap_or(1);
    let group_policy = group.get("policy_version").and_then(Value::as_i64).unwrap_or(0);
    if group_policy > 0 && group_policy != policy_version {
        return Err(util::bad(loc, "wm.sc_serial_policy_changed"));
    }
    let status = group.get("status").and_then(Value::as_str).unwrap_or("");
    if status == "POSTED" {
        return Ok(true);
    }
    if status != "PREPARED" {
        return Err(util::bad(loc, "wm.sc_serial_posting_mismatch"));
    }
    let expected_fp = fp(&[
        Some("2".to_string()),
        Some(policy_version.to_string()),
        Some("WM_SUBCONTRACT_RECEIVE".to_string()),
        Some(receive_id.to_string()),
        Some("0".to_string()),
        Some("SUBCONTRACT_RECEIVE".to_string()),
        Some(material_id.to_string()),
        Some(trim_qty(qty)),
        Some("1".to_string()),
        Some(hash.clone()),
    ]);
    let stored_fp = group.get("fingerprint").and_then(Value::as_str).unwrap_or("").trim_end().to_string();
    if stored_fp != expected_fp {
        return Err(util::bad(loc, "wm.sc_serial_posting_mismatch"));
    }
    let stock_cost = material
        .get("standard_cost")
        .and_then(Value::as_str)
        .and_then(|v| util::parse_scaled(v.trim(), 6))
        .unwrap_or(0)
        .max(0);
    let warehouse_id = receive.get("target_warehouse_id").and_then(Value::as_i64).unwrap_or(0);
    let warehouse = warehouse_info(conn, tenant, warehouse_id, loc).await?;
    let default_location = receive.get("target_location_id").and_then(Value::as_i64);
    let is_batch = material.get("is_batch_manage").and_then(Value::as_i64).unwrap_or(0) == 1;
    let mut sorted = items.clone();
    sorted.sort_by_key(|i| i.get("identity_id").and_then(Value::as_i64).unwrap_or(0));
    for item in &sorted {
        let identity_id = item.get("identity_id").and_then(Value::as_i64).unwrap_or(0);
        let sn = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT sn_id, sn_code, material_id, batch_id, status, stock_id \
             FROM wm_sn WHERE tenant_id = $1 AND sn_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
            &[util::opt(tenant), util::opt(identity_id)],
        )
        .await?
        .ok_or_else(|| util::conflict(loc, "wm.sc_serial_not_found"))?;
        if sn.get("material_id").and_then(Value::as_i64) != Some(material_id) {
            return Err(util::bad(loc, "wm.sc_serial_identity_mismatch"));
        }
        let sn_status = sn.get("status").and_then(Value::as_str).unwrap_or("");
        if !matches!(sn_status, "REGISTERED" | "CREATED" | "IN_PRODUCTION" | "PRODUCTION") {
            return Err(util::conflict(loc, "wm.sc_serial_status_invalid"));
        }
        let positive = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM wm_material_stock WHERE tenant_id = $1 AND sn_id = CAST($2 AS bigint) \
             AND del_flag = '0' AND stock_quantity > 0",
            &[util::opt(tenant), util::opt(identity_id)],
        )
        .await?
        .unwrap_or_else(|| "0".to_string());
        if positive != "0" {
            return Err(util::conflict(loc, "wm.sc_serial_stock_duplicate"));
        }
        let batch_id = item.get("batch_id").and_then(Value::as_i64);
        if is_batch && batch_id.is_none() {
            return Err(util::bad(loc, "wm.sc_serial_batch_required"));
        }
        let mut batch_code: Option<String> = None;
        if let Some(bid) = batch_id {
            let batch = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT batch_id, batch_code, expiry_date::text AS expiry_date \
                 FROM wm_batch WHERE tenant_id = $1 AND batch_id = CAST($2 AS bigint) AND material_id = CAST($3 AS bigint) \
                   AND del_flag = '0' FOR UPDATE) t",
                &[util::opt(tenant), util::opt(bid), util::opt(material_id)],
            )
            .await?
            .ok_or_else(|| util::bad(loc, "wm.sc_serial_batch_conflict"))?;
            batch_code = batch.get("batch_code").and_then(Value::as_str).map(str::to_string);
        }
        let location_id = item.get("target_location_id").and_then(Value::as_i64).or(default_location);
        let mut location: Option<Value> = None;
        if let Some(lid) = location_id {
            location = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT l.location_id, l.location_code, l.location_name, l.area_id, \
                 a.area_code, a.area_name FROM wm_storage_location l \
                 LEFT JOIN wm_storage_area a ON a.tenant_id = l.tenant_id AND a.area_id = l.area_id AND a.del_flag = '0' \
                 WHERE l.tenant_id = $1 AND l.location_id = CAST($2 AS bigint) AND l.del_flag = '0') t",
                &[util::opt(tenant), util::opt(lid)],
            )
            .await?;
        }
        let stock_id = util::next_id(conn, "wm_material_stock", "stock_id").await?;
        util::exec(
            conn,
            "INSERT INTO wm_material_stock \
             (stock_id, tenant_id, category_id, material_id, material_code, material_name, material_spec, base_uom_id, \
              base_uom_name, batch_id, batch_code, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, \
              area_name, location_id, location_code, location_name, stock_quantity, reserved_quantity, unit_cost, \
              total_cost, frozen_flag, version, tracking_version, sn_id, sn_code, active_sn_id, recpt_date, \
              del_flag, create_by, create_time, update_time) \
             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), $5, $6, $7, $8, \
              $9, CAST($10 AS bigint), $11, CAST($12 AS bigint), $13, $14, CAST($15 AS bigint), $16, \
              $17, CAST($18 AS bigint), $19, $20, 1, 0, CAST($21 AS numeric), \
              CAST($21 AS numeric), 0, 0, 2, CAST($22 AS bigint), $23, CAST($22 AS bigint), now(), \
              '0', CAST($24 AS bigint), now(), now())",
            &[
                util::opt(stock_id),
                util::opt(tenant),
                material.get("category_id").and_then(Value::as_i64).map(util::opt).unwrap_or(None),
                util::opt(material_id),
                material.get("material_code").and_then(Value::as_str).map(str::to_string),
                material.get("material_name").and_then(Value::as_str).map(str::to_string),
                material.get("material_spec").and_then(Value::as_str).map(str::to_string),
                material.get("base_uom_id").and_then(Value::as_str).map(str::to_string),
                material.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
                batch_id.map(|v| v.to_string()),
                batch_code.clone(),
                util::opt(warehouse_id),
                warehouse.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
                warehouse.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
                location.as_ref().and_then(|l| l.get("area_id")).and_then(Value::as_i64).map(util::opt).unwrap_or(None),
                location.as_ref().and_then(|l| l.get("area_code")).and_then(Value::as_str).map(str::to_string),
                location.as_ref().and_then(|l| l.get("area_name")).and_then(Value::as_str).map(str::to_string),
                location_id.map(util::opt).unwrap_or(None),
                location.as_ref().and_then(|l| l.get("location_code")).and_then(Value::as_str).map(str::to_string),
                location.as_ref().and_then(|l| l.get("location_name")).and_then(Value::as_str).map(str::to_string),
                Some(qty_text(stock_cost)),
                util::opt(identity_id),
                sn.get("sn_code").and_then(Value::as_str).map(str::to_string),
                util::opt(user_id),
            ],
        )
        .await?;
        util::exec(
            conn,
            "UPDATE wm_sn SET status = 'IN_STOCK', stock_id = CAST($3 AS bigint), warehouse_id = CAST($4 AS bigint), \
             warehouse_code = $5, warehouse_name = $6, location_id = CAST($7 AS bigint), location_code = $8, \
             batch_id = COALESCE(batch_id, CAST($9 AS bigint)), \
             batch_code = COALESCE(batch_code, $10), identity_version = COALESCE(identity_version, 0) + 1, \
             update_by = CAST($11 AS bigint), update_time = now() \
             WHERE tenant_id = $1 AND sn_id = CAST($2 AS bigint)",
            &[
                util::opt(tenant),
                util::opt(identity_id),
                util::opt(stock_id),
                util::opt(warehouse_id),
                warehouse.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
                warehouse.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
                location_id.map(util::opt).unwrap_or(None),
                location.as_ref().and_then(|l| l.get("location_code")).and_then(Value::as_str).map(str::to_string),
                batch_id.map(|v| v.to_string()),
                batch_code,
                util::opt(user_id),
            ],
        )
        .await?;
        let stock = util::one(
            conn,
            &format!(
                "SELECT row_to_json(t)::text FROM (SELECT {STOCK_COLS} FROM wm_material_stock s \
                 WHERE s.tenant_id = $1 AND s.stock_id = CAST($2 AS bigint)) t"
            ),
            &[util::opt(tenant), util::opt(stock_id)],
        )
        .await?
        .ok_or_else(|| util::bad(loc, "wm.sc_receive_insert_failed"))?;
        insert_journal_tx(
            conn,
            tenant,
            user_id,
            &stock,
            &JournalTx {
                tx_type: "SUBCONTRACT_RECEIVE",
                flag: 1,
                qty: 1_000_000,
                before: 0,
                after: 1_000_000,
                unit_cost: stock_cost,
                amount: stock_cost,
                doc_type: "WM_SUBCONTRACT_RECEIVE",
                doc_id: receive_id,
                doc_code: &receive_no,
                line_id: 0,
            },
        )
        .await?;
    }
    util::exec(
        conn,
        "UPDATE wm_trace_posting_group SET status = 'POSTED', updated_at = now() \
         WHERE tenant_id = $1 AND posting_group_id = CAST($2 AS bigint)",
        &[util::opt(tenant), util::opt(group_id)],
    )
    .await?;
    // 预留批次转为 ACTIVE 并登记实收数量
    let receipt_batch = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT batch_id FROM wm_batch_number_receipt \
         WHERE tenant_id = $1 AND command_id = $2) t",
        &[util::opt(tenant), Some(format!("SUBCONTRACT-RECEIVE-SN:{receive_id}"))],
    )
    .await?;
    if let Some(bid) = receipt_batch.and_then(|r| r.get("batch_id").and_then(Value::as_i64)) {
        util::exec(
            conn,
            "UPDATE wm_batch SET status = 'ACTIVE', production_date = CURRENT_DATE, \
             received_qty = quantity, issued_qty = 0, update_by = CAST($3 AS bigint), update_time = now() \
             WHERE tenant_id = $1 AND batch_id = CAST($2 AS bigint) AND status = 'LOCKED' \
               AND source_doc_type = 'SUBCONTRACT_RECEIVE' AND source_doc_id = CAST($4 AS bigint) AND del_flag = '0'",
            &[util::opt(tenant), util::opt(bid), util::opt(user_id), util::opt(receive_id)],
        )
        .await?;
    }
    Ok(true)
}

/// 收货过账后原子累加订单实收量并推进工单/订单完工。
async fn accumulate_actual_qty(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    subcontract_id: i64,
    received_qty: i128,
    loc: Locale,
) -> Result<(), ApiError> {
    if received_qty <= 0 {
        return Err(util::bad(loc, "wm.sc_receive_qty_invalid"));
    }
    let order = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT subcontract_id, subcontract_no, planned_qty::text AS planned_qty, \
         actual_qty::text AS actual_qty, wo_id, wo_no, status FROM prd_subcontract \
         WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(tenant), util::opt(subcontract_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.sc_subcontract_not_found"))?;
    let previous = micro_of(order.get("actual_qty"));
    let planned = micro_of(order.get("planned_qty"));
    let actual = previous + received_qty;
    if previous < 0 || order.get("planned_qty").map(|v| v.is_null()).unwrap_or(true) || actual > planned {
        return Err(util::bad(loc, "wm.sc_actual_over_plan"));
    }
    let complete = actual == planned;
    let wo_id = order.get("wo_id").and_then(Value::as_i64);
    let wo_no = order.get("wo_no").and_then(Value::as_str).map(str::to_string);
    if wo_id.is_some() || wo_no.as_deref().map(|v| !v.trim().is_empty()).unwrap_or(false) {
        let wo_id = wo_id.ok_or_else(|| util::conflict(loc, "wm.sc_workorder_progress_conflict"))?;
        let status = if complete { "COMPLETED" } else { "IN_PROGRESS" };
        let updated = util::exec(
            conn,
            "UPDATE prd_work_order SET completed_qty = CAST($3 AS numeric), wo_status = $4, \
             actual_end_date = CASE WHEN $4 = 'COMPLETED' THEN now() ELSE actual_end_date END, \
             update_by = CAST($5 AS bigint), update_time = now() \
             WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) \
               AND wo_status IN ('RELEASED', 'IN_PROGRESS') \
               AND COALESCE(completed_qty, 0) IN (0, CAST($6 AS numeric))",
            &[
                util::opt(tenant),
                util::opt(wo_id),
                util::opt(qty_text(actual)),
                Some(status.to_string()),
                util::opt(user_id),
                util::opt(qty_text(previous)),
            ],
        )
        .await?;
        if updated != 1 {
            return Err(util::conflict(loc, "wm.sc_workorder_progress_conflict"));
        }
    }
    let updated = util::exec(
        conn,
        "UPDATE prd_subcontract SET actual_qty = CAST($3 AS numeric), \
         status = CASE WHEN $4 = 'true' THEN 'COMPLETED' ELSE status END, \
         actual_end_date = CASE WHEN $4 = 'true' THEN now() ELSE actual_end_date END, \
         update_by = CAST($5 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint) \
           AND status IN ('RELEASED', 'IN_PROGRESS')",
        &[
            util::opt(tenant),
            util::opt(subcontract_id),
            util::opt(qty_text(actual)),
            Some(if complete { "true" } else { "false" }.to_string()),
            util::opt(user_id),
        ],
    )
    .await?;
    if updated != 1 {
        return Err(util::conflict(loc, "wm.sc_order_changed"));
    }
    Ok(())
}

pub async fn sc_receive_post(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ScQuery>,
    Path(receive_id): Path<i64>,
    _raw: Bytes,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, RECEIVE_WRITE_PERMS, loc).await?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let observed = require_receive(conn, &auth.tenant_id, receive_id, loc).await?;
    let subcontract_id = observed.get("subcontract_id").and_then(Value::as_i64).unwrap_or(0);
    let order = lock_order(conn, &auth.tenant_id, subcontract_id, loc).await?;
    let receive = lock_receive(conn, &auth.tenant_id, receive_id, loc).await?;
    let status = receive.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    if status == "POSTED" {
        tx.commit().await?;
        return Ok(Json(ApiEnvelope::ok(json!({"posted": true, "replayed": true}))));
    }
    if status != "DRAFT" {
        return Err(util::bad_msg(loc, "wm.sc_receive_post_locked", &status));
    }
    let qty = micro_of(receive.get("received_qty"));
    validate_receivable(&order, qty, loc).await?;
    validate_source(&order, &receive, loc).await?;
    let material_id = receive.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let material = material_for_receive(conn, &auth.tenant_id, material_id, true, loc).await?;
    let mut qualified_iqc_id: Option<i64> = None;
    let mut qualified_iqc_no: Option<String> = None;
    let mut qualified_sn_hash: Option<String> = None;
    if needs_inspection(&receive, &material) {
        let facts = read_iqc_facts(conn, &auth.tenant_id, &[receive_id]).await?;
        let fact = facts.get(&receive_id);
        let qualified = fact
            .map(|f| {
                f.get("status").and_then(Value::as_str) == Some("COMPLETED")
                    && f.get("inspect_result").and_then(Value::as_str) == Some("QUALIFIED")
            })
            .unwrap_or(false);
        if !qualified {
            let no = receive.get("receive_no").and_then(Value::as_str).unwrap_or("");
            return Err(util::conflict_msg(loc, "wm.sc_iqc_required", no));
        }
        validate_followup_tracking(conn, &auth.tenant_id, &receive, &material, loc).await?;
        let scope = scope_for_receive(conn, &auth.tenant_id, &receive, &material, loc).await?;
        if let Some(fact) = fact {
            if !scopes_match(&scope, fact) {
                return Err(util::conflict(loc, "wm.sc_iqc_mismatch"));
            }
            qualified_iqc_id = fact.get("iqc_id").and_then(Value::as_i64);
            qualified_iqc_no = fact.get("iqc_no").and_then(Value::as_str).map(str::to_string);
            qualified_sn_hash = scope.get("serial_hash").and_then(Value::as_str).map(str::to_string);
        }
    }
    let reserved = reserved_quantity(conn, &auth.tenant_id, subcontract_id, receive_id).await?;
    let order_avail = (order_remaining(&order) - reserved).max(0);
    if qty > order_avail {
        return Err(util::conflict(loc, "wm.sc_receive_qty_exceeds_reserved"));
    }
    validate_destination(
        conn,
        &auth.tenant_id,
        receive.get("target_warehouse_id").and_then(Value::as_i64),
        receive.get("target_location_id").and_then(Value::as_i64),
        loc,
    )
    .await?;
    let claimed = util::exec(
        conn,
        "UPDATE wm_subcontract_receive SET status = 'EXECUTING', \
         qualified_iqc_id = CAST($4 AS bigint), qualified_iqc_no = $5, qualified_iqc_sn_hash = $6, \
         update_by = CAST($3 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND receive_id = CAST($2 AS bigint) AND status = 'DRAFT'",
        &[
            util::opt(&auth.tenant_id),
            util::opt(receive_id),
            util::opt(auth.user_id),
            qualified_iqc_id.map(|v| v.to_string()),
            qualified_iqc_no.clone(),
            qualified_sn_hash.clone(),
        ],
    )
    .await?;
    if claimed != 1 {
        return Err(util::conflict(loc, "wm.sc_receive_status_changed"));
    }
    let serial_posted =
        post_receive_serial(conn, &auth.tenant_id, auth.user_id, &receive, &material, loc).await?;
    if !serial_posted {
        post_receive_batch(conn, &auth.tenant_id, auth.user_id, &receive, &material, qualified_iqc_id, loc).await?;
    }
    let posted = util::exec(
        conn,
        "UPDATE wm_subcontract_receive SET status = 'POSTED', receive_date = now(), \
         update_by = CAST($3 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND receive_id = CAST($2 AS bigint) AND status = 'EXECUTING'",
        &[util::opt(&auth.tenant_id), util::opt(receive_id), util::opt(auth.user_id)],
    )
    .await?;
    if posted != 1 {
        return Err(util::conflict(loc, "wm.sc_receive_state_failed"));
    }
    accumulate_actual_qty(conn, &auth.tenant_id, auth.user_id, subcontract_id, qty, loc).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"posted": true}))))
}
