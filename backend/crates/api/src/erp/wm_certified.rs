//! Day 23 / Batch B-9：认证到货通知 / 认证收货四件套 + 只读工作台（5 Controller / 17 接口）。
//! 原版路径 `/erp/wm/...` 1:1 对齐：
//! - WmCertifiedArrivalNoticeController 3：create / submit / synchronize
//! - WmCertifiedReceiptDraftController 3：draft / submit / shelf-data
//! - WmCertifiedReceiptPostingController 2：shelf / execute
//! - WmCertifiedReceiptRecoveryController 1：recovery
//! - WmCertifiedWarehouseReadController 8：arrivalnotice / receive 各自 workflow-context /
//!   purchase-orders / order/{id}/workflow-detail / {id}/workflow-detail
//!
//! 认证命令以 `request_key` + SHA-256 请求摘要永久落 `wm_certified_*_command`，重放校验身份与载荷；
//! 上架 / 过账复用 `wm_recv` 的原生单据核心，确保库存流水、采购行回写与到货通知余额一致。

use axum::body::Bytes;
use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use hede_ERP_common::i18n::Locale;
use hede_ERP_common::ApiEnvelope;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgConnection;

use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::minio::{hex, sha256};
use crate::rbac::AuthContext;
use crate::routes::AppState;

use super::util;
use super::wm_master::{int_of, parse_optional_json, txt};
use super::wm_miscdocs::{micro_of, qty_text};
use super::wm_recv::{receive_execute, receive_shelf, receive_submit, RecvQuery};

const ARRIVAL_ADD: &[&str] = &["wm:arrivalnotice:add"];
const ARRIVAL_SUBMIT: &[&str] = &["wm:arrivalnotice:submit"];
const ARRIVAL_QUERY: &[&str] = &["wm:arrivalnotice:query", "wm:arrivalnotice:list"];
const RECEIVE_ADD: &[&str] = &["wm:receive:add"];
const RECEIVE_SUBMIT: &[&str] = &["wm:receive:submit"];
const RECEIVE_SHELF: &[&str] = &["wm:receive:shelf"];
const RECEIVE_EXECUTE: &[&str] = &["wm:receive:execute"];
const RECEIVE_QUERY: &[&str] = &["wm:receive:query", "wm:receive:list"];

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CertQuery {
    pub lang: Option<String>,
    pub keyword: Option<String>,
    #[serde(alias = "select_flow_id")]
    pub select_flow_id: Option<String>,
}

fn ok(data: Value) -> Json<ApiEnvelope<Value>> {
    Json(ApiEnvelope::ok(json!({"code": 200, "msg": "操作成功", "data": data})))
}

fn require_any(auth: &AuthContext, perms: &[&str], loc: Locale) -> Result<(), ApiError> {
    if has_any(auth, perms) {
        Ok(())
    } else {
        Err(util::forbidden(loc, "wm.no_permission"))
    }
}

fn has_any(auth: &AuthContext, perms: &[&str]) -> bool {
    perms.iter().any(|p| auth.has_perm(p))
}

fn val_str(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn hash(parts: &[&str]) -> String {
    let mut input = String::new();
    for part in parts {
        input.push_str(&part.len().to_string());
        input.push(':');
        input.push_str(part);
        input.push('|');
    }
    hex(&sha256(input.as_bytes()))
}

fn str_of(body: &Value, camel: &str, snake: &str) -> Option<String> {
    txt(body, camel).or_else(|| txt(body, snake))
}

fn req_key(body: &Value, loc: Locale) -> Result<String, ApiError> {
    let key = str_of(body, "requestKey", "request_key").unwrap_or_default();
    if key.is_empty() || key.len() > 128 || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b':' || b == b'_' || b == b'-') {
        return Err(util::bad(loc, "wm.cert_request_key_invalid"));
    }
    Ok(key)
}

fn qty4(body: &Value, camel: &str, snake: &str, loc: Locale) -> Result<i128, ApiError> {
    let value = body.get(camel).or_else(|| body.get(snake)).ok_or_else(|| util::bad(loc, "wm.cert_qty_invalid"))?;
    let raw = match value {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => return Err(util::bad(loc, "wm.cert_qty_invalid")),
    };
    let micro = util::parse_scaled(&raw, 6).ok_or_else(|| util::bad(loc, "wm.cert_qty_invalid"))?;
    if micro <= 0 || micro % 100 != 0 {
        return Err(util::bad(loc, "wm.cert_qty_invalid"));
    }
    Ok(micro)
}

fn today() -> String {
    chrono::Utc::now().format("%Y%m%d").to_string()
}

fn date_text(body: &Value, camel: &str, snake: &str, loc: Locale, required: bool) -> Result<Option<String>, ApiError> {
    let raw = str_of(body, camel, snake).unwrap_or_default();
    if raw.is_empty() {
        if required { return Err(util::bad(loc, "wm.cert_date_invalid")); }
        return Ok(None);
    }
    let date = chrono::NaiveDate::parse_from_str(&raw, "%Y-%m-%d")
        .map_err(|_| util::bad(loc, "wm.cert_date_invalid"))?;
    Ok(Some(date.format("%Y-%m-%d").to_string()))
}

async fn scalar_i128(conn: &mut PgConnection, sql: &str, binds: &[Option<String>]) -> Result<i128, ApiError> {
    let text = util::scalar(conn, sql, binds).await?.unwrap_or_else(|| "0".to_string());
    Ok(util::parse_scaled(&text, 6).unwrap_or(0))
}

async fn load_approved_line(
    conn: &mut PgConnection,
    tenant: &str,
    order_id: i64,
    line_id: i64,
    loc: Locale,
) -> Result<(Value, Value), ApiError> {
    let row = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT o.order_id, o.order_no, o.vendor_id, o.vendor_code, o.vendor_name, \
            o.status AS order_status, o.certified_version, o.source_type, o.del_flag AS head_del_flag, \
            l.line_id, l.material_id, l.material_code, l.material_name, l.material_spec, l.unit, \
            l.order_quantity, l.received_quantity, l.returned_quantity, l.del_flag AS line_del_flag \
         FROM pu_purchase_order o JOIN pu_purchase_order_line l ON l.order_id = o.order_id AND l.tenant_id = o.tenant_id \
         WHERE o.tenant_id = $1 AND o.order_id = CAST($2 AS bigint) AND l.line_id = CAST($3 AS bigint) \
           AND o.del_flag = '0' AND l.del_flag = '0' AND o.status IN ('APPROVED','PARTIALLY_RECEIVED','PARTIAL_RECEIVED')) t",
        &[util::opt(tenant), util::opt(order_id), util::opt(line_id)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "wm.cert_order_invalid"))?;
    Ok((row.clone(), row))
}

async fn pending_arrival_qty(conn: &mut PgConnection, tenant: &str, order_id: i64, line_id: i64) -> Result<i128, ApiError> {
    scalar_i128(
        conn,
        "SELECT COALESCE(SUM(l.quantity_arrival - COALESCE(l.received_qty, 0)), 0)::text \
         FROM wm_arrival_notice_line l JOIN wm_arrival_notice n ON n.notice_id = l.notice_id AND n.tenant_id = l.tenant_id \
         WHERE l.tenant_id = $1 AND n.purchase_order_id = CAST($2 AS bigint) AND l.attr2 = CAST($3 AS text) \
           AND n.status IN ('DRAFT','APPROVING','APPROVED','PARTIAL_RECEIVED') AND n.del_flag = '0' AND l.del_flag = '0'",
        &[util::opt(tenant), util::opt(order_id), util::opt(line_id)],
    )
    .await
}

