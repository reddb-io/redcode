//! 1:1 port of `packages/gui-extensions/src/browser/network.ts`.

use super::binary_tunnel::{
    BinaryTunnel, BinaryTunnelError, BinaryTunnelInput, BoxFuture, TicketIssuer, TunnelAttachment,
    TunnelConnector, TunnelLocation, TunnelServer, TunnelStream, TunnelTicket,
    create_binary_tunnel,
};
use super::policy::server_bypass;
use crate::gui_extensions::sdk::AbortSignal;
use crate::plugin_browser::rpc::{TunnelRead, TunnelTarget};
use crate::util::base64::bytes_to_base64;
use anyhow::{Result, anyhow};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Icons larger than this are not worth reducing; sites list a favicon of a few kilobytes.
pub const MAX_ICON_BYTES: usize = 256 * 1024;

/// Maximum time in milliseconds allowed to fetch a page icon before aborting.
pub const ICON_TIMEOUT_MS: u64 = 5_000;

/// HTTP Basic authentication realm advertised by the local browser proxy.
pub const PROXY_REALM: &str = "OpenCode Browser Proxy";

/// A fetched page icon's normalized MIME type and raw bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FetchedIcon {
    pub mime: String,
    pub data: Vec<u8>,
}

/// A server endpoint main can call, with its credentials (`ServerEndpoint` from `sdk/main.ts`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerEndpoint {
    pub id: String,
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub local: bool,
    pub username: Option<String>,
    pub password: Option<String>,
}

/// Username/password pair protecting the local loopback proxy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProxyCredentials {
    pub username: String,
    pub password: String,
}

/// Electron `Session.setProxy` configuration payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProxyConfig {
    pub mode: String,
    pub proxy_rules: String,
    pub proxy_bypass_rules: String,
}

/// Electron `AuthInfo` subset inspected by `attach` and `icon` proxy login handlers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProxyAuthInfo {
    pub is_proxy: bool,
    pub scheme: String,
    pub host: String,
    pub port: u16,
    pub realm: String,
}

/// Login listener callback registered on a [`NetworkWebContents`].
pub type LoginHandler = Arc<dyn Fn(&ProxyAuthInfo) -> Option<(String, String)> + Send + Sync>;

/// Removes a login listener from a [`NetworkWebContents`].
pub type DetachLogin = Box<dyn FnOnce() + Send>;

/// Headless abstraction over Electron's `WebContents` network hooks.
pub trait NetworkWebContents: Send + Sync {
    fn on_login(&self, handler: LoginHandler) -> DetachLogin;
    fn set_webrtc_ip_handling_policy(&self, policy: &str);
}

/// Streamed HTTP response returned by [`PartitionSession::request_icon`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconHttpResponse {
    pub status_code: u16,
    pub content_type: Option<String>,
    pub chunks: Vec<Vec<u8>>,
}

/// Request descriptor passed to [`PartitionSession::request_icon`].
pub struct IconHttpRequest {
    pub url: String,
    pub use_session_cookies: bool,
    pub redirect: &'static str,
    pub on_login: LoginHandler,
}

/// Headless abstraction over an Electron `Session` partition (`session.fromPartition`).
pub trait PartitionSession: Send + Sync {
    fn set_proxy(&self, config: ProxyConfig) -> BoxFuture<std::result::Result<(), String>>;
    fn close_all_connections(&self) -> BoxFuture<std::result::Result<(), String>>;
    fn request_icon(
        &self,
        request: IconHttpRequest,
    ) -> BoxFuture<std::result::Result<IconHttpResponse, String>>;
}

/// Resolves an Electron session partition by partition string.
pub trait PartitionProvider: Send + Sync {
    #[allow(clippy::wrong_self_convention)]
    fn from_partition(&self, partition: &str) -> Arc<dyn PartitionSession>;
}

/// Typed RPC client surface matching `RpcClient<typeof Browser.Definition, unknown>`.
pub trait BrowserRpcClient: Send + Sync {
    fn tunnel_ticket(
        &self,
        attachment: TunnelAttachment,
        location: TunnelLocation,
        signal: AbortSignal,
    ) -> BoxFuture<std::result::Result<TunnelTicket, BinaryTunnelError>>;

    fn tunnel_open(
        &self,
        attachment: TunnelAttachment,
        location: TunnelLocation,
        target: TunnelTarget,
        signal: AbortSignal,
    ) -> BoxFuture<std::result::Result<String, String>>;

