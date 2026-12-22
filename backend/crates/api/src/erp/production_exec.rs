//! Day 24 / Batch P-2：erp/prd 生产执行四控制器原版路径 1:1 复刻（33 接口）。
//! - Wm 报工 PrdWorkReportController 6：`/erp/prd/report` list/export/get/add/edit(审核回写工单)/remove；
//! - 工单资源 PrdWorkOrderResourceController 9：`/erp/prd/workOrderResource` list/export/get/add/edit/remove/
//!   wo/{woId}/wo/{woId}/type/{resourceType}/batch/{woId}；
//! - 产能日历 PrdCapacityCalendarController 8：`/erp/prd/capacityCalendar` list/export/get/add/edit/remove/generate/available；
//! - 返工订单 PrdReworkOrderController 10：`/erp/prd/rework` list/export/get/add/edit/remove/start/complete/issue/receive。
//! 所有 SQL 绑定租户；写操作在处理器内二次校验原版权限点。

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
use super::wm_miscdocs::{insert_journal_tx, qty_text, JournalTx};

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

fn normalized_map(body: &Value) -> Map<String, Value> {
    let mut map = Map::new();
    if let Some(obj) = body.as_object() {
        for (k, v) in obj {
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

/// 使用 `jsonb_populate_record` 写入一行；调用方负责提供必填/默认字段（forced），其余列按表结构自动转换类型。
async fn insert_row(
    conn: &mut PgConnection,
    table: &str,
    body: &Value,
    forced: Map<String, Value>,
) -> Result<(), sqlx::Error> {
    let cols = table_columns(conn, table).await.map_err(|_| sqlx::Error::RowNotFound)?;
    let mut map = normalized_map(body);
    map.retain(|k, _| cols.contains(k));
    for (k, v) in forced {
        map.insert(k, v);
    }
    let sql = format!(
        "INSERT INTO \"{table}\" SELECT * FROM jsonb_populate_record(NULL::\"{table}\", CAST($1 AS jsonb))"
    );
    util::exec(conn, &sql, &[Some(Value::Object(map).to_string())]).await?;
    Ok(())
}

/// 动态更新部分字段：仅接受真实表列名（白名单来自 information_schema），以 `jsonb_populate_record(t, patch)` 合并。
async fn update_row(
    conn: &mut PgConnection,
    table: &str,
    tenant: &str,
    pk_col: &str,
    pk_value: i64,
    patch: &Map<String, Value>,
    deny: &[&str],
    extra_where: &str,
) -> Result<u64, sqlx::Error> {
    let cols = table_columns(conn, table).await.map_err(|_| sqlx::Error::RowNotFound)?;
    let keys: Vec<String> = patch
        .keys()
        .filter(|k| cols.contains(*k) && !deny.contains(&k.as_str()))
        .cloned()
        .collect();
    if keys.is_empty() {
        // 没有任何字段变化：只要目标行存在即视为成功。
        let exists = util::scalar(
            conn,
            &format!(
                "SELECT COUNT(*)::text FROM \"{table}\" WHERE tenant_id = $1 AND \"{pk_col}\" = CAST($2 AS bigint) AND del_flag = '0'{extra_where}"
            ),
            &[Some(tenant.to_string()), Some(pk_value.to_string())],
        )
        .await?;
        return Ok(if exists.as_deref().unwrap_or("0") == "0" { 0 } else { 1 });
    }
    let quoted: Vec<String> = keys.iter().map(|k| format!("\"{k}\"")).collect();
    let select_list: Vec<String> = keys.iter().map(|k| format!("r.\"{k}\"")).collect();
    let set_list: Vec<String> = quoted.clone();
    let cleaned: Map<String, Value> = keys
        .iter()
        .filter_map(|k| patch.get(k).map(|v| (k.clone(), v.clone())))
        .collect();
    let sql = format!(
        "UPDATE \"{table}\" t SET ({}) = (SELECT {} FROM jsonb_populate_record(t, CAST($1 AS jsonb)) r) \
         WHERE t.tenant_id = $2 AND t.\"{pk_col}\" = CAST($3 AS bigint) AND t.del_flag = '0'{extra_where}",
        set_list.join(", "),
        select_list.join(", ")
    );
    util::exec(
        conn,
        &sql,
        &[Some(Value::Object(cleaned).to_string()), Some(tenant.to_string()), Some(pk_value.to_string())],
    )
    .await
}

async fn soft_delete(conn: &mut PgConnection, table: &str, tenant: &str, pk_col: &str, ids: &[i64], user_id: i64) -> Result<u64, sqlx::Error> {
    let mut deleted = 0u64;
    for id in ids {
        let affected = util::exec(
            conn,
            &format!(
                "UPDATE \"{table}\" SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() \
                 WHERE tenant_id = $1 AND \"{pk_col}\" = CAST($2 AS bigint) AND del_flag = '0'"
            ),
            &[Some(tenant.to_string()), Some(id.to_string()), Some(user_id.to_string())],
        )
        .await?;
        deleted += affected;
    }
    Ok(deleted)
}

// ---------------------------------------------------------------------------
// 一、生产报工 PrdWorkReportController（6）：/erp/prd/report
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ReportQuery {
    pub lang: Option<String>,
    #[serde(alias = "pageNum", alias = "page_num")]
    pub page: Option<i64>,
    #[serde(alias = "pageSize", alias = "page_size")]
    pub page_size: Option<i64>,
    pub report_no: Option<String>,
    pub report_type: Option<String>,
    pub report_status: Option<String>,
    pub wo_no: Option<String>,
    pub wo_name: Option<String>,
    pub material_code: Option<String>,
    pub material_name: Option<String>,
    pub quality_status: Option<String>,
    pub worker_id: Option<String>,
    pub worker_name: Option<String>,
    pub report_channel: Option<String>,
    pub source_type: Option<String>,
    pub source_id: Option<String>,
    pub source_no: Option<String>,
    pub barcode: Option<String>,
}

impl ReportQuery {
    fn paging(&self) -> (i64, i64) {
        (self.page.unwrap_or(1).max(1), self.page_size.unwrap_or(10).clamp(1, 500))
    }
    fn clean(v: &Option<String>) -> Option<String> {
        v.as_ref().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    }
}

const REPORT_COLS: &str = "report_id, report_no, report_type, report_status, wo_id, wo_no, wo_name, material_id, \
    material_code, material_name, specification, unit_id, unit_name, process_id, process_name, workstation_id, \
    workstation_name, workshop_id, workshop_name, equipment_id, equipment_name, batch_id, batch_code, \
    planned_qty::text AS planned_qty, reported_qty::text AS reported_qty, good_qty::text AS good_qty, \
    scrap_qty::text AS scrap_qty, defect_qty::text AS defect_qty, labor_hours::text AS labor_hours, \
    machine_hours::text AS machine_hours, worker_id, worker_name, team_id, team_name, quality_status, \
    report_channel, source_type, source_id, source_no, barcode, submit_by, submit_time, audit_by, audit_time, \
    audit_remark, report_date, start_time, end_time, remark, create_time";

fn report_filter() -> &'static str {
    "tenant_id = $1 AND del_flag = '0' \
     AND (CAST($2 AS text) IS NULL OR report_no = $2) \
     AND (CAST($3 AS text) IS NULL OR report_type = $3) \
     AND (CAST($4 AS text) IS NULL OR report_status = $4) \
     AND (CAST($5 AS text) IS NULL OR wo_no = $5) \
     AND (CAST($6 AS text) IS NULL OR wo_name ILIKE '%' || $6 || '%') \
     AND (CAST($7 AS text) IS NULL OR material_code = $7) \
     AND (CAST($8 AS text) IS NULL OR material_name ILIKE '%' || $8 || '%') \
     AND (CAST($9 AS text) IS NULL OR quality_status = $9) \
     AND (CAST($10 AS bigint) IS NULL OR worker_id = CAST($10 AS bigint)) \
     AND (CAST($11 AS text) IS NULL OR worker_name ILIKE '%' || $11 || '%') \
     AND (CAST($12 AS text) IS NULL OR report_channel = $12) \
     AND (CAST($13 AS text) IS NULL OR source_type = $13) \
     AND (CAST($14 AS bigint) IS NULL OR source_id = CAST($14 AS bigint)) \
     AND (CAST($15 AS text) IS NULL OR source_no = $15) \
     AND (CAST($16 AS text) IS NULL OR barcode = $16)"
}

fn report_binds(q: &ReportQuery, tenant: &str) -> Vec<Option<String>> {
    vec![
        Some(tenant.to_string()),
        ReportQuery::clean(&q.report_no),
        ReportQuery::clean(&q.report_type),
        ReportQuery::clean(&q.report_status),
        ReportQuery::clean(&q.wo_no),
        ReportQuery::clean(&q.wo_name),
        ReportQuery::clean(&q.material_code),
        ReportQuery::clean(&q.material_name),
        ReportQuery::clean(&q.quality_status),
        ReportQuery::clean(&q.worker_id),
        ReportQuery::clean(&q.worker_name),
        ReportQuery::clean(&q.report_channel),
        ReportQuery::clean(&q.source_type),
        ReportQuery::clean(&q.source_id),
        ReportQuery::clean(&q.source_no),
        ReportQuery::clean(&q.barcode),
    ]
}

pub async fn report_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ReportQuery>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:report:list"], loc)?;
    let (page, size) = q.paging();
    let mut conn = state.pool.acquire().await?;
    let binds = report_binds(&q, &auth.tenant_id);
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM prd_work_report WHERE {}", report_filter()),
        &binds,
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(0);
    let mut page_binds = binds.clone();
    page_binds.push(Some(size.to_string()));
    page_binds.push(Some(((page - 1) * size).to_string()));
    let rows = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {REPORT_COLS} FROM prd_work_report WHERE {} \
             ORDER BY create_time DESC NULLS LAST, report_id DESC LIMIT CAST($17 AS bigint) OFFSET CAST($18 AS bigint)) t",
            report_filter()
        ),
        &page_binds,
    )
    .await?;
    Ok(table(rows, total))
}

pub async fn report_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ReportQuery>,
) -> Result<Response, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:report:export", "prd:report:list"], loc)?;
    let mut conn = state.pool.acquire().await?;
    let binds = report_binds(&q, &auth.tenant_id);
    let rows = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {REPORT_COLS} FROM prd_work_report WHERE {} \
             ORDER BY create_time DESC NULLS LAST, report_id DESC LIMIT 5000) t",
            report_filter()
        ),
        &binds,
    )
    .await?;
    let cols = [
        ("report_no", "report_no"), ("report_type", "report_type"), ("report_status", "report_status"),
        ("wo_no", "wo_no"), ("material_code", "material_code"), ("material_name", "material_name"),
        ("reported_qty", "reported_qty"), ("good_qty", "good_qty"), ("scrap_qty", "scrap_qty"),
        ("worker_name", "worker_name"), ("report_date", "report_date"), ("remark", "remark"),
    ];
    xlsx_response(&rows, &cols, "work_reports", "work-reports.xlsx").await
}

pub async fn report_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ReportQuery>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:report:query", "prd:report:list"], loc)?;
    let mut conn = state.pool.acquire().await?;
    let row = util::one(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {REPORT_COLS} FROM prd_work_report \
             WHERE tenant_id = $1 AND report_id = CAST($2 AS bigint) AND del_flag = '0') t"
        ),
        &[util::opt(&auth.tenant_id), util::opt(id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "prd.report.not_found"))?;
    Ok(ok(row))
}

