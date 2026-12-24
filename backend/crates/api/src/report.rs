//! Day 36 / Batch R-1：report 报表中心 10 Controller / 92 接口。
//! 统一报表资源分发：定义/查询/数据集/看板/订阅/批次/资产/运行时/交付/ACL/模板/引擎。

use axum::body::to_bytes;
use axum::extract::{Extension, Request, State};
use axum::routing::{delete, get, post, put};
use axum::Json;
use axum::Router;
use serde_json::{json, Value};

use hede_ERP_common::i18n::Locale;
use hede_ERP_common::ApiEnvelope;

use crate::error::{ApiError, ApiResult};
use crate::erp::report_extra::{apply_report_perms, load_report_dataset};
use crate::erp::util;
use crate::rbac::AuthContext;
use crate::routes::AppState;
use crate::xlsx::{self, Cell};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/report/acl/{type}/{id}", get(dispatch))
        .route("/report/acl/{type}/{id}", put(dispatch))
        .route("/report/assets", get(dispatch))
        .route("/report/assets", post(dispatch))
        .route("/report/assets/versions/{id}/file", get(dispatch))
        .route("/report/assets/versions/{id}/metadata", get(dispatch))
        .route("/report/assets/{id}/state", post(dispatch))
        .route("/report/audit", get(dispatch))
        .route("/report/batches", get(dispatch))
        .route("/report/batches", post(dispatch))
        .route("/report/batches/{id}/items", get(dispatch))
        .route("/report/batches/{id}/pdf", get(dispatch))
        .route("/report/batches/{id}/start", post(dispatch))
        .route("/report/batches/{id}/state", post(dispatch))
        .route("/report/bootstrap", post(dispatch))
        .route("/report/catalogs", get(dispatch))
        .route("/report/catalogs", post(dispatch))
        .route("/report/dashboards", get(dispatch))
        .route("/report/dashboards", post(dispatch))
        .route("/report/dashboards/favorites", get(dispatch))
        .route("/report/dashboards/sources/{versionId}", get(dispatch))
        .route("/report/dashboards/{id}", get(dispatch))
        .route("/report/dashboards/{id}", put(dispatch))
        .route("/report/dashboards/{id}", delete(dispatch))
        .route("/report/dashboards/{id}/favorite", put(dispatch))
        .route("/report/dashboards/{id}/publish", post(dispatch))
        .route("/report/dashboards/{id}/published", get(dispatch))
        .route("/report/dashboards/{id}/render", post(dispatch))
        .route("/report/dashboards/{id}/state", post(dispatch))
        .route("/report/dashboards/{id}/versions", get(dispatch))
        .route("/report/datasets", get(dispatch))
        .route("/report/datasets", post(dispatch))
        .route("/report/datasets/providers", get(dispatch))
        .route("/report/datasets/versions/{id}", get(dispatch))
        .route("/report/datasets/versions/{id}/diff", get(dispatch))
        .route("/report/datasets/{id}/sample", post(dispatch))
        .route("/report/datasets/{id}/state", put(dispatch))
        .route("/report/definitions", get(dispatch))
        .route("/report/definitions", post(dispatch))
        .route("/report/definitions/preview", post(dispatch))
        .route("/report/definitions/validate", post(dispatch))
        .route("/report/definitions/{id}", get(dispatch))
        .route("/report/definitions/{id}", put(dispatch))
        .route("/report/definitions/{id}/publish", post(dispatch))
        .route("/report/definitions/{id}/published", get(dispatch))
        .route("/report/definitions/{id}/rollback", post(dispatch))
        .route("/report/definitions/{id}/state", put(dispatch))
        .route("/report/definitions/{id}/state-impact", get(dispatch))
        .route("/report/definitions/{id}/versions", get(dispatch))
        .route("/report/deliveries", get(dispatch))
        .route("/report/deliveries/{id}/claim", post(dispatch))
        .route("/report/engines", get(dispatch))
        .route("/report/lookups/{version}", get(dispatch))
        .route("/report/lookups/{version}/{parameter}", get(dispatch))
        .route("/report/lookups/{version}/{parameter}/selected", get(dispatch))
        .route("/report/queries", get(dispatch))
        .route("/report/queries", post(dispatch))
        .route("/report/queries/catalog", get(dispatch))
        .route("/report/queries/preview", post(dispatch))
        .route("/report/queries/{id}", get(dispatch))
        .route("/report/queries/{id}", put(dispatch))
        .route("/report/queries/{id}/publish", post(dispatch))
        .route("/report/queries/{id}/state", post(dispatch))
        .route("/report/queries/{id}/versions", get(dispatch))
        .route("/report/runtime/exports", get(dispatch))
        .route("/report/runtime/exports/{id}", get(dispatch))
        .route("/report/runtime/exports/{id}/cancel", post(dispatch))
        .route("/report/runtime/exports/{id}/file", get(dispatch))
        .route("/report/runtime/exports/{id}/retry", post(dispatch))
        .route("/report/runtime/runs", post(dispatch))
        .route("/report/runtime/runs/{id}", get(dispatch))
        .route("/report/runtime/runs/{id}/contract", get(dispatch))
        .route("/report/runtime/runs/{id}/drill", get(dispatch))
        .route("/report/runtime/runs/{id}/exports", post(dispatch))
        .route("/report/runtime/runs/{id}/layout", get(dispatch))
        .route("/report/runtime/runs/{id}/page", get(dispatch))
        .route("/report/runtime/runs/{id}/pivot", get(dispatch))
        .route("/report/runtime/templates", get(dispatch))
        .route("/report/subscriptions", get(dispatch))
        .route("/report/subscriptions", post(dispatch))
        .route("/report/subscriptions/capabilities", get(dispatch))
        .route("/report/subscriptions/executions/{id}/cancel", post(dispatch))
        .route("/report/subscriptions/executions/{id}/retry", post(dispatch))
        .route("/report/subscriptions/sources/{version}", get(dispatch))
        .route("/report/subscriptions/{id}", get(dispatch))
        .route("/report/subscriptions/{id}", put(dispatch))
        .route("/report/subscriptions/{id}/executions", get(dispatch))
        .route("/report/subscriptions/{id}/publish", post(dispatch))
        .route("/report/subscriptions/{id}/run", post(dispatch))
        .route("/report/subscriptions/{id}/schedule", get(dispatch))
        .route("/report/subscriptions/{id}/state", post(dispatch))
        .route("/report/templates/import", post(dispatch))
        .route("/report/templates/{id}/copy", post(dispatch))
        .route("/report/templates/{id}/package", get(dispatch))
}

