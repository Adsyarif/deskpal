use deskpal_core::models::{PositionUpdate, TaskInput, TaskStatus, WellbeingRuleUpdate};
use deskpal_storage::db::open_connection;
use deskpal_storage::migrations::{migrate_to, user_version, SUPPORTED_VERSION};
use deskpal_storage::{repo, Db, StorageError};
use serde_json::json;
use tempfile::TempDir;

fn fresh() -> (TempDir, Db) {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(&dir.path().join("deskpal.db")).unwrap();
    (dir, db)
}

fn count(db: &Db, table: &str) -> i64 {
    db.read(|c| Ok(c.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))?))
        .unwrap()
}

fn task(title: &str) -> TaskInput {
    TaskInput {
        title: title.into(),
        body: String::new(),
        color: None,
        tags: vec!["work".into()],
        start_at: None,
        deadline: None,
        board_x: None,
        board_y: None,
    }
}

#[test]
fn fresh_db_is_at_supported_version_with_seed() {
    let (_d, db) = fresh();
    assert_eq!(SUPPORTED_VERSION, 4);
    assert_eq!(db.read(user_version).unwrap(), 4);
    assert_eq!(count(&db, "roles"), 3);
    assert_eq!(count(&db, "personas"), 3);
    assert_eq!(count(&db, "wellbeing_rules"), 4);
}

#[test]
fn pragmas_applied_per_connection() {
    let (_d, db) = fresh();
    db.read(|c| {
        let mode: String = c.query_row("PRAGMA journal_mode", [], |r| r.get(0))?;
        let fk: i64 = c.query_row("PRAGMA foreign_keys", [], |r| r.get(0))?;
        let busy: i64 = c.query_row("PRAGMA busy_timeout", [], |r| r.get(0))?;
        let sync: i64 = c.query_row("PRAGMA synchronous", [], |r| r.get(0))?;
        let cache: i64 = c.query_row("PRAGMA cache_size", [], |r| r.get(0))?;
        assert_eq!(mode, "wal");
        assert_eq!(fk, 1);
        assert_eq!(busy, 5000);
        assert_eq!(sync, 1, "NORMAL");
        assert_eq!(cache, -2000);
        Ok(())
    })
    .unwrap();
}

#[test]
fn reopening_is_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("deskpal.db");
    drop(Db::open(&path).unwrap());
    let db = Db::open(&path).unwrap();
    assert_eq!(db.read(user_version).unwrap(), 4);
    assert_eq!(count(&db, "personas"), 3);
    assert_eq!(count(&db, "settings"), 5);
}

#[test]
fn upgrade_from_v1_preserves_data() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("deskpal.db");
    {
        let mut conn = open_connection(&path).unwrap();
        assert_eq!(migrate_to(&mut conn, 1).unwrap(), 1);
        conn.execute(
            "INSERT INTO sticky_note_tasks (id, title) VALUES ('old-task', 'from v1')",
            [],
        )
        .unwrap();
    }
    let db = Db::open(&path).unwrap();
    assert_eq!(db.read(user_version).unwrap(), 4);
    assert_eq!(
        db.read(|c| repo::get_task(c, "old-task")).unwrap().title,
        "from v1"
    );
    assert_eq!(count(&db, "personas"), 3);
    assert_eq!(count(&db, "backup_history"), 0);
}

#[test]
fn newer_schema_is_refused_without_changes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("deskpal.db");
    {
        let conn = open_connection(&path).unwrap();
        conn.pragma_update(None, "user_version", SUPPORTED_VERSION + 1)
            .unwrap();
    }
    match Db::open(&path) {
        Err(StorageError::SchemaMismatch { supported, found })
            if supported == SUPPORTED_VERSION && found == SUPPORTED_VERSION + 1 => {}
        Err(e) => panic!("unexpected error: {e}"),
        Ok(_) => panic!("expected schema mismatch"),
    }
    let conn = open_connection(&path).unwrap();
    let tables: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(tables, 0, "guard must not migrate anything");
}

