//! 通用单据引擎：配置驱动（抬头字段 + 明细行 + 状态机 + 库存过账）。
//! 结构规整的采购/仓储单据只需声明 `BillSpec` 并挂接路由，即可获得：
//! 列表（分页/关键字/状态筛选）、详情（含明细）、新增、修改、删除（软删）、状态动作（`/{id}/actions/{action}`）。
//! 金额规则：数量 6 位小数微单位、单价按分，行金额/税额四舍五入 half-up 后写回明细行并汇总到抬头。

use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::Json;
use hede_ERP_common::i18n::Locale;
use hede_ERP_common::ApiEnvelope;
use serde_json::{json, Value};
use sqlx::PgConnection;

use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::routes::AppState;

use super::util::{self, ListQuery};

#[derive(Clone, Copy)]
pub enum Kind {
    Text,
    Date,
    OptDate,
    Num,
    Int,
    Time,
}

#[derive(Clone, Copy)]
pub struct Field {
    pub col: &'static str,
    pub kind: Kind,
    pub required: bool,
}

#[derive(Clone, Copy)]
pub enum LineAmount {
    None,
    QtyPrice {
        qty: &'static str,
        price: &'static str,
        amount: &'static str,
    },
    QtyPriceTax {
        qty: &'static str,
        price: &'static str,
        rate: &'static str,
        net: &'static str,
        tax: &'static str,
        total: &'static str,
    },
    /// 不含税金额 + 税额（不存价税合计列）
    QtyPriceTaxPair {
        qty: &'static str,
        price: &'static str,
        rate: &'static str,
        net: &'static str,
        tax: &'static str,
    },
}

#[derive(Clone, Copy)]
pub struct LineSpec {
    pub table: &'static str,
    pub pk: &'static str,
    pub fk: &'static str,
    pub select: &'static str,
    pub fields: &'static [Field],
    pub material: bool,
    /// (目标列, 来源：code/name/spec/unit/uom_id)
    pub material_cols: &'static [(&'static str, &'static str)],
    pub amount: LineAmount,
}

#[derive(Clone, Copy)]
pub struct SumRule {
    pub header_col: &'static str,
    pub line_col: &'static str,
}

#[derive(Clone, Copy)]
pub struct Lookup {
    pub fk: &'static str,
    pub code_col: &'static str,
    pub name_col: &'static str,
    /// vendor | client | warehouse
    pub source: &'static str,
}

#[derive(Clone, Copy)]
pub enum Effect {
    None,
    In {
        doc_type: &'static str,
        tx_type: &'static str,
    },
    Out {
        doc_type: &'static str,
        tx_type: &'static str,
    },
    Transfer,
    InQty { doc_type: &'static str, tx_type: &'static str, qty_col: &'static str },
    OutQty { doc_type: &'static str, tx_type: &'static str, qty_col: &'static str },
}

#[derive(Clone, Copy)]
pub struct Action {
    pub name: &'static str,
    pub from: &'static [&'static str],
    pub to: &'static str,
    pub effect: Effect,
    /// 动作执行时置为 now() 的时间列（如调拨执行日期）
    pub stamp_now: &'static [&'static str],
}

pub struct BillSpec {
    pub table: &'static str,
    pub pk: &'static str,
    pub no_col: &'static str,
    pub no_letter: &'static str,
    pub status_col: &'static str,
    pub initial_status: &'static str,
    /// 允许修改/删除的状态；为空表示不限制
    pub editable: &'static [&'static str],
    pub select: &'static str,
    pub extra_select: &'static str,
    /// 关键字过滤 SQL 布尔表达式（$1 = 关键字）
    pub search: &'static str,
    pub lookups: &'static [Lookup],
    pub fields: &'static [Field],
    pub lines: Option<LineSpec>,
    pub sums: &'static [SumRule],
    pub actions: &'static [Action],
}

fn esc_tenant(tenant: &str) -> String {
    tenant.replace('\'', "''")
}

/// 业务单据引擎表按租户隔离；`sys_tenant` 为平台级租户主数据不参与过滤。
fn scoped(table: &str) -> bool {
    table != "sys_tenant"
}

fn tenant_and(table: &str, tenant: &str) -> String {
    if scoped(table) {
        format!(" AND tenant_id = '{}'", esc_tenant(tenant))
    } else {
        String::new()
    }
}

pub fn camel(col: &str) -> String {
    let mut out = String::new();
    let mut upper = false;
    for ch in col.chars() {
        if ch == '_' {
            upper = true;
            continue;
        }
        if upper {
            out.extend(ch.to_uppercase());
            upper = false;
        } else {
            out.push(ch);
        }
    }
    out
}

pub(crate) fn cast(kind: Kind) -> &'static str {
    match kind {
        Kind::Text => "text",
        Kind::Date | Kind::OptDate => "timestamptz",
        Kind::Num => "numeric",
        Kind::Int => "bigint",
        Kind::Time => "time",
    }
}

pub(crate) fn body_text(body: &Value, key: &str) -> Option<String> {
    let camel_key = camel(key);
    let raw = body.get(&camel_key).or_else(|| body.get(key));
    match raw {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        Some(Value::Number(number)) => Some(number.to_string()),
        Some(Value::Bool(flag)) => Some(flag.to_string()),
        _ => None,
    }
}

pub(crate) fn field_value(locale: Locale, body: &Value, field: &Field) -> Result<Option<String>, ApiError> {
    let raw = body_text(body, field.col);
    match field.kind {
        Kind::Text => {
            if field.required && raw.is_none() {
                return Err(util::bad(locale, "bill.required"));
            }
            Ok(raw)
        }
        Kind::Int => {
            let Some(text) = raw else {
                if field.required {
                    return Err(util::bad(locale, "bill.required"));
                }
                return Ok(None);
            };
            let value: i64 = text.parse().map_err(|_| util::bad(locale, "bill.required"))?;
            Ok(Some(value.to_string()))
        }
        Kind::Num => {
            let Some(text) = raw else {
                if field.required {
                    return Err(util::bad(locale, "bill.required"));
                }
                return Ok(None);
            };
            let scaled = util::parse_scaled(&text, 6).ok_or_else(|| util::bad(locale, "bill.required"))?;
            Ok(Some(util::format_scaled(scaled, 6)))
        }
        Kind::Date => {
            let date = util::resolve_date(locale, raw.as_deref())?;
            Ok(Some(date))
        }
        Kind::OptDate => Ok(util::optional_date(locale, raw.as_deref())?),
        Kind::Time => Ok(raw),
    }
}

fn round_div(num: i128, den: i128) -> i128 {
    if num >= 0 {
        (num + den / 2) / den
    } else {
        -((-num + den / 2) / den)
    }
}

async fn lookup_row(
    conn: &mut PgConnection,
    source: &str,
    id: i64,
) -> Result<Option<(String, String)>, sqlx::Error> {
    let sql = match source {
        "vendor" => {
            "SELECT row_to_json(t)::text FROM (SELECT COALESCE(vendor_code, '') AS code, COALESCE(vendor_name, '') AS name \
             FROM bd_vendor WHERE vendor_id = CAST($1 AS bigint)) t"
        }
        "client" => {
            "SELECT row_to_json(t)::text FROM (SELECT COALESCE(client_code, '') AS code, COALESCE(client_name, '') AS name \
             FROM bd_client WHERE client_id = CAST($1 AS bigint)) t"
        }
        "warehouse" => {
            "SELECT row_to_json(t)::text FROM (SELECT COALESCE(warehouse_code, '') AS code, COALESCE(warehouse_name, '') AS name \
             FROM wm_warehouse WHERE warehouse_id = CAST($1 AS bigint)) t"
        }
        "material" => {
            "SELECT row_to_json(t)::text FROM (SELECT COALESCE(material_code, '') AS code, COALESCE(material_name, '') AS name \
             FROM bd_material WHERE material_id = CAST($1 AS bigint)) t"
        }
        _ => return Ok(None),
    };
    let Some(row) = util::one(conn, sql, &[util::opt(id)]).await? else {
        return Ok(None);
    };
    let code = row.get("code").and_then(Value::as_str).unwrap_or("").to_string();
    let name = row.get("name").and_then(Value::as_str).unwrap_or("").to_string();
    Ok(Some((code, name)))
}

