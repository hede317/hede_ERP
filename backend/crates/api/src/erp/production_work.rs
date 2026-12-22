//! Day 26 / Batch P-4：erp/prd 生产工单原版路径（PrdWorkOrderController 18 + PrdDirectComponentLinkController 2 = 20 接口）。
//! - 工单 `/erp/prd/work`：plan-source/list/export/get/add/edit/with-resources(POST/PUT)/remove/release/
//!   mes-receipt/mes-dispatch/retry/start/complete/close/submit/proc/bind-trace-number-rules；
//! - 直接件补链 `/erp/prd/work/{woId}/prepare-issue`、`/erp/prd/work/{woId}/direct-component-link`。
//! 继承原版生命周期守卫（受保护字段/结构字段/分配目录复核）、计划来源绑定、根 BOM 与需求校验、
//! 下达自动领料与派发快照、MES 接收进度与重投、报工实绩完工、结案阻塞、编号规则冻结与独立备料。

use axum::body::Bytes;
use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::Json;
use hede_ERP_common::i18n::{t, Locale};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use sqlx::PgConnection;

use crate::error::ApiError;
use crate::locale;
use crate::minio::{hex, sha256};
use crate::rbac::AuthContext;
use crate::routes::AppState;

use super::util;
use super::wm_master::{parse_optional_json, xlsx_response};
use super::wm_miscdocs::qty_text;

const SUPPLEMENT_SOURCE: &str = "NCR_SUPPLEMENT";
const DISPATCH_EVENT: &str = "PRD_WORK_ORDER_DISPATCH";
const COMPLETION_EVENT: &str = "PRD_ORDINARY_COMPLETION";

// ---------------------------------------------------------------------------
// 公共辅助
// ---------------------------------------------------------------------------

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

fn today_date() -> String {
    (chrono::Utc::now() + chrono::Duration::hours(8)).format("%Y-%m-%d").to_string()
}

fn zh(key: &str) -> String {
    t(Locale::Zh, key).to_string()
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

fn body_text(body: &Value, camel: &str, snake: &str) -> Option<String> {
    val_text(body.get(camel).or_else(|| body.get(snake)))
}

fn body_int(body: &Value, camel: &str, snake: &str) -> Option<i64> {
    body_text(body, camel, snake).and_then(|v| v.parse::<i64>().ok())
}

fn body_dec(body: &Value, camel: &str, snake: &str) -> Option<i128> {
    body.get(camel)
        .or_else(|| body.get(snake))
        .and_then(|v| util::parse_decimal(v, 6))
}

fn dec_of(row: &Value, key: &str) -> i128 {
    row.get(key).and_then(|v| util::parse_decimal(v, 6)).unwrap_or(0)
}

fn int_of(row: &Value, key: &str) -> Option<i64> {
    row.get(key).and_then(util::value_as_i64)
}

fn parse_ids(raw: &str, loc: Locale, key: &str) -> Result<Vec<i64>, ApiError> {
    let mut ids = Vec::new();
    for part in raw.split(',') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        let id = trimmed.parse::<i64>().map_err(|_| util::bad(loc, key))?;
        if id <= 0 {
            return Err(util::bad(loc, key));
        }
        ids.push(id);
    }
    if ids.is_empty() || ids.len() > 1000 {
        return Err(util::bad(loc, key));
    }
    ids.sort_unstable();
    ids.dedup();
    Ok(ids)
}

fn snake_key(key: &str) -> String {
    let mut out = String::new();
    for (i, ch) in key.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

fn normalize_map(body: &Value) -> Map<String, Value> {
    let mut map = Map::new();
    if let Some(obj) = body.as_object() {
        for (k, v) in obj {
            if v.is_null() {
                continue;
            }
            map.insert(snake_key(k), v.clone());
        }
    }
    map
}

async fn table_columns(conn: &mut PgConnection, table: &str) -> Result<Vec<String>, ApiError> {
    let rows = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT column_name FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = $1 ORDER BY ordinal_position) t",
        &[Some(table.to_string())],
    )
    .await?;
    Ok(rows
        .iter()
        .filter_map(|r| r.get("column_name").and_then(Value::as_str).map(str::to_string))
        .collect())
}

async fn table_exists(conn: &mut PgConnection, table: &str) -> bool {
    util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM information_schema.tables WHERE table_schema='public' AND table_name=$1",
        &[Some(table.to_string())],
    )
    .await
    .ok()
    .flatten()
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(0)
        > 0
}

async fn insert_json_row(conn: &mut PgConnection, table: &str, forced: Map<String, Value>) -> Result<(), sqlx::Error> {
    let sql = format!(
        "INSERT INTO \"{table}\" SELECT * FROM jsonb_populate_record(NULL::\"{table}\", CAST($1 AS jsonb))"
    );
    util::exec(conn, &sql, &[Some(Value::Object(forced).to_string())]).await?;
    Ok(())
}

async fn update_json_row(
    conn: &mut PgConnection,
    table: &str,
    pk_col: &str,
    pk_value: i64,
    tenant: &str,
    patch: &Map<String, Value>,
    deny: &[&str],
    extra_where: &str,
) -> Result<u64, sqlx::Error> {
    let cols_rows = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT column_name FROM information_schema.columns \
         WHERE table_schema='public' AND table_name=$1 ORDER BY ordinal_position) t",
        &[Some(table.to_string())],
    )
    .await?;
    let cols: Vec<String> = cols_rows
        .iter()
        .filter_map(|r| r.get("column_name").and_then(Value::as_str).map(str::to_string))
        .collect();
    let keys: Vec<String> = patch
        .keys()
        .filter(|k| cols.contains(*k) && !deny.contains(&k.as_str()))
        .cloned()
        .collect();
    if keys.is_empty() {
        return Ok(1);
    }
    let quoted: Vec<String> = keys.iter().map(|k| format!("\"{k}\"")).collect();
    let select_list: Vec<String> = keys.iter().map(|k| format!("r.\"{k}\"")).collect();
    let cleaned: Map<String, Value> = keys
        .iter()
        .filter_map(|k| patch.get(k).map(|v| (k.clone(), v.clone())))
        .collect();
    let sql = format!(
        "UPDATE \"{table}\" t SET ({}) = (SELECT {} FROM jsonb_populate_record(t, CAST($1 AS jsonb)) r) \
         WHERE t.tenant_id = $2 AND t.\"{pk_col}\" = CAST($3 AS bigint) AND t.del_flag = '0'{extra_where}",
        quoted.join(", "),
        select_list.join(", ")
    );
    util::exec(
        conn,
        &sql,
        &[Some(Value::Object(cleaned).to_string()), Some(tenant.to_string()), Some(pk_value.to_string())],
    )
    .await
}

/// 微单位数量的实际小数位数（去掉末尾 0）。
fn decimal_places_micro(value: i128) -> usize {
    let frac = (value % 1_000_000).abs();
    if frac == 0 {
        return 0;
    }
    let text = format!("{frac:06}");
    text.trim_end_matches('0').len()
}

/// 需求日期倒排：父层需求日期（为空取当前时间）- 提前期（小时，<=0 不倒排）。
fn shift_required_date(base: Option<&str>, lead_hours: Option<i64>) -> Option<String> {
    let base = match base {
        Some(raw) if !raw.trim().is_empty() => {
            if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(raw.trim()) {
                dt.with_timezone(&chrono::Utc)
            } else if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(raw.trim(), "%Y-%m-%d %H:%M:%S") {
                chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(naive, chrono::Utc)
            } else if let Ok(date) = chrono::NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d") {
                chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(
                    date.and_hms_opt(0, 0, 0).unwrap_or_default(),
                    chrono::Utc,
                )
            } else {
                return Some(raw.trim().to_string());
            }
        }
        _ => chrono::Utc::now(),
    };
    match lead_hours {
        Some(h) if h > 0 => Some((base - chrono::Duration::hours(h)).to_rfc3339()),
        _ => Some(base.to_rfc3339()),
    }
}

/// 子项需求数量（与 Java BomExplosionCalculator 一致）：无损耗直接相乘，有损耗率时向上取整。
fn child_required_qty(parent: i128, qty_per: i128, loss_rate: i128) -> i128 {
    let base = parent.saturating_mul(qty_per) / 1_000_000;
    if loss_rate <= 0 {
        return base;
    }
    let factor = 1_000_000i128 + (loss_rate.saturating_add(50)) / 100;
    let scaled = base.saturating_mul(factor);
    let denom = 1_000_000_000_000i128;
    let ceil_units = (scaled + denom - 1) / denom;
    ceil_units * 1_000_000
}

fn sha_hex(text: &str) -> String {
    hex(&sha256(text.as_bytes()))
}

/// 归一化租户标识（数值型去前导 0，与 Java normalizeTenant 同口径）。
fn normalize_tenant(raw: Option<&Value>) -> String {
    match raw {
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() {
                String::new()
            } else if let Ok(v) = t.parse::<i64>() {
                v.to_string()
            } else {
                t.to_string()
            }
        }
        _ => String::new(),
    }
}

/// 比较两个时间值是否处于同一秒（资源快照比较口径）。
fn same_second(a: Option<&Value>, b: Option<&Value>) -> bool {
    let canon = |v: Option<&Value>| -> Option<String> {
        let v = v?;
        if v.is_null() {
            return None;
        }
        let text = match v {
            Value::String(s) => s.trim().to_string(),
            Value::Number(n) => n.to_string(),
            _ => return None,
        };
        if text.is_empty() {
            return None;
        }
        if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(&text) {
            return Some(dt.with_timezone(&chrono::Utc).format("%Y-%m-%dT%H:%M:%S").to_string());
        }
        if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(&text, "%Y-%m-%d %H:%M:%S") {
            return Some(naive.format("%Y-%m-%dT%H:%M:%S").to_string());
        }
        if text.len() >= 19 {
            return Some(text.chars().take(19).collect());
        }
        Some(text)
    };
    canon(a) == canon(b)
}

const WO_COLS: &str = "wo_id, wo_no, plan_id, plan_name, source_type, source_id, source_no, source_line_id, \
    material_id, material_code, material_name, material_spec, planned_qty::text AS planned_qty, \
    completed_qty::text AS completed_qty, scrap_qty::text AS scrap_qty, COALESCE(issued_qty, 0)::text AS issued_qty, \
    unit_id, unit_name, plan_start_date, plan_end_date, actual_start_date, actual_end_date, wo_status, \
    workshop_id, workshop_name, workstation_id, workstation_name, production_line_id, responsible_id, responsible_name, \
    team_id, team_name, priority, bom_id, bom_version, bom_name, attr2, attr3, attr4, remark, select_flow_id, \
    backflush_flag, quality_status, quality_check_id, quality_check_no, inspector_id, inspector_name, inspect_time, \
    client_id, client_name, customer_product_code, create_by, create_time";

async fn load_wo(
    conn: &mut PgConnection,
    tenant: &str,
    id: i64,
    lock: bool,
    loc: Locale,
) -> Result<Value, ApiError> {
    let suffix = if lock { " FOR UPDATE" } else { "" };
    util::one(
        conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {WO_COLS} FROM prd_work_order \
             WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND del_flag = '0'{suffix}) t"
        ),
        &[util::opt(tenant), util::opt(id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "prd.work.not_found"))
}

fn close_block_reason(
    status: &str,
    source_type: &str,
    stage_received: bool,
    actual_start: bool,
    actual_end: bool,
    completed: i128,
    scrap: i128,
    issued: i128,
) -> Option<&'static str> {
    if status == "COMPLETED" {
        return None;
    }
    if source_type == SUPPLEMENT_SOURCE {
        return Some("prd.work.close_blocked_supplement");
    }
    if status == "IN_PROGRESS" || stage_received || actual_start || actual_end || completed != 0 || scrap != 0 || issued != 0 {
        return Some("prd.work.close_blocked_execution");
    }
    if matches!(status, "CREATED" | "APPROVED" | "RELEASED") {
        None
    } else {
        Some("prd.work.close_blocked_status")
    }
}

/// 批量投影工单的部门、MES 接收、派发与过账事实（对应原版 fillDeptInfo + mesReceiptService.fillActions）。
async fn decorate_wo_rows(conn: &mut PgConnection, tenant: &str, rows: &mut [Value]) {
    for row in rows.iter_mut() {
        let wo_id = int_of(row, "wo_id").unwrap_or(0);
        if let Some(ws) = int_of(row, "workshop_id") {
            if let Ok(Some(w)) = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT dept_id, dept_name FROM bd_workshop \
                 WHERE tenant_id = $1 AND workshop_id = CAST($2 AS bigint)) t",
                &[util::opt(tenant), util::opt(ws)],
            )
            .await
            {
                row["dept_id"] = w.get("dept_id").cloned().unwrap_or(Value::Null);
                row["dept_name"] = w.get("dept_name").cloned().unwrap_or(Value::Null);
            }
        }
        let mes = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT mes_wo_id FROM pro_work_order \
             WHERE tenant_id = $1 AND erp_wo_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY mes_wo_id LIMIT 1) t",
            &[util::opt(tenant), util::opt(wo_id)],
        )
        .await
        .ok()
        .flatten();
        let mes_wo_id = mes.as_ref().and_then(|m| m.get("mes_wo_id")).and_then(Value::as_i64);
        let dispatch = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT status, attempts, lease_owner, \
                (status = 'PRD_PENDING' AND attempts = 0 AND lease_owner IS NULL) AS withdrawable \
             FROM wm_trace_outbox WHERE tenant_id = $1 AND event_type = 'PRD_WORK_ORDER_DISPATCH' \
               AND aggregate_id = CAST($2 AS bigint) ORDER BY created_at DESC NULLS LAST LIMIT 1) t",
            &[util::opt(tenant), util::opt(wo_id)],
        )
        .await
        .ok()
        .flatten();
        let dispatched = dispatch
            .as_ref()
            .map(|d| d.get("status").and_then(Value::as_str) != Some("PRD_WITHDRAWN"))
            .unwrap_or(false);
        let withdrawable = dispatch.as_ref().and_then(|d| d.get("withdrawable").and_then(Value::as_bool));
        let handed_off = mes_wo_id.is_some() || (dispatched && withdrawable == Some(false));
        let has_stage = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM wm_production_recpt WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) \
             AND stage_source_id IS NOT NULL",
            &[util::opt(tenant), util::opt(wo_id)],
        )
        .await
        .ok()
        .flatten()
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0)
            > 0;
        let posting = util::scalar(
            conn,
            "SELECT status FROM wm_trace_outbox WHERE tenant_id = $1 AND event_type = 'PRD_ORDINARY_COMPLETION' \
             AND aggregate_id = CAST($2 AS bigint) ORDER BY created_at DESC NULLS LAST LIMIT 1",
            &[util::opt(tenant), util::opt(wo_id)],
        )
        .await
        .ok()
        .flatten();

        let status = row.get("wo_status").and_then(Value::as_str).unwrap_or("").to_string();
        let source_type = row.get("source_type").and_then(Value::as_str).unwrap_or("").to_string();
        let actual_start = row.get("actual_start_date").map(|v| !v.is_null()).unwrap_or(false);
        let actual_end = row.get("actual_end_date").map(|v| !v.is_null()).unwrap_or(false);
        let close_reason = close_block_reason(
            &status,
            &source_type,
            has_stage,
            actual_start,
            actual_end,
            dec_of(row, "completed_qty"),
            dec_of(row, "scrap_qty"),
            dec_of(row, "issued_qty"),
        );
        let completed = status == "COMPLETED";
        let waiting_for_posting = completed && posting.as_deref().map(|p| p != "PRD_COMPLETE_APPLIED").unwrap_or(false);
        let manual_complete_allowed = status == "IN_PROGRESS" && !has_stage && mes_wo_id.is_none() && !dispatched;
        let close_allowed = if completed { !waiting_for_posting } else { close_reason.is_none() && !handed_off };
        let lifecycle = if status != "CLOSED" {
            if waiting_for_posting {
                Some(zh("prd.work.msg_close_after_posting"))
            } else if handed_off && !close_allowed {
                Some(if mes_wo_id.is_none() {
                    zh("prd.work.msg_handoff_unconfirmed")
                } else {
                    zh("prd.work.msg_handoff_received")
                })
            } else {
                close_reason.map(zh)
            }
        } else {
            None
        };
        let posting_message = match posting.as_deref().unwrap_or("") {
            "PRD_COMPLETE_PENDING" => Some(zh("prd.work.msg_posting_pending")),
            "PRD_COMPLETE_SENT" => Some(zh("prd.work.msg_posting_sent")),
            "PRD_COMPLETE_RETRY" => Some(zh("prd.work.msg_posting_retry")),
            "PRD_COMPLETE_APPLIED" => Some(zh("prd.work.msg_posting_applied")),
            _ => None,
        };
        row["mes_wo_id"] = mes_wo_id.map(Value::from).unwrap_or(Value::Null);
        row["manual_complete_allowed"] = json!(manual_complete_allowed);
        row["close_allowed"] = json!(close_allowed);
        row["lifecycle_action_message"] = lifecycle.map(Value::String).unwrap_or(Value::Null);
        row["completion_posting_status"] = posting.clone().map(Value::String).unwrap_or(Value::Null);
        row["completion_posting_message"] = posting_message.map(Value::String).unwrap_or(Value::Null);
    }
}

// ---------------------------------------------------------------------------
// 一、计划来源预览与绑定（PrdWorkOrderPlanSource）
// ---------------------------------------------------------------------------

/// 校验计划选定的有效根 BOM（当前版本、启用、生效期、租户、版本、销售行物料一致）。
async fn require_selected_root_bom(
    conn: &mut PgConnection,
    tenant: &str,
    plan: &Value,
    loc: Locale,
) -> Result<Value, ApiError> {
    let Some(bom_id) = int_of(plan, "bom_id") else {
        return Err(util::conflict(loc, "prd.work.bom_required"));
    };
    let bom = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM bd_bom WHERE tenant_id = $1 AND bom_id = CAST($2 AS bigint) AND del_flag = '0') t",
        &[util::opt(tenant), util::opt(bom_id)],
    )
    .await?
    .ok_or_else(|| util::conflict(loc, "prd.work.bom_invalid"))?;
    let today = today_date();
    let is_current = int_of(&bom, "is_current").unwrap_or(0);
    let status = int_of(&bom, "status").unwrap_or(0);
    let effective_ok = match bom.get("effective_date").and_then(Value::as_str) {
        Some(v) if !v.is_empty() => v.chars().take(10).collect::<String>() <= today,
        _ => true,
    };
    let expiry_ok = match bom.get("expiry_date").and_then(Value::as_str) {
        Some(v) if !v.is_empty() => v.chars().take(10).collect::<String>() >= today,
        _ => true,
    };
    let parent_material = int_of(&bom, "parent_material_id").unwrap_or(0);
    if is_current != 1 || status != 1 || !effective_ok || !expiry_ok || parent_material <= 0 {
        return Err(util::conflict(loc, "prd.work.bom_invalid"));
    }
    if bom.get("tenant_id").and_then(Value::as_str) != Some(tenant) {
        return Err(util::conflict(loc, "prd.work.bom_invalid"));
    }
    if let Some(plan_bom_version) = plan.get("bom_version").and_then(Value::as_str) {
        if !plan_bom_version.trim().is_empty()
            && Some(plan_bom_version) != bom.get("bom_version").and_then(Value::as_str)
        {
            return Err(util::conflict(loc, "prd.work.bom_version_mismatch"));
        }
    }
    if let Some(order_line_id) = int_of(plan, "order_line_id") {
        let line = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT line_id, so_id, material_id, tenant_id \
             FROM so_sales_order_line WHERE line_id = CAST($1 AS bigint) AND del_flag = '0') t",
            &[util::opt(order_line_id)],
        )
        .await?
        .ok_or_else(|| util::conflict(loc, "prd.plan.sales_line_missing"))?;
        if line.get("tenant_id").and_then(Value::as_str) != Some(tenant) {
            return Err(util::conflict(loc, "prd.plan.sales_line_mismatch"));
        }
        if int_of(&line, "material_id") != Some(parent_material) {
            return Err(util::conflict(loc, "prd.plan.sales_line_mismatch"));
        }
    }
    Ok(bom)
}

