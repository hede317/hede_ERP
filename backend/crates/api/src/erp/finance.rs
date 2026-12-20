//! 财务闭环（总账）：会计科目、会计期间、记账凭证（草稿/过账/反过账）、
//! 收款单（自动生成并过账凭证）、试算平衡、资产负债表、利润表。
//!
//! 金额计算全部在 PostgreSQL 的 NUMERIC 上完成（精确十进制），
//! Rust 侧只在构造校验时用“分”为单位的整数做借贷平衡判断。

use std::collections::HashMap;

use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use chrono::Utc;
use hede_ERP_common::i18n::{t, Locale};
use hede_ERP_common::{ApiEnvelope, AppError, PageData};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::{PgConnection, Row};

use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;

// ---------------------------------------------------------------------------
// 基础工具
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
pub struct LangQuery {
    pub lang: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PageQuery {
    pub lang: Option<String>,
    pub page: Option<i64>,
    #[serde(alias = "pageNum")]
    pub page_num: Option<i64>,
    pub page_size: Option<i64>,
    pub keyword: Option<String>,
    pub status: Option<String>,
    pub direction: Option<String>,
    pub period_id: Option<i64>,
    pub fiscal_year: Option<i32>,
    pub period_no: Option<i32>,
}

fn bad(locale: Locale, key: &str) -> ApiError {
    ApiError::from(AppError::BadRequest(t(locale, key).to_string()))
}

fn not_found(locale: Locale, key: &str) -> ApiError {
    ApiError::from(AppError::NotFound(t(locale, key).to_string()))
}

fn opt(value: impl ToString) -> Option<String> {
    Some(value.to_string())
}

fn parse_decimal_str(raw: &str) -> Option<i64> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let negative = s.starts_with('-');
    let unsigned = s.trim_start_matches(['-', '+']);
    let mut parts = unsigned.split('.');
    let whole = parts.next()?;
    let frac = parts.next().unwrap_or("0");
    if parts.next().is_some() {
        return None;
    }
    if whole.is_empty() && frac.is_empty() {
        return None;
    }
    if !whole.chars().all(|c| c.is_ascii_digit()) || !frac.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let whole_value: i64 = if whole.is_empty() { 0 } else { whole.parse().ok()? };
    let mut frac_text: String = frac.chars().take(2).collect();
    while frac_text.len() < 2 {
        frac_text.push('0');
    }
    let frac_value: i64 = frac_text.parse().ok()?;
    let cents = whole_value.checked_mul(100)?.checked_add(frac_value)?;
    Some(if negative { -cents } else { cents })
}

/// 从 JSON 数字或字符串解析为“分”。
fn cents_from_value(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => parse_decimal_str(&number.to_string()),
        Value::String(text) => parse_decimal_str(text),
        _ => None,
    }
}

fn cents_from_json_lossy(value: &Value) -> i64 {
    cents_from_value(value).unwrap_or(0)
}

/// “分”格式化为两位小数字符串。
fn format_cents(cents: i64) -> String {
    if cents < 0 {
        format!("-{}.{:02}", (-cents) / 100, (-cents) % 100)
    } else {
        format!("{}.{:02}", cents / 100, cents % 100)
    }
}

fn cents_json(cents: i64) -> Value {
    Value::String(format_cents(cents))
}

async fn rows(
    conn: &mut PgConnection,
    sql: &str,
    binds: &[Option<String>],
) -> Result<Vec<Value>, sqlx::Error> {
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql.to_string()));
    for bind in binds {
        query = query.bind(bind.clone());
    }
    let result = query.fetch_all(&mut *conn).await?;
    Ok(result
        .into_iter()
        .filter_map(|row| row.try_get::<String, _>(0).ok())
        .filter_map(|text| serde_json::from_str::<Value>(&text).ok())
        .collect())
}

async fn one(
    conn: &mut PgConnection,
    sql: &str,
    binds: &[Option<String>],
) -> Result<Option<Value>, sqlx::Error> {
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql.to_string()));
    for bind in binds {
        query = query.bind(bind.clone());
    }
    let result = query.fetch_optional(&mut *conn).await?;
    Ok(result.and_then(|row| {
        row.try_get::<String, _>(0)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
    }))
}

async fn scalar(
    conn: &mut PgConnection,
    sql: &str,
    binds: &[Option<String>],
) -> Result<Option<String>, sqlx::Error> {
    let mut query = sqlx::query_scalar::<_, Option<String>>(sqlx::AssertSqlSafe(sql.to_string()));
    for bind in binds {
        query = query.bind(bind.clone());
    }
    let result = query.fetch_optional(&mut *conn).await?;
    Ok(result.flatten())
}

async fn exec(
    conn: &mut PgConnection,
    sql: &str,
    binds: &[Option<String>],
) -> Result<u64, sqlx::Error> {
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql.to_string()));
    for bind in binds {
        query = query.bind(bind.clone());
    }
    Ok(query.execute(&mut *conn).await?.rows_affected())
}

async fn next_id(conn: &mut PgConnection, table: &str, pk: &str) -> Result<i64, sqlx::Error> {
    let sql = format!("SELECT (COALESCE(MAX(\"{pk}\"), 0) + 1)::text FROM \"{table}\"");
    let text = scalar(conn, &sql, &[]).await?.unwrap_or_else(|| "1".to_string());
    Ok(text.parse::<i64>().unwrap_or(1))
}

// ---------------------------------------------------------------------------
// 会计科目
// ---------------------------------------------------------------------------

const ACCOUNT_SELECT: &str = "SELECT row_to_json(t)::text FROM ( \
    SELECT a.account_id, a.account_code, COALESCE(i.text, a.account_name) AS account_name, \
           a.account_name AS account_name_zh, a.account_type, a.balance_dir, a.parent_id, \
           a.level_num, a.is_leaf, a.status, a.currency \
    FROM gl_account a \
    LEFT JOIN sys_i18n_entry i ON i.namespace = 'account' AND i.entity_key = a.account_code AND i.locale = $1 \
    WHERE a.del_flag = '0' AND (CAST($2 AS text) IS NULL OR a.account_id = CAST(CAST($2 AS text) AS bigint)) \
    ORDER BY a.account_code) t";

async fn find_account(conn: &mut PgConnection, locale: Locale, account_id: i64) -> Result<Option<Value>, sqlx::Error> {
    one(conn, ACCOUNT_SELECT, &[opt(locale.code()), opt(account_id)]).await
}

pub async fn list_accounts(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<LangQuery>,
) -> ApiResult<Vec<Value>> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let items = rows(&mut conn, ACCOUNT_SELECT, &[opt(locale.code()), None]).await?;
    Ok(Json(ApiEnvelope::ok(items)))
}

