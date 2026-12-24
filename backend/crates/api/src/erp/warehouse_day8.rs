//! Day 8 仓储深化：
//! - 仓储预留（wm_stock_reservation）：新建即校验可用量并按 FIFO 锁定 wm_material_stock.reserved_quantity；
//!   release 释放预留、consume 预留出库（扣减库存并写 RESERVE_OUT 流水）、DELETE 自动释放后软删。
//! - 序列号：规则（bd_serial_number_rule，配置驱动）与序列号台账（wm_sn，配置驱动）+ 按规则批量生成序列号。

use std::collections::HashMap;

use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use hede_ERP_common::i18n::Locale;
use hede_ERP_common::ApiEnvelope;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::bill_api;
use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;

use super::bill::{camel, Action, BillSpec, Effect, Field, Kind, Lookup};
use super::util::{self, ListQuery};

fn text_of(body: &Value, key: &str) -> Option<String> {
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

fn parse_i64_of(body: &Value, key: &str) -> Option<i64> {
    text_of(body, key).and_then(|text| text.parse::<i64>().ok())
}

// ---------------------------------------------------------------------------
// 仓储预留
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ReservationQuery {
    pub lang: Option<String>,
    pub page: Option<i64>,
    #[serde(alias = "pageNum")]
    pub page_num: Option<i64>,
    pub page_size: Option<i64>,
    pub keyword: Option<String>,
    pub status: Option<String>,
}

const RESERVATION_COLUMNS: &str = "reservation_id, reservation_no, material_id, material_code, material_name, material_spec, \
    base_uom_name, warehouse_id, warehouse_code, warehouse_name, quantity, status, source_doc_type, source_doc_no, remark, \
    batch_id, batch_code, expire_date, expire_time, release_time, release_reason, consumed_quantity, consumed_time, \
    consumed_by_doc_type, consumed_by_doc_id, consumed_by_doc_no, create_time";

/// 预留默认占用超时（秒）：环境变量 `HEDE_ERP_RESERVATION_TTL_SECONDS`，默认 86400（24 小时）。
fn default_reservation_ttl_seconds() -> i64 {
    std::env::var("HEDE_ERP_RESERVATION_TTL_SECONDS")
        .ok()
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|v| *v > 0)
        .unwrap_or(86_400)
}

fn parse_expire_value(value: &Value) -> Option<chrono::DateTime<chrono::Utc>> {
    match value {
        Value::Number(number) => {
            let raw = number.as_i64()?;
            if raw > 10_000_000_000 {
                chrono::DateTime::from_timestamp_millis(raw)
            } else {
                chrono::DateTime::from_timestamp(raw, 0)
            }
        }
        Value::String(text) => {
            let raw = text.trim();
            if raw.is_empty() {
                return None;
            }
            if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(raw) {
                return Some(dt.with_timezone(&chrono::Utc));
            }
            if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(raw, "%Y-%m-%d %H:%M:%S") {
                return Some(chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(naive, chrono::Utc));
            }
            if let Ok(raw_num) = raw.parse::<i64>() {
                return if raw_num > 10_000_000_000 {
                    chrono::DateTime::from_timestamp_millis(raw_num)
                } else {
                    chrono::DateTime::from_timestamp(raw_num, 0)
                };
            }
            None
        }
        _ => None,
    }
}

/// 解析预留超时：[expireTime/expiresAt] 绝对时间 > [ttlSeconds/expiresInSeconds] 相对秒数 > 默认 24h；
/// `neverExpire=true` 或 `ttlSeconds=0` 表示不超时（NULL）。
fn resolve_reservation_expire(body: &Value) -> Result<Option<chrono::DateTime<chrono::Utc>>, ()> {
    let never = body
        .get("neverExpire")
        .or_else(|| body.get("never_expire"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if never {
        return Ok(None);
    }
    for key in ["expireTime", "expire_time", "expiresAt", "expires_at", "validUntil", "valid_until"] {
        if let Some(value) = body.get(key) {
            if value.is_null() {
                continue;
            }
            if let Some(text) = value.as_str() {
                if text.trim().is_empty() {
                    continue;
                }
            }
            return parse_expire_value(value).map(Some).ok_or(());
        }
    }
    for key in ["ttlSeconds", "ttl_seconds", "expiresInSeconds", "expires_in_seconds", "ttl"] {
        if let Some(value) = body.get(key) {
            let ttl = value
                .as_i64()
                .or_else(|| value.as_str().and_then(|text| text.trim().parse::<i64>().ok()));
            match ttl {
                Some(0) => return Ok(None),
                Some(v) if v > 0 => return Ok(Some(chrono::Utc::now() + chrono::Duration::seconds(v))),
                _ => return Err(()),
            }
        }
    }
    Ok(Some(chrono::Utc::now() + chrono::Duration::seconds(default_reservation_ttl_seconds())))
}

async fn reservation_row(conn: &mut sqlx::PgConnection, locale: Locale, id: i64) -> Result<Value, ApiError> {
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {RESERVATION_COLUMNS} FROM wm_stock_reservation \
         WHERE reservation_id = CAST($1 AS bigint) AND del_flag = '0') t"
    );
    util::one(conn, &sql, &[util::opt(id)])
        .await?
        .ok_or_else(|| util::not_found(locale, "bill.not_found"))
}

pub async fn reservation_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ReservationQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let page = query.page.or(query.page_num).unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(10).clamp(1, 200);
    let kw = query
        .keyword
        .as_ref()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let status = query
        .status
        .as_ref()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let mut conn = state.pool.acquire().await?;
    const WHERE_SQL: &str = "WHERE del_flag = '0' \
        AND (CAST($1 AS text) IS NULL OR reservation_no ILIKE '%' || $1 || '%' OR COALESCE(material_code, '') ILIKE '%' || $1 || '%' \
             OR COALESCE(material_name, '') ILIKE '%' || $1 || '%' OR COALESCE(warehouse_name, '') ILIKE '%' || $1 || '%' \
             OR COALESCE(source_doc_no, '') ILIKE '%' || $1 || '%' OR COALESCE(remark, '') ILIKE '%' || $1 || '%') \
        AND (CAST($2 AS text) IS NULL OR status = $2)";
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM wm_stock_reservation {WHERE_SQL}"),
        &[kw.clone(), status.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {RESERVATION_COLUMNS} FROM wm_stock_reservation {WHERE_SQL} \
         ORDER BY reservation_id DESC LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t"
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

pub async fn reservation_get(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let row = reservation_row(&mut conn, locale, id).await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

async fn reserve_stock(
    conn: &mut sqlx::PgConnection,
    material_id: i64,
    warehouse_id: i64,
    qty_micro: i128,
) -> Result<(), sqlx::Error> {
    let stocks = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT stock_id, COALESCE(stock_quantity, 0)::text AS stock_quantity, COALESCE(reserved_quantity, 0)::text AS reserved_quantity \
            FROM wm_material_stock WHERE del_flag = '0' AND material_id = CAST($1 AS bigint) AND warehouse_id = CAST($2 AS bigint) \
              AND stock_quantity - COALESCE(reserved_quantity, 0) > 0 ORDER BY stock_id) t",
        &[util::opt(material_id), util::opt(warehouse_id)],
    )
    .await?;
    let mut remaining = qty_micro;
    for stock in &stocks {
        if remaining <= 0 {
            break;
        }
        let stock_id = stock.get("stock_id").and_then(util::value_as_i64).unwrap_or(0);
        let before = stock
            .get("stock_quantity")
            .and_then(Value::as_str)
            .and_then(|text| util::parse_scaled(text, 6))
            .unwrap_or(0);
        let reserved = stock
            .get("reserved_quantity")
            .and_then(Value::as_str)
            .and_then(|text| util::parse_scaled(text, 6))
            .unwrap_or(0);
        let usable = before - reserved;
        if usable <= 0 {
            continue;
        }
        let take = if usable < remaining { usable } else { remaining };
        let after_reserved = reserved + take;
        util::exec(
            conn,
            "UPDATE wm_material_stock SET reserved_quantity = CAST($2 AS numeric), update_time = now() WHERE stock_id = CAST($1 AS bigint)",
            &[util::opt(stock_id), util::opt(util::format_scaled(after_reserved, 6))],
        )
        .await?;
        remaining -= take;
    }
    Ok(())
}

