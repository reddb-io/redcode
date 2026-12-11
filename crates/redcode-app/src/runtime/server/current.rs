//! 1:1 port of `packages/app/src/runtime/server/current.tsx`.
//!
//! Headless current-server context and keyed provider controller (Rule 6: no DOM/JSX).

use crate::runtime::server::health::ServerHealth;
use crate::runtime::server::registry::{
    ServerConnection, ServerConnectionAny, ServerConnectionKey,
};
use crate::ui::context::helper::{SimpleContext, create_simple_context};
use anyhow::{Result, bail};
use std::sync::Arc;

pub const SERVER_CONTEXT_NAME: &str = "Server";

/// Minimal controller surface corresponding to `ServerCtx` in `runtime.tsx`.
pub trait ServerController: Clone {
    type Data;

    fn data(&self) -> &Self::Data;

    /// Returns `true` when both handles represent the same mounted controller instance
    /// (used for `<Show when={ctx()} keyed>` remount detection).
    fn same_controller(&self, other: &Self) -> bool;
}

/// Global server-runtime facade corresponding to `useGlobal()` in `runtime.tsx`.
pub trait GlobalServerSource {
    type Ctx: ServerController;

    fn health(&self, key: &ServerConnectionKey) -> Option<ServerHealth>;
    fn ensure_server_ctx(&self, conn: &ServerConnectionAny) -> Self::Ctx;
    fn server_ctx(&self, key: &ServerConnectionKey) -> Option<Self::Ctx>;
}

/// Props accepted by the inner `Server` simple context (`conn` + active `ctx`).
#[derive(Clone, Debug)]
pub struct ServerContextProps<C> {
    pub conn: ServerConnectionAny,
    pub ctx: C,
}

/// Resolved current-server context value exposed by `useServer`.
#[derive(Clone)]
pub struct ServerContext<C, G> {
    conn: ServerConnectionAny,
    key: ServerConnectionKey,
    is_local: bool,
    ctx: C,
    global: Arc<G>,
}

impl<C, G> ServerContext<C, G> {
    pub fn new(conn: ServerConnectionAny, ctx: C, global: Arc<G>) -> Self {
        let key = ServerConnection::key(&conn);
        let is_local = ServerConnection::local(Some(&conn));
        Self {
            conn,
            key,
            is_local,
            ctx,
            global,
        }
    }

    pub fn conn(&self) -> &ServerConnectionAny {
        &self.conn
    }

    pub fn key(&self) -> &ServerConnectionKey {
        &self.key
    }

    pub fn is_local(&self) -> bool {
        self.is_local
    }

    pub fn ctx(&self) -> &C {
        &self.ctx
    }
}

impl<C, G> ServerContext<C, G>
where
    G: GlobalServerSource,
{
    /// Live health snapshot read from `global.servers.health[key]`.
    pub fn health(&self) -> Option<ServerHealth> {
        self.global.health(&self.key)
    }
}

impl<C, G> ServerContext<C, G>
where
    C: ServerController,
{
    pub fn data(&self) -> &C::Data {
        self.ctx.data()
    }
}

/// Builds the `SimpleContext` container for `"Server"` (`createSimpleContext({ name: "Server", ... })`).
pub fn create_server_simple_context<C, G>(
    global: Arc<G>,
) -> SimpleContext<ServerContext<C, G>, ServerContextProps<C>>
where
    C: 'static,
    G: 'static,
{
    create_simple_context(SERVER_CONTEXT_NAME, None, move |props: ServerContextProps<C>| {
        ServerContext::new(props.conn, props.ctx, Arc::clone(&global))
    })
}

/// Reads the current server context, failing when called outside [`ServerProvider`] (`useServer`).
pub fn use_server<C, G>(
    context: Option<&ServerContext<C, G>>,
) -> Result<&ServerContext<C, G>> {
    match context {
        Some(value) => Ok(value),
        None => bail!("{SERVER_CONTEXT_NAME} context must be used within a context provider"),
    }
}

/// Reads `server.ctx.data` from the active server context (`useData`).
pub fn use_data<C, G>(context: Option<&ServerContext<C, G>>) -> Result<&C::Data>
where
    C: ServerController,
{
    Ok(use_server(context)?.ctx().data())
}

/// Keyed current-server provider (`ServerProvider`).
///
/// Must be keyed by connection. A server that rejected credentials gets a new controller once
/// healthy again, incrementing [`Self::mount_generation`] so dependents remount with it.
/// Until the server is healthy (or while `server_ctx` returns `None`), the previous controller
/// is retained.
pub struct ServerProvider<C, G>
where
    C: ServerController,
    G: GlobalServerSource<Ctx = C>,
{
    conn: ServerConnectionAny,
    key: ServerConnectionKey,
    global: Arc<G>,
    current_ctx: C,
    mount_generation: u64,
}

