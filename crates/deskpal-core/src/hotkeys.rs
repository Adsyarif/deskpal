//! Global-hotkey logic without any OS binding: accelerator parsing, config loading,
//! conflict-aware registration through a `Registrar` the app shell implements.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::validation::ValidationError;

pub const ACTIONS: [&str; 3] = ["toggle_overlays", "open_board", "snooze_30"];
const CONFIG_VERSION: u32 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Accelerator {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub super_: bool,
    pub key: String,
}

fn invalid(message: impl Into<String>) -> ValidationError {
    ValidationError {
        field: "accelerator".to_owned(),
        message: message.into(),
    }
}

fn valid_key(k: &str) -> bool {
    let mut chars = k.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => c.is_ascii_uppercase() || c.is_ascii_digit(),
        (Some('F'), Some(_)) => k[1..]
            .parse::<u8>()
            .is_ok_and(|n| (1..=24).contains(&n) && !k[1..].starts_with('0') && !k.contains('+')),
        _ => false,
    }
}

impl Accelerator {
    pub fn parse(s: &str) -> Result<Accelerator, ValidationError> {
        let mut a = Accelerator {
            ctrl: false,
            alt: false,
            shift: false,
            super_: false,
            key: String::new(),
        };
        let parts: Vec<&str> = s.split('+').map(str::trim).collect();
        let (key, mods) = parts.split_last().ok_or_else(|| invalid("empty"))?;
        for m in mods {
            match m.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => a.ctrl = true,
                "alt" => a.alt = true,
                "shift" => a.shift = true,
                "super" => a.super_ = true,
                other => return Err(invalid(format!("unknown modifier '{other}'"))),
            }
        }
        a.key = key.to_ascii_uppercase();
        if !valid_key(&a.key) {
            return Err(invalid(format!("unknown key '{key}'")));
        }
        // Shift alone would swallow normal typing.
        if !(a.ctrl || a.alt || a.super_) {
            return Err(invalid("needs Ctrl, Alt or Super"));
        }
        Ok(a)
    }
}