async fn pending_receive_qty(conn: &mut PgConnection, tenant: &str, line_id: i64) -> Result<i128, ApiError> {
    scalar_i128(
        conn,
        "SELECT COALESCE(SUM(l.quantity_received), 0)::text \
         FROM wm_material_receive_line l JOIN wm_material_receive r ON r.receive_id = l.receive_id AND r.tenant_id = l.tenant_id \
         WHERE l.tenant_id = $1 AND l.purchase_line_id = CAST($2 AS bigint) \
           AND r.status IN ('DRAFT','APPROVING','APPROVED','SHELVED') AND r.del_flag = '0' AND l.del_flag = '0'",
        &[util::opt(tenant), util::opt(line_id)],
    )
    .await
}

async fn validate_storage(
    conn: &mut PgConnection,
    tenant: &str,
    warehouse_id: i64,
    area_id: i64,
    location_id: i64,
    loc: Locale,
) -> Result<(Value, Value, Value), ApiError> {
    let wh = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM wm_warehouse WHERE tenant_id = $1 AND warehouse_id = CAST($2 AS bigint) AND del_flag = '0' AND status = 1) t",
        &[util::opt(tenant), util::opt(warehouse_id)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "wm.cert_storage_invalid"))?;
    let area = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM wm_storage_area WHERE tenant_id = $1 AND area_id = CAST($2 AS bigint) AND warehouse_id = CAST($3 AS bigint) AND del_flag = '0' AND enable_flag = 1 AND COALESCE(frozen_flag, 0) = 0) t",
        &[util::opt(tenant), util::opt(area_id), util::opt(warehouse_id)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "wm.cert_storage_invalid"))?;
    let location = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM wm_storage_location WHERE tenant_id = $1 AND location_id = CAST($2 AS bigint) AND warehouse_id = CAST($3 AS bigint) AND area_id = CAST($4 AS bigint) AND del_flag = '0' AND enable_flag = 1 AND COALESCE(frozen_flag, 0) = 0) t",
        &[util::opt(tenant), util::opt(location_id), util::opt(warehouse_id), util::opt(area_id)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "wm.cert_storage_invalid"))?;
    Ok((wh, area, location))
}

async fn workflow_proof(conn: &mut PgConnection, tenant: &str, data_id: i64, service: &str) -> Result<Value, ApiError> {
    let row = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT b.process_instance_id, b.process_definition_id, b.act_status, \
            i.status AS instance_status, i.create_time, i.end_time \
         FROM wf_my_business b LEFT JOIN wf_bpmn_instance i ON i.tenant_id = b.tenant_id AND i.business_key = b.data_id \
         WHERE b.tenant_id = $1 AND b.data_id = $2 AND b.service_impl_name = $3 \
         ORDER BY b.create_time DESC NULLS LAST LIMIT 1) t",
        &[util::opt(tenant), util::opt(data_id.to_string()), util::opt(service.to_string())],
    )
    .await?;
    Ok(row.unwrap_or_else(|| json!({})))
}

fn workflow_next_status(instance_status: Option<&str>) -> Option<&'static str> {
    match instance_status {
        Some("COMPLETED") | Some("APPROVED") | Some("FINISHED") => Some("APPROVED"),
        Some("REJECTED") | Some("CANCELLED") | Some("TERMINATED") => Some("REJECTED"),
        Some("RUNNING") | Some("ACTIVE") => Some("APPROVING"),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// 一、WmCertifiedArrivalNoticeController（3）
// ---------------------------------------------------------------------------

pub async fn arrival_certified_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<CertQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, ARRIVAL_ADD, loc)?;
    let key = req_key(&body, loc)?;
    let order_id = int_of(&body, "order_id").filter(|v| *v > 0).ok_or_else(|| util::bad(loc, "wm.cert_order_invalid"))?;
    let line_id = int_of(&body, "purchase_line_id").filter(|v| *v > 0).ok_or_else(|| util::bad(loc, "wm.cert_order_invalid"))?;
    let version = int_of(&body, "expected_order_version").filter(|v| *v > 0).ok_or_else(|| util::bad(loc, "wm.cert_order_invalid"))?;
    let qty = qty4(&body, "quantity", "quantity", loc)?;
    let notice_name = str_of(&body, "noticeName", "notice_name").unwrap_or_default();
    if notice_name.is_empty() || notice_name.chars().count() > 255 {
        return Err(util::bad(loc, "wm.cert_notice_name_invalid"));
    }
    let arrival_date = date_text(&body, "arrivalDate", "arrival_date", loc, true)?;
    let remark = str_of(&body, "remark", "remark").unwrap_or_default();
    if remark.chars().count() > 500 {
        return Err(util::bad(loc, "wm.cert_remark_invalid"));
    }
    let hash = hash(&[
        &auth.tenant_id, &auth.user_id.to_string(), &key, &order_id.to_string(), &version.to_string(),
        &line_id.to_string(), &qty_text(qty), &notice_name, arrival_date.as_deref().unwrap_or(""), &remark,
    ]);

    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let (order, line) = load_approved_line(conn, &auth.tenant_id, order_id, line_id, loc).await?;
    let order_version = order.get("certified_version").and_then(Value::as_i64).unwrap_or(1);
    if order_version != version {
        return Err(util::bad(loc, "wm.cert_order_version_mismatch"));
    }
    let old = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM wm_certified_arrival_command WHERE tenant_id = $1 AND request_key = $2) t",
        &[util::opt(&auth.tenant_id), Some(key.clone())],
    )
    .await?;
    if let Some(old) = old {
        if old.get("request_hash").and_then(Value::as_str) != Some(hash.as_str())
            || old.get("actor_id").and_then(Value::as_i64) != Some(auth.user_id)
            || old.get("order_id").and_then(Value::as_i64) != Some(order_id)
            || old.get("purchase_line_id").and_then(Value::as_i64) != Some(line_id)
        {
            return Err(util::conflict(loc, "wm.cert_request_conflict"));
        }
        let notice_id = old.get("notice_id").and_then(Value::as_i64).unwrap_or(0);
        let notice = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT n.notice_id, n.notice_code, n.status, l.line_id AS notice_line_id \
             FROM wm_arrival_notice n JOIN wm_arrival_notice_line l ON l.notice_id = n.notice_id AND l.tenant_id = n.tenant_id \
             WHERE n.tenant_id = $1 AND n.notice_id = CAST($2 AS bigint) AND n.del_flag = '0') t",
            &[util::opt(&auth.tenant_id), util::opt(notice_id)],
        )
        .await?
        .ok_or_else(|| util::not_found(loc, "wm.cert_notice_missing"))?;
        tx.commit().await?;
        return Ok(ok(json!({
            "notice_id": notice.get("notice_id"),
            "notice_code": notice.get("notice_code"),
            "notice_line_id": notice.get("notice_line_id"),
            "status": notice.get("status"),
            "replayed": true,
        })));
    }

    let order_qty = micro_of(line.get("order_quantity"));
    let received = micro_of(line.get("received_quantity"));
    let pending = pending_arrival_qty(conn, &auth.tenant_id, order_id, line_id).await?;
    if received + pending + qty > order_qty {
        return Err(util::bad(loc, "wm.cert_qty_exceeds_order"));
    }

    let notice_id = util::next_id(conn, "wm_arrival_notice", "notice_id").await?;
    let line_db_id = util::next_id(conn, "wm_arrival_notice_line", "line_id").await?;
    let notice_code = util::next_doc_no(conn, "wm_arrival_notice", "notice_code", &format!("CAN{}", today())).await?;
    let material_id = line.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let vendor_id = order.get("vendor_id").and_then(Value::as_i64);
    let base_uom_id = line.get("unit").and_then(Value::as_str).unwrap_or("").to_string();
    util::exec(
        conn,
        "INSERT INTO wm_arrival_notice (notice_id, notice_code, notice_name, pur_order_code, purchase_order_id, \
            vendor_id, vendor_code, vendor_name, arrival_date, status, select_flow_id, remark, tenant_id, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, $3, $4, CAST($5 AS bigint), CAST($6 AS bigint), $7, $8, CAST($9 AS timestamptz), 'DRAFT', NULL, $10, $11, CAST($12 AS bigint), now(), '0')",
        &[
            util::opt(notice_id), Some(notice_code.clone()), Some(notice_name.clone()),
            order.get("order_no").and_then(Value::as_str).map(str::to_string),
            util::opt(order_id), vendor_id.map(|v| v.to_string()),
            order.get("vendor_code").and_then(Value::as_str).map(str::to_string),
            order.get("vendor_name").and_then(Value::as_str).map(str::to_string),
            arrival_date.clone(), Some(remark.clone()), util::opt(&auth.tenant_id), util::opt(auth.user_id),
        ],
    ).await?;
    util::exec(
        conn,
        "INSERT INTO wm_arrival_notice_line (line_id, notice_id, material_id, material_code, material_name, material_spec, \
            base_uom_id, base_uom_name, quantity_arrival, quantity_quanlified, received_qty, iqc_check, remark, attr2, \
            tenant_id, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), CAST($2 AS bigint), CAST($3 AS bigint), $4, $5, $6, $7, NULL, CAST($8 AS numeric), \
            CAST($8 AS numeric), 0, '0', $9, $10, $11, CAST($12 AS bigint), now(), '0')",
        &[
            util::opt(line_db_id), util::opt(notice_id), util::opt(material_id),
            line.get("material_code").and_then(Value::as_str).map(str::to_string),
            line.get("material_name").and_then(Value::as_str).map(str::to_string),
            line.get("material_spec").and_then(Value::as_str).map(str::to_string),
            Some(base_uom_id.clone()), Some(qty_text(qty)), Some(remark.clone()),
            Some(line_id.to_string()), util::opt(&auth.tenant_id), util::opt(auth.user_id),
        ],
    ).await?;
    util::exec(
        conn,
        "INSERT INTO wm_certified_arrival_command (tenant_id, request_key, request_hash, actor_id, order_id, \
            purchase_line_id, order_version, notice_id, notice_line_id, notice_code, vendor_id, material_id, \
            base_uom_id, quantity, arrival_date, notice_name, remark, create_time) \
         VALUES ($1, $2, $3, CAST($4 AS bigint), CAST($5 AS bigint), CAST($6 AS bigint), CAST($7 AS integer), \
            CAST($8 AS bigint), CAST($9 AS bigint), $10, CAST($11 AS bigint), CAST($12 AS bigint), $13, \
            CAST($14 AS numeric), CAST($15 AS date), $16, $17, now())",
        &[
            util::opt(&auth.tenant_id), Some(key), Some(hash), util::opt(auth.user_id), util::opt(order_id),
            util::opt(line_id), util::opt(version), util::opt(notice_id), util::opt(line_db_id),
            Some(notice_code.clone()), vendor_id.map(|v| v.to_string()), util::opt(material_id),
            Some(base_uom_id.clone()), Some(qty_text(qty)), arrival_date, Some(notice_name), Some(remark),
        ],
    ).await?;
    tx.commit().await?;
    Ok(ok(json!({
        "notice_id": notice_id, "notice_code": notice_code, "notice_line_id": line_db_id,
        "status": "DRAFT", "replayed": false,
    })))
}

