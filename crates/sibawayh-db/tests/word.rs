//! Through a word opened by its UUID: its rows, their meanings and their links; on the
//! committed test db in every run, and the full-data suite (`cargo test -- --ignored --test-threads=2`) on the real
//! dbs in ../../data, skipped with a message when they are absent. The UUID index is built once per run into
//! target/tmp (data/ is never written).
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

mod alike;

use std::collections::BTreeSet;
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;

use rusqlite::params;
use sibawayh_db::lookup::Branch;
use sibawayh_db::word::{LinkKind, Target, WordRow};
use sibawayh_db::{firstrun, keys, Kind, Lexicon, Via, WordRows};
use uuid::Uuid;

/// The dbs in `dir` (testdata or data) with a UUID index built for them, once per run, in target/tmp; None when absent.
fn open(dir: &str) -> Option<Lexicon> {
    static BUILT: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").join(dir);
    if !src.join("lexicon.db").exists() {
        eprintln!("skipped: no {}/lexicon.db", src.display());
        return None;
    }
    let ids = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("word-ids-{dir}.db"));
    let mut built = BUILT.lock().unwrap();
    if built.insert(dir.to_string()) {
        if ids.exists() {
            std::fs::remove_file(&ids).unwrap();
        }
        firstrun::build_ids(&src.join("lexicon.db"), &ids, &mut |_| ControlFlow::Continue(())).unwrap();
    }
    drop(built);
    let mut lex = Lexicon::open_dir(&src).unwrap();
    lex.attach_ids(&ids).unwrap();
    Some(lex)
}

/// The lexicon.db in `dir`, read-only, for what the tests take from the db itself.
fn lexdb(dir: &str) -> rusqlite::Connection {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").join(dir).join("lexicon.db");
    rusqlite::Connection::open_with_flags(
        format!("file:{}?mode=ro&immutable=1", path.display()),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI,
    )
    .unwrap()
}

fn testdb() -> Lexicon {
    open("testdata").unwrap()
}

/// The UUID of the row `id`, from its key.
fn uuid_of(dir: &str, id: i64) -> Uuid {
    let key: String =
        lexdb(dir).query_row("SELECT key FROM derivatives WHERE id = ?1", params![id], |r| r.get(0)).unwrap();
    keys::derivative_uuid(&key)
}

fn word(lex: &Lexicon, dir: &str, id: i64) -> WordRows {
    lex.word(uuid_of(dir, id)).unwrap().unwrap()
}

fn heads(meanings: &[Branch]) -> Vec<(&str, usize)> {
    meanings.iter().map(|b| (b.head.as_str(), b.weight)).collect()
}

/// (kind, head, its books) of each link.
fn links(row: &WordRow) -> Vec<(LinkKind, &str, Vec<&str>)> {
    row.links
        .iter()
        .map(|l| (l.kind, l.head.as_str(), l.references.iter().map(|r| r.quote.book.name.as_str()).collect()))
        .collect()
}

fn only(w: &WordRows) -> &WordRow {
    assert_eq!(w.rows.len(), 1, "{:?}", w.rows.iter().map(|r| &r.form).collect::<Vec<_>>());
    &w.rows[0]
}

// by the word's UUID: كِتابُ (its row 667713) holds its own row's two meanings as two branches, each with its
// reference, its form byte for byte, and the item it belongs to
#[test]
fn c4_a_word_by_its_uuid_holds_its_rows_meanings_as_branches() {
    let lex = testdb();
    let w = word(&lex, "testdata", 667_713);
    assert_eq!(w.id, uuid_of("testdata", 667_713));
    assert_eq!((w.item.kind, w.item.display.as_str()), (Kind::Root, "كتب"));
    assert_eq!(w.item.id, keys::item_uuid(Some("root"), "كتب"));
    let row = only(&w);
    assert_eq!(row.form, "كِتابُ");
    assert!(row.vowelled && !row.misprint && row.correct.is_none());
    let mut texts: Vec<&str> = row.meanings.iter().map(|b| b.head.as_str()).collect();
    texts.sort_unstable();
    assert_eq!(texts, ["فَرْضُ الله على لِسانِ نَبيّهِ", "فَرْضُ اللَّهِ عَلَى لسانِ نَبِيَّهُ"]);
    for b in &row.meanings {
        assert!(b.weight >= 1 && !b.references.is_empty());
        assert!(b.references.iter().all(|r| r.quote.text == b.head && r.quote.volume.is_some()));
    }
    // كتابٌ holds its own one; a UUID no row has is none
    assert_eq!(heads(&only(&word(&lex, "testdata", 667_641)).meanings), [("ما قدره من الحكم", 1)]);
    assert_eq!(lex.word(Uuid::nil()).unwrap(), None);
    // an item's UUID is not a word's
    assert_eq!(lex.word(keys::item_uuid(Some("root"), "كتب")).unwrap(), None);
}

