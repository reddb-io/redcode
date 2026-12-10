//! 1:1 port of `packages/app/src/servers/registry/management.ts`.

use crate::runtime::server::persistence::{ServerHttp, ServerHttpBase, ServerKey};
use crate::runtime::server::registry::{ServerConnectionAny, normalize_server_url};
use serde::{Deserialize, Serialize};
use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerFormValues {
    pub url: String,
    pub name: String,
    pub password: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServerHealthStatus {
    pub healthy: bool,
}

pub struct ServerHealthPreview<F> {
    check: F,
    generation: Arc<AtomicUsize>,
}

impl<F, Fut> ServerHealthPreview<F>
where
    F: Fn(ServerHttpBase) -> Fut,
    Fut: Future<Output = ServerHealthStatus>,
{
    pub fn cancel(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
    }

    pub async fn preview<S>(&self, values: &ServerFormValues, mut set_status: S)
    where
        S: FnMut(Option<bool>),
    {
        let current = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        set_status(None);

        let Some(normalized) = normalize_server_url(&values.url) else {
            return;
        };
        let without_scheme = normalized
            .strip_prefix("https://")
            .or_else(|| normalized.strip_prefix("http://"))
            .unwrap_or(&normalized);
        let host = without_scheme.split('/').next().unwrap_or("");
        if host.is_empty() {
            return;
        }
        if !host.contains("localhost")
            && !host.starts_with("127.0.0.1")
            && !host.contains('.')
            && !host.contains(':')
        {
            return;
        }

        let http = ServerHttpBase {
            url: normalized,
            password: if values.password.is_empty() {
                None
            } else {
                Some(values.password.clone())
            },
        };

        let result = (self.check)(http).await;
        if current != self.generation.load(Ordering::SeqCst) {
            return;
        }
        set_status(Some(result.healthy));
    }
}

pub fn create_server_health_preview<F, Fut>(check: F) -> ServerHealthPreview<F>
where
    F: Fn(ServerHttpBase) -> Fut,
    Fut: Future<Output = ServerHealthStatus>,
{
    ServerHealthPreview {
        check,
        generation: Arc::new(AtomicUsize::new(0)),
    }
}

pub trait ReplaceServerOperations {
    fn remove_tabs(&mut self, key: &ServerKey);
    fn add(&mut self, server: ServerHttp) -> Option<ServerConnectionAny>;
    fn remove(&mut self, key: &ServerKey);
}

pub fn replace_server_connection<O: ReplaceServerOperations>(
    original_key: &ServerKey,
    next: ServerHttp,
    operations: &mut O,
) {
    operations.remove_tabs(original_key);
    let added = operations.add(next);
    if added.is_none() {
        return;
    }
    operations.remove(original_key);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::registry::ServerConnection;
    use std::collections::VecDeque;
    use std::sync::Mutex;
    use tokio::sync::oneshot;

    fn values(url: &str) -> ServerFormValues {
        ServerFormValues {
            url: url.to_string(),
            name: String::new(),
            password: String::new(),
        }
    }

    #[tokio::test]
    async fn previews_a_server_with_only_its_password() {
        for password in ["", "secret"] {
            let requests = Arc::new(Mutex::new(Vec::<ServerHttpBase>::new()));
            let requests_clone = Arc::clone(&requests);
            let preview = create_server_health_preview(move |http| {
                let requests = Arc::clone(&requests_clone);
                async move {
                    requests.lock().unwrap().push(http);
                    ServerHealthStatus { healthy: true }
                }
            });

            let mut form = values("server.example.com");
            form.password = password.to_string();
            preview.preview(&form, |_| {}).await;

            assert_eq!(
                *requests.lock().unwrap(),
                vec![ServerHttpBase {
                    url: "http://server.example.com".to_string(),
                    password: if password.is_empty() {
                        None
                    } else {
                        Some(password.to_string())
                    },
                }]
            );
        }
    }

    #[tokio::test]
    async fn ignores_an_older_response_that_resolves_after_the_latest_response() {
        let (tx1, rx1) = oneshot::channel::<ServerHealthStatus>();
        let (tx2, rx2) = oneshot::channel::<ServerHealthStatus>();
        let queue = Arc::new(Mutex::new(VecDeque::from([rx1, rx2])));
        let status = Arc::new(Mutex::new(Vec::<Option<bool>>::new()));

        let preview = Arc::new(create_server_health_preview(move |_| {
            let rx = queue.lock().unwrap().pop_front().unwrap();
            async move { rx.await.unwrap() }
        }));

        let p1 = Arc::clone(&preview);
        let s1 = Arc::clone(&status);
        let older = tokio::spawn(async move {
            p1.preview(&values("old.example.com"), |v| s1.lock().unwrap().push(v))
                .await;
        });

        // Let older start and acquire generation 1
        while status.lock().unwrap().is_empty() {
            tokio::task::yield_now().await;
        }

        let p2 = Arc::clone(&preview);
        let s2 = Arc::clone(&status);
        let latest = tokio::spawn(async move {
            p2.preview(&values("new.example.com"), |v| s2.lock().unwrap().push(v))
                .await;
        });

        while status.lock().unwrap().len() < 2 {
            tokio::task::yield_now().await;
        }

        tx2.send(ServerHealthStatus { healthy: true }).unwrap();
        latest.await.unwrap();
        tx1.send(ServerHealthStatus { healthy: false }).unwrap();
        older.await.unwrap();

        assert_eq!(*status.lock().unwrap(), vec![None, None, Some(true)]);
    }

    #[tokio::test]
    async fn an_incomplete_value_invalidates_an_in_flight_response() {
        let (tx, rx) = oneshot::channel::<ServerHealthStatus>();
        let rx_slot = Arc::new(Mutex::new(Some(rx)));
        let status = Arc::new(Mutex::new(Vec::<Option<bool>>::new()));

        let preview = Arc::new(create_server_health_preview(move |_| {
            let rx = rx_slot.lock().unwrap().take().unwrap();
            async move { rx.await.unwrap() }
        }));

        let p1 = Arc::clone(&preview);
        let s1 = Arc::clone(&status);
        let pending = tokio::spawn(async move {
            p1.preview(&values("server.example.com"), |v| {
                s1.lock().unwrap().push(v)
            })
            .await;
        });

        while status.lock().unwrap().is_empty() {
            tokio::task::yield_now().await;
        }

        preview
            .preview(&values("server"), |v| status.lock().unwrap().push(v))
            .await;
        tx.send(ServerHealthStatus { healthy: true }).unwrap();
        pending.await.unwrap();

        assert_eq!(*status.lock().unwrap(), vec![None, None]);
    }

    #[tokio::test]
    async fn cancellation_prevents_an_in_flight_response_from_updating_status() {
        let (tx, rx) = oneshot::channel::<ServerHealthStatus>();
        let rx_slot = Arc::new(Mutex::new(Some(rx)));
        let status = Arc::new(Mutex::new(Vec::<Option<bool>>::new()));

        let preview = Arc::new(create_server_health_preview(move |_| {
            let rx = rx_slot.lock().unwrap().take().unwrap();
            async move { rx.await.unwrap() }
        }));

        let p1 = Arc::clone(&preview);
        let s1 = Arc::clone(&status);
        let pending = tokio::spawn(async move {
            p1.preview(&values("server.example.com"), |v| {
                s1.lock().unwrap().push(v)
            })
            .await;
        });

        while status.lock().unwrap().is_empty() {
            tokio::task::yield_now().await;
        }

        preview.cancel();
        tx.send(ServerHealthStatus { healthy: true }).unwrap();
        pending.await.unwrap();

        assert_eq!(*status.lock().unwrap(), vec![None]);
    }

    struct MockOps {
        calls: Vec<String>,
        allow_add: bool,
    }

    impl ReplaceServerOperations for MockOps {
        fn remove_tabs(&mut self, key: &ServerKey) {
            self.calls.push(format!("tabs:{key}"));
        }

        fn add(&mut self, server: ServerHttp) -> Option<ServerConnectionAny> {
            let key = ServerConnection::key_http(&server);
            if self.allow_add {
                self.calls.push(format!("add:{key}"));
                Some(ServerConnectionAny::Http(server))
            } else {
                None
            }
        }

        fn remove(&mut self, key: &ServerKey) {
            self.calls.push(format!("remove:{key}"));
        }
    }

    #[test]
    fn moves_active_selection_after_adding_replacement_and_removes_original() {
        let original = ServerHttp {
            kind: "http".to_string(),
            http: ServerHttpBase {
                url: "https://old.example.com".to_string(),
                password: None,
            },
            display_name: None,
            label: None,
        };
        let next = ServerHttp {
            kind: "http".to_string(),
            http: ServerHttpBase {
                url: "https://new.example.com".to_string(),
                password: None,
            },
            display_name: None,
            label: None,
        };

        let mut ops = MockOps {
            calls: Vec::new(),
            allow_add: true,
        };
        replace_server_connection(&ServerConnection::key_http(&original), next, &mut ops);
        assert_eq!(
            ops.calls,
            vec![
                "tabs:https://old.example.com",
                "add:https://new.example.com",
                "remove:https://old.example.com",
            ]
        );
    }

    #[test]
    fn keeps_original_when_replacement_cannot_be_added() {
        let original = ServerHttp {
            kind: "http".to_string(),
            http: ServerHttpBase {
                url: "https://old.example.com".to_string(),
                password: None,
            },
            display_name: None,
            label: None,
        };
        let next = ServerHttp {
            kind: "http".to_string(),
            http: ServerHttpBase {
                url: "https://new.example.com".to_string(),
                password: None,
            },
            display_name: None,
            label: None,
        };

        let mut ops = MockOps {
            calls: Vec::new(),
            allow_add: false,
        };
        replace_server_connection(&ServerConnection::key_http(&original), next, &mut ops);
        assert!(!ops.calls.iter().any(|c| c.starts_with("remove:")));
    }
}
