//! Translations: `GET /v1/translations` reads them, of a node or all, `POST
//! /v1/translations` adds one, `POST /v1/translations/delete` deletes one; in user.db, by the node's UUID.

use std::collections::BTreeSet;

use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::Json;
use serde::{Deserialize, Serialize};
use sibawayh_db::{NodeKind, Translation};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::error::{ApiError, ErrorBody};
use crate::routes::{body, items::parse};
use crate::state::AppState;

/// A translation, and whether the lexicon open now has its node.
#[derive(Debug, Serialize, ToSchema)]
pub struct Listed {
    /// the item's or the word's UUID
    pub target: Uuid,
    /// an item or a word
    pub kind: NodeKind,
    /// the node as the lexicon showed it when the translation was added
    pub label: String,
    /// the language code, lower case
    pub lang: String,
    /// the translation
    pub text: String,
    /// whether the lexicon has the UUID; false after a new lexicon.db lost it: the translation is kept and listed,
    /// never deleted
    pub found: bool,
}

impl Listed {
    fn new(t: Translation, found: &BTreeSet<Uuid>) -> Self {
        Listed {
            found: found.contains(&t.target),
            target: t.target,
            kind: t.kind,
            label: t.label,
            lang: t.lang,
            text: t.text,
        }
    }
}

/// Which translations.
#[derive(Debug, Deserialize, IntoParams)]
pub struct TranslationsParams {
    /// the item's or the word's UUID; all nodes when left out
    pub target: Option<String>,
    /// a language code; all languages when left out
    pub lang: Option<String>,
}

/// A translation of a node in a language.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TranslationText {
    /// the item's or the word's UUID
    pub target: Uuid,
    /// a language code (`en`, `pt-br`), any case
    pub lang: String,
    /// the translation; its spaces are trimmed and made single
    pub text: String,
}

/// Which of `ids` the lexicon has.
pub(crate) async fn found(state: &AppState, ids: BTreeSet<Uuid>) -> Result<BTreeSet<Uuid>, ApiError> {
    state.with_lexicon(move |lex| Ok(lex.found(&ids)?)).await
}

/// The translations of a node, or of all nodes (the user's list, with those whose UUID is no longer found), in a
/// language or all: by node, then language, in the order added.
#[utoipa::path(get, path = "/v1/translations", operation_id = "get_translations", tag = "translations",
    params(TranslationsParams),
    responses(
        (status = 200, description = "The translations", body = Vec<Listed>),
        (status = 400, description = "Not a UUID, or not a language code", body = ErrorBody),
        (status = 503, description = "The first-run build has not finished", body = ErrorBody),
    ))]
pub async fn list(
    State(state): State<AppState>,
    query: Result<Query<TranslationsParams>, QueryRejection>,
) -> Result<Json<Vec<Listed>>, ApiError> {
    let Query(p) = query.map_err(|e| ApiError::BadRequest(e.body_text()))?;
    let target = p.target.as_deref().map(parse).transpose()?;
    let ts = state.with_user(move |u| Ok(u.translations(target, p.lang.as_deref())?)).await?;
    let found = found(&state, ts.iter().map(|t| t.target).collect()).await?;
    Ok(Json(ts.into_iter().map(|t| Listed::new(t, &found)).collect()))
}

/// Adds a translation to an item or a word of the lexicon, saved to user.db. The same text in the
/// same language on the same node, as translations are compared, is refused; another text is a variant.
#[utoipa::path(post, path = "/v1/translations", operation_id = "add_translation", tag = "translations",
    request_body = TranslationText,
    responses(
        (status = 201, description = "Added, as kept", body = Listed),
        (status = 400, description = "Not a translation: empty, not a language code", body = ErrorBody),
        (status = 404, description = "No item or word has this UUID", body = ErrorBody),
        (status = 409, description = "The node has this translation in this language already", body = ErrorBody),
        (status = 415, description = "Not Content-Type: application/json", body = ErrorBody),
        (status = 503, description = "The first-run build has not finished", body = ErrorBody),
    ))]
pub async fn add(
    State(state): State<AppState>,
    req: Result<Json<TranslationText>, JsonRejection>,
) -> Result<(StatusCode, Json<Listed>), ApiError> {
    let TranslationText { target, lang, text } = body(req)?;
    let node = state.with_lexicon(move |lex| Ok(lex.node(target)?)).await?;
    let node = node.ok_or_else(|| ApiError::NotFound(format!("no item or word {target}")))?;
    let t = Translation { target, kind: node.kind, label: node.label, lang, text };
    let added = state.with_user(move |u| Ok(u.add_translation(t)?)).await?;
    Ok((StatusCode::CREATED, Json(Listed::new(added, &BTreeSet::from([target])))))
}

/// Deletes a node's translation in a language, its text compared as when adding; a translation whose UUID
/// is no longer found can be deleted too.
#[utoipa::path(post, path = "/v1/translations/delete", operation_id = "delete_translation", tag = "translations",
    request_body = TranslationText,
    responses(
        (status = 200, description = "Deleted: the translation as it was", body = Listed),
        (status = 400, description = "Not a language code", body = ErrorBody),
        (status = 404, description = "The node has no such translation", body = ErrorBody),
        (status = 415, description = "Not Content-Type: application/json", body = ErrorBody),
        (status = 503, description = "The first-run build has not finished", body = ErrorBody),
    ))]
pub async fn delete(
    State(state): State<AppState>,
    req: Result<Json<TranslationText>, JsonRejection>,
) -> Result<Json<Listed>, ApiError> {
    let TranslationText { target, lang, text } = body(req)?;
    let found = found(&state, BTreeSet::from([target])).await?;
    let gone = state.with_user(move |u| Ok(u.delete_translation(target, &lang, &text)?)).await?;
    let gone = gone.ok_or_else(|| ApiError::NotFound(format!("{target} has no such translation")))?;
    Ok(Json(Listed::new(gone, &found)))
}

/// The nodes shown, to know which are translated in the preferred translation language.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Shown {
    /// the items' and the words' UUIDs, in any order; one with a translation in that language is listed, whether
    /// the lexicon has it or not
    pub ids: Vec<Uuid>,
}

/// Which of the nodes shown are translated in the preferred translation language.
#[derive(Debug, Serialize, ToSchema)]
pub struct Translated {
    /// the preferred translation language (`interface.translation_language` in the settings); empty when none is set
    pub lang: String,
    /// the UUIDs of `ids` with at least one translation in it, in order; none when no language is set
    pub translated: Vec<Uuid>,
}

/// Which of the nodes the tree shows have a translation in the preferred translation language, for the tree to
/// mark them: one call for the whole tree, read from user.db only, so the lexicon's responses
/// stay the same for every user (the trail replays them byte for byte). A read, sent as a POST for its
/// list of UUIDs.
#[utoipa::path(post, path = "/v1/translations/translated", operation_id = "translated_nodes", tag = "translations",
    request_body = Shown,
    responses(
        (status = 200, description = "The nodes translated in the preferred language", body = Translated),
        (status = 400, description = "Not a list of UUIDs", body = ErrorBody),
        (status = 415, description = "Not Content-Type: application/json", body = ErrorBody),
    ))]
pub async fn translated(
    State(state): State<AppState>,
    req: Result<Json<Shown>, JsonRejection>,
) -> Result<Json<Translated>, ApiError> {
    let ids: BTreeSet<Uuid> = body(req)?.ids.into_iter().collect();
    let (lang, found) = state.with_user(move |u| Ok(u.translated(&ids)?)).await?;
    Ok(Json(Translated { lang, translated: found.into_iter().collect() }))
}
