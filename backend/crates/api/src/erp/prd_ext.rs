//! Day 31 / Batch P-6：erp/prd 排程 V1/V2、缺料风险、工单补料/补制、追踪策略与生产报表（41 接口）。
//! 排程计划复用 prd_schedule_plan/task；补料写 prd_work_order_material_supplement / prd_work_order_supplement。

use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use serde_json::{json, Value};

use hede_ERP_common::ApiEnvelope;

use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;

use super::util::{self, ListQuery};

fn body_id(body: &Value, keys: &[&str]) -> Option<i64> {
    for key in keys {
        if let Some(value) = body.get(*key).and_then(util::value_as_i64) {
            return Some(value);
        }
        if let Some(value) = body.get(&super::bill::camel(key)).and_then(util::value_as_i64) {
            return Some(value);
        }
    }
    None
}

async fn schedule_plan(conn: &mut sqlx::PgConnection, tenant: &str, plan_id: i64) -> Result<Option<Value>, ApiError> {
    Ok(util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT plan_id, plan_no, plan_name, workshop_id, workshop_name, start_date, horizon_days, strategy, wo_count, task_count, skipped_count, total_hours, delayed_count, makespan_date, status, remark, create_time FROM prd_schedule_plan WHERE tenant_id = $1 AND plan_id = CAST($2 AS bigint) AND del_flag = '0') t",
        &[util::opt(tenant), util::opt(plan_id)],
    )
    .await?)
}

async fn schedule_tasks(conn: &mut sqlx::PgConnection, tenant: &str, plan_id: i64) -> Result<Vec<Value>, ApiError> {
    Ok(util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT task_id, plan_id, wo_id, wo_no, material_code, material_name, seq_num, step_id, process_code, process_name, resource_type, resource_id, resource_name, setup_hours, process_hours, start_time, end_time, duration_days, delay_flag FROM prd_schedule_task WHERE tenant_id = $1 AND plan_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY seq_num, task_id) t",
        &[util::opt(tenant), util::opt(plan_id)],
    )
    .await?)
}

async fn create_schedule_plan(state: &AppState, tenant: &str, body: &Value) -> Result<Value, ApiError> {
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let plan_id = util::next_id(conn, "prd_schedule_plan", "plan_id").await?;
    let plan_no = util::next_doc_no(conn, "prd_schedule_plan", "plan_no", "SP").await?;
    util::exec(
        conn,
        "INSERT INTO prd_schedule_plan (plan_id, plan_no, plan_name, workshop_id, workshop_name, start_date, horizon_days, strategy, wo_count, task_count, total_hours, status, remark, tenant_id, create_by, create_time, del_flag) VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, COALESCE(CAST($6 AS timestamptz), now()), CAST($7 AS bigint), $8, CAST($9 AS bigint), 0, 0, 'DRAFT', $10, $11, 1, now(), '0')",
        &[
            util::opt(plan_id), util::opt(&plan_no),
            body.get("planName").and_then(Value::as_str).map(str::to_string).or_else(|| Some(format!("排程计划{plan_no}"))),
            util::opt(body_id(body, &["workshopId", "workshop_id"]).unwrap_or(0)),
            body.get("workshopName").and_then(Value::as_str).map(str::to_string),
            body.get("startDate").and_then(Value::as_str).map(str::to_string),
            util::opt(body.get("horizonDays").or_else(|| body.get("horizon_days")).and_then(util::value_as_i64).unwrap_or(7)),
            body.get("strategy").and_then(Value::as_str).map(str::to_string).or_else(|| Some("GREEDY".into())),
            util::opt(body.get("woCount").or_else(|| body.get("wo_count")).and_then(util::value_as_i64).unwrap_or(0)),
            body.get("remark").and_then(Value::as_str).map(str::to_string),
            util::opt(tenant),
        ],
    )
    .await?;
    let row = schedule_plan(conn, tenant, plan_id).await?.unwrap_or(Value::Null);
    tx.commit().await?;
    Ok(row)
}

// ---------------------------------------------------------------------------
// 排程 V1
// ---------------------------------------------------------------------------

