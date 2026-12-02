//! The data as shipped, and the first-run build.
//!
//! [`pack`] makes the shipped form of lexicon.db and books.db: each db without what can be rebuilt (its indexes, its
//! external-content FTS tables, its derived columns emptied), compressed with zstd, and a `manifest.json` saying what
//! was taken out. [`build`] puts it back on the user's machine: it decompresses the dbs, restores the derived columns,
//! the indexes and the statistics, fills the FTS tables, and builds the UUID index (`ids.db`), in four
//! named steps, reporting its progress. The built dbs hold the same rows as the source (the tests compare them).
//!
//! The build works in `<data>/.building/` and moves its files into `<data>` only at the end; `built.json`, a copy of
//! the manifest, is written last. The app opens the data only when `built.json` is the shipped manifest
//! ([`is_built`]), so an interrupted build never leaves half-built data in use: the next launch starts it again, and a
//! new release (another manifest) is built anew.

use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::ops::ControlFlow;
use std::path::Path;

use rusqlite::functions::FunctionFlags;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{Error, Result};
use crate::keys;
use crate::text::{fold, strip};

/// The manifest of the packed data, next to the packed dbs.
pub const MANIFEST: &str = "manifest.json";
/// The mark of a finished build in the data folder: a copy of the manifest it was built from.
pub const BUILT: &str = "built.json";
/// The UUID index the build makes beside lexicon.db.
pub const IDS_DB: &str = "ids.db";
/// The folder a build works in, inside the data folder.
const BUILDING: &str = ".building";
/// The file in the data folder a build holds locked: one build at a time, a second launch waits.
const LOCK: &str = "build.lock";
/// The manifest's format.
const FORMAT: u32 = 1;
/// Rows per FTS and UUID chunk: the unit of the progress within those steps.
const CHUNK: i64 = 1_000;

/// The derived columns: each is a function of another column of its row (the lexicon's build's `strip` and `fold`).
const DERIVED: &[DerivedSpec] = &[
    DerivedSpec { table: "items", column: "search", from: "display", form: Form::Fold },
    DerivedSpec { table: "variants", column: "search", from: "spelling", form: Form::Fold },
    DerivedSpec { table: "derivatives", column: "bare", from: "form", form: Form::Strip },
    DerivedSpec { table: "derivatives", column: "folded", from: "form", form: Form::Fold },
    DerivedSpec { table: "meanings", column: "search", from: "quote", form: Form::Fold },
    DerivedSpec { table: "pages", column: "search", from: "text", form: Form::Fold },
];

struct DerivedSpec {
    table: &'static str,
    column: &'static str,
    from: &'static str,
    form: Form,
}

/// A column the build computes from another column of its row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Derived {
    /// the table
    pub table: String,
    /// the derived column
    pub column: String,
    /// the column it is computed from
    pub from: String,
    /// how
    pub form: Form,
}

/// How a derived column is computed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    /// [`strip`]: the letters without marks
    Strip,
    /// [`fold`]: the search form
    Fold,
}

impl Form {
    fn sql(self) -> &'static str {
        match self {
            Form::Strip => "app_strip",
            Form::Fold => "app_fold",
        }
    }
}

/// What the packed data holds and what the build must restore.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    /// the manifest's format
    pub format: u32,
    /// the packed dbs, in build order
    pub dbs: Vec<PackedDb>,
}

/// One packed db.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackedDb {
    /// the db's file name once built (`lexicon.db`)
    pub name: String,
    /// the packed file's name (`lexicon.db.zst`)
    pub packed: String,
    /// the packed file's sha256
    pub packed_sha256: String,
    /// the decompressed size in bytes
    pub size: u64,
    /// the source db's sha256 (data/SOURCE.md)
    pub source_sha256: String,
    /// the indexes taken out, as created, in order
    pub indexes: Vec<String>,
    /// the FTS tables taken out
    pub fts: Vec<Fts>,
    /// the derived columns emptied
    pub derived: Vec<Derived>,
}

/// An external-content FTS5 table: dropped by the pack, filled again from its content table by the build.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fts {
    /// the table's name
    pub name: String,
    /// its `CREATE VIRTUAL TABLE`
    pub sql: String,
    /// its content table
    pub content: String,
    /// the content table's column that is the FTS rowid
    pub content_rowid: String,
    /// its indexed columns
    pub columns: Vec<String>,
}

