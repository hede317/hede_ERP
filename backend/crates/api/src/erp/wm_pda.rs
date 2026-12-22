//! Day 20 / Batch B-5：erp/wm 第五批——PDA 仓储执行（4 个原版 Controller / 18 接口，挂载 `/api/v1/app/pda`）：
//! `AppPdaIssueController` 4（生产发料待办/详情/拣货/缺货完成）、`AppPdaReturnController` 4（退料待办/详情/核销/完成）、
//! `AppPdaHandoverController` 4（上料交接待办/详情/核销/签收）、`AppPdaTransferController` 6（移库待办/详情/下架/上架/撤销下架/执行）。
//! 业务动作结果按原版 `PdaActionResultVo` 返回 HTTP 200 + `ok/nextAction/submissionState/...`；
//! 移库与交接签收统一写 `TRANSFER_OUT`/`TRANSFER_IN` 双向流水并结转账面成本；退料写 `RETURN_IN`/`SCRAP` 流水。

use axum::body::Bytes;
use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use hede_ERP_common::i18n::{t, Locale};
use hede_ERP_common::ApiEnvelope;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgConnection;

use crate::error::{error_message, ApiError, ApiResult};
use crate::locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;

use super::util;
use super::wm_master::page_json;
use super::wm_prod::{execute_issue_core, issue_full, recalc_issue_totals};

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PdaQuery {
    pub lang: Option<String>,
    pub page: Option<i64>,
    #[serde(alias = "pageNum")]
    pub page_num: Option<i64>,
    pub page_size: Option<i64>,
    pub keyword: Option<String>,
}

impl PdaQuery {
    fn paging(&self) -> (i64, i64) {
        let page = self.page.or(self.page_num).unwrap_or(1).max(1);
        let size = self.page_size.unwrap_or(10).clamp(1, 100);
        (page, size)
    }
}

fn clean(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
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

fn dec_micro(value: Option<&Value>) -> Option<i128> {
    val_text(value).and_then(|v| util::parse_scaled(&v, 6))
}

fn field_dec(body: &Value, key: &str) -> Option<i128> {
    dec_micro(body.get(key).or_else(|| body.get(camel_alias(key).as_str())))
}

fn camel_alias(key: &str) -> String {
    let mut out = String::new();
    let mut upper = false;
    for c in key.chars() {
        if c == '_' {
            upper = true;
        } else if upper {
            out.extend(c.to_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out
}

fn field_int(body: &Value, key: &str) -> Option<i64> {
    val_text(body.get(key).or_else(|| body.get(camel_alias(key).as_str())))
        .and_then(|v| v.parse::<i64>().ok())
}

fn field_txt(body: &Value, key: &str) -> Option<String> {
    val_text(body.get(key).or_else(|| body.get(camel_alias(key).as_str())))
}

fn qty_valid(micro: Option<i128>) -> Option<i128> {
    match micro {
        Some(v) if v > 0 && v % 100 == 0 => Some(v),
        _ => None,
    }
}

fn qty_text(micro: i128) -> String {
    util::format_scaled(micro, 6)
}

fn pda_ok(next_action: &str, submission: Option<&str>, replayed: bool, recommended: Option<&str>) -> Value {
    json!({
        "ok": true,
        "message": Value::Null,
        "nextAction": next_action,
        "recommendedLocation": recommended,
        "replayed": replayed,
        "submissionState": submission,
    })
}

fn pda_fail(loc: Locale, key: &str, recommended: Option<&str>) -> Value {
    json!({
        "ok": false,
        "message": t(loc, key),
        "nextAction": Value::Null,
        "recommendedLocation": recommended,
        "replayed": false,
        "submissionState": Value::Null,
    })
}

fn pda_fail_msg(message: &str, recommended: Option<&str>) -> Value {
    json!({
        "ok": false,
        "message": message,
        "nextAction": Value::Null,
        "recommendedLocation": recommended,
        "replayed": false,
        "submissionState": Value::Null,
    })
}

fn ok_response(payload: Value) -> ApiResult<Value> {
    Ok(Json(ApiEnvelope::ok(payload)))
}

fn parse_body(body: &Bytes) -> Value {
    let text = String::from_utf8_lossy(body).trim().to_string();
    if text.is_empty() {
        return Value::Object(serde_json::Map::new());
    }
    serde_json::from_str(&text).unwrap_or(Value::Object(serde_json::Map::new()))
}

// ==================== 共用：库存移动（TRANSFER_OUT/TRANSFER_IN） ====================

fn snap_get<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

async fn insert_move_tx(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    tx_id: i64,
    tx_type: &str,
    tx_flag: i64,
    doc_type: &str,
    doc_id: i64,
    doc_code: &str,
    line_id: i64,
    stock_id: i64,
    material: &Value,
    batch_id: Option<i64>,
    batch_code: Option<&str>,
    warehouse_id: i64,
    warehouse_code: Option<&str>,
    warehouse_name: Option<&str>,
    area: &Value,
    location: &Value,
    qty: &str,
    before: &str,
    after: &str,
    unit_cost: &str,
    amount: &str,
    related_tx_id: Option<i64>,
    remark: &str,
) -> Result<(), ApiError> {
    util::exec(
        conn,
        "INSERT INTO wm_material_stock_tx (tx_id, tx_type, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, batch_id, batch_code, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, source_doc_type, source_doc_id, source_doc_code, source_doc_line_id, material_stock_id, tx_flag, tx_quantity, before_quantity, after_quantity, tx_date, related_tx_id, erp_date, unit_cost, tx_amount, remark, tenant_id, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, $7, $8, CAST($9 AS bigint), $10, CAST($11 AS bigint), $12, $13, CAST($14 AS bigint), $15, $16, CAST($17 AS bigint), $18, $19, $20, CAST($21 AS bigint), $22, CAST($23 AS bigint), CAST($24 AS bigint), CAST($25 AS bigint), CAST($26 AS numeric), CAST($27 AS numeric), CAST($28 AS numeric), now(), CAST($29 AS bigint), now(), CAST($30 AS numeric), CAST($31 AS numeric), $32, $33, CAST($34 AS bigint), now(), '0')",
        &[
            util::opt(tx_id), Some(tx_type.to_string()),
            material.get("material_id").and_then(Value::as_i64).map(|v| v.to_string()),
            snap_get(material, "material_code").map(str::to_string),
            snap_get(material, "material_name").map(str::to_string),
            snap_get(material, "material_spec").map(str::to_string),
            snap_get(material, "base_uom_id").map(str::to_string),
            snap_get(material, "base_uom_name").map(str::to_string),
            batch_id.map(|v| v.to_string()), batch_code.map(str::to_string),
            util::opt(warehouse_id), warehouse_code.map(str::to_string), warehouse_name.map(str::to_string),
            area.get("area_id").and_then(Value::as_i64).map(|v| v.to_string()),
            snap_get(area, "area_code").map(str::to_string), snap_get(area, "area_name").map(str::to_string),
            location.get("location_id").and_then(Value::as_i64).map(|v| v.to_string()),
            snap_get(location, "location_code").map(str::to_string), snap_get(location, "location_name").map(str::to_string),
            Some(doc_type.to_string()), util::opt(doc_id), Some(doc_code.to_string()),
            util::opt(line_id), util::opt(stock_id), util::opt(tx_flag),
            Some(qty.to_string()), Some(before.to_string()), Some(after.to_string()),
            related_tx_id.map(|v| v.to_string()),
            Some(unit_cost.to_string()), Some(amount.to_string()), Some(remark.to_string()),
            util::opt(tenant), util::opt(user_id),
        ],
    )
    .await?;
    Ok(())
}

/// 将一个库位/批次的可用库存移到另一库位；FEFO 扣减并按账面成本结转，写双向流水。
pub(crate) async fn move_stock(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    doc_type: &str,
    doc_id: i64,
    doc_code: &str,
    line_id: i64,
    material_id: i64,
    batch_id: Option<i64>,
    batch_code: Option<&str>,
    qty: i128,
    from_wh: i64,
    from_loc: i64,
    to_wh: i64,
    to_loc: i64,
    loc: Locale,
) -> Result<(), ApiError> {
    if from_loc == to_loc || qty <= 0 {
        return Err(util::bad(loc, "wm.pda_location_invalid"));
    }
    let target = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT l.location_id, l.location_code, l.location_name, l.area_id, a.area_code, a.area_name, w.warehouse_code, w.warehouse_name \
            FROM wm_storage_location l LEFT JOIN wm_storage_area a ON a.area_id = l.area_id AND a.tenant_id = l.tenant_id AND a.del_flag = '0' \
            JOIN wm_warehouse w ON w.warehouse_id = l.warehouse_id AND w.tenant_id = l.tenant_id AND w.del_flag = '0' \
            WHERE l.location_id = CAST($1 AS bigint) AND l.warehouse_id = CAST($2 AS bigint) AND l.tenant_id = $3 AND l.del_flag = '0' AND l.enable_flag = 1 AND COALESCE(l.frozen_flag, 0) = 0) t",
        &[util::opt(to_loc), util::opt(to_wh), util::opt(tenant)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "wm.pda_location_invalid"))?;
    if target.get("area_id").map(Value::is_null).unwrap_or(true) {
        return Err(util::bad(loc, "wm.pda_location_invalid"));
    }
    let to_code = snap_get(&target, "warehouse_code").map(str::to_string);
    let to_name = snap_get(&target, "warehouse_name").map(str::to_string);
    let stocks = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT s.stock_id, s.material_id, s.material_code, s.material_name, s.material_spec, s.base_uom_id, s.base_uom_name, s.batch_id, s.batch_code, s.warehouse_id, s.warehouse_code, s.warehouse_name, s.area_id, s.area_code, s.area_name, s.location_id, s.location_code, s.location_name, s.stock_quantity::text AS stock_quantity, COALESCE(s.reserved_quantity, 0)::text AS reserved_quantity, COALESCE(s.unit_cost, 0)::text AS unit_cost, COALESCE(s.total_cost, 0)::text AS total_cost, COALESCE(s.version, 0) AS version, s.expire_date::text AS expire_date, s.recpt_date::text AS recpt_date, COALESCE(s.tracking_version, 1) AS tracking_version \
            FROM wm_material_stock s WHERE s.tenant_id = $1 AND s.material_id = CAST($2 AS bigint) AND s.warehouse_id = CAST($3 AS bigint) AND s.location_id = CAST($4 AS bigint) \
              AND s.del_flag = '0' AND COALESCE(s.frozen_flag, 0) = 0 AND s.sn_id IS NULL AND COALESCE(s.tracking_version, 1) < 2 \
              AND COALESCE(s.reserved_quantity, 0) >= 0 AND s.stock_quantity - COALESCE(s.reserved_quantity, 0) > 0 \
              AND (s.expire_date IS NULL OR s.expire_date >= CURRENT_DATE) \
              AND (CAST($5 AS bigint) IS NULL OR s.batch_id = CAST($5 AS bigint)) \
              AND (CAST($6 AS text) IS NULL OR COALESCE(s.batch_code, '') = $6) \
            ORDER BY s.expire_date IS NULL ASC, s.expire_date ASC, s.recpt_date ASC, s.stock_id ASC LIMIT 200 FOR UPDATE) t",
        &[
            util::opt(tenant), util::opt(material_id), util::opt(from_wh), util::opt(from_loc),
            batch_id.map(|v| v.to_string()),
            batch_code.map(str::to_string),
        ],
    )
    .await?;
    let mut remaining = qty;
    for stock in &stocks {
        if remaining <= 0 {
            break;
        }
        let stock_qty = dec_micro(stock.get("stock_quantity")).unwrap_or(0);
        let reserved = dec_micro(stock.get("reserved_quantity")).unwrap_or(0);
        let available = (stock_qty - reserved).max(0);
        if available <= 0 {
            continue;
        }
        let take = available.min(remaining);
        let before_total = dec_micro(stock.get("total_cost")).unwrap_or(0);
        let amount = if stock_qty > 0 { (before_total * take + stock_qty / 2) / stock_qty } else { 0 };
        let after_qty = stock_qty - take;
        let after_total = (before_total - amount).max(0);
        let new_unit_cost = if after_qty > 0 { (after_total * 1_000_000 + after_qty / 2) / after_qty } else { 0 };
        let take_s = qty_text(take);
        let stock_id = stock.get("stock_id").and_then(Value::as_i64).unwrap_or(0);
        let version = stock.get("version").and_then(Value::as_i64).unwrap_or(0);
        let updated = util::exec(
            conn,
            "UPDATE wm_material_stock SET stock_quantity = stock_quantity - CAST($2 AS numeric), total_cost = CAST($3 AS numeric), unit_cost = CAST($4 AS numeric), version = COALESCE(version, 0) + 1, update_time = now() \
             WHERE stock_id = CAST($1 AS bigint) AND del_flag = '0' AND COALESCE(frozen_flag, 0) = 0 AND COALESCE(reserved_quantity, 0) >= 0 \
               AND stock_quantity - COALESCE(reserved_quantity, 0) >= CAST($2 AS numeric) AND COALESCE(version, 0) = CAST($5 AS integer)",
            &[
                util::opt(stock_id), Some(take_s.clone()), Some(qty_text(after_total)),
                Some(qty_text(new_unit_cost)), util::opt(version),
            ],
        )
        .await?;
        if updated != 1 {
            return Err(util::bad(loc, "wm.pda_stock_shortage"));
        }
        let out_tx_id = util::next_id(conn, "wm_material_stock_tx", "tx_id").await?;
        let in_tx_id = out_tx_id + 1;
        let src_batch_id = stock.get("batch_id").and_then(Value::as_i64);
        let src_batch_code = stock.get("batch_code").and_then(Value::as_str).map(str::to_string);
        let out_unit_cost = if take > 0 { (amount * 1_000_000 + take / 2) / take } else { 0 };
        let src_area = json!({"area_id": stock.get("area_id"), "area_code": stock.get("area_code"), "area_name": stock.get("area_name")});
        let src_loc = json!({"location_id": stock.get("location_id"), "location_code": stock.get("location_code"), "location_name": stock.get("location_name")});
        insert_move_tx(
            conn, tenant, user_id, out_tx_id, "TRANSFER_OUT", -1, doc_type, doc_id, doc_code, line_id, stock_id,
            stock, src_batch_id, src_batch_code.as_deref(), from_wh,
            stock.get("warehouse_code").and_then(Value::as_str), stock.get("warehouse_name").and_then(Value::as_str),
            &src_area, &src_loc, &take_s, &qty_text(stock_qty), &qty_text(after_qty),
            &qty_text(out_unit_cost), &qty_text(amount), Some(in_tx_id), "库存移库/交接出库",
        )
        .await?;
        // 目标库存：同物料/仓/库位/批次（与效期），找或建
        let src_expire = stock.get("expire_date").and_then(Value::as_str).map(str::to_string);
        let dest = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT stock_id, stock_quantity::text AS stock_quantity, COALESCE(total_cost, 0)::text AS total_cost, COALESCE(version, 0) AS version \
                FROM wm_material_stock WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) AND warehouse_id = CAST($3 AS bigint) AND location_id = CAST($4 AS bigint) \
                  AND del_flag = '0' AND COALESCE(frozen_flag, 0) = 0 AND sn_id IS NULL AND COALESCE(tracking_version, 1) < 2 \
                  AND ((CAST($5 AS bigint) IS NOT NULL AND batch_id = CAST($5 AS bigint)) OR (CAST($5 AS bigint) IS NULL AND batch_id IS NULL AND COALESCE(batch_code, '') = $6)) \
                ORDER BY stock_id LIMIT 1 FOR UPDATE) t",
            &[util::opt(tenant), util::opt(material_id), util::opt(to_wh), util::opt(to_loc), src_batch_id.map(|v| v.to_string()), Some(src_batch_code.clone().unwrap_or_default())],
        )
        .await?;
        let (dest_id, dest_before, dest_after, dest_total, dest_version) = if let Some(d) = dest {
            let did = d.get("stock_id").and_then(Value::as_i64).unwrap_or(0);
            let bq = dec_micro(d.get("stock_quantity")).unwrap_or(0);
            let btotal = dec_micro(d.get("total_cost")).unwrap_or(0);
            let dv = d.get("version").and_then(Value::as_i64).unwrap_or(0);
            let atotal = btotal + amount;
            let updated = util::exec(
                conn,
                "UPDATE wm_material_stock SET stock_quantity = stock_quantity + CAST($2 AS numeric), total_cost = CAST($3 AS numeric), unit_cost = CAST($4 AS numeric), version = COALESCE(version, 0) + 1, update_time = now() WHERE stock_id = CAST($1 AS bigint) AND COALESCE(version, 0) = CAST($5 AS integer)",
                &[
                    util::opt(did), Some(take_s.clone()), Some(qty_text(atotal)),
                    Some(qty_text(if bq + take > 0 { (atotal * 1_000_000 + (bq + take) / 2) / (bq + take) } else { 0 })),
                    util::opt(dv),
                ],
            )
            .await?;
            if updated != 1 {
                return Err(util::bad(loc, "wm.pda_stock_shortage"));
            }
            (did, bq, bq + take, atotal, dv)
        } else {
            let new_id = util::next_id(conn, "wm_material_stock", "stock_id").await?;
            util::exec(
                conn,
                "INSERT INTO wm_material_stock (stock_id, tenant_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, batch_id, batch_code, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, stock_quantity, reserved_quantity, unit_cost, total_cost, frozen_flag, version, tracking_version, expire_date, recpt_date, del_flag, create_by, create_time) \
                 VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, $7, $8, CAST($9 AS bigint), $10, CAST($11 AS bigint), $12, $13, CAST($14 AS bigint), $15, $16, CAST($17 AS bigint), $18, $19, CAST($20 AS numeric), 0, CAST($21 AS numeric), CAST($22 AS numeric), 0, 0, CAST($23 AS integer), CAST($24 AS date), CAST($25 AS date), '0', CAST($26 AS bigint), now())",
                &[
                    util::opt(new_id), util::opt(tenant), util::opt(material_id),
                    stock.get("material_code").and_then(Value::as_str).map(str::to_string),
                    stock.get("material_name").and_then(Value::as_str).map(str::to_string),
                    stock.get("material_spec").and_then(Value::as_str).map(str::to_string),
                    stock.get("base_uom_id").and_then(Value::as_str).map(str::to_string),
                    stock.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
                    src_batch_id.map(|v| v.to_string()), src_batch_code.clone(),
                    util::opt(to_wh), to_code.clone(), to_name.clone(),
                    target.get("area_id").and_then(Value::as_i64).map(|v| v.to_string()),
                    target.get("area_code").and_then(Value::as_str).map(str::to_string),
                    target.get("area_name").and_then(Value::as_str).map(str::to_string),
                    util::opt(to_loc),
                    target.get("location_code").and_then(Value::as_str).map(str::to_string),
                    target.get("location_name").and_then(Value::as_str).map(str::to_string),
                    Some(take_s.clone()), Some(qty_text(amount)), Some(qty_text(amount)),
                    stock.get("tracking_version").and_then(Value::as_i64).map(|v| v.to_string()),
                    src_expire, stock.get("recpt_date").and_then(Value::as_str).map(str::to_string),
                    util::opt(user_id),
                ],
            )
            .await?;
            (new_id, 0, take, amount, 0)
        };
        let _ = (dest_after, dest_total, dest_version);
        let dest_area = json!({"area_id": target.get("area_id"), "area_code": target.get("area_code"), "area_name": target.get("area_name")});
        let dest_loc = json!({"location_id": target.get("location_id"), "location_code": target.get("location_code"), "location_name": target.get("location_name")});
        insert_move_tx(
            conn, tenant, user_id, in_tx_id, "TRANSFER_IN", 1, doc_type, doc_id, doc_code, line_id, dest_id,
            stock, src_batch_id, src_batch_code.as_deref(), to_wh, to_code.as_deref(), to_name.as_deref(),
            &dest_area, &dest_loc, &take_s, &qty_text(dest_before), &qty_text(dest_after),
            &qty_text(if take > 0 { (amount * 1_000_000 + take / 2) / take } else { 0 }), &qty_text(amount), Some(out_tx_id), "库存移库/交接入库",
        )
        .await?;
        remaining -= take;
    }
    if remaining > 0 {
        return Err(util::bad(loc, "wm.pda_stock_shortage"));
    }
    Ok(())
}

