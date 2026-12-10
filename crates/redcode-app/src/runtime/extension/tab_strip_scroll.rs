//! 1:1 port of `packages/app/src/runtime/extension/tab-strip-scroll.ts`.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TabStripScrollInput {
    pub prev_scroll_width: f64,
    pub scroll_width: f64,
    pub client_width: f64,
    pub prev_lead_open: bool,
    pub lead_open: bool,
}

/// A tab that opens at the lead of the strip scrolls to the start; other new tabs scroll to the end.
pub fn next_tab_strip_scroll_left(input: TabStripScrollInput) -> Option<f64> {
    if input.scroll_width <= input.prev_scroll_width {
        return None;
    }

    if !input.prev_lead_open && input.lead_open {
        return Some(0.0);
    }

    if input.scroll_width <= input.client_width {
        return None;
    }

    Some(input.scroll_width - input.client_width)
}

/// Stateful scroll tracker corresponding to the DOM listener in `createTabStripScroll`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TabStripScrollController {
    prev_scroll_width: f64,
    prev_lead_open: bool,
}

impl TabStripScrollController {
    pub fn new(initial_scroll_width: f64, initial_lead_open: bool) -> Self {
        Self {
            prev_scroll_width: initial_scroll_width,
            prev_lead_open: initial_lead_open,
        }
    }

    /// Evaluates the next target `scroll_left` and updates tracked previous dimensions.
    pub fn update(&mut self, scroll_width: f64, client_width: f64, lead_open: bool) -> Option<f64> {
        let left = next_tab_strip_scroll_left(TabStripScrollInput {
            prev_scroll_width: self.prev_scroll_width,
            scroll_width,
            client_width,
            prev_lead_open: self.prev_lead_open,
            lead_open,
        });
        self.prev_scroll_width = scroll_width;
        self.prev_lead_open = lead_open;
        left
    }

    /// Translates vertical wheel events into horizontal scroll delta (`±50.0`), matching `onWheel`.
    pub fn wheel_delta(delta_x: f64, delta_y: f64) -> Option<f64> {
        if delta_y.abs() <= delta_x.abs() {
            return None;
        }
        Some(if delta_y > 0.0 { 50.0 } else { -50.0 })
    }
}

pub fn create_tab_strip_scroll(
    initial_scroll_width: f64,
    initial_lead_open: bool,
) -> TabStripScrollController {
    TabStripScrollController::new(initial_scroll_width, initial_lead_open)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn does_not_scroll_when_width_shrinks() {
        let left = next_tab_strip_scroll_left(TabStripScrollInput {
            prev_scroll_width: 500.0,
            scroll_width: 420.0,
            client_width: 300.0,
            prev_lead_open: false,
            lead_open: false,
        });
        assert_eq!(left, None);
    }

    #[test]
    fn scrolls_to_start_when_a_leading_tab_opens() {
        let left = next_tab_strip_scroll_left(TabStripScrollInput {
            prev_scroll_width: 400.0,
            scroll_width: 500.0,
            client_width: 320.0,
            prev_lead_open: false,
            lead_open: true,
        });
        assert_eq!(left, Some(0.0));
    }

    #[test]
    fn scrolls_to_right_edge_for_new_tabs() {
        let left = next_tab_strip_scroll_left(TabStripScrollInput {
            prev_scroll_width: 500.0,
            scroll_width: 780.0,
            client_width: 300.0,
            prev_lead_open: true,
            lead_open: true,
        });
        assert_eq!(left, Some(480.0));
    }
}