/// 按根物料真实主键读取基本单位并核验数量精度（与 P-3 工单生成同口径）。
async fn resolve_root_material_unit(
    conn: &mut PgConnection,
    tenant: &str,
    material_id: i64,
    planned_qty: i128,
    loc: Locale,
) -> Result<(Value, Value), ApiError> {
    let material = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT material_id, material_code, material_name, material_spec, \
            base_uom_id, status, del_flag, tenant_id FROM bd_material WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint)) t",
        &[util::opt(tenant), util::opt(material_id)],
    )
    .await?
    .filter(|m| {
        int_of(m, "status") == Some(1)
            && m.get("del_flag").and_then(Value::as_str) == Some("0")
            && m.get("material_code").and_then(Value::as_str).map(|v| !v.is_empty()).unwrap_or(false)
            && m.get("material_name").and_then(Value::as_str).map(|v| !v.is_empty()).unwrap_or(false)
    })
    .ok_or_else(|| util::conflict(loc, "prd.work.material_invalid"))?;
    let base_uom_id = int_of(&material, "base_uom_id").filter(|v| *v > 0)
        .ok_or_else(|| util::conflict(loc, "prd.work.unit_invalid"))?;
    let unit = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT uom_id, uom_name, is_base, primary_id, conversion_rate, status, \
            del_flag, tenant_id, quantity_scale, conversion_version, conversion_verified_at \
         FROM bd_unit_of_measure WHERE tenant_id = $1 AND uom_id = CAST($2 AS bigint)) t",
        &[util::opt(tenant), util::opt(base_uom_id)],
    )
    .await?
    .filter(|u| {
        int_of(u, "status") == Some(1)
            && u.get("del_flag").and_then(Value::as_str) == Some("0")
            && u.get("uom_name").and_then(Value::as_str).map(|v| !v.is_empty()).unwrap_or(false)
    })
    .ok_or_else(|| util::conflict(loc, "prd.work.unit_invalid"))?;
    let is_base = int_of(&unit, "is_base").unwrap_or(0);
    let primary = int_of(&unit, "primary_id");
    let rate = unit.get("conversion_rate").and_then(|v| util::parse_decimal(v, 6));
    if is_base == 0 && primary.map(|p| p > 0 && p != base_uom_id).unwrap_or(false) {
        // 非基本单位：要求换算根为已验证基本单位（同 BdQuantityUnitRules.verified 的严格口径）
        let root = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT uom_id, is_base, primary_id, conversion_rate, status, del_flag, \
                conversion_version, conversion_verified_at FROM bd_unit_of_measure \
             WHERE tenant_id = $1 AND uom_id = CAST($2 AS bigint)) t",
            &[util::opt(tenant), util::opt(primary.unwrap_or(0))],
        )
        .await?
        .filter(|r| {
            int_of(r, "is_base") == Some(1)
                && int_of(r, "primary_id") == int_of(r, "uom_id")
                && r.get("conversion_rate").and_then(|v| util::parse_decimal(v, 6)) == Some(1_000_000)
                && r.get("conversion_verified_at").map(|v| !v.is_null()).unwrap_or(false)
                && int_of(r, "status") == Some(1)
                && r.get("del_flag").and_then(Value::as_str) == Some("0")
        });
        if root.is_none() {
            return Err(util::conflict(loc, "prd.work.unit_identity_invalid"));
        }
    } else if is_base != 1 || primary != Some(base_uom_id) || rate != Some(1_000_000) {
        return Err(util::conflict(loc, "prd.work.unit_identity_invalid"));
    }
    let scale = int_of(&unit, "quantity_scale").unwrap_or(-1);
    if !(0..=4).contains(&scale) {
        return Err(util::conflict(loc, "prd.work.unit_invalid"));
    }
    if unit.get("conversion_version").and_then(Value::as_str).map(|v| v.trim().is_empty()).unwrap_or(true)
        || unit.get("conversion_verified_at").map(|v| v.is_null()).unwrap_or(true)
    {
        return Err(util::conflict(loc, "prd.work.unit_invalid"));
    }
    if decimal_places_micro(planned_qty) > scale as usize {
        return Err(util::conflict(loc, "prd.work.qty_precision_exceeded"));
    }
    Ok((material, unit))
}

/// 解析生产计划权威来源（预览 / 建单 / 下达共用）：计划 → 根 BOM → 根物料与单位 → 唯一根需求。
async fn resolve_plan_source(
    conn: &mut PgConnection,
    tenant: &str,
    plan_id: i64,
    requested_qty: Option<i128>,
    lock: bool,
    loc: Locale,
) -> Result<Value, ApiError> {
    let suffix = if lock { " FOR UPDATE" } else { "" };
    let plan = util::one(
        conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT plan_id, plan_no, plan_name, tenant_id, status, bom_id, bom_version, \
                total_quantity::text AS total_quantity, order_line_id, planner_id, planner_name, dept_id, dept_name, end_date \
             FROM prd_production_plan WHERE tenant_id = $1 AND plan_id = CAST($2 AS bigint) AND del_flag = '0'{suffix}) t"
        ),
        &[util::opt(tenant), util::opt(plan_id)],
    )
    .await?
    .filter(|p| !matches!(p.get("status").and_then(Value::as_str), Some("CLOSED") | Some("CANCELLED")))
    .ok_or_else(|| util::conflict(loc, "prd.work.plan_invalid"))?;
    let bom = require_selected_root_bom(conn, tenant, &plan, loc).await?;
    let bom_version = bom.get("bom_version").and_then(Value::as_str).unwrap_or("").trim().to_string();
    if bom_version.is_empty() {
        return Err(util::conflict(loc, "prd.work.bom_version_missing"));
    }
    let quantity = requested_qty.unwrap_or_else(|| dec_of(&plan, "total_quantity"));
    if quantity <= 0 {
        return Err(util::conflict(loc, "prd.work.qty_invalid"));
    }
    let root_material = int_of(&bom, "parent_material_id").unwrap_or(0);
    let (material, unit) = resolve_root_material_unit(conn, tenant, root_material, quantity, loc).await?;
    let bom_id = int_of(&bom, "bom_id").unwrap_or(0);
    let reqs = util::rows(
        conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT requirement_id, requirement_no FROM prd_material_requirement \
             WHERE tenant_id = $1 AND plan_id = CAST($2 AS bigint) AND bom_id = CAST($3 AS bigint) \
               AND material_id = CAST($4 AS bigint) AND parent_requirement_id IS NULL \
               AND status NOT IN ('CLOSED', 'CANCELLED') AND del_flag = '0' \
             ORDER BY requirement_id{suffix}) t"
        ),
        &[
            util::opt(tenant),
            util::opt(plan_id),
            util::opt(bom_id),
            util::opt(root_material),
        ],
    )
    .await?;
    if reqs.is_empty() {
        return Err(util::conflict(loc, "prd.work.requirement_missing"));
    }
    if reqs.len() > 1 {
        return Err(util::conflict(loc, "prd.work.requirement_ambiguous"));
    }
    let req = &reqs[0];
    Ok(json!({
        "plan_id": plan.get("plan_id"),
        "plan_name": plan.get("plan_name"),
        "source_type": "MATERIAL_REQUIREMENT",
        "source_id": req.get("requirement_id"),
        "source_no": req.get("requirement_no"),
        "source_line_id": plan.get("order_line_id"),
        "material_id": material.get("material_id"),
        "material_code": material.get("material_code"),
        "material_name": material.get("material_name"),
        "material_spec": material.get("material_spec"),
        "unit_id": unit.get("uom_id"),
        "unit_name": unit.get("uom_name"),
        "bom_id": bom.get("bom_id"),
        "bom_name": bom.get("bom_name"),
        "bom_version": bom.get("bom_version"),
        "planned_qty": qty_text(quantity),
    }))
}

/// 核对请求来源与计划权威来源一致（销售行/需求/产品/单位/BOM/版本）。
fn validate_plan_source(
    source: &Value,
    source_type: Option<&str>,
    source_id: Option<i64>,
    source_line_id: Option<i64>,
    material_id: Option<i64>,
    unit_id: Option<i64>,
    bom_id: Option<i64>,
    bom_version: Option<&str>,
    loc: Locale,
) -> Result<(), ApiError> {
    let expect_type = source.get("source_type").and_then(Value::as_str);
    let expect_id = int_of(source, "source_id");
    let expect_line = int_of(source, "source_line_id");
    let expect_material = int_of(source, "material_id");
    let expect_unit = int_of(source, "unit_id");
    let expect_bom = int_of(source, "bom_id");
    let expect_version = source.get("bom_version").and_then(Value::as_str);
    let line_ok = source_line_id.map(|v| Some(v) == expect_line).unwrap_or(true);
    let version_ok = match bom_version.map(str::trim).filter(|v| !v.is_empty()) {
        Some(v) => Some(v) == expect_version,
        None => true,
    };
    if source_type != expect_type
        || source_id != expect_id
        || !line_ok
        || material_id != expect_material
        || unit_id != expect_unit
        || bom_id != expect_bom
        || !version_ok
    {
        return Err(util::conflict(loc, "prd.work.plan_source_mismatch"));
    }
    Ok(())
}

fn is_bound(order: &Value) -> bool {
    let text_non_empty = |key: &str| order.get(key).and_then(Value::as_str).map(|v| !v.trim().is_empty()).unwrap_or(false);
    let source_type_bound = text_non_empty("source_type")
        && order.get("source_type").and_then(Value::as_str) != Some("MANUAL");
    source_type_bound
        || int_of(order, "source_id").is_some()
        || int_of(order, "source_line_id").is_some()
        || text_non_empty("source_no")
        || int_of(order, "plan_id").is_some()
        || int_of(order, "client_id").is_some()
        || text_non_empty("customer_product_code")
}

/// 校验来源类型与来源单据一致性（物料需求必须真实且匹配计划/物料；已有需求时禁止选择销售来源）。
async fn validate_source_against_requirement(
    conn: &mut PgConnection,
    tenant: &str,
    source_type: Option<&str>,
    source_id: Option<i64>,
    plan_id: Option<i64>,
    material_id: Option<i64>,
    loc: Locale,
) -> Result<(), ApiError> {
    if source_type == Some("MATERIAL_REQUIREMENT") {
        let Some(sid) = source_id else {
            return Err(util::bad(loc, "prd.work.source_requirement_required"));
        };
        let req = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT requirement_id, plan_id, material_id FROM prd_material_requirement \
             WHERE tenant_id = $1 AND requirement_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
            &[util::opt(tenant), util::opt(sid)],
        )
        .await?
        .filter(|r| int_of(r, "plan_id") == plan_id)
        .ok_or_else(|| util::conflict(loc, "prd.work.source_requirement_invalid"))?;
        if let Some(mid) = material_id {
            if int_of(&req, "material_id") != Some(mid) {
                return Err(util::conflict(loc, "prd.work.source_requirement_material"));
            }
        }
        return Ok(());
    }
    if source_type == Some("SALES") {
        if let Some(pid) = plan_id {
            let mut binds = vec![util::opt(tenant), util::opt(pid)];
            let mut sql = String::from(
                "SELECT COUNT(*)::text FROM prd_material_requirement WHERE tenant_id = $1 AND plan_id = CAST($2 AS bigint) AND del_flag = '0'",
            );
            if let Some(mid) = material_id {
                binds.push(util::opt(mid));
                sql.push_str(" AND material_id = CAST($3 AS bigint)");
            }
            let count = util::scalar(conn, &sql, &binds)
                .await?
                .and_then(|v| v.parse::<i64>().ok())
                .unwrap_or(0);
            if count > 0 {
                return Err(util::conflict(loc, "prd.work.sales_requirement_exists"));
            }
        }
    }
    Ok(())
}

pub async fn plan_source(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WorkQuery>,
    Path(plan_id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:work:add", "prd:wo:add"], loc)?;
    let mut conn = state.pool.acquire().await?;
    let source = resolve_plan_source(&mut conn, &auth.tenant_id, plan_id, None, false, loc).await?;
    Ok(ok(source))
}

// ---------------------------------------------------------------------------
// 二、工单列表 / 导出 / 详情
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WorkQuery {
    pub lang: Option<String>,
    #[serde(alias = "pageNum", alias = "page_num")]
    pub page: Option<i64>,
    #[serde(alias = "pageSize", alias = "page_size")]
    pub page_size: Option<i64>,
    pub wo_no: Option<String>,
    pub plan_name: Option<String>,
    pub source_type: Option<String>,
    pub source_id: Option<String>,
    pub source_no: Option<String>,
    pub source_line_id: Option<String>,
    pub material_id: Option<String>,
    pub material_name: Option<String>,
    pub wo_status: Option<String>,
    pub workshop_id: Option<String>,
    pub workshop_name: Option<String>,
    pub workstation_id: Option<String>,
    pub workstation_name: Option<String>,
    pub production_line_id: Option<String>,
    pub responsible_id: Option<String>,
    pub responsible_name: Option<String>,
    pub team_id: Option<String>,
    pub team_name: Option<String>,
    pub priority: Option<String>,
    pub select_flow_id: Option<String>,
    pub bom_detail_id: Option<String>,
    pub batch_id: Option<String>,
}

impl WorkQuery {
    fn paging(&self) -> (i64, i64) {
        (self.page.unwrap_or(1).max(1), self.page_size.unwrap_or(10).clamp(1, 500))
    }
    fn clean(v: &Option<String>) -> Option<String> {
        v.as_ref().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    }
    fn binds(&self, tenant: &str) -> Vec<Option<String>> {
        vec![
            Some(tenant.to_string()),
            Self::clean(&self.wo_no),
            Self::clean(&self.plan_name),
            Self::clean(&self.source_type),
            Self::clean(&self.source_id),
            Self::clean(&self.source_no),
            Self::clean(&self.source_line_id),
            Self::clean(&self.material_id),
            Self::clean(&self.material_name),
            Self::clean(&self.wo_status),
            Self::clean(&self.workshop_id),
            Self::clean(&self.workshop_name),
            Self::clean(&self.workstation_id),
            Self::clean(&self.workstation_name),
            Self::clean(&self.production_line_id),
            Self::clean(&self.responsible_id),
            Self::clean(&self.responsible_name),
            Self::clean(&self.team_id),
            Self::clean(&self.team_name),
            Self::clean(&self.priority),
        ]
    }
}

fn work_filter() -> &'static str {
    "del_flag = '0' AND tenant_id = $1 \
     AND (CAST($2 AS text) IS NULL OR wo_no = $2) \
     AND (CAST($3 AS text) IS NULL OR plan_name ILIKE '%' || $3 || '%') \
     AND (CAST($4 AS text) IS NULL OR source_type = $4) \
     AND (CAST($5 AS bigint) IS NULL OR source_id = CAST($5 AS bigint)) \
     AND (CAST($6 AS text) IS NULL OR source_no = $6) \
     AND (CAST($7 AS bigint) IS NULL OR source_line_id = CAST($7 AS bigint)) \
     AND (CAST($8 AS bigint) IS NULL OR material_id = CAST($8 AS bigint)) \
     AND (CAST($9 AS text) IS NULL OR material_name ILIKE '%' || $9 || '%') \
     AND (CAST($10 AS text) IS NULL OR wo_status = $10) \
     AND (CAST($11 AS bigint) IS NULL OR workshop_id = CAST($11 AS bigint)) \
     AND (CAST($12 AS text) IS NULL OR workshop_name ILIKE '%' || $12 || '%') \
     AND (CAST($13 AS bigint) IS NULL OR workstation_id = CAST($13 AS bigint)) \
     AND (CAST($14 AS text) IS NULL OR workstation_name ILIKE '%' || $14 || '%') \
     AND (CAST($15 AS bigint) IS NULL OR production_line_id = CAST($15 AS bigint)) \
     AND (CAST($16 AS bigint) IS NULL OR responsible_id = CAST($16 AS bigint)) \
     AND (CAST($17 AS text) IS NULL OR responsible_name ILIKE '%' || $17 || '%') \
     AND (CAST($18 AS bigint) IS NULL OR team_id = CAST($18 AS bigint)) \
     AND (CAST($19 AS text) IS NULL OR team_name ILIKE '%' || $19 || '%') \
     AND (CAST($20 AS bigint) IS NULL OR priority = CAST($20 AS bigint))"
}

pub async fn work_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WorkQuery>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:work:list", "prd:wo:list"], loc)?;
    let (page, size) = q.paging();
    let mut conn = state.pool.acquire().await?;
    let binds = q.binds(&auth.tenant_id);
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM prd_work_order WHERE {}", work_filter()),
        &binds,
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(0);
    let mut page_binds = binds;
    page_binds.push(Some(size.to_string()));
    page_binds.push(Some(((page - 1) * size).to_string()));
    let mut rows = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {WO_COLS} FROM prd_work_order WHERE {} \
             ORDER BY create_time DESC NULLS LAST, wo_id DESC LIMIT CAST($21 AS bigint) OFFSET CAST($22 AS bigint)) t",
            work_filter()
        ),
        &page_binds,
    )
    .await?;
    decorate_wo_rows(&mut conn, &auth.tenant_id, &mut rows).await;
    Ok(table(rows, total))
}

pub async fn work_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WorkQuery>,
) -> Result<Response, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:work:export", "prd:work:list", "prd:wo:list"], loc)?;
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {WO_COLS} FROM prd_work_order WHERE {} \
             ORDER BY create_time DESC NULLS LAST, wo_id DESC LIMIT 5000) t",
            work_filter()
        ),
        &q.binds(&auth.tenant_id),
    )
    .await?;
    let cols = [
        ("wo_no", "wo_no"), ("plan_name", "plan_name"), ("source_type", "source_type"),
        ("material_code", "material_code"), ("material_name", "material_name"), ("material_spec", "material_spec"),
        ("planned_qty", "planned_qty"), ("completed_qty", "completed_qty"), ("scrap_qty", "scrap_qty"),
        ("unit_name", "unit_name"), ("wo_status", "wo_status"), ("workshop_name", "workshop_name"),
        ("plan_start_date", "plan_start_date"), ("plan_end_date", "plan_end_date"),
        ("client_name", "client_name"), ("customer_product_code", "customer_product_code"), ("remark", "remark"),
    ];
    xlsx_response(&rows, &cols, "work_orders", "work-orders.xlsx").await
}

pub async fn work_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WorkQuery>,
    Path(wo_id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:work:query", "prd:work:list", "prd:wo:list"], loc)?;
    let mut conn = state.pool.acquire().await?;
    let row = util::one(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {WO_COLS} FROM prd_work_order \
             WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND del_flag = '0') t"
        ),
        &[util::opt(&auth.tenant_id), util::opt(wo_id)],
    )
    .await?;
    match row {
        Some(row) => {
            let mut rows = vec![row];
            decorate_wo_rows(&mut conn, &auth.tenant_id, &mut rows).await;
            Ok(ok(rows.remove(0)))
        }
        None => Ok(ok(Value::Null)),
    }
}

// ---------------------------------------------------------------------------
// 三、工单新增 / 编辑 / 随单资源保存 / 删除
// ---------------------------------------------------------------------------

