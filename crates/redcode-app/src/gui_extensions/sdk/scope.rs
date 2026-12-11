//! 1:1 port of `packages/gui-extensions/src/sdk/scope.ts`.
//!
//! A lifetime, named after Effect's `Scope` without its runtime. Closing it aborts `signal`, then
//! runs its finalizers in reverse order, each isolated from the others' failures, under a deadline.

use crate::gui_extensions::sdk::AbortSignal;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;

/// Future returned by an async scope finalizer or early cleanup handle.
pub type FinalizerFuture = Pin<Box<dyn Future<Output = Result<(), String>> + Send>>;

/// A scope finalizer teardown closure.
pub type FinalizerFn = Box<dyn FnOnce() -> FinalizerFuture + Send>;

/// Handle returned by [`Scope::add_finalizer`]: runs the finalizer early and removes it from the scope.
pub type EarlyCleanup = Box<dyn FnOnce() -> FinalizerFuture + Send>;

/// Future returned by [`Scope::close`].
pub type CloseFuture = Pin<Box<dyn Future<Output = ()> + Send>>;

/// Writes a structured log entry; the logger serializes each field of `data` as it is.
pub type ScopeLogFn = Arc<dyn Fn(&str, Value) + Send + Sync>;

type DetachFn = Box<dyn FnOnce() + Send>;

/// Options for [`Scope::make`].
#[derive(Clone)]
pub struct ScopeOptions {
    /// How long `close` waits for the finalizers, in milliseconds.
    pub timeout: u64,
    /// Reports finalizers that failed or timed out.
    pub log: ScopeLogFn,
}

struct DoneSignal {
    done: AtomicBool,
    notify: Notify,
}

impl DoneSignal {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            done: AtomicBool::new(false),
            notify: Notify::new(),
        })
    }

    fn mark_done(&self) {
        self.done.store(true, Ordering::SeqCst);
        self.notify.notify_waiters();
    }

    async fn wait(&self) {
        loop {
            let notified = self.notify.notified();
            if self.done.load(Ordering::SeqCst) {
                return;
            }
            notified.await;
        }
    }
}

/// A fork has `label: None`: it logs its own finalizers.
struct Finalizer {
    label: Option<String>,
    run: FinalizerFn,
}

struct RegisteredFinalizer {
    id: u64,
    finalizer: Finalizer,
}

struct RunningFinalizer {
    label: Option<String>,
    done: Arc<DoneSignal>,
}

struct ScopeState {
    next_id: u64,
    finalizers: Vec<RegisteredFinalizer>,
    /// Finalizers that started and have not settled or been given up on.
    running: HashMap<u64, RunningFinalizer>,
    /// Whether `close` has started.
    closed: bool,
    /// Completion signal for the chain of finalizers registered before closing.
    chain_done: Option<Arc<DoneSignal>>,
}

struct ScopeInner {
    name: String,
    options: ScopeOptions,
    signal: AbortSignal,
    detach: Mutex<Option<DetachFn>>,
    state: Mutex<ScopeState>,
}

struct Deadline {
    passed: Arc<DoneSignal>,
    timer: tokio::task::JoinHandle<()>,
}

impl Deadline {
    fn new(inner: &Arc<ScopeInner>) -> Self {
        let passed = DoneSignal::new();
        let passed_clone = Arc::clone(&passed);
        let inner_clone = Arc::clone(inner);
        let timeout = Duration::from_millis(inner.options.timeout);
        let timer = tokio::spawn(async move {
            tokio::time::sleep(timeout).await;
            let timed_out_labels: Vec<String> = {
                let mut state = inner_clone.state.lock().unwrap();
                state
                    .running
                    .drain()
                    .filter_map(|(_, entry)| entry.label)
                    .collect()
            };
            for label in timed_out_labels {
                (inner_clone.options.log)(
                    "scope finalizer timed out",
                    json!({
                        "scope": inner_clone.name,
                        "finalizer": label,
                    }),
                );
            }
            passed_clone.mark_done();
        });
        Self { passed, timer }
    }

    fn cancel(self) {
        self.timer.abort();
    }
}

fn start_finalizer(inner: &Arc<ScopeInner>, finalizer: Finalizer) -> Arc<DoneSignal> {
    let done = DoneSignal::new();
    let run_id = {
        let mut state = inner.state.lock().unwrap();
        let id = state.next_id;
        state.next_id += 1;
        state.running.insert(
            id,
            RunningFinalizer {
                label: finalizer.label,
                done: Arc::clone(&done),
            },
        );
        id
    };

    let inner_clone = Arc::clone(inner);
    let done_clone = Arc::clone(&done);
    tokio::spawn(async move {
        // Yield once so the calling code observes synchronous state before the finalizer runs
        // (mirrors `Promise.resolve().then(finalizer.run)`).
        tokio::task::yield_now().await;
        if let Err(cause) = (finalizer.run)().await {
            (inner_clone.options.log)(
                "scope finalizer failed",
                json!({
                    "scope": inner_clone.name,
                    "error": cause,
                }),
            );
        }
        inner_clone.state.lock().unwrap().running.remove(&run_id);
        done_clone.mark_done();
    });

    done
}