/// 释放预留数量：按库存行顺序从 reserved_quantity 中回退（最多回退到 0）。
async fn release_reserved(
    conn: &mut sqlx::PgConnection,
    material_id: i64,
    warehouse_id: i64,
    qty_micro: i128,
) -> Result<(), sqlx::Error> {
    let stocks = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT stock_id, COALESCE(reserved_quantity, 0)::text AS reserved_quantity \
            FROM wm_material_stock WHERE del_flag = '0' AND material_id = CAST($1 AS bigint) AND warehouse_id = CAST($2 AS bigint) \
              AND COALESCE(reserved_quantity, 0) > 0 ORDER BY stock_id) t",
        &[util::opt(material_id), util::opt(warehouse_id)],
    )
    .await?;
    let mut remaining = qty_micro;
    for stock in &stocks {
        if remaining <= 0 {
            break;
        }
        let stock_id = stock.get("stock_id").and_then(util::value_as_i64).unwrap_or(0);
        let reserved = stock
            .get("reserved_quantity")
            .and_then(Value::as_str)
            .and_then(|text| util::parse_scaled(text, 6))
            .unwrap_or(0);
        if reserved <= 0 {
            continue;
        }
        let take = if reserved < remaining { reserved } else { remaining };
        let after = reserved - take;
        util::exec(
            conn,
            "UPDATE wm_material_stock SET reserved_quantity = CAST($2 AS numeric), update_time = now() WHERE stock_id = CAST($1 AS bigint)",
            &[util::opt(stock_id), util::opt(util::format_scaled(after, 6))],
        )
        .await?;
        remaining -= take;
    }
    Ok(())
}

