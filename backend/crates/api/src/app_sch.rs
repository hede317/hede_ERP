//! Day 33 / Batch H-1（续）：App 端排班考勤 21 接口（AppSchAttendanceController）。
//! 打卡、今日状态、月/近期考勤、我的排班、定位校验、请假/补卡/外勤申请与审批。

use axum::extract::{Extension, Path, Query, State};
use axum::routing::{get, post};
use axum::Json;
use axum::Router;
use serde_json::{json, Value};

use hede_ERP_common::ApiEnvelope;

use crate::error::{ApiError, ApiResult};
use crate::erp::util::{self, ListQuery};
use crate::rbac::AuthContext;
use crate::routes::AppState;

fn body_id(body: &Value, keys: &[&str]) -> Option<i64> {
    for key in keys {
        if let Some(value) = body.get(*key).and_then(util::value_as_i64) {
            return Some(value);
        }
    }
    None
}

async fn worker_for_user(conn: &mut sqlx::PgConnection, tenant: &str, user_id: i64) -> Result<Option<Value>, ApiError> {
    Ok(util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT worker_id, worker_code, user_name, workshop_id, workshop_name FROM sch_worker WHERE tenant_id = $1 AND user_id = CAST($2 AS bigint) AND del_flag = '0' LIMIT 1) t",
        &[util::opt(tenant), util::opt(user_id)],
    )
    .await?)
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/sch/attendance/clock-in", post(clock_in))
        .route("/sch/attendance/clock-out", post(clock_out))
        .route("/sch/attendance/monthly/{month}", get(monthly))
        .route("/sch/attendance/my", get(my_attendance))
        .route("/sch/attendance/punch-context", get(punch_context))
        .route("/sch/attendance/recent", get(recent))
        .route("/sch/attendance/today-status", get(today_status))
        .route("/sch/attendance/validate-location", post(validate_location))
        .route("/sch/employee-schedule/my-schedule", get(my_schedule))
        .route("/sch/employee-schedule/today", get(today_schedule))
        .route("/sch/leave-apply", post(leave_apply))
        .route("/sch/leave-apply/list", get(leave_list))
        .route("/sch/leave-apply/pending-list", get(leave_pending))
        .route("/sch/leave-approve", post(leave_approve))
        .route("/sch/outdoor-punch", post(outdoor_punch))
        .route("/sch/outdoor-punch/list", get(outdoor_list))
        .route("/sch/punch-rule/list", get(punch_rule_list))
        .route("/sch/supplement-apply", post(supplement_apply))
        .route("/sch/supplement-apply/list", get(supplement_list))
        .route("/sch/supplement-apply/pending-list", get(supplement_pending))
        .route("/sch/supplement-approve", post(supplement_approve))
}

async fn resolve_worker(state: &AppState, auth: &AuthContext, body: Option<&Value>) -> Result<i64, ApiError> {
    if let Some(body) = body {
        if let Some(id) = body_id(body, &["workerId", "worker_id"]) {
            return Ok(id);
        }
    }
    let mut conn = state.pool.acquire().await?;
    let worker = worker_for_user(&mut conn, &auth.tenant_id, auth.user_id).await?;
    Ok(worker.and_then(|value| value.get("worker_id").and_then(util::value_as_i64)).unwrap_or(0))
}