/// 解析抬头可写字段 + 冗余主数据列（供应商/仓库编码名称）。
async fn header_values(
    conn: &mut PgConnection,
    locale: Locale,
    spec: &BillSpec,
    body: &Value,
) -> Result<Vec<(&'static str, Option<String>)>, ApiError> {
    let mut cols: Vec<(&'static str, Option<String>)> = Vec::new();
    for field in spec.fields {
        cols.push((field.col, field_value(locale, body, field)?));
    }
    for lookup in spec.lookups {
        let Some(raw) = body_text(body, lookup.fk) else {
            if !lookup.code_col.is_empty() {
                cols.push((lookup.code_col, None));
            }
            if !lookup.name_col.is_empty() {
                cols.push((lookup.name_col, None));
            }
            continue;
        };
        let id: i64 = raw.parse().map_err(|_| util::bad(locale, "bill.lookup_invalid"))?;
        let Some((code, name)) = lookup_row(conn, lookup.source, id).await? else {
            return Err(util::bad(locale, "bill.lookup_invalid"));
        };
        if !lookup.code_col.is_empty() {
            cols.push((lookup.code_col, Some(code)));
        }
        if !lookup.name_col.is_empty() {
            cols.push((lookup.name_col, Some(name)));
        }
    }
    Ok(cols)
}

pub(crate) fn push_param(
    cols: &mut Vec<String>,
    vals: &mut Vec<String>,
    params: &mut Vec<Option<String>>,
    col: &str,
    value: Option<String>,
    cast_sql: &str,
) {
    cols.push(col.to_string());
    params.push(value);
    vals.push(format!("CAST(${} AS {})", params.len(), cast_sql));
}

async fn insert_header(
    conn: &mut PgConnection,
    locale: Locale,
    spec: &BillSpec,
    body: &Value,
    tenant: &str,
    creator: Option<(i64, Option<i64>, &str)>,
) -> Result<i64, ApiError> {
    let id = util::next_id(conn, spec.table, spec.pk).await?;
    let mut cols: Vec<String> = vec![spec.pk.to_string()];
    let mut vals: Vec<String> = vec!["CAST($1 AS bigint)".to_string()];
    let mut params: Vec<Option<String>> = vec![util::opt(id)];
    // 若 spec 自身包含 tenant_id 字段（如 sys_tenant），由字段提供，不再写入默认租户
    if !spec.fields.iter().any(|field| field.col == "tenant_id") {
        cols.push("tenant_id".to_string());
        vals.push(format!("'{}'", esc_tenant(tenant)));
    }
    if let Some((uid, dept_id, owner_col)) = creator {
        cols.push("create_by".to_string());
        params.push(Some(uid.to_string()));
        vals.push(format!("CAST(${} AS bigint)", params.len()));
        if !spec.fields.iter().any(|field| field.col == "create_dept") {
            cols.push("create_dept".to_string());
            params.push(dept_id.map(|d| d.to_string()));
            vals.push(format!("CAST(${} AS bigint)", params.len()));
        }
        if owner_col != "create_by" && owner_col != "create_dept" && !spec.fields.iter().any(|field| field.col == owner_col) {
            cols.push(owner_col.to_string());
            params.push(Some(uid.to_string()));
            vals.push(format!("CAST(${} AS bigint)", params.len()));
        }
    } else {
        cols.push("create_by".to_string());
        vals.push("1".to_string());
    }
    cols.push("create_time".to_string());
    vals.push("now()".to_string());
    cols.push("del_flag".to_string());
    vals.push("'0'".to_string());
    if !spec.no_col.is_empty() {
        let prefix = format!("{}{}", spec.no_letter, chrono::Utc::now().format("%Y%m%d"));
        let no = util::next_doc_no(conn, spec.table, spec.no_col, &prefix).await?;
        cols.push(spec.no_col.to_string());
        params.push(Some(no));
        vals.push(format!("${}", params.len()));
    }
    let status_in_fields = spec
        .fields
        .iter()
        .any(|field| !spec.status_col.is_empty() && field.col == spec.status_col);
    if !spec.status_col.is_empty() && !status_in_fields {
        cols.push(spec.status_col.to_string());
        vals.push(format!("'{}'", spec.initial_status));
    }
    let values = header_values(conn, locale, spec, body).await?;
    for (col, mut value) in values {
        if !spec.status_col.is_empty() && col == spec.status_col && value.is_none() {
            value = Some(spec.initial_status.to_string());
        }
        let cast_sql = spec
            .fields
            .iter()
            .find(|field| field.col == col)
            .map(|field| cast(field.kind))
            .unwrap_or("text");
        push_param(&mut cols, &mut vals, &mut params, col, value, cast_sql);
    }
    let sql = format!(
        "INSERT INTO {} ({}) VALUES ({})",
        spec.table,
        cols.join(", "),
        vals.join(", ")
    );
    util::exec(conn, &sql, &params).await?;
    Ok(id)
}

async fn update_header(
    conn: &mut PgConnection,
    locale: Locale,
    spec: &BillSpec,
    id: i64,
    body: &Value,
    tenant: &str,
) -> Result<(), ApiError> {
    let values = header_values(conn, locale, spec, body).await?;
    let mut sets: Vec<String> = Vec::new();
    let mut params: Vec<Option<String>> = vec![util::opt(id)];
    for (col, value) in values {
        let cast_sql = spec
            .fields
            .iter()
            .find(|field| field.col == col)
            .map(|field| cast(field.kind))
            .unwrap_or("text");
        params.push(value);
        sets.push(format!("{col} = CAST(${} AS {cast_sql})", params.len()));
    }
    sets.push("update_time = now()".to_string());
    let sql = format!(
        "UPDATE {} SET {} WHERE {} = CAST($1 AS bigint){}",
        spec.table,
        sets.join(", "),
        spec.pk,
        tenant_and(spec.table, tenant)
    );
    util::exec(conn, &sql, &params).await?;
    Ok(())
}

async fn material_row(
    conn: &mut PgConnection,
    material_id: i64,
) -> Result<Option<Value>, sqlx::Error> {
    util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT m.material_id, m.material_code, m.material_name, m.material_spec, \
                COALESCE(u.uom_name, '') AS unit, COALESCE(m.base_uom_id::text, '') AS uom_id \
         FROM bd_material m LEFT JOIN bd_unit_of_measure u ON u.uom_id = m.base_uom_id \
         WHERE m.material_id = CAST($1 AS bigint) AND m.del_flag = '0') t",
        &[util::opt(material_id)],
    )
    .await
}

