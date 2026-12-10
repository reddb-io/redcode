//! 1:1 port of `packages/app/src/shell/titlebar/session-events.ts`.

use crate::runtime::server::persistence::ServerKey;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const SESSION_TABS_REMOVED_EVENT: &str = "opencode:session-tabs-removed";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTabsRemovedDetail {
    pub server: ServerKey,
    pub directory: String,
    #[serde(rename = "sessionIDs")]
    pub session_ids: Vec<String>,
}

/// Dispatches a `SESSION_TABS_REMOVED_EVENT` payload through a caller-provided sink.
pub fn notify_session_tabs_removed<F>(input: SessionTabsRemovedDetail, mut dispatch: F)
where
    F: FnMut(&'static str, SessionTabsRemovedDetail),
{
    dispatch(SESSION_TABS_REMOVED_EVENT, input);
}

pub fn read_session_tabs_removed_detail(detail: &Value) -> Option<SessionTabsRemovedDetail> {
    let obj = detail.as_object()?;
    let server = obj.get("server")?.as_str()?;
    let directory = obj.get("directory")?.as_str()?;
    let ids = obj.get("sessionIDs")?.as_array()?;
    let session_ids: Vec<String> = ids
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    if session_ids.is_empty() {
        return None;
    }
    Some(SessionTabsRemovedDetail {
        server: ServerKey::make(server),
        directory: directory.to_owned(),
        session_ids,
    })
}
