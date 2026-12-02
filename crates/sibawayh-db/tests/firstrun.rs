//! The first-run build, on the test db: packed as the installer ships it, then built as the first launch does.
//! The full-data test at the end (`-- --ignored`) does the same on the real dbs in data/ and writes its measurements
//! to target/review/first-run.txt.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

mod common;

use std::fmt::Write as _;
use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::{content_hash, fts, schema, sha256, testdata};
use sibawayh_db::firstrun::{self, Progress, Step, BUILT, IDS_DB, MANIFEST};
use sibawayh_db::{keys, Error};
use tempfile::TempDir;

const DBS: [&str; 2] = ["lexicon.db", "books.db"];

/// The test db packed into `<tmp>/packed`.
fn packed() -> TempDir {
    let tmp = TempDir::new().unwrap();
    firstrun::pack(&testdata(), &tmp.path().join("packed"), &DBS, 3, 2).unwrap();
    tmp
}

/// Builds, recording each progress report.
fn build(packed: &Path, data: &Path) -> Vec<Progress> {
    let mut seen = Vec::new();
    firstrun::build(packed, data, &mut |p| {
        seen.push(p);
        ControlFlow::Continue(())
    })
    .unwrap();
    seen
}

// the built dbs hold exactly the source's rows, its schema, and FTS indexes that find the same rows
#[test]
fn a2_build_restores_the_source_dbs() {
    let tmp = packed();
    let (packed, data) = (tmp.path().join("packed"), tmp.path().join("data"));
    build(&packed, &data);
    for db in DBS {
        let (src, built) = (testdata().join(db), data.join(db));
        assert_eq!(schema(&built), schema(&src), "{db}: schema");
        assert_eq!(content_hash(&built), content_hash(&src), "{db}: rows");
    }
    let (src, built) = (testdata().join("lexicon.db"), data.join("lexicon.db"));
    let hits = fts(&src, "meanings_fts", "كتاب");
    assert!(!hits.is_empty());
    assert_eq!(fts(&built, "meanings_fts", "كتاب"), hits);
    let (src, built) = (testdata().join("books.db"), data.join("books.db"));
    let hits = fts(&src, "pages_fts", "تحتاج");
    assert!(!hits.is_empty());
    assert_eq!(fts(&built, "pages_fts", "تحتاج"), hits);
}

// the shipped form leaves out the indexes, the FTS and the derived columns, and says so in its manifest
#[test]
fn a2_pack_leaves_out_what_can_be_rebuilt() {
    let tmp = packed();
    let packed = tmp.path().join("packed");
    let m = firstrun::manifest(&packed).unwrap();
    let lex = &m.dbs[0];
    assert_eq!((lex.name.as_str(), lex.packed.as_str()), ("lexicon.db", "lexicon.db.zst"));
    assert_eq!(lex.indexes.len(), 27, "the 20 of 2026-11-24 and the seven of gharib");
    assert_eq!(lex.fts.len(), 1);
    let derived: Vec<String> = lex.derived.iter().map(|d| format!("{}.{}", d.table, d.column)).collect();
    assert_eq!(
        derived,
        ["items.search", "variants.search", "derivatives.bare", "derivatives.folded", "meanings.search"]
    );
    assert_eq!(m.dbs[1].derived.len(), 1);
    assert_eq!(lex.source_sha256, sha256(&testdata().join("lexicon.db")));
    assert_eq!(lex.packed_sha256, sha256(&packed.join("lexicon.db.zst")));
    // the packed file is far smaller than the db
    let zst = fs::metadata(packed.join("books.db.zst")).unwrap().len();
    assert!(zst * 3 < fs::metadata(testdata().join("books.db")).unwrap().len(), "{zst}");
}

// the progress names the four steps, in order, each from 0 to its whole, never going back
#[test]
fn a2_progress_names_each_step_in_order() {
    let tmp = packed();
    let seen = build(&tmp.path().join("packed"), &tmp.path().join("data"));
    let mut steps: Vec<Step> = seen.iter().map(|p| p.step).collect();
    steps.dedup();
    assert_eq!(steps, [Step::Decompress, Step::Indexes, Step::Search, Step::Ids]);
    for step in steps {
        let of: Vec<&Progress> = seen.iter().filter(|p| p.step == step).collect();
        assert_eq!(of[0].done, 0, "{step:?} starts at 0");
        let last = of[of.len() - 1];
        assert!(last.total > 0 && last.done == last.total, "{step:?} ends at its whole: {last:?}");
        assert!(of.windows(2).all(|w| w[0].done <= w[1].done && w[0].total == w[1].total), "{step:?}");
        assert!(of.len() > 2, "{step:?} reports its progress, not only its start and end");
    }
    let names: Vec<String> = [Step::Decompress, Step::Indexes, Step::Search, Step::Ids]
        .iter()
        .map(|s| serde_json::to_string(s).unwrap())
        .collect();
    assert_eq!(names, ["\"decompress\"", "\"indexes\"", "\"search\"", "\"ids\""]);
}

