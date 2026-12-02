//! lexicon.db and books.db, opened read-only and immutable; the app never writes them.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;
use std::path::Path;

use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde::Serialize;

use uuid::Uuid;

use crate::firstrun::DbHash;
use crate::keys;
use crate::lookup::{BookRef, Quote};
use crate::roots::{DbRoots, RootFinder};

/// the schema this app reads (`PRAGMA user_version` of lexicon.db)
pub const USER_VERSION: i64 = 1;
/// lexicon.db's and books.db's `PRAGMA application_id`
pub const APPLICATION_ID: i64 = 1_397_310_028;
/// STRICT 3.37, trigram 3.34, VACUUM INTO 3.27, FTS5 contentless-delete 3.43
pub const MIN_SQLITE: i32 = 3_043_000;

pub use crate::error::{Error, Result};

/// A book of the lexicon (lexicon.db `books`).
#[derive(Debug, Clone, Serialize)]
pub struct Book {
    /// the book id (lexicon.db `books.id`)
    pub id: i64,
    /// the short name
    pub name: String,
    /// the title
    pub title: String,
    /// the author
    pub author: String,
    /// the author's year of death (hijri)
    pub death: Option<i64>,
    /// main, gharib or words
    pub kind: String,
}

/// An item named by its UUID: what it is and how it is shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ItemRef {
    /// its UUID
    pub id: Uuid,
    /// root, noun, particle, unused; None for a held item
    pub grp: Option<String>,
    /// the item as shown
    pub display: String,
}

/// lexicon.db (and books.db, attached as `bk`, when present), read-only, with the small tables held in memory.
pub struct Lexicon {
    pub(crate) conn: Connection,
    /// whether the UUID index (ids.db, the first-run build's) is attached as `ids`
    has_ids: bool,
    /// whether books.db is attached as `bk`
    has_books: bool,
    pub(crate) books: BTreeMap<i64, Book>,
    /// each book's span of FTS rowids (`pages.rowid_`), its pages in its order ([`Lexicon::load_page_spans`])
    pub(crate) page_spans: BTreeMap<i64, RangeInclusive<i64>>,
    pub(crate) finder: Box<dyn RootFinder + Send>,
    /// all `cites` of a meaning (3,501 rows; `cites.meaning` has no index), by meaning, with their printed page
    pub(crate) cites: BTreeMap<i64, Vec<Quote>>,
    /// the dbs it was built from, as the data folder's built.json names them (none when opened without one)
    dbs: Vec<DbHash>,
}

fn open_ro(path: &Path) -> Result<Connection> {
    let uri = format!("file:{}?mode=ro&immutable=1", path.display());
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    Ok(Connection::open_with_flags(uri, flags)?)
}

impl Lexicon {
    /// Opens `<dir>/lexicon.db` and, when present, `<dir>/books.db` and the UUID index `<dir>/ids.db`.
    pub fn open_dir(dir: &Path) -> Result<Self> {
        let books = dir.join("books.db");
        let mut lex = Self::open(&dir.join("lexicon.db"), books.exists().then_some(books.as_path()))?;
        lex.dbs = crate::firstrun::built_dbs(dir)?;
        let ids = dir.join(crate::firstrun::IDS_DB);
        if ids.exists() {
            lex.attach_ids(&ids)?;
        }
        Ok(lex)
    }

    /// The dbs it was built from, with their sha256s (the trail names them).
    pub fn dbs(&self) -> &[DbHash] {
        &self.dbs
    }

    /// Attaches the UUID index (an `ids.db` the first-run build made, [`crate::firstrun::build_ids`]), read-only.
    pub fn attach_ids(&mut self, ids: &Path) -> Result<()> {
        self.conn.execute("ATTACH ?1 AS ids", params![format!("file:{}?mode=ro&immutable=1", ids.display())])?;
        self.has_ids = true;
        Ok(())
    }

    /// The item with this UUID, from the UUID index; None when no item has it.
    pub fn item_by_uuid(&self, uuid: Uuid) -> Result<Option<ItemRef>> {
        Ok(self.item_row(uuid)?.map(|(_, grp, display)| ItemRef {
            id: keys::item_uuid(grp.as_deref(), &display),
            grp,
            display,
        }))
    }

