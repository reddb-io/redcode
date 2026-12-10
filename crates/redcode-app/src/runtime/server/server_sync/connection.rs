//! 1:1 port of `packages/app/src/runtime/server/server-sync/connection.ts`.

use crate::runtime::server::client::ServerConnectionStatus;
use crate::runtime::server::server_sync::machine::{
    ConnectionSyncEffect, ConnectionSyncEvent, ConnectionSyncState, transition_connection_sync,
};
use serde_json::Value;

pub struct ConnectionSync<FI, FC>
where
    FI: FnMut(),
    FC: FnMut(bool),
{
    state: ConnectionSyncState,
    invalidate: FI,
    connected: FC,
}

impl<FI, FC> ConnectionSync<FI, FC>
where
    FI: FnMut(),
    FC: FnMut(bool),
{
    fn dispatch(&mut self, event: ConnectionSyncEvent) {
        let result = transition_connection_sync(self.state, event);
        self.state = result.state;
        for effect in result.effects {
            match effect {
                ConnectionSyncEffect::Invalidate => (self.invalidate)(),
                ConnectionSyncEffect::Sync { restart } => (self.connected)(restart),
            }
        }
    }

    pub fn set_status(&mut self, status: ServerConnectionStatus) {
        self.dispatch(ConnectionSyncEvent::StatusChanged { status });
    }

    pub fn handle_event(&mut self, event_type: &str, data: Option<&Value>) {
        if event_type != "server.connected" {
            return;
        }
        self.dispatch(ConnectionSyncEvent::HandshakeReceived {
            reset: stream_reset(data),
        });
    }

    pub fn dispose(&mut self) {
        self.dispatch(ConnectionSyncEvent::Disposed);
    }
}

pub fn create_connection_sync<FI, FC>(invalidate: FI, connected: FC) -> ConnectionSync<FI, FC>
where
    FI: FnMut(),
    FC: FnMut(bool),
{
    ConnectionSync {
        state: ConnectionSyncState::Idle,
        invalidate,
        connected,
    }
}

fn stream_reset(data: Option<&Value>) -> bool {
    let Some(obj) = data.and_then(Value::as_object) else {
        return true;
    };
    let Some(stream) = obj.get("stream").and_then(Value::as_object) else {
        return true;
    };
    match stream.get("reset") {
        Some(v) => v.as_bool() == Some(true),
        None => true,
    }
}

/// Directories a mounted view holds refresh first; the rest keep their existing order behind them.
pub fn reconnect_order<F>(directories: &[String], held: F) -> Vec<String>
where
    F: Fn(&str) -> bool,
{
    let mut out = Vec::with_capacity(directories.len());
    out.extend(directories.iter().filter(|d| held(d)).cloned());
    out.extend(directories.iter().filter(|d| !held(d)).cloned());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|v| (*v).to_string()).collect()
    }

    #[test]
    fn held_directories_refresh_before_the_rest_otherwise_keeping_their_order() {
        let held: HashSet<&str> = HashSet::from(["/b", "/d"]);
        assert_eq!(
            reconnect_order(&s(&["/a", "/b", "/c", "/d"]), |dir| held.contains(dir)),
            s(&["/b", "/d", "/a", "/c"])
        );
        assert_eq!(
            reconnect_order(&s(&["/a", "/c"]), |dir| held.contains(dir)),
            s(&["/a", "/c"])
        );
    }
}
