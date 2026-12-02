//! The books (books.db): `GET /v1/books`, the library; `GET /v1/books/{book}/pages/{page}`, a page with a quote's place on it, and
//! `GET /v1/books/{book}/hits`, stage two's hits of a word in one book.

use axum::extract::rejection::QueryRejection;
use axum::extract::{Path, Query, State};
use axum::Json;
use serde::Deserialize;
use sibawayh_db::{BookHits, BookPage, LibraryBook, QuotePlace};
use utoipa::IntoParams;

use crate::error::{ApiError, ErrorBody};
use crate::state::AppState;

/// The most pages one window of hits holds.
pub const MAX_LIMIT: u32 = 100;
/// The pages a window of hits holds when the request names none.
pub const DEFAULT_LIMIT: u32 = 20;

/// The library: every book of books.db, the lexicon's 27 (`lexicon`) and the 11 gharib books, in
/// books.db's order, each with its `kind` as stored, the page it opens at (its first; none when books.db does not
/// have its pages) and its author's year of death (`death`, Hijri, as books.db holds it; null where it holds none).
/// The lookups' stage two stays on the lexicon's 27 (6).
#[utoipa::path(get, path = "/v1/books", operation_id = "get_library", tag = "books", responses(
    (status = 200, description = "The books", body = [LibraryBook]),
    (status = 503, description = "The first-run build has not finished", body = ErrorBody),
))]
pub async fn library(State(state): State<AppState>) -> Result<Json<Vec<LibraryBook>>, ApiError> {
    Ok(Json(state.with_lexicon(|lex| Ok(lex.library()?)).await?))
}

/// The quote to highlight, as its reference gives it (`page_id`, `start_b`, `end_page`, `end_b`): all four or none.
#[derive(Debug, Deserialize, IntoParams)]
pub struct PageParams {
    /// the page id the quote starts on (the reference's `page_id`)
    pub quote_page: Option<i64>,
    /// its first byte there (`start_b`)
    pub start_b: Option<i64>,
    /// the page id it ends on (`end_page`)
    pub end_page: Option<i64>,
    /// its end byte there (`end_b`)
    pub end_b: Option<i64>,
}

/// A book's page: its text and footnotes as books.db holds them, its printed volume and page,
/// the previous and next page ids to turn the book, and, given a reference's quote, the quote's part on this page as
/// a byte range of the text to highlight (a quote over two pages has its part on each; on another page, none).
#[utoipa::path(get, path = "/v1/books/{book}/pages/{page}", operation_id = "get_book_page", tag = "books",
    params(
        ("book" = String, Path, description = "the book's stable name (`lisan`, `maqayis`…)"),
        ("page" = i64, Path, description = "Shamela's page id, as a reference gives it"),
        PageParams,
    ),
    responses(
        (status = 200, description = "The page", body = BookPage),
        (status = 400, description = "Not a page id, a quote given in part, or its place not on the page", body = ErrorBody),
        (status = 404, description = "No such book or page", body = ErrorBody),
        (status = 503, description = "The first-run build has not finished", body = ErrorBody),
    ))]
pub async fn page(
    State(state): State<AppState>,
    Path((book, page)): Path<(String, String)>,
    query: Result<Query<PageParams>, QueryRejection>,
) -> Result<Json<BookPage>, ApiError> {
    let Query(p) = query.map_err(|e| ApiError::BadRequest(e.body_text()))?;
    let page_id: i64 = page.parse().map_err(|_| ApiError::BadRequest(format!("not a page id: {page}")))?;
    let quote = match (p.quote_page, p.start_b, p.end_page, p.end_b) {
        (Some(quote_page), Some(start_b), Some(end_page), Some(end_b)) => {
            Some(QuotePlace { quote_page, start_b, end_page, end_b })
        }
        (None, None, None, None) => None,
        _ => return Err(ApiError::BadRequest("a quote is quote_page, start_b, end_page and end_b, all four".into())),
    };
    let name = book.clone();
    let found = state.with_lexicon(move |lex| Ok(lex.book_page(&name, page_id, quote)?)).await?;
    Ok(Json(found.ok_or_else(|| ApiError::NotFound(format!("no page {page_id} in {book}")))?))
}

/// The word and the window of pages.
#[derive(Debug, Deserialize, IntoParams)]
pub struct HitsParams {
    /// the word, as typed (cleaned and folded as the lookup's query); at least 3 letters
    pub q: Option<String>,
    /// the first page of the window, from 0 in the book's order (default 0)
    pub offset: Option<u32>,
    /// the most pages in the window, 1 to 100 (default 20)
    pub limit: Option<u32>,
}

/// Stage two in one book (a tab per book of the lookup's `books`): the book's pages that use the
/// word, in the book's order, a window of them at a time, each hit with up to 40 letters (and their marks) on each
/// side and its place on the page (opens it: `GET /v1/books/{book}/pages/{page}`). `pages` counts all the book's
/// pages that use it.
#[utoipa::path(get, path = "/v1/books/{book}/hits", operation_id = "get_book_hits", tag = "books",
    params(("book" = String, Path, description = "the book's stable name"), HitsParams),
    responses(
        (status = 200, description = "The window's hits", body = BookHits),
        (status = 400, description = "No `q`, under 3 letters (`too short`), or a limit not in 1-100", body = ErrorBody),
        (status = 404, description = "No such book", body = ErrorBody),
        (status = 503, description = "The first-run build has not finished", body = ErrorBody),
    ))]
pub async fn hits(
    State(state): State<AppState>,
    Path(book): Path<String>,
    query: Result<Query<HitsParams>, QueryRejection>,
) -> Result<Json<BookHits>, ApiError> {
    let Query(p) = query.map_err(|e| ApiError::BadRequest(e.body_text()))?;
    let q = p.q.ok_or_else(|| ApiError::BadRequest("the query `q` is required".into()))?;
    let limit = p.limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(ApiError::BadRequest(format!("limit {limit} is not in 1-{MAX_LIMIT}")));
    }
    let offset = p.offset.unwrap_or(0);
    let name = book.clone();
    let found = state.with_lexicon(move |lex| Ok(lex.book_hits(&name, &q, offset, limit)?)).await?;
    Ok(Json(found.ok_or_else(|| ApiError::NotFound(format!("no book {book}")))?))
}
