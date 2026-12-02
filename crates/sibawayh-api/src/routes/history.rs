//! The history of lookups: `GET /v1/history`, `POST /v1/history` (the app records
//! each lookup it makes; `GET /v1/lookup` itself writes nothing), `POST /v1/history/clear`.

use axum::extract::rejection::JsonRejection;
use axum::extract::State;
use axum::Json;
use serde::{Deserialize, Serialize};
use sibawayh_db::HistoryEntry;
use utoipa::ToSchema;

use crate::error::{ApiError, ErrorBody};
use crate::routes::body;
use crate::state::AppState;

/// A lookup to record.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Looked {
    /// what was looked up, as typed; kept as the search cleans it
    pub query: String,
}

/// Clearing the history: an empty object.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Clear {}

/// The history cleared.
#[derive(Debug, Serialize, ToSchema)]
pub struct Cleared {
    /// how many lookups it held
    pub cleared: usize,
}

/// The history, the latest first; picking one looks it up again (`GET /v1/lookup?q=` with its query).
#[utoipa::path(get, path = "/v1/history", operation_id = "get_history", tag = "history",
    responses((status = 200, description = "The history", body = Vec<HistoryEntry>)))]
pub async fn list(State(state): State<AppState>) -> Result<Json<Vec<HistoryEntry>>, ApiError> {
    Ok(Json(state.with_user(|u| Ok(u.history()?)).await?))
}

/// Records a lookup, now, saved to user.db; a query looked up before moves to the top, once.
#[utoipa::path(post, path = "/v1/history", operation_id = "add_history", tag = "history",
    request_body = Looked,
    responses(
        (status = 200, description = "Recorded", body = HistoryEntry),
        (status = 400, description = "Nothing to look up", body = ErrorBody),
        (status = 415, description = "Not Content-Type: application/json", body = ErrorBody),
    ))]
pub async fn add(
    State(state): State<AppState>,
    req: Result<Json<Looked>, JsonRejection>,
) -> Result<Json<HistoryEntry>, ApiError> {
    let Looked { query } = body(req)?;
    Ok(Json(state.with_user(move |u| Ok(u.add_history(&query)?)).await?))
}

/// Empties the history; the bookmarks, translations and settings stay.
#[utoipa::path(post, path = "/v1/history/clear", operation_id = "clear_history", tag = "history",
    request_body = Clear,
    responses(
        (status = 200, description = "Cleared", body = Cleared),
        (status = 400, description = "Not an empty object", body = ErrorBody),
        (status = 415, description = "Not Content-Type: application/json", body = ErrorBody),
    ))]
pub async fn clear(
    State(state): State<AppState>,
    req: Result<Json<Clear>, JsonRejection>,
) -> Result<Json<Cleared>, ApiError> {
    let Clear {} = body(req)?;
    Ok(Json(Cleared { cleared: state.with_user(|u| Ok(u.clear_history()?)).await? }))
}
