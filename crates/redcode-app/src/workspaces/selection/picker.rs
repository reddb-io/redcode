//! 1:1 port of `packages/app/src/workspaces/selection/picker.tsx`.
//!
//! Headless directory-picker routing and dialog cancellation controller (Rule 6: no JSX/DOM).

use crate::runtime::platform::platform::PlatformKind;
use crate::runtime::server::registry::ServerConnectionAny;
use crate::schema::location::Ref as LocationRef;
use crate::workspaces::selection::policy::{DirectoryPickerKind, directory_picker_kind};
use serde::{Deserialize, Serialize};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Selection returned by either the native desktop dialog or the server directory picker dialog.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DirectoryPickerSelection {
    Single(String),
    Multiple(Vec<String>),
}

pub type DirectoryPickerFuture =
    Pin<Box<dyn Future<Output = Option<DirectoryPickerSelection>> + Send>>;
pub type DirectoryPickerCallback = Arc<dyn Fn(Option<DirectoryPickerSelection>) + Send + Sync>;
pub type DirectoryPickerCancelCallback = Box<dyn FnOnce() + Send>;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeDirectoryPickerOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub multiple: Option<bool>,
}

/// Input to the directory picker launcher (`DirectoryPickerInput` in `picker.tsx`).
#[derive(Clone)]
pub struct DirectoryPickerInput {
    pub server: ServerConnectionAny,
    pub location: Option<LocationRef>,
    pub title: Option<String>,
    pub multiple: Option<bool>,
    pub on_select: DirectoryPickerCallback,
}

/// Active server-dialog picker session passed to [`DirectoryPickerDialogHost::show`].
pub struct ServerDirectoryPickerSession {
    pub server: ServerConnectionAny,
    pub location: Option<LocationRef>,
    pub title: Option<String>,
    pub multiple: Option<bool>,
    on_select: DirectoryPickerCallback,
}

impl ServerDirectoryPickerSession {
    pub fn select(&self, result: Option<DirectoryPickerSelection>) {
        (self.on_select)(result);
    }
}

/// Platform surface required by [`use_directory_picker`].
pub trait DirectoryPickerPlatform: Send + Sync {
    fn platform(&self) -> PlatformKind;

    fn open_directory_picker_dialog(
        &self,
        options: NativeDirectoryPickerOptions,
    ) -> DirectoryPickerFuture;
}

/// Dialog host surface required by [`use_directory_picker`] for non-native (server) picking.
pub trait DirectoryPickerDialogHost: Send + Sync {
    fn show(
        &self,
        session: ServerDirectoryPickerSession,
        on_cancel: DirectoryPickerCancelCallback,
    );
}

/// Headless directory picker controller returned by [`use_directory_picker`].
#[derive(Clone)]
pub struct DirectoryPicker<P: DirectoryPickerPlatform, D: DirectoryPickerDialogHost> {
    platform: Arc<P>,
    dialog: Arc<D>,
}

impl<P: DirectoryPickerPlatform, D: DirectoryPickerDialogHost> DirectoryPicker<P, D> {
    pub fn new(platform: Arc<P>, dialog: Arc<D>) -> Self {
        Self { platform, dialog }
    }

    /// Opens either the native desktop directory picker or the server directory picker dialog,
    /// returning which picker kind was chosen.
    pub async fn open(&self, input: DirectoryPickerInput) -> DirectoryPickerKind {
        let kind = directory_picker_kind(self.platform.platform(), &input.server);
        if kind == DirectoryPickerKind::Native && self.platform.platform() == PlatformKind::Desktop
        {
            let selection = self
                .platform
                .open_directory_picker_dialog(NativeDirectoryPickerOptions {
                    title: input.title,
                    multiple: input.multiple,
                })
                .await;
            (input.on_select)(selection);
            return DirectoryPickerKind::Native;
        }

        let selected = Arc::new(AtomicBool::new(false));
        let selected_for_pick = Arc::clone(&selected);
        let original_on_select = Arc::clone(&input.on_select);
        let wrapped_on_select: DirectoryPickerCallback = Arc::new(move |result| {
            selected_for_pick.store(result.is_some(), Ordering::SeqCst);
            original_on_select(result);
        });

        let selected_for_cancel = Arc::clone(&selected);
        let cancel_on_select = Arc::clone(&input.on_select);
        let cancel: DirectoryPickerCancelCallback = Box::new(move || {
            if !selected_for_cancel.load(Ordering::SeqCst) {
                cancel_on_select(None);
            }
        });

        let session = ServerDirectoryPickerSession {
            server: input.server,
            location: input.location,
            title: input.title,
            multiple: input.multiple,
            on_select: wrapped_on_select,
        };
        self.dialog.show(session, cancel);
        DirectoryPickerKind::Server
    }
}

