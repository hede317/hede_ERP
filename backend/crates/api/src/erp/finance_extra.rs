//! 财务深化：期间关账/反关账（gl_period + fin_close_log）、应收应付账龄分析、现金流量表（简化：按凭证对方科目分类）。

use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use hede_ERP_common::i18n::Locale;
use hede_ERP_common::ApiEnvelope;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::rbac::AuthContext;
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
    Extension(auth): Extension<AuthContext>,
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
         VALUES (CAST($1 AS bigint), $5, CAST($2 AS bigint), $3, $3, 'SUCCESS', $4, 1, 103, 1, now(), '0')",
        &[util::opt(log_id), util::opt(period_id), util::opt(close_type), util::opt(message), util::opt(&auth.tenant_id)],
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
    // 未核销余额 = 发票价税合计 - 已核销金额（fin_settlement 按方向汇总），仅保留仍有余额的发票。
    let base_sql = if kind == "ap" {
        "SELECT i.invoice_id, i.invoice_no AS doc_no, COALESCE(i.vendor_name, '') AS partner, i.invoice_date AS doc_date, \
                COALESCE(i.total_amount, 0) AS original_amount, COALESCE(s.settled, 0) AS settled_amount, \
                (COALESCE(i.total_amount, 0) - COALESCE(s.settled, 0)) AS amount \
         FROM pu_invoice i \
         LEFT JOIN (SELECT invoice_id, SUM(COALESCE(settle_amount, 0)) AS settled FROM fin_settlement \
                    WHERE direction = 'AP' AND del_flag = '0' GROUP BY invoice_id) s ON s.invoice_id = i.invoice_id \
         WHERE i.del_flag = '0' AND i.status <> 'CANCELLED' AND i.invoice_date IS NOT NULL"
    } else {
        "SELECT i.invoice_id, i.invoice_no AS doc_no, COALESCE(i.client_name, '') AS partner, i.invoice_date AS doc_date, \
                COALESCE(i.total_amount, 0) AS original_amount, COALESCE(s.settled, 0) AS settled_amount, \
                (COALESCE(i.total_amount, 0) - COALESCE(s.settled, 0)) AS amount \
         FROM so_invoice i \
         LEFT JOIN (SELECT invoice_id, SUM(COALESCE(settle_amount, 0)) AS settled FROM fin_settlement \
                    WHERE direction = 'AR' AND del_flag = '0' GROUP BY invoice_id) s ON s.invoice_id = i.invoice_id \
         WHERE i.del_flag = '0' AND i.status <> 'CANCELLED' AND i.invoice_date IS NOT NULL"
    };
    let sql = format!(
        "SELECT row_to_json(t)::text FROM ( \
            SELECT invoice_id, doc_no, partner, doc_date, \
                   original_amount::text AS original_amount, settled_amount::text AS settled_amount, amount::text AS amount, \
                   GREATEST((CAST($1 AS date) - doc_date), 0) AS days, \
                   CASE WHEN (CAST($1 AS date) - doc_date) <= 30 THEN '0-30' \
                        WHEN (CAST($1 AS date) - doc_date) <= 60 THEN '31-60' \
                        WHEN (CAST($1 AS date) - doc_date) <= 90 THEN '61-90' ELSE '90+' END AS bucket \
            FROM ({base_sql}) x WHERE amount > 0 ORDER BY days DESC, doc_no) t"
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

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CashFlowQuery {
    pub lang: Option<String>,
    pub period_id: Option<i64>,
}

pub async fn cash_flow(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<CashFlowQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let mut period_meta = Value::Null;
    if let Some(period_id) = query.period_id {
        let Some(period) = util::one(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT period_id, fiscal_year, period_no, period_name, start_date, end_date, status \
             FROM gl_period WHERE period_id = CAST($1 AS bigint) AND del_flag = '0') t",
            &[util::opt(period_id)],
        )
        .await?
        else {
            return Err(util::not_found(locale, "fin.period_not_found"));
        };
        period_meta = period;
    }
    let period_text = query.period_id.map(|value| value.to_string());
    // 现金流量表：以 1001 库存现金 / 1002 银行存款 为现金，按凭证对方科目归类；可按 periodId 过滤期间。
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM ( \
            WITH cash AS ( \
              SELECT v.voucher_id, SUM(l.debit) AS inflow, SUM(l.credit) AS outflow \
              FROM gl_voucher v JOIN gl_voucher_line l ON l.voucher_id = v.voucher_id \
              WHERE v.status = 'POSTED' AND v.del_flag = '0' AND l.del_flag = '0' \
                AND (CAST($1 AS text) IS NULL OR v.period_id = CAST(CAST($1 AS text) AS bigint)) \
                AND (l.account_code LIKE '1001%' OR l.account_code LIKE '1002%') \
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
        &[period_text],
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
        "periodId": query.period_id,
        "period": period_meta,
        "categories": categories,
        "totals": {
            "inflow": util::format_scaled(total_in, 6),
            "outflow": util::format_scaled(total_out, 6),
            "net": util::format_scaled(total_in - total_out, 6),
        },
    }))))
}


