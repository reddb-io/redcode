//! Zero-overhead live frontend performance tracer (opt-in via `REDCODE_PERF_LOG` or `enable()`).
//!
//! All disk I/O runs on a dedicated background writer thread fed by an unbounded channel so the
//! GPUI UI thread never performs synchronous filesystem writes.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{OnceLock, mpsc};
use std::time::Instant;

static ENABLED: AtomicBool = AtomicBool::new(false);
static SENDER: OnceLock<mpsc::Sender<String>> = OnceLock::new();
static START: OnceLock<Instant> = OnceLock::new();

/// Retained view cache hit/miss counters for the current frame.
#[derive(Default, Clone, Copy, Debug)]
pub struct RetainedDiag {
    /// Retained cache hits.
    pub hits: u64,
    /// Missed because `window.refreshing` was true.
    pub miss_refreshing: u64,
    /// Missed because a drag was active.
    pub miss_drag: u64,
    /// Missed because accessibility state was stale.
    pub miss_a11y: u64,
    /// Missed because the subtree was marked dirty.
    pub miss_dirty_subtree: u64,
    /// Missed because the id was already in `next_frame`.
    pub miss_in_next_frame: u64,
    /// Missed because inside a scroll layer.
    pub miss_layer: u64,
    /// Missed because no previous frame record existed.
    pub miss_not_found: u64,
    /// Missed because entity/global dependencies changed.
    pub miss_deps: u64,
    /// Missed because scroll offset reads changed.
    pub miss_offset: u64,
    /// Missed because hover dependencies changed.
    pub miss_hover: u64,
    /// Missed `retained_context_matches` due to bounds change.
    pub miss_ctx_bounds: u64,
    /// Missed `retained_context_matches` due to opacity/mask/text_style/surface.
    pub miss_ctx_other: u64,
}

static RET_HITS: AtomicU64 = AtomicU64::new(0);
static RET_MISS_REFRESHING: AtomicU64 = AtomicU64::new(0);
static RET_MISS_DRAG: AtomicU64 = AtomicU64::new(0);
static RET_MISS_A11Y: AtomicU64 = AtomicU64::new(0);
static RET_MISS_DIRTY_SUBTREE: AtomicU64 = AtomicU64::new(0);
static RET_MISS_IN_NEXT_FRAME: AtomicU64 = AtomicU64::new(0);
static RET_MISS_LAYER: AtomicU64 = AtomicU64::new(0);
static RET_MISS_NOT_FOUND: AtomicU64 = AtomicU64::new(0);
static RET_MISS_DEPS: AtomicU64 = AtomicU64::new(0);
static RET_MISS_OFFSET: AtomicU64 = AtomicU64::new(0);
static RET_MISS_HOVER: AtomicU64 = AtomicU64::new(0);
static RET_MISS_CTX_BOUNDS: AtomicU64 = AtomicU64::new(0);
static RET_MISS_CTX_OTHER: AtomicU64 = AtomicU64::new(0);

/// Enables the live performance trace writer to `path`. Safe to call multiple times.
pub fn enable(path: std::path::PathBuf) {
    let _ = START.get_or_init(Instant::now);
    let _ = SENDER.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<String>();
        let _ = std::thread::Builder::new()
            .name("gpui-live-perf".into())
            .spawn(move || {
                use std::io::Write as _;
                let Ok(mut file) = std::fs::File::create(&path) else {
                    return;
                };
                let _ = writeln!(file, "# redcode-gpui live perf trace (pid={})", std::process::id());
                let _ = file.flush();
                while let Ok(line) = rx.recv() {
                    let _ = writeln!(file, "{line}");
                    while let Ok(more) = rx.try_recv() {
                        let _ = writeln!(file, "{more}");
                    }
                    let _ = file.flush();
                }
            });
        tx
    });
    ENABLED.store(true, Ordering::Release);
}