#[test]
fn persona_in_use_cannot_be_deleted() {
    let (_d, db) = fresh();
    let ch = db
        .write(|c| {
            repo::create_character(
                c,
                "pal_classic",
                "Pal",
                "persona_cheerful",
                &["role_admin".into()],
            )
        })
        .unwrap();
    assert_eq!(ch.role_ids, vec!["role_admin"]);
    let err = db
        .write(|c| repo::delete_persona(c, "persona_cheerful"))
        .unwrap_err();
    assert!(matches!(err, StorageError::Sqlite(_)), "{err}");
    assert_eq!(count(&db, "personas"), 3);
}

#[test]
fn db_rejects_start_after_deadline_even_unvalidated() {
    let (_d, db) = fresh();
    let mut t = task("bad");
    t.start_at = Some("2026-01-02T00:00:00.000Z".into());
    t.deadline = Some("2026-01-01T00:00:00.000Z".into());
    assert!(db.write(|c| repo::create_task(c, &t)).is_err());
    assert_eq!(count(&db, "sticky_note_tasks"), 0);
}

#[test]
fn task_lifecycle() {
    let (_d, db) = fresh();
    let t = db
        .write(|c| repo::create_task(c, &task("write report")))
        .unwrap();
    assert_eq!(t.status, TaskStatus::Open);
    assert_eq!(t.tags, vec!["work"]);

    let mut edit = task("write final report");
    edit.deadline = Some("2026-03-01T00:00:00.000Z".into());
    let t2 = db.write(|c| repo::update_task(c, &t.id, &edit)).unwrap();
    assert_eq!(t2.title, "write final report");
    assert_eq!(t2.deadline.as_deref(), Some("2026-03-01T00:00:00.000Z"));

    let done = db.write(|c| repo::complete_task(c, &t.id)).unwrap();
    assert_eq!(done.status, TaskStatus::Done);
    let again = db.write(|c| repo::complete_task(c, &t.id)).unwrap();
    assert_eq!(again.completed_at, done.completed_at);

    assert!(matches!(
        db.write(|c| repo::complete_task(c, "missing")),
        Err(StorageError::NotFound(_))
    ));
}

#[test]
fn tasks_sorted_open_by_deadline_first() {
    let (_d, db) = fresh();
    let mk = |title: &str, deadline: Option<&str>| {
        let mut t = task(title);
        t.deadline = deadline.map(Into::into);
        db.write(|c| repo::create_task(c, &t)).unwrap()
    };
    let none = mk("none", None);
    mk("late", Some("2026-05-01T00:00:00.000Z"));
    mk("soon", Some("2026-01-01T00:00:00.000Z"));
    db.write(|c| repo::complete_task(c, &none.id)).unwrap();
    let titles: Vec<_> = db
        .read(repo::list_tasks)
        .unwrap()
        .into_iter()
        .map(|t| t.title)
        .collect();
    assert_eq!(titles, vec!["soon", "late", "none"]);
}

#[test]
fn wellbeing_settings_position_and_logs() {
    let (_d, db) = fresh();
    let u = WellbeingRuleUpdate {
        enabled: false,
        interval_minutes: 30,
        pause_on_idle: false,
        active_from: "09:00".into(),
        active_to: "17:00".into(),
    };
    let r = db
        .write(|c| repo::update_wellbeing_rule(c, "wb_drink", &u))
        .unwrap();
    assert!(!r.enabled);
    assert_eq!(r.interval_minutes, 30);

    db.write(|c| repo::set_setting(c, "locale", &json!("id")))
        .unwrap();
    assert_eq!(db.read(repo::get_settings).unwrap()["locale"], json!("id"));

    let missing = PositionUpdate {
        id: "nope".into(),
        pos_x: 1.0,
        pos_y: 2.0,
        monitor_id: None,
    };
    assert!(matches!(
        db.write(|c| repo::update_character_position(c, &missing)),
        Err(StorageError::NotFound(_))
    ));

    db.write(|c| repo::log_event(c, "test", &json!({"a": 1})))
        .unwrap();
    assert_eq!(
        db.write(|c| repo::prune_event_logs(c, "9999-01-01T00:00:00.000Z"))
            .unwrap(),
        1
    );
}