impl fmt::Display for Accelerator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (on, name) in [
            (self.ctrl, "Ctrl"),
            (self.alt, "Alt"),
            (self.shift, "Shift"),
            (self.super_, "Super"),
        ] {
            if on {
                write!(f, "{name}+")?;
            }
        }
        f.write_str(&self.key)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct HotkeyConfig {
    pub version: u32,
    pub bindings: BTreeMap<String, String>,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        let bindings = [
            ("toggle_overlays", "Ctrl+Alt+D"),
            ("open_board", "Ctrl+Alt+B"),
            ("snooze_30", "Ctrl+Alt+S"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect();
        HotkeyConfig {
            version: CONFIG_VERSION,
            bindings,
        }
    }
}

pub fn load_config(text: Option<&str>) -> HotkeyConfig {
    text.and_then(|t| serde_json::from_str::<HotkeyConfig>(t).ok())
        .filter(|c| c.version == CONFIG_VERSION)
        .unwrap_or_default()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HotkeyStatus {
    Registered,
    Conflict { suggested_fallback: Option<String> },
    Invalid { message: String },
}

pub trait Registrar {
    fn register(&mut self, accel: &Accelerator) -> Result<(), String>;
    fn unregister_all(&mut self);
}

/// Adds Shift, else Alt, else gives up.
pub fn suggest_fallback(a: &Accelerator) -> Option<Accelerator> {
    let mut b = a.clone();
    if !b.shift {
        b.shift = true;
    } else if !b.alt {
        b.alt = true;
    } else {
        return None;
    }
    Some(b)
}

pub fn register_all(cfg: &HotkeyConfig, r: &mut impl Registrar) -> BTreeMap<String, HotkeyStatus> {
    r.unregister_all();
    let defaults = HotkeyConfig::default();
    let mut seen: Vec<Accelerator> = Vec::new();
    let mut out = BTreeMap::new();
    for action in ACTIONS {
        let raw = cfg
            .bindings
            .get(action)
            .or_else(|| defaults.bindings.get(action))
            .expect("default binding for every action");
        let status = match Accelerator::parse(raw) {
            Err(e) => HotkeyStatus::Invalid { message: e.message },
            Ok(a) if seen.contains(&a) => HotkeyStatus::Invalid {
                message: format!("{a} is already used by another action"),
            },
            Ok(a) => {
                let status = match r.register(&a) {
                    Ok(()) => HotkeyStatus::Registered,
                    Err(_) => HotkeyStatus::Conflict {
                        suggested_fallback: suggest_fallback(&a).map(|f| f.to_string()),
                    },
                };
                seen.push(a);
                status
            }
        };
        out.insert(action.to_owned(), status);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Mock {
        fail: Vec<String>,
        calls: Vec<String>,
    }
    impl Registrar for Mock {
        fn register(&mut self, a: &Accelerator) -> Result<(), String> {
            self.calls.push(a.to_string());
            if self.fail.contains(&a.to_string()) {
                Err("taken".into())
            } else {
                Ok(())
            }
        }
        fn unregister_all(&mut self) {}
    }

    #[test]
    fn parse_requires_modifier() {
        assert!(Accelerator::parse("D").is_err());
        assert!(Accelerator::parse("Shift+D").is_err());
        assert_eq!(
            Accelerator::parse("ctrl+alt+d").unwrap().to_string(),
            "Ctrl+Alt+D"
        );
        assert_eq!(
            Accelerator::parse("super+f5").unwrap().to_string(),
            "Super+F5"
        );
        assert!(Accelerator::parse("Ctrl+F25").is_err());
    }

    #[test]
    fn parse_rejects_unknown_key() {
        assert!(Accelerator::parse("Ctrl+Enterx").is_err());
    }

    #[test]
    fn load_config_malformed_falls_back() {
        assert_eq!(load_config(Some("{oops")), HotkeyConfig::default());
        assert_eq!(load_config(None), HotkeyConfig::default());
        assert_eq!(
            load_config(Some(r#"{"version":1,"bindings":{}}"#)),
            HotkeyConfig::default()
        );
    }

    #[test]
    fn duplicate_binding_invalid() {
        let mut cfg = HotkeyConfig::default();
        cfg.bindings
            .insert("open_board".into(), "Ctrl+Alt+D".into());
        let mut m = Mock::default();
        let res = register_all(&cfg, &mut m);
        // ACTIONS order: toggle_overlays first, open_board second.
        assert_eq!(res["toggle_overlays"], HotkeyStatus::Registered);
        assert!(matches!(res["open_board"], HotkeyStatus::Invalid { .. }));
        assert_eq!(m.calls.iter().filter(|c| *c == "Ctrl+Alt+D").count(), 1);
    }

    #[test]
    fn conflict_offers_fallback() {
        let mut m = Mock {
            fail: vec!["Ctrl+Alt+D".into()],
            ..Default::default()
        };
        let res = register_all(&HotkeyConfig::default(), &mut m);
        assert_eq!(
            res["toggle_overlays"],
            HotkeyStatus::Conflict {
                suggested_fallback: Some("Ctrl+Alt+Shift+D".into())
            }
        );
        assert_eq!(res["open_board"], HotkeyStatus::Registered);
        assert_eq!(res["snooze_30"], HotkeyStatus::Registered);
        assert!(!m.calls.contains(&"Ctrl+Alt+Shift+D".to_string()));
    }

    #[test]
    fn unknown_action_ignored() {
        let mut cfg = HotkeyConfig::default();
        cfg.bindings.insert("foo".into(), "Ctrl+Alt+X".into());
        let res = register_all(&cfg, &mut Mock::default());
        assert!(!res.contains_key("foo"));
        assert_eq!(res.len(), 3);
    }
}
