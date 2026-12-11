//! 1:1 port of `packages/gui-extensions/src/wsl/probes.ts`.

use super::contract::{WslInstalledDistro, WslProbeAddableInput, WslServersState};
use super::model::{
    AddServerProbePlan, AddServerProbePlanInput, AutoProbePlan, ProbeFailureGate,
    WslAddServerView, add_server_probe_plan, create_probe_failure_gate, run_addable_probe_plan,
};
use crate::gui_extensions::sdk::IpcClient;
use crate::gui_extensions::sdk::reactive::{KeyedHandle, KeyedOptions, KeyedSource, create_keyed};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use tokio::task::AbortHandle;

pub type WslProbeFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type WslStateAccessor = Arc<dyn Fn() -> Option<WslServersState> + Send + Sync>;
pub type WslApiAccessor = Arc<dyn Fn() -> Arc<dyn WslProbeApi> + Send + Sync>;
pub type WslViewAccessor = Arc<dyn Fn() -> WslAddServerView + Send + Sync>;
pub type WslBoolAccessor = Arc<dyn Fn() -> bool + Send + Sync>;
pub type WslSelectedDistroAccessor = Arc<dyn Fn() -> Option<String> + Send + Sync>;
pub type WslDistrosAccessor = Arc<dyn Fn() -> Vec<WslInstalledDistro> + Send + Sync>;
pub type WslErrorCallback = Arc<dyn Fn(String) + Send + Sync>;

/// IPC methods invoked by [`use_wsl_add_server_probes`] (`IpcClient<(typeof Wsl)["spec"]>`).
pub trait WslProbeApi: Send + Sync {
    fn probe_runtime(&self) -> WslProbeFuture<Result<(), String>>;
    fn refresh_distros(&self) -> WslProbeFuture<Result<(), String>>;
    fn probe_addable(&self, distros: Vec<String>) -> WslProbeFuture<Result<(), String>>;
}

impl WslProbeApi for IpcClient {
    fn probe_runtime(&self) -> WslProbeFuture<Result<(), String>> {
        let client = self.clone();
        Box::pin(async move {
            client.call("probeRuntime", None, None).await?;
            Ok(())
        })
    }

    fn refresh_distros(&self) -> WslProbeFuture<Result<(), String>> {
        let client = self.clone();
        Box::pin(async move {
            client.call("refreshDistros", None, None).await?;
            Ok(())
        })
    }

    fn probe_addable(&self, distros: Vec<String>) -> WslProbeFuture<Result<(), String>> {
        let client = self.clone();
        Box::pin(async move {
            let payload =
                serde_json::to_value(WslProbeAddableInput { distros }).map_err(|e| e.to_string())?;
            client.call("probeAddable", Some(payload), None).await?;
            Ok(())
        })
    }
}

/// Inputs for [`use_wsl_add_server_probes`].
pub struct WslAddServerProbesInput {
    pub state: WslStateAccessor,
    pub api: WslApiAccessor,
    pub view: WslViewAccessor,
    pub adding: WslBoolAccessor,
    pub busy: WslBoolAccessor,
    pub selected_distro: WslSelectedDistroAccessor,
    pub addable_installed_distros: WslDistrosAccessor,
    pub on_error: WslErrorCallback,
}

struct ProbesMutable {
    gate: ProbeFailureGate,
    pending: Option<AddServerProbePlan>,
    active_task: Option<AbortHandle>,
}

struct ProbesInner {
    state: WslStateAccessor,
    api: WslApiAccessor,
    view: WslViewAccessor,
    adding: WslBoolAccessor,
    busy: WslBoolAccessor,
    selected_distro: WslSelectedDistroAccessor,
    addable_installed_distros: WslDistrosAccessor,
    on_error: WslErrorCallback,
    mutable: Mutex<ProbesMutable>,
    keyed: Mutex<Option<KeyedHandle>>,
}

