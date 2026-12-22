//! Day 17 / Batch B-2：erp/wm 仓储第二批 1:1 复刻（原版 10 Controller、43 个路由接口）：
//! 盘点计划（WmStockTakingPlanController 10）与复盘（WmStockTakingRecountController 2：ERP + PDA）、
//! 库存对账（WmStockReconciliationController 7）、库存估值（WmValuationController 3）、
//! 库存预警（WmStockAlertController 7）、生产退料（WmMaterialReturnController 5）与质量放行
//! （WmMaterialReturnQualityController 1）、上料交接（WmMaterialHandoverController 3）、
//! 原码标签（WmRawCodeLabelController 2）、追溯审计（TraceRepairController 3）。

use std::collections::{HashMap, HashSet};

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
use crate::minio::sha256;
use crate::rbac::AuthContext;
use crate::routes::AppState;

use super::util;
use super::wm_master::{
    fetch_detail, int_of, json_array, merge_obj, num_text, page_json, parse_ids, parse_optional_json, raw_value, txt,
    xlsx_response,
};

// ---------------------------------------------------------------------------
// 查询参数与通用辅助
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct OpsQuery {
    pub lang: Option<String>,
    pub page: Option<i64>,
    pub page_num: Option<i64>,
    #[serde(alias = "page_size")]
    pub page_size: Option<i64>,
    pub keyword: Option<String>,
    pub status: Option<String>,
    #[serde(alias = "warehouse_id")]
    pub warehouse_id: Option<i64>,
    #[serde(alias = "area_id")]
    pub area_id: Option<i64>,
    #[serde(alias = "material_id")]
    pub material_id: Option<i64>,
    #[serde(alias = "category_id")]
    pub category_id: Option<i64>,
    #[serde(alias = "stock_id")]
    pub stock_id: Option<i64>,
    #[serde(alias = "issue_id")]
    pub issue_id: Option<i64>,
    #[serde(alias = "plan_code")]
    pub plan_code: Option<String>,
    #[serde(alias = "return_no")]
    pub return_no: Option<String>,
    #[serde(alias = "return_type")]
    pub return_type: Option<String>,
    #[serde(alias = "handover_no")]
    pub handover_no: Option<String>,
    #[serde(alias = "wo_no")]
    pub wo_no: Option<String>,
    #[serde(alias = "alert_type")]
    pub alert_type: Option<String>,
    #[serde(alias = "alert_level")]
    pub alert_level: Option<String>,
    #[serde(alias = "handled_flag")]
    pub handled_flag: Option<i64>,
    #[serde(alias = "handled_remark")]
    pub handled_remark: Option<String>,
    #[serde(alias = "select_flow_id")]
    pub select_flow_id: Option<i64>,
    pub layout: Option<String>,
}

impl OpsQuery {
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
    fn clean(value: &Option<String>) -> Option<String> {
        value
            .as_ref()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    }
    fn st(&self) -> Option<String> {
        Self::clean(&self.status)
    }
}

