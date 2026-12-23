//! Day 41 / Batch T2-3：轻量兜底与只读承接升级为「通用真实表 CRUD」。
//!
//! 覆盖范围：mes（eq/pro/qc/sop/tg/lt/ncr/dhr/spc/dc/release/flash）、
//! iot（video/product/command/alertRule/deviceTag/deviceGroup/firmware/forwardRule/event/simulation）、
//! ai（mcp/token-usage/application/chat/assistant/memory/quality/sql-example/config 及 T3 资源）、
//! im/app、system（area/autocode/client/social + 用户/角色等）、resource/oss、monitor、pay。
//!
//! 行为：
//! - GET 列表：按 tenant_id / del_flag 过滤，支持 keyword、pageNum/pageSize，返回 `{items,total,pageNum,pageSize}`；
//! - GET 详情：按主键查真实行，不存在返回 null；
//! - POST：body 字段 ∩ 表列 做 INSERT，自动补 tenant_id / del_flag / create_time / update_time / 主键；
//! - PUT/PATCH：按主键 UPDATE；
//! - DELETE：有 del_flag 则软删，否则硬删；
//! - 动作型子路径（approve/send/export/统计等）仍返回 None，由 cover 兜底处理。

use std::collections::HashMap;

use axum::Json;
use serde_json::{json, Value};
use sqlx::{PgConnection, Row};

use hede_ERP_common::{ApiEnvelope, AppError};

use crate::error::{ApiError, ApiResult};
use crate::erp::util;
use crate::rbac::AuthContext;
use crate::routes::AppState;

