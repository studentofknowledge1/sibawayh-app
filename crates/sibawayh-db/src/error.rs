//! The crate's errors.

/// What reading or building the dbs can fail on.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// an SQLite error
    #[error("sqlite: {0}")]
    Sql(#[from] rusqlite::Error),
    /// a db that is not the schema this app reads
    #[error("schema: {0}")]
    Schema(String),
    /// books.db is absent
    #[error("books.db is not installed")]
    NoBooks,
    /// a file could not be read or written
    #[error("file: {0}")]
    Io(#[from] std::io::Error),
    /// the packed data's manifest is unreadable
    #[error("manifest: {0}")]
    Manifest(#[from] serde_json::Error),
    /// the packed data is not what its manifest says, or a db cannot be packed
    #[error("packed data: {0}")]
    Packed(String),
    /// a quote's place that is not on the page's character boundaries
    #[error("{0}")]
    BadPlace(String),
    /// a books' search for fewer than 3 letters, the query as cleaned
    #[error("too short: «{0}» has fewer than 3 letters")]
    TooShort(String),
    /// what the user sent cannot be kept as it is: an empty translation, a language that is not a code, a file that
    /// is not an export of user.db
    #[error("{0}")]
    Invalid(String),
    /// the user's data has it already
    #[error("{0}")]
    Duplicate(String),
    /// the build was stopped before its end
    #[error("the build was cancelled")]
    Cancelled,
}

/// The crate's result.
pub type Result<T> = std::result::Result<T, Error>;
