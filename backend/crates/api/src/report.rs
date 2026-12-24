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
        .route("/report/assets/{id}", get(dispatch))
        .route("/report/assets/{id}", put(dispatch))
        .route("/report/assets/{id}", delete(dispatch))
        .route("/report/assets/{id}/versions", post(dispatch))
        .route("/report/assets/versions/{id}", get(dispatch))
        .route("/report/assets/versions/{id}/file", get(dispatch))
        .route("/report/assets/versions/{id}/metadata", get(dispatch))
        .route("/report/assets/{id}/state", post(dispatch))
        .route("/report/audit", get(dispatch))
        .route("/report/batches", get(dispatch))
        .route("/report/batches", post(dispatch))
        .route("/report/batches/{id}", get(dispatch))
        .route("/report/batches/{id}", put(dispatch))
        .route("/report/batches/{id}", delete(dispatch))
        .route("/report/batches/{id}/items", get(dispatch))
        .route("/report/batches/{id}/items", post(dispatch))
        .route("/report/batches/{id}/versions", post(dispatch))
        .route("/report/batches/{id}/pdf", get(dispatch))
        .route("/report/batches/{id}/start", post(dispatch))
        .route("/report/batches/{id}/state", post(dispatch))
        .route("/report/bootstrap", post(dispatch))
        .route("/report/catalogs", get(dispatch))
        .route("/report/catalogs", post(dispatch))
        .route("/report/catalogs/{id}", get(dispatch))
        .route("/report/catalogs/{id}", put(dispatch))
        .route("/report/catalogs/{id}", delete(dispatch))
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
        .route("/report/datasets/{id}", get(dispatch))
        .route("/report/datasets/{id}", put(dispatch))
        .route("/report/datasets/{id}", delete(dispatch))
        .route("/report/datasets/{id}/sample", post(dispatch))
        .route("/report/datasets/{id}/state", put(dispatch))
        .route("/report/datasets/{id}/versions", post(dispatch))
        .route("/report/definitions", get(dispatch))
        .route("/report/definitions", post(dispatch))
        .route("/report/definitions/preview", post(dispatch))
        .route("/report/definitions/validate", post(dispatch))
        .route("/report/definitions/{id}", get(dispatch))
        .route("/report/definitions/{id}", put(dispatch))
        .route("/report/definitions/{id}", delete(dispatch))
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
    if first == "definitions" {
        return definitions_response(state, auth, method, rel, query, body).await;
    }
    if first == "queries" {
        return queries_response(state, auth, method, rel, query, body).await;
    }
    if first == "datasets" {
        return datasets_response(state, auth, method, rel, query, body).await;
    }
    if first == "subscriptions" {
        return subscriptions_response(state, auth, method, rel, query, body).await;
    }
    if first == "acl" {
        return acl_response(state, auth, method, rel, body).await;
    }
    if first == "catalogs" {
        return catalogs_response(state, auth, method, rel, query, body).await;
    }
    if first == "assets" {
        return assets_response(state, auth, method, rel, query, body).await;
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
    if first == "batches" {
        return batches_response(state, auth, method, rel, query, body).await;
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

// ==================== Day 125：报表定义真实读写 / 版本发布 / 回滚 / 状态 ====================

fn body_text(body: &Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(value) = body.get(*key) {
            if value.is_null() { continue; }
            if let Some(text) = value.as_str() {
                return Some(text.to_string());
            }
            return Some(value.to_string());
        }
    }
    None
}

async fn next_table_id(conn: &mut sqlx::PgConnection, sql: &'static str) -> Result<i64, ApiError> {
    Ok(sqlx::query_scalar::<_, i64>(sql).fetch_one(&mut *conn).await?)
}

async fn fetch_definition_row(conn: &mut sqlx::PgConnection, tenant: &str, report_id: i64) -> Result<Option<Value>, ApiError> {
    util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_definition \
         WHERE tenant_id = $1 AND report_id = CAST($2 AS bigint) AND COALESCE(del_flag, '0') = '0') t",
        &[util::opt(tenant), util::opt(report_id)],
    ).await.map_err(ApiError::from)
}

fn validate_draft_sql(draft: &str) -> (bool, Vec<String>) {
    let trimmed = draft.trim();
    let upper = trimmed.to_uppercase();
    let mut issues = Vec::new();
    if trimmed.is_empty() {
        issues.push("draftJson 不能为空".to_string());
        return (false, issues);
    }
    if !(upper.starts_with("SELECT ") || upper.starts_with("SELECT\n") || upper.starts_with("WITH ") || trimmed.starts_with('{')) {
        issues.push("仅支持 SELECT/WITH 查询或以 { 开头的 JSON 定义".to_string());
    }
    if trimmed.contains(';') && !trimmed.ends_with(';') {
        issues.push("SQL 定义不允许包含多条语句".to_string());
    }
    (issues.is_empty(), issues)
}

