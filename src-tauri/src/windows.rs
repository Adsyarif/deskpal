//! Window management: the click-through overlay plus on-demand board/onboarding windows.

use std::time::Duration;

use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};

use crate::ipc::WindowKind;
use crate::AppState;

pub const OVERLAY: &str = "overlay";

/// Transparent, always-on-top window covering the primary monitor's work area.
// shortcut: primary monitor only; one overlay per monitor when multi-monitor lands.
pub fn create_overlay(app: &AppHandle) -> tauri::Result<()> {
    let win = WebviewWindowBuilder::new(
        app,
        OVERLAY,
        WebviewUrl::App("src/overlay/index.html".into()),
    )
    .title("DeskPal Overlay")
    .transparent(true)
    .decorations(false)
    .shadow(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .focused(false)
    .visible(false)
    .build()?;
    if let Some(m) = app.primary_monitor()? {
        let area = m.work_area();
        win.set_position(PhysicalPosition::new(area.position.x, area.position.y))?;
        win.set_size(PhysicalSize::new(area.size.width, area.size.height))?;
    }
    win.set_ignore_cursor_events(true)?;
    win.show()?;
    spawn_hit_test(app.clone());
    Ok(())
}

pub fn open(app: &AppHandle, kind: WindowKind) -> tauri::Result<()> {
    open_with_query(app, kind, "")
}

/// `query` (e.g. `"?tab=hotkeys"`) is appended to the page URL when the window is created.
pub fn open_with_query(app: &AppHandle, kind: WindowKind, query: &str) -> tauri::Result<()> {
    let (label, url, title, w, h) = match kind {
        // "main" is the settings window: created on demand, destroyed on close (saves a WebView2 renderer).
        WindowKind::Settings => (
            "main",
            "src/settings/index.html",
            "DeskPal Settings",
            760.0,
            600.0,
        ),
        WindowKind::Board => (
            "board",
            "src/board/index.html",
            "DeskPal Board",
            900.0,
            640.0,
        ),
        WindowKind::Onboarding => (
            "onboarding",
            "src/onboarding/index.html",
            "Welcome to DeskPal",
            560.0,
            520.0,
        ),
    };
    if let Some(w) = app.get_webview_window(label) {
        w.show()?;
        w.unminimize()?;
        return w.set_focus();
    }
    WebviewWindowBuilder::new(app, label, WebviewUrl::App(format!("{url}{query}").into()))
        .title(title)
        .inner_size(w, h)
        .build()?;
    Ok(())
}

/// ~30 Hz cursor poll: the overlay accepts clicks only while the cursor is over a character.
fn spawn_hit_test(app: AppHandle) {
    std::thread::spawn(move || {
        let mut ignoring = true;
        loop {
            std::thread::sleep(Duration::from_millis(33));
            let Some(win) = app.get_webview_window(OVERLAY) else {
                break;
            };
            let (Ok(cursor), Ok(origin), Ok(scale)) = (
                app.cursor_position(),
                win.outer_position(),
                win.scale_factor(),
            ) else {
                continue;
            };
            let x = (cursor.x - origin.x as f64) / scale;
            let y = (cursor.y - origin.y as f64) / scale;
            let state = app.state::<AppState>();
            let over = state
                .hit_regions
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .any(|r| crate::ipc::hit(r, x, y));
            if over == ignoring {
                ignoring = !over;
                if let Err(e) = win.set_ignore_cursor_events(ignoring) {
                    tracing::warn!(error = %e, "set_ignore_cursor_events failed");
                }
            }
        }
    });
}
