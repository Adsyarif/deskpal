//! Global hotkeys: `Registrar` over tauri-plugin-global-shortcut, the
//! `hotkeys_v2.json` file, action dispatch and conflict announcements.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::Mutex;
use std::time::Duration;

use deskpal_core::hotkeys::{
    load_config, register_all, Accelerator, HotkeyConfig, HotkeyStatus, Registrar, ACTIONS,
};
use deskpal_core::ValidationError;
use serde::Serialize;
use specta::Type;
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use tauri_specta::Event;

use crate::ipc::CharacterEvent;
use crate::AppState;
use deskpal_core::i18n;
use deskpal_core::models::{Locale, Settings};
use deskpal_storage::repo;

const FILE: &str = "hotkeys_v2.json";

#[derive(Debug, Clone, Serialize, Type)]
pub struct HotkeysView {
    pub bindings: BTreeMap<String, String>,
    pub status: BTreeMap<String, HotkeyStatus>,
}

#[derive(Default)]
struct Inner {
    view: Option<HotkeysView>,
    /// `Shortcut::id()` -> action, read by the plugin handler.
    actions: BTreeMap<u32, String>,
}

#[derive(Default)]
pub struct HotkeyState {
    inner: Mutex<Inner>,
    /// Serializes whole re-registrations; never held by the key handler.
    apply_lock: Mutex<()>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl HotkeyState {
    pub fn view(&self) -> HotkeysView {
        lock(&self.inner)
            .view
            .clone()
            .unwrap_or_else(|| HotkeysView {
                bindings: HotkeyConfig::default().bindings,
                status: BTreeMap::new(),
            })
    }

    pub fn has_conflict(&self) -> bool {
        lock(&self.inner).view.as_ref().is_some_and(|v| {
            v.status
                .values()
                .any(|s| matches!(s, HotkeyStatus::Conflict { .. }))
        })
    }
}

/// Our `Accelerator` string is the plugin's shortcut syntax (round-trip tested below).
pub fn to_shortcut(a: &Accelerator) -> Result<Shortcut, String> {
    Shortcut::from_str(&a.to_string()).map_err(|e| e.to_string())
}

struct GlobalShortcutRegistrar<'a>(&'a AppHandle);

impl Registrar for GlobalShortcutRegistrar<'_> {
    fn register(&mut self, accel: &Accelerator) -> Result<(), String> {
        self.0
            .global_shortcut()
            .register(to_shortcut(accel)?)
            .map_err(|e| e.to_string())
    }

    fn unregister_all(&mut self) {
        if let Err(e) = self.0.global_shortcut().unregister_all() {
            tracing::warn!(error = %e, "failed to unregister hotkeys");
        }
    }
}

pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event| {
            if event.state != ShortcutState::Pressed {
                return;
            }
            let action = lock(&app.state::<HotkeyState>().inner)
                .actions
                .get(&shortcut.id())
                .cloned();
            let res = match action.as_deref() {
                Some("toggle_overlays") => crate::tray::toggle_overlays(app),
                Some("open_board") => crate::tray::open_board(app),
                Some("snooze_30") => crate::tray::snooze_30(app),
                _ => Ok(()),
            };
            if let Err(e) = res {
                tracing::error!(error = %e, ?action, "hotkey action failed");
            }
        })
        .build()
}

fn config_path(app: &AppHandle) -> tauri::Result<PathBuf> {
    Ok(app.path().app_config_dir()?.join(FILE))
}

/// Registers `cfg` and stores the result; the lock is not held while the plugin
/// hops to the main thread, so a concurrent key press cannot deadlock.
fn apply(app: &AppHandle, cfg: &HotkeyConfig) -> HotkeysView {
    let state = app.state::<HotkeyState>();
    let _guard = lock(&state.apply_lock);
    apply_locked(app, cfg)
}

/// `apply` body; the caller must hold `apply_lock`.
fn apply_locked(app: &AppHandle, cfg: &HotkeyConfig) -> HotkeysView {
    let state = app.state::<HotkeyState>();
    let status = register_all(cfg, &mut GlobalShortcutRegistrar(app));
    let actions = status
        .iter()
        .filter(|(_, s)| matches!(s, HotkeyStatus::Registered))
        .filter_map(|(action, _)| {
            let a = Accelerator::parse(cfg.bindings.get(action)?).ok()?;
            Some((to_shortcut(&a).ok()?.id(), action.clone()))
        })
        .collect();
    let view = HotkeysView {
        bindings: cfg.bindings.clone(),
        status,
    };
    *lock(&state.inner) = Inner {
        view: Some(view.clone()),
        actions,
    };
    view
}

/// Setup: manage state, load the file, register, and announce conflicts once the overlay is up.
pub fn init(app: &AppHandle) {
    app.manage(HotkeyState::default());
    let text = config_path(app)
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok());
    let view = apply(app, &load_config(text.as_deref()));
    let handle = app.clone();
    // A fixed delay is simpler than an overlay-ready handshake; the overlay loads in well under 3 s.
    // shortcut: fixed 3s delay before conflict bubble, replace with overlay-ready signal if bubbles get missed
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(3)).await;
        announce_conflicts(&handle, &view);
    });
}