async fn definitions_response(
    state: &AppState,
    auth: &AuthContext,
    method: &str,
    rel: &str,
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let segments: Vec<&str> = rel.split('/').collect();
    let action = segments.get(2).copied().unwrap_or("");

    // 集合：列表 / 新建
    if segments.len() == 1 {
        if method == "GET" {
            let page = query_i64(query, "page", 1).max(1);
            let page_size = query_i64(query, "pageSize", 10).clamp(1, 500);
            let offset = (page - 1) * page_size;
            let status = query.split('&').filter_map(|p| p.split_once('=')).find(|(k, _)| *k == "status").map(|(_, v)| v.to_string()).unwrap_or_default();
            let keyword = query.split('&').filter_map(|p| p.split_once('=')).find(|(k, _)| *k == "keyword").map(|(_, v)| v.to_string()).unwrap_or_default();
            let items = util::rows(
                &mut conn,
                "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_definition \
                 WHERE tenant_id = $1 AND COALESCE(del_flag, '0') = '0' \
                   AND ($2 = '' OR status = $2) \
                   AND ($3 = '' OR code ILIKE '%' || $3 || '%' OR name ILIKE '%' || $3 || '%') \
                 ORDER BY report_id DESC LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) t",
                &[util::opt(&auth.tenant_id), util::opt(&status), util::opt(&keyword), util::opt(page_size), util::opt(offset)],
            ).await?;
            let total: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM rpt_definition WHERE tenant_id = $1 AND COALESCE(del_flag, '0') = '0' \
                 AND ($2 = '' OR status = $2) \
                 AND ($3 = '' OR code ILIKE '%' || $3 || '%' OR name ILIKE '%' || $3 || '%')",
            ).bind(&auth.tenant_id).bind(&status).bind(&keyword).fetch_one(&mut *conn).await?;
            return Ok(Json(ApiEnvelope::ok(json!({"items": items, "total": total, "page": page, "pageSize": page_size}))));
        }
        if method == "POST" {
            let code = body_text(body, &["code", "reportCode"]).unwrap_or_default();
            let name = body_text(body, &["name", "reportName"]).unwrap_or_default();
            if code.trim().is_empty() || name.trim().is_empty() {
                return Err(util::bad(Locale::Zh, "report.definition.code_name_required"));
            }
            let draft = body_text(body, &["draftJson", "draft_json", "definitionJson", "definition_json", "sql"]).unwrap_or_else(|| "SELECT 1 AS value".to_string());
            let kind = body_text(body, &["kind", "reportType"]).unwrap_or_else(|| "SQL".to_string());
            let status = body_text(body, &["status"]).unwrap_or_else(|| "DRAFT".to_string());
            let catalog_id = body_i64(body, &["catalogId", "catalog_id"]).unwrap_or(0);
            let id = next_table_id(&mut conn, "SELECT COALESCE(MAX(report_id), 0) + 1 FROM rpt_definition").await?;
            sqlx::query(
                "INSERT INTO rpt_definition (report_id, catalog_id, code, name, kind, draft_json, draft_revision, \
                    published_version_id, status, tenant_id, create_dept, create_by, create_time, update_by, update_time, del_flag) \
                 VALUES (CAST($1 AS bigint), CAST($2 AS bigint), $3, $4, $5, $6, 1, NULL, $7, $8, CAST($9 AS bigint), CAST($10 AS bigint), now(), CAST($11 AS bigint), now(), '0')",
            )
            .bind(id).bind(catalog_id).bind(&code).bind(&name).bind(&kind).bind(&draft).bind(&status)
            .bind(&auth.tenant_id).bind(&auth.user_id).bind(&auth.user_id).bind(&auth.user_id)
            .execute(&mut *conn).await?;
            let row = fetch_definition_row(&mut conn, &auth.tenant_id, id).await?.unwrap_or(Value::Null);
            return Ok(Json(ApiEnvelope::ok(row)));
        }
    }

    // 校验/预览（不落库）
    if segments.len() == 2 && segments[1] == "validate" && method == "POST" {
        let draft = body_text(body, &["draftJson", "draft_json", "definitionJson", "definition_json", "sql"]).unwrap_or_default();
        let (valid, issues) = validate_draft_sql(&draft);
        return Ok(Json(ApiEnvelope::ok(json!({
            "valid": valid, "issues": issues, "normalizedSql": draft.trim(),
            "kind": if draft.trim_start().starts_with('{') { "JSON" } else { "SQL" }
        }))));
    }
    if segments.len() == 2 && segments[1] == "preview" && method == "POST" {
        let draft = body_text(body, &["draftJson", "draft_json", "definitionJson", "definition_json", "sql"]).unwrap_or_default();
        let (valid, issues) = validate_draft_sql(&draft);
        if !valid {
            return Err(util::bad_msg(Locale::Zh, "report.invalid_definition", &issues.join("; ")));
        }
        return Ok(Json(ApiEnvelope::ok(json!({"preview": true, "columns": [], "rows": [], "total": 0}))));
    }

    let Some(report_id) = path_id(&segments, 1) else {
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    };
    let existing = fetch_definition_row(&mut conn, &auth.tenant_id, report_id).await?;
    let Some(existing) = existing else {
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    };

    // 单个定义
    if segments.len() == 2 {
        if method == "GET" {
            return Ok(Json(ApiEnvelope::ok(existing)));
        }
        if method == "PUT" {
            let code = body_text(body, &["code", "reportCode"]).unwrap_or_else(|| existing.get("code").and_then(Value::as_str).unwrap_or("").to_string());
            let name = body_text(body, &["name", "reportName"]).unwrap_or_else(|| existing.get("name").and_then(Value::as_str).unwrap_or("").to_string());
            let kind = body_text(body, &["kind"]).unwrap_or_else(|| existing.get("kind").and_then(Value::as_str).unwrap_or("SQL").to_string());
            let draft = body_text(body, &["draftJson", "draft_json", "definitionJson", "definition_json", "sql"]).unwrap_or_else(|| existing.get("draft_json").and_then(Value::as_str).unwrap_or("SELECT 1").to_string());
            let status = body_text(body, &["status"]).unwrap_or_else(|| existing.get("status").and_then(Value::as_str).unwrap_or("DRAFT").to_string());
            let catalog_id = body_i64(body, &["catalogId", "catalog_id"]).or_else(|| existing.get("catalog_id").and_then(Value::as_i64)).unwrap_or(0);
            let revision = existing.get("draft_revision").and_then(Value::as_i64).unwrap_or(0) + 1;
            sqlx::query(
                "UPDATE rpt_definition SET code = $2, name = $3, kind = $4, draft_json = $5, status = $6, \
                    catalog_id = CAST($7 AS bigint), draft_revision = CAST($8 AS bigint), update_by = CAST($9 AS bigint), update_time = now() \
                 WHERE tenant_id = $1 AND report_id = CAST($10 AS bigint) AND COALESCE(del_flag, '0') = '0'",
            )
            .bind(&auth.tenant_id).bind(&code).bind(&name).bind(&kind).bind(&draft).bind(&status)
            .bind(catalog_id).bind(revision).bind(&auth.user_id).bind(report_id)
            .execute(&mut *conn).await?;
            let row = fetch_definition_row(&mut conn, &auth.tenant_id, report_id).await?.unwrap_or(Value::Null);
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if method == "DELETE" {
            sqlx::query("UPDATE rpt_definition SET del_flag = '1', status = 'ARCHIVED', update_by = CAST($2 AS bigint), update_time = now() WHERE tenant_id = $1 AND report_id = CAST($3 AS bigint)")
                .bind(&auth.tenant_id).bind(&auth.user_id).bind(report_id).execute(&mut *conn).await?;
            return Ok(Json(ApiEnvelope::ok(json!({"deleted": 1, "reportId": report_id}))));
        }
    }

    if segments.len() == 3 && action == "versions" && method == "GET" {
        let items = util::rows(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_version WHERE tenant_id = $1 AND report_id = CAST($2 AS bigint) ORDER BY version_no DESC, version_id DESC) t",
            &[util::opt(&auth.tenant_id), util::opt(report_id)],
        ).await?;
        return Ok(Json(ApiEnvelope::ok(json!({"reportId": report_id, "items": items, "total": items.len()}))));
    }
    if segments.len() == 3 && action == "published" && method == "GET" {
        let vid = existing.get("published_version_id").and_then(Value::as_i64).unwrap_or(0);
        let version = if vid > 0 {
            util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_version WHERE tenant_id = $1 AND version_id = CAST($2 AS bigint)) t", &[util::opt(&auth.tenant_id), util::opt(vid)]).await?
        } else { None };
        return Ok(Json(ApiEnvelope::ok(json!({
            "reportId": report_id, "status": existing.get("status"), "publishedVersionId": if vid > 0 { Some(vid) } else { None },
            "publishedVersion": version
        }))));
    }
    if segments.len() == 3 && action == "state-impact" && method == "GET" {
        let refs: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM rpt_report_reference WHERE tenant_id = $1 AND report_id = CAST($2 AS bigint)")
            .bind(&auth.tenant_id).bind(report_id).fetch_one(&mut *conn).await.unwrap_or(0);
        let versions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM rpt_version WHERE tenant_id = $1 AND report_id = CAST($2 AS bigint)")
            .bind(&auth.tenant_id).bind(report_id).fetch_one(&mut *conn).await.unwrap_or(0);
        return Ok(Json(ApiEnvelope::ok(json!({
            "reportId": report_id, "status": existing.get("status"), "versionCount": versions,
            "referenceCount": refs, "canArchive": refs == 0, "impactedResources": refs
        }))));
    }
    if segments.len() == 3 && action == "publish" && method == "POST" {
        let draft = existing.get("draft_json").and_then(Value::as_str).unwrap_or("SELECT 1").to_string();
        let (valid, issues) = validate_draft_sql(&draft);
        if !valid {
            return Err(util::bad_msg(Locale::Zh, "report.invalid_definition", &issues.join("; ")));
        }
        let next_no: i32 = sqlx::query_scalar("SELECT COALESCE(MAX(version_no), 0) + 1 FROM rpt_version WHERE tenant_id = $1 AND report_id = CAST($2 AS bigint)")
            .bind(&auth.tenant_id).bind(report_id).fetch_one(&mut *conn).await?;
        let version_id = next_table_id(&mut conn, "SELECT COALESCE(MAX(version_id), 0) + 1 FROM rpt_version").await?;
        let dataset_version_id = body_i64(body, &["datasetVersionId", "dataset_version_id"]).unwrap_or(0);
        let checksum: String = sqlx::query_scalar("SELECT md5($1)").bind(&draft).fetch_one(&mut *conn).await.unwrap_or_else(|_| "".to_string());
        sqlx::query(
            "INSERT INTO rpt_version (version_id, report_id, version_no, schema_version, engine_version, dsl_json, checksum, \
                dataset_version_id, tenant_id, create_dept, create_by, create_time, update_by, update_time) \
             VALUES (CAST($1 AS bigint), CAST($2 AS bigint), $3, 1, 'postgres', $4, $5, CAST($6 AS bigint), $7, CAST($8 AS bigint), CAST($9 AS bigint), now(), CAST($10 AS bigint), now())",
        )
        .bind(version_id).bind(report_id).bind(next_no).bind(&draft).bind(&checksum).bind(dataset_version_id)
        .bind(&auth.tenant_id).bind(&auth.user_id).bind(&auth.user_id).bind(&auth.user_id)
        .execute(&mut *conn).await?;
        sqlx::query("UPDATE rpt_definition SET published_version_id = CAST($2 AS bigint), status = 'PUBLISHED', update_by = CAST($3 AS bigint), update_time = now() WHERE tenant_id = $1 AND report_id = CAST($4 AS bigint)")
            .bind(&auth.tenant_id).bind(version_id).bind(&auth.user_id).bind(report_id).execute(&mut *conn).await?;
        let row = fetch_definition_row(&mut conn, &auth.tenant_id, report_id).await?.unwrap_or(Value::Null);
        return Ok(Json(ApiEnvelope::ok(json!({"versionId": version_id, "versionNo": next_no, "checksum": checksum, "report": row}))));
    }
    if segments.len() == 3 && action == "rollback" && method == "POST" {
        let version_id = body_i64(body, &["versionId", "version_id"]).ok_or_else(|| util::bad(Locale::Zh, "report.version_id_required"))?;
        let version = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_version WHERE tenant_id = $1 AND report_id = CAST($2 AS bigint) AND version_id = CAST($3 AS bigint)) t", &[util::opt(&auth.tenant_id), util::opt(report_id), util::opt(version_id)]).await?;
        let Some(version) = version else {
            return Err(util::not_found(Locale::Zh, "bill.not_found"));
        };
        let dsl = version.get("dsl_json").and_then(Value::as_str).unwrap_or("SELECT 1").to_string();
        let revision = existing.get("draft_revision").and_then(Value::as_i64).unwrap_or(0) + 1;
        sqlx::query("UPDATE rpt_definition SET draft_json = $2, draft_revision = CAST($3 AS bigint), published_version_id = CAST($4 AS bigint), status = 'PUBLISHED', update_by = CAST($5 AS bigint), update_time = now() WHERE tenant_id = $1 AND report_id = CAST($6 AS bigint)")
            .bind(&auth.tenant_id).bind(&dsl).bind(revision).bind(version_id).bind(&auth.user_id).bind(report_id).execute(&mut *conn).await?;
        let row = fetch_definition_row(&mut conn, &auth.tenant_id, report_id).await?.unwrap_or(Value::Null);
        return Ok(Json(ApiEnvelope::ok(json!({"rolledBackTo": version_id, "report": row}))));
    }
    if segments.len() == 3 && action == "state" && method == "PUT" {
        let status = body_text(body, &["status"]).unwrap_or_default().to_uppercase();
        if !["DRAFT", "PUBLISHED", "ARCHIVED", "DISABLED"].contains(&status.as_str()) {
            return Err(util::bad(Locale::Zh, "report.invalid_status"));
        }
        sqlx::query("UPDATE rpt_definition SET status = $2, update_by = CAST($3 AS bigint), update_time = now() WHERE tenant_id = $1 AND report_id = CAST($4 AS bigint)")
            .bind(&auth.tenant_id).bind(&status).bind(&auth.user_id).bind(report_id).execute(&mut *conn).await?;
        let row = fetch_definition_row(&mut conn, &auth.tenant_id, report_id).await?.unwrap_or(Value::Null);
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    Err(util::bad(Locale::Zh, "report.route_not_supported"))
}

// ==================== Day 126：查询定义真实读写 / 预览 / 版本发布 / 状态 ====================

async fn fetch_query_row(conn: &mut sqlx::PgConnection, tenant: &str, query_id: i64) -> Result<Option<Value>, ApiError> {
    util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_query_definition WHERE tenant_id = $1 AND query_id = CAST($2 AS bigint)) t",
        &[util::opt(tenant), util::opt(query_id)],
    ).await.map_err(ApiError::from)
}

