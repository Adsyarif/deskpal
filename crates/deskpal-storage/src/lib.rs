//! SQLite storage for DeskPal: WAL connections, ordered migrations with a
//! downgrade guard, and typed repositories.

pub mod backup;
pub mod db;
pub mod migrations;
pub mod packs;
pub mod repo;

pub use db::Db;
pub use rusqlite;

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(
        "This database was created by a newer DeskPal (schema {found}, this app supports {supported}). \
         Please update DeskPal; your data was not modified."
    )]
    SchemaMismatch { supported: u32, found: u32 },
    #[error("{0} not found")]
    NotFound(String),
    #[error("backup failed: {0}")]
    Backup(String),
    #[error("{0}")]
    Constraint(String),
    #[error("invalid pack: {0}")]
    Pack(String),
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    Unsupported(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, StorageError>;
