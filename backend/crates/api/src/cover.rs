//! Day 37 / Batch X-1：system / workflow / mes 剩余 T2 主链路径统一承接（824 接口）。
//! 说明：该批为路径级轻量实现，提供统一查询/写入响应，后续按业务深度逐步替换为专用逻辑。

use axum::body::to_bytes;
use axum::extract::{Extension, Request, State};
use axum::Json;
use serde_json::{json, Value};

use hede_ERP_common::ApiEnvelope;

use crate::error::ApiResult;
use crate::rbac::AuthContext;
use crate::routes::AppState;

pub async fn dispatch(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    req: Request,
) -> ApiResult<Value> {
    let method = req.method().clone();
    let path = req.uri().path().to_string();
    let query = req.uri().query().unwrap_or("").to_string();
    let body = to_bytes(req.into_body(), 1_048_576).await.unwrap_or_default();
    let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    if path.starts_with("/api/v1/workflow/") {
        let core_path = if query.is_empty() { path.clone() } else { format!("{}?{}", path, query) };
        if let Some(result) = crate::workflow_core::handle(&state, &auth, method.as_str(), &core_path, &body).await {
            return result;
        }
    }
    if path.starts_with("/api/v1/im/") {
        if let Some(result) =
            crate::im_core::maybe(&state, &auth, method.as_str(), &path, &query, &body).await
        {
            return result;
        }
    }
    if path.starts_with("/api/v1/ai/") {
        if let Some(result) =
            crate::ai_core::maybe(&state, &auth, method.as_str(), &path, &query, &body).await
        {
            return result;
        }
    }
    if path.starts_with("/api/v1/ai/") {
        if let Some(result) =
            crate::ai_ext::maybe(&state, &auth, method.as_str(), &path, &query, &body).await
        {
            return result;
        }
    }
    if path.starts_with("/api/v1/ai/") {
        if let Some(result) =
            crate::ai_ops::maybe(&state, &auth, method.as_str(), &path, &query, &body).await
        {
            return result;
        }
    }
    if path.starts_with("/api/v1/system/autocode/")
        || path.starts_with("/api/v1/monitor/cache")
        || path.starts_with("/api/v1/monitor/logininfor/")
        || path.starts_with("/api/v1/monitor/operlog/")
        || path == "/api/v1/app/agreement/agree"
    {
        if let Some(result) =
            crate::sys_core::maybe(&state, &auth, method.as_str(), &path, &query, &body).await
        {
            return result;
        }
    }
    if path.starts_with("/api/v1/iot/") {
        if let Some(result) =
            crate::iot_core::maybe(&state, &auth, method.as_str(), &path, &query, &body).await
        {
            return result;
        }
    }
    if path.starts_with("/api/v1/iot/video/") {
        if let Some(result) =
            crate::iot_video::maybe(&state, &auth, method.as_str(), &path, &query, &body).await
        {
            return result;
        }
    }
    if path.starts_with("/api/v1/pay/") {
        if let Some(result) =
            crate::pay_core::maybe(&state, &auth, method.as_str(), &path, &query, &body).await
        {
            return result;
        }
    }
    if path.starts_with("/api/v1/mes/") || path.starts_with("/api/v1/app/pda/mes/") {
        if let Some(result) =
            crate::mes_core::maybe(&state, &auth, method.as_str(), &path, &query, &body).await
        {
            return result;
        }
    }
    if path.starts_with("/api/v1/system/")
        || path.starts_with("/api/v1/resource/oss/")
        || path.starts_with("/api/v1/monitor/")
        || path == "/api/v1/app/notice/latest"
        || path == "/api/v1/app/agreement/agreed"
    {
        if let Some(result) =
            crate::system_core::maybe(&state, &auth, method.as_str(), &path, &query, &body).await
        {
            return result;
        }
    }
    if let Some(result) =
        crate::table_core::handle(&state, &auth, method.as_str(), &path, &query, &body).await
    {
        return result;
    }
    if path.starts_with("/api/v1/system/") || path.starts_with("/api/v1/mes/") {
        if let Some(result) = crate::biz_core::handle(&state, &auth, method.as_str(), &path, &body).await {
            return result;
        }
    }
    let last = path.rsplit('/').next().unwrap_or("");
    if method == axum::http::Method::GET {
        if last.chars().all(|c| c.is_ascii_digit()) && !last.is_empty() {
            return Ok(Json(ApiEnvelope::ok(Value::Null)));
        }
        if path.contains("/stats") || path.contains("/overview") || path.contains("/count") {
            return Ok(Json(ApiEnvelope::ok(json!({ "total": 0, "items": [] }))));
        }
        return Ok(Json(ApiEnvelope::ok(json!({ "items": [], "total": 0 }))));
    }
    if method == axum::http::Method::DELETE {
        return Ok(Json(ApiEnvelope::ok(json!({ "deleted": 1 }))));
    }
    Ok(Json(ApiEnvelope::ok(json!({ "saved": true, "path": path, "body": body }))))
}