/// 创建工单（insertByBo）：虚拟件拒绝、来源绑定/校验、单号与初始状态。
async fn create_work_order(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    body: &Value,
    loc: Locale,
) -> Result<i64, ApiError> {
    let source_type = body_text(body, "sourceType", "source_type");
    if source_type.as_deref().map(|v| v.eq_ignore_ascii_case(SUPPLEMENT_SOURCE)).unwrap_or(false) {
        return Err(util::conflict(loc, "prd.work.supplement_manual"));
    }
    let material_id = body_int(body, "materialId", "material_id");
    let mut material_snapshot: Option<Value> = None;
    if let Some(mid) = material_id {
        if let Some(m) = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT material_id, material_code, material_name, material_spec, \
                base_uom_id, is_phantom FROM bd_material WHERE material_id = CAST($1 AS bigint) AND del_flag = '0') t",
            &[util::opt(mid)],
        )
        .await?
        {
            if int_of(&m, "is_phantom") == Some(1) {
                return Err(util::bad_msg(
                    loc,
                    "prd.work.phantom",
                    m.get("material_code").and_then(Value::as_str).unwrap_or(""),
                ));
            }
            material_snapshot = Some(m);
        }
    }
    let plan_id = body_int(body, "planId", "plan_id");
    let planned_qty = body_dec(body, "plannedQty", "planned_qty");
    let mut map = normalize_map(body);
    if let Some(pid) = plan_id {
        let source = resolve_plan_source(conn, tenant, pid, planned_qty, true, loc).await?;
        validate_plan_source(
            &source,
            source_type.as_deref(),
            body_int(body, "sourceId", "source_id"),
            body_int(body, "sourceLineId", "source_line_id"),
            material_id,
            body_int(body, "unitId", "unit_id"),
            body_int(body, "bomId", "bom_id"),
            body_text(body, "bomVersion", "bom_version").as_deref(),
            loc,
        )?;
        // 回填计划权威快照字段
        map.insert("plan_name".into(), source.get("plan_name").cloned().unwrap_or(Value::Null));
        map.insert("source_no".into(), source.get("source_no").cloned().unwrap_or(Value::Null));
        map.insert("source_line_id".into(), source.get("source_line_id").cloned().unwrap_or(Value::Null));
        map.insert("material_code".into(), source.get("material_code").cloned().unwrap_or(Value::Null));
        map.insert("material_name".into(), source.get("material_name").cloned().unwrap_or(Value::Null));
        map.insert("material_spec".into(), source.get("material_spec").cloned().unwrap_or(Value::Null));
        map.insert("unit_name".into(), source.get("unit_name").cloned().unwrap_or(Value::Null));
        map.insert("bom_name".into(), source.get("bom_name").cloned().unwrap_or(Value::Null));
        map.insert("bom_version".into(), source.get("bom_version").cloned().unwrap_or(Value::Null));
    } else {
        validate_source_against_requirement(
            conn,
            tenant,
            source_type.as_deref(),
            body_int(body, "sourceId", "source_id"),
            plan_id,
            material_id,
            loc,
        )
        .await?;
    }
    // 手工工单：按主数据回填产品与单位快照（原版由前端带出，这里服务端兜底）
    if let Some(m) = &material_snapshot {
        for key in ["material_code", "material_name", "material_spec"] {
            if !map.contains_key(key) {
                map.insert(key.to_string(), m.get(key).cloned().unwrap_or(Value::Null));
            }
        }
    }
    if let Some(uid) = body_int(body, "unitId", "unit_id") {
        if !map.contains_key("unit_name") {
            if let Some(name) = util::scalar(
                conn,
                "SELECT uom_name FROM bd_unit_of_measure WHERE tenant_id = $1 AND uom_id = CAST($2 AS bigint) AND del_flag = '0'",
                &[util::opt(tenant), util::opt(uid)],
            )
            .await?
            {
                map.insert("unit_name".into(), json!(name));
            }
        }
    }
    let wo_id = util::next_id(conn, "prd_work_order", "wo_id").await?;
    let wo_no = body_text(body, "woNo", "wo_no").filter(|v| !v.is_empty()).unwrap_or_else(String::new);
    let wo_no = if wo_no.is_empty() {
        util::next_doc_no(conn, "prd_work_order", "wo_no", &format!("WO{}", today_compact())).await?
    } else {
        wo_no
    };
    let cols = table_columns(conn, "prd_work_order").await?;
    map.retain(|k, _| cols.contains(k));
    map.insert("wo_id".into(), json!(wo_id));
    map.insert("wo_no".into(), json!(wo_no));
    map.insert("wo_status".into(), json!("CREATED"));
    map.insert("tenant_id".into(), json!(tenant));
    map.insert("del_flag".into(), json!("0"));
    map.entry("completed_qty".to_string()).or_insert(json!("0"));
    map.entry("scrap_qty".to_string()).or_insert(json!("0"));
    map.entry("issued_qty".to_string()).or_insert(json!("0"));
    map.entry("backflush_flag".to_string()).or_insert(json!(0));
    map.insert("create_by".into(), json!(user_id));
    map.insert("create_time".into(), json!(chrono::Utc::now().to_rfc3339()));
    map.insert("update_time".into(), json!(chrono::Utc::now().to_rfc3339()));
    insert_json_row(conn, "prd_work_order", map).await?;
    Ok(wo_id)
}

pub async fn work_add(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WorkQuery>,
    raw: Bytes,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:work:add", "prd:wo:add"], loc)?;
    let body = parse_optional_json(&raw);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let wo_id = create_work_order(conn, &auth.tenant_id, auth.user_id, &body, loc).await?;
    tx.commit().await?;
    let mut conn = state.pool.acquire().await?;
    let mut rows = vec![load_wo(&mut conn, &auth.tenant_id, wo_id, false, loc).await?];
    decorate_wo_rows(&mut conn, &auth.tenant_id, &mut rows).await;
    Ok(ok(rows.remove(0)))
}

const PROTECTED_FIELDS: &[(&str, &str)] = &[
    ("woNo", "wo_no"), ("woStatus", "wo_status"), ("planId", "plan_id"), ("planName", "plan_name"),
    ("sourceType", "source_type"), ("sourceId", "source_id"), ("sourceNo", "source_no"),
    ("sourceLineId", "source_line_id"), ("clientId", "client_id"), ("clientName", "client_name"),
    ("customerProductCode", "customer_product_code"), ("completedQty", "completed_qty"),
    ("scrapQty", "scrap_qty"), ("issuedQty", "issued_qty"), ("actualStartDate", "actual_start_date"),
    ("actualEndDate", "actual_end_date"), ("qualityStatus", "quality_status"),
    ("qualityCheckId", "quality_check_id"), ("qualityCheckNo", "quality_check_no"),
    ("inspectorId", "inspector_id"), ("inspectorName", "inspector_name"), ("inspectTime", "inspect_time"),
    ("productionLineId", "production_line_id"), ("attr2", "attr2"), ("attr3", "attr3"), ("attr4", "attr4"),
    ("createDept", "create_dept"), ("createBy", "create_by"), ("createTime", "create_time"),
    ("updateBy", "update_by"), ("updateTime", "update_time"),
];

const STRUCTURE_FIELDS: &[(&str, &str)] = &[
    ("materialId", "material_id"), ("materialCode", "material_code"), ("materialName", "material_name"),
    ("materialSpec", "material_spec"), ("plannedQty", "planned_qty"), ("unitId", "unit_id"),
    ("unitName", "unit_name"), ("bomId", "bom_id"), ("bomName", "bom_name"), ("bomVersion", "bom_version"),
    ("backflushFlag", "backflush_flag"),
];

const EDITABLE_FIELDS: &[(&str, &str)] = &[
    ("workshopId", "workshop_id"), ("workstationId", "workstation_id"), ("responsibleId", "responsible_id"),
    ("teamId", "team_id"), ("priority", "priority"), ("planStartDate", "plan_start_date"),
    ("planEndDate", "plan_end_date"), ("remark", "remark"), ("selectFlowId", "select_flow_id"),
];

fn field_value(body: &Value, camel: &str, snake: &str) -> Option<Value> {
    body.get(camel)
        .or_else(|| body.get(snake))
        .filter(|v| !v.is_null())
        .cloned()
}

fn value_equal(requested: &Value, stored: Option<&Value>) -> bool {
    let stored = match stored {
        Some(v) if !v.is_null() => v,
        _ => return false,
    };
    // 数值比较按十进制，字符串比较按文本
    let req_text = match requested {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => return requested == stored,
    };
    let stored_text = match stored {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => return false,
    };
    if req_text == stored_text {
        return true;
    }
    match (util::parse_scaled(&req_text, 6), util::parse_scaled(&stored_text, 6)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// requireEqual：请求中出现且非空、与持久化值不同的受保护/结构字段。
fn changed_fields(body: &Value, stored: &Value, fields: &[(&str, &str)]) -> Vec<String> {
    let mut changed = Vec::new();
    for (camel, snake) in fields {
        if let Some(v) = field_value(body, camel, snake) {
            if !value_equal(&v, stored.get(*snake)) {
                changed.push((*snake).to_string());
            }
        }
    }
    changed
}

fn same_source(body: &Value, stored: &Value) -> bool {
    let eq_text = |camel: &str, snake: &str| -> bool {
        let stored_val = stored.get(snake).and_then(Value::as_str);
        match body_text(body, camel, snake) {
            Some(v) => Some(v.as_str()) == stored_val,
            None => stored_val.map(|s| s.is_empty()).unwrap_or(true) || stored.get(snake).map(|v| v.is_null()).unwrap_or(true),
        }
    };
    let eq_int = |camel: &str, snake: &str| -> bool {
        match body_int(body, camel, snake) {
            Some(v) => Some(v) == int_of(stored, snake),
            None => true,
        }
    };
    eq_text("sourceType", "source_type")
        && eq_int("sourceId", "source_id")
        && eq_int("planId", "plan_id")
        && eq_int("materialId", "material_id")
}

fn same_second_value(a: Option<&Value>, b: Option<&Value>) -> bool {
    same_second(a, b)
}

/// 生命周期守卫编辑（PrdWorkOrderLifecycleGuard.update）。
async fn guard_update(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    body: &Value,
    loc: Locale,
) -> Result<(), ApiError> {
    let Some(id) = body_int(body, "woId", "wo_id").filter(|v| *v > 0) else {
        return Err(util::bad(loc, "prd.work.ids_invalid"));
    };
    let stored = load_wo(conn, tenant, id, true, loc).await?;
    let status = stored.get("wo_status").and_then(Value::as_str).unwrap_or("").to_string();
    if status != "CREATED" && status != "APPROVED" {
        return Err(util::conflict(loc, "prd.work.only_created_approved"));
    }
    if !changed_fields(body, &stored, PROTECTED_FIELDS).is_empty() {
        return Err(util::conflict(loc, "prd.work.field_locked"));
    }
    let manual_draft = status == "CREATED" && !is_bound(&stored);
    let mut patch = Map::new();
    let mut any_editable = false;
    for (camel, snake) in EDITABLE_FIELDS {
        if let Some(v) = field_value(body, camel, snake) {
            patch.insert((*snake).to_string(), v);
            any_editable = true;
        }
    }
    if status != "CREATED" {
        if !changed_fields(body, &stored, &[("selectFlowId", "select_flow_id")]).is_empty() {
            return Err(util::conflict(loc, "prd.work.field_locked"));
        }
    }
    let structure_changed = !changed_fields(body, &stored, STRUCTURE_FIELDS).is_empty();
    if structure_changed {
        if !manual_draft {
            return Err(util::conflict(loc, "prd.work.structure_locked"));
        }
        // applyStructure：复核真实物料/基本单位/BOM/数量/倒冲
        let material_id = body_int(body, "materialId", "material_id").or_else(|| int_of(&stored, "material_id"))
            .ok_or_else(|| util::conflict(loc, "prd.work.structure_invalid"))?;
        let material = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT material_id, material_code, material_name, material_spec, base_uom_id, \
                is_phantom, status, del_flag, tenant_id FROM bd_material WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint)) t",
            &[util::opt(tenant), util::opt(material_id)],
        )
        .await?
        .filter(|m| int_of(m, "status") == Some(1) && m.get("del_flag").and_then(Value::as_str) == Some("0"))
        .ok_or_else(|| util::conflict(loc, "prd.work.structure_invalid"))?;
        if int_of(&material, "is_phantom") == Some(1) {
            return Err(util::conflict(loc, "prd.work.phantom_product"));
        }
        let unit_id = body_int(body, "unitId", "unit_id").or_else(|| int_of(&stored, "unit_id"));
        if unit_id != int_of(&material, "base_uom_id") {
            return Err(util::conflict(loc, "prd.work.unit_must_be_base"));
        }
        let unit = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT uom_id, uom_name FROM bd_unit_of_measure \
             WHERE tenant_id = $1 AND uom_id = CAST($2 AS bigint) AND status = 1 AND del_flag = '0') t",
            &[util::opt(tenant), util::opt(unit_id.unwrap_or(0))],
        )
        .await?
        .ok_or_else(|| util::conflict(loc, "prd.work.structure_invalid"))?;
        let quantity = body_dec(body, "plannedQty", "planned_qty").or_else(|| Some(dec_of(&stored, "planned_qty")));
        let Some(quantity) = quantity.filter(|q| *q > 0) else {
            return Err(util::conflict(loc, "prd.work.qty_invalid"));
        };
        patch.insert("material_id".into(), json!(material_id));
        patch.insert("material_code".into(), material.get("material_code").cloned().unwrap_or(Value::Null));
        patch.insert("material_name".into(), material.get("material_name").cloned().unwrap_or(Value::Null));
        patch.insert("material_spec".into(), material.get("material_spec").cloned().unwrap_or(Value::Null));
        patch.insert("unit_id".into(), json!(unit_id));
        patch.insert("unit_name".into(), unit.get("uom_name").cloned().unwrap_or(Value::Null));
        patch.insert("planned_qty".into(), json!(qty_text(quantity)));
        let bom_id = body_int(body, "bomId", "bom_id").or_else(|| int_of(&stored, "bom_id"));
        if let Some(bid) = bom_id {
            let bom = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT bom_id, bom_name, bom_version FROM bd_bom \
                 WHERE tenant_id = $1 AND bom_id = CAST($2 AS bigint) AND parent_material_id = CAST($3 AS bigint) \
                   AND status = 1 AND del_flag = '0') t",
                &[util::opt(tenant), util::opt(bid), util::opt(material_id)],
            )
            .await?
            .ok_or_else(|| util::conflict(loc, "prd.work.structure_invalid"))?;
            patch.insert("bom_id".into(), json!(bid));
            patch.insert("bom_name".into(), bom.get("bom_name").cloned().unwrap_or(Value::Null));
            patch.insert("bom_version".into(), bom.get("bom_version").cloned().unwrap_or(Value::Null));
        }
        let backflush = body_int(body, "backflushFlag", "backflush_flag").or_else(|| int_of(&stored, "backflush_flag"));
        if let Some(b) = backflush {
            if b != 0 && b != 1 {
                return Err(util::conflict(loc, "prd.work.backflush_invalid"));
            }
        }
        patch.insert("backflush_flag".into(), json!(backflush.unwrap_or(0)));
    } else if !manual_draft {
        if !changed_fields(body, &stored, STRUCTURE_FIELDS).is_empty() {
            return Err(util::conflict(loc, "prd.work.structure_locked"));
        }
    }
    // applyAssignment：分配目录复核（车间/工位/班组/负责人）
    let workshop_in = body_int(body, "workshopId", "workshop_id");
    let workstation_in = body_int(body, "workstationId", "workstation_id");
    let team_in = body_int(body, "teamId", "team_id");
    let responsible_in = body_int(body, "responsibleId", "responsible_id");
    let workshop_eff = workshop_in.or_else(|| int_of(&stored, "workshop_id"));
    let station_eff = workstation_in.or_else(|| int_of(&stored, "workstation_id"));
    if workshop_in.is_some() || workstation_in.is_some() {
        let name = util::scalar(
            conn,
            "SELECT workshop_name FROM bd_workshop WHERE tenant_id = $1 AND workshop_id = CAST($2 AS bigint) \
               AND status = 1 AND del_flag = '0'",
            &[util::opt(tenant), util::opt(workshop_eff.unwrap_or(0))],
        )
        .await?
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| util::conflict(loc, "prd.work.assign_invalid"))?;
        if workshop_in.is_some() {
            patch.insert("workshop_name".into(), json!(name));
        } else if !changed_fields(body, &stored, &[("workshopName", "workshop_name")]).is_empty() {
            return Err(util::conflict(loc, "prd.work.field_locked"));
        }
        if let Some(st) = station_eff {
            let Some(ws) = workshop_eff else {
                return Err(util::conflict(loc, "prd.work.workshop_required"));
            };
            let st_name = util::scalar(
                conn,
                "SELECT workstation_name FROM bd_workstation WHERE tenant_id = $1 AND workstation_id = CAST($2 AS bigint) \
                   AND workshop_id = CAST($3 AS bigint) AND status = 1 AND del_flag = '0'",
                &[util::opt(tenant), util::opt(st), util::opt(ws)],
            )
            .await?
            .filter(|v| !v.trim().is_empty())
            .ok_or_else(|| util::conflict(loc, "prd.work.assign_invalid"))?;
            if workstation_in.is_some() {
                patch.insert("workstation_name".into(), json!(st_name));
            }
        }
    } else {
        for (camel, snake) in [("workshopName", "workshop_name"), ("workstationName", "workstation_name")] {
            if !changed_fields(body, &stored, &[(camel, snake)]).is_empty() {
                return Err(util::conflict(loc, "prd.work.field_locked"));
            }
        }
    }
    if let Some(tid) = team_in {
        let team_name = util::scalar(
            conn,
            "SELECT team_name FROM sch_team WHERE tenant_id = $1 AND team_id = CAST($2 AS bigint) \
               AND workshop_id = CAST($3 AS bigint) AND status = 1 AND del_flag = '0'",
            &[util::opt(tenant), util::opt(tid), util::opt(workshop_eff.unwrap_or(0))],
        )
        .await?
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| util::conflict(loc, "prd.work.assign_invalid"))?;
        patch.insert("team_name".into(), json!(team_name));
    } else if !changed_fields(body, &stored, &[("teamName", "team_name")]).is_empty() {
        return Err(util::conflict(loc, "prd.work.field_locked"));
    }
    if let Some(rid) = responsible_in {
        let nick = util::scalar(
            conn,
            "SELECT nick_name FROM sys_user WHERE tenant_id = $1 AND user_id = CAST($2 AS bigint) \
               AND status = '0' AND del_flag = '0'",
            &[util::opt(tenant), util::opt(rid)],
        )
        .await?
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| util::conflict(loc, "prd.work.assign_invalid"))?;
        patch.insert("responsible_name".into(), json!(nick));
    } else if !changed_fields(body, &stored, &[("responsibleName", "responsible_name")]).is_empty() {
        return Err(util::conflict(loc, "prd.work.field_locked"));
    }
    let start = patch.get("plan_start_date").cloned().or_else(|| stored.get("plan_start_date").cloned().filter(|v| !v.is_null()));
    let end = patch.get("plan_end_date").cloned().or_else(|| stored.get("plan_end_date").cloned().filter(|v| !v.is_null()));
    if let (Some(s), Some(e)) = (start.as_ref(), end.as_ref()) {
        let parse = |v: &Value| -> Option<chrono::DateTime<chrono::Utc>> {
            let text = v.as_str()?.trim().to_string();
            if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(&text) {
                return Some(dt.with_timezone(&chrono::Utc));
            }
            if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(&text, "%Y-%m-%d %H:%M:%S") {
                return Some(chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(naive, chrono::Utc));
            }
            if let Ok(d) = chrono::NaiveDate::parse_from_str(&text, "%Y-%m-%d") {
                return Some(chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(d.and_hms_opt(0, 0, 0)?, chrono::Utc));
            }
            None
        };
        if let (Some(sd), Some(ed)) = (parse(s), parse(e)) {
            if ed < sd {
                return Err(util::bad(loc, "prd.work.date_range_invalid"));
            }
        }
    }
    if !structure_changed && !any_editable {
        return Ok(());
    }
    patch.insert("update_by".into(), json!(user_id));
    patch.insert("update_time".into(), json!(chrono::Utc::now().to_rfc3339()));
    let affected = update_json_row(
        conn,
        "prd_work_order",
        "wo_id",
        id,
        tenant,
        &patch,
        &["wo_id", "tenant_id", "del_flag", "create_by", "create_time"],
        &format!(" AND wo_status = '{}'", status.replace('\'', "")),
    )
    .await?;
    if affected != 1 {
        return Err(util::conflict(loc, "prd.work.status_changed"));
    }
    Ok(())
}