async fn save_lines(
    conn: &mut PgConnection,
    locale: Locale,
    spec: &BillSpec,
    header_id: i64,
    body: &Value,
    tenant: &str,
) -> Result<(), ApiError> {
    let Some(lines) = &spec.lines else {
        return Ok(());
    };
    let Some(items) = body.get("lines").and_then(Value::as_array) else {
        return Err(util::bad(locale, "bill.lines_required"));
    };
    if items.is_empty() {
        return Err(util::bad(locale, "bill.lines_required"));
    }
    let clear_sql = format!(
        "UPDATE {} SET del_flag = '1', update_time = now() WHERE {} = CAST($1 AS bigint) AND del_flag = '0'{}",
        lines.table,
        lines.fk,
        tenant_and(lines.table, tenant)
    );
    util::exec(conn, &clear_sql, &[util::opt(header_id)]).await?;
    let mut next_pk = util::next_id(conn, lines.table, lines.pk).await?;
    for item in items {
        let mut cols: Vec<String> = vec![
            lines.pk.to_string(),
            lines.fk.to_string(),
            "tenant_id".to_string(),
            "create_by".to_string(),
            "create_time".to_string(),
            "del_flag".to_string(),
        ];
        let mut vals: Vec<String> = vec![
            "CAST($1 AS bigint)".to_string(),
            "CAST($2 AS bigint)".to_string(),
            format!("'{}'", esc_tenant(tenant)),
            "1".to_string(),
            "now()".to_string(),
            "'0'".to_string(),
        ];
        let mut params: Vec<Option<String>> = vec![util::opt(next_pk), util::opt(header_id)];
        if lines.material {
            let material_id = item
                .get("materialId")
                .or_else(|| item.get("material_id"))
                .and_then(util::value_as_i64)
                .ok_or_else(|| util::bad(locale, "bill.line_invalid"))?;
            let Some(material) = material_row(conn, material_id).await? else {
                return Err(util::bad(locale, "bill.line_invalid"));
            };
            push_param(&mut cols, &mut vals, &mut params, "material_id", util::opt(material_id), "bigint");
            for (dst, src) in lines.material_cols {
                let src_key = match *src {
                    "code" => "material_code",
                    "name" => "material_name",
                    "spec" => "material_spec",
                    other => other,
                };
                let text = material.get(src_key).and_then(Value::as_str).unwrap_or("").to_string();
                let value = if text.is_empty() { None } else { Some(text) };
                push_param(&mut cols, &mut vals, &mut params, dst, value, "text");
            }
        }
        let mut line_values: Vec<(&'static str, Option<String>)> = Vec::new();
        for field in lines.fields {
            let value = field_value(locale, item, field)?;
            push_param(&mut cols, &mut vals, &mut params, field.col, value.clone(), cast(field.kind));
            line_values.push((field.col, value));
        }
        let number_of = |col: &str| -> i128 {
            line_values
                .iter()
                .find(|(name, _)| *name == col)
                .and_then(|(_, value)| value.as_deref())
                .and_then(|text| util::parse_scaled(text, 6))
                .unwrap_or(0)
        };
        let mut computed: Vec<(&'static str, String)> = Vec::new();
        match lines.amount {
            LineAmount::None => {}
            LineAmount::QtyPrice { qty, price, amount } => {
                let qty_micro = number_of(qty);
                if qty_micro <= 0 {
                    return Err(util::bad(locale, "bill.line_invalid"));
                }
                let price_cents = (number_of(price) / 10_000) as i64;
                let amount_cents = util::line_amount_cents(qty_micro, price_cents);
                computed.push((amount, util::cents_str(amount_cents)));
            }
            LineAmount::QtyPriceTaxPair { qty, price, rate, net, tax } => {
                let qty_micro = number_of(qty);
                if qty_micro <= 0 {
                    return Err(util::bad(locale, "bill.line_invalid"));
                }
                let price_cents = (number_of(price) / 10_000) as i64;
                let rate_micro = number_of(rate);
                let net_cents = util::line_amount_cents(qty_micro, price_cents) as i128;
                let tax_cents = round_div(net_cents * rate_micro, 100_000_000);
                computed.push((net, util::cents_str(net_cents as i64)));
                computed.push((tax, util::cents_str(tax_cents as i64)));
            }
            LineAmount::QtyPriceTax { qty, price, rate, net, tax, total } => {
                let qty_micro = number_of(qty);
                if qty_micro <= 0 {
                    return Err(util::bad(locale, "bill.line_invalid"));
                }
                let price_cents = (number_of(price) / 10_000) as i64;
                let rate_micro = number_of(rate);
                let net_cents = util::line_amount_cents(qty_micro, price_cents) as i128;
                let tax_cents = round_div(net_cents * rate_micro, 100_000_000);
                let total_cents = net_cents + tax_cents;
                computed.push((net, util::cents_str(net_cents as i64)));
                computed.push((tax, util::cents_str(tax_cents as i64)));
                computed.push((total, util::cents_str(total_cents as i64)));
            }
        }
        for (col, value) in computed {
            push_param(&mut cols, &mut vals, &mut params, col, Some(value), "numeric");
        }
        let sql = format!(
            "INSERT INTO {} ({}) VALUES ({})",
            lines.table,
            cols.join(", "),
            vals.join(", ")
        );
        util::exec(conn, &sql, &params).await?;
        next_pk += 1;
    }
    for rule in spec.sums {
        let sql = format!(
            "UPDATE {} SET {} = COALESCE((SELECT SUM({}) FROM {} WHERE {} = CAST($1 AS bigint) AND del_flag = '0'), 0), update_time = now() WHERE {} = CAST($1 AS bigint)",
            spec.table, rule.header_col, rule.line_col, lines.table, lines.fk, spec.pk
        );
        util::exec(conn, &sql, &[util::opt(header_id)]).await?;
    }
    Ok(())
}

pub(crate) async fn detail(conn: &mut PgConnection, locale: Locale, spec: &BillSpec, id: i64, tenant: &str) -> Result<Value, ApiError> {
    let extra = if spec.extra_select.is_empty() {
        String::new()
    } else {
        format!(", {}", spec.extra_select)
    };
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {}{} FROM {} WHERE {} = CAST($1 AS bigint) AND del_flag = '0'{}) t",
        spec.select,
        extra,
        spec.table,
        spec.pk,
        tenant_and(spec.table, tenant)
    );
    let mut row = util::one(conn, &sql, &[util::opt(id)])
        .await?
        .ok_or_else(|| util::not_found(locale, "bill.not_found"))?;
    if let Some(lines) = &spec.lines {
        let line_sql = format!(
            "SELECT row_to_json(t)::text FROM (SELECT {} FROM {} WHERE {} = CAST($1 AS bigint) AND del_flag = '0' ORDER BY {}) t",
            lines.select, lines.table, lines.fk, lines.pk
        );
        row["lines"] = Value::Array(util::rows(conn, &line_sql, &[util::opt(id)]).await?);
    }
    Ok(row)
}

async fn ensure_editable(
    conn: &mut PgConnection,
    locale: Locale,
    spec: &BillSpec,
    id: i64,
    tenant: &str,
) -> Result<(), ApiError> {
    let exists_sql = format!(
        "SELECT 1::text FROM {} WHERE {} = CAST($1 AS bigint) AND del_flag = '0'{}",
        spec.table,
        spec.pk,
        tenant_and(spec.table, tenant)
    );
    if util::scalar(conn, &exists_sql, &[util::opt(id)]).await?.is_none() {
        return Err(util::not_found(locale, "bill.not_found"));
    }
    if spec.status_col.is_empty() || spec.editable.is_empty() {
        return Ok(());
    }
    let status_sql = format!(
        "SELECT {}::text FROM {} WHERE {} = CAST($1 AS bigint) AND del_flag = '0'{}",
        spec.status_col,
        spec.table,
        spec.pk,
        tenant_and(spec.table, tenant)
    );
    let status = util::scalar(conn, &status_sql, &[util::opt(id)])
        .await?
        .unwrap_or_default();
    if !spec.editable.contains(&status.as_str()) {
        return Err(util::bad(locale, "bill.locked"));
    }
    Ok(())
}

fn line_text<'a>(line: &'a Value, key: &str) -> Option<String> {
    line.get(key).and_then(Value::as_str).map(str::to_string)
}