// the two rows يَأْبُوه (4954 and 5289) share a key, so a UUID: both come back, in
// `derivatives.id` order, each with its own meaning, «يَغْذوه ويُربِّيه» (al-Tahdhīb), «يَغْذوه ويُرَبِّيه» (Lisān)
#[test]
fn c2_two_rows_sharing_a_uuid_both_come_back() {
    let lex = testdb();
    assert_eq!(uuid_of("testdata", 4954), uuid_of("testdata", 5289));
    let w = word(&lex, "testdata", 5289);
    assert_eq!(w.item.display, "أبو");
    assert_eq!(w.rows.iter().map(|r| r.form.as_str()).collect::<Vec<_>>(), ["يَأْبُوه", "يَأْبُوه"]);
    let per_row: Vec<_> = w.rows.iter().map(|r| heads(&r.meanings)).collect();
    assert_eq!(per_row, [[("يَغْذوه ويُربِّيه", 1)], [("يَغْذوه ويُرَبِّيه", 1)]]);
}

// a misprint's flag and the db's correction come with the word, its form as written
#[test]
fn c2_a_misprinted_word_carries_the_flag_and_the_correction() {
    let lex = testdb();
    let row = only(&word(&lex, "testdata", 1763)).clone();
    assert_eq!((row.form.as_str(), row.misprint, row.correct.as_deref()), ("والكبة", true, Some("والكتبة")));
    let row = only(&word(&lex, "testdata", 1764)).clone();
    assert_eq!((row.form.as_str(), row.misprint, row.correct.as_deref()), ("وكبها", true, Some("وكتّبها")));
}

// under كتب, اكْتَتَبَ has the synonyms أمْسَكَ (Takmila, linked to none) and كَتَبَ (Mukhtār, a word of the
// lexicon), in the db's order; the next row اكْتَتَبَه has اسْتَمْلَاهُ (Lisān, the word's form as the db holds it, the book writing
// اسْتَمْلاه) and كَتَبَه (the book's ككَتَبَه, linked to the row ككَتَبَه merged into); each opens its
// word, or nothing where the db links none
#[test]
fn c5_a_words_synonyms_hang_from_it_where_the_book_put_them() {
    use LinkKind::Synonym;
    let lex = testdb();
    let row = only(&word(&lex, "testdata", 667_462)).clone();
    assert_eq!(links(&row), [(Synonym, "أمْسَكَ", vec!["takmila"]), (Synonym, "كَتَبَ", vec!["mukhtar"])]);
    assert_eq!(row.links[0].target, None);
    assert_eq!(row.links[1].target, Some(Target::Word(uuid_of("testdata", 667_681))));
    let r = &row.links[1].references[0];
    assert_eq!((r.text.as_str(), r.of.as_str(), r.quote.text.as_str()), ("كَتَبَ", "اكْتَتَبَ", "كَتَبَ"));
    assert!(r.quote.volume.is_some() && r.quote.page.is_some());
    let row = only(&word(&lex, "testdata", 667_463)).clone();
    assert_eq!(links(&row), [(Synonym, "اسْتَمْلَاهُ", vec!["lisan"]), (Synonym, "كَتَبَه", vec!["lisan"])]);
    assert_eq!(row.links[0].references[0].text, "اسْتَمْلاه");
    assert_eq!(row.links[1].references[0].text, "ككَتَبَه");
    assert_eq!(row.links[1].target, Some(Target::Word(uuid_of("testdata", 667_682))));
    // a synonym that is a word of the lexicon opens it: اسْتَمْلَاهُ is a word of ملو
    let Some(Target::Word(id)) = row.links[0].target else { panic!("{:?}", row.links[0]) };
    let opened = lex.word(id).unwrap().unwrap();
    assert_eq!((opened.item.display.as_str(), opened.rows[0].form.as_str()), ("ملو", "اسْتَمْلَاهُ"));
}

