//! 1:1 port of `packages/app/src/session/session-panel-width.ts`.

/// Minimum chat panel width in pixels.
pub const SESSION_PANEL_WIDTH_MIN: f64 = 450.0;

const REVIEW_PANE_WIDTH_MIN: f64 = 480.0;
const REVIEW_PANE_WIDTH_MIN_SPLIT: f64 = 800.0;

pub fn session_panel_width_max(available: f64, split: bool) -> f64 {
    let pane = if split {
        REVIEW_PANE_WIDTH_MIN_SPLIT
    } else {
        REVIEW_PANE_WIDTH_MIN
    };
    SESSION_PANEL_WIDTH_MIN.max(available - pane)
}

/// Leaves the stored width untouched until `available` is measured.
pub fn clamp_session_panel_width(width: f64, available: Option<f64>, split: bool) -> f64 {
    match available {
        None => width,
        Some(avail) => width.min(session_panel_width_max(avail, split)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_session_panel_width_against_review_pane_minimums() {
        let cases = [
            (800.0, Some(1700.0), false, 800.0),
            (1600.0, Some(1700.0), false, 1220.0),
            (1600.0, Some(1700.0), true, 900.0),
            (3440.0, Some(3440.0), false, 2960.0),
            (1600.0, Some(700.0), true, 450.0),
            (1600.0, Some(0.0), false, 450.0),
            (1600.0, None, false, 1600.0),
        ];
        for (width, available, split, expected) in cases {
            assert_eq!(clamp_session_panel_width(width, available, split), expected);
        }
    }
}
