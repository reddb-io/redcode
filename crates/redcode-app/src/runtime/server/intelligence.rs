//! 1:1 port of `packages/app/src/runtime/server/intelligence.ts`.
//!
//! One host-owned settings read shared by model selection, drafts, and the settings screen.

use crate::runtime::server::client::ServerConnectionStatus;
use crate::runtime::server::scope::ServerScope;
use crate::session::requests::websearch::AbortSignal;
use crate::shell::errors::description::error_status;
use serde_json::Value;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

pub type IntelligenceFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type ConnectionStatusFn = Arc<dyn Fn() -> ServerConnectionStatus + Send + Sync>;
pub type IntelligenceStatusFetchFn =
    Arc<dyn Fn(AbortSignal) -> IntelligenceFuture<Result<Value, Value>> + Send + Sync>;

pub type IntelligenceSettingsKey = (String, &'static str, &'static str);

/// Query key matching `intelligenceSettingsKey` in `packages/app/src/runtime/server/intelligence.ts`.
pub fn intelligence_settings_key(scope: &ServerScope) -> IntelligenceSettingsKey {
    (scope.as_str().to_owned(), "intelligence", "settings")
}

/// Pure readiness predicate matching:
/// `query.isSuccess || (query.isError && errorStatus(query.error) === 404)`.
pub fn is_intelligence_settings_ready(
    is_success: bool,
    is_error: bool,
    error: Option<&Value>,
) -> bool {
    is_success || (is_error && error.and_then(error_status) == Some(404))
}

/// Static + reactive TanStack Query options configured by `useIntelligenceSettings`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IntelligenceSettingsQueryOptions {
    pub query_key: IntelligenceSettingsKey,
    pub enabled: bool,
    pub stale_time_infinite: bool,
    pub retry: bool,
    pub refetch_on_window_focus: bool,
    pub refetch_on_reconnect: &'static str,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RefetchOptions {
    pub cancel_refetch: bool,
}

/// Inputs for [`use_intelligence_settings`].
pub struct IntelligenceSettingsInput {
    pub scope: ServerScope,
    pub connection_status: ConnectionStatusFn,
    pub fetch_status: IntelligenceStatusFetchFn,
}

#[derive(Clone, Debug, Default)]
struct QueryState {
    data: Option<Value>,
    error: Option<Value>,
    is_success: bool,
    is_error: bool,
    in_flight: Option<AbortSignal>,
    generation: u64,
}

/// Host-owned intelligence settings query handle returned by [`use_intelligence_settings`].
#[derive(Clone)]
pub struct IntelligenceSettings {
    query_key: IntelligenceSettingsKey,
    connection_status: ConnectionStatusFn,
    fetch_status: IntelligenceStatusFetchFn,
    state: Arc<Mutex<QueryState>>,
}

impl IntelligenceSettings {
    pub fn query_key(&self) -> &IntelligenceSettingsKey {
        &self.query_key
    }

    pub fn enabled(&self) -> bool {
        (self.connection_status)() == ServerConnectionStatus::Connected
    }

    pub fn options(&self) -> IntelligenceSettingsQueryOptions {
        IntelligenceSettingsQueryOptions {
            query_key: self.query_key.clone(),
            enabled: self.enabled(),
            stale_time_infinite: true,
            retry: false,
            refetch_on_window_focus: false,
            refetch_on_reconnect: "always",
        }
    }

    pub fn status(&self) -> Option<Value> {
        self.state.lock().unwrap().data.clone()
    }

    pub fn error(&self) -> Option<Value> {
        self.state.lock().unwrap().error.clone()
    }

    pub fn ready(&self) -> bool {
        let state = self.state.lock().unwrap();
        is_intelligence_settings_ready(state.is_success, state.is_error, state.error.as_ref())
    }

    /// Runs the query when `enabled()` is true (initial/reconnect load).
    pub async fn fetch(&self) -> Option<Result<Value, Value>> {
        if !self.enabled() {
            return None;
        }
        self.run_fetch(RefetchOptions {
            cancel_refetch: false,
        })
        .await
    }

    /// Mirrors `query.refetch({ cancelRefetch: false })`.
    pub async fn refetch(&self) -> Option<Result<Value, Value>> {
        self.run_fetch(RefetchOptions {
            cancel_refetch: false,
        })
        .await
    }

    /// Runs a fetch with explicit `cancel_refetch` semantics.
    pub async fn run_fetch(&self, options: RefetchOptions) -> Option<Result<Value, Value>> {
        let (generation, signal) = {
            let mut state = self.state.lock().unwrap();
            if let Some(active) = state.in_flight.take() {
                if options.cancel_refetch {
                    active.abort();
                } else {
                    state.in_flight = Some(active);
                    return None;
                }
            }
            state.generation += 1;
            let sig = AbortSignal::new();
            state.in_flight = Some(sig.clone());
            (state.generation, sig)
        };

        let result = (self.fetch_status)(signal).await;

        let mut state = self.state.lock().unwrap();
        if state.generation != generation {
            return None;
        }
        state.in_flight = None;

        match &result {
            Ok(data) => {
                state.data = Some(data.clone());
                state.error = None;
                state.is_success = true;
                state.is_error = false;
            }
            Err(err) => {
                state.error = Some(err.clone());
                state.is_success = false;
                state.is_error = true;
            }
        }

        Some(result)
    }
}

