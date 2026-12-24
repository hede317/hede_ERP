//! Day 8 财务深化：
//! - 固定资产自动折旧：按期间生成折旧计划（fa_depreciation，直线法，PLANNED）并汇总过账凭证（借 6602 / 贷 1602，POSTED），回写资产累计折旧与净值。
//! - 往来核销明细：核销单（fin_settlement）列表/新增/删除；核销金额校验发票未核销余额与收付款单可核销余额，并回写 fin_receipt.settled_amount/status。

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

use super::bill::camel;
use super::finance_extra::{account_by_code, recalc_account};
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

fn cents_of(value: Option<&Value>) -> Option<i128> {
    match value {
        Some(Value::String(text)) => util::parse_scaled(text, 2),
        Some(Value::Number(number)) => util::parse_scaled(&number.to_string(), 2),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// 自动折旧
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DepreciationQuery {
    pub lang: Option<String>,
    pub page: Option<i64>,
    #[serde(alias = "pageNum")]
    pub page_num: Option<i64>,
    pub page_size: Option<i64>,
    pub keyword: Option<String>,
    pub status: Option<String>,
    pub period_id: Option<i64>,
}

const DEP_SELECT: &str = "SELECT row_to_json(t)::text FROM ( \
    SELECT d.depreciation_id, d.asset_id, a.asset_no, a.asset_name, d.period_id, \
           p.fiscal_year, p.period_no, p.period_name, \
           d.depreciation_amount, d.cumulative_depreciation, d.status, \
           d.posted_voucher_id, d.posted_voucher_no, d.create_time \
    FROM fa_depreciation d \
    LEFT JOIN fa_asset a ON a.asset_id = d.asset_id \
    LEFT JOIN gl_period p ON p.period_id = d.period_id \
    WHERE d.del_flag = '0' \
      AND (CAST($1 AS text) IS NULL OR COALESCE(a.asset_no, '') ILIKE '%' || $1 || '%' OR COALESCE(a.asset_name, '') ILIKE '%' || $1 || '%' OR COALESCE(d.posted_voucher_no, '') ILIKE '%' || $1 || '%') \
      AND (CAST($2 AS text) IS NULL OR d.status = $2) \
      AND (CAST($3 AS text) IS NULL OR d.period_id = CAST(CAST($3 AS text) AS bigint)) \
    ORDER BY d.depreciation_id DESC LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) t";

async fn depreciation_rows(
    conn: &mut sqlx::PgConnection,
    kw: Option<String>,
    status: Option<String>,
    period: Option<String>,
    limit: i64,
    offset: i64,
) -> Result<Vec<Value>, sqlx::Error> {
    util::rows(
        conn,
        DEP_SELECT,
        &[kw, status, period, util::opt(limit), util::opt(offset)],
    )
    .await
}

pub async fn depreciation_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<DepreciationQuery>,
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
    let period = query.period_id.map(|value| value.to_string());
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        "SELECT COUNT(*)::text FROM fa_depreciation d LEFT JOIN fa_asset a ON a.asset_id = d.asset_id \
         WHERE d.del_flag = '0' \
           AND (CAST($1 AS text) IS NULL OR COALESCE(a.asset_no, '') ILIKE '%' || $1 || '%' OR COALESCE(a.asset_name, '') ILIKE '%' || $1 || '%' OR COALESCE(d.posted_voucher_no, '') ILIKE '%' || $1 || '%') \
           AND (CAST($2 AS text) IS NULL OR d.status = $2) \
           AND (CAST($3 AS text) IS NULL OR d.period_id = CAST(CAST($3 AS text) AS bigint))",
        &[kw.clone(), status.clone(), period.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let items = depreciation_rows(
        &mut conn,
        kw,
        status,
        period.clone(),
        page_size,
        (page - 1) * page_size,
    )
    .await?;
    let summary = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT COALESCE(SUM(CASE WHEN status = 'PLANNED' THEN depreciation_amount ELSE 0 END), 0)::text AS planned_amount, \
                   COALESCE(SUM(CASE WHEN status = 'POSTED' THEN depreciation_amount ELSE 0 END), 0)::text AS posted_amount, \
                   COUNT(*) FILTER (WHERE status = 'PLANNED') AS planned_count, \
                   COUNT(*) FILTER (WHERE status = 'POSTED') AS posted_count \
            FROM fa_depreciation WHERE del_flag = '0' \
              AND (CAST($1 AS text) IS NULL OR period_id = CAST(CAST($1 AS text) AS bigint))) t",
        &[period],
    )
    .await?
    .unwrap_or(Value::Null);
    Ok(Json(ApiEnvelope::ok(json!({
        "items": items,
        "total": total,
        "page": page,
        "page_size": page_size,
        "summary": summary,
    }))))
}