#[test]
fn update_character_replaces_persona_and_roles() {
    let (_d, db) = fresh();
    let ch = db
        .write(|c| {
            repo::create_character(
                c,
                "pal_classic",
                "Pal",
                "persona_cheerful",
                &["role_admin".into()],
            )
        })
        .unwrap();
    db.write(|c| {
        repo::update_character(
            c,
            &ch.id,
            "pal_classic",
            "Mochi",
            "persona_calm",
            0.25,
            &["role_deadline".into(), "role_wellness".into()],
        )
    })
    .unwrap();
    let got = db.read(repo::list_characters).unwrap().remove(0);
    assert_eq!(
        (got.display_name.as_str(), got.persona_id.as_str()),
        ("Mochi", "persona_calm")
    );
    assert_eq!(got.volume, 0.25);
    assert_eq!(got.role_ids, vec!["role_deadline", "role_wellness"]);
    let err = db
        .write(|c| {
            repo::update_character(c, "missing", "pal_classic", "x", "persona_calm", 1.0, &[])
        })
        .unwrap_err();
    assert!(matches!(err, StorageError::NotFound(_)));
}

#[test]
fn custom_role_crud_and_builtin_protected() {
    let (_d, db) = fresh();
    let rules = json!([{"trigger": {"type": "task_start"}}]);
    let role = db
        .write(|c| repo::create_custom_role(c, "Mine", "d", &rules))
        .unwrap();
    assert!(role.id.starts_with("role_custom_") && role.is_custom);
    let listed = db.read(repo::list_roles).unwrap();
    assert!(listed.iter().any(|r| r.id == role.id && r.is_custom));
    let upd = db
        .write(|c| repo::update_custom_role(c, &role.id, "Mine2", "d2", &rules))
        .unwrap();
    assert_eq!(upd.name, "Mine2");
    let err = db
        .write(|c| repo::update_custom_role(c, "role_admin", "x", "y", &rules))
        .unwrap_err();
    assert!(matches!(err, StorageError::NotFound(_)), "{err}");
    let err = db
        .write(|c| repo::delete_custom_role(c, "role_admin"))
        .unwrap_err();
    assert!(matches!(err, StorageError::NotFound(_)), "{err}");
    db.write(|c| repo::delete_custom_role(c, &role.id)).unwrap();
    assert_eq!(count(&db, "roles"), 3);
}

#[test]
fn delete_custom_persona_in_use_fails() {
    let (_d, db) = fresh();
    let tpl = json!({"en": {}});
    let p = db
        .write(|c| repo::create_custom_persona(c, "Mine", "d", &tpl))
        .unwrap();
    assert!(p.id.starts_with("persona_custom_"));
    db.write(|c| repo::create_character(c, "pal_classic", "Pal", &p.id, &[]))
        .unwrap();
    let err = db
        .write(|c| repo::delete_custom_persona(c, &p.id))
        .unwrap_err();
    match err {
        StorageError::Sqlite(e) => assert_eq!(
            e.sqlite_error_code(),
            Some(deskpal_storage::rusqlite::ErrorCode::ConstraintViolation)
        ),
        e => panic!("{e}"),
    }
    assert_eq!(count(&db, "personas"), 4);
    let err = db
        .write(|c| repo::update_custom_persona(c, "persona_calm", "x", "y", &tpl))
        .unwrap_err();
    assert!(matches!(err, StorageError::NotFound(_)), "{err}");
}

#[test]
fn delete_pack_in_use_fails() {
    let (_d, db) = fresh();
    let pack = repo::PackRow {
        id: "my_pal".into(),
        name: "My Pal".into(),
        renderer: "sprite".into(),
        version: 2,
        has_voice: false,
        installed_at: "2026-12-08T00:00:00.000Z".into(),
    };
    db.write(|c| repo::insert_pack(c, &pack)).unwrap();
    assert_eq!(db.read(repo::list_packs).unwrap(), vec![pack]);
    let p = db.read(repo::list_personas).unwrap().remove(0);
    db.write(|c| repo::create_character(c, "my_pal", "Pal", &p.id, &[]))
        .unwrap();
    assert!(matches!(
        db.write(|c| repo::delete_pack(c, "my_pal")),
        Err(StorageError::Constraint(_))
    ));
    db.write(|c| {
        c.execute("DELETE FROM character_instances", [])?;
        repo::delete_pack(c, "my_pal")
    })
    .unwrap();
    assert!(db.read(repo::list_packs).unwrap().is_empty());
}
