//! Typed repositories. Inputs reaching here are already validated by
//! `deskpal_core::validation`; the schema CHECKs are the last line of defense.

use std::collections::BTreeMap;

use deskpal_core::models::{
    CharacterInstance, Persona, PositionUpdate, Role, Task, TaskInput, TaskStatus, WellbeingKind,
    WellbeingRule, WellbeingRuleUpdate,
};
use deskpal_core::validation::now_utc;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde_json::Value;

use crate::{Result, StorageError};

fn json_col(row: &Row, idx: &str) -> rusqlite::Result<Value> {
    let raw: String = row.get(idx)?;
    serde_json::from_str(&raw).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
    })
}

fn not_found(what: &str, id: &str) -> StorageError {
    StorageError::NotFound(format!("{what} '{id}'"))
}

// ---- backup history ---------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupHistoryRow {
    pub kind: String,
    pub file_name: String,
    pub status: String,
    pub error: Option<String>,
    pub created_at: String,
}

/// Newest first; `id` breaks ties between rows logged in the same millisecond.
pub fn list_backup_history(conn: &Connection, limit: u32) -> Result<Vec<BackupHistoryRow>> {
    let mut stmt = conn.prepare(
        "SELECT kind, file_name, status, error, created_at FROM backup_history          ORDER BY created_at DESC, id DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map([limit], |r| {
        Ok(BackupHistoryRow {
            kind: r.get(0)?,
            file_name: r.get(1)?,
            status: r.get(2)?,
            error: r.get(3)?,
            created_at: r.get(4)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

// ---- personas & roles -------------------------------------------------------

pub fn list_personas(conn: &Connection) -> Result<Vec<Persona>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, description, dialogue_templates, is_custom FROM personas ORDER BY is_custom, name",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(Persona {
            id: r.get("id")?,
            name: r.get("name")?,
            description: r.get("description")?,
            dialogue_templates: json_col(r, "dialogue_templates")?,
            is_custom: r.get("is_custom")?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn delete_persona(conn: &Connection, id: &str) -> Result<()> {
    match conn.execute("DELETE FROM personas WHERE id = ?1", [id])? {
        0 => Err(not_found("persona", id)),
        _ => Ok(()),
    }
}

pub fn list_roles(conn: &Connection) -> Result<Vec<Role>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, description, rules, is_custom FROM roles ORDER BY is_custom, name",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(Role {
            id: r.get("id")?,
            name: r.get("name")?,
            description: r.get("description")?,
            rules: json_col(r, "rules")?,
            is_custom: r.get("is_custom")?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn create_custom_role(
    conn: &Connection,
    name: &str,
    description: &str,
    rules: &Value,
) -> Result<Role> {
    let id = format!("role_custom_{}", uuid::Uuid::new_v4());
    conn.execute(
        "INSERT INTO roles (id, name, description, rules, is_custom) VALUES (?1, ?2, ?3, ?4, 1)",
        params![id, name, description, rules.to_string()],
    )?;
    custom_role(conn, &id)
}

pub fn update_custom_role(
    conn: &Connection,
    id: &str,
    name: &str,
    description: &str,
    rules: &Value,
) -> Result<Role> {
    match conn.execute(
        "UPDATE roles SET name = ?2, description = ?3, rules = ?4 WHERE id = ?1 AND is_custom = 1",
        params![id, name, description, rules.to_string()],
    )? {
        0 => Err(not_found("role", id)),
        _ => custom_role(conn, id),
    }
}

pub fn delete_custom_role(conn: &Connection, id: &str) -> Result<()> {
    match conn.execute("DELETE FROM roles WHERE id = ?1 AND is_custom = 1", [id])? {
        0 => Err(not_found("role", id)),
        _ => Ok(()),
    }
}

fn custom_role(conn: &Connection, id: &str) -> Result<Role> {
    list_roles(conn)?
        .into_iter()
        .find(|r| r.id == id)
        .ok_or_else(|| not_found("role", id))
}

pub fn create_custom_persona(
    conn: &Connection,
    name: &str,
    description: &str,
    templates: &Value,
) -> Result<Persona> {
    let id = format!("persona_custom_{}", uuid::Uuid::new_v4());
    conn.execute(
        "INSERT INTO personas (id, name, description, dialogue_templates, is_custom) VALUES (?1, ?2, ?3, ?4, 1)",
        params![id, name, description, templates.to_string()],
    )?;
    custom_persona(conn, &id)
}

pub fn update_custom_persona(
    conn: &Connection,
    id: &str,
    name: &str,
    description: &str,
    templates: &Value,
) -> Result<Persona> {
    match conn.execute(
        "UPDATE personas SET name = ?2, description = ?3, dialogue_templates = ?4 WHERE id = ?1 AND is_custom = 1",
        params![id, name, description, templates.to_string()],
    )? {
        0 => Err(not_found("persona", id)),
        _ => custom_persona(conn, id),
    }
}

pub fn delete_custom_persona(conn: &Connection, id: &str) -> Result<()> {
    match conn.execute("DELETE FROM personas WHERE id = ?1 AND is_custom = 1", [id])? {
        0 => Err(not_found("persona", id)),
        _ => Ok(()),
    }
}

fn custom_persona(conn: &Connection, id: &str) -> Result<Persona> {
    list_personas(conn)?
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| not_found("persona", id))
}

// ---- character instances ----------------------------------------------------

pub fn create_character(
    conn: &Connection,
    pack_id: &str,
    display_name: &str,
    persona_id: &str,
    role_ids: &[String],
) -> Result<CharacterInstance> {
    let id = uuid::Uuid::new_v4().to_string();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO character_instances (id, pack_id, display_name, persona_id) VALUES (?1, ?2, ?3, ?4)",
        params![id, pack_id, display_name, persona_id],
    )?;
    for role in role_ids {
        tx.execute(
            "INSERT INTO character_roles (character_id, role_id) VALUES (?1, ?2)",
            params![id, role],
        )?;
    }
    tx.commit()?;
    list_characters(conn)?
        .into_iter()
        .find(|c| c.id == id)
        .ok_or_else(|| not_found("character", &id))
}

pub fn list_characters(conn: &Connection) -> Result<Vec<CharacterInstance>> {
    let mut roles: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut stmt =
        conn.prepare("SELECT character_id, role_id FROM character_roles ORDER BY role_id")?;
    for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        let (cid, rid) = row?;
        roles.entry(cid).or_default().push(rid);
    }

    let mut stmt = conn.prepare(
        "SELECT id, pack_id, display_name, persona_id, monitor_id, pos_x, pos_y, scale, volume, is_visible
         FROM character_instances ORDER BY created_at",
    )?;
    let rows = stmt.query_map([], |r| {
        let id: String = r.get("id")?;
        Ok(CharacterInstance {
            role_ids: roles.get(&id).cloned().unwrap_or_default(),
            id,
            pack_id: r.get("pack_id")?,
            display_name: r.get("display_name")?,
            persona_id: r.get("persona_id")?,
            monitor_id: r.get("monitor_id")?,
            pos_x: r.get("pos_x")?,
            pos_y: r.get("pos_y")?,
            scale: r.get("scale")?,
            volume: r.get("volume")?,
            is_visible: r.get("is_visible")?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Replaces a character's name, persona and roles in one transaction.
pub fn update_character(
    conn: &Connection,
    id: &str,
    pack_id: &str,
    display_name: &str,
    persona_id: &str,
    volume: f64,
    role_ids: &[String],
) -> Result<()> {
    let tx = conn.unchecked_transaction()?;
    let n = tx.execute(
        "UPDATE character_instances SET pack_id = ?2, display_name = ?3, persona_id = ?4, volume = ?6, updated_at = ?5 WHERE id = ?1",
        params![id, pack_id, display_name, persona_id, now_utc(), volume],
    )?;
    if n == 0 {
        return Err(not_found("character", id));
    }
    tx.execute(
        "DELETE FROM character_roles WHERE character_id = ?1",
        params![id],
    )?;
    for role in role_ids {
        tx.execute(
            "INSERT INTO character_roles (character_id, role_id) VALUES (?1, ?2)",
            params![id, role],
        )?;
    }
    tx.commit()?;
    Ok(())
}

pub fn update_character_position(conn: &Connection, p: &PositionUpdate) -> Result<()> {
    let n = conn.execute(
        "UPDATE character_instances SET pos_x = ?2, pos_y = ?3, monitor_id = ?4, updated_at = ?5 WHERE id = ?1",
        params![p.id, p.pos_x, p.pos_y, p.monitor_id, now_utc()],
    )?;
    if n == 0 {
        return Err(not_found("character", &p.id));
    }
    Ok(())
}

// ---- tasks -------------------------------------------------------------------

const TASK_COLUMNS: &str = "id, title, body, color, tags, start_at, deadline, status, board_x, board_y, completed_at, created_at, updated_at";

fn task_from_row(r: &Row) -> rusqlite::Result<Task> {
    let status: String = r.get("status")?;
    Ok(Task {
        id: r.get("id")?,
        title: r.get("title")?,
        body: r.get("body")?,
        color: r.get("color")?,
        tags: serde_json::from_value(json_col(r, "tags")?).unwrap_or_default(),
        start_at: r.get("start_at")?,
        deadline: r.get("deadline")?,
        status: if status == "done" {
            TaskStatus::Done
        } else {
            TaskStatus::Open
        },
        board_x: r.get("board_x")?,
        board_y: r.get("board_y")?,
        completed_at: r.get("completed_at")?,
        created_at: r.get("created_at")?,
        updated_at: r.get("updated_at")?,
    })
}

pub fn get_task(conn: &Connection, id: &str) -> Result<Task> {
    conn.query_row(
        &format!("SELECT {TASK_COLUMNS} FROM sticky_note_tasks WHERE id = ?1"),
        [id],
        task_from_row,
    )
    .optional()?
    .ok_or_else(|| not_found("task", id))
}

/// Open tasks first (soonest deadline first, no deadline last), then done tasks.
pub fn list_tasks(conn: &Connection) -> Result<Vec<Task>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {TASK_COLUMNS} FROM sticky_note_tasks
         ORDER BY status = 'done', deadline IS NULL, deadline, created_at"
    ))?;
    let rows = stmt.query_map([], task_from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn create_task(conn: &Connection, input: &TaskInput) -> Result<Task> {
    let id = uuid::Uuid::new_v4().to_string();
    let now = now_utc();
    conn.execute(
        "INSERT INTO sticky_note_tasks (id, title, body, color, tags, start_at, deadline, board_x, board_y, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
        params![
            id,
            input.title,
            input.body,
            input.color.as_deref().unwrap_or(deskpal_core::validation::DEFAULT_TASK_COLOR),
            serde_json::to_string(&input.tags)?,
            input.start_at,
            input.deadline,
            input.board_x,
            input.board_y,
            now,
        ],
    )?;
    get_task(conn, &id)
}

pub fn update_task(conn: &Connection, id: &str, input: &TaskInput) -> Result<Task> {
    let n = conn.execute(
        "UPDATE sticky_note_tasks SET title = ?2, body = ?3, color = ?4, tags = ?5, start_at = ?6,
         deadline = ?7, board_x = ?8, board_y = ?9, updated_at = ?10 WHERE id = ?1",
        params![
            id,
            input.title,
            input.body,
            input
                .color
                .as_deref()
                .unwrap_or(deskpal_core::validation::DEFAULT_TASK_COLOR),
            serde_json::to_string(&input.tags)?,
            input.start_at,
            input.deadline,
            input.board_x,
            input.board_y,
            now_utc(),
        ],
    )?;
    if n == 0 {
        return Err(not_found("task", id));
    }
    get_task(conn, id)
}

/// Idempotent: completing a done task keeps its original `completed_at`.
pub fn complete_task(conn: &Connection, id: &str) -> Result<Task> {
    let now = now_utc();
    let n = conn.execute(
        "UPDATE sticky_note_tasks SET status = 'done', completed_at = COALESCE(completed_at, ?2), updated_at = ?2
         WHERE id = ?1",
        params![id, now],
    )?;
    if n == 0 {
        return Err(not_found("task", id));
    }
    get_task(conn, id)
}

// ---- wellbeing -----------------------------------------------------------------

fn wellbeing_from_row(r: &Row) -> rusqlite::Result<WellbeingRule> {
    let kind: String = r.get("kind")?;
    let kind = match kind.as_str() {
        "drink" => WellbeingKind::Drink,
        "eat" => WellbeingKind::Eat,
        "rest" => WellbeingKind::Rest,
        _ => WellbeingKind::Move,
    };
    Ok(WellbeingRule {
        id: r.get("id")?,
        kind,
        enabled: r.get("enabled")?,
        interval_minutes: r.get("interval_minutes")?,
        pause_on_idle: r.get("pause_on_idle")?,
        active_from: r.get("active_from")?,
        active_to: r.get("active_to")?,
    })
}

const WB_COLUMNS: &str =
    "id, kind, enabled, interval_minutes, pause_on_idle, active_from, active_to";

pub fn list_wellbeing_rules(conn: &Connection) -> Result<Vec<WellbeingRule>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {WB_COLUMNS} FROM wellbeing_rules ORDER BY id"
    ))?;
    let rows = stmt.query_map([], wellbeing_from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn update_wellbeing_rule(
    conn: &Connection,
    id: &str,
    u: &WellbeingRuleUpdate,
) -> Result<WellbeingRule> {
    let n = conn.execute(
        "UPDATE wellbeing_rules SET enabled = ?2, interval_minutes = ?3, pause_on_idle = ?4,
         active_from = ?5, active_to = ?6, updated_at = ?7 WHERE id = ?1",
        params![
            id,
            u.enabled,
            u.interval_minutes,
            u.pause_on_idle,
            u.active_from,
            u.active_to,
            now_utc()
        ],
    )?;
    if n == 0 {
        return Err(not_found("wellbeing rule", id));
    }
    Ok(conn.query_row(
        &format!("SELECT {WB_COLUMNS} FROM wellbeing_rules WHERE id = ?1"),
        [id],
        wellbeing_from_row,
    )?)
}

// ---- settings & event log ----------------------------------------------------

pub fn get_settings(conn: &Connection) -> Result<BTreeMap<String, Value>> {
    let mut stmt = conn.prepare("SELECT key, value FROM settings")?;
    let mut out = BTreeMap::new();
    for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        let (k, v) = row?;
        out.insert(k, serde_json::from_str(&v)?);
    }
    Ok(out)
}

pub fn set_setting(conn: &Connection, key: &str, value: &Value) -> Result<()> {
    conn.execute(
        "INSERT INTO settings (key, value, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        params![key, serde_json::to_string(value)?, now_utc()],
    )?;
    Ok(())
}

pub fn log_event(conn: &Connection, kind: &str, payload: &Value) -> Result<()> {
    conn.execute(
        "INSERT INTO event_logs (kind, payload, created_at) VALUES (?1, ?2, ?3)",
        params![kind, serde_json::to_string(payload)?, now_utc()],
    )?;
    Ok(())
}

/// Retention: deletes log rows created before `cutoff` (RFC 3339 UTC). Returns rows removed.
pub fn prune_event_logs(conn: &Connection, cutoff: &str) -> Result<usize> {
    Ok(conn.execute("DELETE FROM event_logs WHERE created_at < ?1", [cutoff])?)
}

// ---- character packs ----------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackRow {
    pub id: String,
    pub name: String,
    pub renderer: String,
    pub version: u32,
    pub has_voice: bool,
    pub installed_at: String,
}

pub fn insert_pack(conn: &Connection, p: &PackRow) -> Result<()> {
    conn.execute(
        "INSERT INTO character_packs (id, name, renderer, version, has_voice, installed_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            p.id,
            p.name,
            p.renderer,
            p.version,
            p.has_voice,
            p.installed_at
        ],
    )?;
    Ok(())
}

pub fn list_packs(conn: &Connection) -> Result<Vec<PackRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, renderer, version, has_voice, installed_at FROM character_packs ORDER BY name, id",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(PackRow {
            id: r.get(0)?,
            name: r.get(1)?,
            renderer: r.get(2)?,
            version: r.get(3)?,
            has_voice: r.get(4)?,
            installed_at: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn ensure_pack_unused(conn: &Connection, id: &str) -> Result<()> {
    // pack_id has no FK (the built-in pack is not a row), so check explicitly.
    let used: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM character_instances WHERE pack_id = ?1)",
        [id],
        |r| r.get(0),
    )?;
    if used {
        return Err(StorageError::Constraint("pack in use".into()));
    }
    Ok(())
}

pub fn delete_pack(conn: &Connection, id: &str) -> Result<()> {
    ensure_pack_unused(conn, id)?;
    match conn.execute("DELETE FROM character_packs WHERE id = ?1", [id])? {
        0 => Err(not_found("pack", id)),
        _ => Ok(()),
    }
}
