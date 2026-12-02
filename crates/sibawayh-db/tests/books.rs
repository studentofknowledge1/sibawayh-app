//! A reference opens its page, the quote's place on it, and stage two gives the word's hits in the books: on the
//! committed test db in every run, and the full-data suite (`cargo test -- --ignored --test-threads=2`) on the real
//! dbs in ../../data, skipped with a message when they are absent.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use std::path::PathBuf;
use std::time::Instant;

use sibawayh_db::lookup::{BookPages, Quote};
use sibawayh_db::text::fold;
use sibawayh_db::{Kind, Lexicon, QuotePlace, Stage};

fn open(dir: &str) -> Option<Lexicon> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").join(dir);
    if !dir.join("lexicon.db").exists() {
        eprintln!("skipped: no {}/lexicon.db", dir.display());
        return None;
    }
    Some(Lexicon::open_dir(&dir).unwrap())
}

fn testdb() -> Lexicon {
    open("testdata").unwrap()
}

fn place(q: &Quote) -> QuotePlace {
    QuotePlace { quote_page: q.page_id, start_b: q.start_b, end_page: q.end_page, end_b: q.end_b }
}

/// The quote of every reference of the root meaning and the matched words of `word`'s first item.
fn quotes(lex: &Lexicon, word: &str) -> Vec<Quote> {
    let r = lex.lookup(word).unwrap();
    let i = &r.items[0];
    let branches = i.root_meanings.iter().chain(&i.meanings).chain(i.matched_words.iter().flat_map(|w| &w.meanings));
    branches.flat_map(|b| &b.references).map(|r| r.quote.clone()).collect()
}

// a reference opens its page: the book, the printed volume and page the reference shows, the text,
// and the quote's place on it, which is the quote byte for byte (كتب's root meaning, Maqāyīs 5/158)
#[test]
fn d1_a_reference_opens_its_page_with_the_quote_in_place() {
    let lex = testdb();
    let q = quotes(&lex, "كتب").into_iter().next().unwrap();
    let p = lex.book_page(&q.book.name, q.page_id, Some(place(&q))).unwrap().unwrap();
    assert_eq!((p.book.name.as_str(), p.volume.as_str(), p.page.as_str()), ("maqayis", "5", "158"));
    assert_eq!((Some(p.volume.clone()), Some(p.page.clone())), (q.volume.clone(), q.page.clone()));
    let s = p.highlight.unwrap();
    assert_eq!(&p.text[s.start_b as usize..s.end_b as usize], q.text);
    // with no quote, the same page and no highlight
    let bare = lex.book_page(&q.book.name, q.page_id, None).unwrap().unwrap();
    assert_eq!((bare.text, bare.highlight), (p.text, None));
    // a book or a page books.db does not have is none
    assert_eq!(lex.book_page("nosuchbook", q.page_id, None).unwrap(), None);
    assert_eq!(lex.book_page(&q.book.name, -1, None).unwrap(), None);
}

// previous and next turn the book: the next page's previous is this page, as far as the test db holds the book
#[test]
fn d1_previous_and_next_turn_the_book() {
    let lex = testdb();
    for q in quotes(&lex, "فتح") {
        let p = lex.book_page(&q.book.name, q.page_id, None).unwrap().unwrap();
        for (next, back) in [(p.next, true), (p.prev, false)] {
            let Some(id) = next else { continue };
            if let Some(n) = lex.book_page(&q.book.name, id, None).unwrap() {
                assert_eq!(if back { n.prev } else { n.next }, Some(p.page_id), "{} {}", q.book.name, p.page_id);
            }
        }
    }
}

