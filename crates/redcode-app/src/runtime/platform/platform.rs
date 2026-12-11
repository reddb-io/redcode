//! 1:1 port of `packages/app/src/runtime/platform/platform.tsx`.

use crate::gui_extensions::sdk::bridge::Bridge;
use crate::runtime::persistence::drafts::DraftStore;
use crate::runtime::persistence::storage::SyncStorage;
use crate::runtime::platform::pwa::PwaInstallation;
use crate::runtime::server::client::TransportFetchFn;
use crate::shell::commands::desktop_menu::DesktopMenuAction;
use crate::ui::context::helper::{SimpleContext, create_simple_context};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

pub const PLATFORM_CONTEXT_NAME: &str = "Platform";

pub type PlatformFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type PlatformCallback = Arc<dyn Fn() + Send + Sync>;
pub type PlatformUnsubscribe = Box<dyn FnOnce() + Send>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlatformKind {
    Desktop,
    Web,
}

pub type PlatformName = PlatformKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DesktopOS {
    Macos,
    Windows,
    Linux,
}

/// Directory picker return shape (`string | string[] | null`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PickerPaths {
    Single(String),
    Multiple(Vec<String>),
    #[default]
    None,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenDirectoryPickerOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub multiple: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenAttachmentPickerOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub multiple: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accept: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extensions: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_path: Option<String>,
}

/// Legacy minimal options struct preserved for existing callers (`session::commands::export`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveFileOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_path: Option<String>,
}

/// Full save-file picker options matching `SaveFilePickerOptions` in `platform.tsx`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveFilePickerOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_path: Option<String>,
}

impl From<SaveFileOptions> for SaveFilePickerOptions {
    fn from(value: SaveFileOptions) -> Self {
        Self {
            title: None,
            default_path: value.default_path,
        }
    }
}