// ==================== PDA 生产发料（4） ====================

pub async fn pda_issue_todo(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<PdaQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let kw = clean(q.keyword.as_deref());
    let mut conn = state.pool.acquire().await?;
    let filter = "i.del_flag = '0' AND i.tenant_id = $1 AND (CAST($2 AS text) IS NULL OR i.issue_code ILIKE '%' || $2 || '%' OR COALESCE(i.wo_no, '') ILIKE '%' || $2 || '%')";
    let base = vec![util::opt(&auth.tenant_id), kw];
    let total = util::scalar(&mut conn, &format!("SELECT COUNT(*)::text FROM wm_production_issue i WHERE {filter}"), &base)
        .await?.unwrap_or_else(|| "0".to_string()).parse::<i64>().unwrap_or(0);
    let mut binds = base;
    binds.push(util::opt(size));
    binds.push(util::opt((page - 1) * size));
    let rows = util::rows(
        &mut conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT i.issue_id, i.issue_code, i.status, i.wo_no, i.warehouse_name, i.issue_date::date::text AS issue_date, \
            (SELECT COUNT(*)::int FROM wm_production_issue_line l WHERE l.issue_id = i.issue_id AND l.tenant_id = i.tenant_id AND l.del_flag = '0') AS line_count, \
            (SELECT COUNT(*)::int FROM wm_production_issue_line l WHERE l.issue_id = i.issue_id AND l.tenant_id = i.tenant_id AND l.del_flag = '0' AND COALESCE(l.issued_qty, 0) >= COALESCE(l.required_qty, 0) AND COALESCE(l.required_qty, 0) > 0) AS done_line_count \
            FROM wm_production_issue i WHERE {filter} ORDER BY i.create_time DESC, i.issue_id DESC LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t"),
        &binds,
    ).await?;
    let items: Vec<Value> = rows.iter().map(|r| json!({
        "id": r.get("issue_id"), "code": r.get("issue_code"), "status": r.get("status"),
        "name": r.get("wo_no"), "warehouseName": r.get("warehouse_name"), "date": r.get("issue_date"),
        "lineCount": r.get("line_count"), "doneLineCount": r.get("done_line_count"),
    })).collect();
    let mut out = page_json(items, total, page, size);
    if let Some(o) = out.as_object_mut() {
        o.insert("rows".to_string(), o.get("items").cloned().unwrap_or(Value::Null));
    }
    ok_response(out)
}

pub async fn pda_issue_detail(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PdaQuery>,
    Path(issue_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let head = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT issue_id, issue_code, status, issue_type, wo_id, wo_no, warehouse_id, warehouse_code, warehouse_name, issue_date::date::text AS issue_date FROM wm_production_issue WHERE issue_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
        &[util::opt(issue_id), util::opt(&auth.tenant_id)],
    ).await?.ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    let lines = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, batch_id, batch_code, location_id, location_code, quantity, required_qty, issued_qty, current_qty, short_qty, line_status, requirement_detail_id FROM wm_production_issue_line WHERE issue_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' ORDER BY location_code NULLS LAST, line_id) t",
        &[util::opt(issue_id), util::opt(&auth.tenant_id)],
    ).await?;
    let line_items: Vec<Value> = lines.iter().map(|l| json!({
        "lineId": l.get("line_id"), "materialId": l.get("material_id"),
        "materialCode": l.get("material_code"), "materialName": l.get("material_name"),
        "materialSpec": l.get("material_spec"), "baseUomId": l.get("base_uom_id"), "baseUomName": l.get("base_uom_name"),
        "batchId": l.get("batch_id"), "batchCode": l.get("batch_code"),
        "locationId": l.get("location_id"), "locationCode": l.get("location_code"),
        "qtyToPick": l.get("required_qty"), "qtyPicked": l.get("issued_qty"),
        "currentQty": l.get("current_qty"), "shortQty": l.get("short_qty"),
        "lineStatus": l.get("line_status"), "requirementDetailId": l.get("requirement_detail_id"),
    })).collect();
    ok_response(json!({
        "issueId": head.get("issue_id"), "issueCode": head.get("issue_code"), "status": head.get("status"),
        "issueType": head.get("issue_type"), "woId": head.get("wo_id"), "woNo": head.get("wo_no"),
        "warehouseId": head.get("warehouse_id"), "warehouseName": head.get("warehouse_name"),
        "issueDate": head.get("issue_date"), "lines": line_items,
    }))
}

pub async fn pda_issue_pick(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PdaQuery>,
    Path(issue_id): Path<i64>,
    body: Bytes,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let bo = parse_body(&body);
    let line_id = field_int(&bo, "line_id").unwrap_or(0);
    let qty = match qty_valid(field_dec(&bo, "qty")) { Some(v) => v, None => return ok_response(pda_fail(loc, "wm.pda_qty_invalid", None)) };
    let location_code = field_txt(&bo, "location_code").unwrap_or_default();
    if line_id <= 0 || location_code.is_empty() {
        return ok_response(pda_fail(loc, "wm.pda_line_not_found", None));
    }
    let batch_code_in = field_txt(&bo, "batch_code");
    let stock_id_in = field_int(&bo, "stock_id");
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT issue_id, issue_code, wo_id, status, warehouse_id, warehouse_code, warehouse_name FROM wm_production_issue WHERE issue_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(issue_id), util::opt(&auth.tenant_id)],
    ).await?.ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    let status = head.get("status").and_then(Value::as_str).unwrap_or("");
    if status != "CREATED" && status != "PARTIAL" {
        return ok_response(pda_fail(loc, "wm.pda_doc_locked", None));
    }
    let line = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, material_id, material_code, material_name, warehouse_id, warehouse_code, warehouse_name, location_id, location_code, location_name, batch_id, batch_code, required_qty::text AS required_qty, issued_qty::text AS issued_qty, short_qty::text AS short_qty, line_status, requirement_detail_id FROM wm_production_issue_line WHERE line_id = CAST($1 AS bigint) AND issue_id = CAST($2 AS bigint) AND tenant_id = $3 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(line_id), util::opt(issue_id), util::opt(&auth.tenant_id)],
    ).await?;
    let Some(line) = line else { return ok_response(pda_fail(loc, "wm.pda_line_not_found", None)); };
    let line_status = line.get("line_status").and_then(Value::as_str).unwrap_or("");
    if line_status == "ISSUED" || line_status == "SHORT_CLOSED" {
        return ok_response(pda_fail(loc, "wm.pda_issue_invalid", None));
    }
    let required = dec_micro(line.get("required_qty")).unwrap_or(0);
    let issued = dec_micro(line.get("issued_qty")).unwrap_or(0);
    let short = dec_micro(line.get("short_qty"));
    if (required > 0 && qty + issued > required) || short.map(|s| qty > s).unwrap_or(false) {
        return ok_response(pda_fail(loc, "wm.pda_qty_exceed", None));
    }
    let head_wh = head.get("warehouse_id").and_then(Value::as_i64).unwrap_or(0);
    let line_wh = line.get("warehouse_id").and_then(Value::as_i64);
    if head_wh <= 0 || (line_wh.is_some() && line_wh != Some(head_wh)) {
        return ok_response(pda_fail(loc, "wm.pda_issue_invalid", None));
    }
    let wh = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT warehouse_id, warehouse_code, warehouse_name FROM wm_warehouse WHERE warehouse_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' AND COALESCE(status, 1) = 1) t",
        &[util::opt(head_wh), util::opt(&auth.tenant_id)],
    ).await?;
    let Some(wh) = wh else { return ok_response(pda_fail(loc, "wm.pda_issue_invalid", None)); };
    let material_id = line.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let mat = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT material_id, COALESCE(is_batch_manage, 0) AS is_batch_manage, base_uom_id FROM bd_material WHERE material_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' AND status = 1) t",
        &[util::opt(material_id), util::opt(&auth.tenant_id)],
    ).await?;
    let Some(mat) = mat else { return ok_response(pda_fail(loc, "wm.pda_issue_invalid", None)); };
    // 库位扫码校验
    let location = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT l.location_id, l.location_code, l.location_name, l.area_id, a.area_code, a.area_name, l.enable_flag, COALESCE(l.frozen_flag, 0) AS frozen_flag FROM wm_storage_location l LEFT JOIN wm_storage_area a ON a.area_id = l.area_id AND a.tenant_id = l.tenant_id AND a.del_flag = '0' WHERE l.location_code = $1 AND l.tenant_id = $2 AND l.warehouse_id = CAST($3 AS bigint) AND l.del_flag = '0') t",
        &[Some(location_code.clone()), util::opt(&auth.tenant_id), util::opt(head_wh)],
    ).await?;
    let Some(location) = location else { return ok_response(pda_fail(loc, "wm.pda_location_invalid", None)); };
    if location.get("enable_flag").and_then(Value::as_i64) != Some(1) || location.get("frozen_flag").and_then(Value::as_i64).unwrap_or(1) != 0 || location.get("area_id").map(Value::is_null).unwrap_or(true) {
        return ok_response(pda_fail(loc, "wm.pda_location_invalid", None));
    }
    if let Some(lid) = line.get("location_id").and_then(Value::as_i64) {
        if lid != location.get("location_id").and_then(Value::as_i64).unwrap_or(0) {
            return ok_response(pda_fail(loc, "wm.pda_location_invalid", Some(&location_code)));
        }
    }
    if let Some(code) = clean(line.get("location_code").and_then(Value::as_str)) {
        if code != location_code {
            return ok_response(pda_fail(loc, "wm.pda_location_invalid", Some(&code)));
        }
    }
    // 批次解析
    let line_batch_id = line.get("batch_id").and_then(Value::as_i64);
    let line_batch_code = clean(line.get("batch_code").and_then(Value::as_str));
    let is_batch = mat.get("is_batch_manage").and_then(Value::as_i64).unwrap_or(0) == 1;
    let mut resolved_batch: Option<Value> = None;
    let scan_batch = batch_code_in.clone().or_else(|| line_batch_code.clone());
    if let Some(code) = scan_batch.as_deref() {
        let batch = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT batch_id, batch_code, status, qc_status, expiry_date::text AS expiry_date FROM wm_batch WHERE batch_code = $1 AND tenant_id = $2 AND material_id = CAST($3 AS bigint) AND del_flag = '0') t",
            &[Some(code.to_string()), util::opt(&auth.tenant_id), util::opt(material_id)],
        ).await?;
        let Some(batch) = batch else { return ok_response(pda_fail(loc, "wm.pda_batch_invalid", None)); };
        if batch.get("status").and_then(Value::as_str) != Some("ACTIVE") {
            return ok_response(pda_fail(loc, "wm.pda_batch_invalid", None));
        }
        if let Some(lbid) = line_batch_id {
            if batch.get("batch_id").and_then(Value::as_i64) != Some(lbid) {
                return ok_response(pda_fail(loc, "wm.pda_batch_invalid", None));
            }
        }
        if let Some(qc) = clean(batch.get("qc_status").and_then(Value::as_str)) {
            if qc != "QUALIFIED" {
                return ok_response(pda_fail(loc, "wm.pda_batch_invalid", None));
            }
        }
        if let Some(exp) = batch.get("expiry_date").and_then(Value::as_str) {
            let today = util::scalar(conn, "SELECT CURRENT_DATE::text", &[]).await?.unwrap_or_default();
            if exp < today.as_str() {
                return ok_response(pda_fail(loc, "wm.pda_batch_invalid", None));
            }
        }
        resolved_batch = Some(batch);
    } else if is_batch {
        return ok_response(pda_fail(loc, "wm.pda_batch_invalid", None));
    } else if line_batch_id.is_some() {
        return ok_response(pda_fail(loc, "wm.pda_batch_invalid", None));
    }
    let batch_id = resolved_batch.as_ref().and_then(|b| b.get("batch_id").and_then(Value::as_i64));
    let batch_code = resolved_batch.as_ref().and_then(|b| b.get("batch_code").and_then(Value::as_str)).map(str::to_string);
    let location_id = location.get("location_id").and_then(Value::as_i64).unwrap_or(0);
    let stocks = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT stock_id, COALESCE(stock_quantity, 0)::text AS stock_quantity, COALESCE(reserved_quantity, 0)::text AS reserved_quantity FROM wm_material_stock \
            WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) AND warehouse_id = CAST($3 AS bigint) AND location_id = CAST($4 AS bigint) \
              AND del_flag = '0' AND COALESCE(frozen_flag, 0) = 0 AND sn_id IS NULL AND COALESCE(tracking_version, 1) < 2 \
              AND (expire_date IS NULL OR expire_date >= CURRENT_DATE) \
              AND ((CAST($5 AS bigint) IS NOT NULL AND batch_id = CAST($5 AS bigint)) OR (CAST($5 AS bigint) IS NULL AND batch_id IS NULL AND COALESCE(batch_code, '') = $6)) \
              AND (CAST($7 AS bigint) IS NULL OR stock_id = CAST($7 AS bigint)) \
              AND stock_quantity - COALESCE(reserved_quantity, 0) >= CAST($8 AS numeric) FOR UPDATE) t",
        &[
            util::opt(&auth.tenant_id), util::opt(material_id), util::opt(head_wh), util::opt(location_id),
            batch_id.map(|v| v.to_string()), Some(batch_code.clone().unwrap_or_default()),
            stock_id_in.map(|v| v.to_string()), Some(qty_text(qty)),
        ],
    ).await?;
    if stocks.len() != 1 {
        return ok_response(pda_fail(loc, "wm.pda_stock_shortage", None));
    }
    let wh_code = wh.get("warehouse_code").and_then(Value::as_str).map(str::to_string);
    let wh_name = wh.get("warehouse_name").and_then(Value::as_str).map(str::to_string);
    let loc_code = location.get("location_code").and_then(Value::as_str).map(str::to_string);
    let loc_name = location.get("location_name").and_then(Value::as_str).map(str::to_string);
    util::exec(
        conn,
        "UPDATE wm_production_issue_line SET warehouse_id = CAST($3 AS bigint), warehouse_code = $4, warehouse_name = $5, location_id = CAST($6 AS bigint), location_code = $7, location_name = $8, batch_id = CAST($9 AS bigint), batch_code = $10, current_qty = CAST($11 AS numeric), update_by = CAST($12 AS bigint), update_time = now() WHERE line_id = CAST($1 AS bigint) AND issue_id = CAST($2 AS bigint) AND tenant_id = $13 AND del_flag = '0'",
        &[
            util::opt(line_id), util::opt(issue_id), util::opt(head_wh), wh_code, wh_name,
            util::opt(location_id), loc_code, loc_name, batch_id.map(|v| v.to_string()), batch_code,
            Some(qty_text(qty)), util::opt(auth.user_id), util::opt(&auth.tenant_id),
        ],
    ).await?;
    match execute_issue_core(conn, &auth.tenant_id, auth.user_id, issue_id, Some(line_id), loc).await {
        Ok(_) => {
            tx.commit().await?;
            ok_response(pda_ok("SCAN_MATERIAL", Some("CONFIRMED"), false, None))
        }
        Err(err) => {
            tx.rollback().await?;
            ok_response(pda_fail_msg(&error_message(&err.0), None))
        }
    }
}