struct Hit {
    table: &'static str,
    consumed: usize,
    filter: Option<(&'static str, String)>,
    read_only: bool,
}

fn hit(table: &'static str, consumed: usize) -> Option<Hit> {
    Some(Hit { table, consumed, filter: None, read_only: false })
}

fn hit_ro(table: &'static str, consumed: usize, col: &'static str, val: &str) -> Option<Hit> {
    Some(Hit { table, consumed, filter: Some((col, val.to_string())), read_only: true })
}

fn resolve(module: &str, segs: &[&str]) -> Option<Hit> {
    match module {
        "mes" => mes_hit(segs),
        "iot" => iot_hit(segs),
        "ai" => ai_hit(segs),
        "im" => im_hit(segs),
        "system" => system_hit(segs),
        "resource" => resource_hit(segs),
        "monitor" => monitor_hit(segs),
        "pay" => pay_hit(segs),
        _ => None,
    }
}

fn mes_hit(segs: &[&str]) -> Option<Hit> {
    let g = *segs.first()?;
    if g == "dhr" {
        return match segs.get(1) {
            Some(&"section") => hit("dhr_section", 2),
            _ => hit("dhr_record", 1),
        };
    }
    let r = *segs.get(1)?;
    match (g, r) {
        ("eq", "health") => hit("eq_health_record", 2),
        ("eq", "incident") => hit("eq_equipment_incident", 2),
        ("eq", "maintenance-plan") => hit("eq_maintenance_plan", 2),
        ("eq", "maintenance-record") => hit("eq_maintenance_record", 2),
        ("eq", "oee") => hit("eq_oee_record", 2),
        ("eq", "patrol") => match segs.get(2) {
            Some(&"route") => hit("eq_patrol_route", 3),
            Some(&"task") => hit("eq_patrol_task", 3),
            _ => None,
        },
        ("eq", "repair-spare") => hit("eq_repair_spare", 2),
        ("eq", "repair") => hit("eq_repair", 2),
        ("eq", "spare-part") => hit("eq_spare_part", 2),
        ("eq", "spare-return") => hit("eq_spare_return", 2),
        ("eq", "spare-stock-log") => hit("eq_spare_stock_log", 2),
        ("eq", "binding") => hit("eq_iot_binding", 2),
        ("eq", "recovery") => hit("eq_equipment_recovery_audit", 2),
        ("eq", "inspection") => hit("eq_inspection_record", 2),
        ("eq", "cycle-standard") => hit("eq_cycle_standard_v2", 2),
        ("eq", "equipment") => hit("eq_equipment", 2),
        ("pro", "mbom") => hit("mes_mbom", 2),
        ("pro", "andon") => hit("pro_andon", 2),
        ("pro", "dispatch") => hit("pro_dispatch", 2),
        ("pro", "flow-card") => hit("pro_flow_card", 2),
        ("pro", "parameter-limits") => hit("pro_parameter_limit", 2),
        ("pro", "sn") => hit("pro_sn", 2),
        ("pro", "step-check-rule") => hit("pro_step_check_rule", 2),
        ("pro", "step-guide") => hit("pro_step_guide", 2),
        ("pro", "completion-manifest") => hit("pro_completion_manifest", 2),
        ("pro", "work") | ("pro", "work-order") | ("pro", "workOrder") => hit("pro_work_order", 2),
        ("pro", "product-lot-output") => hit("pro_product_lot_output", 2),
        ("pro", "stage-release") => hit("pro_stage_release", 2),
        ("pro", "operator-skills") => hit("sch_worker_skill", 2),
        ("pro", "wip") => hit("pro_work_order_step", 2),
        ("pro", "trace") => match segs.get(2) {
            Some(&"consumptions") => hit("wm_trace_material_consumption", 3),
            _ => None,
        },
        ("qc", "ipqc") => hit("qc_ipqc", 2),
        ("qc", "iqc") => hit("qc_iqc", 2),
        ("qc", "oqc") => hit("qc_oqc", 2),
        ("qc", "template") => hit("qc_inspect_template", 2),
        ("qc", "item") => hit("qc_inspect_item", 2),
        ("qc", "basis") => hit("qc_inspect_basis", 2),
        ("qc", "detail") => hit("qc_inspect_detail", 2),
        ("qc", "evidence") => hit("qc_ipqc_evidence", 2),
        ("sop", "document") => hit("sop_document", 2),
        ("sop", "binding") => hit("sop_process_binding", 2),
        ("sop", "version") => hit("sop_version", 2),
        ("sop", "view-log") => hit("sop_view_log", 2),
        ("tg", "maintenance-plan") => hit("tg_maintenance_plan", 2),
        ("tg", "maintenance-record") => hit("tg_maintenance_record", 2),
        ("tg", "tooling") => hit("tg_tooling", 2),
        ("tg", "usage-record") => hit("tg_usage_record", 2),
        ("tg", "dispatch-tooling") => hit("tg_dispatch_tooling", 2),
        ("tg", "tooling-fit") => hit("tg_tooling_fit", 2),
        ("lt", "lot") => hit("lt_lot", 2),
        ("lt", "binding") => hit("lt_sn_binding", 2),
        ("lt", "consumption") => hit("lt_wo_consumption", 2),
        ("lt", "allocation") => hit("lt_lot_allocation", 2),
        ("lt", "guard") | ("lt", "sn-material-guard") => hit("lt_sn_material_guard", 2),
        ("ncr", "8d") => hit("ncr_8d_report", 2),
        ("ncr", "defect") => hit("ncr_defect", 2),
        ("ncr", "defect-code") => hit("ncr_defect_code", 2),
        ("ncr", "rework") => hit("ncr_rework_order", 2),
        ("ncr", "order") => hit("ncr_order", 2),
        ("spc", "control-chart") => hit("spc_control_chart", 2),
        ("spc", "data-point") => hit("spc_data_point", 2),
        ("dc", "collection-point") => hit("dc_collection_point", 2),
        ("dc", "data-record") => hit("dc_data_record", 2),
        ("dc", "execution-context") => hit("dc_execution_context", 2),
        ("release", "package") => hit("mes_release_package", 2),
        ("flash", "firmware") => hit("mes_firmware", 2),
        ("flash", "flash") => hit("mes_flash_record", 2),
        ("flash", "content") => hit("mes_content_file", 2),
        ("flash", "pool") => hit("mes_resource_pool", 2),
        ("flash", "test-item") => hit("mes_test_item", 2),
        ("flash", "test-record") => hit("mes_test_record", 2),
        ("label", "template") => hit("mes_label_print_log", 2),
        _ => None,
    }
}

fn iot_hit(segs: &[&str]) -> Option<Hit> {
    let first = *segs.first()?;
    match first {
        "video" => match segs.get(1) {
            Some(&"devices") => hit("iot_video_device", 2),
            Some(&"channels") => hit("iot_video_channel", 2),
            Some(&"events") => hit("iot_video_event", 2),
            Some(&"links") => hit("iot_video_link", 2),
            Some(&"quota") => hit("iot_video_quota", 2),
            Some(&"recordings") => hit("iot_video_recording", 2),
            Some(&"sessions") => hit("iot_video_session", 2),
            _ => None,
        },
        "product" => hit("iot_product", 1),
        "command" => hit("iot_device_command", 1),
        "alertRule" => hit("iot_alert_rule", 1),
        "deviceTag" => hit("iot_device_tag", 1),
        "deviceGroup" => hit("iot_device_group", 1),
        "firmware" => match segs.get(1) {
            Some(&"artifact") => hit("iot_firmware_artifact", 2),
            _ => hit("iot_firmware", 1),
        },
        "forwardRule" => match segs.get(1) {
            Some(&"log") => hit("iot_forward_log", 2),
            _ => hit("iot_forward_rule", 1),
        },
        "event" => hit("iot_device_event", 1),
        "simulation" => match segs.get(1) {
            Some(&"runs") => hit("iot_simulation_run", 2),
            Some(&"workspaces") | Some(&"workspace") => hit("iot_simulation_workspace", 2),
            _ => None,
        },
        "device" => hit("iot_device", 1),
        "alert" => hit("iot_alert_record", 1),
        "gateway" => hit("iot_gateway", 1),
        "ota" => hit("iot_ota_task", 1),
        "industrial" => hit("iot_compat_ingress", 1),
        "ingress" => hit("iot_compat_ingress", 1),
        _ => None,
    }
}

fn ai_hit(segs: &[&str]) -> Option<Hit> {
    let first = *segs.first()?;
    match first {
        "mcp" => match segs.get(1) {
            Some(&"market") => hit("ai_mcp_market", 2),
            Some(&"tool") => match segs.get(2) {
                Some(&"presets") => None,
                _ => hit("int_mcp_tool", 2),
            },
            _ => None,
        },
        "token-usage" => match segs.get(1) {
            Some(&"calls") => hit("ai_model_call", 2),
            Some(&"external-calls") => hit("ai_external_tool_call", 2),
            Some(&"budgets") => hit("ai_budget", 2),
            _ => hit("ai_token_usage", 1),
        },
        "application" => match segs.get(1) {
            Some(&"attachments") => hit("ai_chat_attachment", 2),
            Some(&"calls") => hit("ai_model_call", 2),
            _ => None,
        },
        "chat" => match segs.get(1) {
            Some(&"requests") => hit("ai_chat_request_idempotency", 2),
            Some(&"sessions") | Some(&"session") => hit("ai_session", 2),
            Some(&"history") => segs
                .get(2)
                .and_then(|sid| hit_ro("ai_message", 3, "session_id", sid)),
            Some(&"message") => hit("ai_message", 2),
            _ => None,
        },
        "assistant" => match segs.get(1) {
            Some(&"presets") => match segs.get(2) {
                Some(&"cases") => hit("ai_assistant_eval_case", 3),
                Some(&"versions") => hit("ai_assistant_preset_version", 3),
                _ => hit("ai_assistant_preset", 2),
            },
            _ => None,
        },
        "memory" => match segs.get(1) {
            Some(&"me") => match segs.get(2) {
                Some(&"settings") => hit("ai_memory_setting", 3),
                Some(&"suggestions") => hit("ai_memory_suggestion", 3),
                Some(&"preferences") => hit("ai_memory_scene_preference", 3),
                Some(&"workspace") => match segs.get(3) {
                    Some(&"notes") => hit("ai_memory_note", 4),
                    _ => None,
                },
                _ => hit("ai_user_memory", 2),
            },
            _ => None,
        },
        "quality" => match segs.get(1) {
            Some(&"imports") => hit("ai_quality_dataset_import", 2),
            Some(&"trials") => hit("ai_quality_trial", 2),
            _ => None,
        },
        "sql-example" => hit("ai_sql_example", 1),
        "config" => hit("ai_config", 1),
        "knowledge" => hit("ai_knowledge", 1),
        "model" => hit("ai_model", 1),
        "provider" => hit("ai_provider", 1),
        "session" => hit("ai_session", 1),
        "message" => hit("ai_message", 1),
        "tool" => hit("ai_tool", 1),
        "budget" => hit("ai_budget", 1),
        "flow" => hit("ai_flow", 1),
        "image" => hit("ai_image_record", 1),
        "document" => hit("ai_document_parse", 1),
        "engineering" => hit("ai_engineering_task", 1),
        "decision" => hit("ai_decision_run", 1),
        "prompt" => hit("ai_prompt_template", 1),
        "ab-test" => hit("ai_ab_test", 1),
        _ => None,
    }
}

fn im_hit(segs: &[&str]) -> Option<Hit> {
    let first = *segs.first()?;
    match first {
        "app" => match segs.get(1) {
            Some(&"contact") => hit("im_friend", 2),
            Some(&"friend") => hit("im_friend", 2),
            Some(&"message") => hit("im_message", 2),
            Some(&"conversation") => hit("im_conversation_setting", 2),
            Some(&"group") => hit("im_group", 2),
            Some(&"favorite") => hit("im_favorite", 2),
            _ => None,
        },
        "chat" => match segs.get(1) {
            Some(&"conversations") => hit("im_conversation_setting", 2),
            Some(&"group") => hit("im_group", 2),
            _ => hit("im_message", 1),
        },
        "message" => hit("im_message", 1),
        "friend" => hit("im_friend", 1),
        "group" => hit("im_group", 1),
        "notification" => hit("sys_user_notification", 1),
        _ => None,
    }
}

fn system_hit(segs: &[&str]) -> Option<Hit> {
    let first = *segs.first()?;
    match first {
        "user" => hit("sys_user", 1),
        "role" => hit("sys_role", 1),
        "dept" => hit("sys_dept", 1),
        "menu" => hit("sys_menu", 1),
        "post" => hit("sys_post", 1),
        "dict" => match segs.get(1) {
            Some(&"data") => hit("sys_dict_data", 2),
            Some(&"type") => hit("sys_dict_type", 2),
            _ => hit("sys_dict_type", 1),
        },
        "config" => hit("sys_config", 1),
        "notice" => hit("sys_notice", 1),
        "tenant" => hit("sys_tenant", 1),
        "area" => hit("sys_dic_area", 1),
        "autocode" => match segs.get(1) {
            Some(&"rule") => hit("sys_auto_code_rule", 2),
            Some(&"part") => hit("sys_auto_code_part", 2),
            Some(&"result") => hit("sys_auto_code_result", 2),
            _ => None,
        },
        "client" => hit("sys_client", 1),
        "social" => hit("sys_social", 1),
        _ => None,
    }
}

fn resource_hit(segs: &[&str]) -> Option<Hit> {
    match *segs.first()? {
        "oss" => match segs.get(1) {
            Some(&"config") => hit("sys_oss_config", 2),
            _ => hit("sys_oss", 1),
        },
        _ => None,
    }
}

fn monitor_hit(segs: &[&str]) -> Option<Hit> {
    match *segs.first()? {
        "logininfor" => hit("sys_logininfor", 1),
        "operlog" => hit("sys_oper_log", 1),
        _ => None,
    }
}

fn pay_hit(segs: &[&str]) -> Option<Hit> {
    match *segs.first()? {
        "order" => hit("pay_order", 1),
        "invoice" => hit("pay_invoice", 1),
        "query" | "refund" => segs.get(1).and_then(|no| hit_ro("pay_order", 2, "order_number", no)),
        _ => None,
    }
}

enum Op {
    List,
    Detail(String),
    Insert,
    UpdateRoot,
    Update(String),
    Delete(String),
}

fn is_list_action(s: &str) -> bool {
    matches!(
        s,
        "list"
            | "listAll"
            | "all"
            | "options"
            | "optionList"
            | "listAllSimple"
            | "pageList"
            | "listNoPage"
            | "provinces"
            | "children"
            | "enabled"
            | "available"
    )
}

fn is_id_like(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    if s.chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    // uuid
    if s.len() == 36 && s.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return true;
    }
    false
}

