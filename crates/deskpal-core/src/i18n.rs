//! Static UI strings for system surfaces (tray, bubbles). Page strings live in `src/shared/i18n.ts`.

use crate::models::Locale;

/// (key, en, id). An empty `id` falls back to `en`.
const TABLE: &[(&str, &str, &str)] = &[
    ("tray.open_settings", "Settings", "Pengaturan"),
    ("tray.open_board", "Open board", "Buka papan"),
    ("tray.hide", "Hide characters", "Sembunyikan karakter"),
    ("tray.show", "Show characters", "Tampilkan karakter"),
    ("tray.mute", "Mute", "Bisukan"),
    ("tray.pause", "Pause reminders", "Jeda pengingat"),
    ("tray.snooze", "Snooze reminders", "Tunda pengingat"),
    ("tray.snooze_30", "30 minutes", "30 menit"),
    ("tray.snooze_60", "1 hour", "1 jam"),
    ("tray.snooze_120", "2 hours", "2 jam"),
    ("tray.snooze_off", "Resume now", "Lanjutkan sekarang"),
    (
        "tray.hotkey_conflict",
        "Hotkey conflict — open settings",
        "Hotkey bentrok — buka pengaturan",
    ),
    ("tray.quit", "Quit DeskPal", "Keluar dari DeskPal"),
    (
        "hotkey.conflict",
        "Shortcut {accel} is used by another app.",
        "Shortcut {accel} dipakai aplikasi lain.",
    ),
    (
        "hotkey.conflict_fallback",
        "Try {fallback} in Settings → Hotkeys.",
        "Coba {fallback} di Settings → Hotkeys.",
    ),
];

/// Never panics; an unknown key yields `"?"`.
pub fn text(locale: Locale, key: &str) -> &'static str {
    match TABLE.iter().find(|(k, _, _)| *k == key) {
        Some((_, en, id)) => match locale {
            Locale::Id if !id.is_empty() => id,
            _ => en,
        },
        None => "?",
    }
}

/// Replaces each `{name}` with its value.
pub fn fill(template: &str, vars: &[(&str, &str)]) -> String {
    vars.iter().fold(template.to_string(), |s, (k, v)| {
        s.replace(&format!("{{{k}}}"), v)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_has_en_and_id() {
        for (key, en, id) in TABLE {
            assert!(!en.is_empty() && !id.is_empty(), "{key}");
            assert_ne!(text(Locale::En, key), "?");
            assert_eq!(text(Locale::Id, key), *id);
        }
    }

    #[test]
    fn unknown_key_does_not_panic() {
        assert_eq!(text(Locale::Id, "nope.nothing"), "?");
        assert_eq!(text(Locale::En, ""), "?");
    }

    #[test]
    fn fill_replaces_vars() {
        assert_eq!(
            fill("a {x} b {y} {x}", &[("x", "1"), ("y", "2")]),
            "a 1 b 2 1"
        );
        assert_eq!(fill("{z}", &[]), "{z}");
    }
}