pub async fn pda_issue_finish(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PdaQuery>,
    Path(issue_id): Path<i64>,
    body: Bytes,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let bo = parse_body(&body);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT issue_id, status FROM wm_production_issue WHERE issue_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(issue_id), util::opt(&auth.tenant_id)],
    ).await?.ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    let status = head.get("status").and_then(Value::as_str).unwrap_or("");
    if status == "COMPLETED" || status == "EXECUTED" {
        tx.rollback().await?;
        return ok_response(pda_ok("FINISHED", Some("CONFIRMED"), true, None));
    }
    if status != "CREATED" && status != "PARTIAL" {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_doc_locked", None));
    }
    let lines = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, material_name, required_qty::text AS required_qty, issued_qty::text AS issued_qty, line_status FROM wm_production_issue_line WHERE issue_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' ORDER BY line_id FOR UPDATE) t",
        &[util::opt(issue_id), util::opt(&auth.tenant_id)],
    ).await?;
    if lines.is_empty() {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_issue_invalid", None));
    }
    let mut unfulfilled = Vec::new();
    for l in &lines {
        let req = dec_micro(l.get("required_qty")).unwrap_or(0);
        let iss = dec_micro(l.get("issued_qty")).unwrap_or(0);
        if l.get("line_status").and_then(Value::as_str) != Some("SHORT_CLOSED") && req > iss {
            unfulfilled.push(l.clone());
        }
    }
    let mut declared: std::collections::HashMap<i64, (Option<String>, Option<i128>)> = std::collections::HashMap::new();
    if let Some(arr) = bo.get("shortageLines").and_then(Value::as_array) {
        for item in arr {
            let lid = field_int(item, "line_id").unwrap_or(0);
            if lid <= 0 || declared.contains_key(&lid) {
                tx.rollback().await?;
                return ok_response(pda_fail(loc, "wm.pda_issue_invalid", None));
            }
            declared.insert(lid, (field_txt(item, "reason"), field_dec(item, "shortage_qty")));
        }
    }
    if !unfulfilled.is_empty() {
        if declared.is_empty() {
            tx.rollback().await?;
            return ok_response(pda_fail(loc, "wm.pda_shortage_required", None));
        }
        for l in &unfulfilled {
            let lid = l.get("line_id").and_then(Value::as_i64).unwrap_or(0);
            let Some((reason, _)) = declared.remove(&lid) else {
                tx.rollback().await?;
                return ok_response(pda_fail(loc, "wm.pda_issue_invalid", None));
            };
            let req = dec_micro(l.get("required_qty")).unwrap_or(0);
            let iss = dec_micro(l.get("issued_qty")).unwrap_or(0);
            let gap = (req - iss).max(0);
            let reason_text = reason.unwrap_or_else(|| t(loc, "wm.pda_shortage_default").to_string());
            util::exec(
                conn,
                "UPDATE wm_production_issue_line SET short_qty = CAST($3 AS numeric), shortage_reason = $4, line_status = 'SHORT_CLOSED', current_qty = 0, update_by = CAST($5 AS bigint), update_time = now() WHERE line_id = CAST($1 AS bigint) AND issue_id = CAST($2 AS bigint) AND tenant_id = $6",
                &[util::opt(lid), util::opt(issue_id), Some(qty_text(gap)), Some(reason_text), util::opt(auth.user_id), util::opt(&auth.tenant_id)],
            ).await?;
        }
        if !declared.is_empty() {
            tx.rollback().await?;
            return ok_response(pda_fail(loc, "wm.pda_issue_invalid", None));
        }
    } else if !declared.is_empty() {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_issue_invalid", None));
    }
    util::exec(
        conn,
        "UPDATE wm_production_issue SET status = 'COMPLETED', update_by = CAST($3 AS bigint), update_time = now() WHERE issue_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(issue_id), util::opt(&auth.tenant_id), util::opt(auth.user_id)],
    ).await?;
    recalc_issue_totals(conn, &auth.tenant_id, issue_id).await?;
    let _ = issue_full(conn, &auth.tenant_id, loc, issue_id).await?;
    tx.commit().await?;
    ok_response(pda_ok("FINISHED", Some("CONFIRMED"), false, None))
}

// ==================== PDA 生产退料（4） ====================

pub async fn pda_return_todo(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<PdaQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let kw = clean(q.keyword.as_deref());
    let mut conn = state.pool.acquire().await?;
    let filter = "r.tenant_id = $1 AND (CAST($2 AS text) IS NULL OR r.return_no ILIKE '%' || $2 || '%')";
    let base = vec![util::opt(&auth.tenant_id), kw];
    let total = util::scalar(&mut conn, &format!("SELECT COUNT(*)::text FROM wm_material_return r WHERE {filter}"), &base)
        .await?.unwrap_or_else(|| "0".to_string()).parse::<i64>().unwrap_or(0);
    let mut binds = base;
    binds.push(util::opt(size));
    binds.push(util::opt((page - 1) * size));
    let rows = util::rows(
        &mut conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT r.return_id, r.return_no, r.status, r.return_type, r.source_doc, r.warehouse_name, r.return_date::date::text AS return_date, \
            (SELECT COUNT(*)::int FROM wm_material_return_line l WHERE l.return_id = r.return_id AND l.tenant_id = r.tenant_id) AS line_count, \
            (SELECT COUNT(*)::int FROM wm_material_return_line l WHERE l.return_id = r.return_id AND l.tenant_id = r.tenant_id AND COALESCE(l.actual_qty, 0) > 0) AS done_line_count \
            FROM wm_material_return r WHERE {filter} ORDER BY r.create_time DESC, r.return_id DESC LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t"),
        &binds,
    ).await?;
    let items: Vec<Value> = rows.iter().map(|r| {
        let typ = r.get("return_type").and_then(Value::as_str).unwrap_or("");
        let label = match typ { "GOOD" => "良品退料", "DEFECT" => "不良退料", "SCRAP" => "报废退料", _ => typ };
        let src = clean(r.get("source_doc").and_then(Value::as_str));
        json!({
            "id": r.get("return_id"), "code": r.get("return_no"), "status": r.get("status"),
            "name": format!("{}{}", label, src.map(|s| format!(" · {s}")).unwrap_or_default()),
            "warehouseName": r.get("warehouse_name"), "date": r.get("return_date"),
            "lineCount": r.get("line_count"), "doneLineCount": r.get("done_line_count"),
        })
    }).collect();
    let mut out = page_json(items, total, page, size);
    if let Some(o) = out.as_object_mut() {
        o.insert("rows".to_string(), o.get("items").cloned().unwrap_or(Value::Null));
    }
    ok_response(out)
}

pub async fn pda_return_detail(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PdaQuery>,
    Path(return_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let head = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT return_id, return_no, return_type, status, warehouse_id, warehouse_code, warehouse_name, source_doc, return_date::date::text AS return_date FROM wm_material_return WHERE return_id = CAST($1 AS bigint) AND tenant_id = $2) t",
        &[util::opt(return_id), util::opt(&auth.tenant_id)],
    ).await?.ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    let lines = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT l.line_id, l.original_issue_tx_id, l.material_id, l.material_code, l.material_name, l.material_spec, l.base_uom_id, l.base_uom_name, l.batch_id, l.batch_code, l.location_id, l.location_code, l.quantity::text AS plan_qty, COALESCE(l.actual_qty, 0)::text AS actual_qty, COALESCE(tx.tx_quantity, 0)::text AS original_qty, l.quality_released_at IS NOT NULL AS quality_released FROM wm_material_return_line l LEFT JOIN wm_material_stock_tx tx ON tx.tx_id = l.original_issue_tx_id AND tx.tenant_id = l.tenant_id WHERE l.return_id = CAST($1 AS bigint) AND l.tenant_id = $2 ORDER BY l.line_id) t",
        &[util::opt(return_id), util::opt(&auth.tenant_id)],
    ).await?;
    let line_items: Vec<Value> = lines.iter().map(|l| json!({
        "lineId": l.get("line_id"), "originalIssueTxId": l.get("original_issue_tx_id"),
        "materialId": l.get("material_id"), "materialCode": l.get("material_code"), "materialName": l.get("material_name"),
        "materialSpec": l.get("material_spec"), "baseUomId": l.get("base_uom_id"), "baseUomName": l.get("base_uom_name"),
        "batchId": l.get("batch_id"), "batchCode": l.get("batch_code"), "locationId": l.get("location_id"), "locationCode": l.get("location_code"),
        "planQty": l.get("plan_qty"), "actualQty": l.get("actual_qty"), "returnedQuantity": l.get("original_qty"),
        "qualityStatus": if l.get("quality_released").and_then(Value::as_bool).unwrap_or(false) { "RELEASED" } else { "PENDING" },
    })).collect();
    ok_response(json!({
        "returnId": head.get("return_id"), "returnNo": head.get("return_no"), "returnType": head.get("return_type"),
        "status": head.get("status"), "warehouseId": head.get("warehouse_id"), "warehouseName": head.get("warehouse_name"),
        "sourceDoc": head.get("source_doc"), "returnDate": head.get("return_date"), "lines": line_items,
    }))
}

pub async fn pda_return_confirm(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PdaQuery>,
    Path(return_id): Path<i64>,
    body: Bytes,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let bo = parse_body(&body);
    let line_id = field_int(&bo, "line_id").unwrap_or(0);
    let qty = match qty_valid(field_dec(&bo, "qty")) { Some(v) => v, None => return ok_response(pda_fail(loc, "wm.pda_qty_invalid", None)) };
    if line_id <= 0 {
        return ok_response(pda_fail(loc, "wm.pda_line_not_found", None));
    }
    let batch_scan = field_txt(&bo, "batch_code");
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT return_id, status, return_type, warehouse_id FROM wm_material_return WHERE return_id = CAST($1 AS bigint) AND tenant_id = $2 FOR UPDATE) t",
        &[util::opt(return_id), util::opt(&auth.tenant_id)],
    ).await?.ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    if head.get("status").and_then(Value::as_str) != Some("DRAFT") {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_doc_locked", None));
    }
    let line = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, original_issue_tx_id, material_id, batch_id, batch_code, location_id, quantity::text AS quantity, COALESCE(actual_qty, 0)::text AS actual_qty FROM wm_material_return_line WHERE line_id = CAST($1 AS bigint) AND return_id = CAST($2 AS bigint) AND tenant_id = $3 FOR UPDATE) t",
        &[util::opt(line_id), util::opt(return_id), util::opt(&auth.tenant_id)],
    ).await?;
    let Some(line) = line else { tx.rollback().await?; return ok_response(pda_fail(loc, "wm.pda_line_not_found", None)); };
    let Some(src_tx) = line.get("original_issue_tx_id").and_then(Value::as_i64) else {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_return_source_invalid", None));
    };
    if let Some(scan) = batch_scan.as_deref() {
        let expected = clean(line.get("batch_code").and_then(Value::as_str));
        if expected.as_deref() != Some(scan) {
            tx.rollback().await?;
            return ok_response(pda_fail(loc, "wm.pda_batch_invalid", None));
        }
    }
    let plan = dec_micro(line.get("quantity")).unwrap_or(0);
    let actual = dec_micro(line.get("actual_qty")).unwrap_or(0);
    if plan <= 0 || actual + qty > plan {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_qty_exceed", None));
    }
    let source = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT tx_id, tx_quantity::text AS tx_quantity, material_id, batch_id, base_uom_id, sn_id FROM wm_material_stock_tx WHERE tx_id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag, '0') = '0') t",
        &[util::opt(src_tx), util::opt(&auth.tenant_id)],
    ).await?;
    let Some(source) = source else { tx.rollback().await?; return ok_response(pda_fail(loc, "wm.pda_return_source_invalid", None)); };
    if source.get("material_id").and_then(Value::as_i64) != line.get("material_id").and_then(Value::as_i64)
        || (line.get("batch_id").and_then(Value::as_i64).is_some() && source.get("batch_id").and_then(Value::as_i64) != line.get("batch_id").and_then(Value::as_i64))
    {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_return_source_invalid", None));
    }
    if source.get("sn_id").map(Value::is_null).unwrap_or(true) == false && qty != 1_000_000 {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_qty_invalid", None));
    }
    if head.get("return_type").and_then(Value::as_str) == Some("DEFECT") {
        let lid = line.get("location_id").and_then(Value::as_i64).unwrap_or(0);
        let ok = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM wm_storage_location WHERE location_id = CAST($1 AS bigint) AND tenant_id = $2 AND warehouse_id = CAST($3 AS bigint) AND del_flag = '0' AND enable_flag = 1 AND COALESCE(frozen_flag, 0) = 0",
            &[util::opt(lid), util::opt(&auth.tenant_id), head.get("warehouse_id").and_then(Value::as_i64).map(|v| v.to_string())],
        ).await?.unwrap_or_default();
        if ok == "0" {
            tx.rollback().await?;
            return ok_response(pda_fail(loc, "wm.pda_location_invalid", None));
        }
    }
    util::exec(
        conn,
        "UPDATE wm_material_return_line SET actual_qty = CAST($3 AS numeric), update_by = CAST($4 AS bigint), update_time = now() WHERE line_id = CAST($1 AS bigint) AND return_id = CAST($2 AS bigint) AND tenant_id = $5",
        &[util::opt(line_id), util::opt(return_id), Some(qty_text(actual + qty)), util::opt(auth.user_id), util::opt(&auth.tenant_id)],
    ).await?;
    tx.commit().await?;
    ok_response(pda_ok("SCAN_MATERIAL", None, false, None))
}

