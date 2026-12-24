//! Day 11：通用 BPMN 轻量流程引擎
//! - 流程定义部署（JSON：nodes/edges）、挂起/激活
//! - 发起实例：顺序多节点、exclusiveGateway 条件分支、userTask（含 countersign 会签：按 assigneeRoles 生成多条任务，全部完成后流转）
//! - Day 13：多令牌引擎 —— parallelGateway 并行分支（fork 生成多令牌）与汇聚（join 等待全部令牌到达后继续）
//! - 任务列表 / 完成任务（APPROVE / REJECT，可带变量）/ 终止实例 / 实例详情（含任务历史与活跃令牌）

use std::collections::HashMap;

use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use hede_ERP_common::ApiEnvelope;
use serde_json::{json, Value};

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

fn node_of<'a>(def: &'a Value, id: &str) -> Option<&'a Value> {
    def.get("nodes")?.as_array()?.iter().find(|node| {
        node.get("id").and_then(Value::as_str) == Some(id)
    })
}

fn edges_from<'a>(def: &'a Value, from: &str) -> Vec<&'a Value> {
    def.get("edges")
        .and_then(Value::as_array)
        .map(|edges| {
            edges
                .iter()
                .filter(|edge| edge.get("source").and_then(Value::as_str) == Some(from))
                .collect()
        })
        .unwrap_or_default()
}

fn edge_target(edge: &Value) -> String {
    edge.get("target")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn eval_condition(condition: &str, vars: &Value) -> bool {
    let cond = condition.trim();
    if cond.is_empty() || cond.eq_ignore_ascii_case("true") {
        return true;
    }
    let parts: Vec<&str> = cond.split_whitespace().collect();
    if parts.len() != 3 {
        return false;
    }
    let (name, op, rhs) = (parts[0], parts[1], parts[2]);
    let Some(lhs_val) = vars.get(name) else {
        return false;
    };
    let lhs = match lhs_val {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(flag) => flag.to_string(),
        other => other.to_string(),
    };
    let rhs_clean = rhs.trim_matches('"').trim_matches('\'');
    if let (Ok(a), Ok(b)) = (lhs.parse::<f64>(), rhs_clean.parse::<f64>()) {
        match op {
            ">" => a > b,
            ">=" => a >= b,
            "<" => a < b,
            "<=" => a <= b,
            "==" => (a - b).abs() < 1e-9,
            "!=" => (a - b).abs() >= 1e-9,
            _ => false,
        }
    } else {
        match op {
            "==" => lhs == rhs_clean,
            "!=" => lhs != rhs_clean,
            ">" => lhs > rhs_clean.to_string(),
            "<" => lhs < rhs_clean.to_string(),
            _ => false,
        }
    }
}

fn pick_edge<'a>(edges: &[&'a Value], vars: &Value) -> Option<&'a Value> {
    let mut default_edge: Option<&Value> = None;
    for edge in edges {
        let cond = edge.get("condition").and_then(Value::as_str).unwrap_or("").trim();
        if cond.is_empty() || cond.eq_ignore_ascii_case("default") {
            if default_edge.is_none() {
                default_edge = Some(*edge);
            }
            continue;
        }
        if eval_condition(cond, vars) {
            return Some(*edge);
        }
    }
    default_edge
}

/// 节点定时配置（秒）：支持 timerSeconds / timer_seconds / timeoutSeconds / timeout_seconds / timer.seconds。
fn node_timer_seconds(node: &Value) -> Option<i64> {
    for key in ["timerSeconds", "timer_seconds", "timeoutSeconds", "timeout_seconds"] {
        if let Some(raw) = node.get(key) {
            if let Some(value) = raw.as_i64() {
                if value > 0 {
                    return Some(value);
                }
            }
            if let Some(value) = raw.as_str().and_then(|text| text.trim().parse::<i64>().ok()) {
                if value > 0 {
                    return Some(value);
                }
            }
        }
    }
    if let Some(timer) = node.get("timer") {
        if let Some(value) = timer.as_i64() {
            if value > 0 {
                return Some(value);
            }
        }
        if let Some(value) = timer.get("seconds").and_then(|item| {
            item.as_i64()
                .or_else(|| item.as_str().and_then(|text| text.trim().parse::<i64>().ok()))
        }) {
            if value > 0 {
                return Some(value);
            }
        }
    }
    None
}

/// Day 104：BPMN 定时事件规格。
/// - `seconds`：相对时长（now + seconds）；`at`：绝对时间（RFC3339 字符串）；
/// - `repeat_remaining`：None=一次性；Some(-1)=无限循环；Some(n)=剩余 n 次。
#[derive(Clone, Debug)]
struct TimerSpec {
    seconds: Option<i64>,
    at: Option<String>,
    repeat_remaining: Option<i32>,
}

fn parse_duration_part(part: &str, table: &[(char, i64)]) -> Option<i64> {
    if part.is_empty() {
        return Some(0);
    }
    let mut num = String::new();
    let mut total = 0i64;
    let mut any = false;
    for ch in part.chars() {
        if ch.is_ascii_digit() {
            num.push(ch);
        } else {
            let mult = table.iter().find(|(c, _)| *c == ch).map(|(_, m)| *m)?;
            if num.is_empty() {
                return None;
            }
            let value: i64 = num.parse().ok()?;
            total = total.checked_add(value.checked_mul(mult)?)?;
            num.clear();
            any = true;
        }
    }
    if !num.is_empty() || (!any && !part.is_empty()) {
        return None;
    }
    Some(total)
}

/// 解析 ISO-8601 时长（PT10S / PT1M30S / PT2H / P1D），亦兼容纯数字秒。
fn parse_iso_duration_seconds(raw: &str) -> Option<i64> {
    let text = raw.trim();
    if text.is_empty() {
        return None;
    }
    if let Ok(value) = text.parse::<i64>() {
        return if value > 0 { Some(value) } else { None };
    }
    let upper = text.to_ascii_uppercase();
    let body = upper.strip_prefix('P')?;
    if body.is_empty() {
        return None;
    }
    let (date_part, time_part) = match body.split_once('T') {
        Some((d, t)) => (d, Some(t)),
        None => (body, None),
    };
    let days = parse_duration_part(date_part, &[('D', 86_400)])?;
    let mut total = days.checked_mul(86_400)?;
    if let Some(time) = time_part {
        if time.is_empty() {
            return None;
        }
        total = total.checked_add(parse_duration_part(time, &[('H', 3_600), ('M', 60), ('S', 1)])?)?;
    }
    if total > 0 { Some(total) } else { None }
}

fn normalize_timer_date(value: &Value) -> Option<String> {
    if let Some(number) = value.as_i64() {
        let dt = if number > 100_000_000_000 {
            chrono::DateTime::<chrono::Utc>::from_timestamp_millis(number)?
        } else {
            chrono::DateTime::<chrono::Utc>::from_timestamp(number, 0)?
        };
        return Some(dt.to_rfc3339());
    }
    let text = value.as_str()?.trim();
    if text.is_empty() {
        return None;
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(text) {
        return Some(dt.with_timezone(&chrono::Utc).to_rfc3339());
    }
    for fmt in ["%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M:%S"] {
        if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(text, fmt) {
            return Some(naive.and_utc().to_rfc3339());
        }
    }
    if let Ok(number) = text.parse::<i64>() {
        return normalize_timer_date(&json!(number));
    }
    None
}

/// 解析 `timerCycle`：`R3/PT1S`（共 3 次）、`R/PT1S`（无限循环）、`R0/PT1S`（无限循环）。
fn parse_timer_cycle(raw: &str) -> Option<TimerSpec> {
    let text = raw.trim();
    let body = text.strip_prefix('R').or_else(|| text.strip_prefix('r'))?;
    let (count_text, dur_text) = body.split_once('/')?;
    let seconds = parse_iso_duration_seconds(dur_text)?;
    let repeat = if count_text.trim().is_empty() {
        -1
    } else {
        let count: i32 = count_text.trim().parse().ok()?;
        if count <= 0 { -1 } else { count }
    };
    Some(TimerSpec { seconds: Some(seconds), at: None, repeat_remaining: Some(repeat) })
}

/// 统一解析节点上的定时配置：绝对时间 > 循环 > ISO 时长 > 秒数。
fn timer_spec_of(node: &Value) -> Option<TimerSpec> {
    let timer_obj = node.get("timer");
    for key in ["timerDate", "timer_date", "timerAt", "timer_at"] {
        if let Some(raw) = node.get(key) {
            if let Some(at) = normalize_timer_date(raw) {
                return Some(TimerSpec { seconds: None, at: Some(at), repeat_remaining: None });
            }
        }
    }
    if let Some(obj) = timer_obj {
        for key in ["date", "at"] {
            if let Some(raw) = obj.get(key) {
                if let Some(at) = normalize_timer_date(raw) {
                    return Some(TimerSpec { seconds: None, at: Some(at), repeat_remaining: None });
                }
            }
        }
    }
    for key in ["timerCycle", "timer_cycle"] {
        if let Some(raw) = node.get(key).and_then(Value::as_str) {
            if let Some(spec) = parse_timer_cycle(raw) {
                return Some(spec);
            }
        }
    }
    if let Some(raw) = timer_obj.and_then(|obj| obj.get("cycle")).and_then(Value::as_str) {
        if let Some(spec) = parse_timer_cycle(raw) {
            return Some(spec);
        }
    }
    for key in ["timerDuration", "timer_duration"] {
        if let Some(raw) = node.get(key).and_then(Value::as_str) {
            if let Some(seconds) = parse_iso_duration_seconds(raw) {
                return Some(TimerSpec { seconds: Some(seconds), at: None, repeat_remaining: None });
            }
        }
    }
    if let Some(raw) = timer_obj.and_then(|obj| obj.get("duration")).and_then(Value::as_str) {
        if let Some(seconds) = parse_iso_duration_seconds(raw) {
            return Some(TimerSpec { seconds: Some(seconds), at: None, repeat_remaining: None });
        }
    }
    node_timer_seconds(node).map(|seconds| TimerSpec { seconds: Some(seconds), at: None, repeat_remaining: None })
}

/// 单据审批联动：BPMN 实例完成/终止时回写业务单据（当前支持 business_key = "SO:{so_id}" 的销售订单审批）。
async fn sync_business_document(
    conn: &mut sqlx::PgConnection,
    instance_id: i64,
    tenant: &str,
) -> Result<(), sqlx::Error> {
    let Some(row) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT business_key, status FROM wf_bpmn_instance \
         WHERE instance_id = CAST($1 AS bigint) AND tenant_id = $2) t",
        &[util::opt(instance_id), util::opt(tenant)],
    )
    .await?
    else {
        return Ok(());
    };
    let business_key = row
        .get("business_key")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let status = row.get("status").and_then(Value::as_str).unwrap_or("");
    let so_id = business_key
        .strip_prefix("SO:")
        .or_else(|| business_key.strip_prefix("so:"))
        .and_then(|rest| rest.trim().parse::<i64>().ok());
    let Some(so_id) = so_id else {
        return Ok(());
    };
    match status {
        "COMPLETED" => {
            // Day 96：记录审批前状态，DRAFT -> APPROVED 时联动自动预留库存。
            let prev_status: Option<String> = sqlx::query_scalar(
                "SELECT order_status FROM so_sales_order_header \
                 WHERE so_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
            )
            .bind(so_id)
            .bind(tenant)
            .fetch_optional(&mut *conn)
            .await?;
            util::exec(
                conn,
                "UPDATE so_sales_order_header SET select_flow_id = NULL, \
                 order_status = CASE WHEN order_status = 'DRAFT' THEN 'APPROVED' ELSE order_status END, update_time = now() \
                 WHERE so_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
                &[util::opt(so_id), util::opt(tenant)],
            )
            .await?;
            if prev_status.as_deref() == Some("DRAFT") {
                let so_no: Option<String> = sqlx::query_scalar(
                    "SELECT so_no FROM so_sales_order_header \
                     WHERE so_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
                )
                .bind(so_id)
                .bind(tenant)
                .fetch_optional(&mut *conn)
                .await?;
                if let Some(so_no) = so_no {
                    sqlx::query("SAVEPOINT so_approve_reserve")
                        .execute(&mut *conn)
                        .await?;
                    match hede_ERP_infra::repositories::stock_reservation::reserve_for_sales_order(
                        conn,
                        tenant,
                        &so_no,
                        so_id,
                        hede_ERP_common::i18n::Locale::Zh,
                    )
                    .await
                    {
                        Ok(()) => {
                            sqlx::query("RELEASE SAVEPOINT so_approve_reserve")
                                .execute(&mut *conn)
                                .await?;
                        }
                        Err(err) => {
                            sqlx::query("ROLLBACK TO SAVEPOINT so_approve_reserve")
                                .execute(&mut *conn)
                                .await?;
                            sqlx::query("RELEASE SAVEPOINT so_approve_reserve")
                                .execute(&mut *conn)
                                .await?;
                            tracing::warn!(so_id, %err, "auto reserve on approval skipped");
                        }
                    }
                }
            }
        }
        "TERMINATED" => {
            util::exec(
                conn,
                "UPDATE so_sales_order_header SET select_flow_id = NULL, \
                 order_status = CASE WHEN order_status = 'DRAFT' THEN 'REJECTED' ELSE order_status END, update_time = now() \
                 WHERE so_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
                &[util::opt(so_id), util::opt(tenant)],
            )
            .await?;
        }
        _ => {}
    }
    Ok(())
}

