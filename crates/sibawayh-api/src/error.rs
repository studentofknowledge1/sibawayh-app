//! The API's errors and the one place they become responses: a status and `{"error", "message"}`.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;
use utoipa::ToSchema;

/// What a request can fail on.
#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    /// nothing has this id, or no route this path
    #[error("{0}")]
    NotFound(String),
    /// the route exists, not with this method
    #[error("{0}")]
    MethodNotAllowed(String),
    /// the request is malformed
    #[error("{0}")]
    BadRequest(String),
    /// the app has not set up its API yet (the custom URI scheme, in the first moments of a launch)
    #[error("the app is starting; ask again in a moment")]
    Starting,
    /// the first-run build has not finished
    #[error("the data is being built; GET /v1/status tells how far")]
    Building,
    /// the first-run build failed
    #[error("the data could not be built: {0}")]
    BuildFailed(String),
    /// a loopback request whose Host is not 127.0.0.1 or localhost on the server's port
    #[error("the Host must be 127.0.0.1:{0} or localhost:{0}")]
    ForbiddenHost(u16),
    /// a request to the app's scheme from a page that is not the app's own window
    #[error("the Origin {0} is not the app's window")]
    ForbiddenOrigin(String),
    /// a write that is not `Content-Type: application/json`
    #[error("a write must be Content-Type: application/json")]
    UnsupportedMediaType,
    /// the change cannot be made as asked (a port already in use; a translation or a bookmark there already)
    #[error("{0}")]
    Conflict(String),
    /// a db error
    #[error(transparent)]
    Db(#[from] sibawayh_db::Error),
    /// anything else that should not happen
    #[error("internal error: {0}")]
    Internal(String),
}

/// An error's body.
#[derive(Debug, Serialize, ToSchema)]
pub struct ErrorBody {
    /// a stable code: not_found, method_not_allowed, bad_request, starting, building, build_failed, forbidden_host,
    /// forbidden_origin, unsupported_media_type, conflict, internal
    pub error: &'static str,
    /// what happened, in English
    pub message: String,
}

impl ApiError {
    fn status_and_code(&self) -> (StatusCode, &'static str) {
        match self {
            ApiError::NotFound(_) => (StatusCode::NOT_FOUND, "not_found"),
            ApiError::MethodNotAllowed(_) => (StatusCode::METHOD_NOT_ALLOWED, "method_not_allowed"),
            ApiError::BadRequest(_) => (StatusCode::BAD_REQUEST, "bad_request"),
            ApiError::Starting => (StatusCode::SERVICE_UNAVAILABLE, "starting"),
            ApiError::Building => (StatusCode::SERVICE_UNAVAILABLE, "building"),
            ApiError::BuildFailed(_) => (StatusCode::INTERNAL_SERVER_ERROR, "build_failed"),
            ApiError::ForbiddenHost(_) => (StatusCode::FORBIDDEN, "forbidden_host"),
            ApiError::ForbiddenOrigin(_) => (StatusCode::FORBIDDEN, "forbidden_origin"),
            ApiError::UnsupportedMediaType => (StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported_media_type"),
            ApiError::Conflict(_) => (StatusCode::CONFLICT, "conflict"),
            ApiError::Db(
                sibawayh_db::Error::BadPlace(_) | sibawayh_db::Error::TooShort(_) | sibawayh_db::Error::Invalid(_),
            ) => (StatusCode::BAD_REQUEST, "bad_request"),
            ApiError::Db(sibawayh_db::Error::Duplicate(_)) => (StatusCode::CONFLICT, "conflict"),
            ApiError::Db(_) | ApiError::Internal(_) => (StatusCode::INTERNAL_SERVER_ERROR, "internal"),
        }
    }
}

impl ApiError {
    /// The error as a plain HTTP response, its body already serialized (the custom URI scheme's).
    pub fn into_http(self) -> http::Response<Vec<u8>> {
        let (status, error) = self.status_and_code();
        let body = ErrorBody { error, message: self.to_string() };
        // serializing a struct of two strings cannot fail; were it to, the status still says it
        let mut res = http::Response::new(serde_json::to_vec(&body).unwrap_or_default());
        *res.status_mut() = status;
        res.headers_mut().insert(http::header::CONTENT_TYPE, http::HeaderValue::from_static("application/json"));
        res
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, error) = self.status_and_code();
        (status, Json(ErrorBody { error, message: self.to_string() })).into_response()
    }
}