/// Builds a [`DirectoryPicker`] matching `useDirectoryPicker` in `picker.tsx`.
pub fn use_directory_picker<P: DirectoryPickerPlatform, D: DirectoryPickerDialogHost>(
    platform: Arc<P>,
    dialog: Arc<D>,
) -> DirectoryPicker<P, D> {
    DirectoryPicker::new(platform, dialog)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::persistence::ServerHttpBase;
    use crate::runtime::server::registry::{ServerExtension, ServerSidecar};
    use std::sync::Mutex;

    fn local_server() -> ServerConnectionAny {
        ServerConnectionAny::Sidecar(ServerSidecar {
            variant: "base".to_owned(),
            http: ServerHttpBase {
                url: "http://localhost:4096".to_owned(),
                password: None,
            },
            display_name: None,
            label: None,
        })
    }

    fn remote_server() -> ServerConnectionAny {
        ServerConnectionAny::Extension(ServerExtension {
            key: "ssh:example".to_owned(),
            extension: "ssh".to_owned(),
            state: "ready".to_owned(),
            connecting: false,
            authentication_required: false,
            managed: true,
            http: ServerHttpBase {
                url: "http://localhost:4096".to_owned(),
                password: None,
            },
            display_name: None,
            label: None,
        })
    }

    #[test]
    fn uses_the_native_picker_only_for_local_desktop_projects() {
        let local = local_server();
        let remote = remote_server();
        let wsl = ServerConnectionAny::Extension(ServerExtension {
            key: "wsl:Ubuntu".to_owned(),
            extension: "wsl".to_owned(),
            state: "ready".to_owned(),
            connecting: false,
            authentication_required: false,
            managed: false,
            http: ServerHttpBase {
                url: "http://localhost:4096".to_owned(),
                password: None,
            },
            display_name: None,
            label: None,
        });

        assert_eq!(
            directory_picker_kind(PlatformKind::Desktop, &local),
            DirectoryPickerKind::Native
        );
        assert_eq!(
            directory_picker_kind(PlatformKind::Desktop, &remote),
            DirectoryPickerKind::Server
        );
        assert_eq!(
            directory_picker_kind(PlatformKind::Desktop, &wsl),
            DirectoryPickerKind::Server
        );
        assert_eq!(
            directory_picker_kind(PlatformKind::Web, &local),
            DirectoryPickerKind::Server
        );
    }

    struct MockPlatform {
        kind: PlatformKind,
        native_result: Option<DirectoryPickerSelection>,
        calls: Mutex<Vec<NativeDirectoryPickerOptions>>,
    }

    impl DirectoryPickerPlatform for MockPlatform {
        fn platform(&self) -> PlatformKind {
            self.kind
        }

        fn open_directory_picker_dialog(
            &self,
            options: NativeDirectoryPickerOptions,
        ) -> DirectoryPickerFuture {
            self.calls.lock().unwrap().push(options);
            let result = self.native_result.clone();
            Box::pin(async move { result })
        }
    }

    #[derive(Default)]
    struct MockDialogHost {
        shown: Mutex<Vec<(ServerDirectoryPickerSession, DirectoryPickerCancelCallback)>>,
    }

    impl DirectoryPickerDialogHost for MockDialogHost {
        fn show(
            &self,
            session: ServerDirectoryPickerSession,
            on_cancel: DirectoryPickerCancelCallback,
        ) {
            self.shown.lock().unwrap().push((session, on_cancel));
        }
    }

    #[tokio::test]
    async fn desktop_local_uses_native_dialog_and_forwards_selection() {
        let platform = Arc::new(MockPlatform {
            kind: PlatformKind::Desktop,
            native_result: Some(DirectoryPickerSelection::Single("/projects/app".to_owned())),
            calls: Mutex::new(Vec::new()),
        });
        let dialog = Arc::new(MockDialogHost::default());
        let picker = use_directory_picker(Arc::clone(&platform), Arc::clone(&dialog));

        let results = Arc::new(Mutex::new(Vec::<Option<DirectoryPickerSelection>>::new()));
        let results_cb = Arc::clone(&results);

        let kind = picker
            .open(DirectoryPickerInput {
                server: local_server(),
                location: None,
                title: Some("Open project".to_owned()),
                multiple: Some(false),
                on_select: Arc::new(move |res| results_cb.lock().unwrap().push(res)),
            })
            .await;

        assert_eq!(kind, DirectoryPickerKind::Native);
        assert!(dialog.shown.lock().unwrap().is_empty());
        assert_eq!(platform.calls.lock().unwrap().len(), 1);
        assert_eq!(
            *results.lock().unwrap(),
            vec![Some(DirectoryPickerSelection::Single(
                "/projects/app".to_owned()
            ))]
        );
    }

    #[tokio::test]
    async fn server_dialog_emits_null_on_cancel_unless_a_value_was_selected() {
        let platform = Arc::new(MockPlatform {
            kind: PlatformKind::Desktop,
            native_result: None,
            calls: Mutex::new(Vec::new()),
        });
        let dialog = Arc::new(MockDialogHost::default());
        let picker = use_directory_picker(Arc::clone(&platform), Arc::clone(&dialog));

        // Case 1: user selects a directory, then dialog closes -> cancel does not emit None.
        let results = Arc::new(Mutex::new(Vec::<Option<DirectoryPickerSelection>>::new()));
        let results_cb = Arc::clone(&results);
        let kind = picker
            .open(DirectoryPickerInput {
                server: remote_server(),
                location: None,
                title: Some("Remote".to_owned()),
                multiple: None,
                on_select: Arc::new(move |res| results_cb.lock().unwrap().push(res)),
            })
            .await;
        assert_eq!(kind, DirectoryPickerKind::Server);
        let (session, cancel) = dialog.shown.lock().unwrap().pop().unwrap();
        session.select(Some(DirectoryPickerSelection::Single("/remote/dir".to_owned())));
        cancel();
        assert_eq!(
            *results.lock().unwrap(),
            vec![Some(DirectoryPickerSelection::Single(
                "/remote/dir".to_owned()
            ))]
        );

        // Case 2: user dismisses without selecting -> cancel emits None.
        let dismissed = Arc::new(Mutex::new(Vec::<Option<DirectoryPickerSelection>>::new()));
        let dismissed_cb = Arc::clone(&dismissed);
        picker
            .open(DirectoryPickerInput {
                server: remote_server(),
                location: None,
                title: None,
                multiple: None,
                on_select: Arc::new(move |res| dismissed_cb.lock().unwrap().push(res)),
            })
            .await;
        let (_session, cancel) = dialog.shown.lock().unwrap().pop().unwrap();
        cancel();
        assert_eq!(*dismissed.lock().unwrap(), vec![None]);
    }
}