pub async fn arrival_certified_submit(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<CertQuery>,
    Path(id): Path<i64>,
    raw: Bytes,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, ARRIVAL_SUBMIT, loc)?;
    let body = parse_optional_json(&raw);
    let flow = q.select_flow_id.as_deref().and_then(|v| v.parse::<i64>().ok())
        .or_else(|| int_of(&body, "select_flow_id"))
        .ok_or_else(|| util::bad(loc, "wm.flow_required"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let notice = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT notice_id, notice_code, status FROM wm_arrival_notice \
         WHERE tenant_id = $1 AND notice_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.cert_notice_missing"))?;
    if !matches!(notice.get("status").and_then(Value::as_str), Some("DRAFT") | Some("REJECTED")) {
        return Err(util::bad(loc, "bill.locked"));
    }
    let instance = format!("AN-{id}-{flow}");
    util::exec(
        conn,
        "UPDATE wm_arrival_notice SET status = 'APPROVING', select_flow_id = CAST($3 AS bigint), update_by = CAST($4 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND notice_id = CAST($2 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(id), util::opt(flow), util::opt(auth.user_id)],
    ).await?;
    util::exec(
        conn,
        "INSERT INTO wf_my_business (process_definition_key, process_instance_id, title, data_id, service_impl_name, \
            proposer, act_status, tenant_id, create_by, create_time) \
         VALUES ('wmCertifiedArrivalNoticeService', $2, $3, $4, 'wmCertifiedArrivalNoticeService', $5, 'APPROVING', $6, $7, now()) \
         ON CONFLICT (data_id) DO UPDATE SET act_status = 'APPROVING', process_instance_id = EXCLUDED.process_instance_id, update_time = now()",
        &[
            util::opt(&auth.tenant_id), Some(instance.clone()),
            notice.get("notice_code").and_then(Value::as_str).map(str::to_string),
            Some(id.to_string()), Some(auth.user_name.clone()), util::opt(&auth.tenant_id), util::opt(auth.user_id),
        ],
    ).await?;
    tx.commit().await?;
    Ok(ok(json!({"notice_id": id, "status": "APPROVING", "select_flow_id": flow, "proc_ins_id": instance})))
}

pub async fn arrival_certified_synchronize(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<CertQuery>,
    Path(id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, ARRIVAL_SUBMIT, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let status = util::scalar(
        conn,
        "SELECT status FROM wm_arrival_notice WHERE tenant_id = $1 AND notice_id = CAST($2 AS bigint) AND del_flag = '0'",
        &[util::opt(&auth.tenant_id), util::opt(id)],
    ).await?.ok_or_else(|| util::not_found(loc, "wm.cert_notice_missing"))?;
    let proof = workflow_proof(conn, &auth.tenant_id, id, "wmCertifiedArrivalNoticeService").await?;
    let next = workflow_next_status(proof.get("instance_status").and_then(Value::as_str)).unwrap_or("APPROVING");
    if matches!(status.as_str(), "DRAFT" | "APPROVING" | "REJECTED") && next != status {
        util::exec(
            conn,
            "UPDATE wm_arrival_notice SET status = $3, update_time = now() WHERE tenant_id = $1 AND notice_id = CAST($2 AS bigint)",
            &[util::opt(&auth.tenant_id), util::opt(id), Some(next.to_string())],
        ).await?;
    }
    tx.commit().await?;
    Ok(ok(json!({"notice_id": id, "status": next, "workflow": proof})))
}

// ---------------------------------------------------------------------------
// 二、WmCertifiedReceiptDraftController（3）
// ---------------------------------------------------------------------------

pub async fn receive_certified_draft(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<CertQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, RECEIVE_ADD, loc)?;
    let key = req_key(&body, loc)?;
    let order_id = int_of(&body, "order_id").filter(|v| *v > 0).ok_or_else(|| util::bad(loc, "wm.cert_order_invalid"))?;
    let line_id = int_of(&body, "purchase_line_id").filter(|v| *v > 0).ok_or_else(|| util::bad(loc, "wm.cert_order_invalid"))?;
    let version = int_of(&body, "expected_order_version").filter(|v| *v > 0).ok_or_else(|| util::bad(loc, "wm.cert_order_invalid"))?;
    let qty = qty4(&body, "quantity", "quantity", loc)?;
    let warehouse_id = int_of(&body, "warehouse_id").filter(|v| *v > 0).ok_or_else(|| util::bad(loc, "wm.cert_storage_invalid"))?;
    let area_id = int_of(&body, "area_id").filter(|v| *v > 0).ok_or_else(|| util::bad(loc, "wm.cert_storage_invalid"))?;
    let location_id = int_of(&body, "location_id").filter(|v| *v > 0).ok_or_else(|| util::bad(loc, "wm.cert_storage_invalid"))?;
    let arrival_date = date_text(&body, "actualArrivalDate", "actual_arrival_date", loc, true)?
        .unwrap_or_default();
    if arrival_date > chrono::Utc::now().format("%Y-%m-%d").to_string() {
        return Err(util::bad(loc, "wm.cert_date_invalid"));
    }
    let remark = str_of(&body, "remark", "remark").unwrap_or_default();
    let notice_id = int_of(&body, "notice_id");
    let notice_line_id = int_of(&body, "notice_line_id");
    if notice_id.is_some() != notice_line_id.is_some() {
        return Err(util::bad(loc, "wm.cert_notice_pair_invalid"));
    }
    let hash = hash(&[
        &auth.tenant_id, &auth.user_id.to_string(), &key, &order_id.to_string(), &version.to_string(),
        &line_id.to_string(), &qty_text(qty), &warehouse_id.to_string(), &area_id.to_string(),
        &location_id.to_string(), &arrival_date, &remark,
        notice_id.map(|v| v.to_string()).as_deref().unwrap_or(""),
        notice_line_id.map(|v| v.to_string()).as_deref().unwrap_or(""),
    ]);

    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let (order, line) = load_approved_line(conn, &auth.tenant_id, order_id, line_id, loc).await?;
    let order_version = order.get("certified_version").and_then(Value::as_i64).unwrap_or(1);
    if order_version != version {
        return Err(util::bad(loc, "wm.cert_order_version_mismatch"));
    }
    let old = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM wm_certified_receive_command WHERE tenant_id = $1 AND request_key = $2) t",
        &[util::opt(&auth.tenant_id), Some(key.clone())],
    ).await?;
    if let Some(old) = old {
        if old.get("request_hash").and_then(Value::as_str) != Some(hash.as_str())
            || old.get("actor_id").and_then(Value::as_i64) != Some(auth.user_id)
            || old.get("order_id").and_then(Value::as_i64) != Some(order_id)
            || old.get("purchase_line_id").and_then(Value::as_i64) != Some(line_id)
        {
            return Err(util::conflict(loc, "wm.cert_request_conflict"));
        }
        let receive_id = old.get("receive_id").and_then(Value::as_i64).unwrap_or(0);
        let head = util::one(
            conn,
                    "SELECT row_to_json(t)::text FROM (SELECT receive_id, receive_code, status FROM wm_material_receive \
         WHERE tenant_id = $1 AND receive_id = CAST($2 AS bigint) AND del_flag = '0') t",
            &[util::opt(&auth.tenant_id), util::opt(receive_id)],
        ).await?.ok_or_else(|| util::not_found(loc, "wm.cert_receive_missing"))?;
        tx.commit().await?;
        return Ok(ok(json!({
            "receive_id": head.get("receive_id"), "receive_code": head.get("receive_code"),
            "line_id": old.get("line_id"), "purchase_line_id": line_id,
            "material_id": old.get("material_id"), "base_uom_id": old.get("base_uom_id"),
            "quantity": old.get("quantity"), "status": head.get("status"),
            "replayed": true, "request_hash": hash,
        })));
    }

    validate_storage(conn, &auth.tenant_id, warehouse_id, area_id, location_id, loc).await?;
    let order_qty = micro_of(line.get("order_quantity"));
    let received = micro_of(line.get("received_quantity"));
    let committed = pending_receive_qty(conn, &auth.tenant_id, line_id).await?;
    if received.max(committed) + qty > order_qty {
        return Err(util::bad(loc, "wm.cert_qty_exceeds_order"));
    }
    let mut notice_code = None;
    if let (Some(nid), Some(nlid)) = (notice_id, notice_line_id) {
        let notice = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT n.notice_id, n.notice_code, n.status, n.purchase_order_id, \
                l.line_id AS notice_line_id, l.quantity_arrival, l.received_qty, l.material_id, l.attr2 \
             FROM wm_arrival_notice n JOIN wm_arrival_notice_line l ON l.notice_id = n.notice_id AND l.tenant_id = n.tenant_id \
             WHERE n.tenant_id = $1 AND n.notice_id = CAST($2 AS bigint) AND l.line_id = CAST($3 AS bigint) \
               AND n.del_flag = '0' AND l.del_flag = '0') t",
            &[util::opt(&auth.tenant_id), util::opt(nid), util::opt(nlid)],
        ).await?.ok_or_else(|| util::bad(loc, "wm.cert_notice_pair_invalid"))?;
        let cmd = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT notice_line_id FROM wm_certified_arrival_command WHERE tenant_id = $1 AND notice_id = CAST($2 AS bigint)) t",
            &[util::opt(&auth.tenant_id), util::opt(nid)],
        ).await?.ok_or_else(|| util::bad(loc, "wm.cert_notice_pair_invalid"))?;
        if cmd.get("notice_line_id").and_then(Value::as_i64) != Some(nlid)
            || notice.get("purchase_order_id").and_then(Value::as_i64) != Some(order_id)
            || notice.get("material_id").and_then(Value::as_i64) != line.get("material_id").and_then(Value::as_i64)
            || notice.get("attr2").and_then(Value::as_str) != Some(&line_id.to_string())
        {
            return Err(util::bad(loc, "wm.cert_notice_pair_invalid"));
        }
        if !matches!(notice.get("status").and_then(Value::as_str), Some("APPROVED") | Some("PARTIAL_RECEIVED")) {
            return Err(util::bad(loc, "wm.cert_notice_unapproved"));
        }
        let notice_pending = pending_receive_qty(conn, &auth.tenant_id, nlid).await?;
        if micro_of(notice.get("received_qty")) + notice_pending + qty > micro_of(notice.get("quantity_arrival")) {
            return Err(util::bad(loc, "wm.cert_qty_exceeds_notice"));
        }
        notice_code = notice.get("notice_code").and_then(Value::as_str).map(str::to_string);
    }

    let (wh, area, location) = validate_storage(conn, &auth.tenant_id, warehouse_id, area_id, location_id, loc).await?;
    let receive_id = util::next_id(conn, "wm_material_receive", "receive_id").await?;
    let line_db_id = util::next_id(conn, "wm_material_receive_line", "line_id").await?;
    let receive_code = util::next_doc_no(conn, "wm_material_receive", "receive_code", &format!("CR{}", today())).await?;
    let material_id = line.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let base_uom_id = line.get("unit").and_then(Value::as_str).unwrap_or("").to_string();
    util::exec(
        conn,
        "INSERT INTO wm_material_receive (receive_id, receive_code, receive_name, iqc_status, notice_id, notice_code, \
            pur_id, pur_code, vendor_id, vendor_code, vendor_name, warehouse_id, warehouse_code, warehouse_name, \
            area_id, area_code, area_name, location_id, location_code, location_name, receive_date, status, remark, \
            tenant_id, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, $3, 'PENDING', CAST($4 AS bigint), $5, CAST($6 AS bigint), $7, \
            CAST($8 AS bigint), $9, $10, CAST($11 AS bigint), $12, $13, CAST($14 AS bigint), $15, $16, \
            CAST($17 AS bigint), $18, $19, CAST($20 AS timestamptz), 'DRAFT', $21, $22, CAST($23 AS bigint), now(), '0')",
        &[
            util::opt(receive_id), Some(receive_code.clone()), Some(notice_name_or(&remark)),
            notice_id.map(|v| v.to_string()), notice_code.clone(), util::opt(order_id),
            order.get("order_no").and_then(Value::as_str).map(str::to_string),
            order.get("vendor_id").and_then(Value::as_i64).map(|v| v.to_string()),
            order.get("vendor_code").and_then(Value::as_str).map(str::to_string),
            order.get("vendor_name").and_then(Value::as_str).map(str::to_string),
            util::opt(warehouse_id), wh.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
            wh.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
            util::opt(area_id), area.get("area_code").and_then(Value::as_str).map(str::to_string),
            area.get("area_name").and_then(Value::as_str).map(str::to_string),
            util::opt(location_id), location.get("location_code").and_then(Value::as_str).map(str::to_string),
            location.get("location_name").and_then(Value::as_str).map(str::to_string),
            Some(format!("{arrival_date}T00:00:00Z")), Some(remark.clone()), util::opt(&auth.tenant_id), util::opt(auth.user_id),
        ],
    ).await?;
    util::exec(
        conn,
        "INSERT INTO wm_material_receive_line (line_id, receive_id, source_doc_line_id, purchase_line_id, \
            material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, quantity_received, \
            warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, \
            location_name, remark, notice_line_id, tenant_id, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), CAST($2 AS bigint), NULL, CAST($3 AS bigint), CAST($4 AS bigint), $5, $6, $7, \
            $8, NULL, CAST($9 AS numeric), CAST($10 AS bigint), $11, $12, CAST($13 AS bigint), $14, $15, \
            CAST($16 AS bigint), $17, $18, $19, CAST($20 AS bigint), $21, CAST($22 AS bigint), now(), '0')",
        &[
            util::opt(line_db_id), util::opt(receive_id), util::opt(line_id), util::opt(material_id),
            line.get("material_code").and_then(Value::as_str).map(str::to_string),
            line.get("material_name").and_then(Value::as_str).map(str::to_string),
            line.get("material_spec").and_then(Value::as_str).map(str::to_string),
            Some(base_uom_id.clone()), Some(qty_text(qty)),
            util::opt(warehouse_id), wh.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
            wh.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
            util::opt(area_id), area.get("area_code").and_then(Value::as_str).map(str::to_string),
            area.get("area_name").and_then(Value::as_str).map(str::to_string),
            util::opt(location_id), location.get("location_code").and_then(Value::as_str).map(str::to_string),
            location.get("location_name").and_then(Value::as_str).map(str::to_string),
            Some(remark.clone()), notice_line_id.map(|v| v.to_string()), util::opt(&auth.tenant_id), util::opt(auth.user_id),
        ],
    ).await?;
    util::exec(
        conn,
        "INSERT INTO wm_certified_receive_command (tenant_id, request_key, request_hash, actor_id, order_id, \
            purchase_line_id, receive_id, line_id, receive_code, material_id, base_uom_id, quantity, arrival_date, \
            warehouse_id, area_id, location_id, notice_id, notice_line_id, create_time) \
         VALUES ($1, $2, $3, CAST($4 AS bigint), CAST($5 AS bigint), CAST($6 AS bigint), CAST($7 AS bigint), \
            CAST($8 AS bigint), $9, CAST($10 AS bigint), $11, CAST($12 AS numeric), CAST($13 AS date), \
            CAST($14 AS bigint), CAST($15 AS bigint), CAST($16 AS bigint), CAST($17 AS bigint), CAST($18 AS bigint), now())",
        &[
            util::opt(&auth.tenant_id), Some(key), Some(hash.clone()), util::opt(auth.user_id),
            util::opt(order_id), util::opt(line_id), util::opt(receive_id), util::opt(line_db_id),
            Some(receive_code.clone()), util::opt(material_id), Some(base_uom_id.clone()), Some(qty_text(qty)),
            Some(arrival_date), util::opt(warehouse_id), util::opt(area_id), util::opt(location_id),
            notice_id.map(|v| v.to_string()), notice_line_id.map(|v| v.to_string()),
        ],
    ).await?;
    tx.commit().await?;
    Ok(ok(json!({
        "receive_id": receive_id, "receive_code": receive_code, "line_id": line_db_id,
        "purchase_line_id": line_id, "material_id": material_id, "base_uom_id": base_uom_id,
        "quantity": qty_text(qty), "status": "DRAFT_CREATED", "replayed": false, "request_hash": hash,
    })))
}

