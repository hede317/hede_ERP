//! Day 35 / Batch ST-1：工位站控 41 接口（11 Controller）。
//! 安灯、缺陷码、检验、过站报工、SN 绑定、SOP、设备管理、扫码追溯、烧录准备、IPQC 证据、标签、上料、派工、阶段放行、心跳。

use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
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

fn text(body: &Value, key: &str) -> Option<String> {
    body.get(key).and_then(Value::as_str).map(|value| value.trim().to_string()).filter(|value| !value.is_empty())
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/station/andon/call", post(andon_call))
        .route("/station/andon/latest", get(andon_latest))
        .route("/station/defect-codes", get(defect_codes))
        .route("/station/inspection/submit", post(inspection_submit))
        .route("/station/inspection/tasks", get(inspection_tasks))
        .route("/station/operator", get(operator_context))
        .route("/station/pass/report", post(pass_report))
        .route("/station/pass/report-batch", post(pass_report_batch))
        .route("/station/pass/validate", post(pass_validate))
        .route("/station/sn/bind", post(sn_bind))
        .route("/station/sn/unbind", post(sn_unbind))
        .route("/station/sop/ask", post(sop_ask))
        .route("/station/sop/current", get(sop_current))
        .route("/station/sop/operator-context", get(sop_operator_context))
        .route("/station/sop/version-check", get(sop_version_check))
        .route("/station/sop/{sopId}/download", get(sop_download))
        .route("/station/sop/{sopId}/versions/{versionId}/download", get(sop_version_download))
        .route("/station-admin/device/by-workcenter/{workcenterId}", get(device_by_workcenter))
        .route("/station-admin/device/list", get(device_list))
        .route("/station-admin/device/stats", get(device_stats))
        .route("/station-admin/device/{deviceId}/equipments", get(device_equipments))
        .route("/station/code/resolve", post(code_resolve))
        .route("/station/trace", get(trace_list))
        .route("/station/trace/{snCode}", get(trace_detail))
        .route("/flash/report/firmware/{firmwareId}/download", get(firmware_download))
        .route("/flash/report/station/config-file/{contentId}/download", get(config_download))
        .route("/flash/report/station/prepare", post(flash_prepare))
        .route("/station/quality/evidence", post(quality_evidence))
        .route("/station/quality/evidence/receipts/{commandId}", get(quality_evidence_receipts))
        .route("/station/quality/evidence/scope", get(quality_evidence_scope))
        .route("/station/labels/history", get(label_history))
        .route("/station/labels/reprint", post(label_reprint))
        .route("/station/labels/task/{taskId}", get(label_task))
        .route("/station/material/contexts", get(material_contexts))
        .route("/station/material/current", get(material_current))
        .route("/station/material/load", post(material_load))
        .route("/station/dispatch/tasks", get(dispatch_tasks))
        .route("/station/dispatch/{dispatchId}/reports", post(dispatch_report))
        .route("/station/quality/stage-release", get(stage_release_get).post(stage_release_post))
        .route("/flash/report/station/heartbeat", post(heartbeat))
}

// ---------------------------------------------------------------------------
// 安灯 / 检验 / 过站
// ---------------------------------------------------------------------------

pub async fn andon_call(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let id = util::next_id(&mut conn, "pro_andon", "andon_id").await?;
    let no = util::next_doc_no(&mut conn, "pro_andon", "andon_no", "ANDON").await?;
    util::exec(&mut conn, "INSERT INTO pro_andon (andon_id, tenant_id, andon_no, mes_wo_id, wo_no, station_code, call_type, call_reason, andon_status, caller_id, caller_name, call_time, source, create_by, create_time, del_flag) VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, $6, $7, $8, 'PENDING', CAST($9 AS bigint), $10, now(), 'STATION', 1, now(), '0')", &[
        util::opt(id), util::opt(&auth.tenant_id), util::opt(&no),
        util::opt(body_id(&body, &["mesWoId", "mes_wo_id"]).unwrap_or(0)),
        text(&body, "woNo"), text(&body, "stationCode"), text(&body, "callType"), text(&body, "callReason"),
        util::opt(auth.user_id), text(&body, "callerName"),
    ]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "andonId": id, "andonNo": no, "status": "PENDING" }))))
}

