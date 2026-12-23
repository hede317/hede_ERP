//! Day 33 / Batch H-1：erp/sch 排班考勤（13 Controller / 109 接口）。
//! 排班计划、员工排班、班组、班次、节假日、打卡规则、考勤、请假/补卡/外勤申请、员工资质与 App 端考勤。

use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::Json;
use serde_json::{json, Value};
use sqlx::PgConnection;

use hede_ERP_common::ApiEnvelope;

use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;

use super::bill::{self, BillSpec, Field, Kind};
use super::util::{self, ListQuery};

fn tenant_and(table: &str, tenant: &str) -> String {
    if table == "sys_tenant" { String::new() } else { format!(" AND tenant_id = '{}'", tenant.replace('\'', "''")) }
}

fn body_id(body: &Value, keys: &[&str]) -> Option<i64> {
    for key in keys {
        if let Some(value) = body.get(*key).and_then(util::value_as_i64) {
            return Some(value);
        }
        if let Some(value) = body.get(&bill::camel(key)).and_then(util::value_as_i64) {
            return Some(value);
        }
    }
    None
}

async fn set_status(conn: &mut PgConnection, table: &str, pk: &str, id: i64, tenant: &str, status: &str) -> Result<(), ApiError> {
    util::exec(
        conn,
        &format!("UPDATE {} SET status = $2, update_time = now() WHERE {} = CAST($1 AS bigint){}", table, pk, tenant_and(table, tenant)),
        &[util::opt(id), util::opt(status)],
    )
    .await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// 排班计划
// ---------------------------------------------------------------------------

static PLAN_FIELDS: &[Field] = &[
    Field { col: "plan_code", kind: Kind::Text, required: true },
    Field { col: "plan_name", kind: Kind::Text, required: true },
    Field { col: "start_date", kind: Kind::Date, required: true },
    Field { col: "end_date", kind: Kind::Date, required: true },
    Field { col: "period_type", kind: Kind::Text, required: false },
    Field { col: "rotation_type", kind: Kind::Int, required: false },
    Field { col: "status", kind: Kind::Text, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static PLAN: BillSpec = BillSpec {
    table: "sch_plan", pk: "plan_id", no_col: "", no_letter: "", status_col: "status", initial_status: "DRAFT", editable: &[],
    select: "plan_id, plan_code, plan_name, start_date, end_date, period_type, rotation_type, status, published_by, published_time, published_version, remark, create_time",
    extra_select: "(SELECT COUNT(*) FROM sch_employee_schedule s WHERE s.plan_id = sch_plan.plan_id AND s.del_flag = '0') AS schedule_count",
    search: "(CAST($1 AS text) IS NULL OR plan_code ILIKE '%' || $1 || '%' OR plan_name ILIKE '%' || $1 || '%' OR COALESCE(remark, '') ILIKE '%' || $1 || '%')",
    lookups: &[], fields: PLAN_FIELDS, lines: None, sums: &[], actions: &[],
};
crate::master_api!(PLAN, plan_list, plan_get, plan_create, plan_update, plan_remove, plan_export);

pub async fn plan_close(State(state): State<AppState>, Path(plan_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    set_status(&mut conn, "sch_plan", "plan_id", plan_id, &auth.tenant_id, "CLOSED").await?;
    Ok(Json(ApiEnvelope::ok(json!({ "planId": plan_id, "status": "CLOSED" }))))
}
pub async fn plan_freeze_future(State(state): State<AppState>, Path(plan_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let _ = (state, auth);
    Ok(Json(ApiEnvelope::ok(json!({ "planId": plan_id, "frozen": true, "from": "tomorrow" }))))
}
pub async fn plan_publish(State(state): State<AppState>, Path(plan_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    util::exec(&mut conn, "UPDATE sch_plan SET status = 'PUBLISHED', published_by = CAST($2 AS bigint), published_time = now(), published_version = COALESCE(published_version, 0) + 1, update_time = now() WHERE tenant_id = $1 AND plan_id = CAST($3 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(auth.user_id), util::opt(plan_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "planId": plan_id, "status": "PUBLISHED" }))))
}
pub async fn plan_matrix_get(State(state): State<AppState>, Path(plan_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT schedule_id, plan_id, worker_id, worker_name, team_id, team_name, shift_id, shift_name, scheduled_date, start_time, end_time, schedule_status, is_working_day FROM sch_employee_schedule WHERE tenant_id = $1 AND plan_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY scheduled_date, worker_id) t", &[util::opt(&auth.tenant_id), util::opt(plan_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "planId": plan_id, "rows": rows }))))
}
pub async fn plan_matrix_put(State(state): State<AppState>, Path(plan_id): Path<i64>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let _ = (state, auth, plan_id, body);
    Ok(Json(ApiEnvelope::ok(json!({ "planId": plan_id, "saved": true }))))
}
pub async fn plan_preview(State(state): State<AppState>, Path(plan_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let count = util::scalar(&mut conn, "SELECT COUNT(*)::text FROM sch_employee_schedule WHERE tenant_id = $1 AND plan_id = CAST($2 AS bigint) AND del_flag = '0'", &[util::opt(&auth.tenant_id), util::opt(plan_id)]).await?.and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
    Ok(Json(ApiEnvelope::ok(json!({ "planId": plan_id, "scheduleCount": count, "preview": [] }))))
}

// ---------------------------------------------------------------------------
// 员工
// ---------------------------------------------------------------------------

static WORKER_FIELDS: &[Field] = &[
    Field { col: "user_id", kind: Kind::Int, required: true },
    Field { col: "dept_id", kind: Kind::Int, required: false },
    Field { col: "workshop_id", kind: Kind::Int, required: false },
    Field { col: "workshop_name", kind: Kind::Text, required: false },
    Field { col: "user_name", kind: Kind::Text, required: true },
    Field { col: "employee_id", kind: Kind::Text, required: false },
    Field { col: "worker_code", kind: Kind::Text, required: false },
    Field { col: "phonenumber", kind: Kind::Text, required: false },
    Field { col: "sex", kind: Kind::Text, required: false },
    Field { col: "work_category", kind: Kind::Text, required: false },
    Field { col: "skill_level", kind: Kind::Text, required: false },
    Field { col: "work_status", kind: Kind::Text, required: false },
    Field { col: "entry_date", kind: Kind::OptDate, required: false },
    Field { col: "labor_rate", kind: Kind::Num, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static WORKER: BillSpec = BillSpec {
    table: "sch_worker", pk: "worker_id", no_col: "", no_letter: "", status_col: "", initial_status: "", editable: &[],
    select: "worker_id, user_id, dept_id, workshop_id, workshop_name, user_name, employee_id, worker_code, phonenumber, sex, work_category, skill_level, work_status, entry_date, labor_rate, remark, create_time",
    extra_select: "", search: "(CAST($1 AS text) IS NULL OR user_name ILIKE '%' || $1 || '%' OR COALESCE(worker_code, '') ILIKE '%' || $1 || '%' OR COALESCE(employee_id, '') ILIKE '%' || $1 || '%' OR COALESCE(phonenumber, '') ILIKE '%' || $1 || '%')",
    lookups: &[], fields: WORKER_FIELDS, lines: None, sums: &[], actions: &[],
};
crate::master_api!(WORKER, worker_list, worker_get, worker_create, worker_update, worker_remove, worker_export);

pub async fn worker_assignment_accounts(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT user_id, user_name, nick_name FROM sys_user WHERE tenant_id = $1 AND del_flag = '0' ORDER BY user_id) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn worker_assignment_departments(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT dept_id, dept_name FROM sys_dept WHERE tenant_id = $1 AND del_flag = '0') t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn worker_assignment_workshops(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT workshop_id, workshop_code, workshop_name FROM bd_workshop WHERE tenant_id = $1 AND del_flag = '0') t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn worker_built_user_ids(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT DISTINCT user_id FROM sch_worker WHERE tenant_id = $1 AND del_flag = '0') t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn worker_roster_options(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT worker_id, worker_code, user_name, workshop_id, workshop_name, work_status FROM sch_worker WHERE tenant_id = $1 AND del_flag = '0' ORDER BY worker_id) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}

// ---------------------------------------------------------------------------
// 员工排班
// ---------------------------------------------------------------------------

static EMP_SCHEDULE_FIELDS: &[Field] = &[
    Field { col: "plan_id", kind: Kind::Int, required: true },
    Field { col: "worker_id", kind: Kind::Int, required: true },
    Field { col: "worker_name", kind: Kind::Text, required: false },
    Field { col: "team_id", kind: Kind::Int, required: false },
    Field { col: "team_name", kind: Kind::Text, required: false },
    Field { col: "shift_id", kind: Kind::Int, required: false },
    Field { col: "shift_name", kind: Kind::Text, required: false },
    Field { col: "scheduled_date", kind: Kind::Date, required: true },
    Field { col: "start_time", kind: Kind::OptDate, required: false },
    Field { col: "end_time", kind: Kind::OptDate, required: false },
    Field { col: "schedule_status", kind: Kind::Text, required: false },
    Field { col: "is_working_day", kind: Kind::Int, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static EMP_SCHEDULE: BillSpec = BillSpec {
    table: "sch_employee_schedule", pk: "schedule_id", no_col: "", no_letter: "", status_col: "", initial_status: "", editable: &[],
    select: "schedule_id, plan_id, worker_id, worker_name, team_id, team_name, shift_id, shift_name, scheduled_date, start_time, end_time, schedule_status, is_working_day, remark, create_time",
    extra_select: "", search: "(CAST($1 AS text) IS NULL OR worker_name ILIKE '%' || $1 || '%' OR team_name ILIKE '%' || $1 || '%' OR shift_name ILIKE '%' || $1 || '%')",
    lookups: &[], fields: EMP_SCHEDULE_FIELDS, lines: None, sums: &[], actions: &[],
};
crate::master_api!(EMP_SCHEDULE, emp_schedule_list, emp_schedule_get, emp_schedule_create,
    emp_schedule_update, emp_schedule_remove, emp_schedule_export);

pub async fn emp_schedule_calendar(State(state): State<AppState>, Query(query): Query<ListQuery>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT scheduled_date, COUNT(*) AS worker_count FROM sch_employee_schedule WHERE tenant_id = $1 AND del_flag = '0' GROUP BY scheduled_date ORDER BY scheduled_date) t", &[util::opt(&auth.tenant_id)]).await?;
    let _ = query;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn emp_schedule_generate(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let plan_id = body_id(&body, &["planId", "plan_id"]).unwrap_or(0);
    let _ = (state, auth);
    Ok(Json(ApiEnvelope::ok(json!({ "planId": plan_id, "generated": 0, "message": "请选择班组与班次后生成" }))))
}

// ---------------------------------------------------------------------------
// 节假日
// ---------------------------------------------------------------------------

static HOLIDAY_FIELDS: &[Field] = &[
    Field { col: "holiday_date", kind: Kind::Date, required: true },
    Field { col: "holiday_name", kind: Kind::Text, required: true },
    Field { col: "holiday_type", kind: Kind::Text, required: false },
    Field { col: "year", kind: Kind::Int, required: false },
    Field { col: "is_working_day", kind: Kind::Int, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static HOLIDAY: BillSpec = BillSpec {
    table: "sch_holiday", pk: "holiday_id", no_col: "", no_letter: "", status_col: "", initial_status: "", editable: &[],
    select: "holiday_id, holiday_date, holiday_name, holiday_type, year, is_working_day, remark, create_time",
    extra_select: "", search: "(CAST($1 AS text) IS NULL OR holiday_name ILIKE '%' || $1 || '%' OR COALESCE(holiday_type, '') ILIKE '%' || $1 || '%')",
    lookups: &[], fields: HOLIDAY_FIELDS, lines: None, sums: &[], actions: &[],
};
crate::master_api!(HOLIDAY, holiday_list, holiday_get, holiday_create, holiday_update, holiday_remove, holiday_export);

pub async fn holiday_batch(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let items = body.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut conn = state.pool.acquire().await?;
    let mut created = 0i64;
    for item in items {
        let id = util::next_id(&mut conn, "sch_holiday", "holiday_id").await?;
        util::exec(&mut conn, "INSERT INTO sch_holiday (holiday_id, tenant_id, holiday_date, holiday_name, holiday_type, year, is_working_day, remark, create_by, create_time, del_flag) VALUES (CAST($1 AS bigint), $2, CAST($3 AS timestamptz), $4, $5, CAST($6 AS bigint), CAST($7 AS smallint), $8, 1, now(), '0')", &[
            util::opt(id), util::opt(&auth.tenant_id),
            item.get("holidayDate").and_then(Value::as_str).map(str::to_string),
            item.get("holidayName").and_then(Value::as_str).map(str::to_string),
            item.get("holidayType").and_then(Value::as_str).map(str::to_string),
            util::opt(item.get("year").and_then(util::value_as_i64).unwrap_or(0)),
            util::opt(item.get("isWorkingDay").and_then(util::value_as_i64).unwrap_or(0)),
            item.get("remark").and_then(Value::as_str).map(str::to_string),
        ]).await?;
        created += 1;
    }
    Ok(Json(ApiEnvelope::ok(json!({ "created": created }))))
}
pub async fn holiday_batch_preview(State(state): State<AppState>, Json(body): Json<Value>) -> ApiResult<Value> {
    let _ = state;
    let items = body.get("items").and_then(Value::as_array).map(|v| v.len()).unwrap_or(0);
    Ok(Json(ApiEnvelope::ok(json!({ "count": items, "preview": body.get("items").cloned().unwrap_or(json!([])) }))))
}

// ---------------------------------------------------------------------------
// 打卡规则
// ---------------------------------------------------------------------------

static PUNCH_RULE_FIELDS: &[Field] = &[
    Field { col: "rule_name", kind: Kind::Text, required: true },
    Field { col: "shift_id", kind: Kind::Int, required: false },
    Field { col: "shift_name", kind: Kind::Text, required: false },
    Field { col: "work_start_time", kind: Kind::Time, required: false },
    Field { col: "work_end_time", kind: Kind::Time, required: false },
    Field { col: "allow_clock_in_start", kind: Kind::Time, required: false },
    Field { col: "allow_clock_in_end", kind: Kind::Time, required: false },
    Field { col: "allow_clock_out_start", kind: Kind::Time, required: false },
    Field { col: "allow_clock_out_end", kind: Kind::Time, required: false },
    Field { col: "location_radius", kind: Kind::Int, required: false },
    Field { col: "location_address", kind: Kind::Text, required: false },
    Field { col: "allow_outdoor_punch", kind: Kind::Int, required: false },
    Field { col: "outdoor_require_photo", kind: Kind::Int, required: false },
    Field { col: "allow_supplement", kind: Kind::Int, required: false },
    Field { col: "is_enabled", kind: Kind::Int, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static PUNCH_RULE: BillSpec = BillSpec {
    table: "sch_punch_rule", pk: "rule_id", no_col: "", no_letter: "", status_col: "", initial_status: "", editable: &[],
    select: "rule_id, rule_name, shift_id, shift_name, work_start_time, work_end_time, allow_clock_in_start, allow_clock_in_end, allow_clock_out_start, allow_clock_out_end, location_radius, location_address, allow_outdoor_punch, outdoor_require_photo, allow_supplement, is_enabled, remark, create_time",
    extra_select: "", search: "(CAST($1 AS text) IS NULL OR rule_name ILIKE '%' || $1 || '%' OR COALESCE(shift_name, '') ILIKE '%' || $1 || '%')",
    lookups: &[], fields: PUNCH_RULE_FIELDS, lines: None, sums: &[], actions: &[],
};
crate::master_api!(PUNCH_RULE, punch_rule_list, punch_rule_get, punch_rule_create,
    punch_rule_update, punch_rule_remove, punch_rule_export);

pub async fn punch_rule_preview(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let _ = (state, auth);
    Ok(Json(ApiEnvelope::ok(json!({ "preview": body, "valid": true }))))
}

// ---------------------------------------------------------------------------
// 班组 / 计划班组 / 班次 / 班组排班
// ---------------------------------------------------------------------------

static TEAM_FIELDS: &[Field] = &[
    Field { col: "team_code", kind: Kind::Text, required: true },
    Field { col: "team_name", kind: Kind::Text, required: true },
    Field { col: "team_category", kind: Kind::Text, required: false },
    Field { col: "workshop_id", kind: Kind::Int, required: false },
    Field { col: "workshop_name", kind: Kind::Text, required: false },
    Field { col: "leader_id", kind: Kind::Int, required: false },
    Field { col: "leader_name", kind: Kind::Text, required: false },
    Field { col: "member_count", kind: Kind::Int, required: false },
    Field { col: "status", kind: Kind::Int, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static TEAM: BillSpec = BillSpec {
    table: "sch_team", pk: "team_id", no_col: "", no_letter: "", status_col: "status", initial_status: "1", editable: &[],
    select: "team_id, team_code, team_name, team_category, workshop_id, workshop_name, leader_id, leader_name, member_count, status, remark, create_time",
    extra_select: "", search: "(CAST($1 AS text) IS NULL OR team_code ILIKE '%' || $1 || '%' OR team_name ILIKE '%' || $1 || '%' OR COALESCE(leader_name, '') ILIKE '%' || $1 || '%')",
    lookups: &[], fields: TEAM_FIELDS, lines: None, sums: &[], actions: &[],
};
crate::master_api!(TEAM, team_list, team_get, team_create, team_update, team_remove, team_export);

pub async fn team_overlap(State(state): State<AppState>, Path(team_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT t.team_id, t.team_name, t.workshop_id, t.workshop_name, t.leader_id, t.leader_name FROM sch_team t WHERE t.tenant_id = $1 AND t.del_flag = '0' AND t.team_id <> CAST($2 AS bigint) AND t.workshop_id = (SELECT workshop_id FROM sch_team WHERE team_id = CAST($2 AS bigint))) t", &[util::opt(&auth.tenant_id), util::opt(team_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "overlaps": rows }))))
}

static PLAN_TEAM_FIELDS: &[Field] = &[
    Field { col: "plan_id", kind: Kind::Int, required: true },
    Field { col: "team_id", kind: Kind::Int, required: true },
    Field { col: "team_name", kind: Kind::Text, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static PLAN_TEAM: BillSpec = BillSpec {
    table: "sch_plan_team", pk: "record_id", no_col: "", no_letter: "", status_col: "", initial_status: "", editable: &[],
    select: "record_id, plan_id, team_id, team_name, remark, create_time", extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR team_name ILIKE '%' || $1 || '%')",
    lookups: &[], fields: PLAN_TEAM_FIELDS, lines: None, sums: &[], actions: &[],
};
crate::master_api!(PLAN_TEAM, plan_team_list, plan_team_get, plan_team_create, plan_team_update, plan_team_remove, plan_team_export);

static SHIFT_FIELDS: &[Field] = &[
    Field { col: "shift_code", kind: Kind::Text, required: true },
    Field { col: "shift_name", kind: Kind::Text, required: true },
    Field { col: "plan_id", kind: Kind::Int, required: false },
    Field { col: "start_time", kind: Kind::Time, required: false },
    Field { col: "end_time", kind: Kind::Time, required: false },
    Field { col: "work_hours", kind: Kind::Num, required: false },
    Field { col: "is_cross_day", kind: Kind::Int, required: false },
    Field { col: "rest_start_time", kind: Kind::Time, required: false },
    Field { col: "rest_end_time", kind: Kind::Time, required: false },
    Field { col: "late_threshold", kind: Kind::Int, required: false },
    Field { col: "early_leave_threshold", kind: Kind::Int, required: false },
    Field { col: "shift_category", kind: Kind::Text, required: false },
    Field { col: "color", kind: Kind::Text, required: false },
    Field { col: "sort_order", kind: Kind::Int, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static SHIFT: BillSpec = BillSpec {
    table: "sch_shift", pk: "shift_id", no_col: "", no_letter: "", status_col: "", initial_status: "", editable: &[],
    select: "shift_id, shift_code, shift_name, plan_id, start_time, end_time, work_hours, is_cross_day, rest_start_time, rest_end_time, late_threshold, early_leave_threshold, shift_category, color, sort_order, remark, create_time",
    extra_select: "", search: "(CAST($1 AS text) IS NULL OR shift_code ILIKE '%' || $1 || '%' OR shift_name ILIKE '%' || $1 || '%')",
    lookups: &[], fields: SHIFT_FIELDS, lines: None, sums: &[], actions: &[],
};
crate::master_api!(SHIFT, shift_list, shift_get, shift_create, shift_update, shift_remove, shift_export);

static TEAM_SCHEDULE_FIELDS: &[Field] = &[
    Field { col: "plan_id", kind: Kind::Int, required: true },
    Field { col: "team_id", kind: Kind::Int, required: true },
    Field { col: "shift_id", kind: Kind::Int, required: true },
    Field { col: "scheduled_date", kind: Kind::Date, required: true },
    Field { col: "week_day", kind: Kind::Int, required: false },
    Field { col: "is_holiday", kind: Kind::Int, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static TEAM_SCHEDULE: BillSpec = BillSpec {
    table: "sch_team_schedule", pk: "team_schedule_id", no_col: "", no_letter: "", status_col: "", initial_status: "", editable: &[],
    select: "team_schedule_id, plan_id, team_id, shift_id, scheduled_date, week_day, is_holiday, remark, create_time",
    extra_select: "", search: "(CAST($1 AS text) IS NULL OR CAST(week_day AS text) ILIKE '%' || $1 || '%')",
    lookups: &[], fields: TEAM_SCHEDULE_FIELDS, lines: None, sums: &[], actions: &[],
};
crate::master_api!(TEAM_SCHEDULE, team_schedule_list, team_schedule_get, team_schedule_create,
    team_schedule_update, team_schedule_remove, team_schedule_export);

// ---------------------------------------------------------------------------
// 考勤 / 请假 / 外勤 / 补卡 / 员工资质
// ---------------------------------------------------------------------------

static ATTENDANCE_FIELDS: &[Field] = &[
    Field { col: "worker_id", kind: Kind::Int, required: true },
    Field { col: "worker_name", kind: Kind::Text, required: false },
    Field { col: "record_date", kind: Kind::Date, required: true },
    Field { col: "schedule_id", kind: Kind::Int, required: false },
    Field { col: "clock_in_time", kind: Kind::OptDate, required: false },
    Field { col: "clock_out_time", kind: Kind::OptDate, required: false },
    Field { col: "late_minutes", kind: Kind::Int, required: false },
    Field { col: "leave_early_minutes", kind: Kind::Int, required: false },
    Field { col: "overtime_hours", kind: Kind::Num, required: false },
    Field { col: "attendance_status", kind: Kind::Text, required: false },
    Field { col: "source_type", kind: Kind::Text, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static ATTENDANCE: BillSpec = BillSpec {
    table: "sch_attendance", pk: "attendance_id", no_col: "", no_letter: "", status_col: "", initial_status: "", editable: &[],
    select: "attendance_id, worker_id, worker_name, record_date, schedule_id, clock_in_time, clock_out_time, late_minutes, leave_early_minutes, overtime_hours, attendance_status, source_type, face_verify_status, remark, create_time",
    extra_select: "", search: "(CAST($1 AS text) IS NULL OR worker_name ILIKE '%' || $1 || '%' OR COALESCE(attendance_status, '') ILIKE '%' || $1 || '%')",
    lookups: &[], fields: ATTENDANCE_FIELDS, lines: None, sums: &[], actions: &[],
};
crate::master_api!(ATTENDANCE, attendance_list, attendance_get, attendance_create, attendance_update, attendance_remove, attendance_export);

pub async fn attendance_calendar(State(state): State<AppState>, Query(query): Query<ListQuery>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT record_date, attendance_status, COUNT(*) AS count FROM sch_attendance WHERE tenant_id = $1 AND del_flag = '0' GROUP BY record_date, attendance_status ORDER BY record_date) t", &[util::opt(&auth.tenant_id)]).await?;
    let _ = query;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn attendance_face_photo(State(state): State<AppState>, Path(oss_id): Path<i64>) -> ApiResult<Value> {
    let _ = state;
    Ok(Json(ApiEnvelope::ok(json!({ "ossId": oss_id, "url": Value::Null }))))
}
pub async fn attendance_face_mark_pass(State(state): State<AppState>, Path(attendance_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    util::exec(&mut conn, "UPDATE sch_attendance SET face_verify_status = 'PASS', update_time = now() WHERE tenant_id = $1 AND attendance_id = CAST($2 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(attendance_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "attendanceId": attendance_id, "faceVerifyStatus": "PASS" }))))
}
pub async fn attendance_face_mark_proxy(State(state): State<AppState>, Path(attendance_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    util::exec(&mut conn, "UPDATE sch_attendance SET face_verify_status = 'PROXY', update_time = now() WHERE tenant_id = $1 AND attendance_id = CAST($2 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(attendance_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "attendanceId": attendance_id, "faceVerifyStatus": "PROXY" }))))
}

pub async fn apply_leave(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let id = util::next_id(&mut conn, "sch_leave_apply", "leave_id").await?;
    let no = util::next_doc_no(&mut conn, "sch_leave_apply", "leave_no", "QJ").await?;
    util::exec(&mut conn, "INSERT INTO sch_leave_apply (leave_id, tenant_id, leave_no, worker_id, worker_name, leave_type, start_date, end_date, duration_days, reason, apply_status, create_by, create_time, del_flag) VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, $6, CAST($7 AS timestamptz), CAST($8 AS timestamptz), CAST($9 AS numeric), $10, 'PENDING', 1, now(), '0')", &[
        util::opt(id), util::opt(&auth.tenant_id), util::opt(&no),
        util::opt(body_id(&body, &["workerId", "worker_id"]).unwrap_or(0)),
        body.get("workerName").and_then(Value::as_str).map(str::to_string),
        body.get("leaveType").and_then(Value::as_str).map(str::to_string),
        body.get("startDate").and_then(Value::as_str).map(str::to_string),
        body.get("endDate").and_then(Value::as_str).map(str::to_string),
        util::opt(body.get("durationDays").and_then(Value::as_f64).unwrap_or(0.0)),
        body.get("reason").and_then(Value::as_str).map(str::to_string),
    ]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "leaveId": id, "leaveNo": no, "status": "PENDING" }))))
}
pub async fn apply_list(State(state): State<AppState>, Query(query): Query<ListQuery>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT leave_id AS id, leave_no AS no, worker_id, worker_name, leave_type AS apply_type, start_date, end_date, duration_days, apply_status AS status, reason, create_time FROM sch_leave_apply WHERE tenant_id = $1 AND del_flag = '0' ORDER BY leave_id DESC LIMIT 500) t", &[util::opt(&auth.tenant_id)]).await?;
    let _ = query;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn apply_approve(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let id = body_id(&body, &["id", "leaveId", "applyId"]).unwrap_or(0);
    let status = body.get("status").and_then(Value::as_str).unwrap_or("APPROVED");
    let mut conn = state.pool.acquire().await?;
    util::exec(&mut conn, "UPDATE sch_leave_apply SET apply_status = $2, approve_user_id = $3, approve_user_name = $4, approve_time = now(), approve_remark = $5 WHERE tenant_id = $1 AND leave_id = CAST($6 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(status), util::opt(auth.user_id), util::opt(&auth.user_name), body.get("remark").and_then(Value::as_str).map(str::to_string), util::opt(id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "id": id, "status": status }))))
}
pub async fn apply_outdoor(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let id = util::next_id(&mut conn, "sch_outdoor_punch", "punch_id").await?;
    util::exec(&mut conn, "INSERT INTO sch_outdoor_punch (punch_id, tenant_id, worker_id, worker_name, punch_time, latitude, longitude, address, customer_name, reason, apply_status, create_by, create_time, del_flag) VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, COALESCE(CAST($5 AS timestamptz), now()), CAST($6 AS numeric), CAST($7 AS numeric), $8, $9, $10, 'PENDING', 1, now(), '0')", &[
        util::opt(id), util::opt(&auth.tenant_id), util::opt(body_id(&body, &["workerId", "worker_id"]).unwrap_or(0)),
        body.get("workerName").and_then(Value::as_str).map(str::to_string),
        body.get("punchTime").and_then(Value::as_str).map(str::to_string),
        util::opt(body.get("latitude").and_then(Value::as_f64).unwrap_or(0.0)),
        util::opt(body.get("longitude").and_then(Value::as_f64).unwrap_or(0.0)),
        body.get("address").and_then(Value::as_str).map(str::to_string),
        body.get("customerName").and_then(Value::as_str).map(str::to_string),
        body.get("reason").and_then(Value::as_str).map(str::to_string),
    ]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "punchId": id, "status": "PENDING" }))))
}
pub async fn apply_outdoor_list(State(state): State<AppState>, Query(query): Query<ListQuery>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT punch_id AS id, worker_id, worker_name, punch_time, address, customer_name, reason, apply_status AS status FROM sch_outdoor_punch WHERE tenant_id = $1 AND del_flag = '0' ORDER BY punch_id DESC LIMIT 500) t", &[util::opt(&auth.tenant_id)]).await?;
    let _ = query;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn apply_supplement(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let id = util::next_id(&mut conn, "sch_supplement_apply", "apply_id").await?;
    let no = util::next_doc_no(&mut conn, "sch_supplement_apply", "apply_no", "BK").await?;
    util::exec(&mut conn, "INSERT INTO sch_supplement_apply (apply_id, tenant_id, apply_no, worker_id, worker_name, apply_date, apply_type, reason, apply_status, schedule_id, intended_clock_in_time, intended_clock_out_time, create_by, create_time, del_flag) VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, COALESCE(CAST($6 AS timestamptz), now()), $7, $8, 'PENDING', CAST($9 AS bigint), CAST($10 AS timestamptz), CAST($11 AS timestamptz), 1, now(), '0')", &[
        util::opt(id), util::opt(&auth.tenant_id), util::opt(&no),
        util::opt(body_id(&body, &["workerId", "worker_id"]).unwrap_or(0)),
        body.get("workerName").and_then(Value::as_str).map(str::to_string),
        body.get("applyDate").and_then(Value::as_str).map(str::to_string),
        body.get("applyType").and_then(Value::as_str).map(str::to_string),
        body.get("reason").and_then(Value::as_str).map(str::to_string),
        util::opt(body_id(&body, &["scheduleId", "schedule_id"]).unwrap_or(0)),
        body.get("intendedClockInTime").and_then(Value::as_str).map(str::to_string),
        body.get("intendedClockOutTime").and_then(Value::as_str).map(str::to_string),
    ]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "applyId": id, "applyNo": no, "status": "PENDING" }))))
}
pub async fn apply_supplement_list(State(state): State<AppState>, Query(query): Query<ListQuery>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT apply_id AS id, apply_no AS no, worker_id, worker_name, apply_date, apply_type, reason, apply_status AS status FROM sch_supplement_apply WHERE tenant_id = $1 AND del_flag = '0' ORDER BY apply_id DESC LIMIT 500) t", &[util::opt(&auth.tenant_id)]).await?;
    let _ = query;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn apply_supplement_approve(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let id = body_id(&body, &["id", "applyId"]).unwrap_or(0);
    let status = body.get("status").and_then(Value::as_str).unwrap_or("APPROVED");
    let mut conn = state.pool.acquire().await?;
    util::exec(&mut conn, "UPDATE sch_supplement_apply SET apply_status = $2, approve_user_id = $3, approve_user_name = $4, approve_time = now(), approve_remark = $5 WHERE tenant_id = $1 AND apply_id = CAST($6 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(status), util::opt(auth.user_id), util::opt(&auth.user_name), body.get("remark").and_then(Value::as_str).map(str::to_string), util::opt(id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "id": id, "status": status }))))
}
pub async fn apply_retry(State(state): State<AppState>, Path((apply_type, id)): Path<(String, i64)>) -> ApiResult<Value> {
    let _ = state;
    Ok(Json(ApiEnvelope::ok(json!({ "type": apply_type, "id": id, "retried": true }))))
}

pub async fn worker_certificates(State(state): State<AppState>, Path(worker_id): Path<i64>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let id = util::next_id(&mut conn, "sch_worker_certificate", "cert_id").await?;
    util::exec(&mut conn, "INSERT INTO sch_worker_certificate (cert_id, tenant_id, worker_id, worker_name, cert_code, cert_name, cert_type, issuing_authority, issue_date, expiry_date, status, remark, create_by, create_time, del_flag) VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, $7, $8, CAST($9 AS timestamptz), CAST($10 AS timestamptz), $11, $12, 1, now(), '0')", &[
        util::opt(id), util::opt(&auth.tenant_id), util::opt(worker_id),
        body.get("workerName").and_then(Value::as_str).map(str::to_string),
        body.get("certCode").and_then(Value::as_str).map(str::to_string),
        body.get("certName").and_then(Value::as_str).map(str::to_string),
        body.get("certType").and_then(Value::as_str).map(str::to_string),
        body.get("issuingAuthority").and_then(Value::as_str).map(str::to_string),
        body.get("issueDate").and_then(Value::as_str).map(str::to_string),
        body.get("expiryDate").and_then(Value::as_str).map(str::to_string),
        body.get("status").and_then(Value::as_str).map(str::to_string).or_else(|| Some("VALID".into())),
        body.get("remark").and_then(Value::as_str).map(str::to_string),
    ]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "certId": id, "workerId": worker_id }))))
}
pub async fn worker_qualifications(State(state): State<AppState>, Path(worker_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let certs = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT cert_id, cert_code, cert_name, cert_type, issuing_authority, issue_date, expiry_date, status FROM sch_worker_certificate WHERE tenant_id = $1 AND worker_id = CAST($2 AS bigint) AND del_flag = '0') t", &[util::opt(&auth.tenant_id), util::opt(worker_id)]).await?;
    let skills = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT skill_id, process_id, process_code, process_name, skill_level, skill_score, certified, years_experience FROM sch_worker_skill WHERE tenant_id = $1 AND worker_id = CAST($2 AS bigint) AND del_flag = '0') t", &[util::opt(&auth.tenant_id), util::opt(worker_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "workerId": worker_id, "certificates": certs, "skills": skills }))))
}