// one synonym recorded by two books shows once with both references: اكْتَتَبَها → اسْتَكْتَبَها, in
// Lisān and in the Takmila
#[test]
fn c5_a_synonym_in_two_books_shows_once_with_both_references() {
    let lex = testdb();
    let row = only(&word(&lex, "testdata", 667_464)).clone();
    assert_eq!(links(&row), [(LinkKind::Synonym, "اسْتَكْتَبَها", vec!["lisan", "takmila"])]);
}

// الكاتبِ's plurals are tagged as the db records them: كُتَّابٌ (linked to the item كتب, which opens, the
// book's text shown) and كَتَبَةٌ (a word: the row وَكَتَبَةٌ, its particle taken off by the data fix); الكتاب's plural
// كتب (the row, as the db holds it) in two books is one link, and so is كُتْبٌ (the book's وكُتْبٌ); a word with no
// link shows none
#[test]
fn c5_a_relation_shows_its_tag_only_where_a_link_records_it() {
    use LinkKind::Plural;
    let lex = testdb();
    let row = only(&word(&lex, "testdata", 667_472)).clone();
    assert_eq!(links(&row), [(Plural, "كُتَّابٌ", vec!["tahdhib"]), (Plural, "كَتَبَةٌ", vec!["tahdhib"])]);
    let ktb = keys::item_uuid(Some("root"), "كتب");
    assert_eq!(row.links[0].target, Some(Target::Item(ktb)));
    assert_eq!(lex.item_by_uuid(ktb).unwrap().unwrap().display, "كتب");
    assert_eq!(row.links[1].references[0].text, "وَكَتَبَةٌ", "the book's text");
    let row = only(&word(&lex, "testdata", 667_477)).clone();
    assert_eq!(links(&row)[..2], [(Plural, "كتب", vec!["tajdid", "sihah"]), (Plural, "كُتْبٌ", vec!["tajdid", "sihah"])]);
    assert!(only(&word(&lex, "testdata", 667_713)).links.is_empty(), "كِتابُ has no link");
    assert!(word(&lex, "testdata", 4954).rows.iter().all(|r| r.links.is_empty()));
}

// over the test db: every synonym or relation link from a row shows once, under that row, joined only by the
// rules of alike links; the structural links (same_spelling, secondary, linked) are not shown
#[test]
fn c5_every_link_of_a_row_shows_once_under_it() {
    let lex = testdb();
    let shown = every_link_shows_once(&lex, "testdata", false);
    assert_eq!(shown, (745, 745), "the test db's links of the seven kinds from a row, no two alike");
}

/// Every word of the db (or only those with a link) opened by its UUID: each of its rows holds exactly as many link
/// references as its links of the seven kinds have readings (`alike::READING`), and none alike (`alike::none`); the
/// link rows and the references shown.
fn every_link_shows_once(lex: &Lexicon, dir: &str, linked_only: bool) -> (usize, usize) {
    let conn = lexdb(dir);
    let mut st = conn
        .prepare(&format!(
            "SELECT d.key, count(l.id), count(DISTINCT {}) FROM derivatives d
               LEFT JOIN links l ON l.from_derivative = d.id
                AND l.kind IN ('synonym','plural','singular','masdar','feminine','diminutive','other')
               LEFT JOIN derivatives t ON t.id = l.to_derivative
              WHERE NOT ?1 OR d.key IN (SELECT d2.key FROM derivatives d2 JOIN links l2 ON l2.from_derivative = d2.id)
              GROUP BY d.id ORDER BY d.key, d.id",
            alike::READING
        ))
        .unwrap();
    let mut per_key: Vec<(String, Vec<usize>)> = Vec::new();
    let mut links = 0;
    let rows = st
        .query_map(params![linked_only], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as usize, r.get::<_, i64>(2)? as usize))
        })
        .unwrap();
    for row in rows {
        let (key, n, readings) = row.unwrap();
        links += n;
        match per_key.last_mut() {
            Some((k, ns)) if *k == key => ns.push(readings),
            _ => per_key.push((key, vec![readings])),
        }
    }
    let mut shown = 0;
    for (key, want) in per_key {
        let w = lex.word(keys::derivative_uuid(&key)).unwrap().unwrap();
        let got: Vec<usize> = w.rows.iter().map(|r| r.links.iter().map(|l| l.references.len()).sum()).collect();
        assert_eq!(got, want, "{key}: per row");
        for row in &w.rows {
            alike::none(&row.links, &key);
        }
        shown += want.iter().sum::<usize>();
    }
    (links, shown)
}

