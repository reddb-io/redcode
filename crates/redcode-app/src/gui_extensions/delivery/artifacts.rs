//! 1:1 port of `packages/gui-extensions/src/delivery/artifacts.ts`.
//!
//! Headless query/mutation controller for session delivery artifacts: lists published artifacts on
//! a 5s poll when the Artifacts section is visible and connected, publishes new artifacts or
//! revisions with cache invalidation, and reads individual artifact file contents.

use crate::gui_extensions::delivery::resources_model::DeliverySection;
use crate::gui_extensions::sdk::AbortSignal;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

/// Polling interval in milliseconds when the Artifacts section is active.
pub const ARTIFACTS_REFETCH_INTERVAL_MS: u64 = 5_000;

/// Boxed `Send` future returned by async artifact client operations.
pub type ArtifactFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// One published revision of an artifact.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactRevision {
    pub id: String,
    pub created: i64,
    pub entry: String,
    pub files: BTreeMap<String, String>,
}

/// Artifact metadata returned by `session.artifact.list` and `session.artifact.publish`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactInfo {
    pub id: String,
    pub title: String,
    pub revisions: Vec<ArtifactRevision>,
}

/// Input accepted by `actions.publish`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishArtifactInput {
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub entry: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<String>,
}

/// Request passed to `session.artifact.content`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactContentRequest {
    #[serde(rename = "sessionID")]
    pub session_id: String,
    #[serde(rename = "artifactID")]
    pub artifact_id: String,
    #[serde(rename = "revisionID")]
    pub revision_id: String,
    pub file: String,
}

/// Client surface required by [`DeliveryArtifacts`].
pub trait DeliveryArtifactsClient: Send + Sync {
    fn list(&self, session_id: &str, signal: AbortSignal) -> ArtifactFuture<Result<Vec<ArtifactInfo>, String>>;

    fn publish(
        &self,
        session_id: &str,
        input: PublishArtifactInput,
        signal: AbortSignal,
    ) -> ArtifactFuture<Result<ArtifactInfo, String>>;

    fn content(
        &self,
        request: ArtifactContentRequest,
        signal: AbortSignal,
    ) -> ArtifactFuture<Result<String, String>>;
}

/// Session reference bound into [`DeliveryArtifactsProps`].
#[derive(Clone)]
pub struct DeliveryArtifactsSession {
    pub id: String,
    pub server_id: String,
    pub connected: bool,
    pub client: Arc<dyn DeliveryArtifactsClient>,
}

/// Reactive props passed to [`create_delivery_artifacts`].
#[derive(Clone)]
pub struct DeliveryArtifactsProps {
    pub session: DeliveryArtifactsSession,
    pub visible: bool,
    pub section: DeliverySection,
}

/// Read-only view returned by [`DeliveryArtifacts::snapshot`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryArtifactsSnapshot {
    pub items: Vec<ArtifactInfo>,
    pub loading: bool,
    pub unavailable: bool,
    pub refreshing: bool,
    pub publishing: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub publish_error: Option<String>,
    pub connected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ArtifactsQueryKey {
    server_id: String,
    session_id: String,
}

#[derive(Clone, Debug)]
struct ArtifactsQueryState {
    data: Option<Vec<ArtifactInfo>>,
    pending: bool,
    fetching: bool,
    error: Option<String>,
    stale: bool,
}

impl Default for ArtifactsQueryState {
    fn default() -> Self {
        Self {
            data: None,
            pending: true,
            fetching: false,
            error: None,
            stale: true,
        }
    }
}

#[derive(Clone, Debug, Default)]
struct PublishMutationState {
    target: Option<ArtifactsQueryKey>,
    pending: bool,
    error: Option<String>,
}

struct DeliveryArtifactsInner {
    signal: AbortSignal,
    props: Mutex<DeliveryArtifactsProps>,
    queries: Mutex<HashMap<ArtifactsQueryKey, ArtifactsQueryState>>,
    publish: Mutex<PublishMutationState>,
}

impl DeliveryArtifactsInner {
    fn current_key(props: &DeliveryArtifactsProps) -> ArtifactsQueryKey {
        ArtifactsQueryKey {
            server_id: props.session.server_id.clone(),
            session_id: props.session.id.clone(),
        }
    }

