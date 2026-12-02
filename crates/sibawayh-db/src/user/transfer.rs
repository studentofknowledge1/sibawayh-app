//! Export and import of user.db, whole or in part: the translations (all, or chosen languages), the
//! bookmarks, the history, the settings, in any combination. The file holds only what was picked; an import takes
//! only what was picked from it, skips what is there already and never touches a setting not picked. lexicon.db and
//! books.db are never in it.

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::marks::{history_query, insert_bookmark, insert_history};
use super::translations::language;
use uuid::Uuid;

use super::{is_time, Bookmark, HistoryEntry, InterfaceChange, Mark, Translation, UserDb, NOW};
use crate::error::{Error, Result};
use crate::nodes::NodeKind;

/// The `format` of an export file.
pub const FORMAT: &str = "sibawayh-user-data";
/// The `version` of the export file this app writes and reads.
pub const FORMAT_VERSION: u32 = 1;

/// Which translations: all, or those of some languages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Languages {
    /// every language
    All,
    /// these languages (codes in lower case)
    Only(BTreeSet<String>),
}

impl Languages {
    /// `all`, or language codes separated by commas (`en,fr`).
    pub fn parse(s: &str) -> Result<Self> {
        if s.trim() == "all" {
            return Ok(Languages::All);
        }
        let langs = s.split(',').map(language).collect::<Result<BTreeSet<_>>>()?;
        Ok(Languages::Only(langs))
    }

    fn has(&self, lang: &str) -> bool {
        match self {
            Languages::All => true,
            Languages::Only(langs) => langs.contains(lang),
        }
    }
}

/// What an export writes or an import takes: the parts the user picked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pick {
    /// the translations, of which languages; none when not picked
    pub translations: Option<Languages>,
    /// the bookmarks
    pub bookmarks: bool,
    /// the history
    pub history: bool,
    /// the settings
    pub settings: bool,
}

impl Pick {
    /// Nothing picked.
    pub fn is_empty(&self) -> bool {
        self.translations.is_none() && !self.bookmarks && !self.history && !self.settings
    }
}

/// An export of user.db: only the parts picked are in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct UserData {
    /// `sibawayh-user-data`
    pub format: String,
    /// the file's version, 1
    pub version: u32,
    /// the translations, by node, then language
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translations: Option<Vec<Translation>>,
    /// the bookmarks, the latest first
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bookmarks: Option<Vec<Bookmark>>,
    /// the history, the latest first
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history: Option<Vec<HistoryEntry>>,
    /// the settings
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<FileSettings>,
}

/// The settings in an export file: the interface's only, never the loopback server's; a
/// `loopback` key an older file carries is ignored. A setting left out is not changed by an import.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct FileSettings {
    /// the interface's; each one left out is not changed
    #[serde(default, skip_serializing_if = "InterfaceChange::is_empty")]
    pub interface: InterfaceChange,
}

/// How many of a part an import added, and how many it skipped as there already.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, ToSchema)]
pub struct Tally {
    /// added
    pub added: u64,
    /// there already, skipped
    pub skipped: u64,
}

impl Tally {
    fn count(&mut self, added: bool) {
        if added {
            self.added += 1;
        } else {
            self.skipped += 1;
        }
    }
}

/// What an import did, part by part; only the parts picked are in it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, ToSchema)]
pub struct ImportReport {
    /// the translations
    #[serde(skip_serializing_if = "Option::is_none")]
    pub translations: Option<Tally>,
    /// the bookmarks
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bookmarks: Option<Tally>,
    /// the history
    #[serde(skip_serializing_if = "Option::is_none")]
    pub history: Option<Tally>,
    /// the settings: each one the file sets is added, even when equal to the current value (a setting is
    /// overwritten, never skipped)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<Tally>,
}

impl UserData {
    /// The parts of this file that `pick` takes, each checked as an addition through the API is (a language code, a
    /// translation not empty, a query not empty, a time user.db could have written: not later than now); a file that
    /// is not an export of this version is refused. A part picked that the file does not have is empty.
    pub fn picked(self, pick: &Pick) -> Result<UserData> {
        if self.format != FORMAT || self.version != FORMAT_VERSION {
            return Err(Error::Invalid(format!(
                "not a {FORMAT} file of version {FORMAT_VERSION}: format «{}», version {}",
                self.format, self.version
            )));
        }
        let now: String = Connection::open_in_memory()?.query_row(&format!("SELECT {NOW}"), [], |r| r.get(0))?;
        let time = |at: String| time(at, &now);
        let translations = match &pick.translations {
            None => None,
            Some(langs) => Some(
                self.translations
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|t| *langs == Languages::All || language(&t.lang).is_ok_and(|l| langs.has(&l)))
                    .map(Translation::checked)
                    .collect::<Result<_>>()?,
            ),
        };
        let history = match pick.history {
            false => None,
            true => Some(
                self.history
                    .unwrap_or_default()
                    .into_iter()
                    .map(|h| Ok(HistoryEntry { query: history_query(&h.query)?, at: time(h.at)? }))
                    .collect::<Result<_>>()?,
            ),
        };
        Ok(UserData {
            format: self.format,
            version: self.version,
            translations,
            bookmarks: match pick.bookmarks {
                false => None,
                true => Some(
                    self.bookmarks
                        .unwrap_or_default()
                        .into_iter()
                        .map(|b| Ok(Bookmark { at: time(b.at)?, ..b }))
                        .collect::<Result<_>>()?,
                ),
            },
            history,
            settings: match pick.settings {
                false => None,
                true => {
                    let s = self.settings.unwrap_or_default();
                    Some(FileSettings { interface: s.interface.checked()? })
                }
            },
        })
    }
}

