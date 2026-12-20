//! 生产完整版：生产退料（wm_material_return / wm_material_return_line）。
//! 表无 del_flag：草稿删除为物理删除；确认退料（CONFIRMED）时按明细增加库存并写 PRD_RETURN 流水。
//! 草稿可取消（CANCELLED）；已确认不可再改。

use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use hede_ERP_common::i18n::Locale;
use hede_ERP_common::ApiEnvelope;
use serde_json::{json, Value};

use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;

use super::bill::camel;
use super::util::{self, ListQuery};

fn body_text(body: &Value, key: &str) -> Option<String> {
    let camel_key = camel(key);
    match body.get(&camel_key).or_else(|| body.get(key)) {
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

const RETURN_ROW: &str = "SELECT row_to_json(t)::text FROM ( \
    SELECT r.return_id, r.return_no, r.warehouse_id, r.warehouse_code, r.warehouse_name, r.return_type, r.source_doc, \
           r.status, r.return_date, r.remark, r.create_time, \
           (SELECT COUNT(*) FROM wm_material_return_line l WHERE l.return_id = r.return_id) AS line_count \
    FROM wm_material_return r WHERE r.return_id = CAST($1 AS bigint)) t";

const RETURN_LINES: &str = "SELECT row_to_json(t)::text FROM ( \
    SELECT line_id, return_id, material_id, material_code, material_name, material_spec, base_uom_name, \
           quantity, actual_qty, remark \
    FROM wm_material_return_line WHERE return_id = CAST($1 AS bigint) ORDER BY line_id) t";

async fn return_row(conn: &mut sqlx::PgConnection, locale: Locale, return_id: i64) -> Result<Value, ApiError> {
    util::one(conn, RETURN_ROW, &[util::opt(return_id)])
        .await?
        .ok_or_else(|| util::not_found(locale, "bill.not_found"))
}

async fn return_detail(conn: &mut sqlx::PgConnection, locale: Locale, return_id: i64) -> Result<Value, ApiError> {
    let mut row = return_row(conn, locale, return_id).await?;
    row["lines"] = Value::Array(util::rows(conn, RETURN_LINES, &[util::opt(return_id)]).await?);
    Ok(row)
}

async fn return_status(conn: &mut sqlx::PgConnection, locale: Locale, return_id: i64) -> Result<String, ApiError> {
    util::scalar(
        conn,
        "SELECT status::text FROM wm_material_return WHERE return_id = CAST($1 AS bigint)",
        &[util::opt(return_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "bill.not_found"))
}

pub async fn prdreturn_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let status = query.status();
    let mut conn = state.pool.acquire().await?;
    const FILTER: &str = "(CAST($1 AS text) IS NULL OR r.return_no ILIKE '%' || $1 || '%' OR r.warehouse_name ILIKE '%' || $1 || '%' OR r.source_doc ILIKE '%' || $1 || '%' OR r.remark ILIKE '%' || $1 || '%') \
        AND (CAST($2 AS text) IS NULL OR r.status = $2)";
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM wm_material_return r WHERE {FILTER}"),
        &[kw.clone(), status.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT r.return_id, r.return_no, r.warehouse_id, r.warehouse_code, r.warehouse_name, \
            r.return_type, r.source_doc, r.status, r.return_date, r.remark, r.create_time, \
            (SELECT COUNT(*) FROM wm_material_return_line l WHERE l.return_id = r.return_id) AS line_count \
         FROM wm_material_return r WHERE {FILTER} ORDER BY r.return_id DESC \
         LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t"
    );
    let items = util::rows(&mut conn, &sql, &[kw, status, util::opt(page_size), util::opt((page - 1) * page_size)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": total, "page": page, "page_size": page_size }))))
}

pub async fn prdreturn_get(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(return_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    Ok(Json(ApiEnvelope::ok(return_detail(&mut conn, locale, return_id).await?)))
}

pub async fn prdreturn_create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let Some(warehouse_id) = body_text(&body, "warehouse_id").and_then(|t| t.parse::<i64>().ok()) else {
        return Err(util::bad(locale, "bill.required"));
    };
    let Some(items) = body.get("lines").and_then(Value::as_array).filter(|a| !a.is_empty()) else {
        return Err(util::bad(locale, "bill.lines_required"));
    };
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(wh) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT warehouse_code, warehouse_name FROM wm_warehouse WHERE warehouse_id = CAST($1 AS bigint)) t",
        &[util::opt(warehouse_id)],
    )
    .await?
    else {
        return Err(util::bad(locale, "bill.lookup_invalid"));
    };
    let return_date = util::resolve_date(locale, body_text(&body, "return_date").as_deref())?;
    let return_type = body_text(&body, "return_type").unwrap_or_else(|| "PRODUCTION".to_string());
    let source_doc = body_text(&body, "source_doc");
    let remark = body_text(&body, "remark").unwrap_or_default();
    let return_id = util::next_id(conn, "wm_material_return", "return_id").await?;
    let prefix = format!("RT{}", chrono::Utc::now().format("%Y%m%d"));
    let return_no = util::next_doc_no(conn, "wm_material_return", "return_no", &prefix).await?;
    util::exec(
        conn,
        "INSERT INTO wm_material_return (return_id, return_no, warehouse_id, warehouse_code, warehouse_name, return_type, source_doc, status, return_date, remark, tenant_id, create_dept, create_by, create_time) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, $7, 'DRAFT', CAST($8 AS timestamptz), $9, $10, 103, 1, now())",
        &[
            util::opt(return_id),
            util::opt(return_no),
            util::opt(warehouse_id),
            wh.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
            wh.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
            util::opt(return_type),
            source_doc,
            util::opt(return_date),
            util::opt(remark),
            util::opt(&auth.tenant_id),
        ],
    )
    .await?;
    let mut next_line_id = util::next_id(conn, "wm_material_return_line", "line_id").await?;
    for item in items {
        let Some(material_id) = item.get("materialId").or_else(|| item.get("material_id")).and_then(util::value_as_i64) else {
            return Err(util::bad(locale, "bill.line_invalid"));
        };
        let qty = item.get("quantity").and_then(util::parse_qty).unwrap_or(0);
        if qty <= 0 {
            return Err(util::bad(locale, "bill.line_invalid"));
        }
        let Some(material) = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT m.material_code, m.material_name, m.material_spec, COALESCE(u.uom_name, '') AS unit, COALESCE(m.base_uom_id::text, '') AS uom_id \
             FROM bd_material m LEFT JOIN bd_unit_of_measure u ON u.uom_id = m.base_uom_id WHERE m.material_id = CAST($1 AS bigint) AND m.del_flag = '0') t",
            &[util::opt(material_id)],
        )
        .await?
        else {
            return Err(util::bad(locale, "bill.line_invalid"));
        };
        let line_remark = item.get("remark").and_then(Value::as_str).unwrap_or("").trim().to_string();
        util::exec(
            conn,
            "INSERT INTO wm_material_return_line (line_id, return_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, quantity, actual_qty, remark, tenant_id, create_dept, create_by, create_time) \
             VALUES (CAST($1 AS bigint), CAST($2 AS bigint), CAST($3 AS bigint), $4, $5, $6, $7, $8, CAST($9 AS numeric), CAST($9 AS numeric), $10, $11, 103, 1, now())",
            &[
                util::opt(next_line_id),
                util::opt(return_id),
                util::opt(material_id),
                material.get("material_code").and_then(Value::as_str).map(str::to_string),
                material.get("material_name").and_then(Value::as_str).map(str::to_string),
                material.get("material_spec").and_then(Value::as_str).map(str::to_string),
                material.get("uom_id").and_then(Value::as_str).map(str::to_string),
                material.get("unit").and_then(Value::as_str).map(str::to_string),
                util::opt(util::format_scaled(qty, 6)),
                util::opt(line_remark),
                util::opt(&auth.tenant_id),
            ],
        )
        .await?;
        next_line_id += 1;
    }
    let row = return_detail(conn, locale, return_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn prdreturn_remove(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(return_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    if return_status(conn, locale, return_id).await? != "DRAFT" {
        return Err(util::bad(locale, "bill.locked"));
    }
    util::exec(conn, "DELETE FROM wm_material_return_line WHERE return_id = CAST($1 AS bigint)", &[util::opt(return_id)]).await?;
    util::exec(conn, "DELETE FROM wm_material_return WHERE return_id = CAST($1 AS bigint)", &[util::opt(return_id)]).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": 1 }))))
}

pub async fn prdreturn_action(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path((return_id, action)): Path<(i64, String)>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let current = return_detail(conn, locale, return_id).await?;
    let status = current.get("status").and_then(Value::as_str).unwrap_or("");
    match action.as_str() {
        "cancel" => {
            if status != "DRAFT" {
                return Err(util::bad(locale, "bill.invalid_status"));
            }
            util::exec(
                conn,
                "UPDATE wm_material_return SET status = 'CANCELLED', update_time = now() WHERE return_id = CAST($1 AS bigint)",
                &[util::opt(return_id)],
            )
            .await?;
        }
        "confirm" => {
            if status != "DRAFT" {
                return Err(util::bad(locale, "bill.invalid_status"));
            }
            let lines = current.get("lines").and_then(Value::as_array).cloned().unwrap_or_default();
            if lines.is_empty() {
                return Err(util::bad(locale, "bill.lines_required"));
            }
            let warehouse_id = current.get("warehouse_id").and_then(util::value_as_i64).unwrap_or(0);
            let warehouse_code = current.get("warehouse_code").and_then(Value::as_str).map(str::to_string);
            let warehouse_name = current.get("warehouse_name").and_then(Value::as_str).map(str::to_string);
            let return_no = current.get("return_no").and_then(Value::as_str).unwrap_or("").to_string();
            for line in &lines {
                let qty = line.get("quantity").and_then(util::parse_qty).unwrap_or(0);
                if qty <= 0 {
                    return Err(util::bad(locale, "bill.line_invalid"));
                }
                let material_id = line.get("material_id").and_then(util::value_as_i64).unwrap_or(0);
                let line_id = line.get("line_id").and_then(util::value_as_i64).unwrap_or(0);
                let material_code = line.get("material_code").and_then(Value::as_str).unwrap_or("").to_string();
                let material_name = line.get("material_name").and_then(Value::as_str).map(str::to_string);
                let material_spec = line.get("material_spec").and_then(Value::as_str).map(str::to_string);
                let base_uom_name = line.get("base_uom_name").and_then(Value::as_str).map(str::to_string);
                let existing = util::one(
                    conn,
                    "SELECT row_to_json(t)::text FROM (SELECT stock_id, COALESCE(stock_quantity, 0)::text AS q FROM wm_material_stock \
                     WHERE del_flag = '0' AND material_id = CAST($1 AS bigint) AND warehouse_id = CAST($2 AS bigint) AND batch_id IS NULL ORDER BY stock_id LIMIT 1) t",
                    &[util::opt(material_id), util::opt(warehouse_id)],
                )
                .await?;
                let (stock_id, before) = match existing {
                    Some(row) => {
                        let sid = row.get("stock_id").and_then(util::value_as_i64).unwrap_or(0);
                        let before = row.get("q").and_then(Value::as_str).and_then(|t| util::parse_scaled(t, 6)).unwrap_or(0);
                        util::exec(
                            conn,
                            "UPDATE wm_material_stock SET stock_quantity = CAST($2 AS numeric), update_time = now() WHERE stock_id = CAST($1 AS bigint)",
                            &[util::opt(sid), util::opt(util::format_scaled(before + qty, 6))],
                        )
                        .await?;
                        (sid, before)
                    }
                    None => {
                        let sid = util::next_id(conn, "wm_material_stock", "stock_id").await?;
                        util::exec(
                            conn,
                            "INSERT INTO wm_material_stock (stock_id, material_id, material_code, material_name, material_spec, base_uom_name, \
                             warehouse_id, warehouse_code, warehouse_name, stock_quantity, reserved_quantity, tenant_id, create_dept, create_by, create_time, del_flag) \
                             VALUES (CAST($1 AS bigint), CAST($2 AS bigint), $3, $4, $5, $6, CAST($7 AS bigint), $8, $9, CAST($10 AS numeric), 0, $11, 103, 1, now(), '0')",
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
                                util::opt(util::format_scaled(qty, 6)),
                                util::opt(&auth.tenant_id),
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
                    "INSERT INTO wm_material_stock_tx (tx_id, tx_type, material_id, material_code, material_name, material_spec, base_uom_name, \
                     warehouse_id, warehouse_code, warehouse_name, source_doc_type, source_doc_id, source_doc_code, source_doc_line_id, \
                     material_stock_id, tx_flag, tx_quantity, before_quantity, after_quantity, tx_date, erp_date, tenant_id, create_by, create_time, del_flag) \
                     VALUES (CAST($1 AS bigint), 'PRD_RETURN', CAST($2 AS bigint), $3, $4, $5, $6, CAST($7 AS bigint), $8, $9, 'WM_MATERIAL_RETURN', \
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
                        util::opt(return_id),
                        util::opt(&return_no),
                        util::opt(line_id),
                        util::opt(stock_id),
                        util::opt(util::format_scaled(qty, 6)),
                        util::opt(util::format_scaled(before, 6)),
                        util::opt(util::format_scaled(after, 6)),
                        util::opt(&auth.tenant_id),
                    ],
                )
                .await?;
            }
            util::exec(
                conn,
                "UPDATE wm_material_return SET status = 'CONFIRMED', update_time = now() WHERE return_id = CAST($1 AS bigint)",
                &[util::opt(return_id)],
            )
            .await?;
        }
        _ => return Err(util::bad(locale, "bill.invalid_status")),
    }
    let row = return_detail(conn, locale, return_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

// ---------------------------------------------------------------------------
// Day 8：MRP 自动展开（按当前有效 BOM 多级展开 → 生成物料需求单 prd_material_requirement + 明细）
// ---------------------------------------------------------------------------

fn round_div_i128(num: i128, den: i128) -> i128 {
    if num >= 0 {
        (num + den / 2) / den
    } else {
        -((-num + den / 2) / den)
    }
}

/// 取物料当前有效 BOM：优先 is_current=1，其次生效日期最新、bom_id 最大；排除停用与已删除。
async fn current_bom(conn: &mut sqlx::PgConnection, material_id: i64) -> Result<Option<(i64, String)>, sqlx::Error> {
    let Some(row) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT bom_id, COALESCE(bom_version, '') AS bom_version FROM bd_bom \
            WHERE parent_material_id = CAST($1 AS bigint) AND del_flag = '0' AND COALESCE(status, 1) = 1 \
            ORDER BY COALESCE(is_current, 0) DESC, effective_date DESC NULLS LAST, bom_id DESC LIMIT 1) t",
        &[util::opt(material_id)],
    )
    .await?
    else {
        return Ok(None);
    };
    let bom_id = row.get("bom_id").and_then(util::value_as_i64).unwrap_or(0);
    let version = row.get("bom_version").and_then(Value::as_str).unwrap_or("").to_string();
    Ok(Some((bom_id, version)))
}

pub async fn mrp_explode(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let Some(material_id) = body_text(&body, "material_id").and_then(|text| text.parse::<i64>().ok()) else {
        return Err(util::bad(locale, "bill.required"));
    };
    let Some(qty_micro) = body.get("quantity").and_then(util::parse_qty) else {
        return Err(util::bad(locale, "bill.required"));
    };
    if qty_micro <= 0 {
        return Err(util::bad(locale, "bill.line_invalid"));
    }
    let requirement_date = util::optional_date(locale, body_text(&body, "requirement_date").as_deref())?
        .unwrap_or_else(|| chrono::Utc::now().format("%Y-%m-%d").to_string());
    let planner_name = body_text(&body, "planner_name");
    let remark = body_text(&body, "remark");
    let plan_id = body_text(&body, "plan_id").and_then(|text| text.parse::<i64>().ok()).filter(|value| *value > 0);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let material_exists = util::scalar(
        conn,
        "SELECT 1::text FROM bd_material WHERE material_id = CAST($1 AS bigint) AND del_flag = '0'",
        &[util::opt(material_id)],
    )
    .await?;
    if material_exists.is_none() {
        return Err(util::bad(locale, "bill.lookup_invalid"));
    }
    let Some((top_bom_id, _)) = current_bom(conn, material_id).await? else {
        return Err(util::bad(locale, "prd.bom_not_found"));
    };
    // 多级展开：中间件若有 BOM 则继续展开，叶子/环/超深节点计入毛需求并累加。
    let mut totals: std::collections::BTreeMap<i64, i128> = std::collections::BTreeMap::new();
    let mut stack: Vec<(i64, i128, Vec<i64>, usize)> = vec![(material_id, qty_micro, vec![material_id], 0)];
    while let Some((current, need, path, depth)) = stack.pop() {
        let bom = current_bom(conn, current).await?;
        let Some((bom_id, _)) = bom else {
            *totals.entry(current).or_insert(0) += need;
            continue;
        };
        if depth >= 5 {
            *totals.entry(current).or_insert(0) += need;
            continue;
        }
        let details = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM ( \
                SELECT child_material_id, quantity_per_parent::text AS q, COALESCE(loss_rate, 0)::text AS loss \
                FROM bd_bom_detail WHERE bom_id = CAST($1 AS bigint) AND del_flag = '0' \
                ORDER BY COALESCE(sort_order, 0), detail_id) t",
            &[util::opt(bom_id)],
        )
        .await?;
        if details.is_empty() {
            *totals.entry(current).or_insert(0) += need;
            continue;
        }
        for detail in &details {
            let child = detail.get("child_material_id").and_then(util::value_as_i64).unwrap_or(0);
            if child <= 0 {
                continue;
            }
            let q_per = detail
                .get("q")
                .and_then(Value::as_str)
                .and_then(|text| util::parse_scaled(text, 6))
                .unwrap_or(0);
            let loss = detail
                .get("loss")
                .and_then(Value::as_str)
                .and_then(|text| util::parse_scaled(text, 6))
                .unwrap_or(0);
            if q_per <= 0 {
                continue;
            }
            // 需求量 = 父件需求量 × 单位用量 × (1 + 损耗率)
            let child_need = round_div_i128(need * q_per * (1_000_000 + loss), 1_000_000_000_000);
            if child_need <= 0 {
                continue;
            }
            if path.contains(&child) {
                *totals.entry(child).or_insert(0) += child_need;
            } else {
                let mut next_path = path.clone();
                next_path.push(child);
                stack.push((child, child_need, next_path, depth + 1));
            }
        }
    }
    if totals.is_empty() {
        return Err(util::bad(locale, "bill.lines_required"));
    }
    let plan_no = match plan_id {
        Some(pid) => util::scalar(
            conn,
            "SELECT plan_no::text FROM prd_production_plan WHERE plan_id = CAST($1 AS bigint) AND del_flag = '0'",
            &[util::opt(pid)],
        )
        .await?,
        None => None,
    };
    let requirement_id = util::next_id(conn, "prd_material_requirement", "requirement_id").await?;
    // 明细列 numeric(18,4)：先四舍五入到 4 位小数再累加抬头总量，保证明细合计与抬头一致。
    struct MrpLineItem {
        mid: i64,
        code: String,
        name: String,
        spec: String,
        unit: String,
        req4: i128,
        stock4: i128,
        shortage: i128,
        alt_id: Option<i64>,
        alt_code: Option<String>,
        alt_name: Option<String>,
        alt_qty: i128,
        remark: Option<String>,
    }
    let mut line_items: Vec<MrpLineItem> = Vec::new();
    let mut total_required_micro4: i128 = 0;
    for (mid, need_micro) in &totals {
        let material = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM ( \
                SELECT m.material_id, m.material_code, m.material_name, m.material_spec, COALESCE(u.uom_name, '') AS unit \
                FROM bd_material m LEFT JOIN bd_unit_of_measure u ON u.uom_id = m.base_uom_id \
                WHERE m.material_id = CAST($1 AS bigint)) t",
            &[util::opt(*mid)],
        )
        .await?;
        let material = material.unwrap_or(Value::Null);
        let code = material.get("material_code").and_then(Value::as_str).unwrap_or("").to_string();
        let name = material.get("material_name").and_then(Value::as_str).unwrap_or("").to_string();
        let spec = material.get("material_spec").and_then(Value::as_str).unwrap_or("").to_string();
        let unit = material.get("unit").and_then(Value::as_str).unwrap_or("").to_string();
        let req4 = round_div_i128(*need_micro, 100); // 4 位小数单位（与 numeric(18,4) 对齐）
        let stock_text = util::scalar(
            conn,
            "SELECT COALESCE(SUM(stock_quantity), 0)::text FROM wm_material_stock WHERE del_flag = '0' AND material_id = CAST($1 AS bigint)",
            &[util::opt(*mid)],
        )
        .await?
        .unwrap_or_else(|| "0".to_string());
        let stock_micro = util::parse_scaled(&stock_text, 6).unwrap_or(0);
        let stock4 = round_div_i128(stock_micro, 100);
        let mut shortage = (req4 - stock4).max(0);
        // Day 11：BOM 替代料自动参与 MRP —— 缺口时按优先级取有效期内替代料可用库存冲减缺口
        let mut alt_id: Option<i64> = None;
        let mut alt_code: Option<String> = None;
        let mut alt_name: Option<String> = None;
        let mut alt_qty: i128 = 0;
        let mut remark: Option<String> = None;
        if shortage > 0 {
            let alt = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM ( \
                    SELECT a.alt_material_id, a.alt_material_code, a.alt_material_name, \
                           COALESCE((SELECT SUM(GREATEST(s.stock_quantity - COALESCE(s.reserved_quantity, 0), 0)) \
                                     FROM wm_material_stock s WHERE s.del_flag = '0' AND s.tenant_id = a.tenant_id \
                                       AND s.material_id = a.alt_material_id), 0)::text AS avail \
                    FROM bd_bom_alternative a \
                    WHERE a.del_flag = '0' AND a.status = 1 AND a.tenant_id = $2 \
                      AND a.detail_id IN (SELECT d.detail_id FROM bd_bom_detail d WHERE d.child_material_id = CAST($1 AS bigint) AND d.del_flag = '0') \
                      AND (a.effective_date IS NULL OR a.effective_date <= CURRENT_DATE) \
                      AND (a.expiry_date IS NULL OR a.expiry_date >= CURRENT_DATE) \
                    ORDER BY a.priority, a.alternative_id LIMIT 1) t",
                &[util::opt(*mid), util::opt(&auth.tenant_id)],
            )
            .await?;
            if let Some(alt_row) = alt {
                let aid = alt_row.get("alt_material_id").and_then(util::value_as_i64);
                let avail_text = alt_row.get("avail").and_then(Value::as_str).unwrap_or("0");
                let avail_micro = util::parse_scaled(avail_text, 6).unwrap_or(0);
                let avail4 = round_div_i128(avail_micro, 100);
                let suggested = shortage.min(avail4.max(0));
                if suggested > 0 {
                    alt_id = aid;
                    alt_code = alt_row.get("alt_material_code").and_then(Value::as_str).map(|v| v.to_string());
                    alt_name = alt_row.get("alt_material_name").and_then(Value::as_str).map(|v| v.to_string());
                    alt_qty = suggested;
                    shortage -= suggested;
                    remark = Some(format!(
                        "替代料 {} 可替代 {}（库存 {}）",
                        alt_code.clone().unwrap_or_default(),
                        util::format_scaled(suggested, 4),
                        util::format_scaled(avail4, 4)
                    ));
                }
            }
        }
        total_required_micro4 += req4;
        line_items.push(MrpLineItem {
            mid: *mid,
            code,
            name,
            spec,
            unit,
            req4,
            stock4,
            shortage,
            alt_id,
            alt_code,
            alt_name,
            alt_qty,
            remark,
        });
    }
    let prefix = format!("MRP{}", chrono::Utc::now().format("%Y%m%d"));
    let requirement_no = util::next_doc_no(conn, "prd_material_requirement", "requirement_no", &prefix).await?;
    let plan_id_text = plan_id.map(|value| value.to_string());
    util::exec(
        conn,
        "INSERT INTO prd_material_requirement (requirement_id, tenant_id, requirement_no, plan_id, plan_no, bom_id, requirement_date, \
             total_material_types, total_required_quantity, source_type, status, planner_name, remark, create_by, create_time, update_time, del_flag) \
         VALUES (CAST($1 AS bigint), $11, $2, CAST($3 AS bigint), $4, CAST($5 AS bigint), CAST($6 AS timestamptz), \
             CAST($7 AS bigint), CAST($8 AS numeric), 'BOM_EXPLODE', 'DRAFT', $9, $10, 1, now(), now(), '0')",
        &[
            util::opt(requirement_id),
            util::opt(&requirement_no),
            plan_id_text,
            plan_no,
            util::opt(top_bom_id),
            util::opt(&requirement_date),
            util::opt(line_items.len() as i64),
            util::opt(util::format_scaled(total_required_micro4, 4)),
            planner_name,
            remark,
            util::opt(&auth.tenant_id),
        ],
    )
    .await?;
    let mut detail_id = util::next_id(conn, "prd_material_requirement_detail", "detail_id").await?;
    for line in &line_items {
        let alt_id_text = line.alt_id.map(|v| v.to_string());
        util::exec(
            conn,
            "INSERT INTO prd_material_requirement_detail (detail_id, tenant_id, requirement_id, material_id, material_code, material_name, \
                 material_spec, unit, source_type, bom_quantity, loss_rate, required_quantity, issued_quantity, stock_quantity, shortage_quantity, \
                 lead_time, alt_material_id, alt_material_code, alt_material_name, alt_available_quantity, remark, create_by, create_time, del_flag) \
             VALUES (CAST($1 AS bigint), $16, CAST($2 AS bigint), CAST($3 AS bigint), $4, $5, $6, $7, 'BOM_EXPLODE', \
                 CAST($8 AS numeric), 0, CAST($8 AS numeric), 0, CAST($9 AS numeric), CAST($10 AS numeric), 0, \
                 CAST($11 AS bigint), $12, $13, CAST($14 AS numeric), $15, 1, now(), '0')",
            &[
                util::opt(detail_id),
                util::opt(requirement_id),
                util::opt(line.mid),
                util::opt(&line.code),
                util::opt(&line.name),
                util::opt(&line.spec),
                util::opt(&line.unit),
                util::opt(util::format_scaled(line.req4, 4)),
                util::opt(util::format_scaled(line.stock4, 4)),
                util::opt(util::format_scaled(line.shortage, 4)),
                alt_id_text,
                line.alt_code.clone(),
                line.alt_name.clone(),
                util::opt(util::format_scaled(line.alt_qty, 4)),
                line.remark.clone(),
                util::opt(&auth.tenant_id),
            ],
        )
        .await?;
        detail_id += 1;
    }
    let mut row = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT requirement_id, requirement_no, plan_id, plan_no, requirement_date, total_material_types, total_required_quantity, \
                   source_type, status, planner_name, remark, create_time, \
                   (SELECT COUNT(*) FROM prd_material_requirement_detail l WHERE l.requirement_id = prd_material_requirement.requirement_id AND l.del_flag = '0') AS line_count \
            FROM prd_material_requirement WHERE requirement_id = CAST($1 AS bigint)) t",
        &[util::opt(requirement_id)],
    )
    .await?
    .unwrap_or(Value::Null);
    let lines = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT detail_id, requirement_id, material_id, material_code, material_name, material_spec, unit, \
                   required_quantity, stock_quantity, shortage_quantity, alt_material_id, alt_material_code, alt_material_name, \
                   alt_available_quantity, remark \
            FROM prd_material_requirement_detail WHERE requirement_id = CAST($1 AS bigint) AND del_flag = '0' \
            ORDER BY detail_id) t",
        &[util::opt(requirement_id)],
    )
    .await?;
    row["lines"] = Value::Array(lines);
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}


