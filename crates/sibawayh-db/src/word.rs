//! A word by its UUID: every derivative row with that key (two rows sharing a key are both shown),
//! each as the db holds it with its meanings as branches and its links.
//!
//! A row's links are the db's `links` from that row (`links.from_derivative`), where the books put them, of the
//! kinds that are synonyms or relations. One is shown once with all its references: the links of a kind to the
//! same target word (`links.to_derivative`, by its UUID: rows sharing a key are one word), or, where the db links
//! no word, the links whose text (`links.to_text`)
//! is exactly the same, to the same item if any (a link to an item only says "a word of these letters", so two
//! texts to one item stay two). Nothing is inferred: a relation is shown only where a link records it.

use std::collections::BTreeMap;

use rusqlite::params;
use serde::Serialize;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::books::{Span, LIBRARY_ORDER};
use crate::error::{Error, Result};
use crate::keys;
use crate::lexicon::Lexicon;
use crate::lookup::{read_derivative_rows, BookRef, Branch, Kind, MeaningRow, Quote, DERIVATIVE_COLUMNS};
use crate::text::has_harakat;

/// What a link records (`links.kind`): a synonym, or one of the relations a book names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    /// a synonym (مرادف)
    Synonym,
    /// its plural (جمع)
    Plural,
    /// its singular (مفرد)
    Singular,
    /// its masdar (مصدر)
    Masdar,
    /// its feminine (مؤنث)
    Feminine,
    /// its diminutive (تصغير)
    Diminutive,
    /// another relation the book states, with no tag of its own (as «والاسم الإبار»)
    Other,
}

impl LinkKind {
    /// The kind of a `links.kind`; None for the db's structural links (`same_spelling`, `secondary`, `linked`), which
    /// are neither synonyms nor relations.
    fn of(kind: &str) -> Option<Self> {
        Some(match kind {
            "synonym" => LinkKind::Synonym,
            "plural" => LinkKind::Plural,
            "singular" => LinkKind::Singular,
            "masdar" => LinkKind::Masdar,
            "feminine" => LinkKind::Feminine,
            "diminutive" => LinkKind::Diminutive,
            "other" => LinkKind::Other,
            _ => return None,
        })
    }
}

/// What a link points to in the lexicon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case", tag = "kind", content = "id")]
pub enum Target {
    /// a word: open it with `GET /v1/words/{id}`
    Word(Uuid),
    /// an item: open it with `GET /v1/items/{id}`
    Item(Uuid),
}

/// One book's recording of a link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct LinkReference {
    /// the target as this book writes it (`links.to_text`)
    pub text: String,
    /// the word it is said of, as this book writes it (`links.of`)
    pub of: String,
    /// where the book says it: the quote, its page and its place
    pub quote: Quote,
}

/// A synonym or a relation of a word, shown once with all its references.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Link {
    /// what the link records
    pub kind: LinkKind,
    /// the target as shown: the target word's form as the db holds it (`derivatives.form`); where the db links no
    /// word, the book's text (`links.to_text`)
    pub head: String,
    /// the word or item it opens; none when the db links it to none
    pub target: Option<Target>,
    /// the target word's row is flagged by the db as a misprint (`derivatives.misprint`); false for no word
    pub misprint: bool,
    /// the db's correction of that misprint (`derivatives.correct`), shown beside the head
    pub correct: Option<String>,
    /// every book's recording of it, in the db's order
    pub references: Vec<LinkReference>,
}

/// The item a word belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct WordItem {
    /// its UUID (v5 of `item:<grp>:<display>`)
    pub id: Uuid,
    /// what it is
    pub kind: Kind,
    /// the item as shown
    pub display: String,
}

/// One derivative row of the word.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct WordRow {
    /// its index among the word's rows, in `derivatives.id` order; `GET /v1/items/{id}/words` gives the same `row`
    pub row: usize,
    /// its form as written (`derivatives.form`), byte for byte
    pub form: String,
    /// whether its form has harakat (a tatweel is none: `text::has_harakat`)
    pub vowelled: bool,
    /// the db flags its form as a misprint (`derivatives.misprint`)
    pub misprint: bool,
    /// the db's correction of a misprint (`derivatives.correct`); none when the db records none
    pub correct: Option<String>,
    /// the meanings the db attaches to this row as branches, the heaviest first
    pub meanings: Vec<Branch>,
    /// its synonyms and relations, in the db's order
    pub links: Vec<Link>,
    /// the places where the db finds this row (`attestations.derivative`): by book in the library's order,
    /// then volume and page (the book's page order), then the place on the page, those with none after; a book, page
    /// and written form once, the first by place
    pub attestations: Vec<Attestation>,
}

