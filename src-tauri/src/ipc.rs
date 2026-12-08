//! IPC surface: snake_case Tauri commands with validation at the boundary,
//! plus the `DomainEventMsg` event forwarded from the internal bus.

use deskpal_core::models::{
    CharacterInstance, PositionUpdate, Settings, SettingsPatch, Task, TaskInput, WellbeingRule,
    WellbeingRuleUpdate,
};
use deskpal_core::{validation, DomainEvent, ValidationError};
use deskpal_storage::{repo, StorageError};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::State;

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