async fn queries_response(
    state: &AppState,
    auth: &AuthContext,
    method: &str,
    rel: &str,
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let segments: Vec<&str> = rel.split('/').collect();
    let action = segments.get(2).copied().unwrap_or("");
    let get_q = |key: &str| query.split('&').filter_map(|p| p.split_once('=')).find(|(k, _)| *k == key).map(|(_, v)| v.to_string()).unwrap_or_default();

    if segments.len() == 1 && method == "GET" {
        let page = query_i64(query, "page", 1).max(1);
        let page_size = query_i64(query, "pageSize", 10).clamp(1, 500);
        let offset = (page - 1) * page_size;
        let status = get_q("status");
        let keyword = get_q("keyword");
        let items = util::rows(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_query_definition WHERE tenant_id = $1 \
               AND ($2 = '' OR status = $2) AND ($3 = '' OR code ILIKE '%' || $3 || '%' OR name ILIKE '%' || $3 || '%') \
               ORDER BY query_id DESC LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) t",
            &[util::opt(&auth.tenant_id), util::opt(&status), util::opt(&keyword), util::opt(page_size), util::opt(offset)],
        ).await?;
        let total: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM rpt_query_definition WHERE tenant_id = $1 AND ($2 = '' OR status = $2) \
             AND ($3 = '' OR code ILIKE '%' || $3 || '%' OR name ILIKE '%' || $3 || '%')",
        ).bind(&auth.tenant_id).bind(&status).bind(&keyword).fetch_one(&mut *conn).await?;
        return Ok(Json(ApiEnvelope::ok(json!({"items": items, "total": total, "page": page, "pageSize": page_size}))));
    }
    if segments.len() == 1 && method == "POST" {
        let code = body_text(body, &["code", "queryCode"]).unwrap_or_default();
        let name = body_text(body, &["name", "queryName"]).unwrap_or_default();
        if code.trim().is_empty() || name.trim().is_empty() {
            return Err(util::bad(Locale::Zh, "report.query.code_name_required"));
        }
        let def = body_text(body, &["definitionJson", "definition_json", "definition", "sql"]).unwrap_or_else(|| "{}".to_string());
        let status = body_text(body, &["status"]).unwrap_or_else(|| "DRAFT".to_string());
        let id = next_table_id(&mut conn, "SELECT COALESCE(MAX(query_id), 0) + 1 FROM rpt_query_definition").await?;
        sqlx::query(
            "INSERT INTO rpt_query_definition (query_id, tenant_id, code, name, definition_json, revision, published_version_id, status, create_dept, create_by, update_time) \
             VALUES (CAST($1 AS bigint), $2, $3, $4, $5, 1, NULL, $6, CAST($7 AS bigint), CAST($8 AS bigint), now())",
        ).bind(id).bind(&auth.tenant_id).bind(&code).bind(&name).bind(&def).bind(&status).bind(&auth.user_id).bind(&auth.user_id).execute(&mut *conn).await?;
        let row = fetch_query_row(&mut conn, &auth.tenant_id, id).await?.unwrap_or(Value::Null);
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if segments.len() == 2 && segments[1] == "catalog" && method == "GET" {
        let items = util::rows(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT query_id AS id, code, name, status FROM rpt_query_definition WHERE tenant_id = $1 ORDER BY code) t",
            &[util::opt(&auth.tenant_id)],
        ).await?;
        return Ok(Json(ApiEnvelope::ok(json!({"items": items, "total": items.len()}))));
    }
    if segments.len() == 2 && segments[1] == "preview" && method == "POST" {
        let def = body_text(body, &["definitionJson", "definition_json", "definition", "sql"]).unwrap_or_default();
        let trimmed = def.trim();
        let valid = !trimmed.is_empty() && (trimmed.starts_with('{') || trimmed.to_uppercase().starts_with("SELECT ") || trimmed.to_uppercase().starts_with("WITH "));
        if !valid {
            return Err(util::bad(Locale::Zh, "report.invalid_definition"));
        }
        let parsed: Value = serde_json::from_str(trimmed).unwrap_or_else(|_| json!({"sql": trimmed}));
        return Ok(Json(ApiEnvelope::ok(json!({"preview": true, "valid": true, "definition": parsed, "columns": [], "rows": [], "total": 0}))));
    }
    let Some(query_id) = path_id(&segments, 1) else {
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    };
    let existing = fetch_query_row(&mut conn, &auth.tenant_id, query_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
    if segments.len() == 2 {
        if method == "GET" {
            return Ok(Json(ApiEnvelope::ok(existing)));
        }
        if method == "PUT" {
            let code = body_text(body, &["code"]).unwrap_or_else(|| existing.get("code").and_then(Value::as_str).unwrap_or("").to_string());
            let name = body_text(body, &["name"]).unwrap_or_else(|| existing.get("name").and_then(Value::as_str).unwrap_or("").to_string());
            let def = body_text(body, &["definitionJson", "definition_json", "definition", "sql"]).unwrap_or_else(|| existing.get("definition_json").and_then(Value::as_str).unwrap_or("{}").to_string());
            let status = body_text(body, &["status"]).unwrap_or_else(|| existing.get("status").and_then(Value::as_str).unwrap_or("DRAFT").to_string());
            let revision = existing.get("revision").and_then(Value::as_i64).unwrap_or(1) + 1;
            sqlx::query("UPDATE rpt_query_definition SET code = $2, name = $3, definition_json = $4, status = $5, revision = CAST($6 AS bigint), create_by = create_by, update_time = now() WHERE tenant_id = $1 AND query_id = CAST($7 AS bigint)")
                .bind(&auth.tenant_id).bind(&code).bind(&name).bind(&def).bind(&status).bind(revision).bind(query_id).execute(&mut *conn).await?;
            let row = fetch_query_row(&mut conn, &auth.tenant_id, query_id).await?.unwrap_or(Value::Null);
            return Ok(Json(ApiEnvelope::ok(row)));
        }
    }
    if segments.len() == 3 && action == "versions" && method == "GET" {
        let items = util::rows(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_query_version WHERE tenant_id = $1 AND query_id = CAST($2 AS bigint) ORDER BY version_no DESC, version_id DESC) t",
            &[util::opt(&auth.tenant_id), util::opt(query_id)],
        ).await?;
        return Ok(Json(ApiEnvelope::ok(json!({"queryId": query_id, "items": items, "total": items.len()}))));
    }
    if segments.len() == 3 && action == "publish" && method == "POST" {
        let def = existing.get("definition_json").and_then(Value::as_str).unwrap_or("{}").to_string();
        let dep = body_text(body, &["dependencyJson", "dependency_json"]).unwrap_or_else(|| "[]".to_string());
        let next_no: i32 = sqlx::query_scalar("SELECT COALESCE(MAX(version_no), 0) + 1 FROM rpt_query_version WHERE tenant_id = $1 AND query_id = CAST($2 AS bigint)")
            .bind(&auth.tenant_id).bind(query_id).fetch_one(&mut *conn).await?;
        let version_id = next_table_id(&mut conn, "SELECT COALESCE(MAX(version_id), 0) + 1 FROM rpt_query_version").await?;
        let checksum: String = sqlx::query_scalar("SELECT md5($1)").bind(&def).fetch_one(&mut *conn).await.unwrap_or_default();
        sqlx::query(
            "INSERT INTO rpt_query_version (version_id, query_id, tenant_id, version_no, definition_json, dependency_json, checksum, create_by, create_time) \
             VALUES (CAST($1 AS bigint), CAST($2 AS bigint), $3, $4, $5, $6, $7, CAST($8 AS bigint), now())",
        ).bind(version_id).bind(query_id).bind(&auth.tenant_id).bind(next_no).bind(&def).bind(&dep).bind(&checksum).bind(&auth.user_id).execute(&mut *conn).await?;
        sqlx::query("UPDATE rpt_query_definition SET published_version_id = CAST($2 AS bigint), status = 'PUBLISHED', update_time = now() WHERE tenant_id = $1 AND query_id = CAST($3 AS bigint)")
            .bind(&auth.tenant_id).bind(version_id).bind(query_id).execute(&mut *conn).await?;
        let row = fetch_query_row(&mut conn, &auth.tenant_id, query_id).await?.unwrap_or(Value::Null);
        return Ok(Json(ApiEnvelope::ok(json!({"versionId": version_id, "versionNo": next_no, "checksum": checksum, "query": row}))));
    }
    if segments.len() == 3 && action == "state" && method == "POST" {
        let status = body_text(body, &["status"]).unwrap_or_default().to_uppercase();
        if !["DRAFT", "PUBLISHED", "ARCHIVED", "DISABLED"].contains(&status.as_str()) {
            return Err(util::bad(Locale::Zh, "report.invalid_status"));
        }
        sqlx::query("UPDATE rpt_query_definition SET status = $2, update_time = now() WHERE tenant_id = $1 AND query_id = CAST($3 AS bigint)")
            .bind(&auth.tenant_id).bind(&status).bind(query_id).execute(&mut *conn).await?;
        let row = fetch_query_row(&mut conn, &auth.tenant_id, query_id).await?.unwrap_or(Value::Null);
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    Err(util::bad(Locale::Zh, "report.route_not_supported"))
}

// ==================== Day 127：数据集真实 CRUD / 版本 / 抽样 / 状态 / 差异 ====================

async fn fetch_dataset_row(conn: &mut sqlx::PgConnection, tenant: &str, dataset_id: i64) -> Result<Option<Value>, ApiError> {
    util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_dataset WHERE tenant_id = $1 AND dataset_id = CAST($2 AS bigint)) t",
        &[util::opt(tenant), util::opt(dataset_id)]).await.map_err(ApiError::from)
}

async fn fetch_dataset_version(conn: &mut sqlx::PgConnection, tenant: &str, version_id: i64) -> Result<Option<Value>, ApiError> {
    util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_dataset_version WHERE tenant_id = $1 AND version_id = CAST($2 AS bigint)) t",
        &[util::opt(tenant), util::opt(version_id)]).await.map_err(ApiError::from)
}