// a finished build is kept: the second launch does not build again
#[test]
fn a2_second_launch_skips_the_build() {
    let tmp = packed();
    let (packed, data) = (tmp.path().join("packed"), tmp.path().join("data"));
    assert!(!firstrun::is_built(&packed, &data).unwrap());
    let mut calls = 0;
    assert!(firstrun::ensure(&packed, &data, &mut |_| {
        calls += 1;
        ControlFlow::Continue(())
    })
    .unwrap());
    assert!(calls > 0);
    assert!(firstrun::is_built(&packed, &data).unwrap());
    let before = fs::metadata(data.join("lexicon.db")).unwrap().modified().unwrap();
    let mut calls = 0;
    assert!(!firstrun::ensure(&packed, &data, &mut |_| {
        calls += 1;
        ControlFlow::Continue(())
    })
    .unwrap());
    assert_eq!(calls, 0, "the second launch reports no step");
    assert_eq!(fs::metadata(data.join("lexicon.db")).unwrap().modified().unwrap(), before);
}

// stopped at any step, the data never counts as built; the next launch builds it whole
#[test]
fn a2_interrupted_build_never_opens_half_built_data() {
    let tmp = packed();
    let (packed, data) = (tmp.path().join("packed"), tmp.path().join("data"));
    for stop in [Step::Decompress, Step::Indexes, Step::Search, Step::Ids] {
        let err = firstrun::build(&packed, &data, &mut |p| {
            if p.step == stop && p.done > 0 {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        })
        .unwrap_err();
        assert!(matches!(err, Error::Cancelled), "{stop:?}: {err}");
        assert!(!firstrun::is_built(&packed, &data).unwrap(), "{stop:?}");
        assert!(
            !data.join(BUILT).exists() && !data.join("lexicon.db").exists(),
            "{stop:?}: nothing half-built in place"
        );
    }
    // a crash leaves what it leaves: a stray work folder, a truncated db with no mark
    fs::write(data.join("lexicon.db"), b"half").unwrap();
    assert!(!firstrun::is_built(&packed, &data).unwrap());
    assert!(firstrun::ensure(&packed, &data, &mut |_| ControlFlow::Continue(())).unwrap());
    assert_eq!(content_hash(&data.join("lexicon.db")), content_hash(&testdata().join("lexicon.db")));
    assert!(!data.join(".building").exists());
}

// an earlier build stops counting as built as soon as a new build starts, so an update cut short is not opened
#[test]
fn a2_a_rebuild_cut_short_unmarks_the_old_build() {
    let tmp = packed();
    let (packed, data) = (tmp.path().join("packed"), tmp.path().join("data"));
    build(&packed, &data);
    let err = firstrun::build(&packed, &data, &mut |p| {
        if p.step == Step::Indexes {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    })
    .unwrap_err();
    assert!(matches!(err, Error::Cancelled));
    assert!(!firstrun::is_built(&packed, &data).unwrap());
}

// a new release ships another manifest: the data built from the old one is built again
#[test]
fn a2_new_release_is_built_again() {
    let tmp = packed();
    let (packed, data) = (tmp.path().join("packed"), tmp.path().join("data"));
    build(&packed, &data);
    let mut m = firstrun::manifest(&packed).unwrap();
    m.dbs[0].source_sha256 = "another release".into();
    fs::write(packed.join(MANIFEST), serde_json::to_vec(&m).unwrap()).unwrap();
    assert!(!firstrun::is_built(&packed, &data).unwrap());
    // a mark that is not a manifest is not a build either
    fs::write(data.join(BUILT), b"{").unwrap();
    assert!(!firstrun::is_built(&packed, &data).unwrap());
}

// a build missing any of its files is not built, the UUID index included
#[test]
fn a2_a_build_missing_a_file_is_not_built() {
    let tmp = packed();
    let (packed, data) = (tmp.path().join("packed"), tmp.path().join("data"));
    build(&packed, &data);
    for file in [IDS_DB, "lexicon.db", "books.db"] {
        let aside = data.join(format!("{file}.aside"));
        fs::rename(data.join(file), &aside).unwrap();
        assert!(!firstrun::is_built(&packed, &data).unwrap(), "without {file}");
        fs::rename(&aside, data.join(file)).unwrap();
        assert!(firstrun::is_built(&packed, &data).unwrap(), "with {file} back");
    }
}

// two launches at once (a double click): the second waits for the first's build, then finds the data built;
// it never touches the first's work
#[test]
fn a2_two_launches_at_once_build_once() {
    let tmp = packed();
    let (packed, data) = (tmp.path().join("packed"), tmp.path().join("data"));
    let (started, has_started) = std::sync::mpsc::channel();
    let (p, d) = (packed.clone(), data.clone());
    let first = std::thread::spawn(move || {
        let mut started = Some(started);
        firstrun::ensure(&p, &d, &mut |_| {
            if let Some(s) = started.take() {
                s.send(()).unwrap();
            }
            ControlFlow::Continue(())
        })
    });
    has_started.recv().unwrap();
    let (p, d) = (packed.clone(), data.clone());
    let second = std::thread::spawn(move || {
        let mut reports = 0;
        let built = firstrun::ensure(&p, &d, &mut |_| {
            reports += 1;
            ControlFlow::Continue(())
        });
        (built, reports)
    });
    let first = first.join().unwrap();
    let (second, reports) = second.join().unwrap();
    assert!(first.unwrap(), "the first launch builds");
    assert!(!second.unwrap(), "the second finds it built");
    assert_eq!(reports, 0, "the second built nothing");
    assert!(firstrun::is_built(&packed, &data).unwrap());
    for db in DBS {
        assert_eq!(content_hash(&data.join(db)), content_hash(&testdata().join(db)), "{db}");
    }
}

// a packed file that is not the one the manifest names is refused, and nothing counts as built
#[test]
fn a2_a_damaged_packed_file_is_refused() {
    let tmp = packed();
    let (packed, data) = (tmp.path().join("packed"), tmp.path().join("data"));
    let mut m = firstrun::manifest(&packed).unwrap();
    m.dbs[1].packed_sha256 = "0".repeat(64);
    fs::write(packed.join(MANIFEST), serde_json::to_vec(&m).unwrap()).unwrap();
    let err = firstrun::build(&packed, &data, &mut |_| ControlFlow::Continue(())).unwrap_err();
    assert!(matches!(&err, Error::Packed(s) if s.contains("books.db.zst")), "{err}");
    assert!(!firstrun::is_built(&packed, &data).unwrap());
    // a manifest of another format is not read
    m.format = 2;
    fs::write(packed.join(MANIFEST), serde_json::to_vec(&m).unwrap()).unwrap();
    assert!(matches!(firstrun::manifest(&packed), Err(Error::Packed(_))));
}

// a derived column the build would not compute again exactly is never emptied: the pack refuses the db
#[test]
fn a2_pack_refuses_a_derived_column_it_cannot_rebuild() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("src");
    fs::create_dir(&src).unwrap();
    fs::copy(testdata().join("lexicon.db"), src.join("lexicon.db")).unwrap();
    rusqlite::Connection::open(src.join("lexicon.db"))
        .unwrap()
        .execute("UPDATE derivatives SET folded = 'x' WHERE id = (SELECT min(id) FROM derivatives)", [])
        .unwrap();
    let err = firstrun::pack(&src, &tmp.path().join("packed"), &["lexicon.db"], 3, 1).unwrap_err();
    assert!(matches!(&err, Error::Packed(s) if s.starts_with("derivatives.folded: 1 rows")), "{err}");
}

// packing reads the source dbs and never writes them
#[test]
fn a2_pack_leaves_the_source_unchanged() {
    let before: Vec<String> = DBS.iter().map(|d| sha256(&testdata().join(d))).collect();
    let _tmp = packed();
    let after: Vec<String> = DBS.iter().map(|d| sha256(&testdata().join(d))).collect();
    assert_eq!(before, after);
}

// the UUID index: every item and derivative by its UUIDv5; rows sharing a key share the UUID
#[test]
fn a2_ids_index_every_item_and_derivative() {
    let tmp = packed();
    let data = tmp.path().join("data");
    build(&tmp.path().join("packed"), &data);
    let ids = common::open_ro(&data.join(IDS_DB));
    let lex = common::open_ro(&data.join("lexicon.db"));
    let count = |c: &rusqlite::Connection, sql: &str| c.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(count(&ids, "SELECT count(*) FROM item_ids"), count(&lex, "SELECT count(*) FROM items"));
    assert_eq!(count(&ids, "SELECT count(*) FROM derivative_ids"), count(&lex, "SELECT count(*) FROM derivatives"));
    let ktb = keys::item_uuid(Some("root"), "كتب");
    let item: i64 =
        ids.query_row("SELECT item FROM item_ids WHERE uuid = ?1", [ktb.as_bytes().as_slice()], |r| r.get(0)).unwrap();
    let display: String = lex.query_row("SELECT display FROM items WHERE id = ?1", [item], |r| r.get(0)).unwrap();
    assert_eq!(display, "كتب");
    // the test db holds keys written twice; each such key is one UUID over its rows
    let shared = count(&lex, "SELECT count(*) FROM (SELECT key FROM derivatives GROUP BY key HAVING count(*) > 1)");
    assert!(shared > 0);
    assert_eq!(
        count(&ids, "SELECT count(DISTINCT uuid) FROM derivative_ids"),
        count(&lex, "SELECT count(DISTINCT key) FROM derivatives")
    );
}

/// data/SOURCE.md: lexicon.db (the lexicon's build at edc39bf, with the misprint roots fixed) and books.db
const SOURCE: [(&str, &str); 2] = [
    ("lexicon.db", "7b55dfb6e56edd09eb5248f145093b1f2cf4c0e5ada4d9275dc81499f80e39a9"),
    ("books.db", "2d73d3cc463da617a88dbc1293ba28ac2b35c2938d43c49b75808e48320bb257"),
];
/// the first-run build under 5 minutes on an ordinary laptop
const BUILD_BUDGET: Duration = Duration::from_secs(300);
/// the installer is about 140 MB at most, the dbs included
const PACKED_BUDGET: u64 = 140_000_000;

#[test]
#[ignore = "full-data suite"]
fn a2_full_data_builds_the_source_dbs_within_budget() {
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let source_sha = |db: &str| sha256(&data.join(db));
    for (db, sha) in SOURCE {
        assert_eq!(source_sha(db), sha, "{db} is the copy data/SOURCE.md names");
    }
    let tmp = tempfile::TempDir::new_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let (packed, built) = (tmp.path().join("packed"), tmp.path().join("data"));
    let names = SOURCE.map(|(db, _)| db);

    let t = Instant::now();
    let m = firstrun::pack(&data, &packed, &names, 19, 6).unwrap();
    let pack_time = t.elapsed();

    let t = Instant::now();
    let mut steps: Vec<(Step, Instant)> = Vec::new();
    firstrun::build(&packed, &built, &mut |p| {
        if steps.last().is_none_or(|(s, _)| *s != p.step) {
            steps.push((p.step, Instant::now()));
        }
        ControlFlow::Continue(())
    })
    .unwrap();
    let build_time = t.elapsed();
    let end = Instant::now();

    let mut report = String::new();
    let mut packed_total = 0;
    for d in &m.dbs {
        let zst = fs::metadata(packed.join(&d.packed)).unwrap().len();
        packed_total += zst;
        writeln!(report, "{}: {} bytes → {} packed {zst} bytes", d.name, d.size, d.packed).unwrap();
    }
    writeln!(report, "packed total: {packed_total} bytes (budget {PACKED_BUDGET})").unwrap();
    writeln!(report, "pack (zstd 19, 6 threads): {:.1} s", pack_time.as_secs_f64()).unwrap();
    for (i, (step, at)) in steps.iter().enumerate() {
        let next = steps.get(i + 1).map_or(end, |(_, t)| *t);
        writeln!(report, "build step {step:?}: {:.1} s", (next - *at).as_secs_f64()).unwrap();
    }
    writeln!(report, "build: {:.1} s (budget {} s)", build_time.as_secs_f64(), BUILD_BUDGET.as_secs()).unwrap();
    for (db, _) in SOURCE {
        let size = fs::metadata(built.join(db)).unwrap().len();
        writeln!(report, "built {db}: {size} bytes").unwrap();
    }
    let ids = fs::metadata(built.join(firstrun::IDS_DB)).unwrap().len();
    writeln!(report, "built ids.db: {ids} bytes").unwrap();
    let review = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/review");
    fs::create_dir_all(&review).unwrap();
    fs::write(review.join("first-run.txt"), &report).unwrap();
    println!("{report}");

    for (db, _) in SOURCE {
        assert_eq!(schema(&built.join(db)), schema(&data.join(db)), "{db}: schema");
        assert_eq!(content_hash(&built.join(db)), content_hash(&data.join(db)), "{db}: rows");
    }
    assert_eq!(fts(&built.join("books.db"), "pages_fts", "تحتاج"), fts(&data.join("books.db"), "pages_fts", "تحتاج"));
    assert_eq!(
        fts(&built.join("lexicon.db"), "meanings_fts", "جمع شيء"),
        fts(&data.join("lexicon.db"), "meanings_fts", "جمع شيء")
    );
    for (db, sha) in SOURCE {
        assert_eq!(source_sha(db), sha, "{db} unchanged after the pack");
    }
    assert!(packed_total <= PACKED_BUDGET, "{packed_total}");
    assert!(build_time <= BUILD_BUDGET, "{build_time:?}");
}
