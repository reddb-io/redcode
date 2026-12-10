//! 1:1 port of `packages/session-ui/src/tools/shell-output.ts`.

use std::sync::{LazyLock, Mutex};

/// Same page size as the TUI shell output viewer; only this much recent output is retained and rendered.
pub const SHELL_OUTPUT_TAIL_BYTES: usize = 64 * 1024;

const PROGRESS_LIMIT: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProgressState {
    Partial,
    Complete,
    Missing,
}

#[derive(Clone, Debug)]
struct Progress {
    cursor: usize,
    output: String,
    state: ProgressState,
}

#[derive(Default)]
struct ProgressCache {
    entries: Vec<(String, Progress)>,
}

impl ProgressCache {
    fn get(&self, id: &str) -> Option<Progress> {
        self.entries
            .iter()
            .find(|(k, _)| k == id)
            .map(|(_, v)| v.clone())
    }

    fn remember(&mut self, id: &str, entry: Progress) {
        if let Some(pos) = self.entries.iter().position(|(k, _)| k == id) {
            self.entries.remove(pos);
        }
        self.entries.push((id.to_owned(), entry));
        if self.entries.len() > PROGRESS_LIMIT {
            self.entries.remove(0);
        }
    }
}

static PROGRESS: LazyLock<Mutex<ProgressCache>> =
    LazyLock::new(|| Mutex::new(ProgressCache::default()));

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellOutputPage {
    pub output: String,
    pub cursor: usize,
    pub size: usize,
    pub truncated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShellLoadError {
    NotFound,
    Other(String),
}

fn slice_tail_chars(text: &str, max_chars: usize) -> String {
    let char_count = text.chars().count();
    if char_count <= max_chars {
        return text.to_owned();
    }
    text.chars().skip(char_count - max_chars).collect()
}

/// Follower handle returned by `follow_shell_output` — supports manual poll ticks (1s while running)
/// and disposal, preserving per-shell LRU cursor/output progress across remounts.
pub struct ShellOutputFollower {
    id: String,
    directory: String,
    running: bool,
    cursor: usize,
    text: String,
    stopped: bool,
    disposed: bool,
}

impl ShellOutputFollower {
    pub fn should_poll(&self) -> bool {
        self.running && !self.stopped && !self.disposed
    }

    pub fn poll<L, O>(&mut self, load: &mut L, on_output: &mut O)
    where
        L: FnMut(&str, &str, usize) -> Result<ShellOutputPage, ShellLoadError>,
        O: FnMut(&str),
    {
        if self.stopped || self.disposed {
            return;
        }
        loop {
            match load(&self.id, &self.directory, self.cursor) {
                Err(ShellLoadError::NotFound) => {
                    if let Ok(mut cache) = PROGRESS.lock() {
                        cache.remember(
                            &self.id,
                            Progress {
                                cursor: self.cursor,
                                output: self.text.clone(),
                                state: ProgressState::Missing,
                            },
                        );
                    }
                    self.stopped = true;
                    break;
                }
                Err(ShellLoadError::Other(_)) => break,
                Ok(page) => {
                    if self.disposed {
                        break;
                    }
                    let advanced = page.cursor > self.cursor;
                    self.cursor = self.cursor.max(page.cursor);
                    let mut combined = self.text.clone();
                    combined.push_str(&page.output);
                    self.text = slice_tail_chars(&combined, SHELL_OUTPUT_TAIL_BYTES);
                    let complete = !self.running && self.cursor >= page.size;
                    if let Ok(mut cache) = PROGRESS.lock() {
                        cache.remember(
                            &self.id,
                            Progress {
                                cursor: self.cursor,
                                output: self.text.clone(),
                                state: if complete {
                                    ProgressState::Complete
                                } else {
                                    ProgressState::Partial
                                },
                            },
                        );
                    }
                    on_output(&self.text);
                    if self.running || complete || !advanced {
                        break;
                    }
                }
            }
        }
    }

    pub fn dispose(&mut self) {
        self.disposed = true;
    }
}

pub fn follow_shell_output<L, O>(
    id: impl Into<String>,
    directory: impl Into<String>,
    running: bool,
    mut load: L,
    mut on_output: O,
) -> ShellOutputFollower
where
    L: FnMut(&str, &str, usize) -> Result<ShellOutputPage, ShellLoadError>,
    O: FnMut(&str),
{
    let id = id.into();
    let directory = directory.into();

    let cached = PROGRESS.lock().ok().and_then(|mut cache| {
        let entry = cache.get(&id)?;
        cache.remember(&id, entry.clone());
        Some(entry)
    });

    if let Some(ref entry) = cached {
        on_output(&entry.output);
    }

    let skip = cached.as_ref().is_some_and(|entry| {
        entry.state == ProgressState::Missing
            || (entry.state == ProgressState::Complete && !running)
    });

    let mut follower = ShellOutputFollower {
        id,
        directory,
        running,
        cursor: cached.as_ref().map(|c| c.cursor).unwrap_or(0),
        text: cached.map(|c| c.output).unwrap_or_default(),
        stopped: skip,
        disposed: false,
    };

    if !skip {
        follower.poll(&mut load, &mut on_output);
    }

    follower
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn stops_polling_missing_shell_and_never_requests_it_again() {
        let cursors = RefCell::new(Vec::new());
        let mut load = |_id: &str, _dir: &str, cursor: usize| -> Result<ShellOutputPage, ShellLoadError> {
            cursors.borrow_mut().push(cursor);
            Err(ShellLoadError::NotFound)
        };

        let mut first = follow_shell_output("shell_missing", "/repo", true, &mut load, |_| {});
        assert_eq!(*cursors.borrow(), vec![0]);
        assert!(!first.should_poll());
        first.poll(&mut load, &mut |_| {});
        assert_eq!(*cursors.borrow(), vec![0]);

        first.dispose();
        let mut remounted = follow_shell_output("shell_missing", "/repo", true, &mut load, |_| {});
        assert!(!remounted.should_poll());
        remounted.poll(&mut load, &mut |_| {});
        remounted.dispose();
        assert_eq!(*cursors.borrow(), vec![0]);
    }

    #[test]
    fn polls_running_shell_and_resumes_from_cached_cursor_after_remount() {
        let text = RefCell::new("hello\n".to_owned());
        let cursors = RefCell::new(Vec::new());
        let outputs = RefCell::new(Vec::new());

        let mut load = |_id: &str, _dir: &str, cursor: usize| -> Result<ShellOutputPage, ShellLoadError> {
            cursors.borrow_mut().push(cursor);
            let full = text.borrow().clone();
            let output = full.get(cursor..).unwrap_or("").to_owned();
            let len = output.len();
            Ok(ShellOutputPage {
                output,
                cursor: cursor + len,
                size: full.len(),
                truncated: false,
            })
        };

        let mut on_output = |out: &str| {
            outputs.borrow_mut().push(out.to_owned());
        };

        let mut first = follow_shell_output("shell_live", "/repo", true, &mut load, &mut on_output);
        assert_eq!(outputs.borrow().last().map(String::as_str), Some("hello\n"));
        assert!(first.should_poll());

        text.borrow_mut().push_str("world\n");
        first.poll(&mut load, &mut on_output);
        assert_eq!(*cursors.borrow(), vec![0, 6]);
        assert_eq!(
            outputs.borrow().last().map(String::as_str),
            Some("hello\nworld\n")
        );

        first.dispose();
        text.borrow_mut().push_str("done\n");
        let mut second =
            follow_shell_output("shell_live", "/repo", true, &mut load, &mut on_output);
        assert_eq!(*cursors.borrow(), vec![0, 6, 12]);
        assert_eq!(
            outputs.borrow().last().map(String::as_str),
            Some("hello\nworld\ndone\n")
        );

        second.dispose();
        let mut exited =
            follow_shell_output("shell_live", "/repo", false, &mut load, &mut on_output);
        exited.dispose();
        assert_eq!(*cursors.borrow(), vec![0, 6, 12, 17]);

        outputs.borrow_mut().clear();
        let mut cached_only =
            follow_shell_output("shell_live", "/repo", false, &mut load, &mut on_output);
        cached_only.dispose();
        assert_eq!(*cursors.borrow(), vec![0, 6, 12, 17]);
        assert_eq!(*outputs.borrow(), vec!["hello\nworld\ndone\n".to_owned()]);

        // The running-shell inventory can arrive late; a complete shell believed to be live is re-read from its cursor.
        let mut reopened =
            follow_shell_output("shell_live", "/repo", true, &mut load, &mut on_output);
        reopened.dispose();
        assert_eq!(*cursors.borrow(), vec![0, 6, 12, 17, 17]);
    }

    #[test]
    fn keeps_only_most_recent_tail_of_large_output() {
        let full = format!("{}tail", "a".repeat(SHELL_OUTPUT_TAIL_BYTES));
        let cursors = RefCell::new(Vec::new());
        let outputs = RefCell::new(Vec::new());

        let mut load = |_id: &str, _dir: &str, cursor: usize| -> Result<ShellOutputPage, ShellLoadError> {
            cursors.borrow_mut().push(cursor);
            let end = (cursor + SHELL_OUTPUT_TAIL_BYTES).min(full.len());
            let output = full[cursor..end].to_owned();
            let len = output.len();
            Ok(ShellOutputPage {
                output,
                cursor: cursor + len,
                size: full.len(),
                truncated: false,
            })
        };

        let _ = follow_shell_output("shell_large", "/repo", false, &mut load, |out| {
            outputs.borrow_mut().push(out.to_owned());
        });

        assert_eq!(*cursors.borrow(), vec![0, SHELL_OUTPUT_TAIL_BYTES]);
        let last = outputs.borrow().last().cloned().unwrap();
        assert_eq!(last.len(), SHELL_OUTPUT_TAIL_BYTES);
        assert!(last.ends_with(&format!("{}tail", "a".repeat(8))));
    }
}
