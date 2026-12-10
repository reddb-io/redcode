//! Types-first declarations from `packages/app/src/shell/tabs/tabs.tsx`.

pub use crate::shell::tabs::schema::{
    Draft as DraftTab, Info as TabInfo, ServerKey, Session as SessionTab, Tab,
};

pub fn session_id_has_open_tab(tabs: &[Tab], server: &ServerKey, session_id: &str) -> bool {
    tabs.iter().any(|tab| match tab {
        Tab::Session(s) => {
            &s.server == server
                && (s.session_id == session_id
                    || s.route_session_id.as_deref() == Some(session_id))
        }
        Tab::Draft(_) => false,
    })
}
