//! 1:1 port of `packages/gui-extensions/src/wsl/servers.ts`.

use super::contract::{
    WslDistroProbe, WslJob, WslOpencodeCheck, WslServerConfig, WslServerItem, WslServerRuntime,
    WslServersState,
};
use super::runtime::{BoxFuture, TranslateFn, WslCliBuild, WslRuntimeOps};
use crate::gui_extensions::sdk::core::{AbortSignal, ParamValue, Params};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::watch;
use tokio::task::JoinSet;

pub type ExitCallback = Box<dyn FnOnce(Option<i32>, Option<String>) + Send>;

pub trait RunningSidecar: Send + Sync {
    fn url(&self) -> &str;
    fn password(&self) -> Option<&str>;
    fn stop(&self) -> BoxFuture<()>;
    fn on_exit(&self, cb: ExitCallback);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WslLogLevel {
    Info,
    Error,
}

pub type LogFn = Arc<dyn Fn(WslLogLevel, &str, Value) + Send + Sync>;
pub type SpawnSidecarFn = Arc<
    dyn Fn(String, AbortSignal) -> BoxFuture<Result<Arc<dyn RunningSidecar>, String>> + Send + Sync,
>;
pub type InstallCliFn =
    Arc<dyn Fn(String, WslCliBuild) -> BoxFuture<Result<(), String>> + Send + Sync>;
pub type ReadServersFn = Arc<dyn Fn() -> Vec<WslServerConfig> + Send + Sync>;
pub type WriteServersFn = Arc<dyn Fn(Vec<WslServerConfig>) + Send + Sync>;
type ListenerFn = Arc<dyn Fn() + Send + Sync>;

pub struct WslServersControllerOptions {
    pub cli: WslCliBuild,
    pub runtime: Arc<dyn WslRuntimeOps>,
    pub t: TranslateFn,
    pub log: LogFn,
    /// Rejects once signal aborts, after any process it started has exited.
    pub spawn_sidecar: SpawnSidecarFn,
    pub install_cli: InstallCliFn,
    pub read_servers: ReadServersFn,
    pub write_servers: WriteServersFn,
}

struct InFlightStart {
    generation: u64,
    abort: AbortSignal,
    done_rx: watch::Receiver<bool>,
}

struct ControllerInner {
    cli: WslCliBuild,
    runtime: Arc<dyn WslRuntimeOps>,
    t: TranslateFn,
    log: LogFn,
    spawn_sidecar: SpawnSidecarFn,
    install_cli: InstallCliFn,
    read_servers: ReadServersFn,
    write_servers: WriteServersFn,
    state: Mutex<WslServersState>,
    listeners: Mutex<BTreeMap<u64, ListenerFn>>,
    next_listener_id: AtomicU64,
    sidecars: Mutex<HashMap<String, Arc<dyn RunningSidecar>>>,
    // Starts in flight. Stopping one aborts its CLI discovery and health polling and waits until
    // its process exited, so a restart, reload, disable or quit never leaves a sidecar running
    // beside or after it.
    starts: Mutex<HashMap<String, InFlightStart>>,
    next_start_gen: AtomicU64,
    closed: AtomicBool,
}

#[derive(Clone)]
pub struct WslServersController {
    inner: Arc<ControllerInner>,
}

pub fn wsl_server_id_for_distro(distro: &str) -> String {
    format!("wsl:{distro}")
}

pub fn create_wsl_servers_controller(
    options: WslServersControllerOptions,
) -> WslServersController {
    WslServersController {
        inner: Arc::new(ControllerInner {
            cli: options.cli,
            runtime: options.runtime,
            t: options.t,
            log: options.log,
            spawn_sidecar: options.spawn_sidecar,
            install_cli: options.install_cli,
            read_servers: options.read_servers,
            write_servers: options.write_servers,
            state: Mutex::new(initial_state()),
            listeners: Mutex::new(BTreeMap::new()),
            next_listener_id: AtomicU64::new(1),
            sidecars: Mutex::new(HashMap::new()),
            starts: Mutex::new(HashMap::new()),
            next_start_gen: AtomicU64::new(1),
            closed: AtomicBool::new(false),
        }),
    }
}

impl WslServersController {
    pub fn get_state(&self) -> WslServersState {
        self.inner.state.lock().unwrap().clone()
    }

