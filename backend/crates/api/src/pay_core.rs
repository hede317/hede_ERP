//! Day 48：支付模块动作层（pay_core）。
//! 覆盖支付链接、支付/退款回调、查询、退款，以及支付订单与发票的 CRUD/导出。

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use serde_json::{json, Value};
use sqlx::PgConnection;

use hede_ERP_common::{ApiEnvelope, AppError};

use crate::error::{ApiError, ApiResult};
use crate::erp::util;
use crate::rbac::AuthContext;
use crate::routes::AppState;

fn okv(value: Value) -> ApiResult<Value> {
    Ok(axum::Json(ApiEnvelope::ok(value)))
}

fn bad(msg: impl Into<String>) -> ApiResult<Value> {
    Err(ApiError::from(AppError::BadRequest(msg.into())))
}

fn not_found(msg: impl Into<String>) -> ApiResult<Value> {
    Err(ApiError::from(AppError::NotFound(msg.into())))
}

fn parse_query(q: &str) -> HashMap<String, String> {
    let mut m = HashMap::new();
    for pair in q.split('&').filter(|s| !s.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        m.insert(url_decode(k), url_decode(v));
    }
    m
}

fn url_decode(s: &str) -> String {
    let b = s.replace('+', " ");
    let bytes = b.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(byte) = u8::from_str_radix(hex, 16) {
                    out.push(byte);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn body_str(body: &Value, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(v) = body.get(*k) {
            if let Some(s) = v.as_str() {
                return Some(s.to_string());
            }
            if !v.is_null() {
                return Some(v.to_string());
            }
        }
    }
    None
}

fn body_i64(body: &Value, keys: &[&str]) -> Option<i64> {
    for k in keys {
        if let Some(v) = body.get(*k) {
            if let Some(n) = v.as_i64() {
                return Some(n);
            }
            if let Some(s) = v.as_str() {
                if let Ok(n) = s.trim().parse::<i64>() {
                    return Some(n);
                }
            }
        }
    }
    None
}

fn body_money(body: &Value, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(v) = body.get(*k) {
            if let Some(n) = v.as_f64() {
                return Some(format!("{:.2}", n));
            }
            if let Some(s) = v.as_str() {
                if s.trim().parse::<f64>().is_ok() {
                    return Some(s.trim().to_string());
                }
            }
        }
    }
    None
}

fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

const ORDER_COLS: &str = "order_id AS \"orderId\", order_number AS \"orderNumber\", third_number AS \"thirdNumber\", \
    order_status AS \"orderStatus\", biz_type AS \"bizType\", biz_id AS \"bizId\", client_id AS \"clientId\", \
    total_amount AS \"totalAmount\", actual_amount AS \"actualAmount\", order_content AS \"orderContent\", \
    order_message AS \"orderMessage\", pay_type AS \"payType\", pay_time AS \"payTime\", pay_by AS \"payBy\", \
    create_time AS \"createTime\", update_time AS \"updateTime\", remark";

const INVOICE_COLS: &str = "invoice_id AS \"invoiceId\", order_number AS \"orderNumber\", invoice_type AS \"invoiceType\", \
    invoice_header AS \"invoiceHeader\", invoice_number AS \"invoiceNumber\", invoice_phone AS \"invoicePhone\", \
    invoice_email AS \"invoiceEmail\", invoice_remark AS \"invoiceRemark\", create_time AS \"createTime\", \
    update_time AS \"updateTime\", remark";

