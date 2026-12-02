//! The history of lookups and the bookmarks: a word or an item by its UUID, a page by its book and
//! page; the history can be cleared.

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{UserDb, NOW};
use crate::error::{Error, Result};
use crate::nodes::NodeKind;
use crate::text;

/// A lookup in the history: the query as the search cleaned it, the last time it was looked up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct HistoryEntry {
    /// what was looked up, as the search cleaned it; looking it up again is `GET /v1/lookup?q=` with it
    pub query: String,
    /// when, UTC (ISO 8601)
    pub at: String,
}

/// What a bookmark opens: an item or a word by its UUID, or a book's page.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Mark {
    /// an item: `GET /v1/items/{id}`
    Item {
        /// its UUID
        id: Uuid,
    },
    /// a word: `GET /v1/words/{id}`
    Word {
        /// its UUID
        id: Uuid,
    },
    /// a book's page: `GET /v1/books/{book}/pages/{page}`
    Page {
        /// the book's stable name (`lisan`…)
        book: String,
        /// Shamela's page id
        page: i64,
    },
}

impl Mark {
    /// An item's or a word's mark.
    pub fn node(kind: NodeKind, id: Uuid) -> Self {
        match kind {
            NodeKind::Item => Mark::Item { id },
            NodeKind::Word => Mark::Word { id },
        }
    }

    /// As user.db keeps it: the kind, the UUID or the book, the page.
    fn columns(&self) -> (&'static str, String, Option<i64>) {
        match self {
            Mark::Item { id } => ("item", id.to_string(), None),
            Mark::Word { id } => ("word", id.to_string(), None),
            Mark::Page { book, page } => ("page", book.clone(), Some(*page)),
        }
    }
}

/// A bookmark.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Bookmark {
    /// what it opens
    pub mark: Mark,
    /// an item or a word as the lexicon showed it when it was bookmarked (it names the bookmark after a new
    /// lexicon.db no longer has the UUID); none for a page
    pub label: Option<String>,
    /// when it was made, UTC (ISO 8601)
    pub at: String,
}

fn bad(what: &str) -> rusqlite::Error {
    rusqlite::Error::InvalidColumnType(0, what.to_string(), rusqlite::types::Type::Text)
}

fn read_bookmark(r: &rusqlite::Row<'_>) -> rusqlite::Result<Bookmark> {
    let (kind, target): (String, String) = (r.get(0)?, r.get(1)?);
    let uuid = || Uuid::parse_str(&target).map_err(|_| bad("target"));
    let mark = match kind.as_str() {
        "page" => Mark::Page { book: target.clone(), page: r.get(2)? },
        k => Mark::node(NodeKind::parse(k).ok_or_else(|| bad("kind"))?, uuid()?),
    };
    Ok(Bookmark { mark, label: r.get(3)?, at: r.get(4)? })
}

/// Keeps `b` with its time unless its mark is there already: true if kept.
pub(crate) fn insert_bookmark(db: &Connection, b: &Bookmark) -> Result<bool> {
    let (kind, target, page) = b.mark.columns();
    let label = if page.is_some() { None } else { b.label.as_deref() };
    let n = db
        .prepare_cached(
            "INSERT INTO bookmark(kind, target, page, label, at) VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT DO NOTHING",
        )?
        .execute(params![kind, target, page, label, b.at])?;
    Ok(n == 1)
}

/// Keeps `h` with its time unless its query is there already: true if kept.
pub(crate) fn insert_history(db: &Connection, h: &HistoryEntry) -> Result<bool> {
    let n = db
        .prepare_cached("INSERT INTO history(query, at) VALUES (?1, ?2) ON CONFLICT(query) DO NOTHING")?
        .execute(params![h.query, h.at])?;
    Ok(n == 1)
}

/// The query as the history keeps it: cleaned as the search cleans it, not empty.
pub(crate) fn history_query(q: &str) -> Result<String> {
    let q = text::query(q);
    if q.is_empty() {
        Err(Error::Invalid("nothing to look up".into()))
    } else {
        Ok(q)
    }
}

impl UserDb {
    /// Records a lookup: the query cleaned as the search cleans it, now; looked up before, it moves
    /// to the top.
    pub fn add_history(&self, query: &str) -> Result<HistoryEntry> {
        let query = history_query(query)?;
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM history WHERE query = ?1", params![query])?;
        let at: String = tx.query_row(
            &format!("INSERT INTO history(query, at) VALUES (?1, {NOW}) RETURNING at"),
            params![query],
            |r| r.get(0),
        )?;
        tx.commit()?;
        Ok(HistoryEntry { query, at })
    }

    /// The history, the latest first.
    pub fn history(&self) -> Result<Vec<HistoryEntry>> {
        let mut st = self.conn.prepare_cached("SELECT query, at FROM history ORDER BY at DESC, id DESC")?;
        let rows = st.query_map([], |r| Ok(HistoryEntry { query: r.get(0)?, at: r.get(1)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Empties the history; bookmarks, translations and settings stay. Returns how many it held.
    pub fn clear_history(&self) -> Result<usize> {
        Ok(self.conn.execute("DELETE FROM history", [])?)
    }

    /// Bookmarks `mark`, now, with the item's or the word's `label`; bookmarked already is [`Error::Duplicate`].
    pub fn add_bookmark(&self, mark: Mark, label: Option<String>) -> Result<Bookmark> {
        let at: String = self.conn.query_row(&format!("SELECT {NOW}"), [], |r| r.get(0))?;
        let label = if matches!(mark, Mark::Page { .. }) { None } else { label };
        let b = Bookmark { mark, label, at };
        if insert_bookmark(&self.conn, &b)? {
            Ok(b)
        } else {
            Err(Error::Duplicate("bookmarked already".into()))
        }
    }

    /// Deletes the bookmark of `mark`: the one deleted, None when there was none.
    pub fn delete_bookmark(&self, mark: &Mark) -> Result<Option<Bookmark>> {
        let (kind, target, page) = mark.columns();
        let mut st = self.conn.prepare_cached(
            "DELETE FROM bookmark WHERE kind = ?1 AND target = ?2 AND coalesce(page, -1) = coalesce(?3, -1)
             RETURNING kind, target, page, label, at",
        )?;
        Ok(st.query_row(params![kind, target, page], read_bookmark).optional()?)
    }

    /// The bookmarks, the latest first.
    pub fn bookmarks(&self) -> Result<Vec<Bookmark>> {
        let mut st =
            self.conn.prepare_cached("SELECT kind, target, page, label, at FROM bookmark ORDER BY at DESC, id DESC")?;
        let rows = st.query_map([], read_bookmark)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}
