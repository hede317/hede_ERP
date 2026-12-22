//! Day 25 / Batch P-3：erp/prd 生产计划与物料需求（2 Controller / 21 接口）。
//! - PrdProductionPlanController 12：`/erp/prd/plan` list/export/get/add/edit/remove/updateVersion/
//!   confirm/release/calculateBom/generateMaterialRequirementsWithDetails/generateWorkOrders；
//! - PrdMaterialRequirementController 9：`/erp/prd/requirement` list/export/get/add/edit/remove/
//!   listDetailsByPlanNo/treeByPlanNo/importBomDetails。
//! 继承原版草稿/引用锁定/根 BOM 校验、BOM 递归展开（损耗率向上取整）、净需求（合格库存-安全库存）与工单来源校验。

use std::collections::{HashMap, HashSet};

use axum::body::Bytes;
use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::Json;
use hede_ERP_common::i18n::Locale;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use sqlx::PgConnection;

use crate::error::ApiError;
use crate::locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;

use super::util;
use super::wm_master::{parse_optional_json, xlsx_response};
use super::wm_miscdocs::qty_text;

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

fn num_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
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
    if ids.is_empty() {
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
            // 与原版 MyBatis-Plus 默认 NOT_NULL 策略一致：空值不落库
            if v.is_null() {
                continue;
            }
            map.insert(snake_key(k), v.clone());
        }
    }
    map
}

async fn insert_json_row(
    conn: &mut PgConnection,
    table: &str,
    forced: Map<String, Value>,
) -> Result<(), sqlx::Error> {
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
         WHERE t.tenant_id = $2 AND t.\"{pk_col}\" = CAST($3 AS bigint) AND t.del_flag = '0'",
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
    // factor = 1 + loss_rate/100（微单位，HALF_UP 到 6 位小数）
    let factor = 1_000_000i128 + (loss_rate.saturating_add(50)) / 100;
    let scaled = base.saturating_mul(factor); // 单位 × 1e12
    let denom = 1_000_000_000_000i128;
    let ceil_units = (scaled + denom - 1) / denom;
    ceil_units * 1_000_000
}

// ---------------------------------------------------------------------------
// 一、生产计划 PrdProductionPlanController（12）：/erp/prd/plan
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PlanQuery {
    pub lang: Option<String>,
    #[serde(alias = "pageNum", alias = "page_num")]
    pub page: Option<i64>,
    #[serde(alias = "pageSize", alias = "page_size")]
    pub page_size: Option<i64>,
    pub plan_no: Option<String>,
    pub plan_name: Option<String>,
    pub reference_no: Option<String>,
    pub plan_type: Option<String>,
    pub status: Option<String>,
    pub priority: Option<String>,
    pub planner_name: Option<String>,
    pub dept_name: Option<String>,
    pub is_current: Option<String>,
    pub bom_id: Option<String>,
    pub order_line_id: Option<String>,
}

impl PlanQuery {
    fn paging(&self) -> (i64, i64) {
        (self.page.unwrap_or(1).max(1), self.page_size.unwrap_or(10).clamp(1, 500))
    }
    fn clean(v: &Option<String>) -> Option<String> {
        v.as_ref().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    }
    fn binds(&self, tenant: &str) -> Vec<Option<String>> {
        vec![
            Some(tenant.to_string()),
            Self::clean(&self.plan_no),
            Self::clean(&self.plan_name),
            Self::clean(&self.reference_no),
            Self::clean(&self.plan_type),
            Self::clean(&self.status),
            Self::clean(&self.priority),
            Self::clean(&self.planner_name),
            Self::clean(&self.dept_name),
            Self::clean(&self.is_current),
            Self::clean(&self.bom_id),
            Self::clean(&self.order_line_id),
        ]
    }
}

const PLAN_COLS: &str = "plan_id, plan_no, plan_name, version, original_plan_id, reference_no, plan_type, \
    plan_date, start_date, end_date, status, priority, planner_id, planner_name, dept_id, dept_name, \
    total_quantity::text AS total_quantity, confirmed_time, released_time, closed_time, bom_name, bom_version, \
    is_current, bom_id, material_requirement_id, material_requirement_no, order_line_id, order_line_no, remark, \
    create_time";

fn plan_filter() -> &'static str {
    "del_flag = '0' AND tenant_id = $1 \
     AND (CAST($2 AS text) IS NULL OR plan_no = $2) \
     AND (CAST($3 AS text) IS NULL OR plan_name ILIKE '%' || $3 || '%') \
     AND (CAST($4 AS text) IS NULL OR reference_no = $4) \
     AND (CAST($5 AS text) IS NULL OR plan_type = $5) \
     AND (CAST($6 AS text) IS NULL OR status = $6) \
     AND (CAST($7 AS bigint) IS NULL OR priority = CAST($7 AS bigint)) \
     AND (CAST($8 AS text) IS NULL OR planner_name ILIKE '%' || $8 || '%') \
     AND (CAST($9 AS text) IS NULL OR dept_name ILIKE '%' || $9 || '%') \
     AND (CAST($10 AS bigint) IS NULL OR is_current = CAST($10 AS bigint)) \
     AND (CAST($11 AS bigint) IS NULL OR bom_id = CAST($11 AS bigint)) \
     AND (CAST($12 AS bigint) IS NULL OR order_line_id = CAST($12 AS bigint))"
}

struct PlanRefs {
    sales: bool,
    demand: bool,
    work: bool,
    version: bool,
}

impl PlanRefs {
    fn referenced(&self) -> bool {
        self.sales || self.demand || self.work || self.version
    }
    fn delete_reason(&self, status: &str) -> Option<String> {
        if self.referenced() {
            let mut sources = Vec::new();
            if self.sales { sources.push("销售订单"); }
            if self.demand { sources.push("物料需求"); }
            if self.work { sources.push("工单"); }
            if self.version { sources.push("后续版本"); }
            return Some(format!("已关联{}，不能直接删除。请保留原计划供追溯。", sources.join("、")));
        }
        if status == "DRAFT" {
            None
        } else {
            Some("仅无引用的草稿计划可以删除".to_string())
        }
    }
}

async fn plan_refs(conn: &mut PgConnection, tenant: &str, plan_id: i64) -> Result<Option<PlanRefs>, ApiError> {
    let row = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT \
            (p.order_line_id IS NOT NULL) AS sales, \
            (p.material_requirement_id IS NOT NULL OR EXISTS (SELECT 1 FROM prd_material_requirement r \
               WHERE r.tenant_id = p.tenant_id AND r.plan_id = p.plan_id)) AS demand, \
            EXISTS (SELECT 1 FROM prd_work_order w WHERE w.tenant_id = p.tenant_id AND w.plan_id = p.plan_id) AS work, \
            EXISTS (SELECT 1 FROM prd_production_plan n WHERE n.tenant_id = p.tenant_id \
               AND n.original_plan_id = p.plan_id AND n.plan_id <> p.plan_id) AS version \
         FROM prd_production_plan p WHERE p.tenant_id = $1 AND p.plan_id = CAST($2 AS bigint) AND p.del_flag = '0') t",
        &[util::opt(tenant), util::opt(plan_id)],
    )
    .await?;
    Ok(row.map(|r| PlanRefs {
        sales: r.get("sales").and_then(Value::as_bool).unwrap_or(false),
        demand: r.get("demand").and_then(Value::as_bool).unwrap_or(false),
        work: r.get("work").and_then(Value::as_bool).unwrap_or(false),
        version: r.get("version").and_then(Value::as_bool).unwrap_or(false),
    }))
}

async fn describe_plan_actions(conn: &mut PgConnection, tenant: &str, rows: &mut [Value]) {
    for row in rows.iter_mut() {
        let plan_id = row.get("plan_id").and_then(Value::as_i64).unwrap_or(0);
        let status = row.get("status").and_then(Value::as_str).unwrap_or("").to_string();
        let reason = match plan_refs(conn, tenant, plan_id).await {
            Ok(Some(refs)) => refs.delete_reason(&status),
            _ => Some("无法核验计划归属，请刷新后重试".to_string()),
        };
        row["delete_allowed"] = json!(reason.is_none());
        row["delete_block_reason"] = json!(reason);
    }
}

async fn load_plan(conn: &mut PgConnection, tenant: &str, id: i64, lock: bool, loc: Locale) -> Result<Value, ApiError> {
    let suffix = if lock { " FOR UPDATE" } else { "" };
    util::one(
        conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {PLAN_COLS} FROM prd_production_plan \
             WHERE tenant_id = $1 AND plan_id = CAST($2 AS bigint) AND del_flag = '0'{suffix}) t"
        ),
        &[util::opt(tenant), util::opt(id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "prd.plan.not_found"))
}

pub async fn plan_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PlanQuery>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:plan:list"], loc)?;
    let (page, size) = q.paging();
    let mut conn = state.pool.acquire().await?;
    let binds = q.binds(&auth.tenant_id);
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM prd_production_plan WHERE {}", plan_filter()),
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
            "SELECT row_to_json(t)::text FROM (SELECT {PLAN_COLS} FROM prd_production_plan WHERE {} \
             ORDER BY create_time DESC NULLS LAST, plan_id DESC LIMIT CAST($13 AS bigint) OFFSET CAST($14 AS bigint)) t",
            plan_filter()
        ),
        &page_binds,
    )
    .await?;
    describe_plan_actions(&mut conn, &auth.tenant_id, &mut rows).await;
    Ok(table(rows, total))
}

pub async fn plan_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PlanQuery>,
) -> Result<Response, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:plan:export", "prd:plan:list"], loc)?;
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {PLAN_COLS} FROM prd_production_plan WHERE {} \
             ORDER BY create_time DESC NULLS LAST, plan_id DESC LIMIT 5000) t",
            plan_filter()
        ),
        &q.binds(&auth.tenant_id),
    )
    .await?;
    let cols = [
        ("plan_no", "plan_no"), ("plan_name", "plan_name"), ("plan_type", "plan_type"),
        ("status", "status"), ("total_quantity", "total_quantity"), ("bom_name", "bom_name"),
        ("bom_version", "bom_version"), ("planner_name", "planner_name"), ("start_date", "start_date"),
        ("end_date", "end_date"), ("remark", "remark"),
    ];
    xlsx_response(&rows, &cols, "production_plans", "production-plans.xlsx").await
}

pub async fn plan_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PlanQuery>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:plan:query", "prd:plan:list"], loc)?;
    let mut conn = state.pool.acquire().await?;
    let row = util::one(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {PLAN_COLS} FROM prd_production_plan \
             WHERE tenant_id = $1 AND plan_id = CAST($2 AS bigint) AND del_flag = '0') t"
        ),
        &[util::opt(&auth.tenant_id), util::opt(id)],
    )
    .await?;
    match row {
        Some(mut r) => {
            let mut rows = vec![r.clone()];
            describe_plan_actions(&mut conn, &auth.tenant_id, &mut rows).await;
            r = rows.remove(0);
            Ok(ok(r))
        }
        None => Ok(ok(Value::Null)),
    }
}

