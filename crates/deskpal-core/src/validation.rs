//! Input validation at the IPC trust boundary. Every function returns the
//! normalized value to persist, or a field-scoped error for the UI.

use chrono::{DateTime, NaiveTime, SecondsFormat, Utc};
use serde::Serialize;
use specta::Type;

use crate::models::{PositionUpdate, SettingsPatch, TaskInput, WellbeingRuleUpdate};

pub const TITLE_MAX: usize = 200;
pub const BODY_MAX: usize = 5_000;
pub const TAGS_MAX: usize = 10;
pub const TAG_MAX: usize = 32;
pub const DEFAULT_TASK_COLOR: &str = "#FFE680";
pub const INTERVAL_MIN: u32 = 5;
pub const INTERVAL_MAX: u32 = 480;
/// Virtual desktop coordinates beyond this are treated as corrupt input.
pub const COORD_LIMIT: f64 = 100_000.0;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type, thiserror::Error)]
#[error("{field}: {message}")]
pub struct ValidationError {
    pub field: String,
    pub message: String,
}

fn err(field: &str, message: impl Into<String>) -> ValidationError {
    ValidationError {
        field: field.to_owned(),
        message: message.into(),
    }
}

pub fn now_utc() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// Parses any RFC 3339 timestamp and re-renders it as UTC with millisecond
/// precision, so stored values compare correctly as plain strings.
pub fn normalize_utc(field: &str, value: &str) -> Result<String, ValidationError> {
    DateTime::parse_from_rfc3339(value.trim())
        .map(|dt| {
            dt.with_timezone(&Utc)
                .to_rfc3339_opts(SecondsFormat::Millis, true)
        })
        .map_err(|_| err(field, "must be an RFC 3339 timestamp"))
}

pub fn is_hex_color(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].chars().all(|c| c.is_ascii_hexdigit())
}

fn finite_coord(field: &str, v: f64) -> Result<f64, ValidationError> {
    if v.is_finite() && v.abs() <= COORD_LIMIT {
        Ok(v)
    } else {
        Err(err(field, "must be a finite coordinate"))
    }
}

pub fn validate_task(input: TaskInput) -> Result<TaskInput, ValidationError> {
    let title = input.title.trim().to_owned();
    let title_len = title.chars().count();
    if title_len == 0 || title_len > TITLE_MAX {
        return Err(err("title", format!("must be 1-{TITLE_MAX} characters")));
    }
    if input.body.chars().count() > BODY_MAX {
        return Err(err(
            "body",
            format!("must be at most {BODY_MAX} characters"),
        ));
    }

    let color = match input.color {
        None => DEFAULT_TASK_COLOR.to_owned(),
        Some(c) if is_hex_color(&c) => c.to_ascii_uppercase(),
        Some(_) => return Err(err("color", "must be a hex color like #FFE680")),
    };

    let mut tags: Vec<String> = Vec::new();
    for tag in input
        .tags
        .iter()
        .map(|t| t.trim())
        .filter(|t| !t.is_empty())
    {
        if tag.chars().count() > TAG_MAX {
            return Err(err(
                "tags",
                format!("each tag must be at most {TAG_MAX} characters"),
            ));
        }
        if !tags.iter().any(|t| t == tag) {
            tags.push(tag.to_owned());
        }
    }
    if tags.len() > TAGS_MAX {
        return Err(err("tags", format!("at most {TAGS_MAX} tags")));
    }

    let start_at = input
        .start_at
        .as_deref()
        .map(|v| normalize_utc("start_at", v))
        .transpose()?;
    let deadline = input
        .deadline
        .as_deref()
        .map(|v| normalize_utc("deadline", v))
        .transpose()?;
    if let (Some(s), Some(d)) = (&start_at, &deadline) {
        if s > d {
            return Err(err("start_at", "must not be after the deadline"));
        }
    }

    Ok(TaskInput {
        title,
        body: input.body,
        color: Some(color),
        tags,
        start_at,
        deadline,
        board_x: input
            .board_x
            .map(|v| finite_coord("board_x", v))
            .transpose()?,
        board_y: input
            .board_y
            .map(|v| finite_coord("board_y", v))
            .transpose()?,
    })
}