pub async fn pda_return_finish(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PdaQuery>,
    Path(return_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT return_id, return_no, return_type, status, warehouse_id, warehouse_code, warehouse_name FROM wm_material_return WHERE return_id = CAST($1 AS bigint) AND tenant_id = $2 FOR UPDATE) t",
        &[util::opt(return_id), util::opt(&auth.tenant_id)],
    ).await?.ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    let status = head.get("status").and_then(Value::as_str).unwrap_or("");
    if status == "COMPLETED" {
        tx.rollback().await?;
        return ok_response(pda_ok("FINISHED", None, true, None));
    }
    if status != "DRAFT" {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_doc_locked", None));
    }
    let return_type = head.get("return_type").and_then(Value::as_str).unwrap_or("").to_string();
    if !["GOOD", "DEFECT", "SCRAP"].contains(&return_type.as_str()) {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_return_finish_invalid", None));
    }
    let lines = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, original_issue_tx_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, batch_id, batch_code, location_id, location_code, quantity::text AS quantity, COALESCE(actual_qty, 0)::text AS actual_qty FROM wm_material_return_line WHERE return_id = CAST($1 AS bigint) AND tenant_id = $2 ORDER BY line_id FOR UPDATE) t",
        &[util::opt(return_id), util::opt(&auth.tenant_id)],
    ).await?;
    if lines.is_empty() {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_return_finish_invalid", None));
    }
    let mut seen_original: std::collections::HashSet<i64> = std::collections::HashSet::new();
    let mut any_actual = false;
    for line in &lines {
        let Some(src) = line.get("original_issue_tx_id").and_then(Value::as_i64) else {
            tx.rollback().await?;
            return ok_response(pda_fail(loc, "wm.pda_return_source_invalid", None));
        };
        if !seen_original.insert(src) {
            tx.rollback().await?;
            return ok_response(pda_fail(loc, "wm.pda_return_source_invalid", None));
        }
        let plan = dec_micro(line.get("quantity")).unwrap_or(0);
        let actual = dec_micro(line.get("actual_qty")).unwrap_or(0);
        if plan <= 0 || plan % 100 != 0 || actual < 0 || actual % 100 != 0 || actual > plan {
            tx.rollback().await?;
            return ok_response(pda_fail(loc, "wm.pda_return_finish_invalid", None));
        }
        if actual > 0 {
            any_actual = true;
        }
    }
    if !any_actual {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_return_finish_invalid", None));
    }
    let scrap = return_type == "SCRAP";
    let wh_id = head.get("warehouse_id").and_then(Value::as_i64).unwrap_or(0);
    let wh = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT warehouse_id, warehouse_code, warehouse_name FROM wm_warehouse WHERE warehouse_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
        &[util::opt(wh_id), util::opt(&auth.tenant_id)],
    ).await?.ok_or_else(|| util::bad(loc, "wm.pda_return_finish_invalid"))?;
    for line in &lines {
        let actual = dec_micro(line.get("actual_qty")).unwrap_or(0);
        if actual <= 0 {
            continue;
        }
        let src_tx_id = line.get("original_issue_tx_id").and_then(Value::as_i64).unwrap_or(0);
        let source = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT tx_id, material_stock_id, material_id, batch_id, batch_code, unit_cost::text AS unit_cost, tx_quantity::text AS tx_quantity, sn_id, location_id FROM wm_material_stock_tx WHERE tx_id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag, '0') = '0' AND tx_flag = -1) t",
            &[util::opt(src_tx_id), util::opt(&auth.tenant_id)],
        ).await?;
        let Some(source) = source else { tx.rollback().await?; return ok_response(pda_fail(loc, "wm.pda_return_source_invalid", None)); };
        if source.get("material_id").and_then(Value::as_i64) != line.get("material_id").and_then(Value::as_i64) {
            tx.rollback().await?;
            return ok_response(pda_fail(loc, "wm.pda_return_source_invalid", None));
        }
        if let Some(bid) = line.get("batch_id").and_then(Value::as_i64) {
            if source.get("batch_id").and_then(Value::as_i64) != Some(bid) {
                tx.rollback().await?;
                return ok_response(pda_fail(loc, "wm.pda_return_source_invalid", None));
            }
        }
        if source.get("sn_id").map(Value::is_null).unwrap_or(true) == false && actual != 1_000_000 {
            tx.rollback().await?;
            return ok_response(pda_fail(loc, "wm.pda_qty_invalid", None));
        }
        let already = util::scalar(
            conn,
            "SELECT COALESCE(SUM(l.actual_qty), 0)::text FROM wm_material_return_line l JOIN wm_material_return r ON r.return_id = l.return_id AND r.tenant_id = l.tenant_id WHERE l.tenant_id = $1 AND l.original_issue_tx_id = CAST($2 AS bigint) AND r.status = 'COMPLETED' AND r.return_id <> CAST($3 AS bigint)",
            &[util::opt(&auth.tenant_id), util::opt(src_tx_id), util::opt(return_id)],
        ).await?;
        let already_micro = already.as_deref().and_then(|s| util::parse_scaled(s, 6)).unwrap_or(0);
        let original_qty = dec_micro(source.get("tx_quantity")).unwrap_or(0).abs();
        if actual + already_micro > original_qty {
            tx.rollback().await?;
            return ok_response(pda_fail(loc, "wm.pda_return_source_invalid", None));
        }
        let unit_cost = dec_micro(source.get("unit_cost")).unwrap_or(0).max(0);
        let amount = (actual * unit_cost + 500_000) / 1_000_000;
        let line_id = line.get("line_id").and_then(Value::as_i64).unwrap_or(0);
        let stock_id_src = source.get("material_stock_id").and_then(Value::as_i64).unwrap_or(0);
        let (target_stock_id, before_qty, after_qty, tx_type, tx_flag, tx_amount, tx_unit_cost, remark) = if scrap {
            let cur = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT COALESCE(stock_quantity, 0)::text AS stock_quantity FROM wm_material_stock WHERE stock_id = CAST($1 AS bigint) AND tenant_id = $2) t",
                &[util::opt(stock_id_src), util::opt(&auth.tenant_id)],
            ).await?;
            let q = cur.as_ref().and_then(|v| dec_micro(v.get("stock_quantity"))).unwrap_or(0);
            (stock_id_src, q, q, "SCRAP", 0, 0, 0, "生产报废退料，库存不变")
        } else {
            let loc_id = line.get("location_id").and_then(Value::as_i64).unwrap_or(0);
            let target = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT l.location_id, l.location_code, l.location_name, l.area_id, a.area_code, a.area_name FROM wm_storage_location l LEFT JOIN wm_storage_area a ON a.area_id = l.area_id AND a.tenant_id = l.tenant_id AND a.del_flag = '0' WHERE l.location_id = CAST($1 AS bigint) AND l.tenant_id = $2 AND l.warehouse_id = CAST($3 AS bigint) AND l.del_flag = '0' AND l.enable_flag = 1 AND COALESCE(l.frozen_flag, 0) = 0) t",
                &[util::opt(loc_id), util::opt(&auth.tenant_id), util::opt(wh_id)],
            ).await?;
            let Some(target) = target else { tx.rollback().await?; return ok_response(pda_fail(loc, "wm.pda_location_invalid", None)); };
            if target.get("area_id").map(Value::is_null).unwrap_or(true) {
                tx.rollback().await?;
                return ok_response(pda_fail(loc, "wm.pda_location_invalid", None));
            }
            let batch_id = line.get("batch_id").and_then(Value::as_i64);
            let batch_code = line.get("batch_code").and_then(Value::as_str).unwrap_or("");
            let dest = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT stock_id, stock_quantity::text AS stock_quantity, COALESCE(total_cost, 0)::text AS total_cost, COALESCE(version, 0) AS version FROM wm_material_stock WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) AND warehouse_id = CAST($3 AS bigint) AND location_id = CAST($4 AS bigint) AND del_flag = '0' AND COALESCE(frozen_flag, 0) = 0 AND sn_id IS NULL AND ((CAST($5 AS bigint) IS NOT NULL AND batch_id = CAST($5 AS bigint)) OR (CAST($5 AS bigint) IS NULL AND batch_id IS NULL AND COALESCE(batch_code, '') = $6)) ORDER BY stock_id LIMIT 1 FOR UPDATE) t",
                &[util::opt(&auth.tenant_id), line.get("material_id").and_then(Value::as_i64).map(|v| v.to_string()), util::opt(wh_id), target.get("location_id").and_then(Value::as_i64).map(|v| v.to_string()), batch_id.map(|v| v.to_string()), Some(batch_code.to_string())],
            ).await?;
            if let Some(d) = dest {
                let did = d.get("stock_id").and_then(Value::as_i64).unwrap_or(0);
                let bq = dec_micro(d.get("stock_quantity")).unwrap_or(0);
                let btotal = dec_micro(d.get("total_cost")).unwrap_or(0);
                let dv = d.get("version").and_then(Value::as_i64).unwrap_or(0);
                let atotal = btotal + amount;
                util::exec(
                    conn,
                    "UPDATE wm_material_stock SET stock_quantity = stock_quantity + CAST($2 AS numeric), total_cost = CAST($3 AS numeric), unit_cost = CAST($4 AS numeric), version = COALESCE(version, 0) + 1, update_time = now() WHERE stock_id = CAST($1 AS bigint) AND COALESCE(version, 0) = CAST($5 AS integer)",
                    &[util::opt(did), Some(qty_text(actual)), Some(qty_text(atotal)), Some(qty_text(if bq + actual > 0 { (atotal * 1_000_000 + (bq + actual) / 2) / (bq + actual) } else { 0 })), util::opt(dv)],
                ).await?;
                (did, bq, bq + actual, "RETURN_IN", 1, amount, unit_cost, "按原发料成本生产退料")
            } else {
                let new_id = util::next_id(conn, "wm_material_stock", "stock_id").await?;
                util::exec(
                    conn,
                    "INSERT INTO wm_material_stock (stock_id, tenant_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, batch_id, batch_code, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, stock_quantity, reserved_quantity, unit_cost, total_cost, frozen_flag, version, tracking_version, recpt_date, del_flag, create_by, create_time) \
                     VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, $7, $8, CAST($9 AS bigint), $10, CAST($11 AS bigint), $12, $13, CAST($14 AS bigint), $15, $16, CAST($17 AS bigint), $18, $19, CAST($20 AS numeric), 0, CAST($21 AS numeric), CAST($22 AS numeric), 0, 0, 1, now(), '0', CAST($23 AS bigint), now())",
                    &[
                        util::opt(new_id), util::opt(&auth.tenant_id), line.get("material_id").and_then(Value::as_i64).map(|v| v.to_string()),
                        line.get("material_code").and_then(Value::as_str).map(str::to_string),
                        line.get("material_name").and_then(Value::as_str).map(str::to_string),
                        line.get("material_spec").and_then(Value::as_str).map(str::to_string),
                        line.get("base_uom_id").and_then(Value::as_str).map(str::to_string),
                        line.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
                        batch_id.map(|v| v.to_string()), Some(clean(Some(batch_code)).unwrap_or_default()),
                        util::opt(wh_id), wh.get("warehouse_code").and_then(Value::as_str).map(str::to_string), wh.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
                        target.get("area_id").and_then(Value::as_i64).map(|v| v.to_string()),
                        target.get("area_code").and_then(Value::as_str).map(str::to_string),
                        target.get("area_name").and_then(Value::as_str).map(str::to_string),
                        util::opt(loc_id), target.get("location_code").and_then(Value::as_str).map(str::to_string), target.get("location_name").and_then(Value::as_str).map(str::to_string),
                        Some(qty_text(actual)), Some(qty_text(unit_cost)), Some(qty_text(amount)), util::opt(auth.user_id),
                    ],
                ).await?;
                (new_id, 0, actual, "RETURN_IN", 1, amount, unit_cost, "按原发料成本生产退料")
            }
        };
        if !scrap {
            if let Some(bid) = line.get("batch_id").and_then(Value::as_i64) {
                util::exec(
                    conn,
                    "UPDATE wm_batch SET issued_qty = GREATEST(COALESCE(issued_qty, 0) - CAST($2 AS numeric), 0), update_time = now() WHERE batch_id = CAST($1 AS bigint) AND tenant_id = $3 AND del_flag = '0'",
                    &[util::opt(bid), Some(qty_text(actual)), util::opt(&auth.tenant_id)],
                ).await?;
            }
        }
        let tx_id = util::next_id(conn, "wm_material_stock_tx", "tx_id").await?;
        let source_material = json!({
            "material_id": line.get("material_id"), "material_code": line.get("material_code"), "material_name": line.get("material_name"),
            "material_spec": line.get("material_spec"), "base_uom_id": line.get("base_uom_id"), "base_uom_name": line.get("base_uom_name"),
        });
        let area_v = if scrap {
            json!({"area_id": Value::Null, "area_code": Value::Null, "area_name": Value::Null})
        } else {
            let loc_id = line.get("location_id").and_then(Value::as_i64).unwrap_or(0);
            util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT area_id, area_code, area_name, location_id, location_code, location_name FROM (SELECT l.location_id, l.location_code, l.location_name, l.area_id, a.area_code, a.area_name FROM wm_storage_location l LEFT JOIN wm_storage_area a ON a.area_id = l.area_id AND a.tenant_id = l.tenant_id WHERE l.location_id = CAST($1 AS bigint) AND l.tenant_id = $2) x) t",
                &[util::opt(loc_id), util::opt(&auth.tenant_id)],
            ).await?.unwrap_or(Value::Null)
        };
        let wh_code = wh.get("warehouse_code").and_then(Value::as_str).map(str::to_string);
        let wh_name = wh.get("warehouse_name").and_then(Value::as_str).map(str::to_string);
        let area_obj = if scrap {
            json!({"area_id": Value::Null, "area_code": Value::Null, "area_name": Value::Null})
        } else { area_v.clone() };
        let loc_obj = if scrap { json!({"location_id": Value::Null, "location_code": Value::Null, "location_name": Value::Null}) } else { area_v };
        insert_move_tx(
            conn, &auth.tenant_id, auth.user_id, tx_id, tx_type, tx_flag, "WM_MATERIAL_RETURN", return_id,
            head.get("return_no").and_then(Value::as_str).unwrap_or(""), line_id, target_stock_id,
            &source_material, line.get("batch_id").and_then(Value::as_i64), line.get("batch_code").and_then(Value::as_str),
            wh_id, wh_code.as_deref(), wh_name.as_deref(), &area_obj, &loc_obj,
            &qty_text(actual), &qty_text(before_qty), &qty_text(after_qty),
            &qty_text(tx_unit_cost), &qty_text(tx_amount), Some(src_tx_id), remark,
        ).await?;
    }
    util::exec(
        conn,
        "UPDATE wm_material_return SET status = 'COMPLETED', return_date = CURRENT_DATE, update_by = CAST($3 AS bigint), update_time = now() WHERE return_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(return_id), util::opt(&auth.tenant_id), util::opt(auth.user_id)],
    ).await?;
    tx.commit().await?;
    ok_response(pda_ok("FINISHED", None, false, None))
}