pub async fn plan_add(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PlanQuery>,
    raw: Bytes,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:plan:add"], loc)?;
    let body = parse_optional_json(&raw);
    if let Some(status) = body_text(&body, "status", "status") {
        if status != "DRAFT" {
            return Err(util::bad(loc, "prd.plan.draft_only"));
        }
    }
    if body_text(&body, "planName", "plan_name").is_none() {
        return Err(util::bad(loc, "prd.plan.name_required"));
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let id = util::next_id(conn, "prd_production_plan", "plan_id").await?;
    let plan_no = body_text(&body, "planNo", "plan_no").unwrap_or_default();
    let plan_no = if plan_no.is_empty() {
        util::next_doc_no(conn, "prd_production_plan", "plan_no", &format!("PL{}", today_compact())).await?
    } else {
        plan_no
    };
    let mut map = normalize_map(&body);
    map.insert("plan_id".into(), json!(id));
    map.insert("plan_no".into(), json!(plan_no));
    map.insert("status".into(), json!("DRAFT"));
    map.entry("version".to_string()).or_insert(json!(1));
    map.entry("is_current".to_string()).or_insert(json!(1));
    map.insert("tenant_id".into(), json!(auth.tenant_id));
    map.insert("del_flag".into(), json!("0"));
    map.insert("create_by".into(), json!(auth.user_id));
    map.insert("create_time".into(), json!(chrono::Utc::now().to_rfc3339()));
    insert_json_row(conn, "prd_production_plan", map).await?;
    tx.commit().await?;
    Ok(ok(Value::Null))
}

async fn preserve_plan_source(
    conn: &mut PgConnection,
    tenant: &str,
    stored: &Value,
    request: &Value,
    loc: Locale,
) -> Result<bool, ApiError> {
    let plan_id = stored.get("plan_id").and_then(Value::as_i64).unwrap_or(0);
    let refs = plan_refs(conn, tenant, plan_id).await?
        .ok_or_else(|| util::conflict(loc, "prd.plan.ref_unverifiable"))?;
    if refs.referenced() {
        let changed_text = |camel: &str, snake: &str, col: &str| -> bool {
            match body_text(request, camel, snake) {
                Some(wanted) => Some(wanted.as_str()) != stored.get(col).and_then(Value::as_str),
                None => false,
            }
        };
        let qty_changed = match body_dec(request, "totalQuantity", "total_quantity") {
            Some(q) => Some(q) != stored.get("total_quantity").and_then(|v| util::parse_decimal(v, 6)),
            None => false,
        };
        if changed_text("orderLineId", "order_line_id", "order_line_id")
            || changed_text("referenceNo", "reference_no", "reference_no")
            || changed_text("bomId", "bom_id", "bom_id")
            || changed_text("bomVersion", "bom_version", "bom_version")
            || qty_changed
        {
            return Err(util::conflict(loc, "prd.plan.referenced_locked"));
        }
    }
    Ok(refs.referenced())
}

fn preserve_referenced_plan_fields(patch: &mut Map<String, Value>, stored: &Value, referenced: bool) {
    if referenced {
        for key in [
            "order_line_id", "order_line_no", "reference_no", "bom_id", "bom_name", "bom_version", "total_quantity",
        ] {
            patch.insert(key.to_string(), stored.get(key).cloned().unwrap_or(Value::Null));
        }
    }
}

pub async fn plan_edit(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PlanQuery>,
    raw: Bytes,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:plan:edit"], loc)?;
    let body = parse_optional_json(&raw);
    let id = body_int(&body, "planId", "plan_id").filter(|v| *v > 0)
        .ok_or_else(|| util::not_found(loc, "prd.plan.not_found"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let stored = load_plan(conn, &auth.tenant_id, id, true, loc).await?;
    if stored.get("status").and_then(Value::as_str) != Some("DRAFT") {
        return Err(util::conflict(loc, "prd.plan.draft_only"));
    }
    if let Some(status) = body_text(&body, "status", "status") {
        if status != "DRAFT" {
            return Err(util::conflict(loc, "prd.plan.draft_only"));
        }
    }
    let referenced = preserve_plan_source(conn, &auth.tenant_id, &stored, &body, loc).await?;
    let mut patch = normalize_map(&body);
    preserve_referenced_plan_fields(&mut patch, &stored, referenced);
    patch.insert("plan_no".into(), stored.get("plan_no").cloned().unwrap_or(Value::Null));
    patch.insert("status".into(), stored.get("status").cloned().unwrap_or(Value::Null));
    patch.insert("tenant_id".into(), stored.get("tenant_id").cloned().unwrap_or(Value::Null));
    patch.insert("del_flag".into(), stored.get("del_flag").cloned().unwrap_or(json!("0")));
    patch.insert(
        "material_requirement_id".into(),
        stored.get("material_requirement_id").cloned().unwrap_or(Value::Null),
    );
    patch.insert(
        "material_requirement_no".into(),
        stored.get("material_requirement_no").cloned().unwrap_or(Value::Null),
    );
    patch.insert("update_by".into(), json!(auth.user_id));
    patch.insert("update_time".into(), json!(chrono::Utc::now().to_rfc3339()));
    update_json_row(conn, "prd_production_plan", "plan_id", id, &auth.tenant_id, &patch,
        &["plan_id", "tenant_id", "del_flag", "create_by", "create_time"]).await?;
    tx.commit().await?;
    Ok(ok(Value::Null))
}

pub async fn plan_update_version(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PlanQuery>,
    raw: Bytes,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:plan:edit"], loc)?;
    let body = parse_optional_json(&raw);
    let id = body_int(&body, "planId", "plan_id").filter(|v| *v > 0)
        .ok_or_else(|| util::not_found(loc, "prd.plan.not_found"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let stored = load_plan(conn, &auth.tenant_id, id, true, loc).await?;
    if stored.get("status").and_then(Value::as_str) != Some("DRAFT") {
        return Err(util::conflict(loc, "prd.plan.draft_only"));
    }
    if let Some(status) = body_text(&body, "status", "status") {
        if status != "DRAFT" {
            return Err(util::conflict(loc, "prd.plan.draft_only"));
        }
    }
    let referenced = preserve_plan_source(conn, &auth.tenant_id, &stored, &body, loc).await?;
    let version = stored.get("version").and_then(Value::as_i64).unwrap_or(0) + 1;
    let mut patch = normalize_map(&body);
    preserve_referenced_plan_fields(&mut patch, &stored, referenced);
    patch.insert("version".into(), json!(version));
    patch.insert("is_current".into(), json!(1));
    patch.insert("plan_no".into(), stored.get("plan_no").cloned().unwrap_or(Value::Null));
    patch.insert("status".into(), stored.get("status").cloned().unwrap_or(Value::Null));
    patch.insert("tenant_id".into(), stored.get("tenant_id").cloned().unwrap_or(Value::Null));
    patch.insert("del_flag".into(), stored.get("del_flag").cloned().unwrap_or(json!("0")));
    patch.insert("update_by".into(), json!(auth.user_id));
    patch.insert("update_time".into(), json!(chrono::Utc::now().to_rfc3339()));
    update_json_row(conn, "prd_production_plan", "plan_id", id, &auth.tenant_id, &patch,
        &["plan_id", "tenant_id", "del_flag", "create_by", "create_time"]).await?;
    tx.commit().await?;
    Ok(ok(Value::Null))
}

pub async fn plan_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PlanQuery>,
    Path(ids): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:plan:remove", "prd:plan:delete"], loc)?;
    let requested = parse_ids(&ids, loc, "prd.plan.invalid_ids")?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    for id in &requested {
        let plan = load_plan(conn, &auth.tenant_id, *id, true, loc).await?;
        let status = plan.get("status").and_then(Value::as_str).unwrap_or("");
        let refs = plan_refs(conn, &auth.tenant_id, *id).await?
            .ok_or_else(|| util::conflict(loc, "prd.plan.ref_unverifiable"))?;
        if let Some(reason) = refs.delete_reason(status) {
            return Err(util::conflict_msg(loc, "prd.plan.delete_blocked", &format!("{} {}", plan.get("plan_no").and_then(Value::as_str).unwrap_or(""), reason)));
        }
    }
    for id in &requested {
        let affected = util::exec(
            conn,
            "UPDATE prd_production_plan SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() \
             WHERE tenant_id = $1 AND plan_id = CAST($2 AS bigint) AND del_flag = '0'",
            &[util::opt(&auth.tenant_id), util::opt(*id), util::opt(auth.user_id)],
        )
        .await?;
        if affected != 1 {
            return Err(util::conflict(loc, "prd.plan.status_changed"));
        }
    }
    tx.commit().await?;
    Ok(ok(json!({"deleted": requested.len()})))
}

pub async fn plan_confirm(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PlanQuery>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:plan:edit", "prd:plan:confirm"], loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let plan = load_plan(conn, &auth.tenant_id, id, true, loc).await?;
    if plan.get("status").and_then(Value::as_str) != Some("DRAFT") {
        return Err(util::bad(loc, "prd.plan.status_invalid"));
    }
    let rows = util::exec(
        conn,
        "UPDATE prd_production_plan SET status = 'CONFIRMED', confirmed_time = now(), update_by = CAST($3 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND plan_id = CAST($2 AS bigint) AND status = 'DRAFT'",
        &[util::opt(&auth.tenant_id), util::opt(id), util::opt(auth.user_id)],
    )
    .await?;
    if rows != 1 {
        return Err(util::conflict(loc, "prd.plan.status_changed"));
    }
    tx.commit().await?;
    Ok(ok(Value::Null))
}

pub async fn plan_release(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PlanQuery>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:plan:edit", "prd:plan:release"], loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let plan = load_plan(conn, &auth.tenant_id, id, true, loc).await?;
    if plan.get("status").and_then(Value::as_str) != Some("CONFIRMED") {
        return Err(util::bad(loc, "prd.plan.status_invalid"));
    }
    let rows = util::exec(
        conn,
        "UPDATE prd_production_plan SET status = 'RELEASED', released_time = now(), update_by = CAST($3 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND plan_id = CAST($2 AS bigint) AND status = 'CONFIRMED'",
        &[util::opt(&auth.tenant_id), util::opt(id), util::opt(auth.user_id)],
    )
    .await?;
    if rows != 1 {
        return Err(util::conflict(loc, "prd.plan.status_changed"));
    }
    tx.commit().await?;
    Ok(ok(Value::Null))
}

/// 校验生产计划选定的有效根 BOM（当前版本、生效期、租户、销售来源行物料一致）。
async fn require_selected_root_bom(
    conn: &mut PgConnection,
    tenant: &str,
    plan: &Value,
    loc: Locale,
) -> Result<Value, ApiError> {
    let Some(bom_id) = plan.get("bom_id").and_then(Value::as_i64) else {
        return Err(util::conflict(loc, "prd.plan.bom_required"));
    };
    let bom = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM bd_bom WHERE tenant_id = $1 AND bom_id = CAST($2 AS bigint) AND del_flag = '0') t",
        &[util::opt(tenant), util::opt(bom_id)],
    )
    .await?
    .ok_or_else(|| util::conflict(loc, "prd.plan.bom_invalid"))?;
    let today = today_date();
    let is_current = bom.get("is_current").and_then(Value::as_i64).unwrap_or(0);
    let status = bom.get("status").and_then(Value::as_i64).unwrap_or(0);
    let effective_ok = match bom.get("effective_date").and_then(Value::as_str) {
        Some(v) if !v.is_empty() => v.chars().take(10).collect::<String>() <= today,
        _ => true,
    };
    let expiry_ok = match bom.get("expiry_date").and_then(Value::as_str) {
        Some(v) if !v.is_empty() => v.chars().take(10).collect::<String>() >= today,
        _ => true,
    };
    let parent_material = bom.get("parent_material_id").and_then(Value::as_i64).unwrap_or(0);
    if is_current != 1 || status != 1 || !effective_ok || !expiry_ok || parent_material <= 0 {
        return Err(util::conflict(loc, "prd.plan.bom_invalid"));
    }
    if bom.get("tenant_id").and_then(Value::as_str) != Some(tenant) {
        return Err(util::conflict(loc, "prd.plan.bom_invalid"));
    }
    if let Some(plan_bom_version) = plan.get("bom_version").and_then(Value::as_str) {
        if !plan_bom_version.trim().is_empty()
            && Some(plan_bom_version) != bom.get("bom_version").and_then(Value::as_str)
        {
            return Err(util::conflict(loc, "prd.plan.bom_version_mismatch"));
        }
    }
    if let Some(order_line_id) = plan.get("order_line_id").and_then(Value::as_i64) {
        let line = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT line_id, so_id, material_id, customer_product_code, tenant_id \
             FROM so_sales_order_line WHERE line_id = CAST($1 AS bigint) AND del_flag = '0') t",
            &[util::opt(order_line_id)],
        )
        .await?
        .ok_or_else(|| util::conflict(loc, "prd.plan.sales_line_missing"))?;
        if line.get("tenant_id").and_then(Value::as_str) != Some(tenant)
            || line.get("material_id").and_then(Value::as_i64) != Some(parent_material)
        {
            return Err(util::conflict(loc, "prd.plan.sales_line_mismatch"));
        }
    }
    Ok(bom)
}