fn notice_name_or(remark: &str) -> String {
    if remark.trim().is_empty() { "认证收货".to_string() } else { remark.chars().take(255).collect() }
}

pub async fn receive_certified_submit(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<CertQuery>,
    Path(id): Path<i64>,
    raw: Bytes,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, RECEIVE_SUBMIT, loc)?;
    let mut conn = state.pool.acquire().await?;
    let certified = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT receive_id FROM wm_certified_receive_command WHERE tenant_id = $1 AND receive_id = CAST($2 AS bigint)) t",
        &[util::opt(&auth.tenant_id), util::opt(id)],
    ).await?.is_some();
    if !certified {
        return Err(util::bad(loc, "wm.cert_receive_missing"));
    }
    let rq = RecvQuery {
        lang: q.lang.clone(),
        select_flow_id: q.select_flow_id.as_deref().and_then(|v| v.parse::<i64>().ok()),
        ..Default::default()
    };
    let resp = receive_submit(State(state), Extension(auth), headers, Query(rq), Path(id), raw).await?;
    Ok(ok(resp.0.data.unwrap_or(Value::Null)))
}

pub async fn receive_certified_shelf_data(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<CertQuery>,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, RECEIVE_SHELF, loc)?;
    let line_id = int_of(&body, "line_id").filter(|v| *v > 0).ok_or_else(|| util::bad(loc, "wm.cert_line_required"))?;
    let expiry_date = date_text(&body, "expiryDate", "expiry_date", loc, true)?.unwrap_or_default();
    let production_date = date_text(&body, "productionDate", "production_date", loc, false)?;
    let vendor_batch = str_of(&body, "vendorBatchCode", "vendor_batch_code").unwrap_or_default();
    if vendor_batch.chars().count() > 64 {
        return Err(util::bad(loc, "wm.cert_batch_invalid"));
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT receive_id, status, vendor_id, warehouse_id, area_id, location_id \
         FROM wm_material_receive WHERE tenant_id = $1 AND receive_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(id)],
    ).await?.ok_or_else(|| util::not_found(loc, "wm.cert_receive_missing"))?;
    if head.get("status").and_then(Value::as_str) != Some("APPROVED") || head.get("vendor_id").and_then(Value::as_i64).is_none() {
        return Err(util::bad(loc, "wm.cert_shelf_data_state_invalid"));
    }
    let line = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM wm_material_receive_line \
         WHERE tenant_id = $1 AND receive_id = CAST($2 AS bigint) AND line_id = CAST($3 AS bigint) AND del_flag = '0') t",
        &[util::opt(&auth.tenant_id), util::opt(id), util::opt(line_id)],
    ).await?.ok_or_else(|| util::bad(loc, "wm.cert_line_required"))?;
    let existing = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT detail_id FROM wm_material_receive_detail WHERE tenant_id = $1 AND receive_id = CAST($2 AS bigint) AND line_id = CAST($3 AS bigint) AND del_flag = '0') t",
        &[util::opt(&auth.tenant_id), util::opt(id), util::opt(line_id)],
    ).await?;
    if existing.is_some() {
        return Err(util::bad(loc, "wm.cert_shelf_data_exists"));
    }
    let batch_code = if vendor_batch.is_empty() { format!("CR-{id}-{line_id}") } else { vendor_batch.clone() };
    let mut batch_id = None;
    let material_id = line.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let batch_row = util::one(
        conn,
        "SELECT batch_id, batch_code FROM wm_batch WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) AND batch_code = $3 AND del_flag = '0'",
        &[util::opt(&auth.tenant_id), util::opt(material_id), Some(batch_code.clone())],
    ).await?;
    let bid = match batch_row {
        Some(b) => b.get("batch_id").and_then(Value::as_i64).unwrap_or(0),
        None => {
            let new_id = util::next_id(conn, "wm_batch", "batch_id").await?;
            util::exec(
                conn,
                "INSERT INTO wm_batch (batch_id, tenant_id, batch_code, material_id, material_code, material_name, \
                    quantity, received_qty, issued_qty, production_date, expiry_date, vendor_batch_code, source_doc_type, \
                    source_doc_id, create_by, create_time, del_flag) \
                 VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, $6, CAST($7 AS numeric), CAST($7 AS numeric), 0, \
                    CAST($8 AS date), CAST($9 AS date), $10, 'WM_MATERIAL_RECEIVE', CAST($11 AS bigint), CAST($12 AS bigint), now(), '0')",
                &[
                    util::opt(new_id), util::opt(&auth.tenant_id), Some(batch_code.clone()), util::opt(material_id),
                    line.get("material_code").and_then(Value::as_str).map(str::to_string),
                    line.get("material_name").and_then(Value::as_str).map(str::to_string),
                    Some(val_str(line.get("quantity_received"))),
                    production_date.clone(), Some(expiry_date.clone()), Some(vendor_batch.clone()), util::opt(id), util::opt(auth.user_id),
                ],
            ).await?;
            new_id
        }
    };
    batch_id = Some(bid);
    let detail_id = util::next_id(conn, "wm_material_receive_detail", "detail_id").await?;
    util::exec(
        conn,
        "INSERT INTO wm_material_receive_detail (detail_id, line_id, receive_id, material_id, material_code, material_name, \
            material_spec, base_uom_id, base_uom_name, quantity, batch_id, batch_code, warehouse_id, warehouse_code, \
            warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, remark, \
            tenant_id, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), CAST($2 AS bigint), CAST($3 AS bigint), CAST($4 AS bigint), $5, $6, $7, $8, $9, \
            CAST($10 AS numeric), CAST($11 AS bigint), $12, CAST($13 AS bigint), $14, $15, CAST($16 AS bigint), $17, $18, \
            CAST($19 AS bigint), $20, $21, $22, $23, CAST($24 AS bigint), now(), '0')",
        &[
            util::opt(detail_id), util::opt(line_id), util::opt(id), util::opt(material_id),
            line.get("material_code").and_then(Value::as_str).map(str::to_string),
            line.get("material_name").and_then(Value::as_str).map(str::to_string),
            line.get("material_spec").and_then(Value::as_str).map(str::to_string),
            line.get("base_uom_id").and_then(Value::as_str).map(str::to_string),
            line.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
            Some(val_str(line.get("quantity_received"))),
            util::opt(bid), Some(batch_code.clone()),
            head.get("warehouse_id").and_then(Value::as_i64).map(|v| v.to_string()),
            line.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
            line.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
            head.get("area_id").and_then(Value::as_i64).map(|v| v.to_string()),
            line.get("area_code").and_then(Value::as_str).map(str::to_string),
            line.get("area_name").and_then(Value::as_str).map(str::to_string),
            head.get("location_id").and_then(Value::as_i64).map(|v| v.to_string()),
            line.get("location_code").and_then(Value::as_str).map(str::to_string),
            line.get("location_name").and_then(Value::as_str).map(str::to_string),
            Some(vendor_batch.clone()), util::opt(&auth.tenant_id), util::opt(auth.user_id),
        ],
    ).await?;
    tx.commit().await?;
    Ok(ok(json!({
        "batch_id": batch_id, "batch_code": batch_code, "line_id": line_id,
        "material_id": material_id, "quantity": line.get("quantity_received"), "expiry_date": expiry_date,
    })))
}