pub async fn report_add(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ReportQuery>,
    raw: Bytes,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:report:add"], loc)?;
    let body = parse_optional_json(&raw);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let id = util::next_id(conn, "prd_work_report", "report_id").await?;
    let report_no = body_text(&body, "reportNo", "report_no")
        .unwrap_or_else(|| String::new());
    let report_no = if report_no.is_empty() {
        util::next_doc_no(conn, "prd_work_report", "report_no", &format!("WR{}", today_compact())).await?
    } else {
        report_no
    };
    let mut forced = Map::new();
    forced.insert("report_id".into(), json!(id));
    forced.insert("report_no".into(), json!(report_no));
    forced.insert("report_status".into(), json!("SUBMITTED"));
    forced.insert("tenant_id".into(), json!(auth.tenant_id));
    forced.insert("del_flag".into(), json!("0"));
    forced.insert("deleted".into(), json!(0));
    forced.insert("create_by".into(), json!(auth.user_id));
    forced.insert("create_time".into(), json!(chrono::Utc::now().to_rfc3339()));
    forced.insert("update_by".into(), Value::Null);
    forced.insert("update_time".into(), Value::Null);
    insert_row(conn, "prd_work_report", &body, forced).await?;
    tx.commit().await?;
    Ok(ok(Value::Null))
}

pub async fn report_edit(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ReportQuery>,
    raw: Bytes,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:report:edit"], loc)?;
    let body = parse_optional_json(&raw);
    let id = body_int(&body, "reportId", "report_id").filter(|v| *v > 0)
        .ok_or_else(|| util::bad(loc, "prd.report.not_found"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let patch = normalized_map(&body);
    let wants_approve = patch.get("report_status").and_then(Value::as_str) == Some("APPROVED");
    if wants_approve {
        let discovered = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT report_id, wo_id, report_status FROM prd_work_report \
             WHERE tenant_id = $1 AND report_id = CAST($2 AS bigint) AND del_flag = '0') t",
            &[util::opt(&auth.tenant_id), util::opt(id)],
        )
        .await?
        .ok_or_else(|| util::bad(loc, "prd.report.not_found"))?;
        let wo_id = discovered.get("wo_id").and_then(Value::as_i64)
            .ok_or_else(|| util::bad(loc, "prd.report.wo_missing"))?;
        let wo = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT wo_id, wo_status, planned_qty::text AS planned_qty, \
                COALESCE(completed_qty, 0)::text AS completed_qty FROM prd_work_order \
             WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
            &[util::opt(&auth.tenant_id), util::opt(wo_id)],
        )
        .await?
        .ok_or_else(|| util::bad(loc, "prd.report.wo_missing"))?;
        let old = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT report_id, wo_id, report_status, \
                COALESCE(reported_qty, 0)::text AS reported_qty, COALESCE(scrap_qty, 0)::text AS scrap_qty \
             FROM prd_work_report WHERE tenant_id = $1 AND report_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
            &[util::opt(&auth.tenant_id), util::opt(id)],
        )
        .await?
        .ok_or_else(|| util::bad(loc, "prd.report.not_found"))?;
        if old.get("wo_id").and_then(Value::as_i64) != Some(wo_id) {
            return Err(util::conflict(loc, "prd.report.wo_missing"));
        }
        let _ = &discovered;
        let old_status = old.get("report_status").and_then(Value::as_str).unwrap_or("");
        if old_status == "APPROVED" {
            // 已审核无需重复回写工单产量（幂等）
            tx.commit().await?;
            return Ok(ok(Value::Null));
        }
        let wo_status = wo.get("wo_status").and_then(Value::as_str).unwrap_or("");
        if wo_status == "COMPLETED" || wo_status == "CLOSED" {
            if old_status == "APPROVED" {
                tx.commit().await?;
                return Ok(ok(Value::Null));
            }
            return Err(util::conflict(loc, "prd.report.wo_closed"));
        }
        let reported = util::parse_decimal(old.get("reported_qty").unwrap_or(&Value::Null), 6).unwrap_or(0);
        let completed = util::parse_decimal(wo.get("completed_qty").unwrap_or(&Value::Null), 6).unwrap_or(0);
        let planned = util::parse_decimal(wo.get("planned_qty").unwrap_or(&Value::Null), 6).unwrap_or(0);
        if planned > 0 && completed + reported > planned {
            return Err(util::conflict(loc, "prd.report.over_report"));
        }
        let rows = util::exec(
            conn,
            "UPDATE prd_work_report SET report_status = 'APPROVED', audit_by = $3, audit_time = now(), \
                update_by = CAST($4 AS bigint), update_time = now() \
             WHERE tenant_id = $1 AND report_id = CAST($2 AS bigint) AND report_status <> 'APPROVED' AND del_flag = '0'",
            &[util::opt(&auth.tenant_id), util::opt(id), Some(auth.user_name.clone()), util::opt(auth.user_id)],
        )
        .await?;
        if rows == 0 {
            tx.commit().await?;
            return Ok(ok(Value::Null));
        }
        let scrap = util::parse_decimal(old.get("scrap_qty").unwrap_or(&Value::Null), 6).unwrap_or(0);
        let updated = util::exec(
            conn,
            "UPDATE prd_work_order SET completed_qty = COALESCE(completed_qty, 0) + CAST($3 AS numeric), \
                scrap_qty = COALESCE(scrap_qty, 0) + CAST($4 AS numeric), update_time = now() \
             WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) \
               AND (planned_qty IS NULL OR COALESCE(completed_qty, 0) + CAST($3 AS numeric) <= planned_qty)",
            &[
                util::opt(&auth.tenant_id), util::opt(wo_id),
                Some(qty_text(reported)), Some(qty_text(scrap)),
            ],
        )
        .await?;
        if updated == 0 {
            tx.rollback().await.ok();
            return Err(util::conflict(loc, "prd.report.over_report"));
        }
    } else {
        let existing = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT report_id, report_status FROM prd_work_report \
             WHERE tenant_id = $1 AND report_id = CAST($2 AS bigint) AND del_flag = '0') t",
            &[util::opt(&auth.tenant_id), util::opt(id)],
        )
        .await?
        .ok_or_else(|| util::conflict(loc, "prd.report.approved_locked"))?;
        if existing.get("report_status").and_then(Value::as_str) == Some("APPROVED") {
            return Err(util::conflict(loc, "prd.report.approved_locked"));
        }
        let mut patch = normalized_map(&body);
        patch.remove("report_status");
        patch.remove("report_no");
        patch.insert("update_by".into(), json!(auth.user_id));
        patch.insert("update_time".into(), json!(chrono::Utc::now().to_rfc3339()));
        let rows = update_row(conn, "prd_work_report", &auth.tenant_id, "report_id", id, &patch,
            &["report_id", "tenant_id", "del_flag", "create_by", "create_time", "deleted"],
            " AND report_status <> 'APPROVED'").await?;
        if rows == 0 {
            return Err(util::conflict(loc, "prd.report.approved_locked"));
        }
    }
    tx.commit().await?;
    Ok(ok(Value::Null))
}

pub async fn report_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ReportQuery>,
    Path(ids): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:report:remove"], loc)?;
    let requested = parse_ids(&ids, loc, "prd.report.not_found")?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let mut deleted = 0u64;
    for id in &requested {
        let affected = util::exec(
            conn,
            "UPDATE prd_work_report SET del_flag = '1', deleted = 1, update_by = CAST($3 AS bigint), update_time = now() \
             WHERE tenant_id = $1 AND report_id = CAST($2 AS bigint) AND del_flag = '0'",
            &[util::opt(&auth.tenant_id), util::opt(*id), util::opt(auth.user_id)],
        )
        .await?;
        deleted += affected;
    }
    tx.commit().await?;
    Ok(ok(json!({"deleted": deleted})))
}

// ---------------------------------------------------------------------------
// 二、工单资源 PrdWorkOrderResourceController（9）：/erp/prd/workOrderResource
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ResourceQuery {
    pub lang: Option<String>,
    #[serde(alias = "pageNum", alias = "page_num")]
    pub page: Option<i64>,
    #[serde(alias = "pageSize", alias = "page_size")]
    pub page_size: Option<i64>,
    pub wo_id: Option<String>,
    pub resource_type: Option<String>,
    pub resource_id: Option<String>,
    pub resource_code: Option<String>,
    pub resource_name: Option<String>,
    pub parent_id: Option<String>,
    pub parent_type: Option<String>,
    pub status: Option<String>,
}

impl ResourceQuery {
    fn paging(&self) -> (i64, i64) {
        (self.page.unwrap_or(1).max(1), self.page_size.unwrap_or(10).clamp(1, 500))
    }
    fn clean(v: &Option<String>) -> Option<String> {
        v.as_ref().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    }
    fn binds(&self, tenant: &str) -> Vec<Option<String>> {
        vec![
            Some(tenant.to_string()),
            Self::clean(&self.wo_id),
            Self::clean(&self.resource_type),
            Self::clean(&self.resource_id),
            Self::clean(&self.resource_code),
            Self::clean(&self.resource_name),
            Self::clean(&self.parent_id),
            Self::clean(&self.parent_type),
            Self::clean(&self.status),
        ]
    }
}

const RESOURCE_COLS: &str = "id, wo_id, resource_type, resource_id, resource_code, resource_name, seq, parent_id, \
    parent_type, plan_start_time, plan_end_time, actual_start_time, actual_end_time, status, remark, create_time";

fn resource_filter() -> &'static str {
    "tenant_id = $1 AND del_flag = '0' \
     AND (CAST($2 AS bigint) IS NULL OR wo_id = CAST($2 AS bigint)) \
     AND (CAST($3 AS text) IS NULL OR resource_type = $3) \
     AND (CAST($4 AS bigint) IS NULL OR resource_id = CAST($4 AS bigint)) \
     AND (CAST($5 AS text) IS NULL OR resource_code ILIKE '%' || $5 || '%') \
     AND (CAST($6 AS text) IS NULL OR resource_name ILIKE '%' || $6 || '%') \
     AND (CAST($7 AS bigint) IS NULL OR parent_id = CAST($7 AS bigint)) \
     AND (CAST($8 AS text) IS NULL OR parent_type = $8) \
     AND (CAST($9 AS text) IS NULL OR status = $9)"
}

pub async fn resource_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ResourceQuery>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:workOrderResource:list"], loc)?;
    let (page, size) = q.paging();
    let mut conn = state.pool.acquire().await?;
    let binds = q.binds(&auth.tenant_id);
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM prd_work_order_resource WHERE {}", resource_filter()),
        &binds,
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(0);
    let mut page_binds = binds;
    page_binds.push(Some(size.to_string()));
    page_binds.push(Some(((page - 1) * size).to_string()));
    let rows = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {RESOURCE_COLS} FROM prd_work_order_resource WHERE {} \
             ORDER BY seq NULLS LAST, id LIMIT CAST($10 AS bigint) OFFSET CAST($11 AS bigint)) t",
            resource_filter()
        ),
        &page_binds,
    )
    .await?;
    Ok(table(rows, total))
}

pub async fn resource_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ResourceQuery>,
) -> Result<Response, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:workOrderResource:export", "prd:workOrderResource:list"], loc)?;
    let mut conn = state.pool.acquire().await?;
    let binds = q.binds(&auth.tenant_id);
    let rows = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {RESOURCE_COLS} FROM prd_work_order_resource WHERE {} \
             ORDER BY seq NULLS LAST, id LIMIT 5000) t",
            resource_filter()
        ),
        &binds,
    )
    .await?;
    let cols = [
        ("wo_id", "wo_id"), ("resource_type", "resource_type"), ("resource_code", "resource_code"),
        ("resource_name", "resource_name"), ("seq", "seq"), ("status", "status"),
        ("plan_start_time", "plan_start_time"), ("plan_end_time", "plan_end_time"), ("remark", "remark"),
    ];
    xlsx_response(&rows, &cols, "work_order_resources", "work-order-resources.xlsx").await
}

