use std::fs::File;
use std::io::Read;
use std::path::Path;

use deskpal_core::models::TaskInput;
use deskpal_storage::backup::{export, sha256_file, BackupManifest};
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
    assert_eq!(manifest.schema_version, 3);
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
