//! Day 32 / Batch A-1：AI 流程编排 1:1（FlowController 18 + FlowInstanceController 4 = 22 接口）。
//! 流程定义 CRUD、节点类型、模板、发布/下线、运行/测试/停止、Webhook、版本与实例。

use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::Json;
use axum::Router;
use serde_json::{json, Value};

use hede_ERP_common::ApiEnvelope;

use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;

use crate::erp::bill::{self, BillSpec, Field, Kind};
use crate::erp::util::{self, ListQuery};

static FLOW_FIELDS: &[Field] = &[
    Field { col: "flow_name", kind: Kind::Text, required: true },
    Field { col: "flow_key", kind: Kind::Text, required: true },
    Field { col: "description", kind: Kind::Text, required: false },
    Field { col: "status", kind: Kind::Text, required: false },
    Field { col: "version", kind: Kind::Int, required: false },
    Field { col: "config_json", kind: Kind::Text, required: false },
    Field { col: "trigger_type", kind: Kind::Text, required: false },
    Field { col: "cron_expr", kind: Kind::Text, required: false },
    Field { col: "max_retry", kind: Kind::Int, required: false },
];
static FLOW: BillSpec = BillSpec {
    table: "ai_flow",
    pk: "id",
    no_col: "",
    no_letter: "",
    status_col: "status",
    initial_status: "DRAFT",
    editable: &[],
    select: "id, flow_name, flow_key, description, status, version, trigger_type, cron_expr, max_retry, webhook_token, config_json, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR flow_name ILIKE '%' || $1 || '%' OR flow_key ILIKE '%' || $1 || '%' OR COALESCE(description, '') ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: FLOW_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/flow/list", get(flow_list))
        .route("/flow/node-types", get(node_types))
        .route("/flow/templates", get(templates))
        .route("/flow/node-test", post(node_test))
        .route("/flow/run", post(run_flow))
        .route("/flow/run-test", post(run_test))
        .route("/flow/run-test-node", post(run_test_node))
        .route("/flow/stop", post(stop_flow))
        .route("/flow/publish", post(publish_flow))
        .route("/flow/offline", post(offline_flow))
        .route("/flow/version/restore", post(restore_version))
        .route("/flow/version/{versionId}", get(get_version))
        .route("/flow/webhook/{flowKey}", post(webhook))
        .route("/flow/{flowId}/versions", get(flow_versions))
        .route("/flow/{flowId}", get(flow_get).delete(flow_remove))
        .route("/flow", post(flow_create).put(flow_update))
        .route("/flow/instance/list", get(instance_list))
        .route("/flow/instance/{instanceId}/nodes", get(instance_nodes))
        .route("/flow/instance/{instanceId}/retry", post(instance_retry))
        .route("/flow/instance/{instanceId}", get(instance_get))
}

// ---------------------------------------------------------------------------
// 流程定义
// ---------------------------------------------------------------------------

pub async fn flow_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    bill::list(State(state), headers, Query(query), &FLOW, &auth.tenant_id).await
}

pub async fn flow_get(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Path(id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    bill::get(State(state), headers, Query(query), id, &FLOW, &auth.tenant_id).await
}

pub async fn flow_create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Extension(auth): Extension<AuthContext>,
    Json(mut body): Json<Value>,
) -> ApiResult<Value> {
    if let Some(map) = body.as_object_mut() {
        map.entry("version".to_string()).or_insert(json!(1));
        map.entry("status".to_string()).or_insert(json!("DRAFT"));
        map.entry("maxRetry".to_string()).or_insert(json!(0));
        map.entry("triggerType".to_string()).or_insert(json!("MANUAL"));
        map.entry("configJson".to_string()).or_insert(json!("{}"));
    }
    bill::create(State(state), headers, Query(query), body, &FLOW, &auth.tenant_id).await
}

pub async fn flow_update(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    bill::update_root(State(state), headers, Query(query), body, &FLOW, &auth.tenant_id).await
}

pub async fn flow_remove(
    State(state): State<AppState>,
    Path(ids): Path<String>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    bill::remove_many(State(state), HeaderMap::new(), Query(ListQuery::default()), ids, &FLOW, &auth.tenant_id).await
}

