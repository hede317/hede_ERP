use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use hede_ERP_common::{ApiEnvelope, AppError, PageData};
use hede_ERP_domain::erp::{
    SalesOrderCreate, SalesOrderDetail, SalesOrderHeader, SalesOrderLine, SalesOrderUpdate,
};
use hede_ERP_infra::repositories::sales_order;
use serde::Deserialize;

use crate::erp::page_params;
use crate::error::{ApiError, ApiResult};
use crate::routes::AppState;

#[derive(Debug, Deserialize)]
pub struct OrderListQuery {
    pub keyword: Option<String>,
    pub status: Option<String>,
    pub page: Option<i64>,
    #[serde(alias = "pageSize")]
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct ActionQuery {
    pub reason: Option<String>,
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
    Query(query): Query<OrderListQuery>,
) -> ApiResult<PageData<SalesOrderHeader>> {
    let (page, page_size) = page_params(query.page, query.page_size);
    let (items, total) = sales_order::list(
        &state.pool,
        query.keyword,
        query.status,
        page,
        page_size,
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(PageData {
        items,
        total,
        page,
        page_size,
    })))
}

pub async fn get(
    State(state): State<AppState>,
    Path(so_id): Path<i64>,
) -> ApiResult<SalesOrderDetail> {
    let detail = sales_order::detail(&state.pool, so_id).await?;
    Ok(Json(ApiEnvelope::ok(detail)))
}

pub async fn create(
    State(state): State<AppState>,
    Json(payload): Json<SalesOrderCreate>,
) -> Result<(StatusCode, Json<ApiEnvelope<SalesOrderDetail>>), ApiError> {
    let detail = sales_order::create_order(&state.pool, payload).await?;
    emit(&state.pool, "sales_order.created", &detail).await;
    Ok((StatusCode::CREATED, Json(ApiEnvelope::ok(detail))))
}

pub async fn update(
    State(state): State<AppState>,
    Json(payload): Json<SalesOrderUpdate>,
) -> ApiResult<SalesOrderDetail> {
    let detail = sales_order::update_order(&state.pool, payload).await?;
    emit(&state.pool, "sales_order.updated", &detail).await;
    Ok(Json(ApiEnvelope::ok(detail)))
}

pub async fn confirm(
    State(state): State<AppState>,
    Path(so_id): Path<i64>,
) -> ApiResult<SalesOrderDetail> {
    let detail = sales_order::confirm_order(&state.pool, so_id).await?;
    emit(&state.pool, "sales_order.confirmed", &detail).await;
    Ok(Json(ApiEnvelope::ok(detail)))
}

pub async fn cancel(
    State(state): State<AppState>,
    Path(so_id): Path<i64>,
    Query(query): Query<ActionQuery>,
) -> ApiResult<SalesOrderDetail> {
    let detail = sales_order::cancel_order(&state.pool, so_id, query.reason).await?;
    emit(&state.pool, "sales_order.cancelled", &detail).await;
    Ok(Json(ApiEnvelope::ok(detail)))
}

pub async fn close(
    State(state): State<AppState>,
    Path(so_id): Path<i64>,
    Query(query): Query<ActionQuery>,
) -> ApiResult<SalesOrderDetail> {
    let detail = sales_order::close_order(&state.pool, so_id, query.reason).await?;
    emit(&state.pool, "sales_order.closed", &detail).await;
    Ok(Json(ApiEnvelope::ok(detail)))
}

pub async fn list_lines_by_no(
    State(state): State<AppState>,
    Path(so_no): Path<String>,
) -> ApiResult<Vec<SalesOrderLine>> {
    let lines = sales_order::list_lines_by_so_no(&state.pool, &so_no).await?;
    Ok(Json(ApiEnvelope::ok(lines)))
}

pub async fn get_line(
    State(state): State<AppState>,
    Path(line_id): Path<i64>,
) -> ApiResult<SalesOrderLine> {
    let line = sales_order::get_line(&state.pool, line_id)
        .await?
        .ok_or_else(|| ApiError::from(AppError::NotFound(format!("销售订单行 {line_id} 不存在"))))?;
    Ok(Json(ApiEnvelope::ok(line)))
}