pub fn validate_position(update: PositionUpdate) -> Result<PositionUpdate, ValidationError> {
    if update.id.trim().is_empty() {
        return Err(err("id", "is required"));
    }
    Ok(PositionUpdate {
        pos_x: finite_coord("pos_x", update.pos_x)?,
        pos_y: finite_coord("pos_y", update.pos_y)?,
        ..update
    })
}

fn is_hhmm(value: &str) -> bool {
    value.len() == 5 && NaiveTime::parse_from_str(value, "%H:%M").is_ok()
}

pub fn validate_wellbeing_update(
    update: WellbeingRuleUpdate,
) -> Result<WellbeingRuleUpdate, ValidationError> {
    if !(INTERVAL_MIN..=INTERVAL_MAX).contains(&update.interval_minutes) {
        return Err(err(
            "interval_minutes",
            format!("must be {INTERVAL_MIN}-{INTERVAL_MAX} minutes"),
        ));
    }
    for (field, value) in [
        ("active_from", &update.active_from),
        ("active_to", &update.active_to),
    ] {
        if !is_hhmm(value) {
            return Err(err(field, "must be HH:MM (24h)"));
        }
    }
    // Overnight windows (22:00-06:00) are allowed; an empty window is not.
    if update.active_from == update.active_to {
        return Err(err("active_to", "must differ from active_from"));
    }
    Ok(update)
}

