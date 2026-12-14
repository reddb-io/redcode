//! Source locations belong to a verified worktree snapshot, never to rendered diff rows.
mod highlight;
mod live;
mod recovery;
mod symbols;
pub(crate) mod workspace;
use redcode_app::util::redact::contains_secret;
use redcode_client::client::ReviewSaveStatus;
use std::ops::Range;

pub(crate) fn source_path(file: &str) -> Option<String> {
    let path = file.replace('\\', "/");
    let path = path.strip_prefix("./").unwrap_or(&path);
    (!path.contains(|ch: char| ch == ':' || ch < ' ')
        && path.split('/').all(|part| !matches!(part, "" | "." | "..")))
    .then(|| path.to_owned())
}

fn uniform_endings(raw: &str) -> bool {
    !raw.contains("\r\n") || raw.matches('\r').count() == raw.matches('\n').count()
}

fn source_text(bytes: Vec<u8>) -> Option<(String, Arc<str>)> {
    if bytes.len() > 2 * 1024 * 1024 || bytes.contains(&0) {
        return None;
    }
    let raw = String::from_utf8(bytes).ok()?;
    let text = raw
        .strip_prefix('\u{feff}')
        .unwrap_or(&raw)
        .replace("\r\n", "\n");
    (!text.contains('\r') && !contains_secret(&text)).then(|| (text, raw.into()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
pub(crate) struct Lines {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug)]
pub(crate) struct Change {
    pub lines: Lines,
    pub bytes: Range<usize>,
    inverse: Option<(Range<usize>, String)>,
}

#[derive(Default, Debug)]
pub(crate) struct Navigation {
    pub changes: Vec<Change>,
    pub index: usize,
}

fn coordinates(value: &str) -> Option<(usize, usize)> {
    let (line, count) = value.split_once(',').unwrap_or((value, "1"));
    if ![line, count]
        .iter()
        .all(|s| s.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    Some((line.parse().ok()?, count.parse().ok()?))
}

// Verify both hunk counts and every row on the new side at its stated location.
// A deletion-side selection uses the file-only fallback, even if its line number exists.
pub(crate) fn navigate(text: &str, patch: &str, requested: Option<Lines>) -> Option<Navigation> {
    let mut rows = patch
        .trim_start_matches('\u{feff}')
        .lines()
        .skip_while(|row| !row.starts_with("@@ "))
        .peekable();
    rows.peek()?;
    let mut offset = 0;
    let lines: Vec<_> = text
        .split_terminator('\n')
        .map(|line| {
            let begin = offset;
            offset += line.len() + 1;
            (line, begin)
        })
        .collect();
    let mut changes: Vec<(Lines, Option<Vec<&str>>)> = Vec::new();
    let mut previous = 0;
    let mut index = requested.is_none().then_some(0);
    while let Some(header) = rows.next() {
        let (spec, suffix) = header.strip_prefix("@@ -")?.split_once(" @@")?;
        if !suffix.is_empty() && !suffix.starts_with(' ') {
            return None;
        }
        let (before, after) = spec.split_once(" +")?;
        let (_, expected_old) = coordinates(before)?;
        let (start, count) = coordinates(after)?;
        let end = start.checked_add(count)?;
        if count > 0 && (start <= previous || end - 1 > lines.len()) {
            return None;
        }
        let mut next = start;
        let mut old = 0;
        let mut adding = false;
        let mut removed = Vec::new();
        while let Some(row) = rows.next_if(|row| !row.starts_with("@@ ")) {
            if row == "\\ No newline at end of file" {
                continue;
            }
            if let Some(line) = row.strip_prefix('-') {
                removed.push(line);
                old += 1;
                adding = false;
                continue;
            }
            if !row.starts_with([' ', '+']) || lines.get(next.checked_sub(1)?)?.0 != &row[1..] {
                return None;
            }
            if row.starts_with(' ') {
                old += 1;
                removed.clear();
                adding = false;
            } else if adding {
                changes.last_mut()?.0.end = next;
            } else {
                changes.push((
                    Lines {
                        start: next,
                        end: next,
                    },
                    Some(std::mem::take(&mut removed)),
                ));
                adding = true;
            }
            next += 1;
        }
        if next != end || old != expected_old {
            return None;
        }
        if count > 0 {
            previous = end - 1;
        }
        if let Some(target) = requested
            && target.start >= start
            && target.end < end
        {
            let position = changes.partition_point(|(change, _)| change.end < target.start);
            if changes.get(position).map(|(change, _)| change) != Some(&target) {
                changes.insert(position, (target, None));
            }
            index = Some(position);
        }
    }
    let index = index?;
    let changes = changes
        .into_iter()
        .map(|(range, removed)| {
            let begin = lines[range.start - 1].1;
            let (last, offset) = lines[range.end - 1];
            let end = offset + last.len();
            let inverse = removed.map(|before| {
                let after = end + usize::from(before.is_empty() && end < text.len());
                (begin..after, before.join("\n"))
            });
            Change {
                lines: range,
                bytes: begin..end,
                inverse,
            }
        })
        .collect();
    Some(Navigation { changes, index })
}

use crate::{
    app::RedcodeDesktop,
    icons::{GhostMenuItem, RcIcon, ghost_icon_dropdown, icon_button},
    workbench_deep::ReviewDiffMode,
};
use reddb_design_system_gpui::{
    Appearance, ControlSize, TextRole,
    base::{Button, ButtonVariant, Text},
    gpui::{
        component::{
            diff::{DiffLineRange, DiffSide},
            input::{Editor, EditorState, InputEvent, Redo, Rope, TextDecorationCollection, Undo},
        },
        prelude::FluentBuilder as _,
        *,
    },
};
use std::sync::Arc;

pub(crate) struct Source {
    symbols: Option<symbols::Panel>,
    character: Option<usize>,
    key: DraftKey,
    live: Option<live::Live>,
    markers: Option<TextDecorationCollection>,
    standalone: bool,
    line: Option<usize>,
    original: Arc<str>,
    can_edit: bool,
    file: String,
    directory: String,
    session: Option<String>,
    generation: u64,
    mode: ReviewDiffMode,
    patch: Arc<str>,
    state: State,
}

type DraftKey = (String, String, Option<String>, String);
pub(crate) type Drafts = std::collections::HashMap<DraftKey, Draft>;

pub(crate) struct Draft {
    editor: Entity<EditorState>,
    markers: Option<TextDecorationCollection>,
    baseline: Rope,
    dirty: bool,
    _changes: Subscription,
    original: Arc<str>,
    status: DraftStatus,
    confirm: bool,
    disk: Option<DiskVersion>,
    kept: Option<String>,
    local: LocalCopy,
    checkpoint: Option<Rope>,
}

struct DiskVersion {
    original: Arc<str>,
    editor: Entity<EditorState>,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum LocalCopy {
    #[default]
    None,
    Busy,
    Current,
    Outdated,
    Failed,
}

impl Draft {
    fn compare(
        &mut self,
        disk: Option<(String, Arc<str>)>,
        file: &str,
        palette: crate::syntax::SyntaxPalette,
        window: &mut Window,
        cx: &mut Context<RedcodeDesktop>,
    ) {
        self.status = DraftStatus::Conflict;
        self.editor.update(cx, |state, cx| {
            state.set_soft_wrap(disk.is_some(), window, cx)
        });
        self.disk = disk.map(|(text, original)| DiskVersion {
            original,
            editor: cx.new(|cx| {
                let mut state = EditorState::new(window, cx)
                    .line_number(true)
                    .soft_wrap(true)
                    .default_value(text);
                highlight::install(&mut state, file, palette, cx);
                state
            }),
        });
    }

    fn busy(&self) -> bool {
        self.status == DraftStatus::Saving || self.local == LocalCopy::Busy
    }
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum DraftStatus {
    Editing,
    Saving,
    Conflict,
    SavedWithCopy,
    Failed,
}

enum State {
    Loading,
    Failed,
    Ready(Entity<EditorState>, Navigation),
}

impl Source {
    fn current(&self, app: &RedcodeDesktop, cx: &App) -> bool {
        self.generation == app.generation
            && self.mode == app.review_diff_mode
            && self.session == app.selected_session_id
            && self.directory == app.active_directory(cx)
            && self.key.0 == app.client.endpoint().url
            && (self.standalone
                || app.review_drafts.contains_key(&self.key)
                || app.active_session.diffs.iter().any(|d| {
                    d.file == self.file && d.status != "deleted" && d.patch == &*self.patch
                }))
    }
}

impl RedcodeDesktop {
    fn draft_key(&self, directory: &str, path: &str) -> DraftKey {
        (
            self.client.endpoint().url.clone(),
            directory.to_owned(),
            self.selected_session_id.clone(),
            path.to_owned(),
        )
    }

    pub(crate) fn has_review_draft(&self, file: &str, cx: &App) -> bool {
        !self.review_drafts.is_empty()
            && source_path(file).is_some_and(|path| {
                self.review_drafts
                    .contains_key(&self.draft_key(&self.active_directory(cx), &path))
            })
    }

    pub(crate) fn reset_review(&mut self) {
        self.editor_workspace = Default::default();
        self.review_epoch = self.review_epoch.wrapping_add(1);
        self.review_source = None;
        self.review_pending_range = None;
        self.review_diff_mode = ReviewDiffMode::LastTurn;
    }

    pub(crate) fn open_review_source(
        &mut self,
        file: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_editor_file(file, None, None, window, cx);
    }

    fn open_editor_file(
        &mut self,
        file: &str,
        line: Option<usize>,
        character: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let diff = self
            .active_session
            .diffs
            .iter()
            .find(|d| d.file == file && d.status != "deleted");
        let Some(path) = source_path(file) else {
            return;
        };
        let directory = self.active_directory(cx);
        if directory.is_empty() {
            return;
        }
        let selected = self.review_diff_state.read(cx).selected_lines();
        let selection = self
            .review_pending_range
            .as_ref()
            .into_iter()
            .chain(selected.as_ref())
            .find(|range| source_path(range.path()).as_ref() == Some(&path));
        let original = selection.is_some_and(|range| {
            range.side() == DiffSide::Original || range.end_side() == DiffSide::Original
        });
        let requested = selection.map(|range| Lines {
            start: range.start().min(range.end()),
            end: range.start().max(range.end()),
        });
        let patch: Arc<str> = Arc::from(diff.map(|d| d.patch.as_str()).unwrap_or_default());
        let key = self.draft_key(&directory, &path);
        self.editor_workspace.remember(&key);
        let draft = self.review_drafts.get(&key);
        let recovery = recovery::Store::local(&key, self.client.is_loopback());
        self.review_source = Some(Source {
            symbols: None,
            character,
            key,
            live: None,
            markers: draft.and_then(|d| d.markers.clone()),
            standalone: diff.is_none(),
            line,
            original: draft.map(|d| d.original.clone()).unwrap_or_default(),
            can_edit: draft.is_some(),
            file: file.to_owned(),
            directory: directory.clone(),
            session: self.selected_session_id.clone(),
            generation: self.generation,
            mode: self.review_diff_mode,
            patch: patch.clone(),
            state: draft
                .map(|d| State::Ready(d.editor.clone(), Navigation::default()))
                .unwrap_or(State::Loading),
        });
        self.notify_workbench(cx);
        if let Some(draft) = draft {
            if let Some(markers) = &draft.markers {
                markers.clear(cx);
            }
            if let Some(line) = line {
                draft.editor.update(cx, |editor, cx| {
                    symbols::jump(editor, line, character, window, cx)
                });
            }
            return;
        }
        let client = self.client.clone();
        let data = patch.clone();
        let task = self.runtime.spawn(async move {
            let bytes = client.review_source(&directory, &path).await.ok().flatten();
            tokio::task::spawn_blocking(move || {
                let disk = bytes.and_then(source_text);
                if let Some(copy) = recovery.and_then(|store| store.read()) {
                    let (text, raw) = source_text(copy.original.as_bytes().to_vec())?;
                    return Some((text, Navigation::default(), raw, true, Some((copy, disk))));
                }
                let (text, raw) = disk?;
                let can_edit = uniform_endings(&raw);
                let navigation = if original || line.is_some() {
                    Navigation::default()
                } else {
                    navigate(&text, &data, requested).unwrap_or_default()
                };
                Some((text, navigation, raw, can_edit, None))
            })
            .await
            .ok()?
        });
        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await.ok().flatten();
            let _ = owner.update_in(cx, |app, window, cx| {
                let Some(source) = &app.review_source else {
                    return;
                };
                if !Arc::ptr_eq(&source.patch, &patch) || !source.current(app, cx) {
                    return;
                }
                let file = source.file.clone();
                let key = source.key.clone();
                let palette = crate::syntax::SyntaxPalette::from_appearance(&app.skin);
                let mut restored = None;
                let state = if let Some((text, nav, original, can_edit, copy)) = result {
                    restored = copy;
                    if let Some(source) = &mut app.review_source {
                        source.original = original;
                        source.can_edit = can_edit;
                    }
                    let editor = cx.new(|cx| {
                        let mut state = EditorState::new(window, cx)
                            .line_number(true)
                            .soft_wrap(false)
                            .default_value(text);
                        highlight::install(&mut state, &file, palette, cx);
                        if let Some(line) = line {
                            symbols::jump(&mut state, line, character, window, cx);
                        } else if let Some(change) = nav.changes.get(nav.index) {
                            state.set_selected_range(change.bytes.clone(), cx);
                        }
                        state
                    });
                    symbols::install(app, &editor, &key, cx);
                    State::Ready(editor, nav)
                } else {
                    State::Failed
                };
                if let Some(source) = &mut app.review_source {
                    if let State::Ready(editor, _) = &state {
                        source.markers = Some(editor.update(cx, |state, cx| {
                            state.create_decorations_collection(Vec::new(), cx)
                        }));
                    }
                    source.state = state;
                }
                if let Some((copy, disk)) = restored {
                    app.edit_source(false, window, cx);
                    if let Some(source) = &app.review_source
                        && let Some(draft) = app.review_drafts.get_mut(&source.key)
                    {
                        draft.editor.update(cx, |state, cx| {
                            state.set_value(copy.text, window, cx);
                            if let Some(line) = line {
                                symbols::jump(state, line, character, window, cx);
                            }
                        });
                        draft.dirty = draft.editor.read(cx).text() != &draft.baseline;
                        draft.kept = Some(copy.id);
                        draft.checkpoint = Some(draft.editor.read(cx).text().clone());
                        draft.local = LocalCopy::Current;
                        if disk.as_ref().is_none_or(|(_, raw)| *raw != draft.original) {
                            draft.compare(disk, &file, palette, window, cx);
                        }
                    }
                }
                app.notify_workbench(cx);
            });
        })
        .detach();
    }

    fn subscribe_draft(
        key: DraftKey,
        editor: &Entity<EditorState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Subscription {
        cx.subscribe_in(
            editor,
            window,
            move |app, editor, event: &InputEvent, window, cx| {
                if !matches!(event, InputEvent::Change) {
                    return;
                }
                editor.update(cx, |state, cx| state.clear_hover_state(cx));
                if let Some(source) = &mut app.review_source
                    && source.key == key
                    && source.symbols.take().is_some()
                {
                    app.notify_workbench(cx);
                }
                let Some(draft) = app.review_drafts.get_mut(&key) else {
                    return;
                };
                let dirty = editor.read(cx).text() != &draft.baseline;
                let changed = draft.local == LocalCopy::Current
                    && draft.checkpoint.as_ref() != Some(editor.read(cx).text());
                if dirty != draft.dirty || draft.confirm || changed {
                    if changed {
                        draft.checkpoint = None;
                        draft.local = LocalCopy::Outdated;
                    }
                    draft.confirm = false;
                    draft.dirty = dirty;
                    app.notify_workbench(cx);
                }
                if app
                    .review_source
                    .as_ref()
                    .is_some_and(|source| source.key == key && source.live.is_some())
                {
                    app.schedule_live(window, cx);
                }
            },
        )
    }

    fn edit_source(&mut self, revert: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(source) = &self.review_source else {
            return;
        };
        if !source.current(self, cx)
            || self.review_drafts.contains_key(&source.key)
            || !source.can_edit
        {
            return;
        }
        let State::Ready(editor, nav) = &source.state else {
            return;
        };
        // A rope snapshot shares the original buffer. Only materialize the full
        // edited string when saving or copying, never on each keystroke.
        let baseline = editor.read(cx).text().clone();
        let key = source.key.clone();
        let changes = Self::subscribe_draft(key, editor, window, cx);
        editor.update(cx, |state, cx| {
            state.set_readonly(false, cx);
            state.focus(window, cx);
            if revert
                && let Some((range, old)) =
                    nav.changes.get(nav.index).and_then(|c| c.inverse.as_ref())
            {
                state.set_selected_range(range.clone(), cx);
                state.replace(old.clone(), window, cx);
            }
        });
        self.review_drafts.insert(
            source.key.clone(),
            Draft {
                editor: editor.clone(),
                markers: source.markers.clone(),
                dirty: editor.read(cx).text() != &baseline,
                baseline,
                _changes: changes,
                original: source.original.clone(),
                status: DraftStatus::Editing,
                confirm: false,
                disk: None,
                kept: None,
                local: LocalCopy::None,
                checkpoint: None,
            },
        );
        self.notify_workbench(cx);
    }

    fn save_source(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(source) = &self.review_source else {
            return;
        };
        if !source.current(self, cx) {
            return;
        }
        let key = source.key.clone();
        let Some(draft) = self.review_drafts.get_mut(&key) else {
            return;
        };
        if !draft.dirty || draft.busy() || draft.status == DraftStatus::Conflict || draft.confirm {
            return;
        }
        let text = draft.editor.read(cx).text().to_string();
        let original = draft.original.clone();
        let editor = draft.editor.clone();
        let path = key.3.clone();
        let directory = key.1.clone();
        let client = self.client.clone();
        let kept = draft.kept.clone();
        let store = recovery::Store::local(&key, self.client.is_loopback());
        draft.status = DraftStatus::Saving;
        editor.update(cx, |state, cx| state.set_readonly(true, cx));
        self.notify_workbench(cx);
        let submit = self.runtime.spawn(async move {
            let status = client
                .save_review(&directory, &path, &original, &text)
                .await
                .ok();
            let disk = if status == Some(ReviewSaveStatus::Conflict) {
                client
                    .review_source(&directory, &path)
                    .await
                    .ok()
                    .flatten()
                    .and_then(source_text)
            } else {
                None
            };
            let cleared = if status == Some(ReviewSaveStatus::Saved)
                && let (Some(store), Some(id)) = (store, kept)
            {
                tokio::task::spawn_blocking(move || store.remove(&id))
                    .await
                    .is_ok_and(|r| r.is_ok())
            } else {
                true
            };
            (status, disk, cleared)
        });
        cx.spawn_in(window, async move |owner, cx| {
            let (status, disk, cleared) = submit.await.unwrap_or_default();
            let _ = owner.update_in(cx, |app, window, cx| {
                let Some(draft) = app.review_drafts.get_mut(&key) else {
                    return;
                };
                if draft.editor != editor {
                    return;
                }
                if status == Some(ReviewSaveStatus::Saved) && cleared {
                    app.review_drafts.remove(&key);
                    if let Some(current) = &app.review_source
                        && current.key == key
                    {
                        let file = current.file.clone();
                        app.review_source = None;
                        app.review_pending_range = None;
                        app.open_review_source(&file, window, cx);
                        app.refresh_review(window, cx);
                    }
                } else {
                    if status == Some(ReviewSaveStatus::Conflict) {
                        draft.compare(
                            disk,
                            &key.3,
                            crate::syntax::SyntaxPalette::from_appearance(&app.skin),
                            window,
                            cx,
                        );
                    } else if status == Some(ReviewSaveStatus::Saved) {
                        draft.status = DraftStatus::SavedWithCopy;
                    } else {
                        draft.status = DraftStatus::Failed;
                    }
                    editor.update(cx, |state, cx| state.set_readonly(false, cx));
                }
                app.notify_workbench(cx);
            });
        })
        .detach();
    }

    fn use_disk_base(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(source) = &self.review_source else {
            return;
        };
        if !source.current(self, cx) {
            return;
        }
        let Some(draft) = self.review_drafts.get_mut(&source.key) else {
            return;
        };
        if draft.busy()
            || draft.confirm
            || !draft
                .disk
                .as_ref()
                .is_some_and(|d| uniform_endings(&d.original))
        {
            return;
        }
        let Some(disk) = draft.disk.take() else {
            return;
        };
        draft.original = disk.original;
        draft.baseline = disk.editor.read(cx).text().clone();
        draft.dirty = draft.editor.read(cx).text() != &draft.baseline;
        draft.status = DraftStatus::Editing;
        draft
            .editor
            .update(cx, |state, cx| state.set_soft_wrap(false, window, cx));
        if draft.kept.is_some() {
            draft.local = LocalCopy::Outdated;
            draft.checkpoint = None;
        }
        self.notify_workbench(cx);
    }

    fn local_copy(&mut self, discard: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(source) = &self.review_source else {
            return;
        };
        if !source.current(self, cx) {
            return;
        }
        let key = source.key.clone();
        let file = source.file.clone();
        let Some(draft) = self.review_drafts.get_mut(&key) else {
            return;
        };
        if draft.busy() || discard != draft.confirm {
            return;
        }
        if discard && draft.kept.is_none() {
            self.review_drafts.remove(&key);
            self.review_source = None;
            self.open_review_source(&file, window, cx);
            self.notify_workbench(cx);
            return;
        }
        let Some(store) = recovery::Store::local(&key, self.client.is_loopback()) else {
            draft.local = LocalCopy::Failed;
            self.notify_workbench(cx);
            return;
        };
        let editor = draft.editor.clone();
        let previous = draft.kept.clone();
        let original = draft.original.clone();
        let text = editor.read(cx).text().clone();
        draft.local = LocalCopy::Busy;
        draft.confirm = false;
        editor.update(cx, |state, cx| state.set_readonly(true, cx));
        self.notify_workbench(cx);
        let task = self.runtime.spawn_blocking(move || {
            if discard {
                return store.remove(previous.as_deref()?).ok().map(|_| None);
            }
            store
                .keep(original.to_string(), text.to_string(), previous.as_deref())
                .ok()
                .map(Some)
        });
        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await.ok().flatten();
            let _ = owner.update_in(cx, |app, window, cx| {
                let Some(draft) = app.review_drafts.get_mut(&key) else {
                    return;
                };
                if draft.editor != editor {
                    return;
                }
                editor.update(cx, |state, cx| state.set_readonly(false, cx));
                match result {
                    Some(None) => {
                        app.review_drafts.remove(&key);
                        if app.review_source.as_ref().is_some_and(|src| src.key == key) {
                            app.review_source = None;
                            app.open_review_source(&file, window, cx);
                        }
                    }
                    Some(Some(id)) => {
                        draft.local = LocalCopy::Current;
                        draft.kept = Some(id);
                        draft.checkpoint = Some(editor.read(cx).text().clone());
                    }
                    None => draft.local = LocalCopy::Failed,
                }
                app.notify_workbench(cx);
            });
        })
        .detach();
    }

    fn move_review_file(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(source) = &self.review_source else {
            return;
        };
        if !source.current(self, cx) || self.review_drafts.get(&source.key).is_some_and(Draft::busy)
        {
            return;
        }
        let files: Vec<_> = self
            .active_session
            .diffs
            .iter()
            .filter(|diff| diff.status != "deleted" && source_path(&diff.file).is_some())
            .map(|diff| &diff.file)
            .collect();
        let Some(index) = files.iter().position(|file| **file == source.file) else {
            return;
        };
        if files.len() < 2 {
            return;
        }
        let next = if forward {
            (index + 1) % files.len()
        } else {
            (index + files.len() - 1) % files.len()
        };
        let file = files[next].clone();
        if self
            .review_drafts
            .get(&source.key)
            .is_some_and(|d| !d.dirty && d.kept.is_none())
        {
            self.review_drafts.remove(&source.key);
        }
        self.active_session.selected_diff_file = Some(file.clone());
        self.review_pending_range = None;
        self.open_review_source(&file, window, cx);
    }

    fn draft_toolbar(
        &self,
        draft: &Draft,
        source: &Source,
        a: &Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let status = match draft.status {
            DraftStatus::Editing if !draft.dirty => "No unsaved changes",
            DraftStatus::Editing => "Unsaved draft in this window",
            DraftStatus::Saving => "Saving…",
            DraftStatus::SavedWithCopy => {
                "File saved. Could not remove the local copy. Retry Save to clean up."
            }
            DraftStatus::Conflict if draft.disk.is_none() => {
                "The file changed on disk. No readable comparison is available. Your draft is intact."
            }
            DraftStatus::Conflict => {
                "The file changed on disk. Use disk as base keeps your draft. Save will replace the version shown."
            }
            DraftStatus::Failed => "Could not save this file. Your draft is intact.",
        };
        let key = source.key.clone();
        let file = source.file.clone();
        let mut row = div().flex().items_center().flex_wrap().gap(px(4.));
        if draft.local == LocalCopy::Busy {
            row = row.child(Text::new(a, "Updating local copy…").role(TextRole::Caption));
        } else if draft.confirm {
            let other = key.clone();
            row = row
                .child(
                    Button::new(a, "review-confirm", "Discard edits?")
                        .size(ControlSize::Sm)
                        .on_click(
                            cx.listener(|app, _, window, cx| app.local_copy(true, window, cx)),
                        ),
                )
                .child(
                    Button::new(a, "review-cancel", "Cancel")
                        .size(ControlSize::Sm)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(move |app, _, _, cx| {
                            if let Some(d) = app.review_drafts.get_mut(&other) {
                                d.confirm = false;
                            }
                            app.notify_workbench(cx);
                        })),
                );
        } else if draft.status != DraftStatus::Saving {
            if draft.status != DraftStatus::Conflict {
                row = row.child(
                    Button::new(a, "review-save", "Save")
                        .size(ControlSize::Sm)
                        .disabled(!draft.dirty)
                        .on_click(cx.listener(|app, _, window, cx| app.save_source(window, cx))),
                );
            } else if let Some(disk) = &draft.disk {
                row = row.child(
                    Button::new(a, "review-use-base", "Use disk as base")
                        .size(ControlSize::Sm)
                        .disabled(!uniform_endings(&disk.original))
                        .on_click(cx.listener(|app, _, window, cx| app.use_disk_base(window, cx))),
                );
            }
            if self.client.is_loopback() && self.selected_session_id.is_some() {
                row = row.child(
                    Button::new(
                        a,
                        "review-keep",
                        if draft.local == LocalCopy::Current {
                            "Kept locally"
                        } else {
                            "Keep locally"
                        },
                    )
                    .size(ControlSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .disabled(!draft.dirty || draft.local == LocalCopy::Current)
                    .on_click(cx.listener(|app, _, window, cx| app.local_copy(false, window, cx))),
                );
            }
            for (id, label, redo) in [
                ("review-undo", "Undo", false),
                ("review-redo", "Redo", true),
            ] {
                let editor = draft.editor.clone();
                row = row.child(
                    Button::new(a, id, label)
                        .size(ControlSize::Sm)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(move |_, _, window, cx| {
                            editor.update(cx, |state, cx| state.focus(window, cx));
                            if redo {
                                window.dispatch_action(Box::new(Redo), cx);
                            } else {
                                window.dispatch_action(Box::new(Undo), cx);
                            }
                        })),
                );
            }
            let editor = draft.editor.clone();
            row = row
                .child(
                    Button::new(a, "review-copy", "Copy draft")
                        .size(ControlSize::Sm)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(
                                editor.read(cx).text().to_string(),
                            ));
                        })),
                )
                .child(
                    Button::new(
                        a,
                        "review-discard",
                        if draft.dirty || draft.kept.is_some() {
                            "Discard"
                        } else {
                            "Done"
                        },
                    )
                    .size(ControlSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(move |app, _, window, cx| {
                        if let Some(d) = app.review_drafts.get_mut(&key) {
                            if d.dirty || d.kept.is_some() {
                                d.confirm = true;
                            } else {
                                app.review_drafts.remove(&key);
                                app.review_source = None;
                                app.open_review_source(&file, window, cx);
                            }
                        }
                        app.notify_workbench(cx);
                    })),
                );
        }
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(row)
            .child(Text::new(a, status).role(TextRole::Caption))
            .when(
                draft.local == LocalCopy::Failed
                    || draft.local == LocalCopy::Outdated
                    || draft.local == LocalCopy::Current,
                |body| {
                    body.child(
                        Text::new(
                            a,
                            match draft.local {
                                LocalCopy::Failed => {
                                    "Could not update the local copy. Your draft is intact."
                                }
                                LocalCopy::Current => "Local copy available after restart.",
                                _ => "Local copy is older than this draft.",
                            },
                        )
                        .role(TextRole::Caption),
                    )
                },
            )
            .into_any_element()
    }

    fn comment_on_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(source) = &self.review_source else {
            return;
        };
        if !source.current(self, cx) {
            return;
        }
        let State::Ready(_, nav) = &source.state else {
            return;
        };
        let Some(change) = nav.changes.get(nav.index) else {
            return;
        };
        let range = DiffLineRange::new(
            source.file.clone(),
            DiffSide::Modified,
            change.lines.start,
            change.lines.end,
        );
        self.review_diff_state.update(cx, |state, cx| {
            state.set_selected_lines(Some(range.clone()), cx);
            state.scroll_to_line(
                reddb_design_system_gpui::gpui::component::diff::DiffLinePosition::new(
                    range.path().clone(),
                    DiffSide::Modified,
                    range.start(),
                ),
                cx,
            );
        });
        self.review_source = None;
        self.review_pending_range = Some(range);
        self.editing_review_comment_id = None;
        window.focus(&self.review_comment_input.read(cx).focus_handle(cx), cx);
        self.notify_workbench(cx);
    }

    fn move_review_change(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Source {
            state: State::Ready(editor, nav),
            ..
        }) = &mut self.review_source
        else {
            return;
        };
        let len = nav.changes.len();
        if len == 0 {
            return;
        }
        nav.index = (nav.index + if forward { 1 } else { len - 1 }) % len;
        editor.update(cx, |state, cx| {
            state.focus(window, cx);
            state.set_selected_range(nav.changes[nav.index].bytes.clone(), cx);
        });
        self.notify_workbench(cx);
    }

    pub(crate) fn render_review_source(
        &self,
        a: &Appearance,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let source = self.review_source.as_ref()?;
        let draft = self.review_drafts.get(&source.key);
        let busy = draft.is_some_and(Draft::busy);
        let mut bar = div().flex().items_center().gap(px(6.)).flex_none().child(
            Button::new(a, "review-back", "Back to review")
                .disabled(busy)
                .variant(ButtonVariant::Secondary)
                .size(ControlSize::Sm)
                .on_click(cx.listener(|app, _, _, cx| {
                    if let Some(source) = &app.review_source
                        && let Some(draft) = app.review_drafts.get(&source.key)
                    {
                        if draft.busy() {
                            return;
                        }
                        if !draft.dirty && draft.kept.is_none() {
                            app.review_drafts.remove(&source.key);
                        }
                    }
                    app.review_source = None;
                    app.notify_workbench(cx);
                })),
        );
        let mut body = div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(6.))
            .p(px(8.))
            .overflow_hidden();
        if !source.current(self, cx) {
            return Some(
                body.child(bar)
                    .child(Text::new(a, "Review changed. Reopen the source."))
                    .into_any_element(),
            );
        }
        let file = source.file.clone();
        let line = source.line;
        let character = source.character;
        bar = bar
            .child(
                div().flex_1().min_w_0().overflow_hidden().child(
                    Text::new(a, crate::state::directory_basename(&file)).role(TextRole::Code),
                ),
            )
            .child(
                Text::new(
                    a,
                    if draft.is_some() {
                        "Draft"
                    } else {
                        "Read-only"
                    },
                )
                .role(TextRole::Caption)
                .muted(true),
            )
            .when(draft.is_none(), |row| {
                row.child(icon_button(
                    a,
                    "review-reload",
                    RcIcon::Refresh,
                    "Reload source",
                    false,
                    false,
                    cx.listener(move |app, _, window, cx| {
                        app.open_editor_file(&file, line, character, window, cx);
                    }),
                ))
            });
        if draft.is_none()
            && self.client.is_loopback()
            && let Some(path) = source_path(&source.file)
            && std::path::Path::new(&source.directory).is_absolute()
            && matches!(source.state, State::Ready(..))
        {
            let target = std::path::Path::new(&source.directory).join(path);
            let menus = [("vscode", "VS Code"), ("cursor", "Cursor"), ("zed", "Zed")]
                .into_iter()
                .map(|(id, label)| {
                    let weak = cx.entity().downgrade();
                    let path = target.to_string_lossy().into_owned();
                    GhostMenuItem::new(label, move |_, cx| {
                        let _ = weak.update(cx, |app, cx| app.open_path_in_app(id, &path, cx));
                    })
                })
                .collect();
            bar = bar.child(ghost_icon_dropdown(
                a,
                "review-source-ide",
                RcIcon::FileCode,
                "Open file in IDE",
                Anchor::TopRight,
                menus,
            ));
        }
        body = body.child(bar);
        if let Some(line) = source.line {
            let label = if draft.is_some_and(|d| d.dirty) {
                format!("Saved file · L{line} · Draft lines may differ")
            } else {
                format!("Saved file · L{line}")
            };
            body = body.child(Text::new(a, label).role(TextRole::Caption));
        }
        let mut count = 0;
        let mut position = 0;
        for diff in &self.active_session.diffs {
            if diff.status != "deleted" && source_path(&diff.file).is_some() {
                count += 1;
                if diff.file == source.file {
                    position = count;
                }
            }
        }
        if count > 1 && position > 0 {
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(
                        Button::new(a, "review-prev-source", "Previous file")
                            .size(ControlSize::Sm)
                            .variant(ButtonVariant::Ghost)
                            .disabled(busy)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.move_review_file(false, window, cx)
                            })),
                    )
                    .child(Text::new(a, format!("{position} / {count}")).role(TextRole::Caption))
                    .child(
                        Button::new(a, "review-next-source", "Next file")
                            .size(ControlSize::Sm)
                            .variant(ButtonVariant::Ghost)
                            .disabled(busy)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.move_review_file(true, window, cx)
                            })),
                    ),
            );
        }
        let State::Ready(editor, nav) = &source.state else {
            let message = if matches!(source.state, State::Loading) {
                "Loading source…"
            } else {
                "Source unavailable. Only readable UTF-8 text up to 2 MiB without detected secrets can be shown."
            };
            return Some(
                body.child(Text::new(a, message).role(TextRole::Caption))
                    .into_any_element(),
            );
        };
        if let Some(draft) = draft {
            body = body.child(self.draft_toolbar(draft, source, a, cx));
        } else if let Some(change) = nav.changes.get(nav.index) {
            let lines = change.lines;
            let label = if lines.start == lines.end {
                format!("L{}", lines.start)
            } else {
                format!("L{}–{}", lines.start, lines.end)
            };
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .flex_none()
                    .child(icon_button(
                        a,
                        "review-source-prev",
                        RcIcon::ArrowLeft,
                        "Previous change",
                        false,
                        nav.changes.len() < 2,
                        cx.listener(|app, _, window, cx| app.move_review_change(false, window, cx)),
                    ))
                    .child(
                        Text::new(
                            a,
                            format!("{} / {} · {label}", nav.index + 1, nav.changes.len()),
                        )
                        .role(TextRole::Caption),
                    )
                    .child(icon_button(
                        a,
                        "review-source-next",
                        RcIcon::ArrowRight,
                        "Next change",
                        false,
                        nav.changes.len() < 2,
                        cx.listener(|app, _, window, cx| app.move_review_change(true, window, cx)),
                    ))
                    .child(
                        Button::new(a, "review-source-comment", "Comment")
                            .size(ControlSize::Sm)
                            .variant(ButtonVariant::Ghost)
                            .on_click(
                                cx.listener(|app, _, window, cx| app.comment_on_change(window, cx)),
                            ),
                    )
                    .when(source.can_edit && change.inverse.is_some(), |row| {
                        row.child(
                            Button::new(a, "review-revert", "Revert in draft")
                                .size(ControlSize::Sm)
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(|app, _, window, cx| {
                                    app.edit_source(true, window, cx)
                                })),
                        )
                    })
                    .flex_wrap(),
            );
        } else if !source.standalone && source.line.is_none() {
            body = body.child(
                Text::new(
                    a,
                    "No verified current lines. Showing the file without a highlight.",
                )
                .role(TextRole::Caption),
            );
        }
        if draft.is_none() && source.can_edit {
            body = body.child(
                div().flex().child(
                    Button::new(a, "review-edit", "Edit")
                        .size(ControlSize::Sm)
                        .variant(ButtonVariant::Secondary)
                        .on_click(
                            cx.listener(|app, _, window, cx| app.edit_source(false, window, cx)),
                        ),
                ),
            );
        }
        if self.client.is_loopback() {
            body = body
                .child(self.render_symbols(source, a, cx))
                .child(self.render_live(source, a, cx));
        }
        Some(
            body.when(draft.is_some() || self.client.is_loopback(), |body| {
                body.on_key_down(cx.listener(|app, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" && app.symbol_key(event, window, cx) {
                        cx.stop_propagation();
                        return;
                    }
                    let keys = event.keystroke.modifiers;
                    let save = if cfg!(target_os = "macos") {
                        keys.platform
                    } else {
                        keys.control
                    };
                    if save && !keys.alt && !keys.shift && event.keystroke.key == "s" {
                        cx.stop_propagation();
                        app.save_source(window, cx);
                    }
                }))
            })
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .when_some(draft.and_then(|d| d.disk.as_ref()), |row, disk| {
                        row.child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .h_full()
                                .child(Text::new(a, "On disk").role(TextRole::Caption))
                                .child(
                                    div().flex_1().min_h_0().overflow_hidden().child(
                                        Editor::new(&disk.editor)
                                            .readonly(true)
                                            .aria_label("On disk")
                                            .h(relative(1.)),
                                    ),
                                ),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .when(draft.is_some_and(|d| d.disk.is_some()), |col| {
                                col.child(Text::new(a, "Your draft").role(TextRole::Caption))
                            })
                            .when(self.client.is_loopback(), |col| {
                                col.capture_key_down(cx.listener(
                                    |app, event: &KeyDownEvent, window, cx| {
                                        if app.symbol_key(event, window, cx) {
                                            cx.stop_propagation();
                                        }
                                    },
                                ))
                                .on_action(cx.listener(
                                    |app, _: &crate::NavigateBack, window, cx| {
                                        app.symbol_history(false, window, cx);
                                    },
                                ))
                                .on_action(cx.listener(
                                    |app, _: &crate::NavigateForward, window, cx| {
                                        app.symbol_history(true, window, cx);
                                    },
                                ))
                            })
                            .child(
                                div().flex_1().min_h_0().overflow_hidden().child(
                                    Editor::new(editor)
                                        .readonly(draft.is_none() || busy)
                                        .aria_label("Review source")
                                        .h(relative(1.)),
                                ),
                            ),
                    ),
            )
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Lines, State, navigate, source_path, source_text};
    use reddb_design_system_gpui::gpui::test::TestWindowExt as _;

    #[test]
    fn workbench_recovers_only_the_kept_file_after_reopening() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::time::{Duration, Instant};
        let (mut app, handle, entity) = crate::tests_headless::open_headless_desktop();
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint =
            redcode_client::Endpoint::new(format!("http://{}", server.local_addr().unwrap()), None);
        let reads = std::thread::spawn(move || {
            for (path, content) in [
                ("a.rs", "after\r\n"),
                ("b.rs", "second\n"),
                ("a.rs", "external\r\n"),
                ("a.rs", "external\r\n"),
            ] {
                let (mut conn, _) = server.accept().unwrap();
                conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let mut bytes = [0u8; 8192];
                let size = conn.read(&mut bytes).unwrap();
                assert!(
                    String::from_utf8_lossy(&bytes[..size])
                        .starts_with(&format!("GET /api/fs/read/{path}?"))
                );
                write!(
                    conn,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{content}",
                    content.len()
                )
                .unwrap();
            }
        });
        let update = |app: &mut reddb_design_system_gpui::gpui::HeadlessAppContext,
                      action: fn(
            &mut super::RedcodeDesktop,
            &mut super::Window,
            &mut super::Context<super::RedcodeDesktop>,
        )| {
            app.update_window(handle, |_, window, cx| {
                entity.update(cx, |desktop, cx| action(desktop, window, cx));
                window.render_frame(cx);
            })
            .unwrap()
        };
        let wait = |app: &mut reddb_design_system_gpui::gpui::HeadlessAppContext| {
            let until = Instant::now() + Duration::from_secs(15);
            loop {
                app.run_until_parked();
                if app.update(|cx| {
                    let desktop = entity.read(cx);
                    let source = desktop.review_source.as_ref().unwrap();
                    assert!(!matches!(source.state, State::Failed));
                    matches!(source.state, State::Ready(..))
                        && !desktop.review_drafts.values().any(super::Draft::busy)
                }) {
                    break;
                }
                assert!(Instant::now() < until, "review request timed out");
                std::thread::yield_now();
            }
        };
        app.update_window(handle, |_, window, cx| {
            entity.update(cx, |desktop, cx| {
                desktop.client = redcode_client::RedcodeClient::new(endpoint);
                desktop.inspector_tab = crate::state::InspectorTab::Review;
                desktop.goal_dialog_open = false;
                let mut diff = desktop.active_session.diffs[0].clone();
                diff.file = "a.rs".to_owned();
                diff.patch = "@@ -1 +1 @@\n-before\n+after\n".to_owned();
                desktop.active_session.diffs = vec![
                    diff.clone(),
                    redcode_client::FileDiffInfo {
                        file: "b.rs".into(),
                        ..diff
                    },
                ];
                desktop.open_review_source("a.rs", window, cx);
            });
        })
        .unwrap();
        wait(&mut app);
        update(&mut app, |desktop, window, cx| {
            desktop.edit_source(true, window, cx);
            desktop.local_copy(false, window, cx);
        });
        wait(&mut app);
        update(&mut app, |desktop, window, cx| {
            assert!(
                desktop.review_drafts.values().next().unwrap().local == super::LocalCopy::Current
            );
            desktop.move_review_file(true, window, cx);
        });
        wait(&mut app);
        update(&mut app, |desktop, window, cx| {
            assert_eq!(desktop.review_source.as_ref().unwrap().file, "b.rs");
            assert!(!desktop.has_review_draft("b.rs", cx));
            desktop.move_review_file(false, window, cx);
            assert_eq!(desktop.review_source.as_ref().unwrap().file, "a.rs");
            desktop.review_drafts.clear();
            desktop.review_source = None;
            desktop.open_review_source("a.rs", window, cx);
        });
        wait(&mut app);
        update(&mut app, |desktop, window, cx| {
            let draft = desktop.review_drafts.values_mut().next().unwrap();
            assert_eq!(draft.editor.read(cx).value().as_ref(), "before\n");
            assert_eq!(
                draft.disk.as_ref().unwrap().original.as_ref(),
                "external\r\n"
            );
            assert!(draft.status == super::DraftStatus::Conflict);
            draft.confirm = true;
            desktop.local_copy(true, window, cx);
        });
        wait(&mut app);
        app.update(|cx| {
            let desktop = entity.read(cx);
            assert!(desktop.review_drafts.is_empty());
            assert_eq!(
                desktop.review_source.as_ref().unwrap().original.as_ref(),
                "external\r\n"
            );
        });
        reads.join().unwrap();
    }

    #[test]
    fn workbench_reads_a_scoped_file_and_selects_each_change() {
        exercise_workbench(false);
    }

    #[test]
    fn workbench_reverts_undoes_resumes_and_preserves_conflicted_edits() {
        exercise_workbench(true);
    }

    fn exercise_workbench(edit: bool) {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::time::{Duration, Instant};

        let (mut app, handle, entity) = crate::tests_headless::open_headless_desktop();
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint =
            redcode_client::Endpoint::new(format!("http://{}", server.local_addr().unwrap()), None);
        let writer = server.try_clone().unwrap();
        let reader = std::thread::spawn(move || {
            let (mut conn, _) = server.accept().unwrap();
            conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut headers = vec![0; 8192];
            let size = conn.read(&mut headers).unwrap();
            let text = "// 🚀\r\none\r\nmiddle\r\ntwo\r\n";
            write!(
                conn,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                text.len()
            )
            .unwrap();
            String::from_utf8(headers[..size].to_vec()).unwrap()
        });
        app.update_window(handle, |_, window, cx| {
            entity.update(cx, |desktop, cx| {
                desktop.client = redcode_client::RedcodeClient::new(endpoint);
                desktop.inspector_tab = crate::state::InspectorTab::Review;
                desktop.goal_dialog_open = false;
                let diff = &mut desktop.active_session.diffs[0];
                diff.file = "src/name #100%.rs".to_owned();
                diff.patch = "@@ -2 +2 @@\n-x\n+one\n@@ -4 +4 @@\n-y\n+two\n".to_owned();
                desktop.open_review_source("src/name #100%.rs", window, cx);
            });
            window.render_frame(cx);
        })
        .unwrap();
        let until = Instant::now() + Duration::from_secs(15);
        loop {
            app.run_until_parked();
            let ready = app.update(|cx| {
                let source = entity
                    .read(cx)
                    .review_source
                    .as_ref()
                    .expect("source request");
                match source.state {
                    State::Failed => panic!("source load failed"),
                    State::Loading => false,
                    State::Ready(..) => true,
                }
            });
            if ready {
                break;
            }
            assert!(Instant::now() < until, "source response timed out");
            std::thread::yield_now();
        }
        let request = reader.join().unwrap();
        assert!(
            request
                .starts_with("GET /api/fs/read/src/name%20%23100%25.rs?location%5Bdirectory%5D="),
            "{request}"
        );
        app.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let editor = match &entity.read(cx).review_source.as_ref().unwrap().state {
                State::Ready(editor, _) => editor.clone(),
                _ => unreachable!(),
            };
            let text = "// 🚀\none\nmiddle\ntwo\n";
            assert_eq!(editor.read(cx).value().as_ref(), text);
            assert_eq!(&text[editor.read(cx).selected_range()], "one");
            entity.update(cx, |desktop, cx| {
                desktop.move_review_change(true, window, cx)
            });
            window.render_frame(cx);
            assert_eq!(&text[editor.read(cx).selected_range()], "two");
            if edit {
                entity.update(cx, |desktop, cx| desktop.edit_source(true, window, cx));
                window.render_frame(cx);
                assert_eq!(editor.read(cx).value().as_ref(), "// 🚀\none\nmiddle\ny\n");
                window.dispatch_action(Box::new(super::Undo), cx);
                return;
            }
            entity.update(cx, |desktop, cx| {
                let length = desktop.active_session.diffs[0].patch.len();
                desktop.active_session.diffs[0].patch.push_str("changed");
                assert!(!desktop.review_source.as_ref().unwrap().current(desktop, cx));
                desktop.comment_on_change(window, cx);
                assert!(desktop.review_pending_range.is_none());
                desktop.active_session.diffs[0].patch.truncate(length);
                desktop.comment_on_change(window, cx);
                let range = desktop.review_pending_range.as_ref().unwrap();
                assert_eq!(range.path().to_string(), "src/name #100%.rs");
                assert_eq!((range.start(), range.end()), (4, 4));
                assert!(desktop.review_source.is_none());
                desktop.reset_review();
                assert!(desktop.review_source.is_none());
            });
        })
        .unwrap();
        if !edit {
            return;
        }
        app.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let draft = entity.read(cx).review_drafts.values().next().unwrap();
            assert!(!draft.dirty, "undo restored the original snapshot");
            assert_eq!(
                draft.editor.read(cx).value().as_ref(),
                "// 🚀\none\nmiddle\ntwo\n"
            );
            window.dispatch_action(Box::new(super::Redo), cx);
        })
        .unwrap();
        let post = std::thread::spawn(move || {
            let (mut conn, _) = writer.accept().unwrap();
            conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut request = Vec::new();
            let mut part = [0; 2048];
            let (headers, body) = loop {
                let n = conn.read(&mut part).unwrap();
                assert!(n > 0 && request.len() < 16384);
                request.extend_from_slice(&part[..n]);
                if let Some(i) = request.windows(4).position(|w| w == b"\r\n\r\n")
                    && let Ok(body) = serde_json::from_slice::<serde_json::Value>(&request[i + 4..])
                {
                    break (String::from_utf8(request[..i].to_vec()).unwrap(), body);
                }
            };
            let response = r#"{"data":{"status":"conflict"}}"#;
            write!(conn, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}", response.len()).unwrap();
            drop(conn);
            let (mut disk, _) = writer.accept().unwrap();
            disk.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            assert!(disk.read(&mut part).unwrap() > 0);
            let current = "external\r\n";
            write!(
                disk,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{current}",
                current.len()
            )
            .unwrap();
            (headers, body)
        });
        app.update_window(handle, |_, window, cx| {
            entity.update(cx, |desktop, cx| {
                desktop.review_source = None;
                assert!(desktop.has_review_draft("src/name #100%.rs", cx));
                desktop.open_review_source("src/name #100%.rs", window, cx);
                assert!(desktop.review_drafts.values().next().unwrap().dirty);
                desktop.save_source(window, cx);
            });
            window.render_frame(cx);
        })
        .unwrap();
        let until = Instant::now() + Duration::from_secs(15);
        loop {
            app.run_until_parked();
            if app.update(|cx| {
                let draft = entity.read(cx).review_drafts.values().next().unwrap();
                assert_eq!(
                    draft.editor.read(cx).value().as_ref(),
                    "// 🚀\none\nmiddle\ny\n"
                );
                assert!(draft.status != super::DraftStatus::Failed);
                draft.status == super::DraftStatus::Conflict
            }) {
                break;
            }
            assert!(Instant::now() < until, "save response timed out");
            std::thread::yield_now();
        }
        let (headers, body) = post.join().unwrap();
        assert!(
            headers.starts_with("POST /api/experimental/fs/review-save?location%5Bdirectory%5D=")
        );
        assert_eq!(body["path"], "src/name #100%.rs");
        assert_eq!(body["original"], "// 🚀\r\none\r\nmiddle\r\ntwo\r\n");
        assert_eq!(body["text"], "// 🚀\none\nmiddle\ny\n");
        app.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            entity.update(cx, |desktop, cx| {
                let draft = desktop.review_drafts.values().next().unwrap();
                assert_eq!(
                    draft
                        .disk
                        .as_ref()
                        .unwrap()
                        .editor
                        .read(cx)
                        .value()
                        .as_ref(),
                    "external\n"
                );
                desktop.use_disk_base(window, cx);
                let draft = desktop.review_drafts.values().next().unwrap();
                assert_eq!(draft.original.as_ref(), "external\r\n");
                assert_eq!(
                    draft.editor.read(cx).value().as_ref(),
                    "// 🚀\none\nmiddle\ny\n"
                );
                assert!(draft.dirty && draft.disk.is_none());
            });
        })
        .unwrap();
    }

    #[derive(serde::Deserialize)]
    struct Case {
        name: String,
        text: String,
        patch: String,
        selection: Option<[usize; 2]>,
        ranges: Vec<[usize; 2]>,
        index: usize,
        reverted: Option<String>,
    }

    #[test]
    fn source_matches_the_shared_review_corpus() {
        let cases: Vec<Case> = serde_json::from_str(include_str!(
            "../../../packages/gui-extensions/src/review/source.cases.json"
        ))
        .unwrap();
        for case in cases {
            let (text, _) = source_text(case.text.into_bytes()).unwrap();
            let selection = case.selection.map(|[a, b]| Lines {
                start: a.min(b),
                end: a.max(b),
            });
            let nav = navigate(&text, &case.patch, selection).unwrap_or_default();
            let actual: Vec<_> = nav
                .changes
                .iter()
                .map(|change| {
                    let Lines { start, end } = change.lines;
                    let selected = text
                        .lines()
                        .skip(start - 1)
                        .take(end - start + 1)
                        .collect::<Vec<_>>()
                        .join("\n");
                    assert_eq!(&text[change.bytes.clone()], selected, "{}", case.name);
                    [start, end]
                })
                .collect();
            assert_eq!(actual, case.ranges, "{}", case.name);
            assert_eq!(nav.index, case.index, "{}", case.name);
            if let Some(expected) = case.reverted {
                let mut draft = text;
                if let Some((range, before)) = &nav.changes[nav.index].inverse {
                    draft.replace_range(range.clone(), before);
                }
                assert_eq!(draft, expected, "{}", case.name);
            }
        }
    }

    #[test]
    fn review_source_is_scoped_and_lossless() {
        assert_eq!(
            source_path("./src\\a # %25.ts").as_deref(),
            Some("src/a # %25.ts")
        );
        for path in [
            "",
            "C:\\a",
            "../a",
            "src/./a",
            "src/../a",
            "/abs",
            "a//b",
            "a\0b",
            "skill://a",
        ] {
            assert!(source_path(path).is_none(), "{path}");
        }
        for bytes in [
            vec![0],
            vec![255],
            b"a\rb".to_vec(),
            vec![97; 2 * 1024 * 1024 + 1],
            b"-----BEGIN PRIVATE KEY-----\nvalue\n-----END PRIVATE KEY-----".to_vec(),
        ] {
            assert!(source_text(bytes).is_none());
        }
    }
}