/// 库存过账：incoming=true 增加库存（不存在则建库存行），false 按库存行顺序扣减（校验可用量）。
async fn apply_stock(
    conn: &mut PgConnection,
    locale: Locale,
    spec: &BillSpec,
    header: &Value,
    warehouse_id: i64,
    warehouse_code: Option<String>,
    warehouse_name: Option<String>,
    incoming: bool,
    doc_type: &str,
    tx_type: &str,
    qty_col: &str,
    tenant: &str,
) -> Result<(), ApiError> {
    let lines = header
        .get("lines")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if lines.is_empty() {
        return Err(util::bad(locale, "bill.lines_required"));
    }
    let doc_id = header.get(spec.pk).and_then(util::value_as_i64).unwrap_or(0);
    let doc_no = if spec.no_col.is_empty() {
        String::new()
    } else {
        header.get(spec.no_col).and_then(Value::as_str).unwrap_or("").to_string()
    };
    for line in &lines {
        let qty = line.get(qty_col).and_then(util::parse_qty).unwrap_or(0);
        if qty <= 0 {
            return Err(util::bad(locale, "bill.line_invalid"));
        }
        let material_id = line.get("material_id").and_then(util::value_as_i64).unwrap_or(0);
        let line_id = line.get("line_id").and_then(util::value_as_i64).unwrap_or(0);
        let material_code = line_text(line, "material_code").unwrap_or_default();
        let material_name = line_text(line, "material_name");
        let material_spec = line_text(line, "material_spec");
        let base_uom_name = line_text(line, "base_uom_name").or_else(|| line_text(line, "unit"));
        if incoming {
            let existing_sql = format!(
                "SELECT row_to_json(t)::text FROM (SELECT stock_id, COALESCE(stock_quantity, 0)::text AS q \
                 FROM wm_material_stock WHERE del_flag = '0'{} AND material_id = CAST($1 AS bigint) \
                   AND warehouse_id = CAST($2 AS bigint) AND batch_id IS NULL ORDER BY stock_id LIMIT 1) t",
                tenant_and("wm_material_stock", tenant)
            );
            let existing = util::one(
                conn,
                &existing_sql,
                &[util::opt(material_id), util::opt(warehouse_id)],
            )
            .await?;
            let (stock_id, before) = match existing {
                Some(row) => {
                    let sid = row.get("stock_id").and_then(util::value_as_i64).unwrap_or(0);
                    let before = row
                        .get("q")
                        .and_then(Value::as_str)
                        .and_then(|text| util::parse_scaled(text, 6))
                        .unwrap_or(0);
                    let after = before + qty;
                    util::exec(
                        conn,
                        "UPDATE wm_material_stock SET stock_quantity = CAST($2 AS numeric), update_time = now() WHERE stock_id = CAST($1 AS bigint)",
                        &[util::opt(sid), util::opt(util::format_scaled(after, 6))],
                    )
                    .await?;
                    (sid, before)
                }
                None => {
                    let sid = util::next_id(conn, "wm_material_stock", "stock_id").await?;
                    let stock_insert_sql = format!(
                        "INSERT INTO wm_material_stock (stock_id, material_id, material_code, material_name, material_spec, base_uom_name, \
                         warehouse_id, warehouse_code, warehouse_name, stock_quantity, reserved_quantity, tenant_id, create_dept, create_by, create_time, del_flag) \
                         VALUES (CAST($1 AS bigint), CAST($2 AS bigint), $3, $4, $5, $6, CAST($7 AS bigint), $8, $9, CAST($10 AS numeric), 0, '{}', 103, 1, now(), '0')",
                        esc_tenant(tenant)
                    );
                    util::exec(
                        conn,
                        &stock_insert_sql,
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
            let tx_insert_sql = format!(
                "INSERT INTO wm_material_stock_tx \
                 (tx_id, tx_type, material_id, material_code, material_name, material_spec, base_uom_name, \
                  warehouse_id, warehouse_code, warehouse_name, source_doc_type, source_doc_id, source_doc_code, \
                  source_doc_line_id, material_stock_id, tx_flag, tx_quantity, before_quantity, after_quantity, \
                  tx_date, erp_date, tenant_id, create_by, create_time, del_flag) \
                 VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, $7, CAST($8 AS bigint), $9, $10, \
                  $11, CAST($12 AS bigint), $13, CAST($14 AS bigint), CAST($15 AS bigint), 1, \
                  CAST($16 AS numeric), CAST($17 AS numeric), CAST($18 AS numeric), now(), now(), '{}', 1, now(), '0')",
                esc_tenant(tenant)
            );
            util::exec(
                conn,
                &tx_insert_sql,
                &[
                    util::opt(tx_id),
                    util::opt(tx_type),
                    util::opt(material_id),
                    util::opt(&material_code),
                    material_name.clone(),
                    material_spec.clone(),
                    base_uom_name.clone(),
                    util::opt(warehouse_id),
                    warehouse_code.clone(),
                    warehouse_name.clone(),
                    util::opt(doc_type),
                    util::opt(doc_id),
                    util::opt(&doc_no),
                    util::opt(line_id),
                    util::opt(stock_id),
                    util::opt(util::format_scaled(qty, 6)),
                    util::opt(util::format_scaled(before, 6)),
                    util::opt(util::format_scaled(after, 6)),
                ],
            )
            .await?;
        } else {
            let available_sql = format!(
                "SELECT COALESCE(SUM(stock_quantity - COALESCE(reserved_quantity, 0)), 0)::text \
                 FROM wm_material_stock WHERE del_flag = '0'{} AND material_id = CAST($1 AS bigint) AND (CAST($2 AS bigint) = 0 OR warehouse_id = CAST($2 AS bigint))",
                tenant_and("wm_material_stock", tenant)
            );
            let available_text = util::scalar(
                conn,
                &available_sql,
                &[util::opt(material_id), util::opt(warehouse_id)],
            )
            .await?
            .unwrap_or_else(|| "0".to_string());
            let available = util::parse_scaled(&available_text, 6).unwrap_or(0);
            if available < qty {
                return Err(util::bad_msg(
                    locale,
                    "wm.stock_insufficient",
                    &format!("{material_code} {material_name}", material_name = material_name.clone().unwrap_or_default()),
                ));
            }
            let stocks_sql = format!(
                "SELECT row_to_json(t)::text FROM ( \
                    SELECT stock_id, COALESCE(stock_quantity, 0)::text AS stock_quantity, \
                           COALESCE(reserved_quantity, 0)::text AS reserved_quantity, \
                           warehouse_id, COALESCE(warehouse_code, '') AS warehouse_code, COALESCE(warehouse_name, '') AS warehouse_name \
                    FROM wm_material_stock WHERE del_flag = '0'{} AND material_id = CAST($1 AS bigint) \
                      AND (CAST($2 AS bigint) = 0 OR warehouse_id = CAST($2 AS bigint)) AND stock_quantity > 0 ORDER BY stock_id) t",
                tenant_and("wm_material_stock", tenant)
            );
            let stocks = util::rows(
                conn,
                &stocks_sql,
                &[util::opt(material_id), util::opt(warehouse_id)],
            )
            .await?;
            let mut remaining = qty;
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
                let after = before - take;
                util::exec(
                    conn,
                    "UPDATE wm_material_stock SET stock_quantity = CAST($2 AS numeric), update_time = now() WHERE stock_id = CAST($1 AS bigint)",
                    &[util::opt(stock_id), util::opt(util::format_scaled(after, 6))],
                )
                .await?;
                let (tx_wh_id, tx_wh_code, tx_wh_name) = if warehouse_id > 0 {
                    (warehouse_id, warehouse_code.clone(), warehouse_name.clone())
                } else {
                    (
                        stock.get("warehouse_id").and_then(util::value_as_i64).unwrap_or(0),
                        stock.get("warehouse_code").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string),
                        stock.get("warehouse_name").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string),
                    )
                };
                let tx_id = util::next_id(conn, "wm_material_stock_tx", "tx_id").await?;
                let out_tx_sql = format!(
                    "INSERT INTO wm_material_stock_tx \
                     (tx_id, tx_type, material_id, material_code, material_name, material_spec, base_uom_name, \
                      warehouse_id, warehouse_code, warehouse_name, source_doc_type, source_doc_id, source_doc_code, \
                      source_doc_line_id, material_stock_id, tx_flag, tx_quantity, before_quantity, after_quantity, \
                      tx_date, erp_date, tenant_id, create_by, create_time, del_flag) \
                     VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, $7, CAST($8 AS bigint), $9, $10, \
                      $11, CAST($12 AS bigint), $13, CAST($14 AS bigint), CAST($15 AS bigint), -1, \
                      CAST($16 AS numeric), CAST($17 AS numeric), CAST($18 AS numeric), now(), now(), '{}', 1, now(), '0')",
                    esc_tenant(tenant)
                );
                util::exec(
                    conn,
                    &out_tx_sql,
                    &[
                        util::opt(tx_id),
                        util::opt(tx_type),
                        util::opt(material_id),
                        util::opt(&material_code),
                        material_name.clone(),
                        material_spec.clone(),
                        base_uom_name.clone(),
                        util::opt(tx_wh_id),
                        tx_wh_code.clone(),
                        tx_wh_name.clone(),
                        util::opt(doc_type),
                        util::opt(doc_id),
                        util::opt(&doc_no),
                        util::opt(line_id),
                        util::opt(stock_id),
                        util::opt(util::format_scaled(take, 6)),
                        util::opt(util::format_scaled(before, 6)),
                        util::opt(util::format_scaled(after, 6)),
                    ],
                )
                .await?;
                remaining -= take;
            }
        }
    }
    Ok(())
}

async fn apply_effect(
    conn: &mut PgConnection,
    locale: Locale,
    spec: &BillSpec,
    header: &Value,
    effect: Effect,
    tenant: &str,
) -> Result<(), ApiError> {
    let h_warehouse_id = header.get("warehouse_id").and_then(util::value_as_i64).unwrap_or(0);
    let h_warehouse_code = line_text(header, "warehouse_code");
    let h_warehouse_name = line_text(header, "warehouse_name");
    match effect {
        Effect::None => Ok(()),
        Effect::In { doc_type, tx_type } => {
            apply_stock(conn, locale, spec, header, h_warehouse_id, h_warehouse_code, h_warehouse_name, true, doc_type, tx_type, "quantity", tenant).await
        }
        Effect::Out { doc_type, tx_type } => {
            apply_stock(conn, locale, spec, header, h_warehouse_id, h_warehouse_code, h_warehouse_name, false, doc_type, tx_type, "quantity", tenant).await
        }
        Effect::Transfer => {
            let from_id = header.get("from_warehouse_id").and_then(util::value_as_i64).unwrap_or(0);
            let from_code = line_text(header, "from_warehouse_code");
            let from_name = line_text(header, "from_warehouse_name");
            let to_id = header.get("to_warehouse_id").and_then(util::value_as_i64).unwrap_or(0);
            let to_code = line_text(header, "to_warehouse_code");
            let to_name = line_text(header, "to_warehouse_name");
            apply_stock(conn, locale, spec, header, from_id, from_code, from_name, false, "WM_TRANSFER", "TRANSFER_OUT", "quantity", tenant).await?;
            apply_stock(conn, locale, spec, header, to_id, to_code, to_name, true, "WM_TRANSFER", "TRANSFER_IN", "quantity", tenant).await
        }
        Effect::InQty { doc_type, tx_type, qty_col } => {
            apply_stock(conn, locale, spec, header, h_warehouse_id, h_warehouse_code, h_warehouse_name, true, doc_type, tx_type, qty_col, tenant).await
        }
        Effect::OutQty { doc_type, tx_type, qty_col } => {
            apply_stock(conn, locale, spec, header, h_warehouse_id, h_warehouse_code, h_warehouse_name, false, doc_type, tx_type, qty_col, tenant).await
        }
    }
}

fn duplicate_or(err: ApiError, locale: Locale) -> ApiError {
    let text = crate::error::error_message(&err.0).to_lowercase();
    if text.contains("duplicate key") || text.contains("unique constraint") {
        util::bad(locale, "bill.duplicate")
    } else {
        err
    }
}

// ---------------------------------------------------------------------------
// 公共接口实现
// ---------------------------------------------------------------------------