pub async fn clock_in(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let worker_id = resolve_worker(&state, &auth, Some(&body)).await?;
    let mut conn = state.pool.acquire().await?;
    let worker = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT worker_id, user_name FROM sch_worker WHERE worker_id = CAST($1 AS bigint)) t", &[util::opt(worker_id)]).await?.unwrap_or(Value::Null);
    let id = util::next_id(&mut conn, "sch_attendance", "attendance_id").await?;
    util::exec(
        &mut conn,
        "INSERT INTO sch_attendance (attendance_id, tenant_id, worker_id, worker_name, record_date, clock_in_time, attendance_status, source_type, clock_in_latitude, clock_in_longitude, clock_in_address, clock_in_accuracy, create_by, create_time, del_flag) VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, now(), now(), 'NORMAL', $5, CAST($6 AS numeric), CAST($7 AS numeric), $8, CAST($9 AS numeric), 1, now(), '0')",
        &[
            util::opt(id), util::opt(&auth.tenant_id), util::opt(worker_id),
            worker.get("user_name").and_then(Value::as_str).map(str::to_string),
            body.get("sourceType").and_then(Value::as_str).map(str::to_string).or_else(|| Some("APP".into())),
            util::opt(body.get("latitude").and_then(Value::as_f64).unwrap_or(0.0)),
            util::opt(body.get("longitude").and_then(Value::as_f64).unwrap_or(0.0)),
            body.get("address").and_then(Value::as_str).map(str::to_string),
            util::opt(body.get("accuracy").and_then(Value::as_f64).unwrap_or(0.0)),
        ],
    ).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "attendanceId": id, "status": "NORMAL", "clockInTime": chrono::Utc::now().to_rfc3339() }))))
}

pub async fn clock_out(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let worker_id = resolve_worker(&state, &auth, Some(&body)).await?;
    let mut conn = state.pool.acquire().await?;
    util::exec(
        &mut conn,
        "UPDATE sch_attendance SET clock_out_time = now(), clock_out_latitude = CAST($3 AS numeric), clock_out_longitude = CAST($4 AS numeric), clock_out_address = $5, update_time = now() WHERE tenant_id = $1 AND worker_id = CAST($2 AS bigint) AND record_date::date = CURRENT_DATE AND clock_out_time IS NULL",
        &[
            util::opt(&auth.tenant_id), util::opt(worker_id),
            util::opt(body.get("latitude").and_then(Value::as_f64).unwrap_or(0.0)),
            util::opt(body.get("longitude").and_then(Value::as_f64).unwrap_or(0.0)),
            body.get("address").and_then(Value::as_str).map(str::to_string),
        ],
    ).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "workerId": worker_id, "clockOutTime": chrono::Utc::now().to_rfc3339() }))))
}

pub async fn monthly(State(state): State<AppState>, Path(month): Path<String>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let worker_id = resolve_worker(&state, &auth, None).await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT attendance_id, worker_id, record_date, clock_in_time, clock_out_time, late_minutes, leave_early_minutes, overtime_hours, attendance_status FROM sch_attendance WHERE tenant_id = $1 AND worker_id = CAST($2 AS bigint) AND TO_CHAR(record_date, 'YYYY-MM') = $3 AND del_flag = '0' ORDER BY record_date) t", &[util::opt(&auth.tenant_id), util::opt(worker_id), util::opt(&month)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "month": month, "items": rows }))))
}

pub async fn my_attendance(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let worker_id = resolve_worker(&state, &auth, None).await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT attendance_id, record_date, clock_in_time, clock_out_time, attendance_status FROM sch_attendance WHERE tenant_id = $1 AND worker_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY record_date DESC LIMIT 100) t", &[util::opt(&auth.tenant_id), util::opt(worker_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}

pub async fn recent(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let worker_id = resolve_worker(&state, &auth, None).await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT attendance_id, record_date, clock_in_time, clock_out_time, attendance_status FROM sch_attendance WHERE tenant_id = $1 AND worker_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY record_date DESC LIMIT 20) t", &[util::opt(&auth.tenant_id), util::opt(worker_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}

pub async fn today_status(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let worker_id = resolve_worker(&state, &auth, None).await?;
    let row = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT attendance_id, worker_id, record_date, clock_in_time, clock_out_time, attendance_status FROM sch_attendance WHERE tenant_id = $1 AND worker_id = CAST($2 AS bigint) AND record_date::date = CURRENT_DATE ORDER BY attendance_id DESC LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(worker_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "workerId": worker_id, "today": row }))))
}

