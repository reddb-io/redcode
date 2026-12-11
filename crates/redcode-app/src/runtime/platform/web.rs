//! 1:1 port of `packages/app/src/runtime/platform/web.ts`.

use crate::runtime::persistence::drafts::create_browser_draft_store;
use crate::runtime::platform::platform::{PlatformCallback, PlatformContext, PlatformFuture};
use crate::runtime::platform::pwa::create_pwa_installation;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use url::Url;

pub const WEB_NOTIFICATION_ICON: &str = "/icon-192.png";
pub const DEFAULT_DEV_SERVER_PORT: &str = "4096";

/// Browser Notification API permission state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NotificationPermission {
    #[default]
    Default,
    Granted,
    Denied,
}

/// Payload passed to [`WebHost::show_notification`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebNotificationPayload {
    pub title: String,
    pub body: String,
    pub icon: String,
}

/// Handle representing a displayed browser notification (`new Notification(...)`).
pub trait WebNotificationHandle: Send + Sync {
    fn set_on_click(&self, handler: PlatformCallback);
    fn close(&self);
}

/// Browser environment boundary used by [`create_web_platform_with_host`].
pub trait WebHost: Send + Sync {
    fn open_window(&self, url: &str, target: &str, features: &str);
    fn reload(&self);
    fn notification_supported(&self) -> bool {
        false
    }
    fn notification_permission(&self) -> NotificationPermission {
        NotificationPermission::Denied
    }
    fn request_notification_permission(&self) -> PlatformFuture<Result<NotificationPermission, String>> {
        Box::pin(async { Ok(NotificationPermission::Denied) })
    }
    fn document_visible_and_focused(&self) -> bool {
        false
    }
    fn show_notification(&self, payload: WebNotificationPayload) -> Arc<dyn WebNotificationHandle>;
    fn focus_window(&self);
    fn installed(&self) -> bool {
        false
    }
    fn secure_context(&self) -> bool {
        true
    }
}

struct NoopNotificationHandle;

impl WebNotificationHandle for NoopNotificationHandle {
    fn set_on_click(&self, _handler: PlatformCallback) {}
    fn close(&self) {}
}

/// Headless no-op [`WebHost`] used by [`create_web_platform`].
#[derive(Clone, Debug, Default)]
pub struct DefaultWebHost;

impl WebHost for DefaultWebHost {
    fn open_window(&self, _url: &str, _target: &str, _features: &str) {}
    fn reload(&self) {}
    fn show_notification(&self, _payload: WebNotificationPayload) -> Arc<dyn WebNotificationHandle> {
        Arc::new(NoopNotificationHandle)
    }
    fn focus_window(&self) {}
}

/// Build/location environment inputs read by [`get_current_server_url`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebServerUrlEnv {
    /// `import.meta.env.VITE_OPENCODE_SERVER_MODE`
    pub server_mode: Option<String>,
    /// `import.meta.env.DEV`
    pub dev: bool,
    /// `import.meta.env.VITE_OPENCODE_SERVER_HOST`
    pub server_host: Option<String>,
    /// `import.meta.env.VITE_OPENCODE_SERVER_PORT`
    pub server_port: Option<String>,
    /// `location.hostname`
    pub hostname: String,
    /// `location.origin`
    pub origin: String,
}

impl Default for WebServerUrlEnv {
    fn default() -> Self {
        Self {
            server_mode: None,
            dev: false,
            server_host: None,
            server_port: None,
            hostname: "localhost".to_owned(),
            origin: "http://localhost".to_owned(),
        }
    }
}

/// Return value of [`create_web_platform`].
#[derive(Clone)]
pub struct WebPlatform {
    pub platform: PlatformContext,
    pub current_server_url: Option<String>,
}

/// Validates and normalizes an external URL, permitting only `http:`, `https:`, and `mailto:`.
pub fn parse_external_url(value: &str) -> Option<String> {
    let url = Url::parse(value).ok()?;
    match url.scheme() {
        "http" | "https" | "mailto" => Some(url.as_str().to_owned()),
        _ => None,
    }
}

