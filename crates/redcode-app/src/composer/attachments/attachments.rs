//! 1:1 port of `packages/app/src/composer/attachments/attachments.ts`.

use crate::composer::adapter::ModelInputCapabilities;
use crate::composer::attachments::destination::{
    AttachmentDestination, AttachmentFile, BoxFuture, DestinationAccessor,
};
use crate::composer::attachments::uploads::{Upload, UploadInput, UploadRegistry, uploads};
use crate::composer::editor::dom::{CaretAnchor, EditorNode, get_cursor_position};
use crate::composer::schema::{
    ContentPart, FileAttachmentPart, ImageAttachmentPart, ImageBlob, PathAttachmentPart, TextPart,
};
use crate::composer::submission_state::ComposerStateTarget;
use crate::composer::types::ComposerPrompt;
use crate::runtime::persistence::drafts::{BlobData, BlobReference, create_blob_reference};
use crate::runtime::persistence::uuid::uuid;
use std::sync::{Arc, Mutex};

/// The server rejects inline attachments above this size, so larger media takes the path route.
pub const MAX_INLINE_BYTES: u64 = 20 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DraggingType {
    Image,
    Mention,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AttachmentPickerOptions {
    pub default_path: Option<String>,
    pub multiple: bool,
    pub accept: Option<Vec<String>>,
}

pub type PromptCurrentFn = Arc<dyn Fn() -> ComposerPrompt + Send + Sync>;
pub type PromptCursorFn = Arc<dyn Fn() -> Option<usize> + Send + Sync>;
pub type PromptSetFn = Arc<dyn Fn(ComposerPrompt, Option<usize>) + Send + Sync>;

/// Captured prompt target bound to the composer that initiated an attachment operation.
#[derive(Clone)]
pub struct PromptTarget {
    pub current: PromptCurrentFn,
    pub cursor: PromptCursorFn,
    pub set: PromptSetFn,
}

impl PromptTarget {
    pub fn from_state_target(state: ComposerStateTarget) -> Self {
        let current_state = state.clone();
        let cursor_state = state.clone();
        Self {
            current: Arc::new(move || current_state.current()),
            cursor: Arc::new(move || cursor_state.cursor()),
            set: Arc::new(move |prompt, cursor| state.set(prompt, cursor)),
        }
    }
}

#[derive(Clone)]
pub struct CapturedTarget {
    pub prompt: PromptTarget,
    pub cursor: usize,
}

pub type PickerOnFileFn =
    Arc<dyn Fn(AttachmentFile) -> BoxFuture<Result<bool, String>> + Send + Sync>;
pub type AttachmentPickerFn = Arc<
    dyn Fn(AttachmentPickerOptions, PickerOnFileFn) -> BoxFuture<Result<(), String>> + Send + Sync,
>;
pub type DirectoryAccessor = Arc<dyn Fn() -> String + Send + Sync>;
pub type BoolAccessor = Arc<dyn Fn() -> bool + Send + Sync>;
pub type VoidCallback = Arc<dyn Fn() + Send + Sync>;
pub type ErrorCallback = Arc<dyn Fn(String) + Send + Sync>;
pub type ReadClipboardImageFn =
    Arc<dyn Fn() -> BoxFuture<Result<Option<AttachmentFile>, String>> + Send + Sync>;
pub type GetPathForFileFn = Arc<dyn Fn(&AttachmentFile) -> Option<String> + Send + Sync>;
pub type UnsubscribeFn = Box<dyn FnOnce() + Send>;
pub type OnDragCancelFn = Arc<dyn Fn(VoidCallback) -> UnsubscribeFn + Send + Sync>;
pub type StoreBlobFn =
    Arc<dyn Fn(AttachmentFile) -> BoxFuture<Result<BlobReference, String>> + Send + Sync>;
pub type CapturePromptFn = Arc<dyn Fn() -> PromptTarget + Send + Sync>;
pub type EditorCursorAccessor = Arc<dyn Fn() -> Option<usize> + Send + Sync>;
pub type AddPartFn = Arc<dyn Fn(ContentPart) -> bool + Send + Sync>;
pub type SetDraggingTypeFn = Arc<dyn Fn(Option<DraggingType>) + Send + Sync>;
pub type ExecInsertTextFn = Arc<dyn Fn(&str) -> bool + Send + Sync>;

/// Platform and host configuration for composer attachments.
#[derive(Clone)]
pub struct ComposerAttachmentConfig {
    pub picker: Option<AttachmentPickerFn>,
    pub directory: DirectoryAccessor,
    pub destination: DestinationAccessor,
    pub is_dialog_active: BoolAccessor,
    pub duplicate: VoidCallback,
    pub on_error: ErrorCallback,
    pub on_upload_error: ErrorCallback,
    pub read_clipboard_image: Option<ReadClipboardImageFn>,
    pub get_path_for_file: Option<GetPathForFileFn>,
    pub on_drag_cancel: Option<OnDragCancelFn>,
    pub store: Option<StoreBlobFn>,
}

/// Complete input for [`create_composer_attachments`].
#[derive(Clone)]
pub struct ComposerAttachmentsInput {
    pub config: ComposerAttachmentConfig,
    pub capture: CapturePromptFn,
    /// Returns `None` when no editor is mounted, or `Some(cursor_position)` for the mounted editor.
    pub editor: EditorCursorAccessor,
    pub focus_editor: VoidCallback,
    pub add_part: AddPartFn,
    pub set_dragging_type: SetDraggingTypeFn,
    /// Optional headless hook mirroring `document.execCommand("insertText", false, text)`.
    pub exec_insert_text: Option<ExecInsertTextFn>,
    /// Optional upload registry override (defaults to the process-wide [`uploads()`] singleton).
    pub uploads: Option<UploadRegistry>,
}

/// Clipboard item mirroring `DataTransferItem` in `handlePaste`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipboardFileItem {
    pub kind: String,
    pub file: Option<AttachmentFile>,
}