async fn datasets_response(
    state: &AppState,
    auth: &AuthContext,
    method: &str,
    rel: &str,
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let segments: Vec<&str> = rel.split('/').collect();
    let get_q = |key: &str| query.split('&').filter_map(|p| p.split_once('=')).find(|(k, _)| *k == key).map(|(_, v)| v.to_string()).unwrap_or_default();
    if segments.len() == 2 && segments[1] == "providers" && method == "GET" {
        return Ok(Json(ApiEnvelope::ok(json!({"items": [
            {"providerCode": "postgres", "name": "PostgreSQL", "version": 1, "supportsSampling": true, "supportsSql": true},
            {"providerCode": "duckdb", "name": "DuckDB", "version": 1, "supportsSampling": true, "supportsSql": true},
            {"providerCode": "csv", "name": "CSV", "version": 1, "supportsSampling": true, "supportsSql": false},
            {"providerCode": "excel", "name": "Excel", "version": 1, "supportsSampling": true, "supportsSql": false},
            {"providerCode": "api", "name": "REST API", "version": 1, "supportsSampling": true, "supportsSql": false}
        ], "total": 5}))));
    }
    if segments.len() == 1 && method == "GET" {
        let page = query_i64(query, "page", 1).max(1);
        let page_size = query_i64(query, "pageSize", 10).clamp(1, 500);
        let offset = (page - 1) * page_size;
        let status = get_q("status"); let keyword = get_q("keyword"); let provider = get_q("providerCode");
        let items = util::rows(&mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_dataset WHERE tenant_id = $1 \
             AND ($2 = '' OR status = $2) AND ($3 = '' OR provider_code = $3) \
             AND ($4 = '' OR code ILIKE '%' || $4 || '%' OR name ILIKE '%' || $4 || '%') \
             ORDER BY dataset_id DESC LIMIT CAST($5 AS bigint) OFFSET CAST($6 AS bigint)) t",
            &[util::opt(&auth.tenant_id), util::opt(&status), util::opt(&provider), util::opt(&keyword), util::opt(page_size), util::opt(offset)]).await?;
        let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM rpt_dataset WHERE tenant_id = $1 AND ($2 = '' OR status = $2) AND ($3 = '' OR provider_code = $3) AND ($4 = '' OR code ILIKE '%' || $4 || '%' OR name ILIKE '%' || $4 || '%')")
            .bind(&auth.tenant_id).bind(&status).bind(&provider).bind(&keyword).fetch_one(&mut *conn).await?;
        return Ok(Json(ApiEnvelope::ok(json!({"items": items, "total": total, "page": page, "pageSize": page_size}))));
    }
    if segments.len() == 1 && method == "POST" {
        let code = body_text(body, &["code", "datasetCode"]).unwrap_or_default();
        let name = body_text(body, &["name", "datasetName"]).unwrap_or_default();
        if code.trim().is_empty() || name.trim().is_empty() { return Err(util::bad(Locale::Zh, "report.dataset.code_name_required")); }
        let provider = body_text(body, &["providerCode", "provider_code", "provider"]).unwrap_or_else(|| "postgres".to_string());
        let status = body_text(body, &["status"]).unwrap_or_else(|| "DRAFT".to_string());
        let id = next_table_id(&mut conn, "SELECT COALESCE(MAX(dataset_id), 0) + 1 FROM rpt_dataset").await?;
        sqlx::query("INSERT INTO rpt_dataset (dataset_id, code, name, provider_code, published_version_id, status, tenant_id, create_dept, create_by, create_time, update_by, update_time) \
            VALUES (CAST($1 AS bigint), $2, $3, $4, NULL, $5, $6, CAST($7 AS bigint), CAST($8 AS bigint), now(), CAST($8 AS bigint), now())")
            .bind(id).bind(&code).bind(&name).bind(&provider).bind(&status).bind(&auth.tenant_id).bind(&auth.user_id).bind(&auth.user_id).execute(&mut *conn).await?;
        if let Some(desc) = body_text(body, &["descriptorJson", "descriptor_json", "descriptor"]) {
            let ver_id = next_table_id(&mut conn, "SELECT COALESCE(MAX(version_id), 0) + 1 FROM rpt_dataset_version").await?;
            let checksum: String = sqlx::query_scalar("SELECT md5($1)").bind(&desc).fetch_one(&mut *conn).await.unwrap_or_default();
            sqlx::query("INSERT INTO rpt_dataset_version (version_id, dataset_id, version_no, provider_code, provider_version, descriptor_json, checksum, tenant_id, create_dept, create_by, create_time, update_by, update_time) \
                VALUES (CAST($1 AS bigint), CAST($2 AS bigint), 1, $3, 1, $4, $5, $6, CAST($7 AS bigint), CAST($8 AS bigint), now(), CAST($8 AS bigint), now())")
                .bind(ver_id).bind(id).bind(&provider).bind(&desc).bind(&checksum).bind(&auth.tenant_id).bind(&auth.user_id).bind(&auth.user_id).execute(&mut *conn).await?;
        }
        let row = fetch_dataset_row(&mut conn, &auth.tenant_id, id).await?.unwrap_or(Value::Null);
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if segments.len() >= 3 && segments[1] == "versions" {
        let Some(version_id) = path_id(&segments, 2) else { return Err(util::not_found(Locale::Zh, "bill.not_found")); };
        let ver = fetch_dataset_version(&mut conn, &auth.tenant_id, version_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        if segments.len() == 3 && method == "GET" { return Ok(Json(ApiEnvelope::ok(ver))); }
        if segments.len() == 4 && segments[3] == "diff" && method == "GET" {
            let dataset_id = ver.get("dataset_id").and_then(Value::as_i64).unwrap_or(0);
            let other_id = query_i64(query, "otherVersionId", 0);
            let other = if other_id > 0 { fetch_dataset_version(&mut conn, &auth.tenant_id, other_id).await? } else {
                let prev_no = ver.get("version_no").and_then(Value::as_i64).unwrap_or(1) - 1;
                util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_dataset_version WHERE tenant_id = $1 AND dataset_id = CAST($2 AS bigint) AND version_no = CAST($3 AS bigint)) t",
                    &[util::opt(&auth.tenant_id), util::opt(dataset_id), util::opt(prev_no)]).await.map_err(ApiError::from)?
            };
            let a: Value = serde_json::from_str(ver.get("descriptor_json").and_then(Value::as_str).unwrap_or("{}")).unwrap_or(Value::Null);
            let b: Value = other.as_ref().and_then(|o| o.get("descriptor_json")).and_then(Value::as_str).and_then(|s| serde_json::from_str(s).ok()).unwrap_or(Value::Null);
            let mut added = Vec::new(); let mut removed = Vec::new(); let mut changed = Vec::new();
            if let (Some(ao), Some(bo)) = (a.as_object(), b.as_object()) {
                for (k, v) in ao { match bo.get(k) { None => added.push(k.clone()), Some(old) if old != v => changed.push(k.clone()), _ => {} } }
                for k in bo.keys() { if !ao.contains_key(k) { removed.push(k.clone()); } }
            }
            return Ok(Json(ApiEnvelope::ok(json!({"versionId": version_id, "compareVersionId": other.as_ref().and_then(|o| o.get("version_id")).cloned().unwrap_or(Value::Null), "changes": {"added": added, "removed": removed, "changed": changed}}))));
        }
    }
    let Some(dataset_id) = path_id(&segments, 1) else { return Err(util::not_found(Locale::Zh, "bill.not_found")); };
    if segments.len() == 3 && segments[2] == "versions" && method == "POST" {
        let existing = fetch_dataset_row(&mut conn, &auth.tenant_id, dataset_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let desc = body_text(body, &["descriptorJson", "descriptor_json", "descriptor"]).unwrap_or_else(|| "{}".to_string());
        let provider = body_text(body, &["providerCode", "provider_code"]).unwrap_or_else(|| existing.get("provider_code").and_then(Value::as_str).unwrap_or("postgres").to_string());
        let next_no: i32 = sqlx::query_scalar("SELECT COALESCE(MAX(version_no), 0) + 1 FROM rpt_dataset_version WHERE tenant_id = $1 AND dataset_id = CAST($2 AS bigint)")
            .bind(&auth.tenant_id).bind(dataset_id).fetch_one(&mut *conn).await?;
        let provider_version: i32 = sqlx::query_scalar("SELECT COALESCE(MAX(provider_version), 0) + 1 FROM rpt_dataset_version WHERE tenant_id = $1 AND dataset_id = CAST($2 AS bigint)")
            .bind(&auth.tenant_id).bind(dataset_id).fetch_one(&mut *conn).await?;
        let version_id = next_table_id(&mut conn, "SELECT COALESCE(MAX(version_id), 0) + 1 FROM rpt_dataset_version").await?;
        let checksum: String = sqlx::query_scalar("SELECT md5($1)").bind(&desc).fetch_one(&mut *conn).await.unwrap_or_default();
        sqlx::query("INSERT INTO rpt_dataset_version (version_id, dataset_id, version_no, provider_code, provider_version, descriptor_json, checksum, tenant_id, create_dept, create_by, create_time, update_by, update_time) \
            VALUES (CAST($1 AS bigint), CAST($2 AS bigint), $3, $4, $5, $6, $7, $8, CAST($9 AS bigint), CAST($10 AS bigint), now(), CAST($10 AS bigint), now())")
            .bind(version_id).bind(dataset_id).bind(next_no).bind(&provider).bind(provider_version).bind(&desc).bind(&checksum).bind(&auth.tenant_id).bind(&auth.user_id).bind(&auth.user_id).execute(&mut *conn).await?;
        let publish = body.get("publish").and_then(Value::as_bool).unwrap_or(true);
        if publish {
            sqlx::query("UPDATE rpt_dataset SET published_version_id = CAST($2 AS bigint), status = 'PUBLISHED', update_by = CAST($3 AS bigint), update_time = now() WHERE tenant_id = $1 AND dataset_id = CAST($4 AS bigint)")
                .bind(&auth.tenant_id).bind(version_id).bind(&auth.user_id).bind(dataset_id).execute(&mut *conn).await?;
        }
        let ver = fetch_dataset_version(&mut conn, &auth.tenant_id, version_id).await?.unwrap_or(Value::Null);
        return Ok(Json(ApiEnvelope::ok(json!({"version": ver, "published": publish}))));
    }
    let existing = fetch_dataset_row(&mut conn, &auth.tenant_id, dataset_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
    if segments.len() == 2 {
        if method == "GET" {
            let versions = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT version_id, version_no, provider_code, provider_version, checksum, create_time FROM rpt_dataset_version WHERE tenant_id = $1 AND dataset_id = CAST($2 AS bigint) ORDER BY version_no DESC) t",
                &[util::opt(&auth.tenant_id), util::opt(dataset_id)]).await?;
            return Ok(Json(ApiEnvelope::ok(json!({"dataset": existing, "versions": versions}))));
        }
        if method == "PUT" {
            let code = body_text(body, &["code"]).unwrap_or_else(|| existing.get("code").and_then(Value::as_str).unwrap_or("").to_string());
            let name = body_text(body, &["name"]).unwrap_or_else(|| existing.get("name").and_then(Value::as_str).unwrap_or("").to_string());
            let provider = body_text(body, &["providerCode", "provider_code"]).unwrap_or_else(|| existing.get("provider_code").and_then(Value::as_str).unwrap_or("postgres").to_string());
            let status = body_text(body, &["status"]).unwrap_or_else(|| existing.get("status").and_then(Value::as_str).unwrap_or("DRAFT").to_string());
            sqlx::query("UPDATE rpt_dataset SET code = $2, name = $3, provider_code = $4, status = $5, update_by = CAST($6 AS bigint), update_time = now() WHERE tenant_id = $1 AND dataset_id = CAST($7 AS bigint)")
                .bind(&auth.tenant_id).bind(&code).bind(&name).bind(&provider).bind(&status).bind(&auth.user_id).bind(dataset_id).execute(&mut *conn).await?;
            let row = fetch_dataset_row(&mut conn, &auth.tenant_id, dataset_id).await?.unwrap_or(Value::Null);
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if method == "DELETE" {
            sqlx::query("DELETE FROM rpt_dataset_version WHERE tenant_id = $1 AND dataset_id = CAST($2 AS bigint)").bind(&auth.tenant_id).bind(dataset_id).execute(&mut *conn).await?;
            sqlx::query("DELETE FROM rpt_dataset WHERE tenant_id = $1 AND dataset_id = CAST($2 AS bigint)").bind(&auth.tenant_id).bind(dataset_id).execute(&mut *conn).await?;
            return Ok(Json(ApiEnvelope::ok(json!({"deleted": 1, "datasetId": dataset_id}))));
        }
    }
    if segments.len() == 3 && segments[2] == "sample" && method == "POST" {
        let vid = existing.get("published_version_id").and_then(Value::as_i64).unwrap_or(0);
        let ver = if vid > 0 { fetch_dataset_version(&mut conn, &auth.tenant_id, vid).await? } else {
            util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_dataset_version WHERE tenant_id = $1 AND dataset_id = CAST($2 AS bigint) ORDER BY version_no DESC LIMIT 1) t",
                &[util::opt(&auth.tenant_id), util::opt(dataset_id)]).await.map_err(ApiError::from)?
        };
        let Some(ver) = ver else { return Err(util::not_found(Locale::Zh, "report.dataset.no_version")); };
        let desc: Value = serde_json::from_str(ver.get("descriptor_json").and_then(Value::as_str).unwrap_or("{}")).unwrap_or(Value::Null);
        let limit = body_i64(body, &["limit", "pageSize"]).unwrap_or(20).clamp(1, 100) as usize;
        let columns = desc.get("columns").cloned().unwrap_or_else(|| json!([]));
        let rows: Vec<Value> = desc.get("sampleRows").or_else(|| desc.get("rows")).and_then(Value::as_array).cloned().unwrap_or_default().into_iter().take(limit).collect();
        return Ok(Json(ApiEnvelope::ok(json!({"datasetId": dataset_id, "versionId": ver.get("version_id"), "providerCode": ver.get("provider_code"), "columns": columns, "rows": rows, "total": rows.len(), "limit": limit}))));
    }
    if segments.len() == 3 && segments[2] == "state" && method == "PUT" {
        let status = body_text(body, &["status"]).unwrap_or_default().to_uppercase();
        if !["DRAFT", "PUBLISHED", "ARCHIVED", "DISABLED"].contains(&status.as_str()) { return Err(util::bad(Locale::Zh, "report.invalid_status")); }
        sqlx::query("UPDATE rpt_dataset SET status = $2, update_by = CAST($3 AS bigint), update_time = now() WHERE tenant_id = $1 AND dataset_id = CAST($4 AS bigint)")
            .bind(&auth.tenant_id).bind(&status).bind(&auth.user_id).bind(dataset_id).execute(&mut *conn).await?;
        let row = fetch_dataset_row(&mut conn, &auth.tenant_id, dataset_id).await?.unwrap_or(Value::Null);
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    Err(util::bad(Locale::Zh, "report.route_not_supported"))
}

// ==================== Day 128：订阅真实 CRUD / 版本发布 / 调度查询 / 执行与取消重试 ====================

async fn fetch_subscription_row(conn: &mut sqlx::PgConnection, tenant: &str, subscription_id: i64) -> Result<Option<Value>, ApiError> {
    util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_subscription WHERE tenant_id = $1 AND subscription_id = CAST($2 AS bigint)) t",
        &[util::opt(tenant), util::opt(subscription_id)]).await.map_err(ApiError::from)
}

async fn fetch_subscription_run(conn: &mut sqlx::PgConnection, tenant: &str, execution_id: i64) -> Result<Option<Value>, ApiError> {
    util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_subscription_run WHERE tenant_id = $1 AND execution_id = CAST($2 AS bigint)) t",
        &[util::opt(tenant), util::opt(execution_id)]).await.map_err(ApiError::from)
}