pub async fn create_account(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<LangQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let code = body
        .get("accountCode")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let name = body
        .get("name")
        .or_else(|| body.get("accountName"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let account_type = body
        .get("accountType")
        .and_then(Value::as_str)
        .unwrap_or("ASSET")
        .to_ascii_uppercase();
    let balance_dir = body
        .get("balanceDir")
        .and_then(Value::as_str)
        .map(|value| value.to_ascii_uppercase())
        .unwrap_or_else(|| {
            if matches!(account_type.as_str(), "LIABILITY" | "EQUITY" | "INCOME") {
                "CREDIT".to_string()
            } else {
                "DEBIT".to_string()
            }
        });
    let currency = body
        .get("currency")
        .and_then(Value::as_str)
        .unwrap_or("CNY")
        .to_string();
    if code.is_empty() || name.is_empty() {
        return Err(bad(locale, "gen.write_empty"));
    }
    if !matches!(
        account_type.as_str(),
        "ASSET" | "LIABILITY" | "EQUITY" | "COST" | "INCOME" | "EXPENSE"
    ) {
        return Err(bad(locale, "fin.account_code_dup"));
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let existing = scalar(
        conn,
        "SELECT 1::text FROM gl_account WHERE account_code = $1 AND del_flag = '0' LIMIT 1",
        &[opt(&code)],
    )
    .await?;
    if existing.is_some() {
        return Err(bad(locale, "fin.account_code_dup"));
    }
    let parent_id: i64 = body
        .get("parentId")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let level_num = if parent_id > 0 { 2 } else { 1 };
    let account_id = next_id(conn, "gl_account", "account_id").await?;
    exec(
        conn,
        "INSERT INTO gl_account (account_id, tenant_id, account_code, account_name, account_type, balance_dir, parent_id, level_num, is_leaf, status, currency) \
         VALUES (CAST($1 AS bigint), $9, $2, $3, $4, $5, CAST($6 AS bigint), CAST($7 AS int), '1', '0', $8)",
        &[opt(account_id), opt(&code), opt(&name), opt(&account_type), opt(&balance_dir), opt(parent_id), opt(level_num), opt(&currency), opt(&auth.tenant_id)],
    )
    .await?;
    for item in Locale::ALL {
        exec(
            conn,
            "INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES ('account', $1, $2, $3) \
             ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text",
            &[opt(&code), opt(item.code()), opt(&name)],
        )
        .await?;
    }
    tx.commit().await?;
    let mut conn = state.pool.acquire().await?;
    match find_account(&mut conn, locale, account_id).await? {
        Some(created) => Ok(Json(ApiEnvelope::ok(created))),
        None => Err(not_found(locale, "fin.account_not_found")),
    }
}

pub async fn update_account(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(account_id): Path<i64>,
    Query(query): Query<LangQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(current) = find_account(conn, locale, account_id).await? else {
        return Err(not_found(locale, "fin.account_not_found"));
    };
    let code = current
        .get("account_code")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut sets: Vec<String> = Vec::new();
    let mut binds: Vec<Option<String>> = Vec::new();
    if let Some(name) = body.get("name").or_else(|| body.get("accountName")).and_then(Value::as_str) {
        binds.push(opt(name));
        sets.push(format!("account_name = ${}", binds.len()));
        exec(
            conn,
            "INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES ('account', $1, $2, $3) \
             ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text",
            &[opt(&code), opt(locale.code()), opt(name)],
        )
        .await?;
    }
    if let Some(status) = body.get("status").and_then(Value::as_str) {
        binds.push(opt(status));
        sets.push(format!("status = ${}", binds.len()));
    }
    if let Some(dir) = body.get("balanceDir").and_then(Value::as_str) {
        binds.push(opt(dir.to_ascii_uppercase()));
        sets.push(format!("balance_dir = ${}", binds.len()));
    }
    if !sets.is_empty() {
        binds.push(opt(account_id));
        let sql = format!(
            "UPDATE gl_account SET {} WHERE account_id = CAST(${} AS bigint)",
            sets.join(", "),
            binds.len()
        );
        exec(conn, &sql, &binds).await?;
    }
    tx.commit().await?;
    let mut conn = state.pool.acquire().await?;
    match find_account(&mut conn, locale, account_id).await? {
        Some(updated) => Ok(Json(ApiEnvelope::ok(updated))),
        None => Err(not_found(locale, "fin.account_not_found")),
    }
}

pub async fn delete_account(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(account_id): Path<i64>,
    Query(query): Query<LangQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    if find_account(conn, locale, account_id).await?.is_none() {
        return Err(not_found(locale, "fin.account_not_found"));
    }
    let children = scalar(
        conn,
        "SELECT COUNT(*)::text FROM gl_account WHERE parent_id = CAST($1 AS bigint) AND del_flag = '0'",
        &[opt(account_id)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    if children != "0" {
        return Err(bad(locale, "fin.account_has_children"));
    }
    let used = scalar(
        conn,
        "SELECT COUNT(*)::text FROM gl_voucher_line WHERE account_id = CAST($1 AS bigint) AND del_flag = '0'",
        &[opt(account_id)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    if used != "0" {
        return Err(bad(locale, "fin.account_used"));
    }
    // 已确认无凭证分录、无下级科目引用：物理删除科目，释放 (account_code, tenant_id) 唯一索引，
    // 否则软删后同编码无法再次新建；同时清理该科目的多语言词条。
    let code = find_account(conn, locale, account_id)
        .await?
        .and_then(|row| row.get("account_code").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default();
    exec(
        conn,
        "DELETE FROM gl_account WHERE account_id = CAST($1 AS bigint)",
        &[opt(account_id)],
    )
    .await?;
    if !code.is_empty() {
        exec(
            conn,
            "DELETE FROM sys_i18n_entry WHERE namespace = 'account' AND entity_key = $1",
            &[opt(&code)],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": 1}))))
}

// ---------------------------------------------------------------------------
// 会计期间
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Period {
    period_id: i64,
    fiscal_year: i32,
    period_no: i32,
    start_date: String,
    end_date: String,
    status: String,
}

fn period_from_value(value: &Value) -> Period {
    Period {
        period_id: value.get("period_id").and_then(Value::as_i64).unwrap_or(0),
        fiscal_year: value.get("fiscal_year").and_then(Value::as_i64).unwrap_or(0) as i32,
        period_no: value.get("period_no").and_then(Value::as_i64).unwrap_or(0) as i32,
        start_date: value
            .get("start_date")
            .and_then(Value::as_str)
            .unwrap_or("")
            .chars()
            .take(10)
            .collect(),
        end_date: value
            .get("end_date")
            .and_then(Value::as_str)
            .unwrap_or("")
            .chars()
            .take(10)
            .collect(),
        status: value
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("OPEN")
            .to_string(),
    }
}

async fn period_by_date(conn: &mut PgConnection, date: &str) -> Result<Option<Period>, sqlx::Error> {
    let found = one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT period_id, fiscal_year, period_no, start_date, end_date, status \
         FROM gl_period WHERE del_flag = '0' AND CAST($1 AS date) BETWEEN start_date AND end_date LIMIT 1) t",
        &[opt(date)],
    )
    .await?;
    Ok(found.as_ref().map(period_from_value))
}

async fn period_by_id(conn: &mut PgConnection, period_id: i64) -> Result<Option<Period>, sqlx::Error> {
    let found = one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT period_id, fiscal_year, period_no, start_date, end_date, status \
         FROM gl_period WHERE del_flag = '0' AND period_id = CAST($1 AS bigint) LIMIT 1) t",
        &[opt(period_id)],
    )
    .await?;
    Ok(found.as_ref().map(period_from_value))
}

async fn pick_period(
    conn: &mut PgConnection,
    fiscal_year: Option<i32>,
    period_no: Option<i32>,
) -> Result<Option<Period>, sqlx::Error> {
    let found = match (fiscal_year, period_no) {
        (Some(year), Some(no)) => {
            one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT period_id, fiscal_year, period_no, start_date, end_date, status \
                 FROM gl_period WHERE del_flag = '0' AND fiscal_year = CAST($1 AS int) AND period_no = CAST($2 AS int) LIMIT 1) t",
                &[opt(year), opt(no)],
            )
            .await?
        }
        _ => {
            one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT period_id, fiscal_year, period_no, start_date, end_date, status \
                 FROM gl_period WHERE del_flag = '0' \
                 ORDER BY (EXISTS (SELECT 1 FROM gl_voucher v WHERE v.period_id = gl_period.period_id AND v.status = 'POSTED' AND v.del_flag = '0')) DESC, \
                          fiscal_year DESC, period_no DESC LIMIT 1) t",
                &[],
            )
            .await?
        }
    };
    Ok(found.as_ref().map(period_from_value))
}

pub async fn list_periods(
    State(state): State<AppState>,
    Query(query): Query<PageQuery>,
) -> ApiResult<Vec<Value>> {
    let mut conn = state.pool.acquire().await?;
    let items = rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT period_id, fiscal_year, period_no, period_name, start_date, end_date, status \
         FROM gl_period WHERE del_flag = '0' AND (CAST($1 AS text) IS NULL OR fiscal_year = CAST(CAST($1 AS text) AS int)) \
         ORDER BY fiscal_year, period_no) t",
        &[query.fiscal_year.map(|value| value.to_string())],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(items)))
}

// ---------------------------------------------------------------------------
// 记账凭证
// ---------------------------------------------------------------------------