pub async fn depreciation_run(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let Some(period_id) = parse_i64_of(&body, "period_id") else {
        return Err(util::bad(locale, "bill.required"));
    };
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(period) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT period_id, fiscal_year, period_no, end_date::text AS end_date, status \
         FROM gl_period WHERE period_id = CAST($1 AS bigint) AND del_flag = '0') t",
        &[util::opt(period_id)],
    )
    .await?
    else {
        return Err(util::not_found(locale, "fin.period_not_found"));
    };
    if period.get("status").and_then(Value::as_str) != Some("OPEN") {
        return Err(util::bad(locale, "fin.period_closed"));
    }
    let end_date: String = period
        .get("end_date")
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .take(10)
        .collect();
    let assets = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT asset_id, asset_no, asset_name, original_value::text AS original_value, \
                   COALESCE(salvage_value, 0)::text AS salvage_value, useful_life, \
                   COALESCE(cumulative_depreciation, 0)::text AS cumulative_depreciation \
            FROM fa_asset WHERE del_flag = '0' AND status = 'IN_USE' \
              AND COALESCE(original_value, 0) > 0 AND COALESCE(useful_life, 0) > 0 \
              AND COALESCE(in_use_date, acquisition_date) IS NOT NULL \
              AND COALESCE(in_use_date, acquisition_date) <= CAST($1 AS date) \
            ORDER BY asset_id) t",
        &[util::opt(&end_date)],
    )
    .await?;
    let mut next_row_id = util::next_id(conn, "fa_depreciation", "depreciation_id").await?;
    let mut generated = 0i64;
    let mut skipped = 0i64;
    let mut total_cents: i128 = 0;
    for asset in &assets {
        let asset_id = asset.get("asset_id").and_then(util::value_as_i64).unwrap_or(0);
        let exists = util::scalar(
            conn,
            "SELECT 1::text FROM fa_depreciation WHERE asset_id = CAST($1 AS bigint) AND period_id = CAST($2 AS bigint) AND del_flag = '0' LIMIT 1",
            &[util::opt(asset_id), util::opt(period_id)],
        )
        .await?;
        if exists.is_some() {
            skipped += 1;
            continue;
        }
        let original = asset
            .get("original_value")
            .and_then(Value::as_str)
            .and_then(|text| util::parse_scaled(text, 2))
            .unwrap_or(0);
        let salvage = asset
            .get("salvage_value")
            .and_then(Value::as_str)
            .and_then(|text| util::parse_scaled(text, 2))
            .unwrap_or(0);
        let cumulative = asset
            .get("cumulative_depreciation")
            .and_then(Value::as_str)
            .and_then(|text| util::parse_scaled(text, 2))
            .unwrap_or(0);
        let life = asset.get("useful_life").and_then(util::value_as_i64).unwrap_or(0);
        if life <= 0 {
            skipped += 1;
            continue;
        }
        let depreciable = original - salvage;
        let remaining = depreciable - cumulative;
        if depreciable <= 0 || remaining <= 0 {
            skipped += 1;
            continue;
        }
        // 直线法：月折旧额 = (原值 - 残值) / 使用寿命（月），half-up 到分；最后一期不超过剩余应计折旧。
        let monthly = (depreciable + (life as i128) / 2) / (life as i128);
        let amount = monthly.min(remaining);
        if amount <= 0 {
            skipped += 1;
            continue;
        }
        let new_cumulative = cumulative + amount;
        util::exec(
            conn,
            "INSERT INTO fa_depreciation (depreciation_id, tenant_id, asset_id, period_id, depreciation_amount, cumulative_depreciation, \
                 status, version, create_dept, create_by, create_time, update_time, del_flag) \
             VALUES (CAST($1 AS bigint), $6, CAST($2 AS bigint), CAST($3 AS bigint), CAST($4 AS numeric), CAST($5 AS numeric), \
                 'PLANNED', 0, 103, 1, now(), now(), '0')",
            &[
                util::opt(next_row_id),
                util::opt(asset_id),
                util::opt(period_id),
                util::opt(util::cents_str(amount as i64)),
                util::opt(util::cents_str(new_cumulative as i64)),
                util::opt(&auth.tenant_id),
            ],
        )
        .await?;
        next_row_id += 1;
        generated += 1;
        total_cents += amount;
    }
    let items = depreciation_rows(conn, None, None, Some(period_id.to_string()), 200, 0).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "periodId": period_id,
        "generated": generated,
        "skipped": skipped,
        "totalAmount": util::cents_str(total_cents as i64),
        "items": items,
    }))))
}

pub async fn depreciation_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let Some(period_id) = parse_i64_of(&body, "period_id") else {
        return Err(util::bad(locale, "bill.required"));
    };
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(period) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT period_id, fiscal_year, period_no, end_date::text AS end_date, status \
         FROM gl_period WHERE period_id = CAST($1 AS bigint) AND del_flag = '0') t",
        &[util::opt(period_id)],
    )
    .await?
    else {
        return Err(util::not_found(locale, "fin.period_not_found"));
    };
    if period.get("status").and_then(Value::as_str) != Some("OPEN") {
        return Err(util::bad(locale, "fin.period_closed"));
    }
    let planned = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT d.depreciation_id, d.asset_id, d.depreciation_amount::text AS amount, d.cumulative_depreciation::text AS cumulative, \
                   a.original_value::text AS original_value \
            FROM fa_depreciation d JOIN fa_asset a ON a.asset_id = d.asset_id \
            WHERE d.period_id = CAST($1 AS bigint) AND d.status = 'PLANNED' AND d.del_flag = '0' \
            ORDER BY d.depreciation_id) t",
        &[util::opt(period_id)],
    )
    .await?;
    if planned.is_empty() {
        return Err(util::bad(locale, "fin.no_planned_depreciation"));
    }
    let mut total_cents: i128 = 0;
    for row in &planned {
        total_cents += row
            .get("amount")
            .and_then(Value::as_str)
            .and_then(|text| util::parse_scaled(text, 2))
            .unwrap_or(0);
    }
    if total_cents <= 0 {
        return Err(util::bad(locale, "fin.amount_invalid"));
    }
    let Some(debit_acc) = account_by_code(conn, "6602", &auth.tenant_id).await? else {
        return Err(util::bad(locale, "fin.account_not_found"));
    };
    let Some(credit_acc) = account_by_code(conn, "1602", &auth.tenant_id).await? else {
        return Err(util::bad(locale, "fin.account_not_found"));
    };
    let date: String = period
        .get("end_date")
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .take(10)
        .collect();
    let fiscal_year = period.get("fiscal_year").and_then(util::value_as_i64).unwrap_or(0);
    let period_no = period.get("period_no").and_then(util::value_as_i64).unwrap_or(0);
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
    let total_text = util::cents_str(total_cents as i64);
    let remark = format!("计提固定资产折旧 {fiscal_year}-{period_no:02}");
    let voucher_id = util::next_id(conn, "gl_voucher", "voucher_id").await?;
    util::exec(
        conn,
        "INSERT INTO gl_voucher (voucher_id, tenant_id, voucher_no, voucher_word, voucher_date, period_id, voucher_source, source_id, source_no, \
             total_debit, total_credit, currency, status, posted_by, posted_time, remark, create_by, create_time, update_time) \
         VALUES (CAST($1 AS bigint), $8, $2, '记', CAST($3 AS date), CAST($4 AS bigint), 'FA_DEPRECIATION', CAST($4 AS bigint), $5, \
             CAST($6 AS numeric), CAST($6 AS numeric), 'CNY', 'POSTED', 1, now(), $7, 1, now(), now())",
        &[
            util::opt(voucher_id),
            util::opt(&voucher_no),
            util::opt(&date),
            util::opt(period_id),
            util::opt(format!("{fiscal_year}-{period_no:02}")),
            util::opt(&total_text),
            util::opt(&remark),
            util::opt(&auth.tenant_id),
        ],
    )
    .await?;
    let mut line_id = util::next_id(conn, "gl_voucher_line", "line_id").await?;
    let plan: [(&(i64, String, String), String, String); 2] = [
        (&debit_acc, total_text.clone(), "0.00".to_string()),
        (&credit_acc, "0.00".to_string(), total_text.clone()),
    ];
    for (index, (acc, debit, credit)) in plan.iter().enumerate() {
        let line_no = ((index as i64) + 1) * 10;
        let amount_text = if index == 0 { total_text.clone() } else { total_text.clone() };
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
                util::opt(debit),
                util::opt(credit),
                util::opt(&amount_text),
                util::opt(&auth.tenant_id),
            ],
        )
        .await?;
        line_id += 1;
    }
    for row in &planned {
        let depreciation_id = row.get("depreciation_id").and_then(util::value_as_i64).unwrap_or(0);
        let asset_id = row.get("asset_id").and_then(util::value_as_i64).unwrap_or(0);
        let cumulative = row
            .get("cumulative")
            .and_then(Value::as_str)
            .and_then(|text| util::parse_scaled(text, 2))
            .unwrap_or(0);
        let original = row
            .get("original_value")
            .and_then(Value::as_str)
            .and_then(|text| util::parse_scaled(text, 2))
            .unwrap_or(0);
        util::exec(
            conn,
            "UPDATE fa_depreciation SET status = 'POSTED', posted_voucher_id = CAST($2 AS bigint), posted_voucher_no = $3, \
                 version = COALESCE(version, 0) + 1, update_time = now() WHERE depreciation_id = CAST($1 AS bigint)",
            &[util::opt(depreciation_id), util::opt(voucher_id), util::opt(&voucher_no)],
        )
        .await?;
        let nbv = (original - cumulative).max(0);
        util::exec(
            conn,
            "UPDATE fa_asset SET cumulative_depreciation = CAST($2 AS numeric), net_book_value = CAST($3 AS numeric), \
                 version = COALESCE(version, 0) + 1, update_time = now() WHERE asset_id = CAST($1 AS bigint)",
            &[
                util::opt(asset_id),
                util::opt(util::cents_str(cumulative as i64)),
                util::opt(util::cents_str(nbv as i64)),
            ],
        )
        .await?;
    }
    recalc_account(conn, period_id, debit_acc.0, &auth.tenant_id).await?;
    recalc_account(conn, period_id, credit_acc.0, &auth.tenant_id).await?;
    let items = depreciation_rows(conn, None, None, Some(period_id.to_string()), 200, 0).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "periodId": period_id,
        "posted": planned.len(),
        "totalAmount": total_text,
        "voucherId": voucher_id,
        "voucherNo": voucher_no,
        "items": items,
    }))))
}