/// Clipboard data payload mirroring `ClipboardEvent.clipboardData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PasteClipboardData {
    pub items: Vec<ClipboardFileItem>,
    pub text_plain: Option<String>,
}

/// Headless paste event mirroring `ClipboardEvent`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PasteEvent {
    pub clipboard_data: Option<PasteClipboardData>,
    pub default_prevented: bool,
    pub propagation_stopped: bool,
}

impl PasteEvent {
    pub fn prevent_default(&mut self) {
        self.default_prevented = true;
    }

    pub fn stop_propagation(&mut self) {
        self.propagation_stopped = true;
    }
}

/// Headless drag-over event mirroring `DragEvent` during `dragover`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DragOverEvent {
    pub types: Vec<String>,
    pub default_prevented: bool,
}

impl DragOverEvent {
    pub fn prevent_default(&mut self) {
        self.default_prevented = true;
    }
}

/// Headless drop event mirroring `DragEvent` during `drop`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DropEvent {
    pub text_plain: Option<String>,
    pub files: Option<Vec<AttachmentFile>>,
    pub default_prevented: bool,
}

impl DropEvent {
    pub fn prevent_default(&mut self) {
        self.default_prevented = true;
    }
}

struct PendingIdGuard {
    id: String,
    pending_ids: Arc<Mutex<Vec<String>>>,
}

impl Drop for PendingIdGuard {
    fn drop(&mut self) {
        let mut ids = self.pending_ids.lock().unwrap();
        ids.retain(|item| item != &self.id);
    }
}

struct ComposerAttachmentsInner {
    config: ComposerAttachmentConfig,
    capture: CapturePromptFn,
    editor: EditorCursorAccessor,
    focus_editor: VoidCallback,
    add_part: AddPartFn,
    set_dragging_type: SetDraggingTypeFn,
    exec_insert_text: Option<ExecInsertTextFn>,
    uploads: UploadRegistry,
    pending_ids: Arc<Mutex<Vec<String>>>,
    drag_cancel_cleanup: Mutex<Option<UnsubscribeFn>>,
}

impl Drop for ComposerAttachmentsInner {
    fn drop(&mut self) {
        if let Some(cleanup) = self.drag_cancel_cleanup.lock().unwrap().take() {
            cleanup();
        }
    }
}

/// Headless controller returned by [`create_composer_attachments`].
#[derive(Clone)]
pub struct ComposerAttachments {
    inner: Arc<ComposerAttachmentsInner>,
}

/// Creates a composer attachment controller handling inline media, local paths, staged uploads,
/// clipboard paste, drag-and-drop, and file picking.
pub fn create_composer_attachments(input: ComposerAttachmentsInput) -> ComposerAttachments {
    let uploads_registry = input.uploads.unwrap_or_else(|| uploads().clone());
    let set_dragging = Arc::clone(&input.set_dragging_type);
    let drag_cancel_cleanup = input.config.on_drag_cancel.as_ref().map(|subscribe| {
        let clear: VoidCallback = Arc::new(move || set_dragging(None));
        subscribe(clear)
    });

    ComposerAttachments {
        inner: Arc::new(ComposerAttachmentsInner {
            config: input.config,
            capture: input.capture,
            editor: input.editor,
            focus_editor: input.focus_editor,
            add_part: input.add_part,
            set_dragging_type: input.set_dragging_type,
            exec_insert_text: input.exec_insert_text,
            uploads: uploads_registry,
            pending_ids: Arc::new(Mutex::new(Vec::new())),
            drag_cancel_cleanup: Mutex::new(drag_cancel_cleanup),
        }),
    }
}

impl ComposerAttachments {
    pub fn clear_drag(&self) {
        (self.inner.set_dragging_type)(None);
    }

    /// Runs cleanup subscriptions (such as `on_drag_cancel`), mirroring Solid's `onCleanup`.
    pub fn dispose(&self) {
        if let Some(cleanup) = self.inner.drag_cancel_cleanup.lock().unwrap().take() {
            cleanup();
        }
    }

    fn capture(&self) -> Option<CapturedTarget> {
        let prompt = (self.inner.capture)();
        let editor_cursor = (self.inner.editor)()?;
        let cursor = (prompt.cursor)().unwrap_or(editor_cursor);
        Some(CapturedTarget { prompt, cursor })
    }