pub async fn list(
    state: State<AppState>,
    headers: HeaderMap,
    query: Query<ListQuery>,
    spec: &'static BillSpec,
    tenant: &str,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let status = if spec.status_col.is_empty() { None } else { query.status() };
    let mut where_sql = format!("del_flag = '0'{} AND ({})", tenant_and(spec.table, tenant), spec.search);
    let mut count_params: Vec<Option<String>> = vec![kw.clone()];
    let mut list_params: Vec<Option<String>> = vec![kw.clone()];
    if !spec.status_col.is_empty() {
        let idx = count_params.len() + 1;
        where_sql.push_str(&format!(
            " AND (CAST(${idx} AS text) IS NULL OR CAST({}.{} AS text) = ${idx})",
            spec.table, spec.status_col
        ));
        count_params.push(status.clone());
        list_params.push(status);
    }
    let mut conn = state.pool.acquire().await?;
    let count_sql = format!("SELECT COUNT(*)::text FROM {} WHERE {}", spec.table, where_sql);
    let total = util::scalar(&mut conn, &count_sql, &count_params)
        .await?
        .unwrap_or_else(|| "0".to_string())
        .parse::<i64>()
        .unwrap_or(0);
    let limit_idx = list_params.len() + 1;
    let offset_idx = limit_idx + 1;
    list_params.push(util::opt(page_size));
    list_params.push(util::opt((page - 1) * page_size));
    let extra = if spec.extra_select.is_empty() {
        String::new()
    } else {
        format!(", {}", spec.extra_select)
    };
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {}{} FROM {} WHERE {} ORDER BY {} DESC LIMIT CAST(${} AS bigint) OFFSET CAST(${} AS bigint)) t",
        spec.select, extra, spec.table, where_sql, spec.pk, limit_idx, offset_idx
    );
    let items = util::rows(&mut conn, &sql, &list_params).await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "items": items,
        "total": total,
        "page": page,
        "page_size": page_size,
    }))))
}

