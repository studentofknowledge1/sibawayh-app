//! user.db: the user's own data, the only db the app writes, apart from the lexicon (a new lexicon.db never touches
//! it): settings, translations, history and bookmarks. Items and words are kept by UUID, pages by book
//! and page; [`crate::nodes`] finds them in the lexicon open now.

mod marks;
mod settings;
mod transfer;
mod translations;

use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::error::{Error, Result};

pub use marks::{Bookmark, HistoryEntry, Mark};
pub use settings::{Font, Interface, InterfaceChange, Language, Theme, View, DEFAULT_FONT_SIZE, FONT_SIZES};
pub use transfer::{FileSettings, ImportReport, Languages, Pick, Tally, UserData, FORMAT, FORMAT_VERSION};
pub use translations::{normalize, Translation};

/// user.db's schema, as migrations: the `i`th takes `PRAGMA user_version` from `i` to `i + 1`, each in its own
/// transaction. The one path of user.db's schema: a later version appends a step, never edits one.
const MIGRATIONS: &[&str] = &[
    // 0 to 1: version 0 is the first builds' user.db, which held the settings only
    "CREATE TABLE IF NOT EXISTS setting(key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT, WITHOUT ROWID;
     CREATE TABLE translation(id INTEGER PRIMARY KEY, target TEXT NOT NULL, kind TEXT NOT NULL CHECK(kind IN ('item', 'word')),
       label TEXT NOT NULL, lang TEXT NOT NULL, text TEXT NOT NULL, norm TEXT NOT NULL, UNIQUE(target, lang, norm)) STRICT;
     CREATE INDEX translation_lang ON translation(lang);
     CREATE TABLE history(id INTEGER PRIMARY KEY, query TEXT NOT NULL UNIQUE, at TEXT NOT NULL) STRICT;
     CREATE TABLE bookmark(id INTEGER PRIMARY KEY, kind TEXT NOT NULL CHECK(kind IN ('item', 'word', 'page')),
       target TEXT NOT NULL, page INTEGER CHECK((kind = 'page') = (page IS NOT NULL)), label TEXT, at TEXT NOT NULL) STRICT;
     CREATE UNIQUE INDEX bookmark_mark ON bookmark(target, coalesce(page, -1));",
];

/// The schema version of the user.db this app writes (`PRAGMA user_version`).
pub const VERSION: usize = MIGRATIONS.len();

/// Now, as user.db keeps a time: UTC, ISO 8601 to the millisecond (it sorts as text).
pub(crate) const NOW: &str = "strftime('%Y-%m-%dT%H:%M:%fZ', 'now')";

/// Whether `s` is a time as [`NOW`] writes it (`2026-11-24T10:00:00.123Z`), checked on an import.
pub(crate) fn is_time(s: &str) -> bool {
    let shape = s.len() == 24
        && s.char_indices().all(|(i, c)| match i {
            4 | 7 => c == '-',
            10 => c == 'T',
            13 | 16 => c == ':',
            19 => c == '.',
            23 => c == 'Z',
            _ => c.is_ascii_digit(),
        });
    let n = |a: usize, z: usize| s.get(a..z).and_then(|d| d.parse::<u32>().ok()).unwrap_or(u32::MAX);
    shape
        && (1..=12).contains(&n(5, 7))
        && (1..=31).contains(&n(8, 10))
        && n(11, 13) < 24
        && n(14, 16) < 60
        && n(17, 19) < 60
}

/// The loopback server's port when the user has set none (a fixed default the settings show).
pub const DEFAULT_PORT: u16 = 28_461;

/// The loopback server's setting: off by default, on a port the user can change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Loopback {
    /// whether the server listens
    pub enabled: bool,
    /// on which port of 127.0.0.1
    pub port: u16,
}

impl Default for Loopback {
    fn default() -> Self {
        Loopback { enabled: false, port: DEFAULT_PORT }
    }
}

/// user.db, read-write.
pub struct UserDb {
    conn: Connection,
}

impl UserDb {
    /// Opens (or creates) user.db at `path`, migrated to [`VERSION`]; a user.db of a later version is refused.
    pub fn open(path: &Path) -> Result<Self> {
        Self::init(Connection::open(path)?)
    }

    /// A user.db in memory, for tests.
    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> Result<Self> {
        let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        let done = usize::try_from(version).ok().filter(|&v| v <= VERSION).ok_or_else(|| {
            Error::Schema(format!("user.db is version {version}; this app reads up to version {VERSION}"))
        })?;
        for (from, step) in MIGRATIONS.iter().enumerate().skip(done) {
            let tx = conn.transaction()?;
            tx.execute_batch(step)?;
            tx.pragma_update(None, "user_version", i64::try_from(from + 1).map_err(|e| Error::Schema(e.to_string()))?)?;
            tx.commit()?;
        }
        Ok(UserDb { conn })
    }

