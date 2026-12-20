//! Day 7 专用模块：
//! - 轻量审批工作流：流程定义（wf_flow_config CRUD）与审批任务（wf_my_business 列表/发起/通过/驳回/删除）
//! - 成本核算：库存移动加权成本汇总（wm_material_stock）+ 生产领料成本（wm_production_issue_line）
//! - 排程求解：solve_schedule 为排程计划贪心生成 prd_schedule_task（按工单顺序串行排入每日 8 小时）+ 任务查询

use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use hede_ERP_common::i18n::Locale;
use hede_ERP_common::ApiEnvelope;
use serde_json::{json, Value};
use sqlx::PgConnection;

use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;

use super::bill::camel;
use super::util::{self, ListQuery};

fn text_of(body: &Value, key: &str) -> Option<String> {
    let camel_key = camel(key);
    match body.get(&camel_key).or_else(|| body.get(key)) {
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        Some(Value::Number(number)) => Some(number.to_string()),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// 工作流：流程定义（wf_flow_config）
// ---------------------------------------------------------------------------

pub async fn flow_list(State(state): State<AppState>, headers: HeaderMap, Query(query): Query<ListQuery>) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let mut conn = state.pool.acquire().await?;
    const FILTER: &str = "(CAST($1 AS text) IS NULL OR model_id ILIKE '%' || $1 || '%' OR node_key ILIKE '%' || $1 || '%' OR node_name ILIKE '%' || $1 || '%' OR form_key ILIKE '%' || $1 || '%' OR app_type ILIKE '%' || $1 || '%')";
    let total = util::scalar(&mut conn, &format!("SELECT COUNT(*)::text FROM wf_flow_config WHERE {FILTER}"), &[kw.clone()])
        .await?.unwrap_or_else(|| "0".into()).parse::<i64>().unwrap_or(0);
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT id, model_id, node_key, node_name, form_key, app_type, create_time \
         FROM wf_flow_config WHERE {FILTER} ORDER BY id DESC LIMIT CAST($2 AS bigint) OFFSET CAST($3 AS bigint)) t"
    );
    let items = util::rows(&mut conn, &sql, &[kw, util::opt(page_size), util::opt((page - 1) * page_size)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": total, "page": page, "page_size": page_size }))))
}

pub async fn flow_create(State(state): State<AppState>, headers: HeaderMap, Query(query): Query<ListQuery>, Json(body): Json<Value>) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let (Some(model_id), Some(node_key)) = (text_of(&body, "model_id"), text_of(&body, "node_key")) else {
        return Err(util::bad(locale, "bill.required"));
    };
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let id = util::next_id(conn, "wf_flow_config", "id").await?;
    util::exec(
        conn,
        "INSERT INTO wf_flow_config (id, model_id, node_key, node_name, form_key, app_type, create_by, create_time) \
         VALUES (CAST($1 AS bigint), $2, $3, $4, $5, $6, 'admin', now())",
        &[
            util::opt(id),
            util::opt(model_id),
            util::opt(node_key),
            text_of(&body, "node_name"),
            text_of(&body, "form_key"),
            text_of(&body, "app_type"),
        ],
    ).await?;
    let row = util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT id, model_id, node_key, node_name, form_key, app_type, create_time FROM wf_flow_config WHERE id = CAST($1 AS bigint)) t", &[util::opt(id)]).await?.unwrap_or(Value::Null);
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn flow_update(State(state): State<AppState>, headers: HeaderMap, Path(id): Path<i64>, Query(query): Query<ListQuery>, Json(body): Json<Value>) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(current) = util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT id, model_id, node_key, node_name, form_key, app_type FROM wf_flow_config WHERE id = CAST($1 AS bigint)) t", &[util::opt(id)]).await? else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    let cur = |k: &str| current.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    util::exec(
        conn,
        "UPDATE wf_flow_config SET model_id = $2, node_key = $3, node_name = $4, form_key = $5, app_type = $6, update_by = 'admin', update_time = now() WHERE id = CAST($1 AS bigint)",
        &[
            util::opt(id),
            Some(text_of(&body, "model_id").unwrap_or_else(|| cur("model_id"))),
            Some(text_of(&body, "node_key").unwrap_or_else(|| cur("node_key"))),
            Some(text_of(&body, "node_name").unwrap_or_else(|| cur("node_name"))),
            text_of(&body, "form_key").or_else(|| current.get("form_key").and_then(Value::as_str).map(str::to_string)),
            text_of(&body, "app_type").or_else(|| current.get("app_type").and_then(Value::as_str).map(str::to_string)),
        ],
    ).await?;
    let row = util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT id, model_id, node_key, node_name, form_key, app_type, create_time FROM wf_flow_config WHERE id = CAST($1 AS bigint)) t", &[util::opt(id)]).await?.unwrap_or(Value::Null);
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn flow_remove(State(state): State<AppState>, headers: HeaderMap, Path(id): Path<i64>, Query(query): Query<ListQuery>) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let affected = util::exec(&mut conn, "DELETE FROM wf_flow_config WHERE id = CAST($1 AS bigint)", &[util::opt(id)]).await?;
    if affected == 0 {
        return Err(util::not_found(locale, "bill.not_found"));
    }
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": 1 }))))
}