// ==================== PDA 上料交接（4） ====================

pub async fn pda_handover_todo(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<PdaQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let kw = clean(q.keyword.as_deref());
    let mut conn = state.pool.acquire().await?;
    let filter = "h.del_flag = '0' AND h.tenant_id = $1 AND (CAST($2 AS text) IS NULL OR h.handover_no ILIKE '%' || $2 || '%' OR COALESCE(h.wo_no, '') ILIKE '%' || $2 || '%')";
    let base = vec![util::opt(&auth.tenant_id), kw];
    let total = util::scalar(&mut conn, &format!("SELECT COUNT(*)::text FROM wm_material_handover h WHERE {filter}"), &base)
        .await?.unwrap_or_else(|| "0".to_string()).parse::<i64>().unwrap_or(0);
    let mut binds = base;
    binds.push(util::opt(size));
    binds.push(util::opt((page - 1) * size));
    let rows = util::rows(
        &mut conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT h.handover_id, h.handover_no, h.status, h.wo_no, h.warehouse_name, h.handover_time::date::text AS handover_time, \
            (SELECT COUNT(*)::int FROM wm_material_handover_line l WHERE l.handover_id = h.handover_id AND l.tenant_id = h.tenant_id AND l.del_flag = '0') AS line_count, \
            (SELECT COUNT(*)::int FROM wm_material_handover_line l WHERE l.handover_id = h.handover_id AND l.tenant_id = h.tenant_id AND l.del_flag = '0' AND COALESCE(l.actual_qty, 0) > 0) AS done_line_count \
            FROM wm_material_handover h WHERE {filter} ORDER BY h.create_time DESC, h.handover_id DESC LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t"),
        &binds,
    ).await?;
    let items: Vec<Value> = rows.iter().map(|r| {
        let wo = clean(r.get("wo_no").and_then(Value::as_str));
        json!({
            "id": r.get("handover_id"), "code": r.get("handover_no"), "status": r.get("status"),
            "name": format!("上料交接{}", wo.map(|w| format!(" · {w}")).unwrap_or_default()),
            "warehouseName": r.get("warehouse_name"), "date": r.get("handover_time"),
            "lineCount": r.get("line_count"), "doneLineCount": r.get("done_line_count"),
        })
    }).collect();
    let mut out = page_json(items, total, page, size);
    if let Some(o) = out.as_object_mut() {
        o.insert("rows".to_string(), o.get("items").cloned().unwrap_or(Value::Null));
    }
    ok_response(out)
}

pub async fn pda_handover_detail(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PdaQuery>,
    Path(handover_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let head = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT handover_id, handover_no, wo_no, status, warehouse_id, warehouse_name, handover_time::date::text AS handover_time, sign_name, sign_time::date::text AS sign_time FROM wm_material_handover WHERE handover_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
        &[util::opt(handover_id), util::opt(&auth.tenant_id)],
    ).await?.ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    let lines = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, batch_id, batch_code, from_location_id, from_location_code, to_location_id, to_location_code, quantity::text AS quantity, COALESCE(actual_qty, 0)::text AS actual_qty FROM wm_material_handover_line WHERE handover_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' ORDER BY line_id) t",
        &[util::opt(handover_id), util::opt(&auth.tenant_id)],
    ).await?;
    let line_items: Vec<Value> = lines.iter().map(|l| json!({
        "lineId": l.get("line_id"), "materialId": l.get("material_id"), "materialCode": l.get("material_code"), "materialName": l.get("material_name"),
        "materialSpec": l.get("material_spec"), "baseUomId": l.get("base_uom_id"), "baseUomName": l.get("base_uom_name"),
        "batchId": l.get("batch_id"), "batchCode": l.get("batch_code"),
        "fromLocationId": l.get("from_location_id"), "fromLocationCode": l.get("from_location_code"),
        "toLocationId": l.get("to_location_id"), "toLocationCode": l.get("to_location_code"),
        "planQty": l.get("quantity"), "actualQty": l.get("actual_qty"),
    })).collect();
    ok_response(json!({
        "handoverId": head.get("handover_id"), "handoverNo": head.get("handover_no"), "woNo": head.get("wo_no"),
        "status": head.get("status"), "warehouseId": head.get("warehouse_id"), "warehouseName": head.get("warehouse_name"),
        "handoverTime": head.get("handover_time"), "signName": head.get("sign_name"), "signTime": head.get("sign_time"),
        "lines": line_items,
    }))
}

pub async fn pda_handover_confirm(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PdaQuery>,
    Path(handover_id): Path<i64>,
    body: Bytes,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let bo = parse_body(&body);
    let line_id = field_int(&bo, "line_id").unwrap_or(0);
    let qty = match qty_valid(field_dec(&bo, "qty")) { Some(v) => v, None => return ok_response(pda_fail(loc, "wm.pda_qty_invalid", None)) };
    if line_id <= 0 {
        return ok_response(pda_fail(loc, "wm.pda_line_not_found", None));
    }
    let batch_scan = field_txt(&bo, "batch_code");
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT handover_id, status FROM wm_material_handover WHERE handover_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(handover_id), util::opt(&auth.tenant_id)],
    ).await?.ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    if head.get("status").and_then(Value::as_str) != Some("DRAFT") {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_doc_locked", None));
    }
    let line = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, batch_id, batch_code, quantity::text AS quantity, COALESCE(actual_qty, 0)::text AS actual_qty FROM wm_material_handover_line WHERE line_id = CAST($1 AS bigint) AND handover_id = CAST($2 AS bigint) AND tenant_id = $3 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(line_id), util::opt(handover_id), util::opt(&auth.tenant_id)],
    ).await?;
    let Some(line) = line else { tx.rollback().await?; return ok_response(pda_fail(loc, "wm.pda_line_not_found", None)); };
    let plan = dec_micro(line.get("quantity")).unwrap_or(0);
    let actual = dec_micro(line.get("actual_qty")).unwrap_or(0);
    if plan <= 0 || actual + qty > plan {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_qty_exceed", None));
    }
    let current_batch = clean(line.get("batch_code").and_then(Value::as_str));
    let mut new_batch_code = current_batch.clone();
    if let Some(scan) = batch_scan.as_deref() {
        let batch_empty = current_batch.is_none() && line.get("batch_id").map(Value::is_null).unwrap_or(true);
        if batch_empty && actual == 0 {
            new_batch_code = Some(scan.to_string());
        } else if current_batch.as_deref() != Some(scan) {
            tx.rollback().await?;
            return ok_response(pda_fail(loc, "wm.pda_batch_invalid", None));
        }
    }
    util::exec(
        conn,
        "UPDATE wm_material_handover_line SET actual_qty = CAST($3 AS numeric), batch_code = COALESCE($4, batch_code), update_by = CAST($5 AS bigint), update_time = now() WHERE line_id = CAST($1 AS bigint) AND handover_id = CAST($2 AS bigint) AND tenant_id = $6",
        &[util::opt(line_id), util::opt(handover_id), Some(qty_text(actual + qty)), new_batch_code, util::opt(auth.user_id), util::opt(&auth.tenant_id)],
    ).await?;
    tx.commit().await?;
    ok_response(pda_ok("SCAN_MATERIAL", None, false, None))
}

pub async fn pda_handover_sign(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PdaQuery>,
    Path(handover_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT handover_id, handover_no, status, warehouse_id, warehouse_code FROM wm_material_handover WHERE handover_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(handover_id), util::opt(&auth.tenant_id)],
    ).await?.ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    let status = head.get("status").and_then(Value::as_str).unwrap_or("");
    if status == "SIGNED" {
        tx.rollback().await?;
        return ok_response(pda_ok("FINISHED", None, true, None));
    }
    if status != "DRAFT" {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_doc_locked", None));
    }
    let lines = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, material_id, batch_id, batch_code, from_location_id, from_location_code, to_location_id, to_location_code, quantity::text AS quantity, COALESCE(actual_qty, 0)::text AS actual_qty FROM wm_material_handover_line WHERE handover_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' ORDER BY line_id FOR UPDATE) t",
        &[util::opt(handover_id), util::opt(&auth.tenant_id)],
    ).await?;
    let mut any_actual = false;
    for l in &lines {
        let plan = dec_micro(l.get("quantity")).unwrap_or(0);
        let actual = dec_micro(l.get("actual_qty")).unwrap_or(0);
        if plan <= 0 || plan % 100 != 0 || actual < 0 || actual % 100 != 0 || actual > plan {
            tx.rollback().await?;
            return ok_response(pda_fail(loc, "wm.pda_handover_finish_invalid", None));
        }
        if actual > 0 {
            any_actual = true;
        }
    }
    if !any_actual {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_handover_finish_invalid", None));
    }
    let wh_id = head.get("warehouse_id").and_then(Value::as_i64).unwrap_or(0);
    if wh_id <= 0 {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_handover_finish_invalid", None));
    }
    for line in &lines {
        let actual = dec_micro(line.get("actual_qty")).unwrap_or(0);
        if actual <= 0 {
            continue;
        }
        let (Some(from_loc), Some(to_loc)) = (line.get("from_location_id").and_then(Value::as_i64), line.get("to_location_id").and_then(Value::as_i64)) else {
            tx.rollback().await?;
            return ok_response(pda_fail(loc, "wm.pda_handover_finish_invalid", None));
        };
        let batch_id = line.get("batch_id").and_then(Value::as_i64);
        let batch_code = clean(line.get("batch_code").and_then(Value::as_str));
        let res = move_stock(
            conn, &auth.tenant_id, auth.user_id, "WM_MATERIAL_HANDOVER", handover_id,
            head.get("handover_no").and_then(Value::as_str).unwrap_or(""),
            line.get("line_id").and_then(Value::as_i64).unwrap_or(0),
            line.get("material_id").and_then(Value::as_i64).unwrap_or(0),
            batch_id, batch_code.as_deref(), actual, wh_id, from_loc, wh_id, to_loc, loc,
        ).await;
        if let Err(err) = res {
            tx.rollback().await?;
            return ok_response(pda_fail_msg(&error_message(&err.0), None));
        }
    }
    util::exec(
        conn,
        "UPDATE wm_material_handover SET status = 'SIGNED', sign_by = CAST($3 AS bigint), sign_name = $4, sign_time = now(), update_by = CAST($3 AS bigint), update_time = now() WHERE handover_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(handover_id), util::opt(&auth.tenant_id), util::opt(auth.user_id), Some(auth.user_name.clone())],
    ).await?;
    tx.commit().await?;
    ok_response(pda_ok("FINISHED", None, false, None))
}

// ==================== PDA 库存移库（6） ====================

pub async fn pda_transfer_todo(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<PdaQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let kw = clean(q.keyword.as_deref());
    let mut conn = state.pool.acquire().await?;
    let filter = "t.del_flag = '0' AND t.tenant_id = $1 AND (CAST($2 AS text) IS NULL OR t.transfer_no ILIKE '%' || $2 || '%')";
    let base = vec![util::opt(&auth.tenant_id), kw];
    let total = util::scalar(&mut conn, &format!("SELECT COUNT(*)::text FROM wm_transfer t WHERE {filter}"), &base)
        .await?.unwrap_or_else(|| "0".to_string()).parse::<i64>().unwrap_or(0);
    let mut binds = base;
    binds.push(util::opt(size));
    binds.push(util::opt((page - 1) * size));
    let rows = util::rows(
        &mut conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT t.transfer_id, t.transfer_no, t.status, t.from_warehouse_name, t.to_warehouse_name, t.transfer_date::date::text AS transfer_date, \
            (SELECT COUNT(*)::int FROM wm_transfer_line l WHERE l.transfer_id = t.transfer_id AND l.del_flag = '0') AS line_count, \
            (SELECT COUNT(*)::int FROM wm_transfer_line l WHERE l.transfer_id = t.transfer_id AND l.del_flag = '0' AND l.takeoff_qty IS NOT NULL) AS done_line_count \
            FROM wm_transfer t WHERE {filter} ORDER BY t.create_time DESC, t.transfer_id DESC LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t"),
        &binds,
    ).await?;
    let items: Vec<Value> = rows.iter().map(|r| json!({
        "id": r.get("transfer_id"), "code": r.get("transfer_no"), "status": r.get("status"),
        "name": format!("{} → {}", r.get("from_warehouse_name").and_then(Value::as_str).unwrap_or(""), r.get("to_warehouse_name").and_then(Value::as_str).unwrap_or("")),
        "warehouseName": r.get("from_warehouse_name"), "date": r.get("transfer_date"),
        "lineCount": r.get("line_count"), "doneLineCount": r.get("done_line_count"),
    })).collect();
    let mut out = page_json(items, total, page, size);
    if let Some(o) = out.as_object_mut() {
        o.insert("rows".to_string(), o.get("items").cloned().unwrap_or(Value::Null));
    }
    ok_response(out)
}

pub async fn pda_transfer_detail(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PdaQuery>,
    Path(transfer_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let head = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT transfer_id, transfer_no, status, from_warehouse_id, from_warehouse_name, to_warehouse_id, to_warehouse_name, transfer_date::date::text AS transfer_date FROM wm_transfer WHERE transfer_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
        &[util::opt(transfer_id), util::opt(&auth.tenant_id)],
    ).await?.ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    let lines = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, batch_id, batch_code, from_location_id, from_location_code, to_location_id, to_location_code, quantity::text AS quantity, takeoff_qty::text AS takeoff_qty FROM wm_transfer_line WHERE transfer_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' ORDER BY line_id) t",
        &[util::opt(transfer_id), util::opt(&auth.tenant_id)],
    ).await?;
    let line_items: Vec<Value> = lines.iter().map(|l| json!({
        "lineId": l.get("line_id"), "materialId": l.get("material_id"), "materialCode": l.get("material_code"),
        "materialName": l.get("material_name"), "materialSpec": l.get("material_spec"),
        "baseUomId": l.get("base_uom_id"), "baseUomName": l.get("base_uom_name"),
        "batchId": l.get("batch_id"), "batchCode": l.get("batch_code"),
        "fromLocationId": l.get("from_location_id"), "fromLocationCode": l.get("from_location_code"),
        "toLocationId": l.get("to_location_id"), "toLocationCode": l.get("to_location_code"),
        "quantity": l.get("quantity"), "takeoffQty": l.get("takeoff_qty"),
    })).collect();
    ok_response(json!({
        "transferId": head.get("transfer_id"), "transferNo": head.get("transfer_no"), "status": head.get("status"),
        "fromWarehouseId": head.get("from_warehouse_id"), "fromWarehouseName": head.get("from_warehouse_name"),
        "toWarehouseId": head.get("to_warehouse_id"), "toWarehouseName": head.get("to_warehouse_name"),
        "transferDate": head.get("transfer_date"), "lines": line_items,
    }))
}