pub async fn handle(
    state: &AppState,
    auth: &AuthContext,
    method: &str,
    path: &str,
    query: &str,
    body: &Value,
) -> Option<ApiResult<Value>> {
    let rest = path.strip_prefix("/api/v1/")?;
    let segs: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
    if segs.len() < 2 {
        return None;
    }
    let module = segs[0];
    let after_module = &segs[1..];
    let hit = resolve(module, after_module)?;
    if after_module.len() < hit.consumed {
        return None;
    }
    let tail = &after_module[hit.consumed..];
    // 主键 + 子动作（如 /{id}/approve）或更深的子资源路径仍由 cover 兜底
    if tail.len() > 1 {
        return None;
    }
    let m = method.to_ascii_uppercase();
    let op = if tail.is_empty() {
        match m.as_str() {
            "GET" => Op::List,
            "POST" => Op::Insert,
            "PUT" | "PATCH" => Op::UpdateRoot,
            _ => return None,
        }
    } else {
        let first = tail[0];
        if is_list_action(first) {
            if m == "GET" {
                Op::List
            } else {
                return None;
            }
        } else if is_id_like(first) {
            match m.as_str() {
                "GET" => Op::Detail(first.to_string()),
                "PUT" | "PATCH" | "POST" => Op::Update(first.to_string()),
                "DELETE" => Op::Delete(first.to_string()),
                _ => return None,
            }
        } else {
            return None;
        }
    };
    if hit.read_only && !matches!(op, Op::List | Op::Detail(_)) {
        return None;
    }
    let mut conn = state.pool.acquire().await.ok()?;
    let cols = columns(&mut conn, hit.table).await.ok()?;
    if cols.is_empty() {
        return None;
    }
    let types = column_types(&mut conn, hit.table).await.unwrap_or_default();
    let pk = match pk_of(&mut conn, hit.table, &cols).await {
        Ok(p) => p,
        Err(_) => return None,
    };
    let res: Result<Option<Value>, ApiError> = match op {
        Op::List => list(&mut conn, auth, &hit, &cols, &types, &pk, query).await.map(Some),
        Op::Detail(id) => detail(&mut conn, auth, &hit, &cols, &pk, &id).await.map(Some),
        Op::Insert => insert(&mut conn, auth, hit.table, &cols, &types, &pk, body).await,
        Op::UpdateRoot => update(&mut conn, auth, &hit, &cols, &types, &pk, None, body).await,
        Op::Update(id) => update(&mut conn, auth, &hit, &cols, &types, &pk, Some(id), body).await,
        Op::Delete(id) => delete(&mut conn, auth, &hit, &cols, &types, &pk, &id).await.map(Some),
    };
    match res {
        Ok(Some(v)) => Some(Ok(Json(ApiEnvelope::ok(v)))),
        Ok(None) => None,
        Err(e) => Some(Err(e)),
    }
}