// ---------------------------------------------------------------------------
// 工作流：审批任务（wf_my_business）
// ---------------------------------------------------------------------------

const TASK_SELECT: &str = "id, process_definition_key, title, data_id, proposer, act_status, task_name, create_time";

pub async fn task_list(State(state): State<AppState>, headers: HeaderMap, Query(query): Query<ListQuery>) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let status = query.status();
    let mut conn = state.pool.acquire().await?;
    const FILTER: &str = "(CAST($1 AS text) IS NULL OR title ILIKE '%' || $1 || '%' OR proposer ILIKE '%' || $1 || '%' OR process_definition_key ILIKE '%' || $1 || '%' OR data_id ILIKE '%' || $1 || '%') \
        AND (CAST($2 AS text) IS NULL OR act_status = $2)";
    let total = util::scalar(&mut conn, &format!("SELECT COUNT(*)::text FROM wf_my_business WHERE {FILTER}"), &[kw.clone(), status.clone()])
        .await?.unwrap_or_else(|| "0".into()).parse::<i64>().unwrap_or(0);
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {TASK_SELECT} FROM wf_my_business WHERE {FILTER} ORDER BY id DESC \
         LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t"
    );
    let items = util::rows(&mut conn, &sql, &[kw, status, util::opt(page_size), util::opt((page - 1) * page_size)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": total, "page": page, "page_size": page_size }))))
}

pub async fn task_create(State(state): State<AppState>, headers: HeaderMap, Extension(auth): Extension<AuthContext>, Query(query): Query<ListQuery>, Json(body): Json<Value>) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let Some(title) = text_of(&body, "title") else {
        return Err(util::bad(locale, "bill.required"));
    };
    let flow_key = text_of(&body, "process_definition_key").unwrap_or_else(|| "GENERAL".to_string());
    let proposer = text_of(&body, "proposer").unwrap_or_else(|| "admin".to_string());
    let data_id = text_of(&body, "data_id").unwrap_or_default();
    let task_name = text_of(&body, "task_name").unwrap_or_else(|| "审批".to_string());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let id = util::next_id(conn, "wf_my_business", "id").await?;
    util::exec(
        conn,
        "INSERT INTO wf_my_business (id, create_by, create_time, process_definition_key, title, data_id, proposer, act_status, task_name, tenant_id, create_dept) \
         VALUES (CAST($1 AS bigint), 'admin', now(), $2, $3, $4, $5, 'PENDING', $6, $7, 103)",
        &[util::opt(id), util::opt(flow_key), util::opt(title), util::opt(data_id), util::opt(proposer), util::opt(task_name), util::opt(&auth.tenant_id)],
    ).await?;
    let row = util::one(conn, &format!("SELECT row_to_json(t)::text FROM (SELECT {TASK_SELECT} FROM wf_my_business WHERE id = CAST($1 AS bigint)) t"), &[util::opt(id)]).await?.unwrap_or(Value::Null);
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn task_remove(State(state): State<AppState>, headers: HeaderMap, Path(id): Path<i64>, Query(query): Query<ListQuery>) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let affected = util::exec(&mut conn, "DELETE FROM wf_my_business WHERE id = CAST($1 AS bigint)", &[util::opt(id)]).await?;
    if affected == 0 {
        return Err(util::not_found(locale, "bill.not_found"));
    }
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": 1 }))))
}

pub async fn task_action(State(state): State<AppState>, headers: HeaderMap, Path((id, action)): Path<(i64, String)>, Query(query): Query<ListQuery>) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let target = match action.as_str() {
        "approve" => "APPROVED",
        "reject" => "REJECTED",
        _ => return Err(util::bad(locale, "bill.invalid_status")),
    };
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let status = util::scalar(conn, "SELECT act_status::text FROM wf_my_business WHERE id = CAST($1 AS bigint)", &[util::opt(id)]).await?;
    let Some(status) = status else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    if status != "PENDING" {
        return Err(util::bad(locale, "bill.invalid_status"));
    }
    util::exec(
        conn,
        "UPDATE wf_my_business SET act_status = $2, update_by = 'admin', update_time = now() WHERE id = CAST($1 AS bigint)",
        &[util::opt(id), util::opt(target)],
    ).await?;
    let row = util::one(conn, &format!("SELECT row_to_json(t)::text FROM (SELECT {TASK_SELECT} FROM wf_my_business WHERE id = CAST($1 AS bigint)) t"), &[util::opt(id)]).await?.unwrap_or(Value::Null);
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

