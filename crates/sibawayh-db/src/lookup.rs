//! The normal search: stage one, the lexicon; only when it has nothing, stage two,
//! the books' pages. What it answers is the `/v1/lookup` response: ids are UUIDs and books their stable
//! names, never a row id; every list comes in a fixed order.
//!
//! An item is shown so: a root with its own meaning (Ibn Fāris's Maqāyīs leading), its
//! counts and its weak variants; a noun or a particle with its meanings as one tree and no words; an unused root with
//! its entry and nothing else; a held item (`items.held`, none in the current db) with its reason and its entry. A root's words are its
//! derivative rows exactly as the db holds them: each its own word with the meanings the db attaches to it
//! (`meanings.derivative`), in `derivatives.id` order; nothing is grouped and nothing moves between rows.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use rusqlite::params;
use serde::Serialize;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::error::{Error, Result};
use crate::keys;
use crate::lexicon::Lexicon;
use crate::roots::{misprint_of_another_word, Candidate, Via};
use crate::text::{self, has_harakat};
use crate::word::Link;

/// The book whose root meaning leads a root: Ibn Fāris's معجم مقاييس اللغة.
pub const MAQAYIS: &str = "maqayis";
/// The fewest letters stage two searches (the trigram index).
pub const MIN_LETTERS: usize = 3;

/// Which stage answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// the lexicon has the word: `items`
    Lexicon,
    /// the lexicon has nothing; the books' pages use it: `books`
    Books,
    /// neither has it
    NotFound,
    /// the lexicon has nothing and the query has fewer than 3 letters, too short for the books' search
    TooShort,
}

/// What an item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// a root
    Root,
    /// a noun: its meanings, its own and its derivatives', as one tree, no words
    Noun,
    /// a particle
    Particle,
    /// a root the books say is unused
    Unused,
    /// an item the lexicon's review holds back
    Held,
}

impl Kind {
    /// The kind of an item of this `items.grp` (none for a held item).
    pub fn of(grp: Option<&str>) -> Result<Self> {
        Ok(match grp {
            Some("root") => Kind::Root,
            Some("noun") => Kind::Noun,
            Some("particle") => Kind::Particle,
            Some("unused") => Kind::Unused,
            None => Kind::Held,
            Some(other) => return Err(Error::Schema(format!("an item of an unknown group: {other}"))),
        })
    }
}

/// A book, named by its stable name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct BookRef {
    /// its short name (`maqayis`, `lisan`…), stable across releases
    pub name: String,
    /// its title
    pub title: String,
    /// its author
    pub author: String,
}

/// A verbatim quote on a book's page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Quote {
    /// the book
    pub book: BookRef,
    /// Shamela's page id where it starts (opens the page)
    pub page_id: i64,
    /// the page id where it ends
    pub end_page: i64,
    /// the printed volume, from books.db
    pub volume: Option<String>,
    /// the printed page, from books.db
    pub page: Option<String>,
    /// the quote, verbatim
    pub text: String,
    /// its first UTF-8 byte in the page's text (the highlight)
    pub start_b: i64,
    /// its end byte
    pub end_b: i64,
    /// the book misprints it
    pub misprint: bool,
    /// the correct reading of a misprint
    pub correct: Option<String>,
}

/// One book's recording of a meaning: the quote, and the further quotes of it (`cites`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Reference {
    /// where the meaning is written
    pub quote: Quote,
    /// further quotes of the same meaning, in the book's order
    pub cites: Vec<Quote>,
}

/// A distinct meaning, as thick as its weight, with every reference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Branch {
    /// its text, byte for byte: every reference of the branch has exactly this text
    pub head: String,
    /// distinct authors over its references
    pub weight: usize,
    /// every reference, none dropped; the first is the one to show
    pub references: Vec<Reference>,
}

/// An item's counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
pub struct Counts {
    /// its words: its derivative rows, each one word; 0 for an item with no words branch
    pub words: usize,
    /// its distinct meanings: the branches of each word (within its own row's meanings), and the root's own;
    /// for a noun, a particle or a held item, the branches of all its meanings as one tree
    pub meanings: usize,
    /// the distinct books with an entry for it (`entries`; `items.sources` may differ, as for كتب: 21 against 20)
    pub books: i64,
}

/// A weak variant: the same root written with another weak letter or hamza.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Variant {
    /// the other spelling
    pub spelling: String,
    /// the books that write it so, by name (`variants.books`)
    pub books: Vec<String>,
    /// the same books, in `books`' order, each with its title and author: one with no entry below is named all the same
    pub sources: Vec<BookRef>,
    /// where those books write it so: the item's own entries in one of `books` whose heading is exactly one of the
    /// variant's (`variants.headings`), one per book, heading and first page, in the order of `Item.entries` (by book,
    /// then page); fewer books than `books`, or none, where the db has no such entry of the item (ألي's إلا)
    pub entries: Vec<Entry>,
}

/// A proof that the scholars list a matched form under two items or more (`word_roots.exception`):
/// one of the items it is listed under, and where a book places it there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Exception {
    /// the form, as written
    pub form: String,
    /// the item this proof places it under, as shown (`items.display`): this item or another; a root, or a noun or a
    /// particle
    pub root: String,
    /// that item's UUID, the `id` it carries in a lookup: it tells apart two items shown alike (متى, the
    /// root and the particle) and opens the other one (`GET /v1/items/{id}`)
    pub root_id: Uuid,
    /// the book that places it there: one of the lexicon's books, or one of books.db's gharib books, which the proof
    /// names by its Shamela id (`shamela:<id>`: 12 proofs in the db, with no quote)
    pub book: BookRef,
    /// Shamela's page id
    pub page_id: i64,
    /// the printed volume
    pub volume: Option<String>,
    /// the printed page
    pub page: Option<String>,
    /// the quote; none where the proof records none (the 12 in a gharib book)
    pub quote: Option<String>,
    /// where the quote ends: `page_id` when its place on the page is found (`start_b`), else none
    pub end_page: Option<i64>,
    /// the place on the page (the highlight, as a `Quote`'s): the first UTF-8 byte, in the page's text, of the first
    /// occurrence of the quote as written, byte for byte, or of the form where the proof records no quote; none where
    /// the page does not have it (the db stores no place for a proof: 59 of the 24,108 are not on their page, and the
    /// first of several occurrences is taken)
    pub start_b: Option<i64>,
    /// its end byte, after the harakat that follow it on the page (a quote written bare, «رَاح», ends where the page's
    /// «رَاحَ» does); none with `start_b`
    pub end_b: Option<i64>,
}

/// An item's entry in a book: where the book treats it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Entry {
    /// the book
    pub book: BookRef,
    /// the entry's heading, as printed
    pub heading: String,
    /// Shamela's page id of its first page
    pub page_id: i64,
    /// the page id of its last page
    pub last_page: i64,
    /// the printed volume of its first page
    pub volume: Option<String>,
    /// the printed first page
    pub page: Option<String>,
}