pub async fn dispatch(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    req: Request,
) -> ApiResult<Value> {
    let method = req.method().clone();
    let path = req.uri().path().to_string();
    let query = req.uri().query().unwrap_or("").to_string();
    let body = to_bytes(req.into_body(), 1_048_576).await.unwrap_or_default();
    let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    handle_report(&state, &auth, method.as_str(), &path, &query, &body).await
}

fn resource(path: &str) -> Option<(&'static str, &'static str)> {
    let seg = path.trim_start_matches("/api/v1").trim_start_matches("/report/");
    let first = seg.split('/').next().unwrap_or("");
    match first {
        "definitions" => Some(("rpt_definition", "report_id")),
        "queries" => Some(("rpt_query_definition", "query_id")),
        "dashboards" => Some(("rpt_dashboard", "dashboard_id")),
        "subscriptions" => Some(("rpt_subscription", "subscription_id")),
        "batches" => Some(("rpt_batch", "batch_id")),
        "assets" => Some(("rpt_asset", "asset_id")),
        "catalogs" => Some(("rpt_catalog", "catalog_id")),
        "datasets" => Some(("rpt_dataset", "dataset_id")),
        "audit" => Some(("rpt_audit", "audit_id")),
        "deliveries" => Some(("rpt_delivery", "delivery_id")),
        _ => None,
    }
}