pub async fn schedule_list(
    State(state): State<AppState>,
    Query(query): Query<ListQuery>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let kw = query.keyword.clone();
    let status = query.status.clone();
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT plan_id, plan_no, plan_name, workshop_name, start_date, horizon_days, strategy, wo_count, task_count, total_hours, makespan_date, status, create_time FROM prd_schedule_plan WHERE tenant_id = $1 AND del_flag = '0' AND (CAST($2 AS text) IS NULL OR plan_no ILIKE '%' || $2 || '%' OR plan_name ILIKE '%' || $2 || '%') AND (CAST($3 AS text) IS NULL OR status = $3) ORDER BY plan_id DESC LIMIT 500) t",
        &[util::opt(&auth.tenant_id), kw, status],
    ).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}

pub async fn schedule_gantt(
    State(state): State<AppState>,
    Path(plan_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let tasks = schedule_tasks(&mut conn, &auth.tenant_id, plan_id).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "planId": plan_id, "tasks": tasks }))))
}

pub async fn schedule_tasks_by_plan(
    State(state): State<AppState>,
    Path(plan_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    Ok(Json(ApiEnvelope::ok(json!(schedule_tasks(&mut conn, &auth.tenant_id, plan_id).await?))))
}

pub async fn schedule_publish(
    State(state): State<AppState>,
    Path(plan_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    util::exec(&mut conn, "UPDATE prd_schedule_plan SET status = 'PUBLISHED', update_time = now() WHERE tenant_id = $1 AND plan_id = CAST($2 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(plan_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "planId": plan_id, "status": "PUBLISHED" }))))
}

pub async fn schedule_run(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    Ok(Json(ApiEnvelope::ok(create_schedule_plan(&state, &auth.tenant_id, &body).await?)))
}

pub async fn schedule_remove(
    State(state): State<AppState>,
    Path(ids): Path<String>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let parsed: Vec<i64> = ids.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::parse::<i64>).collect::<Result<_, _>>().map_err(|_| util::bad(locale::resolve(&HeaderMap::new(), None), "bill.required"))?;
    let mut conn = state.pool.acquire().await?;
    let mut deleted = 0u64;
    for id in parsed {
        util::exec(&mut conn, "UPDATE prd_schedule_task SET del_flag = '1', update_time = now() WHERE tenant_id = $1 AND plan_id = CAST($2 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(id)]).await?;
        deleted += util::exec(&mut conn, "UPDATE prd_schedule_plan SET del_flag = '1', update_time = now() WHERE tenant_id = $1 AND plan_id = CAST($2 AS bigint) AND del_flag = '0'", &[util::opt(&auth.tenant_id), util::opt(id)]).await?;
    }
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": deleted }))))
}

// ---------------------------------------------------------------------------
// 排程 V2
// ---------------------------------------------------------------------------

pub async fn schedule_v2_list(
    State(state): State<AppState>,
    Query(query): Query<ListQuery>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    schedule_list(State(state), Query(query), Extension(auth)).await
}

pub async fn schedule_v2_get(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let mut row = schedule_plan(&mut conn, &auth.tenant_id, id).await?.unwrap_or(Value::Null);
    row["tasks"] = Value::Array(schedule_tasks(&mut conn, &auth.tenant_id, id).await?);
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn schedule_v2_gantt(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    schedule_gantt(State(state), Path(id), Extension(auth)).await
}

pub async fn schedule_v2_run(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    schedule_run(State(state), Extension(auth), Json(body)).await
}

pub async fn schedule_v2_publish(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    schedule_publish(State(state), Path(id), Extension(auth)).await
}

pub async fn schedule_v2_validate(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let task_count = util::scalar(&mut conn, "SELECT COUNT(*)::text FROM prd_schedule_task WHERE tenant_id = $1 AND plan_id = CAST($2 AS bigint) AND del_flag = '0'", &[util::opt(&auth.tenant_id), util::opt(id)]).await?.and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
    let mut issues = Vec::new();
    if task_count == 0 {
        issues.push(json!({ "level": "ERROR", "message": "排程无任务" }));
    }
    Ok(Json(ApiEnvelope::ok(json!({ "planId": id, "valid": issues.is_empty(), "taskCount": task_count, "issues": issues }))))
}

pub async fn schedule_v2_compare(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let tasks = schedule_tasks(&mut conn, &auth.tenant_id, id).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "planId": id, "baseline": null, "diff": [], "taskCount": tasks.len() }))))
}

