//! Role rules: typed triggers stored as JSON in `roles.rules`, merged into one `RoleSpec`
//! that the scheduler consumes.

use chrono::NaiveTime;
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::validation::ValidationError;

pub const MAX_RULES: usize = 10;
pub const MINUTES_BEFORE_MAX: u32 = 240;

#[derive(Serialize, Deserialize, Type, Clone, PartialEq, Debug)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Trigger {
    DailyAt { time: String },
    TaskStart,
    TaskDueSoon { minutes_before: u32 },
    TaskOverdue,
    WellbeingDue,
}

/// Only the trigger is interpreted; stored `condition`/`action` keys are ignored on read.
#[derive(Serialize, Deserialize, Type, Clone, PartialEq, Debug)]
pub struct RoleRule {
    pub trigger: Trigger,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RoleSpec {
    pub daily_at: Option<NaiveTime>,
    pub task_start: bool,
    pub due_soon_minutes: Option<i64>,
    pub overdue: bool,
    pub wellbeing: bool,
}

fn err(message: impl Into<String>) -> ValidationError {
    ValidationError {
        field: "rules".into(),
        message: message.into(),
    }
}

fn parse_time(s: &str) -> Option<NaiveTime> {
    if s.len() != 5 {
        return None;
    }
    NaiveTime::parse_from_str(s, "%H:%M").ok()
}

pub fn validate_rules(rules: &[RoleRule]) -> Result<(), ValidationError> {
    if rules.is_empty() || rules.len() > MAX_RULES {
        return Err(err(format!("must have 1-{MAX_RULES} rules")));
    }
    for r in rules {
        match &r.trigger {
            Trigger::DailyAt { time } if parse_time(time).is_none() => {
                return Err(err("time must be HH:MM"));
            }
            Trigger::TaskDueSoon { minutes_before }
                if !(1..=MINUTES_BEFORE_MAX).contains(minutes_before) =>
            {
                return Err(err(format!(
                    "minutes_before must be 1-{MINUTES_BEFORE_MAX}"
                )));
            }
            _ => {}
        }
    }
    Ok(())
}

pub fn parse_rules(v: &serde_json::Value) -> Result<Vec<RoleRule>, ValidationError> {
    let rules: Vec<RoleRule> =
        serde_json::from_value(v.clone()).map_err(|e| err(format!("invalid rules: {e}")))?;
    validate_rules(&rules)?;
    Ok(rules)
}

/// Earliest `daily_at` wins; largest `minutes_before` wins.
pub fn merge(rules: &[RoleRule]) -> RoleSpec {
    let mut s = RoleSpec::default();
    for r in rules {
        match &r.trigger {
            Trigger::DailyAt { time } => {
                if let Some(t) = parse_time(time) {
                    s.daily_at = Some(s.daily_at.map_or(t, |c| c.min(t)));
                }
            }
            Trigger::TaskStart => s.task_start = true,
            Trigger::TaskDueSoon { minutes_before } => {
                let m = i64::from(*minutes_before);
                s.due_soon_minutes = Some(s.due_soon_minutes.map_or(m, |c| c.max(m)));
            }
            Trigger::TaskOverdue => s.overdue = true,
            Trigger::WellbeingDue => s.wellbeing = true,
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn seeded() -> [serde_json::Value; 3] {
        [
            json!([{"trigger": {"type": "daily_at", "time": "09:00"}, "condition": {"type": "always"}, "action": {"type": "speak", "line": "daily_planning_prompt", "priority": 1}}]),
            json!([
                {"trigger": {"type": "task_start"}, "condition": {"type": "task_open"}, "action": {"type": "speak", "line": "task_start", "priority": 3}},
                {"trigger": {"type": "task_due_soon", "minutes_before": 15}, "condition": {"type": "task_open"}, "action": {"type": "speak", "line": "task_due_soon", "priority": 4}},
                {"trigger": {"type": "task_overdue"}, "condition": {"type": "task_open"}, "action": {"type": "speak", "line": "task_overdue", "priority": 5}}
            ]),
            json!([{"trigger": {"type": "wellbeing_due"}, "condition": {"type": "not_idle"}, "action": {"type": "speak", "line": "{kind}", "priority": 2}}]),
        ]
    }

    #[test]
    fn parses_seeded_rules() {
        let all: Vec<RoleRule> = seeded()
            .iter()
            .flat_map(|v| parse_rules(v).unwrap())
            .collect();
        assert_eq!(
            merge(&all),
            RoleSpec {
                daily_at: NaiveTime::from_hms_opt(9, 0, 0),
                task_start: true,
                due_soon_minutes: Some(15),
                overdue: true,
                wellbeing: true,
            }
        );
    }

    #[test]
    fn merge_takes_earliest_time_and_largest_window() {
        let rules = [
            Trigger::DailyAt {
                time: "10:30".into(),
            },
            Trigger::DailyAt {
                time: "08:15".into(),
            },
            Trigger::TaskDueSoon { minutes_before: 5 },
            Trigger::TaskDueSoon { minutes_before: 30 },
        ]
        .map(|trigger| RoleRule { trigger });
        let s = merge(&rules);
        assert_eq!(s.daily_at, NaiveTime::from_hms_opt(8, 15, 0));
        assert_eq!(s.due_soon_minutes, Some(30));
    }

    #[test]
    fn rejects_bad_rules() {
        let bad = [
            json!([{"trigger": {"type": "task_due_soon", "minutes_before": 0}}]),
            json!([{"trigger": {"type": "task_due_soon", "minutes_before": 241}}]),
            json!([{"trigger": {"type": "daily_at", "time": "25:00"}}]),
            json!([{"trigger": {"type": "daily_at", "time": "9:00"}}]),
            json!(vec![json!({"trigger": {"type": "task_start"}}); 11]),
            json!([]),
            json!([{"trigger": {"type": "nope"}}]),
        ];
        for v in bad {
            let e = parse_rules(&v).unwrap_err();
            assert_eq!(e.field, "rules", "{v}");
        }
    }
}
