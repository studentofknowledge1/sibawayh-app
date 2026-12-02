//! The lookup (stage one, the lexicon; stage two, the books): on the committed test db in every run, and the
//! full-data suite (`cargo test -- --ignored --test-threads=2`) on the real dbs in ../../data (data/SOURCE.md),
//! skipped with a message when they are absent.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

mod alike;

use std::path::PathBuf;
use std::time::Instant;

use sibawayh_db::lookup::{Branch, Exception, Item, MatchedWord, Variant, MAQAYIS};
use sibawayh_db::roots::{DbRoots, RootFinder};
use sibawayh_db::text::{fold, strip};
use sibawayh_db::{keys, Kind, Lexicon, Lookup, QuotePlace, Span, Stage, Via};

fn open(dir: &str) -> Option<Lexicon> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").join(dir);
    if !dir.join("lexicon.db").exists() {
        eprintln!("skipped: no {}/lexicon.db", dir.display());
        return None;
    }
    Some(Lexicon::open_dir(&dir).expect("open the dbs"))
}

/// The committed test db: the same checks in every run.
fn testdb() -> Lexicon {
    open("testdata").unwrap()
}

/// The real dbs.
fn full() -> Option<Lexicon> {
    open("data")
}

/// The lexicon.db in `dir` (testdata or data), read-only, for the counts the tests take from the db itself.
fn lexdb(dir: &str) -> rusqlite::Connection {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").join(dir).join("lexicon.db");
    rusqlite::Connection::open_with_flags(
        format!("file:{}?mode=ro&immutable=1", path.display()),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI,
    )
    .unwrap()
}

/// The quotes of a matched word's meanings, in order.
fn quotes(w: &MatchedWord) -> Vec<&str> {
    w.meanings.iter().flat_map(|b| &b.references).map(|r| r.quote.text.as_str()).collect()
}

/// The matched words of the root `root` in a lookup, written exactly `form`.
fn rows_written<'l>(r: &'l Lookup, root: &str, form: &str) -> Vec<&'l MatchedWord> {
    item(r, Kind::Root, root).matched_words.iter().filter(|w| w.form == form).collect()
}

fn item<'l>(r: &'l Lookup, kind: Kind, display: &str) -> &'l Item {
    r.items.iter().find(|i| i.kind == kind && i.display == display).unwrap_or_else(|| panic!("no {kind:?} {display}"))
}

/// Every reference of every branch slices its page's text to its quote (the highlight) when on one page.
fn check_offsets(lex: &Lexicon, branches: &[Branch]) {
    for r in branches.iter().flat_map(|b| &b.references) {
        let q = &r.quote;
        assert!(q.volume.is_some() && q.page.is_some(), "printed volume and page of «{}»", q.text);
        if q.end_page == q.page_id {
            let p = lex.book_page(&q.book.name, q.page_id, None).unwrap().unwrap();
            assert_eq!(&p.text[q.start_b as usize..q.end_b as usize], q.text);
        }
    }
}

// كتب is the root كتب, its own meaning first (Maqāyīs, with volume and page), and its counts
#[test]
fn b1_ktb_shows_the_root_its_meaning_first_and_its_counts() {
    let lex = testdb();
    let r = lex.lookup("كتب").unwrap();
    assert_eq!(r.stage, Stage::Lexicon);
    let ktb = &r.items[0];
    assert_eq!((ktb.kind, ktb.display.as_str()), (Kind::Root, "كتب"));
    assert_eq!(ktb.id, keys::item_uuid(Some("root"), "كتب"));
    let lead = &ktb.root_meanings[0].references[0].quote;
    assert_eq!(lead.text, "أصلٌ صحيح واحد يدلُّ على جمع شيء إلى شيءٍ");
    assert_eq!(lead.book.name, MAQAYIS);
    assert_eq!((lead.volume.as_deref(), lead.page.as_deref()), (Some("5"), Some("158")));
    check_offsets(&lex, &ktb.root_meanings);
    // 21 books have an entry for it (items.sources says 20)
    assert_eq!(ktb.counts.books, 21);
    // its words are its derivative rows: 412, as in the full db
    assert!(ktb.has_words, "{:?}", ktb.counts);
    assert_eq!(ktb.counts.words, 412);
    assert!(ktb.counts.meanings > ktb.root_meanings.len(), "{:?}", ktb.counts);
}

// the meanings counted are the branches within each row, plus the root's own
#[test]
fn b1_counts_add_the_roots_own_meanings_to_its_rows_branches() {
    let lex = testdb();
    let r = lex.lookup("فتح").unwrap();
    let fth = item(&r, Kind::Root, "فتح");
    let words: usize = fth.matched_words.iter().map(|w| w.meanings.len()).sum();
    assert!(fth.counts.meanings >= words + fth.root_meanings.len(), "{:?}", fth.counts);
    assert_eq!(fth.root_meanings.len(), 1);
}

// single letters typed with spaces are also looked up joined: ك ت ب finds what كتب finds, a
// used root as an unused one (ج ف ق)
#[test]
fn b1_a_root_typed_as_spaced_letters() {
    let lex = testdb();
    let displays = |q: &str| -> Vec<(Kind, String)> {
        lex.lookup(q).unwrap().items.iter().map(|i| (i.kind, i.display.clone())).collect()
    };
    for (spaced, joined) in [("ك ت ب", "كتب"), ("ف ت ح", "فتح"), ("ك  ت  ب", "كتب")] {
        let r = lex.lookup(spaced).unwrap();
        assert_eq!((r.stage, r.items[0].kind, r.items[0].display.as_str()), (Stage::Lexicon, Kind::Root, joined));
        assert_eq!(displays(spaced), displays(joined), "{spaced}");
        assert_eq!(r.items[0].counts, lex.lookup(joined).unwrap().items[0].counts, "{spaced}");
    }
    // the letters of a word, not a word and a letter: كت ب is not كتب
    assert!(lex.lookup("كت ب").unwrap().items.iter().all(|i| i.display != "كتب"));
}

// a root meaning from the review leads like any other (فتح); a root with none (ريح) shows none, only its counts
#[test]
fn b2_review_meaning_leads_and_a_root_with_none_shows_none() {
    let lex = testdb();
    let r = lex.lookup("فتح").unwrap();
    let q = &item(&r, Kind::Root, "فتح").root_meanings[0].references[0].quote;
    assert_eq!(q.text, "الفاء والتاء والحاء أصلٌ صحيح يدلُّ على خلافِ الإغلاق.");
    assert_eq!(q.book.name, MAQAYIS);
    assert!(q.volume.is_some() && q.page.is_some());
    let r = lex.lookup("ريح").unwrap();
    let rih = item(&r, Kind::Root, "ريح");
    assert!(rih.root_meanings.is_empty() && rih.meanings.is_empty());
    assert!(rih.counts.words > 0 && rih.counts.meanings > 0 && rih.counts.books > 0, "{:?}", rih.counts);
}

// a root meaning recorded in several books leads with Maqāyīs, though older books (al-ʿAyn) record it too
#[test]
fn b2_maqayis_leads_the_root_meaning() {
    let lex = testdb();
    let r = lex.lookup("يرر").unwrap();
    let yrr = item(&r, Kind::Root, "يرر");
    let books: Vec<&str> =
        yrr.root_meanings.iter().flat_map(|b| &b.references).map(|r| r.quote.book.name.as_str()).collect();
    assert!(books.len() > 1 && books.contains(&"ayn"), "{books:?}");
    assert_eq!(books[0], MAQAYIS, "{books:?}");
}

// كُتُبٌ finds the root كتب, the form written exactly so first (word_roots) and its row first; كتب finds it too
#[test]
fn b3_with_or_without_marks() {
    let lex = testdb();
    let r = lex.lookup("كُتُبٌ").unwrap();
    let first = &r.items[0];
    assert_eq!((first.display.as_str(), first.via), ("كتب", Via::WordRoots));
    assert_eq!(first.forms[0], "كُتُبٌ");
    assert_eq!(first.matched_words[0].form, "كُتُبٌ");
    assert!(first.matched_words.len() > 1, "the other rows written كتب follow");
    // after the exact ones, the fan's order (tests/api.rs)
    let rest: Vec<&str> = first.matched_words.iter().map(|w| w.form.as_str()).skip_while(|f| *f == "كُتُبٌ").collect();
    assert!(!rest.contains(&"كُتُبٌ"), "{rest:?}");
    assert_eq!(lex.lookup("كتب").unwrap().items[0].display, "كتب");
}

// the lookup searches the word cleaned of what a paste brings (each class is text.rs's test): an invisible mark,
// presentation forms, the punctuation around it; the marks stay
#[test]
fn b3_a_pasted_word_is_cleaned() {
    let lex = testdb();
    for q in ["\u{200F}كتب", "ﻛﺘﺐ", " «كتب»! "] {
        let r = lex.lookup(q).unwrap();
        assert_eq!((r.stage, r.query.as_str(), r.folded.as_str()), (Stage::Lexicon, "كتب", "كتب"), "{q:?}");
        assert_eq!(r.items[0].display, "كتب", "{q:?}");
    }
    assert_eq!(lex.lookup("كُتُبٌ.").unwrap().query, "كُتُبٌ", "the marks stay");
}