fn settle(inner: Arc<ScopeInner>, deadline: Deadline) -> CloseFuture {
    let (chain_done, running_dones): (Option<Arc<DoneSignal>>, Vec<Arc<DoneSignal>>) = {
        let state = inner.state.lock().unwrap();
        let running = state
            .running
            .values()
            .map(|entry| Arc::clone(&entry.done))
            .collect();
        (state.chain_done.clone(), running)
    };

    Box::pin(async move {
        let all_done = async {
            if let Some(chain) = chain_done {
                chain.wait().await;
            }
            for done in running_dones {
                done.wait().await;
            }
        };

        tokio::select! {
            () = all_done => {}
            () = deadline.passed.wait() => {}
        }

        deadline.cancel();
    })
}

/// A lifetime handle whose finalizers run in reverse order under a deadline when closed.
#[derive(Clone)]
pub struct Scope {
    inner: Arc<ScopeInner>,
}

impl Scope {
    /// Creates an open scope.
    pub fn make(name: impl Into<String>, options: ScopeOptions) -> Self {
        Self::create(name.into(), options, None)
    }

    fn create(name: String, options: ScopeOptions, detach: Option<DetachFn>) -> Self {
        Self {
            inner: Arc::new(ScopeInner {
                name,
                options,
                signal: AbortSignal::new(),
                detach: Mutex::new(detach),
                state: Mutex::new(ScopeState {
                    next_id: 1,
                    finalizers: Vec::new(),
                    running: HashMap::new(),
                    closed: false,
                    chain_done: None,
                }),
            }),
        }
    }

    /// Aborts when the scope closes.
    pub fn signal(&self) -> &AbortSignal {
        &self.inner.signal
    }

    /// Runs `f` when the scope closes, or at once when it already has.
    /// Returns an early-cleanup handle that runs `f` immediately and removes it from the scope.
    pub fn add_finalizer<F>(&self, f: F) -> EarlyCleanup
    where
        F: FnOnce() -> FinalizerFuture + Send + 'static,
    {
        self.add_named_finalizer("anonymous", f)
    }

    /// Like [`Scope::add_finalizer`], labeling the finalizer in timeout logs.
    pub fn add_named_finalizer<F>(&self, label: impl Into<String>, f: F) -> EarlyCleanup
    where
        F: FnOnce() -> FinalizerFuture + Send + 'static,
    {
        let label = label.into();
        let label = if label.is_empty() {
            "anonymous".to_owned()
        } else {
            label
        };
        let finalizer = Finalizer {
            label: Some(label),
            run: Box::new(f),
        };

        let mut state = self.inner.state.lock().unwrap();
        if state.closed {
            drop(state);
            let _ = start_finalizer(&self.inner, finalizer);
            return Box::new(|| Box::pin(async { Ok(()) }));
        }

        let id = state.next_id;
        state.next_id += 1;
        state
            .finalizers
            .push(RegisteredFinalizer { id, finalizer });
        drop(state);

        let inner = Arc::clone(&self.inner);
        Box::new(move || {
            let removed = {
                let mut state = inner.state.lock().unwrap();
                state
                    .finalizers
                    .iter()
                    .position(|entry| entry.id == id)
                    .map(|idx| state.finalizers.remove(idx))
            };
            match removed {
                Some(entry) => (entry.finalizer.run)(),
                None => Box::pin(async { Ok(()) }),
            }
        })
    }

    /// Convenience helper for synchronous finalizers (labeled `"anonymous"`).
    pub fn add_sync_finalizer<F>(&self, f: F) -> EarlyCleanup
    where
        F: FnOnce() -> Result<(), String> + Send + 'static,
    {
        self.add_finalizer(move || Box::pin(async move { f() }))
    }

    /// Convenience helper for named synchronous finalizers.
    pub fn add_named_sync_finalizer<F>(&self, label: impl Into<String>, f: F) -> EarlyCleanup
    where
        F: FnOnce() -> Result<(), String> + Send + 'static,
    {
        self.add_named_finalizer(label, move || Box::pin(async move { f() }))
    }