// ---------------------------------------------------------------------------
// 往来核销明细（fin_settlement）
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SettlementQuery {
    pub lang: Option<String>,
    pub page: Option<i64>,
    #[serde(alias = "pageNum")]
    pub page_num: Option<i64>,
    pub page_size: Option<i64>,
    pub keyword: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub direction: Option<String>,
    pub invoice_id: Option<i64>,
}

const SETTLEMENT_LIST_SQL: &str = "SELECT row_to_json(t)::text FROM ( \
    SELECT s.settlement_id, s.settlement_no, TRIM(s.direction) AS direction, s.invoice_id, s.invoice_no, s.invoice_type, \
           s.receipt_id, COALESCE(r.receipt_no, '') AS receipt_no, s.settle_amount, s.settle_date, s.operator, \
           s.settlement_type, s.remark, s.create_time \
    FROM fin_settlement s LEFT JOIN fin_receipt r ON r.receipt_id = s.receipt_id \
    WHERE s.del_flag = '0' \
      AND (CAST($1 AS text) IS NULL OR s.settlement_no ILIKE '%' || $1 || '%' OR COALESCE(s.invoice_no, '') ILIKE '%' || $1 || '%' \
           OR COALESCE(r.receipt_no, '') ILIKE '%' || $1 || '%' OR COALESCE(s.remark, '') ILIKE '%' || $1 || '%') \
      AND (CAST($2 AS text) IS NULL OR TRIM(s.direction) = $2) \
      AND (CAST($3 AS text) IS NULL OR s.invoice_id = CAST(CAST($3 AS text) AS bigint)) \
    ORDER BY s.settlement_id DESC LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) t";

fn direction_of(raw: Option<&str>) -> Option<String> {
    match raw.map(|value| value.trim().to_lowercase()).as_deref() {
        Some("ar") => Some("AR".to_string()),
        Some("ap") => Some("AP".to_string()),
        _ => None,
    }
}

async fn settlement_row(conn: &mut sqlx::PgConnection, locale: Locale, id: i64) -> Result<Value, ApiError> {
    const SQL: &str = "SELECT row_to_json(t)::text FROM ( \
        SELECT s.settlement_id, s.settlement_no, TRIM(s.direction) AS direction, s.invoice_id, s.invoice_no, s.invoice_type, \
               s.receipt_id, COALESCE(r.receipt_no, '') AS receipt_no, s.settle_amount, s.settle_date, s.operator, \
               s.settlement_type, s.remark, s.create_time \
        FROM fin_settlement s LEFT JOIN fin_receipt r ON r.receipt_id = s.receipt_id \
        WHERE s.settlement_id = CAST($1 AS bigint) AND s.del_flag = '0') t";
    util::one(conn, SQL, &[util::opt(id)])
        .await?
        .ok_or_else(|| util::not_found(locale, "bill.not_found"))
}

