//! Proximity chat between characters: pure evaluator, no Tauri. The shell feeds it box
//! positions and reminder events; it decides when a short interaction starts.

use crate::models::Locale;
use chrono::{DateTime, Duration, Utc};
use std::collections::HashMap;

pub const MIN_GAP_PX: f64 = 60.0;
pub const MAX_GAP_PX: f64 = 600.0;
pub const MAX_DURATION_MS: u32 = 6000;

pub fn cooldown() -> Duration {
    Duration::minutes(15)
}
pub fn reminder_quiet() -> Duration {
    Duration::seconds(60)
}

const LINES_ID: [(&str, &str); 3] = [
    ("Halo! Lagi sibuk ya?", "Lumayan, semangat terus ya!"),
    (
        "Sudah minum air belum?",
        "Baru saja, makasih sudah ingetin!",
    ),
    ("Yuk istirahat sebentar.", "Boleh, regangkan badan dulu."),
];

const LINES_EN: [(&str, &str); 3] = [
    ("Hi! Busy right now?", "Kind of, keep it up!"),
    (
        "Have you had some water yet?",
        "Just did, thanks for the reminder!",
    ),
    ("Let's take a short break.", "Sure, stretch first."),
];

pub fn lines(locale: Locale) -> &'static [(&'static str, &'static str)] {
    match locale {
        Locale::En => &LINES_EN,
        Locale::Id => &LINES_ID,
    }
}

#[derive(Debug, Clone)]
pub struct SocialPal {
    pub id: String,
    pub monitor_id: Option<String>,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Interaction {
    pub a: String,
    pub b: String,
    pub line_a: String,
    pub line_b: String,
    pub started: DateTime<Utc>,
    pub duration_ms: u32,
}

#[derive(Debug)]
pub struct SocialState {
    current: Option<Interaction>,
    pair_started: HashMap<(String, String), DateTime<Utc>>,
    last_reminder: HashMap<String, DateTime<Utc>>,
    cooldown: Duration,
}

impl Default for SocialState {
    fn default() -> Self {
        Self::with_cooldown(cooldown())
    }
}

fn gap(p: &SocialPal, q: &SocialPal) -> f64 {
    let dx = (p.x - (q.x + q.w)).max(q.x - (p.x + p.w)).max(0.0);
    let dy = (p.y - (q.y + q.h)).max(q.y - (p.y + p.h)).max(0.0);
    dx.hypot(dy)
}

impl SocialState {
    pub fn with_cooldown(cooldown: Duration) -> Self {
        Self {
            current: None,
            pair_started: HashMap::new(),
            last_reminder: HashMap::new(),
            cooldown,
        }
    }

    pub fn note_reminder(&mut self, id: &str, now: DateTime<Utc>) {
        self.last_reminder.insert(id.to_string(), now);
    }

    pub fn active(&self, now: DateTime<Utc>) -> Option<&Interaction> {
        self.current
            .as_ref()
            .filter(|i| now < i.started + Duration::milliseconds(i.duration_ms.into()))
    }

    pub fn preempt(&mut self, id: &str, now: DateTime<Utc>) -> bool {
        self.note_reminder(id, now);
        let hit = self.active(now).is_some_and(|i| i.a == id || i.b == id);
        if hit {
            self.current = None;
        }
        hit
    }

    fn quiet(&self, id: &str, now: DateTime<Utc>) -> bool {
        self.last_reminder
            .get(id)
            .is_none_or(|t| now - *t >= reminder_quiet())
    }

