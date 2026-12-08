//! Pure reminder scheduler: decides what one character says at a given instant.
//! No clock, no IO â€” the caller passes `now`, local wall-clock time and idle seconds.

use std::collections::HashMap;

use chrono::{DateTime, Duration, NaiveDate, NaiveTime, Utc};
use serde::Serialize;
use specta::Type;

use crate::models::{Task, TaskStatus, WellbeingKind, WellbeingRule};
use crate::rules::RoleSpec;

pub const DUE_SOON_MINUTES: i64 = 15;
pub const DAILY_WINDOW_HOURS: i64 = 3;
pub const TASK_START_GRACE_MINUTES: i64 = 10;
pub const OVERDUE_REPEAT_MINUTES: i64 = 60;
/// Anti-spam: minimum gap between two lines from the same character.
pub const MIN_GAP_SECONDS: i64 = 60;
pub const IDLE_THRESHOLD_SECONDS: u64 = 300;

/// Priority order: overdue > due_soon > task_start > wellbeing > admin.
pub mod priority {
    pub const OVERDUE: u8 = 5;
    pub const DUE_SOON: u8 = 4;
    pub const TASK_START: u8 = 3;
    pub const WELLBEING: u8 = 2;
    pub const ADMIN: u8 = 1;
}

#[derive(Debug, Clone, PartialEq, Serialize, Type)]
pub struct Reminder {
    /// Dialogue template key, e.g. `task_due_soon`, `drink`.
    pub line: String,
    pub task_title: Option<String>,
    pub minutes_left: Option<i64>,
    pub priority: u8,
}

pub struct Context<'a> {
    pub now: DateTime<Utc>,
    pub local_date: NaiveDate,
    pub local_time: NaiveTime,
    pub idle_seconds: u64,
    pub paused: bool,
    pub snooze_until: Option<DateTime<Utc>>,
    pub roles: RoleSpec,
    pub tasks: &'a [Task],
    pub rules: &'a [WellbeingRule],
}

#[derive(Default)]
pub struct Scheduler {
    fired: HashMap<String, DateTime<Utc>>,
    wellbeing_since: HashMap<WellbeingKind, DateTime<Utc>>,
    last_spoke: Option<DateTime<Utc>>,
}

struct Candidate {
    key: String,
    wellbeing: Option<WellbeingKind>,
    reminder: Reminder,
}

impl Scheduler {
    pub fn tick(&mut self, ctx: &Context) -> Option<Reminder> {
        let idle = ctx.idle_seconds >= IDLE_THRESHOLD_SECONDS;
        // Wellbeing timers start at first sight and restart while the user is away.
        for r in ctx.rules {
            let since = self.wellbeing_since.entry(r.kind).or_insert(ctx.now);
            if idle && r.pause_on_idle {
                *since = ctx.now;
            }
        }
        if ctx.paused || ctx.snooze_until.is_some_and(|t| ctx.now < t) {
            return None;
        }
        if let Some(t) = self.last_spoke {
            if ctx.now - t < Duration::seconds(MIN_GAP_SECONDS) {
                return None;
            }
        }

        let mut cands = Vec::new();
        self.task_candidates(ctx, &mut cands);
        if ctx.roles.wellbeing {
            for r in ctx
                .rules
                .iter()
                .filter(|r| r.enabled && !(idle && r.pause_on_idle))
            {
                let since = self.wellbeing_since[&r.kind];
                if in_window(&r.active_from, &r.active_to, ctx.local_time)
                    && ctx.now - since >= Duration::minutes(r.interval_minutes.into())
                {
                    cands.push(Candidate {
                        key: format!("wellbeing:{:?}", r.kind),
                        wellbeing: Some(r.kind),
                        reminder: line(kind_line(r.kind), None, None, priority::WELLBEING),
                    });
                }
            }
        }
        if let Some(start) = ctx.roles.daily_at {
            let end = start
                .overflowing_add_signed(Duration::hours(DAILY_WINDOW_HOURS))
                .0;
            let key = format!("daily:{}", ctx.local_date);
            if in_range(start, end, ctx.local_time) && !self.fired.contains_key(&key) {
                cands.push(Candidate {
                    key,
                    wellbeing: None,
                    reminder: line("daily_planning_prompt", None, None, priority::ADMIN),
                });
            }
        }

        let best = cands.into_iter().max_by_key(|c| c.reminder.priority)?;
        self.fired.insert(best.key, ctx.now);
        self.fired.retain(|_, t| ctx.now - *t < Duration::days(2));
        self.last_spoke = Some(ctx.now);
        if let Some(kind) = best.wellbeing {
            self.wellbeing_since.insert(kind, ctx.now);
        }
        Some(best.reminder)
    }