// ---------------------------------------------------------------------------
// 成本核算：库存移动加权成本汇总 + 生产领料成本
// ---------------------------------------------------------------------------

pub async fn cost_summary(State(state): State<AppState>, headers: HeaderMap, Query(query): Query<ListQuery>) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT material_id, MAX(material_code) AS material_code, MAX(material_name) AS material_name, \
                   SUM(stock_quantity)::text AS quantity, \
                   SUM(stock_quantity * COALESCE(unit_cost, 0))::text AS amount, \
                   CASE WHEN SUM(stock_quantity) <> 0 THEN (SUM(stock_quantity * COALESCE(unit_cost, 0)) / SUM(stock_quantity))::numeric(18, 4)::text ELSE '0' END AS avg_cost \
            FROM wm_material_stock WHERE del_flag = '0' AND COALESCE(stock_quantity, 0) <> 0 \
            GROUP BY material_id ORDER BY 5 DESC, material_id LIMIT 200) t",
        &[],
    )
    .await?;
    let mut total_qty: i128 = 0;
    let mut total_amount: i128 = 0;
    let mut items = Vec::new();
    for row in &rows {
        let qty_text = row.get("quantity").and_then(Value::as_str).unwrap_or("0");
        let amount_text = row.get("amount").and_then(Value::as_str).unwrap_or("0");
        let qty = util::parse_scaled(qty_text, 6).unwrap_or(0);
        let amount = util::parse_scaled(amount_text, 6).unwrap_or(0);
        total_qty += qty;
        total_amount += amount;
        items.push(json!({
            "material_id": row.get("material_id").cloned().unwrap_or(Value::Null),
            "material_code": row.get("material_code").cloned().unwrap_or(Value::Null),
            "material_name": row.get("material_name").cloned().unwrap_or(Value::Null),
            "quantity": util::format_scaled(qty, 6),
            "amount": util::format_scaled(amount, 6),
            "avg_cost": row.get("avg_cost").cloned().unwrap_or(Value::Null),
        }));
    }
    let issue_text = util::scalar(
        &mut conn,
        "SELECT COALESCE(SUM(l.amount), 0)::text FROM wm_production_issue_line l JOIN wm_production_issue i ON i.issue_id = l.issue_id \
         WHERE i.status = 'CONFIRMED' AND l.del_flag = '0'",
        &[],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    let issue_amount = util::parse_scaled(&issue_text, 6).unwrap_or(0);
    Ok(Json(ApiEnvelope::ok(json!({
        "items": items,
        "totalQuantity": util::format_scaled(total_qty, 6),
        "totalAmount": util::format_scaled(total_amount, 6),
        "productionIssueCost": util::format_scaled(issue_amount, 6),
    }))))
}

// ---------------------------------------------------------------------------
// 排程求解：贪心串行排产（按工单顺序、每日 8 小时、工序时间 = 计划数量）
// ---------------------------------------------------------------------------