impl<C, G> ServerProvider<C, G>
where
    C: ServerController,
    G: GlobalServerSource<Ctx = C>,
{
    pub fn new(conn: ServerConnectionAny, global: Arc<G>) -> Self {
        let key = ServerConnection::key(&conn);
        let initial = global.ensure_server_ctx(&conn);
        let current_ctx = Self::resolve_live(global.as_ref(), &key).unwrap_or(initial);
        Self {
            conn,
            key,
            global,
            current_ctx,
            mount_generation: 1,
        }
    }

    fn resolve_live(global: &G, key: &ServerConnectionKey) -> Option<C> {
        if global.health(key).is_some_and(|h| h.healthy) {
            global.server_ctx(key)
        } else {
            None
        }
    }

    /// Re-evaluates the memo `(health[key]?.healthy ? global.serverCtx(key) : undefined) ?? previous`.
    /// Returns `true` when the active controller identity changed (triggering a keyed remount).
    pub fn refresh(&mut self) -> bool {
        let Some(next) = Self::resolve_live(self.global.as_ref(), &self.key) else {
            return false;
        };
        if self.current_ctx.same_controller(&next) {
            return false;
        }
        self.current_ctx = next;
        self.mount_generation += 1;
        true
    }

    pub fn conn(&self) -> &ServerConnectionAny {
        &self.conn
    }

    pub fn key(&self) -> &ServerConnectionKey {
        &self.key
    }

    pub fn ctx(&self) -> &C {
        &self.current_ctx
    }

    pub fn mount_generation(&self) -> u64 {
        self.mount_generation
    }

    pub fn provide(&self) -> ServerContext<C, G> {
        ServerContext::new(
            self.conn.clone(),
            self.current_ctx.clone(),
            Arc::clone(&self.global),
        )
    }

    pub fn provide_refreshed(&mut self) -> ServerContext<C, G> {
        let _ = self.refresh();
        self.provide()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::persistence::{ServerHttp, ServerHttpBase};
    use crate::runtime::server::registry::{ServerExtension, ServerSidecar};
    use std::collections::HashMap;
    use std::sync::Mutex;

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct StubServerCtx {
        id: u64,
        data: String,
    }

    impl ServerController for StubServerCtx {
        type Data = String;

        fn data(&self) -> &Self::Data {
            &self.data
        }

        fn same_controller(&self, other: &Self) -> bool {
            self.id == other.id
        }
    }

    #[derive(Default)]
    struct StubGlobal {
        health: Mutex<HashMap<ServerConnectionKey, ServerHealth>>,
        ctxs: Mutex<HashMap<ServerConnectionKey, StubServerCtx>>,
        next_id: Mutex<u64>,
    }

    impl StubGlobal {
        fn set_health(&self, key: &ServerConnectionKey, health: ServerHealth) {
            self.health.lock().unwrap().insert(key.clone(), health);
        }

        fn replace_ctx(&self, key: &ServerConnectionKey, data: impl Into<String>) -> StubServerCtx {
            let mut next = self.next_id.lock().unwrap();
            *next += 1;
            let ctx = StubServerCtx {
                id: *next,
                data: data.into(),
            };
            self.ctxs.lock().unwrap().insert(key.clone(), ctx.clone());
            ctx
        }

        fn drop_ctx(&self, key: &ServerConnectionKey) {
            self.ctxs.lock().unwrap().remove(key);
        }
    }

    impl GlobalServerSource for StubGlobal {
        type Ctx = StubServerCtx;

        fn health(&self, key: &ServerConnectionKey) -> Option<ServerHealth> {
            self.health.lock().unwrap().get(key).cloned()
        }

        fn ensure_server_ctx(&self, conn: &ServerConnectionAny) -> Self::Ctx {
            let key = ServerConnection::key(conn);
            if let Some(existing) = self.ctxs.lock().unwrap().get(&key).cloned() {
                return existing;
            }
            self.replace_ctx(&key, format!("data:{}", key.as_str()))
        }

        fn server_ctx(&self, key: &ServerConnectionKey) -> Option<Self::Ctx> {
            let unauthorized = self
                .health
                .lock()
                .unwrap()
                .get(key)
                .and_then(|h| h.unauthorized)
                .unwrap_or(false);
            if unauthorized {
                return None;
            }
            self.ctxs.lock().unwrap().get(key).cloned()
        }
    }

    fn http_conn(url: &str) -> ServerConnectionAny {
        ServerConnectionAny::Http(ServerHttp {
            kind: "http".to_owned(),
            http: ServerHttpBase {
                url: url.to_owned(),
                password: None,
            },
            display_name: None,
            label: None,
        })
    }

    #[test]
    fn retains_previous_controller_until_server_becomes_healthy_then_remounts_with_new_controller() {
        let global = Arc::new(StubGlobal::default());
        let conn = http_conn("https://remote.example");
        let key = ServerConnection::key(&conn);

        global.set_health(
            &key,
            ServerHealth {
                healthy: true,
                version: Some("1.0.0".to_owned()),
                ..Default::default()
            },
        );

        let mut provider = ServerProvider::new(conn, Arc::clone(&global));
        assert_eq!(provider.mount_generation(), 1);
        let initial_id = provider.ctx().id;
        assert_eq!(provider.ctx().data(), "data:https://remote.example");

        let server = provider.provide();
        assert!(!server.is_local());
        assert_eq!(server.key(), &key);
        assert_eq!(server.health().unwrap().version.as_deref(), Some("1.0.0"));
        assert_eq!(
            use_data(Some(&server)).unwrap(),
            "data:https://remote.example"
        );

        // Credentials rejected -> controller disposed on global, health becomes unhealthy.
        global.set_health(
            &key,
            ServerHealth {
                healthy: false,
                unauthorized: Some(true),
                ..Default::default()
            },
        );
        global.drop_ctx(&key);
        assert!(!provider.refresh());
        assert_eq!(provider.ctx().id, initial_id);
        assert_eq!(provider.mount_generation(), 1);
        // Live health getter reflects latest global state immediately.
        assert_eq!(server.health().unwrap().unauthorized, Some(true));

        // New credentials saved -> new controller created, but not healthy yet: still keeps previous.
        let replacement = global.replace_ctx(&key, "data:reauthenticated");
        assert!(!provider.refresh());
        assert_eq!(provider.ctx().id, initial_id);
        assert_eq!(provider.mount_generation(), 1);

        // Server health recovers -> switches to replacement controller and increments generation.
        global.set_health(
            &key,
            ServerHealth {
                healthy: true,
                version: Some("1.0.1".to_owned()),
                ..Default::default()
            },
        );
        assert!(provider.refresh());
        assert_eq!(provider.ctx().id, replacement.id);
        assert_eq!(provider.mount_generation(), 2);

        let refreshed = provider.provide();
        assert_eq!(use_data(Some(&refreshed)).unwrap(), "data:reauthenticated");
        assert_eq!(
            refreshed.health().unwrap().version.as_deref(),
            Some("1.0.1")
        );

        // Subsequent refresh with same healthy controller does not trigger another remount.
        assert!(!provider.refresh());
        assert_eq!(provider.mount_generation(), 2);
    }

    #[test]
    fn computes_is_local_and_errors_outside_provider() {
        let global = Arc::new(StubGlobal::default());

        let sidecar = ServerConnectionAny::Sidecar(ServerSidecar {
            variant: "base".to_owned(),
            http: ServerHttpBase {
                url: "http://127.0.0.1:4096".to_owned(),
                password: None,
            },
            display_name: None,
            label: None,
        });
        let local_provider = ServerProvider::new(sidecar, Arc::clone(&global));
        assert!(local_provider.provide().is_local());

        let localhost = ServerProvider::new(http_conn("http://localhost:4096"), Arc::clone(&global));
        assert!(localhost.provide().is_local());

        let ext = ServerConnectionAny::Extension(ServerExtension {
            key: "wsl:Debian".to_owned(),
            extension: "wsl".to_owned(),
            state: "ready".to_owned(),
            connecting: false,
            authentication_required: false,
            managed: false,
            http: ServerHttpBase {
                url: "http://127.0.0.1:4097".to_owned(),
                password: None,
            },
            display_name: None,
            label: None,
        });
        let ext_provider = ServerProvider::new(ext, Arc::clone(&global));
        assert!(!ext_provider.provide().is_local());

        let missing: Option<&ServerContext<StubServerCtx, StubGlobal>> = None;
        assert_eq!(
            use_server(missing).err().unwrap().to_string(),
            "Server context must be used within a context provider"
        );
        assert_eq!(
            use_data(missing).err().unwrap().to_string(),
            "Server context must be used within a context provider"
        );

        let simple = create_server_simple_context::<StubServerCtx, StubGlobal>(Arc::clone(&global));
        assert_eq!(simple.name(), "Server");
        let provided = simple.provide(ServerContextProps {
            conn: http_conn("http://127.0.0.1:4096"),
            ctx: StubServerCtx {
                id: 99,
                data: "ok".to_owned(),
            },
        });
        assert!(provided.is_local());
        assert_eq!(simple.require(Some(&provided)).unwrap().data(), "ok");
    }
}
