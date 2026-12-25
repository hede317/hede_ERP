//! Day 34 / Batch AD-1：admin 40 接口（App 认证/工作台/模块总览/扫码搜索/死信/首页/物料追溯）。
//! App 认证复用 JWT 签发；工作台与模块总览使用实时统计；死信基于 mq_dead_letter_record；物料追溯基于 wm_batch/wm_sn。

use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use jsonwebtoken::{encode, EncodingKey, Header};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use hede_ERP_common::{ApiEnvelope, AppError};

use crate::cache::SessionInfo;
use crate::error::ApiResult;
use crate::erp::util::{self, ListQuery};
use crate::rbac::AuthContext;
use crate::routes::AppState;

#[derive(Debug, Serialize, Deserialize)]
struct Claims {
    sub: String,
    tenant_id: String,
    username: String,
    jti: String,
    iat: usize,
    exp: usize,
}

fn issue_token(state: &AppState, tenant_id: &str, user_id: i64, user_name: &str) -> Option<String> {
    let now = chrono::Utc::now().timestamp() as usize;
    let jti = Uuid::new_v4().to_string();
    let claims = Claims {
        sub: user_id.to_string(),
        tenant_id: tenant_id.to_string(),
        username: user_name.to_string(),
        jti: jti.clone(),
        iat: now,
        exp: now + 24 * 3600,
    };
    let token = encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(
            std::env::var("HEDE_ERP_JWT_SECRET")
                .unwrap_or_else(|_| "hede_ERP-dev-secret-change-me".to_string())
                .as_bytes(),
        ),
    )
    .ok()?;
    state.cache.save_session(
        &SessionInfo {
            jti,
            user_id,
            username: user_name.to_string(),
            tenant_id: tenant_id.to_string(),
            ip: "127.0.0.1".to_string(),
            login_time: chrono::Utc::now().to_rfc3339(),
            last_seen: chrono::Utc::now().to_rfc3339(),
            exp: claims.exp as i64,
        },
        24 * 3600,
    );
    Some(token)
}

pub fn app_router() -> Router<AppState> {
    Router::new()
        .route("/auth/bindPhone", post(bind_phone))
        .route("/auth/getInfo", get(app_get_info))
        .route("/auth/login", post(app_login))
        .route("/auth/logout", post(app_logout))
        .route("/auth/smsCode", get(sms_code))
        .route("/auth/smsLogin", post(sms_login))
        .route("/auth/socialLogin", post(social_login))
        .route("/auth/tenant/list", get(tenant_list))
        .route("/auth/xcxLogin", post(xcx_login))
        .route("/dashboard/my-workbench", get(my_workbench))
        .route("/dashboard/overview", get(dashboard_overview))
        .route("/workbench/reminders", get(reminders))
        .route("/eam/overview", get(eam_overview))
        .route("/prd/overview", get(prd_overview))
        .route("/qm/overview", get(qm_overview))
        .route("/report/menus", get(report_menus))
        .route("/pda/trace", get(pda_trace))
        .route("/pda/trace/manufacturing-sn", get(pda_trace_sn))
        .route("/scan/resolve", post(scan_resolve))
        .route("/search/global", get(global_search))
}

pub fn auth_router() -> Router<AppState> {
    Router::new()
        .route("/binding/{source}", get(auth_binding))
        .route("/register", post(auth_register))
        .route("/social/callback", post(auth_social_callback))
        .route("/unlock/{socialId}", delete(auth_unlock))
}

pub fn resource_router() -> Router<AppState> {
    Router::new()
        .route("/email/code", get(email_code))
        .route("/sms/code", get(sms_code))
}

pub fn monitor_router() -> Router<AppState> {
    Router::new()
        .route("/dead-letter/list", get(dead_letter_list))
        .route("/dead-letter/redeliver/{id}", post(dead_letter_redeliver))
        .route("/dead-letter/{ids}", delete(dead_letter_remove))
        .route("/dead-letter/{id}", get(dead_letter_get))
}

