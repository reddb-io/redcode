//! 1:1 port of `packages/app/src/runtime/extension/workbench-model.ts`.
//!
//! The workbench: the right column of a session split into a top and a bottom group of panel tabs.
//! Pure state transitions; the side region applies them to the tabs extensions list and the dock.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WorkbenchGroup {
    Top,
    Bottom,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkbenchState {
    /// Tabs placed in the group that is not their home group, by panel key.
    pub placed: BTreeMap<String, WorkbenchGroup>,
    /// The selected tab of the top group.
    pub top: Option<String>,
    /// The selected tab of the bottom group.
    pub bottom: Option<String>,
    /// The top group's share of the column height while both groups show.
    pub ratio: f64,
    /// The group that fills the column while the other stays mounted out of sight.
    pub maximized: Option<WorkbenchGroup>,
    /// The column takes the whole session area; the conversation hides.
    pub expanded: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorkbenchRatioBounds {
    pub min: f64,
    pub max: f64,
    pub initial: f64,
}

pub const WORKBENCH_RATIO: WorkbenchRatioBounds = WorkbenchRatioBounds {
    min: 0.15,
    max: 0.85,
    initial: 0.55,
};

/// The smallest height either group keeps while the divider moves.
pub const WORKBENCH_GROUP_MIN_HEIGHT: f64 = 120.0;

pub fn workbench_initial() -> WorkbenchState {
    WorkbenchState {
        placed: BTreeMap::new(),
        top: None,
        bottom: None,
        ratio: WORKBENCH_RATIO.initial,
        maximized: None,
        expanded: false,
    }
}

impl Default for WorkbenchState {
    fn default() -> Self {
        workbench_initial()
    }
}

pub const fn other_group(group: WorkbenchGroup) -> WorkbenchGroup {
    match group {
        WorkbenchGroup::Top => WorkbenchGroup::Bottom,
        WorkbenchGroup::Bottom => WorkbenchGroup::Top,
    }
}

pub fn group_of(state: &WorkbenchState, key: &str, home: WorkbenchGroup) -> WorkbenchGroup {
    state.placed.get(key).copied().unwrap_or(home)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArrangedWorkbench {
    pub top: Vec<String>,
    pub bottom: Vec<String>,
}

/// Splits the open keys, in strip order, into the two groups. `home` names the group a key starts in.
pub fn arrange<F>(keys: &[&str], state: &WorkbenchState, home: F) -> ArrangedWorkbench
where
    F: Fn(&str) -> WorkbenchGroup,
{
    let mut top = Vec::new();
    let mut bottom = Vec::new();
    for &key in keys {
        match group_of(state, key, home(key)) {
            WorkbenchGroup::Top => top.push(key.to_owned()),
            WorkbenchGroup::Bottom => bottom.push(key.to_owned()),
        }
    }
    ArrangedWorkbench { top, bottom }
}

/// The group's selection: the stored tab while the group lists it, otherwise the first fallback the group lists.
pub fn pick<'a>(keys: &[&'a str], stored: Option<&'a str>, fallback: &[&'a str]) -> Option<&'a str> {
    if let Some(stored) = stored
        && keys.contains(&stored)
    {
        return Some(stored);
    }
    fallback.iter().copied().find(|key| keys.contains(key))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkbenchHas {
    pub top: bool,
    pub bottom: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkbenchShown {
    pub top: bool,
    pub bottom: bool,
    pub split: bool,
}

/// The groups on screen: a group with content, unless the other one is maximized and has content too.
pub fn shown(has: WorkbenchHas, maximized: Option<WorkbenchGroup>) -> WorkbenchShown {
    WorkbenchShown {
        top: has.top && (maximized != Some(WorkbenchGroup::Bottom) || !has.bottom),
        bottom: has.bottom && (maximized != Some(WorkbenchGroup::Top) || !has.top),
        split: has.top && has.bottom && maximized.is_none(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompanionEntry<'a> {
    pub key: &'a str,
    pub group: Option<&'a str>,
}

/// Keys that render together move together: every entry sharing the moved entry's render group.
pub fn companions<'a>(entries: &[CompanionEntry<'a>], key: &'a str) -> Vec<&'a str> {
    let group = entries
        .iter()
        .find(|entry| entry.key == key)
        .and_then(|entry| entry.group);
    let Some(group) = group else {
        return vec![key];
    };
    entries
        .iter()
        .filter(|entry| entry.group == Some(group))
        .map(|entry| entry.key)
        .collect()
}

/// Moves keys to a group and selects the first there. A move restores a maximized group so both stay reachable.
pub fn move_tabs<F>(
    state: &WorkbenchState,
    keys: &[&str],
    to: WorkbenchGroup,
    home: F,
) -> WorkbenchState
where
    F: Fn(&str) -> WorkbenchGroup,
{
    if keys.is_empty() {
        return state.clone();
    }

    let mut placed: BTreeMap<String, WorkbenchGroup> = state
        .placed
        .iter()
        .filter(|(k, _)| !keys.contains(&k.as_str()))
        .map(|(k, &v)| (k.clone(), v))
        .collect();

    for &key in keys {
        if home(key) != to {
            placed.insert(key.to_owned(), to);
        }
    }

    let mut next = WorkbenchState {
        placed,
        top: state.top.clone(),
        bottom: state.bottom.clone(),
        ratio: state.ratio,
        maximized: None,
        expanded: state.expanded,
    };
    match to {
        WorkbenchGroup::Top => next.top = Some(keys[0].to_owned()),
        WorkbenchGroup::Bottom => next.bottom = Some(keys[0].to_owned()),
    }
    next
}

pub fn select(state: &WorkbenchState, group: WorkbenchGroup, key: &str) -> WorkbenchState {
    let current = match group {
        WorkbenchGroup::Top => state.top.as_deref(),
        WorkbenchGroup::Bottom => state.bottom.as_deref(),
    };
    if current == Some(key) {
        return state.clone();
    }
    let mut next = state.clone();
    match group {
        WorkbenchGroup::Top => next.top = Some(key.to_owned()),
        WorkbenchGroup::Bottom => next.bottom = Some(key.to_owned()),
    }
    next
}

pub fn toggle_maximized(state: &WorkbenchState, group: WorkbenchGroup) -> WorkbenchState {
    let mut next = state.clone();
    next.maximized = if state.maximized == Some(group) {
        None
    } else {
        Some(group)
    };
    next
}

pub fn toggle_expanded(state: &WorkbenchState) -> WorkbenchState {
    let mut next = state.clone();
    next.expanded = !state.expanded;
    next
}

/// Undoes one level of focus, the widest first: full width, then a maximized group.
pub fn restore(state: &WorkbenchState) -> WorkbenchState {
    if state.expanded {
        let mut next = state.clone();
        next.expanded = false;
        return next;
    }
    if state.maximized.is_some() {
        let mut next = state.clone();
        next.maximized = None;
        return next;
    }
    state.clone()
}

/// Clamps the divider so both groups keep their minimum height in a column `height` pixels tall.
pub fn clamp_ratio(ratio: f64, height: Option<f64>) -> f64 {
    let floor = match height {
        Some(h) if h > 0.0 => (WORKBENCH_GROUP_MIN_HEIGHT / h).min(0.5),
        _ => 0.0,
    };
    let min = WORKBENCH_RATIO.min.max(floor);
    let max = WORKBENCH_RATIO.max.min(1.0 - floor);
    ratio.max(min).min(max)
}

pub fn resize(state: &WorkbenchState, ratio: f64, height: Option<f64>) -> WorkbenchState {
    let mut next = state.clone();
    next.ratio = clamp_ratio(ratio, height);
    next
}

pub struct AdoptInput<'a, F> {
    pub before: &'a [&'a str],
    pub after: &'a [&'a str],
    pub target: WorkbenchGroup,
    pub home: F,
}