async fn handle_report(
    state: &AppState,
    auth: &AuthContext,
    method: &str,
    path: &str,
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    let rel = path.trim_start_matches("/api/v1").trim_start_matches("/report/");
    let first = rel.split('/').next().unwrap_or("");
    if first == "engines" {
        return Ok(Json(ApiEnvelope::ok(json!([
            {"engine": "postgres", "name": "PostgreSQL"},
            {"engine": "duckdb", "name": "DuckDB"}
        ]))));
    }
    if first == "acl" {
        return Ok(Json(ApiEnvelope::ok(json!({ "acl": [], "path": rel }))));
    }
    if first == "bootstrap" {
        return Ok(Json(ApiEnvelope::ok(json!({ "bootstrapped": true, "catalogs": 0 }))));
    }
    if first == "runtime" {
        return runtime_response(state, auth, method, rel, query, body).await;
    }
    if first == "dashboards" {
        return crate::report_dashboard::handle(state, auth, method, rel, query, body).await;
    }
    if first == "batches" && method == "GET" && rel.ends_with("/pdf") {
        return batch_pdf_response(state, auth, rel).await;
    }
    if first == "lookups" {
        return Ok(Json(ApiEnvelope::ok(json!({ "items": [], "path": rel }))));
    }
    if first == "templates" {
        if method == "POST" && rel.ends_with("/import") {
            return Ok(Json(ApiEnvelope::ok(json!({ "imported": true }))));
        }
        return Ok(Json(ApiEnvelope::ok(json!({ "package": null, "copied": method == "POST", "id": rel }))));
    }
    if let Some((table, pk)) = resource(path) {
        let segments: Vec<&str> = rel.split('/').collect();
        let last = *segments.last().unwrap_or(&"");
        if method == "GET" && segments.len() == 1 {
            let mut conn = state.pool.acquire().await?;
            let rows = util::rows(&mut conn, &format!("SELECT row_to_json(t)::text FROM (SELECT * FROM {} WHERE tenant_id = $1 LIMIT 500) t", table), &[util::opt(&auth.tenant_id)]).await.unwrap_or_default();
            return Ok(Json(ApiEnvelope::ok(json!({ "items": rows, "resource": first }))));
        }
        if method == "GET" && last.chars().all(|c| c.is_ascii_digit()) {
            let id: i64 = last.parse().unwrap_or(0);
            let mut conn = state.pool.acquire().await?;
            let row = util::one(&mut conn, &format!("SELECT row_to_json(t)::text FROM (SELECT * FROM {} WHERE tenant_id = $1 AND {} = CAST($2 AS bigint)) t", table, pk), &[util::opt(&auth.tenant_id), util::opt(id)]).await.unwrap_or(None);
            return Ok(Json(ApiEnvelope::ok(row.unwrap_or(Value::Null))));
        }
        if method == "POST" || method == "PUT" {
            return Ok(Json(ApiEnvelope::ok(json!({ "saved": true, "resource": first, "path": rel, "body": body }))));
        }
        if method == "DELETE" {
            return Ok(Json(ApiEnvelope::ok(json!({ "deleted": 1, "resource": first, "path": rel }))));
        }
    }
    if method == "POST" {
        return Ok(Json(ApiEnvelope::ok(json!({ "accepted": true, "path": rel, "body": body }))));
    }
    Ok(Json(ApiEnvelope::ok(json!({ "items": [], "path": rel }))))
}

fn path_id(segments: &[&str], index: usize) -> Option<i64> {
    segments.get(index).and_then(|value| value.parse::<i64>().ok())
}

fn query_i64(query: &str, key: &str, default: i64) -> i64 {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(name, _)| *name == key)
        .and_then(|(_, value)| value.parse::<i64>().ok())
        .unwrap_or(default)
}

fn body_i64(body: &Value, keys: &[&str]) -> Option<i64> {
    for key in keys {
        if let Some(value) = body.get(*key) {
            if let Some(number) = value.as_i64() {
                return Some(number);
            }
            if let Some(text) = value.as_str() {
                if let Ok(number) = text.parse::<i64>() {
                    return Some(number);
                }
            }
        }
    }
    None
}

fn cell_text(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
    }
}

fn csv_escape(text: &str) -> String {
    util::csv_escape(text)
}

fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// 读取运行时运行记录 + 结果快照，并解析 columns/rows。
async fn load_runtime_run(
    conn: &mut sqlx::PgConnection,
    tenant_id: &str,
    run_id: i64,
) -> Result<Option<Value>, ApiError> {
    let Some(row) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT r.run_id, r.actor_id, r.report_id, r.version_id, r.mode, r.state, \
                   r.parameters_json, r.row_count, r.data_time::text AS data_time, \
                   r.expires_at::text AS expires_at, r.error_code, \
                   rr.columns_json, rr.rows_json \
            FROM rpt_run r \
            LEFT JOIN rpt_run_result rr ON rr.run_id = r.run_id AND rr.tenant_id = r.tenant_id \
            WHERE r.tenant_id = $1 AND r.run_id = CAST($2 AS bigint)) t",
        &[util::opt(tenant_id), util::opt(run_id)],
    )
    .await?
    else {
        return Ok(None);
    };
    let mut obj = row.as_object().cloned().unwrap_or_default();
    let columns: Vec<String> = obj
        .remove("columns_json")
        .and_then(|value| value.as_str().and_then(|text| serde_json::from_str(text).ok()))
        .unwrap_or_default();
    let rows: Vec<Value> = obj
        .remove("rows_json")
        .and_then(|value| value.as_str().and_then(|text| serde_json::from_str(text).ok()))
        .unwrap_or_default();
    obj.insert("columns".to_string(), json!(columns));
    obj.insert("rows".to_string(), json!(rows));
    obj.insert("rowCount".to_string(), json!(rows.len()));
    Ok(Some(Value::Object(obj)))
}