// a quote over two pages is highlighted on each: from its start to the end of the first page, from the top of
// the second to its end (al-Ṣiḥāḥ, إذا: «اسمٌ يدلٌ على زمان مستقبل، ولم / تستعمل إلا مضافةً إلى جملة»); a place off
// the page's characters is an error (another page, nothing: books.rs `d1_the_quotes_place_on_each_page`)
#[test]
fn d1_a_quote_over_two_pages_is_highlighted_on_each() {
    let lex = testdb();
    let q = quotes(&lex, "إذا").into_iter().find(|q| q.end_page != q.page_id).unwrap();
    let first = lex.book_page(&q.book.name, q.page_id, Some(place(&q))).unwrap().unwrap();
    let second = lex.book_page(&q.book.name, q.end_page, Some(place(&q))).unwrap().unwrap();
    assert_eq!(first.next, Some(q.end_page));
    let (a, b) = (first.highlight.unwrap(), second.highlight.unwrap());
    assert_eq!((a.end_b as usize, b.start_b), (first.text.len(), 0));
    let (part1, part2) = (&first.text[a.start_b as usize..], &second.text[..b.end_b as usize]);
    assert!(q.text.starts_with(part1.trim_end()) && q.text.ends_with(part2.trim_start()), "{part1} / {part2}");
    let bad = QuotePlace { start_b: q.start_b + 1, ..place(&q) };
    assert!(matches!(lex.book_page(&q.book.name, q.page_id, Some(bad)), Err(sibawayh_db::Error::BadPlace(_))));
}

/// Every book of the lookup's stage two opened as its tab, window by window of `limit` pages: every hit is where it
/// says (its text is the page's bytes at its place, folds to the query, sits between its context), every page the
/// lookup counted has a hit, in the book's order; the hits.
fn check_hits(lex: &Lexicon, books: &[BookPages], word: &str, limit: u32) -> usize {
    let mut hits = 0;
    for b in books {
        let mut pages: Vec<i64> = Vec::new();
        let mut offset = 0;
        loop {
            let w = lex.book_hits(&b.book, word, offset, limit).unwrap().unwrap();
            assert_eq!((w.book.name.as_str(), w.pages, w.offset), (b.book.as_str(), b.pages, offset));
            if w.hits.is_empty() {
                break;
            }
            for h in &w.hits {
                let p = lex.book_page(&b.book, h.page_id, None).unwrap().unwrap();
                assert_eq!((p.volume.as_str(), p.page.as_str()), (h.volume.as_str(), h.page.as_str()));
                let (s, e) = (h.span.start_b as usize, h.span.end_b as usize);
                assert_eq!(&p.text[s..e], h.text);
                assert_eq!(fold(&h.text), w.folded, "{}", h.text);
                assert!(p.text[..s].ends_with(&h.before) && p.text[e..].starts_with(&h.after));
                let letters = |s: &str| s.chars().filter(|c| !fold(&c.to_string()).is_empty()).count();
                assert!(letters(&h.before) <= 40 && letters(&h.after) <= 40);
                assert!(h.before.chars().next().is_none_or(|c| !fold(&c.to_string()).is_empty()), "{}", h.before);
                if pages.last() != Some(&h.page_id) {
                    assert!(!pages.contains(&h.page_id), "{}: page {} twice", b.book, h.page_id);
                    pages.push(h.page_id);
                }
            }
            hits += w.hits.len();
            offset += limit;
        }
        assert_eq!(pages.len() as i64, b.pages, "{}: every page counted has a hit", b.book);
    }
    hits
}

// تحتاج is not in the lexicon; the lookup's stage two names the books that use it (Lisān's among them),
// a tab each, and each tab gives its hits, each in its context with its place on the page, in the book's order,
// a window of pages at a time; with marks, the same
#[test]
fn d2_a_word_only_the_books_use_has_its_hits_by_book_in_context() {
    let lex = testdb();
    let r = lex.lookup("تحتاج").unwrap();
    assert_eq!((r.stage, r.items.len()), (Stage::Books, 0));
    assert!(r.books.iter().any(|b| b.book == "lisan"), "{:?}", r.books.iter().map(|b| &b.book).collect::<Vec<_>>());
    // a gharib book of books.db uses it too, and is not a tab
    assert!(r.books.iter().all(|b| b.book != "zajjaj-maani"));
    assert!(lex.book_hits("zajjaj-maani", "تحتاج", 0, 100).unwrap().is_none());
    let hits = check_hits(&lex, &r.books, "تحتاج", 2);
    assert_eq!(check_hits(&lex, &r.books, "تَحْتَاجُ", 100), hits);
    assert!(hits >= r.books.len());
    let lisan = lex.book_hits("lisan", "تحتاج", 0, 100).unwrap().unwrap();
    assert_eq!((lisan.query.as_str(), lisan.folded.as_str(), lisan.limit), ("تحتاج", "تحتاج", 100));
    assert!(lisan.hits.iter().any(|h| h.text == "تَحْتاجَ"), "as Lisān writes it");
    // a book books.db does not have is none; past the last page, no hit
    assert_eq!(lex.book_hits("nosuchbook", "تحتاج", 0, 10).unwrap(), None);
    assert!(lex.book_hits("lisan", "تحتاج", 10_000, 10).unwrap().unwrap().hits.is_empty());
}

