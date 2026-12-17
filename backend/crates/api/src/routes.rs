use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use hede_common::ApiEnvelope;
use hede_domain::system::Module;
use sqlx::PgPool;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

use crate::error::ApiResult;
use crate::auth::CaptchaStore;
use crate::{auth, erp, integration, legacy, openapi};

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub captcha: CaptchaStore,
}

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/openapi.json", get(openapi::openapi))
        .route("/api/v1/modules", get(list_modules))
        .nest("/auth", auth::router())
        .route("/system/user/getInfo", get(auth::get_info))
        .route("/getInfo", get(auth::get_info))
        .route("/getRouters", get(auth::get_routers))
        .nest("/api/v1/erp", erp::router())
        .nest("/api/v1/integration", integration::router())
        .nest("/erp", legacy::router())
        .with_state(state)
        .layer(TraceLayer::new_for_http())
        .layer(CorsLayer::permissive())
}

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "status": "ok",
        "service": "hede-ERP"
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