pub async fn get(
    state: State<AppState>,
    headers: HeaderMap,
    query: Query<ListQuery>,
    id: i64,
    spec: &'static BillSpec,
    tenant: &str,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let row = detail(&mut conn, locale, spec, id, tenant).await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn create(
    state: State<AppState>,
    headers: HeaderMap,
    query: Query<ListQuery>,
    body: Value,
    spec: &'static BillSpec,
    tenant: &str,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let id = insert_header(conn, locale, spec, &body, tenant, None).await.map_err(|err| duplicate_or(err, locale))?;
    save_lines(conn, locale, spec, id, &body, tenant).await.map_err(|err| duplicate_or(err, locale))?;
    let row = detail(conn, locale, spec, id, tenant).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn update(
    state: State<AppState>,
    headers: HeaderMap,
    query: Query<ListQuery>,
    id: i64,
    body: Value,
    spec: &'static BillSpec,
    tenant: &str,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    ensure_editable(conn, locale, spec, id, tenant).await?;
    update_header(conn, locale, spec, id, &body, tenant).await.map_err(|err| duplicate_or(err, locale))?;
    if spec.lines.is_some() && body.get("lines").is_some() {
        save_lines(conn, locale, spec, id, &body, tenant).await.map_err(|err| duplicate_or(err, locale))?;
    }
    let row = detail(conn, locale, spec, id, tenant).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

/// 原版主数据 PUT 习惯：主键放在请求体而不是路径（如 `PUT /erp/bd/vendor`）。
pub async fn update_root(
    state: State<AppState>,
    headers: HeaderMap,
    query: Query<ListQuery>,
    body: Value,
    spec: &'static BillSpec,
    tenant: &str,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let id = body
        .get(&camel(spec.pk))
        .or_else(|| body.get(spec.pk))
        .and_then(util::value_as_i64)
        .ok_or_else(|| util::bad(locale, "bill.required"))?;
    update(state, headers, query, id, body, spec, tenant).await
}

pub async fn remove(
    state: State<AppState>,
    headers: HeaderMap,
    query: Query<ListQuery>,
    id: i64,
    spec: &'static BillSpec,
    tenant: &str,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    ensure_editable(conn, locale, spec, id, tenant).await?;
    let sql = format!(
        "UPDATE {} SET del_flag = '1', update_time = now() WHERE {} = CAST($1 AS bigint){}",
        spec.table,
        spec.pk,
        tenant_and(spec.table, tenant)
    );
    util::exec(conn, &sql, &[util::opt(id)]).await?;
    if let Some(lines) = &spec.lines {
        let line_sql = format!(
            "UPDATE {} SET del_flag = '1', update_time = now() WHERE {} = CAST($1 AS bigint) AND del_flag = '0'{}",
            lines.table,
            lines.fk,
            tenant_and(lines.table, tenant)
        );
        util::exec(conn, &line_sql, &[util::opt(id)]).await?;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": 1 }))))
}

/// 原版批量删除：路径参数为逗号分隔主键（如 `DELETE /erp/bd/vendor/1,2,3`）。
pub async fn remove_many(
    state: State<AppState>,
    headers: HeaderMap,
    query: Query<ListQuery>,
    ids: String,
    spec: &'static BillSpec,
    tenant: &str,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let parsed: Result<Vec<i64>, _> = ids
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::parse::<i64>)
        .collect();
    let parsed = parsed.map_err(|_| util::bad(locale, "bill.required"))?;
    if parsed.is_empty() {
        return Err(util::bad(locale, "bill.required"));
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let mut deleted = 0i64;
    for id in parsed {
        let sql = format!(
            "UPDATE {} SET del_flag = '1', update_time = now() WHERE {} = CAST($1 AS bigint) AND del_flag = '0'{}",
            spec.table,
            spec.pk,
            tenant_and(spec.table, tenant)
        );
        deleted += util::exec(conn, &sql, &[util::opt(id)]).await? as i64;
        if let Some(lines) = &spec.lines {
            let line_sql = format!(
                "UPDATE {} SET del_flag = '1', update_time = now() WHERE {} = CAST($1 AS bigint) AND del_flag = '0'{}",
                lines.table,
                lines.fk,
                tenant_and(lines.table, tenant)
            );
            util::exec(conn, &line_sql, &[util::opt(id)]).await?;
        }
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": deleted }))))
}

pub async fn action(
    state: State<AppState>,
    headers: HeaderMap,
    query: Query<ListQuery>,
    id: i64,
    action_name: &str,
    spec: &'static BillSpec,
    tenant: &str,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let Some(action) = spec.actions.iter().find(|item| item.name == action_name) else {
        return Err(util::bad(locale, "bill.invalid_status"));
    };
    if spec.status_col.is_empty() {
        return Err(util::bad(locale, "bill.invalid_status"));
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let current = detail(conn, locale, spec, id, tenant).await?;
    if !spec.status_col.is_empty() {
        let status = current.get(spec.status_col).and_then(Value::as_str).unwrap_or("");
        if !action.from.contains(&status) {
            return Err(util::bad(locale, "bill.invalid_status"));
        }
    }
    apply_effect(conn, locale, spec, &current, action.effect, tenant).await?;
    let mut sets = format!("{} = $2", spec.status_col);
    for col in action.stamp_now {
        sets.push_str(&format!(", {col} = now()"));
    }
    let sql = format!(
        "UPDATE {} SET {}, update_time = now() WHERE {} = CAST($1 AS bigint){}",
        spec.table,
        sets,
        spec.pk,
        tenant_and(spec.table, tenant)
    );
    util::exec(conn, &sql, &[util::opt(id), util::opt(action.to)]).await?;
    if spec.table == "prd_schedule_plan" && action.name == "solve" {
        super::day7_extra::solve_schedule(conn, locale, &current, tenant).await?;
    }
    if action.name == "verify" && (spec.table == "pu_invoice" || spec.table == "so_invoice") {
        super::finance_extra::auto_invoice_voucher(conn, locale, spec.table, &current, tenant).await?;
    }
    let row = detail(conn, locale, spec, id, tenant).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

#[macro_export]
macro_rules! bill_api {
    ($spec:ident, $list:ident, $get:ident, $create:ident, $update:ident, $remove:ident, $action:ident) => {
        pub async fn $list(
            axum::extract::State(state): axum::extract::State<crate::routes::AppState>,
            headers: axum::http::HeaderMap,
            axum::extract::Query(query): axum::extract::Query<crate::erp::util::ListQuery>,
            axum::extract::Extension(auth): axum::extract::Extension<crate::rbac::AuthContext>,
        ) -> crate::error::ApiResult<serde_json::Value> {
            crate::erp::bill::list(axum::extract::State(state), headers, axum::extract::Query(query), &$spec, &auth.tenant_id).await
        }
        pub async fn $get(
            axum::extract::State(state): axum::extract::State<crate::routes::AppState>,
            headers: axum::http::HeaderMap,
            axum::extract::Query(query): axum::extract::Query<crate::erp::util::ListQuery>,
            axum::extract::Path(id): axum::extract::Path<i64>,
            axum::extract::Extension(auth): axum::extract::Extension<crate::rbac::AuthContext>,
        ) -> crate::error::ApiResult<serde_json::Value> {
            crate::erp::bill::get(axum::extract::State(state), headers, axum::extract::Query(query), id, &$spec, &auth.tenant_id).await
        }
        pub async fn $create(
            axum::extract::State(state): axum::extract::State<crate::routes::AppState>,
            headers: axum::http::HeaderMap,
            axum::extract::Query(query): axum::extract::Query<crate::erp::util::ListQuery>,
            axum::extract::Extension(auth): axum::extract::Extension<crate::rbac::AuthContext>,
            axum::Json(body): axum::Json<serde_json::Value>,
        ) -> crate::error::ApiResult<serde_json::Value> {
            crate::erp::bill::create(axum::extract::State(state), headers, axum::extract::Query(query), body, &$spec, &auth.tenant_id).await
        }
        pub async fn $update(
            axum::extract::State(state): axum::extract::State<crate::routes::AppState>,
            headers: axum::http::HeaderMap,
            axum::extract::Query(query): axum::extract::Query<crate::erp::util::ListQuery>,
            axum::extract::Path(id): axum::extract::Path<i64>,
            axum::extract::Extension(auth): axum::extract::Extension<crate::rbac::AuthContext>,
            axum::Json(body): axum::Json<serde_json::Value>,
        ) -> crate::error::ApiResult<serde_json::Value> {
            crate::erp::bill::update(axum::extract::State(state), headers, axum::extract::Query(query), id, body, &$spec, &auth.tenant_id).await
        }
        pub async fn $remove(
            axum::extract::State(state): axum::extract::State<crate::routes::AppState>,
            headers: axum::http::HeaderMap,
            axum::extract::Query(query): axum::extract::Query<crate::erp::util::ListQuery>,
            axum::extract::Path(id): axum::extract::Path<i64>,
            axum::extract::Extension(auth): axum::extract::Extension<crate::rbac::AuthContext>,
        ) -> crate::error::ApiResult<serde_json::Value> {
            crate::erp::bill::remove(axum::extract::State(state), headers, axum::extract::Query(query), id, &$spec, &auth.tenant_id).await
        }
        pub async fn $action(
            axum::extract::State(state): axum::extract::State<crate::routes::AppState>,
            headers: axum::http::HeaderMap,
            axum::extract::Query(query): axum::extract::Query<crate::erp::util::ListQuery>,
            axum::extract::Path((id, action)): axum::extract::Path<(i64, String)>,
            axum::extract::Extension(auth): axum::extract::Extension<crate::rbac::AuthContext>,
        ) -> crate::error::ApiResult<serde_json::Value> {
            crate::erp::bill::action(axum::extract::State(state), headers, axum::extract::Query(query), id, &action, &$spec, &auth.tenant_id).await
        }
    };
}


// ---------------------------------------------------------------------------
// Day 116：可复用行级作用域 API 宏（第三轮扩表：财务 / 质检 / 设备）
// ---------------------------------------------------------------------------

/// 主键在 body 的 BillSpec 资源（如会计凭证、收款单）：list/get/create/update/remove/export 全链路带作用域。
#[macro_export]
macro_rules! scoped_master_api {
    ($spec:ident, $list:ident, $get:ident, $create:ident, $update:ident, $remove:ident, $export:ident, $resource:expr, $owner:expr) => {
        pub async fn $list(
            axum::extract::State(state): axum::extract::State<crate::routes::AppState>,
            headers: axum::http::HeaderMap,
            axum::extract::Query(query): axum::extract::Query<crate::erp::util::ListQuery>,
            axum::extract::Extension(auth): axum::extract::Extension<crate::rbac::AuthContext>,
        ) -> crate::error::ApiResult<serde_json::Value> {
            crate::erp::bill::list_scoped(axum::extract::State(state), headers, axum::extract::Query(query), &$spec, &auth.tenant_id, &auth, $resource, $owner, "create_dept").await
        }
        pub async fn $get(
            axum::extract::State(state): axum::extract::State<crate::routes::AppState>,
            headers: axum::http::HeaderMap,
            axum::extract::Query(query): axum::extract::Query<crate::erp::util::ListQuery>,
            axum::extract::Path(id): axum::extract::Path<i64>,
            axum::extract::Extension(auth): axum::extract::Extension<crate::rbac::AuthContext>,
        ) -> crate::error::ApiResult<serde_json::Value> {
            crate::erp::bill::get_scoped(axum::extract::State(state), headers, axum::extract::Query(query), id, &$spec, &auth.tenant_id, &auth, $resource, $owner, "create_dept").await
        }
        pub async fn $create(
            axum::extract::State(state): axum::extract::State<crate::routes::AppState>,
            headers: axum::http::HeaderMap,
            axum::extract::Query(query): axum::extract::Query<crate::erp::util::ListQuery>,
            axum::extract::Extension(auth): axum::extract::Extension<crate::rbac::AuthContext>,
            axum::Json(body): axum::Json<serde_json::Value>,
        ) -> crate::error::ApiResult<serde_json::Value> {
            crate::erp::bill::create_scoped(axum::extract::State(state), headers, axum::extract::Query(query), body, &$spec, &auth.tenant_id, &auth, $owner).await
        }
        pub async fn $update(
            axum::extract::State(state): axum::extract::State<crate::routes::AppState>,
            headers: axum::http::HeaderMap,
            axum::extract::Query(query): axum::extract::Query<crate::erp::util::ListQuery>,
            axum::extract::Extension(auth): axum::extract::Extension<crate::rbac::AuthContext>,
            axum::Json(body): axum::Json<serde_json::Value>,
        ) -> crate::error::ApiResult<serde_json::Value> {
            crate::erp::bill::update_root_scoped(axum::extract::State(state), headers, axum::extract::Query(query), body, &$spec, &auth.tenant_id, &auth, $resource, $owner, "create_dept").await
        }
        pub async fn $remove(
            axum::extract::State(state): axum::extract::State<crate::routes::AppState>,
            headers: axum::http::HeaderMap,
            axum::extract::Query(query): axum::extract::Query<crate::erp::util::ListQuery>,
            axum::extract::Path(ids): axum::extract::Path<String>,
            axum::extract::Extension(auth): axum::extract::Extension<crate::rbac::AuthContext>,
        ) -> crate::error::ApiResult<serde_json::Value> {
            crate::erp::bill::remove_many_scoped(axum::extract::State(state), headers, axum::extract::Query(query), ids, &$spec, &auth.tenant_id, &auth, $resource, $owner, "create_dept").await
        }
        pub async fn $export(
            axum::extract::State(state): axum::extract::State<crate::routes::AppState>,
            headers: axum::http::HeaderMap,
            axum::extract::Query(query): axum::extract::Query<crate::erp::util::ListQuery>,
            axum::extract::Extension(auth): axum::extract::Extension<crate::rbac::AuthContext>,
        ) -> Result<axum::response::Response, crate::error::ApiError> {
            crate::erp::bill::export_scoped(axum::extract::State(state), headers, axum::extract::Query(query), &$spec, &auth.tenant_id, &auth, $resource, $owner, "create_dept").await
        }
    };
}

/// 主键在路径的 BillSpec 资源（如固定资产、IQC/IPQC/OQC、设备台账）：list/get/create/update/remove/action 全链路带作用域。
#[macro_export]
macro_rules! scoped_bill_api {
    ($spec:ident, $list:ident, $get:ident, $create:ident, $update:ident, $remove:ident, $action:ident, $resource:expr, $owner:expr) => {
        pub async fn $list(
            axum::extract::State(state): axum::extract::State<crate::routes::AppState>,
            headers: axum::http::HeaderMap,
            axum::extract::Query(query): axum::extract::Query<crate::erp::util::ListQuery>,
            axum::extract::Extension(auth): axum::extract::Extension<crate::rbac::AuthContext>,
        ) -> crate::error::ApiResult<serde_json::Value> {
            crate::erp::bill::list_scoped(axum::extract::State(state), headers, axum::extract::Query(query), &$spec, &auth.tenant_id, &auth, $resource, $owner, "create_dept").await
        }
        pub async fn $get(
            axum::extract::State(state): axum::extract::State<crate::routes::AppState>,
            headers: axum::http::HeaderMap,
            axum::extract::Query(query): axum::extract::Query<crate::erp::util::ListQuery>,
            axum::extract::Path(id): axum::extract::Path<i64>,
            axum::extract::Extension(auth): axum::extract::Extension<crate::rbac::AuthContext>,
        ) -> crate::error::ApiResult<serde_json::Value> {
            crate::erp::bill::get_scoped(axum::extract::State(state), headers, axum::extract::Query(query), id, &$spec, &auth.tenant_id, &auth, $resource, $owner, "create_dept").await
        }
        pub async fn $create(
            axum::extract::State(state): axum::extract::State<crate::routes::AppState>,
            headers: axum::http::HeaderMap,
            axum::extract::Query(query): axum::extract::Query<crate::erp::util::ListQuery>,
            axum::extract::Extension(auth): axum::extract::Extension<crate::rbac::AuthContext>,
            axum::Json(body): axum::Json<serde_json::Value>,
        ) -> crate::error::ApiResult<serde_json::Value> {
            crate::erp::bill::create_scoped(axum::extract::State(state), headers, axum::extract::Query(query), body, &$spec, &auth.tenant_id, &auth, $owner).await
        }
        pub async fn $update(
            axum::extract::State(state): axum::extract::State<crate::routes::AppState>,
            headers: axum::http::HeaderMap,
            axum::extract::Query(query): axum::extract::Query<crate::erp::util::ListQuery>,
            axum::extract::Path(id): axum::extract::Path<i64>,
            axum::extract::Extension(auth): axum::extract::Extension<crate::rbac::AuthContext>,
            axum::Json(body): axum::Json<serde_json::Value>,
        ) -> crate::error::ApiResult<serde_json::Value> {
            crate::erp::bill::update_scoped(axum::extract::State(state), headers, axum::extract::Query(query), id, body, &$spec, &auth.tenant_id, &auth, $resource, $owner, "create_dept").await
        }
        pub async fn $remove(
            axum::extract::State(state): axum::extract::State<crate::routes::AppState>,
            headers: axum::http::HeaderMap,
            axum::extract::Query(query): axum::extract::Query<crate::erp::util::ListQuery>,
            axum::extract::Path(id): axum::extract::Path<i64>,
            axum::extract::Extension(auth): axum::extract::Extension<crate::rbac::AuthContext>,
        ) -> crate::error::ApiResult<serde_json::Value> {
            crate::erp::bill::remove_scoped(axum::extract::State(state), headers, axum::extract::Query(query), id, &$spec, &auth.tenant_id, &auth, $resource, $owner, "create_dept").await
        }
        pub async fn $action(
            axum::extract::State(state): axum::extract::State<crate::routes::AppState>,
            headers: axum::http::HeaderMap,
            axum::extract::Query(query): axum::extract::Query<crate::erp::util::ListQuery>,
            axum::extract::Path((id, action)): axum::extract::Path<(i64, String)>,
            axum::extract::Extension(auth): axum::extract::Extension<crate::rbac::AuthContext>,
        ) -> crate::error::ApiResult<serde_json::Value> {
            crate::erp::bill::action_scoped(axum::extract::State(state), headers, axum::extract::Query(query), id, &action, &$spec, &auth.tenant_id, &auth, $resource, $owner, "create_dept").await
        }
    };
}

/// Day 115：单据级作用域校验——记录存在但不在当前用户数据作用域内返回 403 auth.forbidden，不存在返回 404 bill.not_found。
pub(crate) async fn ensure_scoped_access(
    conn: &mut PgConnection,
    pool: &sqlx::PgPool,
    locale: Locale,
    spec: &BillSpec,
    id: i64,
    tenant: &str,
    auth: &crate::rbac::AuthContext,
    resource: &str,
    owner_col: &str,
    dept_col: &str,
) -> Result<(), ApiError> {
    let exists_sql = format!(
        "SELECT 1::text FROM {} WHERE {} = CAST($1 AS bigint) AND del_flag = '0'{}",
        spec.table,
        spec.pk,
        tenant_and(spec.table, tenant)
    );
    if util::scalar(conn, &exists_sql, &[util::opt(id)]).await?.is_none() {
        return Err(util::not_found(locale, "bill.not_found"));
    }
    let (owners, depts) = crate::rbac::scoped_owners(pool, auth, resource).await;
    if owners.is_none() && depts.is_none() {
        return Ok(());
    }
    let u = crate::rbac::ids_literal(owners);
    let d = crate::rbac::ids_literal(depts);
    let scope_sql = format!(
        "SELECT 1::text FROM {} WHERE {} = CAST($1 AS bigint) AND del_flag = '0'{} AND ({} = ANY(CAST($2 AS bigint[])) OR (CAST($3 AS bigint[]) IS NOT NULL AND {} = ANY(CAST($3 AS bigint[]))))",
        spec.table,
        spec.pk,
        tenant_and(spec.table, tenant),
        owner_col,
        dept_col
    );
    if util::scalar(conn, &scope_sql, &[util::opt(id), u, d]).await?.is_none() {
        return Err(util::forbidden(locale, "auth.forbidden"));
    }
    Ok(())
}

/// Day 121：单据动作/流程查询的作用域校验（表单独立路由复用）。
pub(crate) async fn ensure_doc_action_scoped(
    state: &crate::routes::AppState,
    auth: &crate::rbac::AuthContext,
    locale: Locale,
    resource: &str,
    table: &str,
    pk: &str,
    id: i64,
    owner_col: &str,
    dept_col: &str,
) -> Result<(), ApiError> {
    let mut conn = state.pool.acquire().await?;
    ensure_table_scoped_access(
        &mut conn, &state.pool, locale, table, pk, id, &auth.tenant_id, auth,
        resource, owner_col, dept_col,
    ).await
}

/// Day 120：任意业务表的单据级数据作用域校验（表/列名由调用方以内部常量传入）。
pub(crate) async fn ensure_table_scoped_access(
    conn: &mut PgConnection,
    pool: &sqlx::PgPool,
    locale: Locale,
    table: &str,
    pk: &str,
    id: i64,
    tenant: &str,
    auth: &crate::rbac::AuthContext,
    resource: &str,
    owner_col: &str,
    dept_col: &str,
) -> Result<(), ApiError> {
    let tcond = tenant_and(table, tenant);
    let exists_sql = format!(
        "SELECT 1::text FROM {} WHERE {} = CAST($1 AS bigint) AND del_flag = '0'{}",
        table, pk, tcond
    );
    if util::scalar(conn, &exists_sql, &[util::opt(id)]).await?.is_none() {
        return Err(util::not_found(locale, "bill.not_found"));
    }
    let (owners, depts) = crate::rbac::scoped_owners(pool, auth, resource).await;
    if owners.is_none() && depts.is_none() {
        return Ok(());
    }
    let scope_sql = format!(
        "SELECT 1::text FROM {} WHERE {} = CAST($1 AS bigint) AND del_flag = '0'{} \
         AND ({} = ANY(CAST($2 AS bigint[])) OR (CAST($3 AS bigint[]) IS NOT NULL AND {} = ANY(CAST($3 AS bigint[]))))",
        table, pk, tcond, owner_col, dept_col
    );
    if util::scalar(
        conn,
        &scope_sql,
        &[util::opt(id), crate::rbac::ids_literal(owners), crate::rbac::ids_literal(depts)],
    )
    .await?
    .is_none()
    {
        return Err(util::forbidden(locale, "auth.forbidden"));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Day 113：带行级数据作用域的通用单据查询 / 导出 / 创建（sales / purchase 文档第二轮）
// ---------------------------------------------------------------------------

fn scope_condition(table: &str, owner_col: &str, dept_col: &str, user_idx: usize, dept_idx: usize) -> String {
    format!(
        " AND (CAST(${user_idx} AS bigint[]) IS NULL OR {table}.{owner_col} = ANY(CAST(${user_idx} AS bigint[])) \
         OR (CAST(${dept_idx} AS bigint[]) IS NOT NULL AND {table}.{dept_col} = ANY(CAST(${dept_idx} AS bigint[]))))"
    )
}

/// 列表查询 + 行级数据作用域（资源 resource：ALL / SELF / DEPT / CUSTOM，归属 owner_col / dept_col）。
pub async fn list_scoped(
    state: State<AppState>,
    headers: HeaderMap,
    query: Query<ListQuery>,
    spec: &'static BillSpec,
    tenant: &str,
    auth: &crate::rbac::AuthContext,
    resource: &str,
    owner_col: &str,
    dept_col: &str,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let status = if spec.status_col.is_empty() { None } else { query.status() };
    let mut where_sql = format!("del_flag = '0'{} AND ({})", tenant_and(spec.table, tenant), spec.search);
    let mut count_params: Vec<Option<String>> = vec![kw.clone()];
    let mut list_params: Vec<Option<String>> = vec![kw.clone()];
    if !spec.status_col.is_empty() {
        let idx = count_params.len() + 1;
        where_sql.push_str(&format!(
            " AND (CAST(${idx} AS text) IS NULL OR CAST({}.{} AS text) = ${idx})",
            spec.table, spec.status_col
        ));
        count_params.push(status.clone());
        list_params.push(status);
    }
    let (owners, depts) = crate::rbac::scoped_owners(&state.pool, auth, resource).await;
    let user_filter = crate::rbac::ids_literal(owners);
    let dept_filter = crate::rbac::ids_literal(depts);
    let u_idx = count_params.len() + 1;
    let d_idx = u_idx + 1;
    let cond = scope_condition(spec.table, owner_col, dept_col, u_idx, d_idx);
    where_sql.push_str(&cond);
    count_params.push(user_filter.clone());
    count_params.push(dept_filter.clone());
    list_params.push(user_filter);
    list_params.push(dept_filter);
    let mut conn = state.pool.acquire().await?;
    let count_sql = format!("SELECT COUNT(*)::text FROM {} WHERE {}", spec.table, where_sql);
    let total = util::scalar(&mut conn, &count_sql, &count_params)
        .await?
        .unwrap_or_else(|| "0".to_string())
        .parse::<i64>()
        .unwrap_or(0);
    let limit_idx = list_params.len() + 1;
    let offset_idx = limit_idx + 1;
    list_params.push(util::opt(page_size));
    list_params.push(util::opt((page - 1) * page_size));
    let extra = if spec.extra_select.is_empty() {
        String::new()
    } else {
        format!(", {}", spec.extra_select)
    };
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {}{} FROM {} WHERE {} ORDER BY {} DESC LIMIT CAST(${} AS bigint) OFFSET CAST(${} AS bigint)) t",
        spec.select, extra, spec.table, where_sql, spec.pk, limit_idx, offset_idx
    );
    let items = util::rows(&mut conn, &sql, &list_params).await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "items": items,
        "total": total,
        "page": page,
        "page_size": page_size,
    }))))
}

/// 导出 XLSX + 行级数据作用域（与列表同口径）。
pub async fn export_scoped(
    state: State<AppState>,
    headers: HeaderMap,
    query: Query<ListQuery>,
    spec: &'static BillSpec,
    tenant: &str,
    auth: &crate::rbac::AuthContext,
    resource: &str,
    owner_col: &str,
    dept_col: &str,
) -> Result<Response, ApiError> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let kw = query.kw();
    let status = if spec.status_col.is_empty() { None } else { query.status() };
    let mut where_sql = format!("del_flag = '0'{} AND ({})", tenant_and(spec.table, tenant), spec.search);
    let mut params: Vec<Option<String>> = vec![kw];
    if !spec.status_col.is_empty() {
        let idx = params.len() + 1;
        where_sql.push_str(&format!(
            " AND (CAST(${idx} AS text) IS NULL OR CAST({}.{} AS text) = ${idx})",
            spec.table, spec.status_col
        ));
        params.push(status);
    }
    let (owners, depts) = crate::rbac::scoped_owners(&state.pool, auth, resource).await;
    let u_idx = params.len() + 1;
    let d_idx = u_idx + 1;
    where_sql.push_str(&scope_condition(spec.table, owner_col, dept_col, u_idx, d_idx));
    params.push(crate::rbac::ids_literal(owners));
    params.push(crate::rbac::ids_literal(depts));
    let extra = if spec.extra_select.is_empty() { String::new() } else { format!(", {}", spec.extra_select) };
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {}{} FROM {} WHERE {} ORDER BY {} DESC LIMIT 5000) t",
        spec.select, extra, spec.table, where_sql, spec.pk
    );
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, &sql, &params).await?;
    let columns: Vec<String> = match rows.first().and_then(Value::as_object) {
        Some(map) => map.keys().cloned().collect(),
        None => spec.select.split(',').map(|c| c.trim().split('.').last().unwrap_or("").trim().trim_matches('"').to_string()).filter(|c| !c.is_empty()).collect(),
    };
    let cols: Vec<(&str, &str)> = columns.iter().map(|name| (name.as_str(), name.as_str())).collect();
    let filename = format!("{}.xlsx", spec.table);
    super::wm_master::xlsx_response(&rows, &cols, spec.table, &filename).await
}

