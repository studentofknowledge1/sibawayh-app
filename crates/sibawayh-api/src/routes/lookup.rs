//! `GET /v1/lookup?q=<word>`: the normal search, stage one then stage two.

use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use axum::Json;
use serde::Deserialize;
use sibawayh_db::Lookup;
use utoipa::IntoParams;

use crate::error::{ApiError, ErrorBody};
use crate::state::AppState;

/// The query.
#[derive(Debug, Deserialize, IntoParams)]
pub struct Params {
    /// the word, as typed or pasted: with or without marks; a root as its letters (`كتب`), an unused one spaced or
    /// not (`ج ف ق`, `جفق`). Invisible marks, presentation forms and the punctuation around it are cleaned off: the
    /// answer's `query` is the word searched
    pub q: Option<String>,
}

/// The normal search for a word. Stage one, the lexicon: the items the word belongs to, the one
/// spelled exactly as typed (harakat aside) first, then in the db's order (the exact written form, the forms the items
/// write most often, the item names, the weak variants), each with its UUID, its kind, its root meaning (Maqāyīs
/// leading), its counts, its weak variants (each with its books by name and title, `sources`, and the item's entries
/// where they write it so, `entries`), the roots the word is listed under when the scholars list it under two or more
/// (`exceptions`: each root named, with its UUID, `root_id`, and its proof, with the quote's place on its page where
/// the page has it, `start_b` and `end_b`, to open it highlighted; the same list under each of them: راح under روح
/// and ريح), and its words (derivative rows) whose form matched,
/// each with its own row's meanings and its `row` (`counts.words` counts all its rows: 412 for كتب). A root's, a
/// noun's or a particle's matched words come in the order the search opens them (7), the first the one that
/// opens: with harakat in the word, the rows written exactly so first; then the most meanings first, equal counts in the
/// db's order. `named` says the word is the item's name typed bare (كتب, ك ت ب): the item at its centre, no word
/// opened. A noun or a particle with no meaning and no link (لا) gives its `entries` as its references. A word
/// with no item as typed is looked up again without its leading attached particles, the fewest taken off first
/// (والمكتب: المكتب; وبالكتاب: بالكتاب, then الكتاب): the first with items answers as if typed, `found_as` naming it.
/// Only when the lexicon has nothing, stage two, for the word as typed: the books whose pages use the word, a
/// count per book (each book's hits:
/// `GET /v1/books/{book}/hits`); under 3 letters
/// `too_short`; neither, `not_found`. A word not found is an answer (200), not an error. `counts.books` counts the
/// books with an entry for the item (`entries`); the db's `items.sources` can differ by one (كتب: 21 entries, 20
/// sources). Books are named by their stable name, never a row id.
#[utoipa::path(get, path = "/v1/lookup", operation_id = "lookup", tag = "lexicon",
    params(Params),
    responses(
        (status = 200, description = "The answer: stage lexicon, books, not_found or too_short", body = Lookup),
        (status = 400, description = "No `q`", body = ErrorBody),
        (status = 503, description = "The first-run build has not finished", body = ErrorBody),
    ))]
pub async fn get(
    State(state): State<AppState>,
    query: Result<Query<Params>, QueryRejection>,
) -> Result<Json<Lookup>, ApiError> {
    let Query(params) = query.map_err(|e| ApiError::BadRequest(e.body_text()))?;
    let q = params.q.ok_or_else(|| ApiError::BadRequest("the query `q` is required".into()))?;
    Ok(Json(state.with_lexicon(move |lex| Ok(lex.lookup(&q)?)).await?))
}
