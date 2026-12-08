//! Backup export: a zip holding a consistent snapshot of the database plus a manifest.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

use crate::migrations::user_version;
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
            log_history(db, &file_name, Some(&zip_sha), "ok", None)?;
            Ok(manifest)
        }
        Err(e) => {
            // The failed-row insert is best effort; the original error matters more.
            let _ = log_history(db, &file_name, None, "failed", Some(&e.to_string()));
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
    file_name: &str,
    sha: Option<&str>,
    status: &str,
    error: Option<&str>,
) -> Result<()> {
    db.write(|c| {
        c.execute(
            "INSERT INTO backup_history (kind, file_name, sha256, status, error) VALUES ('export', ?1, ?2, ?3, ?4)",
            rusqlite::params![file_name, sha, status, error],
        )?;
        Ok(())
    })
}

fn zip_err(e: zip::result::ZipError) -> StorageError {
    StorageError::Backup(e.to_string())
}
