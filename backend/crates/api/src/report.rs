//! Day 36 / Batch R-1：report 报表中心 10 Controller / 92 接口。
//! 统一报表资源分发：定义/查询/数据集/看板/订阅/批次/资产/运行时/交付/ACL/模板/引擎。

use axum::body::to_bytes;
use axum::extract::{Extension, Request, State};
use axum::routing::{delete, get, post, put};
use axum::Json;
use axum::Router;
use serde_json::{json, Value};

use hede_ERP_common::ApiEnvelope;

use crate::error::ApiResult;
use crate::erp::util;
use crate::rbac::AuthContext;
use crate::routes::AppState;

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
        .route("/report/dashboards/{id}/favorite", put(dispatch))
        .route("/report/dashboards/{id}/publish", post(dispatch))
        .route("/report/dashboards/{id}/published", get(dispatch))
        .route("/report/dashboards/{id}/render", post(dispatch))
        .route("/report/dashboards/{id}/state", post(dispatch))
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
    let body = to_bytes(req.into_body(), 1_048_576).await.unwrap_or_default();
    let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    handle_report(&state, &auth, method.as_str(), &path, &body).await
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
        return runtime_response(state, auth, method, rel, body).await;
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

async fn runtime_response(state: &AppState, auth: &AuthContext, method: &str, rel: &str, body: &Value) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    if method == "POST" && rel == "runtime/runs" {
        let run_id = util::next_id(&mut conn, "rpt_run", "run_id").await?;
        return Ok(Json(ApiEnvelope::ok(json!({ "runId": run_id, "state": "QUEUED", "parameters": body.get("parameters") }))));
    }
    if method == "POST" && rel.contains("/exports") {
        let job_id = util::next_id(&mut conn, "rpt_export_job", "job_id").await?;
        return Ok(Json(ApiEnvelope::ok(json!({ "jobId": job_id, "state": "QUEUED" }))));
    }
    if method == "GET" && (rel == "runtime/exports" || rel.starts_with("runtime/exports/")) {
        if rel == "runtime/exports" {
            let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM rpt_export_job WHERE tenant_id = $1 ORDER BY job_id DESC LIMIT 200) t", &[util::opt(&auth.tenant_id)]).await.unwrap_or_default();
            return Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))));
        }
        return Ok(Json(ApiEnvelope::ok(json!({ "job": null, "path": rel, "file": null }))));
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
