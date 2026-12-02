//! Translations, export, import, history and bookmarks: user.db, and what its UUIDs name in the
//! test db, and in a new lexicon.db made from it.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use sibawayh_db::firstrun::build_ids;
use sibawayh_db::{
    keys, Bookmark, Error, Font, Interface, InterfaceChange, Language, Languages, Lexicon, Loopback, Mark, NodeKind,
    Pick, Tally, Theme, Translation, UserData, UserDb, View,
};
use tempfile::TempDir;
use uuid::Uuid;

/// The committed test db (testdata/).
fn testdata() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata")
}

/// lexicon.db at `lexicon` with books.db and a UUID index built for it in `dir`.
fn lexicon(lexicon: &Path, dir: &Path) -> Lexicon {
    let ids = dir.join("ids.db");
    if !ids.exists() {
        build_ids(lexicon, &ids, &mut |_| std::ops::ControlFlow::Continue(())).unwrap();
    }
    let mut lex = Lexicon::open(lexicon, Some(&testdata().join("books.db"))).unwrap();
    lex.attach_ids(&ids).unwrap();
    lex
}

fn kitab() -> Uuid {
    keys::derivative_uuid("root:كتب|كِتاب|فِعال|n")
}

fn kitaba() -> Uuid {
    keys::derivative_uuid("root:كتب|كِتابة|فِعالة|n")
}

fn ktb() -> Uuid {
    keys::item_uuid(Some("root"), "كتب")
}

/// A translation of the node `id` of `lex`, as the API adds one.
fn tr(lex: &Lexicon, id: Uuid, lang: &str, text: &str) -> Translation {
    let node = lex.node(id).unwrap().unwrap();
    Translation { target: id, kind: node.kind, label: node.label, lang: lang.into(), text: text.into() }
}

fn texts(ts: &[Translation]) -> Vec<(&str, &str)> {
    ts.iter().map(|t| (t.lang.as_str(), t.text.as_str())).collect()
}

// a translation on an item or a word, by its UUID, several per language, kept in user.db across a
// restart; read by node and language; deleted by its text
#[test]
fn f1_a_translation_on_any_item_or_word_is_kept_and_read_back() {
    let dir = TempDir::new().unwrap();
    let lex = lexicon(&testdata().join("lexicon.db"), dir.path());
    assert_eq!(lex.node(kitab()).unwrap().unwrap().kind, NodeKind::Word);
    assert_eq!(lex.node(ktb()).unwrap().unwrap().label, "كتب");
    assert_eq!(lex.node(Uuid::nil()).unwrap(), None);
    let path = dir.path().join("user.db");
    let user = UserDb::open(&path).unwrap();
    let added = user.add_translation(tr(&lex, kitab(), " EN ", "  a   book ")).unwrap();
    assert_eq!((added.lang.as_str(), added.text.as_str(), added.label.as_str()), ("en", "a book", "كِتاب"));
    user.add_translation(tr(&lex, kitab(), "en", "writing")).unwrap();
    user.add_translation(tr(&lex, kitab(), "fr", "livre")).unwrap();
    user.add_translation(tr(&lex, ktb(), "en", "to write")).unwrap();
    drop(user);
    let user = UserDb::open(&path).unwrap();
    assert_eq!(
        texts(&user.translations(Some(kitab()), None).unwrap()),
        [("en", "a book"), ("en", "writing"), ("fr", "livre")]
    );
    assert_eq!(texts(&user.translations(Some(kitab()), Some("FR")).unwrap()), [("fr", "livre")]);
    assert_eq!(texts(&user.translations(Some(ktb()), None).unwrap()), [("en", "to write")]);
    assert_eq!(user.translations(None, None).unwrap().len(), 4);
    // deleted by its text, compared as translations are
    let gone = user.delete_translation(kitab(), "en", "A BOOK").unwrap().unwrap();
    assert_eq!(gone.text, "a book");
    assert_eq!(user.delete_translation(kitab(), "en", "a book").unwrap(), None);
    assert_eq!(texts(&user.translations(Some(kitab()), None).unwrap()), [("en", "writing"), ("fr", "livre")]);
    // an empty translation or a language that is not a code is refused
    assert!(matches!(user.add_translation(tr(&lex, kitab(), "en", " \u{064E} ")), Err(Error::Invalid(_))));
    assert!(matches!(user.add_translation(tr(&lex, kitab(), "e n", "book")), Err(Error::Invalid(_))));
}