pub async fn settlement_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<SettlementQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let page = query.page.or(query.page_num).unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(10).clamp(1, 200);
    let kw = query
        .keyword
        .as_ref()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let direction = direction_of(query.direction.as_deref().or(query.kind.as_deref()));
    let invoice = query.invoice_id.map(|value| value.to_string());
    let mut conn = state.pool.acquire().await?;
    const WHERE_SQL: &str = "FROM fin_settlement s LEFT JOIN fin_receipt r ON r.receipt_id = s.receipt_id \
        WHERE s.del_flag = '0' \
          AND (CAST($1 AS text) IS NULL OR s.settlement_no ILIKE '%' || $1 || '%' OR COALESCE(s.invoice_no, '') ILIKE '%' || $1 || '%' \
               OR COALESCE(r.receipt_no, '') ILIKE '%' || $1 || '%' OR COALESCE(s.remark, '') ILIKE '%' || $1 || '%') \
          AND (CAST($2 AS text) IS NULL OR TRIM(s.direction) = $2) \
          AND (CAST($3 AS text) IS NULL OR s.invoice_id = CAST(CAST($3 AS text) AS bigint))";
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text {WHERE_SQL}"),
        &[kw.clone(), direction.clone(), invoice.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let items = util::rows(
        &mut conn,
        SETTLEMENT_LIST_SQL,
        &[
            kw,
            direction,
            invoice,
            util::opt(page_size),
            util::opt((page - 1) * page_size),
        ],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "items": items,
        "total": total,
        "page": page,
        "page_size": page_size,
    }))))
}

pub async fn settlement_create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let raw_direction = text_of(&body, "direction")
        .or_else(|| text_of(&body, "invoice_type"))
        .unwrap_or_else(|| "AR".to_string())
        .to_uppercase();
    if raw_direction != "AR" && raw_direction != "AP" {
        return Err(util::bad(locale, "bill.required"));
    }
    let Some(invoice_id) = parse_i64_of(&body, "invoice_id") else {
        return Err(util::bad(locale, "bill.required"));
    };
    let Some(receipt_id) = parse_i64_of(&body, "receipt_id") else {
        return Err(util::bad(locale, "bill.required"));
    };
    let Some(amount_cents) = cents_of(body.get("settleAmount").or_else(|| body.get("settle_amount"))) else {
        return Err(util::bad(locale, "fin.amount_invalid"));
    };
    if amount_cents <= 0 {
        return Err(util::bad(locale, "fin.amount_invalid"));
    }
    let settle_date = util::resolve_date(
        locale,
        text_of(&body, "settle_date").as_deref(),
    )?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let invoice_table = if raw_direction == "AR" { "so_invoice" } else { "pu_invoice" };
    let invoice_sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT invoice_id, invoice_no, COALESCE(total_amount, 0)::text AS total_amount, status \
         FROM {invoice_table} WHERE invoice_id = CAST($1 AS bigint) AND del_flag = '0') t"
    );
    let Some(invoice) = util::one(conn, &invoice_sql, &[util::opt(invoice_id)]).await? else {
        return Err(util::bad(locale, "fin.invoice_not_found"));
    };
    if invoice.get("status").and_then(Value::as_str) == Some("CANCELLED") {
        return Err(util::bad(locale, "bill.invalid_status"));
    }
    let invoice_no = invoice.get("invoice_no").and_then(Value::as_str).unwrap_or("").to_string();
    let total_cents = invoice
        .get("total_amount")
        .and_then(Value::as_str)
        .and_then(|text| util::parse_scaled(text, 2))
        .unwrap_or(0);
    let settled_text = util::scalar(
        conn,
        "SELECT COALESCE(SUM(COALESCE(settle_amount, 0)), 0)::text FROM fin_settlement \
         WHERE direction = $1 AND invoice_id = CAST($2 AS bigint) AND del_flag = '0'",
        &[util::opt(&raw_direction), util::opt(invoice_id)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    let settled_cents = util::parse_scaled(&settled_text, 2).unwrap_or(0);
    if amount_cents > total_cents - settled_cents {
        return Err(util::bad(locale, "fin.settle_exceeds"));
    }
    let Some(receipt) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT receipt_id, receipt_no, TRIM(direction) AS direction, \
             COALESCE(amount, 0)::text AS amount, COALESCE(settled_amount, 0)::text AS settled_amount, status \
         FROM fin_receipt WHERE receipt_id = CAST($1 AS bigint) AND del_flag = '0') t",
        &[util::opt(receipt_id)],
    )
    .await?
    else {
        return Err(util::bad(locale, "fin.receipt_not_found"));
    };
    if receipt.get("direction").and_then(Value::as_str) != Some(raw_direction.as_str()) {
        return Err(util::bad(locale, "fin.receipt_direction_mismatch"));
    }
    let receipt_amount = receipt
        .get("amount")
        .and_then(Value::as_str)
        .and_then(|text| util::parse_scaled(text, 2))
        .unwrap_or(0);
    let receipt_settled = receipt
        .get("settled_amount")
        .and_then(Value::as_str)
        .and_then(|text| util::parse_scaled(text, 2))
        .unwrap_or(0);
    if amount_cents > receipt_amount - receipt_settled {
        return Err(util::bad(locale, "fin.receipt_insufficient"));
    }
    let settlement_id = util::next_id(conn, "fin_settlement", "settlement_id").await?;
    let prefix = format!("ST{}", chrono::Utc::now().format("%Y%m%d"));
    let settlement_no = util::next_doc_no(conn, "fin_settlement", "settlement_no", &prefix).await?;
    let amount_text = util::cents_str(amount_cents as i64);
    let invoice_type = if raw_direction == "AR" { "SO_INVOICE" } else { "PU_INVOICE" };
    let operator = text_of(&body, "operator").unwrap_or_else(|| "admin".to_string());
    util::exec(
        conn,
        "INSERT INTO fin_settlement (settlement_id, tenant_id, settlement_no, direction, invoice_id, invoice_no, invoice_type, \
             receipt_id, settle_amount, settle_date, operator, remark, settlement_type, create_by, create_time, update_time, del_flag) \
         VALUES (CAST($1 AS bigint), $12, $2, $3, CAST($4 AS bigint), $5, $6, CAST($7 AS bigint), CAST($8 AS numeric), \
             CAST($9 AS date), $10, $11, 'RECEIPT', 1, now(), now(), '0')",
        &[
            util::opt(settlement_id),
            util::opt(&settlement_no),
            util::opt(&raw_direction),
            util::opt(invoice_id),
            util::opt(&invoice_no),
            util::opt(invoice_type),
            util::opt(receipt_id),
            util::opt(&amount_text),
            util::opt(&settle_date),
            util::opt(&operator),
            text_of(&body, "remark"),
            util::opt(&auth.tenant_id),
        ],
    )
    .await?;
    let new_settled = receipt_settled + amount_cents;
    util::exec(
        conn,
        "UPDATE fin_receipt SET settled_amount = CAST($2 AS numeric), \
             status = CASE WHEN CAST($2 AS numeric) >= COALESCE(amount, 0) THEN 'SETTLED' ELSE 'CONFIRMED' END, \
             update_time = now() WHERE receipt_id = CAST($1 AS bigint)",
        &[util::opt(receipt_id), util::opt(util::cents_str(new_settled as i64))],
    )
    .await?;
    let row = settlement_row(conn, locale, settlement_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn settlement_remove(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(settlement_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(row) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT settlement_id, receipt_id, settle_amount::text AS settle_amount \
         FROM fin_settlement WHERE settlement_id = CAST($1 AS bigint) AND del_flag = '0') t",
        &[util::opt(settlement_id)],
    )
    .await?
    else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    let receipt_id = row.get("receipt_id").and_then(util::value_as_i64).unwrap_or(0);
    let settle_cents = row
        .get("settle_amount")
        .and_then(Value::as_str)
        .and_then(|text| util::parse_scaled(text, 2))
        .unwrap_or(0);
    if receipt_id > 0 && settle_cents > 0 {
        if let Some(receipt) = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT COALESCE(settled_amount, 0)::text AS settled_amount \
             FROM fin_receipt WHERE receipt_id = CAST($1 AS bigint) AND del_flag = '0') t",
            &[util::opt(receipt_id)],
        )
        .await?
        {
            let settled = receipt
                .get("settled_amount")
                .and_then(Value::as_str)
                .and_then(|text| util::parse_scaled(text, 2))
                .unwrap_or(0);
            let new_settled = (settled - settle_cents).max(0);
            util::exec(
                conn,
                "UPDATE fin_receipt SET settled_amount = CAST($2 AS numeric), \
                     status = CASE WHEN CAST($2 AS numeric) >= COALESCE(amount, 0) THEN 'SETTLED' ELSE 'CONFIRMED' END, \
                     update_time = now() WHERE receipt_id = CAST($1 AS bigint)",
                &[util::opt(receipt_id), util::opt(util::cents_str(new_settled as i64))],
            )
            .await?;
        }
    }
    util::exec(
        conn,
        "UPDATE fin_settlement SET del_flag = '1', update_time = now() WHERE settlement_id = CAST($1 AS bigint)",
        &[util::opt(settlement_id)],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": 1 }))))
}

