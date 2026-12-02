//! Bookmarks: `GET /v1/bookmarks`, `POST /v1/bookmarks` and `POST
//! /v1/bookmarks/delete`; a word or an item by its UUID, a page by its book and page, in user.db.

use std::collections::{BTreeMap, BTreeSet};

use axum::extract::rejection::JsonRejection;
use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use serde::Serialize;
use sibawayh_db::{Bookmark, Lexicon, Mark, PagePlace};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::error::{ApiError, ErrorBody};
use crate::routes::body;
use crate::state::AppState;

/// A bookmark, and whether the data open now has what it opens.
#[derive(Debug, Serialize, ToSchema)]
pub struct ListedBookmark {
    /// what it opens
    pub mark: Mark,
    /// the item or the word as the lexicon showed it when it was bookmarked; none for a page (its `place` names it)
    pub label: Option<String>,
    /// a page's book (its title and author), printed volume and page, from books.db; none for an item or a word, or
    /// a page books.db does not have
    pub place: Option<PagePlace>,
    /// when it was made, UTC (ISO 8601)
    pub at: String,
    /// whether the lexicon (or books.db) has it; false after a new lexicon.db lost its UUID: the bookmark is kept and
    /// listed, never deleted
    pub found: bool,
}

/// What the data open now has of the bookmarks' marks: the nodes found, and the pages found with their places; one
/// query for the nodes and one for the pages.
struct Found {
    ids: BTreeSet<Uuid>,
    pages: BTreeMap<(String, i64), PagePlace>,
}

impl Found {
    fn of(lex: &Lexicon, bs: &[Bookmark]) -> sibawayh_db::Result<Self> {
        let (mut ids, mut pages): (BTreeSet<Uuid>, BTreeSet<(String, i64)>) = Default::default();
        for b in bs {
            match &b.mark {
                Mark::Item { id } | Mark::Word { id } => {
                    ids.insert(*id);
                }
                Mark::Page { book, page } => {
                    pages.insert((book.clone(), *page));
                }
            }
        }
        Ok(Found { ids: lex.found(&ids)?, pages: lex.pages(&pages)? })
    }

    fn listed(&self, b: Bookmark) -> ListedBookmark {
        let (place, found) = match &b.mark {
            Mark::Item { id } | Mark::Word { id } => (None, self.ids.contains(id)),
            Mark::Page { book, page } => {
                let place = self.pages.get(&(book.clone(), *page)).cloned();
                let found = place.is_some();
                (place, found)
            }
        };
        ListedBookmark { mark: b.mark, label: b.label, place, at: b.at, found }
    }
}

async fn listed(state: &AppState, bs: Vec<Bookmark>) -> Result<Vec<ListedBookmark>, ApiError> {
    let (bs, found) = state
        .with_lexicon(move |lex| {
            let found = Found::of(lex, &bs)?;
            Ok((bs, found))
        })
        .await?;
    Ok(bs.into_iter().map(|b| found.listed(b)).collect())
}

/// The bookmarks, the latest first.
#[utoipa::path(get, path = "/v1/bookmarks", operation_id = "get_bookmarks", tag = "history",
    responses(
        (status = 200, description = "The bookmarks", body = Vec<ListedBookmark>),
        (status = 503, description = "The first-run build has not finished", body = ErrorBody),
    ))]
pub async fn list(State(state): State<AppState>) -> Result<Json<Vec<ListedBookmark>>, ApiError> {
    let bs = state.with_user(|u| Ok(u.bookmarks()?)).await?;
    Ok(Json(listed(&state, bs).await?))
}

/// Bookmarks an item or a word of the lexicon (by its UUID, of that kind) or a page of books.db (by its book and
/// page), saved to user.db.
#[utoipa::path(post, path = "/v1/bookmarks", operation_id = "add_bookmark", tag = "history",
    request_body = Mark,
    responses(
        (status = 201, description = "Bookmarked", body = ListedBookmark),
        (status = 400, description = "Not a mark", body = ErrorBody),
        (status = 404, description = "No such item, word or page", body = ErrorBody),
        (status = 409, description = "Bookmarked already", body = ErrorBody),
        (status = 415, description = "Not Content-Type: application/json", body = ErrorBody),
        (status = 503, description = "The first-run build has not finished", body = ErrorBody),
    ))]
pub async fn add(
    State(state): State<AppState>,
    req: Result<Json<Mark>, JsonRejection>,
) -> Result<(StatusCode, Json<ListedBookmark>), ApiError> {
    let mark = body(req)?;
    let m = mark.clone();
    let label = state
        .with_lexicon(move |lex| {
            Ok(match &m {
                Mark::Page { book, page } => {
                    let found = lex.pages(&BTreeSet::from([(book.clone(), *page)]))?;
                    (!found.is_empty()).then_some(None)
                }
                Mark::Item { id } | Mark::Word { id } => {
                    lex.node(*id)?.filter(|n| Mark::node(n.kind, *id) == m).map(|n| Some(n.label))
                }
            })
        })
        .await?
        .ok_or_else(|| ApiError::NotFound(format!("nothing to bookmark: {}", describe(&mark))))?;
    let b = state.with_user(move |u| Ok(u.add_bookmark(mark, label)?)).await?;
    let mut listed = listed(&state, vec![b]).await?;
    let added = listed.pop().ok_or_else(|| ApiError::Internal("an added bookmark was lost".into()))?;
    Ok((StatusCode::CREATED, Json(added)))
}

/// Deletes the bookmark of a mark; one whose UUID is no longer found can be deleted too.
#[utoipa::path(post, path = "/v1/bookmarks/delete", operation_id = "delete_bookmark", tag = "history",
    request_body = Mark,
    responses(
        (status = 200, description = "Deleted: the bookmark as it was", body = ListedBookmark),
        (status = 400, description = "Not a mark", body = ErrorBody),
        (status = 404, description = "Not bookmarked", body = ErrorBody),
        (status = 415, description = "Not Content-Type: application/json", body = ErrorBody),
        (status = 503, description = "The first-run build has not finished", body = ErrorBody),
    ))]
pub async fn delete(
    State(state): State<AppState>,
    req: Result<Json<Mark>, JsonRejection>,
) -> Result<Json<ListedBookmark>, ApiError> {
    let mark = body(req)?;
    // the lexicon first: while it is being built, nothing is deleted
    state.lexicon()?;
    let m = mark.clone();
    let gone = state.with_user(move |u| Ok(u.delete_bookmark(&m)?)).await?;
    let gone = gone.ok_or_else(|| ApiError::NotFound(format!("not bookmarked: {}", describe(&mark))))?;
    let mut listed = listed(&state, vec![gone]).await?;
    listed.pop().map(Json).ok_or_else(|| ApiError::Internal("a deleted bookmark was lost".into()))
}

fn describe(mark: &Mark) -> String {
    match mark {
        Mark::Item { id } => format!("item {id}"),
        Mark::Word { id } => format!("word {id}"),
        Mark::Page { book, page } => format!("page {page} of {book}"),
    }
}