// ---------------------------------------------------------------------------
// 三、WmCertifiedReceiptPostingController（2）
// ---------------------------------------------------------------------------

pub async fn receive_certified_shelf(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<CertQuery>,
    Path(receive_id): Path<i64>,
    raw: Bytes,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, RECEIVE_SHELF, loc)?;
    {
        let mut conn = state.pool.acquire().await?;
        let status = util::scalar(
            &mut conn,
            "SELECT status FROM wm_material_receive WHERE tenant_id = $1 AND receive_id = CAST($2 AS bigint) AND del_flag = '0'",
            &[util::opt(&auth.tenant_id), util::opt(receive_id)],
        ).await?.ok_or_else(|| util::not_found(loc, "wm.cert_receive_missing"))?;
        if !matches!(status.as_str(), "APPROVED" | "SHELVED") {
            return Err(util::bad(loc, "wm.cert_shelf_state_invalid"));
        }
    }
    let rq = RecvQuery { lang: q.lang, ..Default::default() };
    let resp = receive_shelf(State(state), Extension(auth), headers, Query(rq), Path(receive_id), raw).await?;
    Ok(ok(resp.0.data.unwrap_or(Value::Null)))
}

pub async fn receive_certified_execute(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<CertQuery>,
    Path(receive_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, RECEIVE_EXECUTE, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT receive_id, receive_code, pur_id, status FROM wm_material_receive \
         WHERE tenant_id = $1 AND receive_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(receive_id)],
    ).await?.ok_or_else(|| util::not_found(loc, "wm.cert_receive_missing"))?;
    let lines = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, material_id, purchase_line_id, quantity_received \
         FROM wm_material_receive_line WHERE tenant_id = $1 AND receive_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY line_id) t",
        &[util::opt(&auth.tenant_id), util::opt(receive_id)],
    ).await?;
    let source_fingerprint = hash(&[
        &auth.tenant_id,
        &receive_id.to_string(),
        head.get("receive_code").and_then(Value::as_str).unwrap_or(""),
        head.get("pur_id").and_then(Value::as_i64).map(|v| v.to_string()).as_deref().unwrap_or(""),
        &lines.iter().map(|l| format!("{}:{}:{}",
            l.get("line_id").and_then(Value::as_i64).unwrap_or(0),
            l.get("material_id").and_then(Value::as_i64).unwrap_or(0),
            &val_str(l.get("quantity_received")))).collect::<Vec<_>>().join(";"),
    ]);
    let posted = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM wm_certified_receipt_posting WHERE tenant_id = $1 AND receive_id = CAST($2 AS bigint)) t",
        &[util::opt(&auth.tenant_id), util::opt(receive_id)],
    ).await?;
    if let Some(p) = posted {
        if p.get("source_fingerprint").and_then(Value::as_str) != Some(source_fingerprint.as_str()) {
            return Err(util::conflict(loc, "wm.cert_posting_fingerprint_conflict"));
        }
        tx.commit().await?;
        return Ok(ok(json!({
            "receive_id": receive_id, "replay": true,
            "source_fingerprint": source_fingerprint,
            "notification_status": p.get("notification_status"),
            "posted_at": p.get("posted_at"),
        })));
    }
    if head.get("status").and_then(Value::as_str) != Some("SHELVED") {
        return Err(util::bad(loc, "wm.cert_execute_state_invalid"));
    }
    let total: i128 = lines.iter().map(|l| micro_of(l.get("quantity_received"))).sum();
    tx.commit().await?;
    let rq = RecvQuery { lang: q.lang.clone(), ..Default::default() };
    let resp = receive_execute(State(state.clone()), Extension(auth.clone()), headers, Query(rq), Path(receive_id)).await?;
    let data = resp.0.data.unwrap_or(Value::Null);
    let mut tx = state.pool.begin().await?;
    util::exec(
        &mut tx,
        "INSERT INTO wm_certified_receipt_posting (tenant_id, receive_id, material_id, actor_id, source_fingerprint, \
            total_quantity, posted_at, notification_status) \
         VALUES ($1, CAST($2 AS bigint), CAST($3 AS bigint), CAST($4 AS bigint), $5, CAST($6 AS numeric), now(), 'PENDING') \
         ON CONFLICT (tenant_id, receive_id) DO NOTHING",
        &[
            util::opt(&auth.tenant_id), util::opt(receive_id),
            util::opt(lines.first().and_then(|l| l.get("material_id")).and_then(Value::as_i64).unwrap_or(0)),
            util::opt(auth.user_id), Some(source_fingerprint.clone()), Some(qty_text(total)),
        ],
    ).await?;
    tx.commit().await?;
    Ok(ok(json!({
        "receive_id": receive_id, "replay": false, "source_fingerprint": source_fingerprint,
        "notification_status": "PENDING", "result": data,
    })))
}