// ---------------------------------------------------------------------------
// Block ② 单据联动：发票核定/核销 → 自动生成并过账凭证（借/贷：应收或应付 + 收入/原材料 + 销项/进项税）
// ---------------------------------------------------------------------------

fn value_micro(v: &Value) -> i128 {
    match v {
        Value::String(s) => util::parse_scaled(s, 6).unwrap_or(0),
        Value::Number(n) => util::parse_scaled(&n.to_string(), 6).unwrap_or(0),
        _ => 0,
    }
}

pub(crate) fn micro_to_2dp(micro: i128) -> String {
    util::cents_str((micro / 10_000) as i64)
}

pub(crate) async fn account_by_code(conn: &mut sqlx::PgConnection, code: &str, tenant: &str) -> Result<Option<(i64, String, String)>, sqlx::Error> {
    let Some(row) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT account_id, account_code, account_name FROM gl_account WHERE account_code = $1 AND tenant_id = $2 AND del_flag = '0' LIMIT 1) t",
        &[util::opt(code), util::opt(tenant)],
    )
    .await?
    else {
        return Ok(None);
    };
    Ok(Some((
        row.get("account_id").and_then(util::value_as_i64).unwrap_or(0),
        row.get("account_code").and_then(Value::as_str).unwrap_or("").to_string(),
        row.get("account_name").and_then(Value::as_str).unwrap_or("").to_string(),
    )))
}