pub async fn solve_schedule(conn: &mut PgConnection, locale: Locale, plan: &Value, tenant: &str) -> Result<(), ApiError> {
    let plan_id = plan.get("plan_id").and_then(util::value_as_i64).unwrap_or(0);
    if plan_id <= 0 {
        return Ok(());
    }
    let start_text = plan.get("start_date").and_then(Value::as_str).unwrap_or("").chars().take(10).collect::<String>();
    let base_date = chrono::NaiveDate::parse_from_str(&start_text, "%Y-%m-%d")
        .unwrap_or_else(|_| chrono::Utc::now().date_naive());
    let workshop = plan.get("workshop_name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("默认车间").to_string();
    util::exec(conn, "DELETE FROM prd_schedule_task WHERE plan_id = CAST($1 AS bigint) AND tenant_id = $2", &[util::opt(plan_id), util::opt(tenant)]).await?;
    let orders = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT wo_id, wo_no, material_code, material_name, COALESCE(planned_qty, 1)::text AS planned_qty \
         FROM prd_work_order WHERE del_flag = '0' AND tenant_id = $1 AND wo_status IN ('CREATED', 'RELEASED', 'IN_PROGRESS') \
         ORDER BY plan_start_date NULLS LAST, priority DESC NULLS LAST, wo_id LIMIT 20) t",
        &[util::opt(tenant)],
    )
    .await?;
    let mut next_task = util::next_id(conn, "prd_schedule_task", "task_id").await?;
    let mut cursor_day: i64 = 0;
    let mut total_hours_micro: i128 = 0;
    let mut seq = 0;
    let mut makespan = base_date;
    for order in &orders {
        seq += 1;
        let wo_id = order.get("wo_id").and_then(util::value_as_i64).unwrap_or(0);
        let wo_no = order.get("wo_no").and_then(Value::as_str).unwrap_or("").to_string();
        let qty_micro = order.get("planned_qty").and_then(Value::as_str).and_then(|t| util::parse_scaled(t, 6)).unwrap_or(1_000_000).max(1_000_000);
        let hours_micro = qty_micro; // 1 件 = 1 小时（简化工时口径）
        let hours_f = (hours_micro as f64) / 1_000_000.0;
        let days = ((hours_f / 8.0).ceil() as i64).max(1);
        let start_date = base_date + chrono::Duration::days(cursor_day);
        let start_time = start_date.and_hms_opt(8, 0, 0).unwrap();
        let end_time = start_time + chrono::Duration::seconds((hours_f * 3600.0) as i64);
        let end_date = end_time.date();
        if end_date > makespan {
            makespan = end_date;
        }
        util::exec(
            conn,
            "INSERT INTO prd_schedule_task (task_id, plan_id, wo_id, wo_no, material_code, material_name, seq_num, process_name, resource_type, resource_name, \
                 setup_hours, process_hours, start_time, end_time, duration_days, delay_flag, tenant_id, create_dept, create_by, create_time, update_time, del_flag) \
             VALUES (CAST($1 AS bigint), CAST($2 AS bigint), CAST($3 AS bigint), $4, $5, $6, CAST($7 AS int), '排产', 'WORKSHOP', $8, 0, \
                 CAST($9 AS numeric), CAST($10 AS timestamptz), CAST($11 AS timestamptz), CAST($12 AS int), 0, $13, 103, 1, now(), now(), '0')",
            &[
                util::opt(next_task),
                util::opt(plan_id),
                util::opt(wo_id),
                util::opt(&wo_no),
                order.get("material_code").and_then(Value::as_str).map(str::to_string),
                order.get("material_name").and_then(Value::as_str).map(str::to_string),
                util::opt(seq),
                util::opt(&workshop),
                util::opt(util::format_scaled(hours_micro, 6)),
                util::opt(start_time.format("%Y-%m-%d %H:%M:%S").to_string()),
                util::opt(end_time.format("%Y-%m-%d %H:%M:%S").to_string()),
                util::opt(days),
                util::opt(tenant),
            ],
        )
        .await?;
        next_task += 1;
        total_hours_micro += hours_micro;
        cursor_day += days;
    }
    let count = seq;
    let makespan_text = makespan.format("%Y-%m-%d").to_string();
    util::exec(
        conn,
        "UPDATE prd_schedule_plan SET wo_count = CAST($2 AS int), task_count = CAST($2 AS int), total_hours = CAST($3 AS numeric), makespan_date = CAST($4 AS date), update_time = now() \
         WHERE plan_id = CAST($1 AS bigint)",
        &[util::opt(plan_id), util::opt(count), util::opt(util::format_scaled(total_hours_micro, 6)), util::opt(&makespan_text)],
    )
    .await?;
    let _ = locale;
    Ok(())
}

pub async fn schedule_tasks(State(state): State<AppState>, headers: HeaderMap, Path(plan_id): Path<i64>, Query(query): Query<ListQuery>) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let items = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT task_id, plan_id, wo_id, wo_no, material_code, material_name, seq_num, process_name, resource_name, \
            setup_hours, process_hours, start_time, end_time, duration_days FROM prd_schedule_task \
         WHERE plan_id = CAST($1 AS bigint) AND COALESCE(del_flag, '0') = '0' ORDER BY seq_num, task_id) t",
        &[util::opt(plan_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": items.len() }))))
}


// ---------------------------------------------------------------------------
// Day 10：支付对账汇总（按状态/支付方式聚合，租户隔离）
// ---------------------------------------------------------------------------

pub async fn pay_summary(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let items = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (             SELECT COALESCE(order_status, 'UNKNOWN') AS status, COUNT(*)::text AS cnt,                    COALESCE(SUM(COALESCE(total_amount, 0)), 0)::text AS total_amount,                    COALESCE(SUM(COALESCE(actual_amount, 0)), 0)::text AS actual_amount             FROM pay_order WHERE del_flag = '0' AND tenant_id = $1             GROUP BY COALESCE(order_status, 'UNKNOWN') ORDER BY status) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    let totals = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (             SELECT COUNT(*)::text AS cnt, COALESCE(SUM(COALESCE(total_amount, 0)), 0)::text AS total_amount,                    COALESCE(SUM(COALESCE(actual_amount, 0)), 0)::text AS actual_amount             FROM pay_order WHERE del_flag = '0' AND tenant_id = $1) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?
    .unwrap_or(Value::Null);
    Ok(Json(ApiEnvelope::ok(json!({
        "items": items,
        "total": totals,
    }))))
}
