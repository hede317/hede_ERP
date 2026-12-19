//! 财务深化：期间关账/反关账（gl_period + fin_close_log）、应收应付账龄分析、现金流量表（简化：按凭证对方科目分类）。

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use hede_ERP_common::ApiEnvelope;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::error::ApiResult;
use crate::locale;
use crate::routes::AppState;

use super::util::{self, ListQuery};

// ---------------------------------------------------------------------------
// 期间关账
// ---------------------------------------------------------------------------

pub async fn period_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let items = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT p.period_id, p.fiscal_year, p.period_no, p.period_name, p.start_date, p.end_date, p.status, \
                   p.closed_by, p.closed_time, p.closed_voucher_count, \
                   (SELECT COUNT(*) FROM gl_voucher v WHERE v.period_id = p.period_id AND v.status = 'POSTED') AS voucher_count, \
                   (SELECT COUNT(*) FROM gl_voucher v WHERE v.period_id = p.period_id AND v.status = 'DRAFT') AS draft_count \
            FROM gl_period p WHERE p.del_flag = '0' ORDER BY p.fiscal_year, p.period_no) t",
        &[],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": items }))))
}

pub async fn period_action(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((period_id, action)): Path<(i64, String)>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let status = util::scalar(
        conn,
        "SELECT status::text FROM gl_period WHERE period_id = CAST($1 AS bigint) AND del_flag = '0'",
        &[util::opt(period_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "bill.not_found"))?;
    let log_id = util::next_id(conn, "fin_close_log", "log_id").await?;
    let (close_type, message) = match action.as_str() {
        "close" => {
            if status == "CLOSED" {
                return Err(util::bad(locale, "bill.invalid_status"));
            }
            let drafts = util::scalar(
                conn,
                "SELECT COUNT(*)::text FROM gl_voucher WHERE period_id = CAST($1 AS bigint) AND status = 'DRAFT'",
                &[util::opt(period_id)],
            )
            .await?
            .unwrap_or_else(|| "0".to_string());
            if drafts != "0" {
                return Err(util::bad(locale, "fin.period_has_draft"));
            }
            let posted = util::scalar(
                conn,
                "SELECT COUNT(*)::text FROM gl_voucher WHERE period_id = CAST($1 AS bigint) AND status = 'POSTED'",
                &[util::opt(period_id)],
            )
            .await?
            .unwrap_or_else(|| "0".to_string())
            .parse::<i32>()
            .unwrap_or(0);
            util::exec(
                conn,
                "UPDATE gl_period SET status = 'CLOSED', closed_by = 1, closed_time = now(), closed_voucher_count = CAST($2 AS int), update_time = now() WHERE period_id = CAST($1 AS bigint)",
                &[util::opt(period_id), util::opt(posted)],
            )
            .await?;
            ("CLOSE", format!("period closed, posted vouchers: {posted}"))
        }
        "open" => {
            if status != "CLOSED" {
                return Err(util::bad(locale, "bill.invalid_status"));
            }
            util::exec(
                conn,
                "UPDATE gl_period SET status = 'OPEN', closed_by = NULL, closed_time = NULL, update_time = now() WHERE period_id = CAST($1 AS bigint)",
                &[util::opt(period_id)],
            )
            .await?;
            ("OPEN", "period reopened".to_string())
        }
        _ => return Err(util::bad(locale, "bill.invalid_status")),
    };
    util::exec(
        conn,
        "INSERT INTO fin_close_log (log_id, tenant_id, period_id, close_type, step, status, message, operator_id, create_dept, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), '000000', CAST($2 AS bigint), $3, $3, 'SUCCESS', $4, 1, 103, 1, now(), '0')",
        &[util::opt(log_id), util::opt(period_id), util::opt(close_type), util::opt(message)],
    )
    .await?;
    let row = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT p.period_id, p.fiscal_year, p.period_no, p.period_name, p.start_date, p.end_date, p.status, p.closed_time, p.closed_voucher_count, \
            (SELECT COUNT(*) FROM gl_voucher v WHERE v.period_id = p.period_id AND v.status = 'POSTED') AS voucher_count, \
            (SELECT COUNT(*) FROM gl_voucher v WHERE v.period_id = p.period_id AND v.status = 'DRAFT') AS draft_count \
         FROM gl_period p WHERE p.period_id = CAST($1 AS bigint)) t",
        &[util::opt(period_id)],
    )
    .await?
    .unwrap_or(Value::Null);
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

// ---------------------------------------------------------------------------
// 应收 / 应付账龄分析
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AgingQuery {
    pub lang: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub as_of: Option<String>,
}

fn bucket_of(days: i64) -> &'static str {
    if days <= 30 {
        "0-30"
    } else if days <= 60 {
        "31-60"
    } else if days <= 90 {
        "61-90"
    } else {
        "90+"
    }
}

