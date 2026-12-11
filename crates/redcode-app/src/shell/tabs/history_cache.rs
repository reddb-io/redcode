//! 1:1 port of `packages/app/src/shell/tabs/history-cache.tsx`.
//!
//! Releases session transcripts after their last tab closes, even when the session screen
//! unmounts, while deferring eviction as long as another open tab or the active session route
//! still belongs to the same root session.

use crate::shell::state::layout::LayoutRoute;
use crate::shell::tabs::schema::ServerKey;
use crate::shell::tabs::tabs::{SessionTab, Tab, tab_key};
use std::collections::HashMap;

/// Server session data lookup and history eviction host used by [`SessionHistoryCache`].
pub trait SessionHistoryHost {
    /// Returns `true` when `global.serverCtx(server)?.data` is currently available.
    fn has_server_data(&self, server: &ServerKey) -> bool;

    /// Returns the root session ID for `session_id` on `server` (`data.session.root(sessionId)`).
    fn session_root(&self, server: &ServerKey, session_id: &str) -> String;

    /// Evicts cached transcript history for `session_id` on `server` (`data.session.evictHistory(sessionId)`).
    fn evict_history(&self, server: &ServerKey, session_id: &str);
}

/// Headless port of `SessionHistoryCache` in `packages/app/src/shell/tabs/history-cache.tsx`.
#[derive(Clone, Debug, Default)]
pub struct SessionHistoryCache {
    previous: HashMap<String, SessionTab>,
    closed: HashMap<String, SessionTab>,
}

