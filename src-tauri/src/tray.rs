//! System tray: boss key, mute, pause reminders, open windows, quit.

use deskpal_core::models::Settings;
use deskpal_core::DomainEvent;
use deskpal_storage::repo;
use serde_json::Value;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager};

use crate::hotkeys::HotkeyState;
use crate::ipc::WindowKind;
use crate::windows::{self, OVERLAY};
use crate::AppState;

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("DeskPal")
        .menu(&build_menu(app)?)
        .show_menu_on_left_click(true);
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.on_menu_event(move |app, ev| {
        let res = match ev.id().as_ref() {
            "toggle" => toggle_overlays(app),
            "mute" => flip_setting(app, "global_mute"),
            "pause" => flip_setting(app, "reminders_paused"),
            id @ ("snooze_30" | "snooze_60" | "snooze_120" | "snooze_off") => {
                let mins = id
                    .strip_prefix("snooze_")
                    .and_then(|m| m.parse::<i64>().ok());
                set_snooze(app, mins)
            }
            "board" => open_board(app),
            "settings" => windows::open(app, WindowKind::Settings),
            // "main" lives for the whole app, so its listener is already up.
            "hotkey_conflict" => windows::open(app, WindowKind::Settings)
                .and_then(|()| app.emit_to("main", "settings-tab", "hotkeys")),
            "quit" => {
                app.exit(0);
                Ok(())
            }
            _ => Ok(()),
        };
        if let Err(e) = res {
            tracing::error!(error = %e, "tray action failed");
        }
    })
    .build(app)?;
    Ok(())
}

/// Builds the menu from current state: stored settings, overlay visibility, hotkey conflicts.
fn build_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let settings = app
        .state::<AppState>()
        .db
        .read(repo::get_settings)
        .map(|m| Settings::from_map(&m))
        .unwrap_or_default();
    let visible = app
        .get_webview_window(OVERLAY)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(true);
    let toggle_text = if visible {
        "Hide characters"
    } else {
        "Show characters"
    };
    let snooze = Submenu::with_items(
        app,
        "Snooze reminders",
        true,
        &[
            &MenuItem::with_id(app, "snooze_30", "30 minutes", true, None::<&str>)?,
            &MenuItem::with_id(app, "snooze_60", "1 hour", true, None::<&str>)?,
            &MenuItem::with_id(app, "snooze_120", "2 hours", true, None::<&str>)?,
            &MenuItem::with_id(app, "snooze_off", "Resume now", true, None::<&str>)?,
        ],
    )?;
    let menu = Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "toggle", toggle_text, true, None::<&str>)?,
            &CheckMenuItem::with_id(
                app,
                "mute",
                "Mute",
                true,
                settings.global_mute,
                None::<&str>,
            )?,
            &CheckMenuItem::with_id(
                app,
                "pause",
                "Pause reminders",
                true,
                settings.reminders_paused,
                None::<&str>,
            )?,
            &snooze,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "board", "Open board", true, None::<&str>)?,
            &MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "quit", "Quit DeskPal", true, None::<&str>)?,
        ],
    )?;
    let conflict = app
        .try_state::<HotkeyState>()
        .is_some_and(|s| s.has_conflict());
    if conflict {
        menu.prepend(&MenuItem::with_id(
            app,
            "hotkey_conflict",
            "Hotkey conflict — open settings",
            true,
            None::<&str>,
        )?)?;
    }
    Ok(menu)
}

/// Rebuilds the tray menu so labels, check marks and the conflict item match current state.
pub fn refresh_menu(app: &AppHandle) -> tauri::Result<()> {
    match app.tray_by_id("main") {
        Some(tray) => tray.set_menu(Some(build_menu(app)?)),
        None => Ok(()),
    }
}

/// Boss key: hides/shows every character at once.
pub fn toggle_overlays(app: &AppHandle) -> tauri::Result<()> {
    let Some(win) = app.get_webview_window(OVERLAY) else {
        return Ok(());
    };
    if win.is_visible()? {
        win.hide()?;
    } else {
        win.show()?;
    }
    refresh_menu(app)
}

pub fn open_board(app: &AppHandle) -> tauri::Result<()> {
    windows::open(app, WindowKind::Board)
}

pub fn snooze_30(app: &AppHandle) -> tauri::Result<()> {
    set_snooze(app, Some(30))
}

/// Flips a boolean setting from its stored value (the UI may have changed it) and syncs the check mark.
fn flip_setting(app: &AppHandle, key: &str) -> tauri::Result<()> {
    let state = app.state::<AppState>();
    let res = state.db.write(|c| {
        let cur = repo::get_settings(c)?
            .get(key)
            .and_then(Value::as_bool)
            .unwrap_or(false);
        repo::set_setting(c, key, &Value::Bool(!cur))?;
        Ok(!cur)
    });
    match res {
        Ok(_) => {
            state
                .bus
                .publish(DomainEvent::SettingChanged { key: key.into() });
            refresh_menu(app)
        }
        Err(e) => {
            tracing::error!(error = %e, key, "failed to toggle setting");
            Ok(())
        }
    }
}

/// Snoozes reminders for `mins` minutes from now, or clears the snooze when `None`.
fn set_snooze(app: &AppHandle, mins: Option<i64>) -> tauri::Result<()> {
    let state = app.state::<AppState>();
    let value = mins.map_or(Value::Null, |m| {
        let until = chrono::Utc::now() + chrono::Duration::minutes(m);
        Value::String(until.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
    });
    match state
        .db
        .write(|c| repo::set_setting(c, "snooze_until", &value))
    {
        Ok(_) => state.bus.publish(DomainEvent::SettingChanged {
            key: "snooze_until".into(),
        }),
        Err(e) => tracing::error!(error = %e, "failed to set snooze"),
    }
    Ok(())
}