/// A word of the item whose form matched the query: one derivative row, with its own meanings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct MatchedWord {
    /// its UUID (v5 of `derivative:<derivatives.key>`); two rows sharing a key share it
    pub id: Uuid,
    /// its index among the rows sharing its UUID, in `derivatives.id` order: the same `row` as the word's in
    /// `GET /v1/items/{id}/words` and in `GET /v1/words/{id}`'s `rows`, so the row is found by (`id`, `row`), never by
    /// its form (under نور, two rows share a UUID and the form النُّور)
    pub row: usize,
    /// its form as written (`derivatives.form`), byte for byte
    pub form: String,
    /// whether its form has harakat (a tatweel is none: `text::has_harakat`)
    pub vowelled: bool,
    /// the db flags its form as a misprint (`derivatives.misprint`)
    pub misprint: bool,
    /// the db's correction of a misprint (`derivatives.correct`), shown beside the form as written; none when the db
    /// records none
    pub correct: Option<String>,
    /// the meanings the db attaches to this row, the heaviest first
    pub meanings: Vec<Branch>,
}

/// A word in a root's list of words: one derivative row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Word {
    /// its UUID (v5 of `derivative:<derivatives.key>`); two rows sharing a key share it
    pub id: Uuid,
    /// its index among the rows sharing its UUID, in `derivatives.id` order: its place in `GET /v1/words/{id}`'s
    /// `rows`, whose `row` is the same (0 for a word of one row)
    pub row: usize,
    /// its form as written (`derivatives.form`), byte for byte
    pub form: String,
    /// its count of distinct meanings within its own row; 0: greyed
    pub meanings: usize,
    /// its count of synonyms and relations within its own row, as `GET /v1/words/{id}` shows them for
    /// this row
    pub links: usize,
    /// its count of attestations, the places where the db finds this row (`attestations`), as `GET
    /// /v1/words/{id}` lists them for this row (a book, page and written form once), not of pages: two forms can fall
    /// on one page; a word with no meaning opens to them
    pub attestations: usize,
    /// the db flags its form as a misprint (`derivatives.misprint`)
    pub misprint: bool,
    /// the db's correction of a misprint (`derivatives.correct`), shown beside the form as written; none when the db
    /// records none
    pub correct: Option<String>,
}

/// An item's words, in the db's order (`derivatives.id`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Words {
    /// the item's UUID
    pub item: Uuid,
    /// its words; empty for an item with no words branch (a noun, a particle, an unused or held item)
    pub words: Vec<Word>,
}

/// An item found by the lookup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Item {
    /// its UUID (v5 of `item:<grp>:<display>`)
    pub id: Uuid,
    /// what it is
    pub kind: Kind,
    /// the item as shown
    pub display: String,
    /// how the lookup found it
    pub via: Via,
    /// the query is the item's name typed bare (no harakat, the tatweel cleaned off; its letters, `text::spelled_as`:
    /// كتب, ك ت ب, كـتب, نور, إذا): the item is shown at its centre and no word opens. False for a
    /// query with harakat, even the item's own letters (نُورٌ: a word), and for an item opened by its UUID. `via` does not say it: bare كتب finds كتب
    /// through its rows written so (`derivative`)
    pub named: bool,
    /// the item's forms that matched the query, as written
    pub forms: Vec<String>,
    /// whether it has a words branch (a root does; a noun, a particle, an unused or held item does not)
    pub has_words: bool,
    /// its counts
    pub counts: Counts,
    /// a root's own meaning, recorded on the root itself: Maqāyīs leading; empty when none is recorded, and
    /// nothing taken from the page in its place
    pub root_meanings: Vec<Branch>,
    /// a noun's, a particle's or a held item's meanings as one tree; empty for a root (its words hold them)
    pub meanings: Vec<Branch>,
    /// its synonyms and relations: a root's own (`links.from_item`; its words hold
    /// theirs, `GET /v1/words/{id}`); a noun's, a particle's or a held item's, its own and its rows', as one list
    pub links: Vec<Link>,
    /// a root's, a noun's or a particle's derivative rows whose form is one of the matched forms (an unused or held
    /// item has none), each with its own meanings as branches (a noun's or a particle's are branches of its
    /// `meanings` too), in the order the search opens them, the first the one that opens:
    /// with harakat in the query, the rows written exactly as typed first; then the fan's order, the most distinct
    /// meanings first, equal counts in `derivatives.id` order
    pub matched_words: Vec<MatchedWord>,
    /// its weak variants, by spelling
    pub variants: Vec<Variant>,
    /// a matched form is listed under two roots (`word_roots.exception`)
    pub exception: bool,
    /// the proofs of that: for each matched form this item lists so, every item the form is listed under, this one
    /// among them, each with its own proof; the forms in the matched forms' order, within a form the items in the db's
    /// order (`word_roots.item`), this one not moved first (راح: روح then ريح, under either)
    pub exceptions: Vec<Exception>,
    /// the entries of an unused or held item, and of a noun or a particle with no meaning and no link (لا): its
    /// references; empty for the others, roots included (their references are their meanings)
    pub entries: Vec<Entry>,
    /// the review's note on the item
    pub note: Option<String>,
    /// why a held item is held
    pub held: Option<String>,
}

/// A book whose pages use the query (stage two).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct BookPages {
    /// the book's name
    pub book: String,
    /// its title
    pub title: String,
    /// how many of its pages use the query
    pub pages: i64,
}

/// The answer to a lookup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Lookup {
    /// the word searched: the query cleaned (`text::query`: invisible marks off, presentation forms to their letters,
    /// the tatweel off, NFC, the punctuation and spaces around it trimmed, the spaces within it one)
    pub query: String,
    /// its search form (marks off, alif seats to ا, ى to ي, ة to ه; single letters typed with spaces joined)
    pub folded: String,
    /// the word the lexicon has when it has no item for the query as typed: the query without its leading attached
    /// particles (`text::without_particles`), its items found as if it had been typed; null when the
    /// query is found as typed, or not in the lexicon either way (then the books are searched for it as typed)
    pub found_as: Option<String>,
    /// which stage answered
    pub stage: Stage,
    /// stage one: the items, the one spelled exactly as typed (its name, harakat aside: `text::spelled_as`) first,
    /// then in the db's order (the exact written form, then the forms the items write most often, then the item
    /// names, then the weak variants)
    pub items: Vec<Item>,
    /// stage two: the books whose pages use the query, by book
    pub books: Vec<BookPages>,
}

/// A meaning row, with its printed page.
pub(crate) struct MeaningRow {
    id: i64,
    text: String,
    book: i64,
    page_id: i64,
    end_page: i64,
    start_b: i64,
    end_b: i64,
    misprint: bool,
    correct: Option<String>,
    volume: Option<String>,
    page: Option<String>,
}

impl MeaningRow {
    /// from the columns `m.id, m.quote, m.book, m.page, m.end_page, m.start_b, m.end_b, m.misprint, m.correct,
    /// p.volume, p.page` starting at `at`; None when the meaning is absent (a derivative with none)
    fn read(r: &rusqlite::Row, at: usize) -> rusqlite::Result<Option<Self>> {
        let Some(id) = r.get::<_, Option<i64>>(at)? else { return Ok(None) };
        Ok(Some(MeaningRow {
            id,
            text: r.get(at + 1)?,
            book: r.get(at + 2)?,
            page_id: r.get(at + 3)?,
            end_page: r.get(at + 4)?,
            start_b: r.get(at + 5)?,
            end_b: r.get(at + 6)?,
            misprint: r.get::<_, i64>(at + 7)? == 1,
            correct: r.get(at + 8)?,
            volume: r.get(at + 9)?,
            page: r.get(at + 10)?,
        }))
    }
}