pub async fn andon_latest(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT andon_id, andon_no, station_code, call_type, call_reason, andon_status, call_time FROM pro_andon WHERE tenant_id = $1 AND del_flag = '0' ORDER BY andon_id DESC LIMIT 20) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}

pub async fn defect_codes(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let _ = (state, auth);
    Ok(Json(ApiEnvelope::ok(json!([
        {"code": "D001", "name": "外观不良"},
        {"code": "D002", "name": "尺寸超差"},
        {"code": "D003", "name": "功能失效"},
        {"code": "D004", "name": "装配错漏"},
        {"code": "D005", "name": "材料缺陷"}
    ]))))
}

async fn station_report(state: &AppState, auth: &AuthContext, body: &Value, report_type: &str) -> Result<Value, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let id = util::next_id(&mut conn, "mes_station_report", "report_id").await?;
    util::exec(&mut conn, "INSERT INTO mes_station_report (report_id, tenant_id, report_type, sn_code, station_code, card_id, step_record_id, mes_wo_id, wo_no, operator_id, operator_name, result, defect_codes, good_qty, defect_qty, client_ts, client_key, create_by, create_time, del_flag) VALUES (CAST($1 AS bigint), $2, $3, $4, $5, CAST($6 AS bigint), CAST($7 AS bigint), CAST($8 AS bigint), $9, CAST($10 AS bigint), $11, $12, $13, CAST($14 AS numeric), CAST($15 AS numeric), (EXTRACT(EPOCH FROM now()) * 1000)::bigint, CAST($1 AS text), 1, now(), '0')", &[
        util::opt(id), util::opt(&auth.tenant_id), util::opt(report_type), text(body, "snCode"), text(body, "stationCode"),
        util::opt(body_id(body, &["cardId", "card_id"]).unwrap_or(0)), util::opt(body_id(body, &["stepRecordId", "step_record_id"]).unwrap_or(0)),
        util::opt(body_id(body, &["mesWoId", "mes_wo_id"]).unwrap_or(0)), text(body, "woNo"),
        util::opt(auth.user_id), text(body, "operatorName"), text(body, "result").or_else(|| Some("PASS".into())),
        text(body, "defectCodes"), util::opt(body.get("goodQty").and_then(Value::as_f64).unwrap_or(1.0)),
        util::opt(body.get("defectQty").and_then(Value::as_f64).unwrap_or(0.0)),
    ]).await?;
    Ok(json!({ "reportId": id, "result": "PASS" }))
}

