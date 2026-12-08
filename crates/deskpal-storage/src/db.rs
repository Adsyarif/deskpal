use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use rusqlite::Connection;

use crate::{migrations, Result, StorageError};

/// One writer and one reader connection. WAL lets reads proceed while a
/// write is in progress; the writer mutex serializes all writes.
// shortcut: single reader connection, upgrade to a small pool if board/overlay reads start contending.
pub struct Db {
    path: PathBuf,
    writer: Mutex<Connection>,
    reader: Mutex<Connection>,
}

/// Applies the per-connection PRAGMAs required by the blueprint.
pub fn open_connection(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path)?;
    let _mode: String = conn.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))?;
    conn.pragma_update(None, "foreign_keys", true)?;
    conn.busy_timeout(Duration::from_millis(5_000))?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.pragma_update(None, "cache_size", -2_000)?;
    Ok(conn)
}

/// Placeholder connection: any write fails loudly instead of landing in memory.
fn unavailable() -> Result<Connection> {
    let c = Connection::open_in_memory()?;
    c.pragma_update(None, "query_only", true)?;
    Ok(c)
}

fn lock(m: &Mutex<Connection>) -> MutexGuard<'_, Connection> {
    // A panic mid-closure leaves no open transaction (rusqlite rolls back on drop), so the connection is still usable.
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Db {
    /// Opens (creating if needed) the database and migrates it to the supported version.
    pub fn open(path: &Path) -> Result<Self> {
        let mut writer = open_connection(path)?;
        migrations::run(&mut writer)?;
        let reader = open_connection(path)?;
        Ok(Self {
            path: path.to_path_buf(),
            writer: Mutex::new(writer),
            reader: Mutex::new(reader),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Closes both connections (so the file handles are released), runs `f` on the db path,
    /// then reopens and migrates. Reopens even when `f` fails. Lock order: writer, then reader.
    pub fn swap_file(&self, f: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
        let mut w = lock(&self.writer);
        let mut r = lock(&self.reader);
        *w = unavailable()?;
        *r = unavailable()?;
        let result = f(&self.path);
        let reopened = open_connection(&self.path).and_then(|mut nw| {
            migrations::run(&mut nw)?;
            Ok((nw, open_connection(&self.path)?))
        });
        match reopened {
            Ok((nw, nr)) => {
                *w = nw;
                *r = nr;
                result
            }
            // The placeholders stay read-only, so nothing can be silently written to memory.
            Err(e) => Err(StorageError::Backup(format!(
                "database unavailable after import: {e}; snapshot at {}",
                self.path.with_file_name("recovery_last_good").display()
            ))),
        }
    }

    pub fn write<T>(&self, f: impl FnOnce(&mut Connection) -> Result<T>) -> Result<T> {
        f(&mut lock(&self.writer))
    }

    pub fn read<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        f(&lock(&self.reader))
    }
}