/// A derivative row and its meanings.
pub(crate) struct DerivativeRow {
    pub(crate) id: i64,
    pub(crate) key: String,
    pub(crate) form: String,
    pub(crate) misprint: bool,
    pub(crate) correct: Option<String>,
    /// a misprint of another item's word: no search marks it
    pub(crate) unfound: bool,
    pub(crate) meanings: Vec<MeaningRow>,
}

/// The columns [`read_derivative_rows`] reads, after `SELECT`: a derivative and each of its meanings.
pub(crate) const DERIVATIVE_COLUMNS: &str = concat!(
    "d.id, d.key, d.form, d.misprint, d.correct, ",
    misprint_of_another_word!(),
    ", m.id, m.quote, m.book, m.page, m.end_page, m.start_b, m.end_b, m.misprint, m.correct, p.volume, p.page"
);

/// The derivatives and their meanings from a query of [`DERIVATIVE_COLUMNS`] ordered by `d.id, m.id`.
pub(crate) fn read_derivative_rows(mut rows: rusqlite::Rows) -> Result<Vec<DerivativeRow>> {
    let mut out: Vec<DerivativeRow> = Vec::new();
    while let Some(r) = rows.next()? {
        let id: i64 = r.get(0)?;
        if out.last().is_none_or(|d| d.id != id) {
            out.push(DerivativeRow {
                id,
                key: r.get(1)?,
                form: r.get(2)?,
                misprint: r.get::<_, i64>(3)? == 1,
                correct: r.get(4)?,
                unfound: r.get::<_, i64>(5)? == 1,
                meanings: Vec::new(),
            });
        }
        if let (Some(d), Some(m)) = (out.last_mut(), MeaningRow::read(r, 6)?) {
            d.meanings.push(m);
        }
    }
    Ok(out)
}

/// Each row's index among the rows sharing its key, so its UUID, in the order given (`derivatives.id`):
/// its `row` in `GET /v1/words/{id}`. Every row of a key is its item's (the key names the item), so among an item's
/// rows the index is the same as among all the key's rows.
fn row_numbers(rows: &[DerivativeRow]) -> Vec<usize> {
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    rows.iter()
        .map(|r| {
            let next = seen.entry(r.key.as_str()).or_default();
            *next += 1;
            *next - 1
        })
        .collect()
}

/// The place of `written` in `text` as written, byte for byte (nothing folded: a word is as the db stores it): its
/// first occurrence, as its first and end UTF-8 bytes, the end taken over the harakat right after it (a quote written
/// bare, «رَاح», found in the page's «رَاحَ», ends after its fatha); none when the text does not have it or there is
/// nothing to find.
fn first_place(text: &str, written: &str) -> Result<Option<(i64, i64)>> {
    let Some(start) = text.find(written).filter(|_| !written.is_empty()) else { return Ok(None) };
    let end = start + written.len();
    let marks: usize = text[end..].chars().take_while(|&c| is_haraka(c)).map(char::len_utf8).sum();
    let byte = |b: usize| i64::try_from(b).map_err(|e| Error::Schema(e.to_string()));
    Ok(Some((byte(start)?, byte(end + marks)?)))
}

/// A haraka (tanwin, shadda and sukun among them: U+064B-065F) or the dagger alif (U+0670), and nothing else: the
/// marks a word on a page can carry after the letters its quote writes.
fn is_haraka(c: char) -> bool {
    matches!(c, '\u{064B}'..='\u{065F}' | '\u{0670}')
}

impl DerivativeRow {
    /// The row as a matched word, its index among the rows of its UUID `row`, with its meanings rendered.
    fn matched(&self, row: usize, meanings: Vec<Branch>) -> MatchedWord {
        MatchedWord {
            id: keys::derivative_uuid(&self.key),
            row,
            form: self.form.clone(),
            vowelled: has_harakat(&self.form),
            misprint: self.misprint,
            correct: self.correct.clone(),
            meanings,
        }
    }
}

/// A book's place in time for the tie-break: its author's death, a modern book (none recorded) last.
type BookOrder = (i64, i64);

/// A distinct meaning before it is rendered: its text, its weight, its earliest book, and its
/// references as indexes into the meanings it was made from.
pub(crate) struct Group {
    text: String,
    weight: usize,
    earliest: BookOrder,
    members: Vec<usize>,
}

impl Lexicon {
    /// The normal search for `word`: the lexicon's items for it as typed, else for it without its
    /// leading attached particles, the fewest taken off first; else the books' pages for it as typed. Needs books.db.
    pub fn lookup(&self, word: &str) -> Result<Lookup> {
        if !self.has_books() {
            return Err(Error::NoBooks);
        }
        let query = text::query(word);
        let folded = text::search_form(&query);
        let mut items = self.items(&query)?;
        let mut found_as = None;
        if items.is_empty() {
            for form in text::without_particles(&query) {
                items = self.items(&form)?;
                if !items.is_empty() {
                    found_as = Some(form);
                    break;
                }
            }
        }
        let (stage, books) = if !items.is_empty() {
            (Stage::Lexicon, Vec::new())
        } else if folded.chars().filter(|c| !c.is_whitespace()).count() < MIN_LETTERS {
            (Stage::TooShort, Vec::new())
        } else {
            let books = self.book_pages(&folded)?;
            (if books.is_empty() { Stage::NotFound } else { Stage::Books }, books)
        };
        Ok(Lookup { query, folded, found_as, stage, items, books })
    }

    /// Stage one for `query` (as typed, or without its particles): its items, the one spelled exactly as typed (its
    /// name, harakat aside) first, the others in their order (a stable sort).
    fn items(&self, query: &str) -> Result<Vec<Item>> {
        let found = self.finder.find(&self.conn, query)?;
        let mut items = found.into_iter().map(|c| self.item(c, query)).collect::<Result<Vec<_>>>()?;
        items.sort_by_key(|i| !text::spelled_as(&i.display, query));
        Ok(items)
    }

    /// Stage two: the pages using `folded`, counted per book (`pages.search` is the page folded as the query is).
    fn book_pages(&self, folded: &str) -> Result<Vec<BookPages>> {
        // the FTS index's own rowids, each counted in its book's span (no page read)
        let mut st =
            self.conn.prepare_cached("SELECT rowid FROM bk.pages_fts WHERE pages_fts MATCH ?1 ORDER BY rowid")?;
        let mut counts: BTreeMap<i64, i64> = BTreeMap::new();
        for rowid in st.query_map(params![text::fts_phrase(folded)], |r| r.get::<_, i64>(0))? {
            let rowid = rowid?;
            let (&book, _) = self
                .page_spans
                .iter()
                .find(|(_, span)| span.contains(&rowid))
                .ok_or_else(|| Error::Schema(format!("books.db: pages_fts rowid {rowid} is no page")))?;
            // only the lexicon's books (books.db's gharib books are not shown)
            if !self.books.contains_key(&book) {
                continue;
            }
            *counts.entry(book).or_default() += 1;
        }
        counts
            .into_iter()
            .map(|(book, pages)| {
                let b = self.book_ref(book)?;
                Ok(BookPages { book: b.name, title: b.title, pages })
            })
            .collect()
    }