    /// The row id, `grp` and `display` of the item with this UUID (the first by id when several share it).
    pub(crate) fn item_row(&self, uuid: Uuid) -> Result<Option<(i64, Option<String>, String)>> {
        self.require_ids()?;
        let mut st = self.conn.prepare_cached(
            "SELECT i.id, i.grp, i.display FROM ids.item_ids x JOIN items i ON i.id = x.item WHERE x.uuid = ?1
              ORDER BY i.id LIMIT 1",
        )?;
        Ok(st.query_row(params![uuid.as_bytes().as_slice()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?)
    }

    /// The UUID index (ids.db) is attached, else a schema error: the first-run build has not run.
    pub(crate) fn require_ids(&self) -> Result<()> {
        if self.has_ids {
            Ok(())
        } else {
            Err(Error::Schema("no UUID index (ids.db): the first-run build has not run".into()))
        }
    }

    /// Opens lexicon.db and books.db read-only, checking the schema stamps and the SQLite version.
    pub fn open(lexicon: &Path, books_db: Option<&Path>) -> Result<Self> {
        if rusqlite::version_number() < MIN_SQLITE {
            return Err(Error::Schema(format!("SQLite {} is older than 3.43", rusqlite::version())));
        }
        let conn = open_ro(lexicon)?;
        let uv: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        let app: i64 = conn.query_row("PRAGMA application_id", [], |r| r.get(0))?;
        if uv != USER_VERSION || app != APPLICATION_ID {
            return Err(Error::Schema(format!("lexicon.db user_version {uv}, application_id {app}")));
        }
        if let Some(b) = books_db {
            conn.execute("ATTACH ?1 AS bk", params![format!("file:{}?mode=ro&immutable=1", b.display())])?;
        }
        let mut books = BTreeMap::new();
        {
            let mut st = conn.prepare("SELECT id, name, title, author, death, kind FROM books ORDER BY id")?;
            let rows = st.query_map([], |r| {
                Ok(Book {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    title: r.get(2)?,
                    author: r.get(3)?,
                    death: r.get(4)?,
                    kind: r.get(5)?,
                })
            })?;
            for b in rows {
                let b = b?;
                books.insert(b.id, b);
            }
        }
        let mut lex = Lexicon {
            conn,
            has_ids: false,
            has_books: books_db.is_some(),
            books,
            page_spans: BTreeMap::new(),
            finder: Box::new(DbRoots),
            cites: BTreeMap::new(),
            dbs: Vec::new(),
        };
        if lex.has_books {
            lex.cites = lex.load_cites()?;
            lex.page_spans = lex.load_page_spans()?;
        }
        Ok(lex)
    }

    /// Each book's span of FTS rowids (`pages.rowid_`), from its first page's to its last's (one scan at open):
    /// stage two counts and pages a book's hits by its span, without reading its pages (`pages` is WITHOUT ROWID, and
    /// its `rowid_` index does not cover `book`). So that the counts and the order stay exact, each book's rowids rise
    /// with its order (`pages.ord`) and no two books' spans overlap; a books.db where they do not is a schema error.
    fn load_page_spans(&self) -> Result<BTreeMap<i64, RangeInclusive<i64>>> {
        let mut st = self.conn.prepare("SELECT book, ord, rowid_ FROM bk.pages ORDER BY book, page_id")?;
        let mut pages = st
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        pages.sort_unstable();
        let bad = |what: String| Error::Schema(format!("books.db: {what}, by rowid_"));
        let mut spans = BTreeMap::new();
        for book in pages.chunk_by(|a, b| a.0 == b.0) {
            let (Some(&(id, _, first)), Some(&(_, _, last))) = (book.first(), book.last()) else { continue };
            if book.windows(2).any(|w| matches!(w, [a, b] if b.2 <= a.2)) {
                return Err(bad(format!("book {id}'s pages are not in its order")));
            }
            spans.insert(id, first..=last);
        }
        let mut sorted: Vec<(&i64, &RangeInclusive<i64>)> = spans.iter().collect();
        sorted.sort_unstable_by_key(|(_, r)| *r.start());
        if let Some([(a, _), (b, _)]) =
            sorted.windows(2).find(|w| matches!(w, [(_, x), (_, y)] if y.start() <= x.end()))
        {
            return Err(bad(format!("books {a} and {b} overlap")));
        }
        Ok(spans)
    }

    /// Every cite of a meaning, with its printed volume and page (one query at open).
    fn load_cites(&self) -> Result<BTreeMap<i64, Vec<Quote>>> {
        let mut st = self.conn.prepare(
            "SELECT c.meaning, c.book, c.page, c.end_page, c.quote, c.start_b, c.end_b, c.misprint, c.correct,
                    p.volume, p.page
               FROM cites c LEFT JOIN bk.pages p ON p.book = c.book AND p.page_id = c.page
              WHERE c.meaning IS NOT NULL ORDER BY c.meaning, c.id",
        )?;
        let mut out: BTreeMap<i64, Vec<Quote>> = BTreeMap::new();
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let quote = Quote {
                book: self.book_ref(r.get(1)?)?,
                page_id: r.get(2)?,
                end_page: r.get(3)?,
                text: r.get(4)?,
                start_b: r.get(5)?,
                end_b: r.get(6)?,
                misprint: r.get::<_, i64>(7)? == 1,
                correct: r.get(8)?,
                volume: r.get(9)?,
                page: r.get(10)?,
            };
            out.entry(r.get(0)?).or_default().push(quote);
        }
        Ok(out)
    }

    /// A book as a reference names it: its stable name, title and author (never its row id).
    pub(crate) fn book_ref(&self, id: i64) -> Result<BookRef> {
        let b = self.books.get(&id).ok_or_else(|| Error::Schema(format!("no book {id}")))?;
        Ok(BookRef { name: b.name.clone(), title: b.title.clone(), author: b.author.clone() })
    }

    /// The analyzer plugs in here (roots.rs `Chain`).
    pub fn set_finder(&mut self, finder: Box<dyn RootFinder + Send>) {
        self.finder = finder;
    }

    /// Whether books.db is there.
    pub fn has_books(&self) -> bool {
        self.has_books
    }

    /// The books, by id.
    pub fn books(&self) -> Vec<Book> {
        self.books.values().cloned().collect()
    }
}