async fn columns(conn: &mut PgConnection, table: &str) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar::<_, String>(
        "SELECT column_name::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = $1 ORDER BY ordinal_position",
    )
    .bind(table)
    .fetch_all(&mut *conn)
    .await
}

async fn pk_of(conn: &mut PgConnection, table: &str, cols: &[String]) -> Result<String, sqlx::Error> {
    let found = sqlx::query_scalar::<_, String>(
        "SELECT a.attname::text FROM pg_index i \
         JOIN pg_attribute a ON a.attrelid = i.indrelid AND a.attnum = ANY(i.indkey) \
         WHERE i.indrelid = to_regclass('public.' || quote_ident($1)) AND i.indisprimary LIMIT 1",
    )
    .bind(table)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(p) = found {
        return Ok(p);
    }
    if cols.iter().any(|c| c == "id") {
        return Ok("id".to_string());
    }
    Err(sqlx::Error::RowNotFound)
}

async fn column_meta(
    conn: &mut PgConnection,
    table: &str,
    col: &str,
) -> Result<(String, String), sqlx::Error> {
    let row = sqlx::query(
        "SELECT COALESCE(column_default, '')::text, data_type::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = $1 AND column_name = $2",
    )
    .bind(table)
    .bind(col)
    .fetch_optional(&mut *conn)
    .await?;
    match row {
        Some(r) => Ok((
            r.try_get::<String, _>(0).unwrap_or_default(),
            r.try_get::<String, _>(1).unwrap_or_default(),
        )),
        None => Ok((String::new(), String::new())),
    }
}