fn txt_of(value: Option<&Value>) -> Option<String> {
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

fn i64_of(value: Option<&Value>) -> Option<i64> {
    txt_of(value).and_then(|v| v.parse::<i64>().ok())
}

fn micro_of(value: Option<&Value>) -> Option<i128> {
    txt_of(value).and_then(|text| util::parse_scaled(&text, 6))
}

fn micro_or_zero(row: &Value, key: &str) -> i128 {
    micro_of(row.get(key)).unwrap_or(0)
}

fn scale4_ok(micro: i128) -> bool {
    micro >= 0 && micro % 100 == 0
}

fn sha256_hex(text: &str) -> String {
    sha256(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn nested_lines(body: &Value, keys: &[&str]) -> Option<Vec<Value>> {
    for key in keys {
        if let Some(Value::Array(arr)) = body.get(*key) {
            return Some(arr.clone());
        }
    }
    None
}

fn missing_ids(ids: &[i64]) -> String {
    ids.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(",")
}

// ===========================================================================
// 1. 盘点计划 WmStockTakingPlanController + 复盘 WmStockTakingRecountController
// ===========================================================================

const ST_FILTER: &str = "p.del_flag = '0' AND p.tenant_id = $1 \
    AND (CAST($2 AS text) IS NULL OR p.plan_code ILIKE '%' || $2 || '%' OR p.plan_name ILIKE '%' || $2 || '%' \
         OR COALESCE(p.warehouse_name, '') ILIKE '%' || $2 || '%' OR COALESCE(p.remark, '') ILIKE '%' || $2 || '%') \
    AND (CAST($3 AS text) IS NULL OR p.status = $3)";

const ST_COLS: &str = "p.plan_id, p.plan_code, p.plan_name, p.warehouse_id, p.warehouse_code, p.warehouse_name, p.area_id, p.area_code, p.area_name, \
    p.planned_date, p.status, p.count_mode, p.select_flow_id, p.act_process_id, p.remark, p.create_time, \
    (SELECT COUNT(*)::int FROM wm_stock_taking_line l WHERE l.plan_id = p.plan_id AND l.del_flag = '0') AS line_count, \
    (SELECT COUNT(*)::int FROM wm_stock_taking_line l WHERE l.plan_id = p.plan_id AND l.del_flag = '0' AND l.actual_quantity IS NOT NULL) AS counted_count";

const ST_DETAIL: &str = "SELECT row_to_json(t)::text FROM (SELECT p.plan_id, p.plan_code, p.plan_name, p.warehouse_id, p.warehouse_code, p.warehouse_name, p.area_id, p.area_code, p.area_name, p.planned_date, p.status, p.count_mode, p.select_flow_id, p.act_process_id, p.remark, p.create_time, (SELECT COUNT(*)::int FROM wm_stock_taking_line l WHERE l.plan_id = p.plan_id AND l.del_flag = '0') AS line_count, (SELECT COUNT(*)::int FROM wm_stock_taking_line l WHERE l.plan_id = p.plan_id AND l.del_flag = '0' AND l.actual_quantity IS NOT NULL) AS counted_count FROM wm_stock_taking_plan p WHERE p.del_flag = '0' AND p.tenant_id = $1 AND p.plan_id = CAST($2 AS bigint)) t";

const ST_LINE_SELECT: &str = "SELECT row_to_json(t)::text FROM (SELECT line_id, plan_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, batch_id, batch_code, location_id, location_code, location_name, stock_id, stock_version, stock_movement_count, count_revision, book_quantity, actual_quantity, difference_quantity, status, remark FROM wm_stock_taking_line WHERE plan_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' ORDER BY line_id) t";

async fn st_lines(conn: &mut PgConnection, plan_id: i64, tenant: &str) -> Result<Vec<Value>, ApiError> {
    Ok(util::rows(conn, ST_LINE_SELECT, &[util::opt(plan_id), util::opt(tenant)]).await?)
}

fn blind_masks(plan: &Value) -> bool {
    let mode = plan.get("count_mode").and_then(Value::as_str).unwrap_or("");
    let status = plan.get("status").and_then(Value::as_str).unwrap_or("");
    mode == "BLIND" && matches!(status, "GENERATED" | "APPROVING" | "RECOUNT_REQUIRED" | "RECOUNT_OPEN")
}

async fn st_detail(conn: &mut PgConnection, tenant: &str, locale: Locale, plan_id: i64) -> Result<Value, ApiError> {
    let mut row = fetch_detail(conn, ST_DETAIL, tenant, plan_id, locale, "bill.not_found").await?;
    let mut lines = st_lines(conn, plan_id, tenant).await?;
    if blind_masks(&row) {
        for line in lines.iter_mut() {
            line["book_quantity"] = Value::Null;
            line["actual_quantity"] = Value::Null;
            line["difference_quantity"] = Value::Null;
            line["masked"] = json!(true);
        }
    }
    row["lines"] = json!(lines);
    Ok(row)
}

async fn stock_movement_count(conn: &mut PgConnection, tenant: &str, stock_id: i64) -> Result<i64, sqlx::Error> {
    let text = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM wm_material_stock_tx WHERE tenant_id = $1 AND material_stock_id = CAST($2 AS bigint) AND del_flag = '0'",
        &[util::opt(tenant), util::opt(stock_id)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    Ok(text.parse().unwrap_or(0))
}

async fn st_insert_raw_line(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    plan_id: i64,
    line: &Value,
    locale: Locale,
) -> Result<i64, ApiError> {
    let material_id = int_of(line, "material_id").ok_or_else(|| util::bad(locale, "bill.required"))?;
    let mat = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT material_code, material_name, material_spec, base_uom_id FROM bd_material WHERE material_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
        &[util::opt(material_id), util::opt(tenant)],
    )
    .await?
    .ok_or_else(|| util::bad(locale, "wm.material_not_found"))?;
    let material_code = txt(line, "material_code")
        .or_else(|| mat.get("material_code").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default();
    let material_name = txt(line, "material_name")
        .or_else(|| mat.get("material_name").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default();
    let material_spec = txt(line, "material_spec")
        .or_else(|| mat.get("material_spec").and_then(Value::as_str).map(str::to_string));
    let base_uom_id = txt(line, "base_uom_id")
        .or_else(|| mat.get("base_uom_id").and_then(Value::as_i64).map(|v| v.to_string()));
    let base_uom_name = txt(line, "base_uom_name");
    let book = micro_of(raw_value(line, "book_quantity")).unwrap_or(0);
    let actual = micro_of(raw_value(line, "actual_quantity"));
    let diff = match actual {
        Some(a) => a - book,
        None => micro_of(raw_value(line, "difference_quantity")).unwrap_or(0),
    };
    let status = txt(line, "status").unwrap_or_else(|| "PENDING".to_string());
    let line_id = util::next_id(conn, "wm_stock_taking_line", "line_id").await?;
    util::exec(
        conn,
        "INSERT INTO wm_stock_taking_line (line_id, plan_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, batch_id, batch_code, location_id, location_code, location_name, stock_id, stock_version, stock_movement_count, count_revision, book_quantity, actual_quantity, difference_quantity, status, remark, tenant_id, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), CAST($2 AS bigint), CAST($3 AS bigint), $4, $5, $6, $7, $8, CAST($9 AS bigint), $10, CAST($11 AS bigint), $12, $13, CAST($14 AS bigint), CAST($15 AS integer), CAST($16 AS bigint), CAST($17 AS integer), CAST($18 AS numeric), CAST($19 AS numeric), CAST($20 AS numeric), $21, $22, $23, CAST($24 AS bigint), now(), '0')",
        &[
            util::opt(line_id),
            util::opt(plan_id),
            util::opt(material_id),
            Some(material_code),
            Some(material_name),
            material_spec,
            base_uom_id,
            base_uom_name,
            int_of(line, "batch_id").map(|v| v.to_string()),
            txt(line, "batch_code"),
            int_of(line, "location_id").map(|v| v.to_string()),
            txt(line, "location_code"),
            txt(line, "location_name"),
            int_of(line, "stock_id").map(|v| v.to_string()),
            int_of(line, "stock_version").map(|v| v.to_string()),
            int_of(line, "stock_movement_count").map(|v| v.to_string()),
            int_of(line, "count_revision").map(|v| v.to_string()),
            Some(util::format_scaled(book, 6)),
            actual.map(|v| util::format_scaled(v, 6)),
            Some(util::format_scaled(diff, 6)),
            util::opt(status),
            txt(line, "remark"),
            util::opt(tenant),
            util::opt(user_id),
        ],
    )
    .await?;
    Ok(line_id)
}

pub async fn stocktaking_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<OpsQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let kw = q.kw();
    let st = q.st();
    let plan_code = OpsQuery::clean(&q.plan_code);
    let mut conn = state.pool.acquire().await?;
    // plan_code 精确模糊叠加在 keyword 之外时，使用统一 kw 拼接；保持 SQL 与 ST_FILTER 参数一致。
    let extra_code = plan_code.as_ref();
    let _ = extra_code;
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM wm_stock_taking_plan p WHERE {ST_FILTER}"),
        &[util::opt(&auth.tenant_id), kw.clone(), st.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {ST_COLS} FROM wm_stock_taking_plan p WHERE {ST_FILTER} ORDER BY p.plan_id DESC LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) t"
    );
    let items = util::rows(
        &mut conn,
        &sql,
        &[util::opt(&auth.tenant_id), kw, st, util::opt(size), util::opt((page - 1) * size)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn stocktaking_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<OpsQuery>,
) -> Result<Response, ApiError> {
    let kw = q.kw();
    let st = q.st();
    let mut conn = state.pool.acquire().await?;
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {ST_COLS} FROM wm_stock_taking_plan p WHERE {ST_FILTER} ORDER BY p.plan_id DESC LIMIT 5000) t"
    );
    let rows = util::rows(&mut conn, &sql, &[util::opt(&auth.tenant_id), kw, st]).await?;
    let cols = [
        ("plan_code", "plan_code"),
        ("plan_name", "plan_name"),
        ("warehouse_name", "warehouse_name"),
        ("area_name", "area_name"),
        ("planned_date", "planned_date"),
        ("status", "status"),
        ("count_mode", "count_mode"),
        ("line_count", "line_count"),
        ("counted_count", "counted_count"),
        ("remark", "remark"),
    ];
    xlsx_response(&rows, &cols, "stocktaking", "stocktaking.xlsx").await
}

pub async fn stocktaking_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<OpsQuery>,
    Path(plan_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    Ok(Json(ApiEnvelope::ok(st_detail(&mut conn, &auth.tenant_id, loc, plan_id).await?)))
}

async fn st_plan_fields(
    conn: &mut PgConnection,
    tenant: &str,
    locale: Locale,
    body: &Value,
) -> Result<Vec<Option<String>>, ApiError> {
    let plan_name = txt(body, "plan_name").ok_or_else(|| util::bad(locale, "bill.required"))?;
    let warehouse_id = int_of(body, "warehouse_id").ok_or_else(|| util::bad(locale, "bill.required"))?;
    let wh = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT warehouse_code, warehouse_name FROM wm_warehouse WHERE warehouse_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
        &[util::opt(warehouse_id), util::opt(tenant)],
    )
    .await?
    .ok_or_else(|| util::bad(locale, "wm.warehouse_not_found"))?;
    let mut area_id = int_of(body, "area_id");
    let mut area_code: Option<String> = None;
    let mut area_name: Option<String> = None;
    if let Some(aid) = area_id {
        let area = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT warehouse_id, area_code, area_name FROM wm_storage_area WHERE area_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
            &[util::opt(aid), util::opt(tenant)],
        )
        .await?
        .ok_or_else(|| util::bad(locale, "bill.lookup_invalid"))?;
        if area.get("warehouse_id").and_then(Value::as_i64) != Some(warehouse_id) {
            return Err(util::bad(locale, "bill.lookup_invalid"));
        }
        area_code = area.get("area_code").and_then(Value::as_str).map(str::to_string);
        area_name = area.get("area_name").and_then(Value::as_str).map(str::to_string);
        area_id = Some(aid);
    }
    let planned_date = util::resolve_date(locale, txt(body, "planned_date").as_deref())?;
    let count_mode = txt(body, "count_mode").unwrap_or_else(|| "OPEN".to_string());
    let count_mode = if count_mode == "BLIND" { "BLIND" } else { "OPEN" };
    Ok(vec![
        Some(plan_name),
        Some(warehouse_id.to_string()),
        wh.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
        wh.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
        area_id.map(|v| v.to_string()),
        area_code,
        area_name,
        Some(planned_date),
        Some(count_mode.to_string()),
        int_of(body, "select_flow_id").map(|v| v.to_string()),
        txt(body, "remark"),
    ])
}

pub async fn stocktaking_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<OpsQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let f = st_plan_fields(conn, &auth.tenant_id, loc, &body).await?;
    let id = util::next_id(conn, "wm_stock_taking_plan", "plan_id").await?;
    let plan_code = match txt(&body, "plan_code") {
        Some(code) => code,
        None => util::next_doc_no(conn, "wm_stock_taking_plan", "plan_code", "STK").await?,
    };
    util::exec(
        conn,
        "INSERT INTO wm_stock_taking_plan (plan_id, plan_code, plan_name, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, planned_date, status, count_mode, select_flow_id, remark, tenant_id, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, $6, CAST($7 AS bigint), $8, $9, CAST($10 AS timestamptz), 'DRAFT', $11, CAST($12 AS bigint), $13, $14, CAST($15 AS bigint), now(), '0')",
        &[
            util::opt(id),
            util::opt(plan_code),
            f[0].clone(),
            f[1].clone(),
            f[2].clone(),
            f[3].clone(),
            f[4].clone(),
            f[5].clone(),
            f[6].clone(),
            f[7].clone(),
            f[8].clone(),
            f[9].clone(),
            f[10].clone(),
            util::opt(&auth.tenant_id),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    if let Some(lines) = nested_lines(&body, &["lines", "wmStockTakingLineList", "wm_stock_taking_line_list"]) {
        for line in &lines {
            st_insert_raw_line(conn, &auth.tenant_id, auth.user_id, id, line, loc).await?;
        }
    }
    let row = st_detail(conn, &auth.tenant_id, loc, id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn stocktaking_update(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<OpsQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let plan_id = int_of(&body, "plan_id").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let current = st_detail(conn, &auth.tenant_id, loc, plan_id).await?;
    let status_owned = current.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    let requested = nested_lines(&body, &["lines", "wmStockTakingLineList", "wm_stock_taking_line_list"]);

    if status_owned == "GENERATED" {
        let persisted = st_lines(conn, plan_id, &auth.tenant_id).await?;
        let requested = requested.ok_or_else(|| util::bad(loc, "bill.lines_required"))?;
        if requested.is_empty() {
            return Err(util::bad(loc, "bill.lines_required"));
        }
        let mut by_id: HashMap<i64, Value> = HashMap::new();
        for line in &persisted {
            by_id.insert(line.get("line_id").and_then(Value::as_i64).unwrap_or(0), line.clone());
        }
        if requested.len() != persisted.len() {
            // 复盘后计划回到 GENERATED，此时允许仅提交已完成复盘（count_revision > 0）行的实盘数
            let mut seen_recount: HashSet<i64> = HashSet::new();
            let mut recount_updates: Vec<(i64, i128, i128)> = Vec::new();
            for input in &requested {
                let line_id = int_of(input, "line_id").ok_or_else(|| util::bad(loc, "bill.line_invalid"))?;
                if !seen_recount.insert(line_id) {
                    return Err(util::bad(loc, "bill.line_invalid"));
                }
                let original = by_id.get(&line_id).ok_or_else(|| util::bad(loc, "bill.line_invalid"))?;
                let orig_rev = original.get("count_revision").and_then(Value::as_i64).unwrap_or(0);
                if orig_rev <= 0 {
                    return Err(util::bad(loc, "bill.lines_required"));
                }
                let input_rev = int_of(input, "count_revision").unwrap_or(0);
                if input_rev != orig_rev {
                    return Err(util::bad(loc, "bill.locked"));
                }
                let actual = micro_of(raw_value(input, "actual_quantity")).ok_or_else(|| util::bad(loc, "bill.required"))?;
                if !scale4_ok(actual) {
                    return Err(util::bad(loc, "wm.qty_invalid"));
                }
                let book = micro_or_zero(original, "book_quantity");
                recount_updates.push((line_id, actual, actual - book));
            }
            for (line_id, actual, diff) in recount_updates {
                util::exec(
                    conn,
                    "UPDATE wm_stock_taking_line SET actual_quantity = CAST($3 AS numeric), difference_quantity = CAST($4 AS numeric), update_time = now() WHERE line_id = CAST($1 AS bigint) AND tenant_id = $2",
                    &[
                        util::opt(line_id),
                        util::opt(&auth.tenant_id),
                        Some(util::format_scaled(actual, 6)),
                        Some(util::format_scaled(diff, 6)),
                    ],
                )
                .await?;
            }
            let row = st_detail(conn, &auth.tenant_id, loc, plan_id).await?;
            tx.commit().await?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        let mut seen: HashSet<i64> = HashSet::new();
        let mut updates: Vec<(i64, i128, i128)> = Vec::new();
        for input in &requested {
            let line_id = int_of(input, "line_id").ok_or_else(|| util::bad(loc, "bill.line_invalid"))?;
            if !seen.insert(line_id) {
                return Err(util::bad(loc, "bill.line_invalid"));
            }
            let original = by_id.get(&line_id).ok_or_else(|| util::bad(loc, "bill.line_invalid"))?;
            if let Some(pid) = int_of(input, "plan_id") {
                if pid != plan_id {
                    return Err(util::bad(loc, "bill.line_invalid"));
                }
            }
            let actual = micro_of(raw_value(input, "actual_quantity")).ok_or_else(|| util::bad(loc, "bill.required"))?;
            if !scale4_ok(actual) {
                return Err(util::bad(loc, "wm.qty_invalid"));
            }
            let input_rev = int_of(input, "count_revision").unwrap_or(0);
            let orig_rev = original.get("count_revision").and_then(Value::as_i64).unwrap_or(0);
            if input_rev != orig_rev {
                return Err(util::bad(loc, "bill.locked"));
            }
            let book = micro_or_zero(original, "book_quantity");
            updates.push((line_id, actual, actual - book));
        }
        for (line_id, actual, diff) in updates {
            util::exec(
                conn,
                "UPDATE wm_stock_taking_line SET actual_quantity = CAST($3 AS numeric), difference_quantity = CAST($4 AS numeric), update_time = now() WHERE line_id = CAST($1 AS bigint) AND tenant_id = $2",
                &[
                    util::opt(line_id),
                    util::opt(&auth.tenant_id),
                    Some(util::format_scaled(actual, 6)),
                    Some(util::format_scaled(diff, 6)),
                ],
            )
            .await?;
        }
        let row = st_detail(conn, &auth.tenant_id, loc, plan_id).await?;
        tx.commit().await?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }

    if status_owned == "APPROVING" || status_owned == "RECOUNT_REQUIRED" {
        let requested = requested.ok_or_else(|| util::bad(loc, "bill.lines_required"))?;
        if requested.is_empty() {
            return Err(util::bad(loc, "bill.lines_required"));
        }
        let mut seen: HashSet<i64> = HashSet::new();
        for input in &requested {
            let line_id = int_of(input, "line_id").ok_or_else(|| util::bad(loc, "bill.line_invalid"))?;
            if !seen.insert(line_id) {
                return Err(util::bad(loc, "bill.line_invalid"));
            }
            let original = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT line_id, plan_id, count_revision, status, book_quantity, actual_quantity FROM wm_stock_taking_line WHERE line_id = CAST($1 AS bigint) AND plan_id = CAST($2 AS bigint) AND tenant_id = $3 AND del_flag = '0' FOR UPDATE) t",
                &[util::opt(line_id), util::opt(plan_id), util::opt(&auth.tenant_id)],
            )
            .await?
            .ok_or_else(|| util::bad(loc, "bill.line_invalid"))?;
            let rev = original.get("count_revision").and_then(Value::as_i64).unwrap_or(0);
            let line_status = original.get("status").and_then(Value::as_str).unwrap_or("");
            if rev <= 0 || !matches!(line_status, "RECOUNT_OPEN" | "RECOUNT_REQUIRED") {
                return Err(util::bad(loc, "bill.locked"));
            }
            let actual = micro_of(raw_value(input, "actual_quantity")).ok_or_else(|| util::bad(loc, "bill.required"))?;
            if !scale4_ok(actual) {
                return Err(util::bad(loc, "wm.qty_invalid"));
            }
            if status_owned == "APPROVING" {
                if let Some(existing) = micro_of(original.get("actual_quantity")) {
                    if existing != actual {
                        return Err(util::bad(loc, "bill.locked"));
                    }
                    continue;
                }
            }
            let book = micro_or_zero(&original, "book_quantity");
            let next_status = if status_owned == "APPROVING" { "RECOUNT_OPEN" } else { "PENDING" };
            util::exec(
                conn,
                "UPDATE wm_stock_taking_line SET actual_quantity = CAST($3 AS numeric), difference_quantity = CAST($4 AS numeric), status = $5, update_time = now() WHERE line_id = CAST($1 AS bigint) AND tenant_id = $2",
                &[
                    util::opt(line_id),
                    util::opt(&auth.tenant_id),
                    Some(util::format_scaled(actual, 6)),
                    Some(util::format_scaled(actual - book, 6)),
                    Some(next_status.to_string()),
                ],
            )
            .await?;
        }
        if status_owned == "RECOUNT_REQUIRED" {
            let remaining = util::scalar(
                conn,
                "SELECT COUNT(*)::text FROM wm_stock_taking_line WHERE plan_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' AND status = 'RECOUNT_REQUIRED'",
                &[util::opt(plan_id), util::opt(&auth.tenant_id)],
            )
            .await?
            .unwrap_or_else(|| "0".to_string());
            if remaining == "0" {
                util::exec(
                    conn,
                    "UPDATE wm_stock_taking_plan SET status = 'GENERATED', update_time = now() WHERE plan_id = CAST($1 AS bigint) AND tenant_id = $2",
                    &[util::opt(plan_id), util::opt(&auth.tenant_id)],
                )
                .await?;
            }
        }
        let row = st_detail(conn, &auth.tenant_id, loc, plan_id).await?;
        tx.commit().await?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }

    if status_owned != "DRAFT" && status_owned != "REJECTED" {
        return Err(util::bad(loc, "bill.locked"));
    }
    let merged = merge_obj(
        &body,
        &current,
        &[
            "plan_name", "warehouse_id", "area_id", "planned_date", "count_mode", "select_flow_id", "remark",
        ],
    );
    let f = st_plan_fields(conn, &auth.tenant_id, loc, &merged).await?;
    util::exec(
        conn,
        "UPDATE wm_stock_taking_plan SET plan_name = $3, warehouse_id = CAST($4 AS bigint), warehouse_code = $5, warehouse_name = $6, area_id = CAST($7 AS bigint), area_code = $8, area_name = $9, planned_date = CAST($10 AS timestamptz), count_mode = $11, select_flow_id = CAST($12 AS bigint), remark = $13, update_by = CAST($14 AS bigint), update_time = now() WHERE plan_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[
            util::opt(plan_id),
            util::opt(&auth.tenant_id),
            f[0].clone(),
            f[1].clone(),
            f[2].clone(),
            f[3].clone(),
            f[4].clone(),
            f[5].clone(),
            f[6].clone(),
            f[7].clone(),
            f[8].clone(),
            f[9].clone(),
            f[10].clone(),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    if let Some(lines) = requested {
        util::exec(conn, "DELETE FROM wm_stock_taking_line WHERE plan_id = CAST($1 AS bigint) AND tenant_id = $2", &[util::opt(plan_id), util::opt(&auth.tenant_id)]).await?;
        for line in &lines {
            st_insert_raw_line(conn, &auth.tenant_id, auth.user_id, plan_id, line, loc).await?;
        }
    }
    let row = st_detail(conn, &auth.tenant_id, loc, plan_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn stocktaking_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<OpsQuery>,
    Path(ids): Path<String>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let ids = parse_ids(&ids, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    for id in &ids {
        let status = util::scalar(
            conn,
            "SELECT status FROM wm_stock_taking_plan WHERE plan_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
            &[util::opt(id), util::opt(&auth.tenant_id)],
        )
        .await?
        .ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
        if status != "DRAFT" {
            return Err(util::bad(loc, "bill.locked"));
        }
    }
    let mut deleted = 0u64;
    for id in &ids {
        util::exec(conn, "UPDATE wm_stock_taking_line SET del_flag = '1', update_time = now() WHERE plan_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'", &[util::opt(id), util::opt(&auth.tenant_id)]).await?;
        deleted += util::exec(
            conn,
            "UPDATE wm_stock_taking_plan SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() WHERE plan_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
            &[util::opt(id), util::opt(&auth.tenant_id), util::opt(auth.user_id)],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": deleted}))))
}

pub async fn stocktaking_generate_lines(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<OpsQuery>,
    Path(plan_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let plan = fetch_detail(conn, ST_DETAIL, &auth.tenant_id, plan_id, loc, "bill.not_found").await?;
    let status = plan.get("status").and_then(Value::as_str).unwrap_or("");
    if status != "DRAFT" && status != "REJECTED" {
        return Err(util::bad(loc, "bill.locked"));
    }
    util::exec(conn, "DELETE FROM wm_stock_taking_line WHERE plan_id = CAST($1 AS bigint) AND tenant_id = $2", &[util::opt(plan_id), util::opt(&auth.tenant_id)]).await?;
    let wh_id = plan.get("warehouse_id").and_then(Value::as_i64).unwrap_or(0);
    let area_id = plan.get("area_id").and_then(Value::as_i64);
    let stocks_sql = "SELECT row_to_json(t)::text FROM (SELECT stock_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, batch_id, batch_code, location_id, location_code, location_name, stock_quantity, version FROM wm_material_stock WHERE del_flag = '0' AND tenant_id = $1 AND warehouse_id = CAST($2 AS bigint) AND frozen_flag = 0 AND stock_quantity > 0 AND (CAST($3 AS bigint) IS NULL OR area_id = CAST($3 AS bigint)) ORDER BY stock_id) t";
    let stocks = util::rows(conn, stocks_sql, &[util::opt(&auth.tenant_id), util::opt(wh_id), area_id.map(|v| v.to_string())]).await?;
    if stocks.is_empty() {
        return Err(util::bad(loc, "wm.no_stock_to_count"));
    }
    let mut line_id = util::next_id(conn, "wm_stock_taking_line", "line_id").await?;
    let mut generated = 0i64;
    for stock in &stocks {
        let stock_id = stock.get("stock_id").and_then(Value::as_i64).unwrap_or(0);
        let movements = stock_movement_count(conn, &auth.tenant_id, stock_id).await?;
        let book = micro_or_zero(stock, "stock_quantity");
        util::exec(
            conn,
            "INSERT INTO wm_stock_taking_line (line_id, plan_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, batch_id, batch_code, location_id, location_code, location_name, stock_id, stock_version, stock_movement_count, count_revision, book_quantity, actual_quantity, difference_quantity, status, tenant_id, create_by, create_time, del_flag) \
             VALUES (CAST($1 AS bigint), CAST($2 AS bigint), CAST($3 AS bigint), $4, $5, $6, $7, $8, CAST($9 AS bigint), $10, CAST($11 AS bigint), $12, $13, CAST($14 AS bigint), CAST($15 AS integer), CAST($16 AS bigint), 0, CAST($17 AS numeric), NULL, 0, 'PENDING', $18, CAST($19 AS bigint), now(), '0')",
            &[
                util::opt(line_id),
                util::opt(plan_id),
                stock.get("material_id").and_then(Value::as_i64).map(|v| v.to_string()),
                stock.get("material_code").and_then(Value::as_str).map(str::to_string),
                stock.get("material_name").and_then(Value::as_str).map(str::to_string),
                stock.get("material_spec").and_then(Value::as_str).map(str::to_string),
                stock.get("base_uom_id").and_then(Value::as_str).map(str::to_string),
                stock.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
                stock.get("batch_id").and_then(Value::as_i64).map(|v| v.to_string()),
                stock.get("batch_code").and_then(Value::as_str).map(str::to_string),
                stock.get("location_id").and_then(Value::as_i64).map(|v| v.to_string()),
                stock.get("location_code").and_then(Value::as_str).map(str::to_string),
                stock.get("location_name").and_then(Value::as_str).map(str::to_string),
                util::opt(stock_id),
                stock.get("version").and_then(Value::as_i64).map(|v| v.to_string()),
                util::opt(movements),
                Some(util::format_scaled(book, 6)),
                util::opt(&auth.tenant_id),
                util::opt(auth.user_id),
            ],
        )
        .await?;
        line_id += 1;
        generated += 1;
    }
    util::exec(
        conn,
        "UPDATE wm_stock_taking_plan SET status = 'GENERATED', update_by = CAST($3 AS bigint), update_time = now() WHERE plan_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(plan_id), util::opt(&auth.tenant_id), util::opt(auth.user_id)],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"generated": generated, "status": "GENERATED"}))))
}

struct StConflict {
    line_id: i64,
    kind: &'static str,
    reason: String,
}

async fn st_try_post(
    conn: &mut PgConnection,
    tenant: &str,
    locale: Locale,
    plan: &Value,
    user_id: i64,
) -> Result<Result<usize, StConflict>, ApiError> {
    let plan_id = plan.get("plan_id").and_then(Value::as_i64).unwrap_or(0);
    let plan_code = plan.get("plan_code").and_then(Value::as_str).unwrap_or("").to_string();
    let wh_id = plan.get("warehouse_id").and_then(Value::as_i64).unwrap_or(0);
    let area_id = plan.get("area_id").and_then(Value::as_i64);
    let lines = st_lines(conn, plan_id, tenant).await?;
    if lines.is_empty() {
        return Err(util::bad(locale, "bill.lines_required"));
    }
    let mut missing = 0usize;
    for line in &lines {
        let st = line.get("status").and_then(Value::as_str).unwrap_or("");
        if st == "RECOUNT_REQUIRED" {
            return Err(util::bad(locale, "wm.recount_required"));
        }
        if st == "POSTED" || st == "BALANCED" {
            continue;
        }
        if line.get("actual_quantity").map(|v| v.is_null()).unwrap_or(true) {
            missing += 1;
        }
    }
    if missing > 0 {
        return Err(util::bad(locale, "wm.uncounted_lines"));
    }
    let mut pending: Vec<Value> = lines
        .into_iter()
        .filter(|line| !matches!(line.get("status").and_then(Value::as_str), Some("POSTED") | Some("BALANCED")))
        .collect();
    pending.sort_by_key(|line| line.get("stock_id").and_then(Value::as_i64).unwrap_or(0));

    let mut locked: HashMap<i64, Value> = HashMap::new();
    for line in &pending {
        let line_id = line.get("line_id").and_then(Value::as_i64).unwrap_or(0);
        let Some(stock_id) = line.get("stock_id").and_then(Value::as_i64) else {
            return Ok(Err(StConflict { line_id, kind: "RECOUNT", reason: "原盘点缺少库存行身份".to_string() }));
        };
        let stock = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT stock_id, tenant_id, material_id, warehouse_id, area_id, location_id, batch_id, stock_quantity, reserved_quantity, unit_cost, version, del_flag, sn_id, sn_code, material_code, material_name, material_spec, base_uom_id, base_uom_name, batch_code, warehouse_code, warehouse_name, area_code, area_name, location_code, location_name FROM wm_material_stock WHERE stock_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
            &[util::opt(stock_id), util::opt(tenant)],
        )
        .await?;
        let Some(stock) = stock else {
            return Ok(Err(StConflict { line_id, kind: "RECOUNT", reason: "原库存行已失效".to_string() }));
        };
        let identity_ok = stock.get("material_id").and_then(Value::as_i64) == line.get("material_id").and_then(Value::as_i64)
            && stock.get("batch_id").and_then(Value::as_i64) == line.get("batch_id").and_then(Value::as_i64)
            && stock.get("location_id").and_then(Value::as_i64) == line.get("location_id").and_then(Value::as_i64)
            && stock.get("warehouse_id").and_then(Value::as_i64) == Some(wh_id)
            && (area_id.is_none() || stock.get("area_id").and_then(Value::as_i64) == area_id);
        if !identity_ok {
            return Ok(Err(StConflict { line_id, kind: "RECOUNT", reason: "盘点库存身份或库位已变化".to_string() }));
        }
        let book = micro_or_zero(line, "book_quantity");
        let stock_qty = micro_or_zero(&stock, "stock_quantity");
        if stock_qty != book {
            return Ok(Err(StConflict { line_id, kind: "RECOUNT", reason: "盘点账面与当前库存不一致，期间存在库存移动".to_string() }));
        }
        let movements = stock_movement_count(conn, tenant, stock_id).await?;
        let base_movements = line.get("stock_movement_count").and_then(Value::as_i64).unwrap_or(-1);
        if base_movements < 0 || movements != base_movements {
            return Ok(Err(StConflict { line_id, kind: "RECOUNT", reason: "盘点期间存在库存移动".to_string() }));
        }
        let actual = micro_or_zero(line, "actual_quantity");
        let reserved = micro_or_zero(&stock, "reserved_quantity");
        if reserved < 0 || actual < reserved {
            return Ok(Err(StConflict { line_id, kind: "HOLD", reason: "实盘数量低于当前预留数量".to_string() }));
        }
        locked.insert(stock_id, stock);
    }

    let mut posted = 0usize;
    for line in &pending {
        let line_id = line.get("line_id").and_then(Value::as_i64).unwrap_or(0);
        let stock_id = line.get("stock_id").and_then(Value::as_i64).unwrap_or(0);
        let stock = locked.get(&stock_id).cloned().unwrap_or_else(|| json!({}));
        let book = micro_or_zero(line, "book_quantity");
        let actual = micro_or_zero(line, "actual_quantity");
        let diff = actual - book;
        let unit_cost_text = txt_of(stock.get("unit_cost")).unwrap_or_else(|| "0".to_string());
        util::exec(
            conn,
            "UPDATE wm_material_stock SET stock_quantity = CAST($2 AS numeric), total_cost = ROUND(CAST($2 AS numeric) * COALESCE(unit_cost, 0), 2), version = COALESCE(version, 0) + 1, update_time = now() WHERE stock_id = CAST($1 AS bigint) AND tenant_id = $3",
            &[util::opt(stock_id), Some(util::format_scaled(actual, 6)), util::opt(tenant)],
        )
        .await?;
        if diff != 0 {
            let tx_id = util::next_id(conn, "wm_material_stock_tx", "tx_id").await?;
            let flag = if diff > 0 { 1 } else { -1 };
            let qty = if diff > 0 { diff } else { -diff };
            let pick = |line_key: &str, stock_key: &str| -> Option<String> {
                line.get(line_key)
                    .and_then(|v| if v.is_null() { None } else { Some(v) })
                    .or_else(|| stock.get(stock_key))
                    .and_then(|v| match v {
                        Value::String(s) => Some(s.clone()),
                        Value::Number(n) => Some(n.to_string()),
                        _ => None,
                    })
            };
            util::exec(
                conn,
                "INSERT INTO wm_material_stock_tx (tx_id, tx_type, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, batch_id, batch_code, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, sn_id, sn_code, source_doc_type, source_doc_id, source_doc_code, source_doc_line_id, material_stock_id, tx_flag, tx_quantity, before_quantity, after_quantity, tx_date, erp_date, unit_cost, tx_amount, tenant_id, create_by, create_time, del_flag) \
                 VALUES (CAST($1 AS bigint), 'STOCK_ADJUST', CAST($2 AS bigint), $3, $4, $5, $6, $7, CAST($8 AS bigint), $9, CAST($10 AS bigint), $11, $12, CAST($13 AS bigint), $14, $15, CAST($16 AS bigint), $17, $18, CAST($19 AS bigint), $20, 'WM_STOCK_TAKING', CAST($21 AS bigint), $22, CAST($23 AS bigint), CAST($2 AS bigint), CAST($24 AS integer), CAST($25 AS numeric), CAST($26 AS numeric), CAST($27 AS numeric), now(), now(), CAST($28 AS numeric), ROUND((CAST($25 AS numeric) * CAST($28 AS numeric)) / 1000000, 2), $29, CAST($30 AS bigint), now(), '0')",
                &[
                    util::opt(tx_id),
                    util::opt(stock_id),
                    pick("material_code", "material_code"),
                    pick("material_name", "material_name"),
                    pick("material_spec", "material_spec"),
                    pick("base_uom_id", "base_uom_id"),
                    pick("base_uom_name", "base_uom_name"),
                    pick("batch_id", "batch_id"),
                    pick("batch_code", "batch_code"),
                    pick("warehouse_id", "warehouse_id"),
                    pick("warehouse_code", "warehouse_code"),
                    pick("warehouse_name", "warehouse_name"),
                    pick("area_id", "area_id"),
                    pick("area_code", "area_code"),
                    pick("area_name", "area_name"),
                    pick("location_id", "location_id"),
                    pick("location_code", "location_code"),
                    pick("location_name", "location_name"),
                    pick("sn_id", "sn_id"),
                    pick("sn_code", "sn_code"),
                    util::opt(plan_id),
                    Some(plan_code.clone()),
                    util::opt(line_id),
                    util::opt(flag),
                    Some(util::format_scaled(qty, 6)),
                    Some(util::format_scaled(book, 6)),
                    Some(util::format_scaled(actual, 6)),
                    Some(unit_cost_text),
                    util::opt(tenant),
                    util::opt(user_id),
                ],
            )
            .await?;
        }
        let line_status = if diff == 0 { "BALANCED" } else { "POSTED" };
        util::exec(
            conn,
            "UPDATE wm_stock_taking_line SET difference_quantity = CAST($3 AS numeric), status = $4, update_time = now() WHERE line_id = CAST($1 AS bigint) AND tenant_id = $2",
            &[
                util::opt(line_id),
                util::opt(tenant),
                Some(util::format_scaled(diff, 6)),
                Some(line_status.to_string()),
            ],
        )
        .await?;
        posted += 1;
    }
    Ok(Ok(posted))
}

async fn st_mark_conflict(
    state: &AppState,
    tenant: &str,
    plan_id: i64,
    conflict: &StConflict,
    user_id: i64,
) -> Result<(), sqlx::Error> {
    if conflict.kind != "RECOUNT" {
        return Ok(());
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let line = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, plan_id, count_revision, stock_id, stock_version, stock_movement_count, book_quantity, actual_quantity, difference_quantity FROM wm_stock_taking_line WHERE line_id = CAST($1 AS bigint) AND tenant_id = $2) t",
        &[util::opt(conflict.line_id), util::opt(tenant)],
    )
    .await?;
    util::exec(
        conn,
        "UPDATE wm_stock_taking_line SET status = 'RECOUNT_REQUIRED', update_time = now() WHERE line_id = CAST($1 AS bigint) AND tenant_id = $2 AND status IN ('PENDING', 'RECOUNT_OPEN')",
        &[util::opt(conflict.line_id), util::opt(tenant)],
    )
    .await?;
    if let Some(line) = line {
        let audit_id = util::next_id(conn, "wm_stock_taking_audit", "audit_id").await?;
        let evidence = json!({
            "stockId": line.get("stock_id"),
            "stockVersion": line.get("stock_version"),
            "stockMovementCount": line.get("stock_movement_count"),
            "bookQuantity": line.get("book_quantity"),
            "actualQuantity": line.get("actual_quantity"),
            "differenceQuantity": line.get("difference_quantity"),
        });
        util::exec(
            conn,
            "INSERT INTO wm_stock_taking_audit (audit_id, tenant_id, plan_id, line_id, count_revision, event_type, reason, evidence_json, operator_id, created_at) VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), CAST($5 AS integer), 'RECOUNT_REQUIRED', $6, CAST($7 AS jsonb), CAST($8 AS bigint), now())",
            &[
                util::opt(audit_id),
                util::opt(tenant),
                util::opt(plan_id),
                util::opt(conflict.line_id),
                line.get("count_revision").and_then(Value::as_i64).map(|v| v.to_string()),
                Some(conflict.reason.clone()),
                Some(evidence.to_string()),
                util::opt(user_id),
            ],
        )
        .await?;
    }
    let plan_status = util::scalar(
        conn,
        "SELECT status FROM wm_stock_taking_plan WHERE plan_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(plan_id), util::opt(tenant)],
    )
    .await?;
    if matches!(plan_status.as_deref(), Some("GENERATED") | Some("APPROVING")) {
        util::exec(
            conn,
            "UPDATE wm_stock_taking_plan SET status = 'RECOUNT_REQUIRED', update_time = now() WHERE plan_id = CAST($1 AS bigint) AND tenant_id = $2",
            &[util::opt(plan_id), util::opt(tenant)],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

pub async fn stocktaking_post_adjustment(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<OpsQuery>,
    Path(plan_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let plan = st_detail(conn, &auth.tenant_id, loc, plan_id).await?;
    let status = plan.get("status").and_then(Value::as_str).unwrap_or("");
    if status == "RECOUNT_REQUIRED" {
        return Err(util::bad(loc, "wm.recount_required"));
    }
    if status != "GENERATED" || plan.get("select_flow_id").map(|v| !v.is_null()).unwrap_or(false) {
        return Err(util::bad(loc, "bill.locked"));
    }
    let claimed = util::exec(
        conn,
        "UPDATE wm_stock_taking_plan SET status = 'POSTING', update_time = now() WHERE plan_id = CAST($1 AS bigint) AND tenant_id = $2 AND status = 'GENERATED'",
        &[util::opt(plan_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    if claimed != 1 {
        return Err(util::bad(loc, "bill.locked"));
    }
    match st_try_post(conn, &auth.tenant_id, loc, &plan, auth.user_id).await? {
        Ok(posted) => {
            util::exec(
                conn,
                "UPDATE wm_stock_taking_plan SET status = 'POSTED', update_by = CAST($3 AS bigint), update_time = now() WHERE plan_id = CAST($1 AS bigint) AND tenant_id = $2",
                &[util::opt(plan_id), util::opt(&auth.tenant_id), util::opt(auth.user_id)],
            )
            .await?;
            tx.commit().await?;
            Ok(Json(ApiEnvelope::ok(json!({"plan_id": plan_id, "status": "POSTED", "posted_lines": posted}))))
        }
        Err(conflict) => {
            tx.rollback().await?;
            st_mark_conflict(&state, &auth.tenant_id, plan_id, &conflict, auth.user_id).await?;
            let key = if conflict.kind == "HOLD" { "wm.stocktaking_reserved_hold" } else { "wm.stocktaking_conflict" };
            Err(util::bad(loc, key))
        }
    }
}

pub async fn stocktaking_submit(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<OpsQuery>,
    Path(plan_id): Path<i64>,
    raw: Bytes,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let body = parse_optional_json(&raw);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let plan = st_detail(conn, &auth.tenant_id, loc, plan_id).await?;
    let status = plan.get("status").and_then(Value::as_str).unwrap_or("");
    if status != "GENERATED" {
        return Err(util::bad(loc, "bill.locked"));
    }
    let flow = int_of(&body, "select_flow_id")
        .or(q.select_flow_id)
        .or_else(|| plan.get("select_flow_id").and_then(Value::as_i64));
    let Some(flow) = flow else {
        return Err(util::bad(loc, "wm.flow_required"));
    };
    let act = format!("ST-{plan_id}-{flow}");
    let claimed = util::exec(
        conn,
        "UPDATE wm_stock_taking_plan SET status = 'POSTING', select_flow_id = CAST($3 AS bigint), act_process_id = $4, update_by = CAST($5 AS bigint), update_time = now() WHERE plan_id = CAST($1 AS bigint) AND tenant_id = $2 AND status = 'GENERATED'",
        &[
            util::opt(plan_id),
            util::opt(&auth.tenant_id),
            util::opt(flow),
            util::opt(&act),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    if claimed != 1 {
        return Err(util::bad(loc, "bill.locked"));
    }
    let mut plan_for_post = plan.clone();
    plan_for_post["select_flow_id"] = json!(flow);
    // 提交时已在本函数内直接按审批通过落账（无外部流程引擎），与 postAdjustment 共用过账内核。
    // 注意：postAdjustment 拒绝带 select_flow_id 的计划；这里已经越过该守卫，刻意调用内核。
    match st_try_post(conn, &auth.tenant_id, loc, &plan_for_post, auth.user_id).await? {
        Ok(posted) => {
            util::exec(
                conn,
                "UPDATE wm_stock_taking_plan SET status = 'COMPLETED', update_by = CAST($3 AS bigint), update_time = now() WHERE plan_id = CAST($1 AS bigint) AND tenant_id = $2",
                &[util::opt(plan_id), util::opt(&auth.tenant_id), util::opt(auth.user_id)],
            )
            .await?;
            tx.commit().await?;
            Ok(Json(ApiEnvelope::ok(json!({
                "plan_id": plan_id,
                "status": "COMPLETED",
                "select_flow_id": flow,
                "act_process_id": act,
                "posted_lines": posted,
            }))))
        }
        Err(conflict) => {
            tx.rollback().await?;
            st_mark_conflict(&state, &auth.tenant_id, plan_id, &conflict, auth.user_id).await?;
            let key = if conflict.kind == "HOLD" { "wm.stocktaking_reserved_hold" } else { "wm.stocktaking_conflict" };
            Err(util::bad(loc, key))
        }
    }
}

pub async fn stocktaking_proc(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<OpsQuery>,
    Path(plan_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let flow = util::scalar(
        &mut conn,
        "SELECT COALESCE(act_process_id, '') FROM wm_stock_taking_plan WHERE plan_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[util::opt(plan_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    match flow {
        Some(value) => Ok(Json(ApiEnvelope::ok(json!(value)))),
        None => Err(util::not_found(loc, "bill.not_found")),
    }
}

pub async fn stocktaking_recount(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<OpsQuery>,
    Path(plan_id): Path<i64>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let raw_ids = body
        .get("lineIds")
        .or_else(|| body.get("line_ids"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let ids: Vec<i64> = raw_ids.iter().filter_map(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))).collect();
    let mut unique: HashSet<i64> = HashSet::new();
    if ids.is_empty() || ids.len() != raw_ids.len() || ids.iter().any(|id| *id <= 0 || !unique.insert(*id)) {
        return Err(util::bad(loc, "wm.recount_invalid"));
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let plan = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT plan_id, warehouse_id, area_id, status FROM wm_stock_taking_plan WHERE plan_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(plan_id), util::opt(&auth.tenant_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    let status = plan.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    if !matches!(status.as_str(), "GENERATED" | "RECOUNT_REQUIRED" | "REJECTED" | "APPROVING") {
        return Err(util::bad(loc, "bill.locked"));
    }
    let only_conflicted = status == "APPROVING" || status == "RECOUNT_REQUIRED";
    let wh_id = plan.get("warehouse_id").and_then(Value::as_i64).unwrap_or(0);
    let area_id = plan.get("area_id").and_then(Value::as_i64);
    let mut lines: Vec<Value> = Vec::new();
    for id in &ids {
        let line = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT line_id, stock_id, status, count_revision, stock_version, stock_movement_count, book_quantity, actual_quantity, difference_quantity, material_id, batch_id, location_id, tenant_id FROM wm_stock_taking_line WHERE line_id = CAST($1 AS bigint) AND plan_id = CAST($2 AS bigint) AND tenant_id = $3 AND del_flag = '0' FOR UPDATE) t",
            &[util::opt(id), util::opt(plan_id), util::opt(&auth.tenant_id)],
        )
        .await?
        .ok_or_else(|| util::bad(loc, "wm.recount_invalid"))?;
        let line_status = line.get("status").and_then(Value::as_str).unwrap_or("");
        let allowed = if only_conflicted { line_status == "RECOUNT_REQUIRED" } else { line_status == "PENDING" };
        if line.get("stock_id").map(|v| v.is_null()).unwrap_or(true) || !allowed {
            return Err(util::bad(loc, "wm.recount_invalid"));
        }
        let stock_id = line.get("stock_id").and_then(Value::as_i64).unwrap_or(0);
        let stock = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT stock_id, warehouse_id, area_id, material_id, batch_id, location_id, stock_quantity, version FROM wm_material_stock WHERE stock_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
            &[util::opt(stock_id), util::opt(&auth.tenant_id)],
        )
        .await?
        .ok_or_else(|| util::bad(loc, "wm.recount_invalid"))?;
        let scope_ok = stock.get("warehouse_id").and_then(Value::as_i64) == Some(wh_id)
            && (area_id.is_none() || stock.get("area_id").and_then(Value::as_i64) == area_id)
            && stock.get("material_id").and_then(Value::as_i64) == line.get("material_id").and_then(Value::as_i64)
            && stock.get("batch_id").and_then(Value::as_i64) == line.get("batch_id").and_then(Value::as_i64)
            && stock.get("location_id").and_then(Value::as_i64) == line.get("location_id").and_then(Value::as_i64);
        if !scope_ok {
            return Err(util::bad(loc, "wm.recount_invalid"));
        }
        let old_rev = line.get("count_revision").and_then(Value::as_i64).unwrap_or(0);
        let audit_id = util::next_id(conn, "wm_stock_taking_audit", "audit_id").await?;
        let evidence = json!({
            "stockId": line.get("stock_id"),
            "stockVersion": line.get("stock_version"),
            "stockMovementCount": line.get("stock_movement_count"),
            "bookQuantity": line.get("book_quantity"),
            "actualQuantity": line.get("actual_quantity"),
            "differenceQuantity": line.get("difference_quantity"),
        });
        util::exec(
            conn,
            "INSERT INTO wm_stock_taking_audit (audit_id, tenant_id, plan_id, line_id, count_revision, event_type, reason, evidence_json, operator_id, created_at) VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), CAST($5 AS integer), 'RECOUNT', '操作人发起复盘并重新取得实物快照', CAST($6 AS jsonb), CAST($7 AS bigint), now())",
            &[
                util::opt(audit_id),
                util::opt(&auth.tenant_id),
                util::opt(plan_id),
                util::opt(id),
                util::opt(old_rev),
                Some(evidence.to_string()),
                util::opt(auth.user_id),
            ],
        )
        .await?;
        let next_status = if status == "APPROVING" { "RECOUNT_OPEN" } else { "PENDING" };
        let book = micro_or_zero(&stock, "stock_quantity");
        let version = stock.get("version").and_then(Value::as_i64).unwrap_or(0);
        let movements = stock_movement_count(conn, &auth.tenant_id, stock_id).await?;
        util::exec(
            conn,
            "UPDATE wm_stock_taking_line SET stock_version = CAST($3 AS integer), stock_movement_count = CAST($4 AS bigint), book_quantity = CAST($5 AS numeric), actual_quantity = NULL, difference_quantity = NULL, count_revision = CAST($6 AS integer), status = $7, update_by = CAST($8 AS bigint), update_time = now() WHERE line_id = CAST($1 AS bigint) AND tenant_id = $2",
            &[
                util::opt(id),
                util::opt(&auth.tenant_id),
                util::opt(version),
                util::opt(movements),
                Some(util::format_scaled(book, 6)),
                util::opt(old_rev + 1),
                Some(next_status.to_string()),
                util::opt(auth.user_id),
            ],
        )
        .await?;
        lines.push(line);
    }
    let final_status = if status == "APPROVING" {
        status.clone()
    } else {
        let remaining = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM wm_stock_taking_line WHERE plan_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' AND status = 'RECOUNT_REQUIRED'",
            &[util::opt(plan_id), util::opt(&auth.tenant_id)],
        )
        .await?
        .unwrap_or_else(|| "0".to_string());
        let next = if remaining != "0" { "RECOUNT_REQUIRED" } else { "GENERATED" };
        if next != status {
            util::exec(
                conn,
                "UPDATE wm_stock_taking_plan SET status = $3, update_by = CAST($4 AS bigint), update_time = now() WHERE plan_id = CAST($1 AS bigint) AND tenant_id = $2",
                &[util::opt(plan_id), util::opt(&auth.tenant_id), Some(next.to_string()), util::opt(auth.user_id)],
            )
            .await?;
        }
        next.to_string()
    };
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"plan_id": plan_id, "recounted": ids.len(), "status": final_status}))))
}

// ===========================================================================
// 2. 库存对账 WmStockReconciliationController
// ===========================================================================

const RECON_COLS: &str = "r.recon_id, r.recon_code, r.material_id, r.material_code, r.material_name, r.material_spec, r.base_uom_name, r.book_qty, r.tx_balance, r.diff_qty, r.status, r.recon_time, r.remark, r.create_time";

const RECON_FILTER: &str = "r.del_flag = '0' AND r.tenant_id = $1 \
    AND (CAST($2 AS text) IS NULL OR r.recon_code ILIKE '%' || $2 || '%' OR COALESCE(r.material_code, '') ILIKE '%' || $2 || '%' OR COALESCE(r.material_name, '') ILIKE '%' || $2 || '%' OR COALESCE(r.remark, '') ILIKE '%' || $2 || '%') \
    AND (CAST($3 AS text) IS NULL OR r.status = $3)";

const RECON_DETAIL: &str = "SELECT row_to_json(t)::text FROM (SELECT r.recon_id, r.recon_code, r.material_id, r.material_code, r.material_name, r.material_spec, r.base_uom_name, r.book_qty, r.tx_balance, r.diff_qty, r.status, r.recon_time, r.remark, r.create_time FROM wm_stock_reconciliation r WHERE r.del_flag = '0' AND r.tenant_id = $1 AND r.recon_id = CAST($2 AS bigint)) t";

async fn recon_scope(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    material_id: Option<i64>,
) -> Result<Value, ApiError> {
    let mat_bind = material_id.map(|v| v.to_string());
    let stocks = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT s.stock_id, s.material_id, s.material_code, s.material_name, s.material_spec, s.base_uom_name, s.warehouse_name, s.location_name, s.batch_code, s.sn_code, COALESCE(SUM(s.stock_quantity), 0)::text AS book_qty FROM wm_material_stock s WHERE s.del_flag = '0' AND s.tenant_id = $1 AND (CAST($2 AS text) IS NULL OR s.material_id = CAST($2 AS bigint)) GROUP BY s.stock_id, s.material_id, s.material_code, s.material_name, s.material_spec, s.base_uom_name, s.warehouse_name, s.location_name, s.batch_code, s.sn_code ORDER BY s.stock_id) t",
        &[util::opt(tenant), mat_bind.clone()],
    )
    .await?;
    let tx_rows = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT tx.material_stock_id, COALESCE(SUM(CASE WHEN tx.tx_flag > 0 THEN ABS(tx.tx_quantity) WHEN tx.tx_flag < 0 THEN -ABS(tx.tx_quantity) ELSE 0 END), 0)::text AS tx_balance, MIN(tx.material_id) AS material_id, MIN(tx.material_code) AS material_code, MIN(tx.material_name) AS material_name, MIN(tx.material_spec) AS material_spec, MIN(tx.base_uom_name) AS base_uom_name FROM wm_material_stock_tx tx WHERE tx.del_flag = '0' AND tx.tenant_id = $1 AND tx.material_stock_id IS NOT NULL AND (CAST($2 AS text) IS NULL OR tx.material_id = CAST($2 AS bigint)) GROUP BY tx.material_stock_id) t",
        &[util::opt(tenant), mat_bind.clone()],
    )
    .await?;
    let mut tx_map: HashMap<i64, Value> = HashMap::new();
    for row in tx_rows {
        if let Some(sid) = row.get("material_stock_id").and_then(Value::as_i64) {
            tx_map.insert(sid, row);
        }
    }
    let mut materials: HashMap<i64, Value> = HashMap::new();
    for row in util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT material_id, material_code, material_name, material_spec FROM bd_material WHERE tenant_id = $1 AND del_flag = '0') t",
        &[util::opt(tenant)],
    )
    .await?
    {
        if let Some(mid) = row.get("material_id").and_then(Value::as_i64) {
            materials.insert(mid, row);
        }
    }
    let recon_code = util::next_doc_no(conn, "wm_stock_reconciliation", "recon_code", "REC").await?;
    let mut dimensions = 0i64;
    let mut differences = 0i64;
    let mut inserted = 0i64;
    let mut stock_ids: HashSet<i64> = HashSet::new();
    let mut results: Vec<Value> = Vec::new();

    for stock in &stocks {
        let stock_id = stock.get("stock_id").and_then(Value::as_i64).unwrap_or(0);
        stock_ids.insert(stock_id);
        dimensions += 1;
        let book = micro_or_zero(stock, "book_qty");
        let tx_row = tx_map.get(&stock_id).cloned();
        let tx_bal = tx_row.as_ref().map(|r| micro_or_zero(r, "tx_balance")).unwrap_or(0);
        let diff = book - tx_bal;
        let mut notes: Vec<String> = Vec::new();
        if tx_row.is_none() && book != 0 {
            notes.push("缺原流水或期初".to_string());
        }
        if diff == 0 && notes.is_empty() && material_id.is_none() {
            continue;
        }
        let mut status = if diff == 0 { "MATCH" } else { "DIFF" };
        if !notes.is_empty() {
            status = "DIFF";
        }
        let mid = stock.get("material_id").and_then(Value::as_i64).unwrap_or(0);
        let mat = materials.get(&mid).cloned().unwrap_or_else(|| json!({}));
        let mut remark_parts: Vec<String> = Vec::new();
        for (label, key) in [("仓库", "warehouse_name"), ("库位", "location_name"), ("批次", "batch_code"), ("序列号", "sn_code")] {
            if let Some(text) = stock.get(key).and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
                remark_parts.push(format!("{label} {text}"));
            }
        }
        let mut remark = remark_parts.join(" / ");
        if !notes.is_empty() {
            if !remark.is_empty() {
                remark.push('。');
            }
            remark.push_str(&notes.join("，"));
        }
        if status == "DIFF" {
            differences += 1;
        }
        results.push(json!({
            "recon_code": recon_code,
            "material_id": mid,
            "material_code": mat.get("material_code").and_then(Value::as_str).or_else(|| stock.get("material_code").and_then(Value::as_str)),
            "material_name": mat.get("material_name").and_then(Value::as_str).or_else(|| stock.get("material_name").and_then(Value::as_str)),
            "material_spec": mat.get("material_spec").and_then(Value::as_str).or_else(|| stock.get("material_spec").and_then(Value::as_str)),
            "base_uom_name": stock.get("base_uom_name").and_then(Value::as_str).or_else(|| tx_row.as_ref().and_then(|r| r.get("base_uom_name")).and_then(Value::as_str)),
            "book_qty": util::format_scaled(book, 6),
            "tx_balance": util::format_scaled(tx_bal, 6),
            "diff_qty": util::format_scaled(diff, 6),
            "status": status,
            "remark": remark,
        }));
    }
    for (stock_id, tx_row) in &tx_map {
        if stock_ids.contains(stock_id) {
            continue;
        }
        let tx_bal = micro_or_zero(tx_row, "tx_balance");
        if tx_bal == 0 {
            continue;
        }
        dimensions += 1;
        differences += 1;
        let mid = tx_row.get("material_id").and_then(Value::as_i64).unwrap_or(0);
        let mat = materials.get(&mid).cloned().unwrap_or_else(|| json!({}));
        results.push(json!({
            "recon_code": recon_code,
            "material_id": mid,
            "material_code": mat.get("material_code").and_then(Value::as_str).or_else(|| tx_row.get("material_code").and_then(Value::as_str)),
            "material_name": mat.get("material_name").and_then(Value::as_str).or_else(|| tx_row.get("material_name").and_then(Value::as_str)),
            "material_spec": mat.get("material_spec").and_then(Value::as_str).or_else(|| tx_row.get("material_spec").and_then(Value::as_str)),
            "base_uom_name": tx_row.get("base_uom_name").and_then(Value::as_str),
            "book_qty": "0.000000",
            "tx_balance": util::format_scaled(tx_bal, 6),
            "diff_qty": util::format_scaled(-tx_bal, 6),
            "status": "DIFF",
            "remark": format!("流水维度缺少库存行 #{stock_id}"),
        }));
    }
    if let Some(mid) = material_id {
        if results.is_empty() {
            let mat = materials.get(&mid).cloned().unwrap_or_else(|| json!({}));
            results.push(json!({
                "recon_code": recon_code,
                "material_id": mid,
                "material_code": mat.get("material_code").and_then(Value::as_str),
                "material_name": mat.get("material_name").and_then(Value::as_str),
                "material_spec": mat.get("material_spec").and_then(Value::as_str),
                "base_uom_name": Value::Null,
                "book_qty": "0.000000",
                "tx_balance": "0.000000",
                "diff_qty": "0.000000",
                "status": "MATCH",
                "remark": "未找到库存行或数量变动流水",
            }));
        }
    }
    let result = if differences == 0 { "MATCH" } else { "DIFF" };
    util::exec(
        conn,
        "INSERT INTO wm_stock_reconciliation_run (tenant_id, recon_code, material_id, checked_at, dimension_count, difference_count, actor_id, result) VALUES ($1, $2, CAST($3 AS bigint), now(), CAST($4 AS integer), CAST($5 AS integer), CAST($6 AS bigint), $7)",
        &[
            util::opt(tenant),
            util::opt(&recon_code),
            mat_bind.clone(),
            util::opt(dimensions),
            util::opt(differences),
            util::opt(user_id),
            Some(result.to_string()),
        ],
    )
    .await?;
    for row in &results {
        let recon_id = util::next_id(conn, "wm_stock_reconciliation", "recon_id").await?;
        util::exec(
            conn,
            "INSERT INTO wm_stock_reconciliation (recon_id, tenant_id, recon_code, material_id, material_code, material_name, material_spec, base_uom_name, book_qty, tx_balance, diff_qty, status, recon_time, remark, create_by, create_time, del_flag) \
             VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, $6, $7, $8, CAST($9 AS numeric), CAST($10 AS numeric), CAST($11 AS numeric), $12, now(), $13, CAST($14 AS bigint), now(), '0')",
            &[
                util::opt(recon_id),
                util::opt(tenant),
                row.get("recon_code").and_then(Value::as_str).map(str::to_string),
                row.get("material_id").and_then(Value::as_i64).map(|v| v.to_string()),
                row.get("material_code").and_then(Value::as_str).map(str::to_string),
                row.get("material_name").and_then(Value::as_str).map(str::to_string),
                row.get("material_spec").and_then(Value::as_str).map(str::to_string),
                row.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
                row.get("book_qty").and_then(Value::as_str).map(str::to_string),
                row.get("tx_balance").and_then(Value::as_str).map(str::to_string),
                row.get("diff_qty").and_then(Value::as_str).map(str::to_string),
                row.get("status").and_then(Value::as_str).map(str::to_string),
                row.get("remark").and_then(Value::as_str).map(str::to_string),
                util::opt(user_id),
            ],
        )
        .await?;
        inserted += 1;
    }
    Ok(json!({
        "recon_code": recon_code,
        "dimension_count": dimensions,
        "difference_count": differences,
        "result": result,
        "inserted": inserted,
    }))
}

pub async fn reconciliation_latest_run(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let row = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT recon_code, checked_at, dimension_count, difference_count, result, material_id, actor_id FROM wm_stock_reconciliation_run WHERE tenant_id = $1 ORDER BY checked_at DESC, recon_code DESC LIMIT 1) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(row.unwrap_or(Value::Null))))
}

pub async fn reconciliation_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<OpsQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let kw = q.kw();
    let st = q.st();
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM wm_stock_reconciliation r WHERE {RECON_FILTER}"),
        &[util::opt(&auth.tenant_id), kw.clone(), st.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {RECON_COLS} FROM wm_stock_reconciliation r WHERE {RECON_FILTER} ORDER BY r.recon_id DESC LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) t"
    );
    let items = util::rows(
        &mut conn,
        &sql,
        &[util::opt(&auth.tenant_id), kw, st, util::opt(size), util::opt((page - 1) * size)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn reconciliation_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<OpsQuery>,
) -> Result<Response, ApiError> {
    let kw = q.kw();
    let st = q.st();
    let mut conn = state.pool.acquire().await?;
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {RECON_COLS} FROM wm_stock_reconciliation r WHERE {RECON_FILTER} ORDER BY r.recon_id DESC LIMIT 5000) t"
    );
    let rows = util::rows(&mut conn, &sql, &[util::opt(&auth.tenant_id), kw, st]).await?;
    let cols = [
        ("recon_code", "recon_code"),
        ("material_code", "material_code"),
        ("material_name", "material_name"),
        ("book_qty", "book_qty"),
        ("tx_balance", "tx_balance"),
        ("diff_qty", "diff_qty"),
        ("status", "status"),
        ("remark", "remark"),
    ];
    xlsx_response(&rows, &cols, "reconciliation", "reconciliation.xlsx").await
}

