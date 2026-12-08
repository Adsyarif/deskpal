//! Append-only migrations keyed on `PRAGMA user_version`. Never edit a shipped
//! migration; add a new file instead.

use rusqlite::Connection;

use crate::{Result, StorageError};

pub const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/001_init_deskpal.sql"),
    include_str!("../migrations/002_seed_defaults.sql"),
    include_str!("../migrations/003_backup_history.sql"),
    include_str!("../migrations/004_character_packs.sql"),
];

pub const SUPPORTED_VERSION: u32 = MIGRATIONS.len() as u32;

pub fn user_version(conn: &Connection) -> Result<u32> {
    Ok(conn.query_row("PRAGMA user_version", [], |r| r.get(0))?)
}

/// Migrates to the latest supported version. Returns the resulting version.
pub fn run(conn: &mut Connection) -> Result<u32> {
    migrate_to(conn, SUPPORTED_VERSION)
}

/// Applies each pending step atomically (schema change + version bump in one
/// transaction). Refuses to touch a database newer than this build.
pub fn migrate_to(conn: &mut Connection, target: u32) -> Result<u32> {
    let found = user_version(conn)?;
    if found > SUPPORTED_VERSION {
        return Err(StorageError::SchemaMismatch {
            supported: SUPPORTED_VERSION,
            found,
        });
    }
    let target = target.min(SUPPORTED_VERSION);
    for version in (found + 1)..=target {
        let tx = conn.transaction()?;
        tx.execute_batch(MIGRATIONS[(version - 1) as usize])?;
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
    }
    user_version(conn)
}
