//! 1:1 port of `packages/app/src/shell/titlebar/history.ts`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MAX_TITLEBAR_HISTORY: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TitlebarAction {
    Back,
    Forward,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HistoryLocation {
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<Value>,
}

impl HistoryLocation {
    pub fn url(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            state: None,
        }
    }

    pub fn with_state(url: impl Into<String>, state: Value) -> Self {
        Self {
            url: url.into(),
            state: Some(state),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TitlebarHistory {
    pub stack: Vec<HistoryLocation>,
    pub index: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<TitlebarAction>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrimmedHistory {
    pub stack: Vec<HistoryLocation>,
    pub index: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HistoryNavigation {
    pub state: TitlebarHistory,
    pub to: HistoryLocation,
}

fn is_settings_path(url: &str) -> bool {
    let base = url.split(['?', '#']).next().unwrap_or("");
    base == "/settings"
}

pub fn apply_path(
    state: &TitlebarHistory,
    current: HistoryLocation,
    max: usize,
) -> TitlebarHistory {
    if state.stack.is_empty() {
        let stack = if current.url == "/" {
            vec![current]
        } else {
            vec![HistoryLocation::url("/"), current]
        };
        let index = stack.len() - 1;
        return TitlebarHistory {
            stack,
            index,
            action: None,
        };
    }

    let active = &state.stack[state.index];
    let same_url = current.url == active.url;

    if same_url || (is_settings_path(&current.url) && is_settings_path(&active.url)) {
        if same_url && state.action.is_none() && current.state == active.state {
            return state.clone();
        }
        let mut stack = state.stack.clone();
        stack[state.index] = current;
        return TitlebarHistory {
            stack,
            index: state.index,
            action: None,
        };
    }

    if state.action.is_some() {
        return TitlebarHistory {
            stack: state.stack.clone(),
            index: state.index,
            action: None,
        };
    }

    push_path(state, current, max)
}

pub fn push_path(state: &TitlebarHistory, path: HistoryLocation, max: usize) -> TitlebarHistory {
    let end = (state.index + 1).min(state.stack.len());
    let mut stack = state.stack[..end].to_vec();
    stack.push(path);
    let next_index = stack.len() - 1;
    let next = trim_history(stack, next_index, max);
    TitlebarHistory {
        stack: next.stack,
        index: next.index,
        action: None,
    }
}

pub fn trim_history(stack: Vec<HistoryLocation>, index: usize, max: usize) -> TrimmedHistory {
    if stack.len() <= max {
        return TrimmedHistory { stack, index };
    }
    let cut = stack.len() - max;
    TrimmedHistory {
        stack: stack.into_iter().skip(cut).collect(),
        index: index.saturating_sub(cut),
    }
}

pub fn back_path(state: &TitlebarHistory) -> Option<HistoryNavigation> {
    if state.index == 0 {
        return None;
    }
    let index = state.index - 1;
    let to = state.stack.get(index)?.clone();
    Some(HistoryNavigation {
        state: TitlebarHistory {
            stack: state.stack.clone(),
            index,
            action: Some(TitlebarAction::Back),
        },
        to,
    })
}

pub fn forward_path(state: &TitlebarHistory) -> Option<HistoryNavigation> {
    if state.stack.is_empty() || state.index >= state.stack.len() - 1 {
        return None;
    }
    let index = state.index + 1;
    let to = state.stack.get(index)?.clone();
    Some(HistoryNavigation {
        state: TitlebarHistory {
            stack: state.stack.clone(),
            index,
            action: Some(TitlebarAction::Forward),
        },
        to,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn history() -> TitlebarHistory {
        TitlebarHistory {
            stack: Vec::new(),
            index: 0,
            action: None,
        }
    }

    fn urls(state: &TitlebarHistory) -> Vec<&str> {
        state.stack.iter().map(|entry| entry.url.as_str()).collect()
    }

    #[test]
    fn trims_to_the_maximum_and_keeps_back_and_forward_indexes_correct() {
        let state = ["/", "/a", "/b", "/c"]
            .into_iter()
            .fold(history(), |current, url| {
                apply_path(&current, HistoryLocation::url(url), 3)
            });

        assert_eq!(urls(&state), vec!["/a", "/b", "/c"]);
        assert_eq!(state.index, 2);

        let back = back_path(&state).unwrap();
        assert_eq!(back.to.url, "/b");
        assert_eq!(back.state.index, 1);

        let after_back = apply_path(&back.state, back.to, 3);
        assert_eq!(urls(&after_back), vec!["/a", "/b", "/c"]);
        assert_eq!(after_back.index, 1);

        let forward = forward_path(&after_back).unwrap();
        assert_eq!(forward.to.url, "/c");
        assert_eq!(forward.state.index, 2);

        let after_forward = apply_path(&forward.state, forward.to, 3);
        assert_eq!(urls(&after_forward), vec!["/a", "/b", "/c"]);
        assert_eq!(after_forward.index, 2);
    }

    #[test]
    fn action_driven_navigation_does_not_push_duplicate_history_entries() {
        let state = TitlebarHistory {
            stack: vec![
                HistoryLocation::url("/"),
                HistoryLocation::url("/a"),
                HistoryLocation::url("/b"),
            ],
            index: 2,
            action: None,
        };

        let back = back_path(&state).unwrap();
        assert_eq!(back.to.url, "/a");

        let next = apply_path(&back.state, back.to, 10);
        assert_eq!(urls(&next), vec!["/", "/a", "/b"]);
        assert_eq!(next.index, 1);
        assert_eq!(next.action, None);
    }

    #[test]
    fn settings_visits_retain_their_own_route_state() {
        let first = HistoryLocation::with_state(
            "/settings",
            json!({ "settings": { "type": "draft", "draftID": "a" } }),
        );
        let second = HistoryLocation::with_state(
            "/settings",
            json!({ "settings": { "type": "draft", "draftID": "b" } }),
        );
        let s1 = apply_path(&history(), first.clone(), MAX_TITLEBAR_HISTORY);
        let s2 = apply_path(&s1, HistoryLocation::url("/b"), MAX_TITLEBAR_HISTORY);
        let state = apply_path(&s2, second.clone(), MAX_TITLEBAR_HISTORY);

        let back = back_path(&state).unwrap();
        let after_back = apply_path(&back.state, back.to, MAX_TITLEBAR_HISTORY);
        let previous = back_path(&after_back).unwrap();
        assert_eq!(previous.to, first);
        assert_eq!(forward_path(&after_back).map(|n| n.to), Some(second));
    }

    #[test]
    fn settings_pages_and_settings_state_replace_one_history_entry() {
        let initial = apply_path(
            &history(),
            HistoryLocation::with_state("/settings", json!({ "tab": "general" })),
            MAX_TITLEBAR_HISTORY,
        );
        let updated = apply_path(
            &initial,
            HistoryLocation::with_state("/settings", json!({ "tab": "models" })),
            MAX_TITLEBAR_HISTORY,
        );
        assert_eq!(updated.stack.len(), 2);
        let back = back_path(&updated).unwrap();
        assert_eq!(back.to.url, "/");
        let after_back = apply_path(&back.state, back.to, MAX_TITLEBAR_HISTORY);
        assert_eq!(
            forward_path(&after_back).and_then(|n| n.to.state),
            Some(json!({ "tab": "models" })),
        );

        let s1 = apply_path(
            &history(),
            HistoryLocation::url("/settings"),
            MAX_TITLEBAR_HISTORY,
        );
        let models = apply_path(
            &s1,
            HistoryLocation::url("/settings?tab=models"),
            MAX_TITLEBAR_HISTORY,
        );
        let project = apply_path(
            &models,
            HistoryLocation::url("/settings?server=local&project=%2Fwork&tab=extensions"),
            MAX_TITLEBAR_HISTORY,
        );
        assert_eq!(
            urls(&project),
            vec!["/", "/settings?server=local&project=%2Fwork&tab=extensions"],
        );
        assert_eq!(back_path(&project).map(|n| n.to.url), Some("/".to_string()));
    }
}