pub async fn pda_transfer_takeoff(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PdaQuery>,
    Path(transfer_id): Path<i64>,
    body: Bytes,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let bo = parse_body(&body);
    let line_id = field_int(&bo, "line_id").unwrap_or(0);
    let scan_loc = field_txt(&bo, "location_code").unwrap_or_default();
    if line_id <= 0 || scan_loc.is_empty() {
        return ok_response(pda_fail(loc, "wm.pda_location_invalid", None));
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT transfer_id, transfer_no, status, from_warehouse_id, from_warehouse_code FROM wm_transfer WHERE transfer_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(transfer_id), util::opt(&auth.tenant_id)],
    ).await?.ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    let status = head.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    if status != "APPROVED" && status != "TAKEN_OFF" {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_transfer_locked", None));
    }
    let lines = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, material_id, batch_id, batch_code, from_location_id, from_location_code, to_location_code, quantity::text AS quantity, takeoff_qty::text AS takeoff_qty FROM wm_transfer_line WHERE transfer_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' ORDER BY line_id FOR UPDATE) t",
        &[util::opt(transfer_id), util::opt(&auth.tenant_id)],
    ).await?;
    let Some(line) = lines.iter().find(|l| l.get("line_id").and_then(Value::as_i64) == Some(line_id)) else {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_line_not_found", None));
    };
    if line.get("takeoff_qty").map(|v| !v.is_null()).unwrap_or(false) {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_transfer_takeoff_invalid", None));
    }
    let from_loc_code = clean(line.get("from_location_code").and_then(Value::as_str)).unwrap_or_default();
    if from_loc_code.is_empty() || scan_loc != from_loc_code {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_transfer_takeoff_invalid", Some(&from_loc_code)));
    }
    let plan = dec_micro(line.get("quantity")).unwrap_or(0);
    let qty = match field_dec(&bo, "qty") { Some(v) => v, None => plan };
    if plan <= 0 || qty != plan || qty % 100 != 0 {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_transfer_takeoff_invalid", None));
    }
    let Some(from_loc) = line.get("from_location_id").and_then(Value::as_i64) else {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_transfer_takeoff_invalid", None));
    };
    let from_wh = head.get("from_warehouse_id").and_then(Value::as_i64).unwrap_or(0);
    let batch_id = line.get("batch_id").and_then(Value::as_i64);
    let batch_code = clean(line.get("batch_code").and_then(Value::as_str));
    let avail_text = util::scalar(
        conn,
        "SELECT COALESCE(SUM(GREATEST(s.stock_quantity - COALESCE(s.reserved_quantity, 0), 0)), 0)::text FROM wm_material_stock s WHERE s.tenant_id = $1 AND s.material_id = CAST($2 AS bigint) AND s.warehouse_id = CAST($3 AS bigint) AND s.location_id = CAST($4 AS bigint) AND s.del_flag = '0' AND COALESCE(s.frozen_flag, 0) = 0 AND s.sn_id IS NULL AND COALESCE(s.tracking_version, 1) < 2 AND (s.expire_date IS NULL OR s.expire_date >= CURRENT_DATE) AND (CAST($5 AS bigint) IS NULL OR s.batch_id = CAST($5 AS bigint)) AND (CAST($6 AS text) IS NULL OR COALESCE(s.batch_code, '') = $6)",
        &[util::opt(&auth.tenant_id), line.get("material_id").and_then(Value::as_i64).map(|v| v.to_string()), util::opt(from_wh), util::opt(from_loc), batch_id.map(|v| v.to_string()), batch_code.clone()],
    ).await?.unwrap_or_else(|| "0".to_string());
    let avail = util::parse_scaled(&avail_text, 6).unwrap_or(0);
    if avail < qty {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_stock_shortage", None));
    }
    util::exec(
        conn,
        "UPDATE wm_transfer_line SET takeoff_qty = CAST($3 AS numeric), update_by = CAST($4 AS bigint), update_time = now() WHERE line_id = CAST($1 AS bigint) AND transfer_id = CAST($2 AS bigint) AND tenant_id = $5 AND del_flag = '0'",
        &[util::opt(line_id), util::opt(transfer_id), Some(qty_text(qty)), util::opt(auth.user_id), util::opt(&auth.tenant_id)],
    ).await?;
    let all_taken = lines.iter().all(|l| {
        let lid = l.get("line_id").and_then(Value::as_i64);
        if lid == Some(line_id) {
            true
        } else {
            let planv = dec_micro(l.get("quantity")).unwrap_or(0);
            let to = dec_micro(l.get("takeoff_qty")).unwrap_or(-1);
            planv > 0 && to == planv
        }
    });
    if all_taken && status == "APPROVED" {
        util::exec(
            conn,
            "UPDATE wm_transfer SET status = 'TAKEN_OFF', update_by = CAST($3 AS bigint), update_time = now() WHERE transfer_id = CAST($1 AS bigint) AND tenant_id = $2",
            &[util::opt(transfer_id), util::opt(&auth.tenant_id), util::opt(auth.user_id)],
        ).await?;
    }
    tx.commit().await?;
    ok_response(pda_ok(if all_taken { "SCAN_LOCATION" } else { "SCAN_MATERIAL" }, None, false, None))
}

async fn transfer_execute_tx(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    head: &Value,
    lines: &[Value],
    loc: Locale,
) -> Result<(), ApiError> {
    let transfer_id = head.get("transfer_id").and_then(Value::as_i64).unwrap_or(0);
    let transfer_no = head.get("transfer_no").and_then(Value::as_str).unwrap_or("");
    let from_wh = head.get("from_warehouse_id").and_then(Value::as_i64).unwrap_or(0);
    let to_wh = head.get("to_warehouse_id").and_then(Value::as_i64).unwrap_or(0);
    for line in lines {
        let qty = dec_micro(line.get("quantity")).unwrap_or(0);
        if qty <= 0 {
            return Err(util::bad(loc, "wm.pda_transfer_takeoff_invalid"));
        }
        let (Some(from_loc), Some(to_loc)) = (line.get("from_location_id").and_then(Value::as_i64), line.get("to_location_id").and_then(Value::as_i64)) else {
            return Err(util::bad(loc, "wm.pda_location_invalid"));
        };
        let batch_id = line.get("batch_id").and_then(Value::as_i64);
        let batch_code = clean(line.get("batch_code").and_then(Value::as_str));
        move_stock(
            conn, tenant, user_id, "WM_TRANSFER", transfer_id, transfer_no,
            line.get("line_id").and_then(Value::as_i64).unwrap_or(0),
            line.get("material_id").and_then(Value::as_i64).unwrap_or(0),
            batch_id, batch_code.as_deref(), qty, from_wh, from_loc, to_wh, to_loc, loc,
        ).await?;
    }
    util::exec(
        conn,
        "UPDATE wm_transfer SET status = 'EXECUTED', execute_date = CURRENT_DATE, update_by = CAST($3 AS bigint), update_time = now() WHERE transfer_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(transfer_id), util::opt(tenant), util::opt(user_id)],
    ).await?;
    Ok(())
}

pub async fn pda_transfer_shelf(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PdaQuery>,
    Path(transfer_id): Path<i64>,
    body: Bytes,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let bo = parse_body(&body);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT transfer_id, transfer_no, status, from_warehouse_id, to_warehouse_id FROM wm_transfer WHERE transfer_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(transfer_id), util::opt(&auth.tenant_id)],
    ).await?.ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    let status = head.get("status").and_then(Value::as_str).unwrap_or("");
    if status == "EXECUTED" {
        tx.rollback().await?;
        return ok_response(pda_ok("FINISHED", Some("CONFIRMED"), true, None));
    }
    if status != "TAKEN_OFF" {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_transfer_locked", None));
    }
    let lines = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, material_id, batch_id, batch_code, from_location_id, to_location_id, to_location_code, quantity::text AS quantity, takeoff_qty::text AS takeoff_qty FROM wm_transfer_line WHERE transfer_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' ORDER BY line_id FOR UPDATE) t",
        &[util::opt(transfer_id), util::opt(&auth.tenant_id)],
    ).await?;
    if lines.is_empty() {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_transfer_shelf_invalid", None));
    }
    let mut targets: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for l in &lines {
        let plan = dec_micro(l.get("quantity")).unwrap_or(0);
        let taken = dec_micro(l.get("takeoff_qty")).unwrap_or(-1);
        let to_code = clean(l.get("to_location_code").and_then(Value::as_str)).unwrap_or_default();
        if plan <= 0 || taken != plan || to_code.is_empty() {
            tx.rollback().await?;
            return ok_response(pda_fail(loc, "wm.pda_transfer_shelf_invalid", None));
        }
        targets.insert(to_code);
    }
    let mut scanned: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    if let Some(arr) = bo.get("locationCodes").and_then(Value::as_array) {
        for v in arr {
            if let Some(x) = v.as_str().map(str::trim).filter(|x| !x.is_empty()) {
                scanned.insert(x.to_string());
            }
        }
    }
    if let Some(c) = field_txt(&bo, "location_code") {
        scanned.insert(c);
    }
    if scanned != targets {
        let missing = targets.iter().find(|c| !scanned.contains(*c)).or_else(|| targets.iter().next()).cloned();
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_transfer_shelf_invalid", missing.as_deref()));
    }
    match transfer_execute_tx(conn, &auth.tenant_id, auth.user_id, &head, &lines, loc).await {
        Ok(_) => {
            tx.commit().await?;
            ok_response(pda_ok("FINISHED", Some("CONFIRMED"), false, None))
        }
        Err(err) => {
            tx.rollback().await?;
            ok_response(pda_fail_msg(&error_message(&err.0), None))
        }
    }
}

pub async fn pda_transfer_cancel_takeoff(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PdaQuery>,
    Path(transfer_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT transfer_id, status FROM wm_transfer WHERE transfer_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(transfer_id), util::opt(&auth.tenant_id)],
    ).await?.ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    let status = head.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    if status != "APPROVED" && status != "TAKEN_OFF" {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_transfer_locked", None));
    }
    let cnt = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM wm_transfer_line WHERE transfer_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[util::opt(transfer_id), util::opt(&auth.tenant_id)],
    ).await?.unwrap_or_default();
    if cnt == "0" {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_transfer_locked", None));
    }
    util::exec(
        conn,
        "UPDATE wm_transfer_line SET takeoff_qty = NULL, update_by = CAST($3 AS bigint), update_time = now() WHERE transfer_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[util::opt(transfer_id), util::opt(&auth.tenant_id), util::opt(auth.user_id)],
    ).await?;
    if status == "TAKEN_OFF" {
        util::exec(
            conn,
            "UPDATE wm_transfer SET status = 'APPROVED', update_by = CAST($3 AS bigint), update_time = now() WHERE transfer_id = CAST($1 AS bigint) AND tenant_id = $2",
            &[util::opt(transfer_id), util::opt(&auth.tenant_id), util::opt(auth.user_id)],
        ).await?;
    }
    tx.commit().await?;
    ok_response(pda_ok("SCAN_LOCATION", None, false, None))
}

pub async fn pda_transfer_execute(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PdaQuery>,
    Path(transfer_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT transfer_id, transfer_no, status, from_warehouse_id, to_warehouse_id FROM wm_transfer WHERE transfer_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(transfer_id), util::opt(&auth.tenant_id)],
    ).await?.ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    let status = head.get("status").and_then(Value::as_str).unwrap_or("");
    if status == "EXECUTED" {
        tx.rollback().await?;
        return ok_response(pda_ok("FINISHED", Some("CONFIRMED"), true, None));
    }
    if status != "APPROVED" {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_transfer_locked", None));
    }
    let lines = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, material_id, batch_id, batch_code, from_location_id, to_location_id, quantity::text AS quantity FROM wm_transfer_line WHERE transfer_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' ORDER BY line_id FOR UPDATE) t",
        &[util::opt(transfer_id), util::opt(&auth.tenant_id)],
    ).await?;
    if lines.is_empty() {
        tx.rollback().await?;
        return ok_response(pda_fail(loc, "wm.pda_transfer_locked", None));
    }
    match transfer_execute_tx(conn, &auth.tenant_id, auth.user_id, &head, &lines, loc).await {
        Ok(_) => {
            tx.commit().await?;
            ok_response(pda_ok("FINISHED", Some("CONFIRMED"), false, None))
        }
        Err(err) => {
            tx.rollback().await?;
            ok_response(pda_fail_msg(&error_message(&err.0), None))
        }
    }
}

// ==================== PDA 销售出库（AppPdaSalesIssueController 5） ====================

fn hex_of(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn sha_text(text: &str) -> String {
    hex_of(&crate::minio::sha256(text.as_bytes()))
}

fn canon_qty(v: Option<&Value>) -> String {
    util::format_scaled(dec_micro(v).unwrap_or(0), 6)
}

fn header_text(headers: &HeaderMap, name: &str) -> String {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .unwrap_or("")
        .to_string()
}

async fn sales_checked_map(conn: &mut PgConnection, tenant: &str, issue_id: i64) -> Result<std::collections::HashMap<i64, i128>, ApiError> {
    let rows = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, COALESCE(SUM(quantity), 0)::text AS checked FROM wm_pda_sales_issue_command WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) AND action = 'SCAN' AND state = 'CHECKED' AND line_id IS NOT NULL GROUP BY line_id) t",
        &[util::opt(tenant), util::opt(issue_id)],
    )
    .await?;
    let mut map = std::collections::HashMap::new();
    for r in rows {
        if let Some(lid) = r.get("line_id").and_then(Value::as_i64) {
            map.insert(lid, dec_micro(r.get("checked")).unwrap_or(0));
        }
    }
    Ok(map)
}

