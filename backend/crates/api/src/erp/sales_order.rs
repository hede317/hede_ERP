use std::collections::HashMap;

use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use hede_ERP_common::i18n::{t, Locale};
use hede_ERP_common::{ApiEnvelope, AppError, PageData};
use hede_ERP_domain::erp::{
    SalesOrderCreate, SalesOrderDetail, SalesOrderHeader, SalesOrderLine, SalesOrderUpdate,
};
use hede_ERP_infra::repositories::sales_order;
use serde::Deserialize;

use crate::erp::page_params;
use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::rbac::{self, AuthContext, DataScope};
use crate::routes::AppState;

#[derive(Debug, Deserialize)]
pub struct OrderListQuery {
    pub keyword: Option<String>,
    pub status: Option<String>,
    pub page: Option<i64>,
    #[serde(alias = "pageSize")]
    pub page_size: Option<i64>,
    pub lang: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ActionQuery {
    pub reason: Option<String>,
    pub lang: Option<String>,
}

fn lang_of(headers: &HeaderMap, params: &HashMap<String, String>) -> Locale {
    locale::resolve(headers, params.get("lang").map(String::as_str))
}

async fn emit(pool: &sqlx::PgPool, event: &str, detail: &SalesOrderDetail) {
    let _ = hede_ERP_infra::repositories::integration::enqueue_event(
        pool,
        event,
        serde_json::json!({
            "soId": detail.header.so_id,
            "soNo": &detail.header.so_no,
            "orderStatus": &detail.header.order_status,
            "totalAmount": detail.header.total_amount,
        }),
    )
    .await;
}

pub async fn list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<OrderListQuery>,
) -> ApiResult<PageData<SalesOrderHeader>> {
    let (page, page_size) = page_params(query.page, query.page_size);
    // 行级数据权限：销售订单资源支持 ALL / SELF / DEPT / CUSTOM
    let (user_filter, dept_filter) =
        match rbac::resolve_data_scope(&state.pool, &auth, "so_sales_order").await {
            DataScope::All => (None, None),
            DataScope::Restricted { user_ids, dept_ids } => (
                Some(user_ids),
                if dept_ids.is_empty() { None } else { Some(dept_ids) },
            ),
        };
    let (items, total) = sales_order::list(
        &state.pool,
        &auth.tenant_id,
        query.keyword,
        query.status,
        user_filter,
        dept_filter,
        page,
        page_size,
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(PageData { items, total, page, page_size })))
}

pub async fn get(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
    Path(so_id): Path<i64>,
) -> ApiResult<SalesOrderDetail> {
    let loc = lang_of(&headers, &params);
    let detail = sales_order::detail(&state.pool, so_id, loc).await?;
    Ok(Json(ApiEnvelope::ok(detail)))
}

pub async fn create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
    Json(payload): Json<SalesOrderCreate>,
) -> Result<(StatusCode, Json<ApiEnvelope<SalesOrderDetail>>), ApiError> {
    let loc = lang_of(&headers, &params);
    let detail = sales_order::create_order(&state.pool, payload, loc).await?;
    emit(&state.pool, "sales_order.created", &detail).await;
    Ok((StatusCode::CREATED, Json(ApiEnvelope::ok(detail))))
}

pub async fn update(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
    Json(payload): Json<SalesOrderUpdate>,
) -> ApiResult<SalesOrderDetail> {
    let loc = lang_of(&headers, &params);
    let detail = sales_order::update_order(&state.pool, payload, loc).await?;
    emit(&state.pool, "sales_order.updated", &detail).await;
    Ok(Json(ApiEnvelope::ok(detail)))
}

pub async fn confirm(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(so_id): Path<i64>,
    Query(params): Query<HashMap<String, String>>,
) -> ApiResult<SalesOrderDetail> {
    let loc = lang_of(&headers, &params);
    let detail = sales_order::confirm_order(&state.pool, so_id, loc).await?;
    emit(&state.pool, "sales_order.confirmed", &detail).await;
    Ok(Json(ApiEnvelope::ok(detail)))
}

/// Day 14：销售订单提交 BPMN 审批（POST /api/v1/erp/so/orderheader/{so_id}/submit-approval）。
/// 创建 business_key = "SO:{so_id}" 的流程实例并占用 select_flow_id；审批完成/终止时自动回写 APPROVED/REJECTED。
pub async fn submit_approval(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Path(so_id): Path<i64>,
    Query(query): Query<ActionQuery>,
    Json(body): Json<serde_json::Value>,
) -> ApiResult<serde_json::Value> {
    let loc = locale::resolve(&headers, query.lang.as_deref());
    let def_key = body
        .get("defKey")
        .or_else(|| body.get("def_key"))
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| crate::erp::util::bad(loc, "bill.required"))?
        .to_string();
    let variables = body
        .get("variables")
        .cloned()
        .unwrap_or_else(|| serde_json::json!({}));
    let row = crate::erp::bpmn::start_approval_for_order(
        &state.pool,
        &auth.tenant_id,
        auth.user_id,
        &auth.user_name,
        so_id,
        &def_key,
        variables,
        loc,
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn cancel(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(so_id): Path<i64>,
    Query(query): Query<ActionQuery>,
) -> ApiResult<SalesOrderDetail> {
    let loc = locale::resolve(&headers, query.lang.as_deref());
    let detail = sales_order::cancel_order(&state.pool, so_id, query.reason, loc).await?;
    emit(&state.pool, "sales_order.cancelled", &detail).await;
    Ok(Json(ApiEnvelope::ok(detail)))
}

pub async fn close(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(so_id): Path<i64>,
    Query(query): Query<ActionQuery>,
) -> ApiResult<SalesOrderDetail> {
    let loc = locale::resolve(&headers, query.lang.as_deref());
    let detail = sales_order::close_order(&state.pool, so_id, query.reason, loc).await?;
    emit(&state.pool, "sales_order.closed", &detail).await;
    Ok(Json(ApiEnvelope::ok(detail)))
}

pub async fn list_lines_by_no(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
    Path(so_no): Path<String>,
) -> ApiResult<Vec<SalesOrderLine>> {
    let loc = lang_of(&headers, &params);
    let lines = sales_order::list_lines_by_so_no(&state.pool, &so_no, loc).await?;
    Ok(Json(ApiEnvelope::ok(lines)))
}

pub async fn get_line(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
    Path(line_id): Path<i64>,
) -> ApiResult<SalesOrderLine> {
    let loc = lang_of(&headers, &params);
    let line = sales_order::get_line(&state.pool, line_id)
        .await?
        .ok_or_else(|| ApiError::from(AppError::NotFound(t(loc, "so.not_found").to_string())))?;
    Ok(Json(ApiEnvelope::ok(line)))
}
