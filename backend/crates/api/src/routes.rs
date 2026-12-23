use axum::extract::State;
use axum::http::{header, HeaderName, HeaderValue, Method};
use axum::middleware;
use axum::routing::get;
use axum::{Json, Router};
use hede_ERP_common::ApiEnvelope;
use hede_ERP_domain::system::Module;
use sqlx::PgPool;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

use crate::cache::CacheStore;
use crate::error::ApiResult;
use crate::{app_sch, auth, erp, flow, generic, i18n_admin, integration, legacy, openapi, pda, rbac, search, system};

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub cache: CacheStore,
}

pub fn build_router(state: AppState) -> Router {
    let guard_state = state.clone();
    Router::new()
        .route("/health", get(health))
        .route("/openapi.json", get(openapi::openapi))
        .route("/api/v1/modules", get(list_modules))
        .route("/api/v1/search", get(search::global_search))
        // ---- 字典数据查询（任意登录用户，供各业务页面下拉与状态字典使用） ----
        .route("/api/v1/dict/{dict_type}", get(system::dict_by_type))
        // ---- 六语言国际化 ----
        .route("/api/v1/i18n/locales", get(generic::i18n_locales))
        .route("/api/v1/i18n/entries", get(generic::i18n_entries))
        // ---- 元数据驱动的通用数据访问（全库数据表） ----
        .route("/api/v1/meta/tables", get(generic::meta_tables))
        .route("/api/v1/meta/tables/{table}", get(generic::meta_table_detail))
        .route(
            "/api/v1/generic/{table}",
            get(generic::list).post(generic::create),
        )
        .route(
            "/api/v1/generic/{table}/{id}",
            get(generic::get_one)
                .put(generic::update)
                .delete(generic::remove),
        )
        // ---- 原 Vue 兼容认证 ----
        .nest("/auth", auth::router())
        .route("/system/user/getInfo", get(auth::get_info))
        .route("/getInfo", get(auth::get_info))
        .route("/getRouters", get(auth::get_routers))
        // ---- 领域接口 ----
        .nest("/api/v1/system/i18n", i18n_admin::router())
        .nest("/api/v1/system", system::router())
        .nest("/api/v1/erp", erp::router())
        .nest("/api/v1/ai", flow::router())
        .nest("/api/v1/app", app_sch::router())
        .nest("/api/v1/app/pda", pda::router())
        .nest("/api/v1/integration", integration::router())
        .nest("/erp", legacy::router())
        .with_state(state)
        .layer(middleware::from_fn_with_state(guard_state, rbac::guard))
        .layer(TraceLayer::new_for_http())
        .layer(cors_layer())
}

/// CORS：默认宽松（本地开发）；设置 HEDE_ERP_CORS_ORIGINS（逗号分隔）后仅允许列出的来源。
fn cors_layer() -> CorsLayer {
    let list = std::env::var("HEDE_ERP_CORS_ORIGINS").unwrap_or_default();
    let origins: Vec<HeaderValue> = list.split(',').filter(|s| !s.trim().is_empty()).filter_map(|s| s.trim().parse().ok()).collect();
    if origins.is_empty() {
        return CorsLayer::permissive();
    }
    CorsLayer::new()
        .allow_origin(origins)
        .allow_methods([Method::GET, Method::POST, Method::PUT, Method::DELETE, Method::PATCH, Method::OPTIONS])
        .allow_headers([
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
            header::ACCEPT,
            HeaderName::from_static("x-locale"),
            HeaderName::from_static("x-api-key"),
        ])
}

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "status": "ok",
        "service": "hede_ERP",
        "locales": hede_ERP_common::i18n::Locale::ALL.iter().map(|l| l.code()).collect::<Vec<_>>(),
    }))
}

async fn list_modules(State(state): State<AppState>) -> ApiResult<Vec<Module>> {
    let rows = sqlx::query_as::<_, Module>(
        "SELECT id, code, name, domain, enabled FROM core_module ORDER BY id",
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(ApiEnvelope::ok(rows)))
}
