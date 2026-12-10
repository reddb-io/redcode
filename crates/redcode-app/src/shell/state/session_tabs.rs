//! 1:1 port of `packages/app/src/shell/state/session-tabs.ts`.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTabs {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active: Option<String>,
    pub all: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTabState {
    pub tabs: SessionTabs,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
}

/// A launcher tab (e.g. the file browser) stays replaceable by the next preview even after reload.
fn session_tab_preview<'a>(
    current: &'a SessionTabState,
    launchers: &HashSet<&str>,
) -> Option<&'a str> {
    current.preview.as_deref().or_else(|| {
        current
            .tabs
            .all
            .iter()
            .map(String::as_str)
            .find(|tab| launchers.contains(tab))
    })
}

pub fn preview_session_tab(
    current: &SessionTabState,
    tab: &str,
    launchers: &HashSet<&str>,
) -> SessionTabState {
    let preview = session_tab_preview(current, launchers);
    let preview_index = preview.and_then(|p| current.tabs.all.iter().position(|t| t == p));
    let existing_index = current.tabs.all.iter().position(|t| t == tab);

    if existing_index.is_some() {
        if preview_index.is_none() || preview == Some(tab) {
            return SessionTabState {
                tabs: SessionTabs {
                    all: current.tabs.all.clone(),
                    active: Some(tab.to_owned()),
                },
                preview: if preview == Some(tab) {
                    Some(tab.to_owned())
                } else {
                    None
                },
            };
        }
        return SessionTabState {
            tabs: SessionTabs {
                all: current
                    .tabs
                    .all
                    .iter()
                    .filter(|item| Some(item.as_str()) != preview)
                    .cloned()
                    .collect(),
                active: Some(tab.to_owned()),
            },
            preview: None,
        };
    }

    let Some(preview_idx) = preview_index else {
        let mut all = current.tabs.all.clone();
        all.push(tab.to_owned());
        return SessionTabState {
            tabs: SessionTabs {
                all,
                active: Some(tab.to_owned()),
            },
            preview: Some(tab.to_owned()),
        };
    };

    let all = current
        .tabs
        .all
        .iter()
        .enumerate()
        .map(|(index, item)| {
            if index == preview_idx {
                tab.to_owned()
            } else {
                item.clone()
            }
        })
        .collect();
    SessionTabState {
        tabs: SessionTabs {
            all,
            active: Some(tab.to_owned()),
        },
        preview: Some(tab.to_owned()),
    }
}

/// A `first` tab is stored first and keeps the preview tab, so closing it selects the first remaining tab.
pub fn open_session_tab(
    current: &SessionTabState,
    tab: &str,
    launchers: &HashSet<&str>,
    first: bool,
) -> SessionTabState {
    let preview = session_tab_preview(current, launchers);

    if first {
        let mut all = Vec::with_capacity(current.tabs.all.len() + 1);
        all.push(tab.to_owned());
        all.extend(
            current
                .tabs
                .all
                .iter()
                .filter(|item| item.as_str() != tab)
                .cloned(),
        );
        return SessionTabState {
            tabs: SessionTabs {
                all,
                active: Some(tab.to_owned()),
            },
            preview: preview.map(str::to_owned),
        };
    }

    let preview_index = preview.and_then(|p| current.tabs.all.iter().position(|t| t == p));
    let existing_index = current.tabs.all.iter().position(|t| t == tab);

    if existing_index.is_some() {
        if preview_index.is_none() || preview == Some(tab) {
            return SessionTabState {
                tabs: SessionTabs {
                    all: current.tabs.all.clone(),
                    active: Some(tab.to_owned()),
                },
                preview: None,
            };
        }
        return SessionTabState {
            tabs: SessionTabs {
                all: current
                    .tabs
                    .all
                    .iter()
                    .filter(|item| Some(item.as_str()) != preview)
                    .cloned()
                    .collect(),
                active: Some(tab.to_owned()),
            },
            preview: None,
        };
    }

    let Some(preview_idx) = preview_index else {
        let mut all = current.tabs.all.clone();
        all.push(tab.to_owned());
        return SessionTabState {
            tabs: SessionTabs {
                all,
                active: Some(tab.to_owned()),
            },
            preview: None,
        };
    };

    let all = current
        .tabs
        .all
        .iter()
        .enumerate()
        .map(|(index, item)| {
            if index == preview_idx {
                tab.to_owned()
            } else {
                item.clone()
            }
        })
        .collect();
    SessionTabState {
        tabs: SessionTabs {
            all,
            active: Some(tab.to_owned()),
        },
        preview: None,
    }
}