async fn finish_instance(
    conn: &mut sqlx::PgConnection,
    instance_id: i64,
    status: &str,
    tenant: &str,
) -> Result<(), sqlx::Error> {
    cancel_instance_timers(conn, instance_id, tenant).await?;
    util::exec(
        conn,
        "UPDATE wf_bpmn_instance SET status = $2, end_time = now() WHERE instance_id = CAST($1 AS bigint)",
        &[util::opt(instance_id), util::opt(status)],
    )
    .await?;
    sync_business_document(conn, instance_id, tenant).await?;
    Ok(())
}

async fn create_user_task(
    conn: &mut sqlx::PgConnection,
    instance_id: i64,
    node_id: &str,
    node: &Value,
    tenant: &str,
    token_id: Option<i64>,
    vars: &Value,
) -> Result<i64, ApiError> {
    let task_name = node
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or(node_id)
        .to_string();
    let countersign = node.get("countersign").and_then(Value::as_bool).unwrap_or(false);
    let mut roles: Vec<String> = node
        .get("assigneeRoles")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|item| item.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();
    // Day 14：动态审批人 —— assigneeRolesVar 从流程变量读取角色数组
    if let Some(var_name) = node.get("assigneeRolesVar").and_then(Value::as_str) {
        if let Some(arr) = vars.get(var_name).and_then(Value::as_array) {
            let dynamic_roles: Vec<String> = arr
                .iter()
                .filter_map(|item| item.as_str().map(|text| text.trim().to_string()))
                .filter(|text| !text.is_empty())
                .collect();
            if !dynamic_roles.is_empty() {
                roles = dynamic_roles;
            }
        }
    }
    // Day 14：动态审批人 —— assigneeRoleVar / assigneeVar 从流程变量解析
    let mut role = node.get("assigneeRole").and_then(Value::as_str).map(|s| s.to_string());
    if let Some(var_name) = node.get("assigneeRoleVar").and_then(Value::as_str) {
        if let Some(value) = vars
            .get(var_name)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
        {
            role = Some(value.to_string());
        }
    }
    let mut assignee_id = node.get("assigneeId").and_then(util::value_as_i64);
    let mut assignee_name = node
        .get("assigneeName")
        .and_then(Value::as_str)
        .map(|s| s.to_string())
        .or_else(|| role.as_ref().map(|r| format!("role:{r}")));
    if let Some(var_name) = node.get("assigneeVar").and_then(Value::as_str) {
        if let Some(value) = vars.get(var_name) {
            if let Some(id) = util::value_as_i64(value) {
                assignee_id = Some(id);
                if assignee_name.is_none() {
                    assignee_name = Some(format!("user:{id}"));
                }
            } else if let Some(text) = value.as_str() {
                let text = text.trim();
                if let Some(id) = text
                    .strip_prefix("user:")
                    .and_then(|rest| rest.trim().parse::<i64>().ok())
                {
                    assignee_id = Some(id);
                    assignee_name = Some(format!("user:{id}"));
                } else if let Some(dynamic_role) = text.strip_prefix("role:") {
                    role = Some(dynamic_role.trim().to_string());
                    assignee_name = Some(format!("role:{}", dynamic_role.trim()));
                } else if !text.is_empty() {
                    assignee_name = Some(text.to_string());
                }
            }
        }
    }
    let due_seconds = node_timer_seconds(node).map(|value| value.to_string());
    let token_param = token_id.map(|v| v.to_string());
    let mut next_task_id = util::next_id(conn, "wf_bpmn_task", "task_id").await?;
    let mut created = 0i64;
    if countersign && !roles.is_empty() {
        for role in roles {
            util::exec(
                conn,
                "INSERT INTO wf_bpmn_task (task_id, tenant_id, instance_id, node_id, token_id, task_name, assignee_role, assignee_name, due_time, status, create_time) \
                 VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, CAST($5 AS bigint), $6, $7, $8, \
                    CASE WHEN CAST($9 AS bigint) IS NOT NULL THEN now() + (CAST($9 AS bigint) * interval '1 second') ELSE NULL END, 'PENDING', now())",
                &[
                    util::opt(next_task_id),
                    util::opt(tenant),
                    util::opt(instance_id),
                    util::opt(node_id),
                    token_param.clone(),
                    util::opt(&task_name),
                    util::opt(&role),
                    util::opt(&format!("role:{role}")),
                    due_seconds.clone(),
                ],
            )
            .await?;
            next_task_id += 1;
            created += 1;
        }
    } else {
        util::exec(
            conn,
            "INSERT INTO wf_bpmn_task (task_id, tenant_id, instance_id, node_id, token_id, task_name, assignee_id, assignee_role, assignee_name, due_time, status, create_time) \
             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, CAST($5 AS bigint), $6, CAST($7 AS bigint), $8, $9, \
                CASE WHEN CAST($10 AS bigint) IS NOT NULL THEN now() + (CAST($10 AS bigint) * interval '1 second') ELSE NULL END, 'PENDING', now())",
            &[
                util::opt(next_task_id),
                util::opt(tenant),
                util::opt(instance_id),
                util::opt(node_id),
                token_param.clone(),
                util::opt(&task_name),
                assignee_id.map(|v| v.to_string()),
                role.clone(),
                assignee_name.clone(),
                due_seconds,
            ],
        )
        .await?;
        created += 1;
    }
    Ok(created)
}

// ---------------------------------------------------------------------------
// Day 13：多令牌（token）辅助函数
// ---------------------------------------------------------------------------

async fn create_token(
    conn: &mut sqlx::PgConnection,
    tenant: &str,
    instance_id: i64,
    node_id: &str,
) -> Result<i64, sqlx::Error> {
    let token_id = util::next_id(conn, "wf_bpmn_token", "token_id").await?;
    util::exec(
        conn,
        "INSERT INTO wf_bpmn_token (token_id, tenant_id, instance_id, node_id, status, create_time, update_time) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, 'ACTIVE', now(), now())",
        &[
            util::opt(token_id),
            util::opt(tenant),
            util::opt(instance_id),
            util::opt(node_id),
        ],
    )
    .await?;
    Ok(token_id)
}

async fn move_token(
    conn: &mut sqlx::PgConnection,
    token_id: i64,
    node_id: &str,
) -> Result<(), sqlx::Error> {
    util::exec(
        conn,
        "UPDATE wf_bpmn_token SET node_id = $2, update_time = now() WHERE token_id = CAST($1 AS bigint) AND status = 'ACTIVE'",
        &[util::opt(token_id), util::opt(node_id)],
    )
    .await?;
    Ok(())
}

async fn complete_token(conn: &mut sqlx::PgConnection, token_id: i64) -> Result<(), sqlx::Error> {
    util::exec(
        conn,
        "UPDATE wf_bpmn_token SET status = 'COMPLETED', update_time = now() WHERE token_id = CAST($1 AS bigint) AND status = 'ACTIVE'",
        &[util::opt(token_id)],
    )
    .await?;
    Ok(())
}

async fn complete_instance_tokens(
    conn: &mut sqlx::PgConnection,
    instance_id: i64,
    tenant: &str,
) -> Result<(), sqlx::Error> {
    util::exec(
        conn,
        "UPDATE wf_bpmn_token SET status = 'COMPLETED', update_time = now() \
         WHERE instance_id = CAST($1 AS bigint) AND tenant_id = $2 AND status = 'ACTIVE'",
        &[util::opt(instance_id), util::opt(tenant)],
    )
    .await?;
    Ok(())
}