    fn task_candidates(&self, ctx: &Context, out: &mut Vec<Candidate>) {
        for t in ctx.tasks.iter().filter(|t| t.status == TaskStatus::Open) {
            let title = Some(t.title.clone());
            if let Some(dl) = t.deadline.as_deref().and_then(parse) {
                let left = dl - ctx.now;
                // Keys include the timestamp so editing a deadline re-arms the alert.
                if left <= Duration::zero() {
                    if ctx.roles.overdue {
                        let key = format!("overdue:{}:{}", t.id, dl);
                        let repeat = Duration::minutes(OVERDUE_REPEAT_MINUTES);
                        if self.fired.get(&key).is_none_or(|f| ctx.now - *f >= repeat) {
                            out.push(Candidate {
                                key,
                                wellbeing: None,
                                reminder: line(
                                    "task_overdue",
                                    title.clone(),
                                    Some(0),
                                    priority::OVERDUE,
                                ),
                            });
                        }
                    }
                } else if ctx
                    .roles
                    .due_soon_minutes
                    .is_some_and(|m| left <= Duration::minutes(m))
                {
                    let key = format!("due_soon:{}:{}", t.id, dl);
                    if !self.fired.contains_key(&key) {
                        let mins = (left.num_seconds() + 59) / 60;
                        out.push(Candidate {
                            key,
                            wellbeing: None,
                            reminder: line(
                                "task_due_soon",
                                title.clone(),
                                Some(mins),
                                priority::DUE_SOON,
                            ),
                        });
                    }
                }
            }
            if let Some(st) = t.start_at.as_deref().and_then(parse) {
                let key = format!("start:{}:{}", t.id, st);
                if ctx.roles.task_start
                    && st <= ctx.now
                    && ctx.now - st < Duration::minutes(TASK_START_GRACE_MINUTES)
                    && !self.fired.contains_key(&key)
                {
                    out.push(Candidate {
                        key,
                        wellbeing: None,
                        reminder: line("task_start", title.clone(), None, priority::TASK_START),
                    });
                }
            }
        }
    }
}

fn line(
    key: &str,
    task_title: Option<String>,
    minutes_left: Option<i64>,
    priority: u8,
) -> Reminder {
    Reminder {
        line: key.into(),
        task_title,
        minutes_left,
        priority,
    }
}

fn kind_line(kind: WellbeingKind) -> &'static str {
    match kind {
        WellbeingKind::Drink => "drink",
        WellbeingKind::Eat => "eat",
        WellbeingKind::Rest => "rest",
        WellbeingKind::Move => "move",
    }
}

fn parse(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|d| d.with_timezone(&Utc))
}

/// `from..to` local window; `from > to` wraps past midnight.
pub fn in_window(from: &str, to: &str, t: NaiveTime) -> bool {
    let (Ok(f), Ok(e)) = (
        NaiveTime::parse_from_str(from, "%H:%M"),
        NaiveTime::parse_from_str(to, "%H:%M"),
    ) else {
        return false;
    };
    in_range(f, e, t)
}

/// `from..to` window on the clock; `from > to` wraps past midnight.
fn in_range(f: NaiveTime, e: NaiveTime, t: NaiveTime) -> bool {
    if f <= e {
        t >= f && t < e
    } else {
        t >= f || t < e
    }
}