// "book" twice on كِتاب is refused, also as "Book" or " book "; "writing" too is accepted; "book" in
// another language, or on another word, is another translation; the Arabic marks are ignored, other accents count
#[test]
fn f2_no_duplicates_ignoring_case_marks_and_spaces_variants_allowed() {
    let dir = TempDir::new().unwrap();
    let lex = lexicon(&testdata().join("lexicon.db"), dir.path());
    let user = UserDb::open_in_memory().unwrap();
    user.add_translation(tr(&lex, kitab(), "en", "book")).unwrap();
    for again in ["book", "Book", " book ", "BOOK"] {
        let e = user.add_translation(tr(&lex, kitab(), "en", again)).unwrap_err();
        assert!(matches!(e, Error::Duplicate(_)), "{again}: {e}");
        assert!(matches!(user.add_translation(tr(&lex, kitab(), "EN", again)), Err(Error::Duplicate(_))), "{again}");
    }
    user.add_translation(tr(&lex, kitab(), "en", "writing")).unwrap();
    user.add_translation(tr(&lex, kitab(), "de", "book")).unwrap();
    user.add_translation(tr(&lex, kitaba(), "en", "book")).unwrap();
    assert_eq!(texts(&user.translations(Some(kitab()), Some("en")).unwrap()), [("en", "book"), ("en", "writing")]);
    user.add_translation(tr(&lex, kitab(), "fr", "pêche")).unwrap();
    user.add_translation(tr(&lex, kitab(), "fr", "péché")).unwrap();
    assert!(matches!(user.add_translation(tr(&lex, kitab(), "fr", "pe\u{0302}che")), Err(Error::Duplicate(_))));
    user.add_translation(tr(&lex, kitab(), "ar", "كِتَابٌ")).unwrap();
    assert!(matches!(user.add_translation(tr(&lex, kitab(), "ar", "كتـاب")), Err(Error::Duplicate(_))));
    assert_eq!(user.translations(None, None).unwrap().len(), 7);
}

/// A copy of the test db's lexicon.db in `dir` as a new release could ship it: more rows (an item and a word
/// added at the end), and the word كِتابة's key changed, so its UUID is gone.
fn new_release(dir: &Path) -> PathBuf {
    let path = dir.join("lexicon.db");
    std::fs::copy(testdata().join("lexicon.db"), &path).unwrap();
    let c = Connection::open(&path).unwrap();
    c.execute_batch(
        "CREATE TEMP TABLE i AS SELECT * FROM items WHERE display = 'كتب' AND grp = 'root';
         UPDATE i SET id = (SELECT max(id) + 1 FROM main.items), display = 'كتبز';
         INSERT INTO items SELECT * FROM i;
         CREATE TEMP TABLE d AS SELECT * FROM derivatives WHERE key = 'root:كتب|كِتاب|فِعال|n';
         UPDATE d SET id = (SELECT max(id) + 1 FROM main.derivatives), key = key || 'ز', form = form || 'ز';
         INSERT INTO derivatives SELECT * FROM d;
         UPDATE derivatives SET key = key || '-2' WHERE key = 'root:كتب|كِتابة|فِعالة|n';",
    )
    .unwrap();
    drop(c);
    path
}