const VOUCHER_SELECT: &str = "SELECT row_to_json(t)::text FROM ( \
    SELECT v.voucher_id, v.voucher_no, v.voucher_word, v.voucher_date, v.period_id, \
           p.fiscal_year, p.period_no, v.voucher_source, v.source_id, v.source_no, \
           v.total_debit, v.total_credit, v.currency, v.status, v.posted_time, v.remark, v.create_time, \
           (SELECT COUNT(*) FROM gl_voucher_line l WHERE l.voucher_id = v.voucher_id AND l.del_flag = '0') AS line_count \
    FROM gl_voucher v LEFT JOIN gl_period p ON p.period_id = v.period_id \
    WHERE v.del_flag = '0' AND (CAST($1 AS text) IS NULL OR v.voucher_id = CAST(CAST($1 AS text) AS bigint)) \
    ORDER BY v.voucher_date DESC, v.voucher_no DESC) t";

async fn voucher_row(conn: &mut PgConnection, voucher_id: i64) -> Result<Option<Value>, sqlx::Error> {
    one(conn, VOUCHER_SELECT, &[opt(voucher_id)]).await
}

async fn voucher_lines(conn: &mut PgConnection, locale: Locale, voucher_id: i64) -> Result<Vec<Value>, sqlx::Error> {
    rows(
        conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT l.line_id, l.line_no, l.account_id, COALESCE(l.account_code, a.account_code) AS account_code, \
                   COALESCE(i.text, a.account_name, l.account_name) AS account_name, \
                   l.summary, l.debit, l.credit, l.partner_type, l.partner_id, l.remark \
            FROM gl_voucher_line l \
            LEFT JOIN gl_account a ON a.account_id = l.account_id \
            LEFT JOIN sys_i18n_entry i ON i.namespace = 'account' \
                 AND i.entity_key = COALESCE(l.account_code, a.account_code) AND i.locale = $2 \
            WHERE l.voucher_id = CAST($1 AS bigint) AND l.del_flag = '0' \
            ORDER BY l.line_no, l.line_id) t",
        &[opt(voucher_id), opt(locale.code())],
    )
    .await
}

pub async fn list_vouchers(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<PageQuery>,
) -> ApiResult<PageData<Value>> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let page = query.page.or(query.page_num).unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).clamp(1, 200);
    let keyword = query.keyword.map(|value| value.trim().to_string()).filter(|value| !value.is_empty());
    let status = query.status.filter(|value| !value.trim().is_empty());
    let period_id = query.period_id;
    let where_sql = "WHERE v.del_flag = '0' \
        AND (CAST($1 AS text) IS NULL OR v.voucher_no ILIKE '%' || CAST($1 AS text) || '%' OR COALESCE(v.remark, '') ILIKE '%' || CAST($1 AS text) || '%' OR COALESCE(v.source_no, '') ILIKE '%' || CAST($1 AS text) || '%') \
        AND (CAST($2 AS text) IS NULL OR v.status = CAST($2 AS text)) \
        AND (CAST($3 AS text) IS NULL OR v.period_id = CAST(CAST($3 AS text) AS bigint))";
    let mut conn = state.pool.acquire().await?;
    let total: i64 = scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM gl_voucher v {where_sql}"),
        &[keyword.clone(), status.clone(), period_id.map(|value| value.to_string())],
    )
    .await?
    .and_then(|text| text.parse::<i64>().ok())
    .unwrap_or(0);
    let sql = format!(
        "SELECT row_to_json(t)::text FROM ( \
           SELECT v.voucher_id, v.voucher_no, v.voucher_word, v.voucher_date, v.period_id, \
                  p.fiscal_year, p.period_no, v.voucher_source, v.source_id, v.source_no, \
                  v.total_debit, v.total_credit, v.currency, v.status, v.posted_time, v.remark, v.create_time, \
                  (SELECT COUNT(*) FROM gl_voucher_line l WHERE l.voucher_id = v.voucher_id AND l.del_flag = '0') AS line_count \
           FROM gl_voucher v LEFT JOIN gl_period p ON p.period_id = v.period_id \
           {where_sql} ORDER BY v.voucher_date DESC, v.voucher_no DESC \
           LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) t"
    );
    let binds = [
        keyword,
        status,
        period_id.map(|value| value.to_string()),
        opt(page_size),
        opt((page - 1) * page_size),
    ];
    let _ = locale;
    let items = rows(&mut conn, &sql, &binds).await?;
    Ok(Json(ApiEnvelope::ok(PageData {
        items,
        total,
        page,
        page_size,
    })))
}

pub async fn get_voucher(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(voucher_id): Path<i64>,
    Query(query): Query<LangQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let Some(mut voucher) = voucher_row(&mut conn, voucher_id).await? else {
        return Err(not_found(locale, "fin.voucher_not_found"));
    };
    let lines = voucher_lines(&mut conn, locale, voucher_id).await?;
    voucher["lines"] = Value::Array(lines);
    Ok(Json(ApiEnvelope::ok(voucher)))
}

struct StoredLine {
    account_id: i64,
    account_code: String,
    account_name: String,
    summary: String,
    debit: i64,
    credit: i64,
}

struct ValidatedVoucher {
    lines: Vec<StoredLine>,
    total_debit: i64,
    total_credit: i64,
}

async fn validate_lines(
    conn: &mut PgConnection,
    locale: Locale,
    lines_value: &Value,
) -> Result<ValidatedVoucher, ApiError> {
    let Some(array) = lines_value.as_array() else {
        return Err(bad(locale, "fin.voucher_empty"));
    };
    if array.len() < 2 {
        return Err(bad(locale, "fin.voucher_empty"));
    }
    let mut lines = Vec::with_capacity(array.len());
    let mut total_debit: i64 = 0;
    let mut total_credit: i64 = 0;
    for item in array {
        let account_id = item
            .get("accountId")
            .and_then(|value| {
                value
                    .as_i64()
                    .or_else(|| value.as_str().and_then(|text| text.trim().parse::<i64>().ok()))
            })
            .ok_or_else(|| bad(locale, "fin.line_account_required"))?;
        let account = one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT account_id, account_code, account_name, status FROM gl_account \
             WHERE account_id = CAST($1 AS bigint) AND del_flag = '0' LIMIT 1) t",
            &[opt(account_id)],
        )
        .await
        .map_err(ApiError::from)?
        .ok_or_else(|| not_found(locale, "fin.account_not_found"))?;
        let debit = item
            .get("debit")
            .and_then(cents_from_value)
            .unwrap_or(0);
        let credit = item
            .get("credit")
            .and_then(cents_from_value)
            .unwrap_or(0);
        if debit < 0 || credit < 0 || (debit > 0 && credit > 0) || (debit == 0 && credit == 0) {
            return Err(bad(locale, "fin.line_amount_invalid"));
        }
        let summary = item
            .get("summary")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        total_debit += debit;
        total_credit += credit;
        lines.push(StoredLine {
            account_id,
            account_code: account
                .get("account_code")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            account_name: account
                .get("account_name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            summary,
            debit,
            credit,
        });
    }
    if total_debit != total_credit {
        return Err(bad(locale, "fin.voucher_unbalanced"));
    }
    if total_debit == 0 {
        return Err(bad(locale, "fin.voucher_zero"));
    }
    Ok(ValidatedVoucher {
        lines,
        total_debit,
        total_credit,
    })
}