pub async fn work_edit(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WorkQuery>,
    raw: Bytes,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:work:edit", "prd:wo:edit"], loc)?;
    let body = parse_optional_json(&raw);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let wo_id = body_int(&body, "woId", "wo_id").filter(|v| *v > 0)
        .ok_or_else(|| util::not_found(loc, "prd.work.not_found"))?;
    if let Some(stored) = util::one(
        conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {WO_COLS} FROM prd_work_order \
             WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND del_flag = '0') t"
        ),
        &[util::opt(&auth.tenant_id), util::opt(wo_id)],
    )
    .await?
    {
        if !same_source(&body, &stored) {
            validate_source_against_requirement(
                conn,
                &auth.tenant_id,
                body_text(&body, "sourceType", "source_type").as_deref(),
                body_int(&body, "sourceId", "source_id"),
                body_int(&body, "planId", "plan_id"),
                body_int(&body, "materialId", "material_id"),
                loc,
            )
            .await?;
        }
    }
    guard_update(conn, &auth.tenant_id, auth.user_id, &body, loc).await?;
    tx.commit().await?;
    Ok(ok(Value::Null))
}

// ---------------------------------------------------------------------------
// 四、随单资源保存（with-resources）与资源替换
// ---------------------------------------------------------------------------

fn resource_key(row: &Value) -> (String, Option<i64>, Option<i64>) {
    (
        row.get("resource_type").and_then(Value::as_str).unwrap_or("").to_string(),
        int_of(row, "resource_id"),
        int_of(row, "parent_id"),
    )
}

fn resource_key_body(row: &Value) -> (String, Option<i64>, Option<i64>) {
    (
        body_text(row, "resourceType", "resource_type").unwrap_or_default(),
        body_int(row, "resourceId", "resource_id"),
        body_int(row, "parentId", "parent_id"),
    )
}

async fn replace_from_work_order(
    conn: &mut PgConnection,
    auth: &AuthContext,
    wo_id: i64,
    original: &[Value],
    selected: &[Value],
    loc: Locale,
) -> Result<(), ApiError> {
    let tenant = auth.tenant_id.as_str();
    let _ = load_wo(conn, tenant, wo_id, true, loc).await?;
    let current = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT id, tenant_id, wo_id, resource_type, resource_id, resource_code, \
            resource_name, seq, parent_id, parent_type, plan_start_time, plan_end_time, actual_start_time, actual_end_time, \
            status, remark FROM prd_work_order_resource WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND del_flag = '0' \
         ORDER BY id FOR UPDATE) t",
        &[util::opt(tenant), util::opt(wo_id)],
    )
    .await?;
    // verifySnapshot
    if original.len() != current.len() {
        return Err(util::conflict(loc, "prd.work.resource_stale"));
    }
    let mut by_id: Map<String, Value> = Map::new();
    for row in &current {
        if let Some(id) = int_of(row, "id") {
            by_id.insert(id.to_string(), row.clone());
        }
    }
    for item in original {
        let Some(oid) = body_int(item, "id", "id") else {
            return Err(util::conflict(loc, "prd.work.resource_stale"));
        };
        let Some(locked) = by_id.remove(&oid.to_string()) else {
            return Err(util::conflict(loc, "prd.work.resource_stale"));
        };
        let same = int_of(&locked, "wo_id") == body_int(item, "woId", "wo_id")
            && locked.get("tenant_id").and_then(Value::as_str) == body_text(item, "tenantId", "tenant_id").as_deref()
            && resource_key(&locked) == resource_key_body(item)
            && locked.get("parent_type").and_then(Value::as_str) == body_text(item, "parentType", "parent_type").as_deref()
            && locked.get("resource_code").and_then(Value::as_str) == body_text(item, "resourceCode", "resource_code").as_deref()
            && locked.get("resource_name").and_then(Value::as_str) == body_text(item, "resourceName", "resource_name").as_deref()
            && int_of(&locked, "seq") == body_int(item, "seq", "seq")
            && locked.get("status").and_then(Value::as_str) == body_text(item, "status", "status").as_deref()
            && locked.get("remark").and_then(Value::as_str) == body_text(item, "remark", "remark").as_deref()
            && same_second_value(locked.get("plan_start_time"), item.get("planStartTime").or_else(|| item.get("plan_start_time")))
            && same_second_value(locked.get("plan_end_time"), item.get("planEndTime").or_else(|| item.get("plan_end_time")))
            && same_second_value(locked.get("actual_start_time"), item.get("actualStartTime").or_else(|| item.get("actual_start_time")))
            && same_second_value(locked.get("actual_end_time"), item.get("actualEndTime").or_else(|| item.get("actual_end_time")));
        if !same {
            return Err(util::conflict(loc, "prd.work.resource_stale"));
        }
    }
    let form_types = ["WORKSHOP", "WORKSTATION", "TEAM"];
    let mut remaining: Vec<(String, Option<i64>, Option<i64>, i64)> = Vec::new();
    let mut sequence: i64 = 0;
    for row in &current {
        if let Some(seq) = int_of(row, "seq") {
            sequence = sequence.max(seq);
        }
        let key = resource_key(row);
        if form_types.contains(&key.0.as_str()) {
            if remaining.iter().any(|(t, r, p, _)| (t, r, p) == (&key.0, &key.1, &key.2)) {
                return Err(util::conflict(loc, "prd.work.resource_duplicate"));
            }
            remaining.push((key.0, key.1, key.2, int_of(row, "id").unwrap_or(0)));
        }
    }
    let mut seen: Vec<(String, Option<i64>, Option<i64>)> = Vec::new();
    for item in selected {
        if !item.is_object() {
            return Err(util::bad(loc, "prd.work.resource_selection_invalid"));
        }
        let key = resource_key_body(item);
        if !form_types.contains(&key.0.as_str()) || key.1.is_none() || seen.contains(&key) {
            return Err(util::bad(loc, "prd.work.resource_selection_invalid"));
        }
        seen.push(key.clone());
        let pos = remaining.iter().position(|(t, r, p, _)| (t, r, p) == (&key.0, &key.1, &key.2));
        let saved = pos.map(|i| remaining.remove(i));
        if let Some(t) = body_text(item, "tenantId", "tenant_id") {
            if t != tenant {
                return Err(util::conflict(loc, "prd.work.resource_mismatch"));
            }
        }
        if let Some(w) = body_int(item, "woId", "wo_id") {
            if w != wo_id {
                return Err(util::conflict(loc, "prd.work.resource_mismatch"));
            }
        }
        if let Some(id) = body_int(item, "id", "id") {
            if saved.as_ref().map(|(_, _, _, sid)| *sid) != Some(id) {
                return Err(util::conflict(loc, "prd.work.resource_mismatch"));
            }
        }
        if saved.is_none() {
            sequence += 1;
            let rid = util::next_id(conn, "prd_work_order_resource", "id").await?;
            let mut map = normalize_map(item);
            let cols = table_columns(conn, "prd_work_order_resource").await?;
            map.retain(|k, _| cols.contains(k));
            map.insert("id".into(), json!(rid));
            map.insert("tenant_id".into(), json!(tenant));
            map.insert("wo_id".into(), json!(wo_id));
            map.insert("seq".into(), json!(sequence));
            map.insert("status".into(), json!("PENDING"));
            map.insert("del_flag".into(), json!("0"));
            map.insert("create_by".into(), json!(auth.user_id));
            map.insert("create_time".into(), json!(chrono::Utc::now().to_rfc3339()));
            insert_json_row(conn, "prd_work_order_resource", map).await?;
        }
    }
    if !remaining.is_empty() {
        if !auth.has_perm("prd:workOrderResource:remove") {
            return Err(util::forbidden(loc, "wm.no_permission"));
        }
        for (_, _, _, id) in &remaining {
            util::exec(
                conn,
                "UPDATE prd_work_order_resource SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() \
                 WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND id = CAST($4 AS bigint) AND del_flag = '0'",
                &[util::opt(tenant), util::opt(wo_id), util::opt(auth.user_id), util::opt(*id)],
            )
            .await?;
        }
    }
    Ok(())
}

async fn save_with_resources(
    state: &AppState,
    auth: &AuthContext,
    q: &WorkQuery,
    raw: &Bytes,
    create: bool,
    loc: Locale,
) -> Result<Value, ApiError> {
    let body = parse_optional_json(raw);
    let order = body.get("workOrder").cloned().unwrap_or(Value::Null);
    if !order.is_object() {
        return Err(util::bad(loc, "prd.work.resource_form_invalid"));
    }
    let original = body.get("originalResources").and_then(Value::as_array).cloned()
        .ok_or_else(|| util::bad(loc, "prd.work.resource_form_invalid"))?;
    let selected = body.get("selectedResources").and_then(Value::as_array).cloned()
        .ok_or_else(|| util::bad(loc, "prd.work.resource_form_invalid"))?;
    let order_wo_id = body_int(&order, "woId", "wo_id");
    if create != order_wo_id.is_none() || (create && !original.is_empty()) {
        return Err(util::conflict(loc, "prd.work.resource_form_invalid"));
    }
    let _ = q;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let wo_id = if create {
        create_work_order(conn, &auth.tenant_id, auth.user_id, &order, loc).await?
    } else {
        let id = order_wo_id.ok_or_else(|| util::conflict(loc, "prd.work.resource_form_invalid"))?;
        if let Some(stored) = util::one(
            conn,
            &format!(
                "SELECT row_to_json(t)::text FROM (SELECT {WO_COLS} FROM prd_work_order \
                 WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND del_flag = '0') t"
            ),
            &[util::opt(&auth.tenant_id), util::opt(id)],
        )
        .await?
        {
            if !same_source(&order, &stored) {
                validate_source_against_requirement(
                    conn,
                    &auth.tenant_id,
                    body_text(&order, "sourceType", "source_type").as_deref(),
                    body_int(&order, "sourceId", "source_id"),
                    body_int(&order, "planId", "plan_id"),
                    body_int(&order, "materialId", "material_id"),
                    loc,
                )
                .await?;
            }
        }
        guard_update(conn, &auth.tenant_id, auth.user_id, &order, loc).await?;
        id
    };
    replace_from_work_order(conn, auth, wo_id, &original, &selected, loc).await?;
    tx.commit().await?;
    if create {
        let mut conn = state.pool.acquire().await?;
        let mut rows = vec![load_wo(&mut conn, &auth.tenant_id, wo_id, false, loc).await?];
        decorate_wo_rows(&mut conn, &auth.tenant_id, &mut rows).await;
        Ok(rows.remove(0))
    } else {
        Ok(Value::Null)
    }
}

pub async fn work_add_with_resources(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WorkQuery>,
    raw: Bytes,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:work:add", "prd:workOrderResource:add", "prd:wo:add"], loc)?;
    require_any(&auth, &["prd:workOrderResource:add", "prd:wo:add"], loc)?;
    let data = save_with_resources(&state, &auth, &q, &raw, true, loc).await?;
    Ok(ok(data))
}

pub async fn work_edit_with_resources(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WorkQuery>,
    raw: Bytes,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:work:edit", "prd:wo:edit"], loc)?;
    require_any(&auth, &["prd:workOrderResource:query", "prd:wo:edit"], loc)?;
    require_any(&auth, &["prd:workOrderResource:add", "prd:wo:edit"], loc)?;
    let data = save_with_resources(&state, &auth, &q, &raw, false, loc).await?;
    Ok(ok(data))
}

// ---------------------------------------------------------------------------
// 五、工单删除（整批生命周期守卫 + 引用/流程/消息核验）
// ---------------------------------------------------------------------------

/// 删除引用清单：(表, 工单ID列, 工单号列)，仅列入已核实关系。
const DELETE_REFERENCES: &[(&str, Option<&str>, Option<&str>)] = &[
    ("prd_schedule_task", Some("wo_id"), Some("wo_no")),
    ("prd_subcontract", Some("wo_id"), Some("wo_no")),
    ("prd_work_order_resource", Some("wo_id"), None),
    ("prd_work_report", Some("wo_id"), Some("wo_no")),
    ("wm_material_handover", Some("wo_id"), Some("wo_no")),
    ("wm_material_stock", Some("wo_id"), Some("wo_no")),
    ("wm_production_issue", Some("wo_id"), Some("wo_no")),
    ("wm_production_recpt", Some("wo_id"), Some("wo_no")),
    ("wm_trace_material_consumption", Some("erp_wo_id"), None),
    ("wm_trace_material_reservation", Some("erp_wo_id"), None),
    ("wm_work_order_policy_adoption", Some("erp_wo_id"), None),
    ("wm_work_order_tracking_policy", Some("erp_wo_id"), None),
    ("pro_work_order", Some("erp_wo_id"), Some("wo_no")),
    ("pro_completion_manifest", Some("erp_wo_id"), None),
    ("lt_wo_consumption", None, Some("wo_no")),
    ("mes_flash_record", None, Some("wo_no")),
    ("mes_material_load", None, Some("wo_no")),
    ("mes_station_report", None, Some("wo_no")),
    ("mes_test_record", None, Some("wo_no")),
    ("ncr_order", None, Some("wo_no")),
    ("pro_andon", None, Some("wo_no")),
    ("pro_dispatch", None, Some("wo_no")),
    ("pro_flow_card", None, Some("wo_no")),
    ("pro_sn", None, Some("wo_no")),
    ("qc_ipqc", None, Some("wo_no")),
    ("sop_view_log", None, Some("wo_no")),
    ("tg_usage_record", None, Some("wo_no")),
];

async fn referenced_by_orders(
    conn: &mut PgConnection,
    tenant: &str,
    ids: &[i64],
    codes: &[String],
    loc: Locale,
) -> Result<(), ApiError> {
    let id_list = ids.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(",");
    for (table, id_col, code_col) in DELETE_REFERENCES {
        if !table_exists(conn, table).await {
            continue;
        }
        let mut conds = Vec::new();
        if let Some(col) = id_col {
            conds.push(format!("{col} IN ({id_list})"));
        }
        if let Some(col) = code_col {
            let quoted = codes
                .iter()
                .map(|c| format!("'{}'", c.replace('\'', "''")))
                .collect::<Vec<_>>()
                .join(",");
            conds.push(format!("{col} IN ({quoted})"));
        }
        if conds.is_empty() {
            continue;
        }
        let sql = format!(
            "SELECT COUNT(*)::text FROM \"{table}\" WHERE tenant_id = $1 AND ({})",
            conds.join(" OR ")
        );
        let found = util::scalar(conn, &sql, &[Some(tenant.to_string())])
            .await?
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0);
        if found > 0 {
            return Err(util::conflict(loc, "prd.work.referenced"));
        }
    }
    Ok(())
}

async fn referenced_by_messages(
    conn: &mut PgConnection,
    tenant: &str,
    ids: &[i64],
    codes: &[String],
    loc: Locale,
) -> Result<(), ApiError> {
    if !table_exists(conn, "mq_message_record").await {
        return Ok(());
    }
    let types = [
        ("com.nexus.common.mq.message.WorkOrderReleaseMessage", "mes.workorder.release", "woId"),
        ("com.nexus.common.mq.message.ProductionCompleteMessage", "production.complete.backflush", "woId"),
        ("com.nexus.common.mq.message.MesWorkOrderCompletedMessage", "erp.workorder.completed", "erpWoId"),
    ];
    let tenant_norm = normalize_tenant(Some(&json!(tenant)));
    for (msg_type, route, id_field) in types {
        let rows = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT message_type, routing_key, message_body FROM mq_message_record \
             WHERE message_type = $1 OR routing_key = $2) t",
            &[Some(msg_type.to_string()), Some(route.to_string())],
        )
        .await?;
        for row in rows {
            let row_type = row.get("message_type").and_then(Value::as_str).unwrap_or("");
            let row_route = row.get("routing_key").and_then(Value::as_str).unwrap_or("");
            if !(row_type == msg_type || (row_type.is_empty() && row_route == route)) {
                return Err(util::conflict(loc, "prd.work.denied"));
            }
            if row_route != route {
                return Err(util::conflict(loc, "prd.work.denied"));
            }
            let body_text_raw = row.get("message_body").and_then(Value::as_str).unwrap_or("");
            let parsed: Value = serde_json::from_str(body_text_raw)
                .map_err(|_| util::conflict(loc, "prd.work.denied"))?;
            if !parsed.is_object() {
                return Err(util::conflict(loc, "prd.work.denied"));
            }
            if normalize_tenant(parsed.get("tenantId")) != tenant_norm {
                continue;
            }
            let msg_id = parsed.get(id_field).and_then(util::value_as_i64);
            let msg_code = match parsed.get("woNo") {
                Some(Value::Null) | None => None,
                Some(Value::String(s)) => Some(s.clone()),
                Some(_) => return Err(util::conflict(loc, "prd.work.denied")),
            };
            if msg_id.is_none() && msg_code.as_deref().map(|v| v.trim().is_empty()).unwrap_or(true) {
                return Err(util::conflict(loc, "prd.work.denied"));
            }
            if msg_id.map(|v| ids.contains(&v)).unwrap_or(false)
                || msg_code.as_ref().map(|c| codes.contains(c)).unwrap_or(false)
            {
                return Err(util::conflict(loc, "prd.work.referenced"));
            }
        }
    }
    Ok(())
}

pub async fn work_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WorkQuery>,
    Path(ids_raw): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:work:remove", "prd:wo:delete"], loc)?;
    let ids = parse_ids(&ids_raw, loc, "prd.work.ids_invalid")?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let mut orders = Vec::new();
    for id in &ids {
        orders.push(load_wo(conn, &auth.tenant_id, *id, true, loc).await?);
    }
    for order in &orders {
        let status = order.get("wo_status").and_then(Value::as_str).unwrap_or("");
        let quality_status = order.get("quality_status").and_then(Value::as_str).unwrap_or("");
        if status != "CREATED"
            || is_bound(order)
            || dec_of(order, "completed_qty") != 0
            || dec_of(order, "scrap_qty") != 0
            || dec_of(order, "issued_qty") != 0
            || order.get("actual_start_date").map(|v| !v.is_null()).unwrap_or(false)
            || order.get("actual_end_date").map(|v| !v.is_null()).unwrap_or(false)
            || int_of(order, "quality_check_id").is_some()
            || order.get("inspect_time").map(|v| !v.is_null()).unwrap_or(false)
            || (!quality_status.is_empty() && quality_status != "PENDING")
        {
            return Err(util::conflict(loc, "prd.work.delete_blocked"));
        }
    }
    let codes: Vec<String> = orders
        .iter()
        .filter_map(|o| o.get("wo_no").and_then(Value::as_str).map(str::to_string))
        .collect();
    referenced_by_orders(conn, &auth.tenant_id, &ids, &codes, loc).await?;
    let id_list = ids.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(",");
    let wf = util::scalar(
        conn,
        &format!(
            "SELECT COUNT(*)::text FROM wf_my_business WHERE tenant_id = $1 AND service_impl_name = 'prdWorkOrderService' \
             AND data_id IN ({})",
            ids.iter().map(|v| format!("'{}'", v)).collect::<Vec<_>>().join(",")
        ),
        &[util::opt(&auth.tenant_id)],
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(0);
    if wf > 0 {
        return Err(util::conflict(loc, "prd.work.referenced"));
    }
    referenced_by_messages(conn, &auth.tenant_id, &ids, &codes, loc).await?;
    let affected = util::exec(
        conn,
        &format!(
            "UPDATE prd_work_order SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() \
             WHERE tenant_id = $1 AND del_flag = '0' AND wo_status = 'CREATED' AND wo_id IN ({id_list})"
        ),
        &[util::opt(&auth.tenant_id), Some(String::new()), util::opt(auth.user_id)],
    )
    .await?;
    if affected != ids.len() as u64 {
        return Err(util::conflict(loc, "prd.work.status_changed"));
    }
    tx.commit().await?;
    Ok(ok(json!({"deleted": ids.len()})))
}