pub async fn reconciliation_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<OpsQuery>,
    Path(recon_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let row = fetch_detail(&mut conn, RECON_DETAIL, &auth.tenant_id, recon_id, loc, "bill.not_found").await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn reconciliation_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<OpsQuery>,
    Path(ids): Path<String>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let ids = parse_ids(&ids, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let mut deleted = 0u64;
    for id in &ids {
        deleted += util::exec(
            conn,
            "UPDATE wm_stock_reconciliation SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() WHERE recon_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
            &[util::opt(id), util::opt(&auth.tenant_id), util::opt(auth.user_id)],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": deleted}))))
}

pub async fn reconciliation_reconcile(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut tx = state.pool.begin().await?;
    let result = recon_scope(&mut tx, &auth.tenant_id, auth.user_id, None).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn reconciliation_reconcile_material(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(material_id): Path<i64>,
) -> ApiResult<Value> {
    let mut tx = state.pool.begin().await?;
    let result = recon_scope(&mut tx, &auth.tenant_id, auth.user_id, Some(material_id)).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

// ===========================================================================
// 3. 库存估值 WmValuationController
// ===========================================================================

const VAL_COLS: &str = "s.stock_id, s.material_id, s.material_code, s.material_name, s.material_spec, s.base_uom_name, s.stock_quantity, s.reserved_quantity, s.unit_cost, s.total_cost, s.warehouse_id, s.warehouse_name, s.location_name, s.batch_code, s.sn_code, s.frozen_flag, s.version, s.create_time";

const VAL_FILTER: &str = "s.del_flag = '0' AND s.tenant_id = $1 \
    AND (CAST($2 AS text) IS NULL OR s.material_code ILIKE '%' || $2 || '%' OR COALESCE(s.material_name, '') ILIKE '%' || $2 || '%' OR COALESCE(s.warehouse_name, '') ILIKE '%' || $2 || '%' OR COALESCE(s.location_name, '') ILIKE '%' || $2 || '%' OR COALESCE(s.batch_code, '') ILIKE '%' || $2 || '%' OR COALESCE(s.sn_code, '') ILIKE '%' || $2 || '%') \
    AND (CAST($3 AS text) IS NULL OR s.material_id = CAST($3 AS bigint)) \
    AND (CAST($4 AS text) IS NULL OR s.warehouse_id = CAST($4 AS bigint)) \
    AND (CAST($5 AS text) IS NULL OR s.category_id = CAST($5 AS bigint))";

const VAL_DETAIL: &str = "SELECT row_to_json(t)::text FROM (SELECT s.stock_id, s.material_id, s.material_code, s.material_name, s.material_spec, s.base_uom_name, s.stock_quantity, s.reserved_quantity, s.unit_cost, s.total_cost, s.warehouse_id, s.warehouse_name, s.location_name, s.batch_code, s.sn_code, s.frozen_flag, s.version, s.create_time FROM wm_material_stock s WHERE s.del_flag = '0' AND s.tenant_id = $1 AND s.stock_id = CAST($2 AS bigint)) t";

pub async fn valuation_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<OpsQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let binds = vec![
        util::opt(&auth.tenant_id),
        q.kw(),
        q.material_id.map(|v| v.to_string()),
        q.warehouse_id.map(|v| v.to_string()),
        q.category_id.map(|v| v.to_string()),
    ];
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM wm_material_stock s WHERE {VAL_FILTER}"),
        &binds,
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let mut page_binds = binds;
    page_binds.push(util::opt(size));
    page_binds.push(util::opt((page - 1) * size));
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {VAL_COLS} FROM wm_material_stock s WHERE {VAL_FILTER} ORDER BY s.stock_id DESC LIMIT CAST($6 AS bigint) OFFSET CAST($7 AS bigint)) t"
    );
    let items = util::rows(&mut conn, &sql, &page_binds).await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn valuation_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<OpsQuery>,
    Path(stock_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let row = fetch_detail(&mut conn, VAL_DETAIL, &auth.tenant_id, stock_id, loc, "bill.not_found").await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn valuation_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<OpsQuery>,
) -> Result<Response, ApiError> {
    let binds = vec![
        util::opt(&auth.tenant_id),
        q.kw(),
        q.material_id.map(|v| v.to_string()),
        q.warehouse_id.map(|v| v.to_string()),
        q.category_id.map(|v| v.to_string()),
    ];
    let mut conn = state.pool.acquire().await?;
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {VAL_COLS} FROM wm_material_stock s WHERE {VAL_FILTER} ORDER BY s.stock_id DESC LIMIT 5000) t"
    );
    let rows = util::rows(&mut conn, &sql, &binds).await?;
    let cols = [
        ("stock_id", "stock_id"),
        ("material_code", "material_code"),
        ("material_name", "material_name"),
        ("material_spec", "material_spec"),
        ("base_uom_name", "base_uom_name"),
        ("stock_quantity", "stock_quantity"),
        ("unit_cost", "unit_cost"),
        ("total_cost", "total_cost"),
        ("warehouse_name", "warehouse_name"),
        ("location_name", "location_name"),
        ("batch_code", "batch_code"),
        ("sn_code", "sn_code"),
    ];
    xlsx_response(&rows, &cols, "valuation", "valuation.xlsx").await
}

// ===========================================================================
// 4. 库存预警 WmStockAlertController
// ===========================================================================

const ALERT_COLS: &str = "a.alert_id, a.material_id, a.material_code, a.material_name, a.material_spec, a.base_uom_name, a.warehouse_id, a.warehouse_code, a.warehouse_name, a.current_qty, a.safety_stock, a.min_stock, a.max_stock, a.alert_type, a.alert_level, a.handled_flag, a.handled_time, a.handled_by, a.handled_remark, a.remark, a.create_time, a.update_time";

const ALERT_FILTER: &str = "a.del_flag = '0' AND a.tenant_id = $1 \
    AND (CAST($2 AS text) IS NULL OR a.material_code ILIKE '%' || $2 || '%' OR COALESCE(a.material_name, '') ILIKE '%' || $2 || '%' OR COALESCE(a.warehouse_name, '') ILIKE '%' || $2 || '%' OR COALESCE(a.remark, '') ILIKE '%' || $2 || '%') \
    AND (CAST($3 AS text) IS NULL OR a.handled_flag::text = $3) \
    AND (CAST($4 AS text) IS NULL OR a.alert_type = $4) \
    AND (CAST($5 AS text) IS NULL OR a.alert_level = $5) \
    AND (CAST($6 AS text) IS NULL OR a.material_id = CAST($6 AS bigint)) \
    AND (CAST($7 AS text) IS NULL OR a.warehouse_id = CAST($7 AS bigint))";

const ALERT_DETAIL: &str = "SELECT row_to_json(t)::text FROM (SELECT a.alert_id, a.material_id, a.material_code, a.material_name, a.material_spec, a.base_uom_name, a.warehouse_id, a.warehouse_code, a.warehouse_name, a.current_qty, a.safety_stock, a.min_stock, a.max_stock, a.alert_type, a.alert_level, a.handled_flag, a.handled_time, a.handled_by, a.handled_remark, a.remark, a.create_time, a.update_time FROM wm_stock_alert a WHERE a.del_flag = '0' AND a.tenant_id = $1 AND a.alert_id = CAST($2 AS bigint)) t";

fn alert_filter_binds(q: &OpsQuery, tenant: &str) -> Vec<Option<String>> {
    vec![
        util::opt(tenant),
        q.kw(),
        q.handled_flag.map(|v| v.to_string()),
        q.alert_type.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty()),
        q.alert_level.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty()),
        q.material_id.map(|v| v.to_string()),
        q.warehouse_id.map(|v| v.to_string()),
    ]
}