// the tatweel is cleaned from the query, so a vowelled word drawn with one is
// the word without it: the same answer, the same row opened (the exact rows compared without it)
#[test]
fn b3_a_tatweel_is_cleaned_from_the_query() {
    let lex = testdb();
    for (drawn, typed) in [("النُّـور", "النُّور"), ("كَـتَبَ", "كَتَبَ"), ("كـتب", "كتب")]
    {
        assert_eq!(lex.lookup(drawn).unwrap(), lex.lookup(typed).unwrap(), "{drawn}");
    }
    let opened = &lex.lookup("النُّـور").unwrap().items[0].matched_words[0];
    assert_eq!((opened.form.as_str(), opened.meanings.len()), ("النُّور", 2), "its row with 2 meanings, not النُّورُ");
}

// typed on a Persian keyboard, ک is ك and ی is ي: کتب finds كتب, ریح finds ريح
#[test]
fn b3_persian_letters_are_the_arabic_ones() {
    let lex = testdb();
    for (persian, root) in [("کتب", "كتب"), ("ریح", "ريح"), ("کُتُبٌ", "كتب")] {
        let r = lex.lookup(persian).unwrap();
        assert_eq!(r.stage, Stage::Lexicon, "{persian}");
        item(&r, Kind::Root, root);
        let arabic = persian.replace('ک', "ك").replace('ی', "ي");
        assert_eq!(r, lex.lookup(&arabic).unwrap(), "{persian} answers as {arabic}");
    }
}

// the item spelled exactly as typed, harakat aside, comes first, the others in their order: ريح before روح,
// whose rows write ريح more often; قلت before قول and قلي, in that order; a query naming no item so (راح, or ابي with
// its hamza left out) keeps the db's order (بوأ not among them: its «أبي» is a misprint)
#[test]
fn b3_the_item_spelled_as_typed_comes_first() {
    let lex = testdb();
    let items = |q: &str| -> Vec<String> { lex.lookup(q).unwrap().items.into_iter().map(|i| i.display).collect() };
    assert_eq!(items("ريح"), ["ريح", "روح"]);
    assert_eq!(items("رِيحٌ")[0], "ريح", "harakat aside");
    assert_eq!(items("قلت"), ["قلت", "قول", "قلي"]);
    assert_eq!(items("راح"), ["روح", "ريح"]);
    assert_eq!(items("ابي"), ["أبو", "أبي"]);
    assert_eq!(items("أبي"), ["أبي", "أبو"]);
}

/// The displays of a lookup's items, in order.
fn displays(r: &Lookup) -> Vec<&str> {
    r.items.iter().map(|i| i.display.as_str()).collect()
}

/// The misprint rule as the tests state it, on its own: the row `d` is flagged as a misprint and another
/// item's row that is no misprint writes its letters.
const MISPRINT_OF_ANOTHER_WORD: &str = "(d.misprint = 1 AND EXISTS (SELECT 1 FROM derivatives o
    WHERE o.folded = d.folded AND o.item <> d.item AND o.misprint = 0))";