    pub fn subscribe(
        &self,
        listener: impl Fn() + Send + Sync + 'static,
    ) -> Box<dyn FnOnce() + Send> {
        let id = self.inner.next_listener_id.fetch_add(1, Ordering::Relaxed);
        self.inner
            .listeners
            .lock()
            .unwrap()
            .insert(id, Arc::new(listener));
        let inner = Arc::clone(&self.inner);
        Box::new(move || {
            inner.listeners.lock().unwrap().remove(&id);
        })
    }

    fn emit(&self) {
        let snapshot: Vec<ListenerFn> = self
            .inner
            .listeners
            .lock()
            .unwrap()
            .values()
            .cloned()
            .collect();
        for listener in snapshot {
            listener();
        }
    }

    fn update_state(&self, mutate: impl FnOnce(&mut WslServersState)) {
        {
            let mut state = self.inner.state.lock().unwrap();
            mutate(&mut state);
        }
        self.emit();
    }

    fn update_server(&self, id: &str, update: impl FnOnce(&mut WslServerItem)) {
        self.update_state(|state| {
            if let Some(item) = state.servers.iter_mut().find(|item| item.config.id == id) {
                update(item);
            }
        });
    }

    fn set_runtime(&self, id: &str, runtime: WslServerRuntime) {
        self.update_server(id, |item| {
            item.runtime = runtime;
        });
    }

    fn set_cli_check(&self, distro: String, check: WslOpencodeCheck) {
        self.update_state(|state| {
            state.opencode_checks.insert(distro, check);
        });
    }

    fn refresh_from_store(&self) {
        let persisted = (self.inner.read_servers)();
        self.update_state(|state| {
            let items: Vec<WslServerItem> = persisted
                .into_iter()
                .map(|config| {
                    let runtime = state
                        .servers
                        .iter()
                        .find(|item| item.config.id == config.id)
                        .map(|item| item.runtime.clone())
                        .unwrap_or(WslServerRuntime::Stopped);
                    WslServerItem { config, runtime }
                })
                .collect();
            state.servers = items;
        });
    }

    async fn inspect_cli(&self, distro: &str) -> Result<WslOpencodeCheck, String> {
        let resolved = self.inner.runtime.resolve_cli(distro, None).await?;
        let version = match resolved.as_deref() {
            Some(cmd) => self.inner.runtime.read_cli_version(cmd, distro, None).await?,
            None => None,
        };
        Ok(cli_check(
            &self.inner.t,
            distro,
            resolved,
            version,
            &self.inner.cli.version,
        ))
    }

    async fn refresh_cli_check(&self, distro: &str) -> Result<WslOpencodeCheck, String> {
        let check = self.inspect_cli(distro).await?;
        self.set_cli_check(distro.to_owned(), check.clone());
        Ok(check)
    }

    async fn refresh_cli_check_safely(&self, id: String, distro: String) {
        if let Err(message) = self.refresh_cli_check(&distro).await {
            (self.inner.log)(
                WslLogLevel::Error,
                "wsl CLI check failed",
                serde_json::json!({ "id": id, "distro": distro, "message": message }),
            );
        }
    }

    async fn refresh_cli_checks(&self) {
        let servers: Vec<(String, String)> = {
            let state = self.inner.state.lock().unwrap();
            state
                .servers
                .iter()
                .map(|item| (item.config.id.clone(), item.config.distro.clone()))
                .collect()
        };

        let mut set = JoinSet::new();
        for (id, distro) in servers {
            let this = self.clone();
            set.spawn(async move {
                this.refresh_cli_check_safely(id, distro).await;
            });
        }
        while set.join_next().await.is_some() {}
    }