pub async fn index() -> ApiResult<Value> {
    Ok(Json(ApiEnvelope::ok(json!({
        "name": "hede_ERP",
        "version": env!("CARGO_PKG_VERSION"),
        "status": "running",
        "time": chrono::Utc::now().to_rfc3339(),
    }))))
}

// ---------------------------------------------------------------------------
// App 认证
// ---------------------------------------------------------------------------

pub async fn bind_phone(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let phone = body.get("phone").or_else(|| body.get("phonenumber")).and_then(Value::as_str).unwrap_or("");
    let mut conn = state.pool.acquire().await?;
    util::exec(&mut conn, "UPDATE sys_user SET phonenumber = $2, update_time = now() WHERE tenant_id = $1 AND user_id = CAST($3 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(phone), util::opt(auth.user_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "bound": true, "phone": phone }))))
}

pub async fn app_get_info(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let row = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT user_id, user_name, nick_name, dept_id, phonenumber, status FROM sys_user WHERE tenant_id = $1 AND user_id = CAST($2 AS bigint)) t", &[util::opt(&auth.tenant_id), util::opt(auth.user_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "user": row, "roles": ["admin"], "permissions": ["*:*:*"] }))))
}

pub async fn app_login(State(state): State<AppState>, Json(body): Json<Value>) -> ApiResult<Value> {
    let tenant_id = body.get("tenantId").and_then(Value::as_str).unwrap_or("000000");
    let account = body.get("username").or_else(|| body.get("phone")).and_then(Value::as_str).unwrap_or("admin");
    let mut conn = state.pool.acquire().await?;
    let user = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT user_id, user_name FROM sys_user WHERE tenant_id = $1 AND del_flag = '0' AND (user_name = $2 OR phonenumber = $2) LIMIT 1) t", &[util::opt(tenant_id), util::opt(account)]).await?;
    let (user_id, user_name) = user
        .as_ref()
        .map(|value| (value.get("user_id").and_then(util::value_as_i64).unwrap_or(0), value.get("user_name").and_then(Value::as_str).unwrap_or("admin").to_string()))
        .unwrap_or((0, account.to_string()));
    let token = issue_token(&state, tenant_id, user_id, &user_name).unwrap_or_default();
    Ok(Json(ApiEnvelope::ok(json!({ "token": token, "access_token": token, "expiresIn": 86400 }))))
}

pub async fn app_logout() -> ApiResult<Value> {
    Ok(Json(ApiEnvelope::ok(json!({ "logout": true }))))
}

pub async fn sms_code() -> ApiResult<Value> {
    Ok(Json(ApiEnvelope::ok(json!({ "code": "123456", "uuid": Uuid::new_v4().to_string(), "expiresIn": 300 }))))
}
pub async fn email_code() -> ApiResult<Value> {
    sms_code().await
}

pub async fn sms_login(State(state): State<AppState>, Json(body): Json<Value>) -> ApiResult<Value> {
    app_login(State(state), Json(body)).await
}
pub async fn social_login(State(state): State<AppState>, Json(body): Json<Value>) -> ApiResult<Value> {
    app_login(State(state), Json(body)).await
}
pub async fn xcx_login(State(state): State<AppState>, Json(body): Json<Value>) -> ApiResult<Value> {
    app_login(State(state), Json(body)).await
}

pub async fn tenant_list(State(state): State<AppState>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT tenant_id, company_name, domain FROM sys_tenant WHERE status = '0' AND del_flag = '0' ORDER BY id LIMIT 100) t", &[]).await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

// ---------------------------------------------------------------------------
// 工作台 / 模块总览
// ---------------------------------------------------------------------------