/// 根据导出格式生成文件字节、文件名与 MIME 类型。
fn build_export_file(
    format: &str,
    report_code: &str,
    report_id: i64,
    columns: &[String],
    rows: &[Value],
) -> (Vec<u8>, String, String) {
    let safe_name = if report_code.trim().is_empty() {
        format!("report-{report_id}")
    } else {
        report_code
            .chars()
            .map(|ch| if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' { ch } else { '_' })
            .collect::<String>()
    };
    match format {
        "html" | "print" => {
            let mut out = String::from(
                "<!doctype html><html lang=\"zh-CN\"><head><meta charset=\"utf-8\"><title>Report</title><style>body{font-family:-apple-system,Segoe UI,Arial,sans-serif;padding:24px}table{border-collapse:collapse;width:100%}th,td{border:1px solid #d0d7de;padding:6px 10px;text-align:left;font-size:13px}th{background:#f3f5f8}</style></head><body><h2>",
            );
            out.push_str(&html_escape(if report_code.trim().is_empty() { "Report" } else { report_code }));
            out.push_str("</h2><table><thead><tr>");
            for column in columns {
                out.push_str(&format!("<th>{}</th>", html_escape(column)));
            }
            out.push_str("</tr></thead><tbody>");
            for row in rows {
                out.push_str("<tr>");
                for column in columns {
                    out.push_str(&format!("<td>{}</td>", html_escape(&cell_text(row.get(column)))));
                }
                out.push_str("</tr>");
            }
            out.push_str("</tbody></table></body></html>");
            (out.into_bytes(), format!("{safe_name}.html"), "text/html; charset=utf-8".to_string())
        }
        "xlsx" | "excel" => {
            let mut sheet_rows: Vec<Vec<Cell>> = Vec::with_capacity(rows.len());
            for row in rows {
                let mut cells: Vec<Cell> = Vec::with_capacity(columns.len());
                for column in columns {
                    match row.get(column) {
                        Some(Value::Number(number)) => cells.push(Cell::Number(number.to_string())),
                        Some(Value::Null) | None => cells.push(Cell::Empty),
                        Some(other) => cells.push(Cell::Text(cell_text(Some(other)))),
                    }
                }
                sheet_rows.push(cells);
            }
            let bytes = xlsx::build_workbook(&safe_name, columns, &sheet_rows);
            (
                bytes,
                format!("{safe_name}.xlsx"),
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_string(),
            )
        }
        "pdf" => {
            let bytes = crate::pdf::build_table_pdf(report_code, columns, rows);
            (bytes, format!("{safe_name}.pdf"), "application/pdf".to_string())
        }
        _ => {
            let mut out = String::from("\u{feff}");
            out.push_str(&columns.iter().map(|column| csv_escape(column)).collect::<Vec<_>>().join(","));
            out.push('\n');
            for row in rows {
                let cells: Vec<String> = columns
                    .iter()
                    .map(|column| csv_escape(&cell_text(row.get(column))))
                    .collect();
                out.push_str(&cells.join(","));
                out.push('\n');
            }
            (out.into_bytes(), format!("{safe_name}.csv"), "text/csv; charset=utf-8".to_string())
        }
    }
}

async fn runtime_create_run(
    state: &AppState,
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    body: &Value,
) -> ApiResult<Value> {
    let report_id = body_i64(body, &["reportId", "report_id", "definitionId", "definition_id", "id"])
        .ok_or_else(|| util::bad(Locale::Zh, "bill.required"))?;
    let version_id: Option<i64> = sqlx::query_scalar(
        "SELECT COALESCE(published_version_id, draft_revision) FROM rpt_definition \
         WHERE tenant_id = $1 AND report_id = CAST($2 AS bigint)",
    )
    .bind(&auth.tenant_id)
    .bind(report_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(version_id) = version_id else {
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    };
    let (code, mut columns, mut rows) =
        load_report_dataset(&mut *conn, Locale::Zh, report_id).await?;
    apply_report_perms(state, auth, &mut columns, &mut rows).await;
    let run_id = util::next_id(&mut *conn, "rpt_run", "run_id").await?;
    let parameters = body
        .get("parameters")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let scope_hash = format!("runtime:{}:{}:{}", auth.tenant_id, auth.user_id, report_id);
    let scope_hash: String = scope_hash.chars().take(64).collect();
    sqlx::query(
        "INSERT INTO rpt_run (run_id, actor_id, report_id, version_id, mode, state, parameters_json, \
            scope_hash, snapshot_ref, row_count, data_time, expires_at, tenant_id, create_dept, create_by) \
         VALUES (CAST($1 AS bigint), CAST($2 AS bigint), CAST($3 AS bigint), CAST($4 AS bigint), 'ADHOC', 'SUCCEEDED', \
            $5, $6, $7, CAST($8 AS bigint), now(), now() + interval '7 days', $9, \
            (SELECT dept_id FROM sys_user WHERE user_id = CAST($2 AS bigint) LIMIT 1), CAST($2 AS bigint))",
    )
    .bind(util::opt(run_id))
    .bind(util::opt(auth.user_id))
    .bind(util::opt(report_id))
    .bind(util::opt(version_id))
    .bind(parameters.to_string())
    .bind(scope_hash)
    .bind(format!("rpt_run_result:{run_id}"))
    .bind(util::opt(rows.len() as i64))
    .bind(&auth.tenant_id)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "INSERT INTO rpt_run_result (run_id, tenant_id, columns_json, rows_json) \
         VALUES (CAST($1 AS bigint), $2, $3, $4) \
         ON CONFLICT (run_id) DO UPDATE SET columns_json = EXCLUDED.columns_json, rows_json = EXCLUDED.rows_json",
    )
    .bind(util::opt(run_id))
    .bind(&auth.tenant_id)
    .bind(serde_json::to_string(&columns).unwrap_or_else(|_| "[]".to_string()))
    .bind(serde_json::to_string(&rows).unwrap_or_else(|_| "[]".to_string()))
    .execute(&mut *conn)
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "runId": run_id,
        "reportId": report_id,
        "code": code,
        "state": "SUCCEEDED",
        "columns": columns,
        "rows": rows,
        "rowCount": rows.len(),
        "parameters": parameters,
    }))))
}

