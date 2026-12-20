//! 仓储完整版：盘点（wm_stock_taking_plan / wm_stock_taking_line）与库存预警（wm_stock_alert）。
//! 盘点：新建草稿 → 载入当前库存生成盘点行（book_quantity）→ 录入实盘数（actual_quantity / difference_quantity）
//! → 过账（按差异调整 wm_material_stock 并写 STOCK_ADJUST 流水，计划置 COMPLETED）；草稿可取消/修改/删除。
//! 预警：手工维护安全库存/上下限与类型级别；处理动作置 handled_flag=1；可删除。

use std::collections::HashMap;

use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use hede_ERP_common::i18n::Locale;
use hede_ERP_common::ApiEnvelope;
use serde_json::{json, Value};
use sqlx::PgConnection;

use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;

use super::bill::{camel, Kind};
use super::util::{self, ListQuery};

fn text_of(body: &Value, key: &str) -> Option<String> {
    let camel_key = camel(key);
    let raw = body.get(&camel_key).or_else(|| body.get(key));
    match raw {
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        Some(Value::Number(number)) => Some(number.to_string()),
        _ => None,
    }
}

fn decimal_of(body: &Value, key: &str, kind: &Kind) -> Option<String> {
    let text = text_of(body, key)?;
    match kind {
        Kind::Int => text.parse::<i64>().ok().map(|v| v.to_string()),
        _ => util::parse_scaled(&text, 6).map(|v| util::format_scaled(v, 6)),
    }
}

// ---------------------------------------------------------------------------
// 盘点计划
// ---------------------------------------------------------------------------

const PLAN_SELECT: &str = "SELECT row_to_json(t)::text FROM ( \
    SELECT p.plan_id, p.plan_code, p.plan_name, p.warehouse_id, p.warehouse_code, p.warehouse_name, \
           p.planned_date, p.status, p.remark, p.create_time, \
           (SELECT COUNT(*) FROM wm_stock_taking_line l WHERE l.plan_id = p.plan_id AND l.del_flag = '0') AS line_count \
    FROM wm_stock_taking_plan p WHERE p.del_flag = '0' AND p.plan_id = CAST($1 AS bigint)) t";

const PLAN_LINE_SELECT: &str = "SELECT row_to_json(t)::text FROM ( \
    SELECT line_id, plan_id, material_id, material_code, material_name, material_spec, base_uom_name, \
           location_code, book_quantity, actual_quantity, difference_quantity, status, remark \
    FROM wm_stock_taking_line WHERE plan_id = CAST($1 AS bigint) AND del_flag = '0' ORDER BY line_id) t";

async fn plan_detail(conn: &mut PgConnection, locale: Locale, plan_id: i64) -> Result<Value, ApiError> {
    let mut row = util::one(conn, PLAN_SELECT, &[util::opt(plan_id)])
        .await?
        .ok_or_else(|| util::not_found(locale, "bill.not_found"))?;
    row["lines"] = Value::Array(util::rows(conn, PLAN_LINE_SELECT, &[util::opt(plan_id)]).await?);
    Ok(row)
}

async fn plan_status(conn: &mut PgConnection, locale: Locale, plan_id: i64) -> Result<String, ApiError> {
    util::scalar(
        conn,
        "SELECT status::text FROM wm_stock_taking_plan WHERE plan_id = CAST($1 AS bigint) AND del_flag = '0'",
        &[util::opt(plan_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "bill.not_found"))
}

pub async fn count_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let status = query.status();
    let mut conn = state.pool.acquire().await?;
    const FILTER: &str = "(CAST($1 AS text) IS NULL OR p.plan_code ILIKE '%' || $1 || '%' OR p.plan_name ILIKE '%' || $1 || '%' OR p.warehouse_name ILIKE '%' || $1 || '%' OR p.remark ILIKE '%' || $1 || '%') \
        AND (CAST($2 AS text) IS NULL OR p.status = $2)";
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM wm_stock_taking_plan p WHERE p.del_flag = '0' AND {FILTER}"),
        &[kw.clone(), status.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT p.plan_id, p.plan_code, p.plan_name, p.warehouse_id, p.warehouse_code, p.warehouse_name, \
            p.planned_date, p.status, p.remark, p.create_time, \
            (SELECT COUNT(*) FROM wm_stock_taking_line l WHERE l.plan_id = p.plan_id AND l.del_flag = '0') AS line_count \
         FROM wm_stock_taking_plan p WHERE p.del_flag = '0' AND {FILTER} ORDER BY p.plan_id DESC \
         LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t"
    );
    let items = util::rows(
        &mut conn,
        &sql,
        &[kw, status, util::opt(page_size), util::opt((page - 1) * page_size)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "items": items,
        "total": total,
        "page": page,
        "page_size": page_size,
    }))))
}