    fn tunnel_read(
        &self,
        attachment: TunnelAttachment,
        location: TunnelLocation,
        tunnel_id: String,
        signal: AbortSignal,
    ) -> BoxFuture<std::result::Result<TunnelRead, String>>;

    fn tunnel_write(
        &self,
        attachment: TunnelAttachment,
        location: TunnelLocation,
        tunnel_id: String,
        data_base64: String,
        end: bool,
        signal: AbortSignal,
    ) -> BoxFuture<std::result::Result<(), String>>;

    fn tunnel_close(
        &self,
        attachment: TunnelAttachment,
        location: TunnelLocation,
        tunnel_id: String,
    ) -> BoxFuture<std::result::Result<(), String>>;
}

pub type TunnelOpenFn =
    Arc<dyn Fn(TunnelTarget, AbortSignal) -> BoxFuture<std::result::Result<String, String>> + Send + Sync>;
pub type TunnelReadFn =
    Arc<dyn Fn(String, AbortSignal) -> BoxFuture<std::result::Result<TunnelRead, String>> + Send + Sync>;
pub type TunnelWriteFn = Arc<
    dyn Fn(String, Vec<u8>, bool, AbortSignal) -> BoxFuture<std::result::Result<(), String>>
        + Send
        + Sync,
>;
pub type TunnelCloseFn =
    Arc<dyn Fn(String) -> BoxFuture<std::result::Result<(), String>> + Send + Sync>;
pub type BinaryStreamOpener = Arc<
    dyn Fn(TunnelTarget, AbortSignal) -> BoxFuture<std::result::Result<Option<TunnelStream>, BinaryTunnelError>>
        + Send
        + Sync,
>;

/// RPC transport and optional binary-stream fast path handed to [`BrowserProxyFactory::make`].
#[derive(Clone)]
pub struct ProxyTransport {
    pub open: TunnelOpenFn,
    pub read: TunnelReadFn,
    pub write: TunnelWriteFn,
    pub close: TunnelCloseFn,
    pub open_stream: BinaryStreamOpener,
}

/// Running local proxy handle returned by [`BrowserProxyFactory::make`].
pub trait BrowserProxyHandle: Send + Sync {
    fn url(&self) -> &str;
    fn host(&self) -> &str;
    fn port(&self) -> u16;
    fn credentials(&self) -> &ProxyCredentials;
    fn close(&self) -> BoxFuture<()>;
}

/// Factory matching `BrowserProxy.make(transport, binary.open)`.
pub trait BrowserProxyFactory: Send + Sync {
    fn make(
        &self,
        transport: ProxyTransport,
    ) -> BoxFuture<std::result::Result<Arc<dyn BrowserProxyHandle>, String>>;
}

/// Input arguments for [`create_browser_network`].
pub struct BrowserNetworkInput {
    pub rpc: Arc<dyn BrowserRpcClient>,
    pub attachment: TunnelAttachment,
    pub location: TunnelLocation,
    pub partition: String,
    /// The Redcode server this pane belongs to, which the desktop already reaches directly.
    pub server: ServerEndpoint,
    pub connect: TunnelConnector,
    pub proxy_factory: Arc<dyn BrowserProxyFactory>,
    pub partitions: Arc<dyn PartitionProvider>,
}

struct BrowserNetworkInner {
    binary: BinaryTunnel,
    proxy: Arc<dyn BrowserProxyHandle>,
    partition: Arc<dyn PartitionSession>,
    closed: AtomicBool,
}

/// Per-pane browser network stack: binary WebSocket tunnel, loopback HTTP proxy, and isolated Electron partition.
#[derive(Clone)]
pub struct BrowserNetwork {
    inner: Arc<BrowserNetworkInner>,
}

impl BrowserNetwork {
    /// Updates binary tunnel capability negotiation from server `attached` control metadata.
    pub fn negotiate(&self, capabilities: Option<&[String]>) {
        self.inner.binary.negotiate(capabilities);
    }

    /// Attaches proxy login authentication and disables non-proxied WebRTC UDP on `contents`.
    pub fn attach(&self, contents: &dyn NetworkWebContents) -> DetachLogin {
        let proxy = Arc::clone(&self.inner.proxy);
        let login: LoginHandler = Arc::new(move |auth| {
            if !auth.is_proxy
                || auth.scheme != "basic"
                || auth.host != proxy.host()
                || auth.port != proxy.port()
                || auth.realm != PROXY_REALM
            {
                return None;
            }
            let creds = proxy.credentials();
            Some((creds.username.clone(), creds.password.clone()))
        });

        let detach = contents.on_login(login);
        contents.set_webrtc_ip_handling_policy("disable_non_proxied_udp");
        detach
    }

