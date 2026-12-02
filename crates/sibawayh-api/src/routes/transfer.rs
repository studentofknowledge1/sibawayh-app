//! Export and import of user.db, whole or in part: `GET /v1/export` and `POST
//! /v1/import`, the parts picked the same way for both. lexicon.db and books.db are never in it.

use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{Query, State};
use axum::Json;
use serde::Deserialize;
use sibawayh_db::{ImportReport, Languages, Pick, UserData};
use utoipa::IntoParams;

use crate::error::{ApiError, ErrorBody};
use crate::routes::body;
use crate::state::AppState;

/// The parts picked, at least one.
#[derive(Debug, Deserialize, IntoParams)]
pub struct PickParams {
    /// the translations: `all`, or language codes separated by commas (`en,fr`)
    pub translations: Option<String>,
    /// the bookmarks
    pub bookmarks: Option<bool>,
    /// the history
    pub history: Option<bool>,
    /// the settings
    pub settings: Option<bool>,
}

fn pick(query: Result<Query<PickParams>, QueryRejection>) -> Result<Pick, ApiError> {
    let Query(p) = query.map_err(|e| ApiError::BadRequest(e.body_text()))?;
    let pick = Pick {
        translations: p.translations.as_deref().map(Languages::parse).transpose()?,
        bookmarks: p.bookmarks.unwrap_or(false),
        history: p.history.unwrap_or(false),
        settings: p.settings.unwrap_or(false),
    };
    if pick.is_empty() {
        return Err(ApiError::BadRequest("pick at least one of translations, bookmarks, history, settings".into()));
    }
    Ok(pick)
}

/// The parts of user.db picked, as a file to save: it holds only them.
#[utoipa::path(get, path = "/v1/export", operation_id = "export_user_data", tag = "user data",
    params(PickParams),
    responses(
        (status = 200, description = "The export file", body = UserData),
        (status = 400, description = "Nothing picked, or not a language code", body = ErrorBody),
    ))]
pub async fn export(
    State(state): State<AppState>,
    query: Result<Query<PickParams>, QueryRejection>,
) -> Result<Json<UserData>, ApiError> {
    let pick = pick(query)?;
    Ok(Json(state.with_user(move |u| Ok(u.export(&pick)?)).await?))
}

/// Imports the parts picked of an export file (the body) into user.db: what is there already (a translation the
/// same, as translations are compared; a bookmark of the same mark; a query in the history) is skipped, nothing
/// is duplicated; a part not picked, a setting among them, is not touched. A file with something that cannot be
/// kept is refused, nothing imported (a translation or a bookmark naming an item as a word too, so it needs the
/// lexicon: a 503 while it is built). Settings picked take effect at once; the loopback server's is never imported, a
/// `loopback` key an older file carries is ignored.
#[utoipa::path(post, path = "/v1/import", operation_id = "import_user_data", tag = "user data",
    params(PickParams),
    request_body = UserData,
    responses(
        (status = 200, description = "What was added and skipped, part by part", body = ImportReport),
        (status = 400, description = "Nothing picked, or not an export file this app can keep", body = ErrorBody),
        (status = 415, description = "Not Content-Type: application/json", body = ErrorBody),
        (status = 503, description = "The first-run build has not finished (a file with translations or bookmarks)", body = ErrorBody),
    ))]
pub async fn import(
    State(state): State<AppState>,
    query: Result<Query<PickParams>, QueryRejection>,
    req: Result<Json<UserData>, JsonRejection>,
) -> Result<Json<ImportReport>, ApiError> {
    let pick = pick(query)?;
    let data = body(req)?.picked(&pick)?;
    let uuids = data.uuids();
    if !uuids.is_empty() {
        let kinds = state.with_lexicon(move |lex| Ok(lex.kinds(&uuids)?)).await?;
        data.check_kinds(&kinds)?;
    }
    Ok(Json(state.with_user(move |u| Ok(u.import(&data)?)).await?))
}
