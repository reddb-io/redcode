//! 1:1 port of `packages/app/src/runtime/server/client.tsx`.

use crate::runtime::persistence::drafts::set_media_blob_loader;
use crate::runtime::persistence::storage::KvStorage;
use crate::runtime::persistence::uuid::uuid;
use crate::runtime::platform::platform::PlatformKind;
use crate::runtime::server::api::{
    ClientInfo, ClientSurface, ServerApi, ServerRequestOptions, create_api_for_server,
};
use crate::runtime::server::media::{
    MediaCache, MediaCacheOptions, MediaFetcher, ObjectUrlStore, create_media_cache,
};
use crate::runtime::server::persistence::ServerHttpBase;
use crate::runtime::server::refcount::{RefCountLease, RefCountMap, create_ref_count_map};
use crate::runtime::server::registry::{ServerConnection, ServerConnectionAny};
use crate::runtime::server::request_queue::{
    BoxFuture, QueuedHttpRequest, RequestQueue, RequestQueueError, RequestQueueInput,
    create_request_queue,
};
use crate::runtime::server::scope::ServerScope;
use crate::runtime::server::server_sync::endpoint_machine::{
    EndpointSyncEffect, EndpointSyncEvent, EndpointSyncState, create_endpoint_sync_state,
    transition_endpoint_sync,
};
use crate::session::requests::websearch::AbortSignal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub const CLIENT_ID_STORAGE_KEY: &str = "redcode.client.id";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ServerConnectionStatus {
    Connecting,
    Connected,
    Reconnecting,
    Disconnected,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenCodeEventLocation {
    pub directory: String,
    #[serde(rename = "workspaceID", skip_serializing_if = "Option::is_none")]
    pub workspace_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OpenCodeEvent {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created: Option<u64>,
    #[serde(rename = "type")]
    pub r#type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<OpenCodeEventLocation>,
    pub data: Value,
}

pub type EventHandlerFn = Arc<dyn Fn(&Arc<OpenCodeEvent>) + Send + Sync>;
pub type UnsubscribeFn = Box<dyn FnOnce() + Send>;

struct TypedListener {
    id: u64,
    event_type: String,
    directory: Option<String>,
    handler: EventHandlerFn,
}

struct AllListener {
    id: u64,
    directory: Option<String>,
    handler: EventHandlerFn,
}

#[derive(Default)]
struct EventBusInner {
    next_id: u64,
    typed: Vec<TypedListener>,
    all: Vec<AllListener>,
}

#[derive(Clone)]
pub struct OpenCodeEventStream {
    bus: Arc<Mutex<EventBusInner>>,
    directory: Option<String>,
}

impl OpenCodeEventStream {
    pub fn on(
        &self,
        event_type: impl Into<String>,
        handler: impl Fn(&Arc<OpenCodeEvent>) + Send + Sync + 'static,
    ) -> UnsubscribeFn {
        let mut bus = self.bus.lock().unwrap();
        let id = bus.next_id;
        bus.next_id += 1;
        bus.typed.push(TypedListener {
            id,
            event_type: event_type.into(),
            directory: self.directory.clone(),
            handler: Arc::new(handler),
        });
        let bus_ref = Arc::clone(&self.bus);
        Box::new(move || {
            bus_ref.lock().unwrap().typed.retain(|entry| entry.id != id);
        })
    }

    pub fn listen(
        &self,
        handler: impl Fn(&Arc<OpenCodeEvent>) + Send + Sync + 'static,
    ) -> UnsubscribeFn {
        let mut bus = self.bus.lock().unwrap();
        let id = bus.next_id;
        bus.next_id += 1;
        bus.all.push(AllListener {
            id,
            directory: self.directory.clone(),
            handler: Arc::new(handler),
        });
        let bus_ref = Arc::clone(&self.bus);
        Box::new(move || {
            bus_ref.lock().unwrap().all.retain(|entry| entry.id != id);
        })
    }
}

#[derive(Clone)]
pub struct OpenCodeEventSource {
    stream: OpenCodeEventStream,
}

impl OpenCodeEventSource {
    pub fn on(
        &self,
        event_type: impl Into<String>,
        handler: impl Fn(&Arc<OpenCodeEvent>) + Send + Sync + 'static,
    ) -> UnsubscribeFn {
        self.stream.on(event_type, handler)
    }

    pub fn listen(
        &self,
        handler: impl Fn(&Arc<OpenCodeEvent>) + Send + Sync + 'static,
    ) -> UnsubscribeFn {
        self.stream.listen(handler)
    }

    pub fn location(&self, directory: impl Into<String>) -> OpenCodeEventStream {
        OpenCodeEventStream {
            bus: Arc::clone(&self.stream.bus),
            directory: Some(directory.into()),
        }
    }
}

pub struct OpenCodeEventSourceHandle {
    pub event: OpenCodeEventSource,
    bus: Arc<Mutex<EventBusInner>>,
}

impl OpenCodeEventSourceHandle {
    pub fn publish(&self, event: Arc<OpenCodeEvent>) {
        let event_dir = event.location.as_ref().map(|loc| loc.directory.as_str());
        let (typed_handlers, all_handlers) = {
            let bus = self.bus.lock().unwrap();
            let typed: Vec<EventHandlerFn> = bus
                .typed
                .iter()
                .filter(|entry| {
                    entry.event_type == event.r#type
                        && entry
                            .directory
                            .as_deref()
                            .is_none_or(|dir| event_dir == Some(dir))
                })
                .map(|entry| Arc::clone(&entry.handler))
                .collect();
            let all: Vec<EventHandlerFn> = bus
                .all
                .iter()
                .filter(|entry| {
                    entry
                        .directory
                        .as_deref()
                        .is_none_or(|dir| event_dir == Some(dir))
                })
                .map(|entry| Arc::clone(&entry.handler))
                .collect();
            (typed, all)
        };

        for handler in typed_handlers {
            handler(&event);
        }
        for handler in all_handlers {
            handler(&event);
        }
    }

    pub fn dispose(&self) {
        let mut bus = self.bus.lock().unwrap();
        bus.typed.clear();
        bus.all.clear();
    }
}

pub fn create_open_code_event_source() -> OpenCodeEventSourceHandle {
    let bus = Arc::new(Mutex::new(EventBusInner::default()));
    let stream = OpenCodeEventStream {
        bus: Arc::clone(&bus),
        directory: None,
    };
    OpenCodeEventSourceHandle {
        event: OpenCodeEventSource { stream },
        bus,
    }
}

#[derive(Clone, Debug)]
pub struct ServerHttpRequest {
    pub method: String,
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub signal: AbortSignal,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ServerHttpResponse {
    pub status: u16,
    pub body: Value,
}

pub type TransportFetchFn = Arc<
    dyn Fn(ServerHttpRequest) -> BoxFuture<Result<ServerHttpResponse, RequestQueueError>>
        + Send
        + Sync,
>;

struct PendingHeaderEntry {
    id: u64,
    headers: BTreeMap<String, String>,
}

type PendingHeadersMap = Arc<Mutex<HashMap<(String, String), VecDeque<PendingHeaderEntry>>>>;

static NEXT_PTY_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PtyClient {
    pub id: u64,
    pub url: String,
    pub api: ServerApi,
}

impl PtyClient {
    pub fn new(api: ServerApi, url: impl Into<String>) -> Self {
        Self {
            id: NEXT_PTY_ID.fetch_add(1, Ordering::SeqCst),
            url: url.into(),
            api,
        }
    }
}

struct PendingHeaderGuard {
    id: u64,
    key: (String, String),
    pending: PendingHeadersMap,
}

impl Drop for PendingHeaderGuard {
    fn drop(&mut self) {
        let mut map = self.pending.lock().unwrap();
        if let Some(queue) = map.get_mut(&self.key) {
            queue.retain(|entry| entry.id != self.id);
            if queue.is_empty() {
                map.remove(&self.key);
            }
        }
    }
}

pub struct TransportApi {
    pub api: ServerApi,
    queue: RequestQueue<ServerHttpResponse>,
    pending_headers: PendingHeadersMap,
    next_req_id: Arc<AtomicU64>,
}

impl TransportApi {
    fn execute(
        &self,
        method: &str,
        path: &str,
        headers: BTreeMap<String, String>,
        signal: Option<AbortSignal>,
    ) -> BoxFuture<Result<ServerHttpResponse, RequestQueueError>> {
        let full_url = format!("{}{}", self.api.base_url.trim_end_matches('/'), path);
        let key = (method.to_string(), full_url.clone());
        let id = self.next_req_id.fetch_add(1, Ordering::SeqCst);

        self.pending_headers
            .lock()
            .unwrap()
            .entry(key.clone())
            .or_default()
            .push_back(PendingHeaderEntry { id, headers });

        let guard = PendingHeaderGuard {
            id,
            key,
            pending: Arc::clone(&self.pending_headers),
        };

        let fut = self.queue.fetch(QueuedHttpRequest {
            method: method.to_string(),
            url: full_url,
            signal,
        });

        Box::pin(async move {
            let _guard = guard;
            fut.await
        })
    }

    pub fn request(
        &self,
        method: &str,
        path: &str,
        options: Option<&ServerRequestOptions>,
        signal: Option<AbortSignal>,
    ) -> BoxFuture<Result<ServerHttpResponse, RequestQueueError>> {
        let headers = self.api.request_headers(options);
        self.execute(method, path, headers, signal)
    }

    pub fn media_request(
        &self,
        method: &str,
        path: &str,
        options: Option<&ServerRequestOptions>,
        signal: Option<AbortSignal>,
    ) -> BoxFuture<Result<ServerHttpResponse, RequestQueueError>> {
        let headers = self.api.media_request_headers(options);
        self.execute(method, path, headers, signal)
    }

    pub fn server_info(&self) -> BoxFuture<Result<ServerHttpResponse, RequestQueueError>> {
        self.request("GET", "/api/info", None, None)
    }
}

struct TransportSnapshot {
    http: ServerHttpBase,
    api: Arc<TransportApi>,
    pty: PtyClient,
}

pub struct ServerTransportInput {
    pub http: ServerHttpBase,
    pub fetch: Option<TransportFetchFn>,
    pub client: Option<ClientInfo>,
}

pub struct ServerTransport {
    queue: RequestQueue<ServerHttpResponse>,
    client: Option<ClientInfo>,
    pending_headers: PendingHeadersMap,
    next_req_id: Arc<AtomicU64>,
    current: Mutex<TransportSnapshot>,
}

fn default_fetch() -> TransportFetchFn {
    Arc::new(|req| {
        Box::pin(async move {
            Err(RequestQueueError::Other(format!(
                "No transport fetch configured for {} {}",
                req.method, req.url
            )))
        })
    })
}

fn same_endpoint(a: &ServerHttpBase, b: &ServerHttpBase) -> bool {
    a.url == b.url && a.password == b.password
}

impl ServerTransport {
    fn build(
        endpoint: &ServerHttpBase,
        client: Option<&ClientInfo>,
        queue: &RequestQueue<ServerHttpResponse>,
        pending_headers: &PendingHeadersMap,
        next_req_id: &Arc<AtomicU64>,
    ) -> TransportSnapshot {
        let http = ServerHttpBase {
            url: endpoint.url.clone(),
            password: endpoint.password.clone(),
        };
        let server_api = create_api_for_server(&http, client);
        let pty = PtyClient::new(server_api.clone(), http.url.clone());
        let api = Arc::new(TransportApi {
            api: server_api,
            queue: queue.clone(),
            pending_headers: Arc::clone(pending_headers),
            next_req_id: Arc::clone(next_req_id),
        });
        TransportSnapshot { http, api, pty }
    }

    pub fn update(&self, http: ServerHttpBase) -> Arc<TransportApi> {
        let mut current = self.current.lock().unwrap();
        if same_endpoint(&http, &current.http) {
            return Arc::clone(&current.api);
        }
        *current = Self::build(
            &http,
            self.client.as_ref(),
            &self.queue,
            &self.pending_headers,
            &self.next_req_id,
        );
        Arc::clone(&current.api)
    }

    pub fn url(&self) -> String {
        self.current.lock().unwrap().http.url.clone()
    }

    pub fn http(&self) -> ServerHttpBase {
        self.current.lock().unwrap().http.clone()
    }

    pub fn api(&self) -> Arc<TransportApi> {
        Arc::clone(&self.current.lock().unwrap().api)
    }

    pub fn pty(&self) -> PtyClient {
        self.current.lock().unwrap().pty.clone()
    }

    pub fn dispose(&self) {
        self.queue.dispose();
    }
}

pub fn create_server_transport(input: ServerTransportInput) -> ServerTransport {
    let fetch = input.fetch.unwrap_or_else(default_fetch);
    let pending_headers: PendingHeadersMap = Arc::new(Mutex::new(HashMap::new()));
    let pending_for_queue = Arc::clone(&pending_headers);

    let queue = create_request_queue(RequestQueueInput {
        fetch: Arc::new(move |method, url, signal| {
            let headers = {
                let mut map = pending_for_queue.lock().unwrap();
                let key = (method.clone(), url.clone());
                let popped = map.get_mut(&key).and_then(VecDeque::pop_front);
                if map.get(&key).is_some_and(VecDeque::is_empty) {
                    map.remove(&key);
                }
                popped.map(|entry| entry.headers).unwrap_or_default()
            };
            fetch(ServerHttpRequest {
                method,
                url,
                headers,
                signal,
            })
        }),
        limit: None,
        slow_limit: None,
        stall_ms: None,
        headers_timeout_ms: None,
        setup_headers_timeout_ms: None,
        log: None,
        now: None,
    });

    let next_req_id = Arc::new(AtomicU64::new(1));
    let snapshot = ServerTransport::build(
        &input.http,
        input.client.as_ref(),
        &queue,
        &pending_headers,
        &next_req_id,
    );

    ServerTransport {
        queue,
        client: input.client,
        pending_headers,
        next_req_id,
        current: Mutex::new(snapshot),
    }
}

pub fn client_identity(
    platform_kind: PlatformKind,
    window_id: Option<&str>,
    version: Option<String>,
    storage: Option<&dyn KvStorage>,
) -> ClientInfo {
    if platform_kind == PlatformKind::Desktop {
        return ClientInfo {
            id: window_id.unwrap_or_default().to_string(),
            surface: ClientSurface::Desktop,
            version,
        };
    }

    let existing = storage
        .and_then(|store| store.get_item(CLIENT_ID_STORAGE_KEY).ok().flatten())
        .filter(|value| !value.is_empty());

    let id = match existing {
        Some(value) => value,
        None => {
            let generated = uuid();
            if let Some(store) = storage {
                let _ = store.set_item(CLIENT_ID_STORAGE_KEY, &generated);
            }
            generated
        }
    };

    ClientInfo {
        id,
        surface: ClientSurface::Web,
        version,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerConnectionState {
    pub status: ServerConnectionStatus,
    pub attempt: u32,
    pub error: Option<String>,
}

impl Default for ServerConnectionState {
    fn default() -> Self {
        Self {
            status: ServerConnectionStatus::Disconnected,
            attempt: 0,
            error: None,
        }
    }
}

#[derive(Clone)]
pub struct LocationContext {
    pub directory: String,
    pub event: OpenCodeEventStream,
}

pub type ReconnectFn =
    Arc<dyn Fn(AbortSignal) -> BoxFuture<Result<ServerHttpBase, String>> + Send + Sync>;
pub type ResyncCallbackFn = Arc<dyn Fn(&str) + Send + Sync>;

struct NoopMediaFetcher;

impl MediaFetcher for NoopMediaFetcher {
    fn get_media(&self, _hash: &str) -> BoxFuture<Result<Vec<u8>, String>> {
        Box::pin(async { Err("No media fetcher configured".to_string()) })
    }
}

struct NoopObjectUrlStore;

impl ObjectUrlStore for NoopObjectUrlStore {
    fn create_object_url(&self, _bytes: &[u8], _mime: &str) -> String {
        format!("blob:noop-{}", uuid())
    }

    fn revoke_object_url(&self, _url: &str) {}
}

pub struct CreateServerSdkInput {
    pub server: ServerConnectionAny,
    pub scope: ServerScope,
    pub platform_kind: PlatformKind,
    pub window_id: Option<String>,
    pub version: Option<String>,
    pub storage: Option<Arc<dyn KvStorage>>,
    pub fetch: Option<TransportFetchFn>,
    pub media_fetcher: Option<Arc<dyn MediaFetcher>>,
    pub object_url_store: Option<Arc<dyn ObjectUrlStore>>,
    pub reconnect: Option<ReconnectFn>,
    pub on_resync: Option<ResyncCallbackFn>,
}

pub struct ServerSDK {
    server: ServerConnectionAny,
    scope: ServerScope,
    server_key: String,
    transport: ServerTransport,
    media: MediaCache,
    events: OpenCodeEventSourceHandle,
    endpoint: Mutex<EndpointSyncState>,
    connection: Mutex<ServerConnectionState>,
    reconnect_fn: Option<ReconnectFn>,
    on_resync: Option<ResyncCallbackFn>,
    dir_contexts: RefCountMap<LocationContext>,
}

impl ServerSDK {
    pub fn server(&self) -> &ServerConnectionAny {
        &self.server
    }

    pub fn scope(&self) -> &ServerScope {
        &self.scope
    }

    pub fn url(&self) -> String {
        self.transport.url()
    }

    pub fn http(&self) -> ServerHttpBase {
        self.transport.http()
    }

    pub fn api(&self) -> Arc<TransportApi> {
        self.transport.api()
    }

    pub fn media(&self) -> &MediaCache {
        &self.media
    }

    pub fn pty(&self) -> PtyClient {
        self.transport.pty()
    }

    pub fn connection(&self) -> ServerConnectionState {
        self.connection.lock().unwrap().clone()
    }

    pub fn set_connection_state(
        &self,
        status: ServerConnectionStatus,
        attempt: u32,
        error: Option<String>,
    ) {
        let mut conn = self.connection.lock().unwrap();
        conn.status = status;
        conn.attempt = attempt;
        conn.error = error;
    }

    pub fn event(&self) -> &OpenCodeEventSource {
        &self.events.event
    }

    pub fn publish_event(&self, event: Arc<OpenCodeEvent>) {
        self.events.publish(event);
    }

    pub fn ensure_dir_sdk_context(
        &self,
        directory: &str,
    ) -> (LocationContext, RefCountLease<LocationContext>) {
        self.dir_contexts.acquire(directory)
    }

    fn dispatch_endpoint(&self, event: EndpointSyncEvent) {
        let effects = {
            let mut state = self.endpoint.lock().unwrap();
            let result = transition_endpoint_sync(&state, event);
            *state = result.state;
            result.effects
        };
        for effect in effects {
            match effect {
                EndpointSyncEffect::TransportUpdate { http } => {
                    self.transport.update(http);
                }
                EndpointSyncEffect::StreamResync => {
                    if let Some(ref on_resync) = self.on_resync {
                        on_resync("Server endpoint changed");
                    }
                }
            }
        }
    }

    pub fn report_endpoint(&self, http: ServerHttpBase) {
        if matches!(
            self.server,
            ServerConnectionAny::Extension(_) | ServerConnectionAny::Sidecar(_)
        ) {
            self.dispatch_endpoint(EndpointSyncEvent::EndpointReported { http });
        }
    }

    pub async fn reconnect(&self, signal: AbortSignal) -> Result<Arc<TransportApi>, String> {
        let Some(ref reconnect_fn) = self.reconnect_fn else {
            return Ok(self.transport.api());
        };
        self.dispatch_endpoint(EndpointSyncEvent::ResolveStarted);
        let attempt = match &*self.endpoint.lock().unwrap() {
            EndpointSyncState::Resolving { attempt, .. } => *attempt,
            _ => return Ok(self.transport.api()),
        };

        match reconnect_fn(signal).await {
            Ok(http) => {
                self.dispatch_endpoint(EndpointSyncEvent::ResolveSucceeded { attempt, http });
                Ok(self.transport.api())
            }
            Err(err) => {
                self.dispatch_endpoint(EndpointSyncEvent::ResolveFailed { attempt });
                Err(err)
            }
        }
    }

    pub fn handle_system_resume(&self) {
        if let Some(ref on_resync) = self.on_resync {
            on_resync("System resumed from sleep");
        }
    }

    pub fn dispose(&self) {
        set_media_blob_loader(&self.server_key, None);
        self.media.dispose();
        self.dispatch_endpoint(EndpointSyncEvent::Disposed);
        self.transport.dispose();
        self.events.dispose();
    }
}

pub fn create_server_sdk_context(input: CreateServerSdkInput) -> ServerSDK {
    let identity = client_identity(
        input.platform_kind,
        input.window_id.as_deref(),
        input.version,
        input.storage.as_deref(),
    );
    let initial_http = input.server.http().clone();
    let transport = create_server_transport(ServerTransportInput {
        http: initial_http.clone(),
        fetch: input.fetch,
        client: Some(identity),
    });
    let media = create_media_cache(
        input
            .media_fetcher
            .unwrap_or_else(|| Arc::new(NoopMediaFetcher)),
        input
            .object_url_store
            .unwrap_or_else(|| Arc::new(NoopObjectUrlStore)),
        MediaCacheOptions::default(),
    );

    let server_key = ServerConnection::key(&input.server).to_string();
    let media_for_loader = media.clone();
    set_media_blob_loader(
        &server_key,
        Some(Arc::new(move |uri: String| {
            let media = media_for_loader.clone();
            Box::pin(async move { media.load(&uri, None, None).await.ok().flatten() })
        })),
    );

    let events = create_open_code_event_source();
    let event_source = events.event.clone();
    let dir_contexts = create_ref_count_map(
        move |dir| LocationContext {
            directory: dir.to_string(),
            event: event_source.location(dir),
        },
        None,
        None,
    );

    let reconnect_fn = match &input.server {
        ServerConnectionAny::Extension(_) | ServerConnectionAny::Sidecar(_) => input.reconnect,
        ServerConnectionAny::Http(_) => None,
    };

    let endpoint = Mutex::new(create_endpoint_sync_state(&initial_http));

    ServerSDK {
        server: input.server,
        scope: input.scope,
        server_key,
        transport,
        media,
        events,
        endpoint,
        connection: Mutex::new(ServerConnectionState::default()),
        reconnect_fn,
        on_resync: input.on_resync,
        dir_contexts,
    }
}

pub fn use_server_sdk(sdk: &ServerSDK) -> &ServerSDK {
    sdk
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::persistence::storage::MemoryKvStorage;
    use crate::util::base64::bytes_to_base64;
    use serde_json::json;

    fn permission_event() -> Arc<OpenCodeEvent> {
        Arc::new(OpenCodeEvent {
            id: "evt_permission".to_string(),
            created: Some(1),
            r#type: "permission.asked".to_string(),
            location: Some(OpenCodeEventLocation {
                directory: "/repo".to_string(),
                workspace_id: Some("workspace_1".to_string()),
            }),
            data: json!({
                "id": "perm_1",
                "sessionID": "ses_1",
                "action": "read",
                "resources": ["src/**"],
                "source": { "type": "tool", "messageID": "msg_1", "id": "call_1" },
            }),
        })
    }

    #[test]
    fn publishes_the_original_current_event_with_exact_data() {
        let server = create_open_code_event_source();
        let received = Arc::new(Mutex::new(Vec::<Arc<OpenCodeEvent>>::new()));
        let request_id = Arc::new(Mutex::new(None::<String>));

        let request_id_ref = Arc::clone(&request_id);
        let _off_on = server.event.on("permission.asked", move |event| {
            *request_id_ref.lock().unwrap() = event
                .data
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_string);
        });
        let received_ref = Arc::clone(&received);
        let _off_listen = server.event.listen(move |event| {
            received_ref.lock().unwrap().push(Arc::clone(event));
        });

        let permission = permission_event();
        server.publish(Arc::clone(&permission));

        assert_eq!(request_id.lock().unwrap().as_deref(), Some("perm_1"));
        let items = received.lock().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0], permission);
        assert!(Arc::ptr_eq(&items[0], &permission));
        server.dispose();
    }

    #[test]
    fn filters_locations_without_changing_workspace_identity() {
        let server = create_open_code_event_source();
        let repo = Arc::new(Mutex::new(Vec::<Arc<OpenCodeEvent>>::new()));
        let other = Arc::new(Mutex::new(Vec::<Arc<OpenCodeEvent>>::new()));
        let all = Arc::new(Mutex::new(Vec::<Arc<OpenCodeEvent>>::new()));
        let workspace_id = Arc::new(Mutex::new(None::<String>));

        let global = Arc::new(OpenCodeEvent {
            id: "evt_connected".to_string(),
            created: None,
            r#type: "server.connected".to_string(),
            location: None,
            data: json!({}),
        });

        let repo_events = server.event.location("/repo");
        let workspace_id_ref = Arc::clone(&workspace_id);
        let _off_repo_on = repo_events.on("permission.asked", move |event| {
            *workspace_id_ref.lock().unwrap() = event
                .location
                .as_ref()
                .and_then(|loc| loc.workspace_id.clone());
        });
        let repo_ref = Arc::clone(&repo);
        let _off_repo_listen = repo_events.listen(move |event| {
            repo_ref.lock().unwrap().push(Arc::clone(event));
        });
        let other_ref = Arc::clone(&other);
        let _off_other = server.event.location("/other").listen(move |event| {
            other_ref.lock().unwrap().push(Arc::clone(event));
        });
        let all_ref = Arc::clone(&all);
        let _off_all = server.event.listen(move |event| {
            all_ref.lock().unwrap().push(Arc::clone(event));
        });

        let permission = permission_event();
        server.publish(Arc::clone(&permission));
        server.publish(Arc::clone(&global));

        assert_eq!(*repo.lock().unwrap(), vec![Arc::clone(&permission)]);
        assert_eq!(workspace_id.lock().unwrap().as_deref(), Some("workspace_1"));
        assert!(other.lock().unwrap().is_empty());
        assert_eq!(*all.lock().unwrap(), vec![permission, global]);
        server.dispose();
    }

    #[test]
    fn isolates_servers_and_clears_subscriptions_with_their_owner() {
        let first = create_open_code_event_source();
        let second = create_open_code_event_source();
        let first_count = Arc::new(Mutex::new(0usize));
        let second_count = Arc::new(Mutex::new(0usize));

        let f_ref = Arc::clone(&first_count);
        let _off1 = first.event.listen(move |_| {
            *f_ref.lock().unwrap() += 1;
        });
        let s_ref = Arc::clone(&second_count);
        let _off2 = second.event.listen(move |_| {
            *s_ref.lock().unwrap() += 1;
        });

        let permission = permission_event();
        first.publish(Arc::clone(&permission));
        first.dispose();
        first.publish(Arc::clone(&permission));
        second.publish(permission);

        assert_eq!(*first_count.lock().unwrap(), 1);
        assert_eq!(*second_count.lock().unwrap(), 1);
        second.dispose();
    }

    #[tokio::test]
    async fn rotates_http_and_pty_clients_together() {
        let requests = Arc::new(Mutex::new(Vec::<(String, Option<String>)>::new()));
        let requests_ref = Arc::clone(&requests);

        let fetch: TransportFetchFn = Arc::new(move |req| {
            let requests_ref = Arc::clone(&requests_ref);
            Box::pin(async move {
                let auth = req
                    .headers
                    .get("Authorization")
                    .or_else(|| req.headers.get("authorization"))
                    .cloned();
                requests_ref.lock().unwrap().push((req.url.clone(), auth));
                Ok(ServerHttpResponse {
                    status: 200,
                    body: json!({
                        "version": "2.0.0-test",
                        "pid": 1,
                        "urls": [req.url],
                        "paths": { "tmp": "/tmp/opencode" },
                    }),
                })
            })
        });

        let transport = create_server_transport(ServerTransportInput {
            http: ServerHttpBase {
                url: "http://127.0.0.1:4100".to_string(),
                password: Some("first".to_string()),
            },
            fetch: Some(fetch),
            client: None,
        });

        let initial_pty = transport.pty();

        transport.api().server_info().await.unwrap();

        let replacement = transport.update(ServerHttpBase {
            url: "http://127.0.0.1:4200".to_string(),
            password: Some("second".to_string()),
        });

        transport.api().server_info().await.unwrap();

        assert!(Arc::ptr_eq(&replacement, &transport.api()));
        assert_ne!(transport.pty(), initial_pty);
        assert_eq!(transport.url(), "http://127.0.0.1:4200");
        assert_eq!(
            *requests.lock().unwrap(),
            vec![
                (
                    "http://127.0.0.1:4100/api/info".to_string(),
                    Some(format!("Basic {}", bytes_to_base64(b"opencode:first"))),
                ),
                (
                    "http://127.0.0.1:4200/api/info".to_string(),
                    Some(format!("Basic {}", bytes_to_base64(b"opencode:second"))),
                ),
            ]
        );
        transport.dispose();
    }

    #[test]
    fn client_identity_uses_window_id_on_desktop_and_persists_uuid_on_web() {
        let desktop = client_identity(
            PlatformKind::Desktop,
            Some("win-42"),
            Some("1.0.0".to_string()),
            None,
        );
        assert_eq!(desktop.id, "win-42");
        assert_eq!(desktop.surface, ClientSurface::Desktop);
        assert_eq!(desktop.version.as_deref(), Some("1.0.0"));

        let storage = MemoryKvStorage::new();
        let web_first = client_identity(PlatformKind::Web, None, None, Some(&storage));
        let web_second = client_identity(PlatformKind::Web, None, None, Some(&storage));
        assert!(!web_first.id.is_empty());
        assert_eq!(web_first.id, web_second.id);
        assert_eq!(web_first.surface, ClientSurface::Web);
    }
}