async fn required_columns(
    conn: &mut PgConnection,
    table: &str,
) -> Result<Vec<(String, String)>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT column_name::text, data_type::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = $1 AND is_nullable = 'NO' \
           AND column_default IS NULL AND is_identity = 'NO' AND is_generated = 'NEVER' \
         ORDER BY ordinal_position",
    )
    .bind(table)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            (
                r.try_get::<String, _>(0).unwrap_or_default(),
                r.try_get::<String, _>(1).unwrap_or_default(),
            )
        })
        .collect())
}

async fn column_types(
    conn: &mut PgConnection,
    table: &str,
) -> Result<HashMap<String, String>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT column_name::text, data_type::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = $1",
    )
    .bind(table)
    .fetch_all(&mut *conn)
    .await?;
    let mut map = HashMap::new();
    for r in rows {
        let name: String = r.try_get(0).unwrap_or_default();
        let dt: String = r.try_get(1).unwrap_or_default();
        map.insert(name, dt);
    }
    Ok(map)
}

fn cast_type(dt: &str) -> Option<&'static str> {
    match dt {
        "bigint" => Some("bigint"),
        "integer" => Some("integer"),
        "smallint" => Some("smallint"),
        "numeric" => Some("numeric"),
        "double precision" => Some("double precision"),
        "real" => Some("real"),
        "boolean" => Some("boolean"),
        "json" => Some("json"),
        "jsonb" => Some("jsonb"),
        "uuid" => Some("uuid"),
        "date" => Some("date"),
        "timestamp without time zone" => Some("timestamp"),
        "timestamp with time zone" => Some("timestamptz"),
        "character varying" => Some("varchar"),
        "character" => Some("char"),
        "text" => Some("text"),
        _ => None,
    }
}