pub async fn reservation_create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let Some(material_id) = parse_i64_of(&body, "material_id") else {
        return Err(util::bad(locale, "bill.required"));
    };
    let Some(warehouse_id) = parse_i64_of(&body, "warehouse_id") else {
        return Err(util::bad(locale, "bill.required"));
    };
    let Some(qty_micro) = body.get("quantity").and_then(util::parse_qty) else {
        return Err(util::bad(locale, "bill.required"));
    };
    if qty_micro <= 0 {
        return Err(util::bad(locale, "bill.line_invalid"));
    }
    let expire_time_text = match resolve_reservation_expire(&body) {
        Ok(dt) => dt.map(|d| d.to_rfc3339()),
        Err(()) => return Err(util::bad(locale, "bill.required")),
    };
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(material) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT m.material_id, m.material_code, m.material_name, m.material_spec, COALESCE(u.uom_name, '') AS unit \
            FROM bd_material m LEFT JOIN bd_unit_of_measure u ON u.uom_id = m.base_uom_id \
            WHERE m.material_id = CAST($1 AS bigint) AND m.del_flag = '0') t",
        &[util::opt(material_id)],
    )
    .await?
    else {
        return Err(util::bad(locale, "bill.lookup_invalid"));
    };
    let Some(warehouse) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT warehouse_code, warehouse_name FROM wm_warehouse \
         WHERE warehouse_id = CAST($1 AS bigint)) t",
        &[util::opt(warehouse_id)],
    )
    .await?
    else {
        return Err(util::bad(locale, "wm.warehouse_not_found"));
    };
    let material_code = material.get("material_code").and_then(Value::as_str).unwrap_or("").to_string();
    let material_name = material.get("material_name").and_then(Value::as_str).unwrap_or("").to_string();
    let batch_id = parse_i64_of(&body, "batch_id");
    let batch_code = text_of(&body, "batch_code");
    let mut taken_batch_id: Option<i64> = None;
    let mut taken_batch_code: Option<String> = None;
    let mut taken_expire_date: Option<String> = None;
    if batch_id.is_some() || batch_code.is_some() {
        // Day 97：手工指定批次预留——只在指定批次（batch_id 优先，其次 batch_code）的可用库存行上占用。
        let batch_rows = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM wm_material_stock WHERE del_flag = '0' AND tenant_id = $3 \
               AND material_id = CAST($1 AS bigint) AND warehouse_id = CAST($2 AS bigint) \
               AND ((CAST($4 AS bigint) IS NOT NULL AND batch_id = CAST($4 AS bigint)) \
                 OR (CAST($4 AS bigint) IS NULL AND batch_code = $5))",
            &[
                util::opt(material_id),
                util::opt(warehouse_id),
                util::opt(&auth.tenant_id),
                batch_id.map(|v| v.to_string()),
                batch_code.clone(),
            ],
        )
        .await?
        .and_then(|text| text.parse::<i64>().ok())
        .unwrap_or(0);
        if batch_rows == 0 {
            return Err(util::bad_msg(
                locale,
                "wm.batch_not_found",
                &format!("{material_code} {material_name}"),
            ));
        }
        let qty_dec: rust_decimal::Decimal = util::format_scaled(qty_micro, 6)
            .parse()
            .unwrap_or_default();
        let Some(alloc) = hede_ERP_infra::repositories::stock_reservation::reserve_in_specific_batch(
            conn,
            &auth.tenant_id,
            material_id,
            warehouse_id,
            batch_id,
            batch_code.as_deref(),
            qty_dec,
        )
        .await?
        else {
            return Err(util::bad_msg(
                locale,
                "wm.stock_insufficient",
                &format!("{material_code} {material_name}"),
            ));
        };
        taken_batch_id = alloc.batch_id;
        taken_batch_code = alloc.batch_code;
        taken_expire_date = alloc.expire_date.map(|d| d.to_rfc3339());
    } else {
        let available_text = util::scalar(
            conn,
            "SELECT COALESCE(SUM(stock_quantity - COALESCE(reserved_quantity, 0)), 0)::text \
             FROM wm_material_stock WHERE del_flag = '0' AND material_id = CAST($1 AS bigint) AND warehouse_id = CAST($2 AS bigint)",
            &[util::opt(material_id), util::opt(warehouse_id)],
        )
        .await?
        .unwrap_or_else(|| "0".to_string());
        let available = util::parse_scaled(&available_text, 6).unwrap_or(0);
        if available < qty_micro {
            return Err(util::bad_msg(
                locale,
                "wm.stock_insufficient",
                &format!("{material_code} {material_name}"),
            ));
        }
        reserve_stock(conn, material_id, warehouse_id, qty_micro).await?;
    }
    let reservation_id = util::next_id(conn, "wm_stock_reservation", "reservation_id").await?;
    let prefix = format!("RSV{}", chrono::Utc::now().format("%Y%m%d"));
    let reservation_no = util::next_doc_no(conn, "wm_stock_reservation", "reservation_no", &prefix).await?;
    util::exec(
        conn,
        "INSERT INTO wm_stock_reservation (reservation_id, tenant_id, reservation_no, material_id, material_code, material_name, \
             material_spec, base_uom_name, warehouse_id, warehouse_code, warehouse_name, quantity, status, source_doc_type, source_doc_no, \
             remark, create_dept, create_by, create_time, update_time, del_flag, batch_id, batch_code, expire_date, expire_time) \
         VALUES (CAST($1 AS bigint), $15, $2, CAST($3 AS bigint), $4, $5, $6, $7, CAST($8 AS bigint), $9, $10, \
             CAST($11 AS numeric), 'ACTIVE', $12, $13, $14, 103, 1, now(), now(), '0', \
             CAST($16 AS bigint), $17, CAST($18 AS timestamptz), CAST($19 AS timestamptz))",
        &[
            util::opt(reservation_id),
            util::opt(&reservation_no),
            util::opt(material_id),
            util::opt(&material_code),
            util::opt(&material_name),
            material.get("material_spec").and_then(Value::as_str).map(str::to_string),
            material.get("unit").and_then(Value::as_str).map(str::to_string),
            util::opt(warehouse_id),
            warehouse.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
            warehouse.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
            util::opt(util::format_scaled(qty_micro, 6)),
            text_of(&body, "source_doc_type").or_else(|| Some("MANUAL".to_string())),
            text_of(&body, "source_doc_no"),
            text_of(&body, "remark"),
            util::opt(&auth.tenant_id),
            taken_batch_id.map(|v| v.to_string()),
            taken_batch_code.clone(),
            taken_expire_date.clone(),
            expire_time_text.clone(),
        ],
    )
    .await?;
    let row = reservation_row(conn, locale, reservation_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

/// Day 14：销售订单自动预留（POST /api/v1/erp/wm/reservations/auto-reserve）
/// 按订单行数量扣减该订单已预留量，按仓库 FIFO 自动锁定可用库存并生成 ACTIVE 预留单；
/// partial=true（默认）允许部分预留并返回缺口，partial=false 时任一物料不足即整体回滚报错。
pub async fn reservation_auto_reserve(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let Some(so_id) = parse_i64_of(&body, "so_id") else {
        return Err(util::bad(locale, "bill.required"));
    };
    let warehouse_filter = parse_i64_of(&body, "warehouse_id");
    let partial = body.get("partial").and_then(Value::as_bool).unwrap_or(true);
    let remark = text_of(&body, "remark")
        .unwrap_or_else(|| "AUTO-RESERVE".to_string());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(order) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT so_id, so_no, order_status FROM so_sales_order_header \
         WHERE so_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
        &[util::opt(so_id), util::opt(&auth.tenant_id)],
    )
    .await?
    else {
        return Err(util::not_found(locale, "so.not_found"));
    };
    let so_no = order.get("so_no").and_then(Value::as_str).unwrap_or("").to_string();
    let order_status = order.get("order_status").and_then(Value::as_str).unwrap_or("");
    if matches!(order_status, "CANCELLED" | "CLOSED") {
        return Err(util::bad(locale, "so.action_not_allowed"));
    }
    let lines = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT material_id, material_code, material_name, material_spec, unit, \
            ordered_qty::text AS ordered_qty, warehouse_id \
         FROM so_sales_order_line WHERE so_id = CAST($1 AS bigint) AND del_flag = '0' \
           AND material_id IS NOT NULL AND COALESCE(ordered_qty, 0) > 0 ORDER BY line_id) t",
        &[util::opt(so_id)],
    )
    .await?;
    if lines.is_empty() {
        return Err(util::bad(locale, "bill.required"));
    }
    let existing_rows = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT material_id, COALESCE(SUM(quantity), 0)::text AS reserved_qty \
         FROM wm_stock_reservation WHERE tenant_id = $1 AND source_doc_no = $2 AND status = 'ACTIVE' AND del_flag = '0' \
         GROUP BY material_id) t",
        &[util::opt(&auth.tenant_id), util::opt(&so_no)],
    )
    .await?;
    let mut already_reserved: HashMap<i64, i128> = HashMap::new();
    for row in &existing_rows {
        let material_id = row.get("material_id").and_then(util::value_as_i64).unwrap_or(0);
        let qty = row
            .get("reserved_qty")
            .and_then(Value::as_str)
            .and_then(|text| util::parse_scaled(text, 6))
            .unwrap_or(0);
        already_reserved.insert(material_id, qty);
    }
    // 聚合订单行物料需求（同一物料多行合并，保留首行展示信息）
    struct Need {
        material_id: i64,
        material_code: String,
        material_name: String,
        material_spec: Option<String>,
        unit: Option<String>,
        warehouse_id: Option<i64>,
        ordered: i128,
    }
    let mut needs: Vec<Need> = Vec::new();
    let mut need_index: HashMap<i64, usize> = HashMap::new();
    for line in &lines {
        let material_id = line.get("material_id").and_then(util::value_as_i64).unwrap_or(0);
        let ordered = line
            .get("ordered_qty")
            .and_then(Value::as_str)
            .and_then(|text| util::parse_scaled(text, 6))
            .unwrap_or(0);
        if ordered <= 0 {
            continue;
        }
        if let Some(index) = need_index.get(&material_id) {
            needs[*index].ordered += ordered;
        } else {
            need_index.insert(material_id, needs.len());
            needs.push(Need {
                material_id,
                material_code: line.get("material_code").and_then(Value::as_str).unwrap_or("").to_string(),
                material_name: line.get("material_name").and_then(Value::as_str).unwrap_or("").to_string(),
                material_spec: line.get("material_spec").and_then(Value::as_str).map(str::to_string),
                unit: line.get("unit").and_then(Value::as_str).map(str::to_string),
                warehouse_id: line.get("warehouse_id").and_then(util::value_as_i64),
                ordered,
            });
        }
    }
    let mut created: Vec<Value> = Vec::new();
    let mut shortfalls: Vec<Value> = Vec::new();
    let mut total_reserved: i128 = 0;
    for need in &needs {
        let already = *already_reserved.get(&need.material_id).unwrap_or(&0);
        let mut remaining = need.ordered - already;
        if remaining <= 0 {
            continue;
        }
        let preferred_warehouse = warehouse_filter.or(need.warehouse_id);
        let warehouses = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT s.warehouse_id, \
                COALESCE(MAX(s.warehouse_code), '') AS warehouse_code, COALESCE(MAX(s.warehouse_name), '') AS warehouse_name, \
                SUM(COALESCE(s.stock_quantity, 0) - COALESCE(s.reserved_quantity, 0))::text AS available \
             FROM wm_material_stock s WHERE s.del_flag = '0' AND s.material_id = CAST($1 AS bigint) \
               AND (CAST($2 AS bigint) IS NULL OR s.tenant_id = $2) \
               AND (CAST($3 AS bigint) IS NULL OR s.warehouse_id = CAST($3 AS bigint)) \
             GROUP BY s.warehouse_id \
             HAVING SUM(COALESCE(s.stock_quantity, 0) - COALESCE(s.reserved_quantity, 0)) > 0 \
             ORDER BY s.warehouse_id) t",
            &[
                util::opt(need.material_id),
                util::opt(&auth.tenant_id),
                preferred_warehouse.map(|value| value.to_string()),
            ],
        )
        .await?;
        for warehouse in &warehouses {
            if remaining <= 0 {
                break;
            }
            let warehouse_id = warehouse.get("warehouse_id").and_then(util::value_as_i64).unwrap_or(0);
            let available = warehouse
                .get("available")
                .and_then(Value::as_str)
                .and_then(|text| util::parse_scaled(text, 6))
                .unwrap_or(0);
            if available <= 0 {
                continue;
            }
            let take = if available < remaining { available } else { remaining };
            reserve_stock(conn, need.material_id, warehouse_id, take).await?;
            let reservation_id = util::next_id(conn, "wm_stock_reservation", "reservation_id").await?;
            let prefix = format!("RSV{}", chrono::Utc::now().format("%Y%m%d"));
            let reservation_no = util::next_doc_no(conn, "wm_stock_reservation", "reservation_no", &prefix).await?;
            util::exec(
                conn,
                "INSERT INTO wm_stock_reservation (reservation_id, tenant_id, reservation_no, material_id, material_code, material_name, \
                    material_spec, base_uom_name, warehouse_id, warehouse_code, warehouse_name, quantity, status, source_doc_type, source_doc_no, \
                    remark, create_dept, create_by, create_time, update_time, del_flag, expire_time) \
                 VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, $6, $7, $8, CAST($9 AS bigint), $10, $11, \
                    CAST($12 AS numeric), 'ACTIVE', 'SALES_ORDER', $13, $14, NULL, CAST($15 AS bigint), now(), now(), '0', \
                    now() + make_interval(secs => CAST($16 AS double precision)))",
                &[
                    util::opt(reservation_id),
                    util::opt(&auth.tenant_id),
                    util::opt(&reservation_no),
                    util::opt(need.material_id),
                    util::opt(&need.material_code),
                    util::opt(&need.material_name),
                    need.material_spec.clone(),
                    need.unit.clone(),
                    util::opt(warehouse_id),
                    warehouse.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
                    warehouse.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
                    util::opt(util::format_scaled(take, 6)),
                    util::opt(&so_no),
                    util::opt(&remark),
                    util::opt(auth.user_id),
                    util::opt(default_reservation_ttl_seconds()),
                ],
            )
            .await?;
            created.push(json!({
                "reservationId": reservation_id,
                "reservationNo": reservation_no,
                "materialId": need.material_id,
                "materialCode": need.material_code,
                "warehouseId": warehouse_id,
                "warehouseName": warehouse.get("warehouse_name"),
                "quantity": util::format_scaled(take, 6),
                "sourceDocNo": so_no,
            }));
            total_reserved += take;
            remaining -= take;
        }
        if remaining > 0 {
            shortfalls.push(json!({
                "materialId": need.material_id,
                "materialCode": need.material_code,
                "materialName": need.material_name,
                "shortage": util::format_scaled(remaining, 6),
            }));
            if !partial {
                return Err(util::bad_msg(
                    locale,
                    "wm.stock_insufficient",
                    &format!("{} {}", need.material_code, need.material_name),
                ));
            }
        }
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "soId": so_id,
        "soNo": so_no,
        "partial": partial,
        "created": created,
        "createdCount": created.len(),
        "totalReserved": util::format_scaled(total_reserved, 6),
        "shortfalls": shortfalls,
    }))))
}

