//! Types-first declarations from `packages/app/src/runtime/server/client.tsx`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ServerConnectionStatus {
    Connecting,
    Connected,
    Reconnecting,
    Disconnected,
}

pub struct OpenCodeEventStream;
pub struct ServerSDK;