    /// Creates a child scope that closes with this one in reverse order like a finalizer,
    /// or earlier on its own.
    pub fn fork(&self, child: &str) -> Self {
        let child_name = format!("{}/{child}", self.inner.name);
        let mut state = self.inner.state.lock().unwrap();
        if state.closed {
            drop(state);
            let forked = Self::create(child_name, self.inner.options.clone(), None);
            drop(forked.close());
            return forked;
        }

        let id = state.next_id;
        state.next_id += 1;
        let parent_inner = Arc::clone(&self.inner);
        let detach: DetachFn = Box::new(move || {
            let mut parent_state = parent_inner.state.lock().unwrap();
            if let Some(pos) = parent_state
                .finalizers
                .iter()
                .position(|entry| entry.id == id)
            {
                parent_state.finalizers.remove(pos);
            }
        });

        let forked = Self::create(child_name, self.inner.options.clone(), Some(detach));
        let forked_for_close = forked.clone();
        // A fork has no label: it logs its own finalizers.
        state.finalizers.push(RegisteredFinalizer {
            id,
            finalizer: Finalizer {
                label: None,
                run: Box::new(move || {
                    Box::pin(async move {
                        forked_for_close.close().await;
                        Ok(())
                    })
                }),
            },
        });
        forked
    }

