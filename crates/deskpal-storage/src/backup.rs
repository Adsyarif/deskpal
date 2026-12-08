//! Backup export: a zip holding a consistent snapshot of the database plus a manifest.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

use crate::migrations::{user_version, SUPPORTED_VERSION};
use crate::{Db, Result, StorageError};

pub const DB_ENTRY: &str = "deskpal.db";
pub const MANIFEST_ENTRY: &str = "backup_manifest.json";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BackupManifest {
    pub format: u32,
    pub app_version: String,
    pub schema_version: u32,
    pub created_at: String,
    pub db_sha256: String,
}

/// Lowercase hex SHA-256 of a file, streamed.
pub fn sha256_file(path: &Path) -> Result<String> {
    let mut f = File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Writes `dest_zip` (atomically) and records the outcome in `backup_history`.
pub fn export(db: &Db, dest_zip: &Path, app_version: &str) -> Result<BackupManifest> {
    let file_name = dest_zip
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    match build(db, dest_zip, app_version) {
        Ok((manifest, zip_sha)) => {
            log_history(db, "export", &file_name, Some(&zip_sha), "ok", None)?;
            Ok(manifest)
        }
        Err(e) => {
            // The failed-row insert is best effort; the original error matters more.
            let _ = log_history(
                db,
                "export",
                &file_name,
                None,
                "failed",
                Some(&e.to_string()),
            );
            Err(e)
        }
    }
}

fn build(db: &Db, dest_zip: &Path, app_version: &str) -> Result<(BackupManifest, String)> {
    let parent = dest_zip
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let tmp = tempfile::tempdir_in(parent)?;
    let snap = tmp.path().join(DB_ENTRY);
    let snap_sql = snap
        .to_str()
        .ok_or_else(|| StorageError::Backup("non-UTF-8 temp path".into()))?
        .replace('\'', "''");
    let schema_version = db.write(|c| {
        c.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        c.execute_batch(&format!("VACUUM INTO '{snap_sql}'"))?;
        user_version(c)
    })?;

    let manifest = BackupManifest {
        format: 1,
        app_version: app_version.to_string(),
        schema_version,
        created_at: deskpal_core::validation::now_utc(),
        db_sha256: sha256_file(&snap)?,
    };

    let tmp_zip = dest_zip.with_extension("zip.tmp");
    let written = (|| -> Result<()> {
        let mut zip = zip::ZipWriter::new(File::create(&tmp_zip)?);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file(DB_ENTRY, opts).map_err(zip_err)?;
        std::io::copy(&mut File::open(&snap)?, &mut zip)?;
        zip.start_file(MANIFEST_ENTRY, opts).map_err(zip_err)?;
        zip.write_all(&serde_json::to_vec_pretty(&manifest)?)?;
        zip.finish().map_err(zip_err)?;
        Ok(())
    })();
    if let Err(e) = written.and_then(|()| fs::rename(&tmp_zip, dest_zip).map_err(Into::into)) {
        let _ = fs::remove_file(&tmp_zip);
        return Err(e);
    }
    let zip_sha = sha256_file(dest_zip)?;
    Ok((manifest, zip_sha))
}

fn log_history(
    db: &Db,
    kind: &str,
    file_name: &str,
    sha: Option<&str>,
    status: &str,
    error: Option<&str>,
) -> Result<()> {
    db.write(|c| {
        c.execute(
            "INSERT INTO backup_history (kind, file_name, sha256, status, error) VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![kind, file_name, sha, status, error],
        )?;
        Ok(())
    })
}

fn zip_err(e: zip::result::ZipError) -> StorageError {
    StorageError::Backup(e.to_string())
}

/// Replaces the live database with the one in `zip`, after verifying it. Rolls back on write failure.
pub fn import(db: &Db, zip: &Path) -> Result<BackupManifest> {
    import_with(db, zip, &|src, dst| fs::copy(src, dst).map(|_| ()))
}

/// `copy` is a fault-injection hook for the final overwrite.
pub fn import_with(
    db: &Db,
    zip: &Path,
    copy: &dyn Fn(&Path, &Path) -> std::io::Result<()>,
) -> Result<BackupManifest> {
    let file_name = zip
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let sandbox = tempfile::tempdir()?;
    let (manifest, outcome) = match verify(zip, sandbox.path()) {
        Err(e) => (None, Err((e, "failed"))),
        Ok(m) => {
            let r = overwrite(db, &sandbox.path().join(DB_ENTRY), copy);
            (Some(m), r)
        }
    };
    // The db file was replaced, so the row is written after the reopen.
    match outcome {
        Ok(()) => {
            let sha = manifest.as_ref().map(|m| m.db_sha256.as_str());
            log_history(db, "import", &file_name, sha, "ok", None)?;
            Ok(manifest.expect("verified"))
        }
        Err((e, status)) => {
            let _ = log_history(db, "import", &file_name, None, status, Some(&e.to_string()));
            Err(e)
        }
    }
}

/// Extracts into `sandbox` and runs every check; touches no live file.
fn verify(zip_path: &Path, sandbox: &Path) -> Result<BackupManifest> {
    let mut zip = zip::ZipArchive::new(File::open(zip_path)?).map_err(zip_err)?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(zip_err)?;
        let name = entry
            .enclosed_name()
            .and_then(|p| p.to_str().map(String::from))
            .ok_or_else(|| StorageError::Backup("unsafe entry path in backup".into()))?;
        if name != DB_ENTRY && name != MANIFEST_ENTRY {
            return Err(StorageError::Backup(format!("unexpected entry: {name}")));
        }
        std::io::copy(&mut entry, &mut File::create(sandbox.join(&name))?)?;
    }
    let manifest_path = sandbox.join(MANIFEST_ENTRY);
    let db_path = sandbox.join(DB_ENTRY);
    if !manifest_path.exists() || !db_path.exists() {
        return Err(StorageError::Backup(
            "backup is missing required files".into(),
        ));
    }
    let manifest: BackupManifest = serde_json::from_slice(&fs::read(&manifest_path)?)?;
    if manifest.format != 1 {
        return Err(StorageError::Backup(format!(
            "unsupported backup format {}",
            manifest.format
        )));
    }
    if sha256_file(&db_path)? != manifest.db_sha256 {
        return Err(StorageError::Backup(
            "database hash does not match manifest".into(),
        ));
    }
    let conn =
        rusqlite::Connection::open_with_flags(&db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| StorageError::Backup(format!("backup database unreadable: {e}")))?;
    let check: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .map_err(|e| StorageError::Backup(format!("backup database unreadable: {e}")))?;
    if check != "ok" {
        return Err(StorageError::Backup(format!(
            "integrity check failed: {check}"
        )));
    }
    let found = user_version(&conn)?;
    if found > SUPPORTED_VERSION {
        return Err(StorageError::Backup(format!(
            "backup schema {found} is newer than supported {SUPPORTED_VERSION}; update DeskPal"
        )));
    }
    drop(conn);
    // Dry-run the migrations on a copy so a bad older-schema backup is rejected up front.
    let probe = sandbox.join("migrate_probe.db");
    fs::copy(&db_path, &probe)?;
    let mut pc = crate::db::open_connection(&probe)
        .map_err(|e| StorageError::Backup(format!("backup cannot be migrated: {e}")))?;
    crate::migrations::run(&mut pc)
        .map_err(|e| StorageError::Backup(format!("backup cannot be migrated: {e}")))?;
    Ok(manifest)
}