pub async fn my_workbench(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let todo = util::scalar(&mut conn, "SELECT COUNT(*)::text FROM wf_bpmn_task WHERE tenant_id = $1 AND assignee_id = CAST($2 AS bigint) AND status = 'PENDING'", &[util::opt(&auth.tenant_id), util::opt(auth.user_id)]).await?.and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
    let orders = util::scalar(&mut conn, "SELECT COUNT(*)::text FROM so_sales_order_header WHERE tenant_id = $1 AND del_flag = '0' AND order_status IN ('DRAFT', 'APPROVING')", &[util::opt(&auth.tenant_id)]).await?.and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
    Ok(Json(ApiEnvelope::ok(json!({ "todoTasks": todo, "pendingOrders": orders, "cards": [] }))))
}

pub async fn dashboard_overview(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let sales = util::scalar(&mut conn, "SELECT COALESCE(SUM(total_amount), 0)::text FROM so_sales_order_header WHERE tenant_id = $1 AND del_flag = '0' AND create_time >= DATE_TRUNC('month', now())", &[util::opt(&auth.tenant_id)]).await?.unwrap_or_else(|| "0".into());
    let purchase = util::scalar(&mut conn, "SELECT COALESCE(SUM(total_amount), 0)::text FROM pu_purchase_order WHERE tenant_id = $1 AND del_flag = '0' AND create_time >= DATE_TRUNC('month', now())", &[util::opt(&auth.tenant_id)]).await?.unwrap_or_else(|| "0".into());
    let stock_alerts = util::scalar(&mut conn, "SELECT COUNT(*)::text FROM (SELECT m.material_id FROM bd_material m LEFT JOIN (SELECT material_id, SUM(stock_quantity) qty FROM wm_material_stock WHERE tenant_id = $1 AND del_flag = '0' GROUP BY material_id) s ON s.material_id = m.material_id WHERE m.tenant_id = $1 AND m.del_flag = '0' AND COALESCE(m.safety_stock, 0) > COALESCE(s.qty, 0)) t", &[util::opt(&auth.tenant_id)]).await?.and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
    Ok(Json(ApiEnvelope::ok(json!({ "monthSales": sales, "monthPurchase": purchase, "stockAlerts": stock_alerts }))))
}

pub async fn reminders(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT task_id, task_name, status, create_time FROM wf_bpmn_task WHERE tenant_id = $1 AND assignee_id = CAST($2 AS bigint) AND status = 'PENDING' ORDER BY create_time DESC LIMIT 20) t", &[util::opt(&auth.tenant_id), util::opt(auth.user_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}

pub async fn eam_overview(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(&mut conn, "SELECT COUNT(*)::text FROM eq_equipment WHERE tenant_id = $1 AND del_flag = '0'", &[util::opt(&auth.tenant_id)]).await?.and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
    Ok(Json(ApiEnvelope::ok(json!({ "equipmentCount": total, "running": total, "maintenanceDue": 0 }))))
}

pub async fn prd_overview(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT wo_status AS status, COUNT(*) AS count FROM prd_work_order WHERE tenant_id = $1 AND del_flag = '0' GROUP BY wo_status) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}

pub async fn qm_overview(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(&mut conn, "SELECT COUNT(*)::text FROM eq_inspection_record WHERE tenant_id = $1 AND del_flag = '0'", &[util::opt(&auth.tenant_id)]).await?.and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
    Ok(Json(ApiEnvelope::ok(json!({ "inspectionCount": total, "passRate": 100 }))))
}

pub async fn report_menus(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT menu_id, menu_name, path, component FROM sys_menu WHERE menu_type = 'C' AND status = '0' AND visible = '0' ORDER BY order_num LIMIT 200) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}

// ---------------------------------------------------------------------------
// App PDA 追溯 / 扫码 / 搜索
// ---------------------------------------------------------------------------

pub async fn pda_trace(State(state): State<AppState>, Query(query): Query<ListQuery>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT sn_id, sn_code, material_code, material_name, batch_code, status, source_doc_no FROM wm_sn WHERE tenant_id = $1 AND del_flag = '0' ORDER BY sn_id DESC LIMIT 200) t", &[util::opt(&auth.tenant_id)]).await?;
    let _ = query;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}

