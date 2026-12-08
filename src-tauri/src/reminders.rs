//! 1 s tick: runs one `Scheduler` per character and emits `CharacterEvent`s to the overlay.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use chrono::{Local, Utc};
use deskpal_core::audio::effective_volume;
use deskpal_core::events::DomainEvent;
use deskpal_core::models::{Locale, Settings};
use deskpal_core::rules::{self, RoleSpec};
use deskpal_core::scheduler::{self, Context, Scheduler, IDLE_THRESHOLD_SECONDS};
use deskpal_core::social::{SocialPal, SocialState};
use deskpal_storage::repo;
use tauri::{AppHandle, Manager};
use tauri_specta::Event;

use crate::audio::{self, AudioPlayer, PlayReq};
use crate::ipc::CharacterEvent;
use crate::AppState;

pub async fn run(app: AppHandle) {
    let mut schedulers: HashMap<String, Scheduler> = HashMap::new();
    let mut seq = 0usize;
    let mut was_idle = false;
    let mut social = social_state();
    // line_b of a social interaction, due 3 s after line_a, with partner `a`'s id.
    let mut pending: Option<(Instant, String, CharacterEvent)> = None;
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    let mut bus_rx = app.state::<AppState>().bus.subscribe();
    let mut sounds_cache = HashMap::new();
    loop {
        tick.tick().await;
        let idle_seconds = crate::idle::idle_seconds();
        let idle = idle_seconds >= IDLE_THRESHOLD_SECONDS;
        if idle != was_idle {
            was_idle = idle;
            if idle {
                pending = None;
            }
            emit(
                &app,
                None,
                if idle { "sleep" } else { "idle" },
                String::new(),
                0,
            );
        }

        let state = app.state::<AppState>();
        let player = app.state::<AudioPlayer>();
        // shortcut: bus drained once per tick, so mute stops sound within ~1 s; move to its own task if that feels slow
        loop {
            match bus_rx.try_recv() {
                Ok(DomainEvent::SettingChanged { key })
                    if matches!(
                        key.as_str(),
                        "global_mute" | "reminders_paused" | "snooze_until" | "*"
                    ) =>
                {
                    player.stop_all()
                }
                Ok(DomainEvent::PackChanged { id }) => {
                    sounds_cache.remove(&id);
                }
                Ok(_) => {}
                Err(tokio::sync::broadcast::error::TryRecvError::Lagged(_)) => {
                    sounds_cache.clear();
                    player.stop_all();
                }
                Err(_) => break,
            }
        }
        let data = state.db.read(|c| {
            Ok((
                repo::list_characters(c)?,
                repo::list_tasks(c)?,
                repo::list_wellbeing_rules(c)?,
                repo::get_settings(c)?,
                repo::list_personas(c)?,
                repo::list_roles(c)?,
            ))
        });
        let (chars, tasks, rules, settings, personas, roles) = match data {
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
        let snooze_until = settings
            .snooze_until
            .as_deref()
            .and_then(|v| chrono::DateTime::parse_from_rfc3339(v).ok())
            .map(|d| d.with_timezone(&Utc));
        let snoozed = snooze_until.is_some_and(|t| t > now);
        let social_ok = !idle && !settings.reminders_paused && !snoozed;
        if !social_ok {
            pending = None;
        }
        let local = Local::now();
        let specs: HashMap<&str, RoleSpec> = roles
            .iter()
            .filter_map(|r| match rules::parse_rules(&r.rules) {
                Ok(rr) => Some((r.id.as_str(), rules::merge(&rr))),
                Err(e) => {
                    tracing::warn!(role = %r.id, error = %e, "skipping invalid role rules");
                    None
                }
            })
            .collect();
        schedulers.retain(|id, _| chars.iter().any(|c| &c.id == id));

        for ch in chars.iter().filter(|c| c.is_visible) {
            let ctx = Context {
                now,
                local_date: local.date_naive(),
                local_time: local.time(),
                idle_seconds,
                paused: settings.reminders_paused,
                snooze_until,
                roles: merge_specs(&ch.role_ids, &specs),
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
            let has_text = !text.is_empty();
            emit(&app, Some(ch.id.clone()), anim, text, r.priority);
            let volume = effective_volume(settings.global_mute, settings.master_volume, ch.volume);
            if has_text && r.priority > 0 && volume > 0.0 {
                if let Some(sound) =
                    audio::resolve(&state.packs_dir, &ch.pack_id, &mut sounds_cache, anim)
                {
                    // volume and mode apply per sound; a sound already playing is not changed
                    player.play(PlayReq {
                        sound,
                        volume,
                        priority: r.priority,
                        mode: settings.audio_mode,
                    });
                }
            }
            social.preempt(&ch.id, now);
            if pending.as_ref().is_some_and(|(_, a, ev)| {
                *a == ch.id || ev.character_id.as_deref() == Some(ch.id.as_str())
            }) {
                pending = None;
            }
        }

        if social_ok
            && pending
                .as_ref()
                .is_some_and(|(at, _, _)| Instant::now() >= *at)
        {
            if let Some((_, _, ev)) = pending.take() {
                if let Err(e) = ev.emit(&app) {
                    tracing::warn!(error = %e, "failed to emit character event");
                }
            }
        }
        let pals: Vec<SocialPal> = {
            let rects = state.hit_regions.lock().unwrap_or_else(|e| e.into_inner());
            rects
                .iter()
                .filter_map(|r| {
                    let ch = chars.iter().find(|c| c.is_visible && c.id == r.id)?;
                    Some(SocialPal {
                        id: r.id.clone(),
                        monitor_id: ch.monitor_id.clone(),
                        x: r.x,
                        y: r.y,
                        w: r.w,
                        h: r.h,
                    })
                })
                .collect()
        };
        if let Some(it) = social.evaluate(&pals, social_ok, now, settings.locale) {
            tracing::info!(a = %it.a, b = %it.b, "social chat");
            emit(&app, Some(it.a.clone()), "talk", it.line_a, 0);
            pending = Some((
                Instant::now() + Duration::from_secs(3),
                it.a,
                CharacterEvent {
                    character_id: Some(it.b),
                    state: "talk".into(),
                    text: it.line_b,
                    priority: 0,
                },
            ));
        }
    }
}

// shortcut: debug-only env override for QA, drop once a settings knob exists
fn social_state() -> SocialState {
    #[cfg(debug_assertions)]
    if let Some(secs) = std::env::var("DESKPAL_SOCIAL_COOLDOWN_SECS")
        .ok()
        .and_then(|v| v.parse::<i64>().ok())
    {
        return SocialState::with_cooldown(chrono::Duration::seconds(secs));
    }
    SocialState::default()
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

fn merge_specs(ids: &[String], specs: &HashMap<&str, RoleSpec>) -> RoleSpec {
    ids.iter()
        .filter_map(|id| specs.get(id.as_str()))
        .fold(RoleSpec::default(), |a, b| RoleSpec {
            daily_at: match (a.daily_at, b.daily_at) {
                (Some(x), Some(y)) => Some(x.min(y)),
                (x, y) => x.or(y),
            },
            task_start: a.task_start || b.task_start,
            due_soon_minutes: a.due_soon_minutes.max(b.due_soon_minutes),
            overdue: a.overdue || b.overdue,
            wellbeing: a.wellbeing || b.wellbeing,
        })
}
