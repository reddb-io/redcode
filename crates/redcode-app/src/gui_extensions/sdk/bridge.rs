//! Types-first declarations from `packages/gui-extensions/src/sdk/bridge.ts`.

use crate::session::requests::websearch::AbortSignal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::future::Future;
use std::pin::Pin;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum BridgeMessage {
    State {
        ipc: String,
        state: Value,
    },
    Available {
        ipc: String,
        available: bool,
    },
    Event {
        ipc: String,
        name: String,
        data: Value,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SubscribeReply {
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BridgeCallRequest {
    pub ipc: String,
    pub method: String,
    pub input: Value,
}

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
pub type BridgeUnsubscribe = Box<dyn FnOnce() + Send>;
pub type BridgeListener = Box<dyn Fn(&BridgeMessage) + Send + Sync>;

pub trait Bridge: Send + Sync {
    fn on(&self, listener: BridgeListener) -> BridgeUnsubscribe;
    fn subscribe(&self, ipc: String) -> BoxFuture<'static, Result<SubscribeReply, String>>;
    fn call(
        &self,
        request: BridgeCallRequest,
        signal: Option<AbortSignal>,
    ) -> BoxFuture<'static, Result<Value, String>>;
}