/// Day 102：读取启用的成本结转科目规则（仓库专属优先，其次默认规则，最后回退 6401/1405）
struct CostRule {
    warehouse_id: Option<i64>,
    debit: String,
    credit: String,
}

async fn load_cost_rules(conn: &mut sqlx::PgConnection, tenant: &str) -> Result<Vec<CostRule>, sqlx::Error> {
    let rows = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT warehouse_id, debit_account_code, credit_account_code \
         FROM fin_cost_account_rule WHERE tenant_id = $1 AND del_flag = '0' AND enabled = true ORDER BY rule_id) t",
        &[util::opt(tenant)],
    )
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| CostRule {
            warehouse_id: row.get("warehouse_id").and_then(util::value_as_i64),
            debit: row.get("debit_account_code").and_then(Value::as_str).unwrap_or("6401").to_string(),
            credit: row.get("credit_account_code").and_then(Value::as_str).unwrap_or("1405").to_string(),
        })
        .collect())
}

fn pick_cost_accounts(rules: &[CostRule], warehouse_id: i64) -> (String, String) {
    if let Some(rule) = rules.iter().rev().find(|rule| rule.warehouse_id == Some(warehouse_id)) {
        return (rule.debit.clone(), rule.credit.clone());
    }
    if let Some(rule) = rules.iter().rev().find(|rule| rule.warehouse_id.is_none()) {
        return (rule.debit.clone(), rule.credit.clone());
    }
    ("6401".to_string(), "1405".to_string())
}

fn parse_period_key(key: &str) -> Option<(i64, i64)> {
    if key.len() != 7 || key.as_bytes()[4] != b'-' {
        return None;
    }
    let year = key[..4].parse::<i64>().ok()?;
    let month = key[5..].parse::<i64>().ok()?;
    if !(1..=12).contains(&month) {
        return None;
    }
    Some((year, month))
}