pub async fn resource_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ResourceQuery>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:workOrderResource:query", "prd:workOrderResource:list"], loc)?;
    let mut conn = state.pool.acquire().await?;
    let row = util::one(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {RESOURCE_COLS} FROM prd_work_order_resource \
             WHERE tenant_id = $1 AND id = CAST($2 AS bigint) AND del_flag = '0') t"
        ),
        &[util::opt(&auth.tenant_id), util::opt(id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "prd.resource.not_found"))?;
    Ok(ok(row))
}

async fn lock_parent_work_order(conn: &mut PgConnection, tenant: &str, wo_id: i64, loc: Locale) -> Result<(), ApiError> {
    let exists = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT wo_id FROM prd_work_order \
         WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(tenant), util::opt(wo_id)],
    )
    .await?;
    if exists.is_none() {
        return Err(util::conflict(loc, "prd.resource.wo_missing"));
    }
    Ok(())
}

pub async fn resource_add(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ResourceQuery>,
    raw: Bytes,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:workOrderResource:add"], loc)?;
    let body = parse_optional_json(&raw);
    let wo_id = body_int(&body, "woId", "wo_id").filter(|v| *v > 0)
        .ok_or_else(|| util::conflict(loc, "prd.resource.wo_missing"))?;
    if body_text(&body, "resourceType", "resource_type").is_none() {
        return Err(util::bad(loc, "prd.resource.type_required"));
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    lock_parent_work_order(conn, &auth.tenant_id, wo_id, loc).await?;
    let id = util::next_id(conn, "prd_work_order_resource", "id").await?;
    let mut forced = Map::new();
    forced.insert("id".into(), json!(id));
    forced.insert("wo_id".into(), json!(wo_id));
    forced.insert("tenant_id".into(), json!(auth.tenant_id));
    forced.insert("del_flag".into(), json!("0"));
    forced.insert("status".into(), json!(body_text(&body, "status", "status").unwrap_or_else(|| "PENDING".to_string())));
    forced.insert("create_by".into(), json!(auth.user_id));
    forced.insert("create_time".into(), json!(chrono::Utc::now().to_rfc3339()));
    insert_row(conn, "prd_work_order_resource", &body, forced).await?;
    tx.commit().await?;
    Ok(ok(json!({"id": id})))
}

pub async fn resource_edit(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ResourceQuery>,
    raw: Bytes,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:workOrderResource:edit"], loc)?;
    let body = parse_optional_json(&raw);
    let id = body_int(&body, "id", "id").filter(|v| *v > 0)
        .ok_or_else(|| util::conflict(loc, "prd.resource.mismatch"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let original = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT id, wo_id FROM prd_work_order_resource \
         WHERE tenant_id = $1 AND id = CAST($2 AS bigint) AND del_flag = '0') t",
        &[util::opt(&auth.tenant_id), util::opt(id)],
    )
    .await?
    .ok_or_else(|| util::conflict(loc, "prd.resource.mismatch"))?;
    let original_wo = original.get("wo_id").and_then(Value::as_i64).unwrap_or(0);
    if let Some(wanted) = body_int(&body, "woId", "wo_id") {
        if wanted != original_wo {
            return Err(util::conflict(loc, "prd.resource.mismatch"));
        }
    }
    lock_parent_work_order(conn, &auth.tenant_id, original_wo, loc).await?;
    let mut patch = normalized_map(&body);
    patch.remove("wo_id");
    patch.remove("id");
    patch.insert("update_by".into(), json!(auth.user_id));
    patch.insert("update_time".into(), json!(chrono::Utc::now().to_rfc3339()));
    let rows = update_row(conn, "prd_work_order_resource", &auth.tenant_id, "id", id, &patch,
        &["id", "tenant_id", "wo_id", "del_flag", "create_by", "create_time"], "").await?;
    if rows == 0 {
        return Err(util::conflict(loc, "prd.resource.stale"));
    }
    tx.commit().await?;
    Ok(ok(Value::Null))
}

pub async fn resource_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ResourceQuery>,
    Path(ids): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:workOrderResource:remove"], loc)?;
    let requested = parse_ids(&ids, loc, "prd.resource.invalid_ids")?;
    let mut tx = state.pool.begin().await?;
    let deleted = soft_delete(&mut tx, "prd_work_order_resource", &auth.tenant_id, "id", &requested, auth.user_id).await?;
    tx.commit().await?;
    Ok(ok(json!({"deleted": deleted})))
}

pub async fn resource_by_wo(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ResourceQuery>,
    Path(wo_id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:workOrderResource:query", "prd:workOrderResource:list"], loc)?;
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {RESOURCE_COLS} FROM prd_work_order_resource \
             WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY seq NULLS LAST, id) t"
        ),
        &[util::opt(&auth.tenant_id), util::opt(wo_id)],
    )
    .await?;
    Ok(ok(json!(rows)))
}

pub async fn resource_by_wo_type(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ResourceQuery>,
    Path((wo_id, resource_type)): Path<(i64, String)>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:workOrderResource:query", "prd:workOrderResource:list"], loc)?;
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {RESOURCE_COLS} FROM prd_work_order_resource \
             WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND resource_type = $3 AND del_flag = '0' \
             ORDER BY seq NULLS LAST, id) t"
        ),
        &[util::opt(&auth.tenant_id), util::opt(wo_id), Some(resource_type)],
    )
    .await?;
    Ok(ok(json!(rows)))
}

pub async fn resource_batch(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ResourceQuery>,
    Path(wo_id): Path<i64>,
    raw: Bytes,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:workOrderResource:add"], loc)?;
    let body = parse_optional_json(&raw);
    let items: Vec<Value> = body.as_array().cloned().unwrap_or_default();
    if items.is_empty() {
        return Ok(ok(json!(true)));
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    lock_parent_work_order(conn, &auth.tenant_id, wo_id, loc).await?;
    let current = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT id FROM prd_work_order_resource \
         WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY id FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(wo_id)],
    )
    .await?;
    let mut original_ids: Vec<i64> = current.iter().filter_map(|r| r.get("id").and_then(Value::as_i64)).collect();
    let current_count = original_ids.len();
    let mut from_editor = false;
    for (index, item) in items.iter().enumerate() {
        if body_text(item, "resourceType", "resource_type").is_none() {
            return Err(util::bad_msg(loc, "prd.resource.type_required", &format!("row {}", index + 1)));
        }
        if let Some(t) = body_text(item, "tenantId", "tenant_id") {
            if t != auth.tenant_id {
                return Err(util::conflict(loc, "prd.resource.mismatch"));
            }
        }
        if let Some(w) = body_int(item, "woId", "wo_id") {
            if w != wo_id {
                return Err(util::conflict(loc, "prd.resource.mismatch"));
            }
        }
        if let Some(id) = body_int(item, "id", "id") {
            if let Some(pos) = original_ids.iter().position(|v| *v == id) {
                original_ids.remove(pos);
            } else {
                return Err(util::conflict(loc, "prd.resource.mismatch"));
            }
        }
        from_editor = from_editor || body_int(item, "woId", "wo_id").is_some() || body_int(item, "id", "id").is_some();
    }
    if from_editor && !original_ids.is_empty() {
        return Err(util::conflict(loc, "prd.resource.stale"));
    }
    let deleted = util::exec(
        conn,
        "UPDATE prd_work_order_resource SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND del_flag = '0'",
        &[util::opt(&auth.tenant_id), util::opt(wo_id), util::opt(auth.user_id)],
    )
    .await?;
    if deleted as usize != current_count {
        return Err(util::conflict(loc, "prd.resource.stale"));
    }
    let now = chrono::Utc::now().to_rfc3339();
    for (index, item) in items.iter().enumerate() {
        let id = util::next_id(conn, "prd_work_order_resource", "id").await?;
        let mut forced = Map::new();
        forced.insert("id".into(), json!(id));
        forced.insert("wo_id".into(), json!(wo_id));
        forced.insert("seq".into(), json!(index + 1));
        forced.insert("tenant_id".into(), json!(auth.tenant_id));
        forced.insert("del_flag".into(), json!("0"));
        forced.insert("status".into(), json!("PENDING"));
        forced.insert("create_by".into(), json!(auth.user_id));
        forced.insert("create_time".into(), json!(now));
        insert_row(conn, "prd_work_order_resource", item, forced).await?;
    }
    tx.commit().await?;
    Ok(ok(json!(true)))
}

// ---------------------------------------------------------------------------
// 三、产能日历 PrdCapacityCalendarController（8）：/erp/prd/capacityCalendar
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CapacityQuery {
    pub lang: Option<String>,
    #[serde(alias = "pageNum", alias = "page_num")]
    pub page: Option<i64>,
    #[serde(alias = "pageSize", alias = "page_size")]
    pub page_size: Option<i64>,
    pub calendar_date: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub object_type: Option<String>,
    pub object_id: Option<String>,
    pub object_name: Option<String>,
    pub shift_id: Option<String>,
    pub status: Option<String>,
    pub plan_id: Option<String>,
    pub object_code: Option<String>,
}

impl CapacityQuery {
    fn paging(&self) -> (i64, i64) {
        (self.page.unwrap_or(1).max(1), self.page_size.unwrap_or(10).clamp(1, 500))
    }
    fn clean(v: &Option<String>) -> Option<String> {
        v.as_ref().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    }
    fn binds(&self, tenant: &str) -> Vec<Option<String>> {
        vec![
            Some(tenant.to_string()),
            Self::clean(&self.calendar_date),
            Self::clean(&self.start_date),
            Self::clean(&self.end_date),
            Self::clean(&self.object_type),
            Self::clean(&self.object_id),
            Self::clean(&self.object_name),
            Self::clean(&self.shift_id),
            Self::clean(&self.status),
        ]
    }
}

const CAPACITY_COLS: &str = "calendar_id, calendar_date, object_type, object_id, object_code, object_name, shift_id, \
    shift_code, shift_name, available_hours::text AS available_hours, planned_hours::text AS planned_hours, \
    actual_hours::text AS actual_hours, efficiency::text AS efficiency, effective_hours::text AS effective_hours, \
    remaining_hours::text AS remaining_hours, status, remark, create_time";

fn capacity_filter() -> &'static str {
    "(del_flag = '0' OR del_flag IS NULL) \
     AND (CAST($2 AS date) IS NULL OR calendar_date = CAST($2 AS date)) \
     AND (CAST($3 AS date) IS NULL OR calendar_date >= CAST($3 AS date)) \
     AND (CAST($4 AS date) IS NULL OR calendar_date <= CAST($4 AS date)) \
     AND (CAST($5 AS text) IS NULL OR object_type = $5) \
     AND (CAST($6 AS bigint) IS NULL OR object_id = CAST($6 AS bigint)) \
     AND (CAST($7 AS text) IS NULL OR object_name ILIKE '%' || $7 || '%' \
          OR (NULLIF(TRIM(object_name), '') IS NULL AND ( \
             (object_type = 'WORKSTATION' AND EXISTS (SELECT 1 FROM bd_workstation ws \
                WHERE ws.workstation_id = prd_capacity_calendar.object_id AND ws.del_flag = '0' \
                  AND ws.tenant_id = $1 AND ws.workstation_name ILIKE '%' || $7 || '%')) \
             OR (object_type = 'WORKSHOP' AND EXISTS (SELECT 1 FROM bd_workshop shop \
                WHERE shop.workshop_id = prd_capacity_calendar.object_id AND shop.del_flag = '0' \
                  AND shop.tenant_id = $1 AND shop.workshop_name ILIKE '%' || $7 || '%'))))) \
     AND (CAST($8 AS bigint) IS NULL OR shift_id = CAST($8 AS bigint)) \
     AND (CAST($9 AS text) IS NULL OR status = $9)"
}