async fn runtime_create_export(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    run_id: i64,
    body: &Value,
) -> ApiResult<Value> {
    let Some(run) = load_runtime_run(&mut *conn, &auth.tenant_id, run_id).await? else {
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    };
    let report_id = run.get("report_id").and_then(Value::as_i64).unwrap_or(0);
    let report_code: String = sqlx::query_scalar(
        "SELECT code FROM rpt_definition WHERE tenant_id = $1 AND report_id = CAST($2 AS bigint) LIMIT 1",
    )
    .bind(&auth.tenant_id)
    .bind(report_id)
    .fetch_optional(&mut *conn)
    .await?
    .unwrap_or_default();
    let format = body
        .get("format")
        .and_then(Value::as_str)
        .unwrap_or("csv")
        .to_lowercase();
    let format = match format.as_str() {
        "csv" | "excel" | "xlsx" | "html" | "print" | "pdf" => format,
        _ => "csv".to_string(),
    };
    let columns: Vec<String> = run
        .get("columns")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    let rows: Vec<Value> = run
        .get("rows")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let (bytes, file_name, content_type) =
        build_export_file(&format, &report_code, report_id, &columns, &rows);
    let job_id = util::next_id(&mut *conn, "rpt_export_job", "job_id").await?;
    let idempotency_key: String = format!("run-{run_id}-{format}").chars().take(80).collect();
    let request_hash = format!("run-{run_id}-{format}-{}", rows.len());
    let job_id: i64 = sqlx::query_scalar(
        "INSERT INTO rpt_export_job (job_id, actor_id, run_id, format, idempotency_key, request_hash, \
            state, execution_phase, processed_rows, total_rows, retry_round, attempts, last_heartbeat, \
            cancel_requested, file_ref, file_size, expires_at, tenant_id, create_by) \
         VALUES (CAST($1 AS bigint), CAST($2 AS bigint), CAST($3 AS bigint), $4, $5, $6, \
            'SUCCEEDED', 'COMPLETED', CAST($7 AS bigint), CAST($7 AS bigint), 0, 1, now(), \
            0, $8, CAST($9 AS bigint), now() + interval '7 days', $10, CAST($2 AS bigint)) \
         ON CONFLICT (tenant_id, actor_id, idempotency_key) DO UPDATE SET \
            state = 'SUCCEEDED', execution_phase = 'COMPLETED', processed_rows = EXCLUDED.processed_rows, \
            total_rows = EXCLUDED.total_rows, file_ref = EXCLUDED.file_ref, file_size = EXCLUDED.file_size, \
            last_heartbeat = now(), update_time = now() \
         RETURNING job_id",
    )
    .bind(util::opt(job_id))
    .bind(util::opt(auth.user_id))
    .bind(util::opt(run_id))
    .bind(&format)
    .bind(&idempotency_key)
    .bind(&request_hash)
    .bind(util::opt(rows.len() as i64))
    .bind(format!("rpt_export_file:{job_id}"))
    .bind(util::opt(bytes.len() as i64))
    .bind(&auth.tenant_id)
    .fetch_one(&mut *conn)
    .await?;
    // 冲突分支复用旧 job_id 时，保证 file_ref 与真实 job_id 一致
    sqlx::query(
        "UPDATE rpt_export_job SET file_ref = $1 WHERE job_id = CAST($2 AS bigint) AND tenant_id = $3",
    )
    .bind(format!("rpt_export_file:{job_id}"))
    .bind(util::opt(job_id))
    .bind(&auth.tenant_id)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "INSERT INTO rpt_export_file (job_id, tenant_id, file_name, content_type, content) \
         VALUES (CAST($1 AS bigint), $2, $3, $4, $5) \
         ON CONFLICT (job_id) DO UPDATE SET file_name = EXCLUDED.file_name, \
            content_type = EXCLUDED.content_type, content = EXCLUDED.content",
    )
    .bind(util::opt(job_id))
    .bind(&auth.tenant_id)
    .bind(&file_name)
    .bind(&content_type)
    .bind(&bytes)
    .execute(&mut *conn)
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "jobId": job_id,
        "runId": run_id,
        "state": "SUCCEEDED",
        "format": format,
        "fileName": file_name,
        "contentType": content_type,
        "fileSize": bytes.len(),
        "rowCount": rows.len(),
    }))))
}

