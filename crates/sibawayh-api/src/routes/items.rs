//! `GET /v1/items/{id}`: an item by its UUID; `GET /v1/items/{id}/words`: its words.

use axum::extract::{Path, State};
use axum::Json;
use sibawayh_db::{Item, Words};
use uuid::Uuid;

use crate::error::{ApiError, ErrorBody};
use crate::state::AppState;

/// An item by its UUID, whole, in the shape a lookup gives it (`GET /v1/lookup`'s `items`): its meanings, links,
/// counts, variants, entries; `via` is `id`, `named` false (no word was typed), and as no form matched, `forms`,
/// `matched_words` and `exceptions` are empty. A link's target opens by its UUID this way, never by its name.
#[utoipa::path(get, path = "/v1/items/{id}", operation_id = "get_item", tag = "lexicon",
    params(("id" = Uuid, Path, description = "the item's UUID")),
    responses(
        (status = 200, description = "The item", body = Item),
        (status = 400, description = "Not a UUID", body = ErrorBody),
        (status = 404, description = "No item has this UUID", body = ErrorBody),
        (status = 503, description = "The first-run build has not finished", body = ErrorBody),
    ))]
pub async fn get(State(state): State<AppState>, Path(id): Path<String>) -> Result<Json<Item>, ApiError> {
    let uuid = parse(&id)?;
    let found = state.with_lexicon(move |lex| Ok(lex.item_by_id(uuid)?)).await?;
    Ok(Json(found.ok_or_else(|| ApiError::NotFound(format!("no item {uuid}")))?))
}

/// Opening a root: its words, each a derivative row with its form as written, its
/// UUID, its `row` among the rows of that UUID and its counts of distinct meanings, links and attestations, in the db's
/// order (`derivatives.id`; the fan sorts them). A word with 0 meanings is greyed and still opens, to its pages
/// and its links. Two rows sharing a key share a UUID. An item with no words branch (a noun, a
/// particle, an unused or held item) has none.
#[utoipa::path(get, path = "/v1/items/{id}/words", operation_id = "get_item_words", tag = "lexicon",
    params(("id" = Uuid, Path, description = "the item's UUID")),
    responses(
        (status = 200, description = "The item's words", body = Words),
        (status = 400, description = "Not a UUID", body = ErrorBody),
        (status = 404, description = "No item has this UUID", body = ErrorBody),
        (status = 503, description = "The first-run build has not finished", body = ErrorBody),
    ))]
pub async fn words(State(state): State<AppState>, Path(id): Path<String>) -> Result<Json<Words>, ApiError> {
    let uuid = parse(&id)?;
    let found = state.with_lexicon(move |lex| Ok(lex.words_of(uuid)?)).await?;
    Ok(Json(found.ok_or_else(|| ApiError::NotFound(format!("no item {uuid}")))?))
}

pub(crate) fn parse(id: &str) -> Result<Uuid, ApiError> {
    Uuid::parse_str(id).map_err(|_| ApiError::BadRequest(format!("not a UUID: {id}")))
}