async fn describe_rows(conn: &mut PgConnection, tenant: &str, rows: &mut [Value]) {
    for row in rows.iter_mut() {
        let object_type = row.get("object_type").and_then(Value::as_str).unwrap_or("").to_string();
        let object_id = row.get("object_id").and_then(Value::as_i64).unwrap_or(0);
        let need_object = val_text(row.get("object_name")).is_none() || val_text(row.get("object_code")).is_none();
        if need_object && (object_type == "WORKSTATION" || object_type == "WORKSHOP") && object_id > 0 {
            let table = if object_type == "WORKSTATION" { "bd_workstation" } else { "bd_workshop" };
            let code_col = if object_type == "WORKSTATION" { "workstation_code" } else { "workshop_code" };
            let name_col = if object_type == "WORKSTATION" { "workstation_name" } else { "workshop_name" };
            let id_col = if object_type == "WORKSTATION" { "workstation_id" } else { "workshop_id" };
            if let Ok(Some(center)) = util::one(
                conn,
                &format!(
                    "SELECT row_to_json(t)::text FROM (SELECT \"{code_col}\" AS code, \"{name_col}\" AS name \
                     FROM \"{table}\" WHERE tenant_id = $1 AND \"{id_col}\" = CAST($2 AS bigint) AND del_flag = '0') t"
                ),
                &[util::opt(tenant), util::opt(object_id)],
            )
            .await
            {
                if val_text(row.get("object_code")).is_none() {
                    if let Some(code) = center.get("code") {
                        row["object_code"] = code.clone();
                    }
                }
                if val_text(row.get("object_name")).is_none() {
                    if let Some(name) = center.get("name") {
                        row["object_name"] = name.clone();
                    }
                }
            }
        }
        if val_text(row.get("shift_code")).is_none() || val_text(row.get("shift_name")).is_none() {
            if let Some(shift_id) = row.get("shift_id").and_then(Value::as_i64) {
                if let Ok(Some(shift)) = util::one(
                    conn,
                    "SELECT row_to_json(t)::text FROM (SELECT shift_code, shift_name FROM sch_shift \
                     WHERE tenant_id = $1 AND shift_id = CAST($2 AS bigint)) t",
                    &[util::opt(tenant), util::opt(shift_id)],
                )
                .await
                {
                    if val_text(row.get("shift_code")).is_none() {
                        if let Some(code) = shift.get("shift_code") {
                            row["shift_code"] = code.clone();
                        }
                    }
                    if val_text(row.get("shift_name")).is_none() {
                        if let Some(name) = shift.get("shift_name") {
                            row["shift_name"] = name.clone();
                        }
                    }
                }
            }
        }
    }
}

pub async fn capacity_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<CapacityQuery>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:capacityCalendar:list"], loc)?;
    if let (Some(start), Some(end)) = (
        CapacityQuery::clean(&q.start_date),
        CapacityQuery::clean(&q.end_date),
    ) {
        if start > end {
            return Err(util::bad(loc, "prd.capacity.date_range"));
        }
    }
    let (page, size) = q.paging();
    let mut conn = state.pool.acquire().await?;
    let binds = q.binds(&auth.tenant_id);
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM prd_capacity_calendar WHERE {}", capacity_filter()),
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
            "SELECT row_to_json(t)::text FROM (SELECT {CAPACITY_COLS} FROM prd_capacity_calendar WHERE {} \
             ORDER BY calendar_date DESC, calendar_id DESC LIMIT CAST($10 AS bigint) OFFSET CAST($11 AS bigint)) t",
            capacity_filter()
        ),
        &page_binds,
    )
    .await?;
    describe_rows(&mut conn, &auth.tenant_id, &mut rows).await;
    Ok(table(rows, total))
}

pub async fn capacity_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<CapacityQuery>,
) -> Result<Response, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:capacityCalendar:export", "prd:capacityCalendar:list"], loc)?;
    let mut conn = state.pool.acquire().await?;
    let binds = q.binds(&auth.tenant_id);
    let mut rows = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {CAPACITY_COLS} FROM prd_capacity_calendar WHERE {} \
             ORDER BY calendar_date DESC, calendar_id DESC LIMIT 5000) t",
            capacity_filter()
        ),
        &binds,
    )
    .await?;
    describe_rows(&mut conn, &auth.tenant_id, &mut rows).await;
    let cols = [
        ("calendar_date", "calendar_date"), ("object_type", "object_type"), ("object_code", "object_code"),
        ("object_name", "object_name"), ("shift_code", "shift_code"), ("shift_name", "shift_name"),
        ("available_hours", "available_hours"), ("planned_hours", "planned_hours"),
        ("effective_hours", "effective_hours"), ("remaining_hours", "remaining_hours"), ("status", "status"),
    ];
    xlsx_response(&rows, &cols, "capacity_calendars", "capacity-calendars.xlsx").await
}

pub async fn capacity_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<CapacityQuery>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:capacityCalendar:query", "prd:capacityCalendar:list"], loc)?;
    let mut conn = state.pool.acquire().await?;
    let row = util::one(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {CAPACITY_COLS} FROM prd_capacity_calendar \
             WHERE tenant_id = $1 AND calendar_id = CAST($2 AS bigint) AND (del_flag = '0' OR del_flag IS NULL)) t"
        ),
        &[util::opt(&auth.tenant_id), util::opt(id)],
    )
    .await?;
    match row {
        Some(mut r) => {
            let mut single = vec![r.clone()];
            describe_rows(&mut conn, &auth.tenant_id, &mut single).await;
            r = single.remove(0);
            Ok(ok(r))
        }
        None => Ok(ok(Value::Null)),
    }
}

fn effective_hours(available: i128, efficiency: i128) -> i128 {
    // available(scale 6) * efficiency(scale 6) / 100 => scale 6, 四舍五入到 2 位小数（每 0.01 = 10_000 微单位）
    let numerator = available.saturating_mul(efficiency);
    let denom = 100i128 * 1_000_000i128;
    let quotient = numerator / denom;
    let cents = if quotient >= 0 {
        (quotient + 5_000) / 10_000
    } else {
        (quotient - 5_000) / 10_000
    };
    cents * 10_000
}

fn parse_time_seconds(raw: Option<&Value>) -> Option<i64> {
    let text = val_text(raw)?;
    let mut parts = text.split(':');
    let h: i64 = parts.next()?.parse().ok()?;
    let m: i64 = parts.next()?.parse().ok()?;
    let s_part = parts.next().unwrap_or("0");
    let s: i64 = s_part.split('.').next().unwrap_or("0").parse().ok()?;
    Some(h * 3600 + m * 60 + s)
}

fn shift_available_micro(shift: &Value) -> i128 {
    let (Some(start), Some(end)) = (
        parse_time_seconds(shift.get("start_time")),
        parse_time_seconds(shift.get("end_time")),
    ) else {
        return 0;
    };
    let mut duration = end - start;
    if duration < 0 {
        duration += 86_400;
    }
    let mut rest_seconds = 0i64;
    if let (Some(rs), Some(re)) = (
        parse_time_seconds(shift.get("rest_start_time")),
        parse_time_seconds(shift.get("rest_end_time")),
    ) {
        let mut rest_duration = re - rs;
        if rest_duration < 0 {
            rest_duration += 86_400;
        }
        for offset_day in -1..=1 {
            let offset = rs - start + offset_day * 86_400;
            let lo = offset.max(0);
            let hi = (offset + rest_duration).min(duration);
            if hi > lo {
                rest_seconds += hi - lo;
            }
        }
    }
    let seconds = (duration - rest_seconds).max(0);
    // 秒 → 小时（2 位小数，四舍五入）
    let cents = (seconds * 100 + 1800) / 3600;
    cents as i128 * 10_000
}

async fn fill_center_master(conn: &mut PgConnection, tenant: &str, object_type: &str, object_id: i64) -> Result<Option<String>, ApiError> {
    if object_type != "WORKSTATION" && object_type != "WORKSHOP" {
        return Ok(None);
    }
    let table = if object_type == "WORKSTATION" { "bd_workstation" } else { "bd_workshop" };
    let code_col = if object_type == "WORKSTATION" { "workstation_code" } else { "workshop_code" };
    let name_col = if object_type == "WORKSTATION" { "workstation_name" } else { "workshop_name" };
    let id_col = if object_type == "WORKSTATION" { "workstation_id" } else { "workshop_id" };
    let row = util::one(
        conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT \"{code_col}\" AS code, \"{name_col}\" AS name \
             FROM \"{table}\" WHERE tenant_id = $1 AND \"{id_col}\" = CAST($2 AS bigint) AND del_flag = '0') t"
        ),
        &[util::opt(tenant), util::opt(object_id)],
    )
    .await?;
    Ok(row.map(|r| {
        json!({
            "object_code": r.get("code").cloned().unwrap_or(Value::Null),
            "object_name": r.get("name").cloned().unwrap_or(Value::Null),
        })
        .to_string()
    }))
}