    /// Fetches a page icon through the server's network, as the page loaded it.
    ///
    /// Resolves `None` for anything but a small image: a failure, a timeout, another content type,
    /// or more than [`MAX_ICON_BYTES`].
    pub async fn icon(&self, url: &str) -> Option<FetchedIcon> {
        let proxy = Arc::clone(&self.inner.proxy);
        let on_login: LoginHandler = Arc::new(move |auth| {
            if auth.is_proxy && auth.host == proxy.host() && auth.port == proxy.port() {
                let creds = proxy.credentials();
                Some((creds.username.clone(), creds.password.clone()))
            } else {
                None
            }
        });

        let req = IconHttpRequest {
            url: url.to_owned(),
            use_session_cookies: true,
            redirect: "follow",
            on_login,
        };

        let response = match tokio::time::timeout(
            Duration::from_millis(ICON_TIMEOUT_MS),
            self.inner.partition.request_icon(req),
        )
        .await
        {
            Ok(Ok(resp)) => resp,
            _ => return None,
        };

        let mime = response
            .content_type
            .as_deref()
            .and_then(|raw| raw.split(';').next())
            .map(|part| part.trim().to_ascii_lowercase())
            .unwrap_or_default();

        if response.status_code != 200 || !mime.starts_with("image/") {
            return None;
        }

        let mut data = Vec::new();
        for chunk in response.chunks {
            if data.len().saturating_add(chunk.len()) > MAX_ICON_BYTES {
                return None;
            }
            data.extend_from_slice(&chunk);
        }

        Some(FetchedIcon { mime, data })
    }

    /// Releases the partition connections, proxy listener, and binary tunnel in LIFO finalizer order.
    pub async fn close(&self) {
        if self.inner.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        let _ = self.inner.partition.close_all_connections().await;
        self.inner.proxy.close().await;
        self.inner.binary.close();
    }
}

/// Builds the proxy bypass rule list for the browser's private partition.
pub fn proxy_bypass_rules(server_url: &str) -> String {
    let bypass = server_bypass(server_url);
    if bypass.is_empty() {
        "<-loopback>".to_owned()
    } else {
        format!("<-loopback>;{bypass}")
    }
}