async fn count_active_tokens(
    conn: &mut sqlx::PgConnection,
    instance_id: i64,
    tenant: &str,
) -> Result<i64, sqlx::Error> {
    Ok(util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM wf_bpmn_token WHERE instance_id = CAST($1 AS bigint) AND tenant_id = $2 AND status = 'ACTIVE'",
        &[util::opt(instance_id), util::opt(tenant)],
    )
    .await?
    .and_then(|text| text.parse::<i64>().ok())
    .unwrap_or(0))
}

async fn count_tokens_at_node(
    conn: &mut sqlx::PgConnection,
    instance_id: i64,
    node_id: &str,
    tenant: &str,
) -> Result<i64, sqlx::Error> {
    Ok(util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM wf_bpmn_token WHERE instance_id = CAST($1 AS bigint) AND node_id = $2 AND tenant_id = $3 AND status = 'ACTIVE'",
        &[util::opt(instance_id), util::opt(node_id), util::opt(tenant)],
    )
    .await?
    .and_then(|text| text.parse::<i64>().ok())
    .unwrap_or(0))
}

async fn complete_tokens_at_node(
    conn: &mut sqlx::PgConnection,
    instance_id: i64,
    node_id: &str,
    tenant: &str,
) -> Result<(), sqlx::Error> {
    util::exec(
        conn,
        "UPDATE wf_bpmn_token SET status = 'COMPLETED', update_time = now() \
         WHERE instance_id = CAST($1 AS bigint) AND node_id = $2 AND tenant_id = $3 AND status = 'ACTIVE'",
        &[util::opt(instance_id), util::opt(node_id), util::opt(tenant)],
    )
    .await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Day 104：BPMN 定时事件（中间捕获 / 边界事件节点 / 定时启动）
// ---------------------------------------------------------------------------

async fn insert_timer_row(
    conn: &mut sqlx::PgConnection,
    tenant: &str,
    def_id: Option<i64>,
    instance_id: Option<i64>,
    node_id: &str,
    attached_node_id: Option<&str>,
    token_id: Option<i64>,
    kind: &str,
    spec: &TimerSpec,
) -> Result<i64, sqlx::Error> {
    let timer_id = util::next_id(conn, "wf_bpmn_timer", "timer_id").await?;
    util::exec(
        conn,
        "INSERT INTO wf_bpmn_timer (timer_id, tenant_id, def_id, instance_id, node_id, attached_node_id, token_id, kind, due_time, interval_seconds, repeat_remaining, status, create_time) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), $5, $6, CAST($7 AS bigint), $8, \
            CASE WHEN CAST($9 AS bigint) IS NOT NULL THEN now() + (CAST($9 AS bigint) * interval '1 second') ELSE CAST($10 AS timestamptz) END, \
            CAST($11 AS bigint), CAST($12 AS integer), 'PENDING', now())",
        &[
            util::opt(timer_id),
            util::opt(tenant),
            def_id.map(|v| v.to_string()),
            instance_id.map(|v| v.to_string()),
            util::opt(node_id),
            attached_node_id.map(|v| v.to_string()),
            token_id.map(|v| v.to_string()),
            util::opt(kind),
            spec.seconds.map(|v| v.to_string()),
            spec.at.clone(),
            spec.seconds.map(|v| v.to_string()),
            spec.repeat_remaining.map(|v| v.to_string()),
        ],
    )
    .await?;
    Ok(timer_id)
}

/// 为挂接在人工任务上的边界定时事件节点（`type: "boundaryEvent"` + `attachedToRef`）登记定时器。
async fn arm_boundary_timers(
    conn: &mut sqlx::PgConnection,
    instance_id: i64,
    def: &Value,
    attached_node_id: &str,
    token_id: Option<i64>,
    tenant: &str,
) -> Result<(), sqlx::Error> {
    let Some(nodes) = def.get("nodes").and_then(Value::as_array) else {
        return Ok(());
    };
    for node in nodes {
        if node.get("type").and_then(Value::as_str) != Some("boundaryEvent") {
            continue;
        }
        let attached = node
            .get("attachedToRef")
            .or_else(|| node.get("attached_to_ref"))
            .and_then(Value::as_str)
            .unwrap_or("");
        if attached != attached_node_id {
            continue;
        }
        let Some(boundary_id) = node.get("id").and_then(Value::as_str) else {
            continue;
        };
        let Some(spec) = timer_spec_of(node) else {
            continue;
        };
        let existing = util::scalar(
            conn,
            "SELECT 1::text FROM wf_bpmn_timer WHERE instance_id = CAST($1 AS bigint) AND node_id = $2 \
               AND kind = 'BOUNDARY' AND status = 'PENDING' AND tenant_id = $3 LIMIT 1",
            &[util::opt(instance_id), util::opt(boundary_id), util::opt(tenant)],
        )
        .await?;
        if existing.is_none() {
            insert_timer_row(conn, tenant, None, Some(instance_id), boundary_id, Some(attached_node_id), token_id, "BOUNDARY", &spec).await?;
        }
    }
    Ok(())
}

/// 节点正常完成/驳回离开时取消挂接其上的边界定时器。
async fn cancel_boundary_timers(
    conn: &mut sqlx::PgConnection,
    instance_id: i64,
    attached_node_id: &str,
    tenant: &str,
) -> Result<(), sqlx::Error> {
    util::exec(
        conn,
        "UPDATE wf_bpmn_timer SET status = 'CANCELLED' \
         WHERE instance_id = CAST($1 AS bigint) AND attached_node_id = $2 AND kind = 'BOUNDARY' AND status = 'PENDING' AND tenant_id = $3",
        &[util::opt(instance_id), util::opt(attached_node_id), util::opt(tenant)],
    )
    .await?;
    Ok(())
}

/// 实例结束（完成/终止）时取消全部待触发定时器。
async fn cancel_instance_timers(
    conn: &mut sqlx::PgConnection,
    instance_id: i64,
    tenant: &str,
) -> Result<(), sqlx::Error> {
    util::exec(
        conn,
        "UPDATE wf_bpmn_timer SET status = 'CANCELLED' \
         WHERE instance_id = CAST($1 AS bigint) AND status = 'PENDING' AND tenant_id = $2",
        &[util::opt(instance_id), util::opt(tenant)],
    )
    .await?;
    Ok(())
}

/// 为流程定义中的定时启动节点（`type: "start"` 且带定时配置）登记 START 定时器（每个定义+节点一条记录）。
async fn arm_start_timers(
    conn: &mut sqlx::PgConnection,
    tenant: &str,
    def_id: i64,
    def_key: &str,
    def: &Value,
) -> Result<(), sqlx::Error> {
    let _ = def_key;
    let Some(nodes) = def.get("nodes").and_then(Value::as_array) else {
        return Ok(());
    };
    for node in nodes {
        if node.get("type").and_then(Value::as_str) != Some("start") {
            continue;
        }
        let Some(node_id) = node.get("id").and_then(Value::as_str) else {
            continue;
        };
        let Some(spec) = timer_spec_of(node) else {
            continue;
        };
        let existing = util::scalar(
            conn,
            "SELECT 1::text FROM wf_bpmn_timer WHERE def_id = CAST($1 AS bigint) AND node_id = $2 AND kind = 'START' AND tenant_id = $3 LIMIT 1",
            &[util::opt(def_id), util::opt(node_id), util::opt(tenant)],
        )
        .await?;
        if existing.is_none() {
            insert_timer_row(conn, tenant, Some(def_id), None, node_id, None, None, "START", &spec).await?;
        }
    }
    Ok(())
}

/// 令牌结束后结算实例：无活跃令牌且无待办任务时置 COMPLETED 并记录结束时间。
async fn settle_instance(
    conn: &mut sqlx::PgConnection,
    instance_id: i64,
    node_id: &str,
    tenant: &str,
) -> Result<String, sqlx::Error> {
    let active = count_active_tokens(conn, instance_id, tenant).await?;
    if active > 0 {
        return Ok("RUNNING".to_string());
    }
    let pending = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM wf_bpmn_task WHERE instance_id = CAST($1 AS bigint) AND tenant_id = $2 AND status = 'PENDING'",
        &[util::opt(instance_id), util::opt(tenant)],
    )
    .await?
    .and_then(|text| text.parse::<i64>().ok())
    .unwrap_or(0);
    if pending > 0 {
        return Ok("RUNNING".to_string());
    }
    cancel_instance_timers(conn, instance_id, tenant).await?;
    util::exec(
        conn,
        "UPDATE wf_bpmn_instance SET current_node_id = $2, status = 'COMPLETED', end_time = now() WHERE instance_id = CAST($1 AS bigint)",
        &[util::opt(instance_id), util::opt(node_id)],
    )
    .await?;
    sync_business_document(conn, instance_id, tenant).await?;
    Ok("COMPLETED".to_string())
}

fn edges_to<'a>(def: &'a Value, target: &str) -> Vec<&'a Value> {
    def.get("edges")
        .and_then(Value::as_array)
        .map(|edges| {
            edges
                .iter()
                .filter(|edge| edge.get("target").and_then(Value::as_str) == Some(target))
                .collect()
        })
        .unwrap_or_default()
}