// a new lexicon.db (more rows): every translation is still on its item or word, since it is kept by
// UUID; one whose UUID the new lexicon has no longer is kept and listed, never deleted; a bookmark too
#[test]
fn f3_translations_survive_a_new_lexicon_and_a_lost_uuid_keeps_its_own() {
    let (old, new) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let before = lexicon(&testdata().join("lexicon.db"), old.path());
    let user = UserDb::open(&old.path().join("user.db")).unwrap();
    for (id, text) in [(ktb(), "to write"), (kitab(), "book"), (kitaba(), "writing")] {
        user.add_translation(tr(&before, id, "en", text)).unwrap();
    }
    user.add_bookmark(Mark::Word { id: kitaba() }, Some("كِتابة".into())).unwrap();
    user.add_bookmark(Mark::Word { id: kitab() }, Some("كِتاب".into())).unwrap();
    drop(before);
    let after = lexicon(&new_release(new.path()), new.path());
    let n: i64 = Connection::open(new.path().join("lexicon.db"))
        .unwrap()
        .query_row("SELECT (SELECT count(*) FROM items) + (SELECT count(*) FROM derivatives)", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 128 + 4693 + 2, "more rows");
    assert_eq!(after.node(ktb()).unwrap().unwrap().label, "كتب");
    assert_eq!(after.node(kitab()).unwrap().unwrap().label, "كِتاب");
    assert_eq!(after.node(kitaba()).unwrap(), None, "its key changed");
    let all = user.translations(None, None).unwrap();
    assert_eq!(all.len(), 3, "nothing deleted");
    let ids: BTreeSet<Uuid> = all.iter().map(|t| t.target).collect();
    assert_eq!(after.found(&ids).unwrap(), BTreeSet::from([ktb(), kitab()]));
    let lost: Vec<&Translation> = all.iter().filter(|t| t.target == kitaba()).collect();
    assert_eq!((lost[0].label.as_str(), lost[0].text.as_str()), ("كِتابة", "writing"), "listed with its label");
    assert_eq!(texts(&user.translations(Some(kitab()), None).unwrap()), [("en", "book")]);
    let marks: BTreeSet<Uuid> = user
        .bookmarks()
        .unwrap()
        .iter()
        .filter_map(|b| if let Mark::Word { id } = b.mark { Some(id) } else { None })
        .collect();
    assert_eq!(marks.len(), 2, "kept");
    assert_eq!(after.found(&marks).unwrap(), BTreeSet::from([kitab()]));
    assert!(after.found(&BTreeSet::new()).unwrap().is_empty());
}

// every lookup goes into the history, kept across a restart, the latest first, cleaned as the search
// cleans it, once each (a lookup again moves it to the top); clearing it leaves bookmarks, translations, settings
#[test]
fn j2_history_kept_latest_first_and_cleared_alone() {
    let dir = TempDir::new().unwrap();
    let lex = lexicon(&testdata().join("lexicon.db"), dir.path());
    let path = dir.path().join("user.db");
    let user = UserDb::open(&path).unwrap();
    for q in ["كتب", " قول ", "فتح", "كتب"] {
        user.add_history(q).unwrap();
    }
    assert!(matches!(user.add_history("  "), Err(Error::Invalid(_))));
    user.add_bookmark(Mark::Word { id: kitab() }, Some("كِتاب".into())).unwrap();
    user.add_translation(tr(&lex, kitab(), "en", "book")).unwrap();
    user.set_loopback(Loopback { enabled: true, port: 9000 }).unwrap();
    drop(user);
    let user = UserDb::open(&path).unwrap();
    let h = user.history().unwrap();
    assert_eq!(h.iter().map(|h| h.query.as_str()).collect::<Vec<_>>(), ["كتب", "فتح", "قول"]);
    assert!(h.iter().all(|h| h.at.len() == 24 && h.at.ends_with('Z')), "{h:?}");
    assert!(h.windows(2).all(|w| w[0].at >= w[1].at));
    assert_eq!(user.clear_history().unwrap(), 3);
    assert!(user.history().unwrap().is_empty());
    assert_eq!(user.bookmarks().unwrap().len(), 1);
    assert_eq!(user.translations(None, None).unwrap().len(), 1);
    assert_eq!(user.loopback().unwrap(), Loopback { enabled: true, port: 9000 });
}