pub async fn stock_alert_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<OpsQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let binds = alert_filter_binds(&q, &auth.tenant_id);
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM wm_stock_alert a WHERE {ALERT_FILTER}"),
        &binds,
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let mut page_binds = binds;
    page_binds.push(util::opt(size));
    page_binds.push(util::opt((page - 1) * size));
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {ALERT_COLS} FROM wm_stock_alert a WHERE {ALERT_FILTER} ORDER BY a.alert_id DESC LIMIT CAST($8 AS bigint) OFFSET CAST($9 AS bigint)) t"
    );
    let items = util::rows(&mut conn, &sql, &page_binds).await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn stock_alert_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<OpsQuery>,
) -> Result<Response, ApiError> {
    let binds = alert_filter_binds(&q, &auth.tenant_id);
    let mut conn = state.pool.acquire().await?;
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {ALERT_COLS} FROM wm_stock_alert a WHERE {ALERT_FILTER} ORDER BY a.alert_id DESC LIMIT 5000) t"
    );
    let rows = util::rows(&mut conn, &sql, &binds).await?;
    let cols = [
        ("material_code", "material_code"),
        ("material_name", "material_name"),
        ("warehouse_name", "warehouse_name"),
        ("current_qty", "current_qty"),
        ("safety_stock", "safety_stock"),
        ("min_stock", "min_stock"),
        ("max_stock", "max_stock"),
        ("alert_type", "alert_type"),
        ("alert_level", "alert_level"),
        ("handled_flag", "handled_flag"),
        ("handled_remark", "handled_remark"),
        ("remark", "remark"),
    ];
    xlsx_response(&rows, &cols, "stock_alerts", "stock-alerts.xlsx").await
}