/// 驱动单个令牌：自动经过 start / 网关，直到 userTask 等待、join 等待或 end 结束。
async fn run_token(
    conn: &mut sqlx::PgConnection,
    instance_id: i64,
    def: &Value,
    token_id: i64,
    start_node: &str,
    vars: &Value,
    tenant: &str,
) -> Result<Value, ApiError> {
    let mut node_id = start_node.to_string();
    for _ in 0..64 {
        let Some(node) = node_of(def, &node_id) else {
            return Err(util::bad(hede_ERP_common::i18n::Locale::Zh, "bill.required"));
        };
        let node_type = node.get("type").and_then(Value::as_str).unwrap_or("");
        let edges = edges_from(def, &node_id);
        match node_type {
            "start" => {
                if let Some(edge) = edges.first() {
                    node_id = edge_target(edge);
                    move_token(conn, token_id, &node_id).await?;
                    continue;
                }
                complete_token(conn, token_id).await?;
                let status = settle_instance(conn, instance_id, &node_id, tenant).await?;
                return Ok(json!({"status": status, "nodeId": node_id}));
            }
            "exclusiveGateway" => {
                let Some(edge) = pick_edge(&edges, vars) else {
                    return Err(util::bad(
                        hede_ERP_common::i18n::Locale::Zh,
                        "bill.invalid_status",
                    ));
                };
                node_id = edge_target(edge);
                move_token(conn, token_id, &node_id).await?;
                continue;
            }
            "parallelGateway" => {
                let incoming = edges_to(def, &node_id);
                if edges.len() > 1 {
                    // 并行分支（fork）：结束当前令牌，为每条出边生成新令牌并行推进
                    complete_token(conn, token_id).await?;
                    let mut branches: Vec<Value> = Vec::new();
                    let mut any_waiting = false;
                    for edge in &edges {
                        let target = edge_target(edge);
                        let new_token = create_token(conn, tenant, instance_id, &target).await?;
                        let result = Box::pin(run_token(
                            conn, instance_id, def, new_token, &target, vars, tenant,
                        ))
                        .await?;
                        if result.get("status").and_then(Value::as_str) == Some("WAITING") {
                            any_waiting = true;
                        }
                        branches.push(result);
                    }
                    let active = count_active_tokens(conn, instance_id, tenant).await?;
                    let status = if any_waiting || active > 0 { "WAITING" } else { "COMPLETED" };
                    return Ok(json!({"status": status, "nodeId": node_id, "branches": branches}));
                }
                if incoming.len() > 1 {
                    // 并行汇聚（join）：等待全部入边令牌到达后合并为单令牌继续
                    let arrived = count_tokens_at_node(conn, instance_id, &node_id, tenant).await?;
                    if arrived < incoming.len() as i64 {
                        return Ok(json!({"status": "WAITING", "nodeId": node_id, "arrived": arrived, "expected": incoming.len()}));
                    }
                    complete_tokens_at_node(conn, instance_id, &node_id, tenant).await?;
                    if let Some(edge) = edges.first() {
                        let target = edge_target(edge);
                        let new_token = create_token(conn, tenant, instance_id, &target).await?;
                        return Box::pin(run_token(
                            conn, instance_id, def, new_token, &target, vars, tenant,
                        ))
                        .await;
                    }
                    let status = settle_instance(conn, instance_id, &node_id, tenant).await?;
                    return Ok(json!({"status": status, "nodeId": node_id}));
                }
                if let Some(edge) = edges.first() {
                    node_id = edge_target(edge);
                    move_token(conn, token_id, &node_id).await?;
                    continue;
                }
                complete_token(conn, token_id).await?;
                let status = settle_instance(conn, instance_id, &node_id, tenant).await?;
                return Ok(json!({"status": status, "nodeId": node_id}));
            }
            "intermediateCatchEvent" | "timerCatchEvent" | "timer" => {
                let Some(spec) = timer_spec_of(node) else {
                    return Err(util::bad(hede_ERP_common::i18n::Locale::Zh, "bill.required"));
                };
                let existing = util::scalar(
                    conn,
                    "SELECT due_time::text FROM wf_bpmn_timer WHERE instance_id = CAST($1 AS bigint) AND node_id = $2 \
                       AND token_id = CAST($3 AS bigint) AND kind = 'CATCH' AND status = 'PENDING' AND tenant_id = $4 ORDER BY timer_id DESC LIMIT 1",
                    &[
                        util::opt(instance_id),
                        util::opt(&node_id),
                        util::opt(token_id),
                        util::opt(tenant),
                    ],
                )
                .await?;
                let due = match existing {
                    Some(text) => text,
                    None => {
                        let new_timer_id = insert_timer_row(conn, tenant, None, Some(instance_id), &node_id, None, Some(token_id), "CATCH", &spec).await?;
                        util::scalar(
                            conn,
                            "SELECT due_time::text FROM wf_bpmn_timer WHERE timer_id = CAST($1 AS bigint)",
                            &[util::opt(new_timer_id)],
                        )
                        .await?
                        .unwrap_or_default()
                    }
                };
                util::exec(
                    conn,
                    "UPDATE wf_bpmn_instance SET current_node_id = $2 WHERE instance_id = CAST($1 AS bigint)",
                    &[util::opt(instance_id), util::opt(&node_id)],
                )
                .await?;
                return Ok(json!({"status": "WAITING", "nodeId": node_id, "timerDue": due}));
            }
            "userTask" => {
                let existing = util::scalar(
                    conn,
                    "SELECT 1::text FROM wf_bpmn_task WHERE instance_id = CAST($1 AS bigint) AND node_id = $2 AND tenant_id = $3 \
                       AND status = 'PENDING' AND token_id = CAST($4 AS bigint) LIMIT 1",
                    &[
                        util::opt(instance_id),
                        util::opt(&node_id),
                        util::opt(tenant),
                        util::opt(token_id),
                    ],
                )
                .await?;
                if existing.is_none() {
                    create_user_task(conn, instance_id, &node_id, node, tenant, Some(token_id), vars).await?;
                }
                arm_boundary_timers(conn, instance_id, def, &node_id, Some(token_id), tenant).await?;
                util::exec(
                    conn,
                    "UPDATE wf_bpmn_instance SET current_node_id = $2 WHERE instance_id = CAST($1 AS bigint)",
                    &[util::opt(instance_id), util::opt(&node_id)],
                )
                .await?;
                return Ok(json!({"status": "WAITING", "nodeId": node_id}));
            }
            _ => {
                // end 或未知类型：有出边则继续，无出边视为令牌结束
                if let Some(edge) = edges.first() {
                    node_id = edge_target(edge);
                    move_token(conn, token_id, &node_id).await?;
                    continue;
                }
                complete_token(conn, token_id).await?;
                let status = settle_instance(conn, instance_id, &node_id, tenant).await?;
                return Ok(json!({"status": status, "nodeId": node_id}));
            }
        }
    }
    Err(util::bad(
        hede_ERP_common::i18n::Locale::Zh,
        "bill.invalid_status",
    ))
}

/// 推进实例：在 start_node 创建新令牌并自动经过 start / gateway，直到 userTask 等待或 end 完成。
pub async fn advance_instance(
    conn: &mut sqlx::PgConnection,
    instance_id: i64,
    def: &Value,
    start_node: &str,
    vars: &Value,
    tenant: &str,
) -> Result<Value, ApiError> {
    let token_id = create_token(conn, tenant, instance_id, start_node).await?;
    run_token(conn, instance_id, def, token_id, start_node, vars, tenant).await
}

const INSTANCE_SELECT: &str = "SELECT row_to_json(t)::text FROM ( \
    SELECT i.instance_id, i.def_id, i.def_key, i.business_key, i.current_node_id, i.status, i.variables::text AS variables, \
           i.starter_id, i.starter_name, i.create_time, i.end_time, \
           (SELECT COUNT(*) FROM wf_bpmn_task t WHERE t.instance_id = i.instance_id AND t.status = 'PENDING') AS pending_tasks, \
           COALESCE((SELECT json_agg(json_build_object('task_id', t.task_id, 'node_id', t.node_id, 'token_id', t.token_id, 'task_name', t.task_name, \
               'assignee_id', t.assignee_id, 'assignee_role', t.assignee_role, 'assignee_name', t.assignee_name, 'status', t.status, 'decision', t.decision, \
               'comment', t.comment, 'create_time', t.create_time, 'complete_time', t.complete_time, 'due_time', t.due_time, \
               'overdue', (t.due_time IS NOT NULL AND t.due_time <= now() AND t.status = 'PENDING')) ORDER BY t.task_id) \
             FROM wf_bpmn_task t WHERE t.instance_id = i.instance_id), '[]'::json) AS tasks, \
           COALESCE((SELECT json_agg(json_build_object('token_id', tk.token_id, 'node_id', tk.node_id, 'status', tk.status, \
               'create_time', tk.create_time) ORDER BY tk.token_id) \
             FROM wf_bpmn_token tk WHERE tk.instance_id = i.instance_id AND tk.status = 'ACTIVE'), '[]'::json) AS tokens, \
           COALESCE((SELECT json_agg(json_build_object('timer_id', tm.timer_id, 'kind', tm.kind, 'node_id', tm.node_id, \
               'attached_node_id', tm.attached_node_id, 'due_time', tm.due_time, 'interval_seconds', tm.interval_seconds, \
               'repeat_remaining', tm.repeat_remaining, 'status', tm.status) ORDER BY tm.timer_id) \
             FROM wf_bpmn_timer tm WHERE tm.instance_id = i.instance_id AND tm.status = 'PENDING'), '[]'::json) AS timers \
    FROM wf_bpmn_instance i WHERE i.instance_id = CAST($1 AS bigint) AND i.tenant_id = $2) t";

async fn instance_detail(
    conn: &mut sqlx::PgConnection,
    locale: hede_ERP_common::i18n::Locale,
    instance_id: i64,
    tenant: &str,
) -> Result<Value, ApiError> {
    util::one(conn, INSTANCE_SELECT, &[util::opt(instance_id), util::opt(tenant)])
        .await?
        .ok_or_else(|| util::not_found(locale, "bill.not_found"))
}

fn parse_definition_row(row: &Value) -> Value {
    let mut out = row.clone();
    if let Some(text) = out.get("bpmn_json").and_then(Value::as_str) {
        if let Ok(parsed) = serde_json::from_str::<Value>(text) {
            out["bpmn"] = parsed;
        }
    }
    out
}

pub async fn def_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        "SELECT COUNT(*)::text FROM wf_bpmn_definition WHERE tenant_id = $1 AND del_flag = '0' \
         AND (CAST($2 AS text) IS NULL OR def_key ILIKE '%' || $2 || '%' OR name ILIKE '%' || $2 || '%')",
        &[util::opt(&auth.tenant_id), kw.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".into())
    .parse::<i64>()
    .unwrap_or(0);
    let items = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT def_id, def_key, name, version, status, create_time, bpmn_json \
         FROM wf_bpmn_definition WHERE tenant_id = $1 AND del_flag = '0' \
           AND (CAST($2 AS text) IS NULL OR def_key ILIKE '%' || $2 || '%' OR name ILIKE '%' || $2 || '%') \
         ORDER BY def_id DESC LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t",
        &[util::opt(&auth.tenant_id), kw, util::opt(page_size), util::opt((page - 1) * page_size)],
    )
    .await?;
    let items: Vec<Value> = items.iter().map(parse_definition_row).collect();
    Ok(Json(ApiEnvelope::ok(json!({"items": items, "total": total, "page": page, "page_size": page_size}))))
}