/// A place where the db finds a derivative row (lexicon.db `attestations`), as stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Attestation {
    /// the book
    pub book: BookRef,
    /// Shamela's page id (opens the page)
    pub page_id: i64,
    /// the printed volume, from books.db; none when books.db lacks the page
    pub volume: Option<String>,
    /// the printed page, from books.db
    pub page: Option<String>,
    /// the form as the page writes it (`attestations.form`)
    pub form: String,
    /// its place in the page's text, where the db records one (the highlight)
    pub span: Option<Span>,
}

/// A word by its UUID: every row with its key, in `derivatives.id` order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct WordRows {
    /// the word's UUID (v5 of `derivative:<derivatives.key>`)
    pub id: Uuid,
    /// the item its rows belong to (the key names it, so every row of a key has the same)
    pub item: WordItem,
    /// its rows: one, or several sharing the key, each shown
    pub rows: Vec<WordRow>,
}

/// A link row as read: the row it is from (none: from the item), and the link with its one reference, before they
/// are joined.
struct LinkRow {
    from: Option<i64>,
    link: Link,
}

/// What makes one place of a row, as `attestations` columns: its row, book, page and written form;
/// the attestations alike in all four (the word twice on a page, as the same form) are listed once.
const PLACE: &str = "derivative, book, page, form";

/// The columns and joins [`read_links`] reads, after `SELECT`: a link `l`, its target word `t` or item `ti`, and the
/// printed page of its quote; the query adds its `WHERE` and `ORDER BY`.
const LINK_QUERY: &str = "l.from_derivative AS from_row, l.kind, t.key AS word_key, t.form AS word_form,
        t.misprint AS word_misprint, t.correct AS word_correct, l.to_item, ti.grp AS item_grp,
        ti.display AS item_display, l.to_text, l.of, l.book, l.page AS page_id, l.end_page, l.quote, l.start_b, l.end_b,
        l.misprint, l.correct, p.volume, p.page
   FROM links l LEFT JOIN derivatives t ON t.id = l.to_derivative
   LEFT JOIN items ti ON ti.id = l.to_item
   LEFT JOIN bk.pages p ON p.book = l.book AND p.page_id = l.page";

impl Lexicon {
    /// The word with this UUID: its rows, each with its meanings and links; None when no row has it.
    /// Needs books.db and the UUID index (ids.db).
    pub fn word(&self, uuid: Uuid) -> Result<Option<WordRows>> {
        if !self.has_books() {
            return Err(Error::NoBooks);
        }
        self.require_ids()?;
        let key = uuid.as_bytes().as_slice();
        let mut st = self.conn.prepare_cached(&format!(
            "SELECT {DERIVATIVE_COLUMNS}
               FROM ids.derivative_ids x JOIN derivatives d ON d.id = x.derivative
               LEFT JOIN meanings m ON m.derivative = d.id
               LEFT JOIN bk.pages p ON p.book = m.book AND p.page_id = m.page
              WHERE x.uuid = ?1 ORDER BY d.id, m.id"
        ))?;
        let rows = read_derivative_rows(st.query(params![key])?)?;
        let Some(first) = rows.first() else { return Ok(None) };
        let item = self.word_item(first.id)?;
        let mut st = self.conn.prepare_cached(&format!(
            "SELECT {LINK_QUERY}
              WHERE l.from_derivative IN (SELECT derivative FROM ids.derivative_ids WHERE uuid = ?1)
              ORDER BY l.from_derivative, l.id"
        ))?;
        let mut links = self.read_links(st.query(params![key])?)?;
        let mut attestations = self.attestations(key)?;
        let mut out = Vec::with_capacity(rows.len());
        for (n, row) in rows.iter().enumerate() {
            let ms: Vec<&MeaningRow> = row.meanings.iter().collect();
            let branches = self.branches(&ms)?;
            let mine: Vec<LinkRow> = links.extract_if(.., |l| l.from == Some(row.id)).collect();
            out.push(WordRow {
                row: n,
                form: row.form.clone(),
                vowelled: has_harakat(&row.form),
                misprint: row.misprint,
                correct: row.correct.clone(),
                meanings: self.render(&ms, branches, false)?,
                links: join_links(mine),
                attestations: attestations.extract_if(.., |(from, _)| *from == row.id).map(|(_, a)| a).collect(),
            });
        }
        Ok(Some(WordRows { id: uuid, item, rows: out }))
    }

