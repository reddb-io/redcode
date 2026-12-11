//! 1:1 port of `packages/app/src/composer/attachments/uploads.tsx`.

use crate::session::requests::websearch::AbortSignal;
use std::fmt;
use std::future::Future;
use std::sync::{Arc, Mutex, OnceLock};

pub type CancelUploadFn = Arc<dyn Fn() + Send + Sync>;
pub type ProgressReporter = Arc<dyn Fn(u64) + Send + Sync>;
pub type ShowToastFn = Arc<dyn Fn() -> u64 + Send + Sync>;
pub type DismissToastFn = Arc<dyn Fn(u64) + Send + Sync>;

/// In-flight upload entry tracked across composers and surfaced in the upload progress toast.
#[derive(Clone)]
pub struct Upload {
    pub id: String,
    pub filename: String,
    pub mime: String,
    pub size: u64,
    pub loaded: u64,
    pub cancel: CancelUploadFn,
}

impl Upload {
    pub fn cancel(&self) {
        (self.cancel)();
    }
}

impl fmt::Debug for Upload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Upload")
            .field("id", &self.id)
            .field("filename", &self.filename)
            .field("mime", &self.mime)
            .field("size", &self.size)
            .field("loaded", &self.loaded)
            .finish()
    }
}

/// Metadata required to begin tracking an upload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UploadInput {
    pub id: String,
    pub filename: String,
    pub mime: String,
    pub size: u64,
}

/// Computes an upload's integer completion percentage clamped to `0..=100` (empty files report `100`).
pub fn upload_percent(item: &Upload) -> u32 {
    if item.size == 0 {
        return 100;
    }
    let ratio = (item.loaded as f64 / item.size as f64) * 100.0;
    ratio.floor().clamp(0.0, 100.0) as u32
}

/// Active tracking lease that automatically removes the upload from the registry on drop.
pub struct TrackedUpload {
    id: String,
    items: Arc<Mutex<Vec<Upload>>>,
    signal: AbortSignal,
    reporter: ProgressReporter,
}

impl TrackedUpload {
    pub fn signal(&self) -> AbortSignal {
        self.signal.clone()
    }

    pub fn reporter(&self) -> ProgressReporter {
        Arc::clone(&self.reporter)
    }

    pub fn is_aborted(&self) -> bool {
        self.signal.is_aborted()
    }
}

impl Drop for TrackedUpload {
    fn drop(&mut self) {
        let mut items = self.items.lock().unwrap();
        items.retain(|item| item.id != self.id);
    }
}

/// Process-wide (or test-isolated) upload store matching `uploads` in `uploads.tsx`.
#[derive(Clone, Default)]
pub struct UploadRegistry {
    items: Arc<Mutex<Vec<Upload>>>,
}

impl UploadRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn items(&self) -> Vec<Upload> {
        self.items.lock().unwrap().clone()
    }

    pub fn cancel(&self, id: &str) -> bool {
        let target = {
            let items = self.items.lock().unwrap();
            items
                .iter()
                .find(|item| item.id == id)
                .map(|item| Arc::clone(&item.cancel))
        };
        if let Some(cancel) = target {
            cancel();
            true
        } else {
            false
        }
    }

    /// Synchronously registers an upload and returns a RAII lease so callers spawning background
    /// upload tasks observe the pending entry immediately before the first `.await`.
    pub fn begin(&self, input: UploadInput) -> TrackedUpload {
        let signal = AbortSignal::new();
        let abort_signal = signal.clone();
        let cancel: CancelUploadFn = Arc::new(move || abort_signal.abort());

        {
            let mut items = self.items.lock().unwrap();
            items.push(Upload {
                id: input.id.clone(),
                filename: input.filename,
                mime: input.mime,
                size: input.size,
                loaded: 0,
                cancel,
            });
        }

        let items_for_report = Arc::clone(&self.items);
        let id_for_report = input.id.clone();
        let reporter: ProgressReporter = Arc::new(move |loaded| {
            let mut items = items_for_report.lock().unwrap();
            if let Some(entry) = items.iter_mut().find(|item| item.id == id_for_report) {
                entry.loaded = loaded;
            }
        });

        TrackedUpload {
            id: input.id,
            items: Arc::clone(&self.items),
            signal,
            reporter,
        }
    }

    /// Runs `work` while the upload is listed. Resolves to `Ok(None)` when the user cancels it.
    pub async fn track<T, E, F, Fut>(&self, input: UploadInput, work: F) -> Result<Option<T>, E>
    where
        F: FnOnce(ProgressReporter, AbortSignal) -> Fut,
        Fut: Future<Output = Result<T, E>>,
    {
        let lease = self.begin(input);
        let result = work(lease.reporter(), lease.signal()).await;
        match result {
            Ok(value) => Ok(Some(value)),
            Err(err) => {
                if lease.is_aborted() {
                    Ok(None)
                } else {
                    Err(err)
                }
            }
        }
    }
}