#[allow(clippy::too_many_arguments)]
async fn insert_voucher(
    conn: &mut PgConnection,
    locale: Locale,
    voucher_date: &str,
    voucher_word: &str,
    source: &str,
    source_id: Option<i64>,
    source_no: Option<&str>,
    remark: &str,
    validated: &ValidatedVoucher,
    tenant: &str,
) -> Result<(i64, String), ApiError> {
    let period = period_by_date(conn, voucher_date)
        .await?
        .ok_or_else(|| bad(locale, "fin.period_not_found"))?;
    if period.status != "OPEN" {
        return Err(bad(locale, "fin.period_closed"));
    }
    let voucher_id = next_id(conn, "gl_voucher", "voucher_id").await?;
    let compact_date: String = voucher_date.chars().filter(|c| *c != '-').collect();
    let prefix = format!("{voucher_word}-{compact_date}-");
    let seq_text = scalar(
        conn,
        "SELECT (COALESCE(MAX(CAST(SUBSTRING(voucher_no FROM '([0-9]+)$') AS bigint)), 0) + 1)::text \
         FROM gl_voucher WHERE voucher_no LIKE $1 || '%'",
        &[opt(&prefix)],
    )
    .await?
    .unwrap_or_else(|| "1".to_string());
    let seq: i64 = seq_text.parse().unwrap_or(1);
    let voucher_no = format!("{voucher_word}-{compact_date}-{seq:06}");
    exec(
        conn,
        "INSERT INTO gl_voucher (voucher_id, tenant_id, voucher_no, voucher_word, voucher_date, period_id, \
             voucher_source, source_id, source_no, total_debit, total_credit, currency, status, remark, create_by, create_time, update_time) \
         VALUES (CAST($1 AS bigint), $12, $2, $3, CAST($4 AS date), CAST($5 AS bigint), $6, CAST($7 AS bigint), $8, \
             CAST($9 AS numeric), CAST($10 AS numeric), 'CNY', 'DRAFT', $11, 1, now(), now())",
        &[
            opt(voucher_id),
            opt(&voucher_no),
            opt(voucher_word),
            opt(voucher_date),
            opt(period.period_id),
            opt(source),
            source_id.map(|value| value.to_string()),
            source_no.map(|value| value.to_string()),
            opt(format_cents(validated.total_debit)),
            opt(format_cents(validated.total_credit)),
            opt(remark),
            opt(tenant),
        ],
    )
    .await?;

    let mut line_id = next_id(conn, "gl_voucher_line", "line_id").await?;
    for (index, line) in validated.lines.iter().enumerate() {
        let line_no = (index as i64 + 1) * 10;
        let amount_currency = if line.debit > 0 { line.debit } else { line.credit };
        exec(
            conn,
            "INSERT INTO gl_voucher_line (line_id, tenant_id, voucher_id, line_no, account_id, account_code, account_name, \
                 summary, debit, credit, currency, amount_currency, exchange_rate, open_item, cleared, sort_order, create_time, update_time) \
             VALUES (CAST($1 AS bigint), $11, CAST($2 AS bigint), CAST($3 AS int), CAST($4 AS bigint), $5, $6, \
                 $7, CAST($8 AS numeric), CAST($9 AS numeric), 'CNY', CAST($10 AS numeric), 1, '0', '0', CAST($3 AS int), now(), now())",
            &[
                opt(line_id),
                opt(voucher_id),
                opt(line_no),
                opt(line.account_id),
                opt(&line.account_code),
                opt(&line.account_name),
                opt(&line.summary),
                opt(format_cents(line.debit)),
                opt(format_cents(line.credit)),
                opt(format_cents(amount_currency)),
                opt(tenant),
            ],
        )
        .await?;
        line_id += 1;
    }
    Ok((voucher_id, voucher_no))
}

/// 重新汇总某科目在某期间的余额（以已过账凭证分录为唯一数据源）。
async fn recalc_balance(
    conn: &mut PgConnection,
    period_id: i64,
    account_id: i64,
    tenant: &str,
) -> Result<(), sqlx::Error> {
    let sums = one(
        conn,
        "SELECT row_to_json(t)::text FROM ( \
           SELECT COALESCE(SUM(l.debit), 0) AS period_debit, COALESCE(SUM(l.credit), 0) AS period_credit \
           FROM gl_voucher_line l JOIN gl_voucher v ON v.voucher_id = l.voucher_id \
           WHERE v.period_id = CAST($1 AS bigint) AND v.status = 'POSTED' AND v.del_flag = '0' \
             AND l.account_id = CAST($2 AS bigint) AND l.del_flag = '0') t",
        &[opt(period_id), opt(account_id)],
    )
    .await?;
    let Some(sums) = sums else { return Ok(()) };
    let debit = cents_from_json_lossy(sums.get("period_debit").unwrap_or(&Value::Null));
    let credit = cents_from_json_lossy(sums.get("period_credit").unwrap_or(&Value::Null));
    let debit_text = format_cents(debit);
    let credit_text = format_cents(credit);
    let existing = scalar(
        conn,
        "SELECT balance_id::text FROM gl_account_balance WHERE period_id = CAST($1 AS bigint) \
         AND account_id = CAST($2 AS bigint) AND del_flag = '0' LIMIT 1",
        &[opt(period_id), opt(account_id)],
    )
    .await?;
    match existing {
        Some(balance_id) => {
            exec(
                conn,
                "UPDATE gl_account_balance SET period_debit = CAST($2 AS numeric), period_credit = CAST($3 AS numeric), \
                     closing_debit = GREATEST(opening_debit - opening_credit + CAST($2 AS numeric) - CAST($3 AS numeric), 0), \
                     closing_credit = GREATEST(opening_credit - opening_debit - CAST($2 AS numeric) + CAST($3 AS numeric), 0), \
                     version = version + 1, update_time = now() \
                 WHERE balance_id = CAST($1 AS bigint)",
                &[opt(&balance_id), opt(&debit_text), opt(&credit_text)],
            )
            .await?;
        }
        None => {
            let balance_id = next_id(conn, "gl_account_balance", "balance_id").await?;
            exec(
                conn,
                "INSERT INTO gl_account_balance (balance_id, tenant_id, period_id, account_id, opening_debit, opening_credit, \
                     period_debit, period_credit, closing_debit, closing_credit, year_opening_debit, year_opening_credit, create_time, update_time) \
                 VALUES (CAST($1 AS bigint), $6, CAST($2 AS bigint), CAST($3 AS bigint), 0, 0, \
                     CAST($4 AS numeric), CAST($5 AS numeric), \
                     GREATEST(CAST($4 AS numeric) - CAST($5 AS numeric), 0), GREATEST(CAST($5 AS numeric) - CAST($4 AS numeric), 0), 0, 0, now(), now())",
                &[opt(balance_id), opt(period_id), opt(account_id), opt(&debit_text), opt(&credit_text), opt(tenant)],
            )
            .await?;
        }
    }
    Ok(())
}

async fn post_voucher_in_tx(
    conn: &mut PgConnection,
    voucher_id: i64,
    locale: Locale,
    tenant: &str,
) -> Result<(), ApiError> {
    let voucher = voucher_row(conn, voucher_id)
        .await?
        .ok_or_else(|| not_found(locale, "fin.voucher_not_found"))?;
    let status = voucher
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    match status.as_str() {
        "POSTED" => return Err(bad(locale, "fin.voucher_already_posted")),
        "DRAFT" => {}
        _ => return Err(bad(locale, "fin.voucher_posted_locked")),
    }
    let period_id = voucher.get("period_id").and_then(Value::as_i64).unwrap_or(0);
    let period = period_by_id(conn, period_id)
        .await?
        .ok_or_else(|| bad(locale, "fin.period_not_found"))?;
    if period.status != "OPEN" {
        return Err(bad(locale, "fin.period_closed"));
    }
    // 过账前再次校验借贷平衡（防止历史脏数据）
    let totals = one(
        conn,
        "SELECT row_to_json(t)::text FROM ( \
           SELECT COALESCE(SUM(debit), 0) AS total_debit, COALESCE(SUM(credit), 0) AS total_credit, COUNT(*) AS line_count \
           FROM gl_voucher_line WHERE voucher_id = CAST($1 AS bigint) AND del_flag = '0') t",
        &[opt(voucher_id)],
    )
    .await?
    .unwrap_or(Value::Null);
    let total_debit = cents_from_json_lossy(totals.get("total_debit").unwrap_or(&Value::Null));
    let total_credit = cents_from_json_lossy(totals.get("total_credit").unwrap_or(&Value::Null));
    let line_count = totals.get("line_count").and_then(Value::as_i64).unwrap_or(0);
    if line_count < 2 {
        return Err(bad(locale, "fin.voucher_empty"));
    }
    if total_debit != total_credit || total_debit == 0 {
        return Err(bad(locale, "fin.voucher_unbalanced"));
    }
    exec(
        conn,
        "UPDATE gl_voucher SET status = 'POSTED', posted_time = now(), version = version + 1, update_time = now() \
         WHERE voucher_id = CAST($1 AS bigint)",
        &[opt(voucher_id)],
    )
    .await?;
    let accounts = rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT DISTINCT account_id FROM gl_voucher_line \
         WHERE voucher_id = CAST($1 AS bigint) AND del_flag = '0') t",
        &[opt(voucher_id)],
    )
    .await?;
    for item in accounts {
        if let Some(account_id) = item.get("account_id").and_then(Value::as_i64) {
            recalc_balance(conn, period_id, account_id, tenant).await?;
        }
    }
    Ok(())
}