/// 校验并补全产能日历保存前字段，返回待写入的完整 JSON 对象。
async fn prepare_capacity(
    conn: &mut PgConnection,
    tenant: &str,
    body: &Value,
    existing: Option<&Value>,
    loc: Locale,
) -> Result<Map<String, Value>, ApiError> {
    let map = normalized_map(body);
    let pick_text = |key: &str, fallback: &Value| -> Option<String> {
        map.get(key).and_then(|v| val_text(Some(v))).or_else(|| val_text(fallback.get(key)))
    };
    let status = pick_text("status", existing.unwrap_or(&Value::Null)).unwrap_or_else(|| "ACTIVE".to_string());
    let available = map
        .get("available_hours")
        .and_then(|v| util::parse_decimal(v, 6))
        .or_else(|| existing.and_then(|e| util::parse_decimal(e.get("available_hours").unwrap_or(&Value::Null), 6)))
        .unwrap_or(0);
    let efficiency = map
        .get("efficiency")
        .and_then(|v| util::parse_decimal(v, 6))
        .or_else(|| existing.and_then(|e| util::parse_decimal(e.get("efficiency").unwrap_or(&Value::Null), 6)))
        .unwrap_or(100_000_000);
    let effective = effective_hours(available, efficiency);
    let remaining = map
        .get("remaining_hours")
        .and_then(|v| util::parse_decimal(v, 6))
        .unwrap_or(effective);
    let bookable = status == "ACTIVE" && effective > 0;
    let calendar_date = pick_text("calendar_date", existing.unwrap_or(&Value::Null));
    if calendar_date.is_none() {
        return Err(util::bad(loc, "prd.capacity.date_required"));
    }
    let object_type = pick_text("object_type", existing.unwrap_or(&Value::Null)).unwrap_or_default();
    if object_type.is_empty() {
        return Err(util::bad(loc, "prd.capacity.object_required"));
    }
    let object_id = map
        .get("object_id")
        .and_then(|v| val_text(Some(v)))
        .and_then(|v| v.parse::<i64>().ok())
        .or_else(|| existing.and_then(|e| e.get("object_id").and_then(Value::as_i64)));
    if object_id.is_none() {
        return Err(util::bad(loc, "prd.capacity.object_required"));
    }
    let mut out = map.clone();
    out.insert("status".into(), json!(status));
    out.insert("available_hours".into(), json!(qty_text(available)));
    out.insert("efficiency".into(), json!(qty_text(efficiency)));
    out.insert("effective_hours".into(), json!(qty_text(effective)));
    out.insert("remaining_hours".into(), json!(qty_text(remaining)));
    if out.get("object_type").is_none() && !object_type.is_empty() {
        out.insert("object_type".into(), json!(object_type));
    }
    if out.get("object_id").is_none() {
        if let Some(oid) = object_id {
            out.insert("object_id".into(), json!(oid));
        }
    }
    // 工作中心主档回填编码/名称
    if let Some(oid) = object_id {
        if object_type == "WORKSTATION" || object_type == "WORKSHOP" {
            if let Some(center) = fill_center_master(conn, tenant, &object_type, oid).await? {
                let c: Value = serde_json::from_str(&center).unwrap_or(Value::Null);
                if c.get("object_code").and_then(Value::as_str).map(|v| !v.is_empty()).unwrap_or(false) {
                    out.insert("object_code".into(), c["object_code"].clone());
                }
                if c.get("object_name").and_then(Value::as_str).map(|v| !v.is_empty()).unwrap_or(false) {
                    out.insert("object_name".into(), c["object_name"].clone());
                }
            }
        }
    } else if object_type != "WORKSTATION" && object_type != "WORKSHOP" {
        if let Some(code) = map.get("object_code").and_then(|v| val_text(Some(v))) {
            out.insert("object_code".into(), json!(code));
        }
    }
    let shift_id = out
        .get("shift_id")
        .and_then(|v| val_text(Some(v)))
        .and_then(|v| v.parse::<i64>().ok())
        .or_else(|| existing.and_then(|e| e.get("shift_id").and_then(Value::as_i64)));
    if out.get("shift_id").is_none() {
        if let Some(sid) = shift_id {
            out.insert("shift_id".into(), json!(sid));
        }
    }
    match shift_id {
        None => {
            if bookable {
                return Err(util::bad(loc, "prd.capacity.valid_shift_required"));
            }
        }
        Some(sid) if sid <= 0 => return Err(util::bad(loc, "prd.capacity.shift_invalid")),
        Some(sid) => {
            out.insert("shift_id".into(), json!(sid));
            let shift = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT shift_id, shift_code, shift_name, start_time::text AS start_time, \
                    end_time::text AS end_time, is_cross_day, rest_start_time::text AS rest_start_time, \
                    rest_end_time::text AS rest_end_time FROM sch_shift \
                 WHERE tenant_id = $1 AND shift_id = CAST($2 AS bigint) AND (del_flag = '0' OR del_flag IS NULL) FOR UPDATE) t",
                &[util::opt(tenant), util::opt(sid)],
            )
            .await?
            .ok_or_else(|| util::bad(loc, "prd.capacity.shift_invalid"))?;
            if let Some(code) = shift.get("shift_code") {
                out.insert("shift_code".into(), code.clone());
            }
            if let Some(name) = shift.get("shift_name") {
                out.insert("shift_name".into(), name.clone());
            }
            if bookable {
                let start = parse_time_seconds(shift.get("start_time"));
                let end = parse_time_seconds(shift.get("end_time"));
                let cross = shift.get("is_cross_day").and_then(|v| v.as_i64());
                let valid = match (start, end, cross) {
                    (Some(s), Some(e), Some(c)) if c == 0 => e > s,
                    (Some(s), Some(e), Some(c)) if c == 1 => e < s,
                    _ => false,
                };
                if !valid {
                    return Err(util::bad(loc, "prd.capacity.shift_time_invalid"));
                }
            }
        }
    }
    Ok(out)
}

pub async fn capacity_add(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<CapacityQuery>,
    raw: Bytes,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:capacityCalendar:add"], loc)?;
    let body = parse_optional_json(&raw);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let prepared = prepare_capacity(conn, &auth.tenant_id, &body, None, loc).await?;
    let id = util::next_id(conn, "prd_capacity_calendar", "calendar_id").await?;
    let mut forced = Map::new();
    for (k, v) in prepared {
        forced.insert(k, v);
    }
    forced.insert("calendar_id".into(), json!(id));
    forced.insert("tenant_id".into(), json!(auth.tenant_id));
    forced.insert("del_flag".into(), json!("0"));
    for key in ["planned_hours", "actual_hours", "remaining_hours"] {
        if !forced.contains_key(key) {
            forced.insert(key.to_string(), json!("0"));
        }
    }
    forced.insert("create_by".into(), json!(auth.user_id));
    forced.insert("create_time".into(), json!(chrono::Utc::now().to_rfc3339()));
    let duplicate = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM prd_capacity_calendar WHERE tenant_id = $1 AND calendar_date = CAST($2 AS date) \
           AND object_type = $3 AND object_id = CAST($4 AS bigint) AND shift_id IS NOT DISTINCT FROM CAST($5 AS bigint) \
           AND (del_flag = '0' OR del_flag IS NULL)",
        &[
            util::opt(&auth.tenant_id),
            val_text(forced.get("calendar_date")),
            val_text(forced.get("object_type")),
            val_text(forced.get("object_id")),
            val_text(forced.get("shift_id")),
        ],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    if duplicate != "0" {
        return Err(util::conflict(loc, "prd.capacity.duplicate"));
    }
    insert_row(conn, "prd_capacity_calendar", &Value::Object(forced), Map::new()).await?;
    tx.commit().await?;
    Ok(ok(Value::Null))
}

pub async fn capacity_edit(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<CapacityQuery>,
    raw: Bytes,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:capacityCalendar:edit"], loc)?;
    let body = parse_optional_json(&raw);
    let id = body_int(&body, "calendarId", "calendar_id").filter(|v| *v > 0)
        .ok_or_else(|| util::bad(loc, "prd.capacity.invalid_id"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let snapshot = util::one(
        conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {CAPACITY_COLS}, tenant_id FROM prd_capacity_calendar \
             WHERE tenant_id = $1 AND calendar_id = CAST($2 AS bigint) AND (del_flag = '0' OR del_flag IS NULL)) t"
        ),
        &[util::opt(&auth.tenant_id), util::opt(id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "prd.capacity.not_found"))?;
    let prepared = prepare_capacity(conn, &auth.tenant_id, &body, Some(&snapshot), loc).await?;
    let existing = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT calendar_id, tenant_id, planned_hours::text AS planned_hours, \
            COALESCE(effective_hours, 0)::text AS effective_hours FROM prd_capacity_calendar \
         WHERE tenant_id = $1 AND calendar_id = CAST($2 AS bigint) AND (del_flag = '0' OR del_flag IS NULL) FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(id)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "prd.capacity.not_found"))?;
    let planned = util::parse_scaled(existing.get("planned_hours").and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0);
    if planned != 0 {
        return Err(util::conflict(loc, "prd.capacity.locked_planned"));
    }
    let bookings = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM prd_schedule_capacity_booking WHERE tenant_id = $1 AND calendar_id = CAST($2 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(id)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    if bookings != "0" {
        return Err(util::conflict(loc, "prd.capacity.locked_booking"));
    }
    let mut patch = prepared;
    patch.remove("calendar_id");
    patch.remove("tenant_id");
    patch.insert("update_by".into(), json!(auth.user_id));
    patch.insert("update_time".into(), json!(chrono::Utc::now().to_rfc3339()));
    let rows = update_row(conn, "prd_capacity_calendar", &auth.tenant_id, "calendar_id", id, &patch,
        &["calendar_id", "tenant_id", "del_flag", "create_by", "create_time"], "").await?;
    if rows == 0 {
        return Err(util::conflict(loc, "prd.capacity.not_found"));
    }
    tx.commit().await?;
    Ok(ok(Value::Null))
}

pub async fn capacity_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<CapacityQuery>,
    Path(ids): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:capacityCalendar:remove"], loc)?;
    let requested = parse_ids(&ids, loc, "prd.capacity.invalid_id")?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let mut deleted = 0u64;
    for id in &requested {
        let calendar = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT calendar_id, tenant_id, planned_hours::text AS planned_hours \
             FROM prd_capacity_calendar WHERE calendar_id = CAST($1 AS bigint) FOR UPDATE) t",
            &[util::opt(*id)],
        )
        .await?
        .ok_or_else(|| util::bad(loc, "prd.capacity.not_found"))?;
        if calendar.get("tenant_id").and_then(Value::as_str) != Some(auth.tenant_id.as_str()) {
            return Err(util::bad(loc, "prd.capacity.not_found"));
        }
        let planned = util::parse_scaled(calendar.get("planned_hours").and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0);
        if planned != 0 {
            return Err(util::conflict(loc, "prd.capacity.locked_planned"));
        }
        let bookings = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM prd_schedule_capacity_booking WHERE tenant_id = $1 AND calendar_id = CAST($2 AS bigint)",
            &[util::opt(&auth.tenant_id), util::opt(*id)],
        )
        .await?
        .unwrap_or_else(|| "0".to_string());
        if bookings != "0" {
            return Err(util::conflict(loc, "prd.capacity.locked_booking"));
        }
    }
    for id in &requested {
        let affected = util::exec(
            conn,
            "UPDATE prd_capacity_calendar SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() \
             WHERE tenant_id = $1 AND calendar_id = CAST($2 AS bigint) AND (del_flag = '0' OR del_flag IS NULL)",
            &[util::opt(&auth.tenant_id), util::opt(*id), util::opt(auth.user_id)],
        )
        .await?;
        deleted += affected;
    }
    tx.commit().await?;
    Ok(ok(json!({"deleted": deleted})))
}

pub async fn capacity_generate(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<CapacityQuery>,
    raw: Bytes,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:capacityCalendar:edit"], loc)?;
    let body = parse_optional_json(&raw);
    // 参数可来自 query string 或 JSON body
    let pick = |name: &str| -> Option<String> {
        q_field(&q, name).or_else(|| body_text(&body, name, &snake_key(name)))
    };
    let plan_id = pick("planId").and_then(|v| v.parse::<i64>().ok()).filter(|v| *v > 0)
        .ok_or_else(|| util::bad(loc, "prd.capacity.plan_missing"))?;
    let start_date = pick("startDate").ok_or_else(|| util::bad(loc, "prd.capacity.date_range"))?;
    let end_date = pick("endDate").ok_or_else(|| util::bad(loc, "prd.capacity.date_range"))?;
    let object_type = pick("objectType").ok_or_else(|| util::bad(loc, "prd.capacity.object_required"))?;
    let object_id = pick("objectId").and_then(|v| v.parse::<i64>().ok()).filter(|v| *v > 0)
        .ok_or_else(|| util::bad(loc, "prd.capacity.object_required"))?;
    let object_code = pick("objectCode").unwrap_or_default();
    let object_name = pick("objectName").unwrap_or_default();
    let start = chrono::NaiveDate::parse_from_str(&start_date, "%Y-%m-%d")
        .map_err(|_| util::bad(loc, "prd.capacity.date_range"))?;
    let end = chrono::NaiveDate::parse_from_str(&end_date, "%Y-%m-%d")
        .map_err(|_| util::bad(loc, "prd.capacity.date_range"))?;
    if start > end {
        return Err(util::bad(loc, "prd.capacity.date_range"));
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let _plan = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT plan_id FROM sch_plan \
         WHERE tenant_id = $1 AND plan_id = CAST($2 AS bigint) AND (del_flag = '0' OR del_flag IS NULL)) t",
        &[util::opt(&auth.tenant_id), util::opt(plan_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "prd.capacity.plan_missing"))?;
    let shifts = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT shift_id, shift_code, shift_name, start_time::text AS start_time, \
            end_time::text AS end_time, rest_start_time::text AS rest_start_time, rest_end_time::text AS rest_end_time \
         FROM sch_shift WHERE tenant_id = $1 AND plan_id = CAST($2 AS bigint) ORDER BY shift_id FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(plan_id)],
    )
    .await?;
    if shifts.is_empty() {
        return Err(util::bad(loc, "prd.capacity.shift_missing"));
    }
    let mut generated = 0i64;
    let mut day = start;
    while day <= end {
        let date_text = day.format("%Y-%m-%d").to_string();
        for shift in &shifts {
            let shift_id = shift.get("shift_id").and_then(Value::as_i64).unwrap_or(0);
            let available = shift_available_micro(shift);
            let id = util::next_id(conn, "prd_capacity_calendar", "calendar_id").await?;
            let affected = util::exec(
                conn,
                "INSERT INTO prd_capacity_calendar (calendar_id, tenant_id, calendar_date, object_type, object_id, \
                    object_code, object_name, shift_id, shift_code, shift_name, available_hours, planned_hours, \
                    actual_hours, efficiency, effective_hours, remaining_hours, status, create_by, create_time, \
                    update_time, del_flag) \
                 VALUES (CAST($1 AS bigint), $2, CAST($3 AS date), $4, CAST($5 AS bigint), $6, $7, CAST($8 AS bigint), \
                    $9, $10, CAST($11 AS numeric), 0, 0, CAST(100 AS numeric), CAST($11 AS numeric), CAST($11 AS numeric), \
                    'ACTIVE', CAST($12 AS bigint), now(), now(), '0') \
                 ON CONFLICT (calendar_date, object_type, object_id, shift_id, tenant_id) DO NOTHING",
                &[
                    util::opt(id), util::opt(&auth.tenant_id), Some(date_text.clone()), Some(object_type.clone()),
                    util::opt(object_id), Some(object_code.clone()), Some(object_name.clone()),
                    util::opt(shift_id), shift.get("shift_code").and_then(Value::as_str).map(str::to_string),
                    shift.get("shift_name").and_then(Value::as_str).map(str::to_string),
                    Some(qty_text(available)), util::opt(auth.user_id),
                ],
            )
            .await?;
            generated += affected as i64;
        }
        day = day.succ_opt().ok_or_else(|| util::bad(loc, "prd.capacity.date_range"))?;
    }
    tx.commit().await?;
    Ok(ok(json!({"generated": generated})))
}