    /// Adds a single file attachment, routing native small media inline, local files by path,
    /// and everything else through staged uploads.
    pub async fn add(
        &self,
        file: AttachmentFile,
        target: Option<CapturedTarget>,
        clipboard: bool,
    ) -> Result<bool, String> {
        let Some(target) = target.or_else(|| self.capture()) else {
            return Ok(false);
        };
        let mime = attachment_mime(&file);
        let destination = (self.inner.config.destination)();

        if is_native_mime(&mime, destination.input) && file.size <= MAX_INLINE_BYTES {
            return self.add_inline(file, mime, target, clipboard).await;
        }

        let source_path = self
            .inner
            .config
            .get_path_for_file
            .as_ref()
            .and_then(|get_path| get_path(&file))
            .filter(|path| !path.is_empty());

        if destination.local
            && let Some(path) = source_path
        {
            return Ok(self.add_path(&target, file.name, mime, path));
        }

        self.stage(file, mime, target, destination);
        Ok(true)
    }

    async fn add_inline(
        &self,
        file: AttachmentFile,
        mime: String,
        target: CapturedTarget,
        clipboard: bool,
    ) -> Result<bool, String> {
        let blob = match &self.inner.config.store {
            Some(store) => store(file.clone()).await?,
            None => create_blob_reference(BlobData::new(file.bytes.clone(), mime.clone())),
        };
        let source_path = self
            .inner
            .config
            .get_path_for_file
            .as_ref()
            .and_then(|get_path| get_path(&file))
            .filter(|path| !path.is_empty());

        // Native clipboard images arrive with a fresh timestamped filename on every paste, so
        // identical clipboard content is matched on bytes alone.
        let duplicate = (target.prompt.current)().iter().any(|part| match part {
            ContentPart::Image(img) if img.blob.id == blob.id => match &source_path {
                Some(sp) => img.source_path.as_deref() == Some(sp.as_str()),
                None => img.source_path.is_none() && (clipboard || img.filename == file.name),
            },
            _ => false,
        });

        if duplicate {
            (self.inner.config.duplicate)();
            return Ok(true);
        }

        let attachment = ImageAttachmentPart {
            id: uuid(),
            filename: file.name,
            source_path,
            mime,
            blob: ImageBlob {
                id: blob.id,
                url: blob.url,
            },
        };
        let mut next = (target.prompt.current)();
        next.push(ContentPart::Image(attachment));
        (target.prompt.set)(next, Some(target.cursor));

        Ok(true)
    }

    fn add_path(
        &self,
        target: &CapturedTarget,
        filename: String,
        mime: String,
        path: String,
    ) -> bool {
        if (target.prompt.current)()
            .iter()
            .any(|part| matches!(part, ContentPart::Path(existing) if existing.path == path))
        {
            (self.inner.config.duplicate)();
            return true;
        }

        let mut next = (target.prompt.current)();
        next.push(ContentPart::Path(PathAttachmentPart {
            id: uuid(),
            filename,
            mime,
            path,
        }));
        (target.prompt.set)(next, (target.prompt.cursor)());

        true
    }

