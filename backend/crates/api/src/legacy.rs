//! 原 Vue 前端的兼容层：路径与原 Spring Controller 对齐（/erp/...），
//! 响应改为 RuoYi 风格的 {code,msg,data} 与 {code,msg,rows,total}。

use axum::extract::{Extension, Path, Query, State};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use hede_ERP_common::i18n::{t, Locale};
use hede_ERP_common::AppError;
use hede_ERP_domain::erp::{
    MaterialCreate, MaterialUpdate, SalesOrderCreate, SalesOrderUpdate,
};
use hede_ERP_infra::repositories::{material, sales_order};
use serde::Serialize;
use serde_json::{json, Value};

use crate::erp::material::MaterialListQuery;
use crate::erp::page_params;
use crate::erp::sales_order::{ActionQuery, OrderListQuery};
use crate::rbac::AuthContext;
use crate::routes::AppState;

fn ok<T: Serialize>(data: T) -> Json<Value> {
    Json(json!({"code": 200, "msg": "操作成功", "data": data}))
}

fn table<T: Serialize>(rows: Vec<T>, total: i64) -> Json<Value> {
    Json(json!({"code": 200, "msg": "查询成功", "rows": rows, "total": total}))
}

fn fail(err: AppError) -> Json<Value> {
    Json(json!({"code": 500, "msg": err.to_string()}))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/bd/material/list", get(material_list))
        .route(
            "/bd/material/{material_id}",
            get(material_get).delete(material_remove),
        )
        .route("/bd/material", post(material_add).put(material_edit))
        .route("/so/orderheader/list", get(order_list))
        .route("/so/orderheader/listLine/{so_no}", get(order_list_lines))
        .route(
            "/so/orderheader/listLineById/{line_id}",
            get(order_get_line),
        )
        .route("/so/orderheader/confirm/{so_id}", put(order_confirm))
        .route("/so/orderheader/cancel/{so_id}", put(order_cancel))
        .route("/so/orderheader/close/{so_id}", put(order_close))
        .route("/so/orderheader/{so_id}", get(order_get))
        .route("/so/orderheader", post(order_add).put(order_edit))
}

async fn material_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<MaterialListQuery>,
) -> Json<Value> {
    let (page, page_size) = page_params(query.page, query.page_size);
    // Day 15：租户取当前登录用户上下文，不再硬编码 "000000"
    match material::list(&state.pool, query.keyword, query.status, page, page_size, &auth.tenant_id).await {
        Ok((items, total)) => table(items, total),
        Err(err) => fail(AppError::from(err)),
    }
}

async fn material_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(material_id): Path<i64>,
) -> Json<Value> {
    match material::get(&state.pool, material_id, &auth.tenant_id).await {
        Ok(Some(item)) => ok(item),
        Ok(None) => fail(AppError::NotFound(t(Locale::Zh, "material.not_found").to_string())),
        Err(err) => fail(AppError::from(err)),
    }
}

async fn material_add(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(payload): Json<MaterialCreate>,
) -> Json<Value> {
    match material::create(&state.pool, payload, &auth.tenant_id, Locale::Zh).await {
        Ok(item) => ok(item),
        Err(err) => fail(err),
    }
}

async fn material_edit(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(payload): Json<MaterialUpdate>,
) -> Json<Value> {
    match material::update(&state.pool, payload, &auth.tenant_id, Locale::Zh).await {
        Ok(item) => ok(item),
        Err(err) => fail(err),
    }
}

async fn material_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(ids): Path<String>,
) -> Json<Value> {
    let parsed: Result<Vec<i64>, _> = ids
        .split(',')
        .filter(|value| !value.trim().is_empty())
        .map(|value| value.trim().parse::<i64>())
        .collect();
    match parsed {
        Ok(ids) if !ids.is_empty() => match material::soft_delete(&state.pool, &ids, &auth.tenant_id).await {
            Ok(deleted) => ok(json!({"deleted": deleted})),
            Err(err) => fail(AppError::from(err)),
        },
        _ => fail(AppError::BadRequest(t(Locale::Zh, "material.id_invalid").to_string())),
    }
}

async fn order_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<OrderListQuery>,
) -> Json<Value> {
    let (page, page_size) = page_params(query.page, query.page_size);
    match sales_order::list(
        &state.pool,
        &auth.tenant_id,
        query.keyword,
        query.status,
        None,
        page,
        page_size,
    )
    .await
    {
        Ok((items, total)) => table(items, total),
        Err(err) => fail(AppError::from(err)),
    }
}

async fn order_get(State(state): State<AppState>, Path(so_id): Path<i64>) -> Json<Value> {
    match sales_order::detail(&state.pool, so_id, Locale::Zh).await {
        Ok(detail) => ok(detail),
        Err(err) => fail(err),
    }
}

async fn order_add(
    State(state): State<AppState>,
    Json(payload): Json<SalesOrderCreate>,
) -> Json<Value> {
    match sales_order::create_order(&state.pool, payload, Locale::Zh).await {
        Ok(detail) => ok(detail),
        Err(err) => fail(err),
    }
}

async fn order_edit(
    State(state): State<AppState>,
    Json(payload): Json<SalesOrderUpdate>,
) -> Json<Value> {
    match sales_order::update_order(&state.pool, payload, Locale::Zh).await {
        Ok(detail) => ok(detail),
        Err(err) => fail(err),
    }
}

async fn order_confirm(State(state): State<AppState>, Path(so_id): Path<i64>) -> Json<Value> {
    match sales_order::confirm_order(&state.pool, so_id, Locale::Zh).await {
        Ok(detail) => ok(detail),
        Err(err) => fail(err),
    }
}

async fn order_cancel(
    State(state): State<AppState>,
    Path(so_id): Path<i64>,
    Query(query): Query<ActionQuery>,
) -> Json<Value> {
    match sales_order::cancel_order(&state.pool, so_id, query.reason, Locale::Zh).await {
        Ok(detail) => ok(detail),
        Err(err) => fail(err),
    }
}

async fn order_close(
    State(state): State<AppState>,
    Path(so_id): Path<i64>,
    Query(query): Query<ActionQuery>,
) -> Json<Value> {
    match sales_order::close_order(&state.pool, so_id, query.reason, Locale::Zh).await {
        Ok(detail) => ok(detail),
        Err(err) => fail(err),
    }
}

async fn order_list_lines(
    State(state): State<AppState>,
    Path(so_no): Path<String>,
) -> Json<Value> {
    match sales_order::list_lines_by_so_no(&state.pool, &so_no, Locale::Zh).await {
        Ok(lines) => ok(lines),
        Err(err) => fail(err),
    }
}

async fn order_get_line(
    State(state): State<AppState>,
    Path(line_id): Path<i64>,
) -> Json<Value> {
    match sales_order::get_line(&state.pool, line_id).await {
        Ok(Some(line)) => ok(line),
        Ok(None) => fail(AppError::NotFound(t(Locale::Zh, "so.not_found").to_string())),
        Err(err) => fail(AppError::from(err)),
    }
}