// a word or an item by its UUID, a page by its book and page, bookmarked once, the latest first; deleted
// by its mark; the pages and nodes the lexicon has are found
#[test]
fn j2_bookmarks_of_words_items_and_pages() {
    let dir = TempDir::new().unwrap();
    let lex = lexicon(&testdata().join("lexicon.db"), dir.path());
    let user = UserDb::open_in_memory().unwrap();
    let page = Mark::Page { book: "lisan".into(), page: 1_444_746 };
    user.add_bookmark(Mark::Item { id: ktb() }, Some("كتب".into())).unwrap();
    user.add_bookmark(page.clone(), Some("ignored".into())).unwrap();
    user.add_bookmark(Mark::Word { id: kitab() }, Some("كِتاب".into())).unwrap();
    assert!(matches!(user.add_bookmark(page.clone(), None), Err(Error::Duplicate(_))));
    assert!(matches!(user.add_bookmark(Mark::Word { id: kitab() }, None), Err(Error::Duplicate(_))));
    let bs = user.bookmarks().unwrap();
    assert_eq!(
        bs.iter().map(|b| (b.mark.clone(), b.label.clone())).collect::<Vec<_>>(),
        [
            (Mark::Word { id: kitab() }, Some("كِتاب".into())),
            (page.clone(), None),
            (Mark::Item { id: ktb() }, Some("كتب".into())),
        ]
    );
    // a page of any book of books.db, a gharib book the lexicon does not cite included (zajjaj-maani)
    let pages = BTreeSet::from([
        ("lisan".to_string(), 1_444_746),
        ("lisan".into(), 1),
        ("nosuch".into(), 1_444_746),
        ("zajjaj-maani".into(), 842_178),
    ]);
    let found = lex.pages(&pages).unwrap();
    assert_eq!(
        found.keys().cloned().collect::<BTreeSet<_>>(),
        BTreeSet::from([("lisan".to_string(), 1_444_746), ("zajjaj-maani".into(), 842_178)])
    );
    let zajjaj = &found[&("zajjaj-maani".to_string(), 842_178)];
    assert_eq!(
        (zajjaj.book.title.as_str(), zajjaj.book.author.as_str(), zajjaj.volume.as_str(), zajjaj.page.as_str()),
        ("معاني القرآن وإعرابه", "الزجاج", "1", "381")
    );
    let gone: Bookmark = user.delete_bookmark(&page).unwrap().unwrap();
    assert_eq!(gone.mark, page);
    assert_eq!(user.delete_bookmark(&page).unwrap(), None);
    assert_eq!(user.delete_bookmark(&Mark::Item { id: ktb() }).unwrap().unwrap().label.as_deref(), Some("كتب"));
    assert_eq!(user.bookmarks().unwrap().len(), 1);
}

fn pick(translations: Option<&str>, bookmarks: bool, history: bool, settings: bool) -> Pick {
    Pick { translations: translations.map(|l| Languages::parse(l).unwrap()), bookmarks, history, settings }
}

