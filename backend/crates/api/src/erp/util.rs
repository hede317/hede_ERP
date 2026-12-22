//! 采购 / 仓储 / 生产等业务模块共用的校验与 SQL 辅助函数。
//! 所有数据库访问均通过参数绑定（文本 + SQL 侧 CAST）完成，金额用“分”、数量用 6 位小数微单位整数计算。

use hede_ERP_common::i18n::{t, Locale};
use hede_ERP_common::AppError;
use serde::Deserialize;
use serde_json::Value;
use sqlx::{PgConnection, Row};

use crate::error::ApiError;

pub fn opt(value: impl ToString) -> Option<String> {
    Some(value.to_string())
}

pub fn bad(locale: Locale, key: &str) -> ApiError {
    ApiError::from(AppError::BadRequest(t(locale, key).to_string()))
}

pub fn bad_msg(locale: Locale, key: &str, detail: &str) -> ApiError {
    ApiError::from(AppError::BadRequest(format!(
        "{}: {}",
        t(locale, key),
        detail
    )))
}

pub fn not_found(locale: Locale, key: &str) -> ApiError {
    ApiError::from(AppError::NotFound(t(locale, key).to_string()))
}

pub fn forbidden(locale: Locale, key: &str) -> ApiError {
    ApiError::from(AppError::Forbidden(t(locale, key).to_string()))
}

pub fn conflict(locale: Locale, key: &str) -> ApiError {
    ApiError::from(AppError::Conflict(t(locale, key).to_string()))
}

pub fn conflict_msg(locale: Locale, key: &str, detail: &str) -> ApiError {
    ApiError::from(AppError::Conflict(format!(
        "{}: {}",
        t(locale, key),
        detail
    )))
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ListQuery {
    pub lang: Option<String>,
    pub page: Option<i64>,
    #[serde(alias = "pageNum")]
    pub page_num: Option<i64>,
    pub page_size: Option<i64>,
    pub keyword: Option<String>,
    pub status: Option<String>,
}

impl ListQuery {
    pub fn paging(&self) -> (i64, i64) {
        let page = self.page.or(self.page_num).unwrap_or(1).max(1);
        let size = self.page_size.unwrap_or(10).clamp(1, 200);
        (page, size)
    }

    pub fn kw(&self) -> Option<String> {
        self.keyword
            .as_ref()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    }

    pub fn status(&self) -> Option<String> {
        self.status
            .as_ref()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    }
}

/// 把十进制字符串按 `scale` 位小数解析为整数（四舍五入 half up）。
pub fn parse_scaled(raw: &str, scale: u32) -> Option<i128> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let (negative, unsigned) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    if unsigned.is_empty() {
        return None;
    }
    let mut parts = unsigned.split('.');
    let whole = parts.next()?;
    let frac = parts.next().unwrap_or("");
    if parts.next().is_some() {
        return None;
    }
    if !whole.chars().all(|c| c.is_ascii_digit()) || !frac.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if whole.len() > 12 || frac.len() > 18 {
        return None;
    }
    let scale_usize = scale as usize;
    let mut digits: Vec<u8> = frac.bytes().map(|b| b - b'0').collect();
    let round_up = digits.len() > scale_usize && digits[scale_usize] >= 5;
    digits.truncate(scale_usize);
    while digits.len() < scale_usize {
        digits.push(0);
    }
    let whole_val: i128 = if whole.is_empty() { 0 } else { whole.parse().ok()? };
    let mut frac_val: i128 = 0;
    for d in &digits {
        frac_val = frac_val * 10 + *d as i128;
    }
    let mut value = whole_val
        .checked_mul(10i128.pow(scale))?
        .checked_add(frac_val)?;
    if round_up {
        value = value.checked_add(1)?;
    }
    Some(if negative { -value } else { value })
}

pub fn parse_decimal(value: &Value, scale: u32) -> Option<i128> {
    match value {
        Value::Number(number) => parse_scaled(&number.to_string(), scale),
        Value::String(text) => parse_scaled(text, scale),
        _ => None,
    }
}

/// 数量：6 位小数微单位。
pub fn parse_qty(value: &Value) -> Option<i128> {
    parse_decimal(value, 6)
}

/// 单价 / 金额：分。
pub fn parse_price_cents(value: &Value) -> Option<i64> {
    parse_decimal(value, 2).map(|v| v as i64)
}

pub fn value_as_i64(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_str().and_then(|text| text.trim().parse::<i64>().ok()))
}

pub fn format_scaled(value: i128, scale: u32) -> String {
    let negative = value < 0;
    let abs = value.abs();
    let base = 10i128.pow(scale);
    let whole = abs / base;
    let frac = abs % base;
    let sign = if negative { "-" } else { "" };
    if scale == 0 {
        format!("{sign}{whole}")
    } else {
        format!("{sign}{whole}.{frac:0width$}", width = scale as usize)
    }
}

pub fn cents_str(cents: i64) -> String {
    format_scaled(cents as i128, 2)
}