/// Initializes a [`BrowserNetwork`] for one browser pane session.
pub async fn create_browser_network(input: BrowserNetworkInput) -> Result<BrowserNetwork> {
    let rpc = Arc::clone(&input.rpc);
    let attachment = input.attachment.clone();
    let location = input.location.clone();

    let issue: TicketIssuer = {
        let rpc = Arc::clone(&rpc);
        let attachment = attachment.clone();
        let location = location.clone();
        Arc::new(move |signal| rpc.tunnel_ticket(attachment.clone(), location.clone(), signal))
    };

    let binary = create_binary_tunnel(BinaryTunnelInput {
        server: TunnelServer {
            url: input.server.url.clone(),
            headers: input.server.headers.clone(),
        },
        attachment: attachment.clone(),
        location: location.clone(),
        issue,
        connect: input.connect,
        now: None,
    });

    let transport = ProxyTransport {
        open: {
            let rpc = Arc::clone(&rpc);
            let attachment = attachment.clone();
            let location = location.clone();
            Arc::new(move |target, signal| {
                rpc.tunnel_open(attachment.clone(), location.clone(), target, signal)
            })
        },
        read: {
            let rpc = Arc::clone(&rpc);
            let attachment = attachment.clone();
            let location = location.clone();
            Arc::new(move |tunnel_id, signal| {
                rpc.tunnel_read(attachment.clone(), location.clone(), tunnel_id, signal)
            })
        },
        write: {
            let rpc = Arc::clone(&rpc);
            let attachment = attachment.clone();
            let location = location.clone();
            Arc::new(move |tunnel_id, data, end, signal| {
                let encoded = bytes_to_base64(&data);
                rpc.tunnel_write(
                    attachment.clone(),
                    location.clone(),
                    tunnel_id,
                    encoded,
                    end,
                    signal,
                )
            })
        },
        close: {
            let rpc = Arc::clone(&rpc);
            let attachment = attachment.clone();
            let location = location.clone();
            Arc::new(move |tunnel_id| {
                let fut = rpc.tunnel_close(attachment.clone(), location.clone(), tunnel_id);
                Box::pin(async move {
                    tokio::time::timeout(Duration::from_secs(5), fut)
                        .await
                        .map_err(|_| "tunnel.close timed out after 5 seconds".to_owned())?
                })
            })
        },
        open_stream: {
            let binary = binary.clone();
            Arc::new(move |target, signal| {
                let binary = binary.clone();
                Box::pin(async move { binary.open(target, signal).await })
            })
        },
    };

    let proxy = match input.proxy_factory.make(transport).await {
        Ok(proxy) => proxy,
        Err(err) => {
            binary.close();
            return Err(anyhow!(err));
        }
    };

    let partition = input.partitions.from_partition(&input.partition);

    // This is the browser's private partition, not the app/API connection. Never
    // bypass localhost: it must resolve on the machine running the OC2 server.
    // The one exception is the Redcode server itself, whose Design review this pane shows.
    let proxy_config = ProxyConfig {
        mode: "fixed_servers".to_owned(),
        proxy_rules: proxy.url().to_owned(),
        proxy_bypass_rules: proxy_bypass_rules(&input.server.url),
    };

    if let Err(err) = partition.set_proxy(proxy_config).await {
        let _ = partition.close_all_connections().await;
        proxy.close().await;
        binary.close();
        return Err(anyhow!(err));
    }

    if let Err(err) = partition.close_all_connections().await {
        proxy.close().await;
        binary.close();
        return Err(anyhow!(err));
    }

    Ok(BrowserNetwork {
        inner: Arc::new(BrowserNetworkInner {
            binary,
            proxy,
            partition,
            closed: AtomicBool::new(false),
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::session_id::SessionID;
    use std::sync::Mutex;
    use std::sync::atomic::AtomicUsize;

    struct MockRpc {
        writes: Mutex<Vec<(String, String, bool)>>,
        closes: Mutex<Vec<String>>,
    }

    impl MockRpc {
        fn new() -> Self {
            Self {
                writes: Mutex::new(Vec::new()),
                closes: Mutex::new(Vec::new()),
            }
        }
    }

    impl BrowserRpcClient for MockRpc {
        fn tunnel_ticket(
            &self,
            _attachment: TunnelAttachment,
            _location: TunnelLocation,
            _signal: AbortSignal,
        ) -> BoxFuture<std::result::Result<TunnelTicket, BinaryTunnelError>> {
            Box::pin(async {
                Ok(TunnelTicket {
                    ticket: "t-1".to_owned(),
                })
            })
        }

        fn tunnel_open(
            &self,
            _attachment: TunnelAttachment,
            _location: TunnelLocation,
            _target: TunnelTarget,
            _signal: AbortSignal,
        ) -> BoxFuture<std::result::Result<String, String>> {
            Box::pin(async { Ok("tun-1".to_owned()) })
        }

        fn tunnel_read(
            &self,
            _attachment: TunnelAttachment,
            _location: TunnelLocation,
            _tunnel_id: String,
            _signal: AbortSignal,
        ) -> BoxFuture<std::result::Result<TunnelRead, String>> {
            Box::pin(async {
                Ok(TunnelRead {
                    data: Vec::new(),
                    eof: true,
                })
            })
        }

        fn tunnel_write(
            &self,
            _attachment: TunnelAttachment,
            _location: TunnelLocation,
            tunnel_id: String,
            data_base64: String,
            end: bool,
            _signal: AbortSignal,
        ) -> BoxFuture<std::result::Result<(), String>> {
            self.writes.lock().unwrap().push((tunnel_id, data_base64, end));
            Box::pin(async { Ok(()) })
        }

        fn tunnel_close(
            &self,
            _attachment: TunnelAttachment,
            _location: TunnelLocation,
            tunnel_id: String,
        ) -> BoxFuture<std::result::Result<(), String>> {
            self.closes.lock().unwrap().push(tunnel_id);
            Box::pin(async { Ok(()) })
        }
    }

    struct MockProxy {
        url: String,
        host: String,
        port: u16,
        credentials: ProxyCredentials,
        closed: AtomicBool,
    }

    impl BrowserProxyHandle for MockProxy {
        fn url(&self) -> &str {
            &self.url
        }

        fn host(&self) -> &str {
            &self.host
        }

        fn port(&self) -> u16 {
            self.port
        }

        fn credentials(&self) -> &ProxyCredentials {
            &self.credentials
        }

        fn close(&self) -> BoxFuture<()> {
            self.closed.store(true, Ordering::SeqCst);
            Box::pin(async {})
        }
    }

    struct MockProxyFactory {
        proxy: Arc<MockProxy>,
        captured: Mutex<Option<ProxyTransport>>,
    }

    impl BrowserProxyFactory for MockProxyFactory {
        fn make(
            &self,
            transport: ProxyTransport,
        ) -> BoxFuture<std::result::Result<Arc<dyn BrowserProxyHandle>, String>> {
            *self.captured.lock().unwrap() = Some(transport);
            let proxy = Arc::clone(&self.proxy) as Arc<dyn BrowserProxyHandle>;
            Box::pin(async move { Ok(proxy) })
        }
    }

    struct MockPartition {
        proxy_config: Mutex<Option<ProxyConfig>>,
        close_count: AtomicUsize,
        next_icon: Mutex<std::result::Result<IconHttpResponse, String>>,
    }

    impl MockPartition {
        fn new() -> Self {
            Self {
                proxy_config: Mutex::new(None),
                close_count: AtomicUsize::new(0),
                next_icon: Mutex::new(Ok(IconHttpResponse {
                    status_code: 200,
                    content_type: Some("image/png; charset=binary".to_owned()),
                    chunks: vec![vec![1, 2, 3], vec![4, 5]],
                })),
            }
        }
    }

    impl PartitionSession for MockPartition {
        fn set_proxy(&self, config: ProxyConfig) -> BoxFuture<std::result::Result<(), String>> {
            *self.proxy_config.lock().unwrap() = Some(config);
            Box::pin(async { Ok(()) })
        }

        fn close_all_connections(&self) -> BoxFuture<std::result::Result<(), String>> {
            self.close_count.fetch_add(1, Ordering::SeqCst);
            Box::pin(async { Ok(()) })
        }

        fn request_icon(
            &self,
            request: IconHttpRequest,
        ) -> BoxFuture<std::result::Result<IconHttpResponse, String>> {
            assert!(request.use_session_cookies);
            assert_eq!(request.redirect, "follow");
            let auth_ok = (request.on_login)(&ProxyAuthInfo {
                is_proxy: true,
                scheme: "basic".to_owned(),
                host: "127.0.0.1".to_owned(),
                port: 9999,
                realm: String::new(),
            });
            assert_eq!(auth_ok, Some(("user".to_owned(), "pass".to_owned())));
            let auth_other = (request.on_login)(&ProxyAuthInfo {
                is_proxy: false,
                scheme: "basic".to_owned(),
                host: "127.0.0.1".to_owned(),
                port: 9999,
                realm: String::new(),
            });
            assert_eq!(auth_other, None);
            let res = self.next_icon.lock().unwrap().clone();
            Box::pin(async move { res })
        }
    }

    struct MockPartitions {
        partition: Arc<MockPartition>,
    }

    impl PartitionProvider for MockPartitions {
        fn from_partition(&self, _partition: &str) -> Arc<dyn PartitionSession> {
            Arc::clone(&self.partition) as Arc<dyn PartitionSession>
        }
    }

    struct MockContents {
        login_handler: Mutex<Option<LoginHandler>>,
        webrtc_policy: Mutex<Option<String>>,
    }

    impl NetworkWebContents for MockContents {
        fn on_login(&self, handler: LoginHandler) -> DetachLogin {
            *self.login_handler.lock().unwrap() = Some(handler);
            Box::new(|| {})
        }

        fn set_webrtc_ip_handling_policy(&self, policy: &str) {
            *self.webrtc_policy.lock().unwrap() = Some(policy.to_owned());
        }
    }

    #[tokio::test]
    async fn configures_partition_proxy_authenticates_proxy_logins_and_fetches_bounded_icons() {
        let rpc = Arc::new(MockRpc::new());
        let proxy = Arc::new(MockProxy {
            url: "http://127.0.0.1:9999".to_owned(),
            host: "127.0.0.1".to_owned(),
            port: 9999,
            credentials: ProxyCredentials {
                username: "user".to_owned(),
                password: "pass".to_owned(),
            },
            closed: AtomicBool::new(false),
        });
        let factory = Arc::new(MockProxyFactory {
            proxy: Arc::clone(&proxy),
            captured: Mutex::new(None),
        });
        let partition = Arc::new(MockPartition::new());

        let net = create_browser_network(BrowserNetworkInput {
            rpc: Arc::clone(&rpc) as Arc<dyn BrowserRpcClient>,
            attachment: TunnelAttachment {
                session_id: SessionID::parse("ses_net").unwrap(),
                connection_id: "conn-1".to_owned(),
            },
            location: TunnelLocation {
                directory: "/repo".to_owned(),
                workspace: None,
            },
            partition: "persist:browser-test".to_owned(),
            server: ServerEndpoint {
                id: "sidecar".to_owned(),
                url: "http://127.0.0.1:4096".to_owned(),
                headers: BTreeMap::new(),
                local: true,
                username: None,
                password: None,
            },
            connect: Arc::new(|_| {
                Box::pin(async { Err(BinaryTunnelError::RpcMethodNotFound) })
            }),
            proxy_factory: Arc::clone(&factory) as Arc<dyn BrowserProxyFactory>,
            partitions: Arc::new(MockPartitions {
                partition: Arc::clone(&partition),
            }),
        })
        .await
        .expect("network initializes");

        // Partition proxy rules include <-loopback> and exact Redcode server origin bypass.
        let cfg = partition.proxy_config.lock().unwrap().clone().unwrap();
        assert_eq!(cfg.mode, "fixed_servers");
        assert_eq!(cfg.proxy_rules, "http://127.0.0.1:9999");
        assert_eq!(cfg.proxy_bypass_rules, "<-loopback>;http://127.0.0.1:4096");
        assert_eq!(partition.close_count.load(Ordering::SeqCst), 1);

        // Transport write base64-encodes payload and close delegates to RPC.
        let transport = factory.captured.lock().unwrap().clone().unwrap();
        (transport.write)("tun-1".to_owned(), b"hi".to_vec(), true, AbortSignal::new())
            .await
            .unwrap();
        assert_eq!(
            *rpc.writes.lock().unwrap(),
            vec![("tun-1".to_owned(), "aGk=".to_owned(), true)]
        );
        (transport.close)("tun-1".to_owned()).await.unwrap();
        assert_eq!(*rpc.closes.lock().unwrap(), vec!["tun-1".to_owned()]);

        // attach sets WebRTC policy and responds only to matching proxy basic auth realm.
        let contents = MockContents {
            login_handler: Mutex::new(None),
            webrtc_policy: Mutex::new(None),
        };
        let _detach = net.attach(&contents);
        assert_eq!(
            contents.webrtc_policy.lock().unwrap().as_deref(),
            Some("disable_non_proxied_udp")
        );
        let handler = contents.login_handler.lock().unwrap().clone().unwrap();
        assert_eq!(
            handler(&ProxyAuthInfo {
                is_proxy: true,
                scheme: "basic".to_owned(),
                host: "127.0.0.1".to_owned(),
                port: 9999,
                realm: PROXY_REALM.to_owned(),
            }),
            Some(("user".to_owned(), "pass".to_owned()))
        );
        assert_eq!(
            handler(&ProxyAuthInfo {
                is_proxy: true,
                scheme: "basic".to_owned(),
                host: "127.0.0.1".to_owned(),
                port: 9999,
                realm: "Other Realm".to_owned(),
            }),
            None
        );

        // Icon fetches small image successfully.
        let fetched = net.icon("https://example.com/favicon.png").await.unwrap();
        assert_eq!(fetched.mime, "image/png");
        assert_eq!(fetched.data, vec![1, 2, 3, 4, 5]);

        // Rejects non-image MIME types.
        *partition.next_icon.lock().unwrap() = Ok(IconHttpResponse {
            status_code: 200,
            content_type: Some("text/html".to_owned()),
            chunks: vec![b"<html/>".to_vec()],
        });
        assert!(net.icon("https://example.com/bad").await.is_none());

        // Rejects icons exceeding MAX_ICON_BYTES.
        *partition.next_icon.lock().unwrap() = Ok(IconHttpResponse {
            status_code: 200,
            content_type: Some("image/png".to_owned()),
            chunks: vec![vec![0u8; MAX_ICON_BYTES + 1]],
        });
        assert!(net.icon("https://example.com/huge").await.is_none());

        // Close runs finalizers once.
        net.close().await;
        assert!(proxy.closed.load(Ordering::SeqCst));
        assert_eq!(partition.close_count.load(Ordering::SeqCst), 2);
    }
}
