//! What the user's data points at: an item or a word by its UUID, a page by its book and page,
//! looked up in the lexicon open now. User data refers to the lexicon through this module only, so a later key
//! migration (a word moved by a correction) has this one place to hook in (not built now).

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::error::Result;
use crate::lexicon::Lexicon;
use crate::lookup::BookRef;

/// Where a page is, as a citation gives it: the book, the printed volume and page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct PagePlace {
    /// the book: its stable name, its title and its author
    pub book: BookRef,
    /// the printed volume
    pub volume: String,
    /// the printed page
    pub page: String,
}

/// What a UUID names: an item (a root, a noun, a particle…) or a word (a derivative's key).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum NodeKind {
    /// an item (`item:<grp>:<display>`)
    Item,
    /// a word (`derivative:<key>`)
    Word,
}

impl NodeKind {
    /// As user.db stores it.
    pub fn as_str(self) -> &'static str {
        match self {
            NodeKind::Item => "item",
            NodeKind::Word => "word",
        }
    }

    /// From user.db's `item` or `word`.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "item" => Some(NodeKind::Item),
            "word" => Some(NodeKind::Word),
            _ => None,
        }
    }
}

/// An item or a word of the lexicon open now: what it is and how it is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    /// an item or a word
    pub kind: NodeKind,
    /// the item's display, or the word's form as its first row writes it
    pub label: String,
}

impl Lexicon {
    /// The item or the word with this UUID; None when the lexicon has neither.
    pub fn node(&self, uuid: Uuid) -> Result<Option<Node>> {
        if let Some((_, _, display)) = self.item_row(uuid)? {
            return Ok(Some(Node { kind: NodeKind::Item, label: display }));
        }
        let mut st = self.conn.prepare_cached(
            "SELECT d.form FROM ids.derivative_ids x JOIN derivatives d ON d.id = x.derivative WHERE x.uuid = ?1
              ORDER BY d.id LIMIT 1",
        )?;
        let form: Option<String> = st.query_row(params![uuid.as_bytes().as_slice()], |r| r.get(0)).optional()?;
        Ok(form.map(|label| Node { kind: NodeKind::Word, label }))
    }

    /// Which of `uuids` an item or a word of the lexicon has.
    pub fn found(&self, uuids: &BTreeSet<Uuid>) -> Result<BTreeSet<Uuid>> {
        Ok(self.kinds(uuids)?.into_keys().collect())
    }

    /// What each of `uuids` the lexicon has names, an item or a word (one query per table).
    pub fn kinds(&self, uuids: &BTreeSet<Uuid>) -> Result<BTreeMap<Uuid, NodeKind>> {
        self.require_ids()?;
        let mut kinds = BTreeMap::new();
        if uuids.is_empty() {
            return Ok(kinds);
        }
        let list = serde_json::to_string(&uuids.iter().map(|u| u.simple().to_string()).collect::<Vec<_>>())?;
        for (table, kind) in [("ids.item_ids", NodeKind::Item), ("ids.derivative_ids", NodeKind::Word)] {
            let mut st = self.conn.prepare_cached(&format!(
                "SELECT DISTINCT uuid FROM {table} WHERE uuid IN (SELECT unhex(value) FROM json_each(?1)) ORDER BY uuid"
            ))?;
            let mut rows = st.query(params![list])?;
            while let Some(r) = rows.next()? {
                let bytes: Vec<u8> = r.get(0)?;
                if let Ok(u) = Uuid::from_slice(&bytes) {
                    kinds.insert(u, kind);
                }
            }
        }
        Ok(kinds)
    }

    /// The places of the `pages` (a book's stable name, Shamela's page id) books.db has, in any of its books (the
    /// library's: the lexicon's 27 and the gharib books): the book as books.db names it, the printed volume and
    /// page; none without books.db. One query.
    pub fn pages(&self, pages: &BTreeSet<(String, i64)>) -> Result<BTreeMap<(String, i64), PagePlace>> {
        if !self.has_books() || pages.is_empty() {
            return Ok(BTreeMap::new());
        }
        let mut st = self.conn.prepare_cached(
            "SELECT b.name, b.title, b.author, p.page_id, p.volume, p.page FROM json_each(?1) j
               JOIN bk.books b ON b.name = j.value ->> 0
               JOIN bk.pages p ON p.book = b.id AND p.page_id = j.value ->> 1
              ORDER BY 1, 4",
        )?;
        let mut rows = st.query(params![serde_json::to_string(pages)?])?;
        let mut found = BTreeMap::new();
        while let Some(r) = rows.next()? {
            let book = BookRef { name: r.get(0)?, title: r.get(1)?, author: r.get(2)? };
            found.insert((book.name.clone(), r.get(3)?), PagePlace { book, volume: r.get(4)?, page: r.get(5)? });
        }
        Ok(found)
    }
}