/// Checks environment variable `REDCODE_PERF_LOG` once and enables tracing if set.
pub fn init_from_env() {
    static CHECKED: OnceLock<()> = OnceLock::new();
    CHECKED.get_or_init(|| {
        if let Ok(val) = std::env::var("REDCODE_PERF_LOG") {
            let trimmed = val.trim();
            if !trimmed.is_empty() && trimmed != "0" && !trimmed.eq_ignore_ascii_case("false") {
                let path = if trimmed == "1" || trimmed.eq_ignore_ascii_case("true") {
                    std::env::temp_dir().join("redcode-gpui-perf.log")
                } else {
                    std::path::PathBuf::from(trimmed)
                };
                enable(path);
            }
        }
    });
}

/// Returns `true` when live performance tracing is active.
#[inline(always)]
pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Milliseconds elapsed since live performance tracing started.
#[inline]
pub fn elapsed_ms() -> u64 {
    START.get().map_or(0, |s| s.elapsed().as_millis() as u64)
}

/// Queues a trace line for asynchronous background flushing.
#[inline]
pub fn emit(line: String) {
    if !is_enabled() {
        return;
    }
    if let Some(tx) = SENDER.get() {
        let _ = tx.send(format!("t={:>7}ms {}", elapsed_ms(), line));
    }
}

/// Records a retained cache hit.
#[inline(always)]
pub fn note_retained_hit() {
    if is_enabled() {
        RET_HITS.fetch_add(1, Ordering::Relaxed);
    }
}

/// Records a retained cache miss reason.
#[inline(always)]
pub fn note_retained_miss(reason: u8) {
    if !is_enabled() {
        return;
    }
    match reason {
        0 => RET_MISS_REFRESHING.fetch_add(1, Ordering::Relaxed),
        1 => RET_MISS_DRAG.fetch_add(1, Ordering::Relaxed),
        2 => RET_MISS_A11Y.fetch_add(1, Ordering::Relaxed),
        3 => RET_MISS_DIRTY_SUBTREE.fetch_add(1, Ordering::Relaxed),
        4 => RET_MISS_IN_NEXT_FRAME.fetch_add(1, Ordering::Relaxed),
        5 => RET_MISS_LAYER.fetch_add(1, Ordering::Relaxed),
        6 => RET_MISS_NOT_FOUND.fetch_add(1, Ordering::Relaxed),
        7 => RET_MISS_DEPS.fetch_add(1, Ordering::Relaxed),
        8 => RET_MISS_OFFSET.fetch_add(1, Ordering::Relaxed),
        9 => RET_MISS_HOVER.fetch_add(1, Ordering::Relaxed),
        10 => RET_MISS_CTX_BOUNDS.fetch_add(1, Ordering::Relaxed),
        _ => RET_MISS_CTX_OTHER.fetch_add(1, Ordering::Relaxed),
    };
}

/// Drains and returns the retained cache diagnostics since the last call.
pub fn take_retained_diag() -> RetainedDiag {
    RetainedDiag {
        hits: RET_HITS.swap(0, Ordering::Relaxed),
        miss_refreshing: RET_MISS_REFRESHING.swap(0, Ordering::Relaxed),
        miss_drag: RET_MISS_DRAG.swap(0, Ordering::Relaxed),
        miss_a11y: RET_MISS_A11Y.swap(0, Ordering::Relaxed),
        miss_dirty_subtree: RET_MISS_DIRTY_SUBTREE.swap(0, Ordering::Relaxed),
        miss_in_next_frame: RET_MISS_IN_NEXT_FRAME.swap(0, Ordering::Relaxed),
        miss_layer: RET_MISS_LAYER.swap(0, Ordering::Relaxed),
        miss_not_found: RET_MISS_NOT_FOUND.swap(0, Ordering::Relaxed),
        miss_deps: RET_MISS_DEPS.swap(0, Ordering::Relaxed),
        miss_offset: RET_MISS_OFFSET.swap(0, Ordering::Relaxed),
        miss_hover: RET_MISS_HOVER.swap(0, Ordering::Relaxed),
        miss_ctx_bounds: RET_MISS_CTX_BOUNDS.swap(0, Ordering::Relaxed),
        miss_ctx_other: RET_MISS_CTX_OTHER.swap(0, Ordering::Relaxed),
    }
}