async fn subscriptions_response(
    state: &AppState,
    auth: &AuthContext,
    method: &str,
    rel: &str,
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let segments: Vec<&str> = rel.split('/').collect();
    let get_q = |key: &str| query.split('&').filter_map(|p| p.split_once('=')).find(|(k, _)| *k == key).map(|(_, v)| v.to_string()).unwrap_or_default();
    if segments.len() == 2 && segments[1] == "capabilities" && method == "GET" {
        return Ok(Json(ApiEnvelope::ok(json!({"states": ["DRAFT", "PUBLISHED", "ACTIVE", "PAUSED", "ARCHIVED", "DISABLED"], "eventTypes": ["MANUAL", "SCHEDULED", "EVENT"], "retryableStates": ["FAILED", "CANCELLED"], "cancelableStates": ["QUEUED", "RUNNING"], "sources": ["dataset", "query", "report"]}))));
    }
    if segments.len() == 3 && segments[1] == "sources" && segments[2] == "v1" && method == "GET" {
        return Ok(Json(ApiEnvelope::ok(json!({"version": "v1", "sources": [
            {"type": "dataset", "label": "数据集", "fields": ["datasetId", "versionId"]},
            {"type": "query", "label": "查询定义", "fields": ["queryId", "parameters"]},
            {"type": "report", "label": "报表", "fields": ["reportId", "versionId", "format"]}
        ]}))));
    }
    if segments.len() == 4 && segments[1] == "executions" && method == "POST" {
        let Some(exec_id) = path_id(&segments, 2) else { return Err(util::not_found(Locale::Zh, "bill.not_found")); };
        let action = if rel.ends_with("/cancel") { "cancel" } else { "retry" };
        let run = fetch_subscription_run(&mut conn, &auth.tenant_id, exec_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let cur = run.get("state").and_then(Value::as_str).unwrap_or("");
        if action == "cancel" {
            if !["QUEUED", "RUNNING"].contains(&cur) { return Err(util::bad(Locale::Zh, "report.subscription.not_cancelable")); }
            sqlx::query("UPDATE rpt_subscription_run SET state = 'CANCELLED', error_code = COALESCE(error_code, 'CANCELED_BY_USER') WHERE tenant_id = $1 AND execution_id = CAST($2 AS bigint)")
                .bind(&auth.tenant_id).bind(exec_id).execute(&mut *conn).await?;
        } else {
            if !["FAILED", "CANCELLED"].contains(&cur) { return Err(util::bad(Locale::Zh, "report.subscription.not_retryable")); }
            sqlx::query("UPDATE rpt_subscription_run SET state = 'QUEUED', attempts = attempts + 1, error_code = NULL, next_retry_at = NULL WHERE tenant_id = $1 AND execution_id = CAST($2 AS bigint)")
                .bind(&auth.tenant_id).bind(exec_id).execute(&mut *conn).await?;
        }
        let row = fetch_subscription_run(&mut conn, &auth.tenant_id, exec_id).await?.unwrap_or(Value::Null);
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if segments.len() == 1 && method == "GET" {
        let page = query_i64(query, "page", 1).max(1);
        let page_size = query_i64(query, "pageSize", 10).clamp(1, 500);
        let offset = (page - 1) * page_size;
        let status = get_q("status"); let keyword = get_q("keyword");
        let items = util::rows(&mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_subscription WHERE tenant_id = $1 \
             AND ($2 = '' OR status = $2) AND ($3 = '' OR code ILIKE '%' || $3 || '%' OR name ILIKE '%' || $3 || '%') \
             ORDER BY subscription_id DESC LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) t",
            &[util::opt(&auth.tenant_id), util::opt(&status), util::opt(&keyword), util::opt(page_size), util::opt(offset)]).await?;
        let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM rpt_subscription WHERE tenant_id = $1 AND ($2 = '' OR status = $2) AND ($3 = '' OR code ILIKE '%' || $3 || '%' OR name ILIKE '%' || $3 || '%')")
            .bind(&auth.tenant_id).bind(&status).bind(&keyword).fetch_one(&mut *conn).await?;
        return Ok(Json(ApiEnvelope::ok(json!({"items": items, "total": total, "page": page, "pageSize": page_size}))));
    }
    if segments.len() == 1 && method == "POST" {
        let code = body_text(body, &["code"]).unwrap_or_default();
        let name = body_text(body, &["name"]).unwrap_or_default();
        if code.trim().is_empty() || name.trim().is_empty() { return Err(util::bad(Locale::Zh, "report.subscription.code_name_required")); }
        let definition = body_text(body, &["definitionJson", "definition_json", "definition"]).unwrap_or_else(|| "{}".to_string());
        if serde_json::from_str::<Value>(&definition).is_err() { return Err(util::bad(Locale::Zh, "report.invalid_definition")); }
        let status = body_text(body, &["status"]).unwrap_or_else(|| "DRAFT".to_string());
        let id = next_table_id(&mut conn, "SELECT COALESCE(MAX(subscription_id), 0) + 1 FROM rpt_subscription").await?;
        sqlx::query("INSERT INTO rpt_subscription (subscription_id, tenant_id, code, name, definition_json, revision, published_version_id, status, create_dept, create_by, update_time) \
            VALUES (CAST($1 AS bigint), $2, $3, $4, $5, 1, NULL, $6, CAST($7 AS bigint), CAST($7 AS bigint), now())")
            .bind(id).bind(&auth.tenant_id).bind(&code).bind(&name).bind(&definition).bind(&status).bind(&auth.user_id).execute(&mut *conn).await?;
        let row = fetch_subscription_row(&mut conn, &auth.tenant_id, id).await?.unwrap_or(Value::Null);
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    let Some(sub_id) = path_id(&segments, 1) else { return Err(util::not_found(Locale::Zh, "bill.not_found")); };
    let existing = fetch_subscription_row(&mut conn, &auth.tenant_id, sub_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
    if segments.len() == 2 && method == "GET" {
        let versions = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT version_id, version_no, checksum, create_time FROM rpt_subscription_version WHERE tenant_id = $1 AND subscription_id = CAST($2 AS bigint) ORDER BY version_no DESC) t",
            &[util::opt(&auth.tenant_id), util::opt(sub_id)]).await?;
        return Ok(Json(ApiEnvelope::ok(json!({"subscription": existing, "versions": versions}))));
    }
    if segments.len() == 2 && method == "PUT" {
        let code = body_text(body, &["code"]).unwrap_or_else(|| existing.get("code").and_then(Value::as_str).unwrap_or("").to_string());
        let name = body_text(body, &["name"]).unwrap_or_else(|| existing.get("name").and_then(Value::as_str).unwrap_or("").to_string());
        let definition = body_text(body, &["definitionJson", "definition_json", "definition"]).unwrap_or_else(|| existing.get("definition_json").and_then(Value::as_str).unwrap_or("{}").to_string());
        if serde_json::from_str::<Value>(&definition).is_err() { return Err(util::bad(Locale::Zh, "report.invalid_definition")); }
        sqlx::query("UPDATE rpt_subscription SET code = $2, name = $3, definition_json = $4, revision = revision + 1, update_time = now() WHERE tenant_id = $1 AND subscription_id = CAST($5 AS bigint)")
            
            .bind(&auth.tenant_id).bind(&code).bind(&name).bind(&definition).bind(sub_id).execute(&mut *conn).await?;
        let row = fetch_subscription_row(&mut conn, &auth.tenant_id, sub_id).await?.unwrap_or(Value::Null);
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if segments.len() == 3 && segments[2] == "publish" && method == "POST" {
        let definition = existing.get("definition_json").and_then(Value::as_str).unwrap_or("{}").to_string();
        if serde_json::from_str::<Value>(&definition).is_err() { return Err(util::bad(Locale::Zh, "report.invalid_definition")); }
        let next_no: i32 = sqlx::query_scalar("SELECT COALESCE(MAX(version_no), 0) + 1 FROM rpt_subscription_version WHERE tenant_id = $1 AND subscription_id = CAST($2 AS bigint)")
            .bind(&auth.tenant_id).bind(sub_id).fetch_one(&mut *conn).await?;
        let version_id = next_table_id(&mut conn, "SELECT COALESCE(MAX(version_id), 0) + 1 FROM rpt_subscription_version").await?;
        let checksum: String = sqlx::query_scalar("SELECT md5($1)").bind(&definition).fetch_one(&mut *conn).await.unwrap_or_default();
        sqlx::query("INSERT INTO rpt_subscription_version (version_id, subscription_id, tenant_id, version_no, definition_json, dependency_json, checksum, create_by, create_time) \
            VALUES (CAST($1 AS bigint), CAST($2 AS bigint), $3, $4, $5, $6, $7, CAST($8 AS bigint), now())")
            .bind(version_id).bind(sub_id).bind(&auth.tenant_id).bind(next_no).bind(&definition).bind("[]").bind(&checksum).bind(&auth.user_id).execute(&mut *conn).await?;
        sqlx::query("UPDATE rpt_subscription SET published_version_id = CAST($2 AS bigint), status = 'PUBLISHED', update_time = now() WHERE tenant_id = $1 AND subscription_id = CAST($3 AS bigint)")
            
            .bind(&auth.tenant_id).bind(version_id).bind(sub_id).execute(&mut *conn).await?;
        return Ok(Json(ApiEnvelope::ok(json!({"versionId": version_id, "versionNo": next_no, "checksum": checksum, "subscription": fetch_subscription_row(&mut conn, &auth.tenant_id, sub_id).await?.unwrap_or(Value::Null)}))));
    }
    if segments.len() == 3 && segments[2] == "schedule" && method == "GET" {
        let def: Value = serde_json::from_str(existing.get("definition_json").and_then(Value::as_str).unwrap_or("{}")).unwrap_or(Value::Null);
        let schedule = def.get("schedule").cloned().unwrap_or_else(|| json!({"type": "manual", "cron": null}));
        return Ok(Json(ApiEnvelope::ok(json!({"subscriptionId": sub_id, "status": existing.get("status"), "schedule": schedule, "definition": def}))));
    }
    if segments.len() == 3 && segments[2] == "run" && method == "POST" {
        let exec_id = next_table_id(&mut conn, "SELECT COALESCE(MAX(execution_id), 0) + 1 FROM rpt_subscription_run").await?;
        let version_id = existing.get("published_version_id").and_then(Value::as_i64).unwrap_or(0);
        let scheduled_key = body_text(body, &["scheduledKey", "scheduled_key"]).unwrap_or_else(|| format!("manual-{}", exec_id));
        let event_type = body_text(body, &["eventType", "event_type"]).unwrap_or_else(|| "MANUAL".to_string());
        let recipient_id = body_i64(body, &["recipientId", "recipient_id"]).unwrap_or(0);
        let def: Value = serde_json::from_str(existing.get("definition_json").and_then(Value::as_str).unwrap_or("{}")).unwrap_or(Value::Null);
        let resolved_recipient = if recipient_id > 0 { recipient_id } else { def.get("recipientId").and_then(Value::as_i64).unwrap_or(0) };
        sqlx::query("INSERT INTO rpt_subscription_run (execution_id, tenant_id, subscription_id, definition_version_id, scheduled_key, scheduled_instant, event_type, recipient_id, job_id, state, attempts, next_retry_at, error_code, create_time) \
            VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), $5, now(), $6, CAST($7 AS bigint), NULL, 'QUEUED', 0, NULL, NULL, now())")
            .bind(exec_id).bind(&auth.tenant_id).bind(sub_id).bind(version_id).bind(&scheduled_key).bind(&event_type).bind(resolved_recipient).execute(&mut *conn).await?;
        let row = fetch_subscription_run(&mut conn, &auth.tenant_id, exec_id).await?.unwrap_or(Value::Null);
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if segments.len() == 3 && segments[2] == "executions" && method == "GET" {
        let state = get_q("state");
        let items = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_subscription_run WHERE tenant_id = $1 AND subscription_id = CAST($2 AS bigint) AND ($3 = '' OR state = $3) ORDER BY create_time DESC, execution_id DESC LIMIT 100) t",
            &[util::opt(&auth.tenant_id), util::opt(sub_id), util::opt(&state)]).await?;
        return Ok(Json(ApiEnvelope::ok(json!({"items": items, "total": items.len()}))));
    }
    if segments.len() == 3 && segments[2] == "state" && method == "POST" {
        let status = body_text(body, &["status"]).unwrap_or_default().to_uppercase();
        if !["DRAFT", "PUBLISHED", "ACTIVE", "PAUSED", "ARCHIVED", "DISABLED"].contains(&status.as_str()) { return Err(util::bad(Locale::Zh, "report.invalid_status")); }
        sqlx::query("UPDATE rpt_subscription SET status = $2, update_time = now() WHERE tenant_id = $1 AND subscription_id = CAST($3 AS bigint)")
            
            .bind(&auth.tenant_id).bind(&status).bind(sub_id).execute(&mut *conn).await?;
        return Ok(Json(ApiEnvelope::ok(fetch_subscription_row(&mut conn, &auth.tenant_id, sub_id).await?.unwrap_or(Value::Null))));
    }
    Err(util::bad(Locale::Zh, "report.route_not_supported"))
}

// ==================== Day 129：报表目录真实 CRUD 与资源 ACL 真实读写 ====================

async fn fetch_catalog_row(conn: &mut sqlx::PgConnection, tenant: &str, catalog_id: i64) -> Result<Option<Value>, ApiError> {
    util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_catalog WHERE tenant_id = $1 AND catalog_id = CAST($2 AS bigint)) t",
        &[util::opt(tenant), util::opt(catalog_id)]).await.map_err(ApiError::from)
}