// ---------------------------------------------------------------------------
// 六、工单下达（release）：来源校验 / 路线 / 编号规则冻结 / 自动领料 / 派发快照
// ---------------------------------------------------------------------------

/// 按物料覆盖与租户默认冻结产品 SN / 批次编号规则到 prd_trace_number_snapshot（TraceNumberRules.freeze）。
async fn freeze_number_rules(
    conn: &mut PgConnection,
    tenant: &str,
    wo_id: i64,
    material_id: i64,
    loc: Locale,
) -> Result<(), ApiError> {
    let material = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT material_id, is_serial_manage, is_batch_manage, sn_rule_id, batch_rule_id \
         FROM bd_material WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(tenant), util::opt(material_id)],
    )
    .await?
    .ok_or_else(|| util::conflict(loc, "prd.work.material_missing"))?;
    for (rule_type, flag_col, rule_col, missing_key) in [
        ("PRODUCT_SN", "is_serial_manage", "sn_rule_id", "prd.work.rule_missing_sn"),
        ("BATCH_NO", "is_batch_manage", "batch_rule_id", "prd.work.rule_missing_batch"),
    ] {
        if int_of(&material, flag_col) != Some(1) {
            continue;
        }
        let frozen = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM prd_trace_number_snapshot WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) \
             AND material_id = CAST($3 AS bigint) AND rule_type = $4",
            &[util::opt(tenant), util::opt(wo_id), util::opt(material_id), Some(rule_type.to_string())],
        )
        .await?
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);
        if frozen > 0 {
            continue;
        }
        let mut rule_id = int_of(&material, rule_col);
        if rule_id.is_none() {
            rule_id = util::scalar(
                conn,
                "SELECT rule_id::text FROM bd_trace_number_default WHERE tenant_id = $1 AND rule_type = $2",
                &[util::opt(tenant), Some(rule_type.to_string())],
            )
            .await?
            .and_then(|v| v.parse::<i64>().ok());
        }
        let Some(rid) = rule_id else {
            return Err(util::conflict(loc, missing_key));
        };
        let rule = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT rule_id, rule_version, prefix, date_format, seq_length, seq_cycle, \
                check_digit_rule FROM bd_serial_number_rule WHERE tenant_id = $1 AND rule_id = CAST($2 AS bigint) \
               AND rule_type = $3 AND status = 'ACTIVE' AND del_flag = '0' FOR UPDATE) t",
            &[util::opt(tenant), util::opt(rid), Some(rule_type.to_string())],
        )
        .await?
        .ok_or_else(|| util::conflict(loc, "prd.work.rule_invalid"))?;
        let snapshot_id = util::next_id(conn, "prd_trace_number_snapshot", "snapshot_id").await?;
        util::exec(
            conn,
            "INSERT INTO prd_trace_number_snapshot (snapshot_id, tenant_id, wo_id, material_id, rule_type, rule_id, \
                rule_version, prefix, date_format, seq_length, seq_cycle, check_digit_rule, created_at) \
             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), $5, CAST($6 AS bigint), \
                COALESCE(CAST($7 AS bigint), 0), COALESCE($8, ''), COALESCE($9, ''), COALESCE(CAST($10 AS integer), 0), \
                COALESCE($11, ''), COALESCE($12, ''), now())",
            &[
                util::opt(snapshot_id),
                util::opt(tenant),
                util::opt(wo_id),
                util::opt(material_id),
                Some(rule_type.to_string()),
                util::opt(rid),
                rule.get("rule_version").and_then(util::value_as_i64).map(util::opt).unwrap_or(None),
                rule.get("prefix").and_then(Value::as_str).map(str::to_string),
                rule.get("date_format").and_then(Value::as_str).map(str::to_string),
                rule.get("seq_length").and_then(util::value_as_i64).map(util::opt).unwrap_or(None),
                rule.get("seq_cycle").and_then(Value::as_str).map(str::to_string),
                rule.get("check_digit_rule").and_then(Value::as_str).map(str::to_string),
            ],
        )
        .await?;
    }
    Ok(())
}

/// 解析下达时的专属工艺路线（当前有效、唯一、与 BOM 绑定路线一致）。
async fn resolve_routing_on_release(
    conn: &mut PgConnection,
    tenant: &str,
    wo: &Value,
    loc: Locale,
) -> Result<Option<i64>, ApiError> {
    let Some(material_id) = int_of(wo, "material_id") else {
        return Ok(None);
    };
    let mut bom_routing_id: Option<i64> = None;
    if let Some(bom_id) = int_of(wo, "bom_id") {
        let bom = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT bom_id, parent_material_id, routing_id FROM bd_bom \
             WHERE tenant_id = $1 AND bom_id = CAST($2 AS bigint) AND del_flag = '0') t",
            &[util::opt(tenant), util::opt(bom_id)],
        )
        .await?
        .ok_or_else(|| util::conflict(loc, "prd.work.release_bom_invalid"))?;
        if int_of(&bom, "parent_material_id") != Some(material_id) {
            return Err(util::conflict(loc, "prd.work.release_bom_mismatch"));
        }
        bom_routing_id = int_of(&bom, "routing_id");
    }
    let today = today_date();
    let routings = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT routing_id, material_id, tenant_id, is_current, status, del_flag \
         FROM bd_routing WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) AND del_flag = '0' \
           AND is_current = 1 AND status = 1 \
           AND (effective_date IS NULL OR effective_date <= CAST($3 AS date)) \
           AND (expiry_date IS NULL OR expiry_date >= CAST($3 AS date)) \
           AND EXISTS (SELECT 1 FROM bd_routing_step s WHERE s.routing_id = bd_routing.routing_id AND s.tenant_id = bd_routing.tenant_id) \
         ORDER BY routing_id) t",
        &[util::opt(tenant), util::opt(material_id), Some(today)],
    )
    .await?;
    if routings.len() > 1 {
        return Err(util::conflict(loc, "prd.work.release_routing_multiple"));
    }
    if routings.is_empty() {
        if bom_routing_id.is_some() {
            return Err(util::conflict(loc, "prd.work.release_routing_bom_mismatch"));
        }
        return Ok(None);
    }
    let routing = &routings[0];
    let routing_id = int_of(routing, "routing_id").unwrap_or(0);
    if routing_id <= 0
        || int_of(routing, "material_id") != Some(material_id)
        || routing.get("tenant_id").and_then(Value::as_str) != Some(tenant)
        || int_of(routing, "is_current") != Some(1)
        || int_of(routing, "status") != Some(1)
        || routing.get("del_flag").and_then(Value::as_str) != Some("0")
    {
        return Err(util::conflict(loc, "prd.work.release_routing_invalid"));
    }
    if let Some(bound) = bom_routing_id {
        if bound != routing_id {
            return Err(util::conflict(loc, "prd.work.release_routing_conflict"));
        }
    }
    Ok(Some(routing_id))
}

/// 下达前核实 MRP 来源需求（仅 MATERIAL_REQUIREMENT 来源）。
async fn resolve_source_requirement(
    conn: &mut PgConnection,
    tenant: &str,
    wo: &Value,
    loc: Locale,
) -> Result<Option<Value>, ApiError> {
    if wo.get("source_type").and_then(Value::as_str) != Some("MATERIAL_REQUIREMENT") {
        return Ok(None);
    }
    let (Some(source_id), Some(plan_id)) = (int_of(wo, "source_id"), int_of(wo, "plan_id")) else {
        return Err(util::conflict(loc, "prd.work.release_req_incomplete"));
    };
    let req = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM prd_material_requirement \
         WHERE tenant_id = $1 AND requirement_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(tenant), util::opt(source_id)],
    )
    .await?
    .filter(|r| int_of(r, "plan_id") == Some(plan_id))
    .ok_or_else(|| util::conflict(loc, "prd.work.release_req_mismatch"))?;
    Ok(Some(req))
}

async fn lock_prepared_issues(conn: &mut PgConnection, tenant: &str, wo_id: i64) -> Result<Vec<Value>, ApiError> {
    util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM wm_production_issue \
         WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND issue_type = 'NORMAL' \
         ORDER BY issue_id FOR UPDATE) t",
        &[util::opt(tenant), util::opt(wo_id)],
    )
    .await
    .map_err(ApiError::from)
}

/// 核对已存在的普通领料单与原需求行一致（缺单、重复、物料/单位/应领/已领不一致均拒绝）。
async fn require_prepared_issue_lines(
    conn: &mut PgConnection,
    tenant: &str,
    _wo: &Value,
    requirement: &Value,
    heads: &[Value],
    loc: Locale,
) -> Result<(), ApiError> {
    if heads.len() != 1 {
        return Err(util::conflict(loc, "prd.work.issue_heads_invalid"));
    }
    let issue_id = int_of(&heads[0], "issue_id").unwrap_or(0);
    let lines = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, requirement_detail_id, material_id, base_uom_id, \
            required_qty::text AS required_qty, issued_qty::text AS issued_qty FROM wm_production_issue_line \
         WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) ORDER BY line_id FOR UPDATE) t",
        &[util::opt(tenant), util::opt(issue_id)],
    )
    .await?;
    let details = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT detail_id, material_id, unit, required_quantity::text AS required_quantity, \
            issued_quantity::text AS issued_quantity FROM prd_material_requirement_detail \
         WHERE tenant_id = $1 AND requirement_id = CAST($2 AS bigint) AND COALESCE(backflush_flag, 0) = 0 \
         ORDER BY detail_id FOR UPDATE) t",
        &[util::opt(tenant), util::opt(int_of(requirement, "requirement_id").unwrap_or(0))],
    )
    .await?;
    let mut by_id: Map<String, Value> = Map::new();
    for d in &details {
        if let Some(did) = int_of(d, "detail_id") {
            by_id.insert(did.to_string(), d.clone());
        }
    }
    for line in &lines {
        let did = int_of(line, "requirement_detail_id").unwrap_or(0).to_string();
        let Some(detail) = by_id.remove(&did) else {
            return Err(util::conflict(loc, "prd.work.issue_lines_mismatch"));
        };
        let same = int_of(line, "material_id") == int_of(&detail, "material_id")
            && line.get("base_uom_id").and_then(Value::as_str)
                == detail.get("unit").and_then(Value::as_str)
            && dec_of(line, "required_qty") == dec_of(&detail, "required_quantity")
            && dec_of(line, "issued_qty") == dec_of(&detail, "issued_quantity");
        if !same {
            return Err(util::conflict(loc, "prd.work.issue_lines_mismatch"));
        }
    }
    if lines.is_empty() || !by_id.is_empty() {
        return Err(util::conflict(loc, "prd.work.issue_lines_missing"));
    }
    Ok(())
}

/// 下达（或独立备料）按已核验需求创建生产领料单（排除倒冲物料；无行则不留空单）。
async fn create_production_issue(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    wo: &Value,
    requirement: &Value,
    loc: Locale,
) -> Result<(), ApiError> {
    if int_of(wo, "backflush_flag") == Some(1) {
        return Ok(());
    }
    let wo_id = int_of(wo, "wo_id").unwrap_or(0);
    let prepared = lock_prepared_issues(conn, tenant, wo_id).await?;
    if !prepared.is_empty() {
        return require_prepared_issue_lines(conn, tenant, wo, requirement, &prepared, loc).await;
    }
    let details = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT detail_id, material_id, material_code, material_name, material_spec, \
            unit, bom_quantity::text AS bom_quantity, loss_rate::text AS loss_rate, required_quantity::text AS required_quantity, \
            COALESCE(backflush_flag, 0) AS backflush_flag FROM prd_material_requirement_detail \
         WHERE tenant_id = $1 AND requirement_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY detail_id) t",
        &[util::opt(tenant), util::opt(int_of(requirement, "requirement_id").unwrap_or(0))],
    )
    .await?;
    let issue_id = util::next_id(conn, "wm_production_issue", "issue_id").await?;
    let issue_code = util::next_doc_no(conn, "wm_production_issue", "issue_code", &format!("PI{}", today_compact())).await?;
    util::exec(
        conn,
        "INSERT INTO wm_production_issue (issue_id, issue_code, wo_id, wo_no, issue_date, status, issue_type, remark, \
            tenant_id, del_flag, create_by, create_time) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, now(), 'CREATED', 'NORMAL', $5, $6, '0', CAST($7 AS bigint), now())",
        &[
            util::opt(issue_id),
            Some(issue_code),
            util::opt(wo_id),
            wo.get("wo_no").and_then(Value::as_str).map(str::to_string),
            Some("工单下达自动生成；原料领料仓库待人工选择".to_string()),
            util::opt(tenant),
            util::opt(user_id),
        ],
    )
    .await?;
    let mut has_lines = false;
    let mut total_qty: i128 = 0;
    for detail in &details {
        if int_of(detail, "backflush_flag") == Some(1) {
            continue;
        }
        let line_id = util::next_id(conn, "wm_production_issue_line", "line_id").await?;
        let required = dec_of(detail, "required_quantity");
        util::exec(
            conn,
            "INSERT INTO wm_production_issue_line (line_id, issue_id, material_id, material_code, material_name, material_spec, \
                base_uom_id, quantity, bom_qty, loss_rate, required_qty, issued_qty, current_qty, short_qty, \
                requirement_detail_id, line_status, tenant_id, del_flag, create_by, create_time) \
             VALUES (CAST($1 AS bigint), CAST($2 AS bigint), CAST($3 AS bigint), $4, $5, $6, $7, CAST($8 AS numeric), \
                CAST($9 AS numeric), CAST($10 AS numeric), CAST($11 AS numeric), 0, CAST($11 AS numeric), CAST($11 AS numeric), \
                CAST($12 AS bigint), 'PENDING', $13, '0', CAST($14 AS bigint), now())",
            &[
                util::opt(line_id),
                util::opt(issue_id),
                util::opt(int_of(detail, "material_id").unwrap_or(0)),
                detail.get("material_code").and_then(Value::as_str).map(str::to_string),
                detail.get("material_name").and_then(Value::as_str).map(str::to_string),
                detail.get("material_spec").and_then(Value::as_str).map(str::to_string),
                detail.get("unit").and_then(Value::as_str).map(str::to_string),
                Some(qty_text(required)),
                detail.get("bom_quantity").and_then(Value::as_str).map(str::to_string),
                detail.get("loss_rate").and_then(Value::as_str).map(str::to_string),
                Some(qty_text(required)),
                detail.get("detail_id").and_then(util::value_as_i64).map(|v| v.to_string()),
                util::opt(tenant),
                util::opt(user_id),
            ],
        )
        .await?;
        total_qty += required;
        has_lines = true;
    }
    if has_lines {
        util::exec(
            conn,
            "UPDATE wm_production_issue SET total_qty = CAST($2 AS numeric), update_time = now() WHERE issue_id = CAST($1 AS bigint)",
            &[util::opt(issue_id), Some(qty_text(total_qty))],
        )
        .await?;
    } else {
        util::exec(
            conn,
            "DELETE FROM wm_production_issue WHERE issue_id = CAST($1 AS bigint)",
            &[util::opt(issue_id)],
        )
        .await?;
    }
    Ok(())
}

/// 写入原始派发快照（wm_trace_outbox，PRD_PENDING）。
async fn enqueue_dispatch(
    conn: &mut PgConnection,
    tenant: &str,
    wo: &Value,
    routing_id: Option<i64>,
    loc: Locale,
) -> Result<(), ApiError> {
    let wo_id = int_of(wo, "wo_id").unwrap_or(0);
    let event_id = format!("PRD_WO_{tenant}_{wo_id}");
    let tenant_num: i64 = tenant.trim().parse::<i64>().unwrap_or(0);
    let payload = json!({
        "messageId": event_id,
        "sourceModule": "ERP",
        "timestamp": chrono::Utc::now().timestamp_millis(),
        "woId": wo_id,
        "woNo": wo.get("wo_no"),
        "materialId": wo.get("material_id"),
        "materialCode": wo.get("material_code"),
        "materialName": wo.get("material_name"),
        "plannedQty": wo.get("planned_qty").and_then(|v| util::parse_decimal(v, 6)).map(qty_text),
        "plannedStartDate": wo.get("plan_start_date"),
        "plannedEndDate": wo.get("plan_end_date"),
        "workshopId": wo.get("workshop_id"),
        "bomId": wo.get("bom_id"),
        "bomVersion": wo.get("bom_version"),
        "routingId": routing_id,
        "clientId": wo.get("client_id"),
        "clientName": wo.get("client_name"),
        "customerProductCode": wo.get("customer_product_code"),
        "tenantId": tenant_num,
    });
    let payload_text = payload.to_string();
    let hash = sha_hex(&payload_text);
    let inserted = util::exec(
        conn,
        "INSERT INTO wm_trace_outbox (event_id, tenant_id, source_module, aggregate_type, aggregate_id, aggregate_version, \
            event_type, schema_version, payload, content_hash, status, created_at, updated_at) \
         VALUES ($1, $2, 'ERP_PRD', 'PRD_WORK_ORDER', CAST($3 AS bigint), 1, $4, 1, $5, $6, 'PRD_PENDING', now(), now()) \
         ON CONFLICT (event_id) DO NOTHING",
        &[
            Some(event_id),
            util::opt(tenant),
            util::opt(wo_id),
            Some(DISPATCH_EVENT.to_string()),
            Some(payload_text),
            Some(hash),
        ],
    )
    .await?;
    let _ = inserted;
    let _ = loc;
    Ok(())
}