    fn item(&self, c: Candidate, query: &str) -> Result<Item> {
        let (grp, display, held, note) = self
            .conn
            .prepare_cached("SELECT grp, display, held, note FROM items WHERE id = ?1")?
            .query_row(params![c.item], |r| {
                Ok((
                    r.get::<_, Option<String>>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, Option<String>>(3)?,
                ))
            })?;
        let kind = Kind::of(grp.as_deref())?;
        let books = self
            .conn
            .prepare_cached("SELECT count(DISTINCT book) FROM entries WHERE item = ?1")?
            .query_row(params![c.item], |r| r.get::<_, i64>(0))?;
        let own = self.own_meanings(c.item)?;
        let rows = self.derivative_rows(c.item)?;
        let mut item = Item {
            id: keys::item_uuid(grp.as_deref(), &display),
            kind,
            named: !has_harakat(query) && text::spelled_as(&display, query),
            display,
            via: c.via,
            has_words: kind == Kind::Root,
            counts: Counts { words: 0, meanings: 0, books },
            root_meanings: Vec::new(),
            meanings: Vec::new(),
            matched_words: Vec::new(),
            links: self.item_links(c.item, matches!(kind, Kind::Noun | Kind::Particle | Kind::Held))?,
            variants: self.variants(c.item)?,
            exception: c.exception,
            exceptions: self.exceptions(c.item, &c.forms)?,
            entries: Vec::new(),
            note,
            held,
            forms: c.forms,
        };
        if kind == Kind::Root {
            let own: Vec<&MeaningRow> = own.iter().collect();
            item.root_meanings = self.tree(&own, true)?;
            item.counts.words = rows.len();
            item.counts.meanings = item.root_meanings.len();
            for row in &rows {
                let ms: Vec<&MeaningRow> = row.meanings.iter().collect();
                item.counts.meanings += self.branches(&ms)?.len();
            }
        } else {
            let all: Vec<&MeaningRow> = own.iter().chain(rows.iter().flat_map(|r| r.meanings.iter())).collect();
            item.meanings = self.tree(&all, false)?;
            item.counts.meanings = item.meanings.len();
        }
        match kind {
            Kind::Root => item.matched_words = self.matched_words(&rows, &item.forms, query)?,
            Kind::Noun | Kind::Particle => {
                item.matched_words = self.matched_words(&rows, &item.forms, query)?;
                // with no meaning and no link, its entries are its references
                if item.meanings.is_empty() && item.links.is_empty() {
                    item.entries = self.entries(c.item)?;
                }
            }
            Kind::Unused | Kind::Held => item.entries = self.entries(c.item)?,
        }
        Ok(item)
    }

    /// The rows whose form is one of the matched `forms`, but a misprint of another item's word, each
    /// with its own meanings and its index among the rows of its UUID, in the order the search opens them:
    /// with harakat in the query,
    /// the rows written exactly as typed first; then the fan's order, the most distinct meanings first, equal
    /// counts in `derivatives.id` order (`rows`' order: a stable sort).
    fn matched_words(&self, rows: &[DerivativeRow], forms: &[String], query: &str) -> Result<Vec<MatchedWord>> {
        let exact = has_harakat(query);
        let mut matched: Vec<(bool, MatchedWord)> = Vec::new();
        for (row, n) in rows.iter().zip(row_numbers(rows)) {
            if forms.contains(&row.form) && !row.unfound {
                let ms: Vec<&MeaningRow> = row.meanings.iter().collect();
                let branches = self.branches(&ms)?;
                matched.push((exact && row.form == query, row.matched(n, self.render(&ms, branches, false)?)));
            }
        }
        matched.sort_by_key(|(typed, w)| (!typed, Reverse(w.meanings.len())));
        Ok(matched.into_iter().map(|(_, w)| w).collect())
    }

    /// The item with this UUID as a lookup finds it, opened directly: `via` [`Via::Id`], no query (not
    /// `named`), no form matched (no matched words, no exceptions); None when no item has the UUID. Needs books.db and
    /// the UUID index.
    pub fn item_by_id(&self, uuid: Uuid) -> Result<Option<Item>> {
        if !self.has_books() {
            return Err(Error::NoBooks);
        }
        let Some((item, _, _)) = self.item_row(uuid)? else { return Ok(None) };
        let c = Candidate { item, via: Via::Id, exception: false, forms: Vec::new(), score: 1.0 };
        Ok(Some(self.item(c, "")?))
    }

    /// The words of the item with this UUID: its derivative rows in `derivatives.id` order, each
    /// with its count of distinct meanings; None when no item has the UUID. Needs the UUID index (ids.db).
    pub fn words_of(&self, uuid: Uuid) -> Result<Option<Words>> {
        let Some((id, grp, display)) = self.item_row(uuid)? else { return Ok(None) };
        let item = keys::item_uuid(grp.as_deref(), &display);
        if Kind::of(grp.as_deref())? != Kind::Root {
            return Ok(Some(Words { item, words: Vec::new() }));
        }
        Ok(Some(Words { item, words: self.word_list(id)? }))
    }

    /// The words of the item with this row id: its rows, each with its counts of distinct meanings and of links.
    fn word_list(&self, item: i64) -> Result<Vec<Word>> {
        let mut words = Vec::new();
        let links = self.link_counts(item)?;
        let attestations = self.attestation_counts(item)?;
        let rows = self.derivative_rows(item)?;
        let numbers = row_numbers(&rows);
        for (row, n) in rows.into_iter().zip(numbers) {
            let ms: Vec<&MeaningRow> = row.meanings.iter().collect();
            let meanings = self.branches(&ms)?.len();
            words.push(Word {
                id: keys::derivative_uuid(&row.key),
                row: n,
                form: row.form,
                meanings,
                links: links.get(&row.id).copied().unwrap_or(0),
                attestations: attestations.get(&row.id).copied().unwrap_or(0),
                misprint: row.misprint,
                correct: row.correct,
            });
        }
        Ok(words)
    }

    /// The meanings as branches: the meanings whose texts are exactly equal, byte for byte, are
    /// one branch, as heavy as its distinct authors (`books.author`); the heaviest first, then the earliest book, then
    /// the text. Within a branch, its references by book, then in the db's order. Every meaning is in one branch.
    pub(crate) fn branches(&self, ms: &[&MeaningRow]) -> Result<Vec<Group>> {
        let mut by_text: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (i, m) in ms.iter().enumerate() {
            by_text.entry(m.text.as_str()).or_default().push(i);
        }
        let mut out = Vec::with_capacity(by_text.len());
        for (text, members) in by_text {
            let mut refs = Vec::with_capacity(members.len());
            for i in members {
                let m = ms.get(i).ok_or_else(|| Error::Schema(format!("no member {i}")))?;
                let b = self.books.get(&m.book).ok_or_else(|| Error::Schema(format!("no book {}", m.book)))?;
                refs.push(((b.death.unwrap_or(i64::MAX), b.id), i, b.author.as_str()));
            }
            refs.sort_unstable();
            let Some(&(earliest, _, _)) = refs.first() else { continue };
            let weight = refs.iter().map(|&(_, _, author)| author).collect::<BTreeSet<_>>().len();
            out.push(Group {
                text: text.to_string(),
                weight,
                earliest,
                members: refs.into_iter().map(|r| r.1).collect(),
            });
        }
        out.sort_by(|a, b| (Reverse(a.weight), a.earliest, &a.text).cmp(&(Reverse(b.weight), b.earliest, &b.text)));
        Ok(out)
    }

