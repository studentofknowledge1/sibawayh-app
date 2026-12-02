//! `GET /v1/trail`: the trail of a problem report: the last calls to the lexicon and
//! the books, in order, with the app's version and the dbs' sha256s. It holds nothing from user.db: only the routes
//! that read the lexicon and the books are recorded, and those never read user.db.

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::Response;
use axum::Json;
use serde::Serialize;
use sibawayh_db::DbHash;
use utoipa::ToSchema;

use crate::error::ApiError;
use crate::state::AppState;

/// What the user saw, to copy into a report: replaying `calls` (each a GET) on an app of the same `version` over the
/// same `dbs` gives the same responses, byte for byte.
#[derive(Debug, Serialize, ToSchema)]
pub struct Trail {
    /// the app's version
    pub version: &'static str,
    /// lexicon.db and books.db, with the sha256s data/SOURCE.md records (none while the first-run build runs)
    pub dbs: Vec<DbHash>,
    /// the last calls (at most 100), the oldest first: each a path with its query, `/v1/lookup?q=…`
    pub calls: Vec<String>,
}

/// The trail of the last calls to the lexicon and the books, ready to copy into a report.
#[utoipa::path(get, path = "/v1/trail", operation_id = "get_trail", tag = "app", responses(
    (status = 200, description = "The trail", body = Trail),
))]
pub async fn get(State(state): State<AppState>) -> Result<Json<Trail>, ApiError> {
    let dbs = match state.lexicon() {
        Ok(_) => state.with_lexicon(|lex| Ok(lex.dbs().to_vec())).await?,
        Err(_) => Vec::new(),
    };
    Ok(Json(Trail { version: env!("CARGO_PKG_VERSION"), dbs, calls: state.trail()? }))
}

/// The middleware around the lexicon and books routes: keeps each call in the trail once answered, unless the
/// answer is "the data is being built" (a replay on built data would answer otherwise).
pub(crate) async fn record(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let call = req.uri().path_and_query().map(|p| p.as_str().to_owned());
    let res = next.run(req).await;
    if res.status() != StatusCode::SERVICE_UNAVAILABLE {
        if let Some(call) = call {
            state.record(call);
        }
    }
    res
}