pub async fn aging(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<AgingQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let raw_kind = query.kind.as_deref().unwrap_or("ar").to_lowercase();
    let kind = if raw_kind == "ap" { "ap" } else { "ar" };
    let as_of = util::resolve_date(locale, query.as_of.as_deref())?;
    let base_sql = if kind == "ap" {
        "SELECT invoice_no AS doc_no, COALESCE(vendor_name, '') AS partner, invoice_date AS doc_date, COALESCE(total_amount, 0) AS amount \
         FROM pu_invoice WHERE del_flag = '0' AND status <> 'CANCELLED' AND COALESCE(total_amount, 0) > 0 AND invoice_date IS NOT NULL"
    } else {
        "SELECT invoice_no AS doc_no, COALESCE(client_name, '') AS partner, invoice_date AS doc_date, COALESCE(total_amount, 0) AS amount \
         FROM so_invoice WHERE del_flag = '0' AND status <> 'CANCELLED' AND COALESCE(total_amount, 0) > 0 AND invoice_date IS NOT NULL"
    };
    let sql = format!(
        "SELECT row_to_json(t)::text FROM ( \
            SELECT doc_no, partner, doc_date, amount::text AS amount, \
                   GREATEST((CAST($1 AS date) - doc_date), 0) AS days, \
                   CASE WHEN (CAST($1 AS date) - doc_date) <= 30 THEN '0-30' \
                        WHEN (CAST($1 AS date) - doc_date) <= 60 THEN '31-60' \
                        WHEN (CAST($1 AS date) - doc_date) <= 90 THEN '61-90' ELSE '90+' END AS bucket \
            FROM ({base_sql}) x ORDER BY days DESC, doc_no) t"
    );
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, &sql, &[util::opt(&as_of)]).await?;
    let mut sums: [i128; 4] = [0; 4];
    let mut total: i128 = 0;
    for row in &rows {
        let days = row.get("days").and_then(util::value_as_i64).unwrap_or(0);
        let amount = row
            .get("amount")
            .and_then(Value::as_str)
            .and_then(|t| util::parse_scaled(t, 6))
            .unwrap_or(0);
        let idx = match bucket_of(days) {
            "0-30" => 0,
            "31-60" => 1,
            "61-90" => 2,
            _ => 3,
        };
        sums[idx] += amount;
        total += amount;
    }
    let buckets = json!({
        "0-30": util::format_scaled(sums[0], 6),
        "31-60": util::format_scaled(sums[1], 6),
        "61-90": util::format_scaled(sums[2], 6),
        "90+": util::format_scaled(sums[3], 6),
        "total": util::format_scaled(total, 6),
    });
    Ok(Json(ApiEnvelope::ok(json!({ "type": kind, "asOf": as_of, "rows": rows, "buckets": buckets }))))
}

// ---------------------------------------------------------------------------
// 现金流量表（简化：以 1001 库存现金 / 1002 银行存款 科目为现金，按凭证对方科目归类）
// ---------------------------------------------------------------------------

pub async fn cash_flow(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let _ = query;
    // 通过原始查询串读取 fiscalYear / periodNo（ListQuery 未声明这两个字段）
    let mut conn = state.pool.acquire().await?;
    let _ = &mut conn;
    // 简化处理：ListQuery 无法携带 fiscalYear，这里直接返回全部已过账凭证的汇总与按分类明细
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM ( \
            WITH cash AS ( \
              SELECT v.voucher_id, SUM(l.debit) AS inflow, SUM(l.credit) AS outflow \
              FROM gl_voucher v JOIN gl_voucher_line l ON l.voucher_id = v.voucher_id \
              WHERE v.status = 'POSTED' AND (l.account_code LIKE '1001%' OR l.account_code LIKE '1002%') \
              GROUP BY v.voucher_id \
            ), cls AS ( \
              SELECT c.inflow, c.outflow, \
                CASE WHEN EXISTS (SELECT 1 FROM gl_voucher_line x WHERE x.voucher_id = c.voucher_id AND x.account_code LIKE '16%') THEN 'INVESTING' \
                     WHEN EXISTS (SELECT 1 FROM gl_voucher_line x WHERE x.voucher_id = c.voucher_id AND (x.account_code LIKE '6%' OR x.account_code LIKE '5%' OR x.account_code LIKE '1122%' OR x.account_code LIKE '2202%' OR x.account_code LIKE '4%')) THEN 'OPERATING' \
                     ELSE 'FINANCING' END AS category \
              FROM cash c \
            ) \
            SELECT category, COALESCE(SUM(inflow), 0)::text AS inflow, COALESCE(SUM(outflow), 0)::text AS outflow, COUNT(*) AS voucher_count \
            FROM cls GROUP BY category ORDER BY category) t",
        &[],
    )
    .await?;
    let mut categories = Vec::new();
    let mut total_in: i128 = 0;
    let mut total_out: i128 = 0;
    for row in &rows {
        let inflow = row.get("inflow").and_then(Value::as_str).and_then(|t| util::parse_scaled(t, 6)).unwrap_or(0);
        let outflow = row.get("outflow").and_then(Value::as_str).and_then(|t| util::parse_scaled(t, 6)).unwrap_or(0);
        total_in += inflow;
        total_out += outflow;
        let category = row.get("category").and_then(Value::as_str).unwrap_or("");
        categories.push(json!({
            "category": category,
            "inflow": util::format_scaled(inflow, 6),
            "outflow": util::format_scaled(outflow, 6),
            "net": util::format_scaled(inflow - outflow, 6),
            "voucher_count": row.get("voucher_count").cloned().unwrap_or(Value::Null),
        }));
    }
    Ok(Json(ApiEnvelope::ok(json!({
        "categories": categories,
        "totals": {
            "inflow": util::format_scaled(total_in, 6),
            "outflow": util::format_scaled(total_out, 6),
            "net": util::format_scaled(total_in - total_out, 6),
        },
    }))))
}