// ---------------------------------------------------------------------------
// Day 10：BOM 多版本生效切换 + 替代料
// ---------------------------------------------------------------------------

async fn bom_exists(conn: &mut sqlx::PgConnection, bom_id: i64, tenant: &str) -> Result<bool, sqlx::Error> {
    Ok(util::scalar(
        conn,
        "SELECT 1::text FROM bd_bom WHERE bom_id = CAST($1 AS bigint) AND del_flag = '0' AND tenant_id = $2",
        &[util::opt(bom_id), util::opt(tenant)],
    )
    .await?
    .is_some())
}

const BOM_ALT_SELECT: &str = "SELECT row_to_json(t)::text FROM (     SELECT a.alternative_id, a.bom_id, a.detail_id,            (SELECT m.material_code FROM bd_bom_detail d JOIN bd_material m ON m.material_id = d.child_material_id WHERE d.detail_id = a.detail_id) AS detail_material_code,            (SELECT m.material_name FROM bd_bom_detail d JOIN bd_material m ON m.material_id = d.child_material_id WHERE d.detail_id = a.detail_id) AS detail_material_name,            a.alt_material_id, a.alt_material_code, a.alt_material_name, a.alt_quantity, a.priority, a.substitution_type,            a.effective_date, a.expiry_date, a.remark     FROM bd_bom_alternative a WHERE a.alternative_id = CAST($1 AS bigint) AND a.tenant_id = $2 AND a.del_flag = '0') t";