    async fn probe_addable_distros(&self, distros: &[String]) -> Result<(), String> {
        let mut seen = HashSet::new();
        let unique: Vec<String> = distros
            .iter()
            .filter(|distro| seen.insert((*distro).clone()))
            .cloned()
            .collect();

        let pending_probes: Vec<String> = {
            let state = self.inner.state.lock().unwrap();
            unique
                .iter()
                .filter(|distro| !state.distro_probes.contains_key(distro.as_str()))
                .cloned()
                .collect()
        };

        if !pending_probes.is_empty() {
            let mut set = JoinSet::new();
            for distro in pending_probes {
                let runtime = Arc::clone(&self.inner.runtime);
                set.spawn(async move {
                    let probe = runtime.probe_distro(&distro, None).await?;
                    Ok::<(String, WslDistroProbe), String>((distro, probe))
                });
            }
            let mut results = Vec::new();
            while let Some(res) = set.join_next().await {
                let pair = res.map_err(|err| err.to_string())??;
                results.push(pair);
            }
            if !results.is_empty() {
                self.update_state(|state| {
                    for (distro, probe) in results {
                        state.distro_probes.insert(distro, probe);
                    }
                });
            }
        }

        let pending_checks: Vec<String> = {
            let state = self.inner.state.lock().unwrap();
            unique
                .iter()
                .filter(|distro| {
                    distro_probe_ready(state.distro_probes.get(distro.as_str()))
                        && !state.opencode_checks.contains_key(distro.as_str())
                })
                .cloned()
                .collect()
        };

        if !pending_checks.is_empty() {
            let mut set = JoinSet::new();
            for distro in pending_checks {
                let this = self.clone();
                set.spawn(async move {
                    let check = this.inspect_cli(&distro).await?;
                    Ok::<(String, WslOpencodeCheck), String>((distro, check))
                });
            }
            let mut results = Vec::new();
            while let Some(res) = set.join_next().await {
                let pair = res.map_err(|err| err.to_string())??;
                results.push(pair);
            }
            if !results.is_empty() {
                self.update_state(|state| {
                    for (distro, check) in results {
                        state.opencode_checks.insert(distro, check);
                    }
                });
            }
        }

        Ok(())
    }

    async fn refresh_distro_lists(
        &self,
    ) -> Result<(Vec<super::contract::WslInstalledDistro>, Vec<super::contract::WslOnlineDistro>), String>
    {
        let (installed, online) = tokio::join!(
            self.inner.runtime.list_installed(None),
            self.inner.runtime.list_online(None),
        );
        Ok((installed?, online?))
    }

    pub async fn start_server(&self, id: &str) {
        let distro = {
            let state = self.inner.state.lock().unwrap();
            state
                .servers
                .iter()
                .find(|item| item.config.id == id)
                .map(|item| item.config.distro.clone())
        };
        let Some(distro) = distro else {
            return;
        };

        self.stop_server(id).await;

        if self.inner.closed.load(Ordering::SeqCst) {
            return;
        }

        let generation = self.inner.next_start_gen.fetch_add(1, Ordering::Relaxed);
        let abort = AbortSignal::new();
        let (done_tx, done_rx) = watch::channel(false);

        self.inner.starts.lock().unwrap().insert(
            id.to_owned(),
            InFlightStart {
                generation,
                abort: abort.clone(),
                done_rx,
            },
        );

        self.launch(id.to_owned(), distro, generation, abort, done_tx)
            .await;
    }

