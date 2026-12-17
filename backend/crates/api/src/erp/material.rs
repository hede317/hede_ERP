use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use hede_ERP_common::{ApiEnvelope, AppError, PageData};
use hede_ERP_domain::erp::{Material, MaterialCreate, MaterialUpdate};
use hede_ERP_infra::repositories::material;
use serde::Deserialize;

use crate::erp::page_params;
use crate::error::{ApiError, ApiResult};
use crate::routes::AppState;

#[derive(Debug, Deserialize)]
pub struct MaterialListQuery {
    pub keyword: Option<String>,
    pub status: Option<i16>,
    pub page: Option<i64>,
    #[serde(alias = "pageSize")]
    pub page_size: Option<i64>,
}

pub async fn list(
    State(state): State<AppState>,
    Query(query): Query<MaterialListQuery>,
) -> ApiResult<PageData<Material>> {
    let (page, page_size) = page_params(query.page, query.page_size);
    let (items, total) = material::list(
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
    Path(material_id): Path<i64>,
) -> ApiResult<Material> {
    let item = material::get(&state.pool, material_id)
        .await?
        .ok_or_else(|| ApiError::from(AppError::NotFound(format!("物料 {material_id} 不存在"))))?;
    Ok(Json(ApiEnvelope::ok(item)))
}

pub async fn create(
    State(state): State<AppState>,
    Json(payload): Json<MaterialCreate>,
) -> Result<(StatusCode, Json<ApiEnvelope<Material>>), ApiError> {
    let item = material::create(&state.pool, payload).await?;
    let _ = hede_ERP_infra::repositories::integration::enqueue_event(
        &state.pool,
        "material.created",
        serde_json::json!({"materialId": item.material_id, "materialCode": &item.material_code}),
    )
    .await;
    Ok((StatusCode::CREATED, Json(ApiEnvelope::ok(item))))
}

pub async fn update(
    State(state): State<AppState>,
    Json(payload): Json<MaterialUpdate>,
) -> ApiResult<Material> {
    let item = material::update(&state.pool, payload).await?;
    let _ = hede_ERP_infra::repositories::integration::enqueue_event(
        &state.pool,
        "material.updated",
        serde_json::json!({"materialId": item.material_id, "materialCode": &item.material_code}),
    )
    .await;
    Ok(Json(ApiEnvelope::ok(item)))
}

pub async fn remove(
    State(state): State<AppState>,
    Path(ids): Path<String>,
) -> ApiResult<serde_json::Value> {
    let parsed: Result<Vec<i64>, _> = ids
        .split(',')
        .filter(|value| !value.trim().is_empty())
        .map(|value| value.trim().parse::<i64>())
        .collect();
    let parsed = parsed.map_err(|_| AppError::BadRequest("物料ID格式不正确".into()))?;
    if parsed.is_empty() {
        return Err(AppError::BadRequest("物料ID不能为空".into()).into());
    }
    let deleted = material::soft_delete(&state.pool, &parsed).await?;
    let _ = hede_ERP_infra::repositories::integration::enqueue_event(
        &state.pool,
        "material.deleted",
        serde_json::json!({"materialIds": parsed, "deleted": deleted}),
    )
    .await;
    Ok(Json(ApiEnvelope::ok(
        serde_json::json!({ "deleted": deleted }),
    )))
}