pub async fn work_release(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WorkQuery>,
    Path(wo_id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:work:edit", "prd:wo:release"], loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let wo = load_wo(conn, &auth.tenant_id, wo_id, true, loc).await?;
    let status = wo.get("wo_status").and_then(Value::as_str).unwrap_or("").to_string();
    if status != "CREATED" && status != "APPROVED" {
        return Err(util::conflict(loc, "prd.work.release_status"));
    }
    if let Some(plan_id) = int_of(&wo, "plan_id") {
        let planned = dec_of(&wo, "planned_qty");
        let source = resolve_plan_source(conn, &auth.tenant_id, plan_id, Some(planned), true, loc).await?;
        validate_plan_source(
            &source,
            wo.get("source_type").and_then(Value::as_str),
            int_of(&wo, "source_id"),
            int_of(&wo, "source_line_id"),
            int_of(&wo, "material_id"),
            int_of(&wo, "unit_id"),
            int_of(&wo, "bom_id"),
            wo.get("bom_version").and_then(Value::as_str),
            loc,
        )?;
    }
    let source_requirement = resolve_source_requirement(conn, &auth.tenant_id, &wo, loc).await?;
    let routing_id = resolve_routing_on_release(conn, &auth.tenant_id, &wo, loc).await?;
    if let Some(mid) = int_of(&wo, "material_id") {
        freeze_number_rules(conn, &auth.tenant_id, wo_id, mid, loc).await?;
    }
    let claimed = util::exec(
        conn,
        "UPDATE prd_work_order SET wo_status = 'RELEASED', update_by = CAST($4 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND wo_status = $3 AND del_flag = '0'",
        &[util::opt(&auth.tenant_id), util::opt(wo_id), Some(status.clone()), util::opt(auth.user_id)],
    )
    .await?;
    if claimed != 1 {
        return Err(util::conflict(loc, "prd.work.status_changed"));
    }
    if let Some(req) = source_requirement.as_ref() {
        create_production_issue(conn, &auth.tenant_id, auth.user_id, &wo, req, loc).await?;
    }
    enqueue_dispatch(conn, &auth.tenant_id, &wo, routing_id, loc).await?;
    tx.commit().await?;
    Ok(ok(Value::Null))
}

// ---------------------------------------------------------------------------
// 七、MES 接收进度与重投（mes-receipt / mes-dispatch/retry）
// ---------------------------------------------------------------------------

fn receipt_pending(status: &str, retryable: bool, message: String) -> Value {
    json!({"status": status, "mesWoId": Value::Null, "woNo": Value::Null, "retryable": retryable, "message": message})
}

async fn has_dead_letter(conn: &mut PgConnection, event_id: &str) -> bool {
    if !table_exists(conn, "mq_dead_letter_record").await {
        return false;
    }
    util::scalar(
        conn,
        "SELECT status FROM mq_dead_letter_record WHERE message_id = $1 AND routing_key = 'mes.workorder.release' \
         ORDER BY create_time DESC NULLS LAST, id DESC LIMIT 1",
        &[Some(event_id.to_string())],
    )
    .await
    .ok()
    .flatten()
    .as_deref()
        == Some("PENDING")
}

async fn receipt_for(conn: &mut PgConnection, tenant: &str, wo: &Value, loc: Locale) -> Result<Value, ApiError> {
    let wo_id = int_of(wo, "wo_id").unwrap_or(0);
    if let Some(mes) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT mes_wo_id, wo_no FROM pro_work_order \
         WHERE tenant_id = $1 AND erp_wo_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY mes_wo_id LIMIT 1) t",
        &[util::opt(tenant), util::opt(wo_id)],
    )
    .await?
    {
        return Ok(json!({
            "status": "RECEIVED",
            "mesWoId": mes.get("mes_wo_id"),
            "woNo": mes.get("wo_no"),
            "retryable": false,
            "message": zh("prd.work.msg_received"),
        }));
    }
    let event_id = format!("PRD_WO_{tenant}_{wo_id}");
    let state = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT status, attempts, last_error, \
            (next_attempt_at IS NULL OR next_attempt_at <= now()) AS retry_ready \
         FROM wm_trace_outbox WHERE event_id = $1 AND event_type = $2 AND tenant_id = $3 AND aggregate_id = CAST($4 AS bigint)) t",
        &[
            Some(event_id.clone()),
            Some(DISPATCH_EVENT.to_string()),
            util::opt(tenant),
            util::opt(wo_id),
        ],
    )
    .await?;
    let Some(state) = state else {
        return Ok(receipt_pending("NO_DISPATCH", false, zh("prd.work.msg_no_dispatch")));
    };
    let st = state.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    if st == "PRD_WITHDRAWN" {
        return Ok(receipt_pending("WITHDRAWN", false, zh("prd.work.msg_withdrawn")));
    }
    if st == "PRD_PENDING" {
        let has_error = state.get("last_error").map(|v| !v.is_null()).unwrap_or(false);
        return Ok(receipt_pending(
            "PENDING",
            false,
            if has_error { zh("prd.work.msg_pending_retry") } else { zh("prd.work.msg_pending") },
        ));
    }
    let retry_ready = state.get("retry_ready").and_then(Value::as_bool).unwrap_or(false);
    let wo_status = wo.get("wo_status").and_then(Value::as_str).unwrap_or("");
    let retryable = retry_ready && (wo_status == "RELEASED" || wo_status == "IN_PROGRESS");
    if retry_ready && has_dead_letter(conn, &event_id).await {
        return Ok(receipt_pending("FAILED", retryable, zh("prd.work.msg_failed")));
    }
    let _ = loc;
    Ok(receipt_pending("AWAITING_MES", retryable, zh("prd.work.msg_awaiting")))
}

pub async fn work_mes_receipt(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WorkQuery>,
    Path(wo_id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:work:query", "prd:work:list", "prd:wo:list"], loc)?;
    let mut conn = state.pool.acquire().await?;
    let wo = load_wo(&mut conn, &auth.tenant_id, wo_id, false, loc).await?;
    let receipt = receipt_for(&mut conn, &auth.tenant_id, &wo, loc).await?;
    Ok(ok(receipt))
}

pub async fn work_mes_retry(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WorkQuery>,
    Path(wo_id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:work:edit", "prd:wo:edit"], loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let wo = load_wo(conn, &auth.tenant_id, wo_id, true, loc).await?;
    let current = receipt_for(conn, &auth.tenant_id, &wo, loc).await?;
    if current.get("status").and_then(Value::as_str) == Some("RECEIVED") {
        tx.commit().await?;
        return Ok(ok(current));
    }
    if current.get("retryable").and_then(Value::as_bool) != Some(true) {
        return Err(util::conflict(loc, "prd.work.msg_retry_blocked"));
    }
    let event_id = format!("PRD_WO_{}_{}", auth.tenant_id, wo_id);
    let requeued = util::exec(
        conn,
        "UPDATE wm_trace_outbox SET status = 'PRD_PENDING', next_attempt_at = NULL, last_error = NULL, updated_at = now() \
         WHERE event_id = $1 AND event_type = $2 AND tenant_id = $3 AND aggregate_id = CAST($4 AS bigint) \
           AND status = 'PRD_SENT' AND (next_attempt_at IS NULL OR next_attempt_at <= now())",
        &[
            Some(event_id),
            Some(DISPATCH_EVENT.to_string()),
            util::opt(&auth.tenant_id),
            util::opt(wo_id),
        ],
    )
    .await?;
    if requeued != 1 {
        return Err(util::conflict(loc, "prd.work.msg_retry_blocked"));
    }
    let refreshed = receipt_for(conn, &auth.tenant_id, &wo, loc).await?;
    tx.commit().await?;
    Ok(ok(refreshed))
}

// ---------------------------------------------------------------------------
// 八、开工 / 完工 / 关闭
// ---------------------------------------------------------------------------

pub async fn work_start(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WorkQuery>,
    Path(wo_id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:work:edit", "prd:wo:start"], loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let wo = load_wo(conn, &auth.tenant_id, wo_id, true, loc).await?;
    if wo.get("wo_status").and_then(Value::as_str) != Some("RELEASED") {
        return Err(util::conflict(loc, "prd.work.start_status"));
    }
    if int_of(&wo, "backflush_flag") != Some(1) {
        let issue_count = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM wm_production_issue WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND del_flag = '0'",
            &[util::opt(&auth.tenant_id), util::opt(wo_id)],
        )
        .await?
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);
        if issue_count == 0 {
            return Err(util::conflict(loc, "prd.work.start_issue_missing"));
        }
    }
    let moved = util::exec(
        conn,
        "UPDATE prd_work_order SET wo_status = 'IN_PROGRESS', actual_start_date = now(), update_by = CAST($3 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND wo_status = 'RELEASED' AND del_flag = '0'",
        &[util::opt(&auth.tenant_id), util::opt(wo_id), util::opt(auth.user_id)],
    )
    .await?;
    if moved != 1 {
        return Err(util::conflict(loc, "prd.work.status_changed"));
    }
    tx.commit().await?;
    Ok(ok(Value::Null))
}

/// 普通完工回写销售行累计产量（简化口径：物料一致且不超订购数量）。
async fn writeback_sales_progress(
    conn: &mut PgConnection,
    tenant: &str,
    order_line_id: i64,
    material_id: i64,
    good: i128,
    loc: Locale,
) -> Result<(), ApiError> {
    let line = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, material_id, ordered_qty::text AS ordered_qty, \
            production_qty::text AS production_qty, production_base_qty::text AS production_base_qty, line_status \
         FROM so_sales_order_line WHERE tenant_id = $1 AND line_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(tenant), util::opt(order_line_id)],
    )
    .await?
    .filter(|l| int_of(l, "material_id") == Some(material_id))
    .ok_or_else(|| util::conflict(loc, "prd.work.sales_line_changed"))?;
    let previous = match line.get("production_base_qty") {
        Some(v) if !v.is_null() => dec_of(&line, "production_base_qty"),
        _ => dec_of(&line, "production_qty"),
    };
    let basic = previous + good;
    let ordered = dec_of(&line, "ordered_qty");
    if ordered > 0 && basic > ordered {
        return Err(util::conflict(loc, "prd.work.sales_over_production"));
    }
    util::exec(
        conn,
        "UPDATE so_sales_order_line SET production_qty = CAST($3 AS numeric), production_base_qty = CAST($3 AS numeric), \
            update_time = now() WHERE tenant_id = $1 AND line_id = CAST($2 AS bigint)",
        &[util::opt(tenant), util::opt(order_line_id), Some(qty_text(basic))],
    )
    .await?;
    Ok(())
}

pub async fn work_complete(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WorkQuery>,
    Path(wo_id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:work:edit", "prd:wo:complete"], loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let wo = load_wo(conn, &auth.tenant_id, wo_id, true, loc).await?;
    let status = wo.get("wo_status").and_then(Value::as_str).unwrap_or("").to_string();
    // 已进行阶段入库的工单须由 MES 最终完工清单结算
    let stage = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM wm_production_recpt WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) \
         AND stage_source_id IS NOT NULL",
        &[util::opt(&auth.tenant_id), util::opt(wo_id)],
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(0);
    if stage > 0 {
        return Err(util::conflict(loc, "prd.work.stage_receipt_locked"));
    }
    if status != "COMPLETED" && status != "CLOSED" {
        let event_id = format!("PRD_WO_{}_{}", auth.tenant_id, wo_id);
        let dispatched = util::scalar(
            conn,
            "SELECT event_id FROM wm_trace_outbox WHERE event_id = $1 AND event_type = $2 AND tenant_id = $3 \
               AND aggregate_id = CAST($4 AS bigint) AND status <> 'PRD_WITHDRAWN' FOR UPDATE",
            &[
                Some(event_id),
                Some(DISPATCH_EVENT.to_string()),
                util::opt(&auth.tenant_id),
                util::opt(wo_id),
            ],
        )
        .await?;
        if dispatched.is_some() {
            return Err(util::conflict(loc, "prd.work.complete_dispatch_blocked"));
        }
        let accepted = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM pro_work_order WHERE tenant_id = $1 AND erp_wo_id = CAST($2 AS bigint) AND del_flag = '0'",
            &[util::opt(&auth.tenant_id), util::opt(wo_id)],
        )
        .await?
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);
        if accepted > 0 {
            return Err(util::conflict(loc, "prd.work.mes_received"));
        }
    }
    // 父工单锁下当前读已审核实绩及未办结报工
    let reports = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT report_no, report_status, reported_qty::text AS reported_qty, \
            good_qty::text AS good_qty, scrap_qty::text AS scrap_qty FROM prd_work_report \
         WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) \
           AND (report_status = 'APPROVED' OR (report_status = 'SUBMITTED' AND del_flag = '0')) \
         ORDER BY report_id FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(wo_id)],
    )
    .await?;
    let mut reported: i128 = 0;
    let mut good: i128 = 0;
    let mut scrap: i128 = 0;
    for report in &reports {
        if report.get("report_status").and_then(Value::as_str) != Some("APPROVED") {
            return Err(util::conflict(loc, "prd.work.complete_pending_report"));
        }
        let row_reported = dec_of(report, "reported_qty");
        let row_good = dec_of(report, "good_qty");
        let row_scrap = dec_of(report, "scrap_qty");
        if row_reported <= 0 || row_good < 0 || row_scrap < 0 || row_reported != row_good + row_scrap {
            return Err(util::conflict_msg(
                loc,
                "prd.work.complete_report_qty_invalid",
                report.get("report_no").and_then(Value::as_str).unwrap_or(""),
            ));
        }
        reported += row_reported;
        good += row_good;
        scrap += row_scrap;
    }
    if reported > 0 {
        let completed = dec_of(&wo, "completed_qty");
        let wo_scrap = dec_of(&wo, "scrap_qty");
        let planned = dec_of(&wo, "planned_qty");
        if reported != completed || scrap != wo_scrap || reported > planned {
            return Err(util::conflict_msg(
                loc,
                "prd.work.complete_qty_mismatch",
                wo.get("wo_no").and_then(Value::as_str).unwrap_or(""),
            ));
        }
        if (status == "COMPLETED" || status == "CLOSED")
            && wo.get("actual_end_date").map(|v| !v.is_null()).unwrap_or(false)
        {
            tx.commit().await?;
            return Ok(ok(Value::Null));
        }
        let affected = util::exec(
            conn,
            "UPDATE prd_work_order SET wo_status = 'COMPLETED', actual_end_date = now(), \
                update_by = CAST($4 AS bigint), update_time = now() \
             WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND wo_status = $3 AND del_flag = '0'",
            &[util::opt(&auth.tenant_id), util::opt(wo_id), Some(status.clone()), util::opt(auth.user_id)],
        )
        .await?;
        if affected != 1 {
            return Err(util::conflict(loc, "prd.work.complete_already"));
        }
        // 计划与销售回写、计划自动完工
        if let Some(plan_id) = int_of(&wo, "plan_id") {
            let plan = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT plan_id, plan_no, tenant_id, status, order_line_id \
                 FROM prd_production_plan WHERE tenant_id = $1 AND plan_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
                &[util::opt(&auth.tenant_id), util::opt(plan_id)],
            )
            .await?
            .filter(|p| p.get("tenant_id").and_then(Value::as_str) == Some(auth.tenant_id.as_str()))
            .ok_or_else(|| util::conflict(loc, "prd.work.plan_invalid"))?;
            if let Some(line_id) = int_of(&plan, "order_line_id") {
                if good > 0 {
                    if let Some(mid) = int_of(&wo, "material_id") {
                        writeback_sales_progress(conn, &auth.tenant_id, line_id, mid, good, loc).await?;
                    }
                }
            }
            if plan.get("status").and_then(Value::as_str) == Some("RELEASED") {
                let unfinished = util::scalar(
                    conn,
                    "SELECT COUNT(*)::text FROM prd_work_order WHERE tenant_id = $1 AND plan_id = CAST($2 AS bigint) \
                       AND del_flag = '0' AND wo_status NOT IN ('COMPLETED', 'CLOSED')",
                    &[util::opt(&auth.tenant_id), util::opt(plan_id)],
                )
                .await?
                .and_then(|v| v.parse::<i64>().ok())
                .unwrap_or(0);
                if unfinished == 0 {
                    util::exec(
                        conn,
                        "UPDATE prd_production_plan SET status = 'COMPLETED', update_time = now() \
                         WHERE tenant_id = $1 AND plan_id = CAST($2 AS bigint) AND status = 'RELEASED'",
                        &[util::opt(&auth.tenant_id), util::opt(plan_id)],
                    )
                    .await?;
                }
            }
        }
        // 普通完工异步过账意图（PRD_COMPLETE_PENDING）
        let event_id = format!("PRD_COMPLETE_{}_{}", auth.tenant_id, wo_id);
        let tenant_num: i64 = auth.tenant_id.trim().parse::<i64>().unwrap_or(0);
        let payload = json!({
            "messageId": event_id,
            "woId": wo_id,
            "woNo": wo.get("wo_no"),
            "completionQty": qty_text(good),
            "materialId": wo.get("material_id"),
            "materialCode": wo.get("material_code"),
            "materialName": wo.get("material_name"),
            "workshopId": wo.get("workshop_id"),
            "sourceModule": "prd",
            "tenantId": tenant_num,
        });
        let payload_text = payload.to_string();
        let hash = sha_hex(&payload_text);
        util::exec(
            conn,
            "INSERT INTO wm_trace_outbox (event_id, tenant_id, source_module, aggregate_type, aggregate_id, aggregate_version, \
                event_type, schema_version, payload, content_hash, status, created_at, updated_at) \
             VALUES ($1, $2, 'ERP_PRD', 'PRD_WORK_ORDER_COMPLETION', CAST($3 AS bigint), 1, $4, 1, $5, $6, 'PRD_COMPLETE_PENDING', now(), now()) \
             ON CONFLICT (event_id) DO NOTHING",
            &[
                Some(event_id),
                util::opt(&auth.tenant_id),
                util::opt(wo_id),
                Some(COMPLETION_EVENT.to_string()),
                Some(payload_text),
                Some(hash),
            ],
        )
        .await?;
    } else {
        if dec_of(&wo, "completed_qty") != 0 || dec_of(&wo, "scrap_qty") != 0 {
            return Err(util::conflict(loc, "prd.work.complete_has_qty_no_report"));
        }
        return Err(util::conflict(loc, "prd.work.complete_no_report"));
    }
    tx.commit().await?;
    Ok(ok(Value::Null))
}

pub async fn work_close(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WorkQuery>,
    Path(wo_id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:work:edit", "prd:wo:close"], loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let wo = load_wo(conn, &auth.tenant_id, wo_id, true, loc).await?;
    let status = wo.get("wo_status").and_then(Value::as_str).unwrap_or("").to_string();
    if status == "CLOSED" {
        tx.commit().await?;
        return Ok(ok(Value::Null));
    }
    if status == "COMPLETED" {
        let posting = util::scalar(
            conn,
            "SELECT status FROM wm_trace_outbox WHERE tenant_id = $1 AND event_type = $2 \
             AND aggregate_id = CAST($3 AS bigint) ORDER BY created_at DESC NULLS LAST LIMIT 1",
            &[util::opt(&auth.tenant_id), Some(COMPLETION_EVENT.to_string()), util::opt(wo_id)],
        )
        .await?
        .filter(|v| v != "PRD_COMPLETE_APPLIED");
        if posting.is_some() {
            return Err(util::conflict(loc, "prd.work.close_posting_pending"));
        }
    } else {
        let has_stage = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM wm_production_recpt WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) \
             AND stage_source_id IS NOT NULL",
            &[util::opt(&auth.tenant_id), util::opt(wo_id)],
        )
        .await?
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0)
            > 0;
        let reason = close_block_reason(
            &status,
            wo.get("source_type").and_then(Value::as_str).unwrap_or(""),
            has_stage,
            wo.get("actual_start_date").map(|v| !v.is_null()).unwrap_or(false),
            wo.get("actual_end_date").map(|v| !v.is_null()).unwrap_or(false),
            dec_of(&wo, "completed_qty"),
            dec_of(&wo, "scrap_qty"),
            dec_of(&wo, "issued_qty"),
        );
        if let Some(key) = reason {
            return Err(util::conflict(loc, key));
        }
        let accepted = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM pro_work_order WHERE tenant_id = $1 AND erp_wo_id = CAST($2 AS bigint) AND del_flag = '0'",
            &[util::opt(&auth.tenant_id), util::opt(wo_id)],
        )
        .await?
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);
        if accepted > 0 {
            return Err(util::conflict(loc, "prd.work.mes_received"));
        }
        // 撤回尚未领取的派发
        let event_id = format!("PRD_WO_{}_{}", auth.tenant_id, wo_id);
        util::exec(
            conn,
            "UPDATE wm_trace_outbox SET status = 'PRD_WITHDRAWN', next_attempt_at = NULL, updated_at = now() \
             WHERE event_id = $1 AND event_type = $2 AND tenant_id = $3 AND aggregate_id = CAST($4 AS bigint) \
               AND status = 'PRD_PENDING' AND attempts = 0 AND lease_owner IS NULL",
            &[
                Some(event_id.clone()),
                Some(DISPATCH_EVENT.to_string()),
                util::opt(&auth.tenant_id),
                util::opt(wo_id),
            ],
        )
        .await?;
        let remaining = util::scalar(
            conn,
            "SELECT event_id FROM wm_trace_outbox WHERE event_id = $1 AND event_type = $2 AND tenant_id = $3 \
               AND aggregate_id = CAST($4 AS bigint) AND status <> 'PRD_WITHDRAWN' FOR UPDATE",
            &[
                Some(event_id),
                Some(DISPATCH_EVENT.to_string()),
                util::opt(&auth.tenant_id),
                util::opt(wo_id),
            ],
        )
        .await?;
        if remaining.is_some() {
            return Err(util::conflict(loc, "prd.work.close_dispatch_unconfirmed"));
        }
    }
    let closed = util::exec(
        conn,
        "UPDATE prd_work_order SET wo_status = 'CLOSED', update_by = CAST($4 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND wo_status = $3 AND del_flag = '0'",
        &[util::opt(&auth.tenant_id), util::opt(wo_id), Some(status.clone()), util::opt(auth.user_id)],
    )
    .await?;
    if closed != 1 {
        return Err(util::conflict(loc, "prd.work.status_changed"));
    }
    tx.commit().await?;
    Ok(ok(Value::Null))
}

