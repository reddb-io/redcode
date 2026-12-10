//! 1:1 port of `packages/session-ui/src/pierre/file-runtime.ts`.

use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReadyWatcher {
    pub active: bool,
    pub token: u64,
}

pub fn create_ready_watcher() -> ReadyWatcher {
    ReadyWatcher {
        active: false,
        token: 0,
    }
}

pub fn clear_ready_watcher(state: &mut ReadyWatcher) {
    state.active = false;
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ViewerHost {
    pub color_scheme: Option<String>,
    pub shadow_root_id: Option<String>,
}

pub fn get_viewer_host(host: Option<&ViewerHost>) -> Option<&ViewerHost> {
    host
}

pub fn get_viewer_root(host: Option<&ViewerHost>) -> Option<&str> {
    host.and_then(|h| h.shadow_root_id.as_deref())
}

pub fn apply_viewer_scheme(host: Option<&mut ViewerHost>, document_scheme: Option<&str>) {
    let Some(host) = host else {
        return;
    };
    match document_scheme {
        Some("dark") => host.color_scheme = Some("dark".into()),
        Some("light") => host.color_scheme = Some("light".into()),
        _ => host.color_scheme = None,
    }
}

pub struct SchemeObserverHandle {
    active: Arc<Mutex<bool>>,
}

impl SchemeObserverHandle {
    pub fn disconnect(&self) {
        *self.active.lock().unwrap() = false;
    }

    pub fn is_active(&self) -> bool {
        *self.active.lock().unwrap()
    }
}

pub fn observe_viewer_scheme(
    host: Option<&mut ViewerHost>,
    document_scheme: Option<&str>,
) -> SchemeObserverHandle {
    apply_viewer_scheme(host, document_scheme);
    SchemeObserverHandle {
        active: Arc::new(Mutex::new(true)),
    }
}

pub struct NotifyShadowReadyOpts<'a, GR, IR, OR>
where
    GR: Fn() -> Option<&'a str>,
    IR: Fn(&str) -> bool,
    OR: FnOnce(),
{
    pub state: &'a mut ReadyWatcher,
    pub get_root: GR,
    pub is_ready: IR,
    pub on_ready: OR,
    pub settle_frames: usize,
}

pub fn notify_shadow_ready<'a, GR, IR, OR>(opts: NotifyShadowReadyOpts<'a, GR, IR, OR>)
where
    GR: Fn() -> Option<&'a str>,
    IR: Fn(&str) -> bool,
    OR: FnOnce(),
{
    clear_ready_watcher(opts.state);
    opts.state.token += 1;
    let _settle = opts.settle_frames;

    if let Some(root) = (opts.get_root)() {
        if (opts.is_ready)(root) {
            (opts.on_ready)();
        } else {
            opts.state.active = true;
        }
    } else {
        opts.state.active = true;
    }
}
