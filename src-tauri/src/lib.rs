//! DeskPal app shell: wires storage, the event bus and IPC into Tauri.

mod ipc;

use deskpal_core::EventBus;
use deskpal_storage::Db;
use tauri::Manager;
use tauri_specta::{collect_commands, collect_events, Builder, Event};

pub struct AppState {
    pub db: Db,
    pub bus: EventBus,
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
        ])
        .events(collect_events![ipc::DomainEventMsg])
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
        .invoke_handler(builder.invoke_handler())
        .setup(move |app| {
            builder.mount_events(app);

            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let db_path = dir.join("deskpal.db");
            tracing::info!(path = %db_path.display(), "opening database");
            // A schema-mismatch error aborts startup without touching the file.
            let db = Db::open(&db_path)?;

            let bus = EventBus::default();
            let mut rx = bus.subscribe();
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                use deskpal_core::events::RecvError;
                loop {
                    match rx.recv().await {
                        Ok(ev) => {
                            if let Err(e) = ipc::DomainEventMsg(ev).emit(&handle) {
                                tracing::warn!(error = %e, "failed to emit domain event");
                            }
                        }
                        Err(RecvError::Lagged(n)) => tracing::warn!(n, "event forwarder lagged"),
                        Err(RecvError::Closed) => break,
                    }
                }
            });

            app.manage(AppState { db, bus });
            Ok(())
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