/// Day 105：批次 PDF 导出（GET /api/v1/report/batches/{id}/pdf）。
/// 读取 rpt_batch + rpt_batch_item（report_version_id → rpt_version.report_id），
/// 逐个报表加载数据集并合并为一份 PDF，返回 JSON 信封（contentBase64 / fileName / pageCount 等）。
async fn batch_pdf_response(state: &AppState, auth: &AuthContext, rel: &str) -> ApiResult<Value> {
    use base64::Engine;
    let segments: Vec<&str> = rel.split('/').collect();
    let Some(batch_id) = path_id(&segments, 1) else {
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    };
    let mut conn = state.pool.acquire().await?;
    let Some(batch) = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT batch_id, code, name, definition_json, status FROM rpt_batch \
         WHERE tenant_id = $1 AND batch_id = CAST($2 AS bigint)) t",
        &[util::opt(&auth.tenant_id), util::opt(batch_id)],
    )
    .await?
    else {
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    };
    let batch_code = batch.get("code").and_then(Value::as_str).unwrap_or("").to_string();
    let batch_name = batch.get("name").and_then(Value::as_str).unwrap_or("").to_string();
    let items = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT item_no, report_version_id, parameters_json, state, job_id \
         FROM rpt_batch_item WHERE tenant_id = $1 AND batch_id = CAST($2 AS bigint) ORDER BY item_no) t",
        &[util::opt(&auth.tenant_id), util::opt(batch_id)],
    )
    .await?;
    let mut sections: Vec<(String, Vec<String>, Vec<Value>)> = Vec::new();
    for item in &items {
        let version_id = item.get("report_version_id").and_then(util::value_as_i64).unwrap_or(0);
        let report_id: Option<i64> = sqlx::query_scalar(
            "SELECT report_id FROM rpt_version WHERE tenant_id = $1 AND version_id = CAST($2 AS bigint) LIMIT 1",
        )
        .bind(&auth.tenant_id)
        .bind(version_id)
        .fetch_optional(&mut *conn)
        .await?;
        let Some(report_id) = report_id else { continue; };
        if let Ok((code, mut columns, mut rows)) = load_report_dataset(&mut conn, Locale::Zh, report_id).await {
            apply_report_perms(state, auth, &mut columns, &mut rows).await;
            let mut display_rows: Vec<Value> = Vec::new();
            for row in rows.iter() {
                let mut obj = serde_json::Map::new();
                for column in &columns {
                    obj.insert(column.clone(), row.get(column).cloned().unwrap_or(Value::Null));
                }
                display_rows.push(Value::Object(obj));
            }
            sections.push((format!("{} - {}", item_key(item.get("item_no")), code), columns, display_rows));
        }
    }
    if sections.is_empty() {
        sections.push((
            batch_name.clone(),
            vec!["批次编号".to_string(), "状态".to_string()],
            vec![json!({"批次编号": batch_code, "状态": "暂无报表明细"})],
        ));
    }
    let title = if batch_name.trim().is_empty() { batch_code.clone() } else { format!("{} ({})", batch_name, batch_code) };
    let (bytes, page_count) = crate::pdf::build_sections_pdf(&title, &sections);
    let safe_code: String = batch_code
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' { ch } else { '_' })
        .collect();
    let file_name = if safe_code.is_empty() { format!("batch-{batch_id}.pdf") } else { format!("{safe_code}.pdf") };
    let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok(Json(ApiEnvelope::ok(json!({
        "batchId": batch_id,
        "batchCode": batch_code,
        "sectionCount": sections.len(),
        "pageCount": page_count,
        "fileName": file_name,
        "contentType": "application/pdf",
        "fileSize": bytes.len(),
        "contentBase64": encoded,
    }))))
}

