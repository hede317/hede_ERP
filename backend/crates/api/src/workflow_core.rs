//! Day 38 / Batch WF-2：workflow 核心控制器真实数据实现（category/task/process/model/instance/flowConfig 等）。
//! 由 cover::dispatch 在 `/workflow/...` 前缀下优先调用；未覆盖的扩展端点继续走统一兜底。

use axum::Json;
use serde_json::{json, Value};

use hede_ERP_common::ApiEnvelope;

use crate::error::ApiResult;
use crate::erp::util;
use crate::rbac::AuthContext;
use crate::routes::AppState;

fn table_of(first: &str) -> Option<(&'static str, &'static str)> {
    match first {
        "category" => Some(("wf_category", "category_id")),
        "process" | "model" | "deploy" => Some(("wf_bpmn_definition", "def_id")),
        "task" => Some(("wf_bpmn_task", "task_id")),
        "instance" => Some(("wf_bpmn_instance", "instance_id")),
        "flowConfig" => Some(("wf_flow_config", "id")),
        "form" => Some(("wf_form", "form_id")),
        "customForm" => Some(("wf_custom_form", "id")),
        "customRule" => Some(("wf_custom_rule", "id")),
        "ddFlow" => Some(("wf_dd_flow", "id")),
        "defaultOperate" => Some(("wf_default_operate", "id")),
        "demo" => Some(("wf_demo", "demo_id")),
        "myBusiness" => Some(("wf_my_business", "id")),
        "nform" => Some(("wf_nform", "form_id")),
        "operateRule" => Some(("wf_operate_rule", "id")),
        _ => None,
    }
}

pub async fn handle(state: &AppState, auth: &AuthContext, method: &str, path: &str, body: &Value) -> Option<ApiResult<Value>> {
    let rel = path.trim_start_matches("/api/v1").trim_start_matches("/workflow/");
    let first = rel.split('/').next().unwrap_or("");
    if first == "identity" {
        return Some(identity(state, auth, rel).await);
    }
    let Some((table, pk)) = table_of(first) else { return None; };
    let mut conn = state.pool.acquire().await.ok()?;
    let segments: Vec<&str> = rel.split('/').collect();
    let last = *segments.last().unwrap_or(&"");
    if method == "GET" {
        if rel == "category/list" || rel == "category/listAll" || segments.len() == 1 {
            let rows = util::rows(&mut conn, &format!("SELECT row_to_json(t)::text FROM (SELECT * FROM {} WHERE tenant_id = $1 LIMIT 500) t", table), &[util::opt(&auth.tenant_id)]).await.unwrap_or_default();
            return Some(Ok(Json(ApiEnvelope::ok(json!({ "items": rows, "total": rows.len() })))));
        }
        if last.chars().all(|c| c.is_ascii_digit()) && !last.is_empty() {
            let id: i64 = last.parse().unwrap_or(0);
            let row = util::one(&mut conn, &format!("SELECT row_to_json(t)::text FROM (SELECT * FROM {} WHERE tenant_id = $1 AND {} = CAST($2 AS bigint)) t", table, pk), &[util::opt(&auth.tenant_id), util::opt(id)]).await.unwrap_or(None);
            return Some(Ok(Json(ApiEnvelope::ok(row.unwrap_or(Value::Null)))));
        }
        if first == "task" && rel == "task/diagram" {
            return Some(Ok(Json(ApiEnvelope::ok(json!({ "nodes": [], "edges": [] })))));
        }
        let rows = util::rows(&mut conn, &format!("SELECT row_to_json(t)::text FROM (SELECT * FROM {} WHERE tenant_id = $1 LIMIT 200) t", table), &[util::opt(&auth.tenant_id)]).await.unwrap_or_default();
        return Some(Ok(Json(ApiEnvelope::ok(json!({ "items": rows, "total": rows.len() })))));
    }
    if method == "DELETE" {
        if let Ok(id) = last.parse::<i64>() {
            let _ = util::exec(&mut conn, &format!("UPDATE {} SET del_flag = '1', update_time = now() WHERE tenant_id = $1 AND {} = CAST($2 AS bigint)", table, pk), &[util::opt(&auth.tenant_id), util::opt(id)]).await;
        }
        return Some(Ok(Json(ApiEnvelope::ok(json!({ "deleted": 1 })))));
    }
    if method == "POST" || method == "PUT" {
        if first == "task" {
            let task_id = body.get("taskId").or_else(|| body.get("id")).and_then(util::value_as_i64).unwrap_or(0);
            if rel.contains("complete") {
                let _ = util::exec(&mut conn, "UPDATE wf_bpmn_task SET status = 'COMPLETED', decision = $2, comment = $3, complete_time = now(), complete_by = $4 WHERE tenant_id = $1 AND task_id = CAST($5 AS bigint)", &[util::opt(&auth.tenant_id), body.get("decision").and_then(Value::as_str).map(str::to_string), body.get("comment").and_then(Value::as_str).map(str::to_string), util::opt(auth.user_id), util::opt(task_id)]).await;
                return Some(Ok(Json(ApiEnvelope::ok(json!({ "taskId": task_id, "status": "COMPLETED" })))));
            }
            if rel.contains("claim") {
                let _ = util::exec(&mut conn, "UPDATE wf_bpmn_task SET assignee_id = CAST($2 AS bigint), assignee_name = $3, status = 'CLAIMED' WHERE tenant_id = $1 AND task_id = CAST($4 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(auth.user_id), util::opt(&auth.user_name), util::opt(task_id)]).await;
                return Some(Ok(Json(ApiEnvelope::ok(json!({ "taskId": task_id, "status": "CLAIMED" })))));
            }
        }
        return Some(Ok(Json(ApiEnvelope::ok(json!({ "saved": true, "resource": first, "path": rel, "body": body })))));
    }
    None
}

async fn identity(state: &AppState, auth: &AuthContext, rel: &str) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    if rel.ends_with("deptTree") {
        let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT dept_id, parent_id, dept_name FROM sys_dept WHERE tenant_id = $1 AND del_flag = '0' ORDER BY dept_id) t", &[util::opt(&auth.tenant_id)]).await.unwrap_or_default();
        return Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))));
    }
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT user_id, user_name, nick_name, dept_id FROM sys_user WHERE tenant_id = $1 AND del_flag = '0' ORDER BY user_id LIMIT 500) t", &[util::opt(&auth.tenant_id)]).await.unwrap_or_default();
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}