pub async fn def_create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let (Some(def_key), Some(name), Some(bpmn_json)) = (
        text_of(&body, "def_key"),
        text_of(&body, "name"),
        text_of(&body, "bpmn_json"),
    ) else {
        return Err(util::bad(locale, "bill.required"));
    };
    let parsed: Value = serde_json::from_str(&bpmn_json).map_err(|_| util::bad(locale, "bill.required"))?;
    let nodes = parsed.get("nodes").and_then(Value::as_array).cloned().unwrap_or_default();
    if nodes.is_empty() {
        return Err(util::bad(locale, "bill.required"));
    }
    let mut node_ids: HashMap<&str, ()> = HashMap::new();
    let mut start_id: Option<String> = None;
    for node in &nodes {
        let Some(id) = node.get("id").and_then(Value::as_str) else {
            return Err(util::bad(locale, "bill.required"));
        };
        if node_ids.insert(id, ()).is_some() {
            return Err(util::bad(locale, "bill.duplicate"));
        }
        if node.get("type").and_then(Value::as_str) == Some("start") && start_id.is_none() {
            start_id = Some(id.to_string());
        }
    }
    let Some(start_id) = start_id else {
        return Err(util::bad(locale, "bill.required"));
    };
    if let Some(edges) = parsed.get("edges").and_then(Value::as_array) {
        for edge in edges {
            let source = edge.get("source").and_then(Value::as_str).unwrap_or("");
            let target = edge.get("target").and_then(Value::as_str).unwrap_or("");
            if !node_ids.contains_key(source) || !node_ids.contains_key(target) {
                return Err(util::bad(locale, "bill.required"));
            }
        }
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let def_id = util::next_id(conn, "wf_bpmn_definition", "def_id").await?;
    let version_text = util::scalar(
        conn,
        "SELECT (COALESCE(MAX(version), 0) + 1)::text FROM wf_bpmn_definition WHERE tenant_id = $1 AND def_key = $2 AND del_flag = '0'",
        &[util::opt(&auth.tenant_id), util::opt(&def_key)],
    )
    .await?
    .unwrap_or_else(|| "1".into());
    let version: i64 = version_text.parse().unwrap_or(1);
    util::exec(
        conn,
        "INSERT INTO wf_bpmn_definition (def_id, tenant_id, def_key, name, version, bpmn_json, status, create_by, create_time, update_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, $3, $4, CAST($5 AS bigint), $6, 'ACTIVE', CAST($7 AS bigint), now(), now(), '0')",
        &[
            util::opt(def_id),
            util::opt(&auth.tenant_id),
            util::opt(&def_key),
            util::opt(&name),
            util::opt(version),
            util::opt(&bpmn_json),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let row = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT def_id, def_key, name, version, status, create_time, bpmn_json \
         FROM wf_bpmn_definition WHERE def_id = CAST($1 AS bigint)) t",
        &[util::opt(def_id)],
    )
    .await?
    .map(|row| parse_definition_row(&row))
    .unwrap_or(Value::Null);
    arm_start_timers(conn, &auth.tenant_id, def_id, &def_key, &parsed).await?;
    tx.commit().await?;
    let mut row = row;
    if let Some(obj) = row.as_object_mut() {
        obj.insert("startNodeId".to_string(), json!(start_id));
    }
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn def_action(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path((def_id, action)): Path<(i64, String)>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let target = match action.as_str() {
        "suspend" => "SUSPENDED",
        "activate" => "ACTIVE",
        _ => return Err(util::bad(locale, "bill.invalid_status")),
    };
    let mut conn = state.pool.acquire().await?;
    let affected = util::exec(
        &mut conn,
        "UPDATE wf_bpmn_definition SET status = $2, update_time = now() WHERE def_id = CAST($1 AS bigint) AND tenant_id = $3 AND del_flag = '0'",
        &[util::opt(def_id), util::opt(target), util::opt(&auth.tenant_id)],
    )
    .await?;
    if affected == 0 {
        return Err(util::not_found(locale, "bill.not_found"));
    }
    if target == "ACTIVE" {
        if let Some(def_row) = util::one(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT def_id, def_key, bpmn_json FROM wf_bpmn_definition WHERE def_id = CAST($1 AS bigint)) t",
            &[util::opt(def_id)],
        )
        .await?
        {
            let def_key_value = def_row.get("def_key").and_then(Value::as_str).unwrap_or("").to_string();
            let def: Value = def_row
                .get("bpmn_json")
                .and_then(Value::as_str)
                .and_then(|text| serde_json::from_str(text).ok())
                .unwrap_or_else(|| json!({"nodes": [], "edges": []}));
            arm_start_timers(&mut conn, &auth.tenant_id, def_id, &def_key_value, &def).await?;
        }
    }
    let row = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT def_id, def_key, name, version, status, create_time, bpmn_json \
         FROM wf_bpmn_definition WHERE def_id = CAST($1 AS bigint)) t",
        &[util::opt(def_id)],
    )
    .await?
    .map(|row| parse_definition_row(&row))
    .unwrap_or(Value::Null);
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn instance_start(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let def_id_input = text_of(&body, "def_id").and_then(|v| v.parse::<i64>().ok());
    let def_key_input = text_of(&body, "def_key");
    if def_id_input.is_none() && def_key_input.is_none() {
        return Err(util::bad(locale, "bill.required"));
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let def_sql = if def_id_input.is_some() {
        "SELECT row_to_json(t)::text FROM (SELECT def_id, def_key, name, version, bpmn_json FROM wf_bpmn_definition \
         WHERE def_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' AND status = 'ACTIVE') t"
    } else {
        "SELECT row_to_json(t)::text FROM (SELECT def_id, def_key, name, version, bpmn_json FROM wf_bpmn_definition \
         WHERE def_key = $1 AND tenant_id = $2 AND del_flag = '0' AND status = 'ACTIVE' ORDER BY version DESC LIMIT 1) t"
    };
    let def_key_value = def_id_input
        .map(|v| v.to_string())
        .or(def_key_input.clone())
        .unwrap_or_default();
    let Some(def_row) = util::one(
        conn,
        def_sql,
        &[util::opt(&def_key_value), util::opt(&auth.tenant_id)],
    )
    .await?
    else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    let def_id = def_row.get("def_id").and_then(util::value_as_i64).unwrap_or(0);
    let def_key = def_row.get("def_key").and_then(Value::as_str).unwrap_or("").to_string();
    let bpmn_text = def_row.get("bpmn_json").and_then(Value::as_str).unwrap_or("{}").to_string();
    let def: Value = serde_json::from_str(&bpmn_text).unwrap_or_else(|_| json!({"nodes": [], "edges": []}));
    let Some(start_node) = def.get("nodes").and_then(Value::as_array).and_then(|nodes| {
        nodes
            .iter()
            .find(|node| node.get("type").and_then(Value::as_str) == Some("start"))
            .and_then(|node| node.get("id").and_then(Value::as_str))
            .map(|id| id.to_string())
    }) else {
        return Err(util::bad(locale, "bill.required"));
    };
    let variables = body
        .get("variables")
        .cloned()
        .filter(|v| v.is_object())
        .unwrap_or_else(|| json!({}));
    let variables_text = variables.to_string();
    let business_key = text_of(&body, "business_key");
    let instance_id = util::next_id(conn, "wf_bpmn_instance", "instance_id").await?;
    util::exec(
        conn,
        "INSERT INTO wf_bpmn_instance (instance_id, tenant_id, def_id, def_key, business_key, current_node_id, status, variables, starter_id, starter_name, create_time) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, 'RUNNING', CAST($7 AS jsonb), CAST($8 AS bigint), $9, now())",
        &[
            util::opt(instance_id),
            util::opt(&auth.tenant_id),
            util::opt(def_id),
            util::opt(&def_key),
            business_key.clone(),
            util::opt(&start_node),
            util::opt(&variables_text),
            util::opt(auth.user_id),
            util::opt(&auth.user_name),
        ],
    )
    .await?;
    let _ = advance_instance(conn, instance_id, &def, &start_node, &variables, &auth.tenant_id).await?;
    let row = instance_detail(conn, locale, instance_id, &auth.tenant_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn instance_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let status = query.status();
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        "SELECT COUNT(*)::text FROM wf_bpmn_instance WHERE tenant_id = $1 \
         AND (CAST($2 AS text) IS NULL OR business_key ILIKE '%' || $2 || '%' OR def_key ILIKE '%' || $2 || '%') \
         AND (CAST($3 AS text) IS NULL OR status = $3)",
        &[util::opt(&auth.tenant_id), kw.clone(), status.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".into())
    .parse::<i64>()
    .unwrap_or(0);
    let items = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT instance_id, def_id, def_key, business_key, current_node_id, status, \
               variables::text AS variables, starter_name, create_time, end_time, \
               (SELECT COUNT(*) FROM wf_bpmn_task t WHERE t.instance_id = wf_bpmn_instance.instance_id AND t.status = 'PENDING') AS pending_tasks \
         FROM wf_bpmn_instance WHERE tenant_id = $1 \
           AND (CAST($2 AS text) IS NULL OR business_key ILIKE '%' || $2 || '%' OR def_key ILIKE '%' || $2 || '%') \
           AND (CAST($3 AS text) IS NULL OR status = $3) \
         ORDER BY instance_id DESC LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) t",
        &[
            util::opt(&auth.tenant_id),
            kw,
            status,
            util::opt(page_size),
            util::opt((page - 1) * page_size),
        ],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({"items": items, "total": total, "page": page, "page_size": page_size}))))
}