fn sidecar(path: &Path, suffix: &str) -> std::path::PathBuf {
    let mut s = path.as_os_str().to_os_string();
    s.push(suffix);
    s.into()
}

/// Snapshot, overwrite, rollback on failure. Err carries the history status.
fn overwrite(
    db: &Db,
    src: &Path,
    copy: &dyn Fn(&Path, &Path) -> std::io::Result<()>,
) -> std::result::Result<(), (StorageError, &'static str)> {
    // Fold the WAL into the main file so the snapshot is complete.
    db.write(|c| Ok(c.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?))
        .map_err(|e| (e, "failed"))?;
    let mut rolled_back = false;
    let swapped = db.swap_file(|live| {
        let snap_dir = live.with_file_name("recovery_last_good");
        let _ = fs::remove_dir_all(&snap_dir);
        fs::create_dir_all(&snap_dir)?;
        let snap_main = snap_dir.join(live.file_name().unwrap_or_default());
        let snap = |sfx: &str| sidecar(&snap_main, sfx);
        for sfx in ["", "-wal", "-shm"] {
            let from = sidecar(live, sfx);
            if from.exists() {
                fs::copy(&from, snap(sfx))?;
            }
        }
        let written = copy(src, live)
            .and_then(|()| {
                for sfx in ["-wal", "-shm"] {
                    let stale = sidecar(live, sfx);
                    if stale.exists() {
                        fs::remove_file(stale)?;
                    }
                }
                Ok(())
            })
            .map_err(StorageError::from)
            // Open + migrate here so a bad file is rolled back before the pool reopens.
            .and_then(|()| {
                let mut c = crate::db::open_connection(live)?;
                crate::migrations::run(&mut c).map(|_| ())
            });
        if let Err(e) = written {
            let restored = (|| -> std::io::Result<()> {
                for sfx in ["", "-wal", "-shm"] {
                    let (from, to) = (snap(sfx), sidecar(live, sfx));
                    if from.exists() {
                        fs::copy(&from, &to)?;
                    } else {
                        let _ = fs::remove_file(&to);
                    }
                }
                Ok(())
            })();
            return match restored {
                Ok(()) => {
                    rolled_back = true;
                    Err(e)
                }
                Err(re) => Err(StorageError::Backup(format!(
                    "import failed ({e}) and restoring the previous database also failed ({re});                      the live database may be damaged, snapshot is at {}",
                    snap_dir.display()
                ))),
            };
        }
        Ok(())
    });
    swapped.map_err(|e| (e, if rolled_back { "rolled_back" } else { "failed" }))
}