async fn effective_bom_details(
    conn: &mut PgConnection,
    tenant: &str,
    bom_id: i64,
    today: &str,
) -> Result<Vec<Value>, ApiError> {
    util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT d.*, d.quantity_per_parent::text AS quantity_per_parent, \
            COALESCE(d.loss_rate, 0)::text AS loss_rate, m.material_code AS child_material_code, \
            m.material_name AS child_material_name, m.material_spec AS child_material_spec, \
            m.source_type AS material_source_type, COALESCE(m.is_phantom, 0) AS is_phantom, \
            m.category_id, m.base_uom_id, COALESCE(m.safety_stock, 0)::text AS safety_stock \
         FROM bd_bom_detail d LEFT JOIN bd_material m ON m.tenant_id = d.tenant_id AND m.material_id = d.child_material_id AND m.del_flag = '0' \
         WHERE d.tenant_id = $1 AND d.bom_id = CAST($2 AS bigint) AND d.del_flag = '0' \
           AND COALESCE(d.status, 1) = 1 \
           AND (d.effective_date IS NULL OR d.effective_date <= CAST($3 AS date)) \
           AND (d.expiry_date IS NULL OR d.expiry_date >= CAST($3 AS date)) \
         ORDER BY d.sort_order NULLS LAST, d.detail_id) t",
        &[util::opt(tenant), util::opt(bom_id), Some(today.to_string())],
    )
    .await
    .map_err(ApiError::from)
}

pub async fn plan_calculate_bom(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PlanQuery>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:plan:edit"], loc)?;
    let mut conn = state.pool.acquire().await?;
    let plan = load_plan(&mut conn, &auth.tenant_id, id, false, loc).await?;
    let bom = require_selected_root_bom(&mut conn, &auth.tenant_id, &plan, loc).await?;
    let bom_id = bom.get("bom_id").and_then(Value::as_i64).unwrap_or(0);
    let details = effective_bom_details(&mut conn, &auth.tenant_id, bom_id, &today_date()).await?;
    if details.is_empty() {
        return Err(util::conflict(loc, "prd.plan.bom_empty"));
    }
    Ok(ok(json!(details)))
}

struct ExplosionNode {
    material_id: i64,
    bom_id: Option<i64>,
    parent_qty: i128,
    parent_req_id: Option<i64>,
    required_date: Option<String>,
    ancestry: Vec<i64>,
}

fn merged_direct(list: &mut Vec<Value>, by_material: &mut HashMap<i64, usize>, entry: Value) {
    let material_id = entry.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    if let Some(idx) = by_material.get(&material_id) {
        let existing = &mut list[*idx];
        let cur = dec_of(existing, "total_required_quantity");
        let add = dec_of(&entry, "total_required_quantity");
        existing["total_required_quantity"] = json!(qty_text(cur + add));
    } else {
        by_material.insert(material_id, list.len());
        list.push(entry);
    }
}

async fn insert_requirement_detail(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    requirement_id: i64,
    material_id: i64,
    material_code: Option<String>,
    material_name: Option<String>,
    material_spec: Option<String>,
    unit: Option<String>,
    bom_qty: i128,
    loss_rate: i128,
    required_qty: i128,
    stock_qty: i128,
    shortage_qty: i128,
    operation_step: Option<i64>,
    lead_time: Option<i64>,
    parent_required_date: Option<&str>,
    source_type: Option<String>,
    workstation_id: Option<i64>,
    workstation_name: Option<String>,
    remark: Option<String>,
) -> Result<i64, ApiError> {
    let detail_id = util::next_id(conn, "prd_material_requirement_detail", "detail_id").await?;
    let required_date = shift_required_date(parent_required_date, lead_time);
    let sql = "INSERT INTO prd_material_requirement_detail (detail_id, tenant_id, requirement_id, material_id, \
            material_code, material_name, material_spec, unit, source_type, bom_quantity, loss_rate, required_quantity, \
            issued_quantity, stock_quantity, shortage_quantity, operation_step, workstation_id, workstation_name, \
            lead_time, required_date, status, remark, backflush_flag, actual_consumed_qty, del_flag, create_by, \
            create_time, update_time) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), $5, $6, $7, $8, $9, \
            CAST($10 AS numeric), CAST($11 AS numeric), CAST($12 AS numeric), 0, CAST($13 AS numeric), \
            CAST($14 AS numeric), CAST($15 AS bigint), CAST($16 AS bigint), $17, CAST($18 AS bigint), \
            CAST($19 AS timestamptz), 1, $20, 0, 0, '0', CAST($21 AS bigint), now(), now())";
    util::exec(
        conn,
        sql,
        &[
            util::opt(detail_id), util::opt(tenant), util::opt(requirement_id), util::opt(material_id),
            material_code, material_name, material_spec, unit, source_type, Some(qty_text(bom_qty)),
            Some(qty_text(loss_rate)), Some(qty_text(required_qty)), Some(qty_text(stock_qty)),
            Some(qty_text(shortage_qty)), operation_step.map(|v| v.to_string()), workstation_id.map(|v| v.to_string()),
            workstation_name, lead_time.map(|v| v.to_string()), required_date, remark,
            util::opt(user_id),
        ],
    )
    .await?;
    Ok(detail_id)
}

async fn eligible_stock(conn: &mut PgConnection, tenant: &str, material_id: i64) -> Result<i128, ApiError> {
    // 与预留可用量同口径（批次资格/冻结/效期/数量有效性），不再用简化 SQL 冒充合格库存。
    Ok(super::wm_stockx::eligible_on_hand(conn, tenant, material_id).await?)
}

async fn net_shortage(conn: &mut PgConnection, tenant: &str, material_id: i64, required: i128, safety_stock: i128) -> Result<(i128, i128), ApiError> {
    let stock = eligible_stock(conn, tenant, material_id).await?;
    let available = stock - safety_stock;
    let shortage = if available > 0 {
        (required - available).max(0)
    } else {
        required
    };
    Ok((stock, shortage))
}