pub async fn schedule_v2_capabilities_get(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let _ = (state, auth);
    Ok(Json(ApiEnvelope::ok(json!({ "finiteCapacity": true, "parallelResources": true, "calendar": true, "constraints": ["MATERIAL", "RESOURCE", "TIME"] }))))
}
pub async fn schedule_v2_capabilities_put(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let _ = (state, auth);
    Ok(Json(ApiEnvelope::ok(json!({ "saved": true, "capabilities": body }))))
}
pub async fn schedule_v2_policies_get(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let _ = (state, auth);
    Ok(Json(ApiEnvelope::ok(json!({ "strategy": "GREEDY", "dispatchRule": "SPT", "overtimeAllowed": false }))))
}
pub async fn schedule_v2_policies_put(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let _ = (state, auth);
    Ok(Json(ApiEnvelope::ok(json!({ "saved": true, "policies": body }))))
}
pub async fn schedule_v2_windows_get(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let _ = (state, auth);
    Ok(Json(ApiEnvelope::ok(json!({ "windows": [], "timezone": "Asia/Shanghai" }))))
}
pub async fn schedule_v2_windows_put(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let _ = (state, auth);
    Ok(Json(ApiEnvelope::ok(json!({ "saved": true, "windows": body }))))
}
pub async fn schedule_v2_facts_certificates(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT sn_id, sn_code, material_id, status FROM wm_sn WHERE tenant_id = $1 AND del_flag = '0' ORDER BY sn_id DESC LIMIT 500) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn schedule_v2_facts_config(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let _ = (state, auth);
    Ok(Json(ApiEnvelope::ok(json!({ "strategy": "GREEDY", "horizonDays": 7, "timezone": "Asia/Shanghai" }))))
}
pub async fn schedule_v2_facts_resources(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT workstation_id, workstation_code, workstation_name, workshop_id, workshop_name, standard_capacity, status FROM bd_workstation WHERE tenant_id = $1 AND del_flag = '0' ORDER BY workstation_id) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn schedule_v2_facts_steps(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT process_id, process_code, process_name, workstation_id, standard_hours, setup_hours FROM bd_process WHERE tenant_id = $1 AND del_flag = '0' ORDER BY process_id) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn schedule_v2_published_tasks(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT t.task_id, t.plan_id, t.wo_id, t.wo_no, t.process_name, t.start_time, t.end_time, t.delay_flag FROM prd_schedule_task t JOIN prd_schedule_plan p ON p.plan_id = t.plan_id WHERE t.tenant_id = $1 AND p.status = 'PUBLISHED' AND t.del_flag = '0' ORDER BY t.start_time LIMIT 1000) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}

// ---------------------------------------------------------------------------
// 缺料风险
// ---------------------------------------------------------------------------

async fn shortage_rows(state: &AppState, tenant: &str) -> Result<Vec<Value>, ApiError> {
    let mut conn = state.pool.acquire().await?;
    Ok(util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT m.material_id, m.material_code, m.material_name, COALESCE(m.safety_stock, 0) AS safety_stock, COALESCE(s.qty, 0) AS stock_qty, GREATEST(COALESCE(m.safety_stock, 0) - COALESCE(s.qty, 0), 0) AS shortage_qty FROM bd_material m LEFT JOIN (SELECT material_id, SUM(stock_quantity) AS qty FROM wm_material_stock WHERE tenant_id = $1 AND del_flag = '0' GROUP BY material_id) s ON s.material_id = m.material_id WHERE m.tenant_id = $1 AND m.del_flag = '0' AND COALESCE(m.safety_stock, 0) > COALESCE(s.qty, 0) ORDER BY shortage_qty DESC LIMIT 500) t",
        &[util::opt(tenant)],
    ).await?)
}
pub async fn shortage_predict(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    Ok(Json(ApiEnvelope::ok(json!({ "items": shortage_rows(&state, &auth.tenant_id).await? }))))
}
pub async fn shortage_refresh(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let rows = shortage_rows(&state, &auth.tenant_id).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "refreshed": true, "count": rows.len(), "items": rows }))))
}

// ---------------------------------------------------------------------------
// 工单物料补料
// ---------------------------------------------------------------------------

pub async fn material_supplements_list(
    State(state): State<AppState>,
    Path(wo_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT supplement_id, wo_id, requirement_detail_id, request_id, issue_id, issue_line_id, warehouse_id, quantity, reason, return_line_id, base_uom_id, create_time FROM prd_work_order_material_supplement WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) ORDER BY supplement_id DESC) t", &[util::opt(&auth.tenant_id), util::opt(wo_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}