// ---------------------------------------------------------------------------
// 四、WmCertifiedReceiptRecoveryController（1）
// ---------------------------------------------------------------------------

pub async fn receive_certified_recovery(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<CertQuery>,
    Path(receive_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_any(&auth, RECEIVE_QUERY, loc)?;
    let mut conn = state.pool.acquire().await?;
    let posting = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT p.*, r.pur_id AS order_id FROM wm_certified_receipt_posting p \
         JOIN wm_material_receive r ON r.tenant_id = p.tenant_id AND r.receive_id = p.receive_id \
         WHERE p.tenant_id = $1 AND p.receive_id = CAST($2 AS bigint)) t",
        &[util::opt(&auth.tenant_id), util::opt(receive_id)],
    ).await?.ok_or_else(|| util::not_found(loc, "wm.cert_recovery_missing"))?;
    let events = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT tx_id, material_id, tx_quantity, tx_type, create_time \
         FROM wm_material_stock_tx WHERE tenant_id = $1 AND source_doc_type = 'WM_MATERIAL_RECEIVE' \
           AND source_doc_id = CAST($2 AS bigint) ORDER BY tx_id) t",
        &[util::opt(&auth.tenant_id), util::opt(receive_id)],
    ).await?;
    let consumed = !events.is_empty();
    Ok(ok(json!({
        "receive_id": receive_id,
        "order_id": posting.get("order_id"),
        "material_id": posting.get("material_id"),
        "quantity": posting.get("total_quantity"),
        "source_fingerprint": posting.get("source_fingerprint"),
        "posted_at": posting.get("posted_at"),
        "notification_status": posting.get("notification_status"),
        "consumption_state": if consumed { "CONSUMED" } else { "PENDING" },
        "consumption_events": events,
    })))
}