    async fn launch(
        &self,
        id: String,
        distro: String,
        generation: u64,
        abort: AbortSignal,
        done_tx: watch::Sender<bool>,
    ) {
        let is_current = || {
            self.inner
                .starts
                .lock()
                .unwrap()
                .get(&id)
                .is_some_and(|entry| entry.generation == generation)
        };

        self.set_runtime(&id, WslServerRuntime::Starting);
        (self.inner.log)(
            WslLogLevel::Info,
            "wsl sidecar starting",
            serde_json::json!({ "id": id, "distro": distro }),
        );

        match (self.inner.spawn_sidecar)(distro.clone(), abort).await {
            Ok(sidecar) => {
                if !is_current() {
                    sidecar.stop().await;
                    let _ = done_tx.send(true);
                    return;
                }

                self.inner.starts.lock().unwrap().remove(&id);
                self.inner
                    .sidecars
                    .lock()
                    .unwrap()
                    .insert(id.clone(), Arc::clone(&sidecar));

                let url = sidecar.url().to_owned();
                let password = sidecar.password().map(str::to_owned);
                self.set_runtime(
                    &id,
                    WslServerRuntime::Ready {
                        url: url.clone(),
                        password,
                    },
                );

                let exit_controller = self.clone();
                let exit_id = id.clone();
                let exit_distro = distro.clone();
                let exit_sidecar = Arc::clone(&sidecar);
                sidecar.on_exit(Box::new(move |code, signal| {
                    let removed = {
                        let mut sidecars = exit_controller.inner.sidecars.lock().unwrap();
                        if sidecars
                            .get(&exit_id)
                            .is_some_and(|cur| Arc::ptr_eq(cur, &exit_sidecar))
                        {
                            sidecars.remove(&exit_id);
                            true
                        } else {
                            false
                        }
                    };
                    if !removed {
                        return;
                    }
                    let mut params = Params::new();
                    params.insert(
                        "code".to_owned(),
                        match code {
                            Some(c) => ParamValue::from(i64::from(c)),
                            None => ParamValue::from("null"),
                        },
                    );
                    params.insert(
                        "signal".to_owned(),
                        ParamValue::from(signal.as_deref().unwrap_or("null")),
                    );
                    let message = (exit_controller.inner.t)("error.serverExited", Some(&params));
                    exit_controller.set_runtime(&exit_id, WslServerRuntime::Failed { message });
                    (exit_controller.inner.log)(
                        WslLogLevel::Error,
                        "wsl sidecar exited",
                        serde_json::json!({
                            "id": exit_id,
                            "distro": exit_distro,
                            "code": code,
                            "signal": signal,
                        }),
                    );
                }));

                let check_controller = self.clone();
                let check_id = id.clone();
                let check_distro = distro.clone();
                tokio::spawn(async move {
                    check_controller
                        .refresh_cli_check_safely(check_id, check_distro)
                        .await;
                });

                (self.inner.log)(
                    WslLogLevel::Info,
                    "wsl sidecar ready",
                    serde_json::json!({ "id": id, "distro": distro, "url": url }),
                );
            }
            Err(message) => {
                if !is_current() {
                    let _ = done_tx.send(true);
                    return;
                }
                self.inner.starts.lock().unwrap().remove(&id);
                self.set_runtime(
                    &id,
                    WslServerRuntime::Failed {
                        message: message.clone(),
                    },
                );
                (self.inner.log)(
                    WslLogLevel::Error,
                    "wsl sidecar failed to start",
                    serde_json::json!({ "id": id, "distro": distro, "message": message }),
                );
            }
        }

        let _ = done_tx.send(true);
    }

    async fn stop_server(&self, id: &str) {
        let startup = self.inner.starts.lock().unwrap().remove(id);
        let had_startup = startup.is_some();
        if let Some(mut startup) = startup {
            startup.abort.abort();
            let _ = startup.done_rx.wait_for(|&done| done).await;
        }

        let existing = self.inner.sidecars.lock().unwrap().remove(id);
        let had_existing = existing.is_some();
        if let Some(sidecar) = existing {
            sidecar.stop().await;
        }

        if had_startup || had_existing {
            self.set_runtime(id, WslServerRuntime::Stopped);
        }
    }

    async fn run_job<T, F>(&self, job: WslJob, runner: F) -> T
    where
        F: std::future::Future<Output = T>,
    {
        self.update_state(|state| {
            state.job = Some(job);
        });
        let result = runner.await;
        self.update_state(|state| {
            state.job = None;
        });
        result
    }

    pub fn start_configured_servers(&self) {
        self.inner.closed.store(false, Ordering::SeqCst);
        self.refresh_from_store();

        let check_controller = self.clone();
        tokio::spawn(async move {
            check_controller.refresh_cli_checks().await;
        });

        let ids: Vec<String> = {
            let state = self.inner.state.lock().unwrap();
            state
                .servers
                .iter()
                .map(|item| item.config.id.clone())
                .collect()
        };
        for id in ids {
            let this = self.clone();
            tokio::spawn(async move {
                this.start_server(&id).await;
            });
        }
    }