fn conflict_text(locale: Locale, accel: &str, fallback: Option<&str>) -> String {
    let head = i18n::fill(i18n::text(locale, "hotkey.conflict"), &[("accel", accel)]);
    match fallback {
        Some(f) => {
            let tail = i18n::fill(
                i18n::text(locale, "hotkey.conflict_fallback"),
                &[("fallback", f)],
            );
            format!("{head} {tail}")
        }
        None => head,
    }
}

pub fn announce_conflicts(app: &AppHandle, view: &HotkeysView) {
    let locale = app
        .state::<AppState>()
        .db
        .read(repo::get_settings)
        .map(|m| Settings::from_map(&m).locale)
        .unwrap_or(Locale::En);
    for (action, s) in &view.status {
        if let HotkeyStatus::Conflict { suggested_fallback } = s {
            let accel = view.bindings.get(action).map_or("", String::as_str);
            let ev = CharacterEvent {
                character_id: None,
                state: "alert".into(),
                text: conflict_text(locale, accel, suggested_fallback.as_deref()),
                priority: 1,
            };
            if let Err(e) = ev.emit(app) {
                tracing::warn!(error = %e, "failed to emit hotkey conflict");
            }
        }
    }
}

/// Validates the whole set (missing actions keep their defaults) and canonicalizes each value.
/// Errors name the offending action; for duplicates, the later one in `ACTIONS` order.
pub fn validate_bindings(
    input: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>, ValidationError> {
    if let Some(k) = input.keys().find(|k| !ACTIONS.contains(&k.as_str())) {
        return Err(ValidationError {
            field: k.clone(),
            message: "unknown action".into(),
        });
    }
    let mut merged = HotkeyConfig::default().bindings;
    merged.extend(input.clone());
    let mut seen: Vec<Accelerator> = Vec::new();
    let mut out = BTreeMap::new();
    for action in ACTIONS {
        let a = Accelerator::parse(&merged[action]).map_err(|e| ValidationError {
            field: action.into(),
            message: e.message,
        })?;
        if seen.contains(&a) {
            return Err(ValidationError {
                field: action.into(),
                message: format!("{a} is already used by another action"),
            });
        }
        out.insert(action.to_owned(), a.to_string());
        seen.push(a);
    }
    Ok(out)
}

/// Writes the file, re-registers, and returns the new view. Input must be validated.
pub fn save(app: &AppHandle, bindings: BTreeMap<String, String>) -> Result<HotkeysView, String> {
    let cfg = HotkeyConfig {
        bindings,
        ..HotkeyConfig::default()
    };
    let path = config_path(app).map_err(|e| e.to_string())?;
    // Hold the lock across write and registration so concurrent saves cannot interleave.
    let state = app.state::<HotkeyState>();
    let _guard = lock(&state.apply_lock);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
    crate::ipc::write_atomic(&path, &text).map_err(|e| e.to_string())?;
    Ok(apply_locked(app, &cfg))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accelerators_round_trip_to_plugin_shortcuts() {
        let extra = ["Super+F5", "Ctrl+1", "Ctrl+Alt+Shift+F24", "Alt+Z"];
        let defaults = HotkeyConfig::default().bindings;
        for s in defaults.values().map(String::as_str).chain(extra) {
            let a = Accelerator::parse(s).unwrap();
            assert!(to_shortcut(&a).is_ok(), "{a} rejected by plugin parser");
        }
    }

    fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn validate_canonicalizes_and_fills_defaults() {
        let out = validate_bindings(&map(&[("open_board", "ctrl+shift+b")])).unwrap();
        assert_eq!(out["open_board"], "Ctrl+Shift+B");
        assert_eq!(out["toggle_overlays"], "Ctrl+Alt+D");
        assert_eq!(out.len(), 3);
    }

    #[test]
    fn validate_reports_action_field() {
        let e = validate_bindings(&map(&[("snooze_30", "Shift+X")])).unwrap_err();
        assert_eq!(e.field, "snooze_30");
        let e = validate_bindings(&map(&[("nope", "Ctrl+X")])).unwrap_err();
        assert_eq!(e.field, "nope");
    }

    #[test]
    fn validate_rejects_duplicates_on_second_action() {
        // e.g. an accepted fallback that collides with another action
        let e = validate_bindings(&map(&[
            ("toggle_overlays", "Ctrl+Alt+Shift+S"),
            ("snooze_30", "ctrl+alt+shift+s"),
        ]))
        .unwrap_err();
        assert_eq!(e.field, "snooze_30");
    }

    #[test]
    fn conflict_text_omits_missing_fallback() {
        assert_eq!(
            conflict_text(Locale::Id, "Ctrl+Alt+D", Some("Ctrl+Alt+Shift+D")),
            "Shortcut Ctrl+Alt+D dipakai aplikasi lain. Coba Ctrl+Alt+Shift+D di Settings → Hotkeys."
        );
        assert_eq!(
            conflict_text(Locale::Id, "Ctrl+Alt+Shift+D", None),
            "Shortcut Ctrl+Alt+Shift+D dipakai aplikasi lain."
        );
        assert_eq!(
            conflict_text(Locale::En, "Ctrl+Alt+D", Some("Ctrl+Alt+Shift+D")),
            "Shortcut Ctrl+Alt+D is used by another app. Try Ctrl+Alt+Shift+D in Settings → Hotkeys."
        );
    }
}