// a link to a word the db flags as a misprint carries the flag and the db's correction beside its head:
// الأثاث (under أثث) has the plural «آثه», corrected آثّة
#[test]
fn c5_a_link_to_a_misprinted_word_carries_the_flag_and_the_correction() {
    let lex = testdb();
    let w = lex.lookup("الأثاث").unwrap();
    let id = w.items.iter().flat_map(|i| &i.matched_words).find(|m| m.form == "الأثاث").unwrap().id;
    let w = lex.word(id).unwrap().unwrap();
    let l = w.rows.iter().flat_map(|r| &r.links).find(|l| l.head == "آثه").unwrap();
    assert_eq!((l.kind, l.misprint, l.correct.as_deref()), (LinkKind::Plural, true, Some("آثّة")));
    let clean = only(&word(&lex, "testdata", 667_462)).links.iter().all(|l| !l.misprint && l.correct.is_none());
    assert!(clean, "a word not misprinted, or no word, carries no flag");
}

/// (book, page, form) of each place of a row.
fn places(row: &WordRow) -> Vec<(&str, &str, &str)> {
    row.attestations.iter().map(|a| (a.book.name.as_str(), a.page.as_deref().unwrap_or("-"), a.form.as_str())).collect()
}

/// Every word of every root of the db in `dir` that has places, opened by its UUID: each row's places are in a
/// reader's order (the library's order of books, then the book's page order, then the place on
/// the page, none last), a book, page and written form once, as many as the root's words count; the places listed.
fn every_words_places_in_order(lex: &Lexicon, dir: &str) -> usize {
    let books = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").join(dir).join("books.db");
    let books = rusqlite::Connection::open_with_flags(
        format!("file:{}?mode=ro&immutable=1", books.display()),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI,
    )
    .unwrap();
    let shelf: std::collections::BTreeMap<String, (bool, i64)> = books
        .prepare("SELECT name, kind NOT IN ('main', 'words'), id FROM books")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    let mut ord = books.prepare("SELECT ord FROM pages WHERE book = ?1 AND page_id = ?2").unwrap();
    let roots: Vec<String> = lexdb(dir)
        .prepare("SELECT display FROM items WHERE grp = 'root' ORDER BY id")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    let mut listed = 0;
    for root in roots {
        let words = lex.words_of(keys::item_uuid(Some("root"), &root)).unwrap().unwrap().words;
        for w in words.iter().filter(|w| w.attestations > 0) {
            let row = &lex.word(w.id).unwrap().unwrap().rows[w.row];
            assert_eq!(row.attestations.len(), w.attestations, "{root} {}: the count is the list's", w.form);
            let mut seen = BTreeSet::new();
            let mut last = None;
            for a in &row.attestations {
                assert!(seen.insert((&a.book.name, a.page_id, &a.form)), "{} {a:?}: listed twice", w.form);
                let (later_shelf, id) = shelf[&a.book.name];
                let page: Option<i64> = ord.query_row(params![id, a.page_id], |r| r.get(0)).ok();
                let at = a.span.map(|s| s.start_b);
                let key = (later_shelf, id, page.is_none(), page, a.page_id, at.is_none(), at);
                assert!(last.is_none_or(|l| l <= key), "{} {a:?}: out of order", w.form);
                last = Some(key);
            }
            listed += row.attestations.len();
        }
    }
    listed
}