pub async fn reservation_remove(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(row) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT reservation_id, material_id, warehouse_id, quantity::text AS quantity, status \
         FROM wm_stock_reservation WHERE reservation_id = CAST($1 AS bigint) AND del_flag = '0') t",
        &[util::opt(id)],
    )
    .await?
    else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    if row.get("status").and_then(Value::as_str) == Some("ACTIVE") {
        let material_id = row.get("material_id").and_then(util::value_as_i64).unwrap_or(0);
        let warehouse_id = row.get("warehouse_id").and_then(util::value_as_i64).unwrap_or(0);
        let qty = row
            .get("quantity")
            .and_then(Value::as_str)
            .and_then(|text| util::parse_scaled(text, 6))
            .unwrap_or(0);
        release_reserved(conn, material_id, warehouse_id, qty).await?;
    }
    util::exec(
        conn,
        "UPDATE wm_stock_reservation SET del_flag = '1', update_time = now() WHERE reservation_id = CAST($1 AS bigint)",
        &[util::opt(id)],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": 1 }))))
}

pub async fn reservation_action(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path((id, action)): Path<(i64, String)>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let target = match action.as_str() {
        "release" => "RELEASED",
        "consume" => "CONSUMED",
        _ => return Err(util::bad(locale, "bill.invalid_status")),
    };
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(row) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT reservation_id, reservation_no, material_id, material_code, material_name, material_spec, base_uom_name, \
                   warehouse_id, warehouse_code, warehouse_name, quantity::text AS quantity, status \
            FROM wm_stock_reservation WHERE reservation_id = CAST($1 AS bigint) AND del_flag = '0') t",
        &[util::opt(id)],
    )
    .await?
    else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    if row.get("status").and_then(Value::as_str) != Some("ACTIVE") {
        return Err(util::bad(locale, "bill.invalid_status"));
    }
    let material_id = row.get("material_id").and_then(util::value_as_i64).unwrap_or(0);
    let warehouse_id = row.get("warehouse_id").and_then(util::value_as_i64).unwrap_or(0);
    let qty_micro = row
        .get("quantity")
        .and_then(Value::as_str)
        .and_then(|text| util::parse_scaled(text, 6))
        .unwrap_or(0);
    if action == "release" {
        release_reserved(conn, material_id, warehouse_id, qty_micro).await?;
    } else {
        // consume：按库存行 FIFO 扣减实物库存与预留量，并写 RESERVE_OUT 库存流水
        let reservation_no = row.get("reservation_no").and_then(Value::as_str).unwrap_or("").to_string();
        let material_code = row.get("material_code").and_then(Value::as_str).unwrap_or("").to_string();
        let material_name = row.get("material_name").and_then(Value::as_str).map(str::to_string);
        let material_spec = row.get("material_spec").and_then(Value::as_str).map(str::to_string);
        let uom_name = row.get("base_uom_name").and_then(Value::as_str).map(str::to_string);
        let wh_code = row.get("warehouse_code").and_then(Value::as_str).map(str::to_string);
        let wh_name = row.get("warehouse_name").and_then(Value::as_str).map(str::to_string);
        let stocks = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM ( \
                SELECT stock_id, COALESCE(stock_quantity, 0)::text AS stock_quantity, COALESCE(reserved_quantity, 0)::text AS reserved_quantity \
                FROM wm_material_stock WHERE del_flag = '0' AND material_id = CAST($1 AS bigint) AND warehouse_id = CAST($2 AS bigint) \
                  AND COALESCE(reserved_quantity, 0) > 0 AND COALESCE(stock_quantity, 0) > 0 ORDER BY stock_id) t",
            &[util::opt(material_id), util::opt(warehouse_id)],
        )
        .await?;
        let mut remaining = qty_micro;
        for stock in &stocks {
            if remaining <= 0 {
                break;
            }
            let stock_id = stock.get("stock_id").and_then(util::value_as_i64).unwrap_or(0);
            let before_qty = stock
                .get("stock_quantity")
                .and_then(Value::as_str)
                .and_then(|text| util::parse_scaled(text, 6))
                .unwrap_or(0);
            let reserved = stock
                .get("reserved_quantity")
                .and_then(Value::as_str)
                .and_then(|text| util::parse_scaled(text, 6))
                .unwrap_or(0);
            let take = reserved.min(before_qty).min(remaining);
            if take <= 0 {
                continue;
            }
            let after_qty = before_qty - take;
            let after_reserved = reserved - take;
            util::exec(
                conn,
                "UPDATE wm_material_stock SET stock_quantity = CAST($2 AS numeric), reserved_quantity = CAST($3 AS numeric), \
                     update_time = now() WHERE stock_id = CAST($1 AS bigint)",
                &[
                    util::opt(stock_id),
                    util::opt(util::format_scaled(after_qty, 6)),
                    util::opt(util::format_scaled(after_reserved, 6)),
                ],
            )
            .await?;
            let tx_id = util::next_id(conn, "wm_material_stock_tx", "tx_id").await?;
            util::exec(
                conn,
                "INSERT INTO wm_material_stock_tx \
                 (tx_id, tx_type, material_id, material_code, material_name, material_spec, base_uom_name, \
                  warehouse_id, warehouse_code, warehouse_name, source_doc_type, source_doc_id, source_doc_code, \
                  source_doc_line_id, material_stock_id, tx_flag, tx_quantity, before_quantity, after_quantity, \
                  tx_date, erp_date, tenant_id, create_by, create_time, del_flag) \
                 VALUES (CAST($1 AS bigint), 'RESERVE_OUT', CAST($2 AS bigint), $3, $4, $5, $6, CAST($7 AS bigint), $8, $9, \
                  'WM_RESERVATION', CAST($10 AS bigint), $11, 0, CAST($12 AS bigint), -1, \
                  CAST($13 AS numeric), CAST($14 AS numeric), CAST($15 AS numeric), now(), now(), $16, 1, now(), '0')",
                &[
                    util::opt(tx_id),
                    util::opt(material_id),
                    util::opt(&material_code),
                    material_name.clone(),
                    material_spec.clone(),
                    uom_name.clone(),
                    util::opt(warehouse_id),
                    wh_code.clone(),
                    wh_name.clone(),
                    util::opt(id),
                    util::opt(&reservation_no),
                    util::opt(stock_id),
                    util::opt(util::format_scaled(take, 6)),
                    util::opt(util::format_scaled(before_qty, 6)),
                    util::opt(util::format_scaled(after_qty, 6)),
                    util::opt(&auth.tenant_id),
                ],
            )
            .await?;
            remaining -= take;
        }
        if remaining > 0 {
            return Err(util::bad_msg(
                locale,
                "wm.stock_insufficient",
                &format!("{material_code} {}", material_name.unwrap_or_default()),
            ));
        }
    }
    util::exec(
        conn,
        "UPDATE wm_stock_reservation SET status = $2, update_time = now() WHERE reservation_id = CAST($1 AS bigint)",
        &[util::opt(id), util::opt(target)],
    )
    .await?;
    let updated = reservation_row(conn, locale, id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(updated)))
}