/// `at` if it is a time as user.db writes it (UTC, ISO 8601 to the millisecond) and not later than `now`: a time
/// from the future would hold its lookup above every new one.
fn time(at: String, now: &str) -> Result<String> {
    if !is_time(&at) {
        Err(Error::Invalid(format!("not a time: «{at}»")))
    } else if at.as_str() > now {
        Err(Error::Invalid(format!("a time later than now: «{at}»")))
    } else {
        Ok(at)
    }
}

impl UserData {
    /// The UUIDs its translations and bookmarks name.
    pub fn uuids(&self) -> BTreeSet<Uuid> {
        let ts = self.translations.iter().flatten().map(|t| t.target);
        let bs = self.bookmarks.iter().flatten().filter_map(|b| match b.mark {
            Mark::Item { id } | Mark::Word { id } => Some(id),
            Mark::Page { .. } => None,
        });
        ts.chain(bs).collect()
    }

    /// Refuses a file whose translation or bookmark names a node as the other kind than the lexicon's `kinds` (an
    /// item's UUID as a word): a bookmark would not open. A UUID the lexicon does not have keeps its kind.
    pub fn check_kinds(&self, kinds: &BTreeMap<Uuid, NodeKind>) -> Result<()> {
        let named = self.translations.iter().flatten().map(|t| (t.target, t.kind));
        let marked = self.bookmarks.iter().flatten().filter_map(|b| match b.mark {
            Mark::Item { id } => Some((id, NodeKind::Item)),
            Mark::Word { id } => Some((id, NodeKind::Word)),
            Mark::Page { .. } => None,
        });
        for (id, kind) in named.chain(marked) {
            if let Some(&is) = kinds.get(&id).filter(|&&is| is != kind) {
                return Err(Error::Invalid(format!(
                    "{id} is an {} in the lexicon, not a {}",
                    is.as_str(),
                    kind.as_str()
                )));
            }
        }
        Ok(())
    }
}

impl UserDb {
    /// The parts of user.db that `pick` names, as an export file.
    pub fn export(&self, pick: &Pick) -> Result<UserData> {
        let translations = match &pick.translations {
            None => None,
            Some(langs) => Some(self.translations(None, None)?.into_iter().filter(|t| langs.has(&t.lang)).collect()),
        };
        Ok(UserData {
            format: FORMAT.into(),
            version: FORMAT_VERSION,
            translations,
            bookmarks: pick.bookmarks.then(|| self.bookmarks()).transpose()?,
            history: pick.history.then(|| self.history()).transpose()?,
            settings: match pick.settings {
                false => None,
                true => Some(FileSettings { interface: self.interface()?.into() }),
            },
        })
    }

    /// Imports the translations, bookmarks, history and interface settings of `data` (as [`UserData::picked`] gives
    /// it), in one transaction: what is there already (a translation as translations are compared, a bookmark's mark, a
    /// history's query) is skipped and kept as it is, nothing is duplicated; a setting the file leaves out is not
    /// touched; the settings' tally counts the interface settings set. The loopback server's setting is never in it.
    pub fn import(&self, data: &UserData) -> Result<ImportReport> {
        let tx = self.conn.unchecked_transaction()?;
        let mut report = ImportReport::default();
        if let Some(ts) = &data.translations {
            let tally = report.translations.insert(Tally::default());
            for t in ts {
                tally.count(t.insert(&tx)?);
            }
        }
        if let Some(bs) = &data.bookmarks {
            let tally = report.bookmarks.insert(Tally::default());
            for b in bs {
                tally.count(insert_bookmark(&tx, b)?);
            }
        }
        if let Some(hs) = &data.history {
            let tally = report.history.insert(Tally::default());
            for h in hs {
                tally.count(insert_history(&tx, h)?);
            }
        }
        if let Some(s) = &data.settings {
            self.write_interface(s.interface.clone())?;
            report.settings = Some(Tally { added: s.interface.len(), skipped: 0 });
        }
        tx.commit()?;
        Ok(report)
    }
}