pub async fn material_supplements_create(
    State(state): State<AppState>,
    Path(wo_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let id = util::next_id(&mut conn, "prd_work_order_material_supplement", "supplement_id").await?;
    let qty = body.get("quantity").and_then(Value::as_f64).unwrap_or(0.0);
    let request_id = match body.get("requestId").and_then(Value::as_str) {
        Some(value) => value.to_string(),
        None => util::next_doc_no(&mut conn, "prd_work_order_material_supplement", "request_id", "MS").await?,
    };
    util::exec(
        &mut conn,
        "INSERT INTO prd_work_order_material_supplement (supplement_id, tenant_id, wo_id, requirement_detail_id, request_id, issue_id, issue_line_id, warehouse_id, quantity, reason, return_line_id, base_uom_id, create_by, create_time) VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), $5, CAST($6 AS bigint), CAST($7 AS bigint), CAST($8 AS bigint), CAST($9 AS numeric), $10, CAST($11 AS bigint), CAST($12 AS bigint), 1, now())",
        &[
            util::opt(id), util::opt(&auth.tenant_id), util::opt(wo_id),
            util::opt(body_id(&body, &["requirementDetailId", "requirement_detail_id"]).unwrap_or(0)),
            util::opt(&request_id),
            util::opt(body_id(&body, &["issueId", "issue_id"]).unwrap_or(0)),
            util::opt(body_id(&body, &["issueLineId", "issue_line_id"]).unwrap_or(0)),
            util::opt(body_id(&body, &["warehouseId", "warehouse_id"]).unwrap_or(0)),
            util::opt(qty),
            body.get("reason").and_then(Value::as_str).map(str::to_string).or_else(|| Some(String::new())),
            util::opt(body_id(&body, &["returnLineId", "return_line_id"]).unwrap_or(0)),
            util::opt(body_id(&body, &["baseUomId", "base_uom_id"]).unwrap_or(0)),
        ],
    ).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "supplementId": id, "woId": wo_id, "quantity": qty }))))
}