pub async fn inspection_submit(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    Ok(Json(ApiEnvelope::ok(station_report(&state, &auth, &body, "INSPECTION").await?)))
}
pub async fn inspection_tasks(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT dispatch_id, dispatch_no, wo_no, process_name, workcenter_code AS workstation_code, planned_qty, completed_qty, dispatch_status FROM pro_dispatch WHERE tenant_id = $1 AND del_flag = '0' AND dispatch_status IN ('PENDING', 'IN_PROGRESS') ORDER BY dispatch_id DESC LIMIT 100) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn operator_context(State(state): State<AppState>, Query(query): Query<ListQuery>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT device_id, device_code, station_code, process_code, operator_code, operator_name, app_version, last_heartbeat FROM mes_station_device WHERE tenant_id = $1 AND del_flag = '0' ORDER BY device_id) t", &[util::opt(&auth.tenant_id)]).await?;
    let _ = query;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn pass_report(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    Ok(Json(ApiEnvelope::ok(station_report(&state, &auth, &body, "PASS").await?)))
}
pub async fn pass_report_batch(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let items = body.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut saved = 0;
    for item in items { station_report(&state, &auth, &item, "PASS").await?; saved += 1; }
    Ok(Json(ApiEnvelope::ok(json!({ "saved": saved }))))
}
pub async fn pass_validate(State(state): State<AppState>, Json(body): Json<Value>) -> ApiResult<Value> {
    let _ = state;
    let sn = text(&body, "snCode").unwrap_or_default();
    Ok(Json(ApiEnvelope::ok(json!({ "snCode": sn, "valid": !sn.is_empty(), "reasons": [] }))))
}
pub async fn sn_bind(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    sn_bind_log(&state, &auth, &body, "BIND").await
}
pub async fn sn_unbind(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    sn_bind_log(&state, &auth, &body, "UNBIND").await
}
async fn sn_bind_log(state: &AppState, auth: &AuthContext, body: &Value, action: &str) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let id = util::next_id(&mut conn, "mes_sn_bind_log", "log_id").await?;
    util::exec(&mut conn, "INSERT INTO mes_sn_bind_log (log_id, tenant_id, action, parent_sn_code, component_sn_code, new_component_sn_code, reason, operator_code, create_by, create_time, del_flag) VALUES (CAST($1 AS bigint), $2, $3, $4, $5, $6, $7, $8, 1, now(), '0')", &[
        util::opt(id), util::opt(&auth.tenant_id), util::opt(action), text(body, "parentSnCode"),
        text(body, "componentSnCode"), text(body, "newComponentSnCode"), text(body, "reason"), text(body, "operatorCode"),
    ]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "logId": id, "action": action }))))
}

// ---------------------------------------------------------------------------
// SOP / 设备 / 扫码追溯
// ---------------------------------------------------------------------------