// الكتاب (row 667477) lists its places by book in the library's order (the
// dictionaries, then the gharib books), then volume and page, then the place on the page: two forms on one page stay
// two, in their order there (بالكتاب before الكتاب in المجموع المغيث ٦٩٩); the word twice on a page as one form is
// listed once (الأفعال ٢٦١ and ٢٦٩): 50 stored, 48 listed, as its root's words count it
#[test]
fn c1_a_words_places_by_book_page_and_place_each_once() {
    let lex = testdb();
    let row = only(&word(&lex, "testdata", 667_477)).clone();
    let got = places(&row);
    assert_eq!(got.len(), 48);
    assert_eq!(
        got[..8],
        [
            ("ayn", "341", "والكتاب"),
            ("sihah", "208", "الكتاب"),
            ("sihah", "208", "والكتاب"),
            ("muhkam", "776", "فالكتاب"),
            ("mujmal", "778", "الكتاب"),
            ("mujmal", "778", "والكتاب"),
            ("tajdid", "4367", "الكتاب"),
            ("tajdid", "4367", "والكتاب"),
        ]
    );
    let qutiyya: Vec<&str> = got.iter().filter(|p| p.0 == "qutiyya").map(|p| p.1).collect();
    assert_eq!(qutiyya, ["113", "134", "147", "152", "199", "201", "230", "255", "260", "261", "269", "270", "275"]);
    let books: Vec<&str> = got.iter().map(|p| p.0).collect();
    let first_gharib = books.iter().position(|b| *b == "gharibayn").unwrap();
    assert_eq!(books[first_gharib - 1], "qattaa", "the dictionaries, then the gharib books");
    assert_eq!(
        got[first_gharib..],
        [
            ("gharibayn", "1613", "الكتاب"),
            ("majmu", "15", "الكتاب"),
            ("mufradat", "699", "بالكتاب"),
            ("mufradat", "699", "الكتاب"),
            ("umdat", "370", "الكتاب"),
            ("umdat", "371", "والكتاب"),
            ("umdat", "371", "بالكتاب"),
            ("umdat", "374", "فالكتاب"),
            ("umdat", "375", "وبالكتاب"),
            ("bihar", "363", "والكتاب"),
            ("bihar", "363", "الكتاب"),
            ("bihar", "599", "الكتاب"),
        ]
    );
    let words = lex.words_of(keys::item_uuid(Some("root"), "كتب")).unwrap().unwrap().words;
    assert_eq!(words.iter().find(|w| w.id == uuid_of("testdata", 667_477)).unwrap().attestations, 48);
}

// over the test db: every word's places in that order, each once, its count the list's; 8,852 places of the
// 8,908 stored (the roots' words: those of a noun or particle are not a root's)
#[test]
fn c1_every_words_places_in_order_each_once() {
    let lex = testdb();
    let distinct: i64 = lexdb("testdata")
        .query_row(
            "SELECT count(*) FROM (SELECT DISTINCT a.derivative, a.book, a.page, a.form FROM attestations a
               JOIN derivatives d ON d.id = a.derivative JOIN items i ON i.id = d.item WHERE i.grp = 'root')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(every_words_places_in_order(&lex, "testdata"), usize::try_from(distinct).unwrap());
}

