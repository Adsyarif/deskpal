//! Persona dialogue templates: typed shape and validation.

use std::collections::BTreeMap;

use crate::validation::ValidationError;

/// locale (`en`|`id`) -> line key -> variants.
pub type PersonaTemplates = BTreeMap<String, BTreeMap<String, Vec<String>>>;

pub const LINE_KEYS: [&str; 8] = [
    "task_start",
    "task_due_soon",
    "task_overdue",
    "drink",
    "eat",
    "rest",
    "move",
    "daily_planning_prompt",
];
pub const LOCALES: [&str; 2] = ["en", "id"];
pub const MAX_VARIANTS: usize = 10;
pub const MAX_LINE_CHARS: usize = 200;

fn err(message: impl Into<String>) -> ValidationError {
    ValidationError {
        field: "templates".into(),
        message: message.into(),
    }
}

/// True when every `{...}` in `s` is `{task}` or `{minutes_left}`.
fn placeholders_ok(s: &str) -> bool {
    let mut rest = s;
    while let Some(i) = rest.find('{') {
        let Some(j) = rest[i..].find('}') else {
            return false;
        };
        if !matches!(&rest[i + 1..i + j], "task" | "minutes_left") {
            return false;
        }
        rest = &rest[i + j + 1..];
    }
    !rest.contains('}')
}

pub fn validate_templates(t: &PersonaTemplates) -> Result<(), ValidationError> {
    if let Some(l) = t.keys().find(|l| !LOCALES.contains(&l.as_str())) {
        return Err(err(format!("unknown locale '{l}'")));
    }
    let Some(en) = t.get("en") else {
        return Err(err("missing locale 'en'"));
    };
    if let Some(k) = LINE_KEYS.iter().find(|k| !en.contains_key(**k)) {
        return Err(err(format!("'en' is missing line '{k}'")));
    }
    for (locale, lines) in t {
        for (key, variants) in lines {
            if !LINE_KEYS.contains(&key.as_str()) {
                return Err(err(format!("unknown line '{key}' in '{locale}'")));
            }
            if variants.is_empty() || variants.len() > MAX_VARIANTS {
                return Err(err(format!(
                    "'{locale}.{key}' needs 1-{MAX_VARIANTS} variants"
                )));
            }
            for v in variants {
                let n = v.chars().count();
                if n == 0 || n > MAX_LINE_CHARS {
                    return Err(err(format!(
                        "'{locale}.{key}' lines must be 1-{MAX_LINE_CHARS} characters"
                    )));
                }
                if !placeholders_ok(v) {
                    return Err(err(format!(
                        "'{locale}.{key}': only {{task}} and {{minutes_left}} are allowed"
                    )));
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn cheerful() -> PersonaTemplates {
        serde_json::from_value(json!({
          "en": {"task_start": ["Time to start {task}! You got this!"], "task_due_soon": ["{task} is due in {minutes_left} min - almost there!"], "task_overdue": ["{task} is overdue. Let's finish it together!"], "drink": ["Sip some water!"], "eat": ["Snack time!"], "rest": ["Rest your eyes for a bit."], "move": ["Stretch break!"], "daily_planning_prompt": ["Good morning! What are we doing today?"]},
          "id": {"task_start": ["Waktunya mulai {task}! Semangat!"], "task_due_soon": ["{task} tinggal {minutes_left} menit lagi!"], "task_overdue": ["{task} sudah lewat tenggat. Yuk selesaikan!"], "drink": ["Minum air dulu yuk!"], "eat": ["Jangan lupa makan!"], "rest": ["Istirahatkan matamu sebentar."], "move": ["Ayo peregangan!"], "daily_planning_prompt": ["Pagi! Hari ini mau mengerjakan apa?"]}
        }))
        .unwrap()
    }

    #[test]
    fn accepts_seeded_templates() {
        validate_templates(&cheerful()).unwrap();
    }

    #[test]
    fn rejects_bad_templates() {
        let mut cases: Vec<PersonaTemplates> = Vec::new();
        let mut t = cheerful();
        t.get_mut("en").unwrap().remove("drink");
        cases.push(t);
        let mut t = cheerful();
        t.insert("fr".into(), BTreeMap::new());
        cases.push(t);
        let mut t = cheerful();
        t.get_mut("en")
            .unwrap()
            .insert("drink".into(), vec!["Hi {name}".into()]);
        cases.push(t);
        let mut t = cheerful();
        t.get_mut("en")
            .unwrap()
            .insert("drink".into(), vec!["x".repeat(201)]);
        cases.push(t);
        let mut t = cheerful();
        t.get_mut("en").unwrap().insert("drink".into(), vec![]);
        cases.push(t);
        for (i, c) in cases.iter().enumerate() {
            assert_eq!(
                validate_templates(c).unwrap_err().field,
                "templates",
                "case {i}"
            );
        }
    }
}