impl From<SaveFilePickerOptions> for SaveFileOptions {
    fn from(value: SaveFilePickerOptions) -> Self {
        Self {
            default_path: value.default_path,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FatalRendererErrorLog {
    pub error: String,
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    pub platform: PlatformName,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub os: Option<DesktopOS>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskbarState {
    pub busy: bool,
    pub attention: u32,
    pub flash: bool,
    pub description: String,
}

/// Headless representation of a selected or clipboard `File` passed across the platform boundary.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlatformFile {
    pub name: String,
    pub mime_type: String,
    pub bytes: Vec<u8>,
    pub path: Option<String>,
}

impl PlatformFile {
    pub fn from_text(
        name: impl Into<String>,
        mime_type: impl Into<String>,
        content: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            mime_type: mime_type.into(),
            bytes: content.into().into_bytes(),
            path: None,
        }
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.bytes).into_owned()
    }
}

/// Async key-value storage trait mirroring `@solid-primitives/storage`'s `AsyncStorage`.
pub trait AsyncStorage: Send + Sync {
    fn get_item(&self, key: &str) -> PlatformFuture<Option<String>>;
    fn set_item(&self, key: &str, value: &str) -> PlatformFuture<()>;
    fn remove_item(&self, key: &str) -> PlatformFuture<()>;
}

/// Either synchronous or asynchronous storage returned by `Platform.storage(name?)`.
#[derive(Clone)]
pub enum PlatformStorage {
    Sync(Arc<dyn SyncStorage>),
    Async(Arc<dyn AsyncStorage>),
}

/// Minimal save-file trait preserved for existing callers (`session::commands::export`).
pub trait Platform {
    fn save_file(
        &self,
        options: SaveFileOptions,
        content: String,
    ) -> Option<impl Future<Output = bool>>;
}

pub type RequestMicrophoneFn = Arc<dyn Fn() -> PlatformFuture<bool> + Send + Sync>;
pub type OpenExternalFn = Arc<dyn Fn(&str) + Send + Sync>;
pub type OpenBrowserFn = Arc<dyn Fn(&str) -> PlatformFuture<bool> + Send + Sync>;
pub type OpenPathFn = Arc<dyn Fn(&str, Option<&str>) -> PlatformFuture<()> + Send + Sync>;
pub type OpenLocalFileFn = Arc<dyn Fn(&str) + Send + Sync>;
pub type RevealPathFn = Arc<dyn Fn(&str) -> PlatformFuture<bool> + Send + Sync>;
pub type RestartFn = Arc<dyn Fn() -> PlatformFuture<()> + Send + Sync>;
pub type QuitOptionsFn = Arc<dyn Fn() -> PlatformFuture<()> + Send + Sync>;
pub type NotifyFn = Arc<
    dyn Fn(String, Option<String>, Option<PlatformCallback>) -> PlatformFuture<()> + Send + Sync,
>;
pub type AttachmentFileHandler =
    Arc<dyn Fn(PlatformFile) -> PlatformFuture<std::result::Result<(), Value>> + Send + Sync>;
pub type OpenAttachmentPickerFn = Arc<
    dyn Fn(
            OpenAttachmentPickerOptions,
            AttachmentFileHandler,
        ) -> PlatformFuture<std::result::Result<(), Value>>
        + Send
        + Sync,
>;
pub type GetPathForFileFn = Arc<dyn Fn(&PlatformFile) -> String + Send + Sync>;
pub type SubscribeCallbackFn =
    Arc<dyn Fn(PlatformCallback) -> PlatformUnsubscribe + Send + Sync>;
pub type SetTaskbarStateFn = Arc<dyn Fn(TaskbarState) + Send + Sync>;
pub type SaveFileFn =
    Arc<dyn Fn(SaveFilePickerOptions, String) -> PlatformFuture<bool> + Send + Sync>;
pub type PlatformStorageFactory = Arc<dyn Fn(Option<&str>) -> PlatformStorage + Send + Sync>;
pub type NumberAccessorFn = Arc<dyn Fn() -> f64 + Send + Sync>;
pub type BoolAccessorFn = Arc<dyn Fn() -> bool + Send + Sync>;
pub type GetPinchZoomFn = Arc<dyn Fn() -> PlatformFuture<bool> + Send + Sync>;
pub type SetPinchZoomFn = Arc<dyn Fn(bool) -> PlatformFuture<()> + Send + Sync>;
pub type RunDesktopMenuActionFn =
    Arc<dyn Fn(DesktopMenuAction) -> PlatformFuture<()> + Send + Sync>;
pub type CheckAppExistsFn = Arc<dyn Fn(&str) -> PlatformFuture<bool> + Send + Sync>;
pub type ReadClipboardImageFn =
    Arc<dyn Fn() -> PlatformFuture<Option<PlatformFile>> + Send + Sync>;
pub type WriteClipboardTextFn = Arc<dyn Fn(&str) -> PlatformFuture<()> + Send + Sync>;
pub type ExportDebugLogsFn = Arc<dyn Fn() -> PlatformFuture<String> + Send + Sync>;
pub type SetForceFocusFn = Arc<dyn Fn(bool) -> PlatformFuture<()> + Send + Sync>;
pub type RecordFatalErrorFn =
    Arc<dyn Fn(FatalRendererErrorLog) -> PlatformFuture<()> + Send + Sync>;
pub type OpenDirectoryPickerFn =
    Arc<dyn Fn(Option<OpenDirectoryPickerOptions>) -> PlatformFuture<PickerPaths> + Send + Sync>;

/// Desktop-only fields of `Platform` in `platform.tsx`.
#[derive(Clone)]
pub struct DesktopPlatform {
    pub os: Option<DesktopOS>,
    /// Stable platform window identity for window-scoped persistence.
    pub window_id: String,
    pub open_directory_picker_dialog: OpenDirectoryPickerFn,
}

/// Discriminated `web | desktop` variant of [`PlatformContext`].
#[derive(Clone)]
pub enum PlatformVariant {
    Web,
    Desktop(DesktopPlatform),
}

/// Full 1:1 port of `export type Platform` in `packages/app/src/runtime/platform/platform.tsx`.
#[derive(Clone)]
pub struct PlatformContext {
    pub variant: PlatformVariant,
    pub request_microphone: Option<RequestMicrophoneFn>,
    /// Browser installation, captured for the lifetime of the web client.
    pub installation: Option<Arc<Mutex<PwaInstallation>>>,
    /// App version.
    pub version: Option<String>,
    /// Open a web or mail URL in the default system application.
    pub open_external: OpenExternalFn,
    /// Open an authentication page, reporting whether the browser could be launched.
    pub open_browser: Option<OpenBrowserFn>,
    /// Open a local path in a local app (desktop only).
    pub open_path: Option<OpenPathFn>,
    /// Open a local file URL in its default app (desktop only).
    pub open_local_file: Option<OpenLocalFileFn>,
    /// Reveal a local path in the system file manager; false when the path does not exist (desktop only).
    pub reveal_path: Option<RevealPathFn>,
    /// Restart the app.
    pub restart: RestartFn,
    pub quit_options: Option<QuitOptionsFn>,
    /// Send a system notification.
    pub notify: NotifyFn,
    /// Open a native attachment picker and read selected files sequentially (desktop only).
    pub open_attachment_picker_dialog: Option<OpenAttachmentPickerFn>,
    /// Resolve the native source path for a desktop File.
    pub get_path_for_file: Option<GetPathForFileFn>,
    /// Observe native drag cancellation that does not reach the renderer event loop.
    pub on_drag_cancel: Option<SubscribeCallbackFn>,
    pub on_system_resume: Option<SubscribeCallbackFn>,
    pub set_taskbar_state: Option<SetTaskbarStateFn>,
    /// Open a native save file dialog and write content to the selected path (desktop only).
    pub save_file: Option<SaveFileFn>,
    /// Storage mechanism, defaults to localStorage.
    pub storage: Option<PlatformStorageFactory>,
    /// Prompt drafts, history, and their blobs.
    pub draft_store: Option<DraftStore>,
    /// Fetch override.
    pub fetch: Option<TransportFetchFn>,
    /// Webview zoom level (desktop only).
    pub webview_zoom: Option<NumberAccessorFn>,
    /// Whether the native desktop window is fullscreen.
    pub window_fullscreen: Option<BoolAccessorFn>,
    /// Get whether native pinch/Ctrl-scroll zoom gestures are enabled (desktop only).
    pub get_pinch_zoom_enabled: Option<GetPinchZoomFn>,
    /// Allow native pinch/Ctrl-scroll zoom gestures (desktop only).
    pub set_pinch_zoom_enabled: Option<SetPinchZoomFn>,
    /// Run a desktop-only menu action from the app chrome.
    pub run_desktop_menu_action: Option<RunDesktopMenuActionFn>,
    /// Check if an editor app exists (desktop only).
    pub check_app_exists: Option<CheckAppExistsFn>,
    /// Read image from clipboard (desktop only).
    pub read_clipboard_image: Option<ReadClipboardImageFn>,
    /// Write text to the native clipboard (desktop only).
    pub write_clipboard_text: Option<WriteClipboardTextFn>,
    /// Export collected diagnostic logs (desktop only).
    pub export_debug_logs: Option<ExportDebugLogsFn>,
    /// Force focus styles on interactive elements through desktop devtools (desktop only).
    pub set_force_focus: Option<SetForceFocusFn>,
    /// Record a fatal renderer error in platform logs (desktop only).
    pub record_fatal_renderer_error: Option<RecordFatalErrorFn>,
    /// GUI extension bridge to the main-process extension host (desktop only).
    pub extensions: Option<Arc<dyn Bridge>>,
}

impl PlatformContext {
    fn base(variant: PlatformVariant) -> Self {
        Self {
            variant,
            request_microphone: None,
            installation: None,
            version: None,
            open_external: Arc::new(|_| {}),
            open_browser: None,
            open_path: None,
            open_local_file: None,
            reveal_path: None,
            restart: Arc::new(|| Box::pin(async {})),
            quit_options: None,
            notify: Arc::new(|_, _, _| Box::pin(async {})),
            open_attachment_picker_dialog: None,
            get_path_for_file: None,
            on_drag_cancel: None,
            on_system_resume: None,
            set_taskbar_state: None,
            save_file: None,
            storage: None,
            draft_store: None,
            fetch: None,
            webview_zoom: None,
            window_fullscreen: None,
            get_pinch_zoom_enabled: None,
            set_pinch_zoom_enabled: None,
            run_desktop_menu_action: None,
            check_app_exists: None,
            read_clipboard_image: None,
            write_clipboard_text: None,
            export_debug_logs: None,
            set_force_focus: None,
            record_fatal_renderer_error: None,
            extensions: None,
        }
    }