/// The build's steps, in order, as the progress bar names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// decompressing the dbs (progress in bytes)
    Decompress,
    /// the derived columns, the indexes and the statistics (progress in tasks)
    Indexes,
    /// the full-text search (progress in rows)
    Search,
    /// the UUID index (progress in rows)
    Ids,
}

/// Where the build is: a step and how far into it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Progress {
    /// the step
    pub step: Step,
    /// done so far, in the step's unit
    pub done: u64,
    /// the step's whole, in the same unit
    pub total: u64,
}

/// The progress callback: it is told each advance, and stops the build by breaking.
pub type OnProgress<'a> = dyn FnMut(Progress) -> ControlFlow<()> + 'a;

fn report(on: &mut OnProgress<'_>, step: Step, done: u64, total: u64) -> Result<()> {
    match on(Progress { step, done, total }) {
        ControlFlow::Continue(()) => Ok(()),
        ControlFlow::Break(()) => Err(Error::Cancelled),
    }
}

/// The two functions of the derived columns, in SQL.
fn add_functions(conn: &Connection) -> Result<()> {
    let flags = FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC;
    conn.create_scalar_function("app_strip", 1, flags, |c| Ok(strip(&c.get::<String>(0)?)))?;
    conn.create_scalar_function("app_fold", 1, flags, |c| Ok(fold(&c.get::<String>(0)?)))?;
    Ok(())
}