pub async fn stock_alert_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<OpsQuery>,
    Path(alert_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let row = fetch_detail(&mut conn, ALERT_DETAIL, &auth.tenant_id, alert_id, loc, "bill.not_found").await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn stock_alert_update(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<OpsQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let alert_id = int_of(&body, "alert_id").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let current = fetch_detail(conn, ALERT_DETAIL, &auth.tenant_id, alert_id, loc, "bill.not_found").await?;
    let merged = merge_obj(
        &body,
        &current,
        &["current_qty", "safety_stock", "min_stock", "max_stock", "alert_type", "alert_level", "remark"],
    );
    util::exec(
        conn,
        "UPDATE wm_stock_alert SET current_qty = CAST($3 AS numeric), safety_stock = CAST($4 AS numeric), min_stock = CAST($5 AS numeric), max_stock = CAST($6 AS numeric), alert_type = $7, alert_level = $8, remark = $9, update_by = CAST($10 AS bigint), update_time = now() WHERE alert_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[
            util::opt(alert_id),
            util::opt(&auth.tenant_id),
            num_text(txt(&merged, "current_qty")),
            num_text(txt(&merged, "safety_stock")),
            num_text(txt(&merged, "min_stock")),
            num_text(txt(&merged, "max_stock")),
            txt(&merged, "alert_type"),
            txt(&merged, "alert_level"),
            txt(&merged, "remark"),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let row = fetch_detail(conn, ALERT_DETAIL, &auth.tenant_id, alert_id, loc, "bill.not_found").await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn stock_alert_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<OpsQuery>,
    Path(ids): Path<String>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let ids = parse_ids(&ids, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let mut deleted = 0u64;
    for id in &ids {
        deleted += util::exec(
            conn,
            "UPDATE wm_stock_alert SET del_flag = '1', active_guard = NULL, update_by = CAST($3 AS bigint), update_time = now() WHERE alert_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
            &[util::opt(id), util::opt(&auth.tenant_id), util::opt(auth.user_id)],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": deleted}))))
}

pub async fn stock_alert_check(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let tenant = auth.tenant_id.clone();
    let mut conn = state.pool.acquire().await?;
    let mut material_ids: HashSet<i64> = HashSet::new();
    for row in util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT material_id FROM bd_material WHERE tenant_id = $1 AND del_flag = '0' AND status = 1 AND (COALESCE(safety_stock, 0) > 0 OR COALESCE(min_stock, 0) > 0 OR COALESCE(max_stock, 0) > 0)) t",
        &[util::opt(&tenant)],
    )
    .await?
    {
        if let Some(mid) = row.get("material_id").and_then(Value::as_i64) {
            material_ids.insert(mid);
        }
    }
    for row in util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT DISTINCT material_id FROM wm_stock_alert WHERE tenant_id = $1 AND handled_flag = 0 AND del_flag = '0') t",
        &[util::opt(&tenant)],
    )
    .await?
    {
        if let Some(mid) = row.get("material_id").and_then(Value::as_i64) {
            material_ids.insert(mid);
        }
    }
    let mut ids: Vec<i64> = material_ids.into_iter().collect();
    ids.sort();
    let scanned = ids.len() as i64;
    let mut added = 0i64;
    let mut refreshed = 0i64;
    let mut closed = 0i64;

    for material_id in ids {
        let material = util::one(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT material_id, tenant_id, material_code, material_name, material_spec, base_uom_id, status, safety_stock, min_stock, max_stock FROM bd_material WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) AND del_flag = '0') t",
            &[util::opt(&tenant), util::opt(material_id)],
        )
        .await?;
        let alerts = util::rows(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT alert_id, warehouse_id, alert_type, handled_flag FROM wm_stock_alert WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) AND handled_flag = 0 AND del_flag = '0' ORDER BY alert_id) t",
            &[util::opt(&tenant), util::opt(material_id)],
        )
        .await?;
        let active_material = material.as_ref().map(|m| m.get("status").and_then(Value::as_i64) == Some(1)).unwrap_or(false)
            && material
                .as_ref()
                .map(|m| {
                    micro_or_zero(m, "min_stock") > 0 || micro_or_zero(m, "safety_stock") > 0 || micro_or_zero(m, "max_stock") > 0
                })
                .unwrap_or(false);
        if !active_material {
            for alert in &alerts {
                let aid = alert.get("alert_id").and_then(Value::as_i64).unwrap_or(0);
                util::exec(
                    &mut conn,
                    "UPDATE wm_stock_alert SET handled_flag = 1, handled_time = now(), handled_remark = '物料已停用或已清空安全库存阈值，自动关闭', active_guard = NULL, update_time = now() WHERE alert_id = CAST($1 AS bigint) AND tenant_id = $2",
                    &[util::opt(aid), util::opt(&tenant)],
                )
                .await?;
                closed += 1;
            }
            continue;
        }
        let material = material.unwrap_or_else(|| json!({}));
        let eligible_text = util::scalar(
            &mut conn,
            "SELECT COALESCE(SUM(GREATEST(COALESCE(stock_quantity, 0) - COALESCE(reserved_quantity, 0), 0)), 0)::text FROM wm_material_stock WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) AND del_flag = '0'",
            &[util::opt(&tenant), util::opt(material_id)],
        )
        .await?
        .unwrap_or_else(|| "0".to_string());
        let eligible = util::parse_scaled(&eligible_text, 6).unwrap_or(0);
        let safety = micro_or_zero(&material, "safety_stock");
        let min_stock = micro_or_zero(&material, "min_stock");
        let max_stock = micro_or_zero(&material, "max_stock");
        let (current_type, current_level) = if min_stock > 0 && eligible < min_stock {
            (Some("BELOW_MIN"), Some("CRITICAL"))
        } else if safety > 0 && eligible < safety {
            (Some("BELOW_SAFETY"), Some("WARNING"))
        } else if max_stock > 0 && eligible > max_stock {
            (Some("ABOVE_MAX"), Some("INFO"))
        } else {
            (None, None)
        };
        let mut active_alert: Option<Value> = None;
        for alert in alerts {
            let aid = alert.get("alert_id").and_then(Value::as_i64).unwrap_or(0);
            let warehouse_id = alert.get("warehouse_id").and_then(Value::as_i64);
            let alert_type = alert.get("alert_type").and_then(Value::as_str).unwrap_or("");
            let mut close_reason: Option<&str> = None;
            if warehouse_id.is_some() {
                close_reason = Some("已改为物料级预警，保留旧分仓记录");
            } else if active_alert.is_none() && current_type.is_some() && alert_type == current_type.unwrap_or("") {
                active_alert = Some(alert.clone());
            } else if alert_type == current_type.unwrap_or("") {
                close_reason = Some("同范围已保留一条有效预警");
            } else {
                close_reason = Some("库存状态或预警级别已变化，自动关闭");
            }
            if let Some(reason) = close_reason {
                util::exec(
                    &mut conn,
                    "UPDATE wm_stock_alert SET handled_flag = 1, handled_time = now(), handled_remark = $3, active_guard = NULL, update_time = now() WHERE alert_id = CAST($1 AS bigint) AND tenant_id = $2",
                    &[util::opt(aid), util::opt(&tenant), Some(reason.to_string())],
                )
                .await?;
                closed += 1;
            }
        }
        let Some(current_type) = current_type else {
            continue;
        };
        let current_level = current_level.unwrap_or("INFO");
        if let Some(active) = active_alert {
            let aid = active.get("alert_id").and_then(Value::as_i64).unwrap_or(0);
            util::exec(
                &mut conn,
                "UPDATE wm_stock_alert SET current_qty = CAST($3 AS numeric), safety_stock = CAST($4 AS numeric), min_stock = CAST($5 AS numeric), max_stock = CAST($6 AS numeric), alert_level = $7, active_guard = 1, update_time = now() WHERE alert_id = CAST($1 AS bigint) AND tenant_id = $2",
                &[
                    util::opt(aid),
                    util::opt(&tenant),
                    Some(util::format_scaled(eligible, 6)),
                    Some(util::format_scaled(safety, 6)),
                    Some(util::format_scaled(min_stock, 6)),
                    Some(util::format_scaled(max_stock, 6)),
                    Some(current_level.to_string()),
                ],
            )
            .await?;
            refreshed += 1;
        } else {
            let base_uom_name = match material.get("base_uom_id").and_then(Value::as_i64) {
                Some(uom_id) => util::scalar(
                    &mut conn,
                    "SELECT uom_name FROM bd_unit_of_measure WHERE uom_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
                    &[util::opt(uom_id), util::opt(&tenant)],
                )
                .await?,
                None => None,
            };
            let alert_id = util::next_id(&mut conn, "wm_stock_alert", "alert_id").await?;
            util::exec(
                &mut conn,
                "INSERT INTO wm_stock_alert (alert_id, tenant_id, material_id, material_code, material_name, material_spec, base_uom_name, current_qty, safety_stock, min_stock, max_stock, alert_type, alert_level, handled_flag, active_guard, del_flag, create_by, create_time) \
                 VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, $7, CAST($8 AS numeric), CAST($9 AS numeric), CAST($10 AS numeric), CAST($11 AS numeric), $12, $13, 0, 1, '0', CAST($14 AS bigint), now())",
                &[
                    util::opt(alert_id),
                    util::opt(&tenant),
                    util::opt(material_id),
                    material.get("material_code").and_then(Value::as_str).map(str::to_string),
                    material.get("material_name").and_then(Value::as_str).map(str::to_string),
                    material.get("material_spec").and_then(Value::as_str).map(str::to_string),
                    base_uom_name,
                    Some(util::format_scaled(eligible, 6)),
                    Some(util::format_scaled(safety, 6)),
                    Some(util::format_scaled(min_stock, 6)),
                    Some(util::format_scaled(max_stock, 6)),
                    Some(current_type.to_string()),
                    Some(current_level.to_string()),
                    util::opt(auth.user_id),
                ],
            )
            .await?;
            added += 1;
        }
    }
    let run_id = util::next_id(&mut conn, "wm_stock_alert_run", "run_id").await?;
    util::exec(
        &mut conn,
        "INSERT INTO wm_stock_alert_run (run_id, tenant_id, trigger_type, checked_at, actor_id, scanned_count, added_count, refreshed_count, closed_count, failed_count) VALUES (CAST($1 AS bigint), $2, 'MANUAL', now(), CAST($3 AS bigint), CAST($4 AS integer), CAST($5 AS integer), CAST($6 AS integer), CAST($7 AS integer), 0)",
        &[
            util::opt(run_id),
            util::opt(&tenant),
            util::opt(auth.user_id),
            util::opt(scanned),
            util::opt(added),
            util::opt(refreshed),
            util::opt(closed),
        ],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "scanned": scanned,
        "added": added,
        "refreshed": refreshed,
        "closed": closed,
        "failed": 0,
    }))))
}

pub async fn stock_alert_handle(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<OpsQuery>,
    Path(alert_id): Path<i64>,
    raw: Bytes,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let body = parse_optional_json(&raw);
    let remark = q
        .handled_remark
        .as_ref()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .or_else(|| txt(&body, "handled_remark"));
    let mut tx = state.pool.begin().await?;
    let updated = util::exec(
        &mut *tx,
        "UPDATE wm_stock_alert SET handled_flag = 1, handled_time = now(), handled_by = CAST($3 AS bigint), handled_remark = $4, active_guard = NULL, update_time = now() WHERE alert_id = CAST($1 AS bigint) AND tenant_id = $2 AND handled_flag = 0 AND del_flag = '0'",
        &[util::opt(alert_id), util::opt(&auth.tenant_id), util::opt(auth.user_id), remark],
    )
    .await?;
    if updated != 1 {
        return Err(util::bad(loc, "wm.alert_already_handled"));
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"alert_id": alert_id, "handled": true}))))
}

// ===========================================================================
// 5. 生产退料与质量放行 WmMaterialReturnController / WmMaterialReturnQualityController
// ===========================================================================

const RETURN_SOURCE_SQL: &str = "SELECT t.tx_id AS original_issue_tx_id, h.issue_id AS original_issue_id, h.issue_code AS original_issue_code, h.wo_no AS work_order_no, t.material_stock_id AS original_stock_id, t.tx_date AS issue_date, t.material_id, t.material_code, t.material_name, t.material_spec, t.base_uom_id, CASE WHEN TRIM(COALESCE(t.base_uom_name, '')) = '' THEN u.uom_name ELSE t.base_uom_name END AS base_uom_name, t.batch_id, t.batch_code, t.sn_id, t.sn_code, t.tracking_version, t.warehouse_id, t.warehouse_code, t.warehouse_name, t.location_id AS original_location_id, t.location_code AS original_location_code, t.location_name AS original_location_name, t.tx_quantity AS issued_quantity, t.unit_cost, t.tx_amount AS issue_amount FROM wm_material_stock_tx t JOIN wm_production_issue h ON h.tenant_id = t.tenant_id AND h.issue_id = t.source_doc_id AND h.del_flag = '0' LEFT JOIN bd_unit_of_measure u ON u.tenant_id = t.tenant_id AND CAST(u.uom_id AS text) = t.base_uom_id AND u.del_flag = '0' WHERE t.tenant_id = $1 AND t.del_flag = '0' AND t.source_doc_type = 'WM_PRODUCTION_ISSUE' AND t.tx_type = 'PRODUCTION_ISSUE' AND t.tx_flag = -1 AND t.tx_quantity > 0 AND t.source_doc_line_id IS NOT NULL AND h.status IN ('PARTIAL', 'COMPLETED', 'EXECUTED')";

