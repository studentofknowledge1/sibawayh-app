//! Helpers shared by the integration tests: where the test db is, and the content of a db as a hash.

use std::path::{Path, PathBuf};

use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};
use sha2::{Digest, Sha256};

/// The committed test db (testdata/, cut by tools/cut-test-db.sh).
pub fn testdata() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata")
}

pub fn open_ro(path: &Path) -> Connection {
    Connection::open_with_flags(
        format!("file:{}?mode=ro&immutable=1", path.display()),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
    )
    .unwrap()
}

/// The schema as SQL, the statistics and the FTS shadow tables left out, sorted.
pub fn schema(path: &Path) -> Vec<(String, String, Option<String>)> {
    let c = open_ro(path);
    let mut st = c
        .prepare(
            "SELECT type, name, sql FROM sqlite_schema WHERE name NOT LIKE 'sqlite_stat%' AND name NOT GLOB '*_fts_*'
              ORDER BY type, name",
        )
        .unwrap();
    st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().collect::<Result<_, _>>().unwrap()
}

/// A sha256 over every row of every ordinary table (rowid included), in a fixed order; the statistics and the FTS
/// tables (which derive from the rows) left out. Two dbs with the same hash hold the same rows.
pub fn content_hash(path: &Path) -> String {
    let c = open_ro(path);
    let tables: Vec<(String, bool, i64)> = c
        .prepare(
            "SELECT t.name, t.wr, t.ncol FROM pragma_table_list t WHERE t.schema = 'main' AND t.type = 'table'
               AND t.name NOT LIKE 'sqlite_%' AND t.name NOT GLOB '*_fts_*' ORDER BY t.name",
        )
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? == 1, r.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let mut h = Sha256::new();
    for (name, without_rowid, ncol) in tables {
        h.update(name.as_bytes());
        let sql = if without_rowid {
            let order = (1..=ncol).map(|i| i.to_string()).collect::<Vec<_>>().join(", ");
            format!("SELECT * FROM \"{name}\" ORDER BY {order}")
        } else {
            format!("SELECT rowid, * FROM \"{name}\" ORDER BY rowid")
        };
        let mut st = c.prepare(&sql).unwrap();
        let n = st.column_count();
        let mut rows = st.query([]).unwrap();
        while let Some(r) = rows.next().unwrap() {
            for i in 0..n {
                match r.get_ref(i).unwrap() {
                    ValueRef::Null => h.update([0]),
                    ValueRef::Integer(v) => {
                        h.update([1]);
                        h.update(v.to_le_bytes());
                    }
                    ValueRef::Real(v) => {
                        h.update([2]);
                        h.update(v.to_le_bytes());
                    }
                    ValueRef::Text(t) => {
                        h.update([3]);
                        h.update((t.len() as u64).to_le_bytes());
                        h.update(t);
                    }
                    ValueRef::Blob(b) => {
                        h.update([4]);
                        h.update((b.len() as u64).to_le_bytes());
                        h.update(b);
                    }
                }
            }
        }
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// The rowids an FTS query finds.
pub fn fts(path: &Path, table: &str, phrase: &str) -> Vec<i64> {
    let c = open_ro(path);
    let sql = format!("SELECT rowid FROM {table} WHERE {table} MATCH ?1 ORDER BY rowid");
    let mut st = c.prepare(&sql).unwrap();
    st.query_map([format!("\"{phrase}\"")], |r| r.get(0)).unwrap().collect::<Result<_, _>>().unwrap()
}

pub fn sha256(path: &Path) -> String {
    let mut h = Sha256::new();
    std::io::copy(&mut std::fs::File::open(path).unwrap(), &mut h).unwrap();
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}