pub async fn create_voucher(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<LangQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let voucher_date = body
        .get("voucherDate")
        .and_then(Value::as_str)
        .map(|value| value.trim().chars().take(10).collect::<String>())
        .unwrap_or_else(|| Utc::now().format("%Y-%m-%d").to_string());
    let voucher_word = body
        .get("voucherWord")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .unwrap_or("J")
        .trim()
        .to_string();
    let remark = body.get("remark").and_then(Value::as_str).unwrap_or("").to_string();
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let validated = validate_lines(conn, locale, body.get("lines").unwrap_or(&Value::Null)).await?;
    let (voucher_id, _no) = insert_voucher(
        conn,
        locale,
        &voucher_date,
        &voucher_word,
        "MANUAL",
        None,
        None,
        &remark,
        &validated,
        &auth.tenant_id,
    )
    .await?;
    tx.commit().await?;
    let mut conn = state.pool.acquire().await?;
    let mut voucher = voucher_row(&mut conn, voucher_id)
        .await?
        .ok_or_else(|| not_found(locale, "fin.voucher_not_found"))?;
    voucher["lines"] = Value::Array(voucher_lines(&mut conn, locale, voucher_id).await?);
    Ok(Json(ApiEnvelope::ok(voucher)))
}

pub async fn update_voucher(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(voucher_id): Path<i64>,
    Query(query): Query<LangQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(voucher) = voucher_row(conn, voucher_id).await? else {
        return Err(not_found(locale, "fin.voucher_not_found"));
    };
    if voucher.get("status").and_then(Value::as_str) != Some("DRAFT") {
        return Err(bad(locale, "fin.voucher_posted_locked"));
    }
    let voucher_date = body
        .get("voucherDate")
        .and_then(Value::as_str)
        .map(|value| value.trim().chars().take(10).collect::<String>())
        .unwrap_or_else(|| {
            voucher
                .get("voucher_date")
                .and_then(Value::as_str)
                .unwrap_or("")
                .chars()
                .take(10)
                .collect()
        });
    let remark = body
        .get("remark")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| {
            voucher
                .get("remark")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        });
    let validated = validate_lines(conn, locale, body.get("lines").unwrap_or(&Value::Null)).await?;
    let period = period_by_date(conn, &voucher_date)
        .await?
        .ok_or_else(|| bad(locale, "fin.period_not_found"))?;
    if period.status != "OPEN" {
        return Err(bad(locale, "fin.period_closed"));
    }
    exec(
        conn,
        "UPDATE gl_voucher SET voucher_date = CAST($2 AS date), period_id = CAST($3 AS bigint), remark = $4, \
             total_debit = CAST($5 AS numeric), total_credit = CAST($6 AS numeric), version = version + 1, update_time = now() \
         WHERE voucher_id = CAST($1 AS bigint)",
        &[
            opt(voucher_id),
            opt(&voucher_date),
            opt(period.period_id),
            opt(&remark),
            opt(format_cents(validated.total_debit)),
            opt(format_cents(validated.total_credit)),
        ],
    )
    .await?;
    exec(
        conn,
        "DELETE FROM gl_voucher_line WHERE voucher_id = CAST($1 AS bigint)",
        &[opt(voucher_id)],
    )
    .await?;
    let mut line_id = next_id(conn, "gl_voucher_line", "line_id").await?;
    for (index, line) in validated.lines.iter().enumerate() {
        let line_no = (index as i64 + 1) * 10;
        let amount_currency = if line.debit > 0 { line.debit } else { line.credit };
        exec(
            conn,
            "INSERT INTO gl_voucher_line (line_id, tenant_id, voucher_id, line_no, account_id, account_code, account_name, \
                 summary, debit, credit, currency, amount_currency, exchange_rate, open_item, cleared, sort_order, create_time, update_time) \
             VALUES (CAST($1 AS bigint), $11, CAST($2 AS bigint), CAST($3 AS int), CAST($4 AS bigint), $5, $6, \
                 $7, CAST($8 AS numeric), CAST($9 AS numeric), 'CNY', CAST($10 AS numeric), 1, '0', '0', CAST($3 AS int), now(), now())",
            &[
                opt(line_id),
                opt(voucher_id),
                opt(line_no),
                opt(line.account_id),
                opt(&line.account_code),
                opt(&line.account_name),
                opt(&line.summary),
                opt(format_cents(line.debit)),
                opt(format_cents(line.credit)),
                opt(format_cents(amount_currency)),
                opt(&auth.tenant_id),
            ],
        )
        .await?;
        line_id += 1;
    }
    tx.commit().await?;
    let mut conn = state.pool.acquire().await?;
    let mut updated = voucher_row(&mut conn, voucher_id)
        .await?
        .ok_or_else(|| not_found(locale, "fin.voucher_not_found"))?;
    updated["lines"] = Value::Array(voucher_lines(&mut conn, locale, voucher_id).await?);
    Ok(Json(ApiEnvelope::ok(updated)))
}

pub async fn post_voucher(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(voucher_id): Path<i64>,
    Query(query): Query<LangQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    post_voucher_in_tx(&mut tx, voucher_id, locale, &auth.tenant_id).await?;
    tx.commit().await?;
    let mut conn = state.pool.acquire().await?;
    let mut voucher = voucher_row(&mut conn, voucher_id)
        .await?
        .ok_or_else(|| not_found(locale, "fin.voucher_not_found"))?;
    voucher["lines"] = Value::Array(voucher_lines(&mut conn, locale, voucher_id).await?);
    voucher["message"] = Value::String(t(locale, "fin.voucher_posted").to_string());
    Ok(Json(ApiEnvelope::ok(voucher)))
}

pub async fn unpost_voucher(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(voucher_id): Path<i64>,
    Query(query): Query<LangQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(voucher) = voucher_row(conn, voucher_id).await? else {
        return Err(not_found(locale, "fin.voucher_not_found"));
    };
    if voucher.get("status").and_then(Value::as_str) != Some("POSTED") {
        return Err(bad(locale, "fin.voucher_not_posted"));
    }
    let period_id = voucher.get("period_id").and_then(Value::as_i64).unwrap_or(0);
    exec(
        conn,
        "UPDATE gl_voucher SET status = 'DRAFT', posted_time = NULL, version = version + 1, update_time = now() \
         WHERE voucher_id = CAST($1 AS bigint)",
        &[opt(voucher_id)],
    )
    .await?;
    let accounts = rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT DISTINCT account_id FROM gl_voucher_line \
         WHERE voucher_id = CAST($1 AS bigint) AND del_flag = '0') t",
        &[opt(voucher_id)],
    )
    .await?;
    for item in accounts {
        if let Some(account_id) = item.get("account_id").and_then(Value::as_i64) {
            recalc_balance(conn, period_id, account_id, &auth.tenant_id).await?;
        }
    }
    tx.commit().await?;
    let mut conn = state.pool.acquire().await?;
    let mut updated = voucher_row(&mut conn, voucher_id)
        .await?
        .ok_or_else(|| not_found(locale, "fin.voucher_not_found"))?;
    updated["lines"] = Value::Array(voucher_lines(&mut conn, locale, voucher_id).await?);
    updated["message"] = Value::String(t(locale, "fin.voucher_unposted").to_string());
    Ok(Json(ApiEnvelope::ok(updated)))
}