// an export holds only the parts picked (the translations of chosen languages); importing it into
// another user.db adds what is not there and skips what is (a translation as translations are compared), and leaves its
// settings alone unless picked; picked, the interface's are written, the loopback's never exported nor imported
//
#[test]
fn j1_export_holds_what_was_picked_and_import_skips_duplicates() {
    let dir = TempDir::new().unwrap();
    let lex = lexicon(&testdata().join("lexicon.db"), dir.path());
    let from = UserDb::open_in_memory().unwrap();
    from.add_translation(tr(&lex, kitab(), "en", "book")).unwrap();
    from.add_translation(tr(&lex, kitab(), "en", "writing")).unwrap();
    from.add_translation(tr(&lex, kitab(), "fr", "livre")).unwrap();
    from.add_bookmark(Mark::Word { id: kitab() }, Some("كِتاب".into())).unwrap();
    from.add_history("كتب").unwrap();
    from.set_loopback(Loopback { enabled: true, port: 9000 }).unwrap();
    let theirs = Interface {
        language: Language::En,
        font: Font::ScheherazadeNew,
        font_size: 22,
        // the reading theme, carried from the export to the import
        theme: Theme::Reading,
        view: View::Simple,
        translation_language: "pt-br".into(),
    };
    from.set_interface(theirs.clone().into()).unwrap();

    let file = from.export(&pick(Some("en"), false, false, false)).unwrap();
    let json = serde_json::to_value(&file).unwrap();
    assert_eq!(json.as_object().unwrap().keys().collect::<Vec<_>>(), ["format", "translations", "version"]);
    assert_eq!(texts(file.translations.as_ref().unwrap()), [("en", "book"), ("en", "writing")]);
    let whole = from.export(&pick(Some("all"), true, true, true)).unwrap();
    assert_eq!(whole.translations.as_ref().unwrap().len(), 3);
    let settings = serde_json::to_value(whole.settings.as_ref().unwrap()).unwrap();
    assert_eq!(settings.as_object().unwrap().keys().collect::<Vec<_>>(), ["interface"], "never the loopback's");
    assert_eq!(whole.settings.as_ref().unwrap().interface, theirs.clone().into());
    assert_eq!(whole.history.as_ref().unwrap()[0].query, "كتب");

    let to = UserDb::open_in_memory().unwrap();
    to.add_translation(tr(&lex, kitab(), "en", "Book ")).unwrap();
    to.set_loopback(Loopback { enabled: false, port: 1234 }).unwrap();
    let mine = to.set_interface(InterfaceChange { font_size: Some(30), ..Default::default() }).unwrap();
    // the whole file, only its English translations picked
    let only_en = whole.clone().picked(&pick(Some("en"), false, false, false)).unwrap();
    let report = to.import(&only_en).unwrap();
    assert_eq!(report.translations, Some(Tally { added: 1, skipped: 1 }));
    assert_eq!((report.bookmarks, report.history, report.settings), (None, None, None));
    assert_eq!(texts(&to.translations(None, None).unwrap()), [("en", "Book"), ("en", "writing")]);
    assert!(to.bookmarks().unwrap().is_empty() && to.history().unwrap().is_empty());
    assert_eq!(to.loopback().unwrap(), Loopback { enabled: false, port: 1234 }, "settings untouched");
    assert_eq!(to.interface().unwrap(), mine, "settings untouched");
    // all of it, twice: the second time everything is skipped, nothing duplicated
    let all = whole.clone().picked(&pick(Some("all"), true, true, true)).unwrap();
    let first = to.import(&all).unwrap();
    assert_eq!(first.translations, Some(Tally { added: 1, skipped: 2 }));
    assert_eq!(first.settings, Some(Tally { added: 6, skipped: 0 }), "the interface's six settings");
    assert_eq!(to.interface().unwrap(), theirs);
    assert_eq!(
        (first.bookmarks, first.history),
        (Some(Tally { added: 1, skipped: 0 }), Some(Tally { added: 1, skipped: 0 }))
    );
    let again = to.import(&all).unwrap();
    assert_eq!(again.translations, Some(Tally { added: 0, skipped: 3 }));
    assert_eq!(again.bookmarks, Some(Tally { added: 0, skipped: 1 }));
    assert_eq!(to.translations(None, None).unwrap().len(), 3);
    assert_eq!(to.bookmarks().unwrap(), from.bookmarks().unwrap(), "with its time");
    assert_eq!(to.loopback().unwrap(), Loopback { enabled: false, port: 1234 }, "never the loopback's");
}

