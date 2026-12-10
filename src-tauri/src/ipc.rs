//! IPC surface: snake_case Tauri commands with validation at the boundary,
//! plus the `DomainEventMsg` event forwarded from the internal bus.

use deskpal_core::export::{self, ExportFormat};
use deskpal_core::models::{
    CharacterInstance, Persona, PositionUpdate, Role, Settings, SettingsPatch, Task, TaskInput,
    WellbeingRule, WellbeingRuleUpdate,
};
use deskpal_core::persona::{self, PersonaTemplates};
use deskpal_core::rules::{self, RoleRule};
use deskpal_core::snap::{self, Rect};
use deskpal_core::{validation, DomainEvent, ValidationError};
use deskpal_storage::{repo, StorageError};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager, State};

use crate::AppState;

#[derive(Debug, Clone, Serialize, Type)]
pub struct IpcError {
    /// `validation` | `not_found` | `constraint` | `schema_mismatch` | `internal`
    pub code: String,
    pub message: String,
    pub field: Option<String>,
}

impl From<ValidationError> for IpcError {
    fn from(e: ValidationError) -> Self {
        Self {
            code: "validation".into(),
            message: e.message,
            field: Some(e.field),
        }
    }
}

impl From<StorageError> for IpcError {
    fn from(e: StorageError) -> Self {
        let code = match &e {
            StorageError::NotFound(_) => "not_found",
            StorageError::SchemaMismatch { .. } => "schema_mismatch",
            StorageError::Backup(_) => "backup",
            StorageError::Constraint(_) => "constraint",
            StorageError::Pack(_) => "pack",
            StorageError::Conflict(_) => "conflict",
            StorageError::Unsupported(_) => "unsupported",
            StorageError::Sqlite(rusqlite_err)
                if rusqlite_err.sqlite_error_code()
                    == Some(deskpal_storage::rusqlite::ErrorCode::ConstraintViolation) =>
            {
                "constraint"
            }
            _ => "internal",
        };
        if code == "internal" {
            tracing::error!(error = %e, "storage error");
            return Self {
                code: code.into(),
                message: "Internal storage error".into(),
                field: None,
            };
        }
        Self {
            code: code.into(),
            message: e.to_string(),
            field: None,
        }
    }
}

type IpcResult<T> = Result<T, IpcError>;

/// Frontend-facing wrapper around internal bus events (event name: `domain-event-msg`).
#[derive(Debug, Clone, Serialize, Deserialize, Type, tauri_specta::Event)]
pub struct DomainEventMsg(pub DomainEvent);

#[tauri::command]
#[specta::specta]
pub async fn get_character_instances(
    state: State<'_, AppState>,
) -> IpcResult<Vec<CharacterInstance>> {
    Ok(state.db.read(repo::list_characters)?)
}