pub async fn instance_get(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(instance_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let row = instance_detail(&mut conn, locale, instance_id, &auth.tenant_id).await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn instance_terminate(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(instance_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let exists = util::scalar(
        conn,
        "SELECT 1::text FROM wf_bpmn_instance WHERE instance_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(instance_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    if exists.is_none() {
        return Err(util::not_found(locale, "bill.not_found"));
    }
    finish_instance(conn, instance_id, "TERMINATED", &auth.tenant_id).await?;
    util::exec(
        conn,
        "UPDATE wf_bpmn_task SET status = 'CANCELLED', complete_time = now() \
         WHERE instance_id = CAST($1 AS bigint) AND status = 'PENDING' AND tenant_id = $2",
        &[util::opt(instance_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    complete_instance_tokens(conn, instance_id, &auth.tenant_id).await?;
    let row = instance_detail(conn, locale, instance_id, &auth.tenant_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn task_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let status = query.status();
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        "SELECT COUNT(*)::text FROM wf_bpmn_task t WHERE t.tenant_id = $1 \
         AND (CAST($2 AS text) IS NULL OR COALESCE(t.task_name, '') ILIKE '%' || $2 || '%' OR COALESCE(t.assignee_role, '') ILIKE '%' || $2 || '%' OR COALESCE(t.assignee_name, '') ILIKE '%' || $2 || '%') \
         AND (CAST($3 AS text) IS NULL OR t.status = $3)",
        &[util::opt(&auth.tenant_id), kw.clone(), status.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".into())
    .parse::<i64>()
    .unwrap_or(0);
    let items = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT t.task_id, t.instance_id, i.business_key, i.def_key, t.node_id, t.task_name, \
               t.assignee_id, t.assignee_role, t.assignee_name, t.status, t.decision, t.comment, t.create_time, t.complete_time, \
               t.due_time, (t.due_time IS NOT NULL AND t.due_time <= now() AND t.status = 'PENDING') AS overdue \
         FROM wf_bpmn_task t JOIN wf_bpmn_instance i ON i.instance_id = t.instance_id \
         WHERE t.tenant_id = $1 \
           AND (CAST($2 AS text) IS NULL OR COALESCE(t.task_name, '') ILIKE '%' || $2 || '%' OR COALESCE(t.assignee_role, '') ILIKE '%' || $2 || '%' OR COALESCE(t.assignee_name, '') ILIKE '%' || $2 || '%') \
           AND (CAST($3 AS text) IS NULL OR t.status = $3) \
         ORDER BY t.task_id DESC LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) t",
        &[
            util::opt(&auth.tenant_id),
            kw,
            status,
            util::opt(page_size),
            util::opt((page - 1) * page_size),
        ],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({"items": items, "total": total, "page": page, "page_size": page_size}))))
}

pub async fn task_complete(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(task_id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let decision = text_of(&body, "decision")
        .unwrap_or_else(|| "APPROVE".to_string())
        .to_uppercase();
    if decision != "APPROVE" && decision != "REJECT" {
        return Err(util::bad(locale, "bill.invalid_status"));
    }
    let comment = text_of(&body, "comment");
    let extra_vars = body.get("variables").cloned().filter(|v| v.is_object());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(task_row) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT t.task_id, t.instance_id, t.node_id, t.token_id, t.status, i.def_id, i.status AS instance_status, \
             i.current_node_id, i.variables::text AS variables \
         FROM wf_bpmn_task t JOIN wf_bpmn_instance i ON i.instance_id = t.instance_id \
         WHERE t.task_id = CAST($1 AS bigint) AND t.tenant_id = $2) t",
        &[util::opt(task_id), util::opt(&auth.tenant_id)],
    )
    .await?
    else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    if task_row.get("status").and_then(Value::as_str) != Some("PENDING") {
        return Err(util::bad(locale, "bill.invalid_status"));
    }
    if task_row.get("instance_status").and_then(Value::as_str) != Some("RUNNING") {
        return Err(util::bad(locale, "bill.invalid_status"));
    }
    let instance_id = task_row.get("instance_id").and_then(util::value_as_i64).unwrap_or(0);
    let node_id = task_row.get("node_id").and_then(Value::as_str).unwrap_or("").to_string();
    let def_id = task_row.get("def_id").and_then(util::value_as_i64).unwrap_or(0);
    let token_id = task_row.get("token_id").and_then(util::value_as_i64);
    let mut vars: Value = task_row
        .get("variables")
        .and_then(Value::as_str)
        .and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or_else(|| json!({}));
    if let Some(extra) = &extra_vars {
        if let (Some(base), Some(add)) = (vars.as_object_mut(), extra.as_object()) {
            for (key, value) in add {
                base.insert(key.clone(), value.clone());
            }
        }
    }
    if let Some(obj) = vars.as_object_mut() {
        obj.insert("decision".to_string(), json!(decision));
    }
    let some_def = util::scalar(
        conn,
        "SELECT bpmn_json::text FROM wf_bpmn_definition WHERE def_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(def_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    let def: Value = some_def
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_else(|| json!({"nodes": [], "edges": []}));
    // Day 14：表单必填校验（节点 requiredVars 数组，合并请求变量后必须非空；驳回不校验）
    if decision != "REJECT" {
        if let Some(node) = node_of(&def, &node_id) {
            if let Some(required) = node.get("requiredVars").and_then(Value::as_array) {
                for key in required.iter().filter_map(Value::as_str) {
                    let present = match vars.get(key) {
                        None | Some(Value::Null) => false,
                        Some(Value::String(text)) => !text.trim().is_empty(),
                        Some(Value::Array(items)) => !items.is_empty(),
                        Some(Value::Object(map)) => !map.is_empty(),
                        Some(_) => true,
                    };
                    if !present {
                        return Err(util::bad(locale, "wf.form_required"));
                    }
                }
            }
        }
    }
    util::exec(
        conn,
        "UPDATE wf_bpmn_task SET status = 'COMPLETED', decision = $2, comment = $3, complete_time = now(), complete_by = CAST($4 AS bigint) \
         WHERE task_id = CAST($1 AS bigint)",
        &[util::opt(task_id), util::opt(&decision), comment.clone(), util::opt(auth.user_id)],
    )
    .await?;
    let vars_text = vars.to_string();
    util::exec(
        conn,
        "UPDATE wf_bpmn_instance SET variables = CAST($2 AS jsonb) WHERE instance_id = CAST($1 AS bigint)",
        &[util::opt(instance_id), util::opt(&vars_text)],
    )
    .await?;
    let edges = edges_from(&def, &node_id);
    if decision == "REJECT" {
        cancel_boundary_timers(conn, instance_id, &node_id, &auth.tenant_id).await?;
        // 驳回：优先走带 decision 条件的驳回边；否则立即终止实例并取消同实例所有待办（含会签未完成任务）
        let mut reject_next: Option<String> = None;
        for edge in &edges {
            let cond = edge.get("condition").and_then(Value::as_str).unwrap_or("").trim();
            if cond.to_lowercase().contains("decision") && eval_condition(cond, &vars) {
                reject_next = Some(edge_target(edge));
                break;
            }
        }
        match reject_next {
            Some(next) if !next.is_empty() => {
                util::exec(
                    conn,
                    "UPDATE wf_bpmn_task SET status = 'CANCELLED', complete_time = now() \
                     WHERE instance_id = CAST($1 AS bigint) AND node_id = $2 AND status = 'PENDING' AND tenant_id = $3",
                    &[util::opt(instance_id), util::opt(&node_id), util::opt(&auth.tenant_id)],
                )
                .await?;
                if let Some(tid) = token_id {
                    move_token(conn, tid, &next).await?;
                    let _ = run_token(conn, instance_id, &def, tid, &next, &vars, &auth.tenant_id).await?;
                } else {
                    let _ = advance_instance(conn, instance_id, &def, &next, &vars, &auth.tenant_id).await?;
                }
            }
            _ => {
                finish_instance(conn, instance_id, "TERMINATED", &auth.tenant_id).await?;
                util::exec(
                    conn,
                    "UPDATE wf_bpmn_task SET status = 'CANCELLED', complete_time = now() \
                     WHERE instance_id = CAST($1 AS bigint) AND status = 'PENDING' AND tenant_id = $2",
                    &[util::opt(instance_id), util::opt(&auth.tenant_id)],
                )
                .await?;
                complete_instance_tokens(conn, instance_id, &auth.tenant_id).await?;
            }
        }
        let row = instance_detail(conn, locale, instance_id, &auth.tenant_id).await?;
        tx.commit().await?;
        return Ok(Json(ApiEnvelope::ok(json!({"status": row.get("status"), "instance": row}))));
    }
    let pending = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM wf_bpmn_task WHERE instance_id = CAST($1 AS bigint) AND node_id = $2 AND status = 'PENDING' AND tenant_id = $3",
        &[util::opt(instance_id), util::opt(&node_id), util::opt(&auth.tenant_id)],
    )
    .await?
    .and_then(|text| text.parse::<i64>().ok())
    .unwrap_or(0);
    if pending > 0 {
        let row = instance_detail(conn, locale, instance_id, &auth.tenant_id).await?;
        tx.commit().await?;
        return Ok(Json(ApiEnvelope::ok(json!({"status": "WAITING", "countersignPending": pending, "instance": row}))));
    }
    cancel_boundary_timers(conn, instance_id, &node_id, &auth.tenant_id).await?;
    match pick_edge(&edges, &vars).map(edge_target) {
        Some(next) if !next.is_empty() => {
            if let Some(tid) = token_id {
                move_token(conn, tid, &next).await?;
                let _ = run_token(conn, instance_id, &def, tid, &next, &vars, &auth.tenant_id).await?;
            } else {
                let _ = advance_instance(conn, instance_id, &def, &next, &vars, &auth.tenant_id).await?;
            }
        }
        _ => {
            if let Some(tid) = token_id {
                complete_token(conn, tid).await?;
            }
            util::exec(
                conn,
                "UPDATE wf_bpmn_instance SET current_node_id = $2 WHERE instance_id = CAST($1 AS bigint)",
                &[util::opt(instance_id), util::opt(&node_id)],
            )
            .await?;
            let _ = settle_instance(conn, instance_id, &node_id, &auth.tenant_id).await?;
        }
    }
    let row = instance_detail(conn, locale, instance_id, &auth.tenant_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"status": row.get("status"), "instance": row}))))
}

async fn mark_timer_fired(conn: &mut sqlx::PgConnection, timer_id: i64) -> Result<(), sqlx::Error> {
    util::exec(
        conn,
        "UPDATE wf_bpmn_timer SET status = 'FIRED', fire_time = now() WHERE timer_id = CAST($1 AS bigint)",
        &[util::opt(timer_id)],
    )
    .await?;
    Ok(())
}