/// Computes the web client's default server URL (`getCurrentServerUrl` in `web.ts`).
pub fn get_current_server_url(env: &WebServerUrlEnv) -> Option<String> {
    if env.server_mode.as_deref() == Some("none") {
        return None;
    }

    if env.dev {
        let loopback = env.hostname == "localhost"
            || env.hostname == "[::1]"
            || env.hostname.starts_with("127.");
        let host = env
            .server_host
            .as_deref()
            .unwrap_or(if loopback { env.hostname.as_str() } else { "localhost" });
        let port = env
            .server_port
            .as_deref()
            .unwrap_or(DEFAULT_DEV_SERVER_PORT);
        return Some(format!("http://{host}:{port}"));
    }

    Some(env.origin.clone())
}

/// Builds the web [`PlatformContext`] and resolved server URL (`createWebPlatform`).
pub fn create_web_platform(version: impl Into<String>) -> WebPlatform {
    create_web_platform_with_host(
        version,
        WebServerUrlEnv::default(),
        Arc::new(DefaultWebHost),
    )
}

/// Builds the web [`PlatformContext`] backed by an explicit [`WebHost`] and [`WebServerUrlEnv`].
pub fn create_web_platform_with_host(
    version: impl Into<String>,
    env: WebServerUrlEnv,
    host: Arc<dyn WebHost>,
) -> WebPlatform {
    let mut platform = PlatformContext::web();
    platform.version = Some(version.into());
    platform.installation = Some(Arc::new(Mutex::new(create_pwa_installation(
        host.installed(),
        host.secure_context(),
    ))));
    platform.draft_store = Some(create_browser_draft_store());

    let open_host = Arc::clone(&host);
    platform.open_external = Arc::new(move |value: &str| {
        if let Some(href) = parse_external_url(value) {
            open_host.open_window(&href, "_blank", "noopener,noreferrer");
        }
    });

    let reload_host = Arc::clone(&host);
    platform.restart = Arc::new(move || {
        let reload_host = Arc::clone(&reload_host);
        Box::pin(async move {
            reload_host.reload();
        })
    });

    let notify_host = Arc::clone(&host);
    platform.notify = Arc::new(
        move |title: String, description: Option<String>, on_click: Option<PlatformCallback>| {
            let notify_host = Arc::clone(&notify_host);
            Box::pin(async move {
                if !notify_host.notification_supported() {
                    return;
                }

                let permission = match notify_host.notification_permission() {
                    NotificationPermission::Default => notify_host
                        .request_notification_permission()
                        .await
                        .unwrap_or(NotificationPermission::Denied),
                    other => other,
                };

                if permission != NotificationPermission::Granted {
                    return;
                }

                if notify_host.document_visible_and_focused() {
                    return;
                }

                let notification = notify_host.show_notification(WebNotificationPayload {
                    title,
                    body: description.unwrap_or_default(),
                    icon: WEB_NOTIFICATION_ICON.to_owned(),
                });

                let focus_host = Arc::clone(&notify_host);
                let handle_for_click = Arc::downgrade(&notification);
                notification.set_on_click(Arc::new(move || {
                    focus_host.focus_window();
                    if let Some(ref cb) = on_click {
                        cb();
                    }
                    if let Some(handle) = handle_for_click.upgrade() {
                        handle.close();
                    }
                }));
            })
        },
    );

    WebPlatform {
        platform,
        current_server_url: get_current_server_url(&env),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    struct RecordedNotification {
        payload: WebNotificationPayload,
        on_click: Mutex<Option<PlatformCallback>>,
        closed: AtomicBool,
    }

    impl RecordedNotification {
        fn trigger_click(&self) {
            let handler = self.on_click.lock().unwrap().clone();
            if let Some(cb) = handler {
                cb();
            }
        }
    }

    impl WebNotificationHandle for RecordedNotification {
        fn set_on_click(&self, handler: PlatformCallback) {
            *self.on_click.lock().unwrap() = Some(handler);
        }

        fn close(&self) {
            self.closed.store(true, Ordering::SeqCst);
        }
    }

    struct FakeWebHost {
        opened: Mutex<Vec<(String, String, String)>>,
        reloads: AtomicUsize,
        focuses: AtomicUsize,
        supported: AtomicBool,
        permission: Mutex<NotificationPermission>,
        request_result: Mutex<Result<NotificationPermission, String>>,
        visible_focused: AtomicBool,
        notifications: Mutex<Vec<Arc<RecordedNotification>>>,
    }

    impl FakeWebHost {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                opened: Mutex::new(Vec::new()),
                reloads: AtomicUsize::new(0),
                focuses: AtomicUsize::new(0),
                supported: AtomicBool::new(true),
                permission: Mutex::new(NotificationPermission::Default),
                request_result: Mutex::new(Ok(NotificationPermission::Granted)),
                visible_focused: AtomicBool::new(false),
                notifications: Mutex::new(Vec::new()),
            })
        }
    }

    impl WebHost for FakeWebHost {
        fn open_window(&self, url: &str, target: &str, features: &str) {
            self.opened.lock().unwrap().push((
                url.to_owned(),
                target.to_owned(),
                features.to_owned(),
            ));
        }

        fn reload(&self) {
            self.reloads.fetch_add(1, Ordering::SeqCst);
        }

        fn notification_supported(&self) -> bool {
            self.supported.load(Ordering::SeqCst)
        }

        fn notification_permission(&self) -> NotificationPermission {
            *self.permission.lock().unwrap()
        }

        fn request_notification_permission(
            &self,
        ) -> PlatformFuture<Result<NotificationPermission, String>> {
            let result = self.request_result.lock().unwrap().clone();
            Box::pin(async move { result })
        }

        fn document_visible_and_focused(&self) -> bool {
            self.visible_focused.load(Ordering::SeqCst)
        }

        fn show_notification(
            &self,
            payload: WebNotificationPayload,
        ) -> Arc<dyn WebNotificationHandle> {
            let handle = Arc::new(RecordedNotification {
                payload,
                on_click: Mutex::new(None),
                closed: AtomicBool::new(false),
            });
            self.notifications.lock().unwrap().push(Arc::clone(&handle));
            handle
        }

        fn focus_window(&self) {
            self.focuses.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn parses_only_http_https_and_mailto_external_urls() {
        assert_eq!(
            parse_external_url("https://redcode.dev/docs").as_deref(),
            Some("https://redcode.dev/docs")
        );
        assert_eq!(
            parse_external_url("http://localhost:4096").as_deref(),
            Some("http://localhost:4096/")
        );
        assert_eq!(
            parse_external_url("mailto:hello@example.com").as_deref(),
            Some("mailto:hello@example.com")
        );
        assert_eq!(parse_external_url("javascript:alert(1)"), None);
        assert_eq!(parse_external_url("file:///etc/passwd"), None);
        assert_eq!(parse_external_url("data:text/plain,hi"), None);
        assert_eq!(parse_external_url("not a url"), None);
    }

    #[test]
    fn resolves_current_server_url_for_none_dev_and_prod_modes() {
        assert_eq!(
            get_current_server_url(&WebServerUrlEnv {
                server_mode: Some("none".to_owned()),
                dev: true,
                ..Default::default()
            }),
            None
        );

        // Dev with loopback hostnames preserves loopback hostname.
        for hostname in ["localhost", "[::1]", "127.0.0.1", "127.0.0.2"] {
            assert_eq!(
                get_current_server_url(&WebServerUrlEnv {
                    dev: true,
                    hostname: hostname.to_owned(),
                    ..Default::default()
                })
                .as_deref(),
                Some(format!("http://{hostname}:4096").as_str())
            );
        }

        // Dev with non-loopback hostname falls back to localhost unless overridden.
        assert_eq!(
            get_current_server_url(&WebServerUrlEnv {
                dev: true,
                hostname: "192.168.1.20".to_owned(),
                ..Default::default()
            })
            .as_deref(),
            Some("http://localhost:4096")
        );

        // Dev with explicit host & port overrides.
        assert_eq!(
            get_current_server_url(&WebServerUrlEnv {
                dev: true,
                server_host: Some("10.0.0.5".to_owned()),
                server_port: Some("5000".to_owned()),
                hostname: "localhost".to_owned(),
                ..Default::default()
            })
            .as_deref(),
            Some("http://10.0.0.5:5000")
        );

        // Production uses location.origin.
        assert_eq!(
            get_current_server_url(&WebServerUrlEnv {
                dev: false,
                origin: "https://app.redcode.dev".to_owned(),
                ..Default::default()
            })
            .as_deref(),
            Some("https://app.redcode.dev")
        );
    }

    #[tokio::test]
    async fn web_platform_handles_open_external_restart_and_notifications() {
        let host = FakeWebHost::new();
        let web = create_web_platform_with_host(
            "2.1.0",
            WebServerUrlEnv {
                dev: false,
                origin: "https://redcode.example".to_owned(),
                ..Default::default()
            },
            Arc::clone(&host) as Arc<dyn WebHost>,
        );

        assert!(web.platform.is_web());
        assert_eq!(web.platform.version.as_deref(), Some("2.1.0"));
        assert!(web.platform.installation.is_some());
        assert!(web.platform.draft_store.is_some());
        assert_eq!(
            web.current_server_url.as_deref(),
            Some("https://redcode.example")
        );

        // openExternal validates scheme and opens with noopener,noreferrer.
        web.platform.open_external("https://redcode.dev");
        web.platform.open_external("javascript:void(0)");
        assert_eq!(
            *host.opened.lock().unwrap(),
            vec![(
                "https://redcode.dev/".to_owned(),
                "_blank".to_owned(),
                "noopener,noreferrer".to_owned(),
            )]
        );

        // restart triggers window.location.reload().
        web.platform.restart().await;
        assert_eq!(host.reloads.load(Ordering::SeqCst), 1);

        // notify requests permission when default, delivers notification, and wires onclick.
        let clicked = Arc::new(AtomicBool::new(false));
        let clicked_cb = Arc::clone(&clicked);
        web.platform
            .notify(
                "Done",
                Some("Session finished".to_owned()),
                Some(Arc::new(move || {
                    clicked_cb.store(true, Ordering::SeqCst);
                })),
            )
            .await;

        let shown = host.notifications.lock().unwrap().clone();
        assert_eq!(shown.len(), 1);
        assert_eq!(
            shown[0].payload,
            WebNotificationPayload {
                title: "Done".to_owned(),
                body: "Session finished".to_owned(),
                icon: "/icon-192.png".to_owned(),
            }
        );

        shown[0].trigger_click();
        assert_eq!(host.focuses.load(Ordering::SeqCst), 1);
        assert!(clicked.load(Ordering::SeqCst));
        assert!(shown[0].closed.load(Ordering::SeqCst));

        // Visible & focused document suppresses notifications.
        host.visible_focused.store(true, Ordering::SeqCst);
        web.platform.notify("Ignored", None, None).await;
        assert_eq!(host.notifications.lock().unwrap().len(), 1);

        // Rejected permission request or unsupported Notification API suppresses notifications.
        host.visible_focused.store(false, Ordering::SeqCst);
        *host.request_result.lock().unwrap() = Err("permission error".to_owned());
        web.platform.notify("Denied", None, None).await;
        assert_eq!(host.notifications.lock().unwrap().len(), 1);

        host.supported.store(false, Ordering::SeqCst);
        *host.permission.lock().unwrap() = NotificationPermission::Granted;
        web.platform.notify("Unsupported", None, None).await;
        assert_eq!(host.notifications.lock().unwrap().len(), 1);
    }
}