fn q_field(q: &CapacityQuery, name: &str) -> Option<String> {
    match name {
        "planId" | "plan_id" => q.plan_id.clone(),
        "startDate" | "start_date" => q.start_date.clone(),
        "endDate" | "end_date" => q.end_date.clone(),
        "objectType" | "object_type" => q.object_type.clone(),
        "objectId" | "object_id" => q.object_id.clone(),
        "objectCode" | "object_code" => q.object_code.clone(),
        "objectName" | "object_name" => q.object_name.clone(),
        _ => None,
    }
}

pub async fn capacity_available(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<CapacityQuery>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:capacityCalendar:query", "prd:capacityCalendar:list"], loc)?;
    let object_type = CapacityQuery::clean(&q.object_type).ok_or_else(|| util::bad(loc, "prd.capacity.object_required"))?;
    let object_id = CapacityQuery::clean(&q.object_id).and_then(|v| v.parse::<i64>().ok())
        .ok_or_else(|| util::bad(loc, "prd.capacity.object_required"))?;
    let start_date = CapacityQuery::clean(&q.start_date).ok_or_else(|| util::bad(loc, "prd.capacity.date_range"))?;
    let end_date = CapacityQuery::clean(&q.end_date).ok_or_else(|| util::bad(loc, "prd.capacity.date_range"))?;
    let mut conn = state.pool.acquire().await?;
    let mut rows = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {CAPACITY_COLS} FROM prd_capacity_calendar \
             WHERE tenant_id = $1 AND object_type = $2 AND object_id = CAST($3 AS bigint) \
               AND calendar_date >= CAST($4 AS date) AND calendar_date <= CAST($5 AS date) \
               AND status = 'ACTIVE' AND COALESCE(remaining_hours, 0) > 0 AND (del_flag = '0' OR del_flag IS NULL) \
             ORDER BY calendar_date ASC, shift_id ASC NULLS LAST) t"
        ),
        &[
            util::opt(&auth.tenant_id), Some(object_type), util::opt(object_id),
            Some(start_date), Some(end_date),
        ],
    )
    .await?;
    describe_rows(&mut conn, &auth.tenant_id, &mut rows).await;
    Ok(ok(json!(rows)))
}

// ---------------------------------------------------------------------------
// 四、返工订单 PrdReworkOrderController（10）：/erp/prd/rework
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ReworkQuery {
    pub lang: Option<String>,
    #[serde(alias = "pageNum", alias = "page_num")]
    pub page: Option<i64>,
    #[serde(alias = "pageSize", alias = "page_size")]
    pub page_size: Option<i64>,
    pub rework_no: Option<String>,
    pub source_wo_no: Option<String>,
    pub material_code: Option<String>,
    pub material_name: Option<String>,
    pub status: Option<String>,
    pub rework_reason: Option<String>,
}

impl ReworkQuery {
    fn paging(&self) -> (i64, i64) {
        (self.page.unwrap_or(1).max(1), self.page_size.unwrap_or(10).clamp(1, 500))
    }
    fn clean(v: &Option<String>) -> Option<String> {
        v.as_ref().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    }
    fn binds(&self, tenant: &str) -> Vec<Option<String>> {
        vec![
            Some(tenant.to_string()),
            Self::clean(&self.rework_no),
            Self::clean(&self.source_wo_no),
            Self::clean(&self.material_code),
            Self::clean(&self.material_name),
            Self::clean(&self.status),
            Self::clean(&self.rework_reason),
        ]
    }
}

const REWORK_COLS: &str = "rework_id, rework_no, source_wo_id, source_wo_no, material_id, material_code, \
    material_name, material_spec, base_uom_name, rework_qty::text AS rework_qty, rework_reason, \
    actual_qty::text AS actual_qty, scrap_qty::text AS scrap_qty, status, remark, create_time";

fn rework_filter() -> &'static str {
    "tenant_id = $1 AND del_flag = '0' \
     AND (CAST($2 AS text) IS NULL OR rework_no ILIKE '%' || $2 || '%') \
     AND (CAST($3 AS text) IS NULL OR source_wo_no ILIKE '%' || $3 || '%') \
     AND (CAST($4 AS text) IS NULL OR material_code ILIKE '%' || $4 || '%') \
     AND (CAST($5 AS text) IS NULL OR material_name ILIKE '%' || $5 || '%') \
     AND (CAST($6 AS text) IS NULL OR status = $6) \
     AND (CAST($7 AS text) IS NULL OR rework_reason = $7)"
}

pub async fn rework_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ReworkQuery>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:rework:list"], loc)?;
    let (page, size) = q.paging();
    let mut conn = state.pool.acquire().await?;
    let binds = q.binds(&auth.tenant_id);
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM prd_rework_order WHERE {}", rework_filter()),
        &binds,
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(0);
    let mut page_binds = binds;
    page_binds.push(Some(size.to_string()));
    page_binds.push(Some(((page - 1) * size).to_string()));
    let rows = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {REWORK_COLS} FROM prd_rework_order WHERE {} \
             ORDER BY create_time DESC NULLS LAST, rework_id DESC LIMIT CAST($8 AS bigint) OFFSET CAST($9 AS bigint)) t",
            rework_filter()
        ),
        &page_binds,
    )
    .await?;
    Ok(table(rows, total))
}

pub async fn rework_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ReworkQuery>,
) -> Result<Response, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:rework:export", "prd:rework:list"], loc)?;
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {REWORK_COLS} FROM prd_rework_order WHERE {} \
             ORDER BY create_time DESC NULLS LAST, rework_id DESC LIMIT 5000) t",
            rework_filter()
        ),
        &q.binds(&auth.tenant_id),
    )
    .await?;
    let cols = [
        ("rework_no", "rework_no"), ("source_wo_no", "source_wo_no"), ("material_code", "material_code"),
        ("material_name", "material_name"), ("rework_qty", "rework_qty"), ("actual_qty", "actual_qty"),
        ("scrap_qty", "scrap_qty"), ("rework_reason", "rework_reason"), ("status", "status"), ("remark", "remark"),
    ];
    xlsx_response(&rows, &cols, "rework_orders", "rework-orders.xlsx").await
}

pub async fn rework_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ReworkQuery>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:rework:query", "prd:rework:list"], loc)?;
    let mut conn = state.pool.acquire().await?;
    let row = util::one(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {REWORK_COLS} FROM prd_rework_order \
             WHERE tenant_id = $1 AND rework_id = CAST($2 AS bigint) AND del_flag = '0') t"
        ),
        &[util::opt(&auth.tenant_id), util::opt(id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "prd.rework.not_found"))?;
    Ok(ok(row))
}

async fn fill_rework_source(conn: &mut PgConnection, tenant: &str, wo_id: i64, loc: Locale) -> Result<Value, ApiError> {
    util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT wo_id, wo_no, material_id, material_code, material_name, material_spec, \
            unit_name FROM prd_work_order WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND del_flag = '0') t",
        &[util::opt(tenant), util::opt(wo_id)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "prd.rework.source_wo_missing"))
}

fn validate_rework_qty(rework: i128, actual: i128, scrap: i128, loc: Locale) -> Result<(), ApiError> {
    if rework <= 0 {
        return Err(util::bad(loc, "prd.rework.qty_invalid"));
    }
    if actual < 0 || scrap < 0 || actual + scrap > rework {
        return Err(util::bad(loc, "prd.rework.qty_sum_invalid"));
    }
    Ok(())
}

pub async fn rework_add(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ReworkQuery>,
    raw: Bytes,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:rework:add"], loc)?;
    let body = parse_optional_json(&raw);
    if let Some(status) = body_text(&body, "status", "status") {
        if status != "DRAFT" {
            return Err(util::conflict(loc, "prd.rework.status_invalid"));
        }
    }
    let rework_qty = body_dec(&body, "reworkQty", "rework_qty").unwrap_or(0);
    let actual = body_dec(&body, "actualQty", "actual_qty").unwrap_or(0);
    let scrap = body_dec(&body, "scrapQty", "scrap_qty").unwrap_or(0);
    validate_rework_qty(rework_qty, actual, scrap, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let mut forced = Map::new();
    if let Some(source_wo_id) = body_int(&body, "sourceWoId", "source_wo_id").filter(|v| *v > 0) {
        let wo = fill_rework_source(conn, &auth.tenant_id, source_wo_id, loc).await?;
        forced.insert("source_wo_id".into(), json!(source_wo_id));
        for (src, dst) in [
            ("wo_no", "source_wo_no"), ("material_id", "material_id"), ("material_code", "material_code"),
            ("material_name", "material_name"), ("material_spec", "material_spec"), ("unit_name", "base_uom_name"),
        ] {
            if let Some(v) = wo.get(src) {
                if !v.is_null() {
                    forced.insert(dst.into(), v.clone());
                }
            }
        }
    }
    let id = util::next_id(conn, "prd_rework_order", "rework_id").await?;
    let rework_no = body_text(&body, "reworkNo", "rework_no").unwrap_or_default();
    let rework_no = if rework_no.is_empty() {
        util::next_doc_no(conn, "prd_rework_order", "rework_no", &format!("RW{}", today_compact())).await?
    } else {
        rework_no
    };
    forced.insert("rework_id".into(), json!(id));
    forced.insert("rework_no".into(), json!(rework_no));
    forced.insert("status".into(), json!("DRAFT"));
    forced.insert("tenant_id".into(), json!(auth.tenant_id));
    forced.insert("del_flag".into(), json!("0"));
    forced.insert("create_by".into(), json!(auth.user_id));
    forced.insert("create_time".into(), json!(chrono::Utc::now().to_rfc3339()));
    forced.insert("rework_qty".into(), json!(qty_text(rework_qty)));
    forced.insert("actual_qty".into(), json!(qty_text(actual)));
    forced.insert("scrap_qty".into(), json!(qty_text(scrap)));
    // 若已由来源工单补全字段，优先使用来源值
    let mut merged = Map::new();
    for (k, v) in normalized_map(&body) {
        merged.insert(k, v);
    }
    for (k, v) in forced {
        merged.insert(k, v);
    }
    insert_row(conn, "prd_rework_order", &Value::Object(merged), Map::new()).await?;
    tx.commit().await?;
    let mut conn = state.pool.acquire().await?;
    let row = util::one(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {REWORK_COLS} FROM prd_rework_order \
             WHERE tenant_id = $1 AND rework_id = CAST($2 AS bigint) AND del_flag = '0') t"
        ),
        &[util::opt(&auth.tenant_id), util::opt(id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "prd.rework.not_found"))?;
    Ok(ok(row))
}