#[tauri::command]
#[specta::specta]
pub async fn update_character_position(
    state: State<'_, AppState>,
    update: PositionUpdate,
) -> IpcResult<()> {
    let update = validation::validate_position(update)?;
    state
        .db
        .write(|c| repo::update_character_position(c, &update))?;
    state
        .bus
        .publish(DomainEvent::CharacterMoved { id: update.id });
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn list_tasks(state: State<'_, AppState>) -> IpcResult<Vec<Task>> {
    Ok(state.db.read(repo::list_tasks)?)
}

#[tauri::command]
#[specta::specta]
pub async fn create_task(state: State<'_, AppState>, input: TaskInput) -> IpcResult<Task> {
    let input = validation::validate_task(input)?;
    let task = state.db.write(|c| repo::create_task(c, &input))?;
    state.bus.publish(DomainEvent::TaskCreated {
        id: task.id.clone(),
    });
    Ok(task)
}

#[tauri::command]
#[specta::specta]
pub async fn update_task(
    state: State<'_, AppState>,
    id: String,
    input: TaskInput,
) -> IpcResult<Task> {
    let input = validation::validate_task(input)?;
    let task = state.db.write(|c| repo::update_task(c, &id, &input))?;
    state.bus.publish(DomainEvent::TaskUpdated { id });
    Ok(task)
}

#[tauri::command]
#[specta::specta]
pub async fn complete_task(state: State<'_, AppState>, id: String) -> IpcResult<Task> {
    let task = state.db.write(|c| repo::complete_task(c, &id))?;
    state.bus.publish(DomainEvent::TaskCompleted { id });
    Ok(task)
}

#[tauri::command]
#[specta::specta]
pub async fn list_wellbeing_rules(state: State<'_, AppState>) -> IpcResult<Vec<WellbeingRule>> {
    Ok(state.db.read(repo::list_wellbeing_rules)?)
}

#[tauri::command]
#[specta::specta]
pub async fn update_wellbeing_rule(
    state: State<'_, AppState>,
    id: String,
    update: WellbeingRuleUpdate,
) -> IpcResult<WellbeingRule> {
    let update = validation::validate_wellbeing_update(update)?;
    let rule = state
        .db
        .write(|c| repo::update_wellbeing_rule(c, &id, &update))?;
    state.bus.publish(DomainEvent::WellbeingRuleChanged { id });
    Ok(rule)
}

#[tauri::command]
#[specta::specta]
pub async fn get_settings(state: State<'_, AppState>) -> IpcResult<Settings> {
    Ok(Settings::from_map(&state.db.read(repo::get_settings)?))
}

/// Writes every set field in one transaction and returns the full settings.
#[tauri::command]
#[specta::specta]
pub async fn set_settings(state: State<'_, AppState>, patch: SettingsPatch) -> IpcResult<Settings> {
    let entries = validation::validate_settings_patch(patch)?.entries();
    let map = state.db.write(|c| {
        let tx = c.transaction()?;
        for (k, v) in &entries {
            repo::set_setting(&tx, k, v)?;
        }
        tx.commit()?;
        repo::get_settings(c)
    })?;
    for (key, _) in entries {
        state.bus.publish(DomainEvent::SettingChanged { key });
    }
    Ok(Settings::from_map(&map))
}

/// Persona fields the UI needs (templates stay server-side).
#[derive(Debug, Clone, Serialize, Type)]
pub struct PersonaSummary {
    pub id: String,
    pub name: String,
    pub description: String,
}

#[tauri::command]
#[specta::specta]
pub async fn list_personas(state: State<'_, AppState>) -> IpcResult<Vec<PersonaSummary>> {
    Ok(state
        .db
        .read(repo::list_personas)?
        .into_iter()
        .map(|p| PersonaSummary {
            id: p.id,
            name: p.name,
            description: p.description,
        })
        .collect())
}

// ---- custom roles & personas --------------------------------------------------

#[derive(Debug, Clone, Serialize, Type)]
pub struct RoleView {
    pub id: String,
    pub name: String,
    pub description: String,
    pub rules: Vec<RoleRule>,
    pub is_custom: bool,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct RoleInput {
    pub name: String,
    pub description: String,
    pub rules: Vec<RoleRule>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PersonaView {
    pub id: String,
    pub name: String,
    pub description: String,
    pub templates: PersonaTemplates,
    pub is_custom: bool,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct PersonaInput {
    pub name: String,
    pub description: String,
    pub templates: PersonaTemplates,
}

fn clean_name(name: &str) -> Result<&str, ValidationError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err(ValidationError {
            field: "name".into(),
            message: "must be 1-60 characters".into(),
        });
    }
    Ok(name)
}

fn internal(e: serde_json::Error) -> IpcError {
    tracing::error!(error = %e, "stored JSON conversion failed");
    IpcError {
        code: "internal".into(),
        message: "Internal storage error".into(),
        field: None,
    }
}

fn role_view(r: Role) -> IpcResult<RoleView> {
    Ok(RoleView {
        // shortcut: a stored role with invalid rules is shown with no rules, fix by re-saving it.
        rules: rules::parse_rules(&r.rules).unwrap_or_default(),
        id: r.id,
        name: r.name,
        description: r.description,
        is_custom: r.is_custom,
    })
}

fn persona_view(p: Persona) -> IpcResult<PersonaView> {
    Ok(PersonaView {
        templates: serde_json::from_value(p.dialogue_templates).map_err(internal)?,
        id: p.id,
        name: p.name,
        description: p.description,
        is_custom: p.is_custom,
    })
}

#[tauri::command]
#[specta::specta]
pub async fn list_roles(state: State<'_, AppState>) -> IpcResult<Vec<RoleView>> {
    state
        .db
        .read(repo::list_roles)?
        .into_iter()
        .map(role_view)
        .collect()
}

#[tauri::command]
#[specta::specta]
pub async fn save_role(
    state: State<'_, AppState>,
    id: Option<String>,
    input: RoleInput,
) -> IpcResult<RoleView> {
    let name = clean_name(&input.name)?;
    rules::validate_rules(&input.rules)?;
    let json = serde_json::to_value(&input.rules).map_err(internal)?;
    let role = state.db.write(|c| match &id {
        Some(id) => repo::update_custom_role(c, id, name, input.description.trim(), &json),
        None => repo::create_custom_role(c, name, input.description.trim(), &json),
    })?;
    state.bus.publish(DomainEvent::RoleChanged {
        id: role.id.clone(),
    });
    role_view(role)
}

#[tauri::command]
#[specta::specta]
pub async fn delete_role(state: State<'_, AppState>, id: String) -> IpcResult<()> {
    state.db.write(|c| repo::delete_custom_role(c, &id))?;
    state.bus.publish(DomainEvent::RoleChanged { id });
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn get_persona(state: State<'_, AppState>, id: String) -> IpcResult<PersonaView> {
    let p = state
        .db
        .read(repo::list_personas)?
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| StorageError::NotFound(format!("persona '{id}'")))?;
    persona_view(p)
}

#[tauri::command]
#[specta::specta]
pub async fn save_persona(
    state: State<'_, AppState>,
    id: Option<String>,
    input: PersonaInput,
) -> IpcResult<PersonaView> {
    let name = clean_name(&input.name)?;
    persona::validate_templates(&input.templates)?;
    let json = serde_json::to_value(&input.templates).map_err(internal)?;
    let p = state.db.write(|c| match &id {
        Some(id) => repo::update_custom_persona(c, id, name, input.description.trim(), &json),
        None => repo::create_custom_persona(c, name, input.description.trim(), &json),
    })?;
    state
        .bus
        .publish(DomainEvent::PersonaChanged { id: p.id.clone() });
    persona_view(p)
}

#[tauri::command]
#[specta::specta]
pub async fn delete_persona(state: State<'_, AppState>, id: String) -> IpcResult<()> {
    state.db.write(|c| repo::delete_custom_persona(c, &id))?;
    state.bus.publish(DomainEvent::PersonaChanged { id });
    Ok(())
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct CharacterUpdate {
    pub pack_id: String,
    pub display_name: String,
    pub persona_id: String,
    pub volume: f64,
    pub role_ids: Vec<String>,
}

pub(crate) fn check_volume(v: f64) -> Result<(), IpcError> {
    if v.is_finite() && (0.0..=1.0).contains(&v) {
        return Ok(());
    }
    Err(ValidationError {
        field: "volume".into(),
        message: "must be between 0 and 1".into(),
    }
    .into())
}

/// Unknown persona/role ids are rejected by foreign keys (`constraint`).
#[tauri::command]
#[specta::specta]
pub async fn update_character(
    state: State<'_, AppState>,
    id: String,
    update: CharacterUpdate,
) -> IpcResult<()> {
    let name = update.display_name.trim();
    if name.is_empty() || name.chars().count() > 40 {
        return Err(ValidationError {
            field: "display_name".into(),
            message: "must be 1-40 characters".into(),
        }
        .into());
    }
    check_volume(update.volume)?;
    state.db.write(|c| {
        if let Err(e) = check_pack_id(c, &update.pack_id)? {
            return Ok(Err(e));
        }
        repo::update_character(
            c,
            &id,
            &update.pack_id,
            name,
            &update.persona_id,
            update.volume,
            &update.role_ids,
        )
        .map(Ok)
    })??;
    state.bus.publish(DomainEvent::CharacterUpdated { id });
    Ok(())
}

/// Plays the character's `alert` sound (or chime) at its effective volume.
/// False when nothing will be heard: no device, muted/zero volume, or no sound for the pack.
#[tauri::command]
#[specta::specta]
pub async fn play_test_sound(
    state: State<'_, AppState>,
    player: State<'_, crate::audio::AudioPlayer>,
    character_id: String,
) -> IpcResult<bool> {
    let (ch, settings) = state.db.read(|c| {
        let ch = repo::list_characters(c)?
            .into_iter()
            .find(|ch| ch.id == character_id)
            .ok_or_else(|| StorageError::NotFound(format!("character {character_id}")))?;
        Ok((ch, Settings::from_map(&repo::get_settings(c)?)))
    })?;
    let volume = deskpal_core::audio::effective_volume(
        settings.global_mute,
        settings.master_volume,
        ch.volume,
    );
    if volume <= 0.0 || !player.is_available() {
        return Ok(false);
    }
    let mut cache = std::collections::HashMap::new();
    let Some(sound) = crate::audio::resolve(&state.packs_dir, &ch.pack_id, &mut cache, "alert")
    else {
        return Ok(false);
    };
    player.play(crate::audio::PlayReq {
        sound,
        volume,
        priority: deskpal_core::scheduler::priority::OVERDUE,
        mode: settings.audio_mode,
    });
    Ok(true)
}

// ---- character packs ----------------------------------------------------------

pub const BUILTIN_PACK: &str = "pal_classic";

#[derive(Debug, Clone, Serialize, Type)]
pub struct PackInfo {
    pub id: String,
    pub name: String,
    pub builtin: bool,
    pub has_voice: bool,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ImportResult {
    pub pack: PackInfo,
    pub warnings: Vec<String>,
}

fn pack_info(p: repo::PackRow) -> PackInfo {
    PackInfo {
        id: p.id,
        name: p.name,
        builtin: false,
        has_voice: p.has_voice,
    }
}

/// `pack_id` must be the built-in pack or an installed one.
/// Outer error is storage, inner is the `validation` answer. Called inside the
/// mutating write closure so a concurrent `delete_pack` cannot race the check.
fn check_pack_id(
    c: &deskpal_storage::rusqlite::Connection,
    pack_id: &str,
) -> Result<IpcResult<()>, StorageError> {
    if pack_id == BUILTIN_PACK || repo::list_packs(c)?.iter().any(|p| p.id == pack_id) {
        return Ok(Ok(()));
    }
    Ok(Err(ValidationError {
        field: "pack_id".into(),
        message: "unknown character pack".into(),
    }
    .into()))
}

#[tauri::command]
#[specta::specta]
pub async fn list_packs(state: State<'_, AppState>) -> IpcResult<Vec<PackInfo>> {
    let builtin = PackInfo {
        id: BUILTIN_PACK.into(),
        name: "Pal Classic".into(),
        builtin: true,
        has_voice: false,
    };
    Ok(std::iter::once(builtin)
        .chain(state.db.read(repo::list_packs)?.into_iter().map(pack_info))
        .collect())
}

#[tauri::command]
#[specta::specta]
pub async fn import_pack(app: AppHandle, path: String) -> IpcResult<ImportResult> {
    let source = require_absolute(&path)?;
    let handle = app.clone();
    let report = tauri::async_runtime::spawn_blocking(move || {
        let state = handle.state::<AppState>();
        deskpal_storage::packs::import_pack(&state.db, &state.packs_dir, &source)
    })
    .await
    .map_err(|e| internal_msg(&format!("Pack import task failed: {e}")))??;
    app.state::<AppState>()
        .bus
        .publish(DomainEvent::PackChanged {
            id: report.pack.id.clone(),
        });
    let mut warnings = report.warnings;
    if report.pack.renderer == "live2d" {
        let core = crate::packs_protocol::live2d_core_path(&app.state::<AppState>().packs_dir);
        if !core.is_file() {
            warnings.push(format!(
                "Live2D needs the Cubism Core (proprietary, not bundled). Download the Cubism SDK for Web \
                 from live2d.com, accept its license, then copy {} to {}",
                crate::packs_protocol::LIVE2D_CORE_FILE,
                core.display()
            ));
        }
    }
    Ok(ImportResult {
        pack: pack_info(report.pack),
        warnings,
    })
}

/// Fails with `constraint` while any character uses the pack.
#[tauri::command]
#[specta::specta]
pub async fn delete_pack(app: AppHandle, id: String) -> IpcResult<()> {
    if id == BUILTIN_PACK {
        return Err(ValidationError {
            field: "id".into(),
            message: "the built-in pack cannot be deleted".into(),
        }
        .into());
    }
    let (handle, pid) = (app.clone(), id.clone());
    tauri::async_runtime::spawn_blocking(move || {
        let state = handle.state::<AppState>();
        deskpal_storage::packs::remove_pack(&state.db, &state.packs_dir, &pid)
    })
    .await
    .map_err(|e| internal_msg(&format!("Pack delete task failed: {e}")))??;
    app.state::<AppState>()
        .bus
        .publish(DomainEvent::PackChanged { id });
    Ok(())
}

/// Adds a character with default name, persona and no roles.
#[tauri::command]
#[specta::specta]
pub async fn create_character(
    state: State<'_, AppState>,
    pack_id: String,
) -> IpcResult<CharacterInstance> {
    let ch = state.db.write(|c| {
        if let Err(e) = check_pack_id(c, &pack_id)? {
            return Ok(Err(e));
        }
        repo::create_character(c, &pack_id, "Pal", "persona_cheerful", &[]).map(Ok)
    })??;
    state
        .bus
        .publish(DomainEvent::CharacterUpdated { id: ch.id.clone() });
    Ok(ch)
}

#[tauri::command]
#[specta::specta]
pub async fn get_hotkeys(app: AppHandle) -> IpcResult<crate::hotkeys::HotkeysView> {
    Ok(app.state::<crate::hotkeys::HotkeyState>().view())
}

/// Validates the whole set before touching the file, then re-registers and rebuilds the tray.
#[tauri::command]
#[specta::specta]
pub async fn set_hotkeys(
    app: AppHandle,
    bindings: std::collections::BTreeMap<String, String>,
) -> IpcResult<crate::hotkeys::HotkeysView> {
    let bindings = crate::hotkeys::validate_bindings(&bindings)?;
    let view = crate::hotkeys::save(&app, bindings).map_err(|e| internal_msg(&e))?;
    app.state::<AppState>()
        .bus
        .publish(DomainEvent::SettingChanged {
            key: "hotkeys".into(),
        });
    if let Err(e) = crate::tray::refresh_menu(&app) {
        tracing::warn!(error = %e, "failed to rebuild tray menu");
    }
    crate::hotkeys::announce_conflicts(&app, &view);
    Ok(view)
}

/// Coarse alpha grid over a character box, row-major, nonzero = opaque.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct HitMask {
    pub cols: u32,
    pub rows: u32,
    pub cells: Vec<u8>,
}

/// Overlay-relative rectangle in CSS (logical) pixels.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct HitRect {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub mask: Option<HitMask>,
}

/// True if (x, y) hits the rect and, when a valid mask exists, an opaque cell.
/// A missing or malformed mask means the full rect.
pub fn hit(r: &HitRect, x: f64, y: f64) -> bool {
    if !(x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h) {
        return false;
    }
    let Some(m) = &r.mask else { return true };
    let (cols, rows) = (m.cols as usize, m.rows as usize);
    if cols == 0 || rows == 0 || m.cells.len() != cols * rows {
        return true;
    }
    let cx = (((x - r.x) / r.w * cols as f64) as usize).min(cols - 1);
    let cy = (((y - r.y) / r.h * rows as f64) as usize).min(rows - 1);
    m.cells[cy * cols + cx] != 0
}

#[cfg(test)]
mod hit_tests {
    use super::*;

    fn rect(mask: Option<HitMask>) -> HitRect {
        HitRect {
            id: "a".into(),
            x: 10.0,
            y: 10.0,
            w: 200.0,
            h: 100.0,
            mask,
        }
    }
    fn mask(cols: u32, rows: u32, cells: Vec<u8>) -> Option<HitMask> {
        Some(HitMask { cols, rows, cells })
    }

    #[test]
    fn mask_null_means_full_rect() {
        assert!(hit(&rect(None), 50.0, 50.0));
    }

    #[test]
    fn hit_uses_fraction_of_box() {
        let r = rect(mask(2, 1, vec![0, 1]));
        assert!(!hit(&r, 50.0, 50.0));
        assert!(hit(&r, 150.0, 50.0));
    }

    #[test]
    fn edge_cell_clamped() {
        let r = rect(mask(2, 2, vec![0, 0, 0, 1]));
        assert!(hit(&r, r.x + r.w - 0.0001, r.y + r.h - 0.0001));
    }

    #[test]
    fn bad_mask_len_treated_as_full_rect() {
        assert!(hit(&rect(mask(2, 2, vec![0])), 50.0, 50.0));
        assert!(hit(&rect(mask(0, 0, vec![])), 50.0, 50.0));
    }

    #[test]
    fn outside_rect_false() {
        assert!(!hit(&rect(None), 5.0, 50.0));
        assert!(!hit(&rect(None), 210.0, 50.0));
    }
}

/// The overlay reports where characters are; elsewhere clicks pass through.
#[tauri::command]
#[specta::specta]
pub async fn set_hit_regions(state: State<'_, AppState>, rects: Vec<HitRect>) -> IpcResult<()> {
    *state.hit_regions.lock().unwrap_or_else(|e| e.into_inner()) = rects;
    Ok(())
}

#[derive(Debug, Clone, Copy, Serialize, Type)]
pub struct SnapPoint {
    pub x: f64,
    pub y: f64,
}

fn internal_msg(message: &str) -> IpcError {
    IpcError {
        code: "internal".into(),
        message: message.into(),
        field: None,
    }
}

/// Snaps a dropped character box (overlay logical px) onto a window top or the screen bottom.
#[tauri::command]
#[specta::specta]
pub async fn snap_position(app: AppHandle, rect: Rect) -> IpcResult<Option<SnapPoint>> {
    let win = app
        .get_webview_window(crate::windows::OVERLAY)
        .ok_or_else(|| internal_msg("overlay window missing"))?;
    let (Ok(origin), Ok(size), Ok(scale)) =
        (win.outer_position(), win.inner_size(), win.scale_factor())
    else {
        return Err(internal_msg("overlay geometry unavailable"));
    };
    #[cfg(windows)]
    let exclude = win.hwnd().map(|h| h.0 as isize).unwrap_or(0);
    #[cfg(not(windows))]
    let exclude = 0isize;
    // Same physical -> overlay logical convention as the hit-test thread.
    let windows: Vec<Rect> = crate::winlist::visible_windows(exclude)
        .into_iter()
        .map(|w| Rect {
            x: (w.x - origin.x as f64) / scale,
            y: (w.y - origin.y as f64) / scale,
            w: w.w / scale,
            h: w.h / scale,
        })
        .collect();
    let screen = Rect {
        x: 0.0,
        y: 0.0,
        w: size.width as f64 / scale,
        h: size.height as f64 / scale,
    };
    Ok(snap::snap(rect, &windows, screen).map(|(x, y)| SnapPoint { x, y }))
}

#[derive(Debug, Clone, Copy, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum WindowKind {
    Board,
    Settings,
    Onboarding,
}

#[tauri::command]
#[specta::specta]
pub async fn open_window(app: tauri::AppHandle, kind: WindowKind) -> IpcResult<()> {
    crate::windows::open(&app, kind).map_err(|e| IpcError {
        code: "internal".into(),
        message: e.to_string(),
        field: None,
    })
}

/// Something a character should do/say (event name: `character-event`).
#[derive(Debug, Clone, Serialize, Deserialize, Type, tauri_specta::Event)]
pub struct CharacterEvent {
    /// `None` = every character.
    pub character_id: Option<String>,
    /// One of the 7 overlay states (`talk`, `alert`, `sleep`, ...).
    pub state: String,
    pub text: String,
    pub priority: u8,
}

#[tauri::command]
#[specta::specta]
pub async fn export_tasks(
    state: State<'_, AppState>,
    path: String,
    format: ExportFormat,
    tag: Option<String>,
) -> IpcResult<u32> {
    let target = std::path::PathBuf::from(&path);
    if !target.is_absolute() {
        return Err(ValidationError {
            field: "path".into(),
            message: "Export path must be absolute".into(),
        }
        .into());
    }
    let mut tasks = state.db.read(repo::list_tasks)?;
    if let Some(tag) = &tag {
        tasks.retain(|t| t.tags.contains(tag));
    }
    let text = match format {
        ExportFormat::Csv => export::to_csv(&tasks),
        ExportFormat::Markdown => export::to_markdown(&tasks),
    };
    write_atomic(&target, &text).map_err(|e| IpcError {
        code: "internal".into(),
        message: format!("Could not write export: {e}"),
        field: None,
    })?;
    Ok(tasks.len() as u32)
}

/// Writes `<path>.tmp` then renames over `path`; removes the tmp file on any failure.
pub(crate) fn write_atomic(path: &std::path::Path, contents: &str) -> std::io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    let res = std::fs::write(&tmp, contents).and_then(|_| std::fs::rename(&tmp, path));
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

#[cfg(test)]
mod write_atomic_tests {
    use super::write_atomic;

    #[test]
    fn writes_content_and_leaves_no_tmp() {
        let dir = tempfile_dir("ok");
        let f = dir.join("out.csv");
        write_atomic(&f, "hi").unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "hi");
        assert!(!dir.join("out.csv.tmp").exists());
    }

    #[test]
    fn failed_rename_removes_tmp() {
        let dir = tempfile_dir("fail");
        let target = dir.join("out.csv");
        std::fs::create_dir(&target).unwrap();
        assert!(write_atomic(&target, "hi").is_err());
        assert!(!dir.join("out.csv.tmp").exists());
    }

    fn tempfile_dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("deskpal_wa_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct BackupInfo {
    pub created_at: String,
    pub db_sha256: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct BackupHistoryRow {
    pub kind: String,
    pub file_name: String,
    pub status: String,
    pub error: Option<String>,
    pub created_at: String,
}

fn require_absolute(path: &str) -> Result<std::path::PathBuf, ValidationError> {
    let p = std::path::PathBuf::from(path);
    if p.is_absolute() {
        Ok(p)
    } else {
        Err(ValidationError {
            field: "path".into(),
            message: "Path must be absolute".into(),
        })
    }
}

fn join_err(e: tauri::Error) -> IpcError {
    internal_msg(&format!("Backup task failed: {e}"))
}

#[tauri::command]
#[specta::specta]
pub async fn export_backup(app: AppHandle, path: String) -> IpcResult<BackupInfo> {
    let target = require_absolute(&path)?;
    let m = tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        deskpal_storage::backup::export(&state.db, &target, env!("CARGO_PKG_VERSION"))
    })
    .await
    .map_err(join_err)??;
    Ok(BackupInfo {
        created_at: m.created_at,
        db_sha256: m.db_sha256,
    })
}

