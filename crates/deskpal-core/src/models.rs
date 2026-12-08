//! Domain models shared by storage, IPC and the generated TypeScript bindings.
//! All timestamps are RFC 3339 UTC strings (`2026-01-31T08:00:00.000Z`).

use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct Persona {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Locale-keyed dialogue templates, e.g. `{"en": {"task_due_soon": ["..."]}}`.
    pub dialogue_templates: serde_json::Value,
    pub is_custom: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct Role {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Data-driven rules: `[{"trigger": ..., "condition": ..., "action": ...}]`.
    pub rules: serde_json::Value,
    pub is_custom: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct CharacterInstance {
    pub id: String,
    pub pack_id: String,
    pub display_name: String,
    pub persona_id: String,
    pub role_ids: Vec<String>,
    pub monitor_id: Option<String>,
    pub pos_x: f64,
    pub pos_y: f64,
    pub scale: f64,
    pub volume: f64,
    pub is_visible: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct PositionUpdate {
    pub id: String,
    pub pos_x: f64,
    pub pos_y: f64,
    pub monitor_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Open,
    Done,
}

impl TaskStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            TaskStatus::Open => "open",
            TaskStatus::Done => "done",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub body: String,
    pub color: String,
    pub tags: Vec<String>,
    pub start_at: Option<String>,
    pub deadline: Option<String>,
    pub status: TaskStatus,
    pub board_x: Option<f64>,
    pub board_y: Option<f64>,
    pub completed_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// Create/update payload for a sticky-note task (update replaces all editable fields).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct TaskInput {
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub start_at: Option<String>,
    #[serde(default)]
    pub deadline: Option<String>,
    #[serde(default)]
    pub board_x: Option<f64>,
    #[serde(default)]
    pub board_y: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum WellbeingKind {
    Drink,
    Eat,
    Rest,
    Move,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct WellbeingRule {
    pub id: String,
    pub kind: WellbeingKind,
    pub enabled: bool,
    pub interval_minutes: u32,
    pub pause_on_idle: bool,
    /// Local wall-clock window `HH:MM`, inclusive start, exclusive end.
    pub active_from: String,
    pub active_to: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum Locale {
    En,
    Id,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum AudioMode {
    #[default]
    Sequential,
    Overlap,
}

/// Typed view of the `settings` key-value table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct Settings {
    pub locale: Locale,
    pub global_mute: bool,
    pub master_volume: f64,
    pub audio_mode: AudioMode,
    pub reminders_paused: bool,
    pub onboarding_done: bool,
    /// RFC 3339 UTC; reminders stay quiet until then.
    pub snooze_until: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            locale: Locale::En,
            global_mute: false,
            master_volume: 0.8,
            audio_mode: AudioMode::Sequential,
            reminders_paused: false,
            onboarding_done: false,
            snooze_until: None,
        }
    }
}

impl Settings {
    /// Builds settings from stored rows; missing or malformed keys fall back to defaults.
    pub fn from_map(map: &std::collections::BTreeMap<String, serde_json::Value>) -> Self {
        // Merge key by key so one bad row cannot reset the others.
        let mut s = Self::default();
        for (k, v) in map {
            let mut probe = serde_json::to_value(&s).expect("settings serialize");
            if probe.get(k).is_none() {
                continue;
            }
            probe[k] = v.clone();
            if let Ok(ok) = serde_json::from_value(probe) {
                s = ok;
            }
        }
        if s.snooze_until
            .as_deref()
            .is_some_and(|v| chrono::DateTime::parse_from_rfc3339(v).is_err())
        {
            s.snooze_until = None;
        }
        s
    }
}

/// Partial update; `None` fields are left unchanged.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, Type)]
pub struct SettingsPatch {
    #[serde(default)]
    pub locale: Option<Locale>,
    #[serde(default)]
    pub global_mute: Option<bool>,
    #[serde(default)]
    pub master_volume: Option<f64>,
    #[serde(default)]
    pub audio_mode: Option<AudioMode>,
    #[serde(default)]
    pub reminders_paused: Option<bool>,
    #[serde(default)]
    pub onboarding_done: Option<bool>,
    #[serde(default)]
    pub snooze_until: Option<String>,
    /// true stores `snooze_until = null`; never persisted itself.
    #[serde(default)]
    pub clear_snooze: Option<bool>,
}

impl SettingsPatch {
    /// Key/value rows to persist for the fields that are set.
    pub fn entries(&self) -> Vec<(String, serde_json::Value)> {
        let obj = serde_json::to_value(self).expect("patch serialize");
        let mut out: Vec<_> = obj
            .as_object()
            .map(|m| {
                m.iter()
                    .filter(|(k, v)| !v.is_null() && k.as_str() != "clear_snooze")
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect()
            })
            .unwrap_or_default();
        if self.clear_snooze == Some(true) {
            out.push(("snooze_until".into(), serde_json::Value::Null));
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct WellbeingRuleUpdate {
    pub enabled: bool,
    pub interval_minutes: u32,
    pub pause_on_idle: bool,
    pub active_from: String,
    pub active_to: String,
}