    pub fn web() -> Self {
        Self::base(PlatformVariant::Web)
    }

    pub fn desktop(
        window_id: impl Into<String>,
        os: Option<DesktopOS>,
        open_directory_picker_dialog: OpenDirectoryPickerFn,
    ) -> Self {
        Self::base(PlatformVariant::Desktop(DesktopPlatform {
            os,
            window_id: window_id.into(),
            open_directory_picker_dialog,
        }))
    }

    pub fn platform(&self) -> PlatformKind {
        match self.variant {
            PlatformVariant::Web => PlatformKind::Web,
            PlatformVariant::Desktop(_) => PlatformKind::Desktop,
        }
    }

    pub fn is_desktop(&self) -> bool {
        self.platform() == PlatformKind::Desktop
    }

    pub fn is_web(&self) -> bool {
        self.platform() == PlatformKind::Web
    }

    pub fn os(&self) -> Option<DesktopOS> {
        match &self.variant {
            PlatformVariant::Web => None,
            PlatformVariant::Desktop(desktop) => desktop.os,
        }
    }

    pub fn window_id(&self) -> Option<&str> {
        match &self.variant {
            PlatformVariant::Web => None,
            PlatformVariant::Desktop(desktop) => Some(desktop.window_id.as_str()),
        }
    }