pub(crate) async fn recalc_account(conn: &mut sqlx::PgConnection, period_id: i64, account_id: i64, tenant: &str) -> Result<(), sqlx::Error> {
    let sums = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT COALESCE(SUM(l.debit), 0)::text AS d, COALESCE(SUM(l.credit), 0)::text AS c \
         FROM gl_voucher_line l JOIN gl_voucher v ON v.voucher_id = l.voucher_id \
         WHERE v.period_id = CAST($1 AS bigint) AND v.status = 'POSTED' AND v.del_flag = '0' AND l.account_id = CAST($2 AS bigint) AND l.del_flag = '0') t",
        &[util::opt(period_id), util::opt(account_id)],
    )
    .await?;
    let Some(row) = sums else { return Ok(()); };
    let d = micro_to_2dp(util::parse_scaled(row.get("d").and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0));
    let c = micro_to_2dp(util::parse_scaled(row.get("c").and_then(Value::as_str).unwrap_or("0"), 6).unwrap_or(0));
    let existing = util::scalar(
        conn,
        "SELECT balance_id::text FROM gl_account_balance WHERE period_id = CAST($1 AS bigint) AND account_id = CAST($2 AS bigint) AND del_flag = '0' LIMIT 1",
        &[util::opt(period_id), util::opt(account_id)],
    )
    .await?;
    match existing {
        Some(balance_id) => {
            util::exec(
                conn,
                "UPDATE gl_account_balance SET period_debit = CAST($2 AS numeric), period_credit = CAST($3 AS numeric), \
                     closing_debit = GREATEST(opening_debit - opening_credit + CAST($2 AS numeric) - CAST($3 AS numeric), 0), \
                     closing_credit = GREATEST(opening_credit - opening_debit - CAST($2 AS numeric) + CAST($3 AS numeric), 0), \
                     version = version + 1, update_time = now() WHERE balance_id = CAST($1 AS bigint)",
                &[util::opt(&balance_id), util::opt(&d), util::opt(&c)],
            )
            .await?;
        }
        None => {
            let balance_id = util::next_id(conn, "gl_account_balance", "balance_id").await?;
            util::exec(
                conn,
                "INSERT INTO gl_account_balance (balance_id, tenant_id, period_id, account_id, opening_debit, opening_credit, \
                     period_debit, period_credit, closing_debit, closing_credit, year_opening_debit, year_opening_credit, create_time, update_time) \
                 VALUES (CAST($1 AS bigint), $6, CAST($2 AS bigint), CAST($3 AS bigint), 0, 0, CAST($4 AS numeric), CAST($5 AS numeric), \
                     GREATEST(CAST($4 AS numeric) - CAST($5 AS numeric), 0), GREATEST(CAST($5 AS numeric) - CAST($4 AS numeric), 0), 0, 0, now(), now())",
                &[util::opt(balance_id), util::opt(period_id), util::opt(account_id), util::opt(&d), util::opt(&c), util::opt(tenant)],
            )
            .await?;
        }
    }
    Ok(())
}

