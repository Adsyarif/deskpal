use std::fs::File;
use std::io::Read;
use std::path::Path;

use deskpal_core::models::TaskInput;
use deskpal_storage::backup::{export, sha256_file, BackupManifest};
use deskpal_storage::migrations::SUPPORTED_VERSION;
use deskpal_storage::{repo, Db};
use tempfile::TempDir;

fn fresh_with_task() -> (TempDir, Db) {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(&dir.path().join("deskpal.db")).unwrap();
    let input = TaskInput {
        title: "t".into(),
        body: String::new(),
        color: None,
        tags: vec![],
        start_at: None,
        deadline: None,
        board_x: None,
        board_y: None,
    };
    db.write(|c| repo::create_task(c, &input)).unwrap();
    (dir, db)
}

fn extract(zip_path: &Path, out_dir: &Path) -> (Vec<String>, BackupManifest) {
    let mut zip = zip::ZipArchive::new(File::open(zip_path).unwrap()).unwrap();
    let mut names: Vec<String> = zip.file_names().map(String::from).collect();
    names.sort();
    let mut db_bytes = Vec::new();
    zip.by_name("deskpal.db")
        .unwrap()
        .read_to_end(&mut db_bytes)
        .unwrap();
    std::fs::write(out_dir.join("deskpal.db"), db_bytes).unwrap();
    let mut json = String::new();
    zip.by_name("backup_manifest.json")
        .unwrap()
        .read_to_string(&mut json)
        .unwrap();
    (names, serde_json::from_str(&json).unwrap())
}

#[test]
fn export_writes_zip_with_manifest() {
    let (dir, db) = fresh_with_task();
    let dest = dir.path().join("out.zip");
    let m = export(&db, &dest, "9.9.9").unwrap();
    let out = tempfile::tempdir().unwrap();
    let (names, manifest) = extract(&dest, out.path());
    assert_eq!(names, ["backup_manifest.json", "deskpal.db"]);
    assert_eq!(manifest.schema_version, SUPPORTED_VERSION);
    assert_eq!(manifest.format, 1);
    assert_eq!(manifest.app_version, "9.9.9");
    assert_eq!(manifest.db_sha256, m.db_sha256);
    assert_eq!(
        manifest.db_sha256,
        sha256_file(&out.path().join("deskpal.db")).unwrap()
    );
}

#[test]
fn export_is_consistent_snapshot() {
    let (dir, db) = fresh_with_task();
    let dest = dir.path().join("out.zip");
    export(&db, &dest, "1").unwrap();
    let out = tempfile::tempdir().unwrap();
    extract(&dest, out.path());
    let conn = rusqlite::Connection::open(out.path().join("deskpal.db")).unwrap();
    let n: i64 = conn
        .query_row("SELECT COUNT(*) FROM sticky_note_tasks", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 1);
}

#[test]
fn export_logs_history() {
    let (dir, db) = fresh_with_task();
    let dest = dir.path().join("out.zip");
    export(&db, &dest, "1").unwrap();
    let (kind, status, file, sha): (String, String, String, String) = db
        .read(|c| {
            Ok(c.query_row(
                "SELECT kind, status, file_name, sha256 FROM backup_history",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )?)
        })
        .unwrap();
    assert_eq!((kind.as_str(), status.as_str()), ("export", "ok"));
    assert_eq!(file, "out.zip");
    assert_eq!(sha, sha256_file(&dest).unwrap());
}

#[test]
fn export_failure_logs_failed_row() {
    let (dir, db) = fresh_with_task();
    let dest = dir.path().join("missing_dir").join("out.zip");
    assert!(export(&db, &dest, "1").is_err());
    let (status, err): (String, Option<String>) = db
        .read(|c| {
            Ok(
                c.query_row("SELECT status, error FROM backup_history", [], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })?,
            )
        })
        .unwrap();
    assert_eq!(status, "failed");
    assert!(err.is_some());
}

// ---- import ----

use deskpal_storage::backup::{import, import_with};
use deskpal_storage::StorageError;
use std::io::Write;

fn task_input(title: &str) -> TaskInput {
    TaskInput {
        title: title.into(),
        body: String::new(),
        color: None,
        tags: vec![],
        start_at: None,
        deadline: None,
        board_x: None,
        board_y: None,
    }
}