pub async fn plan_generate_material_requirements(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PlanQuery>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:plan:edit"], loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let plan = load_plan(conn, &auth.tenant_id, id, true, loc).await?;
    let root_bom = require_selected_root_bom(conn, &auth.tenant_id, &plan, loc).await?;
    let root_bom_id = root_bom.get("bom_id").and_then(Value::as_i64).unwrap_or(0);
    let root_material = root_bom.get("parent_material_id").and_then(Value::as_i64).unwrap_or(0);
    let existing = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT requirement_id, plan_id, bom_id, parent_requirement_id, material_id, tenant_id \
         FROM prd_material_requirement WHERE tenant_id = $1 AND plan_id = CAST($2 AS bigint) AND del_flag = '0') t",
        &[util::opt(&auth.tenant_id), util::opt(id)],
    )
    .await?;
    if !existing.is_empty() {
        let roots: Vec<&Value> = existing.iter().filter(|r| {
            r.get("plan_id").and_then(Value::as_i64) == Some(id)
                && r.get("parent_requirement_id").map(|v| v.is_null()).unwrap_or(true)
                && r.get("bom_id").and_then(Value::as_i64) == Some(root_bom_id)
        }).collect();
        if roots.len() != 1
            || roots[0].get("material_id").and_then(Value::as_i64) != Some(root_material)
            || roots[0].get("tenant_id").and_then(Value::as_str) != Some(auth.tenant_id.as_str())
        {
            return Err(util::conflict(loc, "prd.plan.requirement_root_invalid"));
        }
        tx.commit().await?;
        return Ok(Json(json!({
            "code": 200,
            "msg": format!("物料需求清单及明细生成成功，共生成{}条记录", existing.len()),
            "data": Value::Null
        })));
    }
    let total_qty = dec_of(&plan, "total_quantity");
    let plan_end = plan.get("end_date").and_then(Value::as_str).map(str::to_string);
    let today = today_date();
    let mut stack: Vec<ExplosionNode> = vec![ExplosionNode {
        material_id: root_material,
        bom_id: Some(root_bom_id),
        parent_qty: total_qty,
        parent_req_id: None,
        required_date: plan_end,
        ancestry: vec![],
    }];
    let mut created = 0i64;
    while let Some(node) = stack.pop() {
        let bom = match node.bom_id {
            Some(bid) => {
                let specified = util::one(
                    conn,
                    "SELECT row_to_json(t)::text FROM (SELECT * FROM bd_bom WHERE tenant_id = $1 AND bom_id = CAST($2 AS bigint) \
                       AND del_flag = '0' AND is_current = 1 AND status = 1) t",
                    &[util::opt(&auth.tenant_id), util::opt(bid)],
                )
                .await?;
                match specified {
                    Some(found) => Some(found),
                    None => util::one(
                        conn,
                        "SELECT row_to_json(t)::text FROM (SELECT * FROM bd_bom WHERE tenant_id = $1 AND parent_material_id = CAST($2 AS bigint) \
                           AND del_flag = '0' AND is_current = 1 AND status = 1 ORDER BY bom_id LIMIT 1) t",
                        &[util::opt(&auth.tenant_id), util::opt(node.material_id)],
                    )
                    .await?,
                }
            }
            None => util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT * FROM bd_bom WHERE tenant_id = $1 AND parent_material_id = CAST($2 AS bigint) \
                   AND del_flag = '0' AND is_current = 1 AND status = 1 ORDER BY bom_id LIMIT 1) t",
                &[util::opt(&auth.tenant_id), util::opt(node.material_id)],
            )
            .await?,
        };
        let Some(bom) = bom else { continue };
        if node.ancestry.contains(&node.material_id) {
            return Err(util::conflict(loc, "prd.plan.bom_cycle"));
        }
        let bom_id = bom.get("bom_id").and_then(Value::as_i64).unwrap_or(0);
        let details = effective_bom_details(conn, &auth.tenant_id, bom_id, &today).await?;
        if details.is_empty() {
            return Err(util::conflict_msg(loc, "prd.plan.bom_empty", &num_text(bom.get("bom_version"))));
        }
        let material = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT material_id, material_code, material_name, material_spec, base_uom_id, \
                source_type, COALESCE(is_phantom, 0) AS is_phantom FROM bd_material \
             WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) AND del_flag = '0') t",
            &[util::opt(&auth.tenant_id), util::opt(node.material_id)],
        )
        .await?;
        let is_phantom = material.as_ref().map(|m| m.get("is_phantom").and_then(Value::as_i64).unwrap_or(0) == 1).unwrap_or(false);
        let bom_source = bom.get("source_type").and_then(Value::as_str).unwrap_or("").to_string();
        let is_procurement = bom_source == "PROCUREMENT";
        let mut direct: Vec<Value> = Vec::new();
        let mut by_material: HashMap<i64, usize> = HashMap::new();
        let mut child_assembly: Vec<ExplosionNode> = Vec::new();
        for detail in &details {
            let child_material_id = detail.get("child_material_id").and_then(Value::as_i64).unwrap_or(0);
            let qty_per = dec_of(detail, "quantity_per_parent");
            let loss_rate = dec_of(detail, "loss_rate");
            let child_qty = child_required_qty(node.parent_qty, qty_per, loss_rate);
            let child_mat = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT material_id, material_code, material_name, material_spec, base_uom_id, \
                    category_id, source_type, COALESCE(is_phantom, 0) AS is_phantom, COALESCE(safety_stock, 0)::text AS safety_stock \
                 FROM bd_material WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) AND del_flag = '0') t",
                &[util::opt(&auth.tenant_id), util::opt(child_material_id)],
            )
            .await?;
            let child_phantom = child_mat.as_ref().map(|m| m.get("is_phantom").and_then(Value::as_i64).unwrap_or(0) == 1).unwrap_or(false);
            let child_source = child_mat.as_ref()
                .and_then(|m| m.get("source_type").and_then(Value::as_str))
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| bom_source.clone());
            let child_bom = if is_procurement {
                None
            } else {
                util::one(
                    conn,
                    "SELECT row_to_json(t)::text FROM (SELECT bom_id, source_type FROM bd_bom WHERE tenant_id = $1 \
                       AND parent_material_id = CAST($2 AS bigint) AND del_flag = '0' AND is_current = 1 AND status = 1 \
                     ORDER BY bom_id LIMIT 1) t",
                    &[util::opt(&auth.tenant_id), util::opt(child_material_id)],
                )
                .await?
            };
            if let Some(cb) = &child_bom {
                let lead = detail.get("lead_time").and_then(Value::as_i64);
                let child_date = shift_required_date(node.required_date.as_deref(), lead);
                child_assembly.push(ExplosionNode {
                    material_id: child_material_id,
                    bom_id: cb.get("bom_id").and_then(Value::as_i64),
                    parent_qty: child_qty,
                    parent_req_id: None,
                    required_date: child_date,
                    ancestry: {
                        let mut a = node.ancestry.clone();
                        a.push(node.material_id);
                        a
                    },
                });
            }
            if !child_phantom {
                let entry = json!({
                    "material_id": child_material_id,
                    "total_required_quantity": qty_text(child_qty),
                    "quantity_per_parent": qty_text(qty_per),
                    "loss_rate": qty_text(loss_rate),
                    "operation_step": detail.get("operation_step").and_then(Value::as_i64),
                    "lead_time": detail.get("lead_time").and_then(Value::as_i64),
                    "source_type": child_source,
                    "material_code": child_mat.as_ref().and_then(|m| m.get("material_code")).cloned().unwrap_or(Value::Null),
                    "material_name": child_mat.as_ref().and_then(|m| m.get("material_name")).cloned().unwrap_or(Value::Null),
                    "material_spec": child_mat.as_ref().and_then(|m| m.get("material_spec")).cloned().unwrap_or(Value::Null),
                    "safety_stock": child_mat.as_ref().and_then(|m| m.get("safety_stock")).cloned().unwrap_or(json!("0")),
                    "base_uom_id": child_mat.as_ref().and_then(|m| m.get("base_uom_id")).cloned().unwrap_or(Value::Null),
                    "workstation_id": detail.get("workstation_id").and_then(Value::as_i64),
                    "workstation_name": detail.get("workstation_name").and_then(Value::as_str),
                });
                merged_direct(&mut direct, &mut by_material, entry);
            }
        }
        let mut main_req_id = None;
        if !is_phantom && !direct.is_empty() {
            let req_id = util::next_id(conn, "prd_material_requirement", "requirement_id").await?;
            let req_no = util::next_doc_no(conn, "prd_material_requirement", "requirement_no", &format!("REQ{}", today_compact())).await?;
            let total_required: i128 = direct.iter().map(|d| dec_of(d, "total_required_quantity")).sum();
            let parent_material = bom.get("parent_material_id").and_then(Value::as_i64).unwrap_or(0);
            let mut map = Map::new();
            map.insert("requirement_id".into(), json!(req_id));
            map.insert("tenant_id".into(), json!(auth.tenant_id));
            map.insert("requirement_no".into(), json!(req_no));
            map.insert("plan_id".into(), json!(id));
            map.insert("plan_no".into(), plan.get("plan_no").cloned().unwrap_or(Value::Null));
            map.insert("bom_id".into(), json!(bom_id));
            map.insert("requirement_date".into(), json!(chrono::Utc::now().to_rfc3339()));
            map.insert("total_material_types".into(), json!(direct.len() as i64));
            map.insert("total_required_quantity".into(), json!(qty_text(total_required)));
            map.insert("status".into(), json!("DRAFT"));
            map.insert("planner_id".into(), plan.get("planner_id").cloned().unwrap_or(Value::Null));
            map.insert("planner_name".into(), plan.get("planner_name").cloned().unwrap_or(Value::Null));
            map.insert("dept_id".into(), plan.get("dept_id").cloned().unwrap_or(Value::Null));
            map.insert("dept_name".into(), plan.get("dept_name").cloned().unwrap_or(Value::Null));
            map.insert("parent_requirement_id".into(), node.parent_req_id.map(|v| json!(v)).unwrap_or(Value::Null));
            map.insert("material_id".into(), json!(parent_material));
            map.insert("material_code".into(), material.as_ref().and_then(|m| m.get("material_code")).cloned().unwrap_or(Value::Null));
            map.insert("material_name".into(), material.as_ref().and_then(|m| m.get("material_name")).cloned().unwrap_or(Value::Null));
            map.insert("material_spec".into(), material.as_ref().and_then(|m| m.get("material_spec")).cloned().unwrap_or(Value::Null));
            map.insert("source_type".into(), json!(bom_source));
            map.insert("del_flag".into(), json!("0"));
            map.insert("create_by".into(), json!(auth.user_id));
            map.insert("create_time".into(), json!(chrono::Utc::now().to_rfc3339()));
            insert_json_row(conn, "prd_material_requirement", map).await?;
            for d in &direct {
                let mat_id = d.get("material_id").and_then(Value::as_i64).unwrap_or(0);
                let required = dec_of(d, "total_required_quantity");
                let safety = dec_of(d, "safety_stock");
                let (stock, shortage) = net_shortage(conn, &auth.tenant_id, mat_id, required, safety).await?;
                insert_requirement_detail(
                    conn, &auth.tenant_id, auth.user_id, req_id, mat_id,
                    d.get("material_code").and_then(Value::as_str).map(str::to_string),
                    d.get("material_name").and_then(Value::as_str).map(str::to_string),
                    d.get("material_spec").and_then(Value::as_str).map(str::to_string),
                    d.get("base_uom_id").and_then(Value::as_i64).map(|v| v.to_string()),
                    dec_of(d, "quantity_per_parent"), dec_of(d, "loss_rate"), required, stock, shortage,
                    d.get("operation_step").and_then(Value::as_i64), d.get("lead_time").and_then(Value::as_i64),
                    node.required_date.as_deref(), d.get("source_type").and_then(Value::as_str).map(str::to_string),
                    d.get("workstation_id").and_then(Value::as_i64),
                    d.get("workstation_name").and_then(Value::as_str).map(str::to_string), None,
                ).await?;
            }
            main_req_id = Some(req_id);
            created += 1;
        }
        let next_parent = main_req_id.or(node.parent_req_id);
        for mut child in child_assembly.into_iter().rev() {
            child.parent_req_id = next_parent;
            stack.push(child);
        }
    }
    tx.commit().await?;
    Ok(Json(json!({
        "code": 200,
        "msg": format!("物料需求清单及明细生成成功，共生成{}条记录", created),
        "data": Value::Null
    })))
}

