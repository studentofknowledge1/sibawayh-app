//! The /v1 routes, each with its OpenAPI description.

pub mod bookmarks;
pub mod books;
pub mod history;
pub mod items;
pub mod lookup;
pub mod settings;
pub mod status;
pub mod trail;
pub mod transfer;
pub mod translations;
pub mod words;

use axum::extract::rejection::JsonRejection;
use axum::Json;

use crate::error::ApiError;

/// A write's JSON body: not `Content-Type: application/json` is a 415, a body that is not the JSON
/// asked for a 400.
pub(crate) fn body<T>(body: Result<Json<T>, JsonRejection>) -> Result<T, ApiError> {
    match body {
        Ok(Json(t)) => Ok(t),
        Err(JsonRejection::MissingJsonContentType(_)) => Err(ApiError::UnsupportedMediaType),
        Err(e) => Err(ApiError::BadRequest(e.body_text())),
    }
}
