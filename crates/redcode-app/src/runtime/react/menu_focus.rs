//! 1:1 port of `packages/app/src/runtime/react/menu-focus.ts`.
//!
//! Headless keyboard navigation rules keeping ArrowUp/ArrowDown/Home/End focus
//! inside the active menu (including portalled submenus).

/// One button row inside a menu container.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuRow {
    pub id: String,
    pub disabled: bool,
}

impl MenuRow {
    pub fn enabled(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            disabled: false,
        }
    }

    pub fn disabled(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            disabled: true,
        }
    }
}

/// Headless representation of a `KeyboardEvent<HTMLDivElement>` dispatched on a menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuFocusEvent<'a> {
    /// Keyboard event key string (`"ArrowDown"`, `"ArrowUp"`, `"Home"`, `"End"`, etc.).
    pub key: &'a str,
    /// Identifier of `event.target`.
    pub target_id: &'a str,
    /// Whether `event.target instanceof HTMLInputElement`.
    pub target_is_input: bool,
    /// Identifier of `event.target.closest('[role="menu"]')`, if any.
    pub target_closest_menu_id: Option<&'a str>,
    /// Identifier of `event.currentTarget`.
    pub current_menu_id: &'a str,
    /// Button rows inside `event.currentTarget` in DOM order.
    pub rows: &'a [MenuRow],
}

/// Resulting focus and event-handling decision from [`move_menu_focus`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MenuFocusOutcome {
    /// Identifier of the enabled row to focus, or `None` when the event is ignored.
    pub focus_id: Option<String>,
    pub default_prevented: bool,
    pub propagation_stopped: bool,
}

/// Keep arrow navigation inside the active menu, including portalled submenus.
pub fn move_menu_focus(event: &MenuFocusEvent<'_>) -> MenuFocusOutcome {
    if !matches!(event.key, "ArrowDown" | "ArrowUp" | "Home" | "End") {
        return MenuFocusOutcome::default();
    }
    if event.target_closest_menu_id != Some(event.current_menu_id) {
        return MenuFocusOutcome::default();
    }
    if event.target_is_input && matches!(event.key, "Home" | "End") {
        return MenuFocusOutcome::default();
    }

    let enabled_rows: Vec<&MenuRow> = event.rows.iter().filter(|row| !row.disabled).collect();
    if enabled_rows.is_empty() {
        return MenuFocusOutcome::default();
    }

    let index = enabled_rows
        .iter()
        .position(|row| row.id == event.target_id);
    let len = enabled_rows.len();
    let next = match event.key {
        "Home" => 0,
        "End" => len - 1,
        "ArrowDown" => match index {
            None => 0,
            Some(i) => (i + 1) % len,
        },
        "ArrowUp" => match index {
            None => len - 1,
            Some(i) => (i + len - 1) % len,
        },
        _ => unreachable!(),
    };

    MenuFocusOutcome {
        focus_id: Some(enabled_rows[next].id.clone()),
        default_prevented: true,
        propagation_stopped: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<MenuRow> {
        vec![
            MenuRow::enabled("first"),
            MenuRow::disabled("skipped"),
            MenuRow::enabled("middle"),
            MenuRow::enabled("last"),
        ]
    }

    fn event<'a>(key: &'a str, target_id: &'a str, rows: &'a [MenuRow]) -> MenuFocusEvent<'a> {
        MenuFocusEvent {
            key,
            target_id,
            target_is_input: false,
            target_closest_menu_id: Some("menu-1"),
            current_menu_id: "menu-1",
            rows,
        }
    }

    #[test]
    fn moves_and_wraps_across_enabled_rows_skipping_disabled_ones() {
        let list = rows();

        let down = move_menu_focus(&event("ArrowDown", "first", &list));
        assert_eq!(down.focus_id.as_deref(), Some("middle"));
        assert!(down.default_prevented);
        assert!(down.propagation_stopped);

        let wrap_down = move_menu_focus(&event("ArrowDown", "last", &list));
        assert_eq!(wrap_down.focus_id.as_deref(), Some("first"));

        let wrap_up = move_menu_focus(&event("ArrowUp", "first", &list));
        assert_eq!(wrap_up.focus_id.as_deref(), Some("last"));

        assert_eq!(
            move_menu_focus(&event("Home", "middle", &list))
                .focus_id
                .as_deref(),
            Some("first")
        );
        assert_eq!(
            move_menu_focus(&event("End", "first", &list))
                .focus_id
                .as_deref(),
            Some("last")
        );
    }

    #[test]
    fn ignores_non_navigation_keys_nested_submenus_and_empty_enabled_lists() {
        let list = rows();

        // Non-navigation key
        assert_eq!(
            move_menu_focus(&event("Enter", "first", &list)),
            MenuFocusOutcome::default()
        );

        // Target belongs to a portalled/nested submenu rather than current_menu_id
        let mut submenu_event = event("ArrowDown", "first", &list);
        submenu_event.target_closest_menu_id = Some("submenu-2");
        assert_eq!(move_menu_focus(&submenu_event), MenuFocusOutcome::default());

        // No enabled buttons
        let disabled_only = vec![MenuRow::disabled("a"), MenuRow::disabled("b")];
        assert_eq!(
            move_menu_focus(&event("ArrowDown", "a", &disabled_only)),
            MenuFocusOutcome::default()
        );
    }

    #[test]
    fn lets_inputs_keep_home_end_while_arrows_enter_menu_rows() {
        let list = rows();

        let mut input_home = event("Home", "search-input", &list);
        input_home.target_is_input = true;
        assert_eq!(move_menu_focus(&input_home), MenuFocusOutcome::default());

        let mut input_end = event("End", "search-input", &list);
        input_end.target_is_input = true;
        assert_eq!(move_menu_focus(&input_end), MenuFocusOutcome::default());

        let mut input_down = event("ArrowDown", "search-input", &list);
        input_down.target_is_input = true;
        assert_eq!(
            move_menu_focus(&input_down).focus_id.as_deref(),
            Some("first")
        );

        let mut input_up = event("ArrowUp", "search-input", &list);
        input_up.target_is_input = true;
        assert_eq!(
            move_menu_focus(&input_up).focus_id.as_deref(),
            Some("last")
        );
    }
}
