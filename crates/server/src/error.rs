use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

#[derive(Debug)]
pub enum AppError {
    NotFound,
    Unauthorized,
    Forbidden,
    TooManyAttempts,
    BadRequest(String),
    /// Not ready yet, ask again shortly (a stream Premiumize is still
    /// fetching): 202 with {fetching: true, name, progress 0..1}.
    Fetching { name: String, progress: f64 },
    Internal(anyhow::Error),
}

pub type AppResult<T> = Result<T, AppError>;

impl<E: Into<anyhow::Error>> From<E> for AppError {
    fn from(e: E) -> AppError {
        AppError::Internal(e.into())
    }
}

pub fn bad(msg: impl Into<String>) -> AppError {
    AppError::BadRequest(msg.into())
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        match self {
            AppError::NotFound => (StatusCode::NOT_FOUND, "not found").into_response(),
            AppError::Unauthorized => (StatusCode::UNAUTHORIZED, "sign in first").into_response(),
            AppError::Forbidden => (StatusCode::FORBIDDEN, "this account can't do that").into_response(),
            AppError::TooManyAttempts => {
                (StatusCode::TOO_MANY_REQUESTS, "too many attempts, try again in a few minutes").into_response()
            }
            AppError::BadRequest(msg) => (StatusCode::BAD_REQUEST, msg).into_response(),
            AppError::Fetching { name, progress } => {
                (StatusCode::ACCEPTED, axum::Json(serde_json::json!({ "fetching": true, "name": name, "progress": progress }))).into_response()
            }
            AppError::Internal(e) => {
                tracing::error!("internal error: {e:#}");
                (StatusCode::INTERNAL_SERVER_ERROR, "internal error").into_response()
            }
        }
    }
}