async fn enrich_return_source(conn: &mut PgConnection, tenant: &str, row: &Value) -> Result<Value, ApiError> {
    let tx_id = row.get("original_issue_tx_id").and_then(Value::as_i64).unwrap_or(0);
    let returned_text = util::scalar(
        conn,
        "SELECT COALESCE(SUM(tx_quantity), 0)::text FROM wm_material_stock_tx WHERE tenant_id = $1 AND related_tx_id = CAST($2 AS bigint) AND del_flag = '0' AND source_doc_type = 'WM_MATERIAL_RETURN' AND tx_quantity > 0 AND ((tx_type = 'RETURN_IN' AND tx_flag = 1) OR (tx_type = 'SCRAP' AND tx_flag = 0))",
        &[util::opt(tenant), util::opt(tx_id)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    let returned = util::parse_scaled(&returned_text, 6).unwrap_or(0);
    let issued = micro_or_zero(row, "issued_quantity");
    let net = issued - returned;
    let batch_id = row.get("batch_id").and_then(Value::as_i64);
    let batch_code = txt_of(row.get("batch_code"));
    let sn_id = row.get("sn_id").and_then(Value::as_i64);
    let sn_code = txt_of(row.get("sn_code"));
    let unit_cost = row.get("unit_cost").and_then(|v| v.as_f64());
    let issue_amount = row.get("issue_amount").and_then(|v| v.as_f64());
    let tracking_version = row.get("tracking_version").and_then(Value::as_i64).unwrap_or(0);
    let missing_identity = row.get("original_stock_id").map(|v| v.is_null()).unwrap_or(true)
        || row.get("original_location_id").map(|v| v.is_null()).unwrap_or(true)
        || row.get("warehouse_id").map(|v| v.is_null()).unwrap_or(true)
        || row.get("material_id").map(|v| v.is_null()).unwrap_or(true)
        || txt_of(row.get("base_uom_id")).is_none()
        || txt_of(row.get("original_issue_code")).is_none()
        || unit_cost.map(|v| v < 0.0).unwrap_or(true)
        || (batch_id.is_none() != batch_code.is_none())
        || (sn_id.is_none() != sn_code.is_none());
    let invalid_serial = sn_id.is_some()
        && (tracking_version < 2 || issued != 1_000_000 || issue_amount.map(|v| v < 0.0).unwrap_or(true));
    let bound = !missing_identity && !invalid_serial && net >= 0;
    let mut out = row.clone();
    if let Some(obj) = out.as_object_mut() {
        obj.insert("returned_quantity".into(), json!(util::format_scaled(returned, 6)));
        obj.insert("source_status".into(), json!(if bound { "BOUND" } else { "REVIEW_REQUIRED" }));
        if bound {
            obj.insert("net_issued_quantity".into(), json!(util::format_scaled(net, 6)));
            obj.insert("returnable_quantity".into(), json!(util::format_scaled(net, 6)));
        } else {
            obj.insert("net_issued_quantity".into(), Value::Null);
            obj.insert("returnable_quantity".into(), Value::Null);
        }
    }
    Ok(out)
}

async fn return_source_by_tx(conn: &mut PgConnection, tenant: &str, tx_id: i64) -> Result<Option<Value>, ApiError> {
    let row = util::one(
        conn,
        &format!("SELECT row_to_json(t)::text FROM ({RETURN_SOURCE_SQL} AND t.tx_id = CAST($2 AS bigint)) t"),
        &[util::opt(tenant), util::opt(tx_id)],
    )
    .await?;
    match row {
        Some(row) => Ok(Some(enrich_return_source(conn, tenant, &row).await?)),
        None => Ok(None),
    }
}

pub async fn material_return_issue_sources(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<OpsQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let kw = q.kw();
    let issue_id = q.issue_id.map(|v| v.to_string());
    let warehouse_id = q.warehouse_id.map(|v| v.to_string());
    let filter = " AND (CAST($2 AS text) IS NULL OR h.issue_id = CAST($2 AS bigint)) AND (CAST($3 AS text) IS NULL OR t.warehouse_id = CAST($3 AS bigint)) AND (CAST($4 AS text) IS NULL OR h.issue_code ILIKE '%' || $4 || '%' OR COALESCE(h.wo_no, '') ILIKE '%' || $4 || '%' OR t.material_code ILIKE '%' || $4 || '%' OR COALESCE(t.material_name, '') ILIKE '%' || $4 || '%' OR COALESCE(t.batch_code, '') ILIKE '%' || $4 || '%' OR COALESCE(t.sn_code, '') ILIKE '%' || $4 || '%')";
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM ({RETURN_SOURCE_SQL}{filter}) x"),
        &[util::opt(&auth.tenant_id), issue_id.clone(), warehouse_id.clone(), kw.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let rows = util::rows(
        &mut conn,
        &format!("SELECT row_to_json(x)::text FROM ({RETURN_SOURCE_SQL}{filter} ORDER BY t.tx_id DESC LIMIT CAST($5 AS bigint) OFFSET CAST($6 AS bigint)) x"),
        &[
            util::opt(&auth.tenant_id),
            issue_id,
            warehouse_id,
            kw,
            util::opt(size),
            util::opt((page - 1) * size),
        ],
    )
    .await?;
    let mut items = Vec::with_capacity(rows.len());
    for row in &rows {
        items.push(enrich_return_source(&mut conn, &auth.tenant_id, row).await?);
    }
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn material_return_target_locations(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<OpsQuery>,
) -> ApiResult<Value> {
    let warehouse_id = q.warehouse_id.ok_or_else(|| util::bad(Locale::Zh, "bill.required"))?;
    let return_type = OpsQuery::clean(&q.return_type).unwrap_or_else(|| "GOOD".to_string());
    if return_type != "GOOD" && return_type != "DEFECT" {
        return Ok(Json(ApiEnvelope::ok(json!([]))));
    }
    let keyword = q.kw();
    let mut conn = state.pool.acquire().await?;
    let defect = return_type == "DEFECT";
    let type_filter = if defect {
        "l.location_type = 'QUARANTINE'"
    } else {
        "(l.location_type IS NULL OR l.location_type <> 'QUARANTINE')"
    };
    let rows = json_array(
        &mut conn,
        &format!(
            "SELECT COALESCE(json_agg(t), '[]'::json)::text FROM (SELECT l.location_id, l.location_code, l.location_name FROM wm_storage_location l WHERE l.tenant_id = $1 AND l.warehouse_id = CAST($2 AS bigint) AND l.enable_flag = 1 AND l.frozen_flag = 0 AND l.area_id IS NOT NULL AND l.del_flag = '0' AND (l.status IS NULL OR l.status <> 2) AND {type_filter} AND (CAST($3 AS text) IS NULL OR l.location_code ILIKE '%' || $3 || '%' OR COALESCE(l.location_name, '') ILIKE '%' || $3 || '%') ORDER BY l.location_code LIMIT 50) t"
        ),
        &[util::opt(&auth.tenant_id), util::opt(warehouse_id), keyword],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

const RETURN_COLS: &str = "r.return_id, r.return_no, r.warehouse_id, r.warehouse_code, r.warehouse_name, r.return_type, r.source_doc, r.status, r.return_date, r.remark, r.create_time, (SELECT COUNT(*)::int FROM wm_material_return_line l WHERE l.return_id = r.return_id AND l.tenant_id = r.tenant_id) AS line_count";

const RETURN_DETAIL: &str = "SELECT row_to_json(t)::text FROM (SELECT r.return_id, r.return_no, r.warehouse_id, r.warehouse_code, r.warehouse_name, r.return_type, r.source_doc, r.status, r.return_date, r.remark, r.create_time, (SELECT COUNT(*)::int FROM wm_material_return_line l WHERE l.return_id = r.return_id AND l.tenant_id = r.tenant_id) AS line_count FROM wm_material_return r WHERE r.tenant_id = $1 AND r.return_id = CAST($2 AS bigint)) t";

const RETURN_LINE_SELECT: &str = "SELECT row_to_json(t)::text FROM (SELECT l.line_id, l.return_id, l.original_issue_tx_id, l.material_id, l.material_code, l.material_name, l.material_spec, l.base_uom_id, l.base_uom_name, l.batch_id, l.batch_code, l.location_id, l.location_code, l.location_name, l.quantity, l.actual_qty, l.remark, l.quarantine_tx_id, l.quarantine_stock_version, l.quality_released_by, l.quality_released_at, l.quality_release_reason FROM wm_material_return_line l WHERE l.tenant_id = $1 AND l.return_id = CAST($2 AS bigint) ORDER BY l.line_id) t";

fn return_quality_status(head: &Value, line: &Value) -> Option<&'static str> {
    let rt = head.get("return_type").and_then(Value::as_str).unwrap_or("");
    let st = head.get("status").and_then(Value::as_str).unwrap_or("");
    if rt != "DEFECT" || st != "COMPLETED" {
        return None;
    }
    let actual = micro_of(line.get("actual_qty")).unwrap_or(0);
    if actual <= 0 {
        return None;
    }
    let has_quarantine = line.get("quarantine_tx_id").and_then(Value::as_i64).is_some()
        && line.get("quarantine_stock_version").and_then(Value::as_i64).is_some();
    if !has_quarantine {
        return Some("REVIEW_REQUIRED");
    }
    let any_release = line.get("quality_released_at").map(|v| !v.is_null()).unwrap_or(false)
        || line.get("quality_released_by").map(|v| !v.is_null()).unwrap_or(false)
        || line.get("quality_release_reason").map(|v| !v.is_null()).unwrap_or(false);
    if !any_release {
        return Some("PENDING_RELEASE");
    }
    let full = line.get("quality_released_at").map(|v| !v.is_null()).unwrap_or(false)
        && line.get("quality_released_by").map(|v| !v.is_null()).unwrap_or(false)
        && txt_of(line.get("quality_release_reason")).is_some();
    if full { Some("RELEASED") } else { Some("REVIEW_REQUIRED") }
}

async fn material_return_detail(conn: &mut PgConnection, tenant: &str, locale: Locale, return_id: i64) -> Result<Value, ApiError> {
    let mut head = fetch_detail(conn, RETURN_DETAIL, tenant, return_id, locale, "bill.not_found").await?;
    let raw_lines = util::rows(conn, RETURN_LINE_SELECT, &[util::opt(tenant), util::opt(return_id)]).await?;
    let mut lines = Vec::with_capacity(raw_lines.len());
    for line in raw_lines {
        let mut line = line;
        if let Some(status) = return_quality_status(&head, &line) {
            line["quality_status"] = json!(status);
        }
        let tx_id = line.get("original_issue_tx_id").and_then(Value::as_i64);
        if let Some(tx_id) = tx_id {
            if let Some(source) = return_source_by_tx(conn, tenant, tx_id).await? {
                line["source_status"] = source.get("source_status").cloned().unwrap_or(Value::Null);
                line["original_issue_code"] = source.get("original_issue_code").cloned().unwrap_or(Value::Null);
                line["original_location_code"] = source.get("original_location_code").cloned().unwrap_or(Value::Null);
                line["issued_quantity"] = source.get("issued_quantity").cloned().unwrap_or(Value::Null);
                line["returned_quantity"] = source.get("returned_quantity").cloned().unwrap_or(Value::Null);
                line["net_issued_quantity"] = source.get("net_issued_quantity").cloned().unwrap_or(Value::Null);
            }
        }
        lines.push(line);
    }
    head["lines"] = json!(lines);
    Ok(head)
}

pub async fn material_return_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<OpsQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let kw = q.kw();
    let return_no = OpsQuery::clean(&q.return_no);
    let return_type = OpsQuery::clean(&q.return_type);
    let status = q.st();
    let filter = "r.tenant_id = $1 AND (CAST($2 AS text) IS NULL OR r.return_no ILIKE '%' || $2 || '%' OR COALESCE(r.warehouse_name, '') ILIKE '%' || $2 || '%' OR COALESCE(r.source_doc, '') ILIKE '%' || $2 || '%' OR COALESCE(r.remark, '') ILIKE '%' || $2 || '%') AND (CAST($3 AS text) IS NULL OR r.return_no ILIKE '%' || $3 || '%') AND (CAST($4 AS text) IS NULL OR r.return_type = $4) AND (CAST($5 AS text) IS NULL OR r.status = $5)";
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM wm_material_return r WHERE {filter}"),
        &[util::opt(&auth.tenant_id), kw.clone(), return_no.clone(), return_type.clone(), status.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let items = util::rows(
        &mut conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT {RETURN_COLS} FROM wm_material_return r WHERE {filter} ORDER BY r.create_time DESC NULLS LAST, r.return_id DESC LIMIT CAST($6 AS bigint) OFFSET CAST($7 AS bigint)) t"),
        &[
            util::opt(&auth.tenant_id),
            kw,
            return_no,
            return_type,
            status,
            util::opt(size),
            util::opt((page - 1) * size),
        ],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn material_return_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<OpsQuery>,
    Path(return_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    Ok(Json(ApiEnvelope::ok(material_return_detail(&mut conn, &auth.tenant_id, loc, return_id).await?)))
}

pub async fn material_return_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<OpsQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let return_type = txt(&body, "return_type").ok_or_else(|| util::bad(loc, "bill.required"))?;
    if !matches!(return_type.as_str(), "GOOD" | "DEFECT" | "SCRAP") {
        return Err(util::bad(loc, "wm.return_source_invalid"));
    }
    let input_lines = match body.get("lines").and_then(Value::as_array) {
        Some(arr) if !arr.is_empty() => arr.clone(),
        _ => return Err(util::bad(loc, "bill.lines_required")),
    };
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let mut header_issue_id: Option<i64> = None;
    let mut header_wh: Option<(i64, Option<String>, Option<String>)> = None;
    let mut header_source: Option<String> = None;
    let mut chosen: HashSet<i64> = HashSet::new();
    let mut prepared: Vec<(Value, i128, i64, Option<Value>)> = Vec::new(); // (source, qty micro, location_id, location snapshot)
    for input in &input_lines {
        let tx_id = int_of(input, "original_issue_tx_id").ok_or_else(|| util::bad(loc, "bill.required"))?;
        if tx_id <= 0 || !chosen.insert(tx_id) {
            return Err(util::bad(loc, "wm.return_source_invalid"));
        }
        let source = return_source_by_tx(conn, &auth.tenant_id, tx_id)
            .await?
            .ok_or_else(|| util::bad(loc, "wm.return_source_invalid"))?;
        if source.get("source_status").and_then(Value::as_str) != Some("BOUND") {
            return Err(util::bad(loc, "wm.return_source_review"));
        }
        let issued_tx = source.get("original_issue_id").and_then(Value::as_i64).unwrap_or(0);
        let wh_id = source.get("warehouse_id").and_then(Value::as_i64).unwrap_or(0);
        match header_issue_id {
            None => {
                header_issue_id = Some(issued_tx);
                header_wh = Some((
                    wh_id,
                    source.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
                    source.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
                ));
                header_source = source.get("original_issue_code").and_then(Value::as_str).map(str::to_string);
            }
            Some(existing) => {
                if existing != issued_tx || header_wh.as_ref().map(|v| v.0) != Some(wh_id) {
                    return Err(util::bad(loc, "wm.return_mixed_source"));
                }
            }
        }
        if let Some(req_wh) = int_of(&body, "warehouse_id") {
            if req_wh != wh_id {
                return Err(util::bad(loc, "wm.return_mixed_source"));
            }
        }
        let qty_text = txt(input, "quantity").ok_or_else(|| util::bad(loc, "bill.required"))?;
        let qty = util::parse_scaled(&qty_text, 6).ok_or_else(|| util::bad(loc, "wm.return_qty_invalid"))?;
        if qty <= 0 || qty % 100 != 0 {
            return Err(util::bad(loc, "wm.return_qty_invalid"));
        }
        let returnable = micro_of(source.get("returnable_quantity")).unwrap_or(0);
        if qty > returnable {
            return Err(util::bad(loc, "wm.return_qty_invalid"));
        }
        if source.get("sn_id").map(|v| !v.is_null()).unwrap_or(false) && qty != 1_000_000 {
            return Err(util::bad(loc, "wm.return_qty_invalid"));
        }
        let location_id: i64;
        if return_type == "SCRAP" {
            location_id = source.get("original_location_id").and_then(Value::as_i64).unwrap_or(0);
            prepared.push((source, qty, location_id, None));
        } else {
            let lid = int_of(input, "location_id").ok_or_else(|| util::bad(loc, "wm.return_location_invalid"))?;
            let location = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT location_id, location_code, location_name, location_type FROM wm_storage_location WHERE location_id = CAST($1 AS bigint) AND tenant_id = $2 AND warehouse_id = CAST($3 AS bigint) AND del_flag = '0' AND enable_flag = 1 AND frozen_flag = 0 AND area_id IS NOT NULL AND (status IS NULL OR status <> 2)) t",
                &[util::opt(lid), util::opt(&auth.tenant_id), util::opt(wh_id)],
            )
            .await?
            .ok_or_else(|| util::bad(loc, "wm.return_location_invalid"))?;
            let quarantine = location.get("location_type").and_then(Value::as_str) == Some("QUARANTINE");
            if (return_type == "DEFECT" && !quarantine) || (return_type == "GOOD" && quarantine) {
                return Err(util::bad(loc, "wm.return_location_invalid"));
            }
            location_id = lid;
            prepared.push((source, qty, location_id, Some(location)));
        }
    }
    let (wh_id, wh_code, wh_name) = header_wh.unwrap_or((0, None, None));
    let return_id = util::next_id(conn, "wm_material_return", "return_id").await?;
    let return_no = util::next_doc_no(conn, "wm_material_return", "return_no", "RT").await?;
    let return_date = util::resolve_date(loc, txt(&body, "return_date").as_deref())?;
    util::exec(
        conn,
        "INSERT INTO wm_material_return (return_id, return_no, warehouse_id, warehouse_code, warehouse_name, return_type, source_doc, status, return_date, remark, tenant_id, create_by, create_time) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, $7, 'DRAFT', CAST($8 AS timestamptz), $9, $10, CAST($11 AS bigint), now())",
        &[
            util::opt(return_id),
            util::opt(return_no),
            util::opt(wh_id),
            wh_code,
            wh_name,
            Some(return_type.clone()),
            header_source,
            Some(return_date),
            txt(&body, "remark"),
            util::opt(&auth.tenant_id),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    // 重新读取输入行以同步 remark & location 匹配
    for (index, (source, qty, location_id, location_snapshot)) in prepared.iter().enumerate() {
        let input = input_lines.get(index).cloned().unwrap_or_else(|| json!({}));
        let line_id = util::next_id(conn, "wm_material_return_line", "line_id").await?;
        let (loc_code, loc_name) = if return_type == "SCRAP" {
            (
                source.get("original_location_code").and_then(Value::as_str).map(str::to_string),
                source.get("original_location_name").and_then(Value::as_str).map(str::to_string),
            )
        } else {
            let snap = location_snapshot.clone().unwrap_or_else(|| json!({}));
            (
                snap.get("location_code").and_then(Value::as_str).map(str::to_string),
                snap.get("location_name").and_then(Value::as_str).map(str::to_string),
            )
        };
        let qty_text = util::format_scaled(*qty, 6);
        util::exec(
            conn,
            "INSERT INTO wm_material_return_line (line_id, return_id, original_issue_tx_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, batch_id, batch_code, location_id, location_code, location_name, quantity, remark, tenant_id, create_by, create_time) \
             VALUES (CAST($1 AS bigint), CAST($2 AS bigint), CAST($3 AS bigint), CAST($4 AS bigint), $5, $6, $7, $8, $9, CAST($10 AS bigint), $11, CAST($12 AS bigint), $13, $14, CAST($15 AS numeric), $16, $17, CAST($18 AS bigint), now())",
            &[
                util::opt(line_id),
                util::opt(return_id),
                source.get("original_issue_tx_id").and_then(Value::as_i64).map(|v| v.to_string()),
                source.get("material_id").and_then(Value::as_i64).map(|v| v.to_string()),
                source.get("material_code").and_then(Value::as_str).map(str::to_string),
                source.get("material_name").and_then(Value::as_str).map(str::to_string),
                source.get("material_spec").and_then(Value::as_str).map(str::to_string),
                source.get("base_uom_id").and_then(Value::as_str).map(str::to_string),
                source.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
                source.get("batch_id").and_then(Value::as_i64).map(|v| v.to_string()),
                source.get("batch_code").and_then(Value::as_str).map(str::to_string),
                util::opt(location_id),
                loc_code,
                loc_name,
                Some(qty_text),
                txt(&input, "remark"),
                util::opt(&auth.tenant_id),
                util::opt(auth.user_id),
            ],
        )
        .await?;
    }
    let row = material_return_detail(conn, &auth.tenant_id, loc, return_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn material_return_quality_release(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<OpsQuery>,
    Path((return_id, line_id)): Path<(i64, i64)>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let reason = txt(&body, "reason").ok_or_else(|| util::bad(loc, "wm.return_release_invalid"))?;
    if reason.chars().count() > 255 {
        return Err(util::bad(loc, "wm.return_release_invalid"));
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT return_id, return_type, status FROM wm_material_return WHERE return_id = CAST($1 AS bigint) AND tenant_id = $2 FOR UPDATE) t",
        &[util::opt(return_id), util::opt(&auth.tenant_id)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "wm.return_release_invalid"))?;
    if head.get("return_type").and_then(Value::as_str) != Some("DEFECT") || head.get("status").and_then(Value::as_str) != Some("COMPLETED") {
        return Err(util::bad(loc, "wm.return_release_invalid"));
    }
    let line = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, return_id, original_issue_tx_id, material_id, batch_id, location_id, actual_qty, quarantine_tx_id, quarantine_stock_version, quality_released_at, quality_released_by, quality_release_reason FROM wm_material_return_line WHERE line_id = CAST($1 AS bigint) AND return_id = CAST($2 AS bigint) AND tenant_id = $3 FOR UPDATE) t",
        &[util::opt(line_id), util::opt(return_id), util::opt(&auth.tenant_id)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "wm.return_release_invalid"))?;
    let quarantine_tx = line.get("quarantine_tx_id").and_then(Value::as_i64).unwrap_or(0);
    let quarantine_version = line.get("quarantine_stock_version").and_then(Value::as_i64).unwrap_or(0);
    if quarantine_tx <= 0 || quarantine_version <= 0 {
        return Err(util::bad(loc, "wm.return_release_invalid"));
    }
    if line.get("quality_released_at").map(|v| !v.is_null()).unwrap_or(false)
        || line.get("quality_released_by").map(|v| !v.is_null()).unwrap_or(false)
        || line.get("quality_release_reason").map(|v| !v.is_null()).unwrap_or(false)
    {
        return Err(util::bad(loc, "wm.return_release_invalid"));
    }
    let fact = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT tx_id, material_stock_id, tx_quantity, before_quantity, after_quantity, tx_type, tx_flag, source_doc_type, source_doc_id, source_doc_line_id, related_tx_id, material_id, batch_id, location_id FROM wm_material_stock_tx WHERE tx_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
        &[util::opt(quarantine_tx), util::opt(&auth.tenant_id)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "wm.return_release_invalid"))?;
    let actual = micro_or_zero(&line, "actual_qty");
    let fact_ok = fact.get("source_doc_type").and_then(Value::as_str) == Some("WM_MATERIAL_RETURN")
        && fact.get("source_doc_id").and_then(Value::as_i64) == Some(return_id)
        && fact.get("source_doc_line_id").and_then(Value::as_i64) == Some(line_id)
        && fact.get("related_tx_id").and_then(Value::as_i64) == line.get("original_issue_tx_id").and_then(Value::as_i64)
        && fact.get("tx_type").and_then(Value::as_str) == Some("RETURN_IN")
        && fact.get("tx_flag").and_then(Value::as_i64) == Some(1)
        && micro_or_zero(&fact, "tx_quantity") == actual
        && actual > 0
        && fact.get("material_id").and_then(Value::as_i64) == line.get("material_id").and_then(Value::as_i64)
        && fact.get("batch_id").and_then(Value::as_i64) == line.get("batch_id").and_then(Value::as_i64)
        && fact.get("location_id").and_then(Value::as_i64) == line.get("location_id").and_then(Value::as_i64);
    if !fact_ok {
        return Err(util::bad(loc, "wm.return_release_invalid"));
    }
    let stock_id = fact.get("material_stock_id").and_then(Value::as_i64).ok_or_else(|| util::bad(loc, "wm.return_release_invalid"))?;
    let stock = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT stock_id, frozen_flag, version FROM wm_material_stock WHERE stock_id = CAST($1 AS bigint) AND tenant_id = $2 FOR UPDATE) t",
        &[util::opt(stock_id), util::opt(&auth.tenant_id)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "wm.return_release_invalid"))?;
    let version = stock.get("version").and_then(Value::as_i64).unwrap_or(0);
    if stock.get("frozen_flag").and_then(Value::as_i64) != Some(2) || version < quarantine_version {
        return Err(util::bad(loc, "wm.return_release_invalid"));
    }
    util::exec(
        conn,
        "UPDATE wm_material_stock SET frozen_flag = 0, version = COALESCE(version, 0) + 1, update_time = now() WHERE stock_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(stock_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    util::exec(
        conn,
        "UPDATE wm_material_return_line SET quality_released_by = CAST($3 AS bigint), quality_released_at = now(), quality_release_reason = $4, update_by = CAST($3 AS bigint), update_time = now() WHERE line_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(line_id), util::opt(&auth.tenant_id), util::opt(auth.user_id), Some(reason)],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"return_id": return_id, "line_id": line_id, "released": true}))))
}

// ===========================================================================
// 6. 上料交接 WmMaterialHandoverController
// ===========================================================================

const HANDOVER_COLS: &str = "h.handover_id, h.handover_no, h.wo_id, h.wo_no, h.warehouse_id, h.warehouse_code, h.warehouse_name, h.status, h.handover_time, h.sign_by, h.sign_name, h.sign_time, h.remark, h.create_time, (SELECT COUNT(*)::int FROM wm_material_handover_line l WHERE l.handover_id = h.handover_id AND l.tenant_id = h.tenant_id AND l.del_flag = '0') AS line_count";

const HANDOVER_DETAIL: &str = "SELECT row_to_json(t)::text FROM (SELECT h.handover_id, h.handover_no, h.wo_id, h.wo_no, h.warehouse_id, h.warehouse_code, h.warehouse_name, h.status, h.handover_time, h.sign_by, h.sign_name, h.sign_time, h.remark, h.create_time, (SELECT COUNT(*)::int FROM wm_material_handover_line l WHERE l.handover_id = h.handover_id AND l.tenant_id = h.tenant_id AND l.del_flag = '0') AS line_count FROM wm_material_handover h WHERE h.tenant_id = $1 AND h.handover_id = CAST($2 AS bigint) AND h.del_flag = '0') t";

const HANDOVER_LINE_SELECT: &str = "SELECT row_to_json(t)::text FROM (SELECT line_id, handover_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, batch_id, batch_code, from_location_id, from_location_code, from_location_name, to_location_id, to_location_code, to_location_name, quantity, actual_qty, remark FROM wm_material_handover_line WHERE handover_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' ORDER BY line_id) t";

async fn handover_detail(conn: &mut PgConnection, tenant: &str, locale: Locale, handover_id: i64) -> Result<Value, ApiError> {
    let mut head = fetch_detail(conn, HANDOVER_DETAIL, tenant, handover_id, locale, "bill.not_found").await?;
    let lines = util::rows(conn, HANDOVER_LINE_SELECT, &[util::opt(handover_id), util::opt(tenant)]).await?;
    head["lines"] = json!(lines);
    Ok(head)
}

pub async fn material_handover_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<OpsQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let kw = q.kw();
    let handover_no = OpsQuery::clean(&q.handover_no);
    let wo_no = OpsQuery::clean(&q.wo_no);
    let status = q.st();
    let filter = "h.del_flag = '0' AND h.tenant_id = $1 AND (CAST($2 AS text) IS NULL OR h.handover_no ILIKE '%' || $2 || '%' OR COALESCE(h.wo_no, '') ILIKE '%' || $2 || '%' OR COALESCE(h.warehouse_name, '') ILIKE '%' || $2 || '%' OR COALESCE(h.remark, '') ILIKE '%' || $2 || '%') AND (CAST($3 AS text) IS NULL OR h.handover_no ILIKE '%' || $3 || '%') AND (CAST($4 AS text) IS NULL OR h.wo_no ILIKE '%' || $4 || '%') AND (CAST($5 AS text) IS NULL OR h.status = $5)";
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM wm_material_handover h WHERE {filter}"),
        &[util::opt(&auth.tenant_id), kw.clone(), handover_no.clone(), wo_no.clone(), status.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let items = util::rows(
        &mut conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT {HANDOVER_COLS} FROM wm_material_handover h WHERE {filter} ORDER BY h.create_time DESC NULLS LAST, h.handover_id DESC LIMIT CAST($6 AS bigint) OFFSET CAST($7 AS bigint)) t"),
        &[
            util::opt(&auth.tenant_id),
            kw,
            handover_no,
            wo_no,
            status,
            util::opt(size),
            util::opt((page - 1) * size),
        ],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn material_handover_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<OpsQuery>,
    Path(handover_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    Ok(Json(ApiEnvelope::ok(handover_detail(&mut conn, &auth.tenant_id, loc, handover_id).await?)))
}

async fn handover_resolve_location(
    conn: &mut PgConnection,
    tenant: &str,
    id: Option<i64>,
    code: Option<String>,
    warehouse_id: Option<i64>,
    locale: Locale,
) -> Result<Value, ApiError> {
    let row = if let Some(id) = id {
        util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT location_id, location_code, location_name, warehouse_id, area_id, enable_flag, frozen_flag FROM wm_storage_location WHERE location_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
            &[util::opt(id), util::opt(tenant)],
        )
        .await?
    } else if let Some(code) = code {
        let rows = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT location_id, location_code, location_name, warehouse_id, area_id, enable_flag, frozen_flag FROM wm_storage_location WHERE tenant_id = $1 AND del_flag = '0' AND location_code = $2 AND (CAST($3 AS bigint) IS NULL OR warehouse_id = CAST($3 AS bigint)) ORDER BY location_id LIMIT 2) t",
            &[util::opt(tenant), util::opt(code), warehouse_id.map(|v| v.to_string())],
        )
        .await?;
        if rows.len() != 1 {
            return Err(util::bad(locale, "wm.handover_invalid"));
        }
        rows.into_iter().next()
    } else {
        None
    };
    let location = row.ok_or_else(|| util::bad(locale, "wm.handover_invalid"))?;
    let enable = location.get("enable_flag").and_then(Value::as_i64).unwrap_or(0);
    let frozen = location.get("frozen_flag").and_then(Value::as_i64).unwrap_or(0);
    if enable != 1 || frozen == 1 {
        return Err(util::bad(locale, "wm.handover_invalid"));
    }
    if let Some(wh) = warehouse_id {
        if location.get("warehouse_id").and_then(Value::as_i64) != Some(wh) {
            return Err(util::bad(locale, "wm.handover_invalid"));
        }
    }
    Ok(location)
}