    /// The meanings as branches; `lead`: a root's own, Maqāyīs leading.
    fn tree(&self, ms: &[&MeaningRow], lead: bool) -> Result<Vec<Branch>> {
        let branches = self.branches(ms)?;
        self.render(ms, branches, lead)
    }

    pub(crate) fn render(&self, ms: &[&MeaningRow], branches: Vec<Group>, lead: bool) -> Result<Vec<Branch>> {
        let mut out = Vec::with_capacity(branches.len());
        for b in branches {
            let mut references = Vec::with_capacity(b.members.len());
            for i in b.members {
                let m = ms.get(i).ok_or_else(|| Error::Schema(format!("no member {i}")))?;
                references.push(Reference {
                    quote: Quote {
                        book: self.book_ref(m.book)?,
                        page_id: m.page_id,
                        end_page: m.end_page,
                        volume: m.volume.clone(),
                        page: m.page.clone(),
                        text: m.text.clone(),
                        start_b: m.start_b,
                        end_b: m.end_b,
                        misprint: m.misprint,
                        correct: m.correct.clone(),
                    },
                    cites: self.cites.get(&m.id).cloned().unwrap_or_default(),
                });
            }
            if lead {
                references.sort_by_key(|r| r.quote.book.name != MAQAYIS);
            }
            out.push(Branch { head: b.text, weight: b.weight, references });
        }
        if lead {
            out.sort_by_key(|b| !b.references.iter().any(|r| r.quote.book.name == MAQAYIS));
        }
        Ok(out)
    }

