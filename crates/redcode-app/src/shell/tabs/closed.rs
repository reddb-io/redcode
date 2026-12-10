//! 1:1 port of `packages/app/src/shell/tabs/closed.ts`.

pub use crate::shell::tabs::schema::ClosedTab;
use crate::shell::tabs::schema::{Info, ServerKey, Session, Tab};
use std::collections::HashSet;

const CLOSED_TAB_LIMIT: usize = 25;

fn same_tab(first: &Session, second: &Session) -> bool {
    first.server == second.server && first.session_id == second.session_id
}

fn is_open(tabs: &[Tab], tab: &Session) -> bool {
    tabs.iter().any(|item| match item {
        Tab::Session(s) => same_tab(s, tab),
        Tab::Draft(_) => false,
    })
}

/// Only session tabs are recorded; closing a draft tab deletes its persisted
/// state, so a reopened draft would come back empty anyway.
pub fn push_closed_tab(
    stack: &[ClosedTab],
    tab: &Tab,
    index: usize,
    info: Option<Info>,
) -> Vec<ClosedTab> {
    let Tab::Session(session) = tab else {
        return stack.to_vec();
    };

    let entry = ClosedTab {
        tab: session.clone(),
        index,
        info,
    };

    let mut next: Vec<ClosedTab> = stack
        .iter()
        .filter(|item| !same_tab(&item.tab, session))
        .cloned()
        .collect();
    next.push(entry);
    if next.len() > CLOSED_TAB_LIMIT {
        let drop_count = next.len() - CLOSED_TAB_LIMIT;
        next.drain(0..drop_count);
    }
    next
}

