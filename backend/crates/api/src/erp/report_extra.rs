//! 报表中心（Wave 2 价值最高未做模块之一）：SQL 数据集报表定义（rpt_definition，引擎 CRUD）+ 运行 + CSV/Excel/原生 XLSX 导出。
//! 安全约束：仅允许单条 SELECT / WITH 查询，拒绝多语句与写操作关键字；结果最多返回 500 行。

use axum::body::Body;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue};
use axum::response::Response;
use axum::Json;
use hede_ERP_common::i18n::Locale;
use hede_ERP_common::ApiEnvelope;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::bill_api;
use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::rbac::{self, AuthContext};
use crate::routes::AppState;
use crate::xlsx::{self, Cell};

use super::bill::{BillSpec, Field, Kind};
use super::util;

static REPORT_FIELDS: &[Field] = &[
    Field { col: "code", kind: Kind::Text, required: true },
    Field { col: "name", kind: Kind::Text, required: true },
    Field { col: "kind", kind: Kind::Text, required: false },
    Field { col: "draft_json", kind: Kind::Text, required: true },
];
static REPORT: BillSpec = BillSpec {
    table: "rpt_definition",
    pk: "report_id",
    no_col: "",
    no_letter: "",
    status_col: "",
    initial_status: "",
    editable: &[],
    select: "report_id, code, name, kind, draft_json, status, draft_revision, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR code ILIKE '%' || $1 || '%' OR name ILIKE '%' || $1 || '%' OR kind ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: REPORT_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};

bill_api!(REPORT, report_list, report_get, report_create, report_update, report_remove, report_action);

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RunQuery {
    pub lang: Option<String>,
    pub format: Option<String>,
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn csv_escape(text: &str) -> String {
    util::csv_escape(text)
}

fn cell_text(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    }
}

/// 读取报表定义并执行只读 SQL 数据集，返回 (报表编码, 列名, 数据行)。
pub(crate) async fn load_report_dataset(
    conn: &mut sqlx::PgConnection,
    locale: Locale,
    report_id: i64,
) -> Result<(String, Vec<String>, Vec<Value>), ApiError> {
    let Some(def_row) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT code, draft_json::text AS draft_json FROM rpt_definition WHERE report_id = CAST($1 AS bigint)) t",
        &[util::opt(report_id)],
    )
    .await?
    else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    let code = def_row.get("code").and_then(Value::as_str).unwrap_or("").to_string();
    let sql = def_row
        .get("draft_json")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let trimmed = sql.trim().trim_end_matches(';').trim();
    let lower = trimmed.to_lowercase();
    let starts_ok = lower.starts_with("select ") || lower.starts_with("select\n") || lower.starts_with("with ");
    let forbidden = ["insert ", "update ", "delete ", "drop ", "alter ", "truncate ", "create ", "grant ", "revoke ", ";"];
    if !starts_ok || forbidden.iter().any(|kw| lower.contains(kw)) {
        return Err(util::bad(locale, "rpt.invalid_sql"));
    }
    let wrapped = format!("SELECT row_to_json(t)::text FROM ({trimmed}) t LIMIT 500");
    let rows = util::rows(conn, &wrapped, &[]).await?;
    let mut columns: Vec<String> = Vec::new();
    if let Some(first) = rows.first().and_then(|row| row.as_object()) {
        columns = first.keys().cloned().collect();
    }
    Ok((code, columns, rows))
}

/// Day 15：报表输出脱敏 —— 非 admin 用户按角色字段级权限（HIDDEN 剔除列 / MASK 脱敏）处理行与列，
/// 避免 CSV / Excel / XLSX 导出旁路绕过全局中间件的字段权限。
pub(crate) async fn apply_report_perms(
    state: &AppState,
    auth: &AuthContext,
    columns: &mut Vec<String>,
    rows: &mut Vec<Value>,
) {
    if auth.is_admin {
        return;
    }
    let (hidden, masked) = rbac::load_role_field_perms(&state.pool, &auth.tenant_id, &auth.role_keys).await;
    if hidden.is_empty() && masked.is_empty() {
        return;
    }
    rbac::apply_field_perms_to_rows(rows, &hidden, &masked);
    rbac::strip_hidden_columns(columns, &hidden);
}

