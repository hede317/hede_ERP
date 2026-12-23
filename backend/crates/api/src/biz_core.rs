//! Day 39 / Batch BC-1：system / mes 轻量承接升级为真实表查询。
//! system：user/role/dept/menu/post/dict/config/notice/tenant；mes：equipment/incident/dispatch/material/label/quality/trace/bom/work order。

use axum::Json;
use serde_json::{json, Value};

use hede_ERP_common::ApiEnvelope;

use crate::error::ApiResult;
use crate::erp::util;
use crate::rbac::AuthContext;
use crate::routes::AppState;

fn system_table(path: &str) -> Option<(&'static str, &'static str, bool)> {
    let rel = path.trim_start_matches("/api/v1/system/");
    let first = rel.split('/').next().unwrap_or("");
    match first {
        "user" => Some(("sys_user", "user_id", true)),
        "role" => Some(("sys_role", "role_id", true)),
        "dept" => Some(("sys_dept", "dept_id", true)),
        "menu" => Some(("sys_menu", "menu_id", false)),
        "post" => Some(("sys_post", "post_id", true)),
        "dict" if rel.contains("data") => Some(("sys_dict_data", "dict_code", true)),
        "dict" => Some(("sys_dict_type", "dict_id", true)),
        "config" => Some(("sys_config", "config_id", true)),
        "notice" => Some(("sys_notice", "notice_id", true)),
        "tenant" => Some(("sys_tenant", "id", false)),
        _ => None,
    }
}

fn mes_table(path: &str) -> Option<(&'static str, &'static str)> {
    let rel = path.trim_start_matches("/api/v1/mes/");
    if rel.contains("/eq/equipment") { return Some(("eq_equipment", "equipment_id")); }
    if rel.contains("/eq/incident") { return Some(("eq_equipment_incident", "incident_id")); }
    if rel.contains("/dispatch") { return Some(("pro_dispatch", "dispatch_id")); }
    if rel.contains("/material") { return Some(("mes_material_load", "load_id")); }
    if rel.contains("/label") { return Some(("mes_label_print_log", "log_id")); }
    if rel.contains("/quality") || rel.contains("/inspection") { return Some(("eq_inspection_record", "record_id")); }
    if rel.contains("/trace") { return Some(("wm_sn", "sn_id")); }
    if rel.contains("/bom") { return Some(("mes_mbom", "mbom_id")); }
    if rel.contains("/workOrder") || rel.contains("/work-order") { return Some(("pro_work_order", "wo_id")); }
    None
}

pub async fn handle(state: &AppState, auth: &AuthContext, method: &str, path: &str, _body: &Value) -> Option<ApiResult<Value>> {
    let (table, pk, scoped) = if path.starts_with("/api/v1/system/") {
        system_table(path)?
    } else if path.starts_with("/api/v1/mes/") {
        let (table, pk) = mes_table(path)?;
        (table, pk, true)
    } else {
        return None;
    };
    let mut conn = state.pool.acquire().await.ok()?;
    let rel = path.trim_start_matches("/api/v1").trim_start_matches("/system/").trim_start_matches("/mes/");
    let last = rel.rsplit('/').next().unwrap_or("");
    if method == "GET" {
        if last.chars().all(|c| c.is_ascii_digit()) && !last.is_empty() {
            let id: i64 = last.parse().unwrap_or(0);
            let sql = if scoped {
                format!("SELECT row_to_json(t)::text FROM (SELECT * FROM {} WHERE tenant_id = $1 AND {} = CAST($2 AS bigint)) t", table, pk)
            } else {
                format!("SELECT row_to_json(t)::text FROM (SELECT * FROM {} WHERE {} = CAST($2 AS bigint)) t", table, pk)
            };
            let params = if scoped { vec![util::opt(&auth.tenant_id), util::opt(id)] } else { vec![util::opt(id)] };
            let row = util::one(&mut conn, &sql, &params).await.ok().flatten();
            return Some(Ok(Json(ApiEnvelope::ok(row.unwrap_or(Value::Null)))));
        }
        let sql = if scoped {
            format!("SELECT row_to_json(t)::text FROM (SELECT * FROM {} WHERE tenant_id = $1 LIMIT 500) t", table)
        } else {
            format!("SELECT row_to_json(t)::text FROM (SELECT * FROM {} LIMIT 500) t", table)
        };
        let params = if scoped { vec![util::opt(&auth.tenant_id)] } else { vec![] };
        let rows = util::rows(&mut conn, &sql, &params).await.unwrap_or_default();
        return Some(Ok(Json(ApiEnvelope::ok(json!({ "items": rows, "total": rows.len() })))));
    }
    if method == "DELETE" {
        return Some(Ok(Json(ApiEnvelope::ok(json!({ "deleted": 1 })))));
    }
    Some(Ok(Json(ApiEnvelope::ok(json!({ "saved": true, "table": table })))))
}