/// Process-wide upload registry shared across composers and the upload progress toast.
pub fn uploads() -> &'static UploadRegistry {
    static UPLOADS: OnceLock<UploadRegistry> = OnceLock::new();
    UPLOADS.get_or_init(UploadRegistry::new)
}

/// View-model row rendered by the upload progress toast (English-only per Rule 8).
#[derive(Clone)]
pub struct UploadToastItem {
    pub id: String,
    pub filename: String,
    pub percent: u32,
    pub value_text: String,
    pub cancel_label: String,
    pub cancel: CancelUploadFn,
}

impl fmt::Debug for UploadToastItem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UploadToastItem")
            .field("id", &self.id)
            .field("filename", &self.filename)
            .field("percent", &self.percent)
            .field("value_text", &self.value_text)
            .field("cancel_label", &self.cancel_label)
            .finish()
    }
}

/// Headless toast lifecycle host mirroring `UploadToastHost`.
pub struct UploadToastHost {
    registry: UploadRegistry,
    show: ShowToastFn,
    dismiss: DismissToastFn,
    active_toast_id: Mutex<Option<u64>>,
}

impl UploadToastHost {
    pub fn new(registry: UploadRegistry, show: ShowToastFn, dismiss: DismissToastFn) -> Self {
        Self {
            registry,
            show,
            dismiss,
            active_toast_id: Mutex::new(None),
        }
    }

    /// Reconciles toast visibility against whether any uploads are active.
    pub fn sync(&self) {
        let uploading = !self.registry.items().is_empty();
        if !uploading {
            self.dismiss();
            return;
        }
        let mut active = self.active_toast_id.lock().unwrap();
        if active.is_some() {
            return;
        }
        let id = (self.show)();
        *active = Some(id);
    }

    /// Dismisses the active upload toast, if any.
    pub fn dismiss(&self) {
        let id = self.active_toast_id.lock().unwrap().take();
        if let Some(toast_id) = id {
            (self.dismiss)(toast_id);
        }
    }

    pub fn active_toast_id(&self) -> Option<u64> {
        *self.active_toast_id.lock().unwrap()
    }

    /// Formats the current in-flight uploads into English progress toast items.
    pub fn items(&self) -> Vec<UploadToastItem> {
        self.registry
            .items()
            .into_iter()
            .map(|item| {
                let percent = upload_percent(&item);
                let value_text = format!("{percent}%");
                let cancel_label = format!("Cancel upload of {}", item.filename);
                UploadToastItem {
                    id: item.id,
                    filename: item.filename,
                    percent,
                    value_text,
                    cancel_label,
                    cancel: item.cancel,
                }
            })
            .collect()
    }
}

