use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use hede_ERP_common::i18n::t;
use hede_ERP_common::{ApiEnvelope, AppError, PageData};
use hede_ERP_domain::erp::{MaterialCreate, MaterialUpdate};
use hede_ERP_infra::repositories::material;
use serde::Deserialize;
use serde_json::Value;

use crate::erp::page_params;
use crate::erp::util::{self, ListQuery};
use crate::error::{ApiError, ApiResult};
use crate::generic::{load_field_perms, strip_response_fields, strip_write_fields};
use crate::locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;

#[derive(Debug, Deserialize)]
pub struct MaterialListQuery {
    pub keyword: Option<String>,
    pub status: Option<i16>,
    pub page: Option<i64>,
    #[serde(alias = "pageSize")]
    pub page_size: Option<i64>,
}

fn camel_key(col: &str) -> String {
    col.split('_')
        .enumerate()
        .map(|(idx, part)| {
            if idx == 0 {
                part.to_string()
            } else {
                let mut chars = part.chars();
                match chars.next() {
                    Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                    None => String::new(),
                }
            }
        })
        .collect::<String>()
}

fn strip_payload(payload: &mut Value, perms: &std::collections::HashMap<String, String>) {
    strip_write_fields(payload, perms);
    if let Some(map) = payload.as_object_mut() {
        // 物料接口响应/请求使用 camelCase，而字段权限按数据库列名（snake_case）配置
        for col in perms.keys() {
            map.remove(col);
            map.remove(&camel_key(col));
        }
    }
}

fn strip_material_response(mut value: Value, perms: &std::collections::HashMap<String, String>) -> Value {
    strip_response_fields(&mut value, perms);
    if let Some(map) = value.as_object_mut() {
        for (col, perm_type) in perms {
            if perm_type == "HIDDEN" {
                map.remove(&camel_key(col));
            }
        }
    }
    value
}

pub async fn list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<MaterialListQuery>,
) -> ApiResult<PageData<Value>> {
    let _ = locale::resolve(&headers, None);
    let (page, page_size) = page_params(query.page, query.page_size);
    let (items, total) = material::list(
        &state.pool,
        query.keyword,
        query.status,
        page,
        page_size,
        &auth.tenant_id,
    )
    .await?;
    let perms = load_field_perms(&state.pool, &auth, "bd_material").await;
    let items: Vec<Value> = items
        .into_iter()
        .map(|item| {
            strip_material_response(serde_json::to_value(&item).unwrap_or(Value::Null), &perms)
        })
        .collect();
    Ok(Json(ApiEnvelope::ok(PageData {
        items,
        total,
        page,
        page_size,
    })))
}

pub async fn get(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(material_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let item = material::get(&state.pool, material_id, &auth.tenant_id)
        .await?
        .ok_or_else(|| ApiError::from(AppError::NotFound(t(locale, "material.not_found").to_string())))?;
    let perms = load_field_perms(&state.pool, &auth, "bd_material").await;
    let value = strip_material_response(serde_json::to_value(&item).unwrap_or(Value::Null), &perms);
    Ok(Json(ApiEnvelope::ok(value)))
}

pub async fn create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(mut payload): Json<Value>,
) -> Result<(StatusCode, Json<ApiEnvelope<Value>>), ApiError> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let perms = load_field_perms(&state.pool, &auth, "bd_material").await;
    strip_payload(&mut payload, &perms);
    let input: MaterialCreate = serde_json::from_value(payload)
        .map_err(|_| util::bad(locale, "bill.required"))?;
    let item = material::create(&state.pool, input, &auth.tenant_id, locale).await?;
    let _ = hede_ERP_infra::repositories::integration::enqueue_event(
        &state.pool,
        "material.created",
        serde_json::json!({"materialId": item.material_id, "materialCode": &item.material_code}),
    )
    .await;
    let value = strip_material_response(serde_json::to_value(&item).unwrap_or(Value::Null), &perms);
    Ok((StatusCode::CREATED, Json(ApiEnvelope::ok(value))))
}

pub async fn update(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(mut payload): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let perms = load_field_perms(&state.pool, &auth, "bd_material").await;
    strip_payload(&mut payload, &perms);
    let input: MaterialUpdate = serde_json::from_value(payload)
        .map_err(|_| util::bad(locale, "bill.required"))?;
    let item = material::update(&state.pool, input, &auth.tenant_id, locale).await?;
    let _ = hede_ERP_infra::repositories::integration::enqueue_event(
        &state.pool,
        "material.updated",
        serde_json::json!({"materialId": item.material_id, "materialCode": &item.material_code}),
    )
    .await;
    let value = strip_material_response(serde_json::to_value(&item).unwrap_or(Value::Null), &perms);
    Ok(Json(ApiEnvelope::ok(value)))
}

pub async fn remove(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(ids): Path<String>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let parsed: Result<Vec<i64>, _> = ids
        .split(',')
        .filter(|value| !value.trim().is_empty())
        .map(|value| value.trim().parse::<i64>())
        .collect();
    let parsed = parsed.map_err(|_| util::bad(locale, "material.id_invalid"))?;
    if parsed.is_empty() {
        return Err(util::bad(locale, "material.id_required"));
    }
    let deleted = material::soft_delete(&state.pool, &parsed, &auth.tenant_id).await?;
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