/// Writes a zip with the given (name, bytes) entries.
fn write_zip(path: &Path, entries: &[(&str, Vec<u8>)]) {
    let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
    let opts = zip::write::SimpleFileOptions::default();
    for (name, bytes) in entries {
        zip.start_file(*name, opts).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
}

fn manifest_json(sha: &str, schema: u32) -> Vec<u8> {
    serde_json::to_vec(&BackupManifest {
        format: 1,
        app_version: "1".into(),
        schema_version: schema,
        created_at: "2026-01-01T00:00:00.000Z".into(),
        db_sha256: sha.into(),
    })
    .unwrap()
}

fn sha_bytes(dir: &Path, bytes: &[u8]) -> String {
    let p = dir.join("sha.tmp");
    std::fs::write(&p, bytes).unwrap();
    sha256_file(&p).unwrap()
}

fn live_sha(db: &Db) -> String {
    db.write(|c| {
        c.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        Ok(())
    })
    .unwrap();
    sha256_file(db.path()).unwrap()
}

fn live_version(db: &Db) -> u32 {
    db.read(deskpal_storage::migrations::user_version).unwrap()
}

fn last_history(db: &Db, kind: &str) -> Option<String> {
    db.read(|c| {
        Ok(c.query_row(
            "SELECT status FROM backup_history WHERE kind = ?1 ORDER BY id DESC LIMIT 1",
            [kind],
            |r| r.get(0),
        )
        .ok())
    })
    .unwrap()
}

fn task_count(db: &Db) -> usize {
    db.read(repo::list_tasks).unwrap().len()
}

/// Exports `db` and returns the extracted db bytes.
fn exported_db_bytes(dir: &Path, db: &Db) -> Vec<u8> {
    let z = dir.join("src.zip");
    export(db, &z, "1").unwrap();
    let out = dir.join("x");
    std::fs::create_dir_all(&out).unwrap();
    extract(&z, &out);
    std::fs::read(out.join("deskpal.db")).unwrap()
}

#[test]
fn import_roundtrip() {
    let (dir, db) = fresh_with_task();
    let z = dir.path().join("b.zip");
    export(&db, &z, "1").unwrap();
    db.write(|c| repo::create_task(c, &task_input("second")))
        .unwrap();
    assert_eq!(task_count(&db), 2);
    import(&db, &z).unwrap();
    assert_eq!(task_count(&db), 1);
    assert_eq!(last_history(&db, "import").as_deref(), Some("ok"));
}

#[test]
fn import_rejects_tampered_hash() {
    let (dir, db) = fresh_with_task();
    let mut bytes = exported_db_bytes(dir.path(), &db);
    let good = sha_bytes(dir.path(), &bytes);
    bytes.extend_from_slice(b"tamper");
    let z = dir.path().join("t.zip");
    write_zip(
        &z,
        &[
            ("deskpal.db", bytes),
            ("backup_manifest.json", manifest_json(&good, 3)),
        ],
    );
    let err = import(&db, &z).unwrap_err();
    assert!(matches!(err, StorageError::Backup(_)), "{err:?}");
    assert_eq!(task_count(&db), 1);
    assert_eq!(last_history(&db, "import").as_deref(), Some("failed"));
}

#[test]
fn import_rejects_traversal() {
    let (dir, db) = fresh_with_task();
    let bytes = exported_db_bytes(dir.path(), &db);
    let sha = sha_bytes(dir.path(), &bytes);
    let z = dir.path().join("e.zip");
    write_zip(
        &z,
        &[
            ("../evil.txt", b"x".to_vec()),
            ("deskpal.db", bytes),
            ("backup_manifest.json", manifest_json(&sha, 3)),
        ],
    );
    assert!(import(&db, &z).is_err());
    assert!(!dir.path().join("../evil.txt").exists());
}

#[test]
fn import_rejects_corrupt_db() {
    let (dir, db) = fresh_with_task();
    let bytes: Vec<u8> = (0..4096u32)
        .map(|i| (i.wrapping_mul(2654435761) >> 7) as u8)
        .collect();
    let sha = sha_bytes(dir.path(), &bytes);
    let z = dir.path().join("c.zip");
    write_zip(
        &z,
        &[
            ("deskpal.db", bytes),
            ("backup_manifest.json", manifest_json(&sha, 3)),
        ],
    );
    assert!(import(&db, &z).is_err());
    assert_eq!(task_count(&db), 1);
}

#[test]
fn import_rejects_newer_schema() {
    let (dir, db) = fresh_with_task();
    let bytes = exported_db_bytes(dir.path(), &db);
    let copy = dir.path().join("newer.db");
    std::fs::write(&copy, bytes).unwrap();
    rusqlite::Connection::open(&copy)
        .unwrap()
        .pragma_update(None, "user_version", SUPPORTED_VERSION + 1)
        .unwrap();
    let newer = std::fs::read(&copy).unwrap();
    let sha = sha_bytes(dir.path(), &newer);
    let z = dir.path().join("n.zip");
    write_zip(
        &z,
        &[
            ("deskpal.db", newer),
            (
                "backup_manifest.json",
                manifest_json(&sha, SUPPORTED_VERSION + 1),
            ),
        ],
    );
    let err = import(&db, &z).unwrap_err();
    assert!(err.to_string().to_lowercase().contains("schema"), "{err}");
    assert_eq!(task_count(&db), 1);
    assert_eq!(live_version(&db), SUPPORTED_VERSION);
}

#[test]
fn import_write_failure_rolls_back() {
    let (dir, db) = fresh_with_task();
    let z = dir.path().join("b.zip");
    export(&db, &z, "1").unwrap();
    db.write(|c| repo::create_task(c, &task_input("second")))
        .unwrap();
    let before = live_sha(&db);
    let live = db.path().to_path_buf();
    let err = import_with(&db, &z, &|src, dst| {
        if dst == live {
            std::fs::write(dst, vec![0xABu8; 8192])?;
            Err(std::io::Error::other("disk full"))
        } else {
            std::fs::copy(src, dst).map(|_| ())
        }
    })
    .unwrap_err();
    assert!(err.to_string().contains("disk full"), "{err}");
    // The history row is written after the reopen, so compare the pre-overwrite snapshot.
    let snap = db
        .path()
        .with_file_name("recovery_last_good")
        .join("deskpal.db");
    assert_eq!(sha256_file(&snap).unwrap(), before);
    assert_eq!(task_count(&db), 2);
    let check: String = db
        .read(|c| Ok(c.query_row("PRAGMA integrity_check", [], |r| r.get(0))?))
        .unwrap();
    assert_eq!(check, "ok");
    assert_eq!(last_history(&db, "import").as_deref(), Some("rolled_back"));
}

#[test]
fn import_rejects_unmigratable_backup() {
    let (dir, db) = fresh_with_task();
    let bytes = exported_db_bytes(dir.path(), &db);
    let copy = dir.path().join("old.db");
    std::fs::write(&copy, bytes).unwrap();
    // Claims v2 but already holds migration 003's tables, so migrating it fails.
    rusqlite::Connection::open(&copy)
        .unwrap()
        .pragma_update(None, "user_version", 2)
        .unwrap();
    let old = std::fs::read(&copy).unwrap();
    let sha = sha_bytes(dir.path(), &old);
    let z = dir.path().join("o.zip");
    write_zip(
        &z,
        &[
            ("deskpal.db", old),
            ("backup_manifest.json", manifest_json(&sha, 2)),
        ],
    );
    let err = import(&db, &z).unwrap_err();
    assert!(err.to_string().contains("migrated"), "{err}");
    assert_eq!(task_count(&db), 1);
    assert_eq!(live_version(&db), SUPPORTED_VERSION);
    assert_eq!(last_history(&db, "import").as_deref(), Some("failed"));
}

#[test]
fn history_lists_newest_first_with_limit() {
    let (dir, db) = fresh_with_task();
    for name in ["a.zip", "b.zip", "c.zip"] {
        export(&db, &dir.path().join(name), "t").unwrap();
    }
    let rows = db.read(|c| repo::list_backup_history(c, 2)).unwrap();
    let names: Vec<_> = rows.iter().map(|r| r.file_name.as_str()).collect();
    assert_eq!(names, ["c.zip", "b.zip"]);
    assert_eq!(rows[0].kind, "export");
    assert_eq!(rows[0].status, "ok");
}