/// Day 102：成本结转跨期间/科目（POST /api/v1/erp/fin/cost-carryover）
/// - 默认（兼容 Day 14）：`{"date":"YYYY-MM-DD"}` 汇总全部未过账出库流水，生成一张记入 date 所属期间的凭证；
/// - 单期间：`{"period":"YYYY-MM"}` 仅结转该期间（按流水 tx_date）的未过账出库流水；
/// - 跨期间：`{"splitByPeriod":true}` 或 `{"periods":["YYYY-MM",...]}` 按流水所属期间分组，每期各自生成一张凭证（整批原子提交，任一期间缺失/已关账则整体失败）；
/// - 科目：按 `fin_cost_account_rules`（仓库专属 → 默认规则 → 6401/1405）归集，凭证可多行借贷（按科目汇总），并回写流水 posted=1、posted_voucher_no、posting_group_id。
pub async fn cost_carryover(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let split_by_period = body
        .get("splitByPeriod")
        .or_else(|| body.get("split_by_period"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let requested_periods: Vec<String> = body
        .get("periods")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(|item| item.trim().to_string())
                .filter(|item| !item.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let single_period = text_of(&body, "period");
    let requested_date = text_of(&body, "date");
    let date = requested_date.clone().unwrap_or_else(|| chrono::Utc::now().format("%Y-%m-%d").to_string());
    let legacy_mode = single_period.is_none() && requested_periods.is_empty() && !split_by_period;
    if legacy_mode && !util::valid_date(&date) {
        return Err(util::bad(locale, "bill.line_invalid"));
    }
    if let Some(period) = &single_period {
        if parse_period_key(period).is_none() {
            return Err(util::bad(locale, "bill.line_invalid"));
        }
    }
    for period in &requested_periods {
        if parse_period_key(period).is_none() {
            return Err(util::bad(locale, "bill.line_invalid"));
        }
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let rows = if let Some(period) = &single_period {
        util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT tx_id, warehouse_id, COALESCE(tx_amount, 0)::text AS tx_amount, \
                 to_char(tx_date AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM') AS period_key, \
                 to_char(tx_date AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD') AS tx_day \
             FROM wm_material_stock_tx WHERE tenant_id = $1 AND COALESCE(del_flag, '0') = '0' \
               AND tx_flag < 0 AND COALESCE(posted, 0) = 0 AND COALESCE(tx_amount, 0) > 0 \
               AND to_char(tx_date AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM') = $2 ORDER BY tx_date, tx_id) t",
            &[util::opt(&auth.tenant_id), util::opt(period)],
        )
        .await?
    } else if !requested_periods.is_empty() {
        let list = format!("{{{}}}", requested_periods.join(","));
        util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT tx_id, warehouse_id, COALESCE(tx_amount, 0)::text AS tx_amount, \
                 to_char(tx_date AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM') AS period_key, \
                 to_char(tx_date AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD') AS tx_day \
             FROM wm_material_stock_tx WHERE tenant_id = $1 AND COALESCE(del_flag, '0') = '0' \
               AND tx_flag < 0 AND COALESCE(posted, 0) = 0 AND COALESCE(tx_amount, 0) > 0 \
               AND to_char(tx_date AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM') = ANY(CAST($2 AS text[])) ORDER BY tx_date, tx_id) t",
            &[util::opt(&auth.tenant_id), util::opt(&list)],
        )
        .await?
    } else if split_by_period {
        util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT tx_id, warehouse_id, COALESCE(tx_amount, 0)::text AS tx_amount, \
                 to_char(tx_date AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM') AS period_key, \
                 to_char(tx_date AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD') AS tx_day \
             FROM wm_material_stock_tx WHERE tenant_id = $1 AND COALESCE(del_flag, '0') = '0' \
               AND tx_flag < 0 AND COALESCE(posted, 0) = 0 AND COALESCE(tx_amount, 0) > 0 ORDER BY tx_date, tx_id) t",
            &[util::opt(&auth.tenant_id)],
        )
        .await?
    } else {
        util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT tx_id, warehouse_id, COALESCE(tx_amount, 0)::text AS tx_amount, \
                 to_char(tx_date AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM') AS period_key, \
                 to_char(tx_date AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD') AS tx_day \
             FROM wm_material_stock_tx WHERE tenant_id = $1 AND COALESCE(del_flag, '0') = '0' \
               AND tx_flag < 0 AND COALESCE(posted, 0) = 0 AND COALESCE(tx_amount, 0) > 0) t",
            &[util::opt(&auth.tenant_id)],
        )
        .await?
    };
    if rows.is_empty() {
        tx.commit().await?;
        return Ok(Json(ApiEnvelope::ok(json!({
            "created": false,
            "txCount": 0,
            "amount": "0.00",
            "message": "no unposted outbound transactions",
            "vouchers": [],
        }))));
    }
    let legacy_period_key = if legacy_mode { date[..7].to_string() } else { String::new() };
    let mut groups: std::collections::BTreeMap<String, Vec<Value>> = std::collections::BTreeMap::new();
    for row in rows {
        let key = if legacy_mode {
            legacy_period_key.clone()
        } else {
            row.get("period_key").and_then(Value::as_str).unwrap_or("").to_string()
        };
        groups.entry(key).or_default().push(row);
    }
    let rules = load_cost_rules(conn, &auth.tenant_id).await?;
    let mut vouchers: Vec<Value> = Vec::new();
    let mut grand_tx_count: i64 = 0;
    let mut grand_cents: i128 = 0;
    for (period_key, group_rows) in groups {
        let Some((fiscal_year, period_no)) = parse_period_key(&period_key) else {
            return Err(util::bad(locale, "bill.line_invalid"));
        };
        let Some(period) = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT period_id, fiscal_year, period_no, status FROM gl_period \
             WHERE fiscal_year = CAST($1 AS int) AND period_no = CAST($2 AS int) AND del_flag = '0' LIMIT 1) t",
            &[util::opt(fiscal_year), util::opt(period_no)],
        )
        .await?
        else {
            return Err(util::not_found(locale, "fin.period_not_found"));
        };
        if period.get("status").and_then(Value::as_str) != Some("OPEN") {
            return Err(util::bad(locale, "fin.period_closed"));
        }
        let period_id = period.get("period_id").and_then(util::value_as_i64).unwrap_or(0);
        let voucher_date = if legacy_mode {
            date.clone()
        } else {
            group_rows
                .iter()
                .filter_map(|row| row.get("tx_day").and_then(Value::as_str).map(str::to_string))
                .max()
                .unwrap_or_else(|| date.clone())
        };
        if !util::valid_date(&voucher_date) {
            return Err(util::bad(locale, "bill.line_invalid"));
        }
        let mut debit_totals: std::collections::BTreeMap<String, i128> = std::collections::BTreeMap::new();
        let mut credit_totals: std::collections::BTreeMap<String, i128> = std::collections::BTreeMap::new();
        let mut tx_ids: Vec<i64> = Vec::new();
        let mut group_cents: i128 = 0;
        for row in &group_rows {
            let tx_id = row.get("tx_id").and_then(util::value_as_i64).unwrap_or(0);
            let warehouse_id = row.get("warehouse_id").and_then(util::value_as_i64).unwrap_or(0);
            let cents = row
                .get("tx_amount")
                .and_then(Value::as_str)
                .and_then(|text| util::parse_scaled(text, 2))
                .unwrap_or(0);
            if tx_id <= 0 || cents <= 0 {
                continue;
            }
            let (debit_code, credit_code) = pick_cost_accounts(&rules, warehouse_id);
            *debit_totals.entry(debit_code).or_insert(0) += cents;
            *credit_totals.entry(credit_code).or_insert(0) += cents;
            tx_ids.push(tx_id);
            group_cents += cents;
        }
        if tx_ids.is_empty() || group_cents <= 0 {
            continue;
        }
        let amount_str = util::cents_str(group_cents as i64);
        let compact: String = voucher_date.chars().filter(|c| *c != '-').collect();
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
        let remark = format!("销售成本结转 {fiscal_year}-{period_no:02}");
        let voucher_id = util::next_id(conn, "gl_voucher", "voucher_id").await?;
        util::exec(
            conn,
            "INSERT INTO gl_voucher (voucher_id, tenant_id, voucher_no, voucher_word, voucher_date, period_id, voucher_source, source_id, source_no, \
                 total_debit, total_credit, currency, status, posted_by, posted_time, remark, create_by, create_time, update_time) \
             VALUES (CAST($1 AS bigint), $2, $3, '记', CAST($4 AS date), CAST($5 AS bigint), 'COST_CARRYOVER', CAST($5 AS bigint), $6, \
                 CAST($7 AS numeric), CAST($7 AS numeric), 'CNY', 'POSTED', CAST($8 AS bigint), now(), $9, CAST($8 AS bigint), now(), now())",
            &[
                util::opt(voucher_id),
                util::opt(&auth.tenant_id),
                util::opt(&voucher_no),
                util::opt(&voucher_date),
                util::opt(period_id),
                util::opt(format!("{fiscal_year}-{period_no:02}")),
                util::opt(&amount_str),
                util::opt(auth.user_id),
                util::opt(&remark),
            ],
        )
        .await?;
        let mut line_id = util::next_id(conn, "gl_voucher_line", "line_id").await?;
        let mut line_no: i64 = 0;
        let mut line_views: Vec<Value> = Vec::new();
        for (code, cents) in &debit_totals {
            let Some(acc) = account_by_code(conn, code, &auth.tenant_id).await? else {
                return Err(util::not_found(locale, "fin.account_not_found"));
            };
            line_no += 10;
            let amount = util::cents_str(*cents as i64);
            util::exec(
                conn,
                "INSERT INTO gl_voucher_line (line_id, tenant_id, voucher_id, line_no, account_id, account_code, account_name, \
                     summary, debit, credit, currency, amount_currency, exchange_rate, open_item, cleared, sort_order, create_time, update_time) \
                 VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS int), CAST($5 AS bigint), $6, $7, $8, \
                     CAST($9 AS numeric), 0, 'CNY', CAST($9 AS numeric), 1, '0', '0', CAST($4 AS int), now(), now())",
                &[
                    util::opt(line_id),
                    util::opt(&auth.tenant_id),
                    util::opt(voucher_id),
                    util::opt(line_no),
                    util::opt(acc.0),
                    util::opt(&acc.1),
                    util::opt(&acc.2),
                    util::opt(&remark),
                    util::opt(&amount),
                ],
            )
            .await?;
            line_views.push(json!({"accountCode": acc.1, "accountName": acc.2, "debit": amount, "credit": "0.00"}));
            line_id += 1;
        }
        for (code, cents) in &credit_totals {
            let Some(acc) = account_by_code(conn, code, &auth.tenant_id).await? else {
                return Err(util::not_found(locale, "fin.account_not_found"));
            };
            line_no += 10;
            let amount = util::cents_str(*cents as i64);
            util::exec(
                conn,
                "INSERT INTO gl_voucher_line (line_id, tenant_id, voucher_id, line_no, account_id, account_code, account_name, \
                     summary, debit, credit, currency, amount_currency, exchange_rate, open_item, cleared, sort_order, create_time, update_time) \
                 VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS int), CAST($5 AS bigint), $6, $7, $8, \
                     0, CAST($9 AS numeric), 'CNY', CAST($9 AS numeric), 1, '0', '0', CAST($4 AS int), now(), now())",
                &[
                    util::opt(line_id),
                    util::opt(&auth.tenant_id),
                    util::opt(voucher_id),
                    util::opt(line_no),
                    util::opt(acc.0),
                    util::opt(&acc.1),
                    util::opt(&acc.2),
                    util::opt(&remark),
                    util::opt(&amount),
                ],
            )
            .await?;
            line_views.push(json!({"accountCode": acc.1, "accountName": acc.2, "debit": "0.00", "credit": amount}));
            line_id += 1;
        }
        let id_list = format!("{{{}}}", tx_ids.iter().map(|id| id.to_string()).collect::<Vec<_>>().join(","));
        util::exec(
            conn,
            "UPDATE wm_material_stock_tx SET posted = 1, posted_voucher_no = $2, posting_group_id = CAST($3 AS bigint), update_time = now() \
             WHERE tenant_id = $1 AND tx_id = ANY(CAST($4 AS bigint[])) AND COALESCE(posted, 0) = 0",
            &[
                util::opt(&auth.tenant_id),
                util::opt(&voucher_no),
                util::opt(voucher_id),
                util::opt(&id_list),
            ],
        )
        .await?;
        for (code, _) in &debit_totals {
            if let Some(acc) = account_by_code(conn, code, &auth.tenant_id).await? {
                recalc_account(conn, period_id, acc.0, &auth.tenant_id).await?;
            }
        }
        for (code, _) in &credit_totals {
            if let Some(acc) = account_by_code(conn, code, &auth.tenant_id).await? {
                recalc_account(conn, period_id, acc.0, &auth.tenant_id).await?;
            }
        }
        let debit_codes: Vec<String> = debit_totals.keys().cloned().collect();
        let credit_codes: Vec<String> = credit_totals.keys().cloned().collect();
        grand_tx_count += tx_ids.len() as i64;
        grand_cents += group_cents;
        vouchers.push(json!({
            "voucherId": voucher_id,
            "voucherNo": voucher_no,
            "voucherDate": voucher_date,
            "periodId": period_id,
            "period": period_key,
            "txCount": tx_ids.len(),
            "amount": amount_str,
            "debitAccount": debit_codes.join(","),
            "creditAccount": credit_codes.join(","),
            "lines": line_views,
        }));
    }
    tx.commit().await?;
    if vouchers.is_empty() {
        return Ok(Json(ApiEnvelope::ok(json!({
            "created": false,
            "txCount": 0,
            "amount": "0.00",
            "message": "no unposted outbound transactions",
            "vouchers": [],
        }))));
    }
    let grand_amount = util::cents_str(grand_cents as i64);
    let first = &vouchers[0];
    let mut response = json!({
        "created": true,
        "vouchers": vouchers,
        "voucherCount": vouchers.len(),
        "txCount": grand_tx_count,
        "amount": grand_amount,
        "splitByPeriod": split_by_period || !requested_periods.is_empty(),
    });
    if let Some(obj) = response.as_object_mut() {
        if vouchers.len() == 1 {
            for (key, value) in [
                ("voucherId", first.get("voucherId").cloned().unwrap_or(Value::Null)),
                ("voucherNo", first.get("voucherNo").cloned().unwrap_or(Value::Null)),
                ("voucherDate", first.get("voucherDate").cloned().unwrap_or(Value::Null)),
                ("periodId", first.get("periodId").cloned().unwrap_or(Value::Null)),
                ("debitAccount", first.get("debitAccount").cloned().unwrap_or(Value::Null)),
                ("creditAccount", first.get("creditAccount").cloned().unwrap_or(Value::Null)),
            ] {
                obj.insert(key.to_string(), value);
            }
        }
    }
    Ok(Json(ApiEnvelope::ok(response)))
}