pub async fn count_get(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(plan_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    Ok(Json(ApiEnvelope::ok(plan_detail(&mut conn, locale, plan_id).await?)))
}

async fn plan_fields(conn: &mut PgConnection, locale: Locale, body: &Value) -> Result<Vec<Option<String>>, ApiError> {
    let plan_name = text_of(body, "plan_name").ok_or_else(|| util::bad(locale, "bill.required"))?;
    let warehouse_id = text_of(body, "warehouse_id")
        .and_then(|text| text.parse::<i64>().ok())
        .ok_or_else(|| util::bad(locale, "bill.required"))?;
    let Some(wh) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT warehouse_code, warehouse_name FROM wm_warehouse WHERE warehouse_id = CAST($1 AS bigint)) t",
        &[util::opt(warehouse_id)],
    )
    .await?
    else {
        return Err(util::bad(locale, "bill.lookup_invalid"));
    };
    let planned_date = util::resolve_date(locale, text_of(body, "planned_date").as_deref())?;
    let remark = text_of(body, "remark").unwrap_or_default();
    Ok(vec![
        Some(plan_name),
        Some(warehouse_id.to_string()),
        wh.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
        wh.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
        Some(planned_date),
        Some(remark),
    ])
}

pub async fn count_create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let values = plan_fields(conn, locale, &body).await?;
    let plan_id = util::next_id(conn, "wm_stock_taking_plan", "plan_id").await?;
    let prefix = format!("ST{}", chrono::Utc::now().format("%Y%m%d"));
    let plan_code = util::next_doc_no(conn, "wm_stock_taking_plan", "plan_code", &prefix).await?;
    util::exec(
        conn,
        "INSERT INTO wm_stock_taking_plan (plan_id, plan_code, plan_name, warehouse_id, warehouse_code, warehouse_name, planned_date, status, remark, tenant_id, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, $6, CAST($7 AS timestamptz), 'DRAFT', $8, $9, 1, now(), '0')",
        &[
            util::opt(plan_id),
            util::opt(plan_code),
            values[0].clone(),
            values[1].clone(),
            values[2].clone(),
            values[3].clone(),
            values[4].clone(),
            values[5].clone(),
            util::opt(&auth.tenant_id),
        ],
    )
    .await?;
    let row = plan_detail(conn, locale, plan_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn count_update(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(plan_id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    if plan_status(conn, locale, plan_id).await? != "DRAFT" {
        return Err(util::bad(locale, "bill.locked"));
    }
    let current = plan_detail(conn, locale, plan_id).await?;
    let pick = |key: &str, snake: &str, current_value: Option<&Value>| -> Value {
        body.get(key)
            .or_else(|| body.get(snake))
            .cloned()
            .or_else(|| current_value.cloned())
            .unwrap_or(Value::Null)
    };
    let mut merged_map = serde_json::Map::new();
    merged_map.insert("plan_name".into(), pick("planName", "plan_name", current.get("plan_name")));
    merged_map.insert("warehouse_id".into(), pick("warehouseId", "warehouse_id", current.get("warehouse_id")));
    merged_map.insert("planned_date".into(), pick("plannedDate", "planned_date", current.get("planned_date")));
    merged_map.insert("remark".into(), pick("remark", "remark", current.get("remark")));
    let merged = Value::Object(merged_map);
    let values = plan_fields(conn, locale, &merged).await?;
    util::exec(
        conn,
        "UPDATE wm_stock_taking_plan SET plan_name = $2, warehouse_id = CAST($3 AS bigint), warehouse_code = $4, warehouse_name = $5, planned_date = CAST($6 AS timestamptz), remark = $7, update_time = now() WHERE plan_id = CAST($1 AS bigint)",
        &[
            util::opt(plan_id),
            values[0].clone(),
            values[1].clone(),
            values[2].clone(),
            values[3].clone(),
            values[4].clone(),
            values[5].clone(),
        ],
    )
    .await?;
    let row = plan_detail(conn, locale, plan_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn count_remove(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(plan_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    if plan_status(conn, locale, plan_id).await? != "DRAFT" {
        return Err(util::bad(locale, "bill.locked"));
    }
    util::exec(
        conn,
        "UPDATE wm_stock_taking_plan SET del_flag = '1', update_time = now() WHERE plan_id = CAST($1 AS bigint)",
        &[util::opt(plan_id)],
    )
    .await?;
    util::exec(
        conn,
        "UPDATE wm_stock_taking_line SET del_flag = '1', update_time = now() WHERE plan_id = CAST($1 AS bigint) AND del_flag = '0'",
        &[util::opt(plan_id)],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": 1 }))))
}

/// 载入当前库存生成盘点行（清空已有草稿行）：按物料 + 库位汇总 wm_material_stock.stock_quantity > 0。
pub async fn count_load(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(plan_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    if plan_status(conn, locale, plan_id).await? != "DRAFT" {
        return Err(util::bad(locale, "bill.invalid_status"));
    }
    let current = plan_detail(conn, locale, plan_id).await?;
    let warehouse_id = current.get("warehouse_id").and_then(util::value_as_i64).unwrap_or(0);
    util::exec(
        conn,
        "UPDATE wm_stock_taking_line SET del_flag = '1', update_time = now() WHERE plan_id = CAST($1 AS bigint) AND del_flag = '0'",
        &[util::opt(plan_id)],
    )
    .await?;
    let stocks = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT material_id, material_code, material_name, material_spec, base_uom_name, COALESCE(location_code, '') AS location_code, \
                   SUM(stock_quantity)::text AS qty, MIN(stock_id) AS stock_id \
            FROM wm_material_stock WHERE del_flag = '0' AND warehouse_id = CAST($1 AS bigint) AND tenant_id = $2 AND stock_quantity > 0 \
            GROUP BY material_id, material_code, material_name, material_spec, base_uom_name, COALESCE(location_code, '') \
            ORDER BY material_id, location_code) t",
        &[util::opt(warehouse_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    let mut next_line_id = util::next_id(conn, "wm_stock_taking_line", "line_id").await?;
    for stock in &stocks {
        let material_id = stock.get("material_id").and_then(util::value_as_i64).unwrap_or(0);
        let qty_text = stock.get("qty").and_then(Value::as_str).unwrap_or("0");
        let qty = util::parse_scaled(qty_text, 6).unwrap_or(0);
        let location_code = stock.get("location_code").and_then(Value::as_str).unwrap_or("");
        let location = if location_code.is_empty() { None } else { Some(location_code.to_string()) };
        util::exec(
            conn,
            "INSERT INTO wm_stock_taking_line (line_id, plan_id, material_id, material_code, material_name, material_spec, base_uom_name, \
             location_code, stock_id, book_quantity, actual_quantity, difference_quantity, status, tenant_id, create_by, create_time, del_flag) \
             VALUES (CAST($1 AS bigint), CAST($2 AS bigint), CAST($3 AS bigint), $4, $5, $6, $7, $8, CAST($9 AS bigint), \
             CAST($10 AS numeric), CAST($10 AS numeric), 0, 'PENDING', $11, 1, now(), '0')",
            &[
                util::opt(next_line_id),
                util::opt(plan_id),
                util::opt(material_id),
                stock.get("material_code").and_then(Value::as_str).map(str::to_string),
                stock.get("material_name").and_then(Value::as_str).map(str::to_string),
                stock.get("material_spec").and_then(Value::as_str).map(str::to_string),
                stock.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
                location,
                stock.get("stock_id").and_then(util::value_as_i64).map(|v| v.to_string()),
                util::opt(util::format_scaled(qty, 6)),
                util::opt(&auth.tenant_id),
            ],
        )
        .await?;
        next_line_id += 1;
    }
    let row = plan_detail(conn, locale, plan_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

/// 保存实盘数量：difference_quantity = actual_quantity - book_quantity。
pub async fn count_save_lines(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(plan_id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    if plan_status(conn, locale, plan_id).await? != "DRAFT" {
        return Err(util::bad(locale, "bill.locked"));
    }
    let Some(items) = body.get("lines").and_then(Value::as_array) else {
        return Err(util::bad(locale, "bill.lines_required"));
    };
    for item in items {
        let Some(line_id) = item.get("lineId").or_else(|| item.get("line_id")).and_then(util::value_as_i64) else {
            return Err(util::bad(locale, "bill.line_invalid"));
        };
        let raw = item
            .get("actualQuantity")
            .or_else(|| item.get("actual_quantity"))
            .and_then(|v| match v {
                Value::String(text) => Some(text.trim().to_string()),
                Value::Number(number) => Some(number.to_string()),
                _ => None,
            })
            .unwrap_or_default();
        let actual = util::parse_scaled(&raw, 6).ok_or_else(|| util::bad(locale, "bill.line_invalid"))?;
        if actual < 0 {
            return Err(util::bad(locale, "bill.line_invalid"));
        }
        let book_text = util::scalar(
            conn,
            "SELECT book_quantity::text FROM wm_stock_taking_line WHERE line_id = CAST($1 AS bigint) AND plan_id = CAST($2 AS bigint) AND del_flag = '0'",
            &[util::opt(line_id), util::opt(plan_id)],
        )
        .await?
        .ok_or_else(|| util::not_found(locale, "bill.not_found"))?;
        let book = util::parse_scaled(&book_text, 6).unwrap_or(0);
        let diff = actual - book;
        util::exec(
            conn,
            "UPDATE wm_stock_taking_line SET actual_quantity = CAST($2 AS numeric), difference_quantity = CAST($3 AS numeric), update_time = now() WHERE line_id = CAST($1 AS bigint)",
            &[
                util::opt(line_id),
                util::opt(util::format_scaled(actual, 6)),
                util::opt(util::format_scaled(diff, 6)),
            ],
        )
        .await?;
    }
    let row = plan_detail(conn, locale, plan_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

/// 盘点过账：逐行按差异调整库存并写 STOCK_ADJUST 流水；计划置 COMPLETED。
pub async fn count_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(plan_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let current = plan_detail(conn, locale, plan_id).await?;
    if current.get("status").and_then(Value::as_str) != Some("DRAFT") {
        return Err(util::bad(locale, "bill.invalid_status"));
    }
    let lines = current.get("lines").and_then(Value::as_array).cloned().unwrap_or_default();
    if lines.is_empty() {
        return Err(util::bad(locale, "wm.lines_required"));
    }
    let plan_code = current.get("plan_code").and_then(Value::as_str).unwrap_or("").to_string();
    let warehouse_id = current.get("warehouse_id").and_then(util::value_as_i64).unwrap_or(0);
    let warehouse_code = current.get("warehouse_code").and_then(Value::as_str).map(str::to_string);
    let warehouse_name = current.get("warehouse_name").and_then(Value::as_str).map(str::to_string);
    for line in &lines {
        let diff_text = line
            .get("difference_quantity")
            .and_then(|v| match v {
                Value::String(text) => Some(text.clone()),
                Value::Number(number) => Some(number.to_string()),
                _ => None,
            })
            .unwrap_or_else(|| "0".to_string());
        let diff = util::parse_scaled(&diff_text, 6).unwrap_or(0);
        let line_id = line.get("line_id").and_then(util::value_as_i64).unwrap_or(0);
        if diff == 0 {
            util::exec(
                conn,
                "UPDATE wm_stock_taking_line SET status = 'MATCHED', update_time = now() WHERE line_id = CAST($1 AS bigint)",
                &[util::opt(line_id)],
            )
            .await?;
            continue;
        }
        let material_id = line.get("material_id").and_then(util::value_as_i64).unwrap_or(0);
        let material_code = line.get("material_code").and_then(Value::as_str).unwrap_or("").to_string();
        let material_name = line.get("material_name").and_then(Value::as_str).map(str::to_string);
        let material_spec = line.get("material_spec").and_then(Value::as_str).map(str::to_string);
        let base_uom_name = line.get("base_uom_name").and_then(Value::as_str).map(str::to_string);
        let location_code = line.get("location_code").and_then(Value::as_str).map(str::to_string);
        if diff > 0 {
            let existing = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT stock_id, COALESCE(stock_quantity, 0)::text AS q FROM wm_material_stock \
                 WHERE del_flag = '0' AND material_id = CAST($1 AS bigint) AND warehouse_id = CAST($2 AS bigint) ORDER BY stock_id LIMIT 1) t",
                &[util::opt(material_id), util::opt(warehouse_id)],
            )
            .await?;
            let (stock_id, before) = match existing {
                Some(row) => {
                    let sid = row.get("stock_id").and_then(util::value_as_i64).unwrap_or(0);
                    let before = row
                        .get("q")
                        .and_then(Value::as_str)
                        .and_then(|text| util::parse_scaled(text, 6))
                        .unwrap_or(0);
                    util::exec(
                        conn,
                        "UPDATE wm_material_stock SET stock_quantity = CAST($2 AS numeric), update_time = now() WHERE stock_id = CAST($1 AS bigint)",
                        &[util::opt(sid), util::opt(util::format_scaled(before + diff, 6))],
                    )
                    .await?;
                    (sid, before)
                }
                None => {
                    let sid = util::next_id(conn, "wm_material_stock", "stock_id").await?;
                    util::exec(
                        conn,
                        "INSERT INTO wm_material_stock (stock_id, material_id, material_code, material_name, material_spec, base_uom_name, \
                         warehouse_id, warehouse_code, warehouse_name, location_code, stock_quantity, reserved_quantity, tenant_id, create_dept, create_by, create_time, del_flag) \
                         VALUES (CAST($1 AS bigint), CAST($2 AS bigint), $3, $4, $5, $6, CAST($7 AS bigint), $8, $9, $10, 0, 0, $11, 103, 1, now(), '0')",
                        &[
                            util::opt(sid),
                            util::opt(material_id),
                            util::opt(&material_code),
                            material_name.clone(),
                            material_spec.clone(),
                            base_uom_name.clone(),
                            util::opt(warehouse_id),
                            warehouse_code.clone(),
                            warehouse_name.clone(),
                            location_code.clone(),
                            util::opt(&auth.tenant_id),
                        ],
                    )
                    .await?;
                    (sid, 0)
                }
            };
            let after = before + diff;
            let tx_id = util::next_id(conn, "wm_material_stock_tx", "tx_id").await?;
            util::exec(
                conn,
                "INSERT INTO wm_material_stock_tx (tx_id, tx_type, material_id, material_code, material_name, material_spec, base_uom_name, \
                 warehouse_id, warehouse_code, warehouse_name, source_doc_type, source_doc_id, source_doc_code, source_doc_line_id, \
                 material_stock_id, tx_flag, tx_quantity, before_quantity, after_quantity, tx_date, erp_date, tenant_id, create_by, create_time, del_flag) \
                 VALUES (CAST($1 AS bigint), 'STOCK_ADJUST', CAST($2 AS bigint), $3, $4, $5, $6, CAST($7 AS bigint), $8, $9, 'WM_STOCK_TAKING', \
                 CAST($10 AS bigint), $11, CAST($12 AS bigint), CAST($13 AS bigint), 1, CAST($14 AS numeric), CAST($15 AS numeric), CAST($16 AS numeric), now(), now(), $17, 1, now(), '0')",
                &[
                    util::opt(tx_id),
                    util::opt(material_id),
                    util::opt(&material_code),
                    material_name.clone(),
                    material_spec.clone(),
                    base_uom_name.clone(),
                    util::opt(warehouse_id),
                    warehouse_code.clone(),
                    warehouse_name.clone(),
                    util::opt(plan_id),
                    util::opt(&plan_code),
                    util::opt(line_id),
                    util::opt(stock_id),
                    util::opt(util::format_scaled(diff, 6)),
                    util::opt(util::format_scaled(before, 6)),
                    util::opt(util::format_scaled(after, 6)),
                    util::opt(&auth.tenant_id),
                ],
            )
            .await?;
        } else {
            let need = -diff;
            let available_text = util::scalar(
                conn,
                "SELECT COALESCE(SUM(stock_quantity - COALESCE(reserved_quantity, 0)), 0)::text FROM wm_material_stock \
                 WHERE del_flag = '0' AND material_id = CAST($1 AS bigint) AND warehouse_id = CAST($2 AS bigint)",
                &[util::opt(material_id), util::opt(warehouse_id)],
            )
            .await?
            .unwrap_or_else(|| "0".to_string());
            let available = util::parse_scaled(&available_text, 6).unwrap_or(0);
            if available < need {
                return Err(util::bad_msg(
                    locale,
                    "wm.stock_insufficient",
                    &format!("{material_code} {material_name}", material_name = material_name.clone().unwrap_or_default()),
                ));
            }
            let stocks = util::rows(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT stock_id, COALESCE(stock_quantity, 0)::text AS stock_quantity, \
                    COALESCE(reserved_quantity, 0)::text AS reserved_quantity FROM wm_material_stock \
                 WHERE del_flag = '0' AND material_id = CAST($1 AS bigint) AND warehouse_id = CAST($2 AS bigint) AND stock_quantity > 0 ORDER BY stock_id) t",
                &[util::opt(material_id), util::opt(warehouse_id)],
            )
            .await?;
            let mut remaining = need;
            for stock in &stocks {
                if remaining <= 0 {
                    break;
                }
                let stock_id = stock.get("stock_id").and_then(util::value_as_i64).unwrap_or(0);
                let before = stock.get("stock_quantity").and_then(Value::as_str).and_then(|t| util::parse_scaled(t, 6)).unwrap_or(0);
                let reserved = stock.get("reserved_quantity").and_then(Value::as_str).and_then(|t| util::parse_scaled(t, 6)).unwrap_or(0);
                let usable = before - reserved;
                if usable <= 0 {
                    continue;
                }
                let take = if usable < remaining { usable } else { remaining };
                let after = before - take;
                util::exec(
                    conn,
                    "UPDATE wm_material_stock SET stock_quantity = CAST($2 AS numeric), update_time = now() WHERE stock_id = CAST($1 AS bigint)",
                    &[util::opt(stock_id), util::opt(util::format_scaled(after, 6))],
                )
                .await?;
                let tx_id = util::next_id(conn, "wm_material_stock_tx", "tx_id").await?;
                util::exec(
                    conn,
                    "INSERT INTO wm_material_stock_tx (tx_id, tx_type, material_id, material_code, material_name, material_spec, base_uom_name, \
                     warehouse_id, warehouse_code, warehouse_name, source_doc_type, source_doc_id, source_doc_code, source_doc_line_id, \
                     material_stock_id, tx_flag, tx_quantity, before_quantity, after_quantity, tx_date, erp_date, tenant_id, create_by, create_time, del_flag) \
                     VALUES (CAST($1 AS bigint), 'STOCK_ADJUST', CAST($2 AS bigint), $3, $4, $5, $6, CAST($7 AS bigint), $8, $9, 'WM_STOCK_TAKING', \
                     CAST($10 AS bigint), $11, CAST($12 AS bigint), CAST($13 AS bigint), -1, CAST($14 AS numeric), CAST($15 AS numeric), CAST($16 AS numeric), now(), now(), $17, 1, now(), '0')",
                    &[
                        util::opt(tx_id),
                        util::opt(material_id),
                        util::opt(&material_code),
                        material_name.clone(),
                        material_spec.clone(),
                        base_uom_name.clone(),
                        util::opt(warehouse_id),
                        warehouse_code.clone(),
                        warehouse_name.clone(),
                        util::opt(plan_id),
                        util::opt(&plan_code),
                        util::opt(line_id),
                        util::opt(stock_id),
                        util::opt(util::format_scaled(take, 6)),
                        util::opt(util::format_scaled(before, 6)),
                        util::opt(util::format_scaled(after, 6)),
                        util::opt(&auth.tenant_id),
                    ],
                )
                .await?;
                remaining -= take;
            }
        }
        util::exec(
            conn,
            "UPDATE wm_stock_taking_line SET status = 'ADJUSTED', update_time = now() WHERE line_id = CAST($1 AS bigint)",
            &[util::opt(line_id)],
        )
        .await?;
    }
    util::exec(
        conn,
        "UPDATE wm_stock_taking_plan SET status = 'COMPLETED', update_time = now() WHERE plan_id = CAST($1 AS bigint)",
        &[util::opt(plan_id)],
    )
    .await?;
    let row = plan_detail(conn, locale, plan_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn count_cancel(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(plan_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    if plan_status(conn, locale, plan_id).await? != "DRAFT" {
        return Err(util::bad(locale, "bill.invalid_status"));
    }
    util::exec(
        conn,
        "UPDATE wm_stock_taking_plan SET status = 'CANCELLED', update_time = now() WHERE plan_id = CAST($1 AS bigint)",
        &[util::opt(plan_id)],
    )
    .await?;
    let row = plan_detail(conn, locale, plan_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

// ---------------------------------------------------------------------------
// 库存预警
// ---------------------------------------------------------------------------

pub async fn alert_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let handled = query.status();
    let mut conn = state.pool.acquire().await?;
    const FILTER: &str = "(CAST($1 AS text) IS NULL OR material_code ILIKE '%' || $1 || '%' OR material_name ILIKE '%' || $1 || '%' OR warehouse_name ILIKE '%' || $1 || '%' OR remark ILIKE '%' || $1 || '%') \
        AND (CAST($2 AS text) IS NULL OR handled_flag = CAST($2 AS smallint))";
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM wm_stock_alert WHERE del_flag = '0' AND {FILTER}"),
        &[kw.clone(), handled.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT alert_id, material_id, material_code, material_name, material_spec, base_uom_name, \
            warehouse_id, warehouse_code, warehouse_name, current_qty, safety_stock, min_stock, max_stock, alert_type, alert_level, \
            handled_flag, handled_time, handled_remark, remark, create_time \
         FROM wm_stock_alert WHERE del_flag = '0' AND {FILTER} ORDER BY handled_flag, alert_id DESC \
         LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t"
    );
    let items = util::rows(
        &mut conn,
        &sql,
        &[kw, handled, util::opt(page_size), util::opt((page - 1) * page_size)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "items": items,
        "total": total,
        "page": page,
        "page_size": page_size,
    }))))
}

async fn alert_row(conn: &mut PgConnection, locale: Locale, alert_id: i64) -> Result<Value, ApiError> {
    util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT alert_id, material_id, material_code, material_name, material_spec, base_uom_name, \
            warehouse_id, warehouse_code, warehouse_name, current_qty, safety_stock, min_stock, max_stock, alert_type, alert_level, \
            handled_flag, handled_time, handled_remark, remark, create_time \
         FROM wm_stock_alert WHERE alert_id = CAST($1 AS bigint) AND del_flag = '0') t",
        &[util::opt(alert_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "bill.not_found"))
}

pub async fn alert_get(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(alert_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    Ok(Json(ApiEnvelope::ok(alert_row(&mut conn, locale, alert_id).await?)))
}

/// 解析预警公共字段：material_id/warehouse_id + 数值/文本字段。
struct AlertInput {
    warehouse_id: Option<i64>,
    safety_stock: Option<String>,
    min_stock: Option<String>,
    max_stock: Option<String>,
    alert_type: Option<String>,
    alert_level: Option<String>,
    remark: Option<String>,
}

fn alert_input(body: &Value, material_required: bool) -> (Option<i64>, AlertInput) {
    let material_id = decimal_of(body, "material_id", &Kind::Int).and_then(|t| t.parse::<i64>().ok());
    let input = AlertInput {
        warehouse_id: decimal_of(body, "warehouse_id", &Kind::Int).and_then(|t| t.parse::<i64>().ok()),
        safety_stock: decimal_of(body, "safety_stock", &Kind::Num),
        min_stock: decimal_of(body, "min_stock", &Kind::Num),
        max_stock: decimal_of(body, "max_stock", &Kind::Num),
        alert_type: text_of(body, "alert_type"),
        alert_level: text_of(body, "alert_level"),
        remark: text_of(body, "remark"),
    };
    (if material_required { material_id } else { Some(0) }, input)
}

pub async fn alert_create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let (material_opt, input) = alert_input(&body, true);
    let Some(material_id) = material_opt else {
        return Err(util::bad(locale, "bill.required"));
    };
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(material) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT m.material_code, m.material_name, m.material_spec, COALESCE(u.uom_name, '') AS base_uom_name \
         FROM bd_material m LEFT JOIN bd_unit_of_measure u ON u.uom_id = m.base_uom_id WHERE m.material_id = CAST($1 AS bigint)) t",
        &[util::opt(material_id)],
    )
    .await?
    else {
        return Err(util::bad(locale, "bill.lookup_invalid"));
    };
    let (warehouse_code, warehouse_name) = match input.warehouse_id {
        Some(wid) => {
            let Some(wh) = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT warehouse_code, warehouse_name FROM wm_warehouse WHERE warehouse_id = CAST($1 AS bigint)) t",
                &[util::opt(wid)],
            )
            .await?
            else {
                return Err(util::bad(locale, "bill.lookup_invalid"));
            };
            (
                wh.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
                wh.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
            )
        }
        None => (None, None),
    };
    let current_text = util::scalar(
        conn,
        "SELECT COALESCE(SUM(stock_quantity), 0)::text FROM wm_material_stock WHERE del_flag = '0' AND material_id = CAST($1 AS bigint) \
         AND (CAST($2 AS text) IS NULL OR warehouse_id = CAST(CAST($2 AS text) AS bigint))",
        &[util::opt(material_id), input.warehouse_id.map(|v| v.to_string())],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    let current = util::parse_scaled(&current_text, 6).unwrap_or(0);
    let alert_id = util::next_id(conn, "wm_stock_alert", "alert_id").await?;
    let alert_type = input.alert_type.clone().or_else(|| Some("LOW".to_string()));
    util::exec(
        conn,
        "INSERT INTO wm_stock_alert (alert_id, tenant_id, material_id, material_code, material_name, material_spec, base_uom_name, \
         warehouse_id, warehouse_code, warehouse_name, current_qty, safety_stock, min_stock, max_stock, alert_type, alert_level, \
         handled_flag, remark, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), $17, CAST($2 AS bigint), $3, $4, $5, $6, CAST($7 AS bigint), $8, $9, CAST($10 AS numeric), \
         CAST($11 AS numeric), CAST($12 AS numeric), CAST($13 AS numeric), $14, $15, 0, $16, 1, now(), '0')",
        &[
            util::opt(alert_id),
            util::opt(material_id),
            material.get("material_code").and_then(Value::as_str).map(str::to_string),
            material.get("material_name").and_then(Value::as_str).map(str::to_string),
            material.get("material_spec").and_then(Value::as_str).map(str::to_string),
            material.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
            input.warehouse_id.map(|v| v.to_string()),
            warehouse_code,
            warehouse_name,
            util::opt(util::format_scaled(current, 6)),
            input.safety_stock.clone(),
            input.min_stock.clone(),
            input.max_stock.clone(),
            alert_type,
            input.alert_level.clone().or_else(|| Some("NORMAL".to_string())),
            input.remark.clone(),
            util::opt(&auth.tenant_id),
        ],
    )
    .await?;
    let row = alert_row(conn, locale, alert_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn alert_update(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(alert_id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let _ = alert_row(conn, locale, alert_id).await?;
    let (_, input) = alert_input(&body, false);
    util::exec(
        conn,
        "UPDATE wm_stock_alert SET safety_stock = COALESCE(CAST($2 AS numeric), safety_stock), \
         min_stock = COALESCE(CAST($3 AS numeric), min_stock), max_stock = COALESCE(CAST($4 AS numeric), max_stock), \
         alert_type = COALESCE($5, alert_type), alert_level = COALESCE($6, alert_level), \
         remark = COALESCE($7, remark), update_time = now() WHERE alert_id = CAST($1 AS bigint)",
        &[
            util::opt(alert_id),
            input.safety_stock,
            input.min_stock,
            input.max_stock,
            input.alert_type,
            input.alert_level,
            input.remark,
        ],
    )
    .await?;
    let row = alert_row(conn, locale, alert_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn alert_handle(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(alert_id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let _ = alert_row(conn, locale, alert_id).await?;
    let remark = body.get("handledRemark").or_else(|| body.get("handled_remark")).and_then(Value::as_str).map(|s| s.trim().to_string()).unwrap_or_default();
    util::exec(
        conn,
        "UPDATE wm_stock_alert SET handled_flag = 1, handled_time = now(), handled_remark = $2, update_time = now() WHERE alert_id = CAST($1 AS bigint)",
        &[util::opt(alert_id), util::opt(remark)],
    )
    .await?;
    let row = alert_row(conn, locale, alert_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn alert_remove(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(alert_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let affected = util::exec(
        &mut conn,
        "UPDATE wm_stock_alert SET del_flag = '1', update_time = now() WHERE alert_id = CAST($1 AS bigint) AND del_flag = '0'",
        &[util::opt(alert_id)],
    )
    .await?;
    if affected == 0 {
        return Err(util::not_found(locale, "bill.not_found"));
    }
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": 1 }))))
}

// ---------------------------------------------------------------------------
// Day 13：批次效期预警 / 安全库存补货建议
// ---------------------------------------------------------------------------

/// 批次效期预警：GET /api/v1/erp/wm/batches/expiry-alert?days=30&keyword=
/// 返回未来 days 天内到期（含已过期）且有剩余数量的批次，附剩余天数与预警级别（EXPIRED / CRITICAL <=7 天 / WARNING）。
pub async fn batch_expiry_alert(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(params): Query<HashMap<String, String>>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, params.get("lang").map(String::as_str));
    let days = params
        .get("days")
        .and_then(|value| value.trim().parse::<i64>().ok())
        .unwrap_or(30)
        .clamp(1, 3650);
    let keyword = params
        .get("keyword")
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let mut conn = state.pool.acquire().await?;
    let items = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT b.batch_id, b.batch_code, b.material_id, b.material_code, b.material_name, b.material_spec, \
            b.warehouse_id, b.warehouse_code, b.warehouse_name, b.production_date, b.expiry_date, b.quantity, b.received_qty, b.issued_qty, \
            b.status, b.qc_status, b.remark, (b.expiry_date::date - CURRENT_DATE)::int AS days_to_expiry, \
            CASE WHEN b.expiry_date::date < CURRENT_DATE THEN 'EXPIRED' \
                 WHEN b.expiry_date::date <= CURRENT_DATE + 7 THEN 'CRITICAL' ELSE 'WARNING' END AS alert_level \
         FROM wm_batch b \
         WHERE b.tenant_id = $1 AND b.del_flag = '0' AND b.expiry_date IS NOT NULL AND COALESCE(b.quantity, 0) > 0 \
           AND COALESCE(b.status, '') NOT IN ('EXPIRED', 'SCRAPPED', 'CANCELLED', 'CONSUMED') \
           AND b.expiry_date::date <= CURRENT_DATE + CAST($2 AS integer) \
           AND (CAST($3 AS text) IS NULL OR b.batch_code ILIKE '%' || $3 || '%' OR COALESCE(b.material_code, '') ILIKE '%' || $3 || '%' \
                OR COALESCE(b.material_name, '') ILIKE '%' || $3 || '%' OR COALESCE(b.warehouse_name, '') ILIKE '%' || $3 || '%') \
         ORDER BY b.expiry_date ASC, b.batch_id ASC LIMIT 500) t",
        &[util::opt(&auth.tenant_id), util::opt(days), keyword],
    )
    .await?;
    let mut expired = 0i64;
    let mut critical = 0i64;
    let mut warning = 0i64;
    let mut total_quantity = 0.0f64;
    for row in &items {
        match row.get("alert_level").and_then(Value::as_str) {
            Some("EXPIRED") => expired += 1,
            Some("CRITICAL") => critical += 1,
            _ => warning += 1,
        }
        total_quantity += match row.get("quantity") {
            Some(Value::Number(number)) => number.as_f64().unwrap_or(0.0),
            Some(Value::String(text)) => text.parse::<f64>().unwrap_or(0.0),
            _ => 0.0,
        };
    }
    Ok(Json(ApiEnvelope::ok(json!({
        "days": days,
        "items": items,
        "total": items.len(),
        "summary": {
            "expired": expired,
            "critical": critical,
            "warning": warning,
            "totalQuantity": (total_quantity * 10000.0).round() / 10000.0,
        },
    }))))
}

/// 安全库存补货建议：GET /api/v1/erp/wm/stock/replenishment?keyword=&warehouseId=
/// 按物料汇总现有库存（扣除已预留），低于 bd_material.safety_stock 的物料给出缺口建议量。
pub async fn stock_replenishment(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(params): Query<HashMap<String, String>>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, params.get("lang").map(String::as_str));
    let keyword = params
        .get("keyword")
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let warehouse_id = params
        .get("warehouseId")
        .or_else(|| params.get("warehouse_id"))
        .and_then(|value| value.trim().parse::<i64>().ok());
    let mut conn = state.pool.acquire().await?;
    let items = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM ( \
           WITH stock AS ( \
             SELECT s.material_id, \
                    SUM(COALESCE(s.stock_quantity, 0)) AS on_hand_qty, \
                    SUM(COALESCE(s.stock_quantity, 0) - COALESCE(s.reserved_quantity, 0)) AS available_qty \
             FROM wm_material_stock s \
             WHERE s.tenant_id = $1 AND s.del_flag = '0' \
               AND (CAST($2 AS bigint) IS NULL OR s.warehouse_id = CAST($2 AS bigint)) \
             GROUP BY s.material_id \
           ) \
           SELECT m.material_id, m.material_code, m.material_name, m.material_spec, m.material_type, m.safety_stock, \
                  COALESCE(st.on_hand_qty, 0) AS on_hand_qty, COALESCE(st.available_qty, 0) AS available_qty, \
                  GREATEST(m.safety_stock - COALESCE(st.available_qty, 0), 0) AS shortage_qty, \
                  CASE WHEN COALESCE(st.available_qty, 0) <= 0 THEN 'OUT_OF_STOCK' ELSE 'LOW_STOCK' END AS shortage_level \
           FROM bd_material m LEFT JOIN stock st ON st.material_id = m.material_id \
           WHERE m.tenant_id = $1 AND m.del_flag = '0' AND m.safety_stock IS NOT NULL AND m.safety_stock > 0 \
             AND COALESCE(st.available_qty, 0) < m.safety_stock \
             AND (CAST($3 AS text) IS NULL OR m.material_code ILIKE '%' || $3 || '%' OR m.material_name ILIKE '%' || $3 || '%') \
           ORDER BY (m.safety_stock - COALESCE(st.available_qty, 0)) DESC, m.material_code ASC LIMIT 500 \
         ) t",
        &[
            util::opt(&auth.tenant_id),
            warehouse_id.map(|value| value.to_string()),
            keyword,
        ],
    )
    .await?;
    let mut total_shortage = 0.0f64;
    for row in &items {
        total_shortage += match row.get("shortage_qty") {
            Some(Value::Number(number)) => number.as_f64().unwrap_or(0.0),
            Some(Value::String(text)) => text.parse::<f64>().unwrap_or(0.0),
            _ => 0.0,
        };
    }
    Ok(Json(ApiEnvelope::ok(json!({
        "items": items,
        "total": items.len(),
        "summary": {
            "itemCount": items.len(),
            "totalShortage": (total_shortage * 10000.0).round() / 10000.0,
        },
    }))))
}