async fn sales_load(
    conn: &mut PgConnection,
    tenant: &str,
    issue_id: i64,
    lock: bool,
    loc: Locale,
) -> Result<(Value, Vec<Value>, Value, String), ApiError> {
    let suffix = if lock { " FOR UPDATE" } else { "" };
    let line_suffix = if lock { " FOR UPDATE OF l" } else { "" };
    let head = util::one(
        conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT issue_id, issue_code, issue_name, status, so_id, so_no, client_id, client_code, client_name, warehouse_id, warehouse_code, warehouse_name, issue_date::date::text AS issue_date, total_quantity::text AS total_quantity, total_amount::text AS total_amount, remark FROM wm_sales_issue WHERE issue_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'{suffix}) t"),
        &[util::opt(issue_id), util::opt(tenant)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    let lines = util::rows(
        conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT l.line_id, l.source_doc_line_id, l.material_id, l.material_code, l.material_name, l.material_spec, l.base_uom_id, l.base_uom_name, l.location_id, l.location_code, l.location_name, l.batch_id, l.batch_code, l.quantity_issue::text AS quantity_issue, COALESCE(l.unit_price, 0)::text AS unit_price, COALESCE(l.line_amount, 0)::text AS line_amount, COALESCE(l.oqc_required_at_posting, 0) AS oqc_required, m.material_id AS m_material_id, m.base_uom_id AS m_base_uom_id, COALESCE(m.is_batch_manage, 0) AS is_batch_manage, COALESCE(m.is_serial_manage, 0) AS is_serial_manage, m.allow_mixed_lot, m.tracking_version, m.status AS material_status, m.del_flag AS material_del_flag, m.material_code AS m_material_code, m.material_name AS m_material_name FROM wm_sales_issue_line l LEFT JOIN bd_material m ON m.material_id = l.material_id AND m.tenant_id = l.tenant_id WHERE l.issue_id = CAST($1 AS bigint) AND l.tenant_id = $2 AND l.del_flag = '0' ORDER BY l.line_id{line_suffix}) t"),
        &[util::opt(issue_id), util::opt(tenant)],
    )
    .await?;
    if lines.is_empty() {
        return Err(util::bad(loc, "wm.pda_sales_not_confirmed"));
    }
    let mut canonical = vec![json!([
        head.get("issue_id"), head.get("issue_code"), head.get("so_id"), head.get("client_id"),
        head.get("warehouse_id"), canon_qty(head.get("total_quantity")), canon_qty(head.get("total_amount")),
    ])];
    for l in &lines {
        canonical.push(json!([
            l.get("line_id"), l.get("source_doc_line_id"), l.get("material_id"), l.get("material_code"), l.get("base_uom_id"),
            l.get("location_id"), l.get("location_code"), l.get("batch_id"), l.get("batch_code"),
            canon_qty(l.get("quantity_issue")), canon_qty(l.get("unit_price")), canon_qty(l.get("line_amount")),
            l.get("m_material_id"), l.get("m_base_uom_id"), l.get("is_batch_manage"), l.get("is_serial_manage"), l.get("allow_mixed_lot"), l.get("tracking_version"),
            l.get("material_status"), l.get("material_del_flag"), l.get("m_material_code"), l.get("m_material_name"),
        ]));
    }
    let plan_hash = sha_text(&json!(canonical).to_string());
    let checked = sales_checked_map(conn, tenant, issue_id).await?;
    let line_items: Vec<Value> = lines
        .iter()
        .map(|l| {
            let lid = l.get("line_id").and_then(Value::as_i64).unwrap_or(0);
            let plan = dec_micro(l.get("quantity_issue")).unwrap_or(0);
            let done = checked.get(&lid).copied().unwrap_or(0);
            let remain = (plan - done).max(0);
            json!({
                "lineId": lid.to_string(),
                "sourceDocLineId": l.get("source_doc_line_id").map(|v| v.to_string()),
                "materialId": l.get("material_id").map(|v| v.to_string()),
                "materialCode": l.get("material_code"),
                "materialName": l.get("material_name"),
                "materialSpec": l.get("material_spec"),
                "baseUomId": l.get("base_uom_id").map(|v| v.to_string()),
                "baseUomName": l.get("base_uom_name"),
                "locationId": l.get("location_id").map(|v| v.to_string()),
                "locationCode": l.get("location_code"),
                "locationName": l.get("location_name"),
                "batchId": l.get("batch_id").map(|v| v.to_string()),
                "batchCode": l.get("batch_code"),
                "planQty": qty_text(plan),
                "shipmentOqcRequired": l.get("oqc_required").and_then(Value::as_i64).unwrap_or(0) != 0,
                "checkedQty": qty_text(done),
                "remainingCheckQty": qty_text(remain),
            })
        })
        .collect();
    let detail = json!({
        "issueId": head.get("issue_id").map(|v| v.to_string()),
        "issueCode": head.get("issue_code"),
        "issueName": head.get("issue_name"),
        "status": head.get("status"),
        "soId": head.get("so_id").map(|v| v.to_string()),
        "warehouseId": head.get("warehouse_id").map(|v| v.to_string()),
        "warehouseCode": head.get("warehouse_code"),
        "warehouseName": head.get("warehouse_name"),
        "planHash": plan_hash,
        "rejectionReason": Value::Null,
        "quantitySupported": true,
        "lines": line_items,
    });
    Ok((head, lines, detail, plan_hash))
}

fn sales_command_result(receipt_id: i64, action: &str, command_id: &str, issue_id: i64, line_id: Option<i64>, plan_hash: &str, checked_qty: &str, status: &str, next_action: &str) -> Value {
    json!({
        "ok": true,
        "receiptId": receipt_id.to_string(),
        "action": action,
        "issueId": issue_id.to_string(),
        "lineId": line_id.map(|v| v.to_string()),
        "planHash": plan_hash,
        "commandId": command_id,
        "rejectionCode": Value::Null,
        "message": Value::Null,
        "checkedQty": checked_qty,
        "documentStatus": status,
        "nextAction": next_action,
        "replayed": false,
    })
}

fn sales_reject(issue_id: i64, action: &str, command_id: &str, line_id: Option<i64>, plan_hash: &str, code: &str, message: &str) -> Value {
    json!({
        "ok": false,
        "receiptId": Value::Null,
        "action": action,
        "issueId": issue_id.to_string(),
        "lineId": line_id.map(|v| v.to_string()),
        "planHash": plan_hash,
        "commandId": command_id,
        "rejectionCode": code,
        "message": message,
        "checkedQty": Value::Null,
        "documentStatus": Value::Null,
        "nextAction": Value::Null,
        "replayed": false,
    })
}

fn material_is_ordinary(line: &Value) -> bool {
    if line.get("m_material_id").map(Value::is_null).unwrap_or(true) {
        return false;
    }
    let serial = line.get("is_serial_manage").and_then(Value::as_i64).unwrap_or(1);
    let batch = line.get("is_batch_manage").and_then(Value::as_i64).unwrap_or(-1);
    let mixed = line.get("allow_mixed_lot").and_then(Value::as_i64).unwrap_or(-1);
    let tracking = line.get("tracking_version").and_then(Value::as_i64).unwrap_or(0);
    let status = line.get("material_status").and_then(Value::as_i64).unwrap_or(0);
    let del = line.get("material_del_flag").and_then(Value::as_str).unwrap_or("1");
    serial == 0 && (batch == 0 || batch == 1) && (mixed == 0 || mixed == 1) && tracking > 0 && status == 1 && del == "0"
}

async fn sales_find_command(conn: &mut PgConnection, tenant: &str, actor_id: i64, command_id: &str, lock: bool) -> Result<Option<Value>, ApiError> {
    let suffix = if lock { " FOR UPDATE" } else { "" };
    let row = util::one(
        conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT receipt_id, tenant_id, actor_id, command_id, protocol_version, action, issue_id, line_id, plan_hash, request_json, intent_hash, quantity::text AS quantity, evidence_json, evidence_hash, result_json, result_hash, state, completion_marker FROM wm_pda_sales_issue_command WHERE tenant_id = $1 AND actor_id = CAST($2 AS bigint) AND command_id = $3{suffix}) t"),
        &[util::opt(tenant), util::opt(actor_id), Some(command_id.to_string())],
    )
    .await?;
    Ok(row)
}

async fn sales_insert_command(
    conn: &mut PgConnection,
    tenant: &str,
    actor_id: i64,
    command_id: &str,
    action: &str,
    issue_id: i64,
    line_id: Option<i64>,
    plan_hash: &str,
    request_json: &str,
    intent_hash: &str,
    quantity: Option<&str>,
    evidence: &Value,
    result: &Value,
    state: &str,
    completion_marker: Option<i64>,
) -> Result<i64, ApiError> {
    let receipt_id = util::next_id(conn, "wm_pda_sales_issue_command", "receipt_id").await?;
    let evidence_json = evidence.to_string();
    let evidence_hash = sha_text(&evidence_json);
    let result_json = result.to_string();
    let result_hash = sha_text(&result_json);
    util::exec(
        conn,
        "INSERT INTO wm_pda_sales_issue_command (receipt_id, tenant_id, actor_id, command_id, protocol_version, action, issue_id, line_id, plan_hash, request_json, intent_hash, quantity, evidence_json, evidence_hash, result_json, result_hash, state, completion_marker, created_at, finalized_at) VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, '1', $5, CAST($6 AS bigint), CAST($7 AS bigint), $8, $9, $10, CAST($11 AS numeric), $12, $13, $14, $15, $16, CAST($17 AS integer), now(), now())",
        &[
            util::opt(receipt_id), util::opt(tenant), util::opt(actor_id), Some(command_id.to_string()), Some(action.to_string()),
            util::opt(issue_id), line_id.map(|v| v.to_string()), Some(plan_hash.to_string()), Some(request_json.to_string()), Some(intent_hash.to_string()),
            quantity.map(str::to_string), Some(evidence_json), Some(evidence_hash), Some(result_json), Some(result_hash), Some(state.to_string()),
            completion_marker.map(|v| v.to_string()),
        ],
    )
    .await?;
    Ok(receipt_id)
}

pub async fn pda_sales_issue_todo(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PdaQuery>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let (page, size) = q.paging();
    let kw = clean(q.keyword.as_deref());
    let mut conn = state.pool.acquire().await?;
    let filter = "tenant_id = $1 AND del_flag = '0' AND status = 'CONFIRMED' AND (CAST($2 AS text) IS NULL OR issue_code ILIKE '%' || $2 || '%')";
    let total = util::scalar(&mut conn, &format!("SELECT COUNT(*)::text FROM wm_sales_issue WHERE {filter}"), &[util::opt(&auth.tenant_id), kw.clone()])
        .await?.unwrap_or_else(|| "0".to_string()).parse::<i64>().unwrap_or(0);
    let heads = util::rows(
        &mut conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT issue_id FROM wm_sales_issue WHERE {filter} ORDER BY issue_id DESC LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t"),
        &[util::opt(&auth.tenant_id), kw, util::opt(size), util::opt((page - 1) * size)],
    ).await?;
    let mut items = Vec::new();
    for h in heads {
        let iid = h.get("issue_id").and_then(Value::as_i64).unwrap_or(0);
        if let Ok((_, _, detail, _)) = sales_load(&mut conn, &auth.tenant_id, iid, false, loc).await {
            items.push(detail);
        }
    }
    let mut out = page_json(items, total, page, size);
    if let Some(o) = out.as_object_mut() {
        o.insert("rows".to_string(), o.get("items").cloned().unwrap_or(Value::Null));
    }
    ok_response(out)
}

pub async fn pda_sales_issue_detail(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PdaQuery>,
    Path(issue_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let (_, _, detail, _) = sales_load(&mut conn, &auth.tenant_id, issue_id, false, loc).await?;
    ok_response(detail)
}

pub async fn pda_sales_issue_prepare_location(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PdaQuery>,
    Path((issue_id, line_id)): Path<(i64, i64)>,
    body: Bytes,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let bo = parse_body(&body);
    let keys: Vec<&String> = bo.as_object().map(|m| m.keys().collect()).unwrap_or_default();
    let location_code = if keys.len() == 1 && keys[0] == "locationCode" { field_txt(&bo, "location_code") } else { None };
    let Some(location_code) = location_code else {
        return Err(util::bad(loc, "wm.pda_location_invalid"));
    };
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let (head, lines, _, _) = sales_load(conn, &auth.tenant_id, issue_id, true, loc).await?;
    if head.get("status").and_then(Value::as_str) != Some("CONFIRMED") {
        return Err(util::bad(loc, "wm.pda_doc_locked"));
    }
    let Some(line) = lines.iter().find(|l| l.get("line_id").and_then(Value::as_i64) == Some(line_id)).cloned() else {
        return Err(util::bad(loc, "wm.pda_line_not_found"));
    };
    if !material_is_ordinary(&line) {
        return Err(util::bad(loc, "wm.pda_sales_material"));
    }
    let checked = sales_checked_map(conn, &auth.tenant_id, issue_id).await?;
    if checked.get(&line_id).copied().unwrap_or(0) > 0 {
        return Err(util::bad(loc, "wm.pda_sales_plan_changed"));
    }
    let wh_id = head.get("warehouse_id").and_then(Value::as_i64).unwrap_or(0);
    let location = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT location_id, location_code, location_name, area_id FROM wm_storage_location WHERE location_code = $1 AND tenant_id = $2 AND warehouse_id = CAST($3 AS bigint) AND del_flag = '0' AND enable_flag = 1 AND COALESCE(frozen_flag, 0) = 0 AND area_id IS NOT NULL) t",
        &[Some(location_code.clone()), util::opt(&auth.tenant_id), util::opt(wh_id)],
    ).await?.ok_or_else(|| util::bad(loc, "wm.pda_location_invalid"))?;
    let loc_id = location.get("location_id").and_then(Value::as_i64).unwrap_or(0);
    let material_id = line.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let plan_qty = dec_micro(line.get("quantity_issue")).unwrap_or(0);
    let batch_id = line.get("batch_id").and_then(Value::as_i64);
    let batch_code = clean(line.get("batch_code").and_then(Value::as_str));
    let avail_text = util::scalar(
        conn,
        "SELECT COALESCE(SUM(GREATEST(s.stock_quantity - COALESCE(s.reserved_quantity, 0), 0)), 0)::text FROM wm_material_stock s WHERE s.tenant_id = $1 AND s.material_id = CAST($2 AS bigint) AND s.warehouse_id = CAST($3 AS bigint) AND s.location_id = CAST($4 AS bigint) AND s.del_flag = '0' AND COALESCE(s.frozen_flag, 0) = 0 AND s.sn_id IS NULL AND (s.expire_date IS NULL OR s.expire_date >= CURRENT_DATE) AND (CAST($5 AS bigint) IS NULL OR s.batch_id = CAST($5 AS bigint)) AND (CAST($6 AS text) IS NULL OR COALESCE(s.batch_code, '') = $6)",
        &[util::opt(&auth.tenant_id), util::opt(material_id), util::opt(wh_id), util::opt(loc_id), batch_id.map(|v| v.to_string()), batch_code.clone()],
    ).await?.unwrap_or_else(|| "0".to_string());
    if util::parse_scaled(&avail_text, 6).unwrap_or(0) < plan_qty {
        return Err(util::bad(loc, "wm.pda_stock_shortage"));
    }
    util::exec(
        conn,
        "UPDATE wm_sales_issue_line SET location_id = CAST($3 AS bigint), location_code = $4, location_name = $5, update_by = CAST($6 AS bigint), update_time = now() WHERE line_id = CAST($1 AS bigint) AND issue_id = CAST($2 AS bigint) AND tenant_id = $7 AND del_flag = '0'",
        &[
            util::opt(line_id), util::opt(issue_id), util::opt(loc_id),
            location.get("location_code").and_then(Value::as_str).map(str::to_string),
            location.get("location_name").and_then(Value::as_str).map(str::to_string),
            util::opt(auth.user_id), util::opt(&auth.tenant_id),
        ],
    ).await?;
    let (_, _, detail, _) = sales_load(conn, &auth.tenant_id, issue_id, false, loc).await?;
    tx.commit().await?;
    ok_response(detail)
}