fn sha256_file(path: &Path) -> Result<String> {
    let mut h = Sha256::new();
    io::copy(&mut BufReader::new(File::open(path)?), &mut h)?;
    Ok(hex(&h.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn has_column(conn: &Connection, table: &str, column: &str) -> Result<bool> {
    let n: i64 =
        conn.query_row("SELECT count(*) FROM pragma_table_info(?1) WHERE name = ?2", params![table, column], |r| {
            r.get(0)
        })?;
    Ok(n == 1)
}

/// Quotes an SQL identifier (the names come from the db's own schema or this module, never from a user).
fn ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Reads `content='…'`, `content_rowid='…'` and the columns of an FTS5 `CREATE VIRTUAL TABLE`.
fn parse_fts(name: &str, sql: &str) -> Result<Fts> {
    let bad = || Error::Packed(format!("{name}: only an external-content fts5 table can be rebuilt: {sql}"));
    let lower = sql.to_lowercase();
    let open = lower.find("using fts5(").ok_or_else(bad)? + "using fts5(".len();
    let close = sql.rfind(')').ok_or_else(bad)?;
    let mut fts = Fts {
        name: name.to_owned(),
        sql: sql.to_owned(),
        content: String::new(),
        content_rowid: String::new(),
        columns: Vec::new(),
    };
    for arg in sql.get(open..close).ok_or_else(bad)?.split(',') {
        let arg = arg.trim();
        match arg.split_once('=') {
            Some((k, v)) => {
                let v = v.trim().trim_matches('\'').to_owned();
                match k.trim() {
                    "content" => fts.content = v,
                    "content_rowid" => fts.content_rowid = v,
                    _ => {}
                }
            }
            None => fts.columns.push(arg.to_owned()),
        }
    }
    if fts.content.is_empty() || fts.content_rowid.is_empty() || fts.columns.is_empty() {
        return Err(bad());
    }
    Ok(fts)
}

/// Makes the shipped form of each db `names` in `src` (lexicon.db, books.db) in `out`: `<name>.zst` and the
/// manifest. The source is opened read-only and never changed. Before emptying a derived column the pack checks that
/// the build will compute every value of it again exactly, and refuses the db otherwise. `level` is zstd's level,
/// `workers` its threads.
pub fn pack(src: &Path, out: &Path, names: &[&str], level: i32, workers: u32) -> Result<Manifest> {
    fs::create_dir_all(out)?;
    let mut dbs = Vec::with_capacity(names.len());
    for name in names {
        let source = src.join(name);
        let tmp = out.join(format!(".pack-{name}"));
        if tmp.exists() {
            fs::remove_file(&tmp)?;
        }
        let ro = Connection::open_with_flags(
            format!("file:{}?mode=ro&immutable=1", source.display()),
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
        )?;
        ro.execute("VACUUM INTO ?1", params![tmp.to_string_lossy()])?;
        drop(ro);
        let (indexes, fts, derived) = strip_db(&tmp)?;
        let packed = format!("{name}.zst");
        let size = fs::metadata(&tmp)?.len();
        compress(&tmp, &out.join(&packed), level, workers)?;
        fs::remove_file(&tmp)?;
        dbs.push(PackedDb {
            name: (*name).to_owned(),
            packed_sha256: sha256_file(&out.join(&packed))?,
            packed,
            size,
            source_sha256: sha256_file(&source)?,
            indexes,
            fts,
            derived,
        });
    }
    let manifest = Manifest { format: FORMAT, dbs };
    fs::write(out.join(MANIFEST), serde_json::to_vec_pretty(&manifest)?)?;
    Ok(manifest)
}

type Stripped = (Vec<String>, Vec<Fts>, Vec<Derived>);

/// Takes out of a copy what the build can make again.
fn strip_db(path: &Path) -> Result<Stripped> {
    let conn = Connection::open(path)?;
    add_functions(&conn)?;
    let mut derived = Vec::new();
    for d in DERIVED {
        if !has_column(&conn, d.table, d.column)? {
            continue;
        }
        let sql = format!(
            "SELECT count(*) FROM {t} WHERE {c} IS NOT {f}({from})",
            t = ident(d.table),
            c = ident(d.column),
            f = d.form.sql(),
            from = ident(d.from)
        );
        let off: i64 = conn.query_row(&sql, [], |r| r.get(0))?;
        if off != 0 {
            return Err(Error::Packed(format!(
                "{}.{}: {off} rows the build would not compute again",
                d.table, d.column
            )));
        }
        derived.push(Derived {
            table: d.table.to_owned(),
            column: d.column.to_owned(),
            from: d.from.to_owned(),
            form: d.form,
        });
    }
    let mut fts = Vec::new();
    {
        let mut st = conn.prepare(
            "SELECT name, sql FROM sqlite_schema WHERE type = 'table' AND sql LIKE 'CREATE VIRTUAL TABLE%' ORDER BY rowid",
        )?;
        for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (name, sql) = row?;
            fts.push(parse_fts(&name, &sql)?);
        }
    }
    let indexes: Vec<(String, String)> = {
        let mut st = conn
            .prepare("SELECT name, sql FROM sqlite_schema WHERE type = 'index' AND sql IS NOT NULL ORDER BY rowid")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    conn.execute_batch("BEGIN")?;
    for f in &fts {
        conn.execute_batch(&format!("DROP TABLE {}", ident(&f.name)))?;
    }
    for (name, _) in &indexes {
        conn.execute_batch(&format!("DROP INDEX {}", ident(name)))?;
    }
    for d in &derived {
        conn.execute_batch(&format!("UPDATE {} SET {} = ''", ident(&d.table), ident(&d.column)))?;
    }
    for stat in ["sqlite_stat1", "sqlite_stat4"] {
        if has_table(&conn, stat)? {
            conn.execute_batch(&format!("DELETE FROM {stat}"))?;
        }
    }
    conn.execute_batch("COMMIT; VACUUM")?;
    Ok((indexes.into_iter().map(|(_, sql)| sql).collect(), fts, derived))
}

fn has_table(conn: &Connection, name: &str) -> Result<bool> {
    Ok(conn
        .query_row("SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = ?1", params![name], |_| Ok(()))
        .optional()?
        .is_some())
}

fn compress(from: &Path, to: &Path, level: i32, workers: u32) -> Result<()> {
    let mut enc = zstd::stream::write::Encoder::new(BufWriter::new(File::create(to)?), level)?;
    enc.multithread(workers)?;
    enc.long_distance_matching(true)?;
    io::copy(&mut BufReader::new(File::open(from)?), &mut enc)?;
    enc.finish()?.flush()?;
    Ok(())
}

/// A db of the data, as the trail names it: its file name and its source's sha256 (data/SOURCE.md).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct DbHash {
    /// the db's file name (`lexicon.db`)
    pub name: String,
    /// the sha256 of the db it was built from, as data/SOURCE.md records it
    pub sha256: String,
}

/// The dbs the data folder `data` was built from, as its built.json says; none when it has no built.json (a folder
/// not made by the first-run build).
pub fn built_dbs(data: &Path) -> Result<Vec<DbHash>> {
    let Ok(built) = fs::read(data.join(BUILT)) else { return Ok(Vec::new()) };
    let m: Manifest = serde_json::from_slice(&built)?;
    Ok(m.dbs.into_iter().map(|d| DbHash { name: d.name, sha256: d.source_sha256 }).collect())
}

/// Reads the manifest of the packed data in `packed`.
pub fn manifest(packed: &Path) -> Result<Manifest> {
    let m: Manifest = serde_json::from_slice(&fs::read(packed.join(MANIFEST))?)?;
    if m.format != FORMAT {
        return Err(Error::Packed(format!("manifest format {}, this app reads {FORMAT}", m.format)));
    }
    Ok(m)
}

/// Whether `data` holds a finished build of the packed data in `packed`: its `built.json` is the shipped manifest
/// and every built file is there.
pub fn is_built(packed: &Path, data: &Path) -> Result<bool> {
    let Ok(built) = fs::read(data.join(BUILT)) else { return Ok(false) };
    let shipped = manifest(packed)?;
    let built: Manifest = match serde_json::from_slice(&built) {
        Ok(m) => m,
        Err(_) => return Ok(false),
    };
    Ok(built == shipped && shipped.dbs.iter().all(|d| data.join(&d.name).is_file()) && data.join(IDS_DB).is_file())
}

/// The launch: builds the packed data into `data` unless it is built already. Tells whether it built. A second
/// launch at the same time waits for the first one's build, then finds the data built.
pub fn ensure(packed: &Path, data: &Path, on: &mut OnProgress<'_>) -> Result<bool> {
    let _lock = lock(data)?;
    if is_built(packed, data)? {
        return Ok(false);
    }
    build_locked(packed, data, on)?;
    Ok(true)
}

/// Builds the packed data in `packed` into `data` (the four steps), telling `on` each advance. Whatever `data` held
/// before (an older build, a build cut short) stops counting as built at once, and the new one counts only when
/// finished. One build at a time: another one on the same folder waits.
pub fn build(packed: &Path, data: &Path, on: &mut OnProgress<'_>) -> Result<()> {
    let _lock = lock(data)?;
    build_locked(packed, data, on)
}

/// The data folder's build lock, held until dropped (an exclusive lock on [`LOCK`]; the system lets go of it if the
/// process dies).
fn lock(data: &Path) -> Result<File> {
    fs::create_dir_all(data)?;
    let f = File::options().read(true).write(true).create(true).truncate(false).open(data.join(LOCK))?;
    f.lock()?;
    Ok(f)
}

fn build_locked(packed: &Path, data: &Path, on: &mut OnProgress<'_>) -> Result<()> {
    let m = manifest(packed)?;
    remove_if_present(&data.join(BUILT))?;
    let work = data.join(BUILDING);
    if work.exists() {
        fs::remove_dir_all(&work)?;
    }
    fs::create_dir_all(&work)?;

    // decompressing
    let total: u64 = m.dbs.iter().map(|d| d.size).sum();
    let mut done = 0;
    report(on, Step::Decompress, 0, total)?;
    for d in &m.dbs {
        decompress(&packed.join(&d.packed), &work.join(&d.name), d, &mut done, total, on)?;
    }

    // the derived columns, the indexes, the statistics
    let conns = m
        .dbs
        .iter()
        .map(|d| {
            let c = Connection::open(work.join(&d.name))?;
            c.execute_batch("PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF; PRAGMA cache_size = -65536")?;
            add_functions(&c)?;
            Ok(c)
        })
        .collect::<Result<Vec<_>>>()?;
    let total = m.dbs.iter().map(|d| (d.derived.len() + d.indexes.len() + 1) as u64).sum();
    let mut done = 0;
    report(on, Step::Indexes, 0, total)?;
    for (d, c) in m.dbs.iter().zip(&conns) {
        for x in &d.derived {
            let sql =
                format!("UPDATE {} SET {} = {}({})", ident(&x.table), ident(&x.column), x.form.sql(), ident(&x.from));
            c.execute_batch(&sql)?;
            done += 1;
            report(on, Step::Indexes, done, total)?;
        }
        for sql in &d.indexes {
            c.execute_batch(sql)?;
            done += 1;
            report(on, Step::Indexes, done, total)?;
        }
        c.execute_batch("ANALYZE")?;
        done += 1;
        report(on, Step::Indexes, done, total)?;
    }

    // the search
    let mut total = 0;
    for (d, c) in m.dbs.iter().zip(&conns) {
        for f in &d.fts {
            total += c.query_row(&format!("SELECT count(*) FROM {}", ident(&f.content)), [], |r| r.get::<_, i64>(0))?;
        }
    }
    let total = u64::try_from(total).unwrap_or_default();
    let mut done = 0;
    report(on, Step::Search, 0, total)?;
    for (d, c) in m.dbs.iter().zip(&conns) {
        for f in &d.fts {
            fill_fts(c, f, &mut done, total, on)?;
        }
    }
    drop(conns);

    // the UUID index
    let lexicon = m
        .dbs
        .iter()
        .find(|d| d.name == "lexicon.db")
        .ok_or_else(|| Error::Packed("no lexicon.db in the manifest".into()))?;
    build_ids(&work.join(&lexicon.name), &work.join(IDS_DB), on)?;

    // on disk (the steps write with synchronous = OFF), in place, then the mark: a power cut leaves no mark over
    // pages still in the cache
    let built: Vec<&str> = m.dbs.iter().map(|d| d.name.as_str()).chain([IDS_DB]).collect();
    for name in &built {
        sync_file(&work.join(name))?;
    }
    for name in &built {
        fs::rename(work.join(name), data.join(name))?;
    }
    fs::remove_dir_all(&work)?;
    sync_dir(data)?;
    let tmp = data.join(format!("{BUILT}.tmp"));
    fs::write(&tmp, serde_json::to_vec_pretty(&m)?)?;
    sync_file(&tmp)?;
    fs::rename(&tmp, data.join(BUILT))?;
    sync_dir(data)?;
    Ok(())
}

/// Puts a file's writes on disk. Opened for writing: Windows refuses to flush a file opened only for reading
/// ("Access is denied", os error 5), which failed every first run there.
fn sync_file(path: &Path) -> Result<()> {
    File::options().write(true).open(path)?.sync_all()?;
    Ok(())
}

/// Makes the renames in `dir` durable. Only Unix needs it (and can open a folder); NTFS journals them.
fn sync_dir(dir: &Path) -> Result<()> {
    if cfg!(unix) {
        File::open(dir)?.sync_all()?;
    }
    Ok(())
}

fn remove_if_present(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

/// A reader that hashes what it reads (the packed file, checked against the manifest).
struct Hashing<R> {
    inner: R,
    hash: Sha256,
}

impl<R: Read> Read for Hashing<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.hash.update(buf.get(..n).unwrap_or_default());
        Ok(n)
    }
}

fn decompress(from: &Path, to: &Path, d: &PackedDb, done: &mut u64, total: u64, on: &mut OnProgress<'_>) -> Result<()> {
    let mut src = Hashing { inner: BufReader::new(File::open(from)?), hash: Sha256::new() };
    let mut out = BufWriter::new(File::create(to)?);
    let mut written = 0;
    {
        let mut dec = zstd::stream::read::Decoder::new(&mut src)?;
        dec.window_log_max(31)?;
        let mut buf = vec![0; 1 << 20];
        loop {
            let n = dec.read(&mut buf)?;
            if n == 0 {
                break;
            }
            out.write_all(buf.get(..n).unwrap_or_default())?;
            written += n as u64;
            *done += n as u64;
            report(on, Step::Decompress, *done, total)?;
        }
    }
    out.into_inner().map_err(io::IntoInnerError::into_error)?.sync_all()?;
    // what the decoder left unread still counts in the file's hash
    io::copy(&mut src, &mut io::sink())?;
    let sha = hex(&src.hash.finalize());
    if sha != d.packed_sha256 || written != d.size {
        return Err(Error::Packed(format!(
            "{}: sha256 {sha} and {written} bytes, the manifest says {} and {}",
            d.packed, d.packed_sha256, d.size
        )));
    }
    Ok(())
}

/// Fills an external-content FTS table from its content table in chunks of rows, then merges its segments.
fn fill_fts(c: &Connection, f: &Fts, done: &mut u64, total: u64, on: &mut OnProgress<'_>) -> Result<()> {
    c.execute_batch(&f.sql)?;
    let cols = f.columns.iter().map(|c| ident(c)).collect::<Vec<_>>().join(", ");
    let (t, rid) = (ident(&f.content), ident(&f.content_rowid));
    let insert = format!(
        "INSERT INTO {fts}(rowid, {cols}) SELECT {rid}, {cols} FROM {t} WHERE {rid} > ?1 ORDER BY {rid} LIMIT ?2",
        fts = ident(&f.name)
    );
    let last = format!("SELECT max({rid}) FROM (SELECT {rid} FROM {t} WHERE {rid} > ?1 ORDER BY {rid} LIMIT ?2)");
    let mut from = i64::MIN;
    loop {
        c.execute_batch("BEGIN")?;
        let n = c.execute(&insert, params![from, CHUNK])?;
        let to: Option<i64> = c.query_row(&last, params![from, CHUNK], |r| r.get(0))?;
        c.execute_batch("COMMIT")?;
        let Some(to) = to else { break };
        from = to;
        *done += n as u64;
        report(on, Step::Search, *done, total)?;
    }
    c.execute(&format!("INSERT INTO {fts}({fts}) VALUES ('optimize')", fts = ident(&f.name)), [])?;
    Ok(())
}

/// `ids.db`: each item's and derivative's UUID → its rows (two rows sharing a key share the UUID).
const IDS_SCHEMA: &str = "
CREATE TABLE item_ids(uuid BLOB NOT NULL, item INTEGER NOT NULL, PRIMARY KEY(uuid, item)) STRICT, WITHOUT ROWID;
CREATE TABLE derivative_ids(uuid BLOB NOT NULL, derivative INTEGER NOT NULL, PRIMARY KEY(uuid, derivative))
  STRICT, WITHOUT ROWID;
";

/// Builds the UUID index of `lexicon` into `out` (a new file), as the first-run build's last step does.
pub fn build_ids(lexicon: &Path, out: &Path, on: &mut OnProgress<'_>) -> Result<()> {
    let lex = Connection::open_with_flags(lexicon, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let ids = Connection::open(out)?;
    ids.execute_batch("PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF")?;
    ids.execute_batch(IDS_SCHEMA)?;
    let items: i64 = lex.query_row("SELECT count(*) FROM items", [], |r| r.get(0))?;
    let derivatives: i64 = lex.query_row("SELECT count(*) FROM derivatives", [], |r| r.get(0))?;
    let total = u64::try_from(items + derivatives).unwrap_or_default();
    let mut done = 0;
    report(on, Step::Ids, 0, total)?;
    ids.execute_batch("BEGIN")?;
    {
        let mut ins = ids.prepare("INSERT INTO item_ids(uuid, item) VALUES (?1, ?2)")?;
        let mut st = lex.prepare("SELECT id, grp, display FROM items ORDER BY id")?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let id: i64 = r.get(0)?;
            let uuid = keys::item_uuid(r.get::<_, Option<String>>(1)?.as_deref(), &r.get::<_, String>(2)?);
            ins.execute(params![uuid.as_bytes().as_slice(), id])?;
            done += 1;
            if done % CHUNK as u64 == 0 {
                report(on, Step::Ids, done, total)?;
            }
        }
        let mut ins = ids.prepare("INSERT INTO derivative_ids(uuid, derivative) VALUES (?1, ?2)")?;
        let mut st = lex.prepare("SELECT id, key FROM derivatives ORDER BY id")?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let id: i64 = r.get(0)?;
            let uuid = keys::derivative_uuid(&r.get::<_, String>(1)?);
            ins.execute(params![uuid.as_bytes().as_slice(), id])?;
            done += 1;
            if done % CHUNK as u64 == 0 {
                report(on, Step::Ids, done, total)?;
            }
        }
    }
    ids.execute_batch("COMMIT; ANALYZE")?;
    report(on, Step::Ids, total, total)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a2_parse_fts_reads_the_external_content() {
        let f = parse_fts(
            "pages_fts",
            "CREATE VIRTUAL TABLE pages_fts USING fts5(search, content='pages', content_rowid='rowid_', tokenize='trigram')",
        )
        .unwrap();
        assert_eq!((f.content.as_str(), f.content_rowid.as_str()), ("pages", "rowid_"));
        assert_eq!(f.columns, ["search"]);
    }

    // an FTS table holding its own text cannot be dropped and rebuilt: the pack refuses it
    #[test]
    fn a2_parse_fts_refuses_a_table_without_external_content() {
        let err = parse_fts("t", "CREATE VIRTUAL TABLE t USING fts5(search, tokenize='trigram')").unwrap_err();
        assert!(matches!(err, Error::Packed(_)), "{err}");
        assert!(parse_fts("t", "CREATE VIRTUAL TABLE t USING rtree(id, a, b)").is_err());
    }

    #[test]
    fn a2_ident_quotes() {
        assert_eq!(ident("a\"b"), "\"a\"\"b\"");
    }
}
