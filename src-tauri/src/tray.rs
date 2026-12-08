//! System tray: boss key, mute, pause reminders, open windows, quit.

use deskpal_core::models::Settings;
use deskpal_core::DomainEvent;
use deskpal_storage::repo;
use serde_json::Value;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager};

use crate::ipc::WindowKind;
use crate::windows::{self, OVERLAY};
use crate::AppState;

pub fn create(app: &AppHandle, settings: &Settings) -> tauri::Result<()> {
    let toggle = MenuItem::with_id(app, "toggle", "Hide characters", true, None::<&str>)?;
    let mute = CheckMenuItem::with_id(
        app,
        "mute",
        "Mute",
        true,
        settings.global_mute,
        None::<&str>,
    )?;
    let pause = CheckMenuItem::with_id(
        app,
        "pause",
        "Pause reminders",
        true,
        settings.reminders_paused,
        None::<&str>,
    )?;
    let menu = Menu::with_items(
        app,
        &[
            &toggle,
            &mute,
            &pause,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "board", "Open board", true, None::<&str>)?,
            &MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "quit", "Quit DeskPal", true, None::<&str>)?,
        ],
    )?;

    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("DeskPal")
        .menu(&menu)
        .show_menu_on_left_click(true);
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.on_menu_event(move |app, ev| {
        let res = match ev.id().as_ref() {
            "toggle" => toggle_overlay(app, &toggle),
            "mute" => flip_setting(app, "global_mute", &mute),
            "pause" => flip_setting(app, "reminders_paused", &pause),
            "board" => windows::open(app, WindowKind::Board),
            "settings" => windows::open(app, WindowKind::Settings),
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

/// Boss key: hides/shows every character at once.
fn toggle_overlay(app: &AppHandle, item: &MenuItem<tauri::Wry>) -> tauri::Result<()> {
    let Some(win) = app.get_webview_window(OVERLAY) else {
        return Ok(());
    };
    if win.is_visible()? {
        win.hide()?;
        item.set_text("Show characters")
    } else {
        win.show()?;
        item.set_text("Hide characters")
    }
}

/// Flips a boolean setting from its stored value (the UI may have changed it) and syncs the check mark.
fn flip_setting(app: &AppHandle, key: &str, item: &CheckMenuItem<tauri::Wry>) -> tauri::Result<()> {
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
        Ok(v) => {
            state
                .bus
                .publish(DomainEvent::SettingChanged { key: key.into() });
            item.set_checked(v)
        }
        Err(e) => {
            tracing::error!(error = %e, key, "failed to toggle setting");
            Ok(())
        }
    }
}