    fn stage(
        &self,
        file: AttachmentFile,
        mime: String,
        target: CapturedTarget,
        destination: AttachmentDestination,
    ) {
        let id = uuid();
        self.inner.pending_ids.lock().unwrap().push(id.clone());

        let lease = self.inner.uploads.begin(UploadInput {
            id: id.clone(),
            filename: file.name.clone(),
            mime: mime.clone(),
            size: file.size,
        });
        let pending_guard = PendingIdGuard {
            id,
            pending_ids: Arc::clone(&self.inner.pending_ids),
        };
        let controller = self.clone();

        let fut = async move {
            let filename = file.name.clone();
            let result = (destination.upload)(file, lease.reporter(), lease.signal()).await;
            let aborted = lease.is_aborted();
            drop(lease);

            let path = match result {
                Ok(path) => Some(path),
                Err(err) => {
                    if !aborted {
                        (controller.inner.config.on_upload_error)(err);
                    }
                    None
                }
            };
            drop(pending_guard);

            if let Some(path) = path {
                controller.add_path(&target, filename, mime, path);
            }
        };

        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(fut);
        }
    }

    /// Adds a batch of files sequentially, capturing the target composer once upfront so async
    /// completions stay owned by the composer where the batch started.
    pub async fn add_attachments(
        &self,
        files: Vec<AttachmentFile>,
        target: Option<CapturedTarget>,
    ) -> Result<bool, String> {
        let captured = target.or_else(|| self.capture());
        let mut added = false;
        for file in files {
            if self.add(file, captured.clone(), false).await? {
                added = true;
            }
        }
        Ok(added)
    }

    /// Handles a clipboard paste event, routing files, clipboard images, multiline/large text,
    /// or single-line text insertion.
    pub async fn handle_paste(&self, event: &mut PasteEvent) -> Result<(), String> {
        let Some(clipboard_data) = event.clipboard_data.clone() else {
            return Ok(());
        };
        let Some(target) = self.capture() else {
            return Ok(());
        };
        event.prevent_default();
        event.stop_propagation();

        let files: Vec<AttachmentFile> = clipboard_data
            .items
            .into_iter()
            .filter_map(|item| {
                if item.kind != "file" {
                    return None;
                }
                item.file
            })
            .collect();

        if !files.is_empty() {
            let _ = self.add_attachments(files, Some(target)).await?;
            return Ok(());
        }

        let plain_text = clipboard_data.text_plain.unwrap_or_default();

        if let Some(read_clipboard_image) = self.inner.config.read_clipboard_image.as_ref()
            && plain_text.is_empty()
            && let Some(file) = read_clipboard_image().await?
            && self.add(file, Some(target), true).await?
        {
            return Ok(());
        }

        if plain_text.is_empty() {
            return Ok(());
        }

        let text = normalize_line_endings(&plain_text);

        let put = || {
            let part = ContentPart::Text(TextPart {
                content: text.clone(),
                start: 0.0,
                end: 0.0,
            });
            if (self.inner.add_part)(part.clone()) {
                return true;
            }
            (self.inner.focus_editor)();
            (self.inner.add_part)(part)
        };

        if text.contains('\n') || large_paste(&text) {
            put();
            return Ok(());
        }

        if self
            .inner
            .exec_insert_text
            .as_ref()
            .is_some_and(|exec| exec(&text))
        {
            return Ok(());
        }
        put();
        Ok(())
    }

    /// Handles a drag-and-drop event for `file:` mentions or dropped files.
    pub async fn handle_drop(&self, event: &mut DropEvent) -> Result<(), String> {
        if (self.inner.config.is_dialog_active)() {
            return Ok(());
        }
        event.prevent_default();
        self.clear_drag();

        if let Some(plain_text) = event.text_plain.as_deref()
            && let Some(path) = plain_text.strip_prefix("file:")
        {
            (self.inner.focus_editor)();
            (self.inner.add_part)(ContentPart::File(Box::new(FileAttachmentPart {
                content: format!("@{path}"),
                start: 0.0,
                end: 0.0,
                path: path.to_owned(),
                selection: None,
                mime: None,
                filename: None,
                description: None,
                url: None,
                source: None,
            })));
            return Ok(());
        }

        if let Some(files) = event.files.clone() {
            let _ = self.add_attachments(files, None).await?;
        }
        Ok(())
    }

    /// Handles document `dragover` events to update drag overlay state.
    pub fn handle_drag_over(&self, event: &mut DragOverEvent) {
        if (self.inner.config.is_dialog_active)() {
            return;
        }
        event.prevent_default();
        if event.types.iter().any(|kind| kind == "Files") {
            (self.inner.set_dragging_type)(Some(DraggingType::Image));
        } else if event.types.iter().any(|kind| kind == "text/plain") {
            (self.inner.set_dragging_type)(Some(DraggingType::Mention));
        }
    }

    /// Handles document `dragleave` events, clearing drag state when leaving the window.
    pub fn handle_drag_leave(&self, has_related_target: bool) {
        if !(self.inner.config.is_dialog_active)() && !has_related_target {
            self.clear_drag();
        }
    }

    /// Handles document `keydown` events, clearing drag state on `Escape`.
    pub fn handle_key_down(&self, key: &str) {
        if key == "Escape" {
            self.clear_drag();
        }
    }

    /// Uploads still in flight for this composer; sending waits for them.
    pub fn pending(&self) -> Vec<Upload> {
        let pending_ids = self.inner.pending_ids.lock().unwrap().clone();
        self.inner
            .uploads
            .items()
            .into_iter()
            .filter(|item| pending_ids.contains(&item.id))
            .collect()
    }

    /// Cancels an in-flight upload by ID.
    pub fn cancel(&self, id: &str) {
        self.inner.uploads.cancel(id);
    }

    /// Opens the configured native picker or invokes `fallback` when no picker is configured.
    pub async fn pick_async(&self, fallback: impl FnOnce(), done: impl FnOnce()) {
        let Some(picker) = self.inner.config.picker.as_ref() else {
            fallback();
            return;
        };

        let controller = self.clone();
        let on_file: PickerOnFileFn = Arc::new(move |file| {
            let controller = controller.clone();
            Box::pin(async move { controller.add(file, None, false).await })
        });
        let options = AttachmentPickerOptions {
            default_path: Some((self.inner.config.directory)()),
            multiple: true,
            accept: None,
        };

        match picker(options, on_file).await {
            Ok(()) => done(),
            Err(err) => (self.inner.config.on_error)(err),
        }
    }

    /// Fire-and-forget wrapper matching `attachments.pick(fallback, done)` in TypeScript.
    pub fn pick(&self, fallback: impl FnOnce(), done: impl FnOnce() + Send + 'static) {
        if self.inner.config.picker.is_none() {
            fallback();
            return;
        }
        let controller = self.clone();
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                controller.pick_async(|| {}, done).await;
            });
        }
    }
}