    /// The places of the rows with this UUID (`key`), each with its row id, in a reader's order: by
    /// book in the library's order, then the book's page order (`pages.ord`: volume and page), then the place on the
    /// page, those with none after; a [`PLACE`] once, its first by place.
    fn attestations(&self, key: &[u8]) -> Result<Vec<(i64, Attestation)>> {
        let mut st = self.conn.prepare_cached(&format!(
            "SELECT a.derivative, a.book, a.page, p.volume, p.page, a.form, a.start_b, a.end_b
               FROM (SELECT *, row_number() OVER (PARTITION BY {PLACE} ORDER BY start_b IS NULL, start_b, id) AS nth
                       FROM attestations
                      WHERE derivative IN (SELECT derivative FROM ids.derivative_ids WHERE uuid = ?1)) a
               LEFT JOIN bk.books b ON b.id = a.book
               LEFT JOIN bk.pages p ON p.book = a.book AND p.page_id = a.page
              WHERE a.nth = 1
              ORDER BY {LIBRARY_ORDER}, p.ord IS NULL, p.ord, a.page, a.start_b IS NULL, a.start_b, a.id"
        ))?;
        let mut rows = st.query(params![key])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            let span = match (r.get(6)?, r.get(7)?) {
                (Some(start_b), Some(end_b)) => Some(Span { start_b, end_b }),
                _ => None,
            };
            let a = Attestation {
                book: self.book_ref(r.get(1)?)?,
                page_id: r.get(2)?,
                volume: r.get(3)?,
                page: r.get(4)?,
                form: r.get(5)?,
                span,
            };
            out.push((r.get(0)?, a));
        }
        Ok(out)
    }

    /// How many places each derivative row of the item with this row id shows (`GET /v1/words/{id}`'s `attestations`
    /// of that row: a [`PLACE`] once), by row id; a row with none is absent (a word with no meaning
    /// opens to them).
    pub(crate) fn attestation_counts(&self, item: i64) -> Result<BTreeMap<i64, usize>> {
        let mut st = self.conn.prepare_cached(&format!(
            "SELECT derivative, count(*)
               FROM (SELECT DISTINCT {PLACE} FROM attestations
                      WHERE derivative IN (SELECT id FROM derivatives WHERE item = ?1))
              GROUP BY derivative ORDER BY derivative"
        ))?;
        let rows = st.query_map(params![item], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?;
        rows.map(|r| {
            let (row, n) = r?;
            Ok((row, usize::try_from(n).map_err(|_| Error::Schema(format!("row {row}: {n} attestations")))?))
        })
        .collect()
    }

    /// The links of the item with this row id: its own (`links.from_item`), and with `rows` its
    /// derivative rows' too, as one list with alike links joined, in the db's order.
    pub(crate) fn item_links(&self, item: i64, rows: bool) -> Result<Vec<Link>> {
        let mut st = self.conn.prepare_cached(&format!(
            "SELECT {LINK_QUERY}
              WHERE l.id IN (SELECT id FROM links WHERE from_item = ?1
                             UNION ALL SELECT k.id FROM derivatives d JOIN links k ON k.from_derivative = d.id
                              WHERE ?2 AND d.item = ?1)
              ORDER BY l.id"
        ))?;
        let links = self.read_links(st.query(params![item, rows])?)?;
        Ok(join_links(links))
    }

    /// How many links each derivative row of the item with this row id shows (`GET /v1/words/{id}`'s `links` of that
    /// row, alike links joined), by row id; a row with none is absent. One query for all the rows (a word
    /// with no meaning opens if it has links).
    pub(crate) fn link_counts(&self, item: i64) -> Result<BTreeMap<i64, usize>> {
        let mut st = self.conn.prepare_cached(&format!(
            "SELECT {LINK_QUERY}
              WHERE l.from_derivative IN (SELECT id FROM derivatives WHERE item = ?1)
              ORDER BY l.from_derivative, l.id"
        ))?;
        let mut by_row: BTreeMap<i64, Vec<LinkRow>> = BTreeMap::new();
        for l in self.read_links(st.query(params![item])?)? {
            if let Some(from) = l.from {
                by_row.entry(from).or_default().push(l);
            }
        }
        Ok(by_row.into_iter().map(|(row, links)| (row, join_links(links).len())).collect())
    }

    fn word_item(&self, derivative: i64) -> Result<WordItem> {
        let (grp, display): (Option<String>, String) = self
            .conn
            .prepare_cached("SELECT i.grp, i.display FROM derivatives d JOIN items i ON i.id = d.item WHERE d.id = ?1")?
            .query_row(params![derivative], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(WordItem { id: keys::item_uuid(grp.as_deref(), &display), kind: Kind::of(grp.as_deref())?, display })
    }

    /// The links of a query of [`LINK_QUERY`] of the kinds that are synonyms or relations, each with its one reference.
    fn read_links(&self, mut rows: rusqlite::Rows) -> Result<Vec<LinkRow>> {
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            let Some(kind) = LinkKind::of(&r.get::<_, String>("kind")?) else { continue };
            let text: String = r.get("to_text")?;
            let (target, head) = match (r.get::<_, Option<String>>("word_key")?, r.get::<_, Option<i64>>("to_item")?) {
                (Some(key), _) => (Some(Target::Word(keys::derivative_uuid(&key))), r.get("word_form")?),
                (None, Some(_)) => {
                    let grp: Option<String> = r.get("item_grp")?;
                    let display: String = r.get("item_display")?;
                    (Some(Target::Item(keys::item_uuid(grp.as_deref(), &display))), text.clone())
                }
                (None, None) => (None, text.clone()),
            };
            let quote = Quote {
                book: self.book_ref(r.get("book")?)?,
                page_id: r.get("page_id")?,
                end_page: r.get("end_page")?,
                text: r.get("quote")?,
                start_b: r.get("start_b")?,
                end_b: r.get("end_b")?,
                misprint: r.get::<_, i64>("misprint")? == 1,
                correct: r.get("correct")?,
                volume: r.get("volume")?,
                page: r.get("page")?,
            };
            let link = Link {
                kind,
                head,
                target,
                misprint: r.get::<_, Option<i64>>("word_misprint")? == Some(1),
                correct: r.get("word_correct")?,
                references: vec![LinkReference { text, of: r.get("of")?, quote }],
            };
            out.push(LinkRow { from: r.get("from_row")?, link });
        }
        Ok(out)
    }
}