pub async fn plan_generate_work_orders(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PlanQuery>,
    Path(id): Path<i64>,
    raw: Bytes,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:plan:edit"], loc)?;
    let body = parse_optional_json(&raw);
    let mut req_ids: Vec<i64> = Vec::new();
    if let Some(arr) = body.as_array() {
        for v in arr {
            let parsed = v.as_i64().or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()));
            match parsed {
                Some(v) if v > 0 => req_ids.push(v),
                _ => return Err(util::bad(loc, "prd.plan.requirement_ids_required")),
            }
        }
    }
    if req_ids.is_empty() {
        return Err(util::bad(loc, "prd.plan.requirement_ids_required"));
    }
    req_ids.sort_unstable();
    req_ids.dedup();
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let plan = load_plan(conn, &auth.tenant_id, id, true, loc).await?;
    let plan_status = plan.get("status").and_then(Value::as_str).unwrap_or("");
    if plan_status == "CLOSED" || plan_status == "CANCELLED" {
        return Err(util::conflict(loc, "prd.plan.closed"));
    }
    let mut so_client_id = Value::Null;
    let mut so_client_name = Value::Null;
    let mut so_customer_product_code = Value::Null;
    if let Some(order_line_id) = plan.get("order_line_id").and_then(Value::as_i64) {
        if let Some(line) = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT so_id, customer_product_code FROM so_sales_order_line \
             WHERE line_id = CAST($1 AS bigint) AND del_flag = '0') t",
            &[util::opt(order_line_id)],
        )
        .await?
        {
            so_customer_product_code = line.get("customer_product_code").cloned().unwrap_or(Value::Null);
            if let Some(so_id) = line.get("so_id").and_then(Value::as_i64) {
                if let Some(header) = util::one(
                    conn,
                    "SELECT row_to_json(t)::text FROM (SELECT client_id, client_name FROM so_sales_order_header \
                     WHERE so_id = CAST($1 AS bigint) AND del_flag = '0') t",
                    &[util::opt(so_id)],
                )
                .await?
                {
                    so_client_id = header.get("client_id").cloned().unwrap_or(Value::Null);
                    so_client_name = header.get("client_name").cloned().unwrap_or(Value::Null);
                }
            }
        }
    }
    let plan_total = dec_of(&plan, "total_quantity");
    let plan_bom_id = plan.get("bom_id").and_then(Value::as_i64);
    let mut validated: Vec<(i64, Value)> = Vec::new();
    for rid in &req_ids {
        let req = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT * FROM prd_material_requirement \
             WHERE tenant_id = $1 AND requirement_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
            &[util::opt(&auth.tenant_id), util::opt(*rid)],
        )
        .await?
        .ok_or_else(|| util::conflict(loc, "prd.plan.requirement_missing"))?;
        if req.get("plan_id").and_then(Value::as_i64) != Some(id) {
            return Err(util::conflict(loc, "prd.plan.requirement_cross_plan"));
        }
        let req_material = req.get("material_id").and_then(Value::as_i64).filter(|v| *v > 0)
            .ok_or_else(|| util::conflict(loc, "prd.plan.requirement_root_invalid"))?;
        if req.get("parent_requirement_id").map(|v| !v.is_null()).unwrap_or(false)
            || plan_bom_id.is_none()
            || req.get("bom_id").and_then(Value::as_i64) != plan_bom_id
        {
            return Err(util::conflict(loc, "prd.plan.requirement_root_invalid"));
        }
        let root_bom = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT * FROM bd_bom WHERE tenant_id = $1 AND bom_id = CAST($2 AS bigint) AND del_flag = '0') t",
            &[util::opt(&auth.tenant_id), util::opt(plan_bom_id.unwrap_or(0))],
        )
        .await?
        .ok_or_else(|| util::conflict(loc, "prd.plan.bom_invalid"))?;
        if root_bom.get("parent_material_id").and_then(Value::as_i64) != Some(req_material) {
            return Err(util::conflict(loc, "prd.plan.requirement_root_invalid"));
        }
        if plan_total <= 0 {
            return Err(util::conflict(loc, "prd.plan.qty_invalid"));
        }
        validated.push((*rid, req));
    }
    let root_bom = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM bd_bom WHERE tenant_id = $1 AND bom_id = CAST($2 AS bigint) AND del_flag = '0') t",
        &[util::opt(&auth.tenant_id), util::opt(plan_bom_id.unwrap_or(0))],
    )
    .await?
    .ok_or_else(|| util::conflict(loc, "prd.plan.bom_invalid"))?;
    let selected_bom_version = root_bom.get("bom_version").and_then(Value::as_str).unwrap_or("").to_string();
    let mut created = 0i64;
    for (rid, req) in &validated {
        let existing = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM prd_work_order WHERE tenant_id = $1 AND source_type = 'MATERIAL_REQUIREMENT' AND source_id = CAST($2 AS bigint)",
            &[util::opt(&auth.tenant_id), util::opt(*rid)],
        )
        .await?
        .unwrap_or_else(|| "0".to_string());
        if existing != "0" {
            continue;
        }
        if selected_bom_version.trim().is_empty() {
            return Err(util::conflict(loc, "prd.plan.bom_version_missing"));
        }
        if let Some(pv) = plan.get("bom_version").and_then(Value::as_str) {
            if !pv.trim().is_empty() && pv != selected_bom_version {
                return Err(util::conflict(loc, "prd.plan.bom_version_mismatch"));
            }
        }
        let material_id = req.get("material_id").and_then(Value::as_i64).unwrap_or(0);
        let material = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT material_id, material_code, material_name, material_spec, \
                base_uom_id, status, del_flag FROM bd_material WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint)) t",
            &[util::opt(&auth.tenant_id), util::opt(material_id)],
        )
        .await?
        .filter(|m| m.get("status").and_then(Value::as_i64) == Some(1)
            && m.get("del_flag").and_then(Value::as_str) == Some("0")
            && m.get("material_code").and_then(Value::as_str).map(|v| !v.is_empty()).unwrap_or(false)
            && m.get("material_name").and_then(Value::as_str).map(|v| !v.is_empty()).unwrap_or(false))
        .ok_or_else(|| util::conflict(loc, "prd.plan.root_material_invalid"))?;
        let base_uom_id = material.get("base_uom_id").and_then(Value::as_i64).filter(|v| *v > 0)
            .ok_or_else(|| util::conflict(loc, "prd.plan.root_unit_invalid"))?;
        let unit = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT uom_id, uom_name, is_base, primary_id, conversion_rate, \
                status, del_flag, quantity_scale, conversion_version, conversion_verified_at \
             FROM bd_unit_of_measure WHERE tenant_id = $1 AND uom_id = CAST($2 AS bigint)) t",
            &[util::opt(&auth.tenant_id), util::opt(base_uom_id)],
        )
        .await?
        .filter(|u| {
            u.get("status").and_then(Value::as_i64) == Some(1)
                && u.get("del_flag").and_then(Value::as_str) == Some("0")
                && u.get("uom_name").and_then(Value::as_str).map(|v| !v.is_empty()).unwrap_or(false)
                && u.get("is_base").and_then(Value::as_i64) == Some(1)
                && u.get("primary_id").and_then(Value::as_i64) == Some(base_uom_id)
                && u.get("conversion_rate").and_then(|v| util::parse_decimal(v, 6)) == Some(1_000_000)
                && u.get("conversion_version").and_then(Value::as_str).map(|v| !v.trim().is_empty()).unwrap_or(false)
                && u.get("conversion_verified_at").map(|v| !v.is_null()).unwrap_or(false)
        })
        .ok_or_else(|| util::conflict(loc, "prd.plan.root_unit_invalid"))?;
        let scale = unit.get("quantity_scale").and_then(Value::as_i64).unwrap_or(-1);
        if !(0..=4).contains(&scale) {
            return Err(util::conflict(loc, "prd.plan.root_unit_invalid"));
        }
        if decimal_places_micro(plan_total) > scale as usize {
            return Err(util::conflict(loc, "prd.plan.qty_precision_exceeded"));
        }
        let wo_id = util::next_id(conn, "prd_work_order", "wo_id").await?;
        let wo_no = util::next_doc_no(conn, "prd_work_order", "wo_no", &format!("WO{}", today_compact())).await?;
        let plan_name = plan.get("plan_name").and_then(Value::as_str).map(str::to_string);
        util::exec(
            conn,
            "INSERT INTO prd_work_order (wo_id, tenant_id, wo_no, plan_id, plan_name, source_type, source_id, source_no, \
                source_line_id, material_id, material_code, material_name, material_spec, unit_id, unit_name, planned_qty, \
                completed_qty, scrap_qty, bom_id, bom_version, client_id, client_name, customer_product_code, wo_status, \
                plan_start_date, del_flag, create_by, create_time, update_time) \
             VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, 'MATERIAL_REQUIREMENT', CAST($6 AS bigint), $7, \
                CAST($8 AS bigint), CAST($9 AS bigint), $10, $11, $12, CAST($13 AS bigint), $14, CAST($15 AS numeric), \
                0, 0, CAST($16 AS bigint), $17, CAST($18 AS bigint), $19, $20, 'CREATED', now(), '0', CAST($21 AS bigint), now(), now())",
            &[
                util::opt(wo_id), util::opt(&auth.tenant_id), Some(wo_no),
                util::opt(id), plan_name,
                util::opt(*rid), req.get("requirement_no").and_then(Value::as_str).map(str::to_string),
                plan.get("order_line_id").and_then(Value::as_i64).map(|v| v.to_string()),
                util::opt(material_id), material.get("material_code").and_then(Value::as_str).map(str::to_string),
                material.get("material_name").and_then(Value::as_str).map(str::to_string),
                material.get("material_spec").and_then(Value::as_str).map(str::to_string),
                Some(base_uom_id.to_string()), unit.get("uom_name").and_then(Value::as_str).map(str::to_string),
                Some(qty_text(plan_total)), plan_bom_id.map(|v| v.to_string()), Some(selected_bom_version.clone()),
                val_text(Some(&so_client_id)), val_text(Some(&so_client_name)), val_text(Some(&so_customer_product_code)),
                util::opt(auth.user_id),
            ],
        )
        .await?;
        created += 1;
    }
    let total_distinct = req_ids.len() as i64;
    tx.commit().await?;
    if created == 0 {
        return Ok(Json(json!({
            "code": 200,
            "msg": "所选需求均已有工单，请到生产工单列表查看。",
            "data": "0"
        })));
    }
    let existing = total_distinct - created;
    let mut message = format!("已生成 {created} 张工单");
    if existing > 0 {
        message.push_str(&format!("，另有 {existing} 张需求单已有工单"));
    }
    message.push('。');
    Ok(Json(json!({
        "code": 200,
        "msg": message,
        "data": created.to_string()
    })))
}

// ---------------------------------------------------------------------------
// 二、物料需求 PrdMaterialRequirementController（9）：/erp/prd/requirement
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RequirementQuery {
    pub lang: Option<String>,
    #[serde(alias = "pageNum", alias = "page_num")]
    pub page: Option<i64>,
    #[serde(alias = "pageSize", alias = "page_size")]
    pub page_size: Option<i64>,
    pub requirement_no: Option<String>,
    pub plan_id: Option<String>,
    pub plan_no: Option<String>,
    pub bom_id: Option<String>,
    pub status: Option<String>,
    pub planner_id: Option<String>,
    pub planner_name: Option<String>,
    pub dept_id: Option<String>,
    pub dept_name: Option<String>,
    pub bom_id_query: Option<String>,
    pub total_required_quantity: Option<String>,
}

impl RequirementQuery {
    fn paging(&self) -> (i64, i64) {
        (self.page.unwrap_or(1).max(1), self.page_size.unwrap_or(10).clamp(1, 500))
    }
    fn clean(v: &Option<String>) -> Option<String> {
        v.as_ref().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    }
    fn binds(&self, tenant: &str) -> Vec<Option<String>> {
        vec![
            Some(tenant.to_string()),
            Self::clean(&self.requirement_no),
            Self::clean(&self.plan_id),
            Self::clean(&self.plan_no),
            Self::clean(&self.bom_id),
            Self::clean(&self.status),
            Self::clean(&self.planner_id),
            Self::clean(&self.planner_name),
            Self::clean(&self.dept_id),
            Self::clean(&self.dept_name),
        ]
    }
}

const REQUIREMENT_COLS: &str = "requirement_id, requirement_no, plan_id, plan_no, bom_id, requirement_date, \
    total_material_types, total_required_quantity::text AS total_required_quantity, source_type, status, \
    planner_id, planner_name, dept_id, dept_name, confirmed_time, issued_time, closed_time, material_id, \
    material_code, material_name, material_spec, parent_requirement_id, issue_wo_id, remark, create_time";

fn requirement_filter() -> &'static str {
    "del_flag = '0' AND tenant_id = $1 \
     AND (CAST($2 AS text) IS NULL OR requirement_no = $2) \
     AND (CAST($3 AS bigint) IS NULL OR plan_id = CAST($3 AS bigint)) \
     AND (CAST($4 AS text) IS NULL OR plan_no = $4) \
     AND (CAST($5 AS bigint) IS NULL OR bom_id = CAST($5 AS bigint)) \
     AND (CAST($6 AS text) IS NULL OR status = $6) \
     AND (CAST($7 AS bigint) IS NULL OR planner_id = CAST($7 AS bigint)) \
     AND (CAST($8 AS text) IS NULL OR planner_name ILIKE '%' || $8 || '%') \
     AND (CAST($9 AS bigint) IS NULL OR dept_id = CAST($9 AS bigint)) \
     AND (CAST($10 AS text) IS NULL OR dept_name ILIKE '%' || $10 || '%')"
}