fn cast_expr(types: &HashMap<String, String>, col: &str, idx: usize) -> String {
    match types.get(col).and_then(|dt| cast_type(dt)) {
        Some(t) => format!("CAST(${idx} AS {t})"),
        None => format!("${idx}"),
    }
}

fn bind_value(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        Value::Bool(b) => Some(b.to_string()),
        Value::Number(n) => Some(n.to_string()),
        other => Some(other.to_string()),
    }
}

fn scalar_text(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn has_col(cols: &[String], name: &str) -> bool {
    cols.iter().any(|c| c == name)
}

async fn list(
    conn: &mut PgConnection,
    auth: &AuthContext,
    hit: &Hit,
    cols: &[String],
    types: &HashMap<String, String>,
    pk: &str,
    query: &str,
) -> Result<Value, ApiError> {
    let qp = parse_query(query);
    let kw = qp
        .get("keyword")
        .or_else(|| qp.get("kw"))
        .or_else(|| qp.get("searchValue"))
        .cloned();
    let page: i64 = qp
        .get("pageNum")
        .or_else(|| qp.get("current"))
        .or_else(|| qp.get("pageNo"))
        .or_else(|| qp.get("page"))
        .and_then(|s| s.parse().ok())
        .unwrap_or(1)
        .max(1);
    let size: i64 = qp
        .get("pageSize")
        .or_else(|| qp.get("size"))
        .or_else(|| qp.get("limit"))
        .and_then(|s| s.parse().ok())
        .unwrap_or(500)
        .clamp(1, 1000);
    let offset = (page - 1) * size;

    let mut binds: Vec<Option<String>> = Vec::new();
    let mut wheres: Vec<String> = Vec::new();
    if has_col(cols, "tenant_id") && !auth.tenant_id.is_empty() {
        binds.push(Some(auth.tenant_id.clone()));
        let idx = binds.len();
        wheres.push(format!("\"tenant_id\" = {}", cast_expr(types, "tenant_id", idx)));
    }
    if has_col(cols, "del_flag") {
        wheres.push("\"del_flag\" = '0'".to_string());
    }
    if let Some((col, val)) = &hit.filter {
        if has_col(cols, col) {
            binds.push(Some(val.clone()));
            let idx = binds.len();
            wheres.push(format!("\"{col}\" = {}", cast_expr(types, col, idx)));
        }
    }
    if let Some(k) = &kw {
        if !k.is_empty() {
            binds.push(Some(k.clone()));
            wheres.push(format!(
                "row_to_json(x)::text ILIKE '%' || CAST(${} AS text) || '%'",
                binds.len()
            ));
        }
    }
    let base_where = if wheres.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", wheres.join(" AND "))
    };
    let count_sql = format!("SELECT COUNT(*)::text FROM \"{}\" x{}", hit.table, base_where);
    let total: i64 = util::scalar(conn, &count_sql, &binds)
        .await?
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);

    let mut lbinds = binds.clone();
    lbinds.push(Some(size.to_string()));
    let lim_idx = lbinds.len();
    lbinds.push(Some(offset.to_string()));
    let off_idx = lbinds.len();
    let sql = format!(
        "SELECT row_to_json(x)::text FROM \"{}\" x{} \
         ORDER BY \"{}\" DESC NULLS LAST \
         LIMIT CAST(${} AS bigint) OFFSET CAST(${} AS bigint)",
        hit.table, base_where, pk, lim_idx, off_idx
    );
    let rows = util::rows(conn, &sql, &lbinds).await?;
    Ok(json!({ "items": rows, "total": total, "pageNum": page, "pageSize": size }))
}

