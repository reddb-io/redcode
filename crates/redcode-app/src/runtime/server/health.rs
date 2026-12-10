//! 1:1 port of `packages/app/src/runtime/server/health.ts`.

use crate::runtime::server::api::auth_token_from_credentials;
use crate::runtime::server::persistence::ServerHttpBase;
use crate::session::requests::websearch::AbortSignal;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

pub const DEFAULT_TIMEOUT_MS: u64 = 30_000;
const DEFAULT_RETRY_COUNT: usize = 2;
const DEFAULT_RETRY_DELAY_MS: u64 = 100;

static TRANSIENT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)network|fetch|econnreset|econnrefused|enotfound|timedout").unwrap()
});

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerHealth {
    pub healthy: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Round-trip time of the latest successful `/api/info` probe.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub incompatible: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checking: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unauthorized: Option<bool>,
}

#[derive(Clone, Debug, Default)]
pub struct CheckServerHealthOptions {
    pub timeout_ms: Option<u64>,
    pub signal: Option<AbortSignal>,
    pub retry_count: Option<usize>,
    pub retry_delay_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ServerInfoResponse {
    pub version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<Value>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HealthProbeError {
    Unauthorized,
    Transport(String),
    Abort,
    Timeout,
    Other(String),
}

pub struct HealthProbeRequest {
    pub url: String,
    pub path: String,
    pub headers: BTreeMap<String, String>,
    pub signal: AbortSignal,
    pub timeout_ms: Option<u64>,
}

pub trait HealthProbeTransport: Send + Sync {
    fn probe_info(&self, req: HealthProbeRequest)
        -> BoxFuture<Result<ServerInfoResponse, HealthProbeError>>;
}

fn retryable(error: &HealthProbeError, signal: &AbortSignal) -> bool {
    if signal.is_aborted() {
        return false;
    }
    match error {
        HealthProbeError::Transport(_) => true,
        HealthProbeError::Abort | HealthProbeError::Timeout | HealthProbeError::Unauthorized => {
            false
        }
        HealthProbeError::Other(msg) => TRANSIENT_RE.is_match(msg),
    }
}

async fn wait_abortable(ms: u64, signal: &AbortSignal) -> bool {
    if signal.is_aborted() {
        return false;
    }
    tokio::select! {
        biased;
        () = signal.cancelled() => false,
        () = tokio::time::sleep(Duration::from_millis(ms)) => true,
    }
}

pub async fn check_server_health<T: HealthProbeTransport + ?Sized>(
    server: &ServerHttpBase,
    transport: &T,
    opts: Option<CheckServerHealthOptions>,
) -> ServerHealth {
    let opts = opts.unwrap_or_default();
    let timeout_ms = opts.timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS);
    let retry_count = opts.retry_count.unwrap_or(DEFAULT_RETRY_COUNT);
    let retry_delay_ms = opts.retry_delay_ms.unwrap_or(DEFAULT_RETRY_DELAY_MS);

    let (signal, timeout_handle, effective_timeout) = match opts.signal {
        Some(sig) => (sig, None, None),
        None => {
            let sig = AbortSignal::new();
            let sig_clone = sig.clone();
            let handle = tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(timeout_ms)).await;
                sig_clone.abort();
            });
            (sig, Some(handle), Some(timeout_ms))
        }
    };

    let mut headers = BTreeMap::new();
    if let Some(ref password) = server.password
        && !password.is_empty()
    {
        headers.insert(
            "Authorization".to_string(),
            format!("Basic {}", auth_token_from_credentials(password)),
        );
    }

    let base = server.url.trim_end_matches('/');
    let url = format!("{base}/api/info");

    let mut attempt = 0usize;
    let result = loop {
        let started = Instant::now();
        let probe = transport
            .probe_info(HealthProbeRequest {
                url: url.clone(),
                path: "/api/info".to_string(),
                headers: headers.clone(),
                signal: signal.clone(),
                timeout_ms: effective_timeout,
            })
            .await;

        match probe {
            Ok(info) => {
                break ServerHealth {
                    healthy: true,
                    version: Some(info.version),
                    latency_ms: Some(started.elapsed().as_secs_f64() * 1000.0),
                    capabilities: info.capabilities,
                    ..Default::default()
                };
            }
            Err(err) => {
                if signal.is_aborted() {
                    break ServerHealth {
                        healthy: false,
                        ..Default::default()
                    };
                }
                if err == HealthProbeError::Unauthorized {
                    break ServerHealth {
                        healthy: false,
                        unauthorized: Some(true),
                        ..Default::default()
                    };
                }
                if attempt >= retry_count || !retryable(&err, &signal) {
                    break ServerHealth {
                        healthy: false,
                        ..Default::default()
                    };
                }
                let delay = retry_delay_ms * ((attempt as u64) + 1);
                if !wait_abortable(delay, &signal).await {
                    break ServerHealth {
                        healthy: false,
                        ..Default::default()
                    };
                }
                attempt += 1;
            }
        }
    };

    if let Some(handle) = timeout_handle {
        handle.abort();
    }
    result
}

