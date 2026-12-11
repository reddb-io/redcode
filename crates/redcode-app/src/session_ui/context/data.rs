//! 1:1 headless port of `packages/session-ui/src/context/data.tsx`.
//!
//! Typed session-UI data context contract backed by `crate::ui::context::helper::SimpleContext`.
//! Visual rendering and JSX provider trees are owned by `apps/desktop-gpui` (Rule 6).

use std::collections::BTreeMap;
use std::sync::Arc;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::schema::file_diff::Info as FileDiffInfo;
use crate::schema::location::PublicRef as LocationPublicRef;
use crate::schema::session::{
    ID as SessionId, Info as SessionInfo, Metadata as SessionMetadata, Time as SessionTime,
};
use crate::schema::shell::Output as ShellOutputData;
use crate::session_ui::timeline::projection::SessionStatus;
use crate::ui::context::helper::{SimpleContext, create_simple_context};

pub const DATA_CONTEXT_NAME: &str = "Data";

/// Projection matching `Pick<SessionInfo, "id" | "parentID" | "title" | "time" | "metadata">`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionSummary {
    pub id: SessionId,
    #[serde(rename = "parentID", skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<SessionId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub time: SessionTime,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<SessionMetadata>,
}

impl SessionSummary {
    pub fn from_session_info(info: &SessionInfo) -> Self {
        Self {
            id: info.id.clone(),
            parent_id: info.parent_id.clone(),
            title: info.title.clone(),
            time: info.time,
            metadata: info.metadata.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderModelSummary {
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderEntry {
    pub models: BTreeMap<String, ProviderModelSummary>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderCatalog {
    pub all: BTreeMap<String, ProviderEntry>,
    pub default: BTreeMap<String, String>,
    pub connected: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSummary {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Data {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<Vec<AgentSummary>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<ProviderCatalog>,
    pub session: Vec<SessionSummary>,
    pub session_status: BTreeMap<String, SessionStatus>,
    pub session_diff: BTreeMap<String, Vec<FileDiffInfo>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_diff_preload: Option<BTreeMap<String, Vec<Value>>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpAppView {
    pub server: String,
    pub tool: String,
    pub uri: String,
    #[serde(rename = "sessionID")]
    pub session_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellOutputLocation {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub directory: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellOutputInput {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<ShellOutputLocation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellOutputOutput {
    pub location: LocationPublicRef,
    pub data: ShellOutputData,
}

pub type NavigateToSessionFn = Arc<dyn Fn(&str) + Send + Sync>;
pub type ReadMcpApp = Arc<dyn Fn(McpAppView) -> Result<String> + Send + Sync>;
pub type SessionHrefFn = Arc<dyn Fn(&str) -> String + Send + Sync>;
pub type ReadMediaUrlFn = Arc<dyn Fn(&str, &str) -> Result<Option<String>> + Send + Sync>;
pub type PeekMediaUrlFn = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;
pub type ShellRunningFn = Arc<dyn Fn(&str) -> bool + Send + Sync>;
pub type ShellOutputFn = Arc<dyn Fn(ShellOutputInput) -> Result<ShellOutputOutput> + Send + Sync>;

#[derive(Clone, Default)]
pub struct DataProps {
    pub data: Data,
    pub directory: String,
    pub session_id: Option<String>,
    pub shell_running: Option<ShellRunningFn>,
    pub shell_output: Option<ShellOutputFn>,
    pub read_media: Option<ReadMediaUrlFn>,
    pub read_mcp_app: Option<ReadMcpApp>,
    pub peek_media: Option<PeekMediaUrlFn>,
    pub on_navigate_to_session: Option<NavigateToSessionFn>,
    pub on_session_href: Option<SessionHrefFn>,
}

#[derive(Clone)]
pub struct DataContextValue {
    store: Data,
    directory: String,
    session_id: Option<String>,
    pub navigate_to_session: Option<NavigateToSessionFn>,
    pub session_href: Option<SessionHrefFn>,
    pub shell_running: Option<ShellRunningFn>,
    pub shell_output: Option<ShellOutputFn>,
    pub read_media: Option<ReadMediaUrlFn>,
    pub read_mcp_app: Option<ReadMcpApp>,
    pub peek_media: Option<PeekMediaUrlFn>,
}

impl DataContextValue {
    pub fn store(&self) -> &Data {
        &self.store
    }

    pub fn directory(&self) -> &str {
        &self.directory
    }

    pub fn session_id(&self) -> Option<&str> {
        self.session_id.as_deref()
    }
}

/// Builds the `SimpleContext` backing `DataProvider` / `use_data`.
pub fn create_data_context() -> SimpleContext<DataContextValue, DataProps> {
    create_simple_context(DATA_CONTEXT_NAME, None, |props: DataProps| DataContextValue {
        store: props.data,
        directory: props.directory,
        session_id: props.session_id,
        navigate_to_session: props.on_navigate_to_session,
        session_href: props.on_session_href,
        shell_running: props.shell_running,
        shell_output: props.shell_output,
        read_media: props.read_media,
        read_mcp_app: props.read_mcp_app,
        peek_media: props.peek_media,
    })
}

/// Headless provider mirroring `DataProvider`.
#[derive(Clone)]
pub struct DataProvider {
    value: DataContextValue,
}

impl DataProvider {
    pub fn new(props: DataProps) -> Self {
        Self::from_props(props)
    }

    pub fn from_props(props: DataProps) -> Self {
        let ctx = create_data_context();
        Self {
            value: ctx.provide(props),
        }
    }

    pub fn value(&self) -> &DataContextValue {
        &self.value
    }

    pub fn into_value(self) -> DataContextValue {
        self.value
    }
}

/// Resolves the active data context from an optional provider, mirroring `useData`.
pub fn use_data(provider: Option<&DataProvider>) -> Result<&DataContextValue> {
    let ctx = create_data_context();
    ctx.require(provider.map(DataProvider::value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn provides_store_directory_session_id_and_callbacks() {
        let navigated = Arc::new(Mutex::new(Vec::<String>::new()));
        let nav_cb = Arc::clone(&navigated);

        let mut status = BTreeMap::new();
        status.insert("ses_1".to_owned(), SessionStatus::Busy);

        let props = DataProps {
            data: Data {
                agent: Some(vec![AgentSummary {
                    name: "build".to_owned(),
                    color: Some("#ff2056".to_owned()),
                }]),
                session_status: status,
                ..Data::default()
            },
            directory: "/repo/redcode".to_owned(),
            session_id: Some("ses_1".to_owned()),
            shell_running: Some(Arc::new(|id| id == "sh_live")),
            on_navigate_to_session: Some(Arc::new(move |id| {
                nav_cb.lock().unwrap().push(id.to_owned());
            })),
            on_session_href: Some(Arc::new(|id| format!("/sessions/{id}"))),
            peek_media: Some(Arc::new(|uri| {
                (uri == "media://1").then(|| "blob://1".to_owned())
            })),
            ..DataProps::default()
        };

        let provider = DataProvider::new(props);
        let data = use_data(Some(&provider)).unwrap();

        assert_eq!(data.directory(), "/repo/redcode");
        assert_eq!(data.session_id(), Some("ses_1"));
        assert_eq!(data.store().session_status["ses_1"], SessionStatus::Busy);
        assert!(data.shell_running.as_ref().unwrap()("sh_live"));
        assert!(!data.shell_running.as_ref().unwrap()("sh_done"));
        assert_eq!(
            data.session_href.as_ref().unwrap()("ses_2"),
            "/sessions/ses_2"
        );
        assert_eq!(
            data.peek_media.as_ref().unwrap()("media://1").as_deref(),
            Some("blob://1")
        );

        (data.navigate_to_session.as_ref().unwrap())("ses_9");
        assert_eq!(*navigated.lock().unwrap(), vec!["ses_9".to_owned()]);
    }

    #[test]
    fn errors_when_used_outside_data_provider() {
        let Err(err) = use_data(None) else {
            panic!("expected error outside DataProvider");
        };
        assert_eq!(
            err.to_string(),
            "Data context must be used within a context provider"
        );
    }
}