// on the full data: «الله» under أله (row 24498) lists الأفعال of ابن القوطية first,
// its pages in order with ٢٥٣ once (ص… ٣٤ · ٣٥ · ٤١ … ٢٤٨ · ٢٥٣ · ٢٥٥ …), then الأفعال of ابن القطاع, بحار الأنوار
// (a gharib book) last: 156 places of its 166 stored, as أله's words count it; وأيال (row 147) on بحار الأنوار
// 4322214, stored there with a place and again without, is listed once, with its place
#[test]
#[ignore = "full-data suite"]
fn c1_full_data_allah_lists_its_places_by_book_and_page_each_once() {
    let Some(lex) = open("data") else { return };
    let row = only(&word(&lex, "data", 24_498)).clone();
    let got = places(&row);
    assert_eq!(got.len(), 156);
    let qutiyya: Vec<&str> = got.iter().filter(|p| p.0 == "qutiyya").map(|p| p.1).collect();
    let want =
        "1 9 15 18 20 29 30 34 35 41 47 51 65 68 71 84 96 97 107 123 127 143 145 148 152 154 163 186 205 207 208 \
                209 214 218 222 229 230 231 234 237 242 248 253 255 257 260 270 271 276 285 286";
    assert_eq!(qutiyya, want.split(' ').collect::<Vec<_>>());
    let mut books: Vec<&str> = got.iter().map(|p| p.0).collect();
    books.dedup();
    assert_eq!(books, ["qutiyya", "qattaa", "bihar"]);
    let words = lex.words_of(keys::item_uuid(Some("root"), "أله")).unwrap().unwrap().words;
    assert_eq!(words.iter().find(|w| w.id == uuid_of("data", 24_498)).unwrap().attestations, 156);
    let row = only(&word(&lex, "data", 147)).clone();
    let there: Vec<_> = row.attestations.iter().filter(|a| a.page_id == 4_322_214).collect();
    assert_eq!(there.len(), 1, "{there:?}");
    assert_eq!((there[0].form.as_str(), there[0].span.map(|s| s.start_b)), ("وأيال", Some(923)));
}

// on the full data: الإبط's «معروف» is written by Ibn Fāris in the Mujmal and the Maqāyīs: weight 1,
// both references; نَسْتَبِقُ's «نَنْتَضِلُ» in al-Ṣiḥāḥ, Mukhtār al-Ṣiḥāḥ and Tajdīd al-Ṣiḥāḥ: weight 3
#[test]
#[ignore = "full-data suite"]
fn c4_full_data_weights_by_author() {
    let Some(lex) = open("data") else { return };
    let w = word(&lex, "data", 3_580);
    let row = only(&w);
    assert_eq!(row.form, "الإبط");
    let b = row.meanings.iter().find(|b| b.head == "معروف").unwrap();
    assert_eq!(b.weight, 1);
    let books: Vec<&str> = b.references.iter().map(|r| r.quote.book.name.as_str()).collect();
    assert_eq!(books, ["mujmal", "maqayis"]);
    let w = word(&lex, "data", 343_140);
    let row = only(&w);
    assert_eq!(row.form, "نَسْتَبِقُ");
    let b = row.meanings.iter().find(|b| b.head == "نَنْتَضِلُ").unwrap();
    assert_eq!(b.weight, 3);
    let mut books: Vec<&str> = b.references.iter().map(|r| r.quote.book.name.as_str()).collect();
    books.sort_unstable();
    assert_eq!(books, ["mukhtar", "sihah", "tajdid"]);
    assert_eq!(row.meanings[0].weight, 3, "the heaviest first");
}

// on the full data: every link of a row shows under its row, two alike once: 125,692 link rows, 125,634
// references, 53 rows having two alike, as أرر's الأَرُّ, its synonym الْجِمَاعُ at one passage of Lisān twice, of
// الأَرُّ and of والأَرُّ (measured 2026-12-01); opening each word of كتب stays within the budget of a branch
// (under 50 ms, in release); the slowest is printed
#[test]
#[ignore = "full-data suite"]
fn c5_full_data_links_show_once_and_a_word_opens_within_budget() {
    let Some(lex) = open("data") else { return };
    let start = Instant::now();
    let (links, shown) = every_link_shows_once(&lex, "data", true);
    eprintln!("C5: {links} links, {shown} shown, each once, in {:.1} s", start.elapsed().as_secs_f64());
    assert_eq!((links, shown), (125_692, 125_634));
    let keys: Vec<String> = lexdb("data")
        .prepare("SELECT d.key FROM derivatives d JOIN items i ON i.id = d.item WHERE i.display = 'كتب' ORDER BY d.id")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    let (mut slowest, mut which) = (0.0, String::new());
    for key in &keys {
        let start = Instant::now();
        let w = lex.word(keys::derivative_uuid(key)).unwrap().unwrap();
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        if ms > slowest {
            (slowest, which) = (ms, w.rows[0].form.clone());
        }
    }
    println!("words of كتب: {} opened, the slowest {which} in {slowest:.2} ms", keys.len());
    if !cfg!(debug_assertions) {
        assert!(slowest < 50.0, "{which}: {slowest:.1} ms");
    }
}