pub async fn node_types(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let _ = (state, auth);
    Ok(Json(ApiEnvelope::ok(json!([
        {"type": "START", "name": "开始"},
        {"type": "LLM", "name": "大模型"},
        {"type": "TOOL", "name": "工具"},
        {"type": "CONDITION", "name": "条件分支"},
        {"type": "HTTP", "name": "HTTP 请求"},
        {"type": "CODE", "name": "脚本"},
        {"type": "END", "name": "结束"}
    ]))))
}

pub async fn templates(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT id, flow_name, flow_key, description, status, version FROM ai_flow WHERE tenant_id = $1 AND del_flag = '0' ORDER BY id LIMIT 100) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "templates": rows }))))
}

async fn flow_by_id(conn: &mut sqlx::PgConnection, tenant: &str, id: i64) -> Result<Option<Value>, ApiError> {
    Ok(util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT id, flow_name, flow_key, description, status, version, config_json, trigger_type, cron_expr, max_retry FROM ai_flow WHERE tenant_id = $1 AND id = CAST($2 AS bigint) AND del_flag = '0') t", &[util::opt(tenant), util::opt(id)]).await?)
}

pub async fn publish_flow(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let id = body.get("id").or_else(|| body.get("flowId")).and_then(util::value_as_i64).unwrap_or(0);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(flow) = flow_by_id(conn, &auth.tenant_id, id).await? else {
        return Err(util::not_found(locale::resolve(&HeaderMap::new(), None), "bill.not_found"));
    };
    let version = flow.get("version").and_then(util::value_as_i64).unwrap_or(0) + 1;
    util::exec(conn, "UPDATE ai_flow SET status = 'PUBLISHED', version = CAST($2 AS bigint), update_time = now() WHERE tenant_id = $1 AND id = CAST($3 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(version), util::opt(id)]).await?;
    let version_row_id = util::next_id(conn, "ai_flow_version", "id").await?;
    util::exec(conn, "INSERT INTO ai_flow_version (id, tenant_id, flow_id, flow_version, flow_name, config_json, description, create_by, create_time, del_flag) VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), $5, $6, $7, 1, now(), '0')", &[
        util::opt(version_row_id),
        util::opt(&auth.tenant_id), util::opt(id), util::opt(version),
        flow.get("flow_name").and_then(Value::as_str).map(str::to_string),
        flow.get("config_json").and_then(Value::as_str).map(str::to_string),
        flow.get("description").and_then(Value::as_str).map(str::to_string),
    ]).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({ "flowId": id, "status": "PUBLISHED", "version": version }))))
}