    /// The meanings recorded on the item itself.
    fn own_meanings(&self, item: i64) -> Result<Vec<MeaningRow>> {
        let mut st = self.conn.prepare_cached(
            "SELECT m.id, m.quote, m.book, m.page, m.end_page, m.start_b, m.end_b, m.misprint, m.correct,
                    p.volume, p.page
               FROM meanings m LEFT JOIN bk.pages p ON p.book = m.book AND p.page_id = m.page
              WHERE m.item = ?1 ORDER BY m.id",
        )?;
        let mut rows = st.query(params![item])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            out.extend(MeaningRow::read(r, 0)?);
        }
        Ok(out)
    }

    /// The item's derivatives with their meanings, in one query.
    fn derivative_rows(&self, item: i64) -> Result<Vec<DerivativeRow>> {
        let mut st = self.conn.prepare_cached(&format!(
            "SELECT {DERIVATIVE_COLUMNS}
               FROM derivatives d LEFT JOIN meanings m ON m.derivative = d.id
               LEFT JOIN bk.pages p ON p.book = m.book AND p.page_id = m.page
              WHERE d.item = ?1 ORDER BY d.id, m.id"
        ))?;
        let rows = read_derivative_rows(st.query(params![item])?)?;
        Ok(rows)
    }

    /// The item's weak variants by spelling, each with its books and where they write it so: the
    /// item's own entries in one of its books whose heading is exactly one of its headings, one per book, heading and
    /// first page (the db repeats a few), in [`Self::entries`]' order; in one query.
    fn variants(&self, item: i64) -> Result<Vec<Variant>> {
        let mut st = self.conn.prepare_cached(
            "SELECT v.spelling, v.books, e.book, e.heading, e.first_page, e.last_page, p.volume, p.page,
                    min(e.id) AS first_id
               FROM variants v
               LEFT JOIN entries e ON e.item = v.item
                    AND e.book IN (SELECT b.id FROM json_each(v.books) j JOIN books b ON b.name = j.value)
                    AND e.heading IN (SELECT value FROM json_each(v.headings))
               LEFT JOIN bk.pages p ON p.book = e.book AND p.page_id = e.first_page
              WHERE v.item = ?1
              GROUP BY v.spelling, e.book, e.heading, e.first_page
              ORDER BY v.spelling, e.book, e.first_page, first_id",
        )?;
        let mut rows = st.query(params![item])?;
        let mut out: Vec<Variant> = Vec::new();
        while let Some(r) = rows.next()? {
            let spelling: String = r.get(0)?;
            if out.last().is_none_or(|v| v.spelling != spelling) {
                let books: Vec<String> = serde_json::from_str(&r.get::<_, String>(1)?)
                    .map_err(|e| Error::Schema(format!("variants.books is not a list of names: {e}")))?;
                let sources = books
                    .iter()
                    .map(|name| {
                        let book = self.shelf_book(name)?;
                        book.map(|(_, b)| b)
                            .ok_or_else(|| Error::Schema(format!("variants.books names no book: {name}")))
                    })
                    .collect::<Result<_>>()?;
                out.push(Variant { spelling, books, sources, entries: Vec::new() });
            }
            // a variant with no such entry is one row, its entry's columns null
            if let (Some(v), Some(_)) = (out.last_mut(), r.get::<_, Option<i64>>(2)?) {
                v.entries.push(self.entry(r, 2)?);
            }
        }
        Ok(out)
    }

    /// The proofs (`word_roots.proof`, {"book", "page": page id, "quote"}) that the matched forms this item lists under
    /// two items or more are so listed: for each such form, in the matched forms' order, every item it is listed under,
    /// in the db's order (`word_roots.item`), named and with its UUID, with its own proof and its place on its page
    /// ([`first_place`]: the db stores none). A proof names one of the lexicon's books, or a gharib book of books.db by
    /// its Shamela id (`shamela:<id>`); one naming neither is a schema error.
    fn exceptions(&self, item: i64, forms: &[String]) -> Result<Vec<Exception>> {
        if forms.is_empty() {
            return Ok(Vec::new());
        }
        let forms = serde_json::to_string(forms).map_err(|e| Error::Schema(e.to_string()))?;
        let mut st = self.conn.prepare_cached(
            "SELECT w.form, i.display, i.grp, b.id, s.name, s.title, s.author, w.proof ->> 'book', w.proof ->> 'page',
                    w.proof ->> 'quote', p.volume, p.page, p.text
               FROM json_each(?2) j
               JOIN word_roots o ON o.form = j.value AND o.item = ?1 AND o.exception = 1
               JOIN word_roots w ON w.form = o.form AND w.exception = 1
               JOIN items i ON i.id = w.item
               LEFT JOIN books b ON b.name = w.proof ->> 'book'
               LEFT JOIN bk.books s ON b.id IS NULL AND 'shamela:' || s.shamela = w.proof ->> 'book'
               LEFT JOIN bk.pages p ON p.book = coalesce(b.id, s.id) AND p.page_id = w.proof ->> 'page'
              ORDER BY j.key, w.item",
        )?;
        let mut rows = st.query(params![item, forms])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            let book = match (r.get::<_, Option<i64>>(3)?, r.get::<_, Option<String>>(4)?) {
                (Some(id), _) => self.book_ref(id)?,
                (None, Some(name)) => BookRef { name, title: r.get(5)?, author: r.get(6)? },
                (None, None) => {
                    let name: Option<String> = r.get(7)?;
                    return Err(Error::Schema(format!("a proof names no book: {name:?}")));
                }
            };
            let (root, grp): (String, Option<String>) = (r.get(1)?, r.get(2)?);
            let (form, page_id, quote): (String, i64, Option<String>) = (r.get(0)?, r.get(8)?, r.get(9)?);
            let text: Option<String> = r.get(12)?;
            let place = match &text {
                Some(text) => first_place(text, quote.as_deref().unwrap_or(&form))?,
                None => None,
            };
            out.push(Exception {
                root_id: keys::item_uuid(grp.as_deref(), &root),
                root,
                book,
                page_id,
                volume: r.get(10)?,
                page: r.get(11)?,
                end_page: place.map(|_| page_id),
                start_b: place.map(|(start, _)| start),
                end_b: place.map(|(_, end)| end),
                form,
                quote,
            });
        }
        Ok(out)
    }

    fn entries(&self, item: i64) -> Result<Vec<Entry>> {
        let mut st = self.conn.prepare_cached(
            "SELECT e.book, e.heading, e.first_page, e.last_page, p.volume, p.page
               FROM entries e LEFT JOIN bk.pages p ON p.book = e.book AND p.page_id = e.first_page
              WHERE e.item = ?1 ORDER BY e.book, e.first_page, e.id",
        )?;
        let mut rows = st.query(params![item])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            out.push(self.entry(r, 0)?);
        }
        Ok(out)
    }

    /// An entry from the columns `e.book, e.heading, e.first_page, e.last_page, p.volume, p.page` starting at `at`.
    fn entry(&self, r: &rusqlite::Row, at: usize) -> Result<Entry> {
        Ok(Entry {
            book: self.book_ref(r.get(at)?)?,
            heading: r.get(at + 1)?,
            page_id: r.get(at + 2)?,
            last_page: r.get(at + 3)?,
            volume: r.get(at + 4)?,
            page: r.get(at + 5)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::books::{QuotePlace, Span};

    fn meaning(id: i64, book: i64, text: &str) -> MeaningRow {
        MeaningRow {
            id,
            text: text.to_string(),
            book,
            page_id: 1,
            end_page: 1,
            start_b: 0,
            end_b: 0,
            misprint: false,
            correct: None,
            volume: None,
            page: None,
        }
    }

    // within a root meaning's branch, the Maqāyīs reference leads, though al-ʿAyn (170) is the earlier book and
    // the heavier order puts it first; a word's branches (no lead) keep the earliest book first
    #[test]
    fn b2_maqayis_leads_within_its_branch() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata");
        let lex = Lexicon::open_dir(&dir).unwrap();
        let (ayn, maqayis) = (1, 7);
        let text = "يدل على جمع شيء إلى شيء";
        let ms = [meaning(1, ayn, text), meaning(2, maqayis, text)];
        let refs: Vec<&MeaningRow> = ms.iter().collect();
        let books = |lead| -> Vec<String> {
            let tree = lex.tree(&refs, lead).unwrap();
            assert_eq!(tree.len(), 1, "one branch");
            tree[0].references.iter().map(|r| r.quote.book.name.clone()).collect()
        };
        assert_eq!(books(true), [MAQAYIS, "ayn"]);
        assert_eq!(books(false), ["ayn", MAQAYIS]);
    }

    fn testdb() -> Lexicon {
        Lexicon::open_dir(&std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata")).unwrap()
    }

    /// (text, weight, the references' books by id) of each branch, in order
    fn shape(lex: &Lexicon, ms: &[MeaningRow]) -> Vec<(String, usize, Vec<i64>)> {
        let refs: Vec<&MeaningRow> = ms.iter().collect();
        let books = |name: &str| lex.books().iter().find(|b| b.name == name).unwrap().id;
        lex.tree(&refs, false)
            .unwrap()
            .into_iter()
            .map(|b| (b.head, b.weight, b.references.iter().map(|r| books(&r.quote.book.name)).collect()))
            .collect()
    }

    // two meanings are one branch only when their texts are exactly equal; these pairs
    // differ by a word, a letter, marks or punctuation, and are two branches each
    #[test]
    fn c4_only_exactly_equal_texts_are_one_branch() {
        let lex = testdb();
        let one = shape(&lex, &[meaning(1, 1, "شجر معروف"), meaning(2, 8, "شجر معروف")]);
        assert_eq!(one, [("شجر معروف".to_string(), 2, vec![1, 8])], "the same text in two books");
        for (a, b) in [
            ("اي تبختر في مشيته", "تبختر في مشيته"),
            ("يغشى كل شيء", "يغشى كل شئ"),
            ("أي لانت", "أَي: لانت"),
            ("معروف", "معروف."),
            ("معروف", "معروف "),
            ("كِتاب", "كتاب"),
        ] {
            let two = shape(&lex, &[meaning(1, 1, a), meaning(2, 8, b)]);
            assert_eq!(two.len(), 2, "{a} / {b}: {two:?}");
        }
    }

    // the weight is the distinct authors; one author's two books weigh 1 with both references; الصحاح, تجديد
    // الصحاح and مختار الصحاح weigh 3; the heaviest first («معروف» leads), then the earliest book, then the text
    #[test]
    fn c4_the_weight_is_the_distinct_authors_the_heaviest_first() {
        let lex = testdb();
        let (ayn, sihah, mujmal, maqayis, lisan, tajdid, mukhtar) = (1, 4, 6, 7, 8, 10, 11);
        let got = shape(&lex, &[meaning(1, mujmal, "شجر"), meaning(2, maqayis, "شجر")]);
        assert_eq!(got, [("شجر".to_string(), 1, vec![mujmal, maqayis])]);
        let got = shape(
            &lex,
            &[
                meaning(1, ayn, "ضرب من النبت"),
                meaning(2, tajdid, "معروف"),
                meaning(3, mukhtar, "معروف"),
                meaning(4, sihah, "معروف"),
                meaning(5, lisan, "نبت"),
                meaning(6, maqayis, "شجر"),
            ],
        );
        let order: Vec<(&str, usize)> = got.iter().map(|(t, w, _)| (t.as_str(), *w)).collect();
        // equal weights: al-ʿAyn (170), Ibn Fāris (395), Lisān (711)
        assert_eq!(order, [("معروف", 3), ("ضرب من النبت", 1), ("شجر", 1), ("نبت", 1)]);
        // within the branch, by book: al-Jawharī (393), al-Rāzī (666), then the modern one (no death recorded)
        assert_eq!(got[0].2, [sihah, mukhtar, tajdid]);
        // the same author and book in one place: by text
        let got = shape(&lex, &[meaning(1, ayn, "ب"), meaning(2, ayn, "ا")]);
        assert_eq!(got.iter().map(|(t, _, _)| t.as_str()).collect::<Vec<_>>(), ["ا", "ب"]);
        assert!(shape(&lex, &[]).is_empty());
    }

    // the branches do not depend on the order the meanings come in
    #[test]
    fn c4_the_branches_are_deterministic() {
        let lex = testdb();
        let mut ms =
            vec![meaning(1, 8, "ا"), meaning(2, 4, "ب"), meaning(3, 1, "ا"), meaning(4, 4, "ج"), meaning(5, 7, "ب")];
        let first = shape(&lex, &ms);
        ms.reverse();
        assert_eq!(shape(&lex, &ms), first);
        ms.rotate_left(2);
        assert_eq!(shape(&lex, &ms), first);
    }

    // over the whole lexicon: every meaning with a derivative row shows under that row and no other. The words'
    // rows hold, row by row in `derivatives.id` order, exactly the meanings the db attaches to each (by id), and
    // the branches of a row keep each of its meanings once (what the API returns: tests/lookup.rs c3_full_data_*)
    #[test]
    #[ignore = "full-data suite"]
    fn c3_full_data_every_meaning_shows_under_its_own_row() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        if !dir.join("lexicon.db").exists() {
            eprintln!("skipped: no {}/lexicon.db", dir.display());
            return;
        }
        let lex = Lexicon::open_dir(&dir).unwrap();
        let ids = |sql: &str, item: i64| -> Vec<i64> {
            let mut st = lex.conn.prepare_cached(sql).unwrap();
            st.query_map(params![item], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect()
        };
        let items = {
            let mut st = lex.conn.prepare("SELECT DISTINCT item FROM derivatives ORDER BY item").unwrap();
            st.query_map([], |r| r.get::<_, i64>(0)).unwrap().map(|r| r.unwrap()).collect::<Vec<_>>()
        };
        let mut shown = 0;
        for item in items {
            let rows = lex.derivative_rows(item).unwrap();
            let per_row: Vec<usize> = rows.iter().map(|r| r.meanings.len()).collect();
            let want = ids(
                "SELECT count(m.id) FROM derivatives d LEFT JOIN meanings m ON m.derivative = d.id WHERE d.item = ?1
                  GROUP BY d.id ORDER BY d.id",
                item,
            );
            assert_eq!(per_row.iter().map(|&n| n as i64).collect::<Vec<_>>(), want, "item {item}");
            let got: Vec<i64> = rows.iter().flat_map(|r| r.meanings.iter().map(|m| m.id)).collect();
            let want = ids(
                "SELECT m.id FROM derivatives d JOIN meanings m ON m.derivative = d.id WHERE d.item = ?1
                  ORDER BY d.id, m.id",
                item,
            );
            assert_eq!(got, want, "item {item}");
            for row in &rows {
                let ms: Vec<&MeaningRow> = row.meanings.iter().collect();
                let mut members: Vec<usize> = lex.branches(&ms).unwrap().into_iter().flat_map(|b| b.members).collect();
                members.sort_unstable();
                assert_eq!(members, (0..ms.len()).collect::<Vec<_>>(), "item {item}, {}", row.form);
            }
            shown += got.len();
        }
        let total: i64 =
            lex.conn.query_row("SELECT count(*) FROM meanings WHERE derivative IS NOT NULL", [], |r| r.get(0)).unwrap();
        assert_eq!(shown, usize::try_from(total).unwrap());
        assert_eq!(total, 494_159, "measured 2026-11-29 on the lexicon.db of data/SOURCE.md");
        eprintln!("C3: {shown} meanings, each under its own row");
    }

    // over the whole lexicon: each form the db lists under two items or more (`word_roots.exception`, 24,108
    // rows; 512 forms under 3 to 6) names them all, each with its UUID (13 forms are under two items shown alike,
    // as متى), in the db's order, the same list under each, every proof's book found (12 in a gharib book, with no
    // quote); no such form has a row that is not an exception. Every proof's page is in books.db; 24,049 have their
    // place there (the page opens with the quote highlighted, and the harakat right after it, which 650 of them
    // have), 7,069 of them on a page that has it more than once (the first taken), and 59 none (all three fields null).
    // each of the
    // 1,866 variants has exactly its item's own entries in its books headed as it, the first of each book, heading and
    // page (14 variants have a repeat), in the item's entries' order: none for 10, fewer books than listed for 40
    // (measured 2026-12-01 on the lexicon.db of data/SOURCE.md, the misprint fix applied)
    #[test]
    #[ignore = "full-data suite"]
    fn b4_b5_full_data_every_proof_and_every_variants_entries() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        if !dir.join("lexicon.db").exists() {
            eprintln!("skipped: no {}/lexicon.db", dir.display());
            return;
        }
        let lex = Lexicon::open_dir(&dir).unwrap();
        let count = |sql: &str| -> i64 { lex.conn.query_row(sql, [], |r| r.get(0)).unwrap() };
        let mixed = "SELECT count(*) FROM (SELECT form FROM word_roots GROUP BY form
                      HAVING max(exception) = 1 AND min(exception) = 0)";
        assert_eq!(count(mixed), 0, "an exception form with a row that is not one");
        // each row's form, item, and the item's name and UUID
        let rows: Vec<(String, i64, String, Uuid)> = {
            let mut st = lex
                .conn
                .prepare(
                    "SELECT w.form, w.item, i.display, i.grp FROM word_roots w JOIN items i ON i.id = w.item
                      WHERE w.exception = 1 ORDER BY w.form, w.item",
                )
                .unwrap();
            st.query_map([], |r| {
                let (display, grp): (String, Option<String>) = (r.get(2)?, r.get(3)?);
                Ok((r.get(0)?, r.get(1)?, display.clone(), keys::item_uuid(grp.as_deref(), &display)))
            })
            .unwrap()
            .map(|r| r.unwrap())
            .collect()
        };
        let (mut shown, mut wide, mut alike, mut gharib) = (0, 0, 0, 0);
        let (mut placed, mut unplaced, mut repeated, mut extended) = (0, 0, 0, 0);
        for form in rows.chunk_by(|a, b| a.0 == b.0) {
            let want: Vec<(&str, Uuid)> = form.iter().map(|r| (r.2.as_str(), r.3)).collect();
            let first = lex.exceptions(form[0].1, std::slice::from_ref(&form[0].0)).unwrap();
            let got: Vec<(&str, Uuid)> = first.iter().map(|e| (e.root.as_str(), e.root_id)).collect();
            assert_eq!(got, want, "{}", form[0].0);
            for (f, item, _, _) in form {
                assert_eq!(lex.exceptions(*item, std::slice::from_ref(f)).unwrap(), first, "{f} under {item}");
                shown += 1;
            }
            wide += usize::from(form.len() > 2);
            let (names, ids): (BTreeSet<&str>, BTreeSet<Uuid>) = want.iter().copied().unzip();
            assert_eq!(ids.len(), form.len(), "{}: one UUID per item", form[0].0);
            alike += usize::from(names.len() < form.len());
            gharib += first
                .iter()
                .filter(|e| e.quote.is_none() && !lex.books.values().any(|b| b.name == e.book.name))
                .count();
            for e in &first {
                let (Some(start_b), Some(end_b), Some(end_page)) = (e.start_b, e.end_b, e.end_page) else {
                    assert_eq!((e.start_b, e.end_b, e.end_page), (None, None, None), "{e:?}");
                    unplaced += 1;
                    continue;
                };
                let place = QuotePlace { quote_page: e.page_id, start_b, end_page, end_b };
                let page = lex.book_page(&e.book.name, e.page_id, Some(place)).unwrap().unwrap();
                let written = e.quote.as_deref().unwrap_or(&e.form);
                assert_eq!(page.highlight, Some(Span { start_b, end_b }), "{e:?}");
                let marks = page.text[start_b as usize..end_b as usize].strip_prefix(written);
                assert!(marks.is_some_and(|m| m.chars().all(is_haraka)), "{e:?}");
                placed += 1;
                extended += usize::from(marks.is_some_and(|m| !m.is_empty()));
                repeated += usize::from(page.text[end_b as usize..].contains(written));
            }
        }
        assert_eq!((rows.len(), shown, wide, alike, gharib), (24_108, 24_108, 512, 13, 12));
        assert_eq!((placed, unplaced, repeated, extended), (24_049, 59, 7_069, 650));
        let variants: Vec<(i64, String, Vec<String>)> = {
            let mut st =
                lex.conn.prepare("SELECT item, spelling, headings FROM variants ORDER BY item, spelling").unwrap();
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?)))
                .unwrap()
                .map(|r| {
                    let (item, spelling, headings) = r.unwrap();
                    (item, spelling, serde_json::from_str(&headings).unwrap())
                })
                .collect()
        };
        let (mut none, mut fewer, mut repeats) = (0, 0, 0);
        for of_item in variants.chunk_by(|a, b| a.0 == b.0) {
            let item = of_item[0].0;
            let (own, got) = (lex.entries(item).unwrap(), lex.variants(item).unwrap());
            assert_eq!(
                got.iter().map(|v| &v.spelling).collect::<Vec<_>>(),
                of_item.iter().map(|v| &v.1).collect::<Vec<_>>()
            );
            for (v, (_, _, headings)) in got.iter().zip(of_item) {
                let written: Vec<&Entry> =
                    own.iter().filter(|e| v.books.contains(&e.book.name) && headings.contains(&e.heading)).collect();
                let mut seen = BTreeSet::new();
                let want: Vec<&Entry> =
                    written.iter().copied().filter(|e| seen.insert((&e.book.name, &e.heading, e.page_id))).collect();
                assert_eq!(v.entries.iter().collect::<Vec<_>>(), want, "item {item}, {}", v.spelling);
                assert_eq!(v.sources.iter().map(|b| &b.name).collect::<Vec<_>>(), v.books.iter().collect::<Vec<_>>());
                let books = v.entries.iter().map(|e| &e.book.name).collect::<BTreeSet<_>>().len();
                none += usize::from(books == 0);
                fewer += usize::from(books > 0 && books < v.books.len());
                repeats += usize::from(want.len() < written.len());
            }
        }
        assert_eq!((variants.len(), none, fewer, repeats), (1_866, 10, 40, 14));
    }

    // on the full data: opening عرض (1,340 rows) and كتب within the budget of opening a branch (under
    // 50 ms, in release); the time and the JSON size are printed for the report
    #[test]
    #[ignore = "full-data suite"]
    fn c1_full_data_opening_a_root_time_and_size() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        if !dir.join("lexicon.db").exists() {
            eprintln!("skipped: no {}/lexicon.db", dir.display());
            return;
        }
        let lex = Lexicon::open_dir(&dir).unwrap();
        for (root, rows) in [("كتب", 412), ("عرض", 1_340)] {
            let id: i64 = lex
                .conn
                .query_row("SELECT id FROM items WHERE grp = 'root' AND display = ?1", params![root], |r| r.get(0))
                .unwrap();
            assert_eq!(lex.word_list(id).unwrap().len(), rows, "{root}"); // warm
            let runs = 5;
            let start = std::time::Instant::now();
            for _ in 0..runs {
                lex.word_list(id).unwrap();
            }
            let ms = start.elapsed().as_secs_f64() * 1000.0 / f64::from(runs);
            let bytes = serde_json::to_vec(&lex.word_list(id).unwrap()).unwrap().len();
            println!("words {root}: {ms:.1} ms, {bytes} bytes");
            if !cfg!(debug_assertions) {
                assert!(ms < 50.0, "words {root}: {ms:.1} ms");
            }
        }
    }

    // a proof's place on its page is the first occurrence of its quote as written, in UTF-8 bytes: the
    // bare راح is not found inside رَاحَ (nothing folded), of two the first is taken; none when the page lacks it or
    // there is nothing to find
    #[test]
    fn b4_a_proofs_place_is_the_first_occurrence_as_written() {
        let text = "ثم رَاحَ ثم راح وراح";
        assert_eq!(first_place(text, "راح").unwrap(), Some((21, 27)));
        assert_eq!(first_place(text, "رَاحَ").unwrap(), Some((5, 15)));
        assert_eq!(&text[21..27], "راح");
        assert_eq!(first_place(text, "ريح").unwrap(), None);
        assert_eq!(first_place(text, "").unwrap(), None);
    }

    // a place ends after the harakat right after the quote on its page (U+064B-065F, the dagger alif
    // U+0670), the word's own: «رَاح» in «رَاحَ» ends after its fatha, «مد» in «مدَّ» after its shadda and fatha, «على»
    // in «علىٰ» after its dagger alif; nothing else is taken: not a letter, a space, a tatweel nor a Quranic mark
    #[test]
    fn b4_a_proofs_place_ends_after_the_harakat_following_it() {
        let text = "ثم رَاحَ ثم مدَّ علىٰ";
        assert_eq!(first_place(text, "رَاح").unwrap(), Some((5, 15)));
        assert_eq!(&text[5..15], "رَاحَ");
        assert_eq!(first_place(text, "مد").unwrap(), Some((21, 29)));
        assert_eq!(&text[21..29], "مدَّ");
        assert_eq!(first_place(text, "على").unwrap(), Some((30, 38)));
        assert_eq!(&text[30..38], "علىٰ");
        // the match itself is as written: the quote's own marks are matched, never folded
        assert_eq!(first_place(text, "رَاحَ").unwrap(), Some((5, 15)));
        for (text, end) in [("راحـ", 6), ("راح\u{06E1}", 6), ("راحٌ.", 8), ("راح ثم", 6), ("راحه", 6)]
        {
            assert_eq!(first_place(text, "راح").unwrap(), Some((0, end)), "{text}");
        }
        for c in ['\u{064B}', '\u{065F}', '\u{0670}'] {
            assert!(is_haraka(c), "{c:?}");
        }
        for c in ['\u{064A}', '\u{0660}', '\u{066F}', '\u{0671}', '\u{0640}', '\u{0610}', '\u{06D6}'] {
            assert!(!is_haraka(c), "{c:?}");
        }
    }

    #[test]
    fn i1_kind_of_every_group() {
        assert_eq!(Kind::of(Some("root")).unwrap(), Kind::Root);
        assert_eq!(Kind::of(Some("noun")).unwrap(), Kind::Noun);
        assert_eq!(Kind::of(Some("particle")).unwrap(), Kind::Particle);
        assert_eq!(Kind::of(Some("unused")).unwrap(), Kind::Unused);
        assert_eq!(Kind::of(None).unwrap(), Kind::Held);
        assert!(matches!(Kind::of(Some("verb")), Err(Error::Schema(_))));
    }
}