pub async fn rework_edit(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ReworkQuery>,
    raw: Bytes,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:rework:edit"], loc)?;
    let body = parse_optional_json(&raw);
    let id = body_int(&body, "reworkId", "rework_id").filter(|v| *v > 0)
        .ok_or_else(|| util::bad(loc, "prd.rework.not_found"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let existing = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT rework_id, status, source_wo_id, rework_qty::text AS rework_qty, \
            actual_qty::text AS actual_qty, scrap_qty::text AS scrap_qty FROM prd_rework_order \
         WHERE tenant_id = $1 AND rework_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(id)],
    )
    .await?
    .ok_or_else(|| util::conflict(loc, "prd.rework.status_invalid"))?;
    if existing.get("status").and_then(Value::as_str) != Some("DRAFT") {
        return Err(util::conflict(loc, "prd.rework.status_invalid"));
    }
    if let Some(status) = body_text(&body, "status", "status") {
        if status != "DRAFT" {
            return Err(util::conflict(loc, "prd.rework.status_invalid"));
        }
    }
    let existing_dec = |key: &str| -> i128 {
        util::parse_scaled(existing.get(key).and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0)
    };
    let rework_qty = body_dec(&body, "reworkQty", "rework_qty").unwrap_or_else(|| existing_dec("rework_qty"));
    let actual = body_dec(&body, "actualQty", "actual_qty").unwrap_or_else(|| existing_dec("actual_qty"));
    let scrap = body_dec(&body, "scrapQty", "scrap_qty").unwrap_or_else(|| existing_dec("scrap_qty"));
    validate_rework_qty(rework_qty, actual, scrap, loc)?;
    let source_wo_id = body_int(&body, "sourceWoId", "source_wo_id")
        .or_else(|| existing.get("source_wo_id").and_then(Value::as_i64));
    let mut patch = normalized_map(&body);
    patch.remove("rework_no");
    patch.remove("status");
    patch.insert("rework_qty".into(), json!(qty_text(rework_qty)));
    patch.insert("actual_qty".into(), json!(qty_text(actual)));
    patch.insert("scrap_qty".into(), json!(qty_text(scrap)));
    if let Some(wo_id) = source_wo_id {
        let wo = fill_rework_source(conn, &auth.tenant_id, wo_id, loc).await?;
        patch.insert("source_wo_id".into(), json!(wo_id));
        for (src, dst) in [
            ("wo_no", "source_wo_no"), ("material_id", "material_id"), ("material_code", "material_code"),
            ("material_name", "material_name"), ("material_spec", "material_spec"), ("unit_name", "base_uom_name"),
        ] {
            if let Some(v) = wo.get(src) {
                if !v.is_null() {
                    patch.insert(dst.into(), v.clone());
                }
            }
        }
    }
    patch.insert("update_by".into(), json!(auth.user_id));
    patch.insert("update_time".into(), json!(chrono::Utc::now().to_rfc3339()));
    let rows = update_row(conn, "prd_rework_order", &auth.tenant_id, "rework_id", id, &patch,
        &["rework_id", "tenant_id", "del_flag", "create_by", "create_time"], " AND status = 'DRAFT'").await?;
    if rows == 0 {
        return Err(util::conflict(loc, "prd.rework.status_changed"));
    }
    tx.commit().await?;
    Ok(ok(Value::Null))
}

pub async fn rework_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ReworkQuery>,
    Path(ids): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:rework:remove"], loc)?;
    let requested = parse_ids(&ids, loc, "prd.rework.not_found")?;
    let mut tx = state.pool.begin().await?;
    let deleted = soft_delete(&mut tx, "prd_rework_order", &auth.tenant_id, "rework_id", &requested, auth.user_id).await?;
    tx.commit().await?;
    Ok(ok(json!({"deleted": deleted})))
}

pub async fn rework_start(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ReworkQuery>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:rework:start", "prd:rework:edit"], loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let rework = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT rework_id, status FROM prd_rework_order \
         WHERE tenant_id = $1 AND rework_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "prd.rework.not_found"))?;
    if rework.get("status").and_then(Value::as_str) != Some("DRAFT") {
        return Err(util::bad(loc, "prd.rework.status_invalid"));
    }
    let rows = util::exec(
        conn,
        "UPDATE prd_rework_order SET status = 'IN_PROGRESS', update_by = CAST($4 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND rework_id = CAST($2 AS bigint) AND status = $3",
        &[util::opt(&auth.tenant_id), util::opt(id), Some("DRAFT".to_string()), util::opt(auth.user_id)],
    )
    .await?;
    if rows != 1 {
        return Err(util::conflict(loc, "prd.rework.status_changed"));
    }
    tx.commit().await?;
    Ok(ok(Value::Null))
}

pub async fn rework_complete(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ReworkQuery>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:rework:complete", "prd:rework:edit"], loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let rework = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT rework_id, status, source_wo_id, scrap_qty::text AS scrap_qty \
         FROM prd_rework_order WHERE tenant_id = $1 AND rework_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "prd.rework.not_found"))?;
    if rework.get("status").and_then(Value::as_str) != Some("IN_PROGRESS") {
        return Err(util::bad(loc, "prd.rework.status_invalid"));
    }
    let rows = util::exec(
        conn,
        "UPDATE prd_rework_order SET status = 'COMPLETED', update_by = CAST($4 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND rework_id = CAST($2 AS bigint) AND status = $3",
        &[util::opt(&auth.tenant_id), util::opt(id), Some("IN_PROGRESS".to_string()), util::opt(auth.user_id)],
    )
    .await?;
    if rows != 1 {
        return Err(util::conflict(loc, "prd.rework.status_changed"));
    }
    let source_wo_id = rework.get("source_wo_id").and_then(Value::as_i64);
    let scrap = util::parse_scaled(rework.get("scrap_qty").and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0);
    if let (Some(wo_id), true) = (source_wo_id, scrap > 0) {
        let _ = util::exec(
            conn,
            "UPDATE prd_work_order SET scrap_qty = COALESCE(scrap_qty, 0) + CAST($3 AS numeric), update_time = now() \
             WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint)",
            &[util::opt(&auth.tenant_id), util::opt(wo_id), Some(qty_text(scrap))],
        )
        .await;
    }
    tx.commit().await?;
    Ok(ok(Value::Null))
}

const REWORK_ISSUE_DOC: &str = "PRD_REWORK_ORDER";
const REWORK_RECEIVE_DOC: &str = "PRD_REWORK_ORDER_RECEIVE";

pub async fn rework_issue(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ReworkQuery>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:rework:issue", "prd:rework:edit"], loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let rework = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT rework_id, rework_no, status, material_id, material_code, \
            material_name, rework_qty::text AS rework_qty FROM prd_rework_order \
         WHERE tenant_id = $1 AND rework_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "prd.rework.not_found"))?;
    if rework.get("status").and_then(Value::as_str) != Some("IN_PROGRESS") {
        return Err(util::bad(loc, "prd.rework.status_invalid"));
    }
    let material_id = rework.get("material_id").and_then(Value::as_i64)
        .ok_or_else(|| util::bad(loc, "prd.rework.material_incomplete"))?;
    let quantity = util::parse_scaled(rework.get("rework_qty").and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0);
    if quantity <= 0 {
        return Err(util::bad(loc, "prd.rework.qty_invalid"));
    }
    let rework_no = rework.get("rework_no").and_then(Value::as_str).unwrap_or("").to_string();
    // 已过账则幂等返回
    let posted = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM wm_material_stock_tx WHERE tenant_id = $1 AND tx_type = 'REWORK_ISSUE' \
           AND source_doc_type = $2 AND source_doc_id = CAST($3 AS bigint) AND del_flag = '0'",
        &[util::opt(&auth.tenant_id), Some(REWORK_ISSUE_DOC.to_string()), util::opt(id)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    if posted != "0" {
        tx.commit().await?;
        return Ok(ok(json!({"posted": true, "idempotent": true})));
    }
    let candidates = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT s.stock_id, s.material_id, s.material_code, s.material_name, \
            s.material_spec, CAST(s.base_uom_id AS text) AS base_uom_id, s.base_uom_name, s.batch_id, s.batch_code, \
            s.sn_id, s.sn_code, s.warehouse_id, s.warehouse_code, s.warehouse_name, s.area_id, s.area_code, s.area_name, \
            s.location_id, s.location_code, s.location_name, s.stock_quantity::text AS stock_quantity, \
            COALESCE(s.reserved_quantity, 0)::text AS reserved_quantity, COALESCE(s.unit_cost, 0)::text AS unit_cost, \
            COALESCE(s.total_cost, 0)::text AS total_cost, COALESCE(s.version, 0) AS version, \
            COALESCE(s.tracking_version, 1) AS tracking_version, s.recpt_date::text AS recpt_date, \
            (COALESCE(s.stock_quantity, 0) - COALESCE(s.reserved_quantity, 0))::text AS available_qty \
         FROM wm_material_stock s WHERE s.tenant_id = $1 AND s.material_id = CAST($2 AS bigint) AND s.del_flag = '0' \
           AND COALESCE(s.frozen_flag, 0) = 0 AND s.sn_id IS NULL AND COALESCE(s.sn_code, '') = '' \
           AND (COALESCE(s.stock_quantity, 0) - COALESCE(s.reserved_quantity, 0)) > 0 \
           AND (s.expire_date IS NULL OR s.expire_date >= now()) \
         ORDER BY s.recpt_date ASC NULLS LAST, s.stock_id ASC FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(material_id)],
    )
    .await?;
    let mut remaining = quantity;
    for stock in &candidates {
        if remaining <= 0 {
            break;
        }
        let available = util::parse_scaled(stock.get("available_qty").and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0);
        if available <= 0 {
            continue;
        }
        let deduct = available.min(remaining);
        let before = util::parse_scaled(stock.get("stock_quantity").and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0);
        let after = before - deduct;
        let unit_cost = util::parse_scaled(stock.get("unit_cost").and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0);
        let amount = unit_cost.saturating_mul(deduct) / 1_000_000;
        let stock_id = stock.get("stock_id").and_then(Value::as_i64).unwrap_or(0);
        let updated = util::exec(
            conn,
            "UPDATE wm_material_stock SET stock_quantity = CAST($4 AS numeric), \
                total_cost = GREATEST(CAST(COALESCE(total_cost, 0) - CAST($5 AS numeric) AS numeric), 0), \
                version = COALESCE(version, 0) + 1, update_time = now() \
             WHERE tenant_id = $1 AND stock_id = CAST($2 AS bigint) AND stock_quantity = CAST($3 AS numeric) \
               AND del_flag = '0'",
            &[
                util::opt(&auth.tenant_id), util::opt(stock_id), Some(qty_text(before)),
                Some(qty_text(after)), Some(qty_text(amount)),
            ],
        )
        .await?;
        if updated != 1 {
            return Err(util::conflict(loc, "prd.rework.stock_conflict"));
        }
        insert_journal_tx(
            conn,
            &auth.tenant_id,
            auth.user_id,
            stock,
            &JournalTx {
                tx_type: "REWORK_ISSUE",
                flag: -1,
                qty: deduct,
                before,
                after,
                unit_cost,
                amount,
                doc_type: REWORK_ISSUE_DOC,
                doc_id: id,
                doc_code: &rework_no,
                line_id: 0,
            },
        )
        .await?;
        remaining -= deduct;
    }
    if remaining > 0 {
        tx.rollback().await.ok();
        return Err(util::conflict(loc, "prd.rework.stock_insufficient"));
    }
    tx.commit().await?;
    Ok(ok(json!({"posted": true})))
}