// single letters typed with spaces reach stage two joined, in the lookup and in a book's hits
#[test]
fn d2_spaced_letters_reach_stage_two_joined() {
    let lex = testdb();
    let (joined, spaced) = (lex.lookup("تحتاج").unwrap(), lex.lookup("ت ح ت ا ج").unwrap());
    assert_eq!((spaced.stage, spaced.folded.as_str()), (Stage::Books, "تحتاج"));
    assert_eq!(spaced.books, joined.books);
    let (joined, spaced) = (
        lex.book_hits("lisan", "تحتاج", 0, 100).unwrap().unwrap(),
        lex.book_hits("lisan", "ت ح ت ا ج", 0, 100).unwrap().unwrap(),
    );
    assert_eq!((spaced.query.as_str(), spaced.folded.as_str()), ("ت ح ت ا ج", "تحتاج"));
    assert_eq!((spaced.pages, spaced.hits), (joined.pages, joined.hits));
}

// the counts and the windows read each book's pages by its span of FTS rowids, in its order; a books.db where a
// book's rowids do not rise with its order, or two books' spans overlap, is refused at open, never miscounted
#[test]
fn d2_a_book_whose_rowids_are_out_of_order_or_overlap_is_refused() {
    // the first two pages (in order) of `book`, and the last of book 1, by rowid_
    let sql = "SELECT (SELECT rowid_ FROM pages WHERE book = ?1 ORDER BY ord LIMIT 1),
                      (SELECT rowid_ FROM pages WHERE book = ?1 ORDER BY ord LIMIT 1 OFFSET 1),
                      (SELECT max(rowid_) FROM pages WHERE book = 1)";
    for (book, what) in [(1, "not in its order"), (2, "overlap")] {
        let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata");
        let dir = tempfile::tempdir().unwrap();
        for f in ["lexicon.db", "books.db"] {
            std::fs::copy(src.join(f), dir.path().join(f)).unwrap();
        }
        let c = rusqlite::Connection::open(dir.path().join("books.db")).unwrap();
        let (a, b, end1): (i64, i64, i64) =
            c.query_row(sql, [book], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
        let set = |from: i64, to: i64| c.execute("UPDATE pages SET rowid_ = ?2 WHERE rowid_ = ?1", [from, to]).unwrap();
        if book == 1 {
            // its first two pages trade their rowids
            set(a, -1);
            set(b, a);
            set(-1, b);
        } else {
            // book 2's first page takes a rowid within book 1's span
            set(end1, -1);
            set(a, end1);
            set(-1, a);
        }
        drop(c);
        let open = Lexicon::open_dir(dir.path());
        assert!(matches!(&open, Err(sibawayh_db::Error::Schema(m)) if m.contains(what)), "{what}: {:?}", open.err());
    }
    assert!(Lexicon::open_dir(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata")).is_ok());
}

// stage two never runs when stage one found something; a word under 3 letters is too short, in the lookup and
// in a book's hits
#[test]
fn d2_stage_two_only_when_the_lexicon_has_nothing_and_never_too_short() {
    let lex = testdb();
    let r = lex.lookup("كتب").unwrap();
    assert_eq!((r.stage, r.books.is_empty()), (Stage::Lexicon, true));
    assert_eq!(r.items[0].kind, Kind::Root);
    let r = lex.lookup("تح").unwrap();
    assert_eq!((r.stage, r.books.is_empty()), (Stage::TooShort, true));
    assert!(matches!(lex.book_hits("lisan", " تَحْ ", 0, 10), Err(sibawayh_db::Error::TooShort(q)) if q == "تَحْ"));
}

// on the full data: every one-page quote the lookups of كتب, عرض and فتح show opens its page with the quote in
// place; the largest page of books.db opens within the budget (a book page under 100 ms, in release);
// تحتاج's hits are where they say; its lookup, يتها's (thousands of pages) and يتها's largest tab's first window are
// each within the lookup's budget (under 100 ms); the times are printed
#[test]
#[ignore = "full-data suite"]
fn d1_d2_full_data_pages_and_hits_within_budget() {
    let start = Instant::now();
    let Some(lex) = open("data") else { return };
    println!("open in {:.0} ms", start.elapsed().as_secs_f64() * 1000.0);
    let mut n = 0;
    for w in ["كتب", "عرض", "فتح"] {
        for q in quotes(&lex, w) {
            let p = lex.book_page(&q.book.name, q.page_id, Some(place(&q))).unwrap().unwrap();
            let s = p.highlight.unwrap();
            if q.end_page == q.page_id {
                assert_eq!(&p.text[s.start_b as usize..s.end_b as usize], q.text);
                n += 1;
            }
        }
    }
    println!("D1: {n} quotes in place");
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/books.db");
    let conn = rusqlite::Connection::open_with_flags(
        format!("file:{}?mode=ro&immutable=1", path.display()),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI,
    )
    .unwrap();
    let lexicon = path.with_file_name("lexicon.db");
    conn.execute("ATTACH ?1 AS lex", [format!("file:{}?mode=ro&immutable=1", lexicon.display())]).unwrap();
    let (book, page_id, len): (String, i64, i64) = conn
        .query_row(
            "SELECT b.name, p.page_id, length(CAST(p.text AS BLOB)) FROM pages p JOIN books b ON b.id = p.book
              ORDER BY length(CAST(p.text AS BLOB)) DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    let ms = time(|| assert!(lex.book_page(&book, page_id, None).unwrap().is_some()));
    println!("D1: the largest page ({book} {page_id}, {len} bytes) in {ms:.2} ms");
    let r = lex.lookup("تحتاج").unwrap();
    let hits = check_hits(&lex, &r.books, "تحتاج", 20);
    let pages: i64 = r.books.iter().map(|b| b.pages).sum();
    println!("D2: تحتاج in {} books, {pages} pages, {hits} hits", r.books.len());
    let ms_lookup = time(|| assert_eq!(lex.lookup("تحتاج").unwrap().stage, Stage::Books));
    // يتها (in no word of the lexicon) is on thousands of pages: its lookup and its largest tab's first window
    let r = lex.lookup("يتها").unwrap();
    assert_eq!(r.stage, Stage::Books);
    let big = r.books.iter().max_by_key(|b| b.pages).unwrap();
    let ms_big = time(|| assert!(lex.lookup("يتها").unwrap().books.len() > 10));
    let ms_tab = time(|| assert_eq!(lex.book_hits(&big.book, "يتها", 0, 20).unwrap().unwrap().pages, big.pages));
    let w = lex.book_hits(&big.book, "يتها", 0, 20).unwrap().unwrap();
    let bytes = serde_json::to_vec(&w).unwrap().len();
    println!(
        "D2: lookup تحتاج {ms_lookup:.1} ms; يتها {:.0} pages in {} books, lookup {ms_big:.1} ms, its {} tab ({} pages): \
         20 pages, {} hits, {bytes} bytes in {ms_tab:.1} ms",
        r.books.iter().map(|b| b.pages).sum::<i64>(),
        r.books.len(),
        big.book,
        big.pages,
        w.hits.len()
    );
    // the worst 3-letter words (one trigram, 20,000 pages and more): their lookups and Lisān's first window of تها
    // (ينه, used before, is a word of the lexicon since the attached-particles fix: ينّة, under ينن)
    let mut ms_three = 0.0_f64;
    for w in ["تها", "يها"] {
        let r = lex.lookup(w).unwrap();
        assert_eq!(r.stage, Stage::Books, "{w}");
        // the counts are the pages' own, as books.db joins them, in the lexicon's books
        let mut st = conn
            .prepare(
                "SELECT b.name, count(*) FROM pages_fts JOIN pages p ON p.rowid_ = pages_fts.rowid
                   JOIN books b ON b.id = p.book WHERE pages_fts MATCH ?1
                    AND b.name IN (SELECT name FROM lex.books) GROUP BY p.book ORDER BY p.book",
            )
            .unwrap();
        let joined: Vec<(String, i64)> =
            st.query_map([format!("\"{w}\"")], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect();
        assert_eq!(r.books.iter().map(|b| (b.book.clone(), b.pages)).collect::<Vec<_>>(), joined, "{w}");
        let ms = time(|| assert_eq!(lex.lookup(w).unwrap().books, r.books));
        println!(
            "D2: lookup {w} ({} pages in {} books) in {ms:.1} ms",
            r.books.iter().map(|b| b.pages).sum::<i64>(),
            r.books.len()
        );
        ms_three = ms_three.max(ms);
    }
    let lisan = lex.lookup("تها").unwrap().books.into_iter().find(|b| b.book == "lisan").unwrap();
    let ms = time(|| assert_eq!(lex.book_hits("lisan", "تها", 0, 20).unwrap().unwrap().pages, lisan.pages));
    println!("D2: تها's lisan tab ({} pages), first window in {ms:.1} ms", lisan.pages);
    let ms_lookup = ms_lookup.max(ms_big).max(ms_tab).max(ms_three).max(ms);
    if !cfg!(debug_assertions) {
        assert!(ms < 100.0 && ms_lookup < 100.0, "{ms:.1} ms, {ms_lookup:.1} ms");
    }
}

/// The mean of 5 runs after a warm one, in ms.
fn time(f: impl Fn()) -> f64 {
    f();
    let start = Instant::now();
    for _ in 0..5 {
        f();
    }
    start.elapsed().as_secs_f64() * 1000.0 / 5.0
}

// a hit on a book's first page, next to the book before it, which has the word on its last page: each
// book counts only its own pages, and each window starts and ends inside its book (Lisān's last page, then
// Takmila's first, are neighbours in books.db's rowids)
#[test]
fn d2_a_hit_on_a_books_first_or_last_page_counts_in_its_own_book() {
    let lex = testdb();
    let takmila = lex.book_hits("takmila", "الخليل", 0, 100).unwrap().unwrap();
    assert_eq!(takmila.pages, 1, "only its first page");
    assert!(!takmila.hits.is_empty());
    assert!(takmila.hits.iter().all(|h| h.page_id == 4_965_307), "Takmila's first page");
    let lisan = lex.book_hits("lisan", "الخليل", 0, 100).unwrap().unwrap();
    assert_eq!(lisan.pages, 7, "the test db's Lisān pages using it (5/241 is نور's)");
    assert_eq!(lisan.hits.last().map(|h| h.page_id), Some(1_444_746), "Lisān's last page, its last hit");
    assert!(lisan.hits.iter().all(|h| h.page_id != 4_965_307), "no Takmila page in Lisān's");
    // the last window of Lisān's pages is its last page alone, and the window after it is empty
    let last = lex.book_hits("lisan", "الخليل", 6, 1).unwrap().unwrap();
    assert!(!last.hits.is_empty());
    assert!(last.hits.iter().all(|h| h.page_id == 1_444_746));
    assert!(lex.book_hits("lisan", "الخليل", 7, 1).unwrap().unwrap().hits.is_empty());
    assert!(lex.book_hits("takmila", "الخليل", 1, 1).unwrap().unwrap().hits.is_empty());
}

// the library is every book of books.db in its order, the lexicon's 27 marked as such and the 11 gharib books
// (kind quran-hadith) not; each opens at its first page (a page with no previous one); a gharib book's page opens,
// while the lookups' stage two stays on the 27 (6: d2 tests)
#[test]
fn library_lists_every_book_of_books_db_at_its_first_page() {
    let lex = testdb();
    let library = lex.library().unwrap();
    assert_eq!(library.len(), 38);
    let names: Vec<_> = lex.books().into_iter().map(|b| b.name).collect();
    let ours: Vec<_> = library.iter().filter(|b| b.lexicon).map(|b| b.book.name.clone()).collect();
    assert_eq!(ours, names);
    let gharib: Vec<_> = library.iter().filter(|b| !b.lexicon).collect();
    assert_eq!(gharib.len(), 11);
    assert!(gharib.iter().all(|b| b.kind == "quran-hadith"), "{gharib:?}");
    let mut opened = 0;
    for b in &library {
        let Some(first) = b.first_page else { continue };
        let p = lex.book_page(&b.book.name, first, None).unwrap().unwrap();
        assert_eq!((p.prev, &p.book), (None, &b.book), "{}", b.book.name);
        opened += 1;
    }
    assert!(opened >= 27, "the test db holds pages of 26 of the lexicon's books and a gharib one: {opened}");
}