/// 行金额（分）= 数量（6 位小数）× 单价（分）÷ 10^6，四舍五入 half up。
pub fn line_amount_cents(qty_micro: i128, price_cents: i64) -> i64 {
    if qty_micro <= 0 || price_cents <= 0 {
        return 0;
    }
    let product = qty_micro * price_cents as i128;
    ((product + 500_000) / 1_000_000) as i64
}

pub async fn rows(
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

pub async fn one(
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

pub async fn scalar(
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

pub async fn exec(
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

pub async fn next_id(conn: &mut PgConnection, table: &str, pk: &str) -> Result<i64, sqlx::Error> {
    let sql = format!("SELECT (COALESCE(MAX(\"{pk}\"), 0) + 1)::text FROM \"{table}\"");
    let text = scalar(conn, &sql, &[])
        .await?
        .unwrap_or_else(|| "1".to_string());
    Ok(text.parse::<i64>().unwrap_or(1))
}

/// 生成单据号：`{prefix}{4 位序号}`（prefix 通常为 `字母 + yyyyMMdd`）。
pub async fn next_doc_no(
    conn: &mut PgConnection,
    table: &str,
    column: &str,
    prefix: &str,
) -> Result<String, sqlx::Error> {
    let sql = format!(
        "SELECT (COALESCE(MAX(CAST(SUBSTRING(\"{column}\" FROM LENGTH($1) + 1) AS bigint)), 0) + 1)::text \
         FROM \"{table}\" WHERE \"{column}\" LIKE $1 || '%' AND SUBSTRING(\"{column}\" FROM LENGTH($1) + 1) ~ '^[0-9]+$'"
    );
    let seq = scalar(conn, &sql, &[opt(prefix)])
        .await?
        .unwrap_or_else(|| "1".to_string());
    let value: i64 = seq.parse().unwrap_or(1);
    Ok(format!("{prefix}{value:04}"))
}

pub fn valid_date(text: &str) -> bool {
    let b = text.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

/// 解析日期参数：缺省取今天，格式非法返回 `sys.bad_request`。
pub fn resolve_date(locale: Locale, raw: Option<&str>) -> Result<String, ApiError> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(chrono::Utc::now().format("%Y-%m-%d").to_string()),
        Some(s) => {
            let date: String = s.chars().take(10).collect();
            if valid_date(&date) {
                Ok(date)
            } else {
                Err(bad(locale, "sys.bad_request"))
            }
        }
    }
}

/// 解析可选日期参数：空值返回 None，格式非法返回 `sys.bad_request`。
pub fn optional_date(locale: Locale, raw: Option<&str>) -> Result<Option<String>, ApiError> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) => {
            let date: String = s.chars().take(10).collect();
            if valid_date(&date) {
                Ok(Some(date))
            } else {
                Err(bad(locale, "sys.bad_request"))
            }
        }
    }
}

/// Day 15：CSV 单元格转义（防公式注入 + RFC4180 引号转义）。
/// 以 `= + - @`、Tab、CR 开头的值若为纯数字则保留（负数/正数），否则前置单引号 `'` 中和公式；
/// 随后若包含逗号/引号/换行/回车，用双引号包裹并把内部双引号翻倍。
pub fn csv_escape(text: &str) -> String {
    let first = text.chars().next();
    let risky = matches!(first, Some('=' | '+' | '-' | '@' | '\t' | '\r'));
    let is_plain_number = {
        let trimmed = text.trim();
        let unsigned = trimmed.strip_prefix(['+', '-']).unwrap_or(trimmed);
        let mut parts = unsigned.splitn(2, '.');
        let whole = parts.next().unwrap_or("");
        let frac = parts.next();
        !whole.is_empty()
            && whole.chars().all(|c| c.is_ascii_digit())
            && frac
                .map(|f| !f.is_empty() && f.chars().all(|c| c.is_ascii_digit()))
                .unwrap_or(true)
    };
    let safe = if risky && !is_plain_number {
        format!("'{text}")
    } else {
        text.to_string()
    };
    if safe.contains(',') || safe.contains('"') || safe.contains('\n') || safe.contains('\r') {
        format!("\"{}\"", safe.replace('"', "\"\""))
    } else {
        safe
    }
}

#[cfg(test)]
mod tests {
    use super::csv_escape;

    #[test]
    fn csv_escape_neutralizes_formulas() {
        assert_eq!(csv_escape("=1+1"), "'=1+1");
        assert_eq!(csv_escape("+SUM(A1)"), "'+SUM(A1)");
        assert_eq!(csv_escape("-2+3"), "'-2+3");
        assert_eq!(csv_escape("@cmd"), "'@cmd");
        assert_eq!(csv_escape("\t=1"), "'\t=1");
        assert_eq!(csv_escape("=HYPERLINK(\"http://x\")"), "\"'=HYPERLINK(\"\"http://x\"\")\"");
    }

    #[test]
    fn csv_escape_keeps_numbers_and_quotes_text() {
        assert_eq!(csv_escape("-123.45"), "-123.45");
        assert_eq!(csv_escape("+100"), "+100");
        assert_eq!(csv_escape("a,b"), "\"a,b\"");
        assert_eq!(csv_escape("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(csv_escape("普通文本"), "普通文本");
    }
}