/// 采购发票核定（pu_invoice）/ 销售发票核销（so_invoice）后自动生成并过账凭证：
/// - 采购：借 1403 原材料（不含税）+ 借 2221.02 进项税额 / 贷 2202 应付账款（价税合计）
/// - 销售：借 1122 应收账款（价税合计）/ 贷 6001 主营业务收入（不含税）+ 贷 2221.01 销项税额
/// 同时回写 verified_amount = total_amount；期间不存在或已关账时跳过自动凭证（不阻断核定）。
pub async fn auto_invoice_voucher(
    conn: &mut sqlx::PgConnection,
    _locale: Locale,
    table: &str,
    invoice: &Value,
    tenant: &str,
) -> Result<(), ApiError> {
    let id = invoice.get("invoice_id").and_then(util::value_as_i64).unwrap_or(0);
    let no = invoice.get("invoice_no").and_then(Value::as_str).unwrap_or("").to_string();
    let date_raw = invoice.get("invoice_date").and_then(Value::as_str).unwrap_or("").to_string();
    let date: String = date_raw.chars().take(10).collect();
    if id <= 0 || no.is_empty() || date.len() != 10 {
        return Ok(());
    }
    let target_table = if table == "pu_invoice" { "pu_invoice" } else { "so_invoice" };
    let update_sql = format!(
        "UPDATE {target_table} SET verified_amount = total_amount, update_time = now() WHERE invoice_id = CAST($1 AS bigint)"
    );
    util::exec(conn, &update_sql, &[util::opt(id)]).await?;
    let net = value_micro(invoice.get("amount").unwrap_or(&Value::Null));
    let tax = value_micro(invoice.get("tax_amount").unwrap_or(&Value::Null));
    let total = net + tax;
    if net <= 0 || tax <= 0 {
        return Ok(());
    }
    let Some(period) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT period_id, status FROM gl_period WHERE del_flag = '0' \
         AND start_date <= CAST($1 AS date) AND end_date >= CAST($1 AS date) LIMIT 1) t",
        &[util::opt(&date)],
    )
    .await?
    else {
        return Ok(());
    };
    if period.get("status").and_then(Value::as_str) != Some("OPEN") {
        return Ok(());
    }
    let period_id = period.get("period_id").and_then(util::value_as_i64).unwrap_or(0);
    let plan: Vec<(&str, i128, i128)> = if table == "pu_invoice" {
        vec![("1403", net, 0), ("2221.02", tax, 0), ("2202", 0, total)]
    } else {
        vec![("1122", total, 0), ("6001", 0, net), ("2221.01", 0, tax)]
    };
    let mut lines = Vec::new();
    for (code, debit, credit) in &plan {
        let Some(acc) = account_by_code(conn, code, tenant).await? else {
            return Ok(());
        };
        lines.push((acc, *debit, *credit));
    }
    let voucher_id = util::next_id(conn, "gl_voucher", "voucher_id").await?;
    let compact: String = date.chars().filter(|c| *c != '-').collect();
    let prefix = format!("记-{compact}-");
    let seq_text = util::scalar(
        conn,
        "SELECT (COALESCE(MAX(CAST(SUBSTRING(voucher_no FROM '([0-9]+)$') AS bigint)), 0) + 1)::text \
         FROM gl_voucher WHERE voucher_no LIKE $1 || '%'",
        &[util::opt(&prefix)],
    )
    .await?
    .unwrap_or_else(|| "1".to_string());
    let seq: i64 = seq_text.parse().unwrap_or(1);
    let voucher_no = format!("记-{compact}-{seq:06}");
    let total_text = micro_to_2dp(total);
    let source = if table == "pu_invoice" { "PU_INVOICE" } else { "SO_INVOICE" };
    let remark = format!("自动凭证（{}）{no}", if table == "pu_invoice" { "采购发票核定" } else { "销售发票核销" });
    util::exec(
        conn,
        "INSERT INTO gl_voucher (voucher_id, tenant_id, voucher_no, voucher_word, voucher_date, period_id, voucher_source, source_id, source_no, \
             total_debit, total_credit, currency, status, posted_by, posted_time, remark, create_by, create_time, update_time) \
         VALUES (CAST($1 AS bigint), $10, $2, '记', CAST($3 AS date), CAST($4 AS bigint), $5, CAST($6 AS bigint), $7, \
             CAST($8 AS numeric), CAST($8 AS numeric), 'CNY', 'POSTED', 1, now(), $9, 1, now(), now())",
        &[
            util::opt(voucher_id),
            util::opt(&voucher_no),
            util::opt(&date),
            util::opt(period_id),
            util::opt(source),
            util::opt(id),
            util::opt(&no),
            util::opt(&total_text),
            util::opt(&remark),
            util::opt(tenant),
        ],
    )
    .await?;
    let mut line_id = util::next_id(conn, "gl_voucher_line", "line_id").await?;
    for (index, (acc, debit, credit)) in lines.iter().enumerate() {
        let line_no = ((index as i64) + 1) * 10;
        let amount = if *debit > 0 { *debit } else { *credit };
        let amount_text = micro_to_2dp(amount);
        util::exec(
            conn,
            "INSERT INTO gl_voucher_line (line_id, tenant_id, voucher_id, line_no, account_id, account_code, account_name, \
                 summary, debit, credit, currency, amount_currency, exchange_rate, open_item, cleared, sort_order, create_time, update_time) \
             VALUES (CAST($1 AS bigint), $11, CAST($2 AS bigint), CAST($3 AS int), CAST($4 AS bigint), $5, $6, $7, \
                 CAST($8 AS numeric), CAST($9 AS numeric), 'CNY', CAST($10 AS numeric), 1, '0', '0', CAST($3 AS int), now(), now())",
            &[
                util::opt(line_id),
                util::opt(voucher_id),
                util::opt(line_no),
                util::opt(acc.0),
                util::opt(&acc.1),
                util::opt(&acc.2),
                util::opt(&remark),
                util::opt(micro_to_2dp(*debit)),
                util::opt(micro_to_2dp(*credit)),
                util::opt(&amount_text),
                util::opt(tenant),
            ],
        )
        .await?;
        line_id += 1;
    }
    for (acc, _, _) in &lines {
        recalc_account(conn, period_id, acc.0, tenant).await?;
    }
    Ok(())
}