pub async fn delete_voucher(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(voucher_id): Path<i64>,
    Query(query): Query<LangQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(voucher) = voucher_row(conn, voucher_id).await? else {
        return Err(not_found(locale, "fin.voucher_not_found"));
    };
    if voucher.get("status").and_then(Value::as_str) != Some("DRAFT") {
        return Err(bad(locale, "fin.voucher_posted_locked"));
    }
    exec(
        conn,
        "UPDATE gl_voucher SET del_flag = '1', update_time = now() WHERE voucher_id = CAST($1 AS bigint)",
        &[opt(voucher_id)],
    )
    .await?;
    exec(
        conn,
        "UPDATE gl_voucher_line SET del_flag = '1', update_time = now() WHERE voucher_id = CAST($1 AS bigint)",
        &[opt(voucher_id)],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": 1}))))
}

// ---------------------------------------------------------------------------
// 科目余额汇总（报表共用）
// ---------------------------------------------------------------------------

struct BalanceAccount {
    account_id: i64,
    account_code: String,
    account_name: String,
    account_type: String,
    opening_net: i64,
    period_debit: i64,
    period_credit: i64,
}

impl BalanceAccount {
    fn closing_net(&self) -> i64 {
        self.opening_net + self.period_debit - self.period_credit
    }
}

async fn balance_accounts(
    conn: &mut PgConnection,
    locale: Locale,
    period_id: i64,
) -> Result<Vec<BalanceAccount>, sqlx::Error> {
    let data = rows(
        conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT a.account_id, a.account_code, COALESCE(i.text, a.account_name) AS account_name, a.account_type, \
                   m.opening_net, m.period_debit, m.period_credit \
            FROM ( \
                SELECT l.account_id, \
                    COALESCE(SUM(CASE WHEN v.voucher_date < p.start_date THEN l.debit - l.credit ELSE 0 END), 0) AS opening_net, \
                    COALESCE(SUM(CASE WHEN v.voucher_date BETWEEN p.start_date AND p.end_date THEN l.debit ELSE 0 END), 0) AS period_debit, \
                    COALESCE(SUM(CASE WHEN v.voucher_date BETWEEN p.start_date AND p.end_date THEN l.credit ELSE 0 END), 0) AS period_credit \
                FROM gl_voucher_line l \
                JOIN gl_voucher v ON v.voucher_id = l.voucher_id AND v.status = 'POSTED' AND v.del_flag = '0' \
                CROSS JOIN (SELECT start_date, end_date FROM gl_period WHERE period_id = CAST($1 AS bigint)) p \
                WHERE l.del_flag = '0' AND v.voucher_date <= (SELECT end_date FROM gl_period WHERE period_id = CAST($1 AS bigint)) \
                GROUP BY l.account_id \
            ) m \
            JOIN gl_account a ON a.account_id = m.account_id AND a.del_flag = '0' \
            LEFT JOIN sys_i18n_entry i ON i.namespace = 'account' AND i.entity_key = a.account_code AND i.locale = $2 \
            ORDER BY a.account_code) t",
        &[opt(period_id), opt(locale.code())],
    )
    .await?;
    Ok(data
        .iter()
        .map(|item| BalanceAccount {
            account_id: item.get("account_id").and_then(Value::as_i64).unwrap_or(0),
            account_code: item
                .get("account_code")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            account_name: item
                .get("account_name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            account_type: item
                .get("account_type")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            opening_net: cents_from_json_lossy(item.get("opening_net").unwrap_or(&Value::Null)),
            period_debit: cents_from_json_lossy(item.get("period_debit").unwrap_or(&Value::Null)),
            period_credit: cents_from_json_lossy(item.get("period_credit").unwrap_or(&Value::Null)),
        })
        .collect())
}

fn period_json(period: &Period) -> Value {
    json!({
        "periodId": period.period_id,
        "fiscalYear": period.fiscal_year,
        "periodNo": period.period_no,
        "startDate": period.start_date,
        "endDate": period.end_date,
        "status": period.status,
    })
}

pub async fn trial_balance(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<PageQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let period = pick_period(&mut conn, query.fiscal_year, query.period_no)
        .await?
        .ok_or_else(|| bad(locale, "fin.period_not_found"))?;
    let accounts = balance_accounts(&mut conn, locale, period.period_id).await?;
    let mut rows_json = Vec::new();
    let mut totals = [0i64; 6];
    for account in &accounts {
        let opening = account.opening_net;
        let closing = account.closing_net();
        if opening == 0 && account.period_debit == 0 && account.period_credit == 0 {
            continue;
        }
        let opening_debit = opening.max(0);
        let opening_credit = (-opening).max(0);
        let closing_debit = closing.max(0);
        let closing_credit = (-closing).max(0);
        let values = [
            opening_debit,
            opening_credit,
            account.period_debit,
            account.period_credit,
            closing_debit,
            closing_credit,
        ];
        for (index, value) in values.iter().enumerate() {
            totals[index] += value;
        }
        rows_json.push(json!({
            "accountId": account.account_id,
            "accountCode": account.account_code,
            "accountName": account.account_name,
            "openingDebit": cents_json(opening_debit),
            "openingCredit": cents_json(opening_credit),
            "periodDebit": cents_json(account.period_debit),
            "periodCredit": cents_json(account.period_credit),
            "closingDebit": cents_json(closing_debit),
            "closingCredit": cents_json(closing_credit),
        }));
    }
    Ok(Json(ApiEnvelope::ok(json!({
        "period": period_json(&period),
        "rows": rows_json,
        "totals": {
            "openingDebit": cents_json(totals[0]),
            "openingCredit": cents_json(totals[1]),
            "periodDebit": cents_json(totals[2]),
            "periodCredit": cents_json(totals[3]),
            "closingDebit": cents_json(totals[4]),
            "closingCredit": cents_json(totals[5]),
        },
        "balanced": totals[2] == totals[3] && totals[4] == totals[5],
        "locale": locale.code(),
    }))))
}

pub async fn balance_sheet(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<PageQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let period = pick_period(&mut conn, query.fiscal_year, query.period_no)
        .await?
        .ok_or_else(|| bad(locale, "fin.period_not_found"))?;
    let accounts = balance_accounts(&mut conn, locale, period.period_id).await?;
    let mut assets = Vec::new();
    let mut liabilities = Vec::new();
    let mut equity = Vec::new();
    let mut assets_total: i64 = 0;
    let mut liabilities_total: i64 = 0;
    let mut equity_total: i64 = 0;
    let mut profit: i64 = 0;
    for account in &accounts {
        let closing = account.closing_net();
        if closing == 0 && account.period_debit == 0 && account.period_credit == 0 {
            continue;
        }
        let row = json!({
            "accountId": account.account_id,
            "accountCode": account.account_code,
            "accountName": account.account_name,
            "amount": cents_json(closing.abs()),
        });
        match account.account_type.as_str() {
            "ASSET" => {
                assets_total += closing;
                let mut row = row;
                row["amount"] = cents_json(closing);
                assets.push(row);
            }
            "LIABILITY" => {
                liabilities_total += -closing;
                let mut row = row;
                row["amount"] = cents_json(-closing);
                liabilities.push(row);
            }
            "EQUITY" => {
                equity_total += -closing;
                let mut row = row;
                row["amount"] = cents_json(-closing);
                equity.push(row);
            }
            "INCOME" | "EXPENSE" | "COST" => {
                profit += -closing;
            }
            _ => {}
        }
    }
    let liabilities_equity_total = liabilities_total + equity_total + profit;
    let difference = assets_total - liabilities_equity_total;
    Ok(Json(ApiEnvelope::ok(json!({
        "period": period_json(&period),
        "assets": {
            "rows": assets,
            "total": cents_json(assets_total),
        },
        "liabilities": {
            "rows": liabilities,
            "total": cents_json(liabilities_total),
        },
        "equity": {
            "rows": equity,
            "total": cents_json(equity_total),
            "currentProfit": cents_json(profit),
        },
        "liabilitiesAndEquityTotal": cents_json(liabilities_equity_total),
        "balanced": difference == 0,
        "difference": cents_json(difference),
        "locale": locale.code(),
    }))))
}

pub async fn income_statement(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<PageQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let period = pick_period(&mut conn, query.fiscal_year, query.period_no)
        .await?
        .ok_or_else(|| bad(locale, "fin.period_not_found"))?;
    let accounts = balance_accounts(&mut conn, locale, period.period_id).await?;
    let mut revenue_rows = Vec::new();
    let mut expense_rows = Vec::new();
    let mut revenue_total: i64 = 0;
    let mut expense_total: i64 = 0;
    for account in &accounts {
        match account.account_type.as_str() {
            "INCOME" => {
                let amount = account.period_credit - account.period_debit;
                if amount == 0 {
                    continue;
                }
                revenue_total += amount;
                revenue_rows.push(json!({
                    "accountId": account.account_id,
                    "accountCode": account.account_code,
                    "accountName": account.account_name,
                    "amount": cents_json(amount),
                }));
            }
            "EXPENSE" | "COST" => {
                let amount = account.period_debit - account.period_credit;
                if amount == 0 {
                    continue;
                }
                expense_total += amount;
                expense_rows.push(json!({
                    "accountId": account.account_id,
                    "accountCode": account.account_code,
                    "accountName": account.account_name,
                    "amount": cents_json(amount),
                }));
            }
            _ => {}
        }
    }
    Ok(Json(ApiEnvelope::ok(json!({
        "period": period_json(&period),
        "revenue": {"rows": revenue_rows, "total": cents_json(revenue_total)},
        "expenses": {"rows": expense_rows, "total": cents_json(expense_total)},
        "netProfit": cents_json(revenue_total - expense_total),
        "locale": locale.code(),
    }))))
}

// ---------------------------------------------------------------------------
// 收款单
// ---------------------------------------------------------------------------

pub async fn list_receipts(
    State(state): State<AppState>,
    Query(query): Query<PageQuery>,
) -> ApiResult<PageData<Value>> {
    let page = query.page.or(query.page_num).unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).clamp(1, 200);
    let keyword = query.keyword.map(|value| value.trim().to_string()).filter(|value| !value.is_empty());
    let direction = query.direction.filter(|value| !value.trim().is_empty());
    let where_sql = "WHERE r.del_flag = '0' \
        AND (CAST($1 AS text) IS NULL OR r.receipt_no ILIKE '%' || CAST($1 AS text) || '%' OR COALESCE(r.payer_name, '') ILIKE '%' || CAST($1 AS text) || '%') \
        AND (CAST($2 AS text) IS NULL OR r.direction = CAST($2 AS text))";
    let mut conn = state.pool.acquire().await?;
    let total: i64 = scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM fin_receipt r {where_sql}"),
        &[keyword.clone(), direction.clone()],
    )
    .await?
    .and_then(|text| text.parse::<i64>().ok())
    .unwrap_or(0);
    let sql = format!(
        "SELECT row_to_json(t)::text FROM ( \
           SELECT r.receipt_id, r.receipt_no, r.receipt_type, TRIM(r.direction) AS direction, r.client_id, r.vendor_id, r.payer_name, \
                  r.amount, r.settled_amount, r.currency, r.status, r.receipt_date, r.remark, r.source, r.create_time, \
                  (SELECT v.voucher_no FROM gl_voucher v WHERE v.source_no = r.receipt_no AND v.voucher_source = 'RECEIPT' AND v.del_flag = '0' ORDER BY v.voucher_id DESC LIMIT 1) AS voucher_no \
           FROM fin_receipt r {where_sql} ORDER BY r.receipt_date DESC, r.receipt_no DESC \
           LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t"
    );
    let binds = [
        keyword,
        direction,
        opt(page_size),
        opt((page - 1) * page_size),
    ];
    let items = rows(&mut conn, &sql, &binds).await?;
    Ok(Json(ApiEnvelope::ok(PageData {
        items,
        total,
        page,
        page_size,
    })))
}