/// 运行报表：GET /api/v1/erp/rpt/definitions/{id}/run?format=csv 可导出 CSV 文本（在 JSON 的 csv 字段中）。
pub async fn report_run(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(report_id): Path<i64>,
    Query(query): Query<RunQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let (code, mut columns, mut rows) = load_report_dataset(&mut conn, locale, report_id).await?;
    apply_report_perms(&state, &auth, &mut columns, &mut rows).await;
    if query.format.as_deref() == Some("pdf") {
        use base64::Engine;
        let bytes = crate::pdf::build_table_pdf(&code, &columns, &rows);
        return Ok(Json(ApiEnvelope::ok(json!({
            "code": code,
            "columns": columns,
            "rowCount": rows.len(),
            "fileName": format!("{}.pdf", if code.trim().is_empty() { format!("report-{report_id}") } else { code.clone() }),
            "contentType": "application/pdf",
            "fileSize": bytes.len(),
            "contentBase64": base64::engine::general_purpose::STANDARD.encode(&bytes),
        }))));
    }
    if query.format.as_deref() == Some("csv") {
        let mut out = String::new();
        out.push_str(&columns.iter().map(|c| csv_escape(c)).collect::<Vec<_>>().join(","));
        out.push('\n');
        for row in &rows {
            let cells: Vec<String> = columns.iter().map(|c| csv_escape(&cell_text(row.get(c)))).collect();
            out.push_str(&cells.join(","));
            out.push('\n');
        }
        return Ok(Json(ApiEnvelope::ok(json!({
            "columns": columns,
            "rowCount": rows.len(),
            "csv": out,
        }))));
    }
    if query.format.as_deref() == Some("excel") {
        // Excel 兼容 SpreadsheetML 2003 XML（.xls），无需新增依赖
        let mut xml = String::from(
            "<?xml version=\"1.0\"?>\n<?mso-application progid=\"Excel.Sheet\"?>\n<Workbook xmlns=\"urn:schemas-microsoft-com:office:spreadsheet\" xmlns:ss=\"urn:schemas-microsoft-com:office:spreadsheet\"><Worksheet ss:Name=\"Report\"><Table>",
        );
        xml.push_str("<Row>");
        for column in &columns {
            xml.push_str(&format!(
                "<Cell><Data ss:Type=\"String\">{}</Data></Cell>",
                xml_escape(column)
            ));
        }
        xml.push_str("</Row>");
        for row in &rows {
            xml.push_str("<Row>");
            for column in &columns {
                let cell = row.get(column);
                match cell {
                    Some(Value::Number(number)) => {
                        xml.push_str(&format!("<Cell><Data ss:Type=\"Number\">{number}</Data></Cell>"));
                    }
                    Some(Value::Null) | None => {
                        xml.push_str("<Cell><Data ss:Type=\"String\"></Data></Cell>");
                    }
                    Some(other) => {
                        xml.push_str(&format!(
                            "<Cell><Data ss:Type=\"String\">{}</Data></Cell>",
                            xml_escape(&cell_text(Some(other)))
                        ));
                    }
                }
            }
            xml.push_str("</Row>");
        }
        xml.push_str("</Table></Worksheet></Workbook>");
        return Ok(Json(ApiEnvelope::ok(json!({
            "columns": columns,
            "rowCount": rows.len(),
            "format": "excel",
            "excel": xml,
        }))));
    }
    Ok(Json(ApiEnvelope::ok(json!({
        "columns": columns,
        "rows": rows,
        "rowCount": rows.len(),
    }))))
}