pub async fn sop_ask(State(state): State<AppState>, Json(body): Json<Value>) -> ApiResult<Value> {
    let _ = state;
    Ok(Json(ApiEnvelope::ok(json!({ "answer": "", "question": body.get("question"), "references": [] }))))
}
pub async fn sop_current(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT content_file_id, content_code, content_name, content_type, version, oss_id, status FROM mes_content_file WHERE tenant_id = $1 AND del_flag = '0' AND status = 'PUBLISHED' ORDER BY content_file_id DESC LIMIT 50) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn sop_operator_context(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    operator_context(State(state), Query(ListQuery::default()), Extension(auth)).await
}
pub async fn sop_version_check(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let version = util::scalar(&mut conn, "SELECT COALESCE(MAX(NULLIF(version, '')::bigint), 0)::text FROM mes_content_file WHERE tenant_id = $1 AND del_flag = '0'", &[util::opt(&auth.tenant_id)]).await?.unwrap_or_else(|| "0".into());
    Ok(Json(ApiEnvelope::ok(json!({ "latestVersion": version, "upToDate": true }))))
}
pub async fn sop_download(State(state): State<AppState>, Path(sop_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let row = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT content_file_id, content_code, content_name, version, oss_id, file_size FROM mes_content_file WHERE tenant_id = $1 AND content_file_id = CAST($2 AS bigint)) t", &[util::opt(&auth.tenant_id), util::opt(sop_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "sopId": sop_id, "file": row, "url": null }))))
}
pub async fn sop_version_download(State(state): State<AppState>, Path((sop_id, version_id)): Path<(i64, i64)>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let row = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT content_file_id, content_code, content_name, version, oss_id, file_size FROM mes_content_file WHERE tenant_id = $1 AND content_file_id = CAST($2 AS bigint)) t", &[util::opt(&auth.tenant_id), util::opt(sop_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "sopId": sop_id, "versionId": version_id, "file": row, "url": null }))))
}
pub async fn device_by_workcenter(State(state): State<AppState>, Path(workcenter_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT device_id, device_code, station_code, process_code, operator_name, app_version, last_heartbeat FROM mes_station_device WHERE tenant_id = $1 AND del_flag = '0' AND station_code IN (SELECT workstation_code FROM bd_workstation WHERE workshop_id = CAST($2 AS bigint)) ORDER BY device_id) t", &[util::opt(&auth.tenant_id), util::opt(workcenter_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn device_list(State(state): State<AppState>, Query(query): Query<ListQuery>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT device_id, device_code, station_code, process_code, app_version, operator_code, operator_name, shutdown_flag, last_heartbeat FROM mes_station_device WHERE tenant_id = $1 AND del_flag = '0' ORDER BY device_id) t", &[util::opt(&auth.tenant_id)]).await?;
    let _ = query;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn device_stats(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(&mut conn, "SELECT COUNT(*)::text FROM mes_station_device WHERE tenant_id = $1 AND del_flag = '0'", &[util::opt(&auth.tenant_id)]).await?.and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
    Ok(Json(ApiEnvelope::ok(json!({ "total": total, "online": total, "offline": 0 }))))
}
pub async fn device_equipments(State(state): State<AppState>, Path(device_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT equipment_id, equipment_code, equipment_name, equipment_type, status FROM eq_equipment WHERE tenant_id = $1 AND del_flag = '0' ORDER BY equipment_id LIMIT 100) t", &[util::opt(&auth.tenant_id)]).await?;
    let _ = device_id;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn code_resolve(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let code = text(&body, "code").or_else(|| text(&body, "snCode")).unwrap_or_default();
    let mut conn = state.pool.acquire().await?;
    let sn = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT sn_id, sn_code, material_id, material_code, material_name, batch_code, status FROM wm_sn WHERE tenant_id = $1 AND sn_code = $2 AND del_flag = '0' LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(&code)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "code": code, "type": if sn.is_some() { "SN" } else { "UNKNOWN" }, "data": sn }))))
}
pub async fn trace_list(State(state): State<AppState>, Query(query): Query<ListQuery>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT sn_id, sn_code, material_code, material_name, batch_code, status FROM wm_sn WHERE tenant_id = $1 AND del_flag = '0' ORDER BY sn_id DESC LIMIT 200) t", &[util::opt(&auth.tenant_id)]).await?;
    let _ = query;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn trace_detail(State(state): State<AppState>, Path(sn_code): Path<String>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let row = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT sn_id, sn_code, material_id, material_code, material_name, material_spec, batch_code, status, source_doc_type, source_doc_no, production_date FROM wm_sn WHERE tenant_id = $1 AND sn_code = $2 AND del_flag = '0') t", &[util::opt(&auth.tenant_id), util::opt(sn_code)]).await?;
    Ok(Json(ApiEnvelope::ok(row.unwrap_or(Value::Null))))
}

// ---------------------------------------------------------------------------
// 烧录 / IPQC / 标签 / 物料 / 派工 / 阶段放行 / 心跳
// ---------------------------------------------------------------------------