    pub fn evaluate(
        &mut self,
        pals: &[SocialPal],
        user_active: bool,
        now: DateTime<Utc>,
        locale: Locale,
    ) -> Option<Interaction> {
        if !user_active || self.active(now).is_some() {
            return None;
        }
        for (i, p) in pals.iter().enumerate() {
            for q in &pals[i + 1..] {
                let g = gap(p, q);
                let key = if p.id <= q.id {
                    (p.id.clone(), q.id.clone())
                } else {
                    (q.id.clone(), p.id.clone())
                };
                if p.monitor_id != q.monitor_id
                    || !(MIN_GAP_PX..=MAX_GAP_PX).contains(&g)
                    || !self.quiet(&p.id, now)
                    || !self.quiet(&q.id, now)
                    || self
                        .pair_started
                        .get(&key)
                        .is_some_and(|s| now - *s < self.cooldown)
                {
                    continue;
                }
                let lines = lines(locale);
                let (la, lb) = lines[(now.timestamp() as usize) % lines.len()];
                let it = Interaction {
                    a: p.id.clone(),
                    b: q.id.clone(),
                    line_a: la.into(),
                    line_b: lb.into(),
                    started: now,
                    duration_ms: MAX_DURATION_MS,
                };
                self.pair_started.insert(key, now);
                self.current = Some(it.clone());
                return Some(it);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t0() -> DateTime<Utc> {
        "2026-01-01T10:00:00Z".parse().unwrap()
    }
    fn pal(id: &str, x: f64, mon: &str) -> SocialPal {
        SocialPal {
            id: id.into(),
            monitor_id: Some(mon.into()),
            x,
            y: 0.0,
            w: 100.0,
            h: 100.0,
        }
    }
    fn pair(gap: f64) -> Vec<SocialPal> {
        vec![pal("a", 0.0, "m"), pal("b", 100.0 + gap, "m")]
    }
    fn s(n: i64) -> Duration {
        Duration::seconds(n)
    }

    #[test]
    fn starts_when_in_range() {
        let i = SocialState::default()
            .evaluate(&pair(100.0), true, t0(), Locale::Id)
            .unwrap();
        assert_eq!(i.duration_ms, 6000);
    }

    #[test]
    fn no_interaction_when_overlapping_or_other_monitor() {
        assert!(SocialState::default()
            .evaluate(&pair(0.0), true, t0(), Locale::Id)
            .is_none());
        let mut p = pair(100.0);
        p[1].monitor_id = Some("other".into());
        assert!(SocialState::default()
            .evaluate(&p, true, t0(), Locale::Id)
            .is_none());
    }

    #[test]
    fn no_interaction_when_too_far_or_user_idle() {
        assert!(SocialState::default()
            .evaluate(&pair(601.0), true, t0(), Locale::Id)
            .is_none());
        assert!(SocialState::default()
            .evaluate(&pair(100.0), false, t0(), Locale::Id)
            .is_none());
    }

    #[test]
    fn no_second_interaction_while_active() {
        let mut st = SocialState::default();
        let mut p = pair(100.0);
        p.push(pal("c", 400.0, "m"));
        assert!(st.evaluate(&p, true, t0(), Locale::Id).is_some());
        assert!(st.evaluate(&p, true, t0() + s(1), Locale::Id).is_none());
    }

    #[test]
    fn tc_v2_int_02_cooldown_15min() {
        let mut st = SocialState::default();
        let p = pair(100.0);
        assert!(st.evaluate(&p, true, t0(), Locale::Id).is_some());
        assert!(st.evaluate(&p, true, t0() + s(7), Locale::Id).is_none());
        assert!(st
            .evaluate(&p, true, t0() + s(14 * 60 + 59), Locale::Id)
            .is_none());
        assert!(st
            .evaluate(&p, true, t0() + s(15 * 60), Locale::Id)
            .is_some());
    }

    #[test]
    fn with_cooldown_overrides_pair_cooldown() {
        let mut st = SocialState::with_cooldown(s(10));
        let p = pair(100.0);
        assert!(st.evaluate(&p, true, t0(), Locale::Id).is_some());
        assert!(st.evaluate(&p, true, t0() + s(9), Locale::Id).is_none());
        assert!(st.evaluate(&p, true, t0() + s(10), Locale::Id).is_some());
    }

    #[test]
    fn tc_v2_int_05_preempted_by_work_event() {
        let mut st = SocialState::default();
        let p = pair(100.0);
        st.evaluate(&p, true, t0(), Locale::Id).unwrap();
        assert!(st.preempt("a", t0() + s(2)));
        assert!(st.active(t0() + s(2)).is_none());
        assert!(st.evaluate(&p, true, t0() + s(30), Locale::Id).is_none());
        assert!(st
            .evaluate(&p, true, t0() + s(15 * 60 + 1), Locale::Id)
            .is_some());
    }

    #[test]
    fn recent_reminder_blocks() {
        let mut st = SocialState::default();
        st.note_reminder("a", t0());
        assert!(st
            .evaluate(&pair(100.0), true, t0() + s(59), Locale::Id)
            .is_none());
        assert!(st
            .evaluate(&pair(100.0), true, t0() + s(60), Locale::Id)
            .is_some());
    }

    #[test]
    fn social_lines_per_locale() {
        let en = SocialState::default()
            .evaluate(&pair(100.0), true, t0(), Locale::En)
            .unwrap();
        let id = SocialState::default()
            .evaluate(&pair(100.0), true, t0(), Locale::Id)
            .unwrap();
        assert!(lines(Locale::En).iter().any(|l| l.0 == en.line_a));
        assert!(lines(Locale::Id).iter().any(|l| l.0 == id.line_a));
        assert_ne!(en.line_a, id.line_a);
        assert_eq!(lines(Locale::En).len(), lines(Locale::Id).len());
    }
}