pub fn list_closed_tabs(stack: &[ClosedTab], tabs: &[Tab]) -> Vec<ClosedTab> {
    let mut seen = HashSet::new();
    stack
        .iter()
        .rev()
        .filter(|entry| {
            let key = format!("{}\n{}", entry.tab.server, entry.tab.session_id);
            if !seen.insert(key) {
                return false;
            }
            !is_open(tabs, &entry.tab)
        })
        .cloned()
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TakenClosedTab {
    pub entry: Option<ClosedTab>,
    pub stack: Vec<ClosedTab>,
}

/// Pops the most recently closed tab that is not open again,
/// discarding stale entries along the way.
pub fn take_closed_tab(
    stack: &[ClosedTab],
    tabs: &[Tab],
    target: Option<&Session>,
) -> TakenClosedTab {
    if let Some(target) = target {
        let Some(index) = stack.iter().rposition(|entry| same_tab(&entry.tab, target)) else {
            return TakenClosedTab {
                entry: None,
                stack: stack.to_vec(),
            };
        };
        let entry = &stack[index];
        if is_open(tabs, &entry.tab) {
            return TakenClosedTab {
                entry: None,
                stack: stack.to_vec(),
            };
        }
        let mut next = Vec::with_capacity(stack.len() - 1);
        next.extend_from_slice(&stack[..index]);
        next.extend_from_slice(&stack[index + 1..]);
        return TakenClosedTab {
            entry: Some(entry.clone()),
            stack: next,
        };
    }

    let mut remaining = stack.to_vec();
    while let Some(entry) = remaining.pop() {
        if !is_open(tabs, &entry.tab) {
            return TakenClosedTab {
                entry: Some(entry),
                stack: remaining,
            };
        }
    }

    TakenClosedTab {
        entry: None,
        stack: remaining,
    }
}

pub fn remove_closed_tabs(
    stack: &[ClosedTab],
    server: &ServerKey,
    session_ids: &[&str],
) -> Vec<ClosedTab> {
    let removed: HashSet<&str> = session_ids.iter().copied().collect();
    stack
        .iter()
        .filter(|entry| {
            &entry.tab.server != server || !removed.contains(entry.tab.session_id.as_str())
        })
        .cloned()
        .collect()
}

/// Matches JS `nextTabAfterClose`:
/// - `None` when `!active` (do not navigate)
/// - `Some(Some(tab))` for the neighbor to focus (`tabs[index + 1] ?? tabs[index - 1]`)
/// - `Some(None)` when the last active tab closed (`null` in TS)
pub fn next_tab_after_close(tabs: &[Tab], index: usize, active: bool) -> Option<Option<&Tab>> {
    if !active {
        return None;
    }
    let next = tabs
        .get(index + 1)
        .or_else(|| index.checked_sub(1).and_then(|prev| tabs.get(prev)));
    Some(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::tabs::schema::Draft;

    fn server() -> ServerKey {
        ServerKey::make("local\nhttp://localhost:4096")
    }

    fn session(id: &str) -> Session {
        Session {
            server: server(),
            session_id: id.to_owned(),
            route_session_id: None,
            route_parent_id: None,
        }
    }

    fn tab(id: &str) -> Tab {
        Tab::Session(session(id))
    }

    #[test]
    fn records_session_tabs_with_their_index() {
        let info = Info {
            title: Some("Alpha".to_owned()),
            directory: Some("/project".to_owned()),
            prompted: Some(true),
        };
        let stack = push_closed_tab(&[], &tab("a"), 2, Some(info.clone()));
        assert_eq!(
            stack,
            vec![ClosedTab {
                tab: session("a"),
                index: 2,
                info: Some(info),
            }]
        );
    }

    #[test]
    fn ignores_draft_tabs() {
        let draft = Tab::Draft(Draft {
            draft_id: "d1".to_owned(),
            server: server(),
            directory: "/tmp".to_owned(),
            worktree: None,
            branch: None,
            mcp: None,
        });
        assert!(push_closed_tab(&[], &draft, 0, None).is_empty());
    }

    #[test]
    fn caps_stack_size() {
        let stack = (0..30).fold(Vec::new(), |acc, i| {
            push_closed_tab(&acc, &tab(&format!("s{i}")), i, None)
        });
        assert_eq!(stack.len(), 25);
        assert_eq!(stack[0].tab.session_id, "s5");
        assert_eq!(stack.last().unwrap().tab.session_id, "s29");
    }

    #[test]
    fn keeps_only_newest_close_record_for_session() {
        let old = push_closed_tab(
            &[],
            &tab("a"),
            1,
            Some(Info {
                title: Some("Old".to_owned()),
                directory: Some("/old".to_owned()),
                prompted: Some(true),
            }),
        );
        let new_info = Info {
            title: Some("New".to_owned()),
            directory: Some("/new".to_owned()),
            prompted: Some(true),
        };
        let stack = push_closed_tab(&old, &tab("a"), 3, Some(new_info.clone()));
        assert_eq!(
            stack,
            vec![ClosedTab {
                tab: session("a"),
                index: 3,
                info: Some(new_info),
            }]
        );
    }

    #[test]
    fn pops_most_recently_closed_tab_and_skips_already_open() {
        let stack = vec![
            ClosedTab {
                tab: session("a"),
                index: 0,
                info: None,
            },
            ClosedTab {
                tab: session("b"),
                index: 1,
                info: None,
            },
        ];
        let res = take_closed_tab(&stack, &[], None);
        assert_eq!(res.entry.unwrap().tab.session_id, "b");
        assert_eq!(res.stack.len(), 1);
        assert_eq!(res.stack[0].tab.session_id, "a");

        let skipped = take_closed_tab(&stack, &[tab("b")], None);
        assert_eq!(skipped.entry.unwrap().tab.session_id, "a");
        assert!(skipped.stack.is_empty());
    }

    #[test]
    fn lists_closed_tabs_newest_first_excluding_open_and_deduplicates() {
        let stack = vec![
            ClosedTab {
                tab: session("a"),
                index: 0,
                info: None,
            },
            ClosedTab {
                tab: session("b"),
                index: 1,
                info: None,
            },
            ClosedTab {
                tab: session("c"),
                index: 2,
                info: None,
            },
        ];
        let ids: Vec<String> = list_closed_tabs(&stack, &[tab("b")])
            .into_iter()
            .map(|e| e.tab.session_id)
            .collect();
        assert_eq!(ids, vec!["c", "a"]);

        let dupes = vec![
            ClosedTab {
                tab: session("a"),
                index: 0,
                info: None,
            },
            ClosedTab {
                tab: session("b"),
                index: 1,
                info: None,
            },
            ClosedTab {
                tab: session("a"),
                index: 2,
                info: None,
            },
        ];
        let pairs: Vec<(String, usize)> = list_closed_tabs(&dupes, &[])
            .into_iter()
            .map(|e| (e.tab.session_id, e.index))
            .collect();
        assert_eq!(pairs, vec![("a".to_owned(), 2), ("b".to_owned(), 1)]);
    }

    #[test]
    fn takes_selected_closed_tab_purges_removed_and_computes_next_after_close() {
        let stack = vec![
            ClosedTab {
                tab: session("a"),
                index: 0,
                info: None,
            },
            ClosedTab {
                tab: session("b"),
                index: 1,
                info: None,
            },
            ClosedTab {
                tab: session("c"),
                index: 2,
                info: None,
            },
        ];
        let taken = take_closed_tab(&stack, &[], Some(&session("a")));
        assert_eq!(taken.entry.unwrap().tab.session_id, "a");
        let remaining: Vec<String> = taken.stack.into_iter().map(|e| e.tab.session_id).collect();
        assert_eq!(remaining, vec!["b", "c"]);

        assert!(take_closed_tab(&[], &[], None).entry.is_none());
        let all_open = take_closed_tab(&stack[..1], &[tab("a")], None);
        assert!(all_open.entry.is_none());
        assert!(all_open.stack.is_empty());

        let purged = remove_closed_tabs(&stack[..2], &server(), &["a"]);
        assert_eq!(purged.len(), 1);
        assert_eq!(purged[0].tab.session_id, "b");

        let tabs = [tab("a"), tab("b"), tab("c")];
        assert_eq!(next_tab_after_close(&tabs, 1, false), None);
        assert_eq!(next_tab_after_close(&tabs, 1, true), Some(Some(&tabs[2])));
        assert_eq!(next_tab_after_close(&tabs[..1], 0, true), Some(None));
    }
}