impl ProbesInner {
    fn next_command(&self) -> Option<AddServerProbePlan> {
        {
            let guard = self.mutable.lock().unwrap();
            if guard.pending.is_some() {
                return None;
            }
        }

        let state = (self.state)();
        let view = (self.view)();
        let adding = (self.adding)();
        let busy = (self.busy)();
        let selected_distro = (self.selected_distro)();
        let addable_installed_distros = (self.addable_installed_distros)();

        let command = add_server_probe_plan(&AddServerProbePlanInput {
            state: state.as_ref(),
            view,
            adding,
            busy,
            selected_distro: selected_distro.as_deref(),
            addable_installed_distros: &addable_installed_distros,
        })?;

        let accepted = self.mutable.lock().unwrap().gate.accepts(command.key());
        accepted.then_some(command)
    }

    async fn execute_command(&self, command: &AddServerProbePlan) -> Result<(), String> {
        let api = (self.api)();
        match command {
            AddServerProbePlan::Addable { plan, .. } => {
                let outcome: Arc<Mutex<Option<Result<(), String>>>> = Arc::new(Mutex::new(None));
                let outcome_writer = Arc::clone(&outcome);
                run_addable_probe_plan(plan, move |distros| async move {
                    let res = api.probe_addable(distros).await;
                    *outcome_writer.lock().unwrap() = Some(res);
                })
                .await;
                outcome.lock().unwrap().take().unwrap_or(Ok(()))
            }
            AddServerProbePlan::Auto { plan, .. } => match plan {
                AutoProbePlan::Runtime => api.probe_runtime().await,
                AutoProbePlan::Distros => api.refresh_distros().await,
            },
        }
    }

    fn settle_command(&self, command: &AddServerProbePlan, result: Result<(), String>) {
        let succeeded = match result {
            Ok(()) => true,
            Err(cause) => {
                (self.on_error)(cause);
                false
            }
        };
        {
            let mut guard = self.mutable.lock().unwrap();
            guard.gate.settle(command.key(), succeeded);
            guard.pending = None;
            guard.active_task = None;
        }
        if let Some(handle) = self.keyed.lock().unwrap().clone() {
            handle.sync();
        }
    }

    fn start_command(self: &Arc<Self>, command: AddServerProbePlan) {
        {
            let mut guard = self.mutable.lock().unwrap();
            guard.pending = Some(command.clone());
        }

        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            let inner = Arc::clone(self);
            let handle = rt.spawn(async move {
                let result = inner.execute_command(&command).await;
                inner.settle_command(&command, result);
            });
            self.mutable.lock().unwrap().active_task = Some(handle.abort_handle());
        }
    }
}

/// Controller returned by [`use_wsl_add_server_probes`].
#[derive(Clone)]
pub struct WslAddServerProbes {
    inner: Arc<ProbesInner>,
    keyed: KeyedHandle,
}

impl WslAddServerProbes {
    /// Whether an `"addable"` probe mutation is currently pending (`probingAddable()`).
    pub fn probing_addable(&self) -> bool {
        matches!(
            self.inner.mutable.lock().unwrap().pending,
            Some(AddServerProbePlan::Addable { .. })
        )
    }

    /// Whether any probe mutation is currently pending.
    pub fn is_pending(&self) -> bool {
        self.inner.mutable.lock().unwrap().pending.is_some()
    }

    /// Clears any recorded probe failure so the dialog can retry (`resetProbeFailure()`).
    pub fn reset_probe_failure(&self) {
        self.inner.mutable.lock().unwrap().gate.reset();
        self.sync();
    }

    /// Re-evaluates the reactive `next` probe memo and kicks off the next eligible probe if changed.
    pub fn sync(&self) {
        self.keyed.sync();
    }

    /// Returns the currently eligible next probe plan without running it.
    pub fn next(&self) -> Option<AddServerProbePlan> {
        self.inner.next_command()
    }

    /// Disposes the underlying keyed effect and aborts any in-flight probe task.
    pub fn dispose(&self) {
        self.keyed.dispose();
        let mut guard = self.inner.mutable.lock().unwrap();
        if let Some(task) = guard.active_task.take() {
            task.abort();
        }
        guard.pending = None;
    }
}