/// 定时边界事件扫描（POST /api/v1/erp/wf/bpmn/timers/run，以及后台调度 worker 复用）
/// 扫描已到期（due_time <= now）的 PENDING 任务：若任务节点存在 `event: "timer"` 的出边，
/// 则取消该节点全部待办并沿定时边推进令牌/创建超时分支任务；否则仅作为逾期任务返回。
/// `tenant_id = None` 时扫描全部租户（供后台定时 worker 使用）。
pub async fn run_due_timers(
    pool: &sqlx::PgPool,
    tenant_id: Option<&str>,
) -> Result<Value, ApiError> {
    let mut tx = pool.begin().await?;
    let conn = &mut *tx;
    let rows = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT t.task_id, t.instance_id, t.node_id, t.token_id, t.tenant_id, t.due_time::text AS due_time, \
                   i.variables::text AS variables, x.bpmn_json::text AS bpmn_json \
            FROM wf_bpmn_task t \
            JOIN wf_bpmn_instance i ON i.instance_id = t.instance_id \
            JOIN wf_bpmn_definition x ON x.def_id = i.def_id \
            WHERE (CAST($1 AS text) IS NULL OR t.tenant_id = $1) \
              AND t.status = 'PENDING' AND i.status = 'RUNNING' AND i.tenant_id = t.tenant_id \
              AND t.due_time IS NOT NULL AND t.due_time <= now() \
            ORDER BY t.task_id \
            FOR UPDATE OF t SKIP LOCKED) t",
        &[tenant_id.map(str::to_string)],
    )
    .await?;
    let mut escalated: Vec<Value> = Vec::new();
    let mut overdue: Vec<Value> = Vec::new();
    for row in &rows {
        let row_tenant = row
            .get("tenant_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let task_id = row.get("task_id").and_then(util::value_as_i64).unwrap_or(0);
        let still_pending = util::scalar(
            conn,
            "SELECT 1::text FROM wf_bpmn_task WHERE task_id = CAST($1 AS bigint) AND status = 'PENDING' LIMIT 1",
            &[util::opt(task_id)],
        )
        .await?;
        if still_pending.is_none() {
            continue;
        }
        let instance_id = row.get("instance_id").and_then(util::value_as_i64).unwrap_or(0);
        let node_id = row.get("node_id").and_then(Value::as_str).unwrap_or("").to_string();
        let token_id = row.get("token_id").and_then(util::value_as_i64);
        let vars: Value = row
            .get("variables")
            .and_then(Value::as_str)
            .and_then(|text| serde_json::from_str(text).ok())
            .unwrap_or_else(|| json!({}));
        let def: Value = row
            .get("bpmn_json")
            .and_then(Value::as_str)
            .and_then(|text| serde_json::from_str(text).ok())
            .unwrap_or_else(|| json!({"nodes": [], "edges": []}));
        let edges = edges_from(&def, &node_id);
        let timer_edge = edges.iter().find(|edge| {
            edge.get("event")
                .and_then(Value::as_str)
                .map(|value| value.eq_ignore_ascii_case("timer"))
                .unwrap_or(false)
        });
        match timer_edge {
            Some(edge) if !edge_target(edge).is_empty() => {
                let next = edge_target(edge);
                util::exec(
                    conn,
                    "UPDATE wf_bpmn_task SET status = 'CANCELLED', decision = 'TIMEOUT', complete_time = now() \
                     WHERE instance_id = CAST($1 AS bigint) AND node_id = $2 AND status = 'PENDING' AND tenant_id = $3",
                    &[util::opt(instance_id), util::opt(&node_id), util::opt(&row_tenant)],
                )
                .await?;
                if let Some(tid) = token_id {
                    move_token(conn, tid, &next).await?;
                    let _ = run_token(conn, instance_id, &def, tid, &next, &vars, &row_tenant).await?;
                } else {
                    let _ = advance_instance(conn, instance_id, &def, &next, &vars, &row_tenant).await?;
                }
                escalated.push(json!({
                    "taskId": task_id,
                    "instanceId": instance_id,
                    "nodeId": node_id,
                    "nextNodeId": next,
                    "tenantId": row_tenant,
                }));
            }
            _ => {
                overdue.push(json!({
                    "taskId": task_id,
                    "instanceId": instance_id,
                    "nodeId": node_id,
                    "dueTime": row.get("due_time"),
                    "tenantId": row_tenant,
                }));
            }
        }
    }
    // Day 104：定时启动事件登记——确保全部 ACTIVE 定义的 timer start 节点都有 START 定时器
    let defs = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT def_id, tenant_id, def_key, bpmn_json FROM wf_bpmn_definition \
         WHERE del_flag = '0' AND status = 'ACTIVE' AND (CAST($1 AS text) IS NULL OR tenant_id = $1)) t",
        &[tenant_id.map(str::to_string)],
    )
    .await?;
    for d in &defs {
        let d_tenant = d.get("tenant_id").and_then(Value::as_str).unwrap_or("000000").to_string();
        let d_id = d.get("def_id").and_then(util::value_as_i64).unwrap_or(0);
        let d_key = d.get("def_key").and_then(Value::as_str).unwrap_or("").to_string();
        let d_def: Value = d
            .get("bpmn_json")
            .and_then(Value::as_str)
            .and_then(|text| serde_json::from_str(text).ok())
            .unwrap_or_else(|| json!({"nodes": [], "edges": []}));
        arm_start_timers(conn, &d_tenant, d_id, &d_key, &d_def).await?;
    }

    // Day 104：中间定时捕获 / 边界事件节点 / 定时启动事件（wf_bpmn_timer）
    let timer_rows = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT timer_id, tenant_id, def_id, instance_id, node_id, attached_node_id, token_id, kind, interval_seconds, repeat_remaining, due_time::text AS due_time \
           FROM wf_bpmn_timer WHERE (CAST($1 AS text) IS NULL OR tenant_id = $1) AND status = 'PENDING' AND due_time <= now() \
           ORDER BY timer_id FOR UPDATE SKIP LOCKED) t",
        &[tenant_id.map(str::to_string)],
    )
    .await?;
    let mut fired: Vec<Value> = Vec::new();
    for trow in &timer_rows {
        let t_tenant = trow.get("tenant_id").and_then(Value::as_str).unwrap_or("").to_string();
        let timer_id = trow.get("timer_id").and_then(util::value_as_i64).unwrap_or(0);
        let kind = trow.get("kind").and_then(Value::as_str).unwrap_or("").to_string();
        let node_id = trow.get("node_id").and_then(Value::as_str).unwrap_or("").to_string();
        let attached = trow.get("attached_node_id").and_then(Value::as_str).unwrap_or("").to_string();
        let token_id = trow.get("token_id").and_then(util::value_as_i64);
        let instance_id = trow.get("instance_id").and_then(util::value_as_i64);
        let def_id_col = trow.get("def_id").and_then(util::value_as_i64);
        let interval = trow.get("interval_seconds").and_then(util::value_as_i64);
        let repeat = trow.get("repeat_remaining").and_then(util::value_as_i64);
        let more = repeat == Some(-1) || repeat.map(|n| n > 1).unwrap_or(false);
        let rearm_sql = "UPDATE wf_bpmn_timer SET repeat_remaining = CASE WHEN repeat_remaining = -1 THEN -1 ELSE repeat_remaining - 1 END, \
             due_time = due_time + (CAST($2 AS bigint) * interval '1 second') WHERE timer_id = CAST($1 AS bigint)";

        if kind == "START" {
            let Some(def_id) = def_id_col else {
                util::exec(conn, "UPDATE wf_bpmn_timer SET status = 'CANCELLED' WHERE timer_id = CAST($1 AS bigint)", &[util::opt(timer_id)]).await?;
                continue;
            };
            let Some(def_row) = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT def_id, def_key, status, del_flag, bpmn_json FROM wf_bpmn_definition WHERE def_id = CAST($1 AS bigint)) t",
                &[util::opt(def_id)],
            )
            .await?
            else {
                util::exec(conn, "UPDATE wf_bpmn_timer SET status = 'CANCELLED' WHERE timer_id = CAST($1 AS bigint)", &[util::opt(timer_id)]).await?;
                continue;
            };
            if def_row.get("del_flag").and_then(Value::as_str) == Some("1") {
                util::exec(conn, "UPDATE wf_bpmn_timer SET status = 'CANCELLED' WHERE timer_id = CAST($1 AS bigint)", &[util::opt(timer_id)]).await?;
                continue;
            }
            if def_row.get("status").and_then(Value::as_str) != Some("ACTIVE") {
                continue;
            }
            let def_key = def_row.get("def_key").and_then(Value::as_str).unwrap_or("").to_string();
            let def: Value = def_row
                .get("bpmn_json")
                .and_then(Value::as_str)
                .and_then(|text| serde_json::from_str(text).ok())
                .unwrap_or_else(|| json!({"nodes": [], "edges": []}));
            let variables = node_of(&def, &node_id)
                .and_then(|node| node.get("variables"))
                .filter(|value| value.is_object())
                .cloned()
                .unwrap_or_else(|| json!({}));
            let variables_text = variables.to_string();
            let new_instance_id = util::next_id(conn, "wf_bpmn_instance", "instance_id").await?;
            util::exec(
                conn,
                "INSERT INTO wf_bpmn_instance (instance_id, tenant_id, def_id, def_key, current_node_id, status, variables, starter_name, create_time) \
                 VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, 'RUNNING', CAST($6 AS jsonb), 'timer', now())",
                &[
                    util::opt(new_instance_id),
                    util::opt(&t_tenant),
                    util::opt(def_id),
                    util::opt(&def_key),
                    util::opt(&node_id),
                    util::opt(&variables_text),
                ],
            )
            .await?;
            let _ = advance_instance(conn, new_instance_id, &def, &node_id, &variables, &t_tenant).await;
            if more && interval.unwrap_or(0) > 0 {
                util::exec(conn, rearm_sql, &[util::opt(timer_id), interval.map(|v| v.to_string())]).await?;
            } else {
                mark_timer_fired(conn, timer_id).await?;
            }
            fired.push(json!({
                "timerId": timer_id,
                "kind": "START",
                "instanceId": new_instance_id,
                "nodeId": node_id,
                "defKey": def_key,
                "rearmed": more,
                "tenantId": t_tenant,
            }));
            continue;
        }

        let Some(instance_id) = instance_id else {
            util::exec(conn, "UPDATE wf_bpmn_timer SET status = 'CANCELLED' WHERE timer_id = CAST($1 AS bigint)", &[util::opt(timer_id)]).await?;
            continue;
        };
        let Some(inst) = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT i.status, i.variables::text AS variables, x.bpmn_json::text AS bpmn_json \
             FROM wf_bpmn_instance i LEFT JOIN wf_bpmn_definition x ON x.def_id = i.def_id WHERE i.instance_id = CAST($1 AS bigint)) t",
            &[util::opt(instance_id)],
        )
        .await?
        else {
            util::exec(conn, "UPDATE wf_bpmn_timer SET status = 'CANCELLED' WHERE timer_id = CAST($1 AS bigint)", &[util::opt(timer_id)]).await?;
            continue;
        };
        if inst.get("status").and_then(Value::as_str) != Some("RUNNING") {
            util::exec(conn, "UPDATE wf_bpmn_timer SET status = 'CANCELLED' WHERE timer_id = CAST($1 AS bigint)", &[util::opt(timer_id)]).await?;
            continue;
        }
        let def: Value = inst
            .get("bpmn_json")
            .and_then(Value::as_str)
            .and_then(|text| serde_json::from_str(text).ok())
            .unwrap_or_else(|| json!({"nodes": [], "edges": []}));
        let vars: Value = inst
            .get("variables")
            .and_then(Value::as_str)
            .and_then(|text| serde_json::from_str(text).ok())
            .unwrap_or_else(|| json!({}));

        if kind == "BOUNDARY" {
            util::exec(
                conn,
                "UPDATE wf_bpmn_task SET status = 'CANCELLED', decision = 'TIMEOUT', complete_time = now() \
                 WHERE instance_id = CAST($1 AS bigint) AND node_id = $2 AND status = 'PENDING' AND tenant_id = $3",
                &[util::opt(instance_id), util::opt(&attached), util::opt(&t_tenant)],
            )
            .await?;
            mark_timer_fired(conn, timer_id).await?;
            let mut advanced = false;
            if let Some(tid) = token_id {
                let active = util::scalar(conn, "SELECT 1::text FROM wf_bpmn_token WHERE token_id = CAST($1 AS bigint) AND status = 'ACTIVE'", &[util::opt(tid)]).await?;
                if active.is_some() {
                    move_token(conn, tid, &node_id).await?;
                    let _ = run_token(conn, instance_id, &def, tid, &node_id, &vars, &t_tenant).await;
                    advanced = true;
                }
            }
            if !advanced {
                let _ = advance_instance(conn, instance_id, &def, &node_id, &vars, &t_tenant).await;
            }
            fired.push(json!({
                "timerId": timer_id,
                "kind": "BOUNDARY",
                "instanceId": instance_id,
                "nodeId": node_id,
                "attachedNodeId": attached,
                "tenantId": t_tenant,
            }));
            continue;
        }

        // CATCH：中间定时捕获事件
        if more && interval.unwrap_or(0) > 0 {
            util::exec(conn, rearm_sql, &[util::opt(timer_id), interval.map(|v| v.to_string())]).await?;
            fired.push(json!({
                "timerId": timer_id,
                "kind": "CATCH",
                "instanceId": instance_id,
                "nodeId": node_id,
                "rearmed": true,
                "tenantId": t_tenant,
            }));
            continue;
        }
        mark_timer_fired(conn, timer_id).await?;
        let edges = edges_from(&def, &node_id);
        let target = pick_edge(&edges, &vars).map(edge_target).unwrap_or_default();
        if !target.is_empty() {
            let mut advanced = false;
            if let Some(tid) = token_id {
                let active = util::scalar(conn, "SELECT 1::text FROM wf_bpmn_token WHERE token_id = CAST($1 AS bigint) AND status = 'ACTIVE'", &[util::opt(tid)]).await?;
                if active.is_some() {
                    move_token(conn, tid, &target).await?;
                    let _ = run_token(conn, instance_id, &def, tid, &target, &vars, &t_tenant).await;
                    advanced = true;
                }
            }
            if !advanced {
                let _ = advance_instance(conn, instance_id, &def, &target, &vars, &t_tenant).await;
            }
        } else {
            if let Some(tid) = token_id {
                let _ = complete_token(conn, tid).await;
            }
            let _ = settle_instance(conn, instance_id, &node_id, &t_tenant).await;
        }
        fired.push(json!({
            "timerId": timer_id,
            "kind": "CATCH",
            "instanceId": instance_id,
            "nodeId": node_id,
            "nextNodeId": target,
            "tenantId": t_tenant,
        }));
    }
    tx.commit().await?;
    Ok(json!({
        "checked": rows.len(),
        "escalated": escalated,
        "overdue": overdue,
        "timerChecked": timer_rows.len(),
        "fired": fired,
    }))
}

