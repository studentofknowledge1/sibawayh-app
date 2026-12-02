//! Sibawayh's dbs for the app: lexicon.db and books.db read-only (never written), user.db read-write.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod books;
pub mod error;
pub mod firstrun;
pub mod keys;
pub mod lexicon;
pub mod lookup;
pub mod nodes;
pub mod roots;
pub mod text;
pub mod user;
pub mod word;

pub use books::{BookHits, BookPage, Hit, LibraryBook, QuotePlace, Span};
pub use error::{Error, Result};
pub use firstrun::DbHash;
pub use lexicon::{Book, ItemRef, Lexicon};
pub use lookup::{Item, Kind, Lookup, Stage, Word, Words};
pub use nodes::{Node, NodeKind, PagePlace};
pub use roots::{Candidate, Chain, DbRoots, RootFinder, Via};
pub use user::{
    Bookmark, FileSettings, Font, HistoryEntry, ImportReport, Interface, InterfaceChange, Language, Languages,
    Loopback, Mark, Pick, Tally, Theme, Translation, UserData, UserDb, View, DEFAULT_FONT_SIZE, DEFAULT_PORT,
    FONT_SIZES,
};
pub use word::{Link, LinkKind, Target, WordRows};