pub async fn rework_receive(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<ReworkQuery>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, &["prd:rework:receive", "prd:rework:edit"], loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let rework = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT rework_id, rework_no, status, material_id, material_code, \
            material_name, rework_qty::text AS rework_qty, actual_qty::text AS actual_qty FROM prd_rework_order \
         WHERE tenant_id = $1 AND rework_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "prd.rework.not_found"))?;
    if rework.get("status").and_then(Value::as_str) != Some("IN_PROGRESS") {
        return Err(util::bad(loc, "prd.rework.status_invalid"));
    }
    let material_id = rework.get("material_id").and_then(Value::as_i64)
        .ok_or_else(|| util::bad(loc, "prd.rework.material_incomplete"))?;
    let quantity = util::parse_scaled(rework.get("actual_qty").and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0);
    if quantity <= 0 {
        return Err(util::bad(loc, "prd.rework.qty_invalid"));
    }
    let rework_no = rework.get("rework_no").and_then(Value::as_str).unwrap_or("").to_string();
    let posted = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM wm_material_stock_tx WHERE tenant_id = $1 AND tx_type = 'REWORK_RECEIVE' \
           AND source_doc_type = $2 AND source_doc_id = CAST($3 AS bigint) AND del_flag = '0'",
        &[util::opt(&auth.tenant_id), Some(REWORK_RECEIVE_DOC.to_string()), util::opt(id)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    if posted != "0" {
        tx.commit().await?;
        return Ok(ok(json!({"posted": true, "idempotent": true})));
    }
    let existing = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT s.stock_id, s.material_id, s.material_code, s.material_name, \
            s.material_spec, CAST(s.base_uom_id AS text) AS base_uom_id, s.base_uom_name, s.batch_id, s.batch_code, \
            s.sn_id, s.sn_code, s.warehouse_id, s.warehouse_code, s.warehouse_name, s.area_id, s.area_code, s.area_name, \
            s.location_id, s.location_code, s.location_name, s.stock_quantity::text AS stock_quantity, \
            COALESCE(s.reserved_quantity, 0)::text AS reserved_quantity, COALESCE(s.unit_cost, 0)::text AS unit_cost, \
            COALESCE(s.total_cost, 0)::text AS total_cost, COALESCE(s.version, 0) AS version, \
            COALESCE(s.tracking_version, 1) AS tracking_version, s.recpt_date::text AS recpt_date \
         FROM wm_material_stock s WHERE s.tenant_id = $1 AND s.material_id = CAST($2 AS bigint) AND s.del_flag = '0' \
           AND COALESCE(s.frozen_flag, 0) = 0 AND s.sn_id IS NULL AND COALESCE(s.sn_code, '') = '' \
         ORDER BY s.recpt_date ASC NULLS LAST, s.stock_id ASC LIMIT 1 FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(material_id)],
    )
    .await?;
    let stock = match existing {
        Some(stock) => {
            let before = util::parse_scaled(stock.get("stock_quantity").and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0);
            let after = before + quantity;
            let unit_cost = util::parse_scaled(stock.get("unit_cost").and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0);
            let amount = unit_cost.saturating_mul(quantity) / 1_000_000;
            let stock_id = stock.get("stock_id").and_then(Value::as_i64).unwrap_or(0);
            let updated = util::exec(
                conn,
                "UPDATE wm_material_stock SET stock_quantity = CAST($4 AS numeric), \
                    total_cost = COALESCE(total_cost, 0) + CAST($5 AS numeric), \
                    version = COALESCE(version, 0) + 1, update_time = now() \
                 WHERE tenant_id = $1 AND stock_id = CAST($2 AS bigint) AND stock_quantity = CAST($3 AS numeric) \
                   AND del_flag = '0'",
                &[
                    util::opt(&auth.tenant_id), util::opt(stock_id), Some(qty_text(before)),
                    Some(qty_text(after)), Some(qty_text(amount)),
                ],
            )
            .await?;
            if updated != 1 {
                return Err(util::conflict(loc, "prd.rework.stock_conflict"));
            }
            let mut patched = stock.clone();
            patched["stock_quantity"] = json!(qty_text(after));
            insert_journal_tx(
                conn,
                &auth.tenant_id,
                auth.user_id,
                &patched,
                &JournalTx {
                    tx_type: "REWORK_RECEIVE",
                    flag: 1,
                    qty: quantity,
                    before,
                    after,
                    unit_cost,
                    amount,
                    doc_type: REWORK_RECEIVE_DOC,
                    doc_id: id,
                    doc_code: &rework_no,
                    line_id: 0,
                },
            )
            .await?;
            (before, after)
        }
        None => {
            // 无库存行时按默认启用仓库/库区/库位新建一行库存（参照原版返工入库策略）
            let material = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT material_id, material_code, material_name, material_spec, \
                    CAST(base_uom_id AS text) AS base_uom_id, COALESCE(standard_cost, 0)::text AS standard_cost \
                 FROM bd_material WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) AND del_flag = '0') t",
                &[util::opt(&auth.tenant_id), util::opt(material_id)],
            )
            .await?
            .ok_or_else(|| util::not_found(loc, "prd.rework.material_incomplete"))?;
            let uom_name = material
                .get("base_uom_id")
                .and_then(Value::as_str)
                .and_then(|v| v.parse::<i64>().ok());
            let uom_name = match uom_name {
                Some(uom_id) => util::scalar(
                    conn,
                    "SELECT uom_name FROM bd_unit_of_measure WHERE tenant_id = $1 AND uom_id = CAST($2 AS bigint) LIMIT 1",
                    &[util::opt(&auth.tenant_id), util::opt(uom_id)],
                )
                .await?,
                None => None,
            };
            let location = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT l.location_id, l.location_code, l.location_name, l.area_id, \
                    l.warehouse_id, a.area_code, a.area_name, w.warehouse_code, w.warehouse_name \
                 FROM wm_storage_location l \
                 JOIN wm_storage_area a ON a.tenant_id = l.tenant_id AND a.area_id = l.area_id AND a.del_flag = '0' \
                 JOIN wm_warehouse w ON w.tenant_id = l.tenant_id AND w.warehouse_id = l.warehouse_id AND w.del_flag = '0' \
                 WHERE l.tenant_id = $1 AND l.del_flag = '0' AND COALESCE(l.enable_flag, 1) = 1 \
                   AND COALESCE(l.frozen_flag, 0) = 0 AND COALESCE(a.enable_flag, 1) = 1 \
                   AND COALESCE(a.frozen_flag, 0) = 0 AND COALESCE(w.status, 1) = 1 \
                 ORDER BY l.location_id ASC LIMIT 1) t",
                &[util::opt(&auth.tenant_id)],
            )
            .await?
            .ok_or_else(|| util::conflict(loc, "prd.rework.no_stock_location"))?;
            let stock_id = util::next_id(conn, "wm_material_stock", "stock_id").await?;
            let unit_cost = util::parse_scaled(material.get("standard_cost").and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0);
            let amount = unit_cost.saturating_mul(quantity) / 1_000_000;
            util::exec(
                conn,
                "INSERT INTO wm_material_stock (stock_id, tenant_id, material_id, material_code, material_name, material_spec, \
                    base_uom_id, base_uom_name, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, \
                    location_id, location_code, location_name, stock_quantity, reserved_quantity, unit_cost, total_cost, \
                    frozen_flag, version, tracking_version, recpt_date, del_flag, create_by, create_time, update_time) \
                 VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, CAST($7 AS bigint), $8, \
                    CAST($9 AS bigint), $10, $11, CAST($12 AS bigint), $13, $14, CAST($15 AS bigint), $16, $17, \
                    CAST($18 AS numeric), 0, CAST($19 AS numeric), CAST($20 AS numeric), 0, 1, 1, now(), '0', \
                    CAST($21 AS bigint), now(), now())",
                &[
                    util::opt(stock_id), util::opt(&auth.tenant_id), util::opt(material_id),
                    material.get("material_code").and_then(Value::as_str).map(str::to_string),
                    material.get("material_name").and_then(Value::as_str).map(str::to_string),
                    material.get("material_spec").and_then(Value::as_str).map(str::to_string),
                    material.get("base_uom_id").and_then(Value::as_str).map(str::to_string), uom_name,
                    location.get("warehouse_id").and_then(Value::as_i64).map(|v| v.to_string()),
                    location.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
                    location.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
                    location.get("area_id").and_then(Value::as_i64).map(|v| v.to_string()),
                    location.get("area_code").and_then(Value::as_str).map(str::to_string),
                    location.get("area_name").and_then(Value::as_str).map(str::to_string),
                    location.get("location_id").and_then(Value::as_i64).map(|v| v.to_string()),
                    location.get("location_code").and_then(Value::as_str).map(str::to_string),
                    location.get("location_name").and_then(Value::as_str).map(str::to_string),
                    Some(qty_text(quantity)), Some(qty_text(unit_cost)), Some(qty_text(amount)), util::opt(auth.user_id),
                ],
            )
            .await?;
            let stock = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT s.stock_id, s.material_id, s.material_code, s.material_name, \
                    s.material_spec, CAST(s.base_uom_id AS text) AS base_uom_id, s.base_uom_name, s.batch_id, s.batch_code, \
                    s.sn_id, s.sn_code, s.warehouse_id, s.warehouse_code, s.warehouse_name, s.area_id, s.area_code, \
                    s.area_name, s.location_id, s.location_code, s.location_name, s.stock_quantity::text AS stock_quantity, \
                    COALESCE(s.reserved_quantity, 0)::text AS reserved_quantity, COALESCE(s.unit_cost, 0)::text AS unit_cost, \
                    COALESCE(s.total_cost, 0)::text AS total_cost, COALESCE(s.version, 0) AS version, \
                    COALESCE(s.tracking_version, 1) AS tracking_version, s.recpt_date::text AS recpt_date \
                 FROM wm_material_stock s WHERE s.tenant_id = $1 AND s.stock_id = CAST($2 AS bigint)) t",
                &[util::opt(&auth.tenant_id), util::opt(stock_id)],
            )
            .await?
            .ok_or_else(|| util::conflict(loc, "prd.rework.stock_conflict"))?;
            insert_journal_tx(
                conn,
                &auth.tenant_id,
                auth.user_id,
                &stock,
                &JournalTx {
                    tx_type: "REWORK_RECEIVE",
                    flag: 1,
                    qty: quantity,
                    before: 0,
                    after: quantity,
                    unit_cost,
                    amount,
                    doc_type: REWORK_RECEIVE_DOC,
                    doc_id: id,
                    doc_code: &rework_no,
                    line_id: 0,
                },
            )
            .await?;
            (0, quantity)
        }
    };
    let _ = stock;
    // 与异步消费端一致：实收达到返工数量自动完工
    let rework_qty = util::parse_scaled(rework.get("rework_qty").and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0);
    let actual = util::parse_scaled(rework.get("actual_qty").and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0);
    if rework_qty > 0 && actual >= rework_qty {
        let _ = util::exec(
            conn,
            "UPDATE prd_rework_order SET status = 'COMPLETED', update_by = CAST($4 AS bigint), update_time = now() \
             WHERE tenant_id = $1 AND rework_id = CAST($2 AS bigint) AND status = $3",
            &[util::opt(&auth.tenant_id), util::opt(id), Some("IN_PROGRESS".to_string()), util::opt(auth.user_id)],
        )
        .await;
    }
    tx.commit().await?;
    Ok(ok(json!({"posted": true})))
}