// ---------------------------------------------------------------------------
// 五、WmCertifiedWarehouseReadController（8）
// ---------------------------------------------------------------------------

fn domain_perms(domain: &str) -> (&'static [&'static str], &'static [&'static str]) {
    if domain == "arrivalnotice" { (ARRIVAL_QUERY, ARRIVAL_ADD) } else { (RECEIVE_QUERY, RECEIVE_ADD) }
}

async fn workflow_context_for(
    domain: &'static str,
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<CertQuery>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let (read, create) = domain_perms(&domain);
    require_any(&auth, read, loc)?;
    let mut conn = state.pool.acquire().await?;
    let db_date = util::scalar(&mut conn, "SELECT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD')", &[])
        .await?.unwrap_or_default();
    Ok(ok(json!({
        "domain": domain,
        "tenant_id": auth.tenant_id,
        "user_id": auth.user_id,
        "username": auth.user_name,
        "database_date": db_date,
        "create_allowed": has_any(&auth, create),
        "submit_allowed": has_any(&auth, if domain == "arrivalnotice" { ARRIVAL_SUBMIT } else { RECEIVE_SUBMIT }),
        "shelf_allowed": has_any(&auth, RECEIVE_SHELF),
        "execute_allowed": has_any(&auth, RECEIVE_EXECUTE),
    })))
}

async fn inbound_orders_for(
    domain: &'static str,
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<CertQuery>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let (read, _) = domain_perms(&domain);
    require_any(&auth, read, loc)?;
    let keyword = q.keyword.unwrap_or_default().trim().to_string();
    if keyword.chars().count() > 64 {
        return Err(util::bad(loc, "wm.cert_keyword_invalid"));
    }
    let mut conn = state.pool.acquire().await?;
    let pattern = format!("%{}%", keyword);
    let orders = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT o.order_id, o.order_no, o.vendor_id, o.vendor_code, o.vendor_name, \
            o.status, o.source_type, o.certified_version, o.order_date, o.select_flow_id, \
            (SELECT COALESCE(json_agg(row_to_json(l)), '[]'::json) FROM (SELECT line_id, material_id, material_code, \
                material_name, material_spec, unit, order_quantity, received_quantity, returned_quantity \
             FROM pu_purchase_order_line l WHERE l.tenant_id = o.tenant_id AND l.order_id = o.order_id AND l.del_flag = '0' \
             ORDER BY l.line_id) l) AS lines \
         FROM pu_purchase_order o WHERE o.tenant_id = $1 AND o.del_flag = '0' \
           AND o.status IN ('APPROVED','PARTIALLY_RECEIVED','PARTIAL_RECEIVED') \
           AND ($2 = '' OR o.order_no ILIKE $3 OR o.vendor_name ILIKE $3) \
         ORDER BY o.order_id DESC LIMIT 100) t",
        &[util::opt(&auth.tenant_id), Some(keyword), Some(pattern)],
    ).await?;
    Ok(ok(json!(orders)))
}