async fn get_order(conn: &mut PgConnection, auth: &AuthContext, order_id: i64) -> Result<Value, ApiError> {
    util::one(
        conn,
        &format!(
            "SELECT row_to_json(x)::text FROM (SELECT {ORDER_COLS} FROM pay_order \
             WHERE order_id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' LIMIT 1) x"
        ),
        &[Some(order_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?
    .ok_or_else(|| ApiError::from(AppError::NotFound("支付订单不存在".into())))
}

async fn get_order_by_number(conn: &mut PgConnection, auth: &AuthContext, order_number: &str) -> Result<Value, ApiError> {
    util::one(
        conn,
        &format!(
            "SELECT row_to_json(x)::text FROM (SELECT {ORDER_COLS} FROM pay_order \
             WHERE order_number = $1 AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' LIMIT 1) x"
        ),
        &[Some(order_number.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?
    .ok_or_else(|| ApiError::from(AppError::NotFound("支付订单不存在".into())))
}

async fn get_invoice(conn: &mut PgConnection, auth: &AuthContext, invoice_id: i64) -> Result<Value, ApiError> {
    util::one(
        conn,
        &format!(
            "SELECT row_to_json(x)::text FROM (SELECT {INVOICE_COLS} FROM pay_invoice \
             WHERE invoice_id = CAST($1 AS bigint) AND tenant_id = $2 LIMIT 1) x"
        ),
        &[Some(invoice_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?
    .ok_or_else(|| ApiError::from(AppError::NotFound("发票不存在".into())))
}

async fn channel_url(channel: &str, order_number: &str) -> String {
    let ch = channel.to_lowercase();
    match ch.as_str() {
        "alipay" | "ali" => format!(
            "https://openapi.alipay.com/gateway.do?out_trade_no={}&method=alipay.trade.page.pay&charset=utf-8",
            order_number
        ),
        "wechat" | "wx" | "wxpay" => format!(
            "weixin://wxpay/bizpayurl?pr={}",
            order_number
        ),
        _ => format!(
            "https://pay.example.com/{}/pay?out_trade_no={}",
            ch, order_number
        ),
    }
}

// ---------------- 订单动作 ----------------

async fn pay_url(conn: &mut PgConnection, auth: &AuthContext, channel: &str, order_number: &str) -> ApiResult<Value> {
    let order = get_order_by_number(conn, auth, order_number).await?;
    let status = order.get("orderStatus").and_then(|v| v.as_str()).unwrap_or("");
    if status == "已退款" {
        return bad("该订单已退款，无法发起支付");
    }
    if order.get("payType").and_then(|v| v.as_str()).unwrap_or("").is_empty() {
        util::exec(
            conn,
            "UPDATE pay_order SET pay_type = $1, update_time = NOW() WHERE order_number = $2 AND tenant_id = $3",
            &[Some(channel.to_string()), Some(order_number.to_string()), Some(auth.tenant_id.clone())],
        )
        .await?;
    }
    okv(json!(channel_url(channel, order_number).await))
}

async fn pay_query(conn: &mut PgConnection, auth: &AuthContext, order_number: &str) -> ApiResult<Value> {
    let order = get_order_by_number(conn, auth, order_number).await?;
    okv(order)
}

async fn pay_refund(conn: &mut PgConnection, auth: &AuthContext, order_number: &str) -> ApiResult<Value> {
    let order = get_order_by_number(conn, auth, order_number).await?;
    let channel = order.get("payType").and_then(|v| v.as_str()).unwrap_or("");
    if channel.is_empty() {
        return bad("该订单尚未支付，无法退款");
    }
    let status = order.get("orderStatus").and_then(|v| v.as_str()).unwrap_or("");
    if status == "已退款" {
        return bad("该订单已退款，请勿重复操作");
    }
    if status != "已支付" {
        return bad(format!("订单状态为「{}」，仅已支付订单支持退款", status));
    }
    util::exec(
        conn,
        "UPDATE pay_order SET order_status = '已退款', update_time = NOW() WHERE order_number = $1 AND tenant_id = $2",
        &[Some(order_number.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(get_order_by_number(conn, auth, order_number).await?)
}

async fn notify_apply(conn: &mut PgConnection, channel: &str, order_number: &str, kind: &str) -> Result<bool, ApiError> {
    let exists = util::scalar(
        conn,
        "SELECT order_id::text FROM pay_order WHERE order_number = $1 LIMIT 1",
        &[Some(order_number.to_string())],
    )
    .await?;
    if exists.is_none() {
        return Ok(false);
    }
    if kind == "refund" {
        util::exec(
            conn,
            "UPDATE pay_order SET order_status = '已退款', pay_type = COALESCE(NULLIF(pay_type,''), $1), update_time = NOW() \
             WHERE order_number = $2",
            &[Some(channel.to_string()), Some(order_number.to_string())],
        )
        .await?;
    } else {
        util::exec(
            conn,
            "UPDATE pay_order SET order_status = '已支付', pay_type = COALESCE(NULLIF(pay_type,''), $1), pay_time = COALESCE(pay_time, NOW()), \
             actual_amount = COALESCE(actual_amount, total_amount), update_time = NOW() WHERE order_number = $2",
            &[Some(channel.to_string()), Some(order_number.to_string())],
        )
        .await?;
    }
    Ok(true)
}

/// 支付通道回调（无需登录）：GET /api/v1/pay/{channel}/notify?orderNumber=...&type=pay|refund
pub async fn notify_public(
    State(state): State<AppState>,
    Path(channel): Path<String>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<String, ApiError> {
    let order_number = q.get("orderNumber").or_else(|| q.get("order_number")).cloned().unwrap_or_default();
    if order_number.is_empty() {
        return Ok("fail".to_string());
    }
    let kind = q.get("type").cloned().unwrap_or_else(|| "pay".to_string());
    let mut conn = state.pool.acquire().await.map_err(ApiError::from)?;
    match notify_apply(&mut *conn, &channel, &order_number, &kind).await {
        Ok(true) => Ok("success".to_string()),
        Ok(false) => Ok("fail".to_string()),
        Err(e) => Err(e),
    }
}

async fn order_list(conn: &mut PgConnection, auth: &AuthContext, q: &HashMap<String, String>) -> ApiResult<Value> {
    let keyword = q.get("keyword").or_else(|| q.get("orderNumber")).cloned().unwrap_or_default();
    let status = q.get("orderStatus").cloned().unwrap_or_default();
    let pay_type = q.get("payType").cloned().unwrap_or_default();
    let rows = util::rows(
        conn,
        &format!(
            "SELECT row_to_json(x)::text FROM (SELECT {ORDER_COLS} FROM pay_order \
             WHERE tenant_id = $1 AND COALESCE(del_flag,'0') = '0' AND ($2 = '' OR order_number ILIKE '%'||$2||'%' OR order_content ILIKE '%'||$2||'%') \
             AND ($3 = '' OR order_status = $3) AND ($4 = '' OR pay_type = $4) ORDER BY order_id DESC LIMIT 500) x"
        ),
        &[
            Some(auth.tenant_id.clone()),
            Some(keyword),
            Some(status),
            Some(pay_type),
        ],
    )
    .await?;
    okv(json!({ "rows": rows, "total": rows.len() }))
}

async fn order_create(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let order_number = body_str(body, &["orderNumber", "order_number"])
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("PO{:x}{:x}", now_millis(), auth.user_id));
    let total = body_money(body, &["totalAmount", "total_amount"]).unwrap_or_else(|| "0.00".to_string());
    let actual = body_money(body, &["actualAmount", "actual_amount"]).unwrap_or_else(|| total.clone());
    let content = body_str(body, &["orderContent", "order_content"]).unwrap_or_default();
    let message = body_str(body, &["orderMessage", "order_message"]);
    let pay_type = body_str(body, &["payType", "pay_type"]).unwrap_or_default();
    let status = body_str(body, &["orderStatus", "order_status"]).unwrap_or_else(|| "待支付".to_string());
    let biz_type = body_str(body, &["bizType", "biz_type"]);
    let biz_id = body_i64(body, &["bizId", "biz_id"]);
    let client_id = body_i64(body, &["clientId", "client_id"]);
    let remark = body_str(body, &["remark"]);
    let id = util::scalar(
        conn,
        "INSERT INTO pay_order (order_id, order_number, order_status, biz_type, biz_id, client_id, total_amount, actual_amount, \
         order_content, order_message, pay_type, tenant_id, create_by, create_time, update_by, update_time, remark, del_flag) \
         VALUES ((SELECT COALESCE(MAX(order_id), 0) + 1 FROM pay_order), $1, $2, $3, CAST($4 AS bigint), CAST($5 AS bigint), CAST($6 AS numeric), CAST($7 AS numeric), $8, $9, NULLIF($10,''), \
         $11, CAST($12 AS bigint), NOW(), CAST($12 AS bigint), NOW(), $13, '0') RETURNING order_id::text",
        &[
            Some(order_number.clone()),
            Some(status),
            biz_type,
            biz_id.map(|v| v.to_string()),
            client_id.map(|v| v.to_string()),
            Some(total),
            Some(actual),
            Some(content),
            message,
            Some(pay_type),
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
            remark,
        ],
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(0);
    okv(get_order(conn, auth, id).await?)
}

async fn order_update(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let order_id = body_i64(body, &["orderId", "order_id"]).ok_or_else(|| ApiError::from(AppError::BadRequest("orderId不能为空".into())))?;
    let cur = get_order(conn, auth, order_id).await?;
    let status = body_str(body, &["orderStatus", "order_status"])
        .unwrap_or_else(|| cur.get("orderStatus").and_then(|v| v.as_str()).unwrap_or("待支付").to_string());
    let total = body_money(body, &["totalAmount", "total_amount"])
        .unwrap_or_else(|| cur.get("totalAmount").map(|v| v.to_string()).unwrap_or_else(|| "0".to_string()));
    let actual = body_money(body, &["actualAmount", "actual_amount"])
        .unwrap_or_else(|| cur.get("actualAmount").map(|v| v.to_string()).unwrap_or_else(|| total.clone()));
    let content = body_str(body, &["orderContent", "order_content"])
        .or_else(|| cur.get("orderContent").and_then(|v| v.as_str()).map(|s| s.to_string()));
    let message = body_str(body, &["orderMessage", "order_message"])
        .or_else(|| cur.get("orderMessage").and_then(|v| v.as_str()).map(|s| s.to_string()));
    let pay_type = body_str(body, &["payType", "pay_type"])
        .unwrap_or_else(|| cur.get("payType").and_then(|v| v.as_str()).unwrap_or("").to_string());
    let remark = body_str(body, &["remark"])
        .or_else(|| cur.get("remark").and_then(|v| v.as_str()).map(|s| s.to_string()));
    util::exec(
        conn,
        "UPDATE pay_order SET order_status = $1, total_amount = CAST($2 AS numeric), actual_amount = CAST($3 AS numeric), \
         order_content = $4, order_message = $5, pay_type = NULLIF($6,''), remark = $7, update_by = CAST($8 AS bigint), \
         update_time = NOW() WHERE order_id = CAST($9 AS bigint) AND tenant_id = $10",
        &[
            Some(status),
            Some(total),
            Some(actual),
            content,
            message,
            Some(pay_type),
            remark,
            Some(auth.user_id.to_string()),
            Some(order_id.to_string()),
            Some(auth.tenant_id.clone()),
        ],
    )
    .await?;
    okv(get_order(conn, auth, order_id).await?)
}

async fn order_delete(conn: &mut PgConnection, auth: &AuthContext, raw_id: &str) -> ApiResult<Value> {
    let raw_id = url_decode(raw_id);
    let mut affected = 0u64;
    for id in raw_id.split(',').filter_map(|s| s.trim().parse::<i64>().ok()) {
        affected += util::exec(
            conn,
            "UPDATE pay_order SET del_flag = '1', update_time = NOW() WHERE order_id = CAST($1 AS bigint) AND tenant_id = $2",
            &[Some(id.to_string()), Some(auth.tenant_id.clone())],
        )
        .await?;
    }
    okv(json!({ "affected": affected, "deleted": true }))
}

async fn order_delete_by_number(conn: &mut PgConnection, auth: &AuthContext, order_number: &str) -> ApiResult<Value> {
    let order_number = url_decode(order_number);
    let affected = util::exec(
        conn,
        "UPDATE pay_order SET del_flag = '1', update_time = NOW() WHERE order_number = $1 AND tenant_id = $2",
        &[Some(order_number.clone()), Some(auth.tenant_id.clone())],
    )
    .await?;
    if affected == 0 {
        return not_found("支付订单不存在");
    }
    okv(json!({ "orderNumber": order_number, "affected": affected, "deleted": true }))
}

async fn order_export(conn: &mut PgConnection, auth: &AuthContext, q: &HashMap<String, String>) -> ApiResult<Value> {
    let r = order_list(conn, auth, q).await?;
    let rows = r.0.data.as_ref().and_then(|d| d.get("rows")).cloned().unwrap_or(json!([]));
    let count = rows.as_array().map(|a| a.len()).unwrap_or(0);
    okv(json!({ "rows": rows, "total": count, "exported": true }))
}

// ---------------- 发票 ----------------

async fn invoice_list(conn: &mut PgConnection, auth: &AuthContext, q: &HashMap<String, String>) -> ApiResult<Value> {
    let keyword = q.get("keyword").or_else(|| q.get("invoiceHeader")).cloned().unwrap_or_default();
    let order_number = q.get("orderNumber").cloned().unwrap_or_default();
    let rows = util::rows(
        conn,
        &format!(
            "SELECT row_to_json(x)::text FROM (SELECT {INVOICE_COLS} FROM pay_invoice \
             WHERE tenant_id = $1 AND ($2 = '' OR invoice_header ILIKE '%'||$2||'%' OR invoice_number ILIKE '%'||$2||'%' OR order_number ILIKE '%'||$2||'%') \
             AND ($3 = '' OR order_number = $3) ORDER BY invoice_id DESC LIMIT 500) x"
        ),
        &[Some(auth.tenant_id.clone()), Some(keyword), Some(order_number)],
    )
    .await?;
    okv(json!({ "rows": rows, "total": rows.len() }))
}

async fn invoice_create(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let id = util::next_id(conn, "pay_invoice", "invoice_id").await?;
    let order_number = body_str(body, &["orderNumber", "order_number"]);
    let invoice_type = body_str(body, &["invoiceType", "invoice_type"]);
    let header = body_str(body, &["invoiceHeader", "invoice_header"]).unwrap_or_default();
    let number = body_str(body, &["invoiceNumber", "invoice_number"]);
    let phone = body_str(body, &["invoicePhone", "invoice_phone"]);
    let email = body_str(body, &["invoiceEmail", "invoice_email"]);
    let remark = body_str(body, &["invoiceRemark", "invoice_remark", "remark"]);
    util::exec(
        conn,
        "INSERT INTO pay_invoice (invoice_id, order_number, invoice_type, invoice_header, invoice_number, invoice_phone, \
         invoice_email, invoice_remark, tenant_id, create_by, create_time, update_by, update_time) \
         VALUES (CAST($1 AS bigint), $2, $3, $4, $5, $6, $7, $8, $9, CAST($10 AS bigint), NOW(), CAST($10 AS bigint), NOW())",
        &[
            Some(id.to_string()),
            order_number,
            invoice_type,
            Some(header),
            number,
            phone,
            email,
            remark,
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
        ],
    )
    .await?;
    okv(get_invoice(conn, auth, id).await?)
}

async fn invoice_update(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let id = body_i64(body, &["invoiceId", "invoice_id"]).ok_or_else(|| ApiError::from(AppError::BadRequest("invoiceId不能为空".into())))?;
    let cur = get_invoice(conn, auth, id).await?;
    let order_number = body_str(body, &["orderNumber", "order_number"])
        .or_else(|| cur.get("orderNumber").and_then(|v| v.as_str()).map(|s| s.to_string()));
    let invoice_type = body_str(body, &["invoiceType", "invoice_type"])
        .or_else(|| cur.get("invoiceType").and_then(|v| v.as_str()).map(|s| s.to_string()));
    let header = body_str(body, &["invoiceHeader", "invoice_header"])
        .unwrap_or_else(|| cur.get("invoiceHeader").and_then(|v| v.as_str()).unwrap_or("").to_string());
    let number = body_str(body, &["invoiceNumber", "invoice_number"])
        .or_else(|| cur.get("invoiceNumber").and_then(|v| v.as_str()).map(|s| s.to_string()));
    let phone = body_str(body, &["invoicePhone", "invoice_phone"])
        .or_else(|| cur.get("invoicePhone").and_then(|v| v.as_str()).map(|s| s.to_string()));
    let email = body_str(body, &["invoiceEmail", "invoice_email"])
        .or_else(|| cur.get("invoiceEmail").and_then(|v| v.as_str()).map(|s| s.to_string()));
    let remark = body_str(body, &["invoiceRemark", "invoice_remark", "remark"])
        .or_else(|| cur.get("invoiceRemark").and_then(|v| v.as_str()).map(|s| s.to_string()));
    util::exec(
        conn,
        "UPDATE pay_invoice SET order_number = $1, invoice_type = $2, invoice_header = $3, invoice_number = $4, \
         invoice_phone = $5, invoice_email = $6, invoice_remark = $7, update_by = CAST($8 AS bigint), update_time = NOW() \
         WHERE invoice_id = CAST($9 AS bigint) AND tenant_id = $10",
        &[
            order_number,
            invoice_type,
            Some(header),
            number,
            phone,
            email,
            remark,
            Some(auth.user_id.to_string()),
            Some(id.to_string()),
            Some(auth.tenant_id.clone()),
        ],
    )
    .await?;
    okv(get_invoice(conn, auth, id).await?)
}

async fn invoice_delete(conn: &mut PgConnection, auth: &AuthContext, raw_id: &str) -> ApiResult<Value> {
    let raw_id = url_decode(raw_id);
    let mut affected = 0u64;
    for id in raw_id.split(',').filter_map(|s| s.trim().parse::<i64>().ok()) {
        affected += util::exec(
            conn,
            "DELETE FROM pay_invoice WHERE invoice_id = CAST($1 AS bigint) AND tenant_id = $2",
            &[Some(id.to_string()), Some(auth.tenant_id.clone())],
        )
        .await?;
    }
    okv(json!({ "affected": affected, "deleted": true }))
}

async fn invoice_export(conn: &mut PgConnection, auth: &AuthContext, q: &HashMap<String, String>) -> ApiResult<Value> {
    let r = invoice_list(conn, auth, q).await?;
    let rows = r.0.data.as_ref().and_then(|d| d.get("rows")).cloned().unwrap_or(json!([]));
    let count = rows.as_array().map(|a| a.len()).unwrap_or(0);
    okv(json!({ "rows": rows, "total": count, "exported": true }))
}

async fn dispatch(
    conn: &mut PgConnection,
    auth: &AuthContext,
    method: &str,
    rel: &str,
    q: &HashMap<String, String>,
    body: &Value,
) -> ApiResult<Value> {
    let segs: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();
    match (method, segs.as_slice()) {
        // 支付动作：/{channel}/url/{orderNumber}、/query/{orderNumber}、/refund/{orderNumber}
        ("GET", [channel, "url", order_number]) => pay_url(conn, auth, channel, &url_decode(order_number)).await,
        ("POST", ["query", order_number]) => pay_query(conn, auth, &url_decode(order_number)).await,
        ("POST", ["refund", order_number]) => pay_refund(conn, auth, &url_decode(order_number)).await,
        // 订单
        ("GET", ["order", "list"]) => order_list(conn, auth, q).await,
        ("POST", ["order", "export"]) => order_export(conn, auth, q).await,
        ("GET", ["order", id]) if id.parse::<i64>().is_ok() => okv(get_order(conn, auth, id.parse::<i64>().unwrap_or(0)).await?),
        ("POST", ["order"]) => order_create(conn, auth, body).await,
        ("PUT", ["order"]) => order_update(conn, auth, body).await,
        ("DELETE", ["order", id]) => order_delete(conn, auth, id).await,
        ("DELETE", ["order", "orderNumber", num]) => order_delete_by_number(conn, auth, num).await,
        // 发票
        ("GET", ["invoice", "list"]) => invoice_list(conn, auth, q).await,
        ("POST", ["invoice", "export"]) => invoice_export(conn, auth, q).await,
        ("GET", ["invoice", id]) if id.parse::<i64>().is_ok() => okv(get_invoice(conn, auth, id.parse::<i64>().unwrap_or(0)).await?),
        ("POST", ["invoice"]) => invoice_create(conn, auth, body).await,
        ("PUT", ["invoice"]) => invoice_update(conn, auth, body).await,
        ("DELETE", ["invoice", id]) => invoice_delete(conn, auth, id).await,
        _ => okv(Value::Null),
    }
}

pub async fn maybe(
    state: &AppState,
    auth: &AuthContext,
    method: &str,
    path: &str,
    query: &str,
    body: &Value,
) -> Option<ApiResult<Value>> {
    let rel = path.strip_prefix("/api/v1/pay/")?;
    let segs: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();
    let handled = match segs.as_slice() {
        ["order", "list"] | ["order", "export"] | ["invoice", "list"] | ["invoice", "export"] => true,
        ["order", id] => id.parse::<i64>().is_ok() || id.split(',').all(|s| s.parse::<i64>().is_ok()),
        ["order", "orderNumber", _] => true,
        ["invoice", id] => id.parse::<i64>().is_ok() || id.split(',').all(|s| s.parse::<i64>().is_ok()),
        ["order"] | ["invoice"] => true,
        ["query", _] | ["refund", _] => true,
        [_, "url", _] => true,
        _ => false,
    };
    if !handled {
        return None;
    }
    let q = parse_query(query);
    let mut conn = match state.pool.acquire().await {
        Ok(c) => c,
        Err(e) => return Some(Err(ApiError::from(e))),
    };
    Some(dispatch(&mut *conn, auth, method, rel, &q, body).await)
}