/// Day 97：预留改派——把 ACTIVE 预留从当前批次（或未指定批次的仓库汇总预留）改派到目标批次的可用库存上；
/// 支持整单改派与部分改派（`quantity` < 预留数量时拆分出一条新预留）；支持跨仓改派（`warehouse_id`）。
/// 原批次释放与目标批次占用在同一事务内完成，目标批次库存不足时整体回滚。
pub async fn reservation_reassign(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let batch_id = parse_i64_of(&body, "batch_id");
    let batch_code = text_of(&body, "batch_code");
    if batch_id.is_none() && batch_code.is_none() {
        return Err(util::bad(locale, "bill.required"));
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(row) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT reservation_id, reservation_no, material_id, material_code, material_name, material_spec, base_uom_name, \
                   warehouse_id, warehouse_code, warehouse_name, quantity::text AS quantity, status, source_doc_type, \
                   source_doc_no, remark, batch_id, batch_code, expire_time \
            FROM wm_stock_reservation WHERE reservation_id = CAST($1 AS bigint) AND del_flag = '0') t",
        &[util::opt(id)],
    )
    .await?
    else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    if row.get("status").and_then(Value::as_str) != Some("ACTIVE") {
        return Err(util::bad(locale, "bill.invalid_status"));
    }
    let material_id = row.get("material_id").and_then(util::value_as_i64).unwrap_or(0);
    let material_code = row.get("material_code").and_then(Value::as_str).unwrap_or("").to_string();
    let material_name = row.get("material_name").and_then(Value::as_str).unwrap_or("").to_string();
    let old_warehouse_id = row.get("warehouse_id").and_then(util::value_as_i64).unwrap_or(0);
    let old_batch_id = row.get("batch_id").and_then(util::value_as_i64);
    let old_batch_code = row
        .get("batch_code")
        .and_then(Value::as_str)
        .map(str::to_string)
        .filter(|v| !v.trim().is_empty());
    let qty_text = row.get("quantity").and_then(Value::as_str).unwrap_or("0");
    let qty_micro = util::parse_scaled(qty_text, 6).unwrap_or(0);
    if qty_micro <= 0 {
        return Err(util::bad(locale, "bill.line_invalid"));
    }
    let move_micro = match body.get("quantity").and_then(util::parse_qty) {
        Some(v) => v,
        None => qty_micro,
    };
    if move_micro <= 0 || move_micro > qty_micro {
        return Err(util::bad(locale, "bill.line_invalid"));
    }
    let partial = move_micro < qty_micro;

    let new_warehouse_id = parse_i64_of(&body, "warehouse_id").unwrap_or(old_warehouse_id);
    let (new_wh_code, new_wh_name) = if new_warehouse_id != old_warehouse_id {
        match util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT warehouse_code, warehouse_name FROM wm_warehouse \
             WHERE warehouse_id = CAST($1 AS bigint)) t",
            &[util::opt(new_warehouse_id)],
        )
        .await?
        {
            Some(wh) => (
                wh.get("warehouse_code").and_then(Value::as_str).unwrap_or("").to_string(),
                wh.get("warehouse_name").and_then(Value::as_str).unwrap_or("").to_string(),
            ),
            None => return Err(util::bad(locale, "wm.warehouse_not_found")),
        }
    } else {
        (
            row.get("warehouse_code").and_then(Value::as_str).unwrap_or("").to_string(),
            row.get("warehouse_name").and_then(Value::as_str).unwrap_or("").to_string(),
        )
    };

    // 目标批次必须与当前批次不同（同仓同批次改派无意义）。
    let same_batch = new_warehouse_id == old_warehouse_id
        && ((batch_id.is_some() && batch_id == old_batch_id)
            || (batch_id.is_none() && batch_code.is_some() && batch_code == old_batch_code));
    if same_batch {
        return Err(util::bad(locale, "wm.reservation_same_batch"));
    }

    // 目标批次在该物料+目标仓库下是否存在库存行。
    let target_rows = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM wm_material_stock WHERE del_flag = '0' AND tenant_id = $4 \
           AND material_id = CAST($1 AS bigint) AND warehouse_id = CAST($2 AS bigint) \
           AND ((CAST($3 AS bigint) IS NOT NULL AND batch_id = CAST($3 AS bigint)) \
             OR (CAST($3 AS bigint) IS NULL AND batch_code = $5))",
        &[
            util::opt(material_id),
            util::opt(new_warehouse_id),
            batch_id.map(|v| v.to_string()),
            util::opt(&auth.tenant_id),
            batch_code.clone(),
        ],
    )
    .await?
    .and_then(|text| text.parse::<i64>().ok())
    .unwrap_or(0);
    if target_rows == 0 {
        return Err(util::bad_msg(
            locale,
            "wm.batch_not_found",
            &format!("{material_code} {material_name}"),
        ));
    }

    let move_text = util::format_scaled(move_micro, 6);
    let move_dec: rust_decimal::Decimal = move_text.parse().unwrap_or_default();

    // 1) 释放原批次（无批次信息的历史预留回退按仓库汇总释放）。
    let has_old_batch = old_batch_id.is_some() || old_batch_code.is_some();
    let mut released = false;
    if has_old_batch {
        released = hede_ERP_infra::repositories::stock_reservation::release_from_specific_batch(
            conn,
            &auth.tenant_id,
            material_id,
            old_warehouse_id,
            old_batch_id,
            old_batch_code.as_deref(),
            move_dec,
        )
        .await?;
    }
    if !released {
        release_reserved(conn, material_id, old_warehouse_id, move_micro).await?;
    }

    // 2) 在目标批次占用；可用量不足时返回错误，整事务回滚（原批次释放一并撤销）。
    let Some(alloc) = hede_ERP_infra::repositories::stock_reservation::reserve_in_specific_batch(
        conn,
        &auth.tenant_id,
        material_id,
        new_warehouse_id,
        batch_id,
        batch_code.as_deref(),
        move_dec,
    )
    .await?
    else {
        return Err(util::bad_msg(
            locale,
            "wm.stock_insufficient",
            &format!("{material_code} {material_name}"),
        ));
    };
    let new_batch_id_text = alloc.batch_id.map(|v| v.to_string());
    let new_expire_text = alloc.expire_date.map(|d| d.to_rfc3339());

    if !partial {
        util::exec(
            conn,
            "UPDATE wm_stock_reservation SET batch_id = CAST($2 AS bigint), batch_code = $3, expire_date = CAST($4 AS timestamptz), \
                 warehouse_id = CAST($5 AS bigint), warehouse_code = $6, warehouse_name = $7, update_time = now() \
             WHERE reservation_id = CAST($1 AS bigint)",
            &[
                util::opt(id),
                new_batch_id_text.clone(),
                alloc.batch_code.clone(),
                new_expire_text.clone(),
                util::opt(new_warehouse_id),
                util::opt(&new_wh_code),
                util::opt(&new_wh_name),
            ],
        )
        .await?;
        let updated = reservation_row(conn, locale, id).await?;
        tx.commit().await?;
        return Ok(Json(ApiEnvelope::ok(json!({
            "reservation": updated,
            "newReservation": Value::Null,
            "movedQuantity": move_text,
            "partial": false
        }))));
    }

    // 部分改派：原预留扣减数量，拆分出的数量生成一条新预留（沿用原预留的物料/来源单据）。
    let stay_micro = qty_micro - move_micro;
    util::exec(
        conn,
        "UPDATE wm_stock_reservation SET quantity = CAST($2 AS numeric), update_time = now() WHERE reservation_id = CAST($1 AS bigint)",
        &[util::opt(id), util::opt(util::format_scaled(stay_micro, 6))],
    )
    .await?;
    let new_reservation_id = util::next_id(conn, "wm_stock_reservation", "reservation_id").await?;
    let prefix = format!("RSV{}", chrono::Utc::now().format("%Y%m%d"));
    let new_reservation_no = util::next_doc_no(conn, "wm_stock_reservation", "reservation_no", &prefix).await?;
    util::exec(
        conn,
        "INSERT INTO wm_stock_reservation (reservation_id, tenant_id, reservation_no, material_id, material_code, material_name, \
             material_spec, base_uom_name, warehouse_id, warehouse_code, warehouse_name, quantity, status, source_doc_type, source_doc_no, \
             remark, create_dept, create_by, create_time, update_time, del_flag, batch_id, batch_code, expire_date, expire_time) \
         VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, $6, $7, $8, CAST($9 AS bigint), $10, $11, \
             CAST($12 AS numeric), 'ACTIVE', $13, $14, $15, 103, 1, now(), now(), '0', \
             CAST($16 AS bigint), $17, CAST($18 AS timestamptz), CAST($19 AS timestamptz))",
        &[
            util::opt(new_reservation_id),
            util::opt(&auth.tenant_id),
            util::opt(&new_reservation_no),
            util::opt(material_id),
            util::opt(&material_code),
            util::opt(&material_name),
            row.get("material_spec").and_then(Value::as_str).map(str::to_string),
            row.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
            util::opt(new_warehouse_id),
            util::opt(&new_wh_code),
            util::opt(&new_wh_name),
            util::opt(&move_text),
            row.get("source_doc_type").and_then(Value::as_str).map(str::to_string),
            row.get("source_doc_no").and_then(Value::as_str).map(str::to_string),
            Some("REASSIGN".to_string()),
            new_batch_id_text.clone(),
            alloc.batch_code.clone(),
            new_expire_text.clone(),
            row.get("expire_time").and_then(Value::as_str).map(str::to_string),
        ],
    )
    .await?;
    let updated = reservation_row(conn, locale, id).await?;
    let created = reservation_row(conn, locale, new_reservation_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "reservation": updated,
        "newReservation": created,
        "movedQuantity": move_text,
        "partial": true
    }))))
}