async fn requirement_referenced(conn: &mut PgConnection, tenant: &str, id: i64) -> Result<bool, ApiError> {
    let found = util::scalar(
        conn,
        "SELECT h.requirement_id::text FROM prd_material_requirement h \
         WHERE h.tenant_id = $1 AND h.del_flag = '0' AND h.requirement_id = CAST($2 AS bigint) AND ( \
           h.issue_wo_id IS NOT NULL \
           OR EXISTS (SELECT 1 FROM prd_work_order w WHERE w.tenant_id = h.tenant_id \
                AND w.source_type = 'MATERIAL_REQUIREMENT' AND w.source_id = h.requirement_id) \
           OR EXISTS (SELECT 1 FROM prd_material_requirement c WHERE c.tenant_id = h.tenant_id \
                AND c.parent_requirement_id = h.requirement_id) \
           OR EXISTS (SELECT 1 FROM prd_production_plan p WHERE p.tenant_id = h.tenant_id \
                AND p.material_requirement_id = h.requirement_id) \
           OR EXISTS (SELECT 1 FROM prd_material_requirement_detail d \
                WHERE d.tenant_id = h.tenant_id AND d.requirement_id = h.requirement_id AND ( \
                  COALESCE(d.issued_quantity, 0) != 0 OR COALESCE(d.actual_consumed_qty, 0) != 0 \
                  OR EXISTS (SELECT 1 FROM wm_production_issue_line l WHERE l.tenant_id = d.tenant_id \
                       AND l.requirement_detail_id = d.detail_id) \
                  OR EXISTS (SELECT 1 FROM pu_requirement_allocation_ledger l WHERE l.tenant_id = d.tenant_id \
                       AND l.source_type = 'MRP_DETAIL' AND l.detail_id = d.detail_id) \
                  OR EXISTS (SELECT 1 FROM wm_trace_material_reservation r WHERE r.tenant_id = d.tenant_id \
                       AND r.requirement_detail_id = d.detail_id) \
                  OR EXISTS (SELECT 1 FROM prd_work_order_material_supplement s WHERE s.tenant_id = d.tenant_id \
                       AND s.requirement_detail_id = d.detail_id))))",
        &[util::opt(tenant), util::opt(id)],
    )
    .await?;
    Ok(found.is_some())
}

fn structure_block_reason(status: &str, referenced: bool) -> Option<&'static str> {
    if referenced {
        Some("prd.requirement.referenced_locked")
    } else if status != "DRAFT" {
        Some("prd.requirement.status_locked")
    } else {
        None
    }
}

async fn describe_requirement_actions(conn: &mut PgConnection, tenant: &str, rows: &mut [Value]) {
    for row in rows.iter_mut() {
        let rid = row.get("requirement_id").and_then(Value::as_i64).unwrap_or(0);
        let status = row.get("status").and_then(Value::as_str).unwrap_or("").to_string();
        let referenced = requirement_referenced(conn, tenant, rid).await.unwrap_or(true);
        let reason = structure_block_reason(&status, referenced);
        row["structure_editable"] = json!(reason.is_none());
        row["delete_allowed"] = json!(reason.is_none());
        row["structure_block_reason"] = match reason {
            Some(key) => json!(hede_ERP_common::i18n::t(Locale::Zh, key)),
            None => Value::Null,
        };
    }
}

async fn load_requirement(conn: &mut PgConnection, tenant: &str, id: i64, lock: bool, loc: Locale) -> Result<Value, ApiError> {
    let suffix = if lock { " FOR UPDATE" } else { "" };
    util::one(
        conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {REQUIREMENT_COLS} FROM prd_material_requirement \
             WHERE tenant_id = $1 AND requirement_id = CAST($2 AS bigint) AND del_flag = '0'{suffix}) t"
        ),
        &[util::opt(tenant), util::opt(id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "prd.requirement.not_found"))
}

async fn requirement_details(conn: &mut PgConnection, tenant: &str, id: i64) -> Result<Vec<Value>, ApiError> {
    util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT detail_id, requirement_id, material_id, material_code, material_name, \
            material_spec, unit, source_type, bom_quantity::text AS bom_quantity, loss_rate::text AS loss_rate, \
            required_quantity::text AS required_quantity, issued_quantity::text AS issued_quantity, \
            stock_quantity::text AS stock_quantity, shortage_quantity::text AS shortage_quantity, \
            operation_step, workstation_id, workstation_name, lead_time, required_date, status, remark, \
            backflush_flag, actual_consumed_qty::text AS actual_consumed_qty \
         FROM prd_material_requirement_detail WHERE tenant_id = $1 AND requirement_id = CAST($2 AS bigint) AND del_flag = '0' \
         ORDER BY detail_id) t",
        &[util::opt(tenant), util::opt(id)],
    )
    .await
    .map_err(ApiError::from)
}

pub async fn requirement_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RequirementQuery>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:requirement:list"], loc)?;
    let (page, size) = q.paging();
    let mut conn = state.pool.acquire().await?;
    let binds = q.binds(&auth.tenant_id);
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM prd_material_requirement WHERE {}", requirement_filter()),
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
            "SELECT row_to_json(t)::text FROM (SELECT {REQUIREMENT_COLS} FROM prd_material_requirement WHERE {} \
             ORDER BY create_time DESC NULLS LAST, requirement_id DESC LIMIT CAST($11 AS bigint) OFFSET CAST($12 AS bigint)) t",
            requirement_filter()
        ),
        &page_binds,
    )
    .await?;
    describe_requirement_actions(&mut conn, &auth.tenant_id, &mut rows).await;
    Ok(table(rows, total))
}

pub async fn requirement_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RequirementQuery>,
) -> Result<Response, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:requirement:export", "prd:requirement:list"], loc)?;
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {REQUIREMENT_COLS} FROM prd_material_requirement WHERE {} \
             ORDER BY create_time DESC NULLS LAST, requirement_id DESC LIMIT 5000) t",
            requirement_filter()
        ),
        &q.binds(&auth.tenant_id),
    )
    .await?;
    let cols = [
        ("requirement_no", "requirement_no"), ("plan_no", "plan_no"), ("material_code", "material_code"),
        ("material_name", "material_name"), ("total_material_types", "total_material_types"),
        ("total_required_quantity", "total_required_quantity"), ("status", "status"), ("remark", "remark"),
    ];
    xlsx_response(&rows, &cols, "material_requirements", "material-requirements.xlsx").await
}

pub async fn requirement_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RequirementQuery>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:requirement:query", "prd:requirement:list"], loc)?;
    let mut conn = state.pool.acquire().await?;
    let row = util::one(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {REQUIREMENT_COLS} FROM prd_material_requirement \
             WHERE tenant_id = $1 AND requirement_id = CAST($2 AS bigint) AND del_flag = '0') t"
        ),
        &[util::opt(&auth.tenant_id), util::opt(id)],
    )
    .await?;
    match row {
        Some(mut r) => {
            let mut rows = vec![r.clone()];
            describe_requirement_actions(&mut conn, &auth.tenant_id, &mut rows).await;
            r = rows.remove(0);
            let details = requirement_details(&mut conn, &auth.tenant_id, id).await?;
            r["prdMaterialRequirementDetailList"] = json!(details);
            Ok(ok(r))
        }
        None => Ok(ok(Value::Null)),
    }
}

async fn bind_root_material(
    conn: &mut PgConnection,
    tenant: &str,
    map: &mut Map<String, Value>,
    loc: Locale,
) -> Result<i64, ApiError> {
    let bom_id = map.get("bom_id").and_then(|v| val_text(Some(v))).and_then(|v| v.parse::<i64>().ok());
    let mut material_id = map.get("material_id").and_then(|v| val_text(Some(v))).and_then(|v| v.parse::<i64>().ok());
    let mut tenant_owned = tenant.to_string();
    if let Some(bid) = bom_id {
        let bom = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT bom_id, tenant_id, parent_material_id FROM bd_bom \
             WHERE bom_id = CAST($1 AS bigint) AND del_flag = '0') t",
            &[util::opt(bid)],
        )
        .await?
        .filter(|b| b.get("tenant_id").and_then(Value::as_str) == Some(tenant))
        .ok_or_else(|| util::bad(loc, "prd.requirement.bom_invalid"))?;
        let bom_parent = bom.get("parent_material_id").and_then(Value::as_i64).unwrap_or(0);
        if let Some(mid) = material_id {
            if mid != bom_parent {
                return Err(util::bad(loc, "prd.requirement.root_mismatch"));
            }
        }
        material_id = Some(bom_parent);
        tenant_owned = tenant.to_string();
    }
    let Some(mid) = material_id.filter(|v| *v > 0) else {
        return Err(util::bad(loc, "prd.requirement.root_missing"));
    };
    let material = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT material_id, material_code, material_name, material_spec, status, tenant_id \
         FROM bd_material WHERE material_id = CAST($1 AS bigint) AND del_flag = '0') t",
        &[util::opt(mid)],
    )
    .await?
    .filter(|m| m.get("status").and_then(Value::as_i64) == Some(1)
        && m.get("tenant_id").and_then(Value::as_str) == Some(tenant_owned.as_str()))
    .ok_or_else(|| util::bad(loc, "prd.requirement.root_missing"))?;
    map.insert("material_id".into(), json!(mid));
    map.insert("material_code".into(), material.get("material_code").cloned().unwrap_or(Value::Null));
    map.insert("material_name".into(), material.get("material_name").cloned().unwrap_or(Value::Null));
    map.insert("material_spec".into(), material.get("material_spec").cloned().unwrap_or(Value::Null));
    Ok(mid)
}

async fn insert_new_detail(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    requirement_id: i64,
    detail: &Value,
) -> Result<i64, ApiError> {
    let detail_id = util::next_id(conn, "prd_material_requirement_detail", "detail_id").await?;
    let mut map = normalize_map(detail);
    map.remove("detail_id");
    map.insert("detail_id".into(), json!(detail_id));
    map.insert("tenant_id".into(), json!(tenant));
    map.insert("requirement_id".into(), json!(requirement_id));
    map.insert("del_flag".into(), json!("0"));
    map.insert("issued_quantity".into(), json!("0"));
    map.insert("actual_consumed_qty".into(), json!("0"));
    map.insert("create_by".into(), json!(user_id));
    map.insert("create_time".into(), json!(chrono::Utc::now().to_rfc3339()));
    let cols_rows = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT column_name FROM information_schema.columns \
         WHERE table_schema='public' AND table_name='prd_material_requirement_detail' ORDER BY ordinal_position) t",
        &[],
    )
    .await?;
    let cols: Vec<String> = cols_rows
        .iter()
        .filter_map(|r| r.get("column_name").and_then(Value::as_str).map(str::to_string))
        .collect();
    map.retain(|k, _| cols.contains(k));
    insert_json_row(conn, "prd_material_requirement_detail", map).await?;
    Ok(detail_id)
}