impl SessionHistoryCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn tracked_open_count(&self) -> usize {
        self.previous.len()
    }

    pub fn pending_closed_count(&self) -> usize {
        self.closed.len()
    }

    /// Reconciles open session tabs and the active route, evicting closed session histories once
    /// no open tab or active session route references their root session.
    pub fn sync(
        &mut self,
        ready: bool,
        tabs: &[Tab],
        current_route: &LayoutRoute,
        host: &dyn SessionHistoryHost,
    ) {
        if !ready {
            return;
        }

        let open: HashMap<String, SessionTab> = tabs
            .iter()
            .filter_map(|tab| match tab {
                Tab::Session(session) => Some((tab_key(tab), session.clone())),
                Tab::Draft(_) => None,
            })
            .collect();

        for (key, tab) in std::mem::take(&mut self.previous) {
            if !open.contains_key(&key) {
                self.closed.insert(key, tab);
            }
        }
        self.previous = open;

        let closed_keys: Vec<String> = self.closed.keys().cloned().collect();
        for key in closed_keys {
            let Some(tab) = self.closed.get(&key).cloned() else {
                continue;
            };

            if !host.has_server_data(&tab.server) {
                self.closed.remove(&key);
                continue;
            }

            let root = host.session_root(&tab.server, &tab.session_id);
            let still_open = self.previous.values().any(|item| {
                item.server == tab.server
                    && (host.session_root(&tab.server, &item.session_id) == root
                        || item
                            .route_session_id
                            .as_deref()
                            .filter(|route_id| !route_id.is_empty())
                            .is_some_and(|route_id| host.session_root(&tab.server, route_id) == root))
            });

            if still_open {
                self.closed.remove(&key);
                continue;
            }

            if let LayoutRoute::Session { server, session_id } = current_route
                && *server == tab.server
                && host.session_root(&tab.server, session_id) == root
            {
                continue;
            }

            self.closed.remove(&key);
            host.evict_history(&tab.server, &tab.session_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::tabs::tabs::DraftTab;
    use std::cell::RefCell;
    use std::collections::HashSet;

    #[derive(Default)]
    struct MockHost {
        available_servers: HashSet<ServerKey>,
        roots: HashMap<(ServerKey, String), String>,
        evicted: RefCell<Vec<(ServerKey, String)>>,
    }

    impl MockHost {
        fn with_server(mut self, server: ServerKey) -> Self {
            self.available_servers.insert(server);
            self
        }

        fn set_root(&mut self, server: &ServerKey, session_id: &str, root: &str) {
            self.roots
                .insert((server.clone(), session_id.to_owned()), root.to_owned());
        }

        fn evicted(&self) -> Vec<(ServerKey, String)> {
            self.evicted.borrow().clone()
        }
    }

    impl SessionHistoryHost for MockHost {
        fn has_server_data(&self, server: &ServerKey) -> bool {
            self.available_servers.contains(server)
        }

        fn session_root(&self, server: &ServerKey, session_id: &str) -> String {
            self.roots
                .get(&(server.clone(), session_id.to_owned()))
                .cloned()
                .unwrap_or_else(|| session_id.to_owned())
        }

        fn evict_history(&self, server: &ServerKey, session_id: &str) {
            self.evicted
                .borrow_mut()
                .push((server.clone(), session_id.to_owned()));
        }
    }

    fn server(url: &str) -> ServerKey {
        ServerKey::make(url)
    }

    fn session_tab(srv: &ServerKey, session_id: &str, route_session_id: Option<&str>) -> Tab {
        Tab::Session(SessionTab {
            server: srv.clone(),
            session_id: session_id.to_owned(),
            route_session_id: route_session_id.map(str::to_owned),
            route_parent_id: None,
        })
    }

    #[test]
    fn waits_until_tabs_are_ready_and_evicts_when_last_tab_closes() {
        let srv = server("http://127.0.0.1:4096");
        let host = MockHost::default().with_server(srv.clone());
        let mut cache = SessionHistoryCache::new();
        let tab = session_tab(&srv, "ses_1", None);

        // Ignored while tabs are not ready.
        cache.sync(false, std::slice::from_ref(&tab), &LayoutRoute::Home, &host);
        assert_eq!(cache.tracked_open_count(), 0);
        assert!(host.evicted().is_empty());

        // Track open tab once ready.
        cache.sync(true, std::slice::from_ref(&tab), &LayoutRoute::Home, &host);
        assert_eq!(cache.tracked_open_count(), 1);
        assert!(host.evicted().is_empty());

        // Closing the tab while on Home evicts immediately.
        cache.sync(true, &[], &LayoutRoute::Home, &host);
        assert_eq!(cache.pending_closed_count(), 0);
        assert_eq!(host.evicted(), vec![(srv, "ses_1".to_owned())]);
    }

    #[test]
    fn defers_eviction_while_active_route_is_in_same_root_tree() {
        let srv = server("http://127.0.0.1:4096");
        let mut host = MockHost::default().with_server(srv.clone());
        host.set_root(&srv, "ses_child", "ses_root");
        let mut cache = SessionHistoryCache::new();
        let tab = session_tab(&srv, "ses_root", None);

        cache.sync(
            true,
            std::slice::from_ref(&tab),
            &LayoutRoute::Session {
                server: srv.clone(),
                session_id: "ses_child".to_owned(),
            },
            &host,
        );

        // Tab closes, but route still points at child of the same root: hold eviction.
        cache.sync(
            true,
            &[],
            &LayoutRoute::Session {
                server: srv.clone(),
                session_id: "ses_child".to_owned(),
            },
            &host,
        );
        assert!(host.evicted().is_empty());
        assert_eq!(cache.pending_closed_count(), 1);

        // Leaving the session route flushes the deferred eviction.
        cache.sync(true, &[], &LayoutRoute::Home, &host);
        assert_eq!(cache.pending_closed_count(), 0);
        assert_eq!(host.evicted(), vec![(srv, "ses_root".to_owned())]);
    }

    #[test]
    fn skips_eviction_when_another_open_tab_or_route_session_shares_root() {
        let srv = server("http://127.0.0.1:4096");
        let mut host = MockHost::default().with_server(srv.clone());
        host.set_root(&srv, "ses_sub", "ses_root");
        let mut cache = SessionHistoryCache::new();

        let tab_a = session_tab(&srv, "ses_root", None);
        let tab_b = session_tab(&srv, "ses_other", Some("ses_sub"));

        cache.sync(
            true,
            &[tab_a, tab_b.clone()],
            &LayoutRoute::Home,
            &host,
        );

        // Closing `tab_a` does not evict because `tab_b.route_session_id` resolves to `ses_root`.
        cache.sync(true, &[tab_b], &LayoutRoute::Home, &host);
        assert!(host.evicted().is_empty());
        assert_eq!(cache.pending_closed_count(), 0);
    }

    #[test]
    fn drops_closed_entry_when_server_data_is_unavailable_and_ignores_drafts() {
        let srv = server("http://127.0.0.1:4096");
        let host = MockHost::default();
        let mut cache = SessionHistoryCache::new();

        let draft = Tab::Draft(DraftTab {
            draft_id: "d1".to_owned(),
            server: srv.clone(),
            directory: "/repo".to_owned(),
            worktree: None,
            branch: None,
            mcp: None,
        });
        let session = session_tab(&srv, "ses_1", None);

        cache.sync(true, &[draft, session], &LayoutRoute::Home, &host);
        assert_eq!(cache.tracked_open_count(), 1);

        cache.sync(true, &[], &LayoutRoute::Home, &host);
        assert_eq!(cache.pending_closed_count(), 0);
        assert!(host.evicted().is_empty());
    }
}
