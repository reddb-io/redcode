//! 1:1 headless port of `packages/gui-extensions/src/updater/actions.tsx`.
//!
//! Coordinates update checks, "up to date" / failure toasts, and the upgrade confirmation
//! dialog controller without DOM/JSX rendering (Rule 6).

use super::release::{ReleaseStatus, newer_release};
use crate::gui_extensions::sdk::core::{AbortSignal, Build, ParamValue, Params};
use serde_json::Value;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

pub type ReleasesFuture = Pin<Box<dyn Future<Output = Result<Option<String>, String>> + Send>>;
pub type UpgradeFuture = Pin<Box<dyn Future<Output = Result<(), String>> + Send>>;
pub type UpgradeDialogFactory =
    Box<dyn FnOnce(Arc<dyn DialogHandle>) -> UpgradeDialogController + Send>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UpdaterToastVariant {
    Success,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdaterToast {
    pub variant: Option<UpdaterToastVariant>,
    pub icon: Option<String>,
    pub title: String,
    pub description: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DialogOpenOptions {
    pub replace: bool,
}

pub trait DialogHandle: Send + Sync {
    fn close(&self);
}

/// IPC client surface matching `IpcClient<typeof Updater.spec>`.
pub trait UpdaterClient: Send + Sync {
    fn releases(&self, signal: AbortSignal) -> ReleasesFuture;
    fn upgrade(&self) -> UpgradeFuture;
}

/// Extension context surface matching `SetupContext<typeof definition>`.
pub trait UpdaterContext: Send + Sync {
    fn signal(&self) -> AbortSignal;
    fn build(&self) -> &Build;
    fn t(&self, key: &str, params: Option<&Params>) -> String;
    fn show_toast(&self, toast: UpdaterToast);
    fn open_dialog(&self, render: UpgradeDialogFactory, options: DialogOpenOptions);
}

/// Headless presentation model for `DialogUpgrade`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpgradeDialogModel {
    pub fit: bool,
    pub title: String,
    pub description: String,
    pub cancel_label: String,
    pub upgrade_label: String,
    pub version: Option<String>,
}

/// Headless controller for `DialogUpgrade`: handles cancel and upgrade-and-quit actions.
pub struct UpgradeDialogController {
    model: UpgradeDialogModel,
    ctx: Arc<dyn UpdaterContext>,
    client: Arc<dyn UpdaterClient>,
    dialog: Arc<dyn DialogHandle>,
}

impl UpgradeDialogController {
    pub fn model(&self) -> &UpgradeDialogModel {
        &self.model
    }

    pub fn cancel(&self) {
        self.dialog.close();
    }

    /// Closes the dialog immediately and triggers `client.upgrade()`, reporting any error as a toast.
    pub async fn upgrade(&self) {
        self.dialog.close();
        if let Err(cause) = self.client.upgrade().await {
            request_failed(self.ctx.as_ref(), &cause);
        }
    }
}

fn version_params(version: &str) -> Params {
    let mut params = Params::new();
    params.insert("version".to_owned(), ParamValue::String(version.to_owned()));
    params
}

fn request_failed(ctx: &dyn UpdaterContext, cause: &str) {
    if ctx.signal().is_aborted() {
        return;
    }

    ctx.show_toast(UpdaterToast {
        variant: None,
        icon: None,
        title: ctx.t("common.requestFailed", None),
        description: (!cause.is_empty()).then(|| cause.to_owned()),
    });
}

fn build_upgrade_dialog(
    ctx: Arc<dyn UpdaterContext>,
    client: Arc<dyn UpdaterClient>,
    dialog: Arc<dyn DialogHandle>,
    version: Option<String>,
) -> UpgradeDialogController {
    let description = match version.as_deref().filter(|v| !v.is_empty()) {
        Some(ver) => {
            let params = version_params(ver);
            ctx.t("upgrade.description.version", Some(&params))
        }
        None => ctx.t("upgrade.description", None),
    };

    let model = UpgradeDialogModel {
        fit: true,
        title: ctx.t("upgrade.title", None),
        description,
        cancel_label: ctx.t("common.cancel", None),
        upgrade_label: ctx.t("action.upgrade", None),
        version,
    };

    UpgradeDialogController {
        model,
        ctx,
        client,
        dialog,
    }
}

/// Reads the newest Redcode release from the list What's New reads, and offers `redcode upgrade` unless this version is
/// already the newest. A failed read still offers it, without a version.
pub async fn check(ctx: Arc<dyn UpdaterContext>, client: Arc<dyn UpdaterClient>) {
    let current_version = ctx.build().version.as_str();
    let release = match client.releases(ctx.signal()).await {
        Ok(Some(json)) => match serde_json::from_str::<Value>(&json) {
            Ok(parsed) => newer_release(&parsed, (!current_version.is_empty()).then_some(current_version)),
            Err(_) => ReleaseStatus::Unknown,
        },
        Ok(None) => newer_release(&Value::Null, (!current_version.is_empty()).then_some(current_version)),
        Err(_) => ReleaseStatus::Unknown,
    };

    if ctx.signal().is_aborted() {
        return;
    }

    if release == ReleaseStatus::Current {
        let params = version_params(current_version);
        ctx.show_toast(UpdaterToast {
            variant: Some(UpdaterToastVariant::Success),
            icon: Some("circle-check".to_owned()),
            title: ctx.t("toast.latest.title", None),
            description: Some(ctx.t("toast.latest.description", Some(&params))),
        });
        return;
    }

    let version = match release {
        ReleaseStatus::Newer { version } => Some(version),
        ReleaseStatus::Current | ReleaseStatus::Unknown => None,
    };

    let ctx_for_dialog = Arc::clone(&ctx);
    let client_for_dialog = Arc::clone(&client);
    ctx.open_dialog(
        Box::new(move |dialog| {
            build_upgrade_dialog(ctx_for_dialog, client_for_dialog, dialog, version)
        }),
        DialogOpenOptions { replace: true },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::sdk::core::{BuildChannel, BuildPlatform};
    use crate::gui_extensions::updater::i18n::en::lookup;
    use serde_json::json;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct MockDialogHandle {
        closed: AtomicUsize,
    }

    impl MockDialogHandle {
        fn new() -> Self {
            Self {
                closed: AtomicUsize::new(0),
            }
        }

        fn close_count(&self) -> usize {
            self.closed.load(Ordering::SeqCst)
        }
    }

    impl DialogHandle for MockDialogHandle {
        fn close(&self) {
            self.closed.fetch_add(1, Ordering::SeqCst);
        }
    }

    struct OpenedDialog {
        controller: UpgradeDialogController,
        options: DialogOpenOptions,
        handle: Arc<MockDialogHandle>,
    }

    struct MockUpdaterContext {
        signal: AbortSignal,
        build: Build,
        toasts: Mutex<Vec<UpdaterToast>>,
        opened: Mutex<Vec<OpenedDialog>>,
    }

    impl MockUpdaterContext {
        fn new(version: &str) -> Self {
            Self {
                signal: AbortSignal::new(),
                build: Build {
                    version: version.to_owned(),
                    channel: BuildChannel::Prod,
                    platform: BuildPlatform::Desktop,
                    packaged: true,
                },
                toasts: Mutex::new(Vec::new()),
                opened: Mutex::new(Vec::new()),
            }
        }
    }

    impl UpdaterContext for MockUpdaterContext {
        fn signal(&self) -> AbortSignal {
            self.signal.clone()
        }

        fn build(&self) -> &Build {
            &self.build
        }

        fn t(&self, key: &str, params: Option<&Params>) -> String {
            let mut template = lookup(key)
                .unwrap_or(match key {
                    "common.cancel" => "Cancel",
                    "common.requestFailed" => "Request failed",
                    other => other,
                })
                .to_owned();
            if let Some(params) = params {
                for (name, value) in params {
                    let rendered = match value {
                        ParamValue::String(s) => s.clone(),
                        ParamValue::Number(n) => n.to_string(),
                        ParamValue::Bool(b) => b.to_string(),
                    };
                    template = template.replace(&format!("{{{{{name}}}}}"), &rendered);
                }
            }
            template
        }

        fn show_toast(&self, toast: UpdaterToast) {
            self.toasts.lock().unwrap().push(toast);
        }

        fn open_dialog(&self, render: UpgradeDialogFactory, options: DialogOpenOptions) {
            let handle = Arc::new(MockDialogHandle::new());
            let controller = render(handle.clone());
            self.opened.lock().unwrap().push(OpenedDialog {
                controller,
                options,
                handle,
            });
        }
    }

    struct MockUpdaterClient {
        releases_result: Result<Option<String>, String>,
        upgrade_result: Result<(), String>,
        upgrade_calls: AtomicUsize,
        abort_on_releases: Option<AbortSignal>,
    }

    impl MockUpdaterClient {
        fn new(
            releases_result: Result<Option<String>, String>,
            upgrade_result: Result<(), String>,
        ) -> Self {
            Self {
                releases_result,
                upgrade_result,
                upgrade_calls: AtomicUsize::new(0),
                abort_on_releases: None,
            }
        }
    }

    impl UpdaterClient for MockUpdaterClient {
        fn releases(&self, _signal: AbortSignal) -> ReleasesFuture {
            if let Some(sig) = &self.abort_on_releases {
                sig.abort();
            }
            let result = self.releases_result.clone();
            Box::pin(async move { result })
        }

        fn upgrade(&self) -> UpgradeFuture {
            self.upgrade_calls.fetch_add(1, Ordering::SeqCst);
            let result = self.upgrade_result.clone();
            Box::pin(async move { result })
        }
    }

    #[tokio::test]
    async fn shows_success_toast_when_running_latest_release() {
        let releases = json!([
            { "tag_name": "v1.2.0", "prerelease": false }
        ])
        .to_string();
        let ctx = Arc::new(MockUpdaterContext::new("1.2.0"));
        let client = Arc::new(MockUpdaterClient::new(Ok(Some(releases)), Ok(())));

        check(ctx.clone(), client).await;

        assert!(ctx.opened.lock().unwrap().is_empty());
        let toasts = ctx.toasts.lock().unwrap().clone();
        assert_eq!(
            toasts,
            vec![UpdaterToast {
                variant: Some(UpdaterToastVariant::Success),
                icon: Some("circle-check".to_owned()),
                title: "You're up to date".to_owned(),
                description: Some("You're running the latest version of Redcode.".to_owned()),
            }]
        );
    }

    #[tokio::test]
    async fn opens_versioned_upgrade_dialog_and_handles_confirm_and_error() {
        let releases = json!([
            { "tag_name": "v1.3.0", "prerelease": false },
            { "tag_name": "v1.2.0", "prerelease": false }
        ])
        .to_string();
        let ctx = Arc::new(MockUpdaterContext::new("1.2.0"));
        let client = Arc::new(MockUpdaterClient::new(
            Ok(Some(releases)),
            Err("permission denied".to_owned()),
        ));

        check(ctx.clone(), client.clone()).await;

        assert!(ctx.toasts.lock().unwrap().is_empty());
        let OpenedDialog {
            controller,
            options,
            handle,
        } = ctx.opened.lock().unwrap().remove(0);
        assert_eq!(options, DialogOpenOptions { replace: true });
        assert!(controller.model().fit);
        assert_eq!(controller.model().title, "Update Redcode");
        assert_eq!(controller.model().version.as_deref(), Some("1.3.0"));
        assert!(
            controller
                .model()
                .description
                .starts_with("Redcode 1.3.0 is available.")
        );
        assert_eq!(controller.model().cancel_label, "Cancel");
        assert_eq!(controller.model().upgrade_label, "Update and quit");

        controller.upgrade().await;
        assert_eq!(handle.close_count(), 1);
        assert_eq!(client.upgrade_calls.load(Ordering::SeqCst), 1);

        let toasts = ctx.toasts.lock().unwrap().clone();
        assert_eq!(
            toasts,
            vec![UpdaterToast {
                variant: None,
                icon: None,
                title: "Request failed".to_owned(),
                description: Some("permission denied".to_owned()),
            }]
        );
    }

    #[tokio::test]
    async fn offers_unversioned_upgrade_dialog_when_release_check_fails_or_returns_null() {
        for releases_result in [
            Ok(None),
            Ok(Some("{not valid json".to_owned())),
            Err("offline".to_owned()),
        ] {
            let ctx = Arc::new(MockUpdaterContext::new("1.2.0"));
            let client = Arc::new(MockUpdaterClient::new(releases_result, Ok(())));

            check(ctx.clone(), client).await;

            assert!(ctx.toasts.lock().unwrap().is_empty());
            let OpenedDialog {
                controller,
                options,
                handle,
            } = ctx.opened.lock().unwrap().remove(0);
            assert_eq!(options, DialogOpenOptions { replace: true });
            assert_eq!(controller.model().version, None);
            assert!(
                controller
                    .model()
                    .description
                    .starts_with("The CLI, the design app and the desktop app update together.")
            );

            controller.cancel();
            assert_eq!(handle.close_count(), 1);
        }
    }

    #[tokio::test]
    async fn suppresses_ui_and_error_toasts_when_aborted() {
        let ctx = Arc::new(MockUpdaterContext::new("1.2.0"));
        let mut client = MockUpdaterClient::new(Ok(None), Err("boom".to_owned()));
        client.abort_on_releases = Some(ctx.signal.clone());
        let client = Arc::new(client);

        check(ctx.clone(), client).await;

        assert!(ctx.toasts.lock().unwrap().is_empty());
        assert!(ctx.opened.lock().unwrap().is_empty());

        // Aborted signal also suppresses requestFailed toast during upgrade
        let ctx2 = Arc::new(MockUpdaterContext::new("1.2.0"));
        let client2 = Arc::new(MockUpdaterClient::new(
            Ok(None),
            Err("should not toast".to_owned()),
        ));
        check(ctx2.clone(), client2).await;
        let OpenedDialog { controller, .. } = ctx2.opened.lock().unwrap().remove(0);
        ctx2.signal.abort();
        controller.upgrade().await;
        assert!(ctx2.toasts.lock().unwrap().is_empty());
    }
}