/// One host-owned settings read shared by model selection, drafts and the settings screen.
pub fn use_intelligence_settings(input: IntelligenceSettingsInput) -> IntelligenceSettings {
    IntelligenceSettings {
        query_key: intelligence_settings_key(&input.scope),
        connection_status: input.connection_status,
        fetch_status: input.fetch_status,
        state: Arc::new(Mutex::new(QueryState::default())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::sync::Notify;

    #[test]
    fn builds_scoped_query_key_and_options() {
        let local = ServerScope::local();
        assert_eq!(
            intelligence_settings_key(&local),
            ("local".to_owned(), "intelligence", "settings")
        );

        let remote = ServerScope::make("https://remote.example");
        assert_eq!(
            intelligence_settings_key(&remote),
            (
                "https://remote.example".to_owned(),
                "intelligence",
                "settings"
            )
        );

        let status = Arc::new(Mutex::new(ServerConnectionStatus::Disconnected));
        let status_reader = Arc::clone(&status);
        let settings = use_intelligence_settings(IntelligenceSettingsInput {
            scope: local,
            connection_status: Arc::new(move || *status_reader.lock().unwrap()),
            fetch_status: Arc::new(|_| Box::pin(async { Ok(json!({ "enabled": true })) })),
        });

        let disconnected_opts = settings.options();
        assert!(!disconnected_opts.enabled);
        assert!(disconnected_opts.stale_time_infinite);
        assert!(!disconnected_opts.retry);
        assert!(!disconnected_opts.refetch_on_window_focus);
        assert_eq!(disconnected_opts.refetch_on_reconnect, "always");

        *status.lock().unwrap() = ServerConnectionStatus::Connected;
        assert!(settings.enabled());
        assert!(settings.options().enabled);
    }

    #[tokio::test]
    async fn ready_reflects_success_and_404_errors_only() {
        let status = Arc::new(Mutex::new(ServerConnectionStatus::Disconnected));
        let status_reader = Arc::clone(&status);
        let response = Arc::new(Mutex::new(Result::<Value, Value>::Ok(json!({
            "configured": true
        }))));
        let response_reader = Arc::clone(&response);

        let settings = use_intelligence_settings(IntelligenceSettingsInput {
            scope: ServerScope::local(),
            connection_status: Arc::new(move || *status_reader.lock().unwrap()),
            fetch_status: Arc::new(move |_| {
                let res = response_reader.lock().unwrap().clone();
                Box::pin(async move { res })
            }),
        });

        // Disconnected: fetch does not run and ready remains false.
        assert!(settings.fetch().await.is_none());
        assert!(!settings.ready());
        assert!(settings.status().is_none());

        // Connected + 200 OK -> ready is true.
        *status.lock().unwrap() = ServerConnectionStatus::Connected;
        assert!(settings.fetch().await.unwrap().is_ok());
        assert!(settings.ready());
        assert_eq!(settings.status(), Some(json!({ "configured": true })));
        assert!(settings.error().is_none());

        // 500 error -> ready is false.
        *response.lock().unwrap() = Err(json!({ "status": 500, "message": "boom" }));
        assert!(settings.refetch().await.unwrap().is_err());
        assert!(!settings.ready());
        assert_eq!(
            settings.error(),
            Some(json!({ "status": 500, "message": "boom" }))
        );

        // 404 error (including nested cause/data statusCode) -> ready is true (older servers).
        *response.lock().unwrap() = Err(json!({
            "message": "Not Found",
            "cause": { "status": 404 }
        }));
        assert!(settings.refetch().await.unwrap().is_err());
        assert!(settings.ready());

        *response.lock().unwrap() = Err(json!({
            "name": "APIError",
            "data": { "statusCode": 404 }
        }));
        assert!(settings.refetch().await.unwrap().is_err());
        assert!(settings.ready());
    }

    #[tokio::test]
    async fn refetch_with_cancel_refetch_false_does_not_abort_in_flight_request() {
        let started = Arc::new(Notify::new());
        let gate = Arc::new(Notify::new());
        let calls = Arc::new(AtomicUsize::new(0));
        let aborted = Arc::new(Mutex::new(false));

        let started_cb = Arc::clone(&started);
        let gate_cb = Arc::clone(&gate);
        let calls_cb = Arc::clone(&calls);
        let aborted_cb = Arc::clone(&aborted);

        let settings = use_intelligence_settings(IntelligenceSettingsInput {
            scope: ServerScope::local(),
            connection_status: Arc::new(|| ServerConnectionStatus::Connected),
            fetch_status: Arc::new(move |signal| {
                let started = Arc::clone(&started_cb);
                let gate = Arc::clone(&gate_cb);
                let calls = Arc::clone(&calls_cb);
                let aborted = Arc::clone(&aborted_cb);
                Box::pin(async move {
                    calls.fetch_add(1, Ordering::SeqCst);
                    started.notify_one();
                    gate.notified().await;
                    if signal.is_aborted() {
                        *aborted.lock().unwrap() = true;
                    }
                    Ok(json!({ "ok": true }))
                })
            }),
        });

        let first_settings = settings.clone();
        let first = tokio::spawn(async move { first_settings.refetch().await });
        started.notified().await;

        // Concurrent refetch with cancelRefetch=false skips starting a second overlapping request
        // and does not abort the first request.
        assert!(settings.refetch().await.is_none());
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        gate.notify_one();
        let first_res = first.await.unwrap();
        assert_eq!(first_res, Some(Ok(json!({ "ok": true }))));
        assert!(!*aborted.lock().unwrap());
        assert!(settings.ready());
    }
}