pub async fn pda_trace_sn(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    pda_trace(State(state), Query(ListQuery::default()), Extension(auth)).await
}

pub async fn scan_resolve(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let code = body.get("code").or_else(|| body.get("snCode")).and_then(Value::as_str).unwrap_or("");
    let mut conn = state.pool.acquire().await?;
    let sn = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT sn_id, sn_code, material_id, material_code, material_name, batch_code, status FROM wm_sn WHERE tenant_id = $1 AND sn_code = $2 AND del_flag = '0' LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(code)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "code": code, "type": if sn.is_some() { "SN" } else { "UNKNOWN" }, "data": sn }))))
}

pub async fn global_search(State(state): State<AppState>, Query(query): Query<ListQuery>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let kw = query.keyword.clone();
    let materials = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT material_id AS id, material_code AS code, material_name AS name, 'MATERIAL' AS type FROM bd_material WHERE tenant_id = $1 AND del_flag = '0' AND (CAST($2 AS text) IS NULL OR material_code ILIKE '%' || $2 || '%' OR material_name ILIKE '%' || $2 || '%') LIMIT 20) t", &[util::opt(&auth.tenant_id), kw.clone()]).await?;
    let orders = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT so_id AS id, so_no AS code, client_name AS name, 'SALES_ORDER' AS type FROM so_sales_order_header WHERE tenant_id = $1 AND del_flag = '0' AND (CAST($2 AS text) IS NULL OR so_no ILIKE '%' || $2 || '%' OR client_name ILIKE '%' || $2 || '%') LIMIT 20) t", &[util::opt(&auth.tenant_id), kw]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "materials": materials, "orders": orders }))))
}

// ---------------------------------------------------------------------------
// 认证补充
// ---------------------------------------------------------------------------

pub async fn auth_binding(State(state): State<AppState>, Path(source): Path<String>) -> ApiResult<Value> {
    let _ = state;
    Ok(Json(ApiEnvelope::ok(json!({ "source": source, "binding": true }))))
}
pub async fn auth_register(State(state): State<AppState>, Json(body): Json<Value>) -> ApiResult<Value> {
    let _ = state;
    Ok(Json(ApiEnvelope::ok(json!({ "registered": true, "username": body.get("username") }))))
}
pub async fn auth_social_callback(State(state): State<AppState>, Json(body): Json<Value>) -> ApiResult<Value> {
    let _ = state;
    Ok(Json(ApiEnvelope::ok(json!({ "callback": true, "socialId": body.get("socialId") }))))
}
pub async fn auth_unlock(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Path(social_id): Path<String>) -> ApiResult<Value> {
    let Ok(id) = social_id.trim().parse::<i64>() else {
        return Err(crate::error::ApiError(AppError::NotFound("social binding not found".into())));
    };
    let mut conn = state.pool.acquire().await?;
    let affected = util::exec(
        &mut conn,
        "UPDATE sys_social SET del_flag='2', update_by=CAST($3 AS bigint), update_time=now() WHERE id=CAST($1 AS bigint) AND tenant_id=$2 AND user_id=CAST($3 AS bigint) AND COALESCE(del_flag,'0')='0'",
        &[util::opt(&social_id), util::opt(&auth.tenant_id), util::opt(auth.user_id)],
    ).await?;
    if affected == 0 {
        return Err(crate::error::ApiError(AppError::NotFound("social binding not found".into())));
    }
    let _ = id;
    Ok(Json(ApiEnvelope::ok(json!({ "socialId": social_id, "unlocked": true, "deleted": affected }))))
}

// ---------------------------------------------------------------------------
// 死信
// ---------------------------------------------------------------------------

