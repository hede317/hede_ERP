use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use hede_ERP_common::{ApiEnvelope, AppError};

pub struct ApiError(pub AppError);

impl From<AppError> for ApiError {
    fn from(value: AppError) -> Self {
        Self(value)
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(value: sqlx::Error) -> Self {
        Self(AppError::Database(value))
    }
}

/// 返回给客户端的错误文本：业务错误直接使用内部消息（已按请求语言本地化），
/// 数据库/内部错误保留英文前缀方便排查。
pub fn error_message(err: &AppError) -> String {
    match err {
        AppError::Database(inner) => format!("database error: {inner}"),
        AppError::Internal(inner) => format!("internal error: {inner}"),
        AppError::NotFound(message)
        | AppError::BadRequest(message)
        | AppError::Conflict(message)
        | AppError::Forbidden(message)
        | AppError::Unauthorized(message)
        | AppError::Unavailable(message) => message.clone(),
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = match &self.0 {
            AppError::Database(_) | AppError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
            AppError::NotFound(_) => StatusCode::NOT_FOUND,
            AppError::BadRequest(_) => StatusCode::BAD_REQUEST,
            AppError::Conflict(_) => StatusCode::CONFLICT,
            AppError::Forbidden(_) => StatusCode::FORBIDDEN,
            AppError::Unauthorized(_) => StatusCode::UNAUTHORIZED,
            AppError::Unavailable(_) => StatusCode::SERVICE_UNAVAILABLE,
        };
        (status, Json(ApiEnvelope::<()>::err(error_message(&self.0)))).into_response()
    }
}

pub type ApiResult<T> = Result<Json<ApiEnvelope<T>>, ApiError>;