pub async fn pda_sales_issue_scan(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PdaQuery>,
    Path(issue_id): Path<i64>,
    body: Bytes,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let idem_key = header_text(&headers, "x-idempotent-key");
    if idem_key.is_empty() {
        return Err(util::bad(loc, "bill.required"));
    }
    let bo = parse_body(&body);
    let command_id = field_txt(&bo, "command_id").unwrap_or_default();
    let protocol = field_txt(&bo, "protocol_version").unwrap_or_default();
    let plan_hash_in = field_txt(&bo, "plan_hash").unwrap_or_default();
    let line_id = field_int(&bo, "line_id").unwrap_or(0);
    let raw_code = field_txt(&bo, "raw_material_code").unwrap_or_default();
    let location_code = field_txt(&bo, "location_code").unwrap_or_default();
    let batch_code_in = field_txt(&bo, "batch_code");
    let qty = match qty_valid(field_dec(&bo, "qty")) { Some(v) => v, None => return Err(util::bad(loc, "wm.pda_qty_invalid")) };
    if command_id.is_empty() || command_id.len() > 36 || protocol != "1" || plan_hash_in.is_empty() || line_id <= 0 || raw_code.is_empty() || location_code.is_empty() {
        return Err(util::bad(loc, "bill.required"));
    }
    let request_json = format!("SCAN|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}", auth.tenant_id, auth.user_id, issue_id, command_id, protocol, plan_hash_in, line_id, raw_code, location_code, batch_code_in.clone().unwrap_or_default(), qty_text(qty));
    let intent_hash = sha_text(&request_json);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let (head, lines, _, current_hash) = sales_load(conn, &auth.tenant_id, issue_id, true, loc).await?;
    if plan_hash_in != current_hash {
        return Err(util::bad(loc, "wm.pda_sales_plan_changed"));
    }
    if let Some(existing) = sales_find_command(conn, &auth.tenant_id, auth.user_id, &command_id, true).await? {
        let same_intent = existing.get("intent_hash").and_then(Value::as_str) == Some(intent_hash.as_str())
            && existing.get("action").and_then(Value::as_str) == Some("SCAN")
            && existing.get("issue_id").and_then(Value::as_i64) == Some(issue_id);
        if !same_intent {
            return Err(util::bad(loc, "wm.pda_sales_command_conflict"));
        }
        if existing.get("state").and_then(Value::as_str) != Some("CHECKED") {
            return Err(util::bad(loc, "wm.pda_sales_command_conflict"));
        }
        let mut saved: Value = existing.get("result_json").and_then(Value::as_str).and_then(|s| serde_json::from_str(s).ok()).unwrap_or(Value::Null);
        if let Some(o) = saved.as_object_mut() {
            o.insert("replayed".to_string(), json!(true));
        }
        tx.rollback().await?;
        return ok_response(saved);
    }
    let status = head.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    if status != "CONFIRMED" {
        let res = sales_reject(issue_id, "SCAN", &command_id, Some(line_id), &plan_hash_in, "NOT_CONFIRMED", t(loc, "wm.pda_sales_not_confirmed"));
        tx.rollback().await?;
        return ok_response(res);
    }
    let Some(line) = lines.iter().find(|l| l.get("line_id").and_then(Value::as_i64) == Some(line_id)).cloned() else {
        return Err(util::bad(loc, "wm.pda_line_not_found"));
    };
    if !material_is_ordinary(&line) {
        let res = sales_reject(issue_id, "SCAN", &command_id, Some(line_id), &plan_hash_in, "ORDINARY_MATERIAL_REQUIRED", t(loc, "wm.pda_sales_material"));
        tx.rollback().await?;
        return ok_response(res);
    }
    let material_code = line.get("material_code").and_then(Value::as_str).unwrap_or("").to_string();
    let line_batch = clean(line.get("batch_code").and_then(Value::as_str));
    let batch_ok = if line_batch.is_some() {
        batch_code_in.as_deref() == line_batch.as_deref()
    } else {
        batch_code_in.is_none()
    };
    let code_ok = raw_code == material_code || raw_code == location_code || line_batch.as_deref() == Some(raw_code.as_str());
    let line_loc = clean(line.get("location_code").and_then(Value::as_str));
    if !batch_ok || !code_ok || line_loc.as_deref() != Some(location_code.as_str()) {
        let res = sales_reject(issue_id, "SCAN", &command_id, Some(line_id), &plan_hash_in, "PLAN_MISMATCH", t(loc, "wm.pda_issue_invalid"));
        tx.rollback().await?;
        return ok_response(res);
    }
    let checked = sales_checked_map(conn, &auth.tenant_id, issue_id).await?;
    let before = checked.get(&line_id).copied().unwrap_or(0);
    let plan_qty = dec_micro(line.get("quantity_issue")).unwrap_or(0);
    let after = before + qty;
    if after > plan_qty {
        let res = sales_reject(issue_id, "SCAN", &command_id, Some(line_id), &plan_hash_in, "QTY_EXCEED", t(loc, "wm.pda_qty_exceed"));
        tx.rollback().await?;
        return ok_response(res);
    }
    let wh_id = head.get("warehouse_id").and_then(Value::as_i64).unwrap_or(0);
    let loc_id = line.get("location_id").and_then(Value::as_i64).unwrap_or(0);
    let material_id = line.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let batch_id = line.get("batch_id").and_then(Value::as_i64);
    let avail_text = util::scalar(
        conn,
        "SELECT COALESCE(SUM(GREATEST(s.stock_quantity - COALESCE(s.reserved_quantity, 0), 0)), 0)::text FROM wm_material_stock s WHERE s.tenant_id = $1 AND s.material_id = CAST($2 AS bigint) AND s.warehouse_id = CAST($3 AS bigint) AND s.location_id = CAST($4 AS bigint) AND s.del_flag = '0' AND COALESCE(s.frozen_flag, 0) = 0 AND s.sn_id IS NULL AND (s.expire_date IS NULL OR s.expire_date >= CURRENT_DATE) AND (CAST($5 AS bigint) IS NULL OR s.batch_id = CAST($5 AS bigint)) AND (CAST($6 AS text) IS NULL OR COALESCE(s.batch_code, '') = $6)",
        &[util::opt(&auth.tenant_id), util::opt(material_id), util::opt(wh_id), util::opt(loc_id), batch_id.map(|v| v.to_string()), line_batch.clone()],
    ).await?.unwrap_or_else(|| "0".to_string());
    if util::parse_scaled(&avail_text, 6).unwrap_or(0) < after {
        let res = sales_reject(issue_id, "SCAN", &command_id, Some(line_id), &plan_hash_in, "INSUFFICIENT_STOCK", t(loc, "wm.pda_stock_shortage"));
        tx.rollback().await?;
        return ok_response(res);
    }
    let evidence = json!({"lineId": line_id, "locationCode": location_code, "batchCode": batch_code_in, "qty": qty_text(qty)});
    let placeholder_result = sales_command_result(0, "SCAN", &command_id, issue_id, Some(line_id), &plan_hash_in, &qty_text(after), &status, "SCAN_MATERIAL");
    let receipt_id = sales_insert_command(
        conn, &auth.tenant_id, auth.user_id, &command_id, "SCAN", issue_id, Some(line_id), &plan_hash_in,
        &request_json, &intent_hash, Some(&qty_text(qty)), &evidence, &placeholder_result, "CHECKED", None,
    ).await?;
    let mut result = sales_command_result(receipt_id, "SCAN", &command_id, issue_id, Some(line_id), &plan_hash_in, &qty_text(after), &status, "SCAN_MATERIAL");
    // 更新保存的结果回执号保持一致
    util::exec(
        conn,
        "UPDATE wm_pda_sales_issue_command SET result_json = $3, result_hash = $4 WHERE receipt_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(receipt_id), util::opt(&auth.tenant_id), Some(result.to_string()), Some(sha_text(&result.to_string()))],
    ).await?;
    result["replayed"] = json!(false);
    tx.commit().await?;
    ok_response(result)
}

async fn sales_post_out(conn: &mut PgConnection, tenant: &str, user_id: i64, head: &Value, lines: &[Value], loc: Locale) -> Result<bool, ApiError> {
    let issue_id = head.get("issue_id").and_then(Value::as_i64).unwrap_or(0);
    let issue_code = head.get("issue_code").and_then(Value::as_str).unwrap_or("");
    let existing = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM wm_material_stock_tx WHERE tenant_id = $1 AND source_doc_type = 'WM_SALES_ISSUE' AND source_doc_id = CAST($2 AS bigint) AND COALESCE(del_flag, '0') = '0'",
        &[util::opt(tenant), util::opt(issue_id)],
    ).await?.unwrap_or_else(|| "0".to_string());
    if existing != "0" {
        return Ok(false);
    }
    let wh_id = head.get("warehouse_id").and_then(Value::as_i64).unwrap_or(0);
    for line in lines {
        let line_id = line.get("line_id").and_then(Value::as_i64).unwrap_or(0);
        let material_id = line.get("material_id").and_then(Value::as_i64).unwrap_or(0);
        let loc_id = line.get("location_id").and_then(Value::as_i64).unwrap_or(0);
        let batch_id = line.get("batch_id").and_then(Value::as_i64);
        let batch_code = clean(line.get("batch_code").and_then(Value::as_str));
        let need_qty = dec_micro(line.get("quantity_issue")).unwrap_or(0);
        if need_qty <= 0 || loc_id <= 0 || wh_id <= 0 {
            return Err(util::bad(loc, "wm.pda_sales_plan_changed"));
        }
        let stocks = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT s.stock_id, s.material_id, s.material_code, s.material_name, s.material_spec, s.base_uom_id, s.base_uom_name, s.batch_id, s.batch_code, s.warehouse_id, s.warehouse_code, s.warehouse_name, s.area_id, s.area_code, s.area_name, s.location_id, s.location_code, s.location_name, s.stock_quantity::text AS stock_quantity, COALESCE(s.reserved_quantity, 0)::text AS reserved_quantity, COALESCE(s.unit_cost, 0)::text AS unit_cost, COALESCE(s.total_cost, 0)::text AS total_cost, COALESCE(s.version, 0) AS version FROM wm_material_stock s WHERE s.tenant_id = $1 AND s.material_id = CAST($2 AS bigint) AND s.warehouse_id = CAST($3 AS bigint) AND s.location_id = CAST($4 AS bigint) AND s.del_flag = '0' AND COALESCE(s.frozen_flag, 0) = 0 AND s.sn_id IS NULL AND COALESCE(s.reserved_quantity, 0) >= 0 AND s.stock_quantity - COALESCE(s.reserved_quantity, 0) > 0 AND (s.expire_date IS NULL OR s.expire_date >= CURRENT_DATE) AND (CAST($5 AS bigint) IS NULL OR s.batch_id = CAST($5 AS bigint)) AND (CAST($6 AS text) IS NULL OR COALESCE(s.batch_code, '') = $6) ORDER BY s.expire_date IS NULL ASC, s.expire_date ASC, s.recpt_date ASC, s.stock_id ASC LIMIT 200 FOR UPDATE) t",
            &[util::opt(tenant), util::opt(material_id), util::opt(wh_id), util::opt(loc_id), batch_id.map(|v| v.to_string()), batch_code.clone()],
        ).await?;
        let mut remaining = need_qty;
        for stock in &stocks {
            if remaining <= 0 {
                break;
            }
            let stock_qty = dec_micro(stock.get("stock_quantity")).unwrap_or(0);
            let reserved = dec_micro(stock.get("reserved_quantity")).unwrap_or(0);
            let avail = (stock_qty - reserved).max(0);
            if avail <= 0 {
                continue;
            }
            let take = avail.min(remaining);
            let before_total = dec_micro(stock.get("total_cost")).unwrap_or(0);
            let amount = if stock_qty > 0 { (before_total * take + stock_qty / 2) / stock_qty } else { 0 };
            let after_qty = stock_qty - take;
            let after_total = (before_total - amount).max(0);
            let new_unit = if after_qty > 0 { (after_total * 1_000_000 + after_qty / 2) / after_qty } else { 0 };
            let stock_id = stock.get("stock_id").and_then(Value::as_i64).unwrap_or(0);
            let version = stock.get("version").and_then(Value::as_i64).unwrap_or(0);
            let updated = util::exec(
                conn,
                "UPDATE wm_material_stock SET stock_quantity = stock_quantity - CAST($2 AS numeric), total_cost = CAST($3 AS numeric), unit_cost = CAST($4 AS numeric), version = COALESCE(version, 0) + 1, update_time = now() WHERE stock_id = CAST($1 AS bigint) AND del_flag = '0' AND COALESCE(frozen_flag, 0) = 0 AND stock_quantity - COALESCE(reserved_quantity, 0) >= CAST($2 AS numeric) AND COALESCE(version, 0) = CAST($5 AS integer)",
                &[util::opt(stock_id), Some(qty_text(take)), Some(qty_text(after_total)), Some(qty_text(new_unit)), util::opt(version)],
            ).await?;
            if updated != 1 {
                return Err(util::bad(loc, "wm.pda_stock_shortage"));
            }
            let tx_id = util::next_id(conn, "wm_material_stock_tx", "tx_id").await?;
            let tx_type = "SALES_OUT";
            let unit_cost = if take > 0 { (amount * 1_000_000 + take / 2) / take } else { 0 };
            let area_v = json!({"area_id": stock.get("area_id"), "area_code": stock.get("area_code"), "area_name": stock.get("area_name")});
            let loc_v = json!({"location_id": stock.get("location_id"), "location_code": stock.get("location_code"), "location_name": stock.get("location_name")});
            insert_move_tx(
                conn, tenant, user_id, tx_id, tx_type, -1, "WM_SALES_ISSUE", issue_id, issue_code, line_id, stock_id,
                stock, stock.get("batch_id").and_then(Value::as_i64), stock.get("batch_code").and_then(Value::as_str),
                wh_id, stock.get("warehouse_code").and_then(Value::as_str), stock.get("warehouse_name").and_then(Value::as_str),
                &area_v, &loc_v, &qty_text(take), &qty_text(stock_qty), &qty_text(after_qty),
                &qty_text(unit_cost), &qty_text(amount), None, "PDA销售出库",
            ).await?;
            remaining -= take;
        }
        if remaining > 0 {
            return Err(util::bad(loc, "wm.pda_stock_shortage"));
        }
    }
    Ok(true)
}

pub async fn pda_sales_issue_complete(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<PdaQuery>,
    Path(issue_id): Path<i64>,
    body: Bytes,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let idem_key = header_text(&headers, "x-idempotent-key");
    if idem_key.is_empty() {
        return Err(util::bad(loc, "bill.required"));
    }
    let bo = parse_body(&body);
    let command_id = field_txt(&bo, "command_id").unwrap_or_default();
    let protocol = field_txt(&bo, "protocol_version").unwrap_or_default();
    let plan_hash_in = field_txt(&bo, "plan_hash").unwrap_or_default();
    if command_id.is_empty() || command_id.len() > 36 || protocol != "1" || plan_hash_in.is_empty() {
        return Err(util::bad(loc, "bill.required"));
    }
    let request_json = format!("COMPLETE|{}|{}|{}|{}|{}|{}", auth.tenant_id, auth.user_id, issue_id, command_id, protocol, plan_hash_in);
    let intent_hash = sha_text(&request_json);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let (head, lines, _, current_hash) = sales_load(conn, &auth.tenant_id, issue_id, true, loc).await?;
    if plan_hash_in != current_hash {
        return Err(util::bad(loc, "wm.pda_sales_plan_changed"));
    }
    if let Some(existing) = sales_find_command(conn, &auth.tenant_id, auth.user_id, &command_id, true).await? {
        let same = existing.get("intent_hash").and_then(Value::as_str) == Some(intent_hash.as_str())
            && existing.get("action").and_then(Value::as_str) == Some("COMPLETE")
            && existing.get("issue_id").and_then(Value::as_i64) == Some(issue_id);
        if !same || existing.get("state").and_then(Value::as_str) != Some("COMPLETED") {
            return Err(util::bad(loc, "wm.pda_sales_command_conflict"));
        }
        let mut saved: Value = existing.get("result_json").and_then(Value::as_str).and_then(|s| serde_json::from_str(s).ok()).unwrap_or(Value::Null);
        if let Some(o) = saved.as_object_mut() {
            o.insert("replayed".to_string(), json!(true));
        }
        tx.rollback().await?;
        return ok_response(saved);
    }
    let status = head.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    if status == "COMPLETED" {
        let res = sales_reject(issue_id, "COMPLETE", &command_id, None, &plan_hash_in, "ALREADY_COMPLETED", t(loc, "wm.pda_sales_already_completed"));
        tx.rollback().await?;
        return ok_response(res);
    }
    if status != "CONFIRMED" {
        let res = sales_reject(issue_id, "COMPLETE", &command_id, None, &plan_hash_in, "NOT_CONFIRMED", t(loc, "wm.pda_sales_not_confirmed"));
        tx.rollback().await?;
        return ok_response(res);
    }
    let checked = sales_checked_map(conn, &auth.tenant_id, issue_id).await?;
    let mut total = 0i128;
    for l in &lines {
        let lid = l.get("line_id").and_then(Value::as_i64).unwrap_or(0);
        let plan_qty = dec_micro(l.get("quantity_issue")).unwrap_or(0);
        let done = checked.get(&lid).copied().unwrap_or(0);
        if done != plan_qty {
            let res = sales_reject(issue_id, "COMPLETE", &command_id, None, &plan_hash_in, "CHECK_INCOMPLETE", t(loc, "wm.pda_sales_incomplete"));
            tx.rollback().await?;
            return ok_response(res);
        }
        total += plan_qty;
    }
    match sales_post_out(conn, &auth.tenant_id, auth.user_id, &head, &lines, loc).await {
        Ok(_) => {}
        Err(err) => {
            tx.rollback().await?;
            return ok_response(sales_reject(issue_id, "COMPLETE", &command_id, None, &plan_hash_in, "STOCK_SHORTAGE", &error_message(&err.0)));
        }
    }
    util::exec(
        conn,
        "UPDATE wm_sales_issue SET status = 'COMPLETED', update_by = CAST($3 AS bigint), update_time = now() WHERE issue_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(issue_id), util::opt(&auth.tenant_id), util::opt(auth.user_id)],
    ).await?;
    let evidence = json!({"issueId": issue_id, "planHash": plan_hash_in, "checkedTotal": qty_text(total)});
    let placeholder = sales_command_result(0, "COMPLETE", &command_id, issue_id, None, &plan_hash_in, &qty_text(total), "COMPLETED", "FINISHED");
    let receipt_id = sales_insert_command(
        conn, &auth.tenant_id, auth.user_id, &command_id, "COMPLETE", issue_id, None, &plan_hash_in,
        &request_json, &intent_hash, None, &evidence, &placeholder, "COMPLETED", Some(1),
    ).await?;
    let mut result = sales_command_result(receipt_id, "COMPLETE", &command_id, issue_id, None, &plan_hash_in, &qty_text(total), "COMPLETED", "FINISHED");
    util::exec(
        conn,
        "UPDATE wm_pda_sales_issue_command SET result_json = $3, result_hash = $4 WHERE receipt_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(receipt_id), util::opt(&auth.tenant_id), Some(result.to_string()), Some(sha_text(&result.to_string()))],
    ).await?;
    result["replayed"] = json!(false);
    tx.commit().await?;
    ok_response(result)
}