async fn catalogs_response(
    state: &AppState,
    auth: &AuthContext,
    method: &str,
    rel: &str,
    _query: &str,
    body: &Value,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let segments: Vec<&str> = rel.split('/').collect();
    if segments.len() == 1 && method == "GET" {
        let items = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_catalog WHERE tenant_id = $1 ORDER BY sort_order ASC, catalog_id ASC) t",
            &[util::opt(&auth.tenant_id)]).await?;
        let total = items.len();
        return Ok(Json(ApiEnvelope::ok(json!({"items": items, "total": total}))));
    }
    if segments.len() == 1 && method == "POST" {
        let name = body_text(body, &["name"]).unwrap_or_default();
        if name.trim().is_empty() { return Err(util::bad(Locale::Zh, "report.catalog.name_required")); }
        let parent_id = body_i64(body, &["parentId", "parent_id"]).unwrap_or(0);
        if parent_id > 0 {
            let exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM rpt_catalog WHERE tenant_id = $1 AND catalog_id = CAST($2 AS bigint)")
                .bind(&auth.tenant_id).bind(parent_id).fetch_one(&mut *conn).await?;
            if exists == 0 { return Err(util::not_found(Locale::Zh, "report.catalog.parent_not_found")); }
        }
        let sort_order = body_i64(body, &["sortOrder", "sort_order"]).unwrap_or(0) as i32;
        let status = body_text(body, &["status"]).unwrap_or_else(|| "ACTIVE".to_string());
        if !["ACTIVE", "DISABLED"].contains(&status.as_str()) { return Err(util::bad(Locale::Zh, "report.invalid_status")); }
        let id = next_table_id(&mut conn, "SELECT COALESCE(MAX(catalog_id), 0) + 1 FROM rpt_catalog").await?;
        sqlx::query("INSERT INTO rpt_catalog (catalog_id, parent_id, name, sort_order, status, tenant_id, create_dept, create_by, create_time, update_by, update_time) \
            VALUES (CAST($1 AS bigint), CAST($2 AS bigint), $3, $4, $5, $6, CAST($7 AS bigint), CAST($7 AS bigint), now(), CAST($7 AS bigint), now())")
            .bind(id).bind(parent_id).bind(&name).bind(sort_order).bind(&status).bind(&auth.tenant_id).bind(&auth.user_id).execute(&mut *conn).await?;
        return Ok(Json(ApiEnvelope::ok(fetch_catalog_row(&mut conn, &auth.tenant_id, id).await?.unwrap_or(Value::Null))));
    }
    let Some(catalog_id) = path_id(&segments, 1) else { return Err(util::not_found(Locale::Zh, "bill.not_found")); };
    let existing = fetch_catalog_row(&mut conn, &auth.tenant_id, catalog_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
    if segments.len() == 2 && method == "GET" {
        let children = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_catalog WHERE tenant_id = $1 AND parent_id = CAST($2 AS bigint) ORDER BY sort_order ASC, catalog_id ASC) t",
            &[util::opt(&auth.tenant_id), util::opt(catalog_id)]).await?;
        return Ok(Json(ApiEnvelope::ok(json!({"catalog": existing, "children": children}))));
    }
    if segments.len() == 2 && method == "PUT" {
        let name = body_text(body, &["name"]).unwrap_or_else(|| existing.get("name").and_then(Value::as_str).unwrap_or("").to_string());
        if name.trim().is_empty() { return Err(util::bad(Locale::Zh, "report.catalog.name_required")); }
        let parent_id = body_i64(body, &["parentId", "parent_id"]).unwrap_or_else(|| existing.get("parent_id").and_then(Value::as_i64).unwrap_or(0));
        if parent_id == catalog_id { return Err(util::bad(Locale::Zh, "report.catalog.cycle")); }
        if parent_id > 0 {
            let exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM rpt_catalog WHERE tenant_id = $1 AND catalog_id = CAST($2 AS bigint)")
                .bind(&auth.tenant_id).bind(parent_id).fetch_one(&mut *conn).await?;
            if exists == 0 { return Err(util::not_found(Locale::Zh, "report.catalog.parent_not_found")); }
            // 防止移动到后代目录形成环
            let mut cur = parent_id; let mut guard = 0;
            while cur > 0 && guard < 64 {
                if cur == catalog_id { return Err(util::bad(Locale::Zh, "report.catalog.cycle")); }
                let p: Option<i64> = sqlx::query_scalar("SELECT parent_id FROM rpt_catalog WHERE tenant_id = $1 AND catalog_id = CAST($2 AS bigint)")
                    .bind(&auth.tenant_id).bind(cur).fetch_optional(&mut *conn).await?;
                cur = p.unwrap_or(0); guard += 1;
            }
        }
        let sort_order = body_i64(body, &["sortOrder", "sort_order"]).unwrap_or_else(|| existing.get("sort_order").and_then(Value::as_i64).unwrap_or(0)) as i32;
        let status = body_text(body, &["status"]).unwrap_or_else(|| existing.get("status").and_then(Value::as_str).unwrap_or("ACTIVE").to_string());
        if !["ACTIVE", "DISABLED"].contains(&status.as_str()) { return Err(util::bad(Locale::Zh, "report.invalid_status")); }
        sqlx::query("UPDATE rpt_catalog SET parent_id = CAST($2 AS bigint), name = $3, sort_order = $4, status = $5, update_by = CAST($6 AS bigint), update_time = now() WHERE tenant_id = $1 AND catalog_id = CAST($7 AS bigint)")
            .bind(&auth.tenant_id).bind(parent_id).bind(&name).bind(sort_order).bind(&status).bind(&auth.user_id).bind(catalog_id).execute(&mut *conn).await?;
        return Ok(Json(ApiEnvelope::ok(fetch_catalog_row(&mut conn, &auth.tenant_id, catalog_id).await?.unwrap_or(Value::Null))));
    }
    if segments.len() == 2 && method == "DELETE" {
        let children: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM rpt_catalog WHERE tenant_id = $1 AND parent_id = CAST($2 AS bigint)")
            .bind(&auth.tenant_id).bind(catalog_id).fetch_one(&mut *conn).await?;
        if children > 0 { return Err(util::bad(Locale::Zh, "report.catalog.has_children")); }
        let defs: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM rpt_definition WHERE tenant_id = $1 AND catalog_id = CAST($2 AS bigint) AND COALESCE(del_flag, '0') = '0'")
            .bind(&auth.tenant_id).bind(catalog_id).fetch_one(&mut *conn).await.unwrap_or(0);
        if defs > 0 { return Err(util::bad(Locale::Zh, "report.catalog.in_use")); }
        sqlx::query("DELETE FROM rpt_catalog WHERE tenant_id = $1 AND catalog_id = CAST($2 AS bigint)").bind(&auth.tenant_id).bind(catalog_id).execute(&mut *conn).await?;
        return Ok(Json(ApiEnvelope::ok(json!({"deleted": 1, "catalogId": catalog_id}))));
    }
    Err(util::bad(Locale::Zh, "report.route_not_supported"))
}

async fn acl_list(conn: &mut sqlx::PgConnection, tenant: &str, rtype: &str, rid: i64) -> Result<Value, ApiError> {
    util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT acl_id, resource_type, resource_id, subject_type, subject_id, action, create_time, update_time FROM rpt_acl WHERE tenant_id = $1 AND resource_type = $2 AND resource_id = CAST($3 AS bigint) ORDER BY acl_id ASC) t",
        &[util::opt(tenant), util::opt(rtype), util::opt(rid)]).await.map(|v| json!(v)).map_err(ApiError::from)
}

async fn acl_response(
    state: &AppState,
    auth: &AuthContext,
    method: &str,
    rel: &str,
    body: &Value,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let segments: Vec<&str> = rel.split('/').collect();
    if segments.len() != 3 { return Err(util::bad(Locale::Zh, "bill.not_found")); }
    let rtype = segments[1];
    if !["report", "dashboard", "dataset", "query", "subscription", "batch", "asset", "catalog"].contains(&rtype) { return Err(util::bad(Locale::Zh, "report.acl.invalid_type")); }
    let Some(rid) = path_id(&segments, 2) else { return Err(util::not_found(Locale::Zh, "bill.not_found")); };
    if method == "GET" {
        let items = acl_list(&mut conn, &auth.tenant_id, rtype, rid).await?;
        let total = items.as_array().map(|a| a.len()).unwrap_or(0);
        return Ok(Json(ApiEnvelope::ok(json!({"resourceType": rtype, "resourceId": rid, "items": items, "total": total}))));
    }
    if method == "PUT" {
        let raw = body.get("items").or_else(|| body.get("grants")).or_else(|| body.get("entries")).and_then(Value::as_array).cloned().unwrap_or_default();
        let mut parsed = Vec::new();
        for item in &raw {
            let stype = item.get("subjectType").or_else(|| item.get("subject_type")).and_then(Value::as_str).unwrap_or("").to_string();
            if !["user", "role", "dept", "all"].contains(&stype.as_str()) { return Err(util::bad(Locale::Zh, "report.acl.invalid_subject")); }
            let sid = item.get("subjectId").or_else(|| item.get("subject_id")).and_then(Value::as_i64).unwrap_or(0);
            if stype != "all" && sid <= 0 { return Err(util::bad(Locale::Zh, "report.acl.subject_id_required")); }
            let action = item.get("action").and_then(Value::as_str).unwrap_or("read").to_string();
            if !["read", "write", "execute", "manage", "export"].contains(&action.as_str()) { return Err(util::bad(Locale::Zh, "report.acl.invalid_action")); }
            parsed.push((stype, sid, action));
        }
        sqlx::query("DELETE FROM rpt_acl WHERE tenant_id = $1 AND resource_type = $2 AND resource_id = CAST($3 AS bigint)")
            .bind(&auth.tenant_id).bind(rtype).bind(rid).execute(&mut *conn).await?;
        let mut base: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(acl_id), 0) FROM rpt_acl").fetch_one(&mut *conn).await?;
        for (stype, sid, action) in &parsed {
            base += 1;
            sqlx::query("INSERT INTO rpt_acl (acl_id, resource_type, resource_id, subject_type, subject_id, action, tenant_id, create_dept, create_by, create_time, update_by, update_time) \
                VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, CAST($5 AS bigint), $6, $7, CAST($8 AS bigint), CAST($8 AS bigint), now(), CAST($8 AS bigint), now())")
                .bind(base).bind(rtype).bind(rid).bind(stype).bind(sid).bind(action).bind(&auth.tenant_id).bind(&auth.user_id).execute(&mut *conn).await?;
        }
        let items = acl_list(&mut conn, &auth.tenant_id, rtype, rid).await?;
        let total = items.as_array().map(|a| a.len()).unwrap_or(0);
        return Ok(Json(ApiEnvelope::ok(json!({"resourceType": rtype, "resourceId": rid, "items": items, "total": total, "replaced": true}))));
    }
    Err(util::bad(Locale::Zh, "report.route_not_supported"))
}

// ==================== Day 130：报表资产真实 CRUD / 版本发布 / 元数据 / 文件 / 状态 ====================

async fn fetch_asset_row(conn: &mut sqlx::PgConnection, tenant: &str, asset_id: i64) -> Result<Option<Value>, ApiError> {
    util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_asset WHERE tenant_id = $1 AND asset_id = CAST($2 AS bigint)) t",
        &[util::opt(tenant), util::opt(asset_id)]).await.map_err(ApiError::from)
}

async fn fetch_asset_version(conn: &mut sqlx::PgConnection, tenant: &str, version_id: i64) -> Result<Option<Value>, ApiError> {
    util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_asset_version WHERE tenant_id = $1 AND version_id = CAST($2 AS bigint)) t",
        &[util::opt(tenant), util::opt(version_id)]).await.map_err(ApiError::from)
}

