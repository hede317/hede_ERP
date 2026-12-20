//! 报表中心（Wave 2 价值最高未做模块之一）：SQL 数据集报表定义（rpt_definition，引擎 CRUD）+ 运行 + CSV/Excel/原生 XLSX 导出。
//! 安全约束：仅允许单条 SELECT / WITH 查询，拒绝多语句与写操作关键字；结果最多返回 500 行。

use axum::body::Body;
use axum::extract::{Path, Query, State};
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
    if text.contains(',') || text.contains('"') || text.contains('\n') || text.contains('\r') {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

fn cell_text(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    }
}

/// 读取报表定义并执行只读 SQL 数据集，返回 (报表编码, 列名, 数据行)。
async fn load_report_dataset(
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

/// 运行报表：GET /api/v1/erp/rpt/definitions/{id}/run?format=csv 可导出 CSV 文本（在 JSON 的 csv 字段中）。
pub async fn report_run(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(report_id): Path<i64>,
    Query(query): Query<RunQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let (_code, columns, rows) = load_report_dataset(&mut conn, locale, report_id).await?;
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
    Path(report_id): Path<i64>,
    Query(query): Query<RunQuery>,
) -> Result<Response, ApiError> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let (code, columns, rows) = load_report_dataset(&mut conn, locale, report_id).await?;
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