// ---------------------------------------------------------------------------
// 九、审批提交 / 流程实例 / 编号规则补绑
// ---------------------------------------------------------------------------

pub async fn work_submit(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WorkQuery>,
    Path(wo_id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:work:edit", "prd:wo:edit"], loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let wo = load_wo(conn, &auth.tenant_id, wo_id, true, loc).await?;
    if wo.get("wo_status").and_then(Value::as_str) != Some("CREATED") {
        return Err(util::conflict(loc, "prd.work.submit_status"));
    }
    let explicit = q.select_flow_id.as_deref().map(str::trim).filter(|v| !v.is_empty()).map(str::to_string);
    let chosen = match explicit {
        Some(v) => v,
        None => int_of(&wo, "select_flow_id").map(|v| v.to_string())
            .ok_or_else(|| util::bad(loc, "prd.work.flow_required"))?,
    };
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
        return Err(util::conflict(loc, "prd.work.flow_none"));
    }
    if !definitions.iter().any(|d| d == &chosen) {
        return Err(util::conflict(loc, "prd.work.flow_invalid"));
    }
    let flow_id = chosen.parse::<i64>().unwrap_or(0);
    let updated = util::exec(
        conn,
        "UPDATE prd_work_order SET wo_status = 'APPROVING', select_flow_id = CAST($3 AS bigint), \
            update_by = CAST($4 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND wo_status = 'CREATED' AND del_flag = '0'",
        &[
            util::opt(&auth.tenant_id),
            util::opt(wo_id),
            util::opt(flow_id),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    if updated != 1 {
        return Err(util::conflict(loc, "prd.work.status_changed"));
    }
    let instance = format!("WO-{wo_id}-{flow_id}");
    util::exec(
        conn,
        "INSERT INTO wf_my_business (process_definition_key, process_instance_id, title, data_id, service_impl_name, \
            proposer, act_status, tenant_id, create_by, create_time) \
         VALUES ('prdWorkOrderService', $2, $3, $4, 'prdWorkOrderService', $5, 'SUBMITTED', $6, $7, now()) \
         ON CONFLICT (data_id) DO UPDATE SET process_instance_id = EXCLUDED.process_instance_id, act_status = 'SUBMITTED', \
            update_time = now()",
        &[
            util::opt(&auth.tenant_id),
            Some(instance.clone()),
            wo.get("wo_no").and_then(Value::as_str).map(str::to_string),
            Some(wo_id.to_string()),
            Some(auth.user_name.clone()),
            util::opt(&auth.tenant_id),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    tx.commit().await?;
    Ok(ok(json!({"wo_id": wo_id, "status": "APPROVING", "select_flow_id": flow_id, "proc_ins_id": instance})))
}

pub async fn work_proc(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WorkQuery>,
    Path(wo_id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:work:query", "prd:work:list", "prd:wo:list"], loc)?;
    let mut conn = state.pool.acquire().await?;
    let exists = util::scalar(
        &mut conn,
        "SELECT COUNT(*)::text FROM prd_work_order WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND del_flag = '0'",
        &[util::opt(&auth.tenant_id), util::opt(wo_id)],
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(0);
    if exists == 0 {
        return Ok(ok(Value::Null));
    }
    let instance = util::scalar(
        &mut conn,
        "SELECT process_instance_id FROM wf_my_business WHERE tenant_id = $1 AND data_id = $2 \
         AND service_impl_name = 'prdWorkOrderService' ORDER BY create_time DESC NULLS LAST LIMIT 1",
        &[util::opt(&auth.tenant_id), Some(wo_id.to_string())],
    )
    .await?;
    Ok(ok(instance.map(Value::String).unwrap_or(Value::Null)))
}

pub async fn work_bind_trace_number_rules(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WorkQuery>,
    Path(wo_id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:work:edit", "prd:wo:edit"], loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let wo = load_wo(conn, &auth.tenant_id, wo_id, true, loc).await?;
    let status = wo.get("wo_status").and_then(Value::as_str).unwrap_or("");
    if !matches!(status, "RELEASED" | "IN_PROGRESS" | "PAUSED") {
        return Err(util::conflict(loc, "prd.work.trace_status"));
    }
    let mid = int_of(&wo, "material_id").ok_or_else(|| util::conflict(loc, "prd.work.material_missing"))?;
    freeze_number_rules(conn, &auth.tenant_id, wo_id, mid, loc).await?;
    tx.commit().await?;
    Ok(ok(Value::Null))
}

// ---------------------------------------------------------------------------
// 十、独立备料（prepare-issue）与直接组件补链（direct-component-link）
// ---------------------------------------------------------------------------

struct FrozenComponent {
    wo_id: i64,
    mes_wo_id: i64,
    root_material_id: i64,
    bom_id: i64,
    frozen_line_id: i64,
    bom_detail_id: i64,
    material_id: i64,
    planned_qty: i128,
    unit_qty: i128,
    loss_rate: i128,
    gross_unit_qty: i128,
    sequence: i64,
}

fn frozen_from_row(row: &Value) -> Option<FrozenComponent> {
    Some(FrozenComponent {
        wo_id: int_of(row, "erp_wo_id")?,
        mes_wo_id: int_of(row, "mes_wo_id")?,
        root_material_id: int_of(row, "root_material_id")?,
        bom_id: int_of(row, "bom_id")?,
        frozen_line_id: int_of(row, "wo_bom_line_id")?,
        bom_detail_id: int_of(row, "bom_detail_id")?,
        material_id: int_of(row, "child_material_id")?,
        planned_qty: dec_of(row, "planned_qty"),
        unit_qty: dec_of(row, "quantity_per_parent"),
        loss_rate: dec_of(row, "loss_rate"),
        gross_unit_qty: dec_of(row, "total_quantity"),
        sequence: int_of(row, "sequence_num")?,
    })
}

fn independent_issue_supported(wo: &Value) -> bool {
    int_of(wo, "plan_id").is_none()
        && int_of(wo, "bom_id").is_some()
        && int_of(wo, "backflush_flag") != Some(1)
        && matches!(wo.get("source_type").and_then(Value::as_str), Some("MANUAL") | Some(SUPPLEMENT_SOURCE))
}

async fn read_frozen_for_issue(
    conn: &mut PgConnection,
    tenant: &str,
    wo_id: i64,
    loc: Locale,
) -> Result<Vec<FrozenComponent>, ApiError> {
    let rows = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT w.mes_wo_id, w.erp_wo_id, w.material_id AS root_material_id, \
            w.planned_qty::text AS planned_qty, l.wo_bom_line_id, l.bom_id, l.bom_detail_id, l.child_material_id, \
            l.quantity_per_parent::text AS quantity_per_parent, COALESCE(l.loss_rate, 0)::text AS loss_rate, \
            l.total_quantity::text AS total_quantity, l.sequence_num \
         FROM pro_work_order w JOIN pro_work_order_bom_line l ON l.tenant_id = w.tenant_id AND l.mes_wo_id = w.mes_wo_id \
         WHERE w.tenant_id = $1 AND w.erp_wo_id = CAST($2 AS bigint) AND COALESCE(l.backflush_flag, 0) = 0 \
           AND w.bom_id = l.bom_id AND w.del_flag = '0' AND l.del_flag = '0' \
           AND (w.wo_status IN ('CREATED', 'RELEASED', 'IN_PROGRESS') OR (w.wo_status = 'COMPLETED' AND EXISTS ( \
                SELECT 1 FROM pro_completion_manifest m WHERE m.tenant_id = w.tenant_id AND m.mes_wo_id = w.mes_wo_id \
                  AND m.erp_wo_id = w.erp_wo_id AND m.material_id = w.material_id AND m.status = 'FROZEN' \
                  AND m.revision = (SELECT MAX(latest.revision) FROM pro_completion_manifest latest \
                      WHERE latest.tenant_id = w.tenant_id AND latest.mes_wo_id = w.mes_wo_id)))) \
         ORDER BY l.wo_bom_line_id) t",
        &[util::opt(tenant), util::opt(wo_id)],
    )
    .await?;
    if rows.is_empty() {
        return Err(util::conflict(loc, "prd.work.prepare_components"));
    }
    rows.iter().map(frozen_from_row).collect::<Option<Vec<_>>>()
        .ok_or_else(|| util::conflict(loc, "prd.work.prepare_components"))
}

/// 独立备料需求创建（PrdIndependentIssueDemand.create + loadComponents）。
async fn create_independent_demand(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    wo: &Value,
    frozen: &[FrozenComponent],
    loc: Locale,
) -> Result<Value, ApiError> {
    let wo_id = int_of(wo, "wo_id").unwrap_or(0);
    let material_id = int_of(wo, "material_id").unwrap_or(0);
    let bom_id = int_of(wo, "bom_id").unwrap_or(0);
    let bom_version = wo.get("bom_version").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let planned = dec_of(wo, "planned_qty");
    if !independent_issue_supported(wo) || material_id <= 0 || bom_version.is_empty() || planned <= 0 {
        return Err(util::bad(loc, "prd.work.prepare_invalid"));
    }
    if wo.get("source_type").and_then(Value::as_str) == Some(SUPPLEMENT_SOURCE) {
        // 补制工单：核对原工单 BOM 版本与倒冲口径一致
        if let Some(parent) = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT bom_id, bom_version, backflush_flag FROM prd_work_order \
             WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND del_flag = '0') t",
            &[util::opt(tenant), util::opt(int_of(wo, "source_id").unwrap_or(0))],
        )
        .await?
        {
            if int_of(&parent, "bom_id") != Some(bom_id)
                || parent.get("bom_version").and_then(Value::as_str) != Some(bom_version.as_str())
                || int_of(&parent, "backflush_flag") != int_of(wo, "backflush_flag")
            {
                return Err(util::conflict(loc, "prd.work.prepare_origin_mismatch"));
            }
        } else {
            return Err(util::conflict(loc, "prd.work.prepare_origin_mismatch"));
        }
    } else if int_of(wo, "source_id").is_some() || int_of(wo, "source_line_id").is_some() {
        return Err(util::conflict(loc, "prd.work.prepare_source"));
    }
    // 原制造清单按 bom_detail_id 建索引（核对快照逐行一致）
    let mut originals: std::collections::HashMap<i64, &FrozenComponent> = std::collections::HashMap::new();
    for item in frozen {
        if item.wo_id != wo_id
            || item.root_material_id != material_id
            || item.bom_id != bom_id
            || item.planned_qty != planned
            || item.mes_wo_id != frozen[0].mes_wo_id
        {
            return Err(util::conflict(loc, "prd.work.prepare_snapshot"));
        }
        if originals.insert(item.bom_detail_id, item).is_some() {
            return Err(util::conflict(loc, "prd.work.prepare_snapshot"));
        }
    }
    let lines = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT d.detail_id, d.child_material_id, d.quantity_per_parent::text AS quantity_per_parent, \
            COALESCE(d.loss_rate, 0)::text AS loss_rate, d.operation_step, d.supply_type, d.lead_time, \
            m.material_code, m.material_name, m.material_spec, m.base_uom_id, m.source_type, COALESCE(m.is_phantom, 0) AS is_phantom, \
            u.quantity_scale \
         FROM bd_bom b JOIN bd_bom_detail d ON d.tenant_id = b.tenant_id AND d.bom_id = b.bom_id \
         LEFT JOIN bd_material m ON m.tenant_id = d.tenant_id AND m.material_id = d.child_material_id AND m.status = 1 AND m.del_flag = '0' \
         LEFT JOIN bd_unit_of_measure u ON u.tenant_id = m.tenant_id AND u.uom_id = m.base_uom_id AND u.status = 1 AND u.del_flag = '0' \
         WHERE b.tenant_id = $1 AND b.bom_id = CAST($2 AS bigint) AND b.parent_material_id = CAST($3 AS bigint) \
           AND b.bom_version = $4 AND b.del_flag = '0' AND d.status = 1 AND d.del_flag = '0' ORDER BY d.detail_id) t",
        &[util::opt(tenant), util::opt(bom_id), util::opt(material_id), Some(bom_version)],
    )
    .await?;
    let mut components: Vec<Value> = Vec::new();
    for line in &lines {
        let child_id = int_of(line, "child_material_id");
        let unit = int_of(line, "base_uom_id");
        let scale = int_of(line, "quantity_scale");
        let per = dec_of(line, "quantity_per_parent");
        let loss = dec_of(line, "loss_rate");
        let valid = child_id.is_some()
            && unit.map(|v| v > 0).unwrap_or(false)
            && scale.map(|s| (0..=4).contains(&s)).unwrap_or(false)
            && per > 0
            && decimal_places_micro(per) <= 4
            && loss >= 0
            && int_of(line, "is_phantom") == Some(0)
            && line.get("supply_type").and_then(Value::as_str) == Some("SELF_PROVIDED")
            && line.get("source_type").and_then(Value::as_str).map(|v| !v.is_empty()).unwrap_or(false);
        if !valid {
            return Err(util::bad(loc, "prd.work.prepare_component_invalid"));
        }
        let detail_id = int_of(line, "detail_id").unwrap_or(0);
        let original = originals.remove(&detail_id);
        let snapshot_ok = original
            .map(|o| {
                o.material_id == child_id.unwrap_or(0)
                    && o.unit_qty == per
                    && o.loss_rate == loss
                    && o.sequence == int_of(line, "operation_step").unwrap_or(0)
                    && per * (1_000_000 + loss / 100) / 1_000_000 == o.gross_unit_qty
            })
            .unwrap_or(false);
        if !snapshot_ok {
            return Err(util::conflict(loc, "prd.work.prepare_snapshot"));
        }
        let required = child_required_qty(planned, per, loss);
        if decimal_places_micro(required) > scale.unwrap_or(0) as usize {
            return Err(util::bad(loc, "prd.work.prepare_component_invalid"));
        }
        let lead = int_of(line, "lead_time");
        components.push(json!({
            "material_id": child_id,
            "material_code": line.get("material_code"),
            "material_name": line.get("material_name"),
            "material_spec": line.get("material_spec"),
            "source_type": line.get("source_type"),
            "unit": unit.map(|v| v.to_string()),
            "bom_quantity": qty_text(per),
            "loss_rate": qty_text(loss),
            "required_quantity": qty_text(required),
            "issued_quantity": "0",
            "shortage_quantity": qty_text(required),
            "operation_step": line.get("operation_step"),
            "lead_time": lead,
            "required_date": shift_required_date(wo.get("plan_start_date").and_then(Value::as_str), lead),
            "backflush_flag": 0,
            "status": 1,
        }));
    }
    if lines.is_empty() || !originals.is_empty() {
        return Err(util::bad(loc, "prd.work.prepare_bom"));
    }
    let requirement_id = util::next_id(conn, "prd_material_requirement", "requirement_id").await?;
    let requirement_no = util::next_doc_no(conn, "prd_material_requirement", "requirement_no", &format!("REQ{}", today_compact())).await?;
    let distinct_types = components
        .iter()
        .filter_map(|c| c.get("material_id").and_then(Value::as_i64))
        .collect::<std::collections::HashSet<_>>()
        .len();
    let mut map = Map::new();
    map.insert("requirement_id".into(), json!(requirement_id));
    map.insert("tenant_id".into(), json!(tenant));
    map.insert("requirement_no".into(), json!(requirement_no));
    map.insert("issue_wo_id".into(), json!(wo_id));
    map.insert("source_type".into(), json!("WORK_ORDER"));
    map.insert("bom_id".into(), json!(bom_id));
    map.insert("material_id".into(), json!(material_id));
    map.insert("material_code".into(), wo.get("material_code").cloned().unwrap_or(Value::Null));
    map.insert("material_name".into(), wo.get("material_name").cloned().unwrap_or(Value::Null));
    map.insert("material_spec".into(), wo.get("material_spec").cloned().unwrap_or(Value::Null));
    map.insert("status".into(), json!("CONFIRMED"));
    map.insert("confirmed_time".into(), json!(chrono::Utc::now().to_rfc3339()));
    map.insert("requirement_date".into(), json!(chrono::Utc::now().to_rfc3339()));
    map.insert("total_required_quantity".into(), json!(qty_text(planned)));
    map.insert("total_material_types".into(), json!(distinct_types as i64));
    map.insert("remark".into(), json!(format!("生产工单 {} 直接用料", wo.get("wo_no").and_then(Value::as_str).unwrap_or(""))));
    map.insert("del_flag".into(), json!("0"));
    map.insert("create_by".into(), json!(user_id));
    map.insert("create_time".into(), json!(chrono::Utc::now().to_rfc3339()));
    insert_json_row(conn, "prd_material_requirement", map).await?;
    for comp in &components {
        let detail_id = util::next_id(conn, "prd_material_requirement_detail", "detail_id").await?;
        let mut dm = normalize_map(comp);
        dm.insert("detail_id".into(), json!(detail_id));
        dm.insert("tenant_id".into(), json!(tenant));
        dm.insert("requirement_id".into(), json!(requirement_id));
        dm.insert("del_flag".into(), json!("0"));
        dm.insert("create_by".into(), json!(user_id));
        dm.insert("create_time".into(), json!(chrono::Utc::now().to_rfc3339()));
        insert_json_row(conn, "prd_material_requirement_detail", dm).await?;
    }
    let requirement = json!({
        "requirement_id": requirement_id,
        "requirement_no": requirement_no,
        "tenant_id": tenant,
        "issue_wo_id": wo_id,
        "source_type": "WORK_ORDER",
        "status": "CONFIRMED",
        "bom_id": bom_id,
        "material_id": material_id,
    });
    Ok(requirement)
}

pub async fn work_prepare_issue(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WorkQuery>,
    Path(wo_id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:work:edit", "prd:requirement:edit", "prd:wo:edit"], loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let wo = load_wo(conn, &auth.tenant_id, wo_id, true, loc).await?;
    let status = wo.get("wo_status").and_then(Value::as_str).unwrap_or("").to_string();
    if !independent_issue_supported(&wo) || (status != "RELEASED" && status != "IN_PROGRESS") {
        return Err(util::conflict(loc, "prd.work.prepare_invalid"));
    }
    let frozen = read_frozen_for_issue(conn, &auth.tenant_id, wo_id, loc).await?;
    if let Some(existing) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM prd_material_requirement \
         WHERE tenant_id = $1 AND issue_wo_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(wo_id)],
    )
    .await?
    {
        let owner_ok = independent_issue_supported(&wo)
            && existing.get("tenant_id").and_then(Value::as_str) == Some(auth.tenant_id.as_str())
            && int_of(&existing, "plan_id").is_none()
            && existing.get("parent_requirement_id").map(|v| v.is_null()).unwrap_or(true)
            && int_of(&existing, "issue_wo_id") == Some(wo_id)
            && int_of(&existing, "bom_id") == int_of(&wo, "bom_id")
            && int_of(&existing, "material_id") == int_of(&wo, "material_id")
            && existing.get("source_type").and_then(Value::as_str) == Some("WORK_ORDER")
            && existing.get("status").and_then(Value::as_str) == Some("CONFIRMED");
        if !owner_ok {
            return Err(util::conflict(loc, "prd.work.prepare_owner"));
        }
        let heads = lock_prepared_issues(conn, &auth.tenant_id, wo_id).await?;
        require_prepared_issue_lines(conn, &auth.tenant_id, &wo, &existing, &heads, loc).await?;
        let requirement_no = existing.get("requirement_no").and_then(Value::as_str).unwrap_or("").to_string();
        tx.commit().await?;
        return Ok(Json(json!({"code": 200, "msg": "备料需求已确认", "data": requirement_no})));
    }
    let other_issues = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM wm_production_issue WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND del_flag = '0'",
        &[util::opt(&auth.tenant_id), util::opt(wo_id)],
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(0);
    if other_issues > 0 {
        return Err(util::conflict(loc, "prd.work.prepare_other_issue"));
    }
    let requirement = create_independent_demand(conn, &auth.tenant_id, auth.user_id, &wo, &frozen, loc).await?;
    create_production_issue(conn, &auth.tenant_id, auth.user_id, &wo, &requirement, loc).await?;
    let requirement_no = requirement.get("requirement_no").and_then(Value::as_str).unwrap_or("").to_string();
    tx.commit().await?;
    Ok(Json(json!({"code": 200, "msg": "备料需求已确认", "data": requirement_no})))
}