    /// Aborts `signal` at once; the finalizers start once the calling code yields. Settles when
    /// they have, or at the deadline: a finalizer still running then is logged and no longer
    /// waited for, and the rest start. Closing again also waits for the finalizers added since.
    pub fn close(&self) -> CloseFuture {
        {
            let state = self.inner.state.lock().unwrap();
            if state.closed {
                drop(state);
                let deadline = Deadline::new(&self.inner);
                return settle(Arc::clone(&self.inner), deadline);
            }
        }

        if let Some(detach) = self.inner.detach.lock().unwrap().take() {
            detach();
        }
        self.inner.signal.abort();

        let first = Deadline::new(&self.inner);
        let first_passed = Arc::clone(&first.passed);
        let chain_done = DoneSignal::new();

        let ordered: Vec<Finalizer> = {
            let mut state = self.inner.state.lock().unwrap();
            if state.closed {
                drop(state);
                return settle(Arc::clone(&self.inner), first);
            }
            let mut drained: Vec<Finalizer> = state
                .finalizers
                .drain(..)
                .map(|entry| entry.finalizer)
                .collect();
            drained.reverse();
            state.closed = true;
            state.chain_done = Some(Arc::clone(&chain_done));
            drained
        };

        let inner_clone = Arc::clone(&self.inner);
        let chain_done_clone = Arc::clone(&chain_done);
        tokio::spawn(async move {
            tokio::task::yield_now().await;
            for finalizer in ordered {
                let run_done = start_finalizer(&inner_clone, finalizer);
                tokio::select! {
                    () = run_done.wait() => {}
                    () = first_passed.wait() => {}
                }
            }
            chain_done_clone.mark_done();
        });

        settle(Arc::clone(&self.inner), first)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::pending;
    use tokio::sync::oneshot;

    const TIMEOUT: u64 = 60;

    #[derive(Clone, Debug, PartialEq)]
    struct LogEntry {
        message: String,
        data: Value,
    }

    struct World {
        events: Arc<Mutex<Vec<String>>>,
        logs: Arc<Mutex<Vec<LogEntry>>>,
        scope: Scope,
    }

    impl World {
        fn new(timeout: u64) -> Self {
            let events = Arc::new(Mutex::new(Vec::new()));
            let logs = Arc::new(Mutex::new(Vec::new()));
            let logs_ref = Arc::clone(&logs);
            let scope = Scope::make(
                "test",
                ScopeOptions {
                    timeout,
                    log: Arc::new(move |message, data| {
                        logs_ref.lock().unwrap().push(LogEntry {
                            message: message.to_owned(),
                            data,
                        });
                    }),
                },
            );
            Self {
                events,
                logs,
                scope,
            }
        }

        fn record(&self, name: &'static str) -> impl FnOnce() -> Result<(), String> + Send + 'static {
            let events = Arc::clone(&self.events);
            move || {
                events.lock().unwrap().push(name.to_owned());
                Ok(())
            }
        }

        fn events(&self) -> Vec<String> {
            self.events.lock().unwrap().clone()
        }

        fn logs(&self) -> Vec<LogEntry> {
            self.logs.lock().unwrap().clone()
        }
    }

    async fn flush() {
        for _ in 0..32 {
            tokio::task::yield_now().await;
        }
    }

    fn track_settled(future: CloseFuture) -> Arc<AtomicBool> {
        let settled = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&settled);
        tokio::spawn(async move {
            future.await;
            flag.store(true, Ordering::SeqCst);
        });
        settled
    }

    #[tokio::test]
    async fn close_aborts_the_signal_at_once_and_runs_finalizers_in_reverse_past_one_that_fails() {
        let world = World::new(TIMEOUT);
        let _ = world.scope.add_sync_finalizer(world.record("first"));
        let events_for_fail = Arc::clone(&world.events);
        let _ = world.scope.add_sync_finalizer(move || {
            events_for_fail.lock().unwrap().push("failing".to_owned());
            Err("boom".to_owned())
        });
        let _ = world.scope.add_sync_finalizer(world.record("last"));

        let closing = world.scope.close();
        assert!(world.scope.signal().is_aborted());
        // Finalizers start only once the closing code yields.
        assert_eq!(world.events(), Vec::<String>::new());

        closing.await;
        assert_eq!(world.events(), vec!["last", "failing", "first"]);
        let messages: Vec<String> = world.logs().into_iter().map(|entry| entry.message).collect();
        assert_eq!(messages, vec!["scope finalizer failed"]);
    }

    #[tokio::test]
    async fn a_finalizer_added_after_close_runs_at_once_and_closing_again_waits_for_it() {
        let world = World::new(TIMEOUT);
        world.scope.close().await;

        let (release_tx, release_rx) = oneshot::channel::<()>();
        let events = Arc::clone(&world.events);
        let _ = world.scope.add_finalizer(move || {
            Box::pin(async move {
                events.lock().unwrap().push("late".to_owned());
                let _ = release_rx.await;
                events.lock().unwrap().push("late done".to_owned());
                Ok(())
            })
        });

        flush().await;
        assert_eq!(world.events(), vec!["late"]);

        let again = track_settled(world.scope.close());
        flush().await;
        assert!(!again.load(Ordering::SeqCst));

        let _ = release_tx.send(());
        flush().await;
        assert!(again.load(Ordering::SeqCst));
        assert_eq!(world.events(), vec!["late", "late done"]);
    }

    #[tokio::test]
    async fn a_fork_closes_with_its_parent_in_reverse_order_like_a_finalizer_or_earlier_on_its_own() {
        let world = World::new(TIMEOUT);
        let _ = world
            .scope
            .add_sync_finalizer(world.record("parent before fork"));
        let fork = world.scope.fork("child");
        let _ = fork.add_sync_finalizer(world.record("child"));
        let alone = world.scope.fork("alone");
        let _ = alone.add_sync_finalizer(world.record("alone"));
        let _ = world
            .scope
            .add_sync_finalizer(world.record("parent after fork"));

        alone.close().await;
        assert_eq!(world.events(), vec!["alone"]);

        world.scope.close().await;
        assert!(fork.signal().is_aborted());
        // The fork that closed on its own left the parent: it does not run again.
        assert_eq!(
            world.events(),
            vec!["alone", "parent after fork", "child", "parent before fork"]
        );
        assert!(world.scope.fork("after close").signal().is_aborted());
    }

    #[tokio::test]
    async fn the_deadline_gives_up_on_a_hung_finalizer_logs_it_and_runs_the_rest() {
        let world = World::new(TIMEOUT);
        let _ = world.scope.add_sync_finalizer(world.record("first"));
        let events = Arc::clone(&world.events);
        let _ = world.scope.add_named_finalizer("hung", move || {
            Box::pin(async move {
                events.lock().unwrap().push("hung".to_owned());
                pending::<()>().await;
                Ok(())
            })
        });
        let _ = world.scope.add_sync_finalizer(world.record("last"));

        let closing = track_settled(world.scope.close());
        flush().await;
        assert_eq!(world.events(), vec!["last", "hung"]);
        assert!(!closing.load(Ordering::SeqCst));

        tokio::time::sleep(Duration::from_millis(TIMEOUT + 30)).await;
        flush().await;
        assert_eq!(world.events(), vec!["last", "hung", "first"]);
        assert!(closing.load(Ordering::SeqCst));
        assert_eq!(
            world.logs(),
            vec![LogEntry {
                message: "scope finalizer timed out".to_owned(),
                data: json!({ "scope": "test", "finalizer": "hung" }),
            }]
        );
    }

    #[tokio::test]
    async fn early_cleanup_runs_the_finalizer_once_and_removes_it_from_the_scope() {
        let world = World::new(TIMEOUT);
        let run_early = world.scope.add_sync_finalizer(world.record("early"));
        let _ = world.scope.add_sync_finalizer(world.record("kept"));

        run_early().await.unwrap();
        assert_eq!(world.events(), vec!["early"]);

        world.scope.close().await;
        assert_eq!(world.events(), vec!["early", "kept"]);
    }
}