    /// The schema version of this user.db.
    pub fn version(&self) -> Result<i64> {
        Ok(self.conn.pragma_query_value(None, "user_version", |r| r.get(0))?)
    }

    fn setting(&self, key: &str) -> rusqlite::Result<Option<String>> {
        self.conn.query_row("SELECT value FROM setting WHERE key = ?1", params![key], |r| r.get(0)).optional()
    }

    fn set_setting(&self, key: &str, value: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO setting(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// The loopback server's setting; the default (off, [`DEFAULT_PORT`]) where the user set nothing, or set
    /// something this version cannot read.
    pub fn loopback(&self) -> rusqlite::Result<Loopback> {
        let d = Loopback::default();
        let enabled = self.setting("loopback.enabled")?.map_or(d.enabled, |v| v == "true");
        let port = self.setting("loopback.port")?.and_then(|v| v.parse().ok()).unwrap_or(d.port);
        Ok(Loopback { enabled, port })
    }

    /// Saves the loopback server's setting.
    pub fn set_loopback(&self, l: Loopback) -> rusqlite::Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        self.set_setting("loopback.enabled", if l.enabled { "true" } else { "false" })?;
        self.set_setting("loopback.port", &l.port.to_string())?;
        tx.commit()
    }

    /// Whether the reader has seen the welcome: the app's own state, never exported; false
    /// where nothing is set, or set what this version cannot read.
    pub fn welcomed(&self) -> rusqlite::Result<bool> {
        Ok(self.setting(WELCOMED)?.is_some_and(|v| v == "true"))
    }

    /// Saves whether the reader has seen the welcome.
    pub fn set_welcomed(&self, welcomed: bool) -> rusqlite::Result<()> {
        self.set_setting(WELCOMED, if welcomed { "true" } else { "false" })
    }
}

/// The setting key of [`UserDb::welcomed`]; its value is JSON, `true` or `false`.
const WELCOMED: &str = "welcomed";

#[cfg(test)]
mod tests {
    use super::*;

    // the loopback server is off by default, on the default port; the user's setting is kept
    #[test]
    fn i1_loopback_off_by_default_and_kept() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("user.db");
        let db = UserDb::open(&path).unwrap();
        assert_eq!(db.loopback().unwrap(), Loopback { enabled: false, port: 28_461 }, "the loopback's defaults");
        db.set_loopback(Loopback { enabled: true, port: 8123 }).unwrap();
        drop(db);
        assert_eq!(UserDb::open(&path).unwrap().loopback().unwrap(), Loopback { enabled: true, port: 8123 });
        // a value this version cannot read falls back to the default
        let db = UserDb::open(&path).unwrap();
        db.set_setting("loopback.port", "x").unwrap();
        db.set_setting("loopback.enabled", "yes").unwrap();
        assert_eq!(db.loopback().unwrap(), Loopback::default());
    }

    // the welcome is unseen on a new user.db; once seen it
    // stays seen across a reopen, so a later start does not show it again; a value that cannot be read is unseen
    #[test]
    fn a2_welcome_unseen_on_a_new_user_db_and_kept_once_seen() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("user.db");
        let db = UserDb::open(&path).unwrap();
        assert!(!db.welcomed().unwrap(), "a new user.db");
        db.set_welcomed(true).unwrap();
        assert!(db.welcomed().unwrap(), "read back");
        drop(db);
        let db = UserDb::open(&path).unwrap();
        assert!(db.welcomed().unwrap(), "kept across a reopen");
        assert_eq!(db.setting(WELCOMED).unwrap().as_deref(), Some("true"), "stored as JSON");
        db.set_welcomed(false).unwrap();
        assert!(!db.welcomed().unwrap());
        db.set_setting(WELCOMED, "yes").unwrap();
        assert!(!db.welcomed().unwrap(), "a value this version cannot read");
    }

    // user.db's schema has one path: a user.db of the first builds (version 0, its settings only)
    // is migrated, its settings kept; opened again, nothing is redone; a user.db of a later version is refused
    #[test]
    fn f1_user_db_migrates_from_its_version_and_refuses_a_later_one() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("user.db");
        let old = Connection::open(&path).unwrap();
        old.execute_batch(
            "CREATE TABLE setting(key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT, WITHOUT ROWID;
             INSERT INTO setting VALUES ('loopback.enabled', 'true'), ('loopback.port', '9001');",
        )
        .unwrap();
        drop(old);
        let db = UserDb::open(&path).unwrap();
        assert_eq!(db.version().unwrap(), 1);
        assert_eq!(db.loopback().unwrap(), Loopback { enabled: true, port: 9001 });
        assert!(db.history().unwrap().is_empty() && db.bookmarks().unwrap().is_empty());
        drop(db);
        assert_eq!(UserDb::open(&path).unwrap().version().unwrap(), 1);
        Connection::open(&path).unwrap().pragma_update(None, "user_version", 2).unwrap();
        assert!(matches!(UserDb::open(&path), Err(Error::Schema(_))));
    }
}