impl Drop for UploadToastHost {
    fn drop(&mut self) {
        self.dismiss();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use tokio::sync::oneshot;

    fn sample_upload(size: u64, loaded: u64) -> Upload {
        Upload {
            id: "u1".to_owned(),
            filename: "archive.bin".to_owned(),
            mime: "application/octet-stream".to_owned(),
            size,
            loaded,
            cancel: Arc::new(|| {}),
        }
    }

    #[test]
    fn computes_clamped_upload_percentages() {
        assert_eq!(upload_percent(&sample_upload(0, 0)), 100);
        assert_eq!(upload_percent(&sample_upload(100, 0)), 0);
        assert_eq!(upload_percent(&sample_upload(100, 49)), 49);
        assert_eq!(upload_percent(&sample_upload(3, 2)), 66);
        assert_eq!(upload_percent(&sample_upload(100, 250)), 100);
    }

    #[tokio::test]
    async fn tracks_progress_and_cleans_up_on_success_error_and_cancel() {
        let registry = UploadRegistry::new();

        let (ready_tx, ready_rx) = oneshot::channel::<()>();
        let (tx, rx) = oneshot::channel::<Result<String, String>>();
        let reg_clone = registry.clone();
        let task = tokio::spawn(async move {
            reg_clone
                .track(
                    UploadInput {
                        id: "up-1".to_owned(),
                        filename: "report.bin".to_owned(),
                        mime: "application/octet-stream".to_owned(),
                        size: 200,
                    },
                    |report, _signal| async move {
                        report(50);
                        let _ = ready_tx.send(());
                        rx.await.unwrap()
                    },
                )
                .await
        });

        ready_rx.await.unwrap();
        let items = registry.items();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].loaded, 50);
        assert_eq!(upload_percent(&items[0]), 25);

        tx.send(Ok("/tmp/uploads/report.bin".to_owned())).unwrap();
        let path = task.await.unwrap().unwrap();
        assert_eq!(path.as_deref(), Some("/tmp/uploads/report.bin"));
        assert!(registry.items().is_empty());

        // Cancelled upload resolves to Ok(None) rather than propagating error.
        let (cancel_tx, cancel_rx) = oneshot::channel::<()>();
        let reg_cancel = registry.clone();
        let cancel_task = tokio::spawn(async move {
            reg_cancel
                .track(
                    UploadInput {
                        id: "up-2".to_owned(),
                        filename: "big.bin".to_owned(),
                        mime: "application/octet-stream".to_owned(),
                        size: 500,
                    },
                    |_report, signal| async move {
                        let _ = cancel_tx.send(());
                        signal.cancelled().await;
                        Err::<String, String>("Upload aborted".to_owned())
                    },
                )
                .await
        });

        cancel_rx.await.unwrap();
        assert!(registry.cancel("up-2"));
        assert_eq!(cancel_task.await.unwrap(), Ok(None));
        assert!(registry.items().is_empty());

        // Non-aborted error propagates.
        let err = registry
            .track(
                UploadInput {
                    id: "up-3".to_owned(),
                    filename: "bad.bin".to_owned(),
                    mime: "application/octet-stream".to_owned(),
                    size: 10,
                },
                |_report, _signal| async { Err::<String, String>("boom".to_owned()) },
            )
            .await;
        assert_eq!(err, Err("boom".to_owned()));
        assert!(registry.items().is_empty());
    }

    #[test]
    fn toast_host_shows_formats_and_dismisses_on_lifecycle() {
        let registry = UploadRegistry::new();
        let next_id = Arc::new(AtomicU64::new(1));
        let dismissed = Arc::new(Mutex::new(Vec::<u64>::new()));

        let next_ref = Arc::clone(&next_id);
        let dismissed_ref = Arc::clone(&dismissed);
        let host = UploadToastHost::new(
            registry.clone(),
            Arc::new(move || next_ref.fetch_add(1, Ordering::SeqCst)),
            Arc::new(move |id| dismissed_ref.lock().unwrap().push(id)),
        );

        host.sync();
        assert_eq!(host.active_toast_id(), None);

        let lease = registry.begin(UploadInput {
            id: "u-toast".to_owned(),
            filename: "photo.raw".to_owned(),
            mime: "application/octet-stream".to_owned(),
            size: 100,
        });
        (lease.reporter())(40);
        host.sync();
        assert_eq!(host.active_toast_id(), Some(1));

        let toast_items = host.items();
        assert_eq!(toast_items.len(), 1);
        assert_eq!(toast_items[0].percent, 40);
        assert_eq!(toast_items[0].value_text, "40%");
        assert_eq!(toast_items[0].cancel_label, "Cancel upload of photo.raw");

        // Second sync while active does not create duplicate toasts.
        host.sync();
        assert_eq!(host.active_toast_id(), Some(1));

        drop(lease);
        host.sync();
        assert_eq!(host.active_toast_id(), None);
        assert_eq!(*dismissed.lock().unwrap(), vec![1]);
    }
}