pub async fn requirement_add(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RequirementQuery>,
    raw: Bytes,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:requirement:add"], loc)?;
    let body = parse_optional_json(&raw);
    if let Some(status) = body_text(&body, "status", "status") {
        if status != "DRAFT" {
            return Err(util::bad(loc, "prd.requirement.draft_only"));
        }
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let mut map = normalize_map(&body);
    if let Some(plan_id) = body_int(&body, "planId", "plan_id").filter(|v| *v > 0) {
        let plan = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT plan_id, plan_no, status FROM prd_production_plan \
             WHERE tenant_id = $1 AND plan_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
            &[util::opt(&auth.tenant_id), util::opt(plan_id)],
        )
        .await?
        .filter(|p| !matches!(p.get("status").and_then(Value::as_str), Some("CLOSED") | Some("CANCELLED")))
        .ok_or_else(|| util::bad(loc, "prd.requirement.plan_invalid"))?;
        map.insert("plan_id".into(), json!(plan_id));
        map.insert("plan_no".into(), plan.get("plan_no").cloned().unwrap_or(Value::Null));
    }
    let _ = bind_root_material(conn, &auth.tenant_id, &mut map, loc).await?;
    let req_id = util::next_id(conn, "prd_material_requirement", "requirement_id").await?;
    let req_no = body_text(&body, "requirementNo", "requirement_no").filter(|v| !v.is_empty())
        .unwrap_or_else(|| String::new());
    let req_no = if req_no.is_empty() {
        util::next_doc_no(conn, "prd_material_requirement", "requirement_no", &format!("REQ{}", today_compact())).await?
    } else {
        req_no
    };
    map.insert("requirement_id".into(), json!(req_id));
    map.insert("requirement_no".into(), json!(req_no));
    map.insert("status".into(), json!("DRAFT"));
    map.insert("tenant_id".into(), json!(auth.tenant_id));
    map.insert("del_flag".into(), json!("0"));
    map.insert("create_by".into(), json!(auth.user_id));
    map.insert("create_time".into(), json!(chrono::Utc::now().to_rfc3339()));
    // 明细列表不进主表 JSON
    for key in ["prd_material_requirement_detail_list", "details"] {
        map.remove(key);
    }
    insert_json_row(conn, "prd_material_requirement", map).await?;
    if let Some(details) = body.get("prdMaterialRequirementDetailList")
        .or_else(|| body.get("prd_material_requirement_detail_list"))
        .or_else(|| body.get("details"))
        .and_then(Value::as_array)
    {
        for detail in details {
            if !detail.is_object() {
                continue;
            }
            if detail.get("detailId").map(|v| !v.is_null()).unwrap_or(false)
                || detail.get("detail_id").map(|v| !v.is_null()).unwrap_or(false)
            {
                return Err(util::bad(loc, "prd.requirement.detail_id_forbidden"));
            }
            insert_new_detail(conn, &auth.tenant_id, auth.user_id, req_id, detail).await?;
        }
    }
    tx.commit().await?;
    Ok(ok(json!({"requirement_id": req_id})))
}

fn detail_usage_changed(requested: &Value, stored: &Value) -> bool {
    let text_keys = [
        ("materialCode", "material_code"),
        ("materialName", "material_name"),
        ("materialSpec", "material_spec"),
        ("unit", "unit"),
        ("workstationName", "workstation_name"),
        ("sourceType", "source_type"),
    ];
    for (camel, snake) in text_keys {
        if let Some(v) = body_text(requested, camel, snake) {
            if Some(v.as_str()) != stored.get(snake).and_then(Value::as_str) {
                return true;
            }
        }
    }
    let num_keys = [
        ("materialId", "material_id"),
        ("bomQuantity", "bom_quantity"),
        ("lossRate", "loss_rate"),
        ("requiredQuantity", "required_quantity"),
        ("stockQuantity", "stock_quantity"),
        ("shortageQuantity", "shortage_quantity"),
        ("operationStep", "operation_step"),
        ("workstationId", "workstation_id"),
        ("leadTime", "lead_time"),
        ("status", "status"),
        ("backflushFlag", "backflush_flag"),
    ];
    for (camel, snake) in num_keys {
        if let Some(v) = body_dec(requested, camel, snake) {
            if Some(v) != dec_of(stored, snake).into() {
                return true;
            }
        }
    }
    // 需求日期也属于用量口径；同为可解析时间时按瞬间比较，否则按文本比较。
    if let Some(wanted) = body_text(requested, "requiredDate", "required_date") {
        let stored_raw = stored.get("required_date").and_then(Value::as_str).unwrap_or("");
        let same_instant = match (
            chrono::DateTime::parse_from_rfc3339(wanted.as_str()),
            chrono::DateTime::parse_from_rfc3339(stored_raw),
        ) {
            (Ok(a), Ok(b)) => a == b,
            _ => wanted == stored_raw,
        };
        if !same_instant {
            return true;
        }
    }
    false
}

pub async fn requirement_edit(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RequirementQuery>,
    raw: Bytes,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:requirement:edit"], loc)?;
    let body = parse_optional_json(&raw);
    let id = body_int(&body, "requirementId", "requirement_id").filter(|v| *v > 0)
        .ok_or_else(|| util::not_found(loc, "prd.requirement.not_found"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let existing_details = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM prd_material_requirement_detail \
           WHERE tenant_id = $1 AND requirement_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY detail_id FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(id)],
    )
    .await?;
    let stored = load_requirement(conn, &auth.tenant_id, id, true, loc).await?;
    let referenced = requirement_referenced(conn, &auth.tenant_id, id).await?;
    let status = stored.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    let block = structure_block_reason(&status, referenced);
    let mut patch = normalize_map(&body);
    mark_structure_conflict(&stored, &body, block, loc)?;
    if block.is_none() {
        if body_int(&body, "planId", "plan_id").map(|v| Some(v) != stored.get("plan_id").and_then(Value::as_i64)).unwrap_or(false)
            || body_text(&body, "planNo", "plan_no").map(|v| Some(v.as_str()) != stored.get("plan_no").and_then(Value::as_str)).unwrap_or(false)
        {
            return Err(util::conflict(loc, "prd.requirement.plan_locked"));
        }
        if body.get("bomId").is_some() || body.get("bom_id").is_some()
            || body.get("materialId").is_some() || body.get("material_id").is_some()
        {
            let _ = bind_root_material(conn, &auth.tenant_id, &mut patch, loc).await?;
        }
        patch.insert("status".into(), stored.get("status").cloned().unwrap_or(Value::Null));
        patch.insert("requirement_no".into(), stored.get("requirement_no").cloned().unwrap_or(Value::Null));
        patch.insert("parent_requirement_id".into(), stored.get("parent_requirement_id").cloned().unwrap_or(Value::Null));
        patch.insert("confirmed_time".into(), stored.get("confirmed_time").cloned().unwrap_or(Value::Null));
        patch.insert("issued_time".into(), stored.get("issued_time").cloned().unwrap_or(Value::Null));
        patch.insert("closed_time".into(), stored.get("closed_time").cloned().unwrap_or(Value::Null));
    } else {
        patch = Map::new();
        if let Some(remark) = body.get("remark") {
            if !remark.is_null() {
                patch.insert("remark".into(), remark.clone());
            }
        }
    }
    patch.insert("update_by".into(), json!(auth.user_id));
    patch.insert("update_time".into(), json!(chrono::Utc::now().to_rfc3339()));
    for key in ["prd_material_requirement_detail_list", "details"] {
        patch.remove(key);
    }
    update_json_row(conn, "prd_material_requirement", "requirement_id", id, &auth.tenant_id, &patch,
        &["requirement_id", "tenant_id", "del_flag", "create_by", "create_time"]).await?;
    save_requirement_details(conn, &auth.tenant_id, auth.user_id, id, &stored, &existing_details, &body, block, loc).await?;
    tx.commit().await?;
    Ok(ok(Value::Null))
}

fn mark_structure_conflict(stored: &Value, body: &Value, block: Option<&str>, loc: Locale) -> Result<(), ApiError> {
    let Some(reason) = block else { return Ok(()) };
    let text_locked = |camel: &str, snake: &str, col: &str| -> bool {
        match body_text(body, camel, snake) {
            Some(v) => Some(v.as_str()) != stored.get(col).and_then(Value::as_str),
            None => false,
        }
    };
    let changed = text_locked("planNo", "plan_no", "plan_no")
        || text_locked("sourceType", "source_type", "source_type")
        || text_locked("status", "status", "status")
        || body_int(body, "planId", "plan_id").map(|v| Some(v) != stored.get("plan_id").and_then(Value::as_i64)).unwrap_or(false)
        || body_int(body, "bomId", "bom_id").map(|v| Some(v) != stored.get("bom_id").and_then(Value::as_i64)).unwrap_or(false)
        || body_int(body, "materialId", "material_id").map(|v| Some(v) != stored.get("material_id").and_then(Value::as_i64)).unwrap_or(false)
        || body_dec(body, "totalMaterialTypes", "total_material_types").map(|v| v != dec_of(stored, "total_material_types")).unwrap_or(false)
        || body_dec(body, "totalRequiredQuantity", "total_required_quantity").map(|v| v != dec_of(stored, "total_required_quantity")).unwrap_or(false);
    if changed {
        return Err(util::conflict_msg(loc, reason, num_text(stored.get("requirement_no")).as_str()));
    }
    Ok(())
}

async fn save_requirement_details(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    requirement_id: i64,
    head: &Value,
    existing: &[Value],
    body: &Value,
    block: Option<&str>,
    loc: Locale,
) -> Result<(), ApiError> {
    let Some(requested) = body
        .get("prdMaterialRequirementDetailList")
        .or_else(|| body.get("prd_material_requirement_detail_list"))
        .or_else(|| body.get("details"))
        .and_then(Value::as_array)
        .cloned()
    else {
        return Ok(());
    };
    let mut by_id: HashMap<i64, &Value> = HashMap::new();
    for row in existing {
        if let Some(did) = row.get("detail_id").and_then(Value::as_i64) {
            by_id.insert(did, row);
        }
    }
    let mut kept: HashSet<i64> = HashSet::new();
    let mut inserts: Vec<&Value> = Vec::new();
    for row in &requested {
        if !row.is_object() {
            return Err(util::bad(loc, "prd.requirement.detail_invalid"));
        }
        let detail_id = body_int(row, "detailId", "detail_id");
        match detail_id {
            None => {
                if let Some(reason) = block {
                    return Err(util::conflict_msg(loc, reason, num_text(head.get("requirement_no")).as_str()));
                }
                inserts.push(row);
            }
            Some(did) => {
                let Some(stored) = by_id.get(&did) else {
                    return Err(util::conflict(loc, "prd.requirement.detail_changed"));
                };
                if !kept.insert(did) {
                    return Err(util::bad(loc, "prd.requirement.detail_duplicate"));
                }
                let usage_changed = detail_usage_changed(row, stored);
                let remark_changed = body_text(row, "remark", "remark")
                    .map(|v| Some(v.as_str()) != stored.get("remark").and_then(Value::as_str))
                    .unwrap_or(false);
                if block.is_some() && usage_changed {
                    return Err(util::conflict_msg(loc, block.unwrap(), num_text(head.get("requirement_no")).as_str()));
                }
                if usage_changed || remark_changed {
                    let mut patch = if usage_changed {
                        let mut m = normalize_map(row);
                        m.remove("detail_id");
                        m.remove("detailId");
                        m.remove("requirement_id");
                        m.remove("issued_quantity");
                        m.remove("actual_consumed_qty");
                        m
                    } else {
                        let mut m = Map::new();
                        m.insert("remark".into(), body_text(row, "remark", "remark").map(|v| json!(v)).unwrap_or(Value::Null));
                        m
                    };
                    patch.insert("update_by".into(), json!(user_id));
                    patch.insert("update_time".into(), json!(chrono::Utc::now().to_rfc3339()));
                    update_json_row(conn, "prd_material_requirement_detail", "detail_id", did, tenant, &patch,
                        &["detail_id", "tenant_id", "del_flag", "create_by", "create_time", "requirement_id"]).await?;
                }
            }
        }
    }
    let removed: Vec<i64> = by_id.keys().filter(|id| !kept.contains(id)).cloned().collect();
    if block.is_some() && !removed.is_empty() {
        return Err(util::conflict_msg(loc, block.unwrap(), num_text(head.get("requirement_no")).as_str()));
    }
    for did in removed {
        util::exec(
            conn,
            "UPDATE prd_material_requirement_detail SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() \
             WHERE tenant_id = $1 AND detail_id = CAST($2 AS bigint) AND del_flag = '0'",
            &[util::opt(tenant), util::opt(did), util::opt(user_id)],
        )
        .await?;
    }
    for row in inserts {
        insert_new_detail(conn, tenant, user_id, requirement_id, row).await?;
    }
    Ok(())
}