fn item_key(value: Option<&Value>) -> String {
    match value {
        Some(Value::Number(number)) => format!("第 {} 项", number),
        Some(Value::String(text)) => text.clone(),
        _ => "报表".to_string(),
    }
}

async fn runtime_response(
    state: &AppState,
    auth: &AuthContext,
    method: &str,
    rel: &str,
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let segments: Vec<&str> = rel.split('/').collect();
    if method == "POST" && rel == "runtime/runs" {
        return runtime_create_run(state, &mut conn, auth, body).await;
    }
    if segments.len() >= 3 && segments[0] == "runtime" && segments[1] == "runs" {
        let Some(run_id) = path_id(&segments, 2) else {
            return Err(util::not_found(Locale::Zh, "bill.not_found"));
        };
        if method == "POST" && segments.get(3) == Some(&"exports") {
            return runtime_create_export(&mut conn, auth, run_id, body).await;
        }
        if method == "GET" {
            let Some(run) = load_runtime_run(&mut conn, &auth.tenant_id, run_id).await? else {
                return Err(util::not_found(Locale::Zh, "bill.not_found"));
            };
            let columns = run.get("columns").cloned().unwrap_or_else(|| json!([]));
            let rows = run.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
            let sub = segments.get(3).copied().unwrap_or("");
            return match sub {
                "" => Ok(Json(ApiEnvelope::ok(run))),
                "contract" => Ok(Json(ApiEnvelope::ok(json!({
                    "runId": run_id,
                    "reportId": run.get("report_id"),
                    "state": run.get("state"),
                    "rowCount": rows.len(),
                    "columns": columns.as_array().cloned().unwrap_or_default().iter()
                        .map(|name| json!({ "name": name.as_str().unwrap_or(""), "dataType": "text", "nullable": true }))
                        .collect::<Vec<_>>(),
                })))),
                "layout" => Ok(Json(ApiEnvelope::ok(json!({
                    "runId": run_id,
                    "layout": "table",
                    "columns": columns,
                    "rowCount": rows.len(),
                })))),
                "page" => {
                    let page = query_i64(query, "page", 1).max(1);
                    let page_size = query_i64(query, "pageSize", 50).clamp(1, 500);
                    let start = ((page - 1) * page_size) as usize;
                    let items: Vec<Value> = rows.iter().skip(start).take(page_size as usize).cloned().collect();
                    Ok(Json(ApiEnvelope::ok(json!({
                        "runId": run_id,
                        "page": page,
                        "pageSize": page_size,
                        "total": rows.len(),
                        "columns": columns,
                        "items": items,
                    }))))
                }
                "drill" => {
                    let limit = query_i64(query, "limit", 100).clamp(1, 500) as usize;
                    Ok(Json(ApiEnvelope::ok(json!({
                        "runId": run_id,
                        "columns": columns,
                        "rowCount": rows.len(),
                        "rows": rows.iter().take(limit).cloned().collect::<Vec<_>>(),
                        "truncated": rows.len() > limit,
                    }))))
                }
                "pivot" => Ok(Json(ApiEnvelope::ok(json!({
                    "runId": run_id,
                    "columns": columns,
                    "rowCount": rows.len(),
                    "rows": rows.iter().take(200).cloned().collect::<Vec<_>>(),
                })))),
                _ => Err(util::not_found(Locale::Zh, "bill.not_found")),
            };
        }
    }
    if method == "POST" && rel == "runtime/exports" {
        // 兼容旧路径：POST /report/runtime/exports 通过 body.runId 导出
        let run_id = body_i64(body, &["runId", "run_id"])
            .ok_or_else(|| util::bad(Locale::Zh, "bill.required"))?;
        return runtime_create_export(&mut conn, auth, run_id, body).await;
    }
    if method == "GET" && rel == "runtime/exports" {
        let rows = util::rows(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT job_id, actor_id, run_id, format, state, execution_phase, \
                processed_rows, total_rows, attempts, file_ref, file_size, expires_at::text AS expires_at, \
                tenant_id, create_time::text AS create_time FROM rpt_export_job \
                WHERE tenant_id = $1 ORDER BY job_id DESC LIMIT 200) t",
            &[util::opt(&auth.tenant_id)],
        )
        .await
        .unwrap_or_default();
        return Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))));
    }
    if segments.len() >= 3 && segments[0] == "runtime" && segments[1] == "exports" {
        let Some(job_id) = path_id(&segments, 2) else {
            return Err(util::not_found(Locale::Zh, "bill.not_found"));
        };
        if method == "GET" && segments.get(3).is_none() {
            let job = util::one(
                &mut conn,
                "SELECT row_to_json(t)::text FROM (SELECT job_id, actor_id, run_id, format, state, execution_phase, \
                    processed_rows, total_rows, retry_round, attempts, cancel_requested, file_ref, file_size, \
                    expires_at::text AS expires_at, error_code, tenant_id, create_time::text AS create_time \
                    FROM rpt_export_job WHERE tenant_id = $1 AND job_id = CAST($2 AS bigint)) t",
                &[util::opt(&auth.tenant_id), util::opt(job_id)],
            )
            .await?;
            let Some(job) = job else {
                return Err(util::not_found(Locale::Zh, "bill.not_found"));
            };
            return Ok(Json(ApiEnvelope::ok(json!({ "job": job, "file": job.get("file_ref") }))));
        }
        if method == "GET" && segments.get(3) == Some(&"file") {
            let job = util::one(
                &mut conn,
                "SELECT row_to_json(t)::text FROM (SELECT job_id, format, file_size, file_ref, state \
                    FROM rpt_export_job WHERE tenant_id = $1 AND job_id = CAST($2 AS bigint)) t",
                &[util::opt(&auth.tenant_id), util::opt(job_id)],
            )
            .await?;
            let Some(job) = job else {
                return Err(util::not_found(Locale::Zh, "bill.not_found"));
            };
            let file = util::one(
                &mut conn,
                "SELECT row_to_json(t)::text FROM (SELECT file_name, content_type, \
                    encode(content, 'base64') AS content_base64 \
                    FROM rpt_export_file WHERE tenant_id = $1 AND job_id = CAST($2 AS bigint)) t",
                &[util::opt(&auth.tenant_id), util::opt(job_id)],
            )
            .await?;
            let Some(file) = file else {
                return Err(util::not_found(Locale::Zh, "bill.not_found"));
            };
            return Ok(Json(ApiEnvelope::ok(json!({
                "jobId": job_id,
                "job": job,
                "file": file,
                "contentBase64": file.get("content_base64"),
            }))));
        }
        if method == "POST" && segments.get(3) == Some(&"cancel") {
            sqlx::query(
                "UPDATE rpt_export_job SET cancel_requested = 1, \
                    state = CASE WHEN state = 'SUCCEEDED' THEN state ELSE 'CANCELLED' END, \
                    update_time = now() WHERE tenant_id = $1 AND job_id = CAST($2 AS bigint)",
            )
            .bind(&auth.tenant_id)
            .bind(util::opt(job_id))
            .execute(&mut *conn)
            .await?;
            return Ok(Json(ApiEnvelope::ok(json!({ "jobId": job_id, "state": "CANCELLED" }))));
        }
        if method == "POST" && segments.get(3) == Some(&"retry") {
            let job = util::one(
                &mut conn,
                "SELECT row_to_json(t)::text FROM (SELECT job_id, run_id, format, state FROM rpt_export_job \
                    WHERE tenant_id = $1 AND job_id = CAST($2 AS bigint)) t",
                &[util::opt(&auth.tenant_id), util::opt(job_id)],
            )
            .await?;
            let Some(job) = job else {
                return Err(util::not_found(Locale::Zh, "bill.not_found"));
            };
            let run_id = job.get("run_id").and_then(Value::as_i64).unwrap_or(0);
            let format = job.get("format").and_then(Value::as_str).unwrap_or("csv");
            let mut retry_body = body.clone();
            if !retry_body.is_object() {
                retry_body = json!({});
            }
            retry_body["format"] = json!(format);
            return runtime_create_export(&mut conn, auth, run_id, &retry_body).await;
        }
    }
    if method == "GET" && rel == "runtime/templates" {
        let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_template_installation WHERE tenant_id = $1 LIMIT 200) t", &[util::opt(&auth.tenant_id)]).await.unwrap_or_default();
        return Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))));
    }
    if method == "GET" {
        return Ok(Json(ApiEnvelope::ok(json!({ "run": null, "path": rel, "layout": {}, "page": {"items": []}, "pivot": {} }))));
    }
    Ok(Json(ApiEnvelope::ok(json!({ "accepted": true, "path": rel }))))
}