    pub fn open_external(&self, url: &str) {
        (self.open_external)(url);
    }

    pub async fn restart(&self) {
        (self.restart)().await;
    }

    pub async fn notify(
        &self,
        title: impl Into<String>,
        description: Option<String>,
        on_click: Option<PlatformCallback>,
    ) {
        (self.notify)(title.into(), description, on_click).await;
    }

    pub async fn open_directory_picker_dialog(
        &self,
        opts: Option<OpenDirectoryPickerOptions>,
    ) -> Option<PickerPaths> {
        match &self.variant {
            PlatformVariant::Web => None,
            PlatformVariant::Desktop(desktop) => {
                Some((desktop.open_directory_picker_dialog)(opts).await)
            }
        }
    }

    pub fn has_open_attachment_picker_dialog(&self) -> bool {
        self.open_attachment_picker_dialog.is_some()
    }

    pub async fn open_attachment_picker_dialog(
        &self,
        opts: OpenAttachmentPickerOptions,
        on_file: AttachmentFileHandler,
    ) -> std::result::Result<(), Value> {
        let Some(ref open_picker) = self.open_attachment_picker_dialog else {
            return Ok(());
        };
        open_picker(opts, on_file).await
    }

    pub fn save_file_picker(
        &self,
        options: SaveFilePickerOptions,
        content: String,
    ) -> Option<PlatformFuture<bool>> {
        let save = self.save_file.as_ref()?;
        Some(save(options, content))
    }

    pub async fn record_fatal_renderer_error(&self, log: FatalRendererErrorLog) {
        if let Some(ref record) = self.record_fatal_renderer_error {
            record(log).await;
        }
    }
}

impl Platform for PlatformContext {
    fn save_file(
        &self,
        options: SaveFileOptions,
        content: String,
    ) -> Option<impl Future<Output = bool>> {
        self.save_file_picker(options.into(), content)
    }
}

/// Props passed to [`PlatformProvider`].
#[derive(Clone)]
pub struct PlatformProviderProps {
    pub value: PlatformContext,
}

/// Headless provider wrapper matching `PlatformProvider` in `platform.tsx`.
#[derive(Clone)]
pub struct PlatformProvider {
    value: PlatformContext,
}

impl PlatformProvider {
    pub fn new(props: PlatformProviderProps) -> Self {
        Self {
            value: create_platform_context().provide(props),
        }
    }