/// Booleans and the locale enum are already type-checked by deserialization;
/// only numeric ranges need checking here.
pub fn validate_settings_patch(mut patch: SettingsPatch) -> Result<SettingsPatch, ValidationError> {
    if let Some(v) = patch.master_volume {
        if !(0.0..=1.0).contains(&v) {
            return Err(err("master_volume", "must be between 0 and 1"));
        }
    }
    if let Some(v) = &patch.snooze_until {
        if patch.clear_snooze == Some(true) {
            return Err(err("snooze_until", "cannot set and clear at once"));
        }
        let norm = normalize_utc("snooze_until", v)?;
        let at = DateTime::parse_from_rfc3339(&norm).expect("normalized");
        let ahead = at.with_timezone(&Utc) - Utc::now();
        if ahead <= chrono::Duration::zero() || ahead > chrono::Duration::hours(24) {
            return Err(err(
                "snooze_until",
                "must be in the future, within 24 hours",
            ));
        }
        patch.snooze_until = Some(norm);
    }
    Ok(patch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn task(title: &str) -> TaskInput {
        TaskInput {
            title: title.into(),
            body: String::new(),
            color: None,
            tags: vec![],
            start_at: None,
            deadline: None,
            board_x: None,
            board_y: None,
        }
    }

    #[test]
    fn task_title_bounds() {
        assert!(validate_task(task("   ")).is_err());
        assert!(validate_task(task(&"x".repeat(TITLE_MAX + 1))).is_err());
        assert_eq!(validate_task(task("  Hi  ")).unwrap().title, "Hi");
    }

    #[test]
    fn task_color_defaults_and_validates() {
        assert_eq!(
            validate_task(task("a")).unwrap().color.as_deref(),
            Some(DEFAULT_TASK_COLOR)
        );
        let mut t = task("a");
        t.color = Some("#abcdef".into());
        assert_eq!(validate_task(t).unwrap().color.as_deref(), Some("#ABCDEF"));
        for bad in ["abcdef", "#abc", "#GGGGGG", "#abcdef0"] {
            let mut t = task("a");
            t.color = Some(bad.into());
            assert_eq!(validate_task(t).unwrap_err().field, "color", "{bad}");
        }
    }

    #[test]
    fn task_times_normalized_and_ordered() {
        let mut t = task("a");
        t.start_at = Some("2026-01-01T10:00:00+07:00".into());
        t.deadline = Some("2026-01-01T04:00:00Z".into());
        let v = validate_task(t).unwrap();
        assert_eq!(v.start_at.as_deref(), Some("2026-01-01T03:00:00.000Z"));

        let mut t = task("a");
        t.start_at = Some("2026-01-02T00:00:00Z".into());
        t.deadline = Some("2026-01-01T00:00:00Z".into());
        assert_eq!(validate_task(t).unwrap_err().field, "start_at");

        let mut t = task("a");
        t.deadline = Some("tomorrow".into());
        assert_eq!(validate_task(t).unwrap_err().field, "deadline");
    }

    #[test]
    fn task_tags_trimmed_deduped_limited() {
        let mut t = task("a");
        t.tags = vec![" work ".into(), "work".into(), "".into()];
        assert_eq!(validate_task(t).unwrap().tags, vec!["work"]);
        let mut t = task("a");
        t.tags = (0..=TAGS_MAX).map(|i| i.to_string()).collect();
        assert!(validate_task(t).is_err());
    }

    #[test]
    fn position_rejects_non_finite() {
        let p = |x: f64| PositionUpdate {
            id: "c".into(),
            pos_x: x,
            pos_y: 0.0,
            monitor_id: None,
        };
        assert!(validate_position(p(10.5)).is_ok());
        assert!(validate_position(p(f64::NAN)).is_err());
        assert!(validate_position(p(1e9)).is_err());
    }

    #[test]
    fn wellbeing_bounds() {
        let u = |i: u32, from: &str, to: &str| WellbeingRuleUpdate {
            enabled: true,
            interval_minutes: i,
            pause_on_idle: true,
            active_from: from.into(),
            active_to: to.into(),
        };
        assert!(validate_wellbeing_update(u(30, "08:00", "22:00")).is_ok());
        assert!(validate_wellbeing_update(u(30, "22:00", "06:00")).is_ok());
        assert!(validate_wellbeing_update(u(4, "08:00", "22:00")).is_err());
        assert!(validate_wellbeing_update(u(30, "8:00", "22:00")).is_err());
        assert!(validate_wellbeing_update(u(30, "25:00", "22:00")).is_err());
        assert!(validate_wellbeing_update(u(30, "08:00", "08:00")).is_err());
    }

    #[test]
    fn settings_patch_volume_range() {
        let p = |v: f64| SettingsPatch {
            master_volume: Some(v),
            ..Default::default()
        };
        assert!(validate_settings_patch(p(0.5)).is_ok());
        assert!(validate_settings_patch(p(1.5)).is_err());
        assert!(validate_settings_patch(p(f64::NAN)).is_err());
    }

    #[test]
    fn snooze_must_be_future_and_within_24h() {
        let at = |h: i64| SettingsPatch {
            snooze_until: Some(
                (Utc::now() + chrono::Duration::hours(h))
                    .to_rfc3339_opts(SecondsFormat::Millis, true),
            ),
            ..Default::default()
        };
        assert_eq!(
            validate_settings_patch(at(-1)).unwrap_err().field,
            "snooze_until"
        );
        assert!(validate_settings_patch(at(25)).is_err());
        assert!(validate_settings_patch(at(1)).is_ok());
        let both = SettingsPatch {
            clear_snooze: Some(true),
            ..at(1)
        };
        assert_eq!(
            validate_settings_patch(both).unwrap_err().field,
            "snooze_until"
        );
        let clear = SettingsPatch {
            clear_snooze: Some(true),
            ..Default::default()
        };
        assert_eq!(
            clear.entries(),
            vec![("snooze_until".to_string(), serde_json::Value::Null)]
        );
    }

    #[test]
    fn settings_from_map_reads_null_snooze() {
        use crate::models::Settings;
        let map = [("snooze_until".to_string(), json!(null))]
            .into_iter()
            .collect();
        assert_eq!(Settings::from_map(&map).snooze_until, None);
        let map = [("snooze_until".to_string(), json!("garbage"))]
            .into_iter()
            .collect();
        assert_eq!(Settings::from_map(&map).snooze_until, None);
    }

    #[test]
    fn settings_patch_rejects_bad_types_and_lists_set_fields() {
        assert!(serde_json::from_value::<SettingsPatch>(json!({"locale": "fr"})).is_err());
        assert!(serde_json::from_value::<SettingsPatch>(json!({"global_mute": "yes"})).is_err());
        let p: SettingsPatch = serde_json::from_value(json!({"locale": "id"})).unwrap();
        assert_eq!(p.entries(), vec![("locale".to_string(), json!("id"))]);
    }

    #[test]
    fn settings_from_map_skips_bad_rows() {
        use crate::models::{Locale, Settings};
        let map = [
            ("locale".to_string(), json!("id")),
            ("master_volume".to_string(), json!("loud")),
            ("unknown".to_string(), json!(1)),
        ]
        .into_iter()
        .collect();
        let s = Settings::from_map(&map);
        assert_eq!(s.locale, Locale::Id);
        assert_eq!(s.master_volume, Settings::default().master_volume);
    }
}