    fn is_enabled(props: &DeliveryArtifactsProps) -> bool {
        props.visible && props.session.connected && props.section == DeliverySection::Artifacts
    }

    async fn fetch_list(&self, key: ArtifactsQueryKey, client: Arc<dyn DeliveryArtifactsClient>) {
        {
            let mut queries = self.queries.lock().unwrap();
            let entry = queries.entry(key.clone()).or_default();
            entry.fetching = true;
            entry.stale = false;
        }

        let result = client.list(&key.session_id, self.signal.clone()).await;

        let mut queries = self.queries.lock().unwrap();
        let entry = queries.entry(key).or_default();
        entry.fetching = false;
        entry.pending = false;
        match result {
            Ok(items) => {
                entry.data = Some(items);
                entry.error = None;
            }
            Err(err) => {
                entry.error = Some(err);
            }
        }
    }
}

/// Controller returned by [`create_delivery_artifacts`], exposing reactive snapshots and actions.
#[derive(Clone)]
pub struct DeliveryArtifacts {
    inner: Arc<DeliveryArtifactsInner>,
}

impl DeliveryArtifacts {
    /// Updates the current props (`session`, `visible`, `section`).
    pub fn set_props(&self, props: DeliveryArtifactsProps) {
        *self.inner.props.lock().unwrap() = props;
    }

    /// Whether automatic polling and list fetching are enabled under the current props.
    pub fn enabled(&self) -> bool {
        let props = self.inner.props.lock().unwrap();
        DeliveryArtifactsInner::is_enabled(&props)
    }

    /// Active refetch interval (`Some(5000)` when enabled, `None` otherwise).
    pub fn refetch_interval_ms(&self) -> Option<u64> {
        self.enabled().then_some(ARTIFACTS_REFETCH_INTERVAL_MS)
    }

    /// Fetches the artifact list if enabled and the current query key is stale or unloaded.
    pub async fn sync(&self) -> bool {
        let (enabled, key, client) = {
            let props = self.inner.props.lock().unwrap();
            (
                DeliveryArtifactsInner::is_enabled(&props),
                DeliveryArtifactsInner::current_key(&props),
                Arc::clone(&props.session.client),
            )
        };
        if !enabled {
            return false;
        }
        let needs_fetch = {
            let queries = self.inner.queries.lock().unwrap();
            queries.get(&key).is_none_or(|state| state.stale)
        };
        if !needs_fetch {
            return false;
        }
        self.inner.fetch_list(key, client).await;
        true
    }

    /// Computes the current UI snapshot (`snapshot()`).
    pub fn snapshot(&self) -> DeliveryArtifactsSnapshot {
        let props = self.inner.props.lock().unwrap().clone();
        let key = DeliveryArtifactsInner::current_key(&props);
        let query = self
            .inner
            .queries
            .lock()
            .unwrap()
            .get(&key)
            .cloned()
            .unwrap_or_default();
        let publish = self.inner.publish.lock().unwrap().clone();
        let current = publish.target.as_ref() == Some(&key);

        DeliveryArtifactsSnapshot {
            items: query.data.unwrap_or_default(),
            loading: query.pending,
            unavailable: query.error.is_some(),
            refreshing: query.fetching,
            publishing: current && publish.pending,
            publish_error: if current { publish.error } else { None },
            connected: props.session.connected,
        }
    }

    /// Refreshes the current session's artifact list (`actions.refresh`).
    pub async fn refresh(&self) {
        let (key, client) = {
            let props = self.inner.props.lock().unwrap();
            (
                DeliveryArtifactsInner::current_key(&props),
                Arc::clone(&props.session.client),
            )
        };
        self.inner.fetch_list(key, client).await;
    }