async fn assets_response(
    state: &AppState,
    auth: &AuthContext,
    method: &str,
    rel: &str,
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let segments: Vec<&str> = rel.split('/').collect();
    let get_q = |key: &str| query.split('&').filter_map(|p| p.split_once('=')).find(|(k, _)| *k == key).map(|(_, v)| v.to_string()).unwrap_or_default();
    if segments.len() >= 3 && segments[1] == "versions" {
        let Some(version_id) = path_id(&segments, 2) else { return Err(util::not_found(Locale::Zh, "bill.not_found")); };
        let ver = fetch_asset_version(&mut conn, &auth.tenant_id, version_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        if segments.len() == 3 && method == "GET" { return Ok(Json(ApiEnvelope::ok(ver))); }
        if segments.len() == 4 && segments[3] == "metadata" && method == "GET" {
            return Ok(Json(ApiEnvelope::ok(json!({
                "versionId": ver.get("version_id"), "assetId": ver.get("asset_id"),
                "versionNo": ver.get("version_no"), "checksum": ver.get("checksum"),
                "dependencyJson": ver.get("dependency_json"), "createTime": ver.get("create_time")
            }))));
        }
        if segments.len() == 4 && segments[3] == "file" && method == "GET" {
            let aid = ver.get("asset_id").and_then(Value::as_i64).unwrap_or(0);
            let asset = fetch_asset_row(&mut conn, &auth.tenant_id, aid).await?;
            let code = asset.as_ref().and_then(|a| a.get("code")).and_then(Value::as_str).unwrap_or("asset");
            let vno = ver.get("version_no").and_then(Value::as_i64).unwrap_or(0);
            let content = ver.get("definition_json").and_then(Value::as_str).unwrap_or("{}").to_string();
            return Ok(Json(ApiEnvelope::ok(json!({
                "versionId": version_id, "assetId": aid, "filename": format!("{}-v{}.json", code, vno),
                "contentType": "application/json", "checksum": ver.get("checksum"), "size": content.len(), "content": content
            }))));
        }
    }
    if segments.len() == 1 && method == "GET" {
        let page = query_i64(query, "page", 1).max(1);
        let page_size = query_i64(query, "pageSize", 10).clamp(1, 500);
        let offset = (page - 1) * page_size;
        let status = get_q("status"); let keyword = get_q("keyword");
        let items = util::rows(&mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_asset WHERE tenant_id = $1 \
             AND ($2 = '' OR status = $2) AND ($3 = '' OR code ILIKE '%' || $3 || '%' OR name ILIKE '%' || $3 || '%') \
             ORDER BY asset_id DESC LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) t",
            &[util::opt(&auth.tenant_id), util::opt(&status), util::opt(&keyword), util::opt(page_size), util::opt(offset)]).await?;
        let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM rpt_asset WHERE tenant_id = $1 AND ($2 = '' OR status = $2) AND ($3 = '' OR code ILIKE '%' || $3 || '%' OR name ILIKE '%' || $3 || '%')")
            .bind(&auth.tenant_id).bind(&status).bind(&keyword).fetch_one(&mut *conn).await?;
        return Ok(Json(ApiEnvelope::ok(json!({"items": items, "total": total, "page": page, "pageSize": page_size}))));
    }
    if segments.len() == 1 && method == "POST" {
        let code = body_text(body, &["code"]).unwrap_or_default();
        let name = body_text(body, &["name"]).unwrap_or_default();
        if code.trim().is_empty() || name.trim().is_empty() { return Err(util::bad(Locale::Zh, "report.asset.code_name_required")); }
        let definition = body_text(body, &["definitionJson", "definition_json", "definition"]).unwrap_or_else(|| "{}".to_string());
        if serde_json::from_str::<Value>(&definition).is_err() { return Err(util::bad(Locale::Zh, "report.invalid_definition")); }
        let status = body_text(body, &["status"]).unwrap_or_else(|| "DRAFT".to_string());
        if !["DRAFT", "PUBLISHED", "ACTIVE", "PAUSED", "ARCHIVED", "DISABLED"].contains(&status.as_str()) { return Err(util::bad(Locale::Zh, "report.invalid_status")); }
        let id = next_table_id(&mut conn, "SELECT COALESCE(MAX(asset_id), 0) + 1 FROM rpt_asset").await?;
        sqlx::query("INSERT INTO rpt_asset (asset_id, tenant_id, code, name, definition_json, revision, published_version_id, status, create_dept, create_by, update_time) \
            VALUES (CAST($1 AS bigint), $2, $3, $4, $5, 1, NULL, $6, CAST($7 AS bigint), CAST($7 AS bigint), now())")
            .bind(id).bind(&auth.tenant_id).bind(&code).bind(&name).bind(&definition).bind(&status).bind(&auth.user_id).execute(&mut *conn).await?;
        return Ok(Json(ApiEnvelope::ok(fetch_asset_row(&mut conn, &auth.tenant_id, id).await?.unwrap_or(Value::Null))));
    }
    let Some(asset_id) = path_id(&segments, 1) else { return Err(util::not_found(Locale::Zh, "bill.not_found")); };
    let existing = fetch_asset_row(&mut conn, &auth.tenant_id, asset_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
    if segments.len() == 2 && method == "GET" {
        let versions = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT version_id, version_no, checksum, create_time FROM rpt_asset_version WHERE tenant_id = $1 AND asset_id = CAST($2 AS bigint) ORDER BY version_no DESC) t",
            &[util::opt(&auth.tenant_id), util::opt(asset_id)]).await?;
        return Ok(Json(ApiEnvelope::ok(json!({"asset": existing, "versions": versions}))));
    }
    if segments.len() == 2 && method == "PUT" {
        let code = body_text(body, &["code"]).unwrap_or_else(|| existing.get("code").and_then(Value::as_str).unwrap_or("").to_string());
        let name = body_text(body, &["name"]).unwrap_or_else(|| existing.get("name").and_then(Value::as_str).unwrap_or("").to_string());
        let definition = body_text(body, &["definitionJson", "definition_json", "definition"]).unwrap_or_else(|| existing.get("definition_json").and_then(Value::as_str).unwrap_or("{}").to_string());
        if serde_json::from_str::<Value>(&definition).is_err() { return Err(util::bad(Locale::Zh, "report.invalid_definition")); }
        sqlx::query("UPDATE rpt_asset SET code = $2, name = $3, definition_json = $4, revision = revision + 1, update_time = now() WHERE tenant_id = $1 AND asset_id = CAST($5 AS bigint)")
            .bind(&auth.tenant_id).bind(&code).bind(&name).bind(&definition).bind(asset_id).execute(&mut *conn).await?;
        return Ok(Json(ApiEnvelope::ok(fetch_asset_row(&mut conn, &auth.tenant_id, asset_id).await?.unwrap_or(Value::Null))));
    }
    if segments.len() == 2 && method == "DELETE" {
        let refs: i64 = sqlx::query_scalar("SELECT COALESCE(SUM(CASE WHEN COALESCE(definition_json, '') ILIKE '%\"assetId\"%' || CAST($2 AS text) || '%' THEN 1 ELSE 0 END), 0) FROM rpt_batch WHERE tenant_id = $1 AND status NOT IN ('ARCHIVED', 'DISABLED')")
            .bind(&auth.tenant_id).bind(asset_id).fetch_one(&mut *conn).await.unwrap_or(0);
        if refs > 0 { return Err(util::bad(Locale::Zh, "report.asset.in_use")); }
        sqlx::query("DELETE FROM rpt_asset_version WHERE tenant_id = $1 AND asset_id = CAST($2 AS bigint)").bind(&auth.tenant_id).bind(asset_id).execute(&mut *conn).await?;
        sqlx::query("DELETE FROM rpt_asset WHERE tenant_id = $1 AND asset_id = CAST($2 AS bigint)").bind(&auth.tenant_id).bind(asset_id).execute(&mut *conn).await?;
        return Ok(Json(ApiEnvelope::ok(json!({"deleted": 1, "assetId": asset_id}))));
    }
    if segments.len() == 3 && segments[2] == "versions" && method == "POST" {
        let definition = existing.get("definition_json").and_then(Value::as_str).unwrap_or("{}").to_string();
        if serde_json::from_str::<Value>(&definition).is_err() { return Err(util::bad(Locale::Zh, "report.invalid_definition")); }
        let next_no: i32 = sqlx::query_scalar("SELECT COALESCE(MAX(version_no), 0) + 1 FROM rpt_asset_version WHERE tenant_id = $1 AND asset_id = CAST($2 AS bigint)")
            .bind(&auth.tenant_id).bind(asset_id).fetch_one(&mut *conn).await?;
        let version_id = next_table_id(&mut conn, "SELECT COALESCE(MAX(version_id), 0) + 1 FROM rpt_asset_version").await?;
        let checksum: String = sqlx::query_scalar("SELECT md5($1)").bind(&definition).fetch_one(&mut *conn).await.unwrap_or_default();
        sqlx::query("INSERT INTO rpt_asset_version (version_id, asset_id, tenant_id, version_no, definition_json, dependency_json, checksum, create_by, create_time) \
            VALUES (CAST($1 AS bigint), CAST($2 AS bigint), $3, $4, $5, $6, $7, CAST($8 AS bigint), now())")
            .bind(version_id).bind(asset_id).bind(&auth.tenant_id).bind(next_no).bind(&definition).bind("[]").bind(&checksum).bind(&auth.user_id).execute(&mut *conn).await?;
        sqlx::query("UPDATE rpt_asset SET published_version_id = CAST($2 AS bigint), status = 'PUBLISHED', update_time = now() WHERE tenant_id = $1 AND asset_id = CAST($3 AS bigint)")
            .bind(&auth.tenant_id).bind(version_id).bind(asset_id).execute(&mut *conn).await?;
        let ver = fetch_asset_version(&mut conn, &auth.tenant_id, version_id).await?.unwrap_or(Value::Null);
        return Ok(Json(ApiEnvelope::ok(json!({"version": ver, "asset": fetch_asset_row(&mut conn, &auth.tenant_id, asset_id).await?.unwrap_or(Value::Null)}))));
    }
    if segments.len() == 3 && segments[2] == "state" && method == "POST" {
        let status = body_text(body, &["status"]).unwrap_or_default().to_uppercase();
        if !["DRAFT", "PUBLISHED", "ACTIVE", "PAUSED", "ARCHIVED", "DISABLED"].contains(&status.as_str()) { return Err(util::bad(Locale::Zh, "report.invalid_status")); }
        sqlx::query("UPDATE rpt_asset SET status = $2, update_time = now() WHERE tenant_id = $1 AND asset_id = CAST($3 AS bigint)")
            .bind(&auth.tenant_id).bind(&status).bind(asset_id).execute(&mut *conn).await?;
        return Ok(Json(ApiEnvelope::ok(fetch_asset_row(&mut conn, &auth.tenant_id, asset_id).await?.unwrap_or(Value::Null))));
    }
    Err(util::bad(Locale::Zh, "report.route_not_supported"))
}

// ==================== Day 131：报表批次真实 CRUD / 发布 / 条目 / 启动 / 状态 ====================

const BATCH_STATES: &[&str] = &["DRAFT", "PUBLISHED", "ACTIVE", "PAUSED", "RUNNING", "COMPLETED", "ARCHIVED", "DISABLED"];

async fn fetch_batch_row(conn: &mut sqlx::PgConnection, tenant: &str, batch_id: i64) -> Result<Option<Value>, ApiError> {
    util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_batch WHERE tenant_id = $1 AND batch_id = CAST($2 AS bigint)) t",
        &[util::opt(tenant), util::opt(batch_id)]).await.map_err(ApiError::from)
}

async fn fetch_batch_items(conn: &mut sqlx::PgConnection, tenant: &str, batch_id: i64) -> Result<Value, ApiError> {
    util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_batch_item WHERE tenant_id = $1 AND batch_id = CAST($2 AS bigint) ORDER BY item_no ASC) t",
        &[util::opt(tenant), util::opt(batch_id)]).await.map(|v| json!(v)).map_err(ApiError::from)
}