async fn order_workflow_detail_for(
    domain: &'static str,
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<CertQuery>,
    Path(id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let (read, _) = domain_perms(&domain);
    require_any(&auth, read, loc)?;
    let mut conn = state.pool.acquire().await?;
    let order = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM pu_purchase_order WHERE tenant_id = $1 AND order_id = CAST($2 AS bigint) AND del_flag = '0') t",
        &[util::opt(&auth.tenant_id), util::opt(id)],
    ).await?.ok_or_else(|| util::not_found(loc, "wm.cert_order_invalid"))?;
    let lines = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM pu_purchase_order_line WHERE tenant_id = $1 AND order_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY line_id) t",
        &[util::opt(&auth.tenant_id), util::opt(id)],
    ).await?;
    let workflow = workflow_proof(&mut conn, &auth.tenant_id, id, "puApprovedPurchaseOrder").await?;
    Ok(ok(json!({
        "domain": domain, "protection": "CERTIFIED", "source_complete": true,
        "order": order, "order_lines": lines, "workflow": workflow,
    })))
}

async fn document_workflow_detail_for(
    domain: &'static str,
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<CertQuery>,
    Path(id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let (read, _) = domain_perms(&domain);
    require_any(&auth, read, loc)?;
    let mut conn = state.pool.acquire().await?;
    if domain == "arrivalnotice" {
        let notice = util::one(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT n.*, \
                (SELECT COALESCE(json_agg(row_to_json(l)), '[]'::json) FROM (SELECT * FROM wm_arrival_notice_line l \
                 WHERE l.tenant_id = n.tenant_id AND l.notice_id = n.notice_id AND l.del_flag = '0' ORDER BY l.line_id) l) AS lines \
             FROM wm_arrival_notice n WHERE n.tenant_id = $1 AND n.notice_id = CAST($2 AS bigint) AND n.del_flag = '0') t",
            &[util::opt(&auth.tenant_id), util::opt(id)],
        ).await?.ok_or_else(|| util::not_found(loc, "wm.cert_notice_missing"))?;
        let command = util::one(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT request_key, request_hash, actor_id, order_id, purchase_line_id, \
                order_version, quantity, notice_code FROM wm_certified_arrival_command \
                WHERE tenant_id = $1 AND notice_id = CAST($2 AS bigint)) t",
            &[util::opt(&auth.tenant_id), util::opt(id)],
        ).await?.unwrap_or_else(|| json!({}));
        let workflow = workflow_proof(&mut conn, &auth.tenant_id, id, "wmCertifiedArrivalNoticeService").await?;
        return Ok(ok(json!({
            "domain": domain, "kind": "arrivalnotice", "document_id": id, "protection": "CERTIFIED",
            "source_complete": command.as_object().map(|m| !m.is_empty()).unwrap_or(false),
            "native": notice, "creations": [command], "workflow": workflow,
        })));
    }
    let receive = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT r.*, \
            (SELECT COALESCE(json_agg(row_to_json(l)), '[]'::json) FROM (SELECT * FROM wm_material_receive_line l \
             WHERE l.tenant_id = r.tenant_id AND r.receive_id = l.receive_id AND l.del_flag = '0' ORDER BY l.line_id) l) AS lines, \
            (SELECT COALESCE(json_agg(row_to_json(d)), '[]'::json) FROM (SELECT * FROM wm_material_receive_detail d \
             WHERE d.tenant_id = r.tenant_id AND r.receive_id = d.receive_id AND d.del_flag = '0' ORDER BY d.detail_id) d) AS details \
         FROM wm_material_receive r WHERE r.tenant_id = $1 AND r.receive_id = CAST($2 AS bigint) AND r.del_flag = '0') t",
        &[util::opt(&auth.tenant_id), util::opt(id)],
    ).await?.ok_or_else(|| util::not_found(loc, "wm.cert_receive_missing"))?;
    let command = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT request_key, request_hash, actor_id, order_id, purchase_line_id, \
            quantity, receive_code, notice_id, notice_line_id FROM wm_certified_receive_command \
            WHERE tenant_id = $1 AND receive_id = CAST($2 AS bigint)) t",
        &[util::opt(&auth.tenant_id), util::opt(id)],
    ).await?.unwrap_or_else(|| json!({}));
    let posting = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM wm_certified_receipt_posting WHERE tenant_id = $1 AND receive_id = CAST($2 AS bigint)) t",
        &[util::opt(&auth.tenant_id), util::opt(id)],
    ).await?.unwrap_or_else(|| json!({}));
    let workflow = workflow_proof(&mut conn, &auth.tenant_id, id, "wmCertifiedReceiptDraftService").await?;
    Ok(ok(json!({
        "domain": domain, "kind": "receive", "document_id": id, "protection": "CERTIFIED",
        "source_complete": command.as_object().map(|m| !m.is_empty()).unwrap_or(false),
        "native": receive, "creations": [command], "posting": posting, "workflow": workflow,
    })))
}

pub async fn arrival_workflow_context(
    state: State<AppState>, auth: Extension<AuthContext>, headers: HeaderMap, q: Query<CertQuery>,
) -> ApiResult<Value> {
    workflow_context_for("arrivalnotice", state, auth, headers, q).await
}

pub async fn receive_workflow_context(
    state: State<AppState>, auth: Extension<AuthContext>, headers: HeaderMap, q: Query<CertQuery>,
) -> ApiResult<Value> {
    workflow_context_for("receive", state, auth, headers, q).await
}

pub async fn arrival_inbound_orders(
    state: State<AppState>, auth: Extension<AuthContext>, headers: HeaderMap, q: Query<CertQuery>,
) -> ApiResult<Value> {
    inbound_orders_for("arrivalnotice", state, auth, headers, q).await
}

pub async fn receive_inbound_orders(
    state: State<AppState>, auth: Extension<AuthContext>, headers: HeaderMap, q: Query<CertQuery>,
) -> ApiResult<Value> {
    inbound_orders_for("receive", state, auth, headers, q).await
}

pub async fn arrival_order_workflow_detail(
    state: State<AppState>, auth: Extension<AuthContext>, headers: HeaderMap, q: Query<CertQuery>, id: Path<i64>,
) -> ApiResult<Value> {
    order_workflow_detail_for("arrivalnotice", state, auth, headers, q, id).await
}

pub async fn receive_order_workflow_detail(
    state: State<AppState>, auth: Extension<AuthContext>, headers: HeaderMap, q: Query<CertQuery>, id: Path<i64>,
) -> ApiResult<Value> {
    order_workflow_detail_for("receive", state, auth, headers, q, id).await
}

pub async fn arrival_document_workflow_detail(
    state: State<AppState>, auth: Extension<AuthContext>, headers: HeaderMap, q: Query<CertQuery>, id: Path<i64>,
) -> ApiResult<Value> {
    document_workflow_detail_for("arrivalnotice", state, auth, headers, q, id).await
}

pub async fn receive_document_workflow_detail(
    state: State<AppState>, auth: Extension<AuthContext>, headers: HeaderMap, q: Query<CertQuery>, id: Path<i64>,
) -> ApiResult<Value> {
    document_workflow_detail_for("receive", state, auth, headers, q, id).await
}
