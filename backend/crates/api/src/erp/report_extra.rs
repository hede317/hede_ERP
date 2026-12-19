//! 报表中心（Wave 2 价值最高未做模块之一）：SQL 数据集报表定义（rpt_definition，引擎 CRUD）+ 运行 + CSV 导出。
//! 安全约束：仅允许单条 SELECT / WITH 查询，拒绝多语句与写操作关键字；结果最多返回 500 行。

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use hede_ERP_common::ApiEnvelope;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::bill_api;
use crate::error::ApiResult;
use crate::locale;
use crate::routes::AppState;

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

/// 运行报表：GET /api/v1/erp/rpt/definitions/{id}/run?format=csv 可导出 CSV 文本（在 JSON 的 csv 字段中）。
pub async fn report_run(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(report_id): Path<i64>,
    Query(query): Query<RunQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let sql = util::scalar(
        &mut conn,
        "SELECT draft_json::text FROM rpt_definition WHERE report_id = CAST($1 AS bigint)",
        &[util::opt(report_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "bill.not_found"))?;
    let trimmed = sql.trim().trim_end_matches(';').trim();
    let lower = trimmed.to_lowercase();
    let starts_ok = lower.starts_with("select ") || lower.starts_with("select\n") || lower.starts_with("with ");
    let forbidden = ["insert ", "update ", "delete ", "drop ", "alter ", "truncate ", "create ", "grant ", "revoke ", ";"];
    if !starts_ok || forbidden.iter().any(|kw| lower.contains(kw)) {
        return Err(util::bad(locale, "rpt.invalid_sql"));
    }
    let wrapped = format!("SELECT row_to_json(t)::text FROM ({trimmed}) t LIMIT 500");
    let rows = util::rows(&mut conn, &wrapped, &[]).await?;
    let mut columns: Vec<String> = Vec::new();
    if let Some(first) = rows.first().and_then(|row| row.as_object()) {
        columns = first.keys().cloned().collect();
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