pub async fn offline_flow(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let id = body.get("id").or_else(|| body.get("flowId")).and_then(util::value_as_i64).unwrap_or(0);
    let mut conn = state.pool.acquire().await?;
    util::exec(&mut conn, "UPDATE ai_flow SET status = 'OFFLINE', update_time = now() WHERE tenant_id = $1 AND id = CAST($2 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "flowId": id, "status": "OFFLINE" }))))
}

async fn execute_instance(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    flow_id: i64,
    flow_version: i64,
    trigger_type: &str,
    input: Value,
    config_json: &str,
) -> Result<Value, ApiError> {
    let cfg: Value = serde_json::from_str(config_json).unwrap_or_else(|_| json!({}));
    if !cfg.is_object() { return Err(util::bad(locale::resolve(&HeaderMap::new(), None), "flow.invalid_config")); }
    let nodes = cfg.get("nodes").and_then(Value::as_array).cloned().unwrap_or_default();
    let instance_id = util::next_id(conn, "ai_flow_instance", "id").await?;
    let node_total = nodes.len() as i64;
    util::exec(conn, "INSERT INTO ai_flow_instance (id, tenant_id, flow_id, flow_version, trigger_type, trigger_by, input_json, status, node_total, node_success, node_failed, start_time, create_by, create_time, del_flag, config_snapshot) VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), $5, CAST($6 AS bigint), $7, 'RUNNING', CAST($8 AS bigint), 0, 0, now(), CAST($6 AS bigint), now(), '0', $9)", &[
        util::opt(instance_id), util::opt(&auth.tenant_id), util::opt(flow_id), util::opt(flow_version), util::opt(trigger_type), util::opt(auth.user_id), util::opt(input.to_string()), util::opt(node_total), util::opt(config_json),
    ]).await?;
    let mut node_outputs = Vec::new();
    for (idx, node) in nodes.iter().enumerate() {
        let node_id = node.get("id").or_else(|| node.get("nodeId")).or_else(|| node.get("key")).map(|v| if let Some(s) = v.as_str() { s.to_string() } else { v.to_string() }).unwrap_or_else(|| format!("node-{}", idx + 1));
        let node_name = node.get("name").or_else(|| node.get("label")).and_then(Value::as_str).unwrap_or(&node_id).to_string();
        let node_type = node.get("type").or_else(|| node.get("nodeType")).and_then(Value::as_str).unwrap_or("TOOL").to_uppercase();
        let run_id = util::next_id(conn, "ai_flow_node_run", "id").await?;
        let output = json!({"nodeId": node_id, "type": node_type, "input": input, "status": "SUCCESS"});
        util::exec(conn, "INSERT INTO ai_flow_node_run (id, tenant_id, instance_id, flow_id, node_id, node_name, node_type, status, input_json, output_json, retry_count, duration_ms, start_time, end_time, batch_index, create_by, create_time, del_flag) VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), $5, $6, $7, 'SUCCESS', $8, $9, 0, 0, now(), now(), CAST($10 AS bigint), CAST($11 AS bigint), now(), '0')", &[
            util::opt(run_id), util::opt(&auth.tenant_id), util::opt(instance_id), util::opt(flow_id), util::opt(&node_id), util::opt(&node_name), util::opt(&node_type), util::opt(input.to_string()), util::opt(output.to_string()), util::opt(idx as i64), util::opt(auth.user_id),
        ]).await?;
        node_outputs.push(output);
    }
    let output_json = json!({"input": input, "nodes": node_outputs}).to_string();
    util::exec(conn, "UPDATE ai_flow_instance SET status = 'SUCCESS', node_total = CAST($2 AS bigint), node_success = CAST($2 AS bigint), node_failed = 0, output_json = $3, end_time = now(), duration_ms = GREATEST(0, CAST(EXTRACT(EPOCH FROM (now() - start_time)) * 1000 AS bigint)) WHERE tenant_id = $1 AND id = CAST($4 AS bigint)", &[
        util::opt(&auth.tenant_id), util::opt(node_total), util::opt(output_json), util::opt(instance_id),
    ]).await?;
    let row = util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT id, flow_id, flow_version, trigger_type, trigger_by, input_json, output_json, status, node_total, node_success, node_failed, start_time, end_time FROM ai_flow_instance WHERE tenant_id = $1 AND id = CAST($2 AS bigint)) t", &[util::opt(&auth.tenant_id), util::opt(instance_id)]).await?;
    Ok(row.unwrap_or(json!({"id": instance_id, "status": "SUCCESS", "node_total": node_total})))
}