pub async fn bom_activate(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(bom_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(row) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT bom_id, parent_material_id, COALESCE(is_current, 0) AS is_current          FROM bd_bom WHERE bom_id = CAST($1 AS bigint) AND del_flag = '0' AND tenant_id = $2) t",
        &[util::opt(bom_id), util::opt(&auth.tenant_id)],
    )
    .await?
    else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    let parent = row.get("parent_material_id").and_then(util::value_as_i64).unwrap_or(0);
    util::exec(
        conn,
        "UPDATE bd_bom SET is_current = CASE WHEN bom_id = CAST($1 AS bigint) THEN 1 ELSE 0 END, update_time = now() \
         WHERE parent_material_id = CAST($2 AS bigint) AND del_flag = '0' AND tenant_id = $3",
        &[util::opt(bom_id), util::opt(parent), util::opt(&auth.tenant_id)],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "bomId": bom_id,
        "parentMaterialId": parent,
        "isCurrent": 1,
    }))))
}

pub async fn bom_alternatives(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(bom_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    if !bom_exists(&mut conn, bom_id, &auth.tenant_id).await? {
        return Err(util::not_found(locale, "bill.not_found"));
    }
    let kw = query.kw();
    let sql = "SELECT row_to_json(t)::text FROM (         SELECT a.alternative_id, a.bom_id, a.detail_id,                (SELECT m.material_code FROM bd_bom_detail d JOIN bd_material m ON m.material_id = d.child_material_id WHERE d.detail_id = a.detail_id) AS detail_material_code,                (SELECT m.material_name FROM bd_bom_detail d JOIN bd_material m ON m.material_id = d.child_material_id WHERE d.detail_id = a.detail_id) AS detail_material_name,                a.alt_material_id, a.alt_material_code, a.alt_material_name, a.alt_quantity, a.priority, a.substitution_type,                a.effective_date, a.expiry_date, a.remark         FROM bd_bom_alternative a         WHERE a.bom_id = CAST($1 AS bigint) AND a.tenant_id = $2 AND a.del_flag = '0'           AND (CAST($3 AS text) IS NULL OR COALESCE(a.alt_material_code, '') ILIKE '%' || $3 || '%'                OR COALESCE(a.alt_material_name, '') ILIKE '%' || $3 || '%' OR COALESCE(a.remark, '') ILIKE '%' || $3 || '%')         ORDER BY a.priority, a.alternative_id) t";
    let items = util::rows(&mut conn, sql, &[util::opt(bom_id), util::opt(&auth.tenant_id), kw]).await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "items": items,
        "total": items.len() as i64,
        "bomId": bom_id,
    }))))
}