/// Placeholder bindings for `useCheckServerHealth`, `useServerHealth`, `createServerHealth`
/// (reactive GPUI integration wires directly onto `check_server_health`).
pub fn use_check_server_health() {}
pub fn use_server_health() {}
pub fn create_server_health() {}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    struct FnTransport<F, Fut>(F)
    where
        F: Fn(HealthProbeRequest) -> Fut + Send + Sync,
        Fut: Future<Output = Result<ServerInfoResponse, HealthProbeError>> + Send + 'static;

    impl<F, Fut> HealthProbeTransport for FnTransport<F, Fut>
    where
        F: Fn(HealthProbeRequest) -> Fut + Send + Sync,
        Fut: Future<Output = Result<ServerInfoResponse, HealthProbeError>> + Send + 'static,
    {
        fn probe_info(
            &self,
            req: HealthProbeRequest,
        ) -> BoxFuture<Result<ServerInfoResponse, HealthProbeError>> {
            Box::pin((self.0)(req))
        }
    }

    fn fn_transport<F, Fut>(f: F) -> FnTransport<F, Fut>
    where
        F: Fn(HealthProbeRequest) -> Fut + Send + Sync,
        Fut: Future<Output = Result<ServerInfoResponse, HealthProbeError>> + Send + 'static,
    {
        FnTransport(f)
    }

    fn base_server(password: Option<&str>) -> ServerHttpBase {
        ServerHttpBase {
            url: "http://localhost:4096".into(),
            password: password.map(str::to_string),
        }
    }

    #[tokio::test]
    async fn reads_api_info_authenticating_with_only_the_password() {
        for password in [None, Some("secret")] {
            let logged = Arc::new(Mutex::new(Vec::<(String, Option<String>)>::new()));
            let logged_ref = logged.clone();
            let transport = fn_transport(move |req| {
                logged_ref
                    .lock()
                    .unwrap()
                    .push((req.path, req.headers.get("Authorization").cloned()));
                async {
                    Ok(ServerInfoResponse {
                        version: "2.0.0".into(),
                        capabilities: None,
                    })
                }
            });

            let health = check_server_health(&base_server(password), &transport, None).await;
            assert!(health.healthy);
            assert_eq!(health.version.as_deref(), Some("2.0.0"));
            assert!(health.latency_ms.is_some());
            assert_eq!(
                *logged.lock().unwrap(),
                vec![(
                    "/api/info".to_string(),
                    password.map(|p| format!("Basic {}", auth_token_from_credentials(p))),
                )]
            );
        }
    }

    #[tokio::test]
    async fn preserves_advertised_capabilities_without_requiring_them_from_older_servers() {
        let legacy_t = fn_transport(|_| async {
            Ok(ServerInfoResponse {
                version: "1.0.0".into(),
                capabilities: None,
            })
        });
        let legacy = check_server_health(&base_server(None), &legacy_t, None).await;
        assert!(legacy.healthy);
        assert_eq!(legacy.version.as_deref(), Some("1.0.0"));
        assert!(legacy.capabilities.is_none());

        let caps = json!({
            "protocol": 1,
            "features": { "diagnostics.memory-captures": 1 }
        });
        let caps_clone = caps.clone();
        let modern_t = fn_transport(move |_| {
            let caps_clone = caps_clone.clone();
            async move {
                Ok(ServerInfoResponse {
                    version: "2.0.0".into(),
                    capabilities: Some(caps_clone),
                })
            }
        });
        let modern = check_server_health(&base_server(None), &modern_t, None).await;
        assert!(modern.healthy);
        assert_eq!(modern.version.as_deref(), Some("2.0.0"));
        assert_eq!(modern.capabilities, Some(caps));
    }

    #[tokio::test]
    async fn reports_rejected_credentials_without_retrying() {
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_ref = calls.clone();
        let transport = fn_transport(move |_| {
            calls_ref.fetch_add(1, Ordering::SeqCst);
            async { Err(HealthProbeError::Unauthorized) }
        });

        let health = check_server_health(&base_server(None), &transport, None).await;
        assert_eq!(
            health,
            ServerHealth {
                healthy: false,
                unauthorized: Some(true),
                ..Default::default()
            }
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn allows_slow_servers_thirty_seconds_by_default_and_handles_timeout() {
        let seen_timeout = Arc::new(Mutex::new(None));
        let seen_ref = seen_timeout.clone();
        let transport = fn_transport(move |req| {
            *seen_ref.lock().unwrap() = req.timeout_ms;
            async {
                Ok(ServerInfoResponse {
                    version: "1.2.3".into(),
                    capabilities: None,
                })
            }
        });
        check_server_health(&base_server(None), &transport, None).await;
        assert_eq!(*seen_timeout.lock().unwrap(), Some(30_000));

        let aborted = Arc::new(AtomicBool::new(false));
        let aborted_ref = aborted.clone();
        let slow_t = fn_transport(move |req| {
            let aborted_ref = aborted_ref.clone();
            async move {
                req.signal.cancelled().await;
                aborted_ref.store(true, Ordering::SeqCst);
                Err(HealthProbeError::Abort)
            }
        });
        let result = check_server_health(
            &base_server(None),
            &slow_t,
            Some(CheckServerHealthOptions {
                timeout_ms: Some(15),
                ..Default::default()
            }),
        )
        .await;
        assert!(aborted.load(Ordering::SeqCst));
        assert_eq!(
            result,
            ServerHealth {
                healthy: false,
                ..Default::default()
            }
        );
    }

    #[tokio::test]
    async fn uses_provided_abort_signal() {
        let signal = AbortSignal::new();
        let saw_no_default_timeout = Arc::new(AtomicBool::new(false));
        let flag = saw_no_default_timeout.clone();
        let transport = fn_transport(move |req| {
            flag.store(req.timeout_ms.is_none(), Ordering::SeqCst);
            async {
                Ok(ServerInfoResponse {
                    version: "1.2.3".into(),
                    capabilities: None,
                })
            }
        });
        let health = check_server_health(
            &base_server(None),
            &transport,
            Some(CheckServerHealthOptions {
                signal: Some(signal),
                ..Default::default()
            }),
        )
        .await;
        assert!(health.healthy);
        assert!(saw_no_default_timeout.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn retries_transient_failures_and_eventually_succeeds_or_exhausts() {
        let count = Arc::new(AtomicUsize::new(0));
        let count_ref = count.clone();
        let flaky = fn_transport(move |_| {
            let n = count_ref.fetch_add(1, Ordering::SeqCst) + 1;
            async move {
                if n < 3 {
                    Err(HealthProbeError::Transport("network".into()))
                } else {
                    Ok(ServerInfoResponse {
                        version: "1.2.3".into(),
                        capabilities: None,
                    })
                }
            }
        });
        let ok = check_server_health(
            &base_server(None),
            &flaky,
            Some(CheckServerHealthOptions {
                retry_count: Some(2),
                retry_delay_ms: Some(1),
                ..Default::default()
            }),
        )
        .await;
        assert_eq!(count.load(Ordering::SeqCst), 3);
        assert!(ok.healthy);
        assert_eq!(ok.version.as_deref(), Some("1.2.3"));

        let count2 = Arc::new(AtomicUsize::new(0));
        let count2_ref = count2.clone();
        let broken = fn_transport(move |_| {
            count2_ref.fetch_add(1, Ordering::SeqCst);
            async { Err(HealthProbeError::Transport("network".into())) }
        });
        let fail = check_server_health(
            &base_server(None),
            &broken,
            Some(CheckServerHealthOptions {
                retry_count: Some(2),
                retry_delay_ms: Some(1),
                ..Default::default()
            }),
        )
        .await;
        assert_eq!(count2.load(Ordering::SeqCst), 3);
        assert_eq!(
            fail,
            ServerHealth {
                healthy: false,
                ..Default::default()
            }
        );
    }
}