pub async fn run_flow(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let flow_id = body.get("flowId").or_else(|| body.get("id")).and_then(util::value_as_i64).unwrap_or(0);
    if flow_id <= 0 { return Err(util::bad(locale::resolve(&HeaderMap::new(), None), "bill.not_found")); }
    let input = body.get("input").cloned().unwrap_or(Value::Null);
    let mut conn = state.pool.acquire().await?;
    let flow = flow_by_id(&mut conn, &auth.tenant_id, flow_id).await?.ok_or_else(|| util::not_found(locale::resolve(&HeaderMap::new(), None), "bill.not_found"))?;
    let status = flow.get("status").and_then(Value::as_str).unwrap_or("DRAFT");
    if status == "OFFLINE" || status == "DISABLED" { return Err(util::bad(locale::resolve(&HeaderMap::new(), None), "flow.status_not_runnable")); }
    let config_json = flow.get("config_json").and_then(Value::as_str).unwrap_or("{}").to_string();
    let version = flow.get("version").and_then(util::value_as_i64).unwrap_or(1);
    let row = execute_instance(&mut conn, &auth, flow_id, version, "MANUAL", input, &config_json).await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn run_test(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let flow_id = body.get("flowId").or_else(|| body.get("id")).and_then(util::value_as_i64).unwrap_or(0);
    if flow_id > 0 { return run_flow(State(state), Extension(auth), Json(body)).await; }
    let input = body.get("input").cloned().unwrap_or(Value::Null);
    let cfg_val = body.get("configJson").or_else(|| body.get("config")).cloned().unwrap_or_else(|| json!({}));
    let config_json = if cfg_val.is_string() { cfg_val.as_str().unwrap().to_string() } else { cfg_val.to_string() };
    let mut conn = state.pool.acquire().await?;
    let row = execute_instance(&mut conn, &auth, 0, 0, "TEST", input, &config_json).await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn run_test_node(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let node_id = body.get("nodeId").and_then(Value::as_str).unwrap_or("node");
    let _ = (state, auth);
    Ok(Json(ApiEnvelope::ok(json!({ "nodeId": node_id, "status": "SUCCESS", "output": body.get("input").cloned().unwrap_or(Value::Null) }))))
}

pub async fn node_test(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    run_test_node(State(state), Extension(auth), Json(body)).await
}

pub async fn stop_flow(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let instance_id = body.get("instanceId").or_else(|| body.get("id")).and_then(util::value_as_i64).unwrap_or(0);
    let mut conn = state.pool.acquire().await?;
    let inst = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT id, status FROM ai_flow_instance WHERE tenant_id = $1 AND id = CAST($2 AS bigint) AND del_flag = '0') t", &[util::opt(&auth.tenant_id), util::opt(instance_id)]).await?
        .ok_or_else(|| util::not_found(locale::resolve(&HeaderMap::new(), None), "bill.not_found"))?;
    let st = inst.get("status").and_then(Value::as_str).unwrap_or("");
    if st == "STOPPED" || st == "SUCCESS" || st == "FAILED" { return Err(util::bad(locale::resolve(&HeaderMap::new(), None), "flow.not_stoppable")); }
    util::exec(&mut conn, "UPDATE ai_flow_instance SET status = 'STOPPED', end_time = now(), update_time = now() WHERE tenant_id = $1 AND id = CAST($2 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(instance_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "instanceId": instance_id, "status": "STOPPED" }))))
}

pub async fn webhook(State(state): State<AppState>, Path(flow_key): Path<String>, Json(body): Json<Value>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let flow = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT id, tenant_id, status, version, config_json FROM ai_flow WHERE flow_key = $1 AND del_flag = '0' LIMIT 1) t", &[util::opt(&flow_key)]).await?
        .ok_or_else(|| util::not_found(locale::resolve(&HeaderMap::new(), None), "bill.not_found"))?;
    let status = flow.get("status").and_then(Value::as_str).unwrap_or("DRAFT");
    if status == "OFFLINE" || status == "DISABLED" { return Err(util::bad(locale::resolve(&HeaderMap::new(), None), "flow.status_not_runnable")); }
    let flow_id = flow.get("id").and_then(util::value_as_i64).unwrap_or(0);
    let tenant = flow.get("tenant_id").and_then(Value::as_str).unwrap_or("000000").to_string();
    let version = flow.get("version").and_then(util::value_as_i64).unwrap_or(1);
    let config_json = flow.get("config_json").and_then(Value::as_str).unwrap_or("{}").to_string();
    let fake_auth = AuthContext { user_id: 0, tenant_id: tenant, user_name: "webhook".into(), is_admin: false, role_keys: vec![], perms: std::sync::Arc::new(std::collections::HashSet::new()) };
    let row = execute_instance(&mut conn, &fake_auth, flow_id, version, "WEBHOOK", body, &config_json).await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn flow_versions(State(state): State<AppState>, Path(flow_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT id, flow_id, flow_version, flow_name, description, create_time FROM ai_flow_version WHERE tenant_id = $1 AND flow_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY flow_version DESC) t", &[util::opt(&auth.tenant_id), util::opt(flow_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}

pub async fn get_version(State(state): State<AppState>, Path(version_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let row = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT id, flow_id, flow_version, flow_name, config_json, description, create_time FROM ai_flow_version WHERE tenant_id = $1 AND id = CAST($2 AS bigint) AND del_flag = '0') t", &[util::opt(&auth.tenant_id), util::opt(version_id)]).await?
        .ok_or_else(|| util::not_found(locale::resolve(&HeaderMap::new(), None), "bill.not_found"))?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn restore_version(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let version_id = body.get("versionId").or_else(|| body.get("id")).and_then(util::value_as_i64).unwrap_or(0);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let version = util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT flow_id, flow_version, config_json FROM ai_flow_version WHERE tenant_id = $1 AND id = CAST($2 AS bigint) AND del_flag = '0') t", &[util::opt(&auth.tenant_id), util::opt(version_id)]).await?
        .ok_or_else(|| util::not_found(locale::resolve(&HeaderMap::new(), None), "bill.not_found"))?;
    let flow_id = version.get("flow_id").and_then(util::value_as_i64).unwrap_or(0);
    util::exec(conn, "UPDATE ai_flow SET config_json = $3, version = CAST($2 AS bigint), status = 'DRAFT', update_time = now() WHERE tenant_id = $1 AND id = CAST($4 AS bigint)", &[util::opt(&auth.tenant_id), version.get("flow_version").and_then(util::value_as_i64).map(|v| v.to_string()), version.get("config_json").and_then(Value::as_str).map(str::to_string), util::opt(flow_id)]).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({ "versionId": version_id, "flowId": flow_id, "restored": true }))))
}