/// One row's links joined: the same kind and the same target word, or, with no target word, the same
/// item (or none) and the same text byte for byte; in the order of each one's first link. A reference showing what one
/// it already has shows (the same quote, so book and page, and the same text; its `of`, not shown, set aside: the particle fix's
/// merges left rows repeated whole, or but for the particle they took off `of`) is shown once, the first kept.
fn join_links(rows: Vec<LinkRow>) -> Vec<Link> {
    let mut out: Vec<Link> = Vec::new();
    for LinkRow { link, .. } in rows {
        let word = matches!(link.target, Some(Target::Word(_)));
        let same = |l: &&mut Link| l.kind == link.kind && l.target == link.target && (word || l.head == link.head);
        match out.iter_mut().find(same) {
            Some(l) => {
                for r in link.references {
                    if !l.references.iter().any(|had| had.quote == r.quote && had.text == r.text) {
                        l.references.push(r);
                    }
                }
            }
            None => out.push(link),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lookup::BookRef;

    fn book(name: &str) -> BookRef {
        BookRef { name: name.into(), title: String::new(), author: String::new() }
    }

    /// a link of `kind` to the word row `word`, or the item `item`, written `head` by `book_name`
    fn link(kind: LinkKind, word: Option<i64>, item: Option<i64>, head: &str, book_name: &str) -> LinkRow {
        let quote = Quote {
            book: book(book_name),
            page_id: 1,
            end_page: 1,
            volume: None,
            page: None,
            text: head.into(),
            start_b: 0,
            end_b: 0,
            misprint: false,
            correct: None,
        };
        let target = match (word, item) {
            (Some(d), _) => Some(Target::Word(keys::derivative_uuid(&d.to_string()))),
            (None, Some(i)) => Some(Target::Item(keys::item_uuid(Some("root"), &i.to_string()))),
            (None, None) => None,
        };
        let reference = LinkReference { text: head.into(), of: "و".into(), quote };
        let link =
            Link { kind, head: head.into(), target, misprint: false, correct: None, references: vec![reference] };
        LinkRow { from: Some(1), link }
    }

    fn shape(links: &[Link]) -> Vec<(LinkKind, &str, Vec<&str>)> {
        links
            .iter()
            .map(|l| (l.kind, l.head.as_str(), l.references.iter().map(|r| r.quote.book.name.as_str()).collect()))
            .collect()
    }

    // one target word is one link with every reference, whatever each book writes; with no target word,
    // only the exact same text to the same item (or none) joins; a synonym and a relation to one word are two; the
    // order is each one's first link
    #[test]
    fn c5_links_join_on_the_same_word_or_the_exact_text() {
        use LinkKind::{Plural, Synonym};
        let got = join_links(vec![
            link(Synonym, Some(7), None, "أ", "lisan"),
            link(Synonym, None, None, "ب", "lisan"),
            link(Synonym, Some(7), None, "أَ", "takmila"),
            link(Synonym, None, None, "ب", "sihah"),
            link(Synonym, None, None, "بَ", "sihah"),
            link(Plural, Some(7), None, "أ", "ayn"),
            link(Synonym, None, Some(9), "ب", "ayn"),
            link(Synonym, None, Some(9), "ج", "ayn"),
            link(Synonym, None, Some(9), "ب", "tahdhib"),
            link(Synonym, Some(8), None, "أ", "ayn"),
        ]);
        assert_eq!(
            shape(&got),
            [
                (Synonym, "أ", vec!["lisan", "takmila"]),
                (Synonym, "ب", vec!["lisan", "sihah"]),
                (Synonym, "بَ", vec!["sihah"]),
                (Plural, "أ", vec!["ayn"]),
                (Synonym, "ب", vec!["ayn", "tahdhib"]),
                (Synonym, "ج", vec!["ayn"]),
                (Synonym, "أ", vec!["ayn"]),
            ]
        );
        assert!(join_links(Vec::new()).is_empty());
    }
    // a link shows a reference once: a db row repeated whole (16 by the particle fix's merges, as دود's plural ديدان)
    // adds none, with a target word or with none; one differing in what it shows (its text, its page) stays
    #[test]
    fn c5_an_identical_reference_shows_once() {
        use LinkKind::Synonym;
        let mut text = link(Synonym, Some(7), None, "أ", "lisan");
        text.link.references[0].text = "وأ".into();
        let mut page = link(Synonym, Some(7), None, "أ", "lisan");
        page.link.references[0].quote.page_id = 2;
        let got = join_links(vec![
            link(Synonym, Some(7), None, "أ", "lisan"),
            link(Synonym, Some(7), None, "أ", "lisan"),
            text,
            page,
            link(Synonym, None, None, "ب", "sihah"),
            link(Synonym, None, None, "ب", "sihah"),
        ]);
        assert_eq!(shape(&got), [(Synonym, "أ", vec!["lisan"; 3]), (Synonym, "ب", vec!["sihah"])]);
        let refs: Vec<_> = got[0].references.iter().map(|r| (r.text.as_str(), r.quote.page_id)).collect();
        assert_eq!(refs, [("أ", 1), ("وأ", 1), ("أ", 2)]);
    }
    // two references alike in all the screen shows, their `of` apart only by the particle the data fix took off, are
    // one: البردة's plural برد (lexicon.db links 11366 and 11400, of البردة and of والبردة), the first kept
    #[test]
    fn c5_a_reference_apart_only_by_its_of_shows_once() {
        let of = |of: &str| {
            let mut l = link(LinkKind::Plural, None, Some(555), "برد", "sihah");
            l.link.references[0].of = of.into();
            l
        };
        let got = join_links(vec![of("البردة"), of("والبردة")]);
        assert_eq!(shape(&got), [(LinkKind::Plural, "برد", vec!["sihah"])]);
        assert_eq!(got[0].references[0].of, "البردة");
    }
    // the tags are the db's kinds; the structural links are not synonyms or relations
    #[test]
    fn c5_link_kinds_are_the_dbs() {
        for (db, kind) in [
            ("synonym", LinkKind::Synonym),
            ("plural", LinkKind::Plural),
            ("singular", LinkKind::Singular),
            ("masdar", LinkKind::Masdar),
            ("feminine", LinkKind::Feminine),
            ("diminutive", LinkKind::Diminutive),
            ("other", LinkKind::Other),
        ] {
            assert_eq!(LinkKind::of(db), Some(kind));
            assert_eq!(serde_json::to_value(kind).unwrap(), db);
        }
        for db in ["same_spelling", "secondary", "linked", ""] {
            assert_eq!(LinkKind::of(db), None);
        }
    }
}
