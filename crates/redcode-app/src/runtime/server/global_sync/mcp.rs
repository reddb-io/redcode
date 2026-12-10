//! 1:1 port of `packages/app/src/runtime/server/global-sync/mcp.ts`.

use serde::{Deserialize, Serialize};
use std::future::Future;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpStatusKind {
    Pending,
    Connected,
    NeedsAuth,
    Disabled,
    Failed,
}

pub struct ToggleMcpInput<FC, FD, FA, FR, FutC, FutD, FutA, FutR>
where
    FC: FnOnce() -> FutC,
    FD: FnOnce() -> FutD,
    FA: FnOnce() -> FutA,
    FR: FnOnce() -> FutR,
    FutC: Future<Output = ()>,
    FutD: Future<Output = ()>,
    FutA: Future<Output = ()>,
    FutR: Future<Output = ()>,
{
    pub status: McpStatusKind,
    pub connect: FC,
    pub disconnect: FD,
    pub authenticate: FA,
    pub refresh: FR,
}

pub async fn toggle_mcp<FC, FD, FA, FR, FutC, FutD, FutA, FutR>(
    input: ToggleMcpInput<FC, FD, FA, FR, FutC, FutD, FutA, FutR>,
) where
    FC: FnOnce() -> FutC,
    FD: FnOnce() -> FutD,
    FA: FnOnce() -> FutA,
    FR: FnOnce() -> FutR,
    FutC: Future<Output = ()>,
    FutD: Future<Output = ()>,
    FutA: Future<Output = ()>,
    FutR: Future<Output = ()>,
{
    match input.status {
        McpStatusKind::Pending => return,
        McpStatusKind::Connected => (input.disconnect)().await,
        McpStatusKind::NeedsAuth => (input.authenticate)().await,
        McpStatusKind::Disabled | McpStatusKind::Failed => (input.connect)().await,
    }
    (input.refresh)().await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    async fn run(status: McpStatusKind, calls: Arc<Mutex<Vec<&'static str>>>) {
        let c1 = calls.clone();
        let c2 = calls.clone();
        let c3 = calls.clone();
        let c4 = calls.clone();
        toggle_mcp(ToggleMcpInput {
            status,
            connect: move || async move { c1.lock().unwrap().push("connect") },
            disconnect: move || async move { c2.lock().unwrap().push("disconnect") },
            authenticate: move || async move { c3.lock().unwrap().push("authenticate") },
            refresh: move || async move { c4.lock().unwrap().push("refresh") },
        })
        .await;
    }

    #[tokio::test]
    async fn runs_the_status_action_before_refreshing_the_owning_query() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        run(McpStatusKind::Connected, calls.clone()).await;
        assert_eq!(*calls.lock().unwrap(), vec!["disconnect", "refresh"]);

        calls.lock().unwrap().clear();
        run(McpStatusKind::NeedsAuth, calls.clone()).await;
        assert_eq!(*calls.lock().unwrap(), vec!["authenticate", "refresh"]);

        calls.lock().unwrap().clear();
        run(McpStatusKind::Disabled, calls.clone()).await;
        assert_eq!(*calls.lock().unwrap(), vec!["connect", "refresh"]);
    }

    #[tokio::test]
    async fn does_not_toggle_a_server_while_its_connection_is_pending() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        run(McpStatusKind::Pending, calls.clone()).await;
        assert!(calls.lock().unwrap().is_empty());
    }
}