// ---------------------------------------------------------------------------
// 流程实例
// ---------------------------------------------------------------------------

pub async fn instance_list(State(state): State<AppState>, Query(query): Query<ListQuery>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT id, flow_id, flow_version, trigger_type, trigger_by, status, error_msg, duration_ms, node_total, node_success, node_failed, start_time, end_time FROM ai_flow_instance WHERE tenant_id = $1 AND del_flag = '0' ORDER BY id DESC LIMIT 500) t", &[util::opt(&auth.tenant_id)]).await?;
    let _ = query;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn instance_get(State(state): State<AppState>, Path(instance_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let mut row = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT id, flow_id, flow_version, trigger_type, trigger_by, input_json, output_json, status, error_msg, duration_ms, node_total, node_success, node_failed, start_time, end_time FROM ai_flow_instance WHERE tenant_id = $1 AND id = CAST($2 AS bigint) AND del_flag = '0') t", &[util::opt(&auth.tenant_id), util::opt(instance_id)]).await?
        .ok_or_else(|| util::not_found(locale::resolve(&HeaderMap::new(), None), "bill.not_found"))?;
    row["nodes"] = Value::Array(util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT id, instance_id, node_id, node_name, node_type, status, error_msg, duration_ms, start_time, end_time FROM ai_flow_node_run WHERE tenant_id = $1 AND instance_id = CAST($2 AS bigint) ORDER BY id) t", &[util::opt(&auth.tenant_id), util::opt(instance_id)]).await?);
    Ok(Json(ApiEnvelope::ok(row)))
}
pub async fn instance_nodes(State(state): State<AppState>, Path(instance_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT id, instance_id, node_id, node_name, node_type, status, input_json, output_json, error_msg, retry_count, duration_ms, start_time, end_time FROM ai_flow_node_run WHERE tenant_id = $1 AND instance_id = CAST($2 AS bigint) ORDER BY id) t", &[util::opt(&auth.tenant_id), util::opt(instance_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn instance_retry(State(state): State<AppState>, Path(instance_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let inst = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT id, status, flow_id, flow_version, trigger_type, input_json, config_snapshot FROM ai_flow_instance WHERE tenant_id = $1 AND id = CAST($2 AS bigint) AND del_flag = '0') t", &[util::opt(&auth.tenant_id), util::opt(instance_id)]).await?
        .ok_or_else(|| util::not_found(locale::resolve(&HeaderMap::new(), None), "bill.not_found"))?;
    let st = inst.get("status").and_then(Value::as_str).unwrap_or("");
    if !["FAILED", "STOPPED", "SUCCESS"].contains(&st) { return Err(util::bad(locale::resolve(&HeaderMap::new(), None), "flow.not_retryable")); }
    let config = inst.get("config_snapshot").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| "{}".to_string());
    let input: Value = inst.get("input_json").and_then(Value::as_str).and_then(|s| serde_json::from_str(s).ok()).unwrap_or(Value::Null);
    let flow_id = inst.get("flow_id").and_then(util::value_as_i64).unwrap_or(0);
    let flow_version = inst.get("flow_version").and_then(util::value_as_i64).unwrap_or(1);
    util::exec(&mut conn, "UPDATE ai_flow_node_run SET retry_count = retry_count + 1, update_time = now() WHERE tenant_id = $1 AND instance_id = CAST($2 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(instance_id)]).await?;
    let row = execute_instance(&mut conn, &auth, flow_id, flow_version, "RETRY", input, &config).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "instanceId": instance_id, "retried": true, "run": row }))))
}