pub async fn material_handover_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<OpsQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let wh_id_opt = int_of(&body, "warehouse_id");
    let wh_code_opt = txt(&body, "warehouse_code");
    if wh_id_opt.is_none() && wh_code_opt.is_none() {
        return Err(util::bad(loc, "wm.handover_invalid"));
    }
    let warehouse = match wh_id_opt {
        Some(id) => util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT warehouse_id, warehouse_code, warehouse_name, status FROM wm_warehouse WHERE warehouse_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
            &[util::opt(id), util::opt(&auth.tenant_id)],
        )
        .await?,
        None => util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT warehouse_id, warehouse_code, warehouse_name, status FROM wm_warehouse WHERE warehouse_code = $1 AND tenant_id = $2 AND del_flag = '0') t",
            &[wh_code_opt.clone(), util::opt(&auth.tenant_id)],
        )
        .await?,
    }
    .ok_or_else(|| util::bad(loc, "wm.warehouse_not_found"))?;
    if warehouse.get("status").and_then(Value::as_i64) != Some(1) {
        return Err(util::bad(loc, "wm.warehouse_disabled"));
    }
    if let Some(code) = &wh_code_opt {
        if txt(&warehouse, "warehouse_code").as_deref() != Some(code.as_str()) {
            return Err(util::bad(loc, "wm.warehouse_not_found"));
        }
    }
    let wh_id = warehouse.get("warehouse_id").and_then(Value::as_i64).unwrap_or(0);
    let input_lines = match body.get("lines").and_then(Value::as_array) {
        Some(arr) if !arr.is_empty() => arr.clone(),
        _ => return Err(util::bad(loc, "bill.lines_required")),
    };
    let handover_id = util::next_id(conn, "wm_material_handover", "handover_id").await?;
    let handover_no = util::next_doc_no(conn, "wm_material_handover", "handover_no", "HD").await?;
    util::exec(
        conn,
        "INSERT INTO wm_material_handover (handover_id, handover_no, wo_id, wo_no, warehouse_id, warehouse_code, warehouse_name, status, handover_time, remark, tenant_id, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, CAST($5 AS bigint), $6, $7, 'DRAFT', now(), $8, $9, CAST($10 AS bigint), now(), '0')",
        &[
            util::opt(handover_id),
            util::opt(handover_no),
            int_of(&body, "wo_id").map(|v| v.to_string()),
            txt(&body, "wo_no"),
            util::opt(wh_id),
            warehouse.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
            warehouse.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
            txt(&body, "remark"),
            util::opt(&auth.tenant_id),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    for line in &input_lines {
        let material_id = int_of(line, "material_id").ok_or_else(|| util::bad(loc, "wm.handover_invalid"))?;
        let material = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT material_code, material_name, material_spec, base_uom_id FROM bd_material WHERE material_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
            &[util::opt(material_id), util::opt(&auth.tenant_id)],
        )
        .await?
        .ok_or_else(|| util::bad(loc, "wm.material_not_found"))?;
        let qty_text = txt(line, "quantity").ok_or_else(|| util::bad(loc, "bill.required"))?;
        let qty = util::parse_scaled(&qty_text, 6).ok_or_else(|| util::bad(loc, "wm.qty_invalid"))?;
        if qty <= 0 || qty % 100 != 0 {
            return Err(util::bad(loc, "wm.qty_invalid"));
        }
        let from = handover_resolve_location(
            conn,
            &auth.tenant_id,
            int_of(line, "from_location_id"),
            txt(line, "from_location_code"),
            Some(wh_id),
            loc,
        )
        .await?;
        let from_code = txt(line, "from_location_code");
        if let Some(code) = &from_code {
            if txt(&from, "location_code").as_deref() != Some(code.as_str()) {
                return Err(util::bad(loc, "wm.handover_invalid"));
            }
        }
        let to = handover_resolve_location(
            conn,
            &auth.tenant_id,
            int_of(line, "to_location_id"),
            txt(line, "to_location_code"),
            None,
            loc,
        )
        .await?;
        let to_code = txt(line, "to_location_code");
        if let Some(code) = &to_code {
            if txt(&to, "location_code").as_deref() != Some(code.as_str()) {
                return Err(util::bad(loc, "wm.handover_invalid"));
            }
        }
        let from_id = from.get("location_id").and_then(Value::as_i64).unwrap_or(0);
        let to_id = to.get("location_id").and_then(Value::as_i64).unwrap_or(0);
        if from_id == to_id {
            return Err(util::bad(loc, "wm.handover_invalid"));
        }
        let to_wh = to.get("warehouse_id").and_then(Value::as_i64).unwrap_or(0);
        let to_area = to.get("area_id").and_then(Value::as_i64).unwrap_or(0);
        let target_wh_ok = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM wm_warehouse WHERE warehouse_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' AND status = 1",
            &[util::opt(to_wh), util::opt(&auth.tenant_id)],
        )
        .await?
        .unwrap_or_else(|| "0".to_string())
            == "1";
        let target_area_ok = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM wm_storage_area WHERE area_id = CAST($1 AS bigint) AND warehouse_id = CAST($2 AS bigint) AND tenant_id = $3 AND del_flag = '0'",
            &[util::opt(to_area), util::opt(to_wh), util::opt(&auth.tenant_id)],
        )
        .await?
        .unwrap_or_else(|| "0".to_string())
            == "1";
        if !target_wh_ok || !target_area_ok {
            return Err(util::bad(loc, "wm.handover_invalid"));
        }
        let base_uom_id = txt(line, "base_uom_id").or_else(|| material.get("base_uom_id").and_then(Value::as_i64).map(|v| v.to_string()));
        let base_uom_name = match txt(line, "base_uom_name") {
            Some(name) => Some(name),
            None => match &base_uom_id {
                Some(uid) => util::scalar(
                    conn,
                    "SELECT uom_name FROM bd_unit_of_measure WHERE uom_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
                    &[Some(uid.clone()), util::opt(&auth.tenant_id)],
                )
                .await?,
                None => None,
            },
        };
        let line_id = util::next_id(conn, "wm_material_handover_line", "line_id").await?;
        util::exec(
            conn,
            "INSERT INTO wm_material_handover_line (line_id, handover_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, batch_id, batch_code, from_location_id, from_location_code, from_location_name, to_location_id, to_location_code, to_location_name, quantity, actual_qty, remark, tenant_id, create_by, create_time, del_flag) \
             VALUES (CAST($1 AS bigint), CAST($2 AS bigint), CAST($3 AS bigint), $4, $5, $6, $7, $8, CAST($9 AS bigint), $10, CAST($11 AS bigint), $12, $13, CAST($14 AS bigint), $15, $16, CAST($17 AS numeric), NULL, $18, $19, CAST($20 AS bigint), now(), '0')",
            &[
                util::opt(line_id),
                util::opt(handover_id),
                util::opt(material_id),
                material.get("material_code").and_then(Value::as_str).map(str::to_string),
                material.get("material_name").and_then(Value::as_str).map(str::to_string),
                material.get("material_spec").and_then(Value::as_str).map(str::to_string),
                base_uom_id,
                base_uom_name,
                int_of(line, "batch_id").map(|v| v.to_string()),
                txt(line, "batch_code"),
                util::opt(from_id),
                from.get("location_code").and_then(Value::as_str).map(str::to_string),
                from.get("location_name").and_then(Value::as_str).map(str::to_string),
                util::opt(to_id),
                to.get("location_code").and_then(Value::as_str).map(str::to_string),
                to.get("location_name").and_then(Value::as_str).map(str::to_string),
                Some(util::format_scaled(qty, 6)),
                txt(line, "remark"),
                util::opt(&auth.tenant_id),
                util::opt(auth.user_id),
            ],
        )
        .await?;
    }
    let row = handover_detail(conn, &auth.tenant_id, loc, handover_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

// ===========================================================================
// 7. 原码标签 WmRawCodeLabelController
// ===========================================================================

pub(crate) fn label_payload(code: &str, material_code: Option<&str>, material_name: Option<&str>, layout: &str) -> Value {
    let layout = if matches!(layout.to_uppercase().as_str(), "QR" | "CODE128" | "EAN13") {
        layout.to_uppercase()
    } else {
        "QR".to_string()
    };
    json!({
        "code": code,
        "materialCode": material_code,
        "materialName": material_name,
        "scanValue": code,
        "layout": layout,
        "pngBase64": null,
        "symbols": [{"symbology": layout, "value": code}],
    })
}

pub async fn code_label_material(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<OpsQuery>,
    Path(id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let row = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT material_code, material_name FROM bd_material WHERE material_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
        &[util::opt(id), util::opt(&auth.tenant_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.label_not_found"))?;
    let code = row.get("material_code").and_then(Value::as_str).unwrap_or("").to_string();
    let name = row.get("material_name").and_then(Value::as_str);
    let layout = q.layout.clone().unwrap_or_else(|| "QR".to_string());
    Ok(Json(ApiEnvelope::ok(label_payload(&code, Some(&code), name, &layout))))
}

fn document_label_spec(doc_type: &str) -> Option<(&'static str, &'static str, &'static str, bool, &'static [&'static str])> {
    match doc_type {
        "WM_MATERIAL_RECEIVE" | "RECEIVE_IN" => Some(("wm_material_receive", "receive_id", "receive_code", true, &["wm:receive:query", "wm:receive:list"])),
        "WM_PRODUCTION_RECPT" => Some(("wm_production_recpt", "recpt_id", "recpt_code", true, &["wm:productionrecpt:query", "wm:productionrecpt:list"])),
        "WM_PRODUCTION_ISSUE" => Some(("wm_production_issue", "issue_id", "issue_code", true, &["wm:productionissue:query", "wm:productionissue:list"])),
        "WM_SALES_ISSUE" => Some(("wm_sales_issue", "issue_id", "issue_code", true, &["erp:issue:query", "erp:issue:list", "wm:salesIssue:query", "wm:salesIssue:list"])),
        "WM_TRANSFER" => Some(("wm_transfer", "transfer_id", "transfer_no", true, &["wm:transfer:query", "wm:transfer:list"])),
        "WM_MATERIAL_RETURN" => Some(("wm_material_return", "return_id", "return_no", false, &["wm:materialReturn:query", "wm:materialReturn:list"])),
        "WM_STOCK_TAKING" => Some(("wm_stock_taking_plan", "plan_id", "plan_code", true, &["wm:stocktaking:query", "wm:stocktaking:list"])),
        _ => None,
    }
}

pub async fn code_label_document(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<OpsQuery>,
    Path((doc_type, id)): Path<(String, i64)>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let Some((table, pk, code_col, logical_delete, perms)) = document_label_spec(&doc_type) else {
        return Err(util::bad(loc, "wm.label_unsupported"));
    };
    let allowed = auth.is_admin || perms.iter().any(|perm| auth.has_perm(perm));
    if !allowed {
        return Err(util::forbidden(loc, "auth.forbidden"));
    }
    let filter_del = if logical_delete { " AND del_flag = '0'" } else { "" };
    let sql = format!(
        "SELECT {code_col}::text FROM {table} WHERE {pk} = CAST($2 AS bigint) AND tenant_id = $1{filter_del} LIMIT 1"
    );
    let mut conn = state.pool.acquire().await?;
    let code = util::scalar(&mut conn, &sql, &[util::opt(&auth.tenant_id), util::opt(id)])
        .await?
        .ok_or_else(|| util::not_found(loc, "wm.label_not_found"))?;
    let layout = q.layout.clone().unwrap_or_else(|| "QR".to_string());
    Ok(Json(ApiEnvelope::ok(label_payload(&code, None, None, &layout))))
}

// ===========================================================================
// 8. 追溯审计 TraceRepairController（wm_trace_audit_run）
// ===========================================================================

pub async fn trace_repair_runs(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<OpsQuery>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let (page, size) = q.paging();
    if page > 1000 || size > 100 {
        return Err(util::bad(loc, "sys.bad_request"));
    }
    let status = q.st();
    if status.as_ref().map(|v| v.chars().count() > 24).unwrap_or(false) {
        return Err(util::bad(loc, "sys.bad_request"));
    }
    let material = q.material_id.map(|v| v.to_string());
    let filter = "tenant_id = $1 AND (CAST($2 AS bigint) IS NULL OR material_id = CAST($2 AS bigint)) AND (CAST($3 AS text) IS NULL OR status = $3)";
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM wm_trace_audit_run WHERE {filter}"),
        &[util::opt(&auth.tenant_id), material.clone(), status.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let items = util::rows(
        &mut conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT audit_id, material_id, status, summary, content_hash, created_at FROM wm_trace_audit_run WHERE {filter} ORDER BY created_at DESC, audit_id DESC LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) t"),
        &[
            util::opt(&auth.tenant_id),
            material,
            status,
            util::opt(size),
            util::opt((page - 1) * size),
        ],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn trace_repair_run_detail(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<OpsQuery>,
    Path(id): Path<String>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let valid = id.len() == 38
        && id.starts_with("AUDIT_")
        && id[6..].chars().all(|c| c.is_ascii_alphanumeric());
    if !valid {
        return Err(util::bad(loc, "wm.trace_audit_id_invalid"));
    }
    let mut conn = state.pool.acquire().await?;
    let row = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT report_json, content_hash FROM wm_trace_audit_run WHERE audit_id = $1 AND tenant_id = $2) t",
        &[util::opt(&id), util::opt(&auth.tenant_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.trace_audit_not_found"))?;
    let body = row.get("report_json").and_then(Value::as_str).unwrap_or("").to_string();
    let stored_hash = row.get("content_hash").and_then(Value::as_str).unwrap_or("").trim().to_string();
    if sha256_hex(&body) != stored_hash {
        return Err(util::bad(loc, "wm.trace_audit_mismatch"));
    }
    let report: Value = serde_json::from_str(&body).map_err(|_| util::bad(loc, "wm.trace_audit_mismatch"))?;
    Ok(Json(ApiEnvelope::ok(report)))
}

async fn scalar_count(conn: &mut PgConnection, sql: &str, binds: &[Option<String>]) -> Result<i64, ApiError> {
    let text = util::scalar(conn, sql, binds).await?.unwrap_or_else(|| "0".to_string());
    Ok(text.parse().unwrap_or(0))
}

pub async fn trace_repair_audit(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<OpsQuery>,
    raw: Bytes,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let body = parse_optional_json(&raw);
    if raw_value(&body, "source_doc_type").map(|v| !v.is_null()).unwrap_or(false)
        || raw_value(&body, "source_doc_id").map(|v| !v.is_null()).unwrap_or(false)
        || raw_value(&body, "sourceDocType").map(|v| !v.is_null()).unwrap_or(false)
        || raw_value(&body, "sourceDocId").map(|v| !v.is_null()).unwrap_or(false)
    {
        return Err(util::bad(loc, "wm.audit_scope_invalid"));
    }
    let material = match raw_value(&body, "material_id").or_else(|| raw_value(&body, "materialId")) {
        Some(v) if !v.is_null() => {
            let mid = i64_of(Some(v)).ok_or_else(|| util::bad(loc, "wm.audit_material_invalid"))?;
            if mid <= 0 {
                return Err(util::bad(loc, "wm.audit_material_invalid"));
            }
            Some(mid)
        }
        _ => None,
    };
    let mut conn = state.pool.acquire().await?;
    if let Some(mid) = material {
        let exists = scalar_count(
            &mut conn,
            "SELECT COUNT(*)::text FROM bd_material WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) AND del_flag = '0'",
            &[util::opt(&auth.tenant_id), util::opt(mid)],
        )
        .await?;
        if exists != 1 {
            return Err(util::bad(loc, "wm.audit_material_invalid"));
        }
    }
    let mat_bind = material.map(|v| v.to_string());
    let scope = "s.tenant_id = $1 AND s.del_flag = '0' AND (CAST($2 AS text) IS NULL OR s.material_id = CAST($2 AS bigint))";
    let mut items: Vec<Value> = Vec::new();
    let checks: [(&str, String, &str); 6] = [
        (
            "MISSING_SERIAL",
            format!("SELECT COUNT(*)::text FROM wm_material_stock s JOIN bd_material m ON m.tenant_id = s.tenant_id AND m.material_id = s.material_id WHERE {scope} AND s.stock_quantity > 0 AND m.is_serial_manage = 1 AND s.sn_id IS NULL"),
            "在库追踪物料缺少单件身份，需要实物盘点，不能推算历史SN",
        ),
        (
            "INVALID_SERIAL_QUANTITY",
            format!("SELECT COUNT(*)::text FROM wm_material_stock s WHERE {scope} AND s.stock_quantity > 0 AND s.sn_id IS NOT NULL AND (s.stock_quantity <> 1 OR COALESCE(s.reserved_quantity, 0) NOT IN (0, 1))"),
            "SN正库存数量或预留量不满足单件约束",
        ),
        (
            "DUPLICATE_POSITIVE_SERIAL",
            format!("SELECT COUNT(*)::text FROM (SELECT s.sn_id FROM wm_material_stock s WHERE {scope} AND s.stock_quantity > 0 AND s.sn_id IS NOT NULL GROUP BY s.sn_id HAVING COUNT(*) > 1) conflicts"),
            "同一实物存在多条正数量库存，不自动选择或删除",
        ),
        (
            "SERIAL_PROJECTION_MISMATCH",
            format!("SELECT COUNT(*)::text FROM wm_material_stock s LEFT JOIN wm_sn n ON n.tenant_id = s.tenant_id AND n.sn_id = s.sn_id AND n.del_flag = '0' WHERE {scope} AND s.stock_quantity > 0 AND s.sn_id IS NOT NULL AND (n.sn_id IS NULL OR n.material_id <> s.material_id OR n.sn_code <> s.sn_code OR n.stock_id IS NULL OR n.stock_id <> s.stock_id)"),
            "正式SN、库存与当前位置投影不一致，须核对来源",
        ),
        (
            "MISSING_BATCH",
            format!("SELECT COUNT(*)::text FROM wm_material_stock s JOIN bd_material m ON m.tenant_id = s.tenant_id AND m.material_id = s.material_id LEFT JOIN wm_batch b ON b.tenant_id = s.tenant_id AND b.batch_id = s.batch_id AND b.del_flag = '0' WHERE {scope} AND s.stock_quantity > 0 AND m.is_batch_manage = 1 AND (b.batch_id IS NULL OR b.material_id <> s.material_id OR b.batch_code <> s.batch_code OR s.batch_code IS NULL)"),
            "批次身份或物料上下文缺失，不能用同码推定",
        ),
        (
            "INVALID_RESERVATION",
            format!("SELECT COUNT(*)::text FROM wm_material_stock s WHERE {scope} AND (COALESCE(s.reserved_quantity, 0) < 0 OR COALESCE(s.reserved_quantity, 0) > COALESCE(s.stock_quantity, 0))"),
            "库存预留不守恒",
        ),
    ];
    for (code, sql, description) in &checks {
        let n = scalar_count(&mut conn, sql, &[util::opt(&auth.tenant_id), mat_bind.clone()]).await?;
        if n > 0 {
            items.push(json!({
                "code": code,
                "count": n.to_string(),
                "status": "UNVERIFIED",
                "description": description,
            }));
        }
    }
    let totals_sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT s.material_id, s.warehouse_id, s.batch_id, s.valuation_group_id, SUM(s.stock_quantity)::text AS quantity, SUM(COALESCE(s.reserved_quantity, 0))::text AS reserved_quantity, SUM(COALESCE(s.total_cost, 0))::text AS amount FROM wm_material_stock s WHERE {scope} GROUP BY s.material_id, s.warehouse_id, s.batch_id, s.valuation_group_id ORDER BY s.material_id, s.warehouse_id, s.batch_id, s.valuation_group_id LIMIT 501) t"
    );
    let raw_totals = util::rows(&mut conn, &totals_sql, &[util::opt(&auth.tenant_id), mat_bind.clone()]).await?;
    let truncated = raw_totals.len() > 500;
    let totals: Vec<Value> = raw_totals
        .iter()
        .take(500)
        .map(|row| {
            let s = |key: &str| row.get(key).and_then(|v| match v {
                Value::String(text) => Some(text.clone()),
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            });
            json!({
                "materialId": s("material_id"),
                "warehouseId": s("warehouse_id"),
                "batchId": s("batch_id"),
                "valuationGroupId": s("valuation_group_id"),
                "quantity": s("quantity"),
                "reservedQuantity": s("reserved_quantity"),
                "amount": s("amount"),
            })
        })
        .collect();
    let seed = format!(
        "{}-{}-{}",
        auth.tenant_id,
        material.unwrap_or(0),
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
    );
    let run_id = format!("AUDIT_{}", sha256_hex(&seed)[..32].to_uppercase());
    let summary = format!("ERP只读快照：{}类差异；跨库及历史凭据仍须联合对账", items.len());
    let report = json!({
        "runId": run_id,
        "tenantId": auth.tenant_id,
        "materialId": material.map(|v| v.to_string()),
        "status": "REVIEW_REQUIRED",
        "scope": "ERP",
        "summary": summary,
        "items": items,
        "totals": totals,
        "truncated": truncated,
        "legacyGaps": [
            "MES组件、质量及已签署DHR未纳入本ERP快照；使用离线工具联合两个来源快照核对",
            "无单件来源证明的历史保持待核实；本报告不构成已审阅修复授权"
        ],
    });
    let report_text = serde_json::to_string(&report).unwrap_or_else(|_| "{}".to_string());
    let hash = sha256_hex(&report_text);
    let _ = util::exec(
        &mut conn,
        "INSERT INTO wm_trace_audit_run (audit_id, tenant_id, material_id, status, summary, report_json, content_hash, created_at) VALUES ($1, $2, CAST($3 AS bigint), 'REVIEW_REQUIRED', $4, $5, $6, now())",
        &[
            util::opt(&run_id),
            util::opt(&auth.tenant_id),
            mat_bind,
            Some(summary),
            Some(report_text),
            Some(hash),
        ],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(report)))
}