/// Computes cursor offset from editor nodes and caret anchor, mirroring `cursorPosition(editor)`.
pub fn cursor_position(nodes: &[EditorNode], anchor: Option<CaretAnchor>) -> usize {
    get_cursor_position(nodes, anchor)
}

fn is_image_mime(mime: &str) -> bool {
    matches!(
        mime,
        "image/png" | "image/jpeg" | "image/gif" | "image/webp"
    )
}

/// Mirrors the media the server forwards to the model as message content.
pub fn is_native_mime(mime: &str, input: ModelInputCapabilities) -> bool {
    if is_image_mime(mime) {
        return input.image;
    }
    if mime == "application/pdf" {
        return input.pdf;
    }
    false
}

fn image_extension_mime(suffix: &str) -> Option<&'static str> {
    match suffix {
        "gif" => Some("image/gif"),
        "jpeg" | "jpg" => Some("image/jpeg"),
        "png" => Some("image/png"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}

fn is_text_mime(mime: &str) -> bool {
    matches!(
        mime,
        "application/json"
            | "application/ld+json"
            | "application/toml"
            | "application/x-toml"
            | "application/x-yaml"
            | "application/xml"
            | "application/yaml"
    )
}

/// Text-like files normalize to `text/plain` so the chip labels them as text; every other file
/// keeps a binary type. Delivery is decided separately: native media inline, everything else by path.
pub fn attachment_mime(file: &AttachmentFile) -> String {
    let mime_type = file
        .mime_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();

    if is_image_mime(&mime_type) || mime_type == "application/pdf" {
        return mime_type;
    }

    let suffix = file
        .name
        .rfind('.')
        .map(|index| file.name[index + 1..].to_ascii_lowercase())
        .unwrap_or_default();
    let fallback =
        image_extension_mime(&suffix).or_else(|| (suffix == "pdf").then_some("application/pdf"));

    if (mime_type.is_empty() || mime_type == "application/octet-stream")
        && let Some(fb) = fallback
    {
        return fb.to_owned();
    }

    if mime_type.starts_with("text/")
        || is_text_mime(&mime_type)
        || mime_type.ends_with("+json")
        || mime_type.ends_with("+xml")
    {
        return "text/plain".to_owned();
    }

    let binary = if mime_type.is_empty() {
        "application/octet-stream".to_owned()
    } else {
        mime_type
    };
    let bytes = file.slice(0, 4096);

    if bytes.contains(&0) {
        return binary;
    }
    let control = bytes
        .iter()
        .filter(|&&byte| byte < 9 || (byte > 13 && byte < 32))
        .count();

    if !bytes.is_empty() && (control as f64 / bytes.len() as f64) > 0.3 {
        return binary;
    }

    "text/plain".to_owned()
}

/// Returns `true` for pastes at least 8000 UTF-16 code units or 120 newlines long.
pub fn large_paste(text: &str) -> bool {
    if text.encode_utf16().count() >= 8000 {
        return true;
    }
    text.bytes().filter(|&b| b == b'\n').count() >= 120
}

fn normalize_line_endings(text: &str) -> String {
    if !text.contains('\r') {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composer::schema::default_prompt;
    use tokio::sync::oneshot;

    struct TestPromptStore {
        state: Arc<Mutex<(ComposerPrompt, usize)>>,
        target: PromptTarget,
    }

    fn test_target() -> TestPromptStore {
        let state = Arc::new(Mutex::new((default_prompt(), 0usize)));
        let s_curr = Arc::clone(&state);
        let s_cur = Arc::clone(&state);
        let s_set = Arc::clone(&state);
        let target = PromptTarget {
            current: Arc::new(move || s_curr.lock().unwrap().0.clone()),
            cursor: Arc::new(move || Some(s_cur.lock().unwrap().1)),
            set: Arc::new(move |prompt, cursor| {
                let mut guard = s_set.lock().unwrap();
                let next_cursor = cursor.unwrap_or(guard.1);
                *guard = (prompt, next_cursor);
            }),
        };
        TestPromptStore { state, target }
    }

    fn base_config(destination: DestinationAccessor) -> ComposerAttachmentConfig {
        ComposerAttachmentConfig {
            picker: None,
            directory: Arc::new(|| "C:/repo".to_owned()),
            destination,
            is_dialog_active: Arc::new(|| false),
            duplicate: Arc::new(|| {}),
            on_error: Arc::new(|err| panic!("unexpected on_error: {err}")),
            on_upload_error: Arc::new(|err| panic!("unexpected on_upload_error: {err}")),
            read_clipboard_image: None,
            get_path_for_file: None,
            on_drag_cancel: None,
            store: None,
        }
    }

    fn native_destination(image: bool, pdf: bool, local: bool) -> DestinationAccessor {
        Arc::new(move || AttachmentDestination {
            input: ModelInputCapabilities { image, pdf },
            local,
            upload: Arc::new(|_, _, _| {
                Box::pin(async { Err("native attachments must not upload".to_owned()) })
            }),
        })
    }

    // Ported 1:1 from `packages/app/test-browser/composer-attachment-ownership.test.tsx`.
    #[tokio::test]
    async fn keeps_an_async_attachment_with_the_composer_where_it_started() {
        let first = test_target();
        let second = test_target();
        let active = Arc::new(Mutex::new(first.target.clone()));

        let (started_tx, started_rx) = oneshot::channel::<()>();
        let (stored_tx, stored_rx) = oneshot::channel::<BlobReference>();
        let started_tx = Arc::new(Mutex::new(Some(started_tx)));
        let stored_rx = Arc::new(Mutex::new(Some(stored_rx)));

        let active_ref = Arc::clone(&active);
        let mut config = base_config(native_destination(true, true, false));
        config.store = Some(Arc::new(move |_file| {
            let started_tx = Arc::clone(&started_tx);
            let stored_rx = Arc::clone(&stored_rx);
            Box::pin(async move {
                if let Some(tx) = started_tx.lock().unwrap().take() {
                    let _ = tx.send(());
                }
                let rx = stored_rx.lock().unwrap().take().unwrap();
                rx.await.map_err(|err| err.to_string())
            })
        }));

        let attachments = create_composer_attachments(ComposerAttachmentsInput {
            config,
            capture: Arc::new(move || active_ref.lock().unwrap().clone()),
            editor: Arc::new(|| Some(0)),
            focus_editor: Arc::new(|| {}),
            add_part: Arc::new(|_| false),
            set_dragging_type: Arc::new(|_| {}),
            exec_insert_text: None,
            uploads: Some(UploadRegistry::new()),
        });

        let attachments_clone = attachments.clone();
        let pending = tokio::spawn(async move {
            attachments_clone
                .add_attachments(
                    vec![AttachmentFile::new(
                        "image.png",
                        "image/png",
                        b"image".to_vec(),
                    )],
                    None,
                )
                .await
        });

        started_rx.await.unwrap();
        *active.lock().unwrap() = second.target.clone();
        stored_tx
            .send(BlobReference {
                id: "blob-1".to_owned(),
                url: "blob:test".to_owned(),
            })
            .unwrap();

        assert!(pending.await.unwrap().unwrap());

        assert!(
            first
                .state
                .lock()
                .unwrap()
                .0
                .iter()
                .any(|part| matches!(part, ContentPart::Image(img) if img.blob.id == "blob-1"))
        );
        assert!(
            !second
                .state
                .lock()
                .unwrap()
                .0
                .iter()
                .any(|part| matches!(part, ContentPart::Image(_)))
        );
    }

    // Ported 1:1 from `packages/app/test-browser/composer-drag-cancel.test.tsx`.
    #[test]
    fn clears_drag_state_on_platform_cancellation() {
        let cancel_cb = Arc::new(Mutex::new(None::<VoidCallback>));
        let subscribed = Arc::new(Mutex::new(false));
        let dragging = Arc::new(Mutex::new(Some(DraggingType::Image)));

        let cancel_cb_ref = Arc::clone(&cancel_cb);
        let subscribed_ref = Arc::clone(&subscribed);
        let dragging_ref = Arc::clone(&dragging);

        let mut config = base_config(native_destination(false, false, false));
        config.directory = Arc::new(String::new);
        config.on_drag_cancel = Some(Arc::new(move |callback| {
            *cancel_cb_ref.lock().unwrap() = Some(callback);
            *subscribed_ref.lock().unwrap() = true;
            let unsub_flag = Arc::clone(&subscribed_ref);
            Box::new(move || {
                *unsub_flag.lock().unwrap() = false;
            })
        }));

        let attachments = create_composer_attachments(ComposerAttachmentsInput {
            config,
            capture: Arc::new(|| PromptTarget {
                current: Arc::new(Vec::new),
                cursor: Arc::new(|| Some(0)),
                set: Arc::new(|_, _| {}),
            }),
            editor: Arc::new(|| None),
            focus_editor: Arc::new(|| {}),
            add_part: Arc::new(|_| false),
            set_dragging_type: Arc::new(move |next| *dragging_ref.lock().unwrap() = next),
            exec_insert_text: None,
            uploads: Some(UploadRegistry::new()),
        });

        let trigger = cancel_cb.lock().unwrap().clone().unwrap();
        trigger();
        assert_eq!(*dragging.lock().unwrap(), None);

        attachments.dispose();
        assert!(!*subscribed.lock().unwrap());
    }

    #[test]
    fn classifies_attachment_mime_and_native_capabilities() {
        assert_eq!(
            attachment_mime(&AttachmentFile::new("a.png", "IMAGE/PNG; charset=utf-8", vec![])),
            "image/png"
        );
        assert_eq!(
            attachment_mime(&AttachmentFile::new("doc.PDF", "", vec![])),
            "application/pdf"
        );
        assert_eq!(
            attachment_mime(&AttachmentFile::new(
                "photo.jpg",
                "application/octet-stream",
                vec![0, 1, 2]
            )),
            "image/jpeg"
        );
        assert_eq!(
            attachment_mime(&AttachmentFile::new(
                "config.json",
                "application/json",
                vec![]
            )),
            "text/plain"
        );
        assert_eq!(
            attachment_mime(&AttachmentFile::new(
                "feed.atom",
                "application/atom+xml",
                vec![]
            )),
            "text/plain"
        );
        assert_eq!(
            attachment_mime(&AttachmentFile::new("notes.rs", "", b"fn main() {}\n".to_vec())),
            "text/plain"
        );
        assert_eq!(
            attachment_mime(&AttachmentFile::new("bin.dat", "", vec![1, 2, 0, 3])),
            "application/octet-stream"
        );
        assert_eq!(
            attachment_mime(&AttachmentFile::new(
                "ctrl.dat",
                "application/x-custom",
                vec![1, 2, 3, 4, b'a']
            )),
            "application/x-custom"
        );

        let img_only = ModelInputCapabilities {
            image: true,
            pdf: false,
        };
        assert!(is_native_mime("image/webp", img_only));
        assert!(!is_native_mime("application/pdf", img_only));
        assert!(!is_native_mime("text/plain", img_only));
        assert!(is_native_mime(
            "application/pdf",
            ModelInputCapabilities {
                image: false,
                pdf: true,
            }
        ));
    }

    #[tokio::test]
    async fn routes_large_media_and_local_or_remote_paths_and_deduplicates() {
        let store = test_target();
        let duplicates = Arc::new(Mutex::new(0usize));
        let dup_ref = Arc::clone(&duplicates);

        let mut config = base_config(native_destination(true, true, true));
        config.duplicate = Arc::new(move || *dup_ref.lock().unwrap() += 1);
        config.get_path_for_file = Some(Arc::new(|file| Some(format!("/local/{}", file.name))));

        let target = store.target.clone();
        let attachments = create_composer_attachments(ComposerAttachmentsInput {
            config,
            capture: Arc::new(move || target.clone()),
            editor: Arc::new(|| Some(0)),
            focus_editor: Arc::new(|| {}),
            add_part: Arc::new(|_| false),
            set_dragging_type: Arc::new(|_| {}),
            exec_insert_text: None,
            uploads: Some(UploadRegistry::new()),
        });

        // Oversized native image falls through to local path route.
        let huge = AttachmentFile::with_size("huge.png", "image/png", vec![1, 2, 3], MAX_INLINE_BYTES + 1);
        assert!(attachments.add(huge.clone(), None, false).await.unwrap());
        assert!(attachments.add(huge, None, false).await.unwrap());
        assert_eq!(*duplicates.lock().unwrap(), 1);

        let parts = store.state.lock().unwrap().0.clone();
        assert_eq!(
            parts
                .iter()
                .filter(|p| matches!(p, ContentPart::Path(path) if path.path == "/local/huge.png"))
                .count(),
            1
        );
    }

    #[tokio::test]
    async fn stages_remote_uploads_tracks_pending_and_supports_cancellation() {
        let store = test_target();
        let registry = UploadRegistry::new();
        let (done_tx, done_rx) = oneshot::channel::<String>();
        let done_rx = Arc::new(Mutex::new(Some(done_rx)));

        let dest: DestinationAccessor = Arc::new(move || {
            let done_rx = Arc::clone(&done_rx);
            AttachmentDestination {
                input: ModelInputCapabilities::default(),
                local: false,
                upload: Arc::new(move |_file, report, signal| {
                    let done_rx = Arc::clone(&done_rx);
                    Box::pin(async move {
                        report(10);
                        let rx = done_rx.lock().unwrap().take().unwrap();
                        tokio::select! {
                            res = rx => res.map_err(|e| e.to_string()),
                            () = signal.cancelled() => Err("Upload aborted".to_owned()),
                        }
                    })
                }),
            }
        });

        let target = store.target.clone();
        let attachments = create_composer_attachments(ComposerAttachmentsInput {
            config: base_config(dest),
            capture: Arc::new(move || target.clone()),
            editor: Arc::new(|| Some(0)),
            focus_editor: Arc::new(|| {}),
            add_part: Arc::new(|_| false),
            set_dragging_type: Arc::new(|_| {}),
            exec_insert_text: None,
            uploads: Some(registry),
        });

        assert!(
            attachments
                .add(
                    AttachmentFile::new("notes.txt", "text/plain", b"hello".to_vec()),
                    None,
                    false
                )
                .await
                .unwrap()
        );
        let pending = attachments.pending();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].filename, "notes.txt");

        done_tx.send("/tmp/uploads/notes.txt".to_owned()).unwrap();
        for _ in 0..50 {
            let has_path = store.state.lock().unwrap().0.iter().any(|part| {
                matches!(part, ContentPart::Path(p) if p.path == "/tmp/uploads/notes.txt" && p.mime == "text/plain")
            });
            if attachments.pending().is_empty() && has_path {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        assert!(attachments.pending().is_empty());
        assert!(store.state.lock().unwrap().0.iter().any(|part| {
            matches!(part, ContentPart::Path(p) if p.path == "/tmp/uploads/notes.txt" && p.mime == "text/plain")
        }));

        // Cancelling a second staged upload clears pending without calling on_upload_error or adding a path.
        let (cancel_started_tx, cancel_started_rx) = oneshot::channel::<()>();
        let cancel_started_tx = Arc::new(Mutex::new(Some(cancel_started_tx)));
        let cancel_dest: DestinationAccessor = Arc::new(move || {
            let cancel_started_tx = Arc::clone(&cancel_started_tx);
            AttachmentDestination {
                input: ModelInputCapabilities::default(),
                local: false,
                upload: Arc::new(move |_file, _report, signal| {
                    let cancel_started_tx = Arc::clone(&cancel_started_tx);
                    Box::pin(async move {
                        if let Some(tx) = cancel_started_tx.lock().unwrap().take() {
                            let _ = tx.send(());
                        }
                        signal.cancelled().await;
                        Err("Upload aborted".to_owned())
                    })
                }),
            }
        });
        let cancel_store = test_target();
        let cancel_target = cancel_store.target.clone();
        let cancel_attachments = create_composer_attachments(ComposerAttachmentsInput {
            config: base_config(cancel_dest),
            capture: Arc::new(move || cancel_target.clone()),
            editor: Arc::new(|| Some(0)),
            focus_editor: Arc::new(|| {}),
            add_part: Arc::new(|_| false),
            set_dragging_type: Arc::new(|_| {}),
            exec_insert_text: None,
            uploads: Some(UploadRegistry::new()),
        });

        assert!(
            cancel_attachments
                .add(
                    AttachmentFile::new("cancel-me.bin", "application/octet-stream", vec![0, 1]),
                    None,
                    false
                )
                .await
                .unwrap()
        );
        cancel_started_rx.await.unwrap();
        let id = cancel_attachments.pending()[0].id.clone();
        cancel_attachments.cancel(&id);
        for _ in 0..50 {
            if cancel_attachments.pending().is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        assert!(cancel_attachments.pending().is_empty());
        assert!(
            !cancel_store
                .state
                .lock()
                .unwrap()
                .0
                .iter()
                .any(|part| matches!(part, ContentPart::Path(_)))
        );
    }

    #[tokio::test]
    async fn handles_paste_drop_drag_events_and_picker_fallback() {
        let store = test_target();
        let added_parts = Arc::new(Mutex::new(Vec::<ContentPart>::new()));
        let focused = Arc::new(Mutex::new(0usize));
        let dragging = Arc::new(Mutex::new(None::<DraggingType>));

        let added_ref = Arc::clone(&added_parts);
        let focused_ref = Arc::clone(&focused);
        let dragging_ref = Arc::clone(&dragging);
        let target = store.target.clone();

        let attachments = create_composer_attachments(ComposerAttachmentsInput {
            config: base_config(native_destination(true, true, false)),
            capture: Arc::new(move || target.clone()),
            editor: Arc::new(|| Some(0)),
            focus_editor: Arc::new(move || *focused_ref.lock().unwrap() += 1),
            add_part: Arc::new(move |part| {
                added_ref.lock().unwrap().push(part);
                true
            }),
            set_dragging_type: Arc::new(move |next| *dragging_ref.lock().unwrap() = next),
            exec_insert_text: Some(Arc::new(|_| false)),
            uploads: Some(UploadRegistry::new()),
        });

        // Multiline CRLF paste normalizes to LF and inserts via add_part.
        let mut paste = PasteEvent {
            clipboard_data: Some(PasteClipboardData {
                items: Vec::new(),
                text_plain: Some("line1\r\nline2\rline3".to_owned()),
            }),
            ..Default::default()
        };
        attachments.handle_paste(&mut paste).await.unwrap();
        assert!(paste.default_prevented);
        assert!(paste.propagation_stopped);
        assert!(matches!(
            &added_parts.lock().unwrap()[0],
            ContentPart::Text(t) if t.content == "line1\nline2\nline3"
        ));

        // Dragover and escape/drop lifecycle.
        let mut drag_over = DragOverEvent {
            types: vec!["Files".to_owned()],
            default_prevented: false,
        };
        attachments.handle_drag_over(&mut drag_over);
        assert!(drag_over.default_prevented);
        assert_eq!(*dragging.lock().unwrap(), Some(DraggingType::Image));

        attachments.handle_key_down("Escape");
        assert_eq!(*dragging.lock().unwrap(), None);

        let mut drop_event = DropEvent {
            text_plain: Some("file:src/main.rs".to_owned()),
            files: None,
            default_prevented: false,
        };
        attachments.handle_drop(&mut drop_event).await.unwrap();
        assert!(drop_event.default_prevented);
        assert_eq!(*focused.lock().unwrap(), 1);
        assert!(matches!(
            added_parts.lock().unwrap().last(),
            Some(ContentPart::File(f)) if f.path == "src/main.rs" && f.content == "@src/main.rs"
        ));

        // Picker fallback when no picker is configured.
        let mut fell_back = false;
        attachments.pick_async(|| fell_back = true, || {}).await;
        assert!(fell_back);

        // Large paste threshold boundaries.
        assert!(!large_paste(&"a".repeat(7999)));
        assert!(large_paste(&"a".repeat(8000)));
        assert!(!large_paste(&"\n".repeat(119)));
        assert!(large_paste(&"\n".repeat(120)));
    }
}
