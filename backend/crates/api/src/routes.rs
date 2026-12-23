use axum::extract::State;
use axum::http::{header, HeaderName, HeaderValue, Method};
use axum::middleware;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use hede_ERP_common::ApiEnvelope;
use hede_ERP_domain::system::Module;
use sqlx::PgPool;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

use crate::cache::CacheStore;
use crate::error::ApiResult;
use crate::{admin, app_sch, auth, erp, flow, generic, i18n_admin, integration, legacy, openapi, pda, rbac, report, search, station, system};

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub cache: CacheStore,
}

pub fn build_router(state: AppState) -> Router {
    let guard_state = state.clone();
    Router::new()
        .route("/health", get(health))
        // ---- Day 34 / Batch AD-1：admin 40 接口 ----
        .route("/api/v1/app/auth/bindPhone", post(admin::bind_phone))
        .route("/api/v1/app/auth/getInfo", get(admin::app_get_info))
        .route("/api/v1/app/auth/login", post(admin::app_login))
        .route("/api/v1/app/auth/logout", post(admin::app_logout))
        .route("/api/v1/app/auth/smsCode", get(admin::sms_code))
        .route("/api/v1/app/auth/smsLogin", post(admin::sms_login))
        .route("/api/v1/app/auth/socialLogin", post(admin::social_login))
        .route("/api/v1/app/auth/tenant/list", get(admin::tenant_list))
        .route("/api/v1/app/auth/xcxLogin", post(admin::xcx_login))
        .route("/api/v1/app/dashboard/my-workbench", get(admin::my_workbench))
        .route("/api/v1/app/dashboard/overview", get(admin::dashboard_overview))
        .route("/api/v1/app/workbench/reminders", get(admin::reminders))
        .route("/api/v1/app/eam/overview", get(admin::eam_overview))
        .route("/api/v1/app/prd/overview", get(admin::prd_overview))
        .route("/api/v1/app/qm/overview", get(admin::qm_overview))
        .route("/api/v1/app/report/menus", get(admin::report_menus))
        .route("/api/v1/app/pda/trace", get(admin::pda_trace))
        .route("/api/v1/app/pda/trace/manufacturing-sn", get(admin::pda_trace_sn))
        .route("/api/v1/app/scan/resolve", post(admin::scan_resolve))
        .route("/api/v1/app/search/global", get(admin::global_search))
        .route("/api/v1/auth/binding/{source}", get(admin::auth_binding))
        .route("/api/v1/auth/register", post(admin::auth_register))
        .route("/api/v1/auth/social/callback", post(admin::auth_social_callback))
        .route("/api/v1/auth/unlock/{socialId}", delete(admin::auth_unlock))
        .route("/api/v1/resource/email/code", get(admin::email_code))
        .route("/api/v1/resource/sms/code", get(admin::sms_code))
        .route("/api/v1/monitor/dead-letter/list", get(admin::dead_letter_list))
        .route("/api/v1/monitor/dead-letter/redeliver/{id}", post(admin::dead_letter_redeliver))
        .route("/api/v1/monitor/dead-letter/{id}", get(admin::dead_letter_get).delete(admin::dead_letter_remove))

        .route("/", get(admin::index))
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
        .nest("/api/v1", report::router())
        .nest("/api/v1/mes", station::router())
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