/// Renders a persona line: `templates[locale][line]` (falls back to `en`),
/// picks variant `seq % n`, fills `{task}` and `{minutes_left}`.
pub fn render_line(
    templates: &serde_json::Value,
    locale: &str,
    r: &Reminder,
    seq: usize,
) -> Option<String> {
    let variants = templates
        .get(locale)
        .and_then(|l| l.get(&r.line))
        .or_else(|| templates.get("en").and_then(|l| l.get(&r.line)))?
        .as_array()?;
    let tpl = variants.get(seq % variants.len().max(1))?.as_str()?;
    Some(
        tpl.replace("{task}", r.task_title.as_deref().unwrap_or(""))
            .replace("{minutes_left}", &r.minutes_left.unwrap_or(0).to_string()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const ALL: RoleSpec = RoleSpec {
        daily_at: NaiveTime::from_hms_opt(9, 0, 0),
        task_start: true,
        due_soon_minutes: Some(15),
        overdue: true,
        wellbeing: true,
    };

    fn at(h: u32, m: u32) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(&format!("2026-03-02T{h:02}:{m:02}:00Z"))
            .unwrap()
            .with_timezone(&Utc)
    }

    fn task(id: &str, start: Option<&str>, deadline: Option<&str>) -> Task {
        Task {
            id: id.into(),
            title: format!("T-{id}"),
            body: String::new(),
            color: "#FFE680".into(),
            tags: vec![],
            start_at: start.map(Into::into),
            deadline: deadline.map(Into::into),
            status: TaskStatus::Open,
            board_x: None,
            board_y: None,
            completed_at: None,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    fn rule(kind: WellbeingKind, mins: u32) -> WellbeingRule {
        WellbeingRule {
            id: format!("{kind:?}"),
            kind,
            enabled: true,
            interval_minutes: mins,
            pause_on_idle: true,
            active_from: "00:00".into(),
            active_to: "23:59".into(),
        }
    }

    fn ctx<'a>(
        now: DateTime<Utc>,
        idle: u64,
        tasks: &'a [Task],
        rules: &'a [WellbeingRule],
    ) -> Context<'a> {
        Context {
            now,
            local_date: now.date_naive(),
            local_time: now.time(),
            idle_seconds: idle,
            paused: false,
            snooze_until: None,
            roles: RoleSpec {
                daily_at: None,
                ..ALL
            },
            tasks,
            rules,
        }
    }

    #[test]
    fn overdue_beats_due_soon_and_wellbeing() {
        let tasks = [
            task("a", None, Some("2026-03-02T10:10:00.000Z")),
            task("b", None, Some("2026-03-02T09:00:00.000Z")),
        ];
        let rules = [rule(WellbeingKind::Drink, 5)];
        let mut s = Scheduler::default();
        assert_eq!(
            s.tick(&ctx(at(9, 0) - Duration::hours(1), 0, &[], &rules)),
            None
        );
        let r = s.tick(&ctx(at(10, 0), 0, &tasks, &rules)).unwrap();
        assert_eq!(
            (r.line.as_str(), r.task_title.as_deref()),
            ("task_overdue", Some("T-b"))
        );
        // Anti-spam gap, then next best.
        assert_eq!(
            s.tick(&ctx(at(10, 0) + Duration::seconds(30), 0, &tasks, &rules)),
            None
        );
        let r = s.tick(&ctx(at(10, 1), 0, &tasks, &rules)).unwrap();
        assert_eq!(
            (r.line.as_str(), r.minutes_left),
            ("task_due_soon", Some(9))
        );
        let r = s.tick(&ctx(at(10, 2), 0, &tasks, &rules)).unwrap();
        assert_eq!(r.line, "drink");
        // Overdue repeats only after its cooldown.
        let only_b = &tasks[1..];
        assert_eq!(s.tick(&ctx(at(10, 50), 0, only_b, &[])), None);
        assert_eq!(
            s.tick(&ctx(at(11, 1), 0, only_b, &[])).unwrap().line,
            "task_overdue"
        );
    }

    #[test]
    fn task_start_fires_once_within_grace() {
        let tasks = [task("a", Some("2026-03-02T10:00:00.000Z"), None)];
        let mut s = Scheduler::default();
        assert_eq!(s.tick(&ctx(at(9, 59), 0, &tasks, &[])), None);
        assert_eq!(
            s.tick(&ctx(at(10, 1), 0, &tasks, &[])).unwrap().line,
            "task_start"
        );
        assert_eq!(s.tick(&ctx(at(10, 5), 0, &tasks, &[])), None);
        let mut late = Scheduler::default();
        assert_eq!(late.tick(&ctx(at(10, 30), 0, &tasks, &[])), None);
    }

    #[test]
    fn wellbeing_pauses_on_idle_and_respects_window() {
        let rules = [rule(WellbeingKind::Rest, 45)];
        let mut s = Scheduler::default();
        s.tick(&ctx(at(9, 0), 0, &[], &rules));
        // Idle at 9:40 restarts the timer, so 9:50 is too early.
        assert_eq!(s.tick(&ctx(at(9, 40), 600, &[], &rules)), None);
        assert_eq!(s.tick(&ctx(at(9, 50), 0, &[], &rules)), None);
        assert_eq!(
            s.tick(&ctx(at(10, 25), 0, &[], &rules)).unwrap().line,
            "rest"
        );

        let mut night = [rule(WellbeingKind::Drink, 5)];
        night[0].active_from = "08:00".into();
        night[0].active_to = "22:00".into();
        let mut s = Scheduler::default();
        s.tick(&ctx(at(22, 0), 0, &[], &night));
        assert_eq!(s.tick(&ctx(at(22, 30), 0, &[], &night)), None);
    }

    #[test]
    fn paused_and_roles_gate_everything() {
        let tasks = [task("a", None, Some("2026-03-02T09:00:00.000Z"))];
        let mut s = Scheduler::default();
        let mut c = ctx(at(10, 0), 0, &tasks, &[]);
        c.paused = true;
        assert_eq!(s.tick(&c), None);
        c.paused = false;
        c.roles = RoleSpec {
            task_start: false,
            due_soon_minutes: None,
            overdue: false,
            ..ALL
        };
        assert_eq!(s.tick(&c).unwrap().line, "daily_planning_prompt");
        assert_eq!(
            s.tick(&Context {
                now: at(11, 0),
                ..c
            }),
            None,
            "daily prompt once per day"
        );
    }

    #[test]
    fn snooze_until_gates_reminders() {
        let tasks = [task("a", None, Some("2026-03-02T09:00:00.000Z"))];
        let mut s = Scheduler::default();
        let mut c = ctx(at(10, 0), 0, &tasks, &[]);
        c.snooze_until = Some(at(10, 10));
        assert_eq!(s.tick(&c), None);
        c.now = at(10, 10);
        assert_eq!(s.tick(&c).unwrap().line, "task_overdue");
    }

    #[test]
    fn custom_due_soon_window() {
        let tasks = [task("a", None, Some("2026-03-02T10:45:00.000Z"))];
        let c = |mins| Context {
            roles: RoleSpec {
                due_soon_minutes: Some(mins),
                ..ctx(at(10, 0), 0, &tasks, &[]).roles
            },
            ..ctx(at(10, 0), 0, &tasks, &[])
        };
        let r = Scheduler::default().tick(&c(60)).unwrap();
        assert_eq!(r.line, "task_due_soon");
        assert_eq!(Scheduler::default().tick(&c(15)), None);
    }

    #[test]
    fn window_wraps_midnight() {
        let t = |h| NaiveTime::from_hms_opt(h, 0, 0).unwrap();
        assert!(in_window("22:00", "06:00", t(23)));
        assert!(in_window("22:00", "06:00", t(2)));
        assert!(!in_window("22:00", "06:00", t(12)));
        assert!(!in_window("bad", "06:00", t(2)));
    }

    #[test]
    fn renders_template_with_locale_fallback() {
        let tpl = json!({"en": {"task_due_soon": ["{task} in {minutes_left}"]}, "id": {}});
        let r = line("task_due_soon", Some("Report".into()), Some(7), 4);
        assert_eq!(
            render_line(&tpl, "id", &r, 3).as_deref(),
            Some("Report in 7")
        );
        assert_eq!(
            render_line(&tpl, "en", &line("nope", None, None, 1), 0),
            None
        );
    }
}