    pub fn value(&self) -> &PlatformContext {
        &self.value
    }
}

/// Builds the `SimpleContext` descriptor for `Platform`.
pub fn create_platform_context() -> SimpleContext<PlatformContext, PlatformProviderProps> {
    create_simple_context(
        PLATFORM_CONTEXT_NAME,
        None,
        |props: PlatformProviderProps| props.value,
    )
}

/// Resolves the active platform context, mirroring `usePlatform`.
pub fn use_platform(provider: Option<&PlatformProvider>) -> Result<&PlatformContext> {
    let ctx = create_platform_context();
    ctx.require(provider.map(PlatformProvider::value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn serializes_platform_types_with_exact_ts_shapes() {
        assert_eq!(serde_json::to_value(PlatformKind::Web).unwrap(), json!("web"));
        assert_eq!(
            serde_json::to_value(PlatformKind::Desktop).unwrap(),
            json!("desktop")
        );
        assert_eq!(serde_json::to_value(DesktopOS::Macos).unwrap(), json!("macos"));
        assert_eq!(
            serde_json::to_value(DesktopOS::Windows).unwrap(),
            json!("windows")
        );
        assert_eq!(serde_json::to_value(DesktopOS::Linux).unwrap(), json!("linux"));

        let log = FatalRendererErrorLog {
            error: "Uncaught Error".to_owned(),
            url: "app://renderer".to_owned(),
            version: Some("1.2.3".to_owned()),
            platform: PlatformKind::Desktop,
            os: Some(DesktopOS::Macos),
        };
        assert_eq!(
            serde_json::to_value(&log).unwrap(),
            json!({
                "error": "Uncaught Error",
                "url": "app://renderer",
                "version": "1.2.3",
                "platform": "desktop",
                "os": "macos",
            })
        );

        assert_eq!(
            serde_json::to_value(PickerPaths::Single("/repo".to_owned())).unwrap(),
            json!("/repo")
        );
        assert_eq!(
            serde_json::to_value(PickerPaths::Multiple(vec!["/a".to_owned(), "/b".to_owned()]))
                .unwrap(),
            json!(["/a", "/b"])
        );
        assert_eq!(serde_json::to_value(PickerPaths::None).unwrap(), Value::Null);
        assert_eq!(
            serde_json::from_value::<PickerPaths>(Value::Null).unwrap(),
            PickerPaths::None
        );
        assert_eq!(
            serde_json::from_value::<PickerPaths>(json!("/repo")).unwrap(),
            PickerPaths::Single("/repo".to_owned())
        );
        assert_eq!(
            serde_json::from_value::<PickerPaths>(json!(["/a", "/b"])).unwrap(),
            PickerPaths::Multiple(vec!["/a".to_owned(), "/b".to_owned()])
        );
    }

    #[tokio::test]
    async fn platform_provider_and_use_platform_enforce_context_and_delegate_capabilities() {
        let missing = use_platform(None).err().unwrap();
        assert_eq!(
            missing.to_string(),
            "Platform context must be used within a context provider"
        );

        let web = PlatformContext::web();
        assert!(web.is_web());
        assert!(!web.is_desktop());
        assert_eq!(web.os(), None);
        assert_eq!(web.window_id(), None);
        assert_eq!(web.open_directory_picker_dialog(None).await, None);
        assert!(!web.has_open_attachment_picker_dialog());

        let saved_calls: Arc<Mutex<Vec<(SaveFilePickerOptions, String)>>> =
            Arc::new(Mutex::new(Vec::new()));
        let saved_calls_cb = Arc::clone(&saved_calls);
        let opened_urls: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let opened_urls_cb = Arc::clone(&opened_urls);

        let mut desktop = PlatformContext::desktop(
            "win-42",
            Some(DesktopOS::Windows),
            Arc::new(|opts| {
                let multiple = opts.and_then(|o| o.multiple).unwrap_or(false);
                Box::pin(async move {
                    if multiple {
                        PickerPaths::Multiple(vec!["/a".to_owned(), "/b".to_owned()])
                    } else {
                        PickerPaths::Single("/a".to_owned())
                    }
                })
            }),
        );
        desktop.open_external = Arc::new(move |url| {
            opened_urls_cb.lock().unwrap().push(url.to_owned());
        });
        desktop.save_file = Some(Arc::new(move |opts, content| {
            saved_calls_cb.lock().unwrap().push((opts, content));
            Box::pin(async { true })
        }));

        let provider = PlatformProvider::new(PlatformProviderProps { value: desktop });
        let platform = use_platform(Some(&provider)).unwrap();
        assert!(platform.is_desktop());
        assert_eq!(platform.os(), Some(DesktopOS::Windows));
        assert_eq!(platform.window_id(), Some("win-42"));

        platform.open_external("https://redcode.dev");
        assert_eq!(
            *opened_urls.lock().unwrap(),
            vec!["https://redcode.dev".to_owned()]
        );

        assert_eq!(
            platform
                .open_directory_picker_dialog(Some(OpenDirectoryPickerOptions {
                    title: Some("Open".to_owned()),
                    multiple: Some(true),
                }))
                .await,
            Some(PickerPaths::Multiple(vec!["/a".to_owned(), "/b".to_owned()]))
        );

        // Existing `Platform` trait compatibility check.
        let saved = Platform::save_file(
            platform,
            SaveFileOptions {
                default_path: Some("export.json".to_owned()),
            },
            "{}".to_owned(),
        )
        .unwrap()
        .await;
        assert!(saved);
        assert_eq!(
            *saved_calls.lock().unwrap(),
            vec![(
                SaveFilePickerOptions {
                    title: None,
                    default_path: Some("export.json".to_owned()),
                },
                "{}".to_owned()
            )]
        );
    }
}