// ---------------------------------------------------------------------------
// 序列号规则（bd_serial_number_rule）与序列号台账（wm_sn）—— 配置驱动
// ---------------------------------------------------------------------------

static SN_RULE_FIELDS: &[Field] = &[
    Field { col: "rule_code", kind: Kind::Text, required: true },
    Field { col: "rule_name", kind: Kind::Text, required: true },
    Field { col: "rule_type", kind: Kind::Text, required: true },
    Field { col: "prefix", kind: Kind::Text, required: false },
    Field { col: "date_format", kind: Kind::Text, required: false },
    Field { col: "seq_length", kind: Kind::Int, required: false },
    Field { col: "seq_cycle", kind: Kind::Text, required: false },
    Field { col: "check_digit_rule", kind: Kind::Text, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static SN_RULE: BillSpec = BillSpec {
    table: "bd_serial_number_rule",
    pk: "rule_id",
    no_col: "",
    no_letter: "",
    status_col: "status",
    initial_status: "ACTIVE",
    editable: &["ACTIVE"],
    select: "rule_id, rule_code, rule_name, rule_type, prefix, date_format, seq_length, seq_cycle, check_digit_rule, status, remark, rule_version, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR rule_code ILIKE '%' || $1 || '%' OR rule_name ILIKE '%' || $1 || '%' OR COALESCE(prefix, '') ILIKE '%' || $1 || '%' OR COALESCE(remark, '') ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: SN_RULE_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};

static SN_FIELDS: &[Field] = &[
    Field { col: "sn_code", kind: Kind::Text, required: true },
    Field { col: "material_id", kind: Kind::Int, required: true },
    Field { col: "warehouse_id", kind: Kind::Int, required: false },
    Field { col: "batch_code", kind: Kind::Text, required: false },
    Field { col: "source_doc_no", kind: Kind::Text, required: false },
    Field { col: "production_date", kind: Kind::OptDate, required: false },
    Field { col: "expiry_date", kind: Kind::OptDate, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static SN_LOOKUPS: &[Lookup] = &[
    Lookup { fk: "material_id", code_col: "material_code", name_col: "material_name", source: "material" },
    Lookup { fk: "warehouse_id", code_col: "warehouse_code", name_col: "warehouse_name", source: "warehouse" },
];
static SN_ACTIONS: &[Action] = &[
    Action { name: "issue", from: &["REGISTERED", "IN_STOCK"], to: "ISSUED", effect: Effect::None, stamp_now: &[] },
    Action { name: "scrap", from: &["REGISTERED", "IN_STOCK"], to: "SCRAPPED", effect: Effect::None, stamp_now: &[] },
];
static SN: BillSpec = BillSpec {
    table: "wm_sn",
    pk: "sn_id",
    no_col: "",
    no_letter: "",
    status_col: "status",
    initial_status: "REGISTERED",
    editable: &[],
    select: "sn_id, sn_code, material_id, material_code, material_name, material_spec, batch_code, warehouse_id, warehouse_code, warehouse_name, status, source_doc_type, source_doc_no, rule_id, production_date, expiry_date, remark, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR sn_code ILIKE '%' || $1 || '%' OR COALESCE(material_code, '') ILIKE '%' || $1 || '%' OR COALESCE(material_name, '') ILIKE '%' || $1 || '%' OR COALESCE(warehouse_name, '') ILIKE '%' || $1 || '%' OR COALESCE(source_doc_no, '') ILIKE '%' || $1 || '%')",
    lookups: SN_LOOKUPS,
    fields: SN_FIELDS,
    lines: None,
    sums: &[],
    actions: SN_ACTIONS,
};

bill_api!(SN_RULE, snrule_list, snrule_get, snrule_create, snrule_update, snrule_remove, snrule_action);
bill_api!(SN, sn_list, sn_get, sn_create, sn_update, sn_remove, sn_action);

// ---------------------------------------------------------------------------
// 按规则批量生成序列号
// ---------------------------------------------------------------------------

pub async fn sn_generate(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let rule_id = parse_i64_of(&body, "rule_id");
    let rule_code = text_of(&body, "rule_code");
    let rule_sql = if rule_id.is_some() {
        "SELECT row_to_json(t)::text FROM (SELECT rule_id, rule_code, rule_name, COALESCE(prefix, '') AS prefix, \
             COALESCE(date_format, '') AS date_format, COALESCE(seq_length, 4) AS seq_length, COALESCE(rule_version, 1) AS rule_version, status \
         FROM bd_serial_number_rule WHERE rule_id = CAST($1 AS bigint) AND del_flag = '0') t"
    } else {
        "SELECT row_to_json(t)::text FROM (SELECT rule_id, rule_code, rule_name, COALESCE(prefix, '') AS prefix, \
             COALESCE(date_format, '') AS date_format, COALESCE(seq_length, 4) AS seq_length, COALESCE(rule_version, 1) AS rule_version, status \
         FROM bd_serial_number_rule WHERE rule_code = $1 AND del_flag = '0' LIMIT 1) t"
    };
    let rule_key = rule_id
        .map(|value| value.to_string())
        .or_else(|| rule_code.clone())
        .ok_or_else(|| util::bad(locale, "bill.required"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(rule) = util::one(conn, rule_sql, &[util::opt(&rule_key)]).await? else {
        return Err(util::bad(locale, "wm.sn_rule_missing"));
    };
    if rule.get("status").and_then(Value::as_str) != Some("ACTIVE") {
        return Err(util::bad(locale, "wm.sn_rule_missing"));
    }
    let Some(material_id) = parse_i64_of(&body, "material_id") else {
        return Err(util::bad(locale, "bill.required"));
    };
    let Some(quantity) = text_of(&body, "quantity").and_then(|text| text.parse::<i64>().ok()) else {
        return Err(util::bad(locale, "bill.required"));
    };
    if quantity <= 0 || quantity > 500 {
        return Err(util::bad(locale, "bill.line_invalid"));
    }
    let Some(material) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT material_id, material_code, material_name, material_spec \
         FROM bd_material WHERE material_id = CAST($1 AS bigint) AND del_flag = '0') t",
        &[util::opt(material_id)],
    )
    .await?
    else {
        return Err(util::bad(locale, "bill.lookup_invalid"));
    };
    let warehouse_id = parse_i64_of(&body, "warehouse_id").filter(|value| *value > 0);
    let (warehouse_code, warehouse_name) = match warehouse_id {
        Some(wid) => {
            let Some(warehouse) = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT warehouse_code, warehouse_name FROM wm_warehouse \
                 WHERE warehouse_id = CAST($1 AS bigint)) t",
                &[util::opt(wid)],
            )
            .await?
            else {
                return Err(util::bad(locale, "wm.warehouse_not_found"));
            };
            (
                warehouse.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
                warehouse.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
            )
        }
        None => (None, None),
    };
    let production_date = util::optional_date(locale, text_of(&body, "production_date").as_deref())?;
    let expiry_date = util::optional_date(locale, text_of(&body, "expiry_date").as_deref())?;
    let prefix = rule.get("prefix").and_then(Value::as_str).unwrap_or("").to_string();
    let date_format = rule.get("date_format").and_then(Value::as_str).unwrap_or("").to_string();
    let date_part = if date_format.is_empty() {
        String::new()
    } else {
        let fmt = date_format
            .replace("yyyy", "%Y")
            .replace("yy", "%y")
            .replace("MM", "%m")
            .replace("dd", "%d");
        chrono::Utc::now().format(&fmt).to_string()
    };
    let base = format!("{prefix}{date_part}");
    let seq_text = util::scalar(
        conn,
        "SELECT COALESCE(MAX(CAST(SUBSTRING(sn_code FROM LENGTH($1) + 1) AS bigint)), 0)::text \
         FROM wm_sn WHERE sn_code LIKE $1 || '%' AND SUBSTRING(sn_code FROM LENGTH($1) + 1) ~ '^[0-9]+$'",
        &[util::opt(&base)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    let start_seq = seq_text.parse::<i64>().unwrap_or(0);
    let width = rule
        .get("seq_length")
        .and_then(util::value_as_i64)
        .unwrap_or(4)
        .clamp(1, 12) as usize;
    let rule_id_value = rule.get("rule_id").and_then(util::value_as_i64).unwrap_or(0);
    let material_code = material.get("material_code").and_then(Value::as_str).unwrap_or("").to_string();
    let material_name = material.get("material_name").and_then(Value::as_str).unwrap_or("").to_string();
    let material_spec = material.get("material_spec").and_then(Value::as_str).map(str::to_string);
    let source_doc_type = text_of(&body, "source_doc_type").unwrap_or_else(|| "MANUAL_GEN".to_string());
    let source_doc_no = text_of(&body, "source_doc_no");
    let remark = text_of(&body, "remark");
    let mut sn_id = util::next_id(conn, "wm_sn", "sn_id").await?;
    let first_id = sn_id;
    for offset in 1..=quantity {
        let seq_no = start_seq + offset;
        let sn_code = format!("{base}{seq_no:0width$}");
        util::exec(
            conn,
            "INSERT INTO wm_sn (sn_id, tenant_id, sn_code, material_id, material_code, material_name, material_spec, \
                 warehouse_id, warehouse_code, warehouse_name, status, source_doc_type, source_doc_no, rule_id, \
                 production_date, expiry_date, remark, identity_version, create_dept, create_by, create_time, update_time, del_flag) \
             VALUES (CAST($1 AS bigint), $16, $2, CAST($3 AS bigint), $4, $5, $6, CAST($7 AS bigint), $8, $9, \
                 'REGISTERED', $10, $11, CAST($12 AS bigint), CAST($13 AS date), CAST($14 AS date), $15, 1, 103, 1, now(), now(), '0')",
            &[
                util::opt(sn_id),
                util::opt(&sn_code),
                util::opt(material_id),
                util::opt(&material_code),
                util::opt(&material_name),
                material_spec.clone(),
                warehouse_id.map(|v| v.to_string()),
                warehouse_code.clone(),
                warehouse_name.clone(),
                util::opt(&source_doc_type),
                source_doc_no.clone(),
                util::opt(rule_id_value),
                production_date.clone(),
                expiry_date.clone(),
                remark.clone(),
                util::opt(&auth.tenant_id),
            ],
        )
        .await?;
        sn_id += 1;
    }
    let items = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT sn_id, sn_code, material_id, material_code, material_name, material_spec, \
             batch_code, warehouse_id, warehouse_code, warehouse_name, status, source_doc_type, source_doc_no, rule_id, \
             production_date, expiry_date, remark, create_time \
         FROM wm_sn WHERE sn_id >= CAST($1 AS bigint) AND sn_id < CAST($2 AS bigint) AND del_flag = '0' ORDER BY sn_id) t",
        &[util::opt(first_id), util::opt(sn_id)],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "created": quantity,
        "ruleId": rule_id_value,
        "ruleCode": rule.get("rule_code").cloned().unwrap_or(Value::Null),
        "items": items,
    }))))
}