/// 创建单据并写入当前登录用户归属（create_by/create_dept，以及 owner_col 如 sales_rep_id）。
pub async fn create_scoped(
    state: State<AppState>,
    headers: HeaderMap,
    query: Query<ListQuery>,
    body: Value,
    spec: &'static BillSpec,
    tenant: &str,
    auth: &crate::rbac::AuthContext,
    owner_col: &str,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let dept_id: Option<i64> = sqlx::query_scalar(
        "SELECT dept_id FROM sys_user WHERE user_id = $1 AND tenant_id = $2 LIMIT 1",
    )
    .bind(auth.user_id)
    .bind(&auth.tenant_id)
    .fetch_optional(&mut *conn)
    .await
    .ok()
    .flatten()
    .flatten();
    let id = insert_header(conn, locale, spec, &body, tenant, Some((auth.user_id, dept_id, owner_col)))
        .await
        .map_err(|err| duplicate_or(err, locale))?;
    save_lines(conn, locale, spec, id, &body, tenant).await.map_err(|err| duplicate_or(err, locale))?;
    let row = detail(conn, locale, spec, id, tenant).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}


/// Day 115：详情 + 行级数据作用域校验（越权 403）。
pub async fn get_scoped(
    State(state): State<AppState>,
    headers: HeaderMap,
    query: Query<ListQuery>,
    id: i64,
    spec: &'static BillSpec,
    tenant: &str,
    auth: &crate::rbac::AuthContext,
    resource: &str,
    owner_col: &str,
    dept_col: &str,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    ensure_scoped_access(&mut conn, &state.pool, locale, spec, id, tenant, auth, resource, owner_col, dept_col).await?;
    drop(conn);
    get(State(state), headers, query, id, spec, tenant).await
}