// an item by its UUID on the full data: the lookup's item with no form matched, within the lookup's budget (under
// 100 ms, in release); each time printed
#[test]
#[ignore = "full-data suite"]
fn c5_full_data_an_item_by_its_uuid_within_budget() {
    let Some(lex) = open("data") else { return };
    for w in ["كتب", "قول", "روح", "عرض", "إذا"] {
        for found in lex.lookup(w).unwrap().items {
            lex.item_by_id(found.id).unwrap(); // warm, as after the first search
            let start = Instant::now();
            let item = lex.item_by_id(found.id).unwrap().unwrap();
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            println!("item {} by its UUID: {ms:.1} ms", item.display);
            assert_eq!(item.via, Via::Id);
            assert_eq!((&item.links, &item.counts, &item.meanings), (&found.links, &found.counts, &found.meanings));
            assert_eq!((&item.root_meanings, &item.entries), (&found.root_meanings, &found.entries));
            if !cfg!(debug_assertions) {
                assert!(ms < 100.0, "item {}: {ms:.1} ms", item.display);
            }
        }
    }
}

// on the full data: opening a root lists its words with their counts of meanings and of
// links within the budget of a branch (under 50 ms, in release), عرض's 1,340 words the largest; the time and the
// words with no meaning but links are printed for the report
#[test]
#[ignore = "full-data suite"]
fn c1_full_data_a_roots_words_with_their_links_within_budget() {
    let Some(lex) = open("data") else { return };
    for root in ["كتب", "عرض"] {
        let id = keys::item_uuid(Some("root"), root);
        let words = lex.words_of(id).unwrap().unwrap().words; // warm, as after the lookup
        let runs = 5;
        let start = Instant::now();
        for _ in 0..runs {
            lex.words_of(id).unwrap();
        }
        let ms = start.elapsed().as_secs_f64() * 1000.0 / f64::from(runs);
        let opening = words.iter().filter(|w| w.meanings == 0 && w.links > 0).count();
        println!("words of {root}: {} in {ms:.1} ms; {opening} with no meaning open to their links", words.len());
        if !cfg!(debug_assertions) {
            assert!(ms < 50.0, "words of {root}: {ms:.1} ms");
        }
    }
}

// on the full data: what the screen calls to open a searched word, each within its budget
// (in release): the lookup of العرض (under 100 ms), its first item's words (عرض's 1,340, a branch: under 50 ms) and its
// first matched word, the one that opens (العرض, row 505963, 24 meanings: a branch, under 50 ms); the times printed
#[test]
#[ignore = "full-data suite"]
fn b8_full_data_a_searched_word_opens_within_budget() {
    let Some(lex) = open("data") else { return };
    let r = lex.lookup("العرض").unwrap();
    let item = &r.items[0];
    let first = &item.matched_words[0];
    assert_eq!((item.display.as_str(), item.named, first.form.as_str()), ("عرض", false, "العرض"));
    assert_eq!((first.id, first.row, first.meanings.len()), (uuid_of("data", 505_963), 0, 24));
    let mean = |f: &dyn Fn()| {
        f(); // warm, as after the first search
        let runs = 5;
        let start = Instant::now();
        for _ in 0..runs {
            f();
        }
        start.elapsed().as_secs_f64() * 1000.0 / f64::from(runs)
    };
    let lookup = mean(&|| assert_eq!(lex.lookup("العرض").unwrap().items[0].id, item.id));
    let words = mean(&|| assert_eq!(lex.words_of(item.id).unwrap().unwrap().words.len(), 1_340));
    let word = mean(&|| assert_eq!(lex.word(first.id).unwrap().unwrap().rows[first.row].form, first.form));
    println!("B8: lookup العرض {lookup:.1} ms, its words {words:.1} ms, its first matched word {word:.2} ms");
    if !cfg!(debug_assertions) {
        assert!(lookup < 100.0 && words < 50.0 && word < 50.0, "{lookup:.1}, {words:.1}, {word:.1} ms");
    }
}
