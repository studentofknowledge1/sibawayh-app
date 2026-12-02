//! `GET /v1/words/{id}`: a word by its UUID, its meanings and links.

use axum::extract::{Path, State};
use axum::Json;
use sibawayh_db::WordRows;

use crate::error::{ApiError, ErrorBody};
use crate::routes::items::parse;
use crate::state::AppState;

/// Opening a word: every derivative row with its key (two rows sharing a key share the UUID and both come back),
/// in `derivatives.id` order, each with its form as written, the db's misprint flag and correction,
/// its meanings as branches, each distinct text once with all its references, the heaviest first,
/// its synonyms and relations as the db's links record them: one target once, with all its
/// references, and the pages where the db finds it (`attestations`). A row is named by its `row`, the same as in
/// `GET /v1/items/{id}/words` and in the lookup's `matched_words`.
#[utoipa::path(get, path = "/v1/words/{id}", operation_id = "get_word", tag = "lexicon",
    params(("id" = Uuid, Path, description = "the word's UUID")),
    responses(
        (status = 200, description = "The word's rows", body = WordRows),
        (status = 400, description = "Not a UUID", body = ErrorBody),
        (status = 404, description = "No word has this UUID", body = ErrorBody),
        (status = 503, description = "The first-run build has not finished", body = ErrorBody),
    ))]
pub async fn get(State(state): State<AppState>, Path(id): Path<String>) -> Result<Json<WordRows>, ApiError> {
    let uuid = parse(&id)?;
    let found = state.with_lexicon(move |lex| Ok(lex.word(uuid)?)).await?;
    Ok(Json(found.ok_or_else(|| ApiError::NotFound(format!("no word {uuid}")))?))
}