pub fn close_session_tab(current: &SessionTabState, tab: &str) -> SessionTabState {
    let all: Vec<String> = current
        .tabs
        .all
        .iter()
        .filter(|item| item.as_str() != tab)
        .cloned()
        .collect();
    let preview = if current.preview.as_deref() == Some(tab) {
        None
    } else {
        current.preview.clone()
    };

    if current.tabs.active.as_deref() != Some(tab) {
        return SessionTabState {
            tabs: SessionTabs {
                active: current.tabs.active.clone(),
                all,
            },
            preview,
        };
    }

    let index = current.tabs.all.iter().position(|item| item == tab);
    let next_active = index
        .and_then(|i| {
            i.checked_sub(1)
                .and_then(|prev| current.tabs.all.get(prev))
                .or_else(|| current.tabs.all.get(i + 1))
        })
        .or_else(|| all.first())
        .cloned();

    SessionTabState {
        tabs: SessionTabs {
            all,
            active: next_active,
        },
        preview,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPEN: &str = "file:open";

    fn state(all: &[&str], active: Option<&str>, preview: Option<&str>) -> SessionTabState {
        SessionTabState {
            tabs: SessionTabs {
                all: all.iter().map(|s| (*s).to_owned()).collect(),
                active: active.map(str::to_owned),
            },
            preview: preview.map(str::to_owned),
        }
    }

    #[test]
    fn session_tab_transitions_match_ts_suite() {
        let empty = HashSet::new();
        let launchers = HashSet::from([OPEN]);

        assert_eq!(
            preview_session_tab(&state(&["file://a.ts"], Some("file://a.ts"), None), OPEN, &empty),
            state(&["file://a.ts", OPEN], Some(OPEN), Some(OPEN))
        );
        assert_eq!(
            preview_session_tab(
                &state(&["context", OPEN, "file://b.ts"], Some(OPEN), Some(OPEN)),
                "file://a.ts",
                &empty
            ),
            state(
                &["context", "file://a.ts", "file://b.ts"],
                Some("file://a.ts"),
                Some("file://a.ts")
            )
        );
        assert_eq!(
            preview_session_tab(
                &state(&["file://a.ts", OPEN, "file://b.ts"], Some(OPEN), Some(OPEN)),
                "file://b.ts",
                &empty
            ),
            state(&["file://a.ts", "file://b.ts"], Some("file://b.ts"), None)
        );
        assert_eq!(
            preview_session_tab(
                &state(&["file://a.ts", OPEN], Some(OPEN), None),
                "file://b.ts",
                &launchers
            ),
            state(
                &["file://a.ts", "file://b.ts"],
                Some("file://b.ts"),
                Some("file://b.ts")
            )
        );
        assert_eq!(
            open_session_tab(
                &state(&["file://a.ts"], Some("file://a.ts"), Some("file://a.ts")),
                "file://a.ts",
                &empty,
                false
            ),
            state(&["file://a.ts"], Some("file://a.ts"), None)
        );
        assert_eq!(
            open_session_tab(
                &state(&["file://a.ts"], Some("file://a.ts"), Some("file://a.ts")),
                "file://b.ts",
                &empty,
                false
            ),
            state(&["file://b.ts"], Some("file://b.ts"), None)
        );
        assert_eq!(
            open_session_tab(
                &state(&["file://a.ts", OPEN], Some(OPEN), None),
                "file://b.ts",
                &launchers,
                false
            ),
            state(&["file://a.ts", "file://b.ts"], Some("file://b.ts"), None)
        );
        assert_eq!(
            close_session_tab(
                &state(
                    &["file://a.ts", "file://b.ts", "file://c.ts"],
                    Some("file://b.ts"),
                    Some("file://b.ts")
                ),
                "file://b.ts"
            ),
            state(&["file://a.ts", "file://c.ts"], Some("file://a.ts"), None)
        );
    }
}