    /// Publishes an artifact or new revision and invalidates the artifact list cache on success
    /// (`actions.publish`).
    pub async fn publish(&self, input: PublishArtifactInput) -> Result<ArtifactInfo, String> {
        let (key, client) = {
            let props = self.inner.props.lock().unwrap();
            (
                DeliveryArtifactsInner::current_key(&props),
                Arc::clone(&props.session.client),
            )
        };

        {
            let mut publish = self.inner.publish.lock().unwrap();
            publish.target = Some(key.clone());
            publish.pending = true;
            publish.error = None;
        }

        let result = client
            .publish(&key.session_id, input, self.inner.signal.clone())
            .await;

        {
            let mut publish = self.inner.publish.lock().unwrap();
            publish.pending = false;
            if let Err(err) = &result {
                publish.error = Some(err.clone());
            }
        }

        if result.is_ok() {
            {
                let mut queries = self.inner.queries.lock().unwrap();
                if let Some(entry) = queries.get_mut(&key) {
                    entry.stale = true;
                }
            }
            let should_refetch = {
                let props = self.inner.props.lock().unwrap();
                DeliveryArtifactsInner::is_enabled(&props)
                    && DeliveryArtifactsInner::current_key(&props) == key
            };
            if should_refetch {
                self.inner.fetch_list(key, client).await;
            }
        }

        result
    }

    /// Reads the base64 content of a file in an artifact revision (`actions.content`).
    pub async fn content(
        &self,
        artifact_id: &str,
        revision_id: &str,
        file: &str,
    ) -> Result<String, String> {
        let (session_id, client) = {
            let props = self.inner.props.lock().unwrap();
            (props.session.id.clone(), Arc::clone(&props.session.client))
        };
        client
            .content(
                ArtifactContentRequest {
                    session_id,
                    artifact_id: artifact_id.to_owned(),
                    revision_id: revision_id.to_owned(),
                    file: file.to_owned(),
                },
                self.inner.signal.clone(),
            )
            .await
    }
}

