//! The analyzer seam: a word → the items (roots, nouns, particles) it belongs to.
//!
//! Today only `DbRoots` exists: it finds the forms the books write (`word_roots`, `derivatives`) and the item names
//! (`items.search`) and the weak variants (`variants.search`). The analyzer crate (later) implements `RootFinder` for the words the db does not write, and the app
//! chains it after `DbRoots` (`Chain`): the db's answer first, the analyzer's only when the db has none.

use rusqlite::{params, Connection};
use serde::Serialize;
use utoipa::ToSchema;

use crate::text::{fold, has_harakat, joined_letters, query};

/// The misprint rule of the search: an SQL expression, 1 when the derivative row `d` is one the db
/// flags as a misprint whose printed letters (`folded`) another item's row writes as no misprint, so that no search
/// finds it by them; else 0. Such a row stays in its root's fan; a misprint no other item writes is still found.
macro_rules! misprint_of_another_word {
    () => {
        "(CASE WHEN d.misprint = 1 THEN EXISTS (SELECT 1 FROM derivatives o
           WHERE o.folded = d.folded AND o.item <> d.item AND o.misprint = 0) ELSE 0 END)"
    };
}
pub(crate) use misprint_of_another_word;

/// How a candidate was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Via {
    /// the exact written form, marks and all, in `word_roots`
    WordRoots,
    /// the folded form among an item's `derivatives`
    Derivative,
    /// the item's own name (`items.search`)
    ItemName,
    /// one of the item's weak variants (`variants.search`): ءبو finds أبو
    Variant,
    /// an analyzer's guess, not written in the books (not built yet)
    Analyzer,
    /// not a lookup: opened by its UUID (`GET /v1/items/{id}`), so no form matched
    Id,
}

#[derive(Debug, Clone, Serialize)]
/// An item a word may belong to.
pub struct Candidate {
    /// the item's row
    pub item: i64,
    /// how it was found
    pub via: Via,
    /// a word the scholars list under two roots
    pub exception: bool,
    /// the forms of the item that matched, as written
    pub forms: Vec<String>,
    /// for an analyzer: its confidence; the db's own answers are 1.0
    pub score: f64,
}

/// A word → the items it belongs to.
pub trait RootFinder {
    /// The candidates for `word`, the best first.
    fn find(&self, conn: &Connection, word: &str) -> rusqlite::Result<Vec<Candidate>>;
}

/// The db only: the forms the books write, never a guess.
pub struct DbRoots;

impl RootFinder for DbRoots {
    fn find(&self, conn: &Connection, word: &str) -> rusqlite::Result<Vec<Candidate>> {
        let word = query(word);
        let folded = fold(&word);
        let mut out: Vec<Candidate> = Vec::new();
        if folded.is_empty() {
            return Ok(out);
        }
        let mut push = |item: i64, via: Via, exception: bool, form: Option<String>| {
            if let Some(c) = out.iter_mut().find(|c| c.item == item) {
                c.exception |= exception;
                if let Some(f) = form {
                    if !c.forms.contains(&f) {
                        c.forms.push(f);
                    }
                }
            } else {
                out.push(Candidate { item, via, exception, forms: form.into_iter().collect(), score: 1.0 });
            }
        };
        // with harakat, the exact written form ranks first; not where each of the item's
        // rows so written is a misprint of another item's word
        if has_harakat(&word) {
            let mut st = conn.prepare_cached(concat!(
                "SELECT w.item, w.exception FROM word_roots w WHERE w.form = ?1
                    AND (SELECT min(",
                misprint_of_another_word!(),
                ") FROM derivatives d WHERE d.item = w.item AND d.form = w.form) IS NOT 1
                  ORDER BY w.exception, w.item"
            ))?;
            let rows = st.query_map(params![word], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)? == 1)))?;
            for row in rows {
                let (item, exc) = row?;
                push(item, Via::WordRoots, exc, Some(word.clone()));
            }
        }
        // the folded form, and single letters typed with spaces joined too: ك ت ب as كتب
        let joined = joined_letters(&folded);
        let searched: Vec<&str> = std::iter::once(folded.as_str()).chain(joined.as_deref()).collect();
        // the folded form among the derivatives, but a misprint of another item's word: the items
        // writing it most often first
        let mut st = conn.prepare_cached(concat!(
            "SELECT d.item, d.form, d.exception, count(*) OVER (PARTITION BY d.item) n FROM derivatives d
              WHERE d.folded = ?1 AND NOT ",
            misprint_of_another_word!(),
            " ORDER BY n DESC, d.item, d.id"
        ))?;
        for f in &searched {
            let rows = st.query_map(params![f], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)? == 1))
            })?;
            for row in rows {
                let (item, form, exc) = row?;
                push(item, Via::Derivative, exc, Some(form));
            }
        }
        // the item's own name (a root typed as its letters)
        let mut st = conn.prepare_cached("SELECT id FROM items WHERE search = ?1 ORDER BY grp IS NULL, grp, id")?;
        for f in &searched {
            for row in st.query_map(params![f], |r| r.get::<_, i64>(0))? {
                push(row?, Via::ItemName, false, None);
            }
        }
        // an unused root is named by its letters spaced (ج ف ق): typed together or spaced, it is found
        let mut st = conn.prepare_cached(
            "SELECT id FROM items WHERE grp = 'unused' AND replace(search, ' ', '') = replace(?1, ' ', '') ORDER BY id",
        )?;
        for row in st.query_map(params![folded], |r| r.get::<_, i64>(0))? {
            push(row?, Via::ItemName, false, None);
        }
        // a weak variant leads to its item, shown under its main spelling
        let mut st = conn.prepare_cached("SELECT item FROM variants WHERE search = ?1 ORDER BY item")?;
        for f in &searched {
            for row in st.query_map(params![f], |r| r.get::<_, i64>(0))? {
                push(row?, Via::Variant, false, None);
            }
        }
        Ok(out)
    }
}

/// The db first; the next finder only when the db has nothing (the analyzer's place).
pub struct Chain<A: RootFinder, B: RootFinder>(pub A, pub B);

impl<A: RootFinder, B: RootFinder> RootFinder for Chain<A, B> {
    fn find(&self, conn: &Connection, word: &str) -> rusqlite::Result<Vec<Candidate>> {
        let first = self.0.find(conn, word)?;
        if !first.is_empty() {
            return Ok(first);
        }
        self.1.find(conn, word)
    }
}