/// Places keys that appeared since `before` in `target` and selects the first: a launcher run from one group opens
/// its tab there.
pub fn adopt<F>(state: &WorkbenchState, input: AdoptInput<'_, F>) -> WorkbenchState
where
    F: Fn(&str) -> WorkbenchGroup,
{
    let added: Vec<&str> = input
        .after
        .iter()
        .copied()
        .filter(|key| !input.before.contains(key))
        .collect();
    move_tabs(state, &added, input.target, input.home)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOCK: &str = "terminal:main";

    fn home(key: &str) -> WorkbenchGroup {
        if key == DOCK {
            WorkbenchGroup::Bottom
        } else {
            WorkbenchGroup::Top
        }
    }

    #[test]
    fn arrange_side_tabs_start_on_top_and_the_dock_below() {
        let groups = arrange(
            &["review:changes", "context:main", DOCK],
            &workbench_initial(),
            home,
        );
        assert_eq!(
            groups,
            ArrangedWorkbench {
                top: vec!["review:changes".to_owned(), "context:main".to_owned()],
                bottom: vec![DOCK.to_owned()],
            }
        );
    }

    #[test]
    fn arrange_placed_keys_keep_strip_order_inside_their_group() {
        let state = move_tabs(
            &workbench_initial(),
            &["file://a.ts", "file://b.ts"],
            WorkbenchGroup::Bottom,
            home,
        );
        let groups = arrange(
            &["review:changes", "file://a.ts", DOCK, "file://b.ts"],
            &state,
            home,
        );
        assert_eq!(
            groups,
            ArrangedWorkbench {
                top: vec!["review:changes".to_owned()],
                bottom: vec![
                    "file://a.ts".to_owned(),
                    DOCK.to_owned(),
                    "file://b.ts".to_owned()
                ],
            }
        );
    }

    #[test]
    fn move_selects_moved_tab_in_new_group_and_restores_maximized_group() {
        let state = move_tabs(
            &toggle_maximized(&workbench_initial(), WorkbenchGroup::Top),
            &["review:changes"],
            WorkbenchGroup::Bottom,
            home,
        );
        let mut expected = BTreeMap::new();
        expected.insert("review:changes".to_owned(), WorkbenchGroup::Bottom);
        assert_eq!(state.placed, expected);
        assert_eq!(state.bottom.as_deref(), Some("review:changes"));
        assert_eq!(state.maximized, None);
    }

    #[test]
    fn move_back_home_drops_placement() {
        let down = move_tabs(
            &workbench_initial(),
            &["review:changes"],
            WorkbenchGroup::Bottom,
            home,
        );
        let up = move_tabs(&down, &["review:changes"], WorkbenchGroup::Top, home);
        assert!(up.placed.is_empty());
        assert_eq!(up.top.as_deref(), Some("review:changes"));
    }

    #[test]
    fn move_dock_can_move_to_top_group() {
        let state = move_tabs(&workbench_initial(), &[DOCK], WorkbenchGroup::Top, home);
        assert_eq!(
            arrange(&["review:changes", DOCK], &state, home),
            ArrangedWorkbench {
                top: vec!["review:changes".to_owned(), DOCK.to_owned()],
                bottom: vec![],
            }
        );
    }

    #[test]
    fn move_empty_changes_nothing() {
        let initial = workbench_initial();
        assert_eq!(move_tabs(&initial, &[], WorkbenchGroup::Bottom, home), initial);
    }

    #[test]
    fn companions_tabs_sharing_a_render_move_together() {
        let entries = [
            CompanionEntry {
                key: "browser:a",
                group: Some("browser"),
            },
            CompanionEntry {
                key: "review:changes",
                group: None,
            },
            CompanionEntry {
                key: "browser:b",
                group: Some("browser"),
            },
        ];
        assert_eq!(companions(&entries, "browser:b"), vec!["browser:a", "browser:b"]);
        assert_eq!(companions(&entries, "review:changes"), vec!["review:changes"]);
    }

    #[test]
    fn pick_keeps_stored_selection_while_group_lists_it() {
        assert_eq!(pick(&["a", "b"], Some("b"), &["a"]), Some("b"));
    }

    #[test]
    fn pick_falls_back_to_first_fallback_the_group_lists() {
        assert_eq!(pick(&["a", "b"], Some("gone"), &["x", "b", "a"]), Some("b"));
        assert_eq!(pick(&["a"], None, &["x"]), None);
    }

    #[test]
    fn shown_both_groups_split_column() {
        assert_eq!(
            shown(WorkbenchHas { top: true, bottom: true }, None),
            WorkbenchShown {
                top: true,
                bottom: true,
                split: true,
            }
        );
    }

    #[test]
    fn shown_maximized_group_hides_other() {
        assert_eq!(
            shown(
                WorkbenchHas { top: true, bottom: true },
                Some(WorkbenchGroup::Bottom)
            ),
            WorkbenchShown {
                top: false,
                bottom: true,
                split: false,
            }
        );
    }

    #[test]
    fn shown_maximizing_empty_group_keeps_other_on_screen() {
        assert_eq!(
            shown(
                WorkbenchHas {
                    top: true,
                    bottom: false,
                },
                Some(WorkbenchGroup::Bottom)
            ),
            WorkbenchShown {
                top: true,
                bottom: false,
                split: false,
            }
        );
    }

    #[test]
    fn restore_undoes_full_width_before_maximized_group() {
        let initial = workbench_initial();
        let state = toggle_expanded(&toggle_maximized(&initial, WorkbenchGroup::Top));
        let once = restore(&state);
        assert!(!once.expanded);
        assert_eq!(once.maximized, Some(WorkbenchGroup::Top));
        assert_eq!(restore(&once).maximized, None);
        assert_eq!(restore(&initial), initial);
    }

    #[test]
    fn toggle_maximized_same_control_toggles_back() {
        let initial = workbench_initial();
        let toggled = toggle_maximized(
            &toggle_maximized(&initial, WorkbenchGroup::Bottom),
            WorkbenchGroup::Bottom,
        );
        assert_eq!(toggled.maximized, None);
    }

    #[test]
    fn resize_clamps_divider_to_ratio_bounds() {
        let initial = workbench_initial();
        assert_eq!(resize(&initial, 0.01, None).ratio, WORKBENCH_RATIO.min);
        assert_eq!(resize(&initial, 0.99, None).ratio, WORKBENCH_RATIO.max);
    }

    #[test]
    fn resize_keeps_minimum_group_height_in_short_column() {
        assert!((clamp_ratio(0.1, Some(400.0)) - 0.3).abs() < 1e-12);
        assert!((clamp_ratio(0.9, Some(400.0)) - 0.7).abs() < 1e-12);
        assert!((clamp_ratio(0.9, Some(200.0)) - 0.5).abs() < 1e-12);
    }

    #[test]
    fn select_stores_a_groups_selection() {
        let initial = workbench_initial();
        assert_eq!(
            select(&initial, WorkbenchGroup::Bottom, DOCK).bottom.as_deref(),
            Some(DOCK)
        );
        assert_eq!(select(&initial, WorkbenchGroup::Top, "a").bottom, None);
    }

    #[test]
    fn adopt_tab_opened_from_groups_launcher_lands_in_that_group() {
        let state = adopt(
            &workbench_initial(),
            AdoptInput {
                before: &["review:changes"],
                after: &["review:changes", "file://a.ts"],
                target: WorkbenchGroup::Bottom,
                home,
            },
        );
        let mut expected = BTreeMap::new();
        expected.insert("file://a.ts".to_owned(), WorkbenchGroup::Bottom);
        assert_eq!(state.placed, expected);
        assert_eq!(state.bottom.as_deref(), Some("file://a.ts"));
    }
}