/// The rows in `dir`'s lexicon.db the misprint rule keeps the search from, by `derivatives.id`.
fn misprints_of_another_word(dir: &str) -> Vec<(i64, String, String)> {
    lexdb(dir)
        .prepare(&format!(
            "SELECT d.id, i.display, d.form FROM derivatives d JOIN items i ON i.id = d.item
              WHERE {MISPRINT_OF_ANOTHER_WORD} ORDER BY d.id"
        ))
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

// (the search follows the misprint rule): a row the db flags as a misprint is not found by its printed
// letters where another item's row writes them as no misprint: on the test db بوأ's «أبي» (for أَبِئْ) and «أبا», and
// روح's «ترح». أبي and أبا find أبو and أبي, never بوأ, with or without marks, typed with a particle too; ترح finds
// ترح only; the rows stay in بوأ's words with their flag. A misprint no other item writes is still found by it: والكبة
// finds كتب
#[test]
fn b4_a_misprint_of_another_items_word_is_not_found_by_its_letters() {
    let lex = testdb();
    let rows = misprints_of_another_word("testdata");
    let got: Vec<(i64, &str, &str)> = rows.iter().map(|(id, i, f)| (*id, i.as_str(), f.as_str())).collect();
    assert_eq!(got, [(342, "بوأ", "أبا"), (69912, "بوأ", "أبي"), (313959, "روح", "ترح")]);
    for q in ["أبي", "ابي", "أبا", "ابا", "أَبَا", "فأبي", "وأبا"] {
        let r = lex.lookup(q).unwrap();
        assert!(!displays(&r).is_empty() && !displays(&r).contains(&"بوأ"), "{q}: {:?}", displays(&r));
    }
    assert_eq!(lex.lookup("فأبي").unwrap().found_as.as_deref(), Some("أبي"));
    assert_eq!(displays(&lex.lookup("ترح").unwrap()), ["ترح"]);
    // in its root's words, flagged, as before
    let bwa = item(&lex.lookup("بوأ").unwrap(), Kind::Root, "بوأ").counts.words;
    let n: i64 =
        lexdb("testdata").query_row("SELECT count(*) FROM derivatives WHERE item = 987", [], |r| r.get(0)).unwrap();
    assert_eq!(i64::try_from(bwa).unwrap(), n);
    let r = lex.lookup("والكبة").unwrap();
    assert!(rows_written(&r, "كتب", "والكبة")[0].misprint);
}

/// In a copy of the test db, flags the rows `ids` as misprints, as the db flags one.
fn flag_misprints(dir: &tempfile::TempDir, ids: &[i64]) {
    let c = rusqlite::Connection::open(dir.path().join("lexicon.db")).unwrap();
    for id in ids {
        assert_eq!(c.execute("UPDATE derivatives SET misprint = 1 WHERE id = ?1", [id]).unwrap(), 1);
    }
}

// a misprint of another item's word is not marked among its root's words, even beside a row of its
// root written alike that is no misprint, and the vowelled form (`word_roots`) does not find its root through it: in a
// copy of the test db where أبو's row 2431 «أبي» and its two rows «أَبِي» (4818, 31713) are misprints (أبي writes
// both), أبي marks أبو's other two «أبي» only, and أَبِي finds أبو by its folded letters only, none of its «أَبِي» marked
#[test]
fn b4_a_misprint_of_another_items_word_beside_a_sound_row_is_not_marked() {
    let r = testdb().lookup("أبي").unwrap();
    assert_eq!(rows_written(&r, "أبو", "أبي").len(), 3);
    let r = testdb().lookup("أَبِي").unwrap();
    assert_eq!((item(&r, Kind::Root, "أبو").via, rows_written(&r, "أبو", "أَبِي").len()), (Via::WordRoots, 2));
    let dir = testdb_copy();
    flag_misprints(&dir, &[2431, 4818, 31713]);
    let lex = Lexicon::open_dir(dir.path()).unwrap();
    let r = lex.lookup("أبي").unwrap();
    let marked = rows_written(&r, "أبو", "أبي");
    assert_eq!(marked.len(), 2);
    assert!(marked.iter().all(|w| !w.misprint));
    let r = lex.lookup("أَبِي").unwrap();
    let abw = item(&r, Kind::Root, "أبو");
    assert_eq!(abw.via, Via::Derivative);
    assert!(abw.matched_words.iter().all(|w| !w.misprint && w.form != "أَبِي"), "{:?}", abw.matched_words);
}

/// راح's proofs whose quote its page writes with harakat after it (form, root, book, those harakat): highlighted with
/// them
const EXTENDED: [(&str, &str, &str, &str); 3] =
    [("راح", "روح", "sihah", "\u{064F}"), ("راح", "ريح", "ayn", "\u{064C}"), ("رَاح", "ريح", "tahdhib", "\u{064E}")];

// راح shows روح and ريح, each with the word's meanings there and the flag naming both: under either, each
// form listed under two roots has the proof of each (book, page, quote) with the root it places the form under, روح
// then ريح (the db's order, the item itself not moved first), the forms in the matched forms' order
#[test]
fn b4_rah_under_two_roots_with_the_proof() {
    let lex = testdb();
    let r = lex.lookup("راح").unwrap();
    for root in ["روح", "ريح"] {
        let i = item(&r, Kind::Root, root);
        assert!(i.exception, "{root}");
        let proofs: Vec<(&str, &str, &str, i64)> =
            i.exceptions.iter().map(|e| (e.form.as_str(), e.root.as_str(), e.book.name.as_str(), e.page_id)).collect();
        let rah: Vec<_> = proofs.iter().filter(|p| p.0 == "راح").copied().collect();
        assert_eq!(rah, [("راح", "روح", "sihah", 5_661_212), ("راح", "ريح", "ayn", 1_430_644)], "{root}");
        // seven of its matched forms are under both, each with its two proofs
        assert_eq!(proofs.len(), 14, "{root}: {proofs:?}");
        for pair in proofs.chunks(2) {
            assert_eq!((pair[0].0, pair[0].1, pair[1].1), (pair[1].0, "روح", "ريح"), "{root}");
        }
        let forms: Vec<&str> = proofs.iter().step_by(2).map(|p| p.0).collect();
        let matched: Vec<&str> = i.forms.iter().map(String::as_str).filter(|f| forms.contains(f)).collect();
        assert_eq!(forms, matched, "{root}: in the matched forms' order");
        let mut extended = Vec::new();
        for e in &i.exceptions {
            assert_eq!(e.quote.as_deref(), Some(e.form.as_str()), "{root}: the db quotes the form");
            assert!(e.volume.is_some() && e.page.is_some(), "{root}: {e:?}");
            // the root by the UUID it carries in this lookup; the page opens with the quote highlighted
            assert_eq!(e.root_id, item(&r, Kind::Root, &e.root).id, "{root}: {e:?}");
            let marks = opens_highlighted(&lex, e);
            if !marks.is_empty() {
                extended.push((e.form.as_str(), e.root.as_str(), e.book.name.as_str(), marks));
            }
        }
        // a quote written with fewer harakat than its page ends after the page's: al-ʿAyn's «راح» in «راحٌ»
        assert_eq!(extended, EXTENDED.map(|(f, r, b, m)| (f, r, b, m.to_string())), "{root}");
        assert!(i.matched_words.iter().any(|w| !w.meanings.is_empty()), "{root}: the word's meanings there");
        for w in &i.matched_words {
            check_offsets(&lex, &w.meanings);
        }
    }
    assert_eq!(item(&r, Kind::Root, "روح").exceptions, item(&r, Kind::Root, "ريح").exceptions, "the same under both");
    // the words shown are the rows written راح, never روح or ريح, and the meanings of روح's rows («أي أحياه الله»,
    // «طيب نسيم») are not shown as راح's
    for root in ["روح", "ريح"] {
        for w in &item(&r, Kind::Root, root).matched_words {
            assert_eq!(fold(&w.form), "راح", "{root}");
            let quotes: Vec<&str> =
                w.meanings.iter().flat_map(|b| &b.references).map(|r| r.quote.text.as_str()).collect();
            for q in ["أي أحياه الله", "طيب نسيم"] {
                assert!(!quotes.iter().any(|t| t.contains(q)), "{root}: {q} is not a meaning of راح: {quotes:?}");
            }
        }
    }
}

// a proof names its item by the UUID the item carries in a lookup (`root_id`), whatever its kind: إذَنْ, which
// the test db lists under the particle إذا alone, gives the particle's (two items shown alike, as متى's root and
// particle, have two: the full data)
#[test]
fn b4_a_proofs_item_is_named_by_its_uuid_whatever_its_kind() {
    let r = testdb().lookup("إذَنْ").unwrap();
    let i = item(&r, Kind::Particle, "إذا");
    let got: Vec<(&str, uuid::Uuid)> = i.exceptions.iter().map(|e| (e.root.as_str(), e.root_id)).collect();
    assert_eq!(got, [("إذا", i.id)]);
    assert_eq!(i.id, keys::item_uuid(Some("particle"), "إذا"));
}

/// A copy of the test db (lexicon.db and books.db) in a new temporary directory, for a test to change.
fn testdb_copy() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for f in ["lexicon.db", "books.db"] {
        std::fs::copy(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata").join(f), dir.path().join(f))
            .unwrap();
    }
    dir
}

/// In a copy of the test db, sets the proof that ريح has راح (`word_roots.proof`, JSON).
fn prove_rah_under_rih(dir: &tempfile::TempDir, proof: &str) {
    let c = rusqlite::Connection::open(dir.path().join("lexicon.db")).unwrap();
    let sql = "UPDATE word_roots SET proof = ?1
                WHERE form = 'راح' AND item = (SELECT id FROM items WHERE grp = 'root' AND display = 'ريح')";
    assert_eq!(c.execute(sql, [proof]).unwrap(), 1);
}

/// A proof's place opens its page with its quote highlighted (the form where it records none), as a reference's does:
/// `GET /v1/books/{book}/pages/{page}` with that place; the highlight is the quote as written, then
/// the harakat right after it on the page (U+064B-065F, U+0670), if any. Returns them.
fn opens_highlighted(lex: &Lexicon, e: &Exception) -> String {
    let (Some(start_b), Some(end_b), Some(end_page)) = (e.start_b, e.end_b, e.end_page) else {
        panic!("no place: {e:?}")
    };
    assert_eq!(end_page, e.page_id, "{e:?}");
    let place = QuotePlace { quote_page: e.page_id, start_b, end_page, end_b };
    let page = lex.book_page(&e.book.name, e.page_id, Some(place)).unwrap().unwrap();
    assert_eq!(page.highlight, Some(Span { start_b, end_b }), "{e:?}");
    let marks = page.text[start_b as usize..end_b as usize].strip_prefix(e.quote.as_deref().unwrap_or(&e.form));
    let marks = marks.unwrap_or_else(|| panic!("not the quote: {e:?}"));
    assert!(marks.chars().all(|c| matches!(c, '\u{064B}'..='\u{065F}' | '\u{0670}')), "{e:?}: {marks:?}");
    marks.to_string()
}

// a proof in one of books.db's gharib books, which the db names by its Shamela id (`shamela:<id>`, no quote: 12
// proofs on the full data), is listed like the others, its book named from books.db, its page there; until 2026-11-30
// such a proof failed the whole lookup (آل, هلم, فل…). A proof naming no book at all is a schema error
#[test]
fn b4_a_proof_in_a_gharib_book_is_listed_with_its_book() {
    let dir = testdb_copy();
    // page 842178 of al-Zajjāj's معاني القرآن وإعرابه (Shamela 858), the one page of it in the test books.db
    prove_rah_under_rih(&dir, r#"{"book":"shamela:858","page":842178,"quote":null}"#);
    let r = Lexicon::open_dir(dir.path()).unwrap().lookup("راح").unwrap();
    for root in ["روح", "ريح"] {
        let i = item(&r, Kind::Root, root);
        let rah: Vec<_> = i.exceptions.iter().filter(|e| e.form == "راح").collect();
        assert_eq!(rah.iter().map(|e| e.root.as_str()).collect::<Vec<_>>(), ["روح", "ريح"], "{root}");
        let (sihah, gharib) = (rah[0], rah[1]);
        assert_eq!((sihah.book.name.as_str(), sihah.quote.as_deref()), ("sihah", Some("راح")));
        let b = &gharib.book;
        assert_eq!(
            (b.name.as_str(), b.title.as_str(), b.author.as_str()),
            ("zajjaj-maani", "معاني القرآن وإعرابه", "الزجاج")
        );
        assert_eq!(
            (gharib.page_id, gharib.volume.as_deref(), gharib.page.as_deref()),
            (842_178, Some("1"), Some("381"))
        );
        assert_eq!(gharib.quote, None, "{root}: the db records no quote");
        let place = (gharib.end_page, gharib.start_b, gharib.end_b);
        assert_eq!(place, (None, None, None), "{root}: the page has no راح");
    }
    prove_rah_under_rih(&dir, r#"{"book":"nowhere","page":1,"quote":"راح"}"#);
    let r = Lexicon::open_dir(dir.path()).unwrap().lookup("راح");
    assert!(matches!(&r, Err(sibawayh_db::Error::Schema(m)) if m.contains("nowhere")), "{r:?}");
}

// a proof's place is looked for on its own page only, as written: with no quote, its form is (راح on
// al-ʿAyn's page, where the quote was, 1316..1324: «راحٌ», its tanwin after it taken); a quote the page does not have,
// or an empty one, has no place, its three fields null
#[test]
fn b4_a_proofs_place_is_its_quote_or_its_form_on_its_page_or_none() {
    let dir = testdb_copy();
    let rah_under_rih = |proof: &str| -> (Lexicon, Exception) {
        prove_rah_under_rih(&dir, proof);
        let lex = Lexicon::open_dir(dir.path()).unwrap();
        let r = lex.lookup("راح").unwrap();
        let e = item(&r, Kind::Root, "ريح").exceptions.iter().find(|e| e.form == "راح" && e.root == "ريح").cloned();
        (lex, e.unwrap())
    };
    let (lex, e) = rah_under_rih(r#"{"book":"ayn","page":1430644,"quote":null}"#);
    assert_eq!((e.quote.as_deref(), e.end_page, e.start_b, e.end_b), (None, Some(1_430_644), Some(1_316), Some(1_324)));
    assert_eq!(opens_highlighted(&lex, &e), "\u{064C}");
    for quote in [r#""ززززز""#, r#""""#] {
        let (_, e) = rah_under_rih(&format!(r#"{{"book":"ayn","page":1430644,"quote":{quote}}}"#));
        assert_eq!((e.end_page, e.start_b, e.end_b), (None, None, None), "{quote}");
        assert_eq!((e.page_id, e.page.as_deref()), (1_430_644, Some("292")), "{quote}: its page all the same");
    }
}

/// An entry as (book, heading, first page).
type EntryAt<'l> = (&'l str, &'l str, i64);

/// Each variant's spelling and its entries.
fn variant_entries(i: &Item) -> Vec<(&str, Vec<EntryAt<'_>>)> {
    fn entries(v: &Variant) -> Vec<EntryAt<'_>> {
        v.entries.iter().map(|e| (e.book.name.as_str(), e.heading.as_str(), e.page_id)).collect()
    }
    i.variants.iter().map(|v| (v.spelling.as_str(), entries(v))).collect()
}

// أبو shows its other spellings beside it, each with its books named (`sources`, in `books`' order) and where
// they write it so (`entries`: the item's own entries in those books headed exactly as the variant, by book as the
// item's entries are): ءبو in al-Miṣbāḥ «(ء ب و) :», أبا in its eight books; searching ءبو leads to أبو; كتب has none
#[test]
fn b5_weak_variant_beside_its_root_and_leading_to_it() {
    let lex = testdb();
    let r = lex.lookup("أبو").unwrap();
    let abw = item(&r, Kind::Root, "أبو");
    assert_eq!(
        variant_entries(abw),
        [
            ("ءبو", vec![("misbah", "(ء ب و) :", 3_757_799)]),
            (
                "أبا",
                vec![
                    ("jamhara", "أَبَا", 2_328_062),
                    ("tahdhib", "أَبَا", 2_327_806),
                    ("sihah", "[أبا]", 5_664_961),
                    ("tajdid", "[أبا]", 6_118_712),
                    ("mukhtar", "أب ا:", 5_656_734),
                    ("majmu", "(أبا)", 4_753_204),
                    ("mufradat", "أبا", 5_789_953),
                    ("bihar", "[أبا]", 4_319_416),
                ]
            ),
        ]
    );
    let aba = &abw.variants[1];
    assert_eq!(aba.books, ["bihar", "jamhara", "majmu", "mufradat", "mukhtar", "sihah", "tahdhib", "tajdid"]);
    for v in &abw.variants {
        assert_eq!(v.sources.iter().map(|b| b.name.as_str()).collect::<Vec<_>>(), v.books, "{}", v.spelling);
        assert!(v.sources.iter().all(|b| !b.title.is_empty() && !b.author.is_empty()), "{}", v.spelling);
    }
    // an entry is the item's entry as `Item.entries` gives it (its pages, its printed volume and page)
    let jamhara = &aba.entries[0];
    assert_eq!(
        (jamhara.last_page, jamhara.volume.as_deref(), jamhara.page.as_deref()),
        (2_328_062, Some("1"), Some("229"))
    );
    assert!(abw.variants.iter().flat_map(|v| &v.entries).all(|e| e.volume.is_some() && e.page.is_some()));
    let r = lex.lookup("ءبو").unwrap();
    assert_eq!((r.items[0].display.as_str(), r.items[0].via), ("أبو", Via::Variant));
    assert!(item(&lex.lookup("كتب").unwrap(), Kind::Root, "كتب").variants.is_empty());
}

// a variant's entries are its item's own in its books, one per book, heading and first page, and none where the db
// has none: another item's entry in al-Miṣbāḥ headed «(ء ب و) :» (on the next page) is not ءبو's, nor is a repeat of
// its entry (the full data has 14 such variants), nor is أبو's entry headed «[أبا]» in al-Lisān, not one of أبا's
// books; أبا with only the heading «[أبا]» is in three of its eight books, and with a heading no entry has, in none,
// its books still named (the full data: ألي's إلا)
#[test]
fn b5_a_variants_entries_are_its_items_one_per_page_none_where_the_db_has_none() {
    let dir = testdb_copy();
    let c = rusqlite::Connection::open(dir.path().join("lexicon.db")).unwrap();
    c.execute_batch(
        "CREATE TEMP TABLE e AS SELECT * FROM entries
          WHERE item = (SELECT id FROM items WHERE grp = 'root' AND display = 'أبو') AND heading = '(ء ب و) :';
         UPDATE e SET id = (SELECT max(id) + 1 FROM main.entries), key = key || '-repeat';
         INSERT INTO entries SELECT * FROM e;
         UPDATE e SET id = id + 1, key = key || '-other', first_page = first_page + 1, last_page = last_page + 1,
                      item = (SELECT id FROM items WHERE grp = 'root' AND display = 'كتب');
         INSERT INTO entries SELECT * FROM e;
         UPDATE e SET id = id + 1, key = key || '-lisan', heading = '[أبا]',
                      item = (SELECT id FROM items WHERE grp = 'root' AND display = 'أبو'),
                      book = (SELECT id FROM books WHERE name = 'lisan');
         INSERT INTO entries SELECT * FROM e;",
    )
    .unwrap();
    // أبو as a lookup gives it, أبا's headings set to `headings`
    let narrow = |headings: &str| {
        let sql = "UPDATE variants SET headings = ?1
                    WHERE spelling = 'أبا' AND item = (SELECT id FROM items WHERE grp = 'root' AND display = 'أبو')";
        assert_eq!(c.execute(sql, [headings]).unwrap(), 1);
        let r = Lexicon::open_dir(dir.path()).unwrap().lookup("أبو").unwrap();
        item(&r, Kind::Root, "أبو").clone()
    };
    let i = narrow(r#"["[أبا]"]"#);
    assert_eq!(
        variant_entries(&i),
        [
            ("ءبو", vec![("misbah", "(ء ب و) :", 3_757_799)]),
            ("أبا", vec![("sihah", "[أبا]", 5_664_961), ("tajdid", "[أبا]", 6_118_712), ("bihar", "[أبا]", 4_319_416)]),
        ]
    );
    let i = narrow(r#"["أبى"]"#);
    assert_eq!(variant_entries(&i)[1], ("أبا", vec![]));
    assert_eq!(i.variants[1].sources.len(), 8, "its books named all the same");
}

// a noun (بصم) and a particle (إذا): their meanings as one tree, no words branch; typed bare, the item's name
// (`named`, its rows written so are its matched words, none opened)
#[test]
fn b6_noun_and_particle_have_meanings_and_no_words() {
    let lex = testdb();
    for (word, kind) in [("بصم", Kind::Noun), ("إذا", Kind::Particle)] {
        let r = lex.lookup(word).unwrap();
        let i = item(&r, kind, word);
        assert!(!i.has_words && i.counts.words == 0 && i.named, "{word}");
        assert!(i.matched_words.iter().all(|w| fold(&w.form) == fold(word)), "{word}");
        assert!(!i.meanings.is_empty() && i.root_meanings.is_empty(), "{word}");
        assert_eq!(i.counts.meanings, i.meanings.len());
        check_offsets(&lex, &i.meanings);
    }
    // بصم's meaning on the item itself is in its tree
    let r = lex.lookup("بصم").unwrap();
    let texts: Vec<&str> = item(&r, Kind::Noun, "بصم")
        .meanings
        .iter()
        .flat_map(|b| &b.references)
        .map(|r| r.quote.text.as_str())
        .collect();
    assert!(texts.contains(&"إِذا كَانَ كثيفا كثير الْغَزل"), "{texts:?}");
}

// a noun's links are its rows' (it has no words branch), one list, alike links joined: أدف's الذَّكَرُ in
// three rows, linked to one item, is one link with three references; الذكر and الذَّكر differ by marks and are two;
// الأذُنُ is linked to nothing. A root's are its own (`from_item`): أبك has السِّمَن, its row's كَثُرَ stays on the word
#[test]
fn b6_a_nouns_links_are_its_rows_a_roots_its_own() {
    let lex = testdb();
    let r = lex.lookup("أدف").unwrap();
    let noun = item(&r, Kind::Noun, "أدف");
    let got: Vec<(&str, usize, bool)> =
        noun.links.iter().map(|l| (l.head.as_str(), l.references.len(), l.target.is_some())).collect();
    assert_eq!(got, [("الأذُنُ", 1, false), ("الذَّكَرُ", 3, true), ("الذكر", 1, true), ("الذَّكر", 1, true)]);
    assert!(noun.links.iter().all(|l| l.kind == sibawayh_db::LinkKind::Synonym));
    let r = lex.lookup("أبك").unwrap();
    let root = item(&r, Kind::Root, "أبك");
    let got: Vec<&str> = root.links.iter().map(|l| l.head.as_str()).collect();
    assert_eq!(got, ["السِّمَن"]);
    // كتب records no link of its own
    assert!(item(&lex.lookup("كتب").unwrap(), Kind::Root, "كتب").links.is_empty());
}

// an unused root (ج ف ق): shown as unused, with its reference (its entry, the note); nothing else
#[test]
fn b6_unused_root_has_its_reference_and_nothing_else() {
    let lex = testdb();
    let r = lex.lookup("ج ف ق").unwrap();
    let i = item(&r, Kind::Unused, "ج ف ق");
    assert_eq!(i.entries.len(), 1);
    let e = &i.entries[0];
    assert_eq!((e.book.name.as_str(), e.page_id, e.heading.as_str()), ("jamhara", 2_328_320, "ج ف ق"));
    assert_eq!((e.volume.as_deref(), e.page.as_deref()), (Some("1"), Some("487")));
    assert_eq!(i.note.as_deref(), Some("ج ف ق «مهمل»"));
    assert!(!i.has_words && i.root_meanings.is_empty() && i.meanings.is_empty() && i.matched_words.is_empty());
    assert!(i.variants.is_empty() && i.exceptions.is_empty());
    // its letters typed together, with a tatweel, or with more spaces, find it too
    for q in ["جفق", "جـفـق", "ج  ف  ق", "ج فق"] {
        let r = lex.lookup(q).unwrap();
        assert_eq!(r.items.iter().map(|i| i.display.as_str()).collect::<Vec<_>>(), ["ج ف ق"], "{q}");
    }
}

// ززززز is in neither the lexicon nor the books: not found; a word only the books use (تحتاج) is
// stage two; under 3 letters, too short (only once stage two is reached)
#[test]
fn b7_not_found_books_and_too_short() {
    let lex = testdb();
    let r = lex.lookup("ززززز").unwrap();
    assert_eq!((r.stage, r.items.len(), r.books.len()), (Stage::NotFound, 0, 0));
    let r = lex.lookup("تَحْتَاجُ").unwrap();
    assert_eq!((r.stage, r.folded.as_str()), (Stage::Books, "تحتاج"));
    assert!(r.items.is_empty());
    assert!(r.books.windows(2).all(|w| w[0].book != w[1].book), "one count per book");
    // the test db's pages using it: Lisān's five, two of Bihār, and نور's in ʿUmdat al-Ḥuffāẓ (4/230)
    assert_eq!(r.books.iter().map(|b| b.pages).sum::<i64>(), 8, "{:?}", r.books);
    assert_eq!(lex.lookup("زز").unwrap().stage, Stage::TooShort);
    assert_eq!(lex.lookup("").unwrap().stage, Stage::TooShort);
    // a two-letter word the lexicon has is found: too short is for stage two only
    assert_eq!(lex.lookup("أب").unwrap().stage, Stage::Lexicon);
    // FTS5 syntax in the query is text, never syntax
    assert_eq!(lex.lookup("\"زز\" OR ززز*").unwrap().stage, Stage::NotFound);
    // an unbalanced quote inside the word is a letter of the phrase, not an FTS5 error
    assert_eq!(lex.lookup("تحت\"اج").unwrap().stage, Stage::NotFound);
    assert_eq!(lex.lookup("تحتاج \"").unwrap().stage, Stage::Books);
}

// a word with no item as typed is looked up again without its leading attached particles, the
// fewest taken off first, and answers as that word typed would, saying so (`found_as`): والمكتب and للمكتب as
// المكتب, وبالكتاب as الكتاب (بالكتاب has none). As typed comes first: والد finds ولد's row والد, وَإِذَا finds إذا
// through its row وَإِذًا. None of its forms in the lexicon: the books, for the word as typed
#[test]
fn b9_a_word_typed_with_its_particles_is_found_without_them() {
    let lex = testdb();
    let displays =
        |r: &Lookup| -> Vec<(Kind, String)> { r.items.iter().map(|i| (i.kind, i.display.clone())).collect() };
    for (q, found) in [("والمكتب", "المكتب"), ("للمكتب", "المكتب"), ("وبالكتاب", "الكتاب"), ("لِلْمَكْتَبِ", "الْمَكْتَبِ")]
    {
        let r = lex.lookup(q).unwrap();
        let typed = lex.lookup(found).unwrap();
        assert_eq!((r.query.as_str(), r.found_as.as_deref(), r.stage), (q, Some(found), Stage::Lexicon), "{q}");
        assert_eq!((r.items.clone(), typed.found_as), (typed.items, None), "{q}: as if {found} had been typed");
        assert_eq!(displays(&r)[0], (Kind::Root, "كتب".to_owned()), "{q}");
    }
    let r = lex.lookup("بالكتاب").unwrap();
    assert_eq!(
        (r.found_as.as_deref(), r.items, r.stage),
        (Some("الكتاب"), lex.lookup("الكتاب").unwrap().items, Stage::Lexicon)
    );
    // as typed first: never looked up without its particle when found so
    let r = lex.lookup("والد").unwrap();
    assert_eq!((r.found_as.as_deref(), displays(&r)), (None, vec![(Kind::Root, "ولد".to_owned())]));
    let r = lex.lookup("وَإِذَا").unwrap();
    assert_eq!(r.found_as, None);
    assert_eq!(item(&r, Kind::Particle, "إذا").matched_words[0].form, "وَإِذًا");
    // no form found: stage two, for the word as typed
    let r = lex.lookup("وززززز").unwrap();
    assert_eq!((r.found_as, r.stage, r.folded.as_str()), (None, Stage::NotFound, "وززززز"));
    let r = lex.lookup("وتحتاج").unwrap();
    assert_eq!((r.found_as, r.items.len(), r.folded.as_str()), (None, 0, "وتحتاج"));
    assert_ne!(r.stage, Stage::Lexicon);
}

// the same query gives the same answer, byte for byte
#[test]
fn b_lookup_is_byte_stable() {
    let lex = testdb();
    for w in ["كتب", "راح", "بصم", "أبو"] {
        let a = serde_json::to_string(&lex.lookup(w).unwrap()).unwrap();
        let b = serde_json::to_string(&testdb().lookup(w).unwrap()).unwrap();
        assert_eq!(a, b, "{w}");
    }
}

// the lookup needs books.db: without it, an error, not a half answer
#[test]
fn b_lookup_without_books_is_an_error() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata");
    let lex = Lexicon::open(&dir.join("lexicon.db"), None).unwrap();
    assert!(matches!(lex.lookup("كتب"), Err(sibawayh_db::Error::NoBooks)));
}

// each word holds only its own row's meanings: كِتابُ its two «فرض الله…», كتابٌ «ما قدره من الحكم»; «هو القرآن
// العزيز» is under الكتاب only, never under كتاب or كِتاب; two rows written كتاب are two words
#[test]
fn c2_each_word_holds_its_own_rows_meanings() {
    let lex = testdb();
    let r = lex.lookup("كِتابُ").unwrap();
    let w = rows_written(&r, "كتب", "كِتابُ");
    assert_eq!(w.len(), 1);
    let mut q = quotes(w[0]);
    q.sort_unstable();
    assert_eq!(q, ["فَرْضُ الله على لِسانِ نَبيّهِ", "فَرْضُ اللَّهِ عَلَى لسانِ نَبِيَّهُ"]);
    let r = lex.lookup("كتابٌ").unwrap();
    assert_eq!(quotes(rows_written(&r, "كتب", "كتابٌ")[0]), ["ما قدره من الحكم"]);
    let quran = "هو القرآن العزيز";
    let r = lex.lookup("الكتاب").unwrap();
    assert!(quotes(rows_written(&r, "كتب", "الكتاب")[0]).contains(&quran));
    for form in ["كتاب", "كِتاب"] {
        let r = lex.lookup(form).unwrap();
        let ws = rows_written(&r, "كتب", form);
        assert!(!ws.is_empty(), "{form}");
        for w in ws {
            assert!(!quotes(w).contains(&quran), "{form}: {:?}", quotes(w));
        }
    }
    // كتاب is two rows (82968 with no meaning, 667630 with thirteen, three of them its merged rows'):
    // two words, the one with meanings first (the fan's order)
    let r = lex.lookup("كتاب").unwrap();
    let ktab: Vec<usize> = rows_written(&r, "كتب", "كتاب").iter().map(|w| quotes(w).len()).collect();
    assert_eq!(ktab, [13, 0]);
    // a word's matched form is the db's, byte for byte, and its UUID is its row key's
    let w = rows_written(&r, "كتب", "كتاب")[0];
    let key: String =
        lexdb("testdata").query_row("SELECT key FROM derivatives WHERE id = 667630", [], |r| r.get(0)).unwrap();
    assert_eq!(w.id, keys::derivative_uuid(&key));
    assert!(!w.vowelled && rows_written(&lex.lookup("كِتابُ").unwrap(), "كتب", "كِتابُ")[0].vowelled);
}

// two rows with the same form are two words: under أبو, يَأْبُوه (derivatives.id 4954 and 5289), each with its
// own meaning, «يَغْذوه ويُربِّيه» (al-Tahdhīb) and «يَغْذوه ويُرَبِّيه» (Lisān), in the db's order; they share a key,
// so a UUID
#[test]
fn c2_two_rows_with_one_form_are_two_words() {
    let lex = testdb();
    let r = lex.lookup("يَأْبُوه").unwrap();
    let ws = rows_written(&r, "أبو", "يَأْبُوه");
    assert_eq!(ws.len(), 2);
    assert_eq!(ws.iter().map(|w| quotes(w)).collect::<Vec<_>>(), [["يَغْذوه ويُربِّيه"], ["يَغْذوه ويُرَبِّيه"]]);
    assert_eq!(ws[0].id, ws[1].id, "one key, one UUID");
    assert_eq!((ws[0].row, ws[1].row), (0, 1));
}

// a row the db flags as a misprint carries the flag and the db's correction beside its form as written:
// under كتب, row 1763 «والكبة», corrected «والكتبة» (the words call: tests/api.rs)
#[test]
fn c2_a_misprint_shows_its_correction() {
    let lex = testdb();
    let r = lex.lookup("والكبة").unwrap();
    let w = rows_written(&r, "كتب", "والكبة");
    assert_eq!(w.len(), 1);
    assert_eq!((w[0].misprint, w[0].correct.as_deref()), (true, Some("والكتبة")));
    let r = lex.lookup("كتاب").unwrap();
    assert!(rows_written(&r, "كتب", "كتاب").iter().all(|w| !w.misprint && w.correct.is_none()));
}

// a meaning shows under the row the db attaches it to, an unvowelled row's included: «إذا كان فيها طولٌ» under
// وارد and under وارِدُ; «أوائل السُّوَر» under فَواتحُ and under فَواتِح (their particle و taken off)
#[test]
fn c3_a_meaning_shows_under_its_own_row() {
    let lex = testdb();
    for (root, form, quote) in [
        ("ورد", "وارد", "إذا كان فيها طولٌ"),
        ("ورد", "وارِدُ", "إذا كان فيها طولٌ"),
        ("فتح", "فَواتحُ", "أوائل السُّوَر"),
        ("فتح", "فَواتِح", "أوائل السُّوَر"),
    ] {
        let r = lex.lookup(form).unwrap();
        let ws = rows_written(&r, root, form);
        assert_eq!(ws.len(), 1, "{form}");
        assert!(quotes(ws[0]).contains(&quote), "{form}: {:?}", quotes(ws[0]));
    }
}

// a word's meanings are its distinct exact texts: الكتاب (row 667477) has nine meanings (two of
// them its merged rows') and eight texts, «معروف» twice (تجديد الصحاح and الصحاح): eight branches,
// «معروف» one with both references, weighing 2 and leading; the root counts its rows' distinct texts (the words
// call: tests/api.rs)
#[test]
fn c4_a_words_meanings_are_its_distinct_exact_texts() {
    let lex = testdb();
    let r = lex.lookup("الكتاب").unwrap();
    let w = rows_written(&r, "كتب", "الكتاب");
    let w = w.iter().find(|w| w.meanings.iter().any(|b| b.head == "معروف")).unwrap();
    assert_eq!(w.meanings.len(), 8);
    assert_eq!(quotes(w).len(), 9, "every reference kept");
    let lead = &w.meanings[0];
    assert_eq!((lead.head.as_str(), lead.weight), ("معروف", 2));
    let books: Vec<&str> = lead.references.iter().map(|r| r.quote.book.name.as_str()).collect();
    assert_eq!(books, ["sihah", "tajdid"], "by book: al-Jawharī (393), then the modern one");
    assert!(w.meanings.iter().skip(1).all(|b| b.weight == 1 && b.references.len() == 1));
    // over the root: a word's count is its branches, never its raw meanings
    let ktb = item(&lex.lookup("كتب").unwrap(), Kind::Root, "كتب").clone();
    let sql = |q: &str| -> usize {
        let n: i64 = lexdb("testdata").query_row(q, [], |r| r.get(0)).unwrap();
        usize::try_from(n).unwrap()
    };
    let from = "FROM meanings m JOIN derivatives d ON d.id = m.derivative JOIN items i ON i.id = d.item
                 WHERE i.grp = 'root' AND i.display = 'كتب'";
    let raw = sql(&format!("SELECT count(*) {from}"));
    let distinct = sql(&format!("SELECT count(*) FROM (SELECT DISTINCT d.id, m.quote {from})"));
    assert!(distinct < raw, "the test db has repeated texts under كتب");
    assert_eq!(ktb.counts.meanings, distinct + ktb.root_meanings.len());
}

// full data: 1,009 roots with a Maqāyīs entry have no root meaning; the 3,865 items with a
// Maqāyīs meaning of their own are 3,864 roots, each led by it, and the particle أو; a sample shows so through the lookup
#[test]
#[ignore = "full-data suite"]
fn b2_full_data_roots_with_and_without_a_root_meaning() {
    let Some(lex) = full() else { return };
    let roots = |sql: &str| -> Vec<String> {
        let c = lexdb("data");
        let mut st = c.prepare(sql).unwrap();
        st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
    };
    let none = roots(
        "SELECT DISTINCT i.display FROM entries e JOIN books b ON b.id = e.book JOIN items i ON i.id = e.item
          WHERE b.name = 'maqayis' AND i.grp = 'root' AND NOT EXISTS (SELECT 1 FROM meanings m WHERE m.item = i.id)
          ORDER BY i.display",
    );
    assert_eq!(none.len(), 1_009);
    let led = roots(
        "SELECT DISTINCT i.display FROM meanings m JOIN books b ON b.id = m.book JOIN items i ON i.id = m.item
          WHERE b.name = 'maqayis' AND i.grp = 'root' ORDER BY i.display",
    );
    assert_eq!(led.len(), 3_864);
    for w in none.iter().step_by(10) {
        let r = lex.lookup(w).unwrap();
        assert!(item(&r, Kind::Root, w).root_meanings.is_empty(), "{w}");
    }
    for w in led.iter().step_by(40) {
        let r = lex.lookup(w).unwrap();
        let first = &item(&r, Kind::Root, w).root_meanings[0].references[0].quote;
        assert_eq!(first.book.name, MAQAYIS, "{w}");
    }
}

// on the full data; the items per group (no held item)
#[test]
#[ignore = "full-data suite"]
fn b_full_data_examples() {
    let Some(lex) = full() else { return };
    let c = lexdb("data");
    let mut st = c.prepare("SELECT coalesce(grp, 'held'), count(*) FROM items GROUP BY 1 ORDER BY 1").unwrap();
    let groups: Vec<(String, i64)> =
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect();
    let want = [("noun", 3_444), ("particle", 98), ("root", 8_225), ("unused", 551)].map(|(g, n)| (g.to_owned(), n));
    assert_eq!(groups, want, "no held item");
    let r = lex.lookup("كتب").unwrap();
    let ktb = &r.items[0];
    assert_eq!(ktb.root_meanings[0].references[0].quote.text, "أصلٌ صحيح واحد يدلُّ على جمع شيء إلى شيءٍ");
    assert_eq!(ktb.counts.books, 21);
    assert_eq!(lex.lookup("كُتُبٌ").unwrap().items[0].display, "كتب");
    let r = lex.lookup("راح").unwrap();
    for root in ["روح", "ريح"] {
        assert!(item(&r, Kind::Root, root).exceptions.iter().any(|e| e.form == "راح"), "{root}");
    }
    assert_eq!(lex.lookup("ءبو").unwrap().items[0].display, "أبو");
    assert_eq!(lex.lookup("ززززز").unwrap().stage, Stage::NotFound);
    assert_eq!(lex.lookup("تحتاج").unwrap().stage, Stage::Books);
    let r = lex.lookup("ج ف ق").unwrap();
    let e = &item(&r, Kind::Unused, "ج ف ق").entries[0];
    assert_eq!((e.volume.as_deref(), e.page.as_deref()), (Some("1"), Some("487")));
}

// on the full data: a form under two items or more names them all, under each: راح under روح (al-Ṣiḥāḥ)
// and ريح (al-ʿAyn), أبد under أبد, بدد and بدو; متى under the root and the particle متى, shown alike, told apart by
// their UUIDs, the ids the two items carry in the lookup; سبب, under سيب only by Biḥār al-Anwār's misprint, is
// under سبب only and finds it only, its misprint row (379466) under سيب flagged with its correction and under no second
// root (the fix and the search rule of 2026-12-01); each of the 12 proofs in a gharib book
// (`shamela:<id>`) is listed with its book from books.db, its page there and no quote, the lookup answering (it failed
// until 2026-11-30); أبو's variants have their entries (ءبو 1, أبا 8), ألي's إلا and الا none, their books named all
// the same
#[test]
#[ignore = "full-data suite"]
fn b4_b5_full_data_both_roots_and_the_variants_entries() {
    let Some(lex) = full() else { return };
    let proofs = |r: &Lookup, root: &str, form: &str| -> Vec<(String, String, i64)> {
        let i = item(r, Kind::Root, root);
        i.exceptions
            .iter()
            .filter(|e| e.form == form)
            .map(|e| (e.root.clone(), e.book.name.clone(), e.page_id))
            .collect()
    };
    let r = lex.lookup("راح").unwrap();
    let want =
        [("روح", "sihah", 5_661_212), ("ريح", "ayn", 1_430_644)].map(|(r, b, p)| (r.to_owned(), b.to_owned(), p));
    for root in ["روح", "ريح"] {
        assert_eq!(proofs(&r, root, "راح"), want, "{root}");
    }
    let db = lexdb("data");
    let under: Vec<String> = db
        .prepare(
            "SELECT i.display FROM word_roots w JOIN items i ON i.id = w.item WHERE w.form = 'سبب' ORDER BY w.item",
        )
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(under, ["سبب"]);
    let r = lex.lookup("سبب").unwrap();
    assert_eq!(displays(&r), ["سبب"], "the misprint not found");
    let i = item(&r, Kind::Root, "سبب");
    assert!(!i.exception && i.exceptions.is_empty(), "{:?}", i.exceptions);
    let flag: (i64, String, i64, Option<String>) = db
        .query_row(
            "SELECT d.misprint, i.display, d.exception, d.correct FROM derivatives d JOIN items i ON i.id = d.item
              WHERE d.id = 379466",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap();
    assert_eq!(flag, (1, "سيب".to_owned(), 0, Some("سيب".to_owned())));
    let r = lex.lookup("أبد").unwrap();
    let roots: Vec<String> = proofs(&r, "أبد", "أبد").into_iter().map(|p| p.0).collect();
    assert_eq!(roots, ["أبد", "بدد", "بدو"]);
    let r = lex.lookup("متى").unwrap();
    let (root, particle) = (item(&r, Kind::Root, "متى"), item(&r, Kind::Particle, "متى"));
    for i in [root, particle] {
        let named: Vec<(&str, uuid::Uuid)> =
            i.exceptions.iter().filter(|e| e.form == "متى").map(|e| (e.root.as_str(), e.root_id)).collect();
        assert_eq!(named, [("متى", root.id), ("متى", particle.id)], "{:?}", i.kind);
    }
    assert_ne!(root.id, particle.id);
    let gharib: Vec<(String, String)> = {
        let c = lexdb("data");
        let mut st = c
            .prepare(
                "SELECT w.form, i.display FROM word_roots w JOIN items i ON i.id = w.item
                  WHERE w.exception = 1 AND w.proof ->> 'book' LIKE 'shamela:%' ORDER BY w.form, w.item",
            )
            .unwrap();
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect()
    };
    assert_eq!(gharib.len(), 12);
    let lexicon_books: Vec<String> = lex.books().into_iter().map(|b| b.name).collect();
    let mut placed = 0;
    for (form, root) in &gharib {
        let r = lex.lookup(form).unwrap();
        let e = r.items.iter().flat_map(|i| &i.exceptions).find(|e| e.form == *form && e.root == *root).unwrap();
        assert!(!lexicon_books.contains(&e.book.name) && e.quote.is_none(), "{form}: {e:?}");
        assert!(e.page.is_some() && !e.book.title.is_empty(), "{form}: its page in books.db: {e:?}");
        // with no quote, the form is looked for on the page
        if e.start_b.is_some() {
            opens_highlighted(&lex, e);
            placed += 1;
        }
    }
    assert_eq!(placed, 11, "11 of the 12 forms are on their page");
    let r = lex.lookup("أبو").unwrap();
    let counts: Vec<(&str, usize)> =
        item(&r, Kind::Root, "أبو").variants.iter().map(|v| (v.spelling.as_str(), v.entries.len())).collect();
    assert_eq!(counts, [("ءبو", 1), ("أبا", 8)]);
    let r = lex.lookup("ألي").unwrap();
    for spelling in ["إلا", "الا"] {
        let v = item(&r, Kind::Root, "ألي").variants.iter().find(|v| v.spelling == spelling).unwrap();
        assert!(v.entries.is_empty() && v.sources.len() == v.books.len(), "{spelling}: {v:?}");
    }
}

// on the full data: the items spelled exactly as typed, harakat aside, first (two
// for متى and for كلا: a root and a particle), then the others in the db's order (`DbRoots`, a stable partition)
#[test]
#[ignore = "full-data suite"]
fn b3_full_data_the_item_spelled_as_typed_comes_first() {
    let Some(lex) = full() else { return };
    let c = lexdb("data");
    for (q, first) in [
        ("ريح", &["ريح"][..]),
        ("قلت", &["قلت"]),
        ("نأر", &["نأر"]),
        ("أتت", &["أتت"]),
        ("إلى", &["إلى"]),
        ("هذا", &["هذا"]),
        ("في", &["في"]),
        ("ما", &["ما"]),
        ("واه", &["واه"]),
        ("هنا", &["هنا"]),
        ("كلا", &["كلا", "كلا"]),
        ("متى", &["متى", "متى"]),
        ("تُسْتَر", &["تستر"]),
        ("كتب", &["كتب"]),
        ("نور", &["نور"]),
    ] {
        // the db's order: each candidate's UUID and its name, harakat aside
        let db: Vec<(uuid::Uuid, String)> = DbRoots
            .find(&c, q)
            .unwrap()
            .iter()
            .map(|cand| {
                let mut st = c.prepare_cached("SELECT grp, display FROM items WHERE id = ?1").unwrap();
                let (grp, display): (Option<String>, String) =
                    st.query_row([cand.item], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
                (keys::item_uuid(grp.as_deref(), &display), strip(&display))
            })
            .collect();
        let (spelled, others): (Vec<_>, Vec<_>) = db.into_iter().partition(|(_, name)| first.contains(&name.as_str()));
        assert_eq!(spelled.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>(), first, "{q}");
        let want: Vec<uuid::Uuid> = spelled.into_iter().chain(others).map(|(id, _)| id).collect();
        assert_eq!(lex.lookup(q).unwrap().items.iter().map(|i| i.id).collect::<Vec<_>>(), want, "{q}");
    }
    // the examples, in the full data's order
    for (q, want) in [
        ("قلت", &["قلت", "قول", "قلو", "قلي", "قيل"][..]),
        ("أذن", &["أذن", "ذنن", "إذا", "إذن"]),
        ("إلى", &["إلى", "ألي", "ولي"]),
        ("ابي", &["أبي", "أبو", "أبب"]),
    ] {
        let items: Vec<String> = lex.lookup(q).unwrap().items.into_iter().map(|i| i.display).collect();
        assert_eq!(items, want, "{q}");
    }
}

// on the full data (the search follows the misprint rule): 336 rows the db flags as misprints whose
// letters another item's row writes as no misprint (measured 2026-12-01 on the lexicon.db of data/SOURCE.md). سبب finds
// سبب only, never سيب through its misprints «سبب» and «السبب» (379466, 379376), السبب likewise, with a particle too;
// أَذُودٌ, typed with its marks, no longer finds أذذ through its misprint (row 44, for أَذُوذٌ, in `word_roots`). No such
// row is marked by its form as written or by its letters, anywhere
#[test]
#[ignore = "full-data suite"]
fn b4_full_data_a_misprint_of_another_items_word_is_never_found_by_it() {
    let Some(lex) = full() else { return };
    let rows = misprints_of_another_word("data");
    assert_eq!(rows.len(), 336);
    for q in ["سبب", "السبب", "والسبب"] {
        assert_eq!(displays(&lex.lookup(q).unwrap()), ["سبب"], "{q}");
    }
    assert_eq!(lex.lookup("والسبب").unwrap().found_as.as_deref(), Some("السبب"));
    assert!(!displays(&lex.lookup("أَذُودٌ").unwrap()).contains(&"أذذ"));
    let c = lexdb("data");
    let mut st = c
        .prepare(
            "SELECT d.key, d.folded, (SELECT count(*) FROM derivatives k WHERE k.key = d.key AND k.id < d.id)
               FROM derivatives d WHERE d.id = ?1",
        )
        .unwrap();
    for (id, root, form) in &rows {
        let (key, folded, row): (String, String, i64) =
            st.query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
        let (uuid, row) = (keys::derivative_uuid(&key), usize::try_from(row).unwrap());
        for q in [form, &folded] {
            let r = lex.lookup(q).unwrap();
            let marked = r.items.iter().flat_map(|i| &i.matched_words).any(|w| w.id == uuid && w.row == row);
            assert!(!marked, "{id} «{form}» under {root} marked for {q}");
        }
    }
}

// on the full data: a root's words are its rows, كتب 412 (273 with no meaning), عرض 1,340, and
// its meanings counted exactly; the counts are printed for the report
#[test]
#[ignore = "full-data suite"]
fn b1_full_data_words_are_rows() {
    let Some(lex) = full() else { return };
    for root in ["كتب", "روح", "ريح", "قول", "فتح", "حوج", "أبو", "عرض"] {
        let r = lex.lookup(root).unwrap();
        eprintln!("counts {root}: {:?}", item(&r, Kind::Root, root).counts);
    }
    // (words, meanings): the meanings are each row's distinct exact texts plus the root's own,
    // measured 2026-11-30 on the lexicon.db of data/SOURCE.md
    for (root, words, meanings) in [("كتب", 412, 272), ("عرض", 1_340, 1_099), ("فتح", 346, 224), ("أبو", 378, 136)]
    {
        let c = item(&lex.lookup(root).unwrap(), Kind::Root, root).counts;
        assert_eq!((c.words, c.meanings), (words, meanings), "{root}");
    }
}

// the budget: a lookup under 100 ms on the full data, in release; the time and the JSON size printed for
// the report
#[test]
#[ignore = "full-data suite"]
fn b_full_data_lookup_latency() {
    let Some(lex) = full() else { return };
    // a word found without its particles (two tries for وبالكتاب), and one found in no form, searched in
    // the books after every try; the most proofs of a word under two roots (اول, 65 over 4 items), one
    // in a gharib book (آل), a root's variants with their entries (أبو)
    for w in ["كتب", "قول", "عرض", "راح", "ززززز", "والمكتب", "وبالكتاب", "وززززز", "اول", "آل", "أبو"]
    {
        lex.lookup(w).unwrap(); // the pages the query reads, warm, as after the first search
        let runs = 5;
        let start = Instant::now();
        for _ in 0..runs {
            lex.lookup(w).unwrap();
        }
        let ms = start.elapsed().as_secs_f64() * 1000.0 / f64::from(runs);
        let bytes = serde_json::to_vec(&lex.lookup(w).unwrap()).unwrap().len();
        println!("lookup {w}: {ms:.1} ms, {bytes} bytes");
        if !cfg!(debug_assertions) {
            assert!(ms < 100.0, "lookup {w}: {ms:.1} ms");
        }
    }
}

// on the full data: every item's links show once in the lookup: a root's own, a noun's or a particle's own
// and its rows', two alike once: 1,927 link rows, 1,916 references (measured 2026-12-01), as برعس's 8 rows show
// 5, its rows بِرْعِس and بِرْعِيس, with or without tanwin, linked at one passage three times; أدف's الذَّكَرُ is one link
// with its three references
#[test]
#[ignore = "full-data suite"]
fn b6_full_data_every_items_links_show_once() {
    let Some(lex) = full() else { return };
    let conn = lexdb("data");
    let mut st = conn
        .prepare(&format!(
            "SELECT i.grp, i.display, count(*), count(DISTINCT {}) FROM links l
               LEFT JOIN derivatives d ON d.id = l.from_derivative JOIN items i ON i.id = coalesce(l.from_item, d.item)
               LEFT JOIN derivatives t ON t.id = l.to_derivative
              WHERE l.kind IN ('synonym','plural','singular','masdar','feminine','diminutive','other')
                AND (l.from_item IS NOT NULL OR i.grp IS NOT 'root' AND i.grp IS NOT 'unused')
              GROUP BY i.id ORDER BY i.id",
            alike::READING
        ))
        .unwrap();
    let items: Vec<(Option<String>, String, usize, usize)> = st
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? as usize, r.get::<_, i64>(3)? as usize)))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    let (mut links, mut shown) = (0, 0);
    for (grp, display, n, want) in &items {
        let r = lex.lookup(display).unwrap();
        let it = item(&r, Kind::of(grp.as_deref()).unwrap(), display);
        assert_eq!(it.links.iter().map(|l| l.references.len()).sum::<usize>(), *want, "{display}");
        alike::none(&it.links, display);
        (links, shown) = (links + n, shown + want);
    }
    assert_eq!((links, shown), (1_927, 1_916));
    let r = lex.lookup("برعس").unwrap();
    let got: Vec<(&str, Vec<&str>)> = item(&r, Kind::Noun, "برعس")
        .links
        .iter()
        .map(|l| (l.head.as_str(), l.references.iter().map(|r| r.quote.book.name.as_str()).collect()))
        .collect();
    let want = [
        ("الغَزِيرةُ", vec!["ubab", "jamhara"]),
        ("غَزيرَةٌ", vec!["maqayis"]),
        ("غَزيرة", vec!["lisan"]),
        ("صبور", vec!["ubab"]),
    ];
    assert_eq!(got, want);
    let r = lex.lookup("أدف").unwrap();
    let l = item(&r, Kind::Noun, "أدف").links.iter().find(|l| l.head == "الذَّكَرُ").unwrap();
    assert_eq!(l.references.len(), 3);
}

// on the full data, the db as stored (the link fix not applied): 328 meanings sit on an attestation,
// none of them on a word's row; «شَديدُ الحَرَّ», cited as أَبْتُ, is not under أبت's row أَبْتُ (2586, وأَبْتُ before
// its particle was taken off)
#[test]
#[ignore = "full-data suite"]
fn c3_full_data_meanings_on_attestations_as_stored() {
    let Some(lex) = full() else { return };
    let r = lex.lookup("أَبْتُ").unwrap();
    let ws = rows_written(&r, "أبت", "أَبْتُ");
    assert!(!ws.is_empty());
    assert!(ws.iter().all(|w| !quotes(w).contains(&"شَديدُ الحَرَّ")));
    let c = lexdb("data");
    let on_attestation: i64 =
        c.query_row("SELECT count(*) FROM meanings WHERE attestation IS NOT NULL", [], |r| r.get(0)).unwrap();
    assert_eq!(on_attestation, 328);
}

// on the full data, through what the lookup returns: a sample of rows (every 500th with a meaning), each looked up
// by its form: the matched words with its UUID hold exactly the meanings (page, offsets, text) the db attaches to the
// rows of that key and a matched form, none moved in or out; a misprint of another item's word is not looked up, nor
// counted among the matched rows
#[test]
#[ignore = "full-data suite"]
fn c3_full_data_sample_through_the_lookup() {
    let Some(lex) = full() else { return };
    let c = lexdb("data");
    let sample: Vec<(i64, String, String, String, bool)> = {
        let mut st = c
            .prepare(&format!(
                "SELECT d.item, d.key, d.form, i.display, {MISPRINT_OF_ANOTHER_WORD} FROM derivatives d
                   JOIN items i ON i.id = d.item
                  WHERE i.grp = 'root' AND EXISTS (SELECT 1 FROM meanings m WHERE m.derivative = d.id) ORDER BY d.id"
            ))
            .unwrap();
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).unwrap();
        rows.map(Result::unwrap).step_by(500).collect()
    };
    // the rows a search marks: not a misprint of another item's word
    let mut st = c
        .prepare(&format!(
            "SELECT m.page, m.start_b, m.end_b, m.quote FROM derivatives d JOIN meanings m ON m.derivative = d.id
              WHERE d.item = ?1 AND d.key = ?2 AND d.form IN (SELECT value FROM json_each(?3))
                AND NOT {MISPRINT_OF_ANOTHER_WORD} ORDER BY m.id"
        ))
        .unwrap();
    let (mut checked, mut cleaned, mut misprints) = (0, 0, 0);
    for (item_id, key, form, display, misprint) in &sample {
        if *misprint {
            misprints += 1; // not found by its letters: b4_full_data_… checks it is not
            continue;
        }
        let r = lex.lookup(form).unwrap();
        if r.query != *form {
            cleaned += 1; // the query cleaning changes the form: not looked up as written
            continue;
        }
        let it = item(&r, Kind::Root, display);
        let id = keys::derivative_uuid(key);
        let mut got: Vec<(i64, i64, i64, String)> = it
            .matched_words
            .iter()
            .filter(|w| w.id == id)
            .flat_map(|w| &w.meanings)
            .flat_map(|b| &b.references)
            .map(|r| (r.quote.page_id, r.quote.start_b, r.quote.end_b, r.quote.text.clone()))
            .collect();
        let forms = serde_json::to_string(&it.forms).unwrap();
        let mut want: Vec<(i64, i64, i64, String)> = st
            .query_map(rusqlite::params![item_id, key, forms], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        got.sort_unstable();
        want.sort_unstable();
        assert!(!want.is_empty(), "{display} {form}");
        assert_eq!(got, want, "{display} {form}");
        checked += 1;
    }
    eprintln!(
        "C3 sample: {checked} rows checked through the lookup, {cleaned} skipped (the cleaning changes the form), \
         {misprints} misprints of another item's word"
    );
    assert!(checked > 0 && (cleaned + misprints) * 10 < checked, "{checked} checked, {cleaned} + {misprints} skipped");
}