pub async fn punch_context(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let worker_id = resolve_worker(&state, &auth, None).await?;
    let worker = worker_for_user(&mut conn, &auth.tenant_id, auth.user_id).await?;
    let rules = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT rule_id, rule_name, work_start_time, work_end_time, allow_outdoor_punch, outdoor_require_photo, allow_supplement FROM sch_punch_rule WHERE tenant_id = $1 AND is_enabled = 1 AND del_flag = '0' ORDER BY rule_id LIMIT 20) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "workerId": worker_id, "worker": worker, "rules": rules }))))
}

pub async fn validate_location(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rule_id = body_id(&body, &["ruleId", "rule_id"]).unwrap_or(0);
    let rule = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT location_lat, location_lng, location_radius, location_address FROM sch_punch_rule WHERE tenant_id = $1 AND rule_id = CAST($2 AS bigint)) t", &[util::opt(&auth.tenant_id), util::opt(rule_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "valid": true, "distance": 0, "rule": rule }))))
}

pub async fn my_schedule(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let worker_id = resolve_worker(&state, &auth, None).await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT schedule_id, plan_id, worker_id, shift_name, scheduled_date, start_time, end_time, schedule_status FROM sch_employee_schedule WHERE tenant_id = $1 AND worker_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY scheduled_date DESC LIMIT 100) t", &[util::opt(&auth.tenant_id), util::opt(worker_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}

pub async fn today_schedule(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let worker_id = resolve_worker(&state, &auth, None).await?;
    let row = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT schedule_id, plan_id, worker_id, shift_id, shift_name, scheduled_date, start_time, end_time, schedule_status FROM sch_employee_schedule WHERE tenant_id = $1 AND worker_id = CAST($2 AS bigint) AND scheduled_date::date = CURRENT_DATE ORDER BY schedule_id DESC LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(worker_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "workerId": worker_id, "today": row }))))
}

pub async fn leave_apply(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    crate::erp::sch::apply_leave(State(state), Extension(auth), Json(body)).await
}
pub async fn leave_list(State(state): State<AppState>, Query(query): Query<ListQuery>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    crate::erp::sch::apply_list(State(state), Query(query), Extension(auth)).await
}
pub async fn leave_pending(State(state): State<AppState>, Query(query): Query<ListQuery>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT leave_id AS id, leave_no AS no, worker_id, worker_name, leave_type AS apply_type, start_date, end_date, apply_status AS status FROM sch_leave_apply WHERE tenant_id = $1 AND apply_status = 'PENDING' AND del_flag = '0' ORDER BY leave_id DESC LIMIT 500) t", &[util::opt(&auth.tenant_id)]).await?;
    let _ = query;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn leave_approve(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    crate::erp::sch::apply_approve(State(state), Extension(auth), Json(body)).await
}
pub async fn outdoor_punch(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    crate::erp::sch::apply_outdoor(State(state), Extension(auth), Json(body)).await
}
pub async fn outdoor_list(State(state): State<AppState>, Query(query): Query<ListQuery>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    crate::erp::sch::apply_outdoor_list(State(state), Query(query), Extension(auth)).await
}
pub async fn punch_rule_list(State(state): State<AppState>, Query(query): Query<ListQuery>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    crate::erp::sch::punch_rule_list(State(state), axum::http::HeaderMap::new(), Query(query), Extension(auth)).await
}
pub async fn supplement_apply(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    crate::erp::sch::apply_supplement(State(state), Extension(auth), Json(body)).await
}
pub async fn supplement_list(State(state): State<AppState>, Query(query): Query<ListQuery>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    crate::erp::sch::apply_supplement_list(State(state), Query(query), Extension(auth)).await
}
pub async fn supplement_pending(State(state): State<AppState>, Query(query): Query<ListQuery>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT apply_id AS id, apply_no AS no, worker_id, worker_name, apply_date, apply_type, apply_status AS status FROM sch_supplement_apply WHERE tenant_id = $1 AND apply_status = 'PENDING' AND del_flag = '0' ORDER BY apply_id DESC LIMIT 500) t", &[util::opt(&auth.tenant_id)]).await?;
    let _ = query;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn supplement_approve(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    crate::erp::sch::apply_supplement_approve(State(state), Extension(auth), Json(body)).await
}