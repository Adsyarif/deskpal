//! DeskPal app shell: wires storage, the event bus and IPC into Tauri.

mod audio;
mod hotkeys;
mod idle;
mod ipc;
mod packs_protocol;
mod reminders;
mod tray;
mod windows;
mod winlist;

use std::sync::Mutex;

use deskpal_core::models::Settings;
use deskpal_core::EventBus;
use deskpal_storage::{repo, Db};
use tauri::Manager;
use tauri_specta::{collect_commands, collect_events, Builder, Event};

pub struct AppState {
    pub db: Db,
    pub bus: EventBus,
    pub hit_regions: Mutex<Vec<ipc::HitRect>>,
    pub packs_dir: std::path::PathBuf,
}

fn specta_builder() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new()
        .commands(collect_commands![
            ipc::get_character_instances,
            ipc::update_character_position,
            ipc::list_tasks,
            ipc::create_task,
            ipc::update_task,
            ipc::complete_task,
            ipc::list_wellbeing_rules,
            ipc::update_wellbeing_rule,
            ipc::get_settings,
            ipc::set_settings,
            ipc::list_personas,
            ipc::list_roles,
            ipc::save_role,
            ipc::delete_role,
            ipc::get_persona,
            ipc::save_persona,
            ipc::delete_persona,
            ipc::update_character,
            ipc::play_test_sound,
            ipc::set_hit_regions,
            ipc::snap_position,
            ipc::open_window,
            ipc::export_tasks,
            ipc::export_backup,
            ipc::import_backup,
            ipc::list_backup_history,
            ipc::list_packs,
            ipc::import_pack,
            ipc::delete_pack,
            ipc::create_character,
            ipc::get_hotkeys,
            ipc::set_hotkeys,
        ])
        .events(collect_events![ipc::DomainEventMsg, ipc::CharacterEvent])
}

const BINDINGS_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../src/shared/bindings.ts");

pub fn export_bindings() {
    specta_builder()
        .export(specta_typescript::Typescript::default(), BINDINGS_PATH)
        .expect("failed to export TypeScript bindings");
}

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let builder = specta_builder();
    #[cfg(debug_assertions)]
    export_bindings();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(hotkeys::plugin())
        .invoke_handler(builder.invoke_handler())
        .register_uri_scheme_protocol("pack", packs_protocol::handle)
        .setup(move |app| {
            builder.mount_events(app);

            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let db_path = dir.join("deskpal.db");
            tracing::info!(path = %db_path.display(), "opening database");
            // A schema-mismatch error aborts startup without touching the file.
            let db = Db::open(&db_path)?;
            let packs_dir = dir.join("packs");
            std::fs::create_dir_all(&packs_dir)?;
            packs_protocol::clean_staging(&packs_dir);

            let bus = EventBus::default();
            let mut rx = bus.subscribe();
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                use deskpal_core::events::RecvError;
                loop {
                    match rx.recv().await {
                        Ok(ev) => {
                            if matches!(&ev, deskpal_core::DomainEvent::SettingChanged { key } if key == "locale" || key == "*") {
                                if let Err(e) = tray::refresh_menu(&handle) {
                                    tracing::warn!(error = %e, "failed to rebuild tray on locale change");
                                }
                            }
                            if let Err(e) = ipc::DomainEventMsg(ev).emit(&handle) {
                                tracing::warn!(error = %e, "failed to emit domain event");
                            }
                        }
                        Err(RecvError::Lagged(n)) => tracing::warn!(n, "event forwarder lagged"),
                        Err(RecvError::Closed) => break,
                    }
                }
            });

            // First run gets one default character with every built-in role.
            if db.read(repo::list_characters)?.is_empty() {
                let roles = ["role_admin", "role_deadline", "role_wellness"].map(String::from);
                db.write(|c| {
                    repo::create_character(c, "pal_classic", "Pal", "persona_cheerful", &roles)
                })?;
            }
            let settings = Settings::from_map(&db.read(repo::get_settings)?);

            app.manage(AppState {
                db,
                bus,
                hit_regions: Mutex::new(Vec::new()),
                packs_dir,
            });
            app.manage(audio::AudioPlayer::spawn(audio::open_rodio));
            let handle = app.handle();
            hotkeys::init(handle);
            tray::create(handle)?;
            windows::create_overlay(handle)?;
            if !settings.onboarding_done {
                windows::open(handle, ipc::WindowKind::Onboarding)?;
            }
            tauri::async_runtime::spawn(reminders::run(handle.clone()));
            Ok(())
        })
        .on_window_event(|win, ev| {
            // Settings hides to the tray; the app lives until "Quit".
            if let tauri::WindowEvent::CloseRequested { api, .. } = ev {
                if win.label() == "main" {
                    api.prevent_close();
                    let _ = win.hide();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running DeskPal");
}

#[cfg(test)]
mod tests {
    /// Regenerates `src/shared/bindings.ts`; fails if any IPC type cannot be exported.
    #[test]
    fn export_typescript_bindings() {
        super::export_bindings();
    }
}