pub async fn requirement_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RequirementQuery>,
    Path(ids): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:requirement:remove"], loc)?;
    let requested = parse_ids(&ids, loc, "prd.requirement.not_found")?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    for id in &requested {
        let _ = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT detail_id FROM prd_material_requirement_detail \
             WHERE tenant_id = $1 AND requirement_id = CAST($2 AS bigint) ORDER BY detail_id FOR UPDATE) t",
            &[util::opt(&auth.tenant_id), util::opt(*id)],
        )
        .await?;
        let head = load_requirement(conn, &auth.tenant_id, *id, true, loc).await?;
        let referenced = requirement_referenced(conn, &auth.tenant_id, *id).await?;
        let status = head.get("status").and_then(Value::as_str).unwrap_or("");
        if let Some(reason) = structure_block_reason(status, referenced) {
            return Err(util::conflict_msg(loc, reason, num_text(head.get("requirement_no")).as_str()));
        }
    }
    for id in &requested {
        util::exec(
            conn,
            "UPDATE prd_material_requirement_detail SET del_flag = '1', update_time = now() \
             WHERE tenant_id = $1 AND requirement_id = CAST($2 AS bigint) AND del_flag = '0'",
            &[util::opt(&auth.tenant_id), util::opt(*id)],
        )
        .await?;
        let affected = util::exec(
            conn,
            "UPDATE prd_material_requirement SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() \
             WHERE tenant_id = $1 AND requirement_id = CAST($2 AS bigint) AND del_flag = '0'",
            &[util::opt(&auth.tenant_id), util::opt(*id), util::opt(auth.user_id)],
        )
        .await?;
        if affected != 1 {
            return Err(util::conflict(loc, "prd.requirement.status_changed"));
        }
    }
    tx.commit().await?;
    Ok(ok(json!({"deleted": requested.len()})))
}

pub async fn requirement_list_details_by_plan_no(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RequirementQuery>,
    Path(plan_no): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:requirement:list"], loc)?;
    let mut conn = state.pool.acquire().await?;
    let mut rows = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {REQUIREMENT_COLS} FROM prd_material_requirement \
             WHERE tenant_id = $1 AND plan_no = $2 AND del_flag = '0' ORDER BY bom_id NULLS LAST, requirement_id) t"
        ),
        &[util::opt(&auth.tenant_id), Some(plan_no)],
    )
    .await?;
    for row in rows.iter_mut() {
        let rid = row.get("requirement_id").and_then(Value::as_i64).unwrap_or(0);
        let details = requirement_details(&mut conn, &auth.tenant_id, rid).await?;
        row["prdMaterialRequirementDetailList"] = json!(details);
    }
    Ok(ok(json!(rows)))
}

pub async fn requirement_tree_by_plan_no(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RequirementQuery>,
    Path(plan_no): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:requirement:list"], loc)?;
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {REQUIREMENT_COLS} FROM prd_material_requirement \
             WHERE tenant_id = $1 AND plan_no = $2 AND del_flag = '0' ORDER BY bom_id NULLS LAST, requirement_id) t"
        ),
        &[util::opt(&auth.tenant_id), Some(plan_no)],
    )
    .await?;
    let mut nodes: HashMap<i64, Value> = HashMap::new();
    let mut order: Vec<i64> = Vec::new();
    for mut row in rows {
        let rid = row.get("requirement_id").and_then(Value::as_i64).unwrap_or(0);
        let details = requirement_details(&mut conn, &auth.tenant_id, rid).await?;
        row["prdMaterialRequirementDetailList"] = json!(details);
        row["children"] = json!([]);
        nodes.insert(rid, row);
        order.push(rid);
    }
    let mut child_map: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut roots: Vec<i64> = Vec::new();
    for rid in &order {
        let parent = nodes.get(rid).and_then(|n| n.get("parent_requirement_id")).and_then(Value::as_i64);
        match parent {
            Some(pid) => {
                if nodes.contains_key(&pid) && pid != *rid {
                    child_map.entry(pid).or_default().push(*rid);
                }
            }
            None => roots.push(*rid),
        }
    }
    fn build(id: i64, nodes: &HashMap<i64, Value>, child_map: &HashMap<i64, Vec<i64>>) -> Value {
        let mut node = nodes.get(&id).cloned().unwrap_or_else(|| json!({}));
        let children: Vec<Value> = child_map.get(&id).map(|ids| ids.iter().map(|c| build(*c, nodes, child_map)).collect()).unwrap_or_default();
        node["children"] = json!(children);
        node
    }
    let tree: Vec<Value> = roots.iter().map(|r| build(*r, &nodes, &child_map)).collect();
    Ok(ok(json!(tree)))
}

pub async fn requirement_import_bom_details(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<RequirementQuery>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:requirement:query", "prd:requirement:list"], loc)?;
    let Some(bom_id) = q.bom_id.as_deref().and_then(|v| v.trim().parse::<i64>().ok()) else {
        return Err(util::bad(loc, "prd.requirement.bom_invalid"));
    };
    let total_required = q.total_required_quantity.as_deref()
        .and_then(|v| util::parse_scaled(v.trim(), 6))
        .filter(|v| *v > 0)
        .ok_or_else(|| util::bad(loc, "prd.requirement.qty_invalid"))?;
    let mut conn = state.pool.acquire().await?;
    let bom = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT bom_id, source_type FROM bd_bom \
         WHERE tenant_id = $1 AND bom_id = CAST($2 AS bigint) AND del_flag = '0') t",
        &[util::opt(&auth.tenant_id), util::opt(bom_id)],
    )
    .await?;
    let bom_source = bom
        .as_ref()
        .and_then(|b| b.get("source_type").and_then(Value::as_str))
        .map(str::to_string)
        .unwrap_or_default();
    let details = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT d.child_material_id, d.quantity_per_parent::text AS quantity_per_parent, \
            COALESCE(d.loss_rate, 0)::text AS loss_rate, d.operation_step, d.lead_time, \
            m.material_code, m.material_name, m.material_spec, m.base_uom_id, m.source_type AS material_source_type, \
            COALESCE(m.is_phantom, 0) AS is_phantom, COALESCE(m.safety_stock, 0)::text AS safety_stock \
         FROM bd_bom_detail d LEFT JOIN bd_material m ON m.tenant_id = d.tenant_id AND m.material_id = d.child_material_id AND m.del_flag = '0' \
         WHERE d.tenant_id = $1 AND d.bom_id = CAST($2 AS bigint) AND d.del_flag = '0' \
         ORDER BY d.sort_order NULLS LAST, d.detail_id) t",
        &[util::opt(&auth.tenant_id), util::opt(bom_id)],
    )
    .await?;
    let mut result: Vec<Value> = Vec::new();
    for d in &details {
        let phantom = d.get("is_phantom").and_then(Value::as_i64).unwrap_or(0) == 1;
        if phantom {
            continue;
        }
        let child_id = d.get("child_material_id").and_then(Value::as_i64).unwrap_or(0);
        let qty_per = dec_of(d, "quantity_per_parent");
        let loss_rate = dec_of(d, "loss_rate");
        let required = child_required_qty(total_required, qty_per, loss_rate);
        let safety = dec_of(d, "safety_stock");
        let (stock, shortage) = net_shortage(&mut conn, &auth.tenant_id, child_id, required, safety).await?;
        let source = d.get("material_source_type").and_then(Value::as_str)
            .map(str::to_string).unwrap_or_else(|| bom_source.clone());
        let lead = d.get("lead_time").and_then(Value::as_i64);
        let required_date = shift_required_date(None, lead);
        let unit = d.get("base_uom_id").and_then(Value::as_i64).filter(|v| *v > 0).map(|v| v.to_string());
        result.push(json!({
            "material_id": child_id,
            "material_code": d.get("material_code"),
            "material_name": d.get("material_name"),
            "material_spec": d.get("material_spec"),
            "unit": unit,
            "bom_quantity": qty_text(qty_per),
            "loss_rate": qty_text(loss_rate),
            "required_quantity": qty_text(required),
            "issued_quantity": "0",
            "stock_quantity": qty_text(stock),
            "shortage_quantity": qty_text(shortage),
            "operation_step": d.get("operation_step"),
            "lead_time": d.get("lead_time"),
            "required_date": required_date,
            "status": 1,
            "source_type": source,
            "backflush_flag": 0,
        }));
    }
    Ok(ok(json!(result)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bom_explosion_matches_java_rules() {
        assert_eq!(child_required_qty(5_000_000, 1_500_000, 0), 7_500_000);
        assert_eq!(child_required_qty(5_000_000, 1_500_000, 10_000_000), 9_000_000);
        assert_eq!(child_required_qty(5_000_000, 3_000_000, 2_000_000), 16_000_000);
        assert_eq!(child_required_qty(1_000_000, 1_000_000, 100_000_000), 2_000_000);
    }

    #[test]
    fn plan_quantity_precision_matches_unit_scale() {
        assert_eq!(decimal_places_micro(5_000_000), 0);
        assert_eq!(decimal_places_micro(5_500_000), 1);
        assert_eq!(decimal_places_micro(5_250_000), 2);
        assert_eq!(decimal_places_micro(5_000_100), 4);
    }

    #[test]
    fn required_date_shifts_by_lead_hours() {
        assert_eq!(
            shift_required_date(Some("2026-12-30T10:00:00+08:00"), Some(8)).as_deref(),
            Some("2026-12-29T18:00:00+00:00")
        );
        assert_eq!(
            shift_required_date(Some("2026-12-30T10:00:00+08:00"), Some(0)).as_deref(),
            Some("2026-12-30T02:00:00+00:00")
        );
        assert_eq!(
            shift_required_date(Some("2026-12-30T10:00:00+08:00"), Some(-2)).as_deref(),
            Some("2026-12-30T02:00:00+00:00")
        );
    }
}
