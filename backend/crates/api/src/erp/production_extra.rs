//! 生产完整版：生产退料（wm_material_return / wm_material_return_line）。
//! 表无 del_flag：草稿删除为物理删除；确认退料（CONFIRMED）时按明细增加库存并写 PRD_RETURN 流水。
//! 草稿可取消（CANCELLED）；已确认不可再改。

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use hede_ERP_common::i18n::Locale;
use hede_ERP_common::ApiEnvelope;
use serde_json::{json, Value};

use crate::error::{ApiError, ApiResult};
use crate::locale;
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
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, $7, 'DRAFT', CAST($8 AS timestamptz), $9, '000000', 103, 1, now())",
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
             VALUES (CAST($1 AS bigint), CAST($2 AS bigint), CAST($3 AS bigint), $4, $5, $6, $7, $8, CAST($9 AS numeric), CAST($9 AS numeric), $10, '000000', 103, 1, now())",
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
                             VALUES (CAST($1 AS bigint), CAST($2 AS bigint), $3, $4, $5, $6, CAST($7 AS bigint), $8, $9, CAST($10 AS numeric), 0, '000000', 103, 1, now(), '0')",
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
                     CAST($10 AS bigint), $11, CAST($12 AS bigint), CAST($13 AS bigint), 1, CAST($14 AS numeric), CAST($15 AS numeric), CAST($16 AS numeric), now(), now(), '000000', 1, now(), '0')",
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