    pub async fn probe_runtime(&self) {
        self.run_job(WslJob::Runtime { started_at: now_ms() }, async {
            let next = self.inner.runtime.probe_runtime(None).await;
            self.update_state(|state| {
                let pending_restart = state.pending_restart && !next.available;
                state.runtime = Some(next);
                state.pending_restart = pending_restart;
            });
        })
        .await;
    }

    pub async fn refresh_distros(&self) -> Result<(), String> {
        self.run_job(WslJob::Distros { started_at: now_ms() }, async {
            let (installed, online) = self.refresh_distro_lists().await?;
            self.update_state(|state| {
                state.installed = installed;
                state.online = online;
            });
            Ok(())
        })
        .await
    }

    pub async fn install_wsl(&self) -> Result<(), String> {
        self.run_job(WslJob::InstallWsl { started_at: now_ms() }, async {
            self.inner.runtime.install_runtime_elevated(None).await?;
            let next = self.inner.runtime.probe_runtime(None).await;
            let pending_restart = !next.available;
            self.update_state(|state| {
                state.runtime = Some(next);
                state.pending_restart = pending_restart;
            });
            Ok(())
        })
        .await
    }

    pub async fn install_distro(&self, distro: &str) -> Result<(), String> {
        self.run_job(
            WslJob::InstallDistro {
                distro: distro.to_owned(),
                started_at: now_ms(),
            },
            async {
                self.inner.runtime.install_distro(distro, None).await?;
                let (installed, online) = self.refresh_distro_lists().await?;
                let probe = self.inner.runtime.probe_distro(distro, None).await?;
                self.update_state(|state| {
                    state.installed = installed;
                    state.online = online;
                    state.distro_probes.insert(distro.to_owned(), probe);
                });
                Ok(())
            },
        )
        .await
    }

    pub async fn probe_addable(&self, distros: &[String]) -> Result<(), String> {
        if distros.is_empty() {
            return Ok(());
        }
        self.run_job(
            WslJob::ProbeAddable {
                distros: distros.to_vec(),
                started_at: now_ms(),
            },
            self.probe_addable_distros(distros),
        )
        .await
    }

    pub async fn install_opencode(&self, distro: &str) -> Result<(), String> {
        self.run_job(
            WslJob::InstallOpencode {
                distro: distro.to_owned(),
                started_at: now_ms(),
            },
            async {
                let id = {
                    let state = self.inner.state.lock().unwrap();
                    state
                        .servers
                        .iter()
                        .find(|item| item.config.distro == distro)
                        .map(|item| item.config.id.clone())
                };

                if let Some(ref id) = id {
                    self.stop_server(id).await;
                }
                (self.inner.install_cli)(distro.to_owned(), self.inner.cli.clone()).await?;
                let check = self.refresh_cli_check(distro).await?;
                require_matching_cli(&self.inner.t, &check, &self.inner.cli.version)?;

                if let Some(ref id) = id {
                    self.start_server(id).await;
                }
                Ok(())
            },
        )
        .await
    }

    pub async fn add_server(&self, distro: &str) -> Result<WslServerConfig, String> {
        let id = wsl_server_id_for_distro(distro);

        let exists = {
            let state = self.inner.state.lock().unwrap();
            state.servers.iter().any(|item| item.config.id == id)
        };
        if exists {
            let mut params = Params::new();
            params.insert("distro".to_owned(), ParamValue::from(distro));
            return Err((self.inner.t)("error.alreadyAdded", Some(&params)));
        }

        let config = WslServerConfig {
            id: id.clone(),
            distro: distro.to_owned(),
        };

        let mut persisted = (self.inner.read_servers)();
        persisted.push(config.clone());
        (self.inner.write_servers)(persisted);

        self.update_state(|state| {
            state.servers.push(WslServerItem {
                config: config.clone(),
                runtime: WslServerRuntime::Starting,
            });
        });

        let this = self.clone();
        tokio::spawn(async move {
            this.start_server(&id).await;
        });

        Ok(config)
    }