async fn detail(
    conn: &mut PgConnection,
    auth: &AuthContext,
    hit: &Hit,
    cols: &[String],
    pk: &str,
    id: &str,
) -> Result<Value, ApiError> {
    let mut binds = vec![Some(id.to_string())];
    let mut extra = String::new();
    if has_col(cols, "tenant_id") && !auth.tenant_id.is_empty() {
        binds.push(Some(auth.tenant_id.clone()));
        extra.push_str(&format!(" AND \"tenant_id\" = ${}", binds.len()));
    }
    if has_col(cols, "del_flag") {
        extra.push_str(" AND \"del_flag\" = '0'");
    }
    let sql = format!(
        "SELECT row_to_json(t)::text FROM \
         (SELECT * FROM \"{}\" WHERE \"{}\"::text = $1{}) t",
        hit.table, pk, extra
    );
    let row = util::one(conn, &sql, &binds).await?;
    Ok(row.unwrap_or(Value::Null))
}

async fn insert(
    conn: &mut PgConnection,
    auth: &AuthContext,
    table: &str,
    cols: &[String],
    types: &HashMap<String, String>,
    pk: &str,
    body: &Value,
) -> Result<Option<Value>, ApiError> {
    let obj = match body.as_object() {
        Some(o) => o,
        None => return Ok(None),
    };
    let mut entries: Vec<(String, Option<String>)> = Vec::new();
    for (k, v) in obj {
        if !cols.iter().any(|c| c == k) {
            continue;
        }
        if k == pk && v.is_null() {
            continue;
        }
        entries.push((k.clone(), bind_value(v)));
    }
    let has_entry = |entries: &Vec<(String, Option<String>)>, name: &str| {
        entries.iter().any(|(k, _)| k == name)
    };
    if has_col(cols, "tenant_id")
        && !has_entry(&entries, "tenant_id")
        && !auth.tenant_id.is_empty()
    {
        entries.push(("tenant_id".to_string(), Some(auth.tenant_id.clone())));
    }
    if has_col(cols, "del_flag") && !has_entry(&entries, "del_flag") {
        entries.push(("del_flag".to_string(), Some("0".to_string())));
    }
    let now = chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
    for tcol in ["create_time", "update_time"] {
        if has_col(cols, tcol) && !has_entry(&entries, tcol) {
            entries.push((tcol.to_string(), Some(now.clone())));
        }
    }
    if has_col(cols, "create_by") && !has_entry(&entries, "create_by") && auth.user_id > 0 {
        entries.push(("create_by".to_string(), Some(auth.user_id.to_string())));
    }
    // 主键：未提供时按类型自动生成
    if !has_entry(&entries, pk) && cols.iter().any(|c| c == pk) {
        let (default, dtype) = column_meta(conn, table, pk).await?;
        if default.trim().is_empty() {
            if dtype.contains("int") {
                let id = util::next_id(conn, table, pk).await?;
                entries.push((pk.to_string(), Some(id.to_string())));
            } else if dtype == "uuid" || dtype.contains("char") || dtype.contains("text") {
                let uuid = util::scalar(conn, "SELECT gen_random_uuid()::text", &[]).await?;
                if let Some(u) = uuid {
                    entries.push((pk.to_string(), Some(u)));
                }
            }
        }
    }
    // 其余 NOT NULL 且无默认值的列补占位，避免因缺少必填字段直接报错
    for (c, dt) in required_columns(conn, table).await? {
        if has_entry(&entries, &c) {
            continue;
        }
        let filler: Option<String> = match dt.as_str() {
            "bigint" | "integer" | "smallint" | "numeric" | "double precision" | "real" => {
                Some("0".to_string())
            }
            "boolean" => Some("false".to_string()),
            "json" | "jsonb" => Some("{}".to_string()),
            "character varying" | "text" | "character" | "char" => Some(String::new()),
            _ if dt.starts_with("timestamp") || dt == "date" => Some(now.clone()),
            _ => None,
        };
        if let Some(f) = filler {
            entries.push((c, Some(f)));
        }
    }
    if entries.is_empty() {
        return Ok(None);
    }
    let collist = entries
        .iter()
        .map(|(c, _)| format!("\"{c}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let placeholders = entries
        .iter()
        .enumerate()
        .map(|(i, (c, _))| cast_expr(types, c, i + 1))
        .collect::<Vec<_>>()
        .join(", ");
    let binds: Vec<Option<String>> = entries.iter().map(|(_, v)| v.clone()).collect();
    let sql = format!(
        "INSERT INTO \"{table}\" ({collist}) VALUES ({placeholders}) \
         RETURNING row_to_json(\"{table}\")::text"
    );
    let row = util::one(conn, &sql, &binds).await?;
    let id = row
        .as_ref()
        .and_then(|r| r.get(pk).cloned())
        .unwrap_or(Value::Null);
    Ok(Some(json!({ "saved": true, "id": id, "record": row })))
}

async fn update(
    conn: &mut PgConnection,
    auth: &AuthContext,
    hit: &Hit,
    cols: &[String],
    types: &HashMap<String, String>,
    pk: &str,
    id_opt: Option<String>,
    body: &Value,
) -> Result<Option<Value>, ApiError> {
    let obj = match body.as_object() {
        Some(o) => o,
        None => return Ok(None),
    };
    let id = match id_opt.or_else(|| obj.get(pk).and_then(scalar_text)) {
        Some(i) => i,
        None => return Ok(None),
    };
    let mut sets: Vec<(String, Option<String>)> = Vec::new();
    for (k, v) in obj {
        if k == pk || !cols.iter().any(|c| c == k) {
            continue;
        }
        sets.push((k.clone(), bind_value(v)));
    }
    if has_col(cols, "update_time") && !sets.iter().any(|(k, _)| k == "update_time") {
        sets.push((
            "update_time".to_string(),
            Some(chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string()),
        ));
    }
    if sets.is_empty() {
        return Ok(None);
    }
    let mut binds: Vec<Option<String>> = sets.iter().map(|(_, v)| v.clone()).collect();
    let setsql = sets
        .iter()
        .enumerate()
        .map(|(i, (c, _))| format!("\"{c}\" = {}", cast_expr(types, c, i + 1)))
        .collect::<Vec<_>>()
        .join(", ");
    binds.push(Some(id.clone()));
    let id_idx = binds.len();
    let mut where_sql = format!("\"{pk}\"::text = ${id_idx}");
    if has_col(cols, "tenant_id") && !auth.tenant_id.is_empty() {
        binds.push(Some(auth.tenant_id.clone()));
        let idx = binds.len();
        where_sql.push_str(&format!(
            " AND \"tenant_id\" = {}",
            cast_expr(types, "tenant_id", idx)
        ));
    }
    let sql = format!(
        "UPDATE \"{}\" SET {setsql} WHERE {where_sql} RETURNING row_to_json(\"{}\")::text",
        hit.table, hit.table
    );
    let row = util::one(conn, &sql, &binds).await?;
    match row {
        Some(v) => Ok(Some(json!({ "saved": true, "id": id, "record": v }))),
        None => Err(ApiError(AppError::NotFound("record not found".into()))),
    }
}

async fn delete(
    conn: &mut PgConnection,
    auth: &AuthContext,
    hit: &Hit,
    cols: &[String],
    types: &HashMap<String, String>,
    pk: &str,
    id: &str,
) -> Result<Value, ApiError> {
    let mut binds: Vec<Option<String>> = vec![Some(id.to_string())];
    let mut where_sql = format!("\"{pk}\"::text = $1");
    if has_col(cols, "tenant_id") && !auth.tenant_id.is_empty() {
        binds.push(Some(auth.tenant_id.clone()));
        let idx = binds.len();
        where_sql.push_str(&format!(
            " AND \"tenant_id\" = {}",
            cast_expr(types, "tenant_id", idx)
        ));
    }
    let affected = if has_col(cols, "del_flag") {
        let upd = if has_col(cols, "update_time") {
            ", \"update_time\" = NOW()"
        } else {
            ""
        };
        let sql = format!(
            "UPDATE \"{}\" SET \"del_flag\" = '1'{upd} WHERE {where_sql}",
            hit.table
        );
        util::exec(conn, &sql, &binds).await?
    } else {
        let sql = format!("DELETE FROM \"{}\" WHERE {where_sql}", hit.table);
        util::exec(conn, &sql, &binds).await?
    };
    Ok(json!({ "deleted": affected, "id": id }))
}

fn parse_query(q: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in q.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(url_decode(k), url_decode(v));
    }
    map
}

fn url_decode(s: &str) -> String {
    let replaced = s.replace('+', " ");
    let bytes = replaced.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(byte) = u8::from_str_radix(hex, 16) {
                    out.push(byte);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}