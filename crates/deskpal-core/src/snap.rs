//! Snapping a dropped character onto the nearest window top (or the screen bottom).

use serde::{Deserialize, Serialize};
use specta::Type;

pub const SNAP_THRESHOLD: f64 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Returns the snapped top-left position, in the coordinate space of the inputs.
pub fn snap(char_box: Rect, windows: &[Rect], screen: Rect) -> Option<(f64, f64)> {
    let feet = char_box.y + char_box.h;
    let cx = char_box.x + char_box.w / 2.0;
    windows
        .iter()
        .filter(|w| cx >= w.x && cx <= w.x + w.w)
        .map(|w| w.y)
        .chain(std::iter::once(screen.y + screen.h))
        .filter(|edge| (edge - feet).abs() <= SNAP_THRESHOLD)
        .min_by(|a, b| (a - feet).abs().total_cmp(&(b - feet).abs()))
        .map(|edge| (char_box.x, edge - char_box.h))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 1920.0,
        h: 1032.0,
    };
    fn ch(y: f64) -> Rect {
        Rect {
            x: 100.0,
            y,
            w: 50.0,
            h: 50.0,
        }
    }
    fn win(y: f64, x: f64) -> Rect {
        Rect {
            x,
            y,
            w: 400.0,
            h: 300.0,
        }
    }

    #[test]
    fn snaps_to_window_top_within_threshold() {
        assert_eq!(
            snap(ch(440.0), &[win(500.0, 0.0)], SCREEN),
            Some((100.0, 450.0))
        );
    }

    #[test]
    fn ignores_window_when_center_outside() {
        assert_eq!(snap(ch(440.0), &[win(500.0, 500.0)], SCREEN), None);
    }

    #[test]
    fn prefers_nearest_edge() {
        let ws = [win(510.0, 0.0), win(495.0, 0.0)];
        assert_eq!(snap(ch(440.0), &ws, SCREEN), Some((100.0, 445.0)));
    }

    #[test]
    fn snaps_to_screen_bottom() {
        assert_eq!(snap(ch(970.0), &[], SCREEN), Some((100.0, 982.0)));
    }
}