async fn account_by_code(conn: &mut PgConnection, code: &str, tenant: &str) -> Result<Option<(i64, String)>, sqlx::Error> {
    let found = one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT account_id, account_name FROM gl_account \
         WHERE account_code = $1 AND tenant_id = $2 AND del_flag = '0' AND status = '0' LIMIT 1) t",
        &[opt(code), opt(tenant)],
    )
    .await?;
    Ok(found.and_then(|item| {
        Some((
            item.get("account_id").and_then(Value::as_i64)?,
            item.get("account_name").and_then(Value::as_str)?.to_string(),
        ))
    }))
}

pub async fn create_receipt(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<LangQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let amount_cents = body.get("amount").and_then(cents_from_value).unwrap_or(0);
    if amount_cents <= 0 {
        return Err(bad(locale, "fin.amount_invalid"));
    }
    let direction = body
        .get("direction")
        .and_then(Value::as_str)
        .unwrap_or("AR")
        .to_ascii_uppercase();
    if !matches!(direction.as_str(), "AR" | "AP") {
        return Err(bad(locale, "gen.write_empty"));
    }
    let receipt_type = body
        .get("receiptType")
        .and_then(Value::as_str)
        .unwrap_or("BANK")
        .to_ascii_uppercase();
    let receipt_date = body
        .get("receiptDate")
        .and_then(Value::as_str)
        .map(|value| value.trim().chars().take(10).collect::<String>())
        .filter(|value| value.len() == 10)
        .unwrap_or_else(|| Utc::now().format("%Y-%m-%d").to_string());
    let remark = body.get("remark").and_then(Value::as_str).unwrap_or("").to_string();
    let auto_post = body.get("autoPost").and_then(Value::as_bool).unwrap_or(true);

    let client_id = body
        .get("clientId")
        .and_then(|value| value.as_i64().or_else(|| value.as_str().and_then(|text| text.parse::<i64>().ok())));
    let vendor_id = body
        .get("vendorId")
        .and_then(|value| value.as_i64().or_else(|| value.as_str().and_then(|text| text.parse::<i64>().ok())));
    let mut payer_name = body
        .get("payerName")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();

    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;

    if direction == "AR" {
        let Some(client_id) = client_id else {
            return Err(bad(locale, "fin.client_required"));
        };
        let client = one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT client_id, client_name FROM bd_client \
             WHERE client_id = CAST($1 AS bigint) AND del_flag = '0' LIMIT 1) t",
            &[opt(client_id)],
        )
        .await?
        .ok_or_else(|| not_found(locale, "fin.client_not_found"))?;
        if payer_name.is_empty() {
            payer_name = client
                .get("client_name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
        }
    } else if payer_name.is_empty() {
        if let Some(vendor_id) = vendor_id {
            if let Some(vendor) = one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT vendor_name FROM bd_vendor \
                 WHERE vendor_id = CAST($1 AS bigint) AND del_flag = '0' LIMIT 1) t",
                &[opt(vendor_id)],
            )
            .await?
            {
                payer_name = vendor
                    .get("vendor_name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
            }
        }
    }
    if payer_name.is_empty() {
        return Err(bad(locale, "gen.write_empty"));
    }

    let period = period_by_date(conn, &receipt_date)
        .await?
        .ok_or_else(|| bad(locale, "fin.period_not_found"))?;
    if period.status != "OPEN" {
        return Err(bad(locale, "fin.period_closed"));
    }

    let receipt_id = next_id(conn, "fin_receipt", "receipt_id").await?;
    let compact_date: String = receipt_date.chars().filter(|c| *c != '-').collect();
    let receipt_prefix = format!("RC{compact_date}");
    let seq_text = scalar(
        conn,
        "SELECT (COALESCE(MAX(CAST(SUBSTRING(receipt_no FROM LENGTH($1) + 1) AS bigint)), 0) + 1)::text \
         FROM fin_receipt WHERE receipt_no LIKE $1 || '%' \
           AND SUBSTRING(receipt_no FROM LENGTH($1) + 1) ~ '^[0-9]+$'",
        &[opt(&receipt_prefix)],
    )
    .await?
    .unwrap_or_else(|| "1".to_string());
    let seq: i64 = seq_text.parse().unwrap_or(1);
    let receipt_no = format!("{receipt_prefix}{seq:04}");
    let amount_text = format_cents(amount_cents);
    exec(
        conn,
        "INSERT INTO fin_receipt (receipt_id, tenant_id, receipt_no, receipt_type, direction, client_id, vendor_id, payer_name, \
             amount, settled_amount, currency, exchange_rate, source, status, receipt_date, remark, create_by, create_time, update_time) \
         VALUES (CAST($1 AS bigint), $11, $2, $3, $4, CAST($5 AS bigint), CAST($6 AS bigint), $7, \
             CAST($8 AS numeric), 0, 'CNY', 1, 'MANUAL', 'CONFIRMED', CAST($9 AS date), $10, 1, now(), now())",
        &[
            opt(receipt_id),
            opt(&receipt_no),
            opt(&receipt_type),
            opt(&direction),
            client_id.map(|value| value.to_string()),
            vendor_id.map(|value| value.to_string()),
            opt(&payer_name),
            opt(&amount_text),
            opt(&receipt_date),
            opt(&remark),
            opt(&auth.tenant_id),
        ],
    )
    .await?;

    let mut voucher_id: Option<i64> = None;
    let mut voucher_no: Option<String> = None;
    if auto_post {
        let cash_code = if receipt_type == "CASH" { "1001" } else { "1002" };
        let (debit_code, credit_code, partner_type, partner_id) = if direction == "AR" {
            (cash_code, "1122", "CLIENT", client_id)
        } else {
            ("2202", cash_code, "VENDOR", vendor_id)
        };
        let debit_account = account_by_code(conn, debit_code, &auth.tenant_id)
            .await?
            .ok_or_else(|| bad(locale, "fin.posting_account_missing"))?;
        let credit_account = account_by_code(conn, credit_code, &auth.tenant_id)
            .await?
            .ok_or_else(|| bad(locale, "fin.posting_account_missing"))?;
        let summary = format!("{receipt_no} {payer_name}");
        let lines = vec![
            LineSpec {
                account_id: debit_account.0,
                account_code: debit_code.to_string(),
                account_name: debit_account.1,
                summary: summary.clone(),
                debit: amount_cents,
                credit: 0,
                partner_type: Some(partner_type),
                partner_id,
            },
            LineSpec {
                account_id: credit_account.0,
                account_code: credit_code.to_string(),
                account_name: credit_account.1,
                summary,
                debit: 0,
                credit: amount_cents,
                partner_type: Some(partner_type),
                partner_id,
            },
        ];
        let (created_id, created_no) = insert_generated_voucher(
            conn,
            locale,
            &receipt_date,
            "R",
            "RECEIPT",
            Some(receipt_id),
            Some(&receipt_no),
            &if direction == "AR" {
                format!("Receipt {receipt_no} - {payer_name}")
            } else {
                format!("Payment {receipt_no} - {payer_name}")
            },
            &lines,
            auto_post,
            &auth.tenant_id,
        )
        .await?;
        voucher_id = Some(created_id);
        voucher_no = Some(created_no);
    }
    tx.commit().await?;

    let mut conn = state.pool.acquire().await?;
    let receipt = one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT receipt_id, receipt_no, receipt_type, TRIM(direction) AS direction, client_id, vendor_id, \
             payer_name, amount, settled_amount, currency, status, receipt_date, remark, source, create_time \
         FROM fin_receipt WHERE receipt_id = CAST($1 AS bigint)) t",
        &[opt(receipt_id)],
    )
    .await?
    .unwrap_or(Value::Null);
    let mut result = receipt;
    result["voucherId"] = voucher_id.map(|value| json!(value)).unwrap_or(Value::Null);
    result["voucherNo"] = voucher_no.map(Value::String).unwrap_or(Value::Null);
    Ok(Json(ApiEnvelope::ok(result)))
}