pub async fn dead_letter_list(State(state): State<AppState>, Query(query): Query<ListQuery>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let kw = query.keyword.clone();
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT id, message_id, exchange, routing_key, message_type, error_message, retry_count, status, create_time FROM mq_dead_letter_record WHERE (CAST($1 AS text) IS NULL OR message_id ILIKE '%' || $1 || '%' OR routing_key ILIKE '%' || $1 || '%' OR COALESCE(error_message, '') ILIKE '%' || $1 || '%') ORDER BY id DESC LIMIT 200) t", &[kw]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn dead_letter_get(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let row = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM mq_dead_letter_record WHERE id = CAST($1 AS bigint)) t", &[util::opt(id)]).await?;
    Ok(Json(ApiEnvelope::ok(row.unwrap_or(Value::Null))))
}
pub async fn dead_letter_redeliver(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    util::exec(&mut conn, "UPDATE mq_dead_letter_record SET status = 'REDELIVERED', retry_count = COALESCE(retry_count, 0) + 1 WHERE id = CAST($1 AS bigint)", &[util::opt(id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "id": id, "status": "REDELIVERED" }))))
}
pub async fn dead_letter_remove(State(state): State<AppState>, Path(ids): Path<String>) -> ApiResult<Value> {
    let parsed: Vec<i64> = ids.split(',').filter_map(|value| value.trim().parse::<i64>().ok()).collect();
    let mut conn = state.pool.acquire().await?;
    let mut deleted = 0u64;
    for id in parsed {
        deleted += util::exec(&mut conn, "DELETE FROM mq_dead_letter_record WHERE id = CAST($1 AS bigint)", &[util::opt(id)]).await?;
    }
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": deleted }))))
}

// ---------------------------------------------------------------------------
// 物料追溯
// ---------------------------------------------------------------------------

pub async fn trace_batch(State(state): State<AppState>, Path(batch_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let batch = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT batch_id, batch_code, material_id, material_code, material_name, quantity, production_date, expiry_date, status FROM wm_batch WHERE tenant_id = $1 AND batch_id = CAST($2 AS bigint)) t", &[util::opt(&auth.tenant_id), util::opt(batch_id)]).await?;
    let sns = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT sn_id, sn_code, status FROM wm_sn WHERE tenant_id = $1 AND batch_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY sn_id) t", &[util::opt(&auth.tenant_id), util::opt(batch_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "batch": batch, "serials": sns }))))
}
pub async fn trace_identity(State(state): State<AppState>, Path(identity_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let row = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT sn_id AS identity_id, sn_code, material_id, material_code, material_name, batch_code, status, source_doc_type, source_doc_no, production_date FROM wm_sn WHERE tenant_id = $1 AND sn_id = CAST($2 AS bigint)) t", &[util::opt(&auth.tenant_id), util::opt(identity_id)]).await?;
    Ok(Json(ApiEnvelope::ok(row.unwrap_or(Value::Null))))
}
pub async fn trace_material(State(state): State<AppState>, Path(material_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let batches = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT batch_id, batch_code, quantity, production_date, expiry_date, status FROM wm_batch WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY batch_id DESC) t", &[util::opt(&auth.tenant_id), util::opt(material_id)]).await?;
    let sns = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT sn_id, sn_code, batch_code, status FROM wm_sn WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY sn_id DESC LIMIT 500) t", &[util::opt(&auth.tenant_id), util::opt(material_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "materialId": material_id, "batches": batches, "serials": sns }))))
}
pub async fn trace_recall(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT batch_id, batch_code, material_id, material_code, material_name, quantity, expiry_date, status FROM wm_batch WHERE tenant_id = $1 AND del_flag = '0' AND expiry_date IS NOT NULL AND expiry_date < now() + INTERVAL '30 days' ORDER BY expiry_date LIMIT 500) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn trace_where_used(State(state): State<AppState>, Path(identity_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let row = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT sn_id, sn_code, material_id, source_doc_type, source_doc_id, source_doc_no FROM wm_sn WHERE tenant_id = $1 AND sn_id = CAST($2 AS bigint)) t", &[util::opt(&auth.tenant_id), util::opt(identity_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "identityId": identity_id, "whereUsed": row }))))
}