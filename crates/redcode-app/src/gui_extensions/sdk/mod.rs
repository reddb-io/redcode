//! Types-first declarations from `packages/gui-extensions/src/sdk/index.ts`.

pub mod bridge;
pub mod core;
pub mod scope;

pub use crate::composer::schema::{LiveNote, NoteContextItem as ComposerNote};
pub use crate::runtime::server::types::FileNode;
pub use crate::session::requests::websearch::AbortSignal;
pub use crate::util::path::LineRange;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

pub trait Files {
    fn resolve(&self, path: &str) -> String;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Live<T> {
    Active { value: T, generation: u64 },
    Pending,
    Inactive { reason: String },
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MountedSession {
    pub key: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionScreen {}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewHunk {
    pub header: String,
    pub lines: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewAnnotation {
    pub id: String,
    pub line: i64,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
}

pub struct ReviewLensFileInput<'a> {
    pub session: &'a MountedSession,
    pub screen: &'a SessionScreen,
    pub file: &'a str,
    pub patch: &'a str,
    pub signal: &'a AbortSignal,
}

pub struct ReviewLensHunkInput<'a> {
    pub session: &'a MountedSession,
    pub screen: &'a SessionScreen,
    pub file: &'a str,
    pub patch: &'a str,
    pub hunk: &'a ReviewHunk,
    pub signal: &'a AbortSignal,
}

pub type ReviewLensFileFn = Box<dyn Fn(&ReviewLensFileInput<'_>) -> Result<bool, String>>;
pub type ReviewLensHunkFn = Box<dyn Fn(&ReviewLensHunkInput<'_>) -> Result<bool, String>>;

pub struct ReviewLensContribution {
    pub id: String,
    pub title: String,
    pub owner: String,
    pub signal: AbortSignal,
    pub file: Option<ReviewLensFileFn>,
    pub hunk: Option<ReviewLensHunkFn>,
}

pub struct ReviewAnnotationLoadInput<'a> {
    pub session: &'a MountedSession,
    pub screen: &'a SessionScreen,
    pub file: &'a str,
    pub patch: &'a str,
    pub signal: AbortSignal,
}

pub type ReviewAnnotationFuture =
    Pin<Box<dyn Future<Output = Result<Vec<ReviewAnnotation>, String>> + Send>>;
pub type ReviewAnnotationLoadFn =
    Box<dyn Fn(ReviewAnnotationLoadInput<'_>) -> ReviewAnnotationFuture + Send + Sync>;

pub struct ReviewAnnotationContribution {
    pub id: String,
    pub title: String,
    pub owner: String,
    pub signal: AbortSignal,
    pub load: ReviewAnnotationLoadFn,
}

pub type CodecFn = Arc<dyn Fn(Value) -> Result<Value, String> + Send + Sync>;

#[derive(Clone, Default)]
pub struct IpcMethodSpec {
    pub has_input: bool,
    pub input: Option<CodecFn>,
    pub output: Option<CodecFn>,
}

#[derive(Clone, Default)]
pub struct IpcSpec {
    pub id: String,
    pub state: Option<CodecFn>,
    pub methods: BTreeMap<String, IpcMethodSpec>,
    pub events: BTreeMap<String, CodecFn>,
}

#[derive(Clone)]
pub struct Ipc {
    pub id: String,
    pub spec: IpcSpec,
}

#[derive(Clone, Debug, Default)]
pub struct IpcCallOptions {
    pub signal: Option<AbortSignal>,
}

/// Marker alias matching the TS `IpcClient<S>` type export for `rustify`.
pub type IpcClient = crate::runtime::extension::ipc::IpcClientHandle;

/// Types-first alias matching TS `ServerEntry` from `packages/gui-extensions/src/sdk/index.ts`.
pub type ServerEntry = crate::runtime::server::registry::ServerExtension;

/// Types-first re-exports matching `packages/gui-extensions/src/sdk/index.ts`.
pub use crate::runtime::extension::embeds::{EmbedProps, Embeds};
pub use crate::runtime::server::types::FileContent;
pub mod context;
pub mod host_apis;
pub mod registries;
pub mod solid;

pub use context::{Context, Setup, SetupContext};
pub use host_apis::{DialogHandle, OpenOptions};
pub use registries::ServerState;
pub use solid::{bind_extension, on_idle, use_drawer, use_extension, use_panel};
pub mod reactive;
pub use reactive::{KeyedSource, KeyedValue, create_keyed, create_latest, create_visit_state};