// ---------------------------------------------------------------------------
// Day 102：成本结转科目规则（按仓库/默认配置借贷科目）
// ---------------------------------------------------------------------------

const COST_RULE_SELECT: &str = "SELECT row_to_json(t)::text FROM (SELECT r.rule_id, r.rule_name, r.warehouse_id, \
    w.warehouse_name, r.debit_account_code, r.credit_account_code, r.enabled, r.remark, r.create_time, r.update_time \
    FROM fin_cost_account_rule r LEFT JOIN wm_warehouse w ON w.warehouse_id = r.warehouse_id AND w.tenant_id = r.tenant_id \
    WHERE r.tenant_id = $1 AND r.del_flag = '0' ORDER BY r.rule_id) t";

pub async fn cost_account_rule_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, COST_RULE_SELECT, &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "rows": rows, "total": rows.len() }))))
}

pub async fn cost_account_rule_create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let debit = text_of(&body, "debitAccount").or_else(|| text_of(&body, "debitAccountCode")).unwrap_or_else(|| "6401".to_string());
    let credit = text_of(&body, "creditAccount").or_else(|| text_of(&body, "creditAccountCode")).unwrap_or_else(|| "1405".to_string());
    let warehouse_id = parse_i64_of(&body, "warehouseId");
    let rule_name = text_of(&body, "ruleName").or_else(|| text_of(&body, "name"));
    let remark = text_of(&body, "remark");
    let enabled = body
        .get("enabled")
        .and_then(Value::as_bool)
        .unwrap_or_else(|| !matches!(body.get("enabled"), Some(Value::String(text)) if text == "false"));
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    if account_by_code(conn, &debit, &auth.tenant_id).await?.is_none()
        || account_by_code(conn, &credit, &auth.tenant_id).await?.is_none()
    {
        return Err(util::not_found(locale, "fin.account_not_found"));
    }
    let existing = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT rule_id FROM fin_cost_account_rule \
         WHERE tenant_id = $1 AND del_flag = '0' AND COALESCE(warehouse_id, 0) = COALESCE(CAST($2 AS bigint), 0) LIMIT 1) t",
        &[util::opt(&auth.tenant_id), warehouse_id.map(|id| id.to_string())],
    )
    .await?;
    let enabled_lit = if enabled { "true" } else { "false" };
    let rule_id = if let Some(row) = existing {
        let rule_id = row.get("rule_id").and_then(util::value_as_i64).unwrap_or(0);
        let sql = format!(
            "UPDATE fin_cost_account_rule SET rule_name = COALESCE($2, rule_name), debit_account_code = $3, credit_account_code = $4, \
                 enabled = {enabled_lit}, remark = COALESCE($5, remark), update_by = CAST($6 AS bigint), update_time = now() \
             WHERE rule_id = CAST($1 AS bigint)"
        );
        util::exec(
            conn,
            &sql,
            &[
                util::opt(rule_id),
                rule_name,
                util::opt(&debit),
                util::opt(&credit),
                remark,
                util::opt(auth.user_id),
            ],
        )
        .await?;
        rule_id
    } else {
        let rule_id = util::next_id(conn, "fin_cost_account_rule", "rule_id").await?;
        let sql = format!(
            "INSERT INTO fin_cost_account_rule (rule_id, tenant_id, rule_name, warehouse_id, debit_account_code, credit_account_code, enabled, remark, create_by, update_by) \
             VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, $6, {enabled_lit}, $7, CAST($8 AS bigint), CAST($8 AS bigint))"
        );
        util::exec(
            conn,
            &sql,
            &[
                util::opt(rule_id),
                util::opt(&auth.tenant_id),
                rule_name,
                warehouse_id.map(|id| id.to_string()),
                util::opt(&debit),
                util::opt(&credit),
                remark,
                util::opt(auth.user_id),
            ],
        )
        .await?;
        rule_id
    };
    let rows = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT r.rule_id, r.rule_name, r.warehouse_id, w.warehouse_name, r.debit_account_code, \
             r.credit_account_code, r.enabled, r.remark, r.create_time, r.update_time FROM fin_cost_account_rule r \
             LEFT JOIN wm_warehouse w ON w.warehouse_id = r.warehouse_id AND w.tenant_id = r.tenant_id \
             WHERE r.tenant_id = $1 AND r.del_flag = '0' AND r.rule_id = CAST($2 AS bigint)) t",
        &[util::opt(&auth.tenant_id), util::opt(rule_id)],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(rows.into_iter().next().unwrap_or_else(|| json!({"rule_id": rule_id})))))
}

pub async fn cost_account_rule_remove(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(rule_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let affected = util::exec(
        &mut conn,
        "UPDATE fin_cost_account_rule SET del_flag = '1', update_time = now() \
         WHERE rule_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[util::opt(rule_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    if affected == 0 {
        return Err(util::not_found(locale, "bill.not_found"));
    }
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": 1 }))))
}