/// Day 108：扫描到期的 ACTIVE 预留并自动释放（worker 与手动接口共用）。
/// 到期条件：status='ACTIVE' AND expire_time IS NOT NULL AND expire_time <= now()；
/// 释放库存占用后置 status='EXPIRED'、release_reason='TIMEOUT'、release_time=now()。
pub async fn expire_due_reservations(pool: &sqlx::PgPool, limit: i64) -> Result<Value, ApiError> {
    let mut tx = pool.begin().await?;
    let conn = &mut *tx;
    let due = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT reservation_id, reservation_no, material_id, material_code, material_name, warehouse_id, \
                   quantity::text AS quantity, expire_time \
            FROM wm_stock_reservation \
            WHERE del_flag = '0' AND status = 'ACTIVE' AND expire_time IS NOT NULL AND expire_time <= now() \
            ORDER BY expire_time ASC, reservation_id ASC LIMIT CAST($1 AS bigint) FOR UPDATE SKIP LOCKED) t",
        &[util::opt(limit.clamp(1, 500))],
    )
    .await?;
    let mut expired: Vec<Value> = Vec::new();
    let mut total_released: i128 = 0;
    for row in &due {
        let reservation_id = row.get("reservation_id").and_then(util::value_as_i64).unwrap_or(0);
        let material_id = row.get("material_id").and_then(util::value_as_i64).unwrap_or(0);
        let warehouse_id = row.get("warehouse_id").and_then(util::value_as_i64).unwrap_or(0);
        let qty_micro = row
            .get("quantity")
            .and_then(Value::as_str)
            .and_then(|text| util::parse_scaled(text, 6))
            .unwrap_or(0);
        if qty_micro > 0 {
            release_reserved(conn, material_id, warehouse_id, qty_micro).await?;
        }
        util::exec(
            conn,
            "UPDATE wm_stock_reservation SET status = 'EXPIRED', release_reason = 'TIMEOUT', release_time = now(), update_time = now() \
             WHERE reservation_id = CAST($1 AS bigint)",
            &[util::opt(reservation_id)],
        )
        .await?;
        total_released += qty_micro;
        expired.push(json!({
            "reservationId": reservation_id,
            "reservationNo": row.get("reservation_no"),
            "materialId": material_id,
            "materialCode": row.get("material_code"),
            "warehouseId": warehouse_id,
            "quantity": row.get("quantity"),
            "releasedQuantity": util::format_scaled(qty_micro, 6),
        }));
    }
    tx.commit().await?;
    Ok(json!({
        "checked": due.len(),
        "expiredCount": expired.len(),
        "expired": expired,
        "releasedQuantity": util::format_scaled(total_released, 6),
    }))
}

/// 手动触发一次预留超时释放扫描（POST /api/v1/erp/wm/reservations/expire）。
pub async fn reservation_expire_due(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(_auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _locale = locale::resolve(&headers, query.lang.as_deref());
    let result = expire_due_reservations(&state.pool, 200).await?;
    Ok(Json(ApiEnvelope::ok(result)))
}