    pub async fn remove_server(&self, id: &str) {
        let distro = {
            let state = self.inner.state.lock().unwrap();
            state
                .servers
                .iter()
                .find(|item| item.config.id == id)
                .map(|item| item.config.distro.clone())
        };

        self.stop_server(id).await;

        let remaining: Vec<WslServerConfig> = (self.inner.read_servers)()
            .into_iter()
            .filter(|item| item.id != id)
            .collect();
        (self.inner.write_servers)(remaining);

        self.update_state(|state| {
            state.servers.retain(|item| item.config.id != id);
            if let Some(ref distro) = distro {
                state.distro_probes.remove(distro);
                state.opencode_checks.remove(distro);
            }
        });
    }

    pub async fn stop_servers(&self) {
        self.inner.closed.store(true, Ordering::SeqCst);

        let pending: Vec<InFlightStart> = {
            let mut starts = self.inner.starts.lock().unwrap();
            starts.drain().map(|(_, entry)| entry).collect()
        };
        for startup in &pending {
            startup.abort.abort();
        }

        let running: Vec<Arc<dyn RunningSidecar>> = {
            let mut sidecars = self.inner.sidecars.lock().unwrap();
            sidecars.drain().map(|(_, sidecar)| sidecar).collect()
        };

        let mut set = JoinSet::new();
        for mut startup in pending {
            set.spawn(async move {
                let _ = startup.done_rx.wait_for(|&done| done).await;
            });
        }
        for sidecar in running {
            set.spawn(async move {
                sidecar.stop().await;
            });
        }
        while set.join_next().await.is_some() {}
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn initial_state() -> WslServersState {
    WslServersState::default()
}

fn cli_check(
    t: &TranslateFn,
    distro: &str,
    resolved_path: Option<String>,
    version: Option<String>,
    expected_version: &str,
) -> WslOpencodeCheck {
    let Some(resolved_path) = resolved_path else {
        return WslOpencodeCheck {
            distro: distro.to_owned(),
            resolved_path: None,
            version: None,
            expected_version: Some(expected_version.to_owned()),
            matches_desktop: None,
            error: Some(t("error.opencodeMissing", None)),
        };
    };

    let Some(version) = version else {
        return WslOpencodeCheck {
            distro: distro.to_owned(),
            resolved_path: Some(resolved_path),
            version: None,
            expected_version: Some(expected_version.to_owned()),
            matches_desktop: None,
            error: Some(t("error.opencodeCannotRun", None)),
        };
    };

    let matches_desktop = version == expected_version;
    WslOpencodeCheck {
        distro: distro.to_owned(),
        resolved_path: Some(resolved_path),
        version: Some(version),
        expected_version: Some(expected_version.to_owned()),
        matches_desktop: Some(matches_desktop),
        error: None,
    }
}

fn require_matching_cli(
    t: &TranslateFn,
    check: &WslOpencodeCheck,
    expected: &str,
) -> Result<(), String> {
    if check.version.as_deref() == Some(expected) {
        return Ok(());
    }
    let installed = check
        .version
        .clone()
        .unwrap_or_else(|| t("error.noVersion", None));
    let mut params = Params::new();
    params.insert("distro".to_owned(), ParamValue::from(check.distro.as_str()));
    params.insert("installed".to_owned(), ParamValue::from(installed));
    params.insert("expected".to_owned(), ParamValue::from(expected));
    Err(t("error.updateVersion", Some(&params)))
}

fn distro_probe_ready(probe: Option<&WslDistroProbe>) -> bool {
    probe.is_some_and(|p| p.can_execute && p.has_bash && p.has_curl)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::wsl::contract::{
        WslInstalledDistro, WslOnlineDistro, WslRuntimeCheck,
    };
    use crate::gui_extensions::wsl::runtime::{RunWslOptions, WslCommandResult};
    use std::process::{Child, Command, Stdio};
    use std::time::Duration;

    struct DummyRuntime;

    impl WslRuntimeOps for DummyRuntime {
        fn run_wsl_sh(
            &self,
            _script: &str,
            _distro: Option<&str>,
            _opts: Option<RunWslOptions>,
        ) -> BoxFuture<Result<WslCommandResult, String>> {
            Box::pin(async { Err("unused".to_owned()) })
        }

        fn probe_runtime(&self, _opts: Option<RunWslOptions>) -> BoxFuture<WslRuntimeCheck> {
            Box::pin(async {
                WslRuntimeCheck {
                    available: false,
                    version: None,
                    error: None,
                }
            })
        }

        fn list_installed(
            &self,
            _opts: Option<RunWslOptions>,
        ) -> BoxFuture<Result<Vec<WslInstalledDistro>, String>> {
            Box::pin(async { Ok(Vec::new()) })
        }

        fn list_online(
            &self,
            _opts: Option<RunWslOptions>,
        ) -> BoxFuture<Result<Vec<WslOnlineDistro>, String>> {
            Box::pin(async { Ok(Vec::new()) })
        }

        fn install_runtime_elevated(
            &self,
            _opts: Option<RunWslOptions>,
        ) -> BoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }

        fn install_distro(
            &self,
            _distro: &str,
            _opts: Option<RunWslOptions>,
        ) -> BoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }

        fn install_cli(
            &self,
            _distro: &str,
            _cli: &WslCliBuild,
            _opts: Option<RunWslOptions>,
        ) -> BoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }

        fn probe_distro(
            &self,
            name: &str,
            _opts: Option<RunWslOptions>,
        ) -> BoxFuture<Result<WslDistroProbe, String>> {
            let name = name.to_owned();
            Box::pin(async move {
                Ok(WslDistroProbe {
                    name,
                    can_execute: false,
                    has_bash: false,
                    has_curl: false,
                    error: None,
                })
            })
        }

        fn resolve_cli(
            &self,
            _distro: &str,
            _opts: Option<RunWslOptions>,
        ) -> BoxFuture<Result<Option<String>, String>> {
            Box::pin(async { Ok(None) })
        }

        fn read_cli_version(
            &self,
            _command: &str,
            _distro: &str,
            _opts: Option<RunWslOptions>,
        ) -> BoxFuture<Result<Option<String>, String>> {
            Box::pin(async { Ok(None) })
        }
    }

    fn spawn_long_running_child() -> Child {
        if cfg!(windows) {
            Command::new("ping")
                .args(["-n", "60", "127.0.0.1"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("spawn ping")
        } else {
            Command::new("sleep")
                .arg("60")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("spawn sleep")
        }
    }

    #[tokio::test]
    async fn teardown_during_a_pending_start_resolves_only_after_the_started_process_exited() {
        let children: Arc<Mutex<Vec<Arc<Mutex<Child>>>>> = Arc::new(Mutex::new(Vec::new()));
        let saved: Arc<Mutex<Vec<WslServerConfig>>> = Arc::new(Mutex::new(Vec::new()));

        let read_saved = Arc::clone(&saved);
        let write_saved = Arc::clone(&saved);
        let spawn_children = Arc::clone(&children);

        let controller = create_wsl_servers_controller(WslServersControllerOptions {
            cli: WslCliBuild {
                version: "1.0.0".to_owned(),
                binary: None,
            },
            runtime: Arc::new(DummyRuntime),
            t: Arc::new(|key, _| key.to_owned()),
            log: Arc::new(|_, _, _| {}),
            install_cli: Arc::new(|_, _| Box::pin(async { Ok(()) })),
            read_servers: Arc::new(move || read_saved.lock().unwrap().clone()),
            write_servers: Arc::new(move |servers| {
                *write_saved.lock().unwrap() = servers;
            }),
            // A real server process that never turns healthy; an abort ends it and rejects once it exited.
            spawn_sidecar: Arc::new(move |_distro, signal| {
                let child = Arc::new(Mutex::new(spawn_long_running_child()));
                spawn_children.lock().unwrap().push(Arc::clone(&child));

                Box::pin(async move {
                    signal.cancelled().await;
                    let _ = tokio::task::spawn_blocking(move || {
                        let mut guard = child.lock().unwrap();
                        let _ = guard.kill();
                        let _ = guard.wait();
                    })
                    .await;
                    Err("Aborted".to_owned())
                })
            }),
        });

        controller.add_server("Debian").await.expect("add Debian");

        while children.lock().unwrap().is_empty() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }

        let child = Arc::clone(&children.lock().unwrap()[0]);
        assert!(child.lock().unwrap().try_wait().unwrap().is_none());

        controller.stop_servers().await;

        assert!(child.lock().unwrap().try_wait().unwrap().is_some());
    }
}