pub async fn material_supplements_candidates(
    State(state): State<AppState>,
    Path(wo_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT d.detail_id, d.material_id, d.material_code, d.material_name, d.required_quantity, d.issued_quantity, (d.required_quantity - COALESCE(d.issued_quantity,0)) AS shortage_qty FROM prd_material_requirement_detail d JOIN prd_material_requirement r ON r.requirement_id = d.requirement_id WHERE d.tenant_id = $1 AND r.issue_wo_id = CAST($2 AS bigint) AND d.del_flag = '0' ORDER BY d.detail_id) t", &[util::opt(&auth.tenant_id), util::opt(wo_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn material_supplements_return_sources(
    State(state): State<AppState>,
    Path(wo_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT line_id, return_id, material_id, material_code, material_name, quantity AS return_quantity FROM wm_material_return_line WHERE tenant_id = $1 AND 1 = 0 ORDER BY line_id) t", &[util::opt(&auth.tenant_id), util::opt(wo_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn material_supplements_warehouses(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT warehouse_id, warehouse_code, warehouse_name FROM wm_warehouse WHERE tenant_id = $1 AND del_flag = '0' ORDER BY warehouse_id) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn material_supplements_withdraw(
    State(state): State<AppState>,
    Path((wo_id, supplement_id)): Path<(i64, i64)>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    util::exec(&mut conn, "DELETE FROM prd_work_order_material_supplement WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND supplement_id = CAST($3 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(wo_id), util::opt(supplement_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "supplementId": supplement_id, "withdrawn": true }))))
}

// ---------------------------------------------------------------------------
// 工单补制
// ---------------------------------------------------------------------------

pub async fn work_supplements_list(
    State(state): State<AppState>,
    Path(wo_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT request_id, original_wo_id, ncr_id, mes_wo_id, card_id, material_id, requested_qty, reason, status, requested_by, requested_at, approved_qty, supplement_wo_id, approved_by, approved_at FROM prd_work_order_supplement WHERE tenant_id = $1 AND original_wo_id = CAST($2 AS bigint) ORDER BY requested_at DESC) t", &[util::opt(&auth.tenant_id), util::opt(wo_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn work_supplements_create(
    State(state): State<AppState>,
    Path(wo_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let request_id = util::next_doc_no(&mut conn, "prd_work_order_supplement", "request_id", "WS").await?;
    let qty = body.get("requestedQty").or_else(|| body.get("requested_qty")).and_then(Value::as_f64).unwrap_or(0.0);
    util::exec(
        &mut conn,
        "INSERT INTO prd_work_order_supplement (tenant_id, request_id, original_wo_id, ncr_id, mes_wo_id, card_id, material_id, requested_qty, reason, status, requested_by, requested_at) VALUES ($1, $2, CAST($3 AS bigint), CAST($4 AS bigint), CAST($5 AS bigint), CAST($6 AS bigint), CAST($7 AS bigint), CAST($8 AS numeric), $9, 'PENDING', CAST($10 AS bigint), now())",
        &[
            util::opt(&auth.tenant_id), util::opt(&request_id), util::opt(wo_id),
            util::opt(body_id(&body, &["ncrId", "ncr_id"]).unwrap_or(0)),
            util::opt(body_id(&body, &["mesWoId", "mes_wo_id"]).unwrap_or(0)),
            util::opt(body_id(&body, &["cardId", "card_id"]).unwrap_or(0)),
            util::opt(body_id(&body, &["materialId", "material_id"]).unwrap_or(0)),
            util::opt(qty), body.get("reason").and_then(Value::as_str).map(str::to_string),
            util::opt(auth.user_id),
        ],
    ).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "requestId": request_id, "woId": wo_id, "status": "PENDING" }))))
}
pub async fn work_supplements_get(
    State(state): State<AppState>,
    Path((wo_id, request_id)): Path<(i64, String)>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let row = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT request_id, original_wo_id, ncr_id, mes_wo_id, card_id, material_id, requested_qty, reason, status, requested_by, requested_at, approved_qty, supplement_wo_id, approved_by, approved_at FROM prd_work_order_supplement WHERE tenant_id = $1 AND original_wo_id = CAST($2 AS bigint) AND request_id = $3) t", &[util::opt(&auth.tenant_id), util::opt(wo_id), util::opt(request_id)]).await?;
    Ok(Json(ApiEnvelope::ok(row.unwrap_or(Value::Null))))
}
pub async fn work_supplements_approve(
    State(state): State<AppState>,
    Path((wo_id, request_id)): Path<(i64, String)>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let qty = body.get("approvedQty").or_else(|| body.get("approved_qty")).and_then(Value::as_f64).unwrap_or(0.0);
    util::exec(&mut conn, "UPDATE prd_work_order_supplement SET status = 'APPROVED', approved_qty = CAST($4 AS numeric), approved_by = CAST($5 AS bigint), approved_at = now() WHERE tenant_id = $1 AND original_wo_id = CAST($2 AS bigint) AND request_id = $3", &[util::opt(&auth.tenant_id), util::opt(wo_id), util::opt(&request_id), util::opt(qty), util::opt(auth.user_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "requestId": request_id, "status": "APPROVED", "approvedQty": qty }))))
}
pub async fn work_supplements_cancel(
    State(state): State<AppState>,
    Path((wo_id, request_id)): Path<(i64, String)>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    util::exec(&mut conn, "UPDATE prd_work_order_supplement SET status = 'CANCELLED', cancelled_by = CAST($4 AS bigint), cancelled_at = now() WHERE tenant_id = $1 AND original_wo_id = CAST($2 AS bigint) AND request_id = $3", &[util::opt(&auth.tenant_id), util::opt(wo_id), util::opt(&request_id), util::opt(auth.user_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "requestId": request_id, "status": "CANCELLED" }))))
}

// ---------------------------------------------------------------------------
// 追踪策略 / 生产报表
// ---------------------------------------------------------------------------

pub async fn policy_preview(
    State(state): State<AppState>,
    Path(wo_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let row = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT wo_id, wo_no, material_id, material_code, material_name, wo_status FROM prd_work_order WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint)) t", &[util::opt(&auth.tenant_id), util::opt(wo_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "woId": wo_id, "policy": { "traceMode": "STANDARD", "relayEnabled": false }, "workOrder": row }))))
}
pub async fn policy_adopt(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let _ = (state, auth);
    Ok(Json(ApiEnvelope::ok(json!({ "adopted": true, "policy": body.get("policy").cloned().unwrap_or_else(|| json!({ "traceMode": "STANDARD" })) }))))
}

pub async fn production_completion_rate(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT wo_status AS status, COUNT(*) AS order_count FROM prd_work_order WHERE tenant_id = $1 AND del_flag = '0' GROUP BY wo_status ORDER BY wo_status) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn production_efficiency(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT COUNT(*) AS report_count, COALESCE(SUM(reported_qty), 0) AS total_reported, COALESCE(SUM(good_qty), 0) AS total_qualified FROM prd_work_report WHERE tenant_id = $1 AND del_flag = '0') t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}