/// Creates a delivery artifacts controller (`createDeliveryArtifacts`).
pub fn create_delivery_artifacts(
    props: DeliveryArtifactsProps,
    signal: AbortSignal,
) -> DeliveryArtifacts {
    DeliveryArtifacts {
        inner: Arc::new(DeliveryArtifactsInner {
            signal,
            props: Mutex::new(props),
            queries: Mutex::new(HashMap::new()),
            publish: Mutex::new(PublishMutationState::default()),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct MockArtifactsClient {
        items: Mutex<Vec<ArtifactInfo>>,
        list_calls: AtomicUsize,
        fail_list: Mutex<bool>,
        fail_publish: Mutex<Option<String>>,
        contents: Mutex<HashMap<(String, String, String), String>>,
    }

    impl MockArtifactsClient {
        fn new() -> Self {
            Self {
                items: Mutex::new(Vec::new()),
                list_calls: AtomicUsize::new(0),
                fail_list: Mutex::new(false),
                fail_publish: Mutex::new(None),
                contents: Mutex::new(HashMap::new()),
            }
        }
    }

    impl DeliveryArtifactsClient for MockArtifactsClient {
        fn list(
            &self,
            _session_id: &str,
            _signal: AbortSignal,
        ) -> ArtifactFuture<Result<Vec<ArtifactInfo>, String>> {
            self.list_calls.fetch_add(1, Ordering::SeqCst);
            let fail = *self.fail_list.lock().unwrap();
            let items = self.items.lock().unwrap().clone();
            Box::pin(async move {
                if fail {
                    Err("artifacts unsupported".to_owned())
                } else {
                    Ok(items)
                }
            })
        }

        fn publish(
            &self,
            _session_id: &str,
            input: PublishArtifactInput,
            _signal: AbortSignal,
        ) -> ArtifactFuture<Result<ArtifactInfo, String>> {
            let err = self.fail_publish.lock().unwrap().clone();
            if let Some(msg) = err {
                return Box::pin(async move { Err(msg) });
            }
            let artifact = ArtifactInfo {
                id: input.id.unwrap_or_else(|| "art_1".to_owned()),
                title: input.title.unwrap_or_else(|| "Demo".to_owned()),
                revisions: vec![ArtifactRevision {
                    id: "rev_1".to_owned(),
                    created: 1_700_000_000_000,
                    entry: input.entry,
                    files: BTreeMap::from([("index.html".to_owned(), "sha1".to_owned())]),
                }],
            };
            self.items.lock().unwrap().push(artifact.clone());
            Box::pin(async move { Ok(artifact) })
        }

        fn content(
            &self,
            request: ArtifactContentRequest,
            _signal: AbortSignal,
        ) -> ArtifactFuture<Result<String, String>> {
            let value = self
                .contents
                .lock()
                .unwrap()
                .get(&(request.artifact_id, request.revision_id, request.file))
                .cloned();
            Box::pin(async move { value.ok_or_else(|| "not found".to_owned()) })
        }
    }

    fn props(
        client: Arc<MockArtifactsClient>,
        session_id: &str,
        visible: bool,
        connected: bool,
        section: DeliverySection,
    ) -> DeliveryArtifactsProps {
        DeliveryArtifactsProps {
            session: DeliveryArtifactsSession {
                id: session_id.to_owned(),
                server_id: "srv_1".to_owned(),
                connected,
                client,
            },
            visible,
            section,
        }
    }

    #[tokio::test]
    async fn enabled_gating_polling_interval_and_publish_invalidation() {
        let client = Arc::new(MockArtifactsClient::new());
        let controller = create_delivery_artifacts(
            props(client.clone(), "ses_1", true, true, DeliverySection::Overview),
            AbortSignal::new(),
        );

        // Disabled on non-artifacts section.
        assert!(!controller.enabled());
        assert_eq!(controller.refetch_interval_ms(), None);
        assert!(!controller.sync().await);
        assert!(controller.snapshot().loading);

        // Enable on Artifacts section.
        controller.set_props(props(
            client.clone(),
            "ses_1",
            true,
            true,
            DeliverySection::Artifacts,
        ));
        assert!(controller.enabled());
        assert_eq!(controller.refetch_interval_ms(), Some(5_000));
        assert!(controller.sync().await);
        assert_eq!(client.list_calls.load(Ordering::SeqCst), 1);
        let snap = controller.snapshot();
        assert!(!snap.loading);
        assert!(!snap.unavailable);
        assert!(snap.items.is_empty());

        // Publish invalidates and refreshes the active query.
        let created = controller
            .publish(PublishArtifactInput {
                source: "reports/demo".to_owned(),
                title: Some("Report".to_owned()),
                entry: "index.html".to_owned(),
                id: None,
                expected_revision: None,
            })
            .await
            .expect("publish ok");
        assert_eq!(created.id, "art_1");
        assert_eq!(client.list_calls.load(Ordering::SeqCst), 2);
        assert_eq!(controller.snapshot().items.len(), 1);

        // Read artifact file content.
        client.contents.lock().unwrap().insert(
            ("art_1".to_owned(), "rev_1".to_owned(), "index.html".to_owned()),
            "PGgxPkhlbGxvPC9oMT4=".to_owned(),
        );
        let content = controller
            .content("art_1", "rev_1", "index.html")
            .await
            .expect("content");
        assert_eq!(content, "PGgxPkhlbGxvPC9oMT4=");
    }

    #[tokio::test]
    async fn publish_error_is_scoped_to_session_and_list_errors_mark_unavailable() {
        let client = Arc::new(MockArtifactsClient::new());
        *client.fail_publish.lock().unwrap() = Some("revision conflict".to_owned());

        let controller = create_delivery_artifacts(
            props(
                client.clone(),
                "ses_1",
                true,
                true,
                DeliverySection::Artifacts,
            ),
            AbortSignal::new(),
        );

        assert!(
            controller
                .publish(PublishArtifactInput {
                    source: "dist".to_owned(),
                    title: None,
                    entry: "index.html".to_owned(),
                    id: Some("art_1".to_owned()),
                    expected_revision: Some("rev_0".to_owned()),
                })
                .await
                .is_err()
        );
        assert_eq!(
            controller.snapshot().publish_error.as_deref(),
            Some("revision conflict")
        );

        // Switching to another session hides the prior session's publish error.
        controller.set_props(props(
            client.clone(),
            "ses_2",
            true,
            true,
            DeliverySection::Artifacts,
        ));
        assert_eq!(controller.snapshot().publish_error, None);

        *client.fail_list.lock().unwrap() = true;
        controller.refresh().await;
        let snap = controller.snapshot();
        assert!(snap.unavailable);
        assert!(!snap.loading);
    }
}