#[tauri::command]
#[specta::specta]
pub async fn import_backup(app: AppHandle, path: String) -> IpcResult<BackupInfo> {
    let source = require_absolute(&path)?;
    let handle = app.clone();
    let m = tauri::async_runtime::spawn_blocking(move || {
        let state = handle.state::<AppState>();
        deskpal_storage::backup::import(&state.db, &source)
    })
    .await
    .map_err(join_err)??;
    // Data was replaced wholesale: make every window reload.
    let state = app.state::<AppState>();
    state
        .bus
        .publish(DomainEvent::SettingChanged { key: "*".into() });
    state
        .bus
        .publish(DomainEvent::CharacterUpdated { id: "*".into() });
    // The board only refreshes on task_* events.
    state
        .bus
        .publish(DomainEvent::TaskUpdated { id: "*".into() });
    Ok(BackupInfo {
        created_at: m.created_at,
        db_sha256: m.db_sha256,
    })
}

#[tauri::command]
#[specta::specta]
pub async fn list_backup_history(state: State<'_, AppState>) -> IpcResult<Vec<BackupHistoryRow>> {
    Ok(state
        .db
        .read(|c| repo::list_backup_history(c, 50))?
        .into_iter()
        .map(|r| BackupHistoryRow {
            kind: r.kind,
            file_name: r.file_name,
            status: r.status,
            error: r.error,
            created_at: r.created_at,
        })
        .collect())
}

#[cfg(test)]
mod volume_tests {
    use super::check_volume;

    #[test]
    fn character_update_rejects_volume_out_of_range() {
        for v in [1.5, -0.1, f64::NAN, f64::INFINITY] {
            let e = check_volume(v).unwrap_err();
            assert_eq!(
                (e.code.as_str(), e.field.as_deref()),
                ("validation", Some("volume"))
            );
        }
        assert!(check_volume(0.0).is_ok() && check_volume(1.0).is_ok());
    }
}