struct LineSpec {
    account_id: i64,
    account_code: String,
    account_name: String,
    summary: String,
    debit: i64,
    credit: i64,
    partner_type: Option<&'static str>,
    partner_id: Option<i64>,
}

/// 业务单据（收款单等）自动生成凭证并直接过账。
#[allow(clippy::too_many_arguments)]
async fn insert_generated_voucher(
    conn: &mut PgConnection,
    locale: Locale,
    voucher_date: &str,
    voucher_word: &str,
    source: &str,
    source_id: Option<i64>,
    source_no: Option<&str>,
    remark: &str,
    lines: &[LineSpec],
    post: bool,
    tenant: &str,
) -> Result<(i64, String), ApiError> {
    let period = period_by_date(conn, voucher_date)
        .await?
        .ok_or_else(|| bad(locale, "fin.period_not_found"))?;
    if period.status != "OPEN" {
        return Err(bad(locale, "fin.period_closed"));
    }
    let total_debit: i64 = lines.iter().map(|line| line.debit).sum();
    let total_credit: i64 = lines.iter().map(|line| line.credit).sum();
    let voucher_id = next_id(conn, "gl_voucher", "voucher_id").await?;
    let compact_date: String = voucher_date.chars().filter(|c| *c != '-').collect();
    let prefix = format!("{voucher_word}-{compact_date}-");
    let seq_text = scalar(
        conn,
        "SELECT (COALESCE(MAX(CAST(SUBSTRING(voucher_no FROM '([0-9]+)$') AS bigint)), 0) + 1)::text \
         FROM gl_voucher WHERE voucher_no LIKE $1 || '%'",
        &[opt(&prefix)],
    )
    .await?
    .unwrap_or_else(|| "1".to_string());
    let seq: i64 = seq_text.parse().unwrap_or(1);
    let voucher_no = format!("{voucher_word}-{compact_date}-{seq:06}");
    exec(
        conn,
        "INSERT INTO gl_voucher (voucher_id, tenant_id, voucher_no, voucher_word, voucher_date, period_id, \
             voucher_source, source_id, source_no, total_debit, total_credit, currency, status, remark, create_by, create_time, update_time) \
         VALUES (CAST($1 AS bigint), $12, $2, $3, CAST($4 AS date), CAST($5 AS bigint), $6, CAST($7 AS bigint), $8, \
             CAST($9 AS numeric), CAST($10 AS numeric), 'CNY', 'DRAFT', $11, 1, now(), now())",
        &[
            opt(voucher_id),
            opt(&voucher_no),
            opt(voucher_word),
            opt(voucher_date),
            opt(period.period_id),
            opt(source),
            source_id.map(|value| value.to_string()),
            source_no.map(|value| value.to_string()),
            opt(format_cents(total_debit)),
            opt(format_cents(total_credit)),
            opt(remark),
            opt(tenant),
        ],
    )
    .await?;
    let mut line_id = next_id(conn, "gl_voucher_line", "line_id").await?;
    for (index, line) in lines.iter().enumerate() {
        let line_no = (index as i64 + 1) * 10;
        let amount_currency = if line.debit > 0 { line.debit } else { line.credit };
        exec(
            conn,
            "INSERT INTO gl_voucher_line (line_id, tenant_id, voucher_id, line_no, account_id, account_code, account_name, \
                 summary, debit, credit, currency, amount_currency, exchange_rate, partner_id, partner_type, open_item, cleared, sort_order, create_time, update_time) \
             VALUES (CAST($1 AS bigint), $13, CAST($2 AS bigint), CAST($3 AS int), CAST($4 AS bigint), $5, $6, \
                 $7, CAST($8 AS numeric), CAST($9 AS numeric), 'CNY', CAST($10 AS numeric), 1, CAST($11 AS bigint), $12, '0', '0', CAST($3 AS int), now(), now())",
            &[
                opt(line_id),
                opt(voucher_id),
                opt(line_no),
                opt(line.account_id),
                opt(&line.account_code),
                opt(&line.account_name),
                opt(&line.summary),
                opt(format_cents(line.debit)),
                opt(format_cents(line.credit)),
                opt(format_cents(amount_currency)),
                line.partner_id.map(|value| value.to_string()),
                line.partner_type.map(|value| value.to_string()),
                opt(tenant),
            ],
        )
        .await?;
        line_id += 1;
    }
    if post {
        post_voucher_in_tx(conn, voucher_id, locale, tenant).await?;
    }
    Ok((voucher_id, voucher_no))
}

// 避免未使用告警：保留 HashMap 供后续扩展（科目映射缓存）。
#[allow(dead_code)]
fn _unused(_map: HashMap<String, String>) {}