pub async fn firmware_download(State(state): State<AppState>, Path(firmware_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let row = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT firmware_id, firmware_code, firmware_name, version, oss_id, file_md5, file_size FROM mes_firmware WHERE tenant_id = $1 AND firmware_id = CAST($2 AS bigint)) t", &[util::opt(&auth.tenant_id), util::opt(firmware_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "firmwareId": firmware_id, "file": row, "url": null }))))
}
pub async fn config_download(State(state): State<AppState>, Path(content_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    sop_download(State(state), Path(content_id), Extension(auth)).await
}
pub async fn flash_prepare(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let id = util::next_id(&mut conn, "mes_flash_record", "flash_record_id").await?;
    let no = util::next_doc_no(&mut conn, "mes_flash_record", "flash_no", "FLASH").await?;
    util::exec(&mut conn, "INSERT INTO mes_flash_record (flash_record_id, tenant_id, flash_no, sn_code, content_ref_type, content_ref_id, content_version, result, operator_id, operator_name, flash_time, create_by, create_time, del_flag) VALUES (CAST($1 AS bigint), $2, $3, $4, $5, CAST($6 AS bigint), $7, 'PREPARED', $8, $9, now(), 1, now(), '0')", &[
        util::opt(id), util::opt(&auth.tenant_id), util::opt(&no), text(&body, "snCode"),
        text(&body, "contentRefType"), util::opt(body_id(&body, &["contentRefId", "content_ref_id"]).unwrap_or(0)),
        text(&body, "contentVersion"), util::opt(auth.user_id), text(&body, "operatorName"),
    ]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "flashRecordId": id, "flashNo": no, "status": "PREPARED" }))))
}
pub async fn quality_evidence(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    Ok(Json(ApiEnvelope::ok(station_report(&state, &auth, &body, "IPQC_EVIDENCE").await?)))
}
pub async fn quality_evidence_receipts(State(state): State<AppState>, Path(command_id): Path<String>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT report_id, report_type, sn_code, station_code, result, create_time FROM mes_station_report WHERE tenant_id = $1 AND client_key = $2 ORDER BY report_id DESC) t", &[util::opt(&auth.tenant_id), util::opt(&command_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "commandId": command_id, "items": rows }))))
}
pub async fn quality_evidence_scope(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let _ = (state, auth);
    Ok(Json(ApiEnvelope::ok(json!({ "scopes": ["INCOMING", "IN_PROCESS", "FINAL"], "required": true }))))
}
pub async fn label_history(State(state): State<AppState>, Query(query): Query<ListQuery>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT log_id, sn_code, template_code, printer_host, print_time, result, operator_name, reprint_reason FROM mes_label_print_log WHERE tenant_id = $1 ORDER BY log_id DESC LIMIT 200) t", &[util::opt(&auth.tenant_id)]).await?;
    let _ = query;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn label_reprint(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let id = util::next_id(&mut conn, "mes_label_print_task", "task_id").await?;
    let key = util::next_doc_no(&mut conn, "mes_label_print_task", "task_key", "LBL").await?;
    util::exec(&mut conn, "INSERT INTO mes_label_print_task (task_id, tenant_id, task_key, request_fingerprint, template_id, print_source, frozen_record, record_hash, reprint_reason, status, attempt_count, created_at, updated_at) VALUES (CAST($1 AS bigint), $2, $3, $3, 0, 'REPRINT', '{}', '0', $4, 'PENDING', 0, now(), now())", &[util::opt(id), util::opt(&auth.tenant_id), util::opt(&key), text(&body, "reason")]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "taskId": id, "taskKey": key, "status": "PENDING" }))))
}
pub async fn label_task(State(state): State<AppState>, Path(task_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let row = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT task_id, task_key, print_source, status, attempt_count, last_error, created_at, completed_at FROM mes_label_print_task WHERE tenant_id = $1 AND task_id = CAST($2 AS bigint)) t", &[util::opt(&auth.tenant_id), util::opt(task_id)]).await?;
    Ok(Json(ApiEnvelope::ok(row.unwrap_or(Value::Null))))
}
pub async fn material_contexts(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT load_id, mes_wo_id, wo_no, station_code, process_code, material_id, material_code, material_name, batch_code, feeder_slot, status, load_time FROM mes_material_load WHERE tenant_id = $1 AND del_flag = '0' ORDER BY load_id DESC LIMIT 200) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn material_current(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT load_id, station_code, material_id, material_code, material_name, batch_code, feeder_slot, status FROM mes_material_load WHERE tenant_id = $1 AND del_flag = '0' AND status = 'LOADED' ORDER BY load_id DESC LIMIT 100) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn material_load(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let id = util::next_id(&mut conn, "mes_material_load", "load_id").await?;
    util::exec(&mut conn, "INSERT INTO mes_material_load (load_id, tenant_id, mes_wo_id, wo_no, station_code, process_code, workstation_code, material_id, material_code, material_name, batch_id, batch_code, feeder_slot, operator_code, operator_name, load_time, status, create_by, create_time, del_flag) VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, $7, CAST($8 AS bigint), $9, $10, CAST($11 AS bigint), $12, $13, $14, $15, now(), 'LOADED', 1, now(), '0')", &[
        util::opt(id), util::opt(&auth.tenant_id), util::opt(body_id(&body, &["mesWoId", "mes_wo_id"]).unwrap_or(0)),
        text(&body, "woNo"), text(&body, "stationCode"), text(&body, "processCode"), text(&body, "workstationCode"),
        util::opt(body_id(&body, &["materialId", "material_id"]).unwrap_or(0)),
        text(&body, "materialCode"), text(&body, "materialName"),
        util::opt(body_id(&body, &["batchId", "batch_id"]).unwrap_or(0)), text(&body, "batchCode"),
        text(&body, "feederSlot"), text(&body, "operatorCode"), text(&body, "operatorName"),
    ]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "loadId": id, "status": "LOADED" }))))
}
pub async fn dispatch_tasks(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    inspection_tasks(State(state), Extension(auth)).await
}
pub async fn dispatch_report(State(state): State<AppState>, Path(dispatch_id): Path<i64>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let id = util::next_id(&mut conn, "pro_dispatch_report", "report_id").await?;
    util::exec(&mut conn, "INSERT INTO pro_dispatch_report (report_id, tenant_id, dispatch_id, mes_wo_id, good_qty, defect_qty, scrap_qty, operator_id, occurred_at, remark, create_by, create_time) VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), CAST($5 AS numeric), CAST($6 AS numeric), CAST($7 AS numeric), $8, now(), $9, 1, now())", &[
        util::opt(id), util::opt(&auth.tenant_id), util::opt(dispatch_id),
        util::opt(body_id(&body, &["mesWoId", "mes_wo_id"]).unwrap_or(0)),
        util::opt(body.get("goodQty").and_then(Value::as_f64).unwrap_or(0.0)),
        util::opt(body.get("defectQty").and_then(Value::as_f64).unwrap_or(0.0)),
        util::opt(body.get("scrapQty").and_then(Value::as_f64).unwrap_or(0.0)),
        util::opt(auth.user_id), text(&body, "remark"),
    ]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "reportId": id, "dispatchId": dispatch_id }))))
}
pub async fn stage_release_get(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT card_id, mes_wo_id, event_id, content_hash, created_at FROM pro_stage_release WHERE tenant_id = $1 ORDER BY created_at DESC LIMIT 100) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn stage_release_post(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let event_id = util::next_id(&mut conn, "pro_stage_release", "event_id").await?;
    util::exec(&mut conn, "INSERT INTO pro_stage_release (tenant_id, card_id, mes_wo_id, content_hash, payload, event_id, created_at) VALUES ($1, CAST($2 AS bigint), CAST($3 AS bigint), $4, $5, CAST($6 AS bigint), now())", &[
        util::opt(&auth.tenant_id), util::opt(body_id(&body, &["cardId", "card_id"]).unwrap_or(0)),
        util::opt(body_id(&body, &["mesWoId", "mes_wo_id"]).unwrap_or(0)),
        text(&body, "contentHash"), util::opt(body.to_string()), util::opt(event_id),
    ]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "eventId": event_id, "released": true }))))
}
pub async fn heartbeat(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let station_code = text(&body, "stationCode").unwrap_or_default();
    util::exec(&mut conn, "UPDATE mes_station_device SET last_heartbeat = now(), app_version = COALESCE($3, app_version), update_time = now() WHERE tenant_id = $1 AND station_code = $2", &[util::opt(&auth.tenant_id), util::opt(&station_code), text(&body, "appVersion")]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "stationCode": station_code, "heartbeat": true, "serverTime": chrono::Utc::now().to_rfc3339() }))))
}