pub async fn timer_run(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let result = run_due_timers(&state.pool, Some(&auth.tenant_id)).await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

#[derive(Debug, serde::Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TimerQuery {
    lang: Option<String>,
    page: Option<i64>,
    page_size: Option<i64>,
    status: Option<String>,
    kind: Option<String>,
    instance_id: Option<i64>,
}

/// Day 104：定时器台账查询（GET /api/v1/erp/wf/bpmn/timers）。
pub async fn timer_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<TimerQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).clamp(1, 200);
    let status = query.status.as_deref().map(str::trim).filter(|v| !v.is_empty()).map(|v| v.to_uppercase());
    let kind = query.kind.as_deref().map(str::trim).filter(|v| !v.is_empty()).map(|v| v.to_uppercase());
    let instance_param = query.instance_id.map(|v| v.to_string());
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        "SELECT COUNT(*)::text FROM wf_bpmn_timer WHERE tenant_id = $1 \
           AND (CAST($2 AS text) IS NULL OR status = $2) \
           AND (CAST($3 AS text) IS NULL OR kind = $3) \
           AND (CAST($4 AS bigint) IS NULL OR instance_id = CAST($4 AS bigint))",
        &[util::opt(&auth.tenant_id), status.clone(), kind.clone(), instance_param.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".into())
    .parse::<i64>()
    .unwrap_or(0);
    let items = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT timer_id, tenant_id, def_id, instance_id, node_id, attached_node_id, token_id, kind, \
               due_time, interval_seconds, repeat_remaining, status, create_time, fire_time, \
               (due_time <= now() AND status = 'PENDING') AS overdue \
         FROM wf_bpmn_timer WHERE tenant_id = $1 \
           AND (CAST($2 AS text) IS NULL OR status = $2) \
           AND (CAST($3 AS text) IS NULL OR kind = $3) \
           AND (CAST($4 AS bigint) IS NULL OR instance_id = CAST($4 AS bigint)) \
         ORDER BY timer_id DESC LIMIT CAST($5 AS bigint) OFFSET CAST($6 AS bigint)) t",
        &[
            util::opt(&auth.tenant_id),
            status,
            kind,
            instance_param,
            util::opt(page_size),
            util::opt((page - 1) * page_size),
        ],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({"items": items, "total": total, "page": page, "page_size": page_size}))))
}

/// Day 14：销售订单提交审批（创建 business_key = "SO:{so_id}" 的 BPMN 实例并占位 select_flow_id）。
pub async fn start_approval_for_order(
    pool: &sqlx::PgPool,
    tenant: &str,
    user_id: i64,
    user_name: &str,
    so_id: i64,
    def_key: &str,
    mut variables: Value,
    locale: hede_ERP_common::i18n::Locale,
) -> Result<Value, ApiError> {
    let mut tx = pool.begin().await?;
    let conn = &mut *tx;
    let Some(order) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT so_id, so_no, order_status, select_flow_id, total_amount::text AS total_amount \
         FROM so_sales_order_header WHERE so_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(so_id), util::opt(tenant)],
    )
    .await?
    else {
        return Err(util::not_found(locale, "so.not_found"));
    };
    let status = order.get("order_status").and_then(Value::as_str).unwrap_or("");
    if status != "DRAFT" {
        return Err(util::bad(locale, "so.action_not_allowed"));
    }
    if order.get("select_flow_id").map(|value| !value.is_null()).unwrap_or(false) {
        return Err(util::bad(locale, "so.approval_pending"));
    }
    let Some(def_row) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT def_id, def_key, bpmn_json FROM wf_bpmn_definition \
         WHERE def_key = $1 AND tenant_id = $2 AND del_flag = '0' AND status = 'ACTIVE' ORDER BY version DESC LIMIT 1) t",
        &[util::opt(def_key), util::opt(tenant)],
    )
    .await?
    else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    let def_id = def_row.get("def_id").and_then(util::value_as_i64).unwrap_or(0);
    let def_key_value = def_row.get("def_key").and_then(Value::as_str).unwrap_or(def_key).to_string();
    let bpmn_text = def_row.get("bpmn_json").and_then(Value::as_str).unwrap_or("{}").to_string();
    let def: Value = serde_json::from_str(&bpmn_text).unwrap_or_else(|_| json!({"nodes": [], "edges": []}));
    let Some(start_node) = def.get("nodes").and_then(Value::as_array).and_then(|nodes| {
        nodes
            .iter()
            .find(|node| node.get("type").and_then(Value::as_str) == Some("start"))
            .and_then(|node| node.get("id").and_then(Value::as_str))
            .map(|id| id.to_string())
    }) else {
        return Err(util::bad(locale, "bill.required"));
    };
    if !variables.is_object() {
        variables = json!({});
    }
    if let Some(obj) = variables.as_object_mut() {
        obj.entry("soId".to_string()).or_insert(json!(so_id));
        obj.entry("soNo".to_string()).or_insert(json!(order.get("so_no")));
        if let Some(total) = order
            .get("total_amount")
            .and_then(Value::as_str)
            .and_then(|text| text.parse::<f64>().ok())
        {
            obj.entry("amount".to_string()).or_insert(json!(total));
        }
    }
    let variables_text = variables.to_string();
    let business_key = format!("SO:{so_id}");
    let instance_id = util::next_id(conn, "wf_bpmn_instance", "instance_id").await?;
    util::exec(
        conn,
        "INSERT INTO wf_bpmn_instance (instance_id, tenant_id, def_id, def_key, business_key, current_node_id, status, variables, starter_id, starter_name, create_time) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, 'RUNNING', CAST($7 AS jsonb), CAST($8 AS bigint), $9, now())",
        &[
            util::opt(instance_id),
            util::opt(tenant),
            util::opt(def_id),
            util::opt(&def_key_value),
            util::opt(&business_key),
            util::opt(&start_node),
            util::opt(&variables_text),
            util::opt(user_id),
            util::opt(user_name),
        ],
    )
    .await?;
    let _ = advance_instance(conn, instance_id, &def, &start_node, &variables, tenant).await?;
    let current_status = util::scalar(
        conn,
        "SELECT status::text FROM wf_bpmn_instance WHERE instance_id = CAST($1 AS bigint)",
        &[util::opt(instance_id)],
    )
    .await?;
    if current_status.as_deref() == Some("RUNNING") {
        util::exec(
            conn,
            "UPDATE so_sales_order_header SET select_flow_id = CAST($1 AS bigint), update_time = now() \
             WHERE so_id = CAST($2 AS bigint) AND tenant_id = $3 AND del_flag = '0'",
            &[util::opt(instance_id), util::opt(so_id), util::opt(tenant)],
        )
        .await?;
    }
    let row = instance_detail(conn, locale, instance_id, tenant).await?;
    tx.commit().await?;
    Ok(row)
}
