//! books.db: a book's page with the place of a quote on it, and stage two's hits
//! of a word in one book's pages, a window of pages at a time, so a word on thousands of pages stays within
//! the budget. Books are named by their stable name, never a row id.

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::error::{Error, Result};
use crate::lexicon::Lexicon;
use crate::lookup::{BookRef, MIN_LETTERS};
use crate::text::{self, find_folded, is_mark};

/// How many characters of the page a hit shows on each side ("each hit with its surrounding text"), its marks not
/// counted: a letter is never cut from its marks.
pub const CONTEXT_CHARS: usize = 40;

/// A byte range of a page's text (`pages.text`), in UTF-8 bytes, on character boundaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
pub struct Span {
    /// its first byte
    pub start_b: i64,
    /// its end byte (exclusive)
    pub end_b: i64,
}

/// Where a quote is, as a reference gives it (`Quote`): it starts on `page_id` at `start_b` and ends on `end_page` at
/// `end_b` (on the end page's text when it runs over two pages).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, IntoParams, ToSchema)]
pub struct QuotePlace {
    /// the page id it starts on (the reference's `page_id`)
    pub quote_page: i64,
    /// its first byte on that page (`start_b`)
    pub start_b: i64,
    /// the page id it ends on (`end_page`)
    pub end_page: i64,
    /// its end byte on that page (`end_b`)
    pub end_b: i64,
}

/// A page of a book (books.db `pages`), as printed, with its neighbours to turn the book.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct BookPage {
    /// the book
    pub book: BookRef,
    /// Shamela's page id
    pub page_id: i64,
    /// the printed volume
    pub volume: String,
    /// the printed page
    pub page: String,
    /// the page's text, byte for byte
    pub text: String,
    /// its footnotes
    pub footnotes: String,
    /// the previous page's id; none on the first page
    pub prev: Option<i64>,
    /// the next page's id; none on the last page
    pub next: Option<i64>,
    /// the quote's part on this page, to highlight: none when no quote was given or it is not on this page
    pub highlight: Option<Span>,
}

/// Stage two's hits of a word in one book: a window of the pages that use it, in the book's order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct BookHits {
    /// the book
    pub book: BookRef,
    /// the word searched, cleaned as the lookup's query is
    pub query: String,
    /// its search form
    pub folded: String,
    /// how many of the book's pages use it (the lookup's count for this book)
    pub pages: i64,
    /// the first page of this window, counted from 0 in the book's order
    pub offset: u32,
    /// the most pages this window holds
    pub limit: u32,
    /// every hit on the window's pages, in order; a page can have several
    pub hits: Vec<Hit>,
}

/// One hit of the word on a page (stage two).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Hit {
    /// Shamela's page id (opens the page)
    pub page_id: i64,
    /// the printed volume
    pub volume: String,
    /// the printed page
    pub page: String,
    /// the hit's place in the page's text (the highlight)
    pub span: Span,
    /// up to 40 letters of the page before it, each with its marks
    pub before: String,
    /// the hit as the page writes it
    pub text: String,
    /// up to 40 letters after it, each with its marks
    pub after: String,
}

/// The library's order, as an `ORDER BY` on a books.db book `b`: the dictionaries (`main`, `words`),
/// then the gharib and ma'ani books, each group in books.db's order; the order of the library's two shelves.
pub(crate) const LIBRARY_ORDER: &str = "b.kind NOT IN ('main', 'words'), b.id";

/// A book of the library: a book of books.db, as stored, and the page it opens at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct LibraryBook {
    /// the book
    pub book: BookRef,
    /// its kind in books.db (`books.kind`: main, gharib, words for the lexicon's; quran-hadith for the gharib books)
    pub kind: String,
    /// one of the lexicon's 27 books (in lexicon.db's `books`), whose pages the lookups use (6)
    pub lexicon: bool,
    /// its first page's id in the book's order; none when books.db has none of its pages
    pub first_page: Option<i64>,
    /// its author's year of death, Hijri, as books.db holds it (`books.death`); none where it holds none
    /// (تجديد الصحاح, by modern authors)
    pub death: Option<i64>,
}