async fn batches_response(
    state: &AppState,
    auth: &AuthContext,
    method: &str,
    rel: &str,
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let segments: Vec<&str> = rel.split('/').collect();
    let get_q = |key: &str| query.split('&').filter_map(|p| p.split_once('=')).find(|(k, _)| *k == key).map(|(_, v)| v.to_string()).unwrap_or_default();
    if segments.len() == 1 && method == "GET" {
        let page = query_i64(query, "page", 1).max(1);
        let page_size = query_i64(query, "pageSize", 10).clamp(1, 500);
        let offset = (page - 1) * page_size;
        let status = get_q("status"); let keyword = get_q("keyword");
        let items = util::rows(&mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_batch WHERE tenant_id = $1 \
             AND ($2 = '' OR status = $2) AND ($3 = '' OR code ILIKE '%' || $3 || '%' OR name ILIKE '%' || $3 || '%') \
             ORDER BY batch_id DESC LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) t",
            &[util::opt(&auth.tenant_id), util::opt(&status), util::opt(&keyword), util::opt(page_size), util::opt(offset)]).await?;
        let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM rpt_batch WHERE tenant_id = $1 AND ($2 = '' OR status = $2) AND ($3 = '' OR code ILIKE '%' || $3 || '%' OR name ILIKE '%' || $3 || '%')")
            .bind(&auth.tenant_id).bind(&status).bind(&keyword).fetch_one(&mut *conn).await?;
        return Ok(Json(ApiEnvelope::ok(json!({"items": items, "total": total, "page": page, "pageSize": page_size}))));
    }
    if segments.len() == 1 && method == "POST" {
        let code = body_text(body, &["code"]).unwrap_or_default();
        let name = body_text(body, &["name"]).unwrap_or_default();
        if code.trim().is_empty() || name.trim().is_empty() { return Err(util::bad(Locale::Zh, "report.batch.code_name_required")); }
        let definition = body_text(body, &["definitionJson", "definition_json", "definition"]).unwrap_or_else(|| "{}".to_string());
        if serde_json::from_str::<Value>(&definition).is_err() { return Err(util::bad(Locale::Zh, "report.invalid_definition")); }
        let status = body_text(body, &["status"]).unwrap_or_else(|| "DRAFT".to_string());
        if !BATCH_STATES.contains(&status.as_str()) { return Err(util::bad(Locale::Zh, "report.invalid_status")); }
        let id = next_table_id(&mut conn, "SELECT COALESCE(MAX(batch_id), 0) + 1 FROM rpt_batch").await?;
        sqlx::query("INSERT INTO rpt_batch (batch_id, tenant_id, code, name, definition_json, revision, published_version_id, status, create_dept, create_by, update_time) \
            VALUES (CAST($1 AS bigint), $2, $3, $4, $5, 1, NULL, $6, CAST($7 AS bigint), CAST($7 AS bigint), now())")
            .bind(id).bind(&auth.tenant_id).bind(&code).bind(&name).bind(&definition).bind(&status).bind(&auth.user_id).execute(&mut *conn).await?;
        return Ok(Json(ApiEnvelope::ok(fetch_batch_row(&mut conn, &auth.tenant_id, id).await?.unwrap_or(Value::Null))));
    }
    let Some(batch_id) = path_id(&segments, 1) else { return Err(util::not_found(Locale::Zh, "bill.not_found")); };
    let existing = fetch_batch_row(&mut conn, &auth.tenant_id, batch_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
    let cur_status = existing.get("status").and_then(Value::as_str).unwrap_or("DRAFT").to_string();
    if segments.len() == 2 && method == "GET" {
        let versions = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT version_id, version_no, checksum, create_time FROM rpt_batch_version WHERE tenant_id = $1 AND batch_id = CAST($2 AS bigint) ORDER BY version_no DESC) t",
            &[util::opt(&auth.tenant_id), util::opt(batch_id)]).await?;
        let items = fetch_batch_items(&mut conn, &auth.tenant_id, batch_id).await?;
        return Ok(Json(ApiEnvelope::ok(json!({"batch": existing, "versions": versions, "items": items}))));
    }
    if segments.len() == 2 && method == "PUT" {
        if cur_status == "RUNNING" { return Err(util::bad(Locale::Zh, "report.batch.running_readonly")); }
        let code = body_text(body, &["code"]).unwrap_or_else(|| existing.get("code").and_then(Value::as_str).unwrap_or("").to_string());
        let name = body_text(body, &["name"]).unwrap_or_else(|| existing.get("name").and_then(Value::as_str).unwrap_or("").to_string());
        let definition = body_text(body, &["definitionJson", "definition_json", "definition"]).unwrap_or_else(|| existing.get("definition_json").and_then(Value::as_str).unwrap_or("{}").to_string());
        if serde_json::from_str::<Value>(&definition).is_err() { return Err(util::bad(Locale::Zh, "report.invalid_definition")); }
        sqlx::query("UPDATE rpt_batch SET code = $2, name = $3, definition_json = $4, revision = revision + 1, update_time = now() WHERE tenant_id = $1 AND batch_id = CAST($5 AS bigint)")
            .bind(&auth.tenant_id).bind(&code).bind(&name).bind(&definition).bind(batch_id).execute(&mut *conn).await?;
        return Ok(Json(ApiEnvelope::ok(fetch_batch_row(&mut conn, &auth.tenant_id, batch_id).await?.unwrap_or(Value::Null))));
    }
    if segments.len() == 2 && method == "DELETE" {
        if cur_status == "RUNNING" { return Err(util::bad(Locale::Zh, "report.batch.running_readonly")); }
        sqlx::query("DELETE FROM rpt_batch_item WHERE tenant_id = $1 AND batch_id = CAST($2 AS bigint)").bind(&auth.tenant_id).bind(batch_id).execute(&mut *conn).await?;
        sqlx::query("DELETE FROM rpt_batch_version WHERE tenant_id = $1 AND batch_id = CAST($2 AS bigint)").bind(&auth.tenant_id).bind(batch_id).execute(&mut *conn).await?;
        sqlx::query("DELETE FROM rpt_batch WHERE tenant_id = $1 AND batch_id = CAST($2 AS bigint)").bind(&auth.tenant_id).bind(batch_id).execute(&mut *conn).await?;
        return Ok(Json(ApiEnvelope::ok(json!({"deleted": 1, "batchId": batch_id}))));
    }
    if segments.len() == 3 && segments[2] == "versions" && method == "POST" {
        let definition = existing.get("definition_json").and_then(Value::as_str).unwrap_or("{}").to_string();
        if serde_json::from_str::<Value>(&definition).is_err() { return Err(util::bad(Locale::Zh, "report.invalid_definition")); }
        let next_no: i32 = sqlx::query_scalar("SELECT COALESCE(MAX(version_no), 0) + 1 FROM rpt_batch_version WHERE tenant_id = $1 AND batch_id = CAST($2 AS bigint)")
            .bind(&auth.tenant_id).bind(batch_id).fetch_one(&mut *conn).await?;
        let version_id = next_table_id(&mut conn, "SELECT COALESCE(MAX(version_id), 0) + 1 FROM rpt_batch_version").await?;
        let checksum: String = sqlx::query_scalar("SELECT md5($1)").bind(&definition).fetch_one(&mut *conn).await.unwrap_or_default();
        sqlx::query("INSERT INTO rpt_batch_version (version_id, batch_id, tenant_id, version_no, definition_json, dependency_json, checksum, create_by, create_time) \
            VALUES (CAST($1 AS bigint), CAST($2 AS bigint), $3, $4, $5, $6, $7, CAST($8 AS bigint), now())")
            .bind(version_id).bind(batch_id).bind(&auth.tenant_id).bind(next_no).bind(&definition).bind("[]").bind(&checksum).bind(&auth.user_id).execute(&mut *conn).await?;
        sqlx::query("UPDATE rpt_batch SET published_version_id = CAST($3 AS bigint), status = 'PUBLISHED', update_time = now() WHERE tenant_id = $1 AND batch_id = CAST($2 AS bigint)")
            .bind(&auth.tenant_id).bind(batch_id).bind(version_id).execute(&mut *conn).await?;
        return Ok(Json(ApiEnvelope::ok(json!({"versionId": version_id, "versionNo": next_no, "checksum": checksum, "batch": fetch_batch_row(&mut conn, &auth.tenant_id, batch_id).await?.unwrap_or(Value::Null)}))));
    }
    if segments.len() == 3 && segments[2] == "items" {
        if method == "GET" {
            let items = fetch_batch_items(&mut conn, &auth.tenant_id, batch_id).await?;
            let total = items.as_array().map(|a| a.len()).unwrap_or(0);
            return Ok(Json(ApiEnvelope::ok(json!({"items": items, "total": total}))));
        }
        if method == "POST" {
            if ["ARCHIVED", "DISABLED", "COMPLETED"].contains(&cur_status.as_str()) { return Err(util::bad(Locale::Zh, "report.batch.not_editable")); }
            let rv = body_i64(body, &["reportVersionId", "report_version_id"]).unwrap_or(0);
            if rv <= 0 { return Err(util::bad(Locale::Zh, "report.batch.report_version_required")); }
            let params = body_text(body, &["parametersJson", "parameters_json", "parameters"]).unwrap_or_else(|| "{}".to_string());
            if serde_json::from_str::<Value>(&params).is_err() { return Err(util::bad(Locale::Zh, "report.batch.invalid_parameters")); }
            let item_no: i32 = sqlx::query_scalar("SELECT COALESCE(MAX(item_no), 0) + 1 FROM rpt_batch_item WHERE tenant_id = $1 AND batch_id = CAST($2 AS bigint)")
                .bind(&auth.tenant_id).bind(batch_id).fetch_one(&mut *conn).await?;
            sqlx::query("INSERT INTO rpt_batch_item (batch_id, tenant_id, item_no, report_version_id, parameters_json, job_id, state, error_code) \
                VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, NULL, 'PENDING', NULL)")
                .bind(batch_id).bind(&auth.tenant_id).bind(item_no).bind(rv).bind(&params).execute(&mut *conn).await?;
            let item = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_batch_item WHERE tenant_id = $1 AND batch_id = CAST($2 AS bigint) AND item_no = CAST($3 AS bigint)) t",
                &[util::opt(&auth.tenant_id), util::opt(batch_id), util::opt(item_no)]).await.map_err(ApiError::from)?.unwrap_or(Value::Null);
            return Ok(Json(ApiEnvelope::ok(item)));
        }
    }
    if segments.len() == 3 && segments[2] == "start" && method == "POST" {
        if ["ARCHIVED", "DISABLED", "RUNNING"].contains(&cur_status.as_str()) { return Err(util::bad(Locale::Zh, "report.batch.not_startable")); }
        let pending: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM rpt_batch_item WHERE tenant_id = $1 AND batch_id = CAST($2 AS bigint) AND state = 'PENDING'")
            .bind(&auth.tenant_id).bind(batch_id).fetch_one(&mut *conn).await?;
        let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM rpt_batch_item WHERE tenant_id = $1 AND batch_id = CAST($2 AS bigint)")
            .bind(&auth.tenant_id).bind(batch_id).fetch_one(&mut *conn).await?;
        if total == 0 { return Err(util::bad(Locale::Zh, "report.batch.no_items")); }
        sqlx::query("UPDATE rpt_batch_item SET state = 'QUEUED', error_code = NULL WHERE tenant_id = $1 AND batch_id = CAST($2 AS bigint) AND state = 'PENDING'")
            .bind(&auth.tenant_id).bind(batch_id).execute(&mut *conn).await?;
        sqlx::query("UPDATE rpt_batch SET status = 'RUNNING', update_time = now() WHERE tenant_id = $1 AND batch_id = CAST($2 AS bigint)")
            .bind(&auth.tenant_id).bind(batch_id).execute(&mut *conn).await?;
        return Ok(Json(ApiEnvelope::ok(json!({"batchId": batch_id, "state": "RUNNING", "items": total, "queued": pending, "batch": fetch_batch_row(&mut conn, &auth.tenant_id, batch_id).await?.unwrap_or(Value::Null)}))));
    }
    if segments.len() == 3 && segments[2] == "state" && method == "POST" {
        let status = body_text(body, &["status"]).unwrap_or_default().to_uppercase();
        if !BATCH_STATES.contains(&status.as_str()) { return Err(util::bad(Locale::Zh, "report.invalid_status")); }
        sqlx::query("UPDATE rpt_batch SET status = $2, update_time = now() WHERE tenant_id = $1 AND batch_id = CAST($3 AS bigint)")
            .bind(&auth.tenant_id).bind(&status).bind(batch_id).execute(&mut *conn).await?;
        return Ok(Json(ApiEnvelope::ok(fetch_batch_row(&mut conn, &auth.tenant_id, batch_id).await?.unwrap_or(Value::Null))));
    }
    Err(util::bad(Locale::Zh, "report.route_not_supported"))
}