/// 原生 XLSX 导出：GET /api/v1/erp/rpt/definitions/{id}/export
/// 返回 `application/vnd.openxmlformats-officedocument.spreadsheetml.sheet` 二进制流，可直接用 Excel/WPS 打开。
pub async fn report_export(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(report_id): Path<i64>,
    Query(query): Query<RunQuery>,
) -> Result<Response, ApiError> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let (code, mut columns, mut rows) = load_report_dataset(&mut conn, locale, report_id).await?;
    apply_report_perms(&state, &auth, &mut columns, &mut rows).await;
    let mut sheet_rows: Vec<Vec<Cell>> = Vec::with_capacity(rows.len());
    for row in &rows {
        let mut cells: Vec<Cell> = Vec::with_capacity(columns.len());
        for column in &columns {
            match row.get(column) {
                Some(Value::Number(number)) => cells.push(Cell::Number(number.to_string())),
                Some(Value::Null) | None => cells.push(Cell::Empty),
                Some(other) => cells.push(Cell::Text(cell_text(Some(other)))),
            }
        }
        sheet_rows.push(cells);
    }
    let sheet_name = if code.trim().is_empty() {
        format!("report-{report_id}")
    } else {
        code.trim().to_string()
    };
    let bytes = xlsx::build_workbook(&sheet_name, &columns, &sheet_rows);
    let mut response = Response::new(Body::from(bytes));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
    );
    let disposition = format!("attachment; filename=\"report-{report_id}.xlsx\"");
    if let Ok(value) = HeaderValue::from_str(&disposition) {
        response.headers_mut().insert(header::CONTENT_DISPOSITION, value);
    }
    Ok(response)
}

/// Day 14：报表图表数据（GET /api/v1/erp/rpt/definitions/{id}/chart?x=&y=&type=bar|line|pie）
/// 复用只读 SQL 数据集，按 x 列取标签、y 列取数值（非数值按 0 处理），供柱状/折线/饼图组件直接渲染。
pub async fn report_chart(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(report_id): Path<i64>,
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, params.get("lang").map(String::as_str));
    let chart_type_raw = params
        .get("type")
        .or_else(|| params.get("chartType"))
        .map(|value| value.trim().to_lowercase())
        .unwrap_or_else(|| "bar".to_string());
    let chart_type = if matches!(chart_type_raw.as_str(), "bar" | "line" | "pie") {
        chart_type_raw
    } else {
        "bar".to_string()
    };
    let mut conn = state.pool.acquire().await?;
    let (code, mut columns, mut rows) = load_report_dataset(&mut conn, locale, report_id).await?;
    apply_report_perms(&state, &auth, &mut columns, &mut rows).await;
    let x_col = params
        .get("x")
        .or_else(|| params.get("xAxis"))
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .or_else(|| columns.first().cloned())
        .unwrap_or_default();
    let numeric_columns: Vec<String> = columns
        .iter()
        .filter(|column| {
            rows.iter().any(|row| matches!(row.get(column.as_str()), Some(Value::Number(_))))
        })
        .cloned()
        .collect();
    let y_col = params
        .get("y")
        .or_else(|| params.get("yAxis"))
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .or_else(|| {
            numeric_columns
                .iter()
                .find(|column| **column != x_col)
                .cloned()
        })
        .or_else(|| columns.iter().find(|column| **column != x_col).cloned())
        .unwrap_or_default();
    let mut labels: Vec<Value> = Vec::with_capacity(rows.len());
    let mut values: Vec<f64> = Vec::with_capacity(rows.len());
    let mut max_value = 0.0f64;
    for row in &rows {
        let label = cell_text(row.get(x_col.as_str()));
        labels.push(json!(label));
        let value = match row.get(y_col.as_str()) {
            Some(Value::Number(number)) => number.as_f64().unwrap_or(0.0),
            Some(Value::String(text)) => text.trim().parse::<f64>().unwrap_or(0.0),
            _ => 0.0,
        };
        if value > max_value {
            max_value = value;
        }
        values.push(value);
    }
    Ok(Json(ApiEnvelope::ok(json!({
        "reportId": report_id,
        "code": code,
        "chartType": chart_type,
        "x": x_col,
        "y": y_col,
        "labels": labels,
        "values": values,
        "maxValue": max_value,
        "rowCount": rows.len(),
    }))))
}