impl Lexicon {
    /// The library: every book of books.db, the lexicon's 27 and the 11 gharib books, in books.db's
    /// order, each with its first page and its author's year of death. Needs books.db.
    pub fn library(&self) -> Result<Vec<LibraryBook>> {
        if !self.has_books() {
            return Err(Error::NoBooks);
        }
        let mut st = self.conn.prepare_cached(
            "SELECT b.id, b.name, b.title, b.author, b.kind,
                    (SELECT page_id FROM bk.pages WHERE book = b.id ORDER BY ord LIMIT 1), b.death
               FROM bk.books b ORDER BY b.id",
        )?;
        let rows = st.query_map([], |r| {
            Ok(LibraryBook {
                lexicon: self.books.contains_key(&r.get::<_, i64>(0)?),
                book: BookRef { name: r.get(1)?, title: r.get(2)?, author: r.get(3)? },
                kind: r.get(4)?,
                first_page: r.get(5)?,
                death: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A book of books.db by its stable name, the lexicon's or a gharib book (the library): its id and reference.
    pub(crate) fn shelf_book(&self, name: &str) -> Result<Option<(i64, BookRef)>> {
        if let Some(b) = self.books.values().find(|b| b.name == name) {
            return Ok(Some((b.id, self.book_ref(b.id)?)));
        }
        Ok(self
            .conn
            .prepare_cached("SELECT id, title, author FROM bk.books WHERE name = ?1")?
            .query_row(params![name], |r| {
                Ok((r.get(0)?, BookRef { name: name.to_owned(), title: r.get(1)?, author: r.get(2)? }))
            })
            .optional()?)
    }

    /// The page `page_id` of the book named `book`, with the part of `quote` on it; None when the book or the page is
    /// not in books.db. A quote whose place is not on the page's character boundaries is a [`Error::BadPlace`].
    pub fn book_page(&self, book: &str, page_id: i64, quote: Option<QuotePlace>) -> Result<Option<BookPage>> {
        if !self.has_books() {
            return Err(Error::NoBooks);
        }
        let Some((id, book)) = self.shelf_book(book)? else { return Ok(None) };
        let mut st = self.conn.prepare_cached(
            "SELECT p.volume, p.page, p.text, p.footnotes,
                    (SELECT page_id FROM bk.pages WHERE book = p.book AND ord = p.ord - 1),
                    (SELECT page_id FROM bk.pages WHERE book = p.book AND ord = p.ord + 1)
               FROM bk.pages p WHERE p.book = ?1 AND p.page_id = ?2",
        )?;
        let found = st
            .query_row(params![id, page_id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
            })
            .optional()?;
        let Some((volume, page, text, footnotes, prev, next)) = found else { return Ok(None) };
        let highlight = quote.map(|q| highlight(&text, page_id, q)).transpose()?.flatten();
        Ok(Some(BookPage { book, page_id, volume, page, text, footnotes, prev, next, highlight }))
    }

    /// Stage two's hits in one book (a tab per book): the pages of the book named `book` whose search
    /// form (`pages.search`, the text folded as the query is) has the word, in the book's order, `limit` of them from
    /// the `offset`th, each hit with its context and its place; None when books.db has no such book. The word is
    /// cleaned and folded as the lookup's query is; under 3 letters it is [`Error::TooShort`].
    pub fn book_hits(&self, book: &str, word: &str, offset: u32, limit: u32) -> Result<Option<BookHits>> {
        if !self.has_books() {
            return Err(Error::NoBooks);
        }
        let Some(b) = self.books.values().find(|b| b.name == book) else { return Ok(None) };
        let query = text::query(word);
        let folded = text::search_form(&query);
        if folded.chars().filter(|c| !c.is_whitespace()).count() < MIN_LETTERS {
            return Err(Error::TooShort(query));
        }
        let phrase = text::fts_phrase(&folded);
        // the book's span of FTS rowids, in its order (a book without pages: none)
        let (first, last) = self.page_spans.get(&b.id).map_or((1, 0), |span| (*span.start(), *span.end()));
        let pages: i64 = self
            .conn
            .prepare_cached("SELECT count(*) FROM bk.pages_fts WHERE pages_fts MATCH ?1 AND rowid BETWEEN ?2 AND ?3")?
            .query_row(params![phrase, first, last], |r| r.get(0))?;
        let mut st = self.conn.prepare_cached(
            "SELECT p.page_id, p.volume, p.page, p.text
               FROM (SELECT rowid AS r FROM bk.pages_fts WHERE pages_fts MATCH ?1 AND rowid BETWEEN ?2 AND ?3
                      ORDER BY rowid LIMIT ?4 OFFSET ?5) w
               JOIN bk.pages p ON p.rowid_ = w.r ORDER BY w.r",
        )?;
        let mut rows = st.query(params![phrase, first, last, limit, offset])?;
        let mut hits = Vec::new();
        while let Some(r) = rows.next()? {
            let (page_id, volume, page, text): (i64, String, String, String) =
                (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?);
            for (a, z) in find_folded(&text, &folded) {
                hits.push(hit(&text, a, z, page_id, &volume, &page)?);
            }
        }
        Ok(Some(BookHits { book: self.book_ref(b.id)?, query, folded, pages, offset, limit, hits }))
    }
}

/// The part of the quote at `q` on the page `page_id` whose text is `text`: from `start_b` on its first page, to
/// `end_b` on its last (a quote runs over two pages at most in the db); none when the page is neither.
fn highlight(text: &str, page_id: i64, q: QuotePlace) -> Result<Option<Span>> {
    let len = i64::try_from(text.len()).map_err(|e| Error::Schema(e.to_string()))?;
    let (start_b, end_b) = match (page_id == q.quote_page, page_id == q.end_page) {
        (true, true) => (q.start_b, q.end_b),
        (true, false) => (q.start_b, len),
        (false, true) => (0, q.end_b),
        (false, false) => return Ok(None),
    };
    let on_boundary = |b: i64| usize::try_from(b).is_ok_and(|b| text.is_char_boundary(b));
    if !(0 <= start_b && start_b <= end_b && end_b <= len && on_boundary(start_b) && on_boundary(end_b)) {
        return Err(Error::BadPlace(format!("{start_b}..{end_b} is not a place on page {page_id} ({len} bytes)")));
    }
    Ok(Some(Span { start_b, end_b }))
}

/// The hit `a..b` of `text` with up to [`CONTEXT_CHARS`] characters on each side, each with its marks.
fn hit(text: &str, a: usize, b: usize, page_id: i64, volume: &str, page: &str) -> Result<Hit> {
    let slice =
        |x: usize, y: usize| text.get(x..y).map(str::to_string).ok_or_else(|| Error::Schema(format!("{x}..{y}")));
    let letters = |s: &str| s.char_indices().filter(|&(_, c)| !is_mark(c)).map(|(i, _)| i).collect::<Vec<_>>();
    let before = letters(text.get(..a).unwrap_or_default());
    let from = before.len().checked_sub(CONTEXT_CHARS).and_then(|i| before.get(i)).copied().unwrap_or(0);
    let to = letters(text.get(b..).unwrap_or_default()).get(CONTEXT_CHARS).map_or(text.len(), |i| b + i);
    let byte = |x: usize| i64::try_from(x).map_err(|e| Error::Schema(e.to_string()));
    Ok(Hit {
        page_id,
        volume: volume.to_string(),
        page: page.to_string(),
        span: Span { start_b: byte(a)?, end_b: byte(b)? },
        before: slice(from, a)?,
        text: slice(a, b)?,
        after: slice(b, to)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(quote_page: i64, start_b: i64, end_page: i64, end_b: i64) -> QuotePlace {
        QuotePlace { quote_page, start_b, end_page, end_b }
    }

    // the quote's part on each page: all of it on one page; over two pages, from its start to the end of
    // the first, from the top of the second to its end; none on another page; a place off the text is refused
    #[test]
    fn d1_the_quotes_place_on_each_page() {
        let text = "أبجد هوز";
        let span = |s, e| Some(Span { start_b: s, end_b: e });
        assert_eq!(highlight(text, 1, place(1, 2, 1, 8)).unwrap(), span(2, 8));
        assert_eq!(highlight(text, 1, place(1, 9, 2, 4)).unwrap(), span(9, 15));
        assert_eq!(highlight(text, 2, place(1, 9, 2, 4)).unwrap(), span(0, 4));
        assert_eq!(highlight(text, 3, place(1, 9, 2, 4)).unwrap(), None);
        for bad in [place(1, 1, 1, 4), place(1, 4, 1, 2), place(1, 0, 1, 99), place(1, -2, 1, 2), place(2, 0, 1, 3)] {
            assert!(matches!(highlight(text, 1, bad), Err(Error::BadPlace(_))), "{bad:?}");
        }
    }

    // a hit's context is up to 40 letters on each side, each with its marks, the whole text when shorter
    #[test]
    fn d2_a_hits_context_is_forty_letters_each_side() {
        let text = format!("{}كلمة{}", "ب".repeat(50), "ت".repeat(50));
        let (a, b) = (100, 108);
        let h = hit(&text, a, b, 7, "1", "2").unwrap();
        assert_eq!((h.before.chars().count(), h.text.as_str(), h.after.chars().count()), (40, "كلمة", 40));
        assert_eq!(h.span, Span { start_b: 100, end_b: 108 });
        let text = format!("{}كلمة{}", "بَ".repeat(50), "تُ".repeat(50));
        let (a, b) = (200, 208);
        let h = hit(&text, a, b, 7, "1", "2").unwrap();
        assert_eq!((h.before, h.text.as_str(), h.after), ("بَ".repeat(40), "كلمة", "تُ".repeat(40)));
        let h = hit("أ كلمة ب", 3, 11, 7, "1", "2").unwrap();
        assert_eq!((h.before.as_str(), h.text.as_str(), h.after.as_str()), ("أ ", "كلمة", " ب"));
    }
}