/// Schedules WSL runtime, distro-list, and addable-distro probes one at a time while suppressing
/// repeated automatic retries after a failure until [`WslAddServerProbes::reset_probe_failure`]
/// is called (`useWslAddServerProbes`).
pub fn use_wsl_add_server_probes(input: WslAddServerProbesInput) -> WslAddServerProbes {
    let inner = Arc::new(ProbesInner {
        state: input.state,
        api: input.api,
        view: input.view,
        adding: input.adding,
        busy: input.busy,
        selected_distro: input.selected_distro,
        addable_installed_distros: input.addable_installed_distros,
        on_error: input.on_error,
        mutable: Mutex::new(ProbesMutable {
            gate: create_probe_failure_gate(),
            pending: None,
            active_task: None,
        }),
        keyed: Mutex::new(None),
    });

    let inner_for_source = Arc::clone(&inner);
    let inner_for_run = Arc::clone(&inner);
    let keyed = create_keyed(
        KeyedSource::plain(move || inner_for_source.next_command()),
        move |command| inner_for_run.start_command(command),
        KeyedOptions::default(),
    );

    *inner.keyed.lock().unwrap() = Some(keyed.clone());
    keyed.sync();

    WslAddServerProbes { inner, keyed }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::sdk::AbortSignal;
    use crate::gui_extensions::sdk::bridge::{
        BoxFuture, Bridge, BridgeCallRequest, BridgeListener, BridgeUnsubscribe, SubscribeReply,
    };
    use crate::gui_extensions::wsl::contract::{
        Wsl, WslDistroProbe, WslOpencodeCheck, WslRuntimeCheck,
    };
    use crate::runtime::extension::ipc::create_ipc_clients;
    use serde_json::Value;
    use tokio::sync::Notify;

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum RecordedCall {
        ProbeRuntime,
        RefreshDistros,
        ProbeAddable(Vec<String>),
    }

    struct MockWslApi {
        state: Arc<Mutex<Option<WslServersState>>>,
        calls: Arc<Mutex<Vec<RecordedCall>>>,
        fail_runtime: Arc<Mutex<bool>>,
        fail_addable: Arc<Mutex<bool>>,
        gate_addable: Arc<Mutex<Option<Arc<Notify>>>>,
    }

    impl MockWslApi {
        fn new(state: Arc<Mutex<Option<WslServersState>>>) -> Arc<Self> {
            Arc::new(Self {
                state,
                calls: Arc::new(Mutex::new(Vec::new())),
                fail_runtime: Arc::new(Mutex::new(false)),
                fail_addable: Arc::new(Mutex::new(false)),
                gate_addable: Arc::new(Mutex::new(None)),
            })
        }
    }

    impl WslProbeApi for MockWslApi {
        fn probe_runtime(&self) -> WslProbeFuture<Result<(), String>> {
            self.calls.lock().unwrap().push(RecordedCall::ProbeRuntime);
            let fail = *self.fail_runtime.lock().unwrap();
            let state = Arc::clone(&self.state);
            Box::pin(async move {
                if fail {
                    return Err("runtime probe failed".to_owned());
                }
                if let Some(s) = state.lock().unwrap().as_mut() {
                    s.runtime = Some(WslRuntimeCheck {
                        available: true,
                        version: Some("2.0.0".to_owned()),
                        error: None,
                    });
                }
                Ok(())
            })
        }

        fn refresh_distros(&self) -> WslProbeFuture<Result<(), String>> {
            self.calls
                .lock()
                .unwrap()
                .push(RecordedCall::RefreshDistros);
            let state = Arc::clone(&self.state);
            Box::pin(async move {
                if let Some(s) = state.lock().unwrap().as_mut() {
                    s.installed = vec![WslInstalledDistro {
                        name: "Ubuntu".to_owned(),
                        version: Some(2),
                        is_default: true,
                    }];
                }
                Ok(())
            })
        }

        fn probe_addable(&self, distros: Vec<String>) -> WslProbeFuture<Result<(), String>> {
            self.calls
                .lock()
                .unwrap()
                .push(RecordedCall::ProbeAddable(distros.clone()));
            let fail = *self.fail_addable.lock().unwrap();
            let gate = self.gate_addable.lock().unwrap().clone();
            let state = Arc::clone(&self.state);
            Box::pin(async move {
                if let Some(notify) = gate {
                    notify.notified().await;
                }
                if fail {
                    return Err("addable probe failed".to_owned());
                }
                if let Some(s) = state.lock().unwrap().as_mut() {
                    for d in distros {
                        s.distro_probes.insert(
                            d.clone(),
                            WslDistroProbe {
                                name: d.clone(),
                                can_execute: true,
                                has_bash: true,
                                has_curl: true,
                                error: None,
                            },
                        );
                        s.opencode_checks.insert(
                            d.clone(),
                            WslOpencodeCheck {
                                distro: d,
                                resolved_path: Some("/usr/local/bin/redcode".to_owned()),
                                version: Some("1.0.0".to_owned()),
                                expected_version: Some("1.0.0".to_owned()),
                                matches_desktop: Some(true),
                                error: None,
                            },
                        );
                    }
                }
                Ok(())
            })
        }
    }

    async fn settle_tasks() {
        for _ in 0..16 {
            tokio::task::yield_now().await;
        }
    }

    #[tokio::test]
    async fn runs_runtime_then_distros_then_addable_probes_sequentially() {
        let state = Arc::new(Mutex::new(Some(WslServersState::default())));
        let api = MockWslApi::new(Arc::clone(&state));
        let errors: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));

        let state_r = Arc::clone(&state);
        let state_distros = Arc::clone(&state);
        let api_r = Arc::clone(&api);
        let errors_w = Arc::clone(&errors);

        let probes = use_wsl_add_server_probes(WslAddServerProbesInput {
            state: Arc::new(move || state_r.lock().unwrap().clone()),
            api: Arc::new(move || Arc::clone(&api_r) as Arc<dyn WslProbeApi>),
            view: Arc::new(|| WslAddServerView::Main),
            adding: Arc::new(|| false),
            busy: Arc::new(|| false),
            selected_distro: Arc::new(|| Some("Ubuntu".to_owned())),
            addable_installed_distros: Arc::new(move || {
                state_distros
                    .lock()
                    .unwrap()
                    .as_ref()
                    .map(|s| s.installed.clone())
                    .unwrap_or_default()
            }),
            on_error: Arc::new(move |err| errors_w.lock().unwrap().push(err)),
        });

        settle_tasks().await;

        assert_eq!(
            *api.calls.lock().unwrap(),
            vec![
                RecordedCall::ProbeRuntime,
                RecordedCall::RefreshDistros,
                RecordedCall::ProbeAddable(vec!["Ubuntu".to_owned()]),
            ]
        );
        assert!(errors.lock().unwrap().is_empty());
        assert!(!probes.probing_addable());
        assert!(!probes.is_pending());

        probes.dispose();
    }

    #[tokio::test]
    async fn suppresses_retry_after_failure_until_reset_probe_failure() {
        let state = Arc::new(Mutex::new(Some(WslServersState::default())));
        let api = MockWslApi::new(Arc::clone(&state));
        *api.fail_runtime.lock().unwrap() = true;
        let errors: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));

        let state_r = Arc::clone(&state);
        let api_r = Arc::clone(&api);
        let errors_w = Arc::clone(&errors);

        let probes = use_wsl_add_server_probes(WslAddServerProbesInput {
            state: Arc::new(move || state_r.lock().unwrap().clone()),
            api: Arc::new(move || Arc::clone(&api_r) as Arc<dyn WslProbeApi>),
            view: Arc::new(|| WslAddServerView::Main),
            adding: Arc::new(|| false),
            busy: Arc::new(|| false),
            selected_distro: Arc::new(|| None),
            addable_installed_distros: Arc::new(Vec::new),
            on_error: Arc::new(move |err| errors_w.lock().unwrap().push(err)),
        });

        settle_tasks().await;
        assert_eq!(*api.calls.lock().unwrap(), vec![RecordedCall::ProbeRuntime]);
        assert_eq!(*errors.lock().unwrap(), vec!["runtime probe failed"]);
        assert!(probes.next().is_none());

        // Syncing again while gated does not re-run the failed probe.
        probes.sync();
        settle_tasks().await;
        assert_eq!(api.calls.lock().unwrap().len(), 1);

        // Resetting the failure gate allows retrying once the issue clears.
        *api.fail_runtime.lock().unwrap() = false;
        probes.reset_probe_failure();
        settle_tasks().await;

        assert_eq!(
            *api.calls.lock().unwrap(),
            vec![
                RecordedCall::ProbeRuntime,
                RecordedCall::ProbeRuntime,
                RecordedCall::RefreshDistros,
            ]
        );

        probes.dispose();
    }

    #[tokio::test]
    async fn probing_addable_is_true_while_addable_probe_is_in_flight() {
        let mut initial = WslServersState {
            runtime: Some(WslRuntimeCheck {
                available: true,
                version: Some("2.0".to_owned()),
                error: None,
            }),
            ..WslServersState::default()
        };
        initial.installed = vec![WslInstalledDistro {
            name: "Ubuntu".to_owned(),
            version: Some(2),
            is_default: true,
        }];
        let state = Arc::new(Mutex::new(Some(initial)));
        let api = MockWslApi::new(Arc::clone(&state));
        let release = Arc::new(Notify::new());
        *api.gate_addable.lock().unwrap() = Some(Arc::clone(&release));

        let state_r = Arc::clone(&state);
        let state_d = Arc::clone(&state);
        let api_r = Arc::clone(&api);

        let probes = use_wsl_add_server_probes(WslAddServerProbesInput {
            state: Arc::new(move || state_r.lock().unwrap().clone()),
            api: Arc::new(move || Arc::clone(&api_r) as Arc<dyn WslProbeApi>),
            view: Arc::new(|| WslAddServerView::Main),
            adding: Arc::new(|| false),
            busy: Arc::new(|| false),
            selected_distro: Arc::new(|| Some("Ubuntu".to_owned())),
            addable_installed_distros: Arc::new(move || {
                state_d
                    .lock()
                    .unwrap()
                    .as_ref()
                    .map(|s| s.installed.clone())
                    .unwrap_or_default()
            }),
            on_error: Arc::new(|_| {}),
        });

        tokio::task::yield_now().await;
        assert!(probes.probing_addable());
        assert!(probes.is_pending());
        assert!(probes.next().is_none());

        release.notify_one();
        settle_tasks().await;
        assert!(!probes.probing_addable());
        assert!(!probes.is_pending());

        probes.dispose();
    }

    struct FakeBridge {
        listeners: Arc<Mutex<Vec<BridgeListener>>>,
        calls: Arc<Mutex<Vec<(String, Value)>>>,
    }

    impl Bridge for FakeBridge {
        fn on(&self, listener: BridgeListener) -> BridgeUnsubscribe {
            self.listeners.lock().unwrap().push(listener);
            Box::new(|| {})
        }

        fn subscribe(&self, _ipc: String) -> BoxFuture<'static, Result<SubscribeReply, String>> {
            let state = serde_json::to_value(WslServersState::default()).unwrap();
            Box::pin(async move {
                Ok(SubscribeReply {
                    available: true,
                    state: Some(state),
                })
            })
        }

        fn call(
            &self,
            request: BridgeCallRequest,
            _signal: Option<AbortSignal>,
        ) -> BoxFuture<'static, Result<Value, String>> {
            self.calls
                .lock()
                .unwrap()
                .push((request.method, request.input));
            Box::pin(async { Ok(Value::Null) })
        }
    }

    #[tokio::test]
    async fn ipc_client_implements_wsl_probe_api() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let bridge = Arc::new(FakeBridge {
            listeners: Arc::new(Mutex::new(Vec::new())),
            calls: Arc::clone(&calls),
        });
        let ipcs = create_ipc_clients(Some(bridge));
        let token = Wsl::ipc();
        let _ = ipcs.client(&token);
        settle_tasks().await;

        let client = ipcs.client(&token).expect("wsl ipc client");
        client.probe_runtime().await.unwrap();
        client.refresh_distros().await.unwrap();
        client
            .probe_addable(vec!["Ubuntu".to_owned()])
            .await
            .unwrap();

        let recorded = calls.lock().unwrap();
        assert_eq!(recorded.len(), 3);
        assert_eq!(recorded[0].0, "probeRuntime");
        assert_eq!(recorded[1].0, "refreshDistros");
        assert_eq!(recorded[2].0, "probeAddable");
        assert_eq!(recorded[2].1, serde_json::json!({ "distros": ["Ubuntu"] }));

        ipcs.dispose();
    }
}