// an import sets only the interface settings the file has, the others untouched; a font size the settings
// do not take, or a value not among the choices, is refused, nothing imported
#[test]
fn j1_k2_import_sets_only_the_settings_in_the_file() {
    let to = UserDb::open_in_memory().unwrap();
    let mine = to
        .set_interface(InterfaceChange { font_size: Some(30), view: Some(View::Simple), ..Default::default() })
        .unwrap();
    let file: UserData = serde_json::from_str(
        r#"{"format":"sibawayh-user-data","version":1,"settings":{"interface":{"theme":"dark"}}}"#,
    )
    .unwrap();
    let report = to.import(&file.picked(&pick(None, false, false, true)).unwrap()).unwrap();
    assert_eq!(report.settings, Some(Tally { added: 1, skipped: 0 }));
    assert_eq!(to.interface().unwrap(), Interface { theme: Theme::Dark, ..mine.clone() });
    let big =
        r#"{"format":"sibawayh-user-data","version":1,"settings":{"interface":{"font_size":40,"theme":"light"}}}"#;
    // a preferred translation language that is not a language code
    let bad_language =
        r#"{"format":"sibawayh-user-data","version":1,"settings":{"interface":{"translation_language":"e n"}}}"#;
    for bad in [big, bad_language] {
        let file: UserData = serde_json::from_str(bad).unwrap();
        assert!(matches!(file.picked(&pick(None, false, false, true)), Err(Error::Invalid(_))), "{bad}");
    }
    for bad in [
        r#"{"font":"Arial"}"#,
        r#"{"language":"fr"}"#,
        r#"{"theme":"blue"}"#,
        r#"{"view":"expert"}"#,
        r#"{"colour":1}"#,
    ] {
        let json = format!(r#"{{"format":"sibawayh-user-data","version":1,"settings":{{"interface":{bad}}}}}"#);
        assert!(serde_json::from_str::<UserData>(&json).is_err(), "{bad}");
    }
    assert_eq!(to.interface().unwrap(), Interface { theme: Theme::Dark, ..mine });
    assert_eq!(
        Interface::default(),
        Interface {
            language: Language::Ar,
            font: Font::Amiri,
            font_size: 18,
            theme: Theme::Light,
            view: View::Advanced,
            translation_language: String::new(),
        }
    );
}

// a file that is not an export of this version, or holds a translation that cannot be kept, is refused whole:
// nothing is imported
#[test]
fn j1_a_bad_file_is_refused_whole() {
    let to = UserDb::open_in_memory().unwrap();
    let mut file = to.export(&pick(Some("all"), true, true, true)).unwrap();
    file.format = "other".into();
    assert!(matches!(file.clone().picked(&pick(Some("all"), false, false, false)), Err(Error::Invalid(_))));
    file.format = sibawayh_db::user::FORMAT.into();
    file.version = 2;
    assert!(matches!(file.clone().picked(&pick(Some("all"), false, false, false)), Err(Error::Invalid(_))));
    file.version = 1;
    let t = |text: &str| Translation {
        target: kitab(),
        kind: NodeKind::Word,
        label: "كِتاب".into(),
        lang: "en".into(),
        text: text.into(),
    };
    file.translations = Some(vec![t("book"), t("  ")]);
    assert!(matches!(file.clone().picked(&pick(Some("all"), false, false, false)), Err(Error::Invalid(_))));
    // a bad translation in a language not picked is not read
    file.translations = Some(vec![t("book"), Translation { lang: "fr".into(), ..t(" ") }]);
    let ok = file.picked(&pick(Some("en"), false, false, false)).unwrap();
    assert_eq!(to.import(&ok).unwrap().translations, Some(Tally { added: 1, skipped: 0 }));
    assert!(matches!(Languages::parse("en,,fr"), Err(Error::Invalid(_))));
    assert!(pick(None, false, false, false).is_empty());
}

// an imported time that is not one user.db writes (UTC, ISO 8601 to the millisecond) is refused,
// the file whole; nor one later than now: it would hold its lookup above every new one
#[test]
fn j1_an_imported_time_that_is_not_one_is_refused() {
    let to = UserDb::open_in_memory().unwrap();
    let mut file = to.export(&pick(None, true, true, false)).unwrap();
    let good = "2026-01-01T10:00:00.123Z";
    for bad in [
        "9999-zzz",
        "not a time",
        "",
        "2026-11-24 10:00:00",
        "2026-11-24T10:00:00Z",
        "2026-13-24T10:00:00.123Z",
        "2026-00-24T10:00:00.123Z",
        "2026-11-00T10:00:00.123Z",
        "2026-11-32T10:00:00.123Z",
        "2026-11-24T24:00:00.123Z",
        "2026-11-24T10:60:00.123Z",
        "2026-11-24T10:00:60.123Z",
        "2999-01-01T00:00:00.000Z",
        "9999-12-31T23:59:59.999Z",
    ] {
        file.history = Some(vec![sibawayh_db::HistoryEntry { query: "قول".into(), at: bad.into() }]);
        file.bookmarks = Some(vec![]);
        assert!(
            matches!(file.clone().picked(&pick(None, true, true, false)), Err(Error::Invalid(_))),
            "history {bad:?}"
        );
        file.history = Some(vec![]);
        file.bookmarks =
            Some(vec![Bookmark { mark: Mark::Word { id: kitab() }, label: Some("كِتاب".into()), at: bad.into() }]);
        assert!(
            matches!(file.clone().picked(&pick(None, true, true, false)), Err(Error::Invalid(_))),
            "bookmark {bad:?}"
        );
    }
    file.history = Some(vec![sibawayh_db::HistoryEntry { query: "قول".into(), at: good.into() }]);
    file.bookmarks = Some(vec![]);
    let report = to.import(&file.picked(&pick(None, true, true, false)).unwrap()).unwrap();
    assert_eq!(report.history, Some(Tally { added: 1, skipped: 0 }));
    to.add_history("كتب").unwrap();
    assert_eq!(to.history().unwrap()[0].query, "كتب", "a new lookup is on top");
}