pub async fn bom_alternative_create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(bom_id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let Some(detail_id) = body_text(&body, "detail_id").and_then(|v| v.parse::<i64>().ok()) else {
        return Err(util::bad(locale, "bill.required"));
    };
    let Some(alt_material_id) = body_text(&body, "alt_material_id").and_then(|v| v.parse::<i64>().ok()) else {
        return Err(util::bad(locale, "bill.required"));
    };
    let Some(alt_qty_micro) = body.get("altQuantity").or_else(|| body.get("alt_quantity")).and_then(util::parse_qty) else {
        return Err(util::bad(locale, "bill.required"));
    };
    if alt_qty_micro <= 0 {
        return Err(util::bad(locale, "bill.line_invalid"));
    }
    let priority = body_text(&body, "priority").and_then(|v| v.parse::<i64>().ok()).unwrap_or(1);
    let substitution_type = body_text(&body, "substitution_type").unwrap_or_else(|| "FULL".to_string());
    let effective_date = util::optional_date(locale, body_text(&body, "effective_date").as_deref())?;
    let expiry_date = util::optional_date(locale, body_text(&body, "expiry_date").as_deref())?;
    let remark = body_text(&body, "remark");
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    if !bom_exists(conn, bom_id, &auth.tenant_id).await? {
        return Err(util::not_found(locale, "bill.not_found"));
    }
    let detail_ok = util::scalar(
        conn,
        "SELECT 1::text FROM bd_bom_detail WHERE detail_id = CAST($1 AS bigint) AND bom_id = CAST($2 AS bigint) AND del_flag = '0' AND tenant_id = $3",
        &[util::opt(detail_id), util::opt(bom_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    if detail_ok.is_none() {
        return Err(util::bad(locale, "bill.lookup_invalid"));
    }
    let Some(material) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT material_id, material_code, material_name FROM bd_material \
         WHERE material_id = CAST($1 AS bigint) AND del_flag = '0' AND tenant_id = $2) t",
        &[util::opt(alt_material_id), util::opt(&auth.tenant_id)],
    )
    .await?
    else {
        return Err(util::bad(locale, "bill.lookup_invalid"));
    };
    let alternative_id = util::next_id(conn, "bd_bom_alternative", "alternative_id").await?;
    util::exec(
        conn,
        "INSERT INTO bd_bom_alternative (alternative_id, tenant_id, detail_id, bom_id, alt_material_id, alt_material_code, alt_material_name, \
             alt_quantity, priority, substitution_type, effective_date, expiry_date, status, remark, create_dept, create_by, create_time, update_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), CAST($5 AS bigint), $6, $7, \
             CAST($8 AS numeric), CAST($9 AS int), $10, CAST($11 AS date), CAST($12 AS date), 1, $13, 103, CAST($14 AS bigint), now(), now(), '0')",
        &[
            util::opt(alternative_id),
            util::opt(&auth.tenant_id),
            util::opt(detail_id),
            util::opt(bom_id),
            util::opt(alt_material_id),
            material.get("material_code").and_then(Value::as_str).map(str::to_string),
            material.get("material_name").and_then(Value::as_str).map(str::to_string),
            util::opt(util::format_scaled(alt_qty_micro, 6)),
            util::opt(priority),
            util::opt(&substitution_type),
            effective_date,
            expiry_date,
            remark,
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let row = util::one(conn, BOM_ALT_SELECT, &[util::opt(alternative_id), util::opt(&auth.tenant_id)])
        .await?
        .unwrap_or(Value::Null);
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn bom_alternative_remove(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(alternative_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let affected = util::exec(
        &mut conn,
        "UPDATE bd_bom_alternative SET del_flag = '1', update_time = now() \
         WHERE alternative_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[util::opt(alternative_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    if affected == 0 {
        return Err(util::not_found(locale, "bill.not_found"));
    }
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": 1 }))))
}