pub async fn work_direct_component_link(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WorkQuery>,
    Path(wo_id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:work:edit", "prd:requirement:edit", "prd:wo:edit"], loc)?;
    let Some(bom_detail_id) = q.bom_detail_id.as_deref().and_then(|v| v.trim().parse::<i64>().ok()).filter(|v| *v > 0) else {
        return Err(util::bad(loc, "prd.work.link_bom_detail_required"));
    };
    let Some(batch_id) = q.batch_id.as_deref().and_then(|v| v.trim().parse::<i64>().ok()).filter(|v| *v > 0) else {
        return Err(util::bad(loc, "prd.work.link_batch_required"));
    };
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    // 1. 读取同租户原 MES 工单冻结的非倒冲组件（必须唯一）
    let frozen_rows = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT w.mes_wo_id, w.erp_wo_id, w.material_id AS root_material_id, \
            w.planned_qty::text AS planned_qty, l.wo_bom_line_id, l.bom_id, l.bom_detail_id, l.child_material_id, \
            l.quantity_per_parent::text AS quantity_per_parent, COALESCE(l.loss_rate, 0)::text AS loss_rate, \
            l.total_quantity::text AS total_quantity, l.sequence_num \
         FROM pro_work_order w JOIN pro_work_order_bom_line l ON l.tenant_id = w.tenant_id AND l.mes_wo_id = w.mes_wo_id \
         WHERE w.tenant_id = $1 AND w.erp_wo_id = CAST($2 AS bigint) AND l.bom_detail_id = CAST($3 AS bigint) \
           AND COALESCE(l.backflush_flag, 0) = 0 AND w.wo_status IN ('RELEASED', 'IN_PROGRESS', 'COMPLETED') \
           AND w.del_flag = '0' AND l.del_flag = '0') t",
        &[util::opt(&auth.tenant_id), util::opt(wo_id), util::opt(bom_detail_id)],
    )
    .await?;
    if frozen_rows.len() != 1 {
        return Err(util::conflict(loc, "prd.work.link_frozen_missing"));
    }
    let frozen = frozen_from_row(&frozen_rows[0]).ok_or_else(|| util::conflict(loc, "prd.work.link_frozen_missing"))?;
    // 2. 锁定原工单并核对来源身份
    let wo = load_wo(conn, &auth.tenant_id, wo_id, true, loc).await?;
    let (Some(parent_id), Some(plan_id)) = (int_of(&wo, "source_id"), int_of(&wo, "plan_id")) else {
        return Err(util::conflict(loc, "prd.work.link_wo"));
    };
    let wo_ok = wo.get("source_type").and_then(Value::as_str) == Some("MATERIAL_REQUIREMENT")
        && int_of(&wo, "material_id") == Some(frozen.root_material_id)
        && int_of(&wo, "bom_id") == Some(frozen.bom_id)
        && dec_of(&wo, "planned_qty") == frozen.planned_qty
        && int_of(&wo, "backflush_flag") == Some(0);
    if !wo_ok {
        return Err(util::conflict(loc, "prd.work.link_wo"));
    }
    // 3. 原需求头、子需求与子 BOM 校验
    let parent = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM prd_material_requirement \
         WHERE tenant_id = $1 AND requirement_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(parent_id)],
    )
    .await?
    .filter(|p| {
        int_of(p, "plan_id") == Some(plan_id)
            && int_of(p, "bom_id") == Some(frozen.bom_id)
            && int_of(p, "material_id") == Some(frozen.root_material_id)
            && p.get("source_type").and_then(Value::as_str) == Some("PROCESS")
    })
    .ok_or_else(|| util::conflict(loc, "prd.work.link_requirement"))?;
    let child = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM prd_material_requirement \
         WHERE tenant_id = $1 AND parent_requirement_id = CAST($2 AS bigint) AND plan_id = CAST($3 AS bigint) \
           AND material_id = CAST($4 AS bigint) AND source_type = 'PROCESS' AND del_flag = '0' FOR UPDATE) t",
        &[
            util::opt(&auth.tenant_id),
            util::opt(parent_id),
            util::opt(plan_id),
            util::opt(frozen.material_id),
        ],
    )
    .await?
    .ok_or_else(|| util::conflict(loc, "prd.work.link_child"))?;
    let child_bom = int_of(&child, "bom_id").ok_or_else(|| util::conflict(loc, "prd.work.link_child"))?;
    let _ = util::scalar(
        conn,
        "SELECT bom_id::text FROM bd_bom WHERE tenant_id = $1 AND bom_id = CAST($2 AS bigint) \
           AND parent_material_id = CAST($3 AS bigint) AND del_flag = '0' FOR UPDATE",
        &[util::opt(&auth.tenant_id), util::opt(child_bom), util::opt(frozen.material_id)],
    )
    .await?
    .ok_or_else(|| util::conflict(loc, "prd.work.link_child"))?;
    // 4. 直接 BOM 行与冻结组件逐项一致
    let bom_lines = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM bd_bom_detail WHERE tenant_id = $1 AND bom_id = CAST($2 AS bigint) \
           AND child_material_id = CAST($3 AS bigint) AND status = 1 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(frozen.bom_id), util::opt(frozen.material_id)],
    )
    .await?;
    let bom_line = bom_lines.first().ok_or_else(|| util::conflict(loc, "prd.work.link_bom"))?;
    let loss = frozen.loss_rate;
    let gross_ok = frozen.unit_qty > 0
        && frozen.unit_qty + frozen.unit_qty * loss / 100 == frozen.gross_unit_qty;
    let bom_ok = int_of(bom_line, "detail_id") == Some(frozen.bom_detail_id)
        && bom_line.get("source_type").and_then(Value::as_str) == Some("PROCESS")
        && frozen.sequence > 0
        && int_of(bom_line, "operation_step") == Some(frozen.sequence)
        && loss >= 0
        && dec_of(bom_line, "loss_rate") == loss
        && dec_of(bom_line, "quantity_per_parent") == frozen.unit_qty
        && gross_ok;
    if !bom_ok {
        return Err(util::conflict(loc, "prd.work.link_bom"));
    }
    // 5. 加工组件物料（启用、非虚拟、加工来源）
    let material = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM bd_material WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) \
           AND status = 1 AND COALESCE(is_phantom, 0) = 0 AND source_type = 'PROCESS' AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(frozen.material_id)],
    )
    .await?
    .ok_or_else(|| util::conflict(loc, "prd.work.link_material"))?;
    let uom = int_of(&material, "base_uom_id").filter(|v| *v > 0)
        .ok_or_else(|| util::conflict(loc, "prd.work.link_material"))?;
    // 6. 需求基准量 = 计划量 × 单台含损耗用量（必须不超 4 位小数）
    if frozen.planned_qty <= 0 {
        return Err(util::bad(loc, "prd.work.link_qty"));
    }
    let raw_qty = frozen.planned_qty.saturating_mul(frozen.gross_unit_qty) / 1_000_000;
    if decimal_places_micro(raw_qty) > 4 {
        return Err(util::bad(loc, "prd.work.link_qty"));
    }
    let quantity = raw_qty;
    // 7. 原需求下同组件明细（至多一条）
    let details = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM prd_material_requirement_detail \
         WHERE tenant_id = $1 AND requirement_id = CAST($2 AS bigint) AND material_id = CAST($3 AS bigint) AND del_flag = '0' \
         ORDER BY detail_id FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(parent_id), util::opt(frozen.material_id)],
    )
    .await?;
    if details.len() > 1 {
        return Err(util::conflict(loc, "prd.work.link_detail_duplicate"));
    }
    let first = details.is_empty();
    if first {
        let wo_status = wo.get("wo_status").and_then(Value::as_str).unwrap_or("");
        let parent_status = parent.get("status").and_then(Value::as_str).unwrap_or("");
        if wo_status != "IN_PROGRESS" || !matches!(parent_status, "DRAFT" | "CONFIRMED" | "ISSUED") {
            return Err(util::conflict(loc, "prd.work.link_status"));
        }
    }
    // 8. 已过账自制批次证据（入库单 + 正向流水 + 过账组同一来源）
    let receipts = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT r.recpt_id, r.wo_id, r.quantity::text AS quantity, r.warehouse_id, r.location_id, \
            t.tx_id, t.tx_quantity::text AS tx_quantity, g.posting_group_id, g.policy_version, g.quantity::text AS posted_qty \
         FROM wm_batch b JOIN prd_work_order w ON w.tenant_id = b.tenant_id AND w.wo_id = b.source_doc_id \
         JOIN wm_production_recpt r ON r.tenant_id = b.tenant_id AND r.wo_id = w.wo_id \
             AND r.material_id = b.material_id AND r.batch_id = b.batch_id AND r.warehouse_id = b.warehouse_id \
         JOIN wm_material_stock_tx t ON t.tenant_id = r.tenant_id AND t.source_doc_id = r.wo_id \
             AND t.material_id = r.material_id AND t.batch_id = r.batch_id \
             AND t.warehouse_id = r.warehouse_id AND t.location_id = r.location_id \
         JOIN wm_trace_posting_group g ON g.tenant_id = t.tenant_id AND g.posting_group_id = t.posting_group_id \
             AND g.source_doc_id = r.wo_id AND g.material_id = r.material_id \
         WHERE b.tenant_id = $1 AND b.batch_id = CAST($2 AS bigint) AND b.material_id = CAST($3 AS bigint) \
           AND w.bom_id = CAST($4 AS bigint) AND w.material_id = b.material_id \
           AND b.source_doc_type = 'PRD_WORK_ORDER' AND b.status = 'ACTIVE' AND b.del_flag = '0' \
           AND w.wo_status = 'COMPLETED' AND w.del_flag = '0' AND r.status = 'EXECUTED' AND r.del_flag = '0' \
           AND t.tx_type = 'PRODUCTION_IN' AND t.source_doc_type = 'PRD_WORK_ORDER' AND t.tx_flag = 1 AND t.del_flag = '0' \
           AND g.status = 'POSTED' AND g.source_doc_type = 'PRD_WORK_ORDER' AND g.tx_type = 'PRODUCTION_IN_BATCH' \
         FOR UPDATE) t",
        &[
            util::opt(&auth.tenant_id),
            util::opt(batch_id),
            util::opt(frozen.material_id),
            util::opt(child_bom),
        ],
    )
    .await?;
    if receipts.len() != 1 {
        return Err(util::conflict(loc, "prd.work.link_batch"));
    }
    let receipt = &receipts[0];
    let received = dec_of(receipt, "quantity");
    let receipt_ok = received >= quantity
        && received == dec_of(receipt, "tx_quantity")
        && received == dec_of(receipt, "posted_qty")
        && receipt.get("policy_version").map(|v| !v.is_null()).unwrap_or(false);
    if !receipt_ok {
        return Err(util::conflict(loc, "prd.work.link_batch"));
    }
    let detail_id = if first {
        util::next_id(conn, "prd_material_requirement_detail", "detail_id").await?
    } else {
        int_of(&details[0], "detail_id").unwrap_or(0)
    };
    // 9. 追加或核对明细
    if first {
        let stock = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT stock_quantity::text AS stock_quantity, reserved_quantity::text AS reserved_quantity \
             FROM wm_material_stock WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) AND batch_id = CAST($3 AS bigint) \
               AND base_uom_id = $4 AND warehouse_id = CAST($5 AS bigint) AND location_id = CAST($6 AS bigint) \
               AND frozen_flag = 0 AND del_flag = '0' AND (expire_date IS NULL OR expire_date >= CURRENT_DATE) FOR UPDATE) t",
            &[
                util::opt(&auth.tenant_id),
                util::opt(frozen.material_id),
                util::opt(batch_id),
                Some(uom.to_string()),
                int_of(receipt, "warehouse_id").map(util::opt).unwrap_or(None),
                int_of(receipt, "location_id").map(util::opt).unwrap_or(None),
            ],
        )
        .await?
        .ok_or_else(|| util::conflict(loc, "prd.work.link_stock"))?;
        let available = dec_of(&stock, "stock_quantity") - dec_of(&stock, "reserved_quantity");
        if available < quantity {
            return Err(util::conflict(loc, "prd.work.link_stock"));
        }
        let parent_date = parent.get("requirement_date").cloned().unwrap_or(Value::Null);
        util::exec(
            conn,
            "INSERT INTO prd_material_requirement_detail (detail_id, tenant_id, requirement_id, material_id, material_code, \
                material_name, material_spec, unit, source_type, bom_quantity, loss_rate, required_quantity, issued_quantity, \
                stock_quantity, shortage_quantity, operation_step, required_date, status, backflush_flag, remark, del_flag, \
                create_by, create_time) \
             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), $5, $6, $7, $8, 'PROCESS', \
                CAST($9 AS numeric), CAST($10 AS numeric), CAST($11 AS numeric), 0, CAST($12 AS numeric), 0, \
                CAST($13 AS bigint), CAST($14 AS timestamptz), 1, 0, '原工单冻结组件直领补链', '0', CAST($15 AS bigint), now())",
            &[
                util::opt(detail_id),
                util::opt(&auth.tenant_id),
                util::opt(parent_id),
                util::opt(frozen.material_id),
                material.get("material_code").and_then(Value::as_str).map(str::to_string),
                material.get("material_name").and_then(Value::as_str).map(str::to_string),
                material.get("material_spec").and_then(Value::as_str).map(str::to_string),
                Some(uom.to_string()),
                Some(qty_text(frozen.unit_qty)),
                Some(qty_text(loss)),
                Some(qty_text(quantity)),
                Some(qty_text(available)),
                Some(frozen.sequence.to_string()),
                parent_date.as_str().map(str::to_string),
                util::opt(auth.user_id),
            ],
        )
        .await?;
        util::exec(
            conn,
            "UPDATE prd_material_requirement SET total_material_types = COALESCE(total_material_types, 0) + 1, \
                total_required_quantity = COALESCE(total_required_quantity, 0) + CAST($3 AS numeric), update_time = now() \
             WHERE tenant_id = $1 AND requirement_id = CAST($2 AS bigint) AND del_flag = '0'",
            &[util::opt(&auth.tenant_id), util::opt(parent_id), Some(qty_text(quantity))],
        )
        .await?;
    } else {
        let existing = &details[0];
        let conflict = existing.get("source_type").and_then(Value::as_str) != Some("PROCESS")
            || existing.get("unit").and_then(Value::as_str) != Some(uom.to_string().as_str())
            || dec_of(existing, "required_quantity") != quantity
            || dec_of(existing, "bom_quantity") != frozen.unit_qty
            || dec_of(existing, "loss_rate") != loss
            || int_of(existing, "operation_step") != Some(frozen.sequence)
            || int_of(existing, "backflush_flag") != Some(0);
        if conflict {
            return Err(util::conflict(loc, "prd.work.link_detail_conflict"));
        }
    }
    // 10. 证据摘要（对应原版 linkDirectComponent 的策略摘要；此处不落追踪策略表）
    let audit = json!({
        "requirementId": parent_id.to_string(),
        "requirementDetailId": detail_id.to_string(),
        "childRequirementId": child.get("requirement_id").map(|v| v.to_string()).unwrap_or_default(),
        "bomId": frozen.bom_id.to_string(),
        "bomDetailId": frozen.bom_detail_id.to_string(),
        "mesWoId": frozen.mes_wo_id.to_string(),
        "frozenLineId": frozen.frozen_line_id.to_string(),
        "batchId": batch_id.to_string(),
        "producerWoId": receipt.get("wo_id").map(|v| v.to_string()).unwrap_or_default(),
        "receiptId": receipt.get("recpt_id").map(|v| v.to_string()).unwrap_or_default(),
        "postingGroupId": receipt.get("posting_group_id").map(|v| v.to_string()).unwrap_or_default(),
        "stockTxId": receipt.get("tx_id").map(|v| v.to_string()).unwrap_or_default(),
        "baseUomId": uom.to_string(),
        "sequence": frozen.sequence.to_string(),
        "quantity": qty_text(quantity),
        "unitQty": qty_text(frozen.unit_qty),
        "lossRate": qty_text(loss),
        "policyVersion": receipt.get("policy_version").map(|v| v.to_string()).unwrap_or_default(),
    });
    let policy_snapshot_hash = sha_hex(&audit.to_string());
    tx.commit().await?;
    Ok(ok(json!({
        "requirementDetailId": detail_id.to_string(),
        "batchId": batch_id.to_string(),
        "quantity": qty_text(quantity),
        "policySnapshotHash": policy_snapshot_hash,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_child_quantity_matches_java_rules() {
        assert_eq!(child_required_qty(5_000_000, 1_500_000, 0), 7_500_000);
        assert_eq!(child_required_qty(5_000_000, 1_500_000, 10_000_000), 9_000_000);
        assert_eq!(child_required_qty(1_000_000, 1_000_000, 100_000_000), 2_000_000);
    }

    #[test]
    fn work_quantity_precision_detects_scale() {
        assert_eq!(decimal_places_micro(10_000_000), 0);
        assert_eq!(decimal_places_micro(2_500_000), 1);
        assert_eq!(decimal_places_micro(125_000), 3);
        assert_eq!(decimal_places_micro(100), 4);
    }

    #[test]
    fn work_normalize_tenant_strips_leading_zeroes() {
        assert_eq!(normalize_tenant(Some(&json!("000000"))), "0");
        assert_eq!(normalize_tenant(Some(&json!("100001"))), "100001");
        assert_eq!(normalize_tenant(Some(&json!(0))), "0");
    }
}