/// Day 115：按主键更新（body 携带 pk）+ 行级数据作用域校验。
pub async fn update_root_scoped(
    State(state): State<AppState>,
    headers: HeaderMap,
    query: Query<ListQuery>,
    body: Value,
    spec: &'static BillSpec,
    tenant: &str,
    auth: &crate::rbac::AuthContext,
    resource: &str,
    owner_col: &str,
    dept_col: &str,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let id = body
        .get(&camel(spec.pk))
        .or_else(|| body.get(spec.pk))
        .and_then(util::value_as_i64)
        .ok_or_else(|| util::bad(locale, "bill.required"))?;
    let mut conn = state.pool.acquire().await?;
    ensure_scoped_access(&mut conn, &state.pool, locale, spec, id, tenant, auth, resource, owner_col, dept_col).await?;
    drop(conn);
    update_root(State(state), headers, query, body, spec, tenant).await
}

/// Day 115：批量删除（逗号分隔主键）+ 逐个行级数据作用域校验，任一越权整体拒绝。
pub async fn remove_many_scoped(
    State(state): State<AppState>,
    headers: HeaderMap,
    query: Query<ListQuery>,
    ids: String,
    spec: &'static BillSpec,
    tenant: &str,
    auth: &crate::rbac::AuthContext,
    resource: &str,
    owner_col: &str,
    dept_col: &str,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let parsed: Result<Vec<i64>, _> = ids
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::parse::<i64>)
        .collect();
    let parsed = parsed.map_err(|_| util::bad(locale, "bill.required"))?;
    if parsed.is_empty() {
        return Err(util::bad(locale, "bill.required"));
    }
    let mut conn = state.pool.acquire().await?;
    for id in &parsed {
        ensure_scoped_access(&mut conn, &state.pool, locale, spec, *id, tenant, auth, resource, owner_col, dept_col).await?;
    }
    drop(conn);
    remove_many(State(state), headers, query, ids, spec, tenant).await
}

/// Day 116/119：按路径主键删除 + 行级数据作用域校验，并保留原单删的状态锁定校验（ensure_editable）。
pub async fn remove_scoped(
    State(state): State<AppState>,
    headers: HeaderMap,
    query: Query<ListQuery>,
    id: i64,
    spec: &'static BillSpec,
    tenant: &str,
    auth: &crate::rbac::AuthContext,
    resource: &str,
    owner_col: &str,
    dept_col: &str,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    ensure_scoped_access(&mut conn, &state.pool, locale, spec, id, tenant, auth, resource, owner_col, dept_col).await?;
    drop(conn);
    remove(State(state), headers, query, id, spec, tenant).await
}

/// Day 116：按路径主键更新 + 行级数据作用域校验（适用于 PUT /xxx/{id} 的 BillSpec 资源）。
pub async fn update_scoped(
    State(state): State<AppState>,
    headers: HeaderMap,
    query: Query<ListQuery>,
    id: i64,
    body: Value,
    spec: &'static BillSpec,
    tenant: &str,
    auth: &crate::rbac::AuthContext,
    resource: &str,
    owner_col: &str,
    dept_col: &str,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    ensure_scoped_access(&mut conn, &state.pool, locale, spec, id, tenant, auth, resource, owner_col, dept_col).await?;
    drop(conn);
    update(State(state), headers, query, id, body, spec, tenant).await
}

/// Day 116：单据状态动作 + 行级数据作用域校验（先校验归属，再执行动作）。
pub async fn action_scoped(
    State(state): State<AppState>,
    headers: HeaderMap,
    query: Query<ListQuery>,
    id: i64,
    action_name: &str,
    spec: &'static BillSpec,
    tenant: &str,
    auth: &crate::rbac::AuthContext,
    resource: &str,
    owner_col: &str,
    dept_col: &str,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    ensure_scoped_access(&mut conn, &state.pool, locale, spec, id, tenant, auth, resource, owner_col, dept_col).await?;
    drop(conn);
    action(State(state), headers, query, id, action_name, spec, tenant).await
}
