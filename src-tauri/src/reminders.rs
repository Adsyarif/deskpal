//! 1 s tick: runs one `Scheduler` per character and emits `CharacterEvent`s to the overlay.

use std::collections::HashMap;
use std::time::Duration;

use chrono::{Local, Utc};
use deskpal_core::models::{Locale, Settings};
use deskpal_core::scheduler::{self, Context, RoleSet, Scheduler, IDLE_THRESHOLD_SECONDS};
use deskpal_storage::repo;
use tauri::{AppHandle, Manager};
use tauri_specta::Event;

use crate::ipc::CharacterEvent;
use crate::AppState;

pub async fn run(app: AppHandle) {
    let mut schedulers: HashMap<String, Scheduler> = HashMap::new();
    let mut seq = 0usize;
    let mut was_idle = false;
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    loop {
        tick.tick().await;
        let idle_seconds = crate::idle::idle_seconds();
        let idle = idle_seconds >= IDLE_THRESHOLD_SECONDS;
        if idle != was_idle {
            was_idle = idle;
            emit(
                &app,
                None,
                if idle { "sleep" } else { "idle" },
                String::new(),
                0,
            );
        }

        let state = app.state::<AppState>();
        let data = state.db.read(|c| {
            Ok((
                repo::list_characters(c)?,
                repo::list_tasks(c)?,
                repo::list_wellbeing_rules(c)?,
                repo::get_settings(c)?,
                repo::list_personas(c)?,
            ))
        });
        let (chars, tasks, rules, settings, personas) = match data {
            Ok(d) => d,
            Err(e) => {
                tracing::error!(error = %e, "reminder tick failed to read data");
                continue;
            }
        };
        let settings = Settings::from_map(&settings);
        let locale = match settings.locale {
            Locale::En => "en",
            Locale::Id => "id",
        };
        let now = Utc::now();
        let local = Local::now();
        schedulers.retain(|id, _| chars.iter().any(|c| &c.id == id));

        for ch in chars.iter().filter(|c| c.is_visible) {
            let ctx = Context {
                now,
                local_date: local.date_naive(),
                local_time: local.time(),
                idle_seconds,
                paused: settings.reminders_paused,
                roles: RoleSet::from_ids(&ch.role_ids),
                tasks: &tasks,
                rules: &rules,
            };
            let Some(r) = schedulers.entry(ch.id.clone()).or_default().tick(&ctx) else {
                continue;
            };
            let Some(text) = personas
                .iter()
                .find(|p| p.id == ch.persona_id)
                .and_then(|p| scheduler::render_line(&p.dialogue_templates, locale, &r, seq))
            else {
                tracing::warn!(line = %r.line, persona = %ch.persona_id, "no dialogue template");
                continue;
            };
            seq = seq.wrapping_add(1);
            let anim = if r.priority >= scheduler::priority::DUE_SOON {
                "alert"
            } else {
                "talk"
            };
            tracing::info!(character = %ch.display_name, line = %r.line, %text, "speak");
            emit(&app, Some(ch.id.clone()), anim, text, r.priority);
        }
    }
}

fn emit(app: &AppHandle, character_id: Option<String>, state: &str, text: String, priority: u8) {
    let ev = CharacterEvent {
        character_id,
        state: state.into(),
        text,
        priority,
    };
    if let Err(e) = ev.emit(app) {
        tracing::warn!(error = %e, "failed to emit character event");
    }
}
