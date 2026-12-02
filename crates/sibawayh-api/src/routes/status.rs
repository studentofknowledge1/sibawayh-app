//! `GET /v1/status`: the app's version and where the data is (the first-run build's progress).

use axum::extract::State;
use axum::Json;
use serde::Serialize;
use sibawayh_db::firstrun::{self, Progress as DbProgress};
use utoipa::ToSchema;

use crate::error::ApiError;
use crate::state::{AppState, Data};

/// The app and its data.
#[derive(Debug, Serialize, ToSchema)]
pub struct Status {
    /// the app's version
    pub version: &'static str,
    /// building, ready or failed
    pub state: State_,
    /// while building: the step and how far into it (None before the build's first report, and once ready)
    pub progress: Option<Progress>,
    /// when failed: why
    pub error: Option<String>,
}

/// Where the data is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = State)]
pub enum State_ {
    /// the first-run build is running: the lexicon routes answer 503
    Building,
    /// the data is built and open
    Ready,
    /// the build failed
    Failed,
}

/// The first-run build's steps, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// decompressing the dbs (in bytes)
    Decompress,
    /// building the indexes (in tasks)
    Indexes,
    /// building the search (in rows)
    Search,
    /// building the UUID index (in rows)
    Ids,
}

/// A step and how far into it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
pub struct Progress {
    /// the step
    pub step: Step,
    /// done so far, in the step's unit
    pub done: u64,
    /// the step's whole
    pub total: u64,
}

impl From<DbProgress> for Progress {
    fn from(p: DbProgress) -> Self {
        let step = match p.step {
            firstrun::Step::Decompress => Step::Decompress,
            firstrun::Step::Indexes => Step::Indexes,
            firstrun::Step::Search => Step::Search,
            firstrun::Step::Ids => Step::Ids,
        };
        Progress { step, done: p.done, total: p.total }
    }
}

/// The app's version and where its data is: while the first-run build runs, its step and progress.
#[utoipa::path(get, path = "/v1/status", operation_id = "get_status", tag = "app", responses(
    (status = 200, description = "The app and its data", body = Status),
))]
pub async fn get(State(state): State<AppState>) -> Result<Json<Status>, ApiError> {
    let version = env!("CARGO_PKG_VERSION");
    Ok(Json(match state.data()? {
        Data::Building(p) => Status { version, state: State_::Building, progress: p.map(Progress::from), error: None },
        Data::Ready(_) => Status { version, state: State_::Ready, progress: None, error: None },
        Data::Failed(e) => Status { version, state: State_::Failed, progress: None, error: Some(e) },
    }))
}
