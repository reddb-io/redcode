//! Symbol operations use the editor's current snapshot. Only Save writes to the workspace.
use super::*;
use redcode_client::client::{EditorLocation, EditorNavigation, RedcodeClient, RenameEdit};
use reddb_design_system_gpui::gpui::component::input::{HoverProvider, InputState, RopeExt};
use std::rc::Rc;

#[derive(Default)]
pub(super) struct History {
    scope: Option<(String, String, Option<String>)>,
    previous: Vec<EditorLocation>,
    next: Vec<EditorLocation>,
}

impl History {
    pub(super) fn scope(&mut self, key: &DraftKey) {
        let scope = (key.0.clone(), key.1.clone(), key.2.clone());
        if self.scope.as_ref() != Some(&scope) {
            *self = Self {
                scope: Some(scope),
                ..Default::default()
            };
        }
    }

    fn visit(&mut self, from: EditorLocation) {
        if self.previous.len() >= 64 {
            self.previous.remove(0);
        }
        self.previous.push(from);
        self.next.clear();
    }

    fn step(&mut self, from: EditorLocation, forward: bool) -> Option<EditorLocation> {
        let (pop, push) = if forward {
            (&mut self.next, &mut self.previous)
        } else {
            (&mut self.previous, &mut self.next)
        };
        let at = pop.pop()?;
        push.push(from);
        Some(at)
    }
}

// GPUI selections use UTF-8 bytes. Language servers and CodeMirror use UTF-16 columns.
fn position(path: &str, text: &Rope, offset: usize) -> EditorLocation {
    let point = text.offset_to_point(offset);
    EditorLocation {
        path: path.to_owned(),
        line: point.row + 1,
        character: text.slice_line(point.row).byte_to_utf16_idx(point.column),
        label: String::new(),
    }
}

fn byte_offset(text: &Rope, line: usize, character: usize) -> Option<usize> {
    let row = line.checked_sub(1)?;
    if row >= text.lines_len() {
        return None;
    }
    let slice = text.slice_line(row);
    let column = slice.utf16_to_byte_idx(character.min(slice.byte_to_utf16_idx(slice.len())));
    Some(text.line_start_offset(row) + column)
}

pub(super) fn jump(
    editor: &mut EditorState,
    line: usize,
    character: Option<usize>,
    window: &mut Window,
    cx: &mut Context<EditorState>,
) {
    let Some(character) = character else {
        return workspace::jump(editor, line, cx);
    };
    if let Some(pos) = byte_offset(editor.text(), line, character) {
        editor.set_selected_range(pos..pos, cx);
        editor.focus(window, cx);
    }
}

struct Symbols {
    client: RedcodeClient,
    runtime: Arc<tokio::runtime::Runtime>,
    key: DraftKey,
}

pub(super) fn install(
    app: &RedcodeDesktop,
    editor: &Entity<EditorState>,
    key: &DraftKey,
    cx: &mut App,
) {
    if !app.client.is_loopback() {
        return;
    }
    editor.update(cx, |state, cx| {
        state.lsp_mut().hover_provider = Some(Rc::new(Symbols {
            client: app.client.clone(),
            runtime: app.runtime.clone(),
            key: key.clone(),
        }));
        state.refresh(cx);
    });
}

fn snapshot(text: &Rope) -> Option<String> {
    if text.len() > 512 * 1024 {
        return None;
    }
    let text = text.to_string();
    (!text.contains(['\0', '\r']) && !contains_secret(&text)).then_some(text)
}

impl HoverProvider for Symbols {
    fn hover(
        &self,
        text: &Rope,
        offset: usize,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<anyhow::Result<Option<lsp_types::Hover>>> {
        if text.len() > 512 * 1024
            || !text
                .char_at(offset)
                .is_some_and(|ch| ch.is_alphanumeric() || matches!(ch, '_' | '$'))
        {
            return Task::ready(Ok(None));
        }
        let at = position(&self.key.3, text, offset);
        let directory = self.key.1.clone();
        let text = text.clone();
        let client = self.client.clone();
        let task = self.runtime.spawn(async move {
            let result = client
                .editor_navigate(&directory, &at, &snapshot(&text)?, "hover", None)
                .await
                .ok()?;
            if result.status != "ready" || result.hover.is_empty() || contains_secret(&result.hover)
            {
                return None;
            }
            Some(lsp_types::Hover {
                contents: lsp_types::HoverContents::Markup(lsp_types::MarkupContent {
                    kind: lsp_types::MarkupKind::PlainText,
                    value: result.hover,
                }),
                range: None,
            })
        });
        cx.background_executor()
            .spawn(async move { Ok(task.await.ok().flatten()) })
    }
}

struct Rename {
    name: Entity<InputState>,
    _events: Subscription,
}

pub(super) struct Panel {
    at: EditorLocation,
    operation: &'static str,
    rename: Option<Rename>,
    pending: Option<Arc<()>>,
    report: Option<EditorNavigation>,
    message: Option<&'static str>,
}

impl Panel {
    fn new(at: EditorLocation, operation: &'static str) -> Self {
        Self {
            at,
            operation,
            rename: None,
            pending: None,
            report: None,
            message: None,
        }
    }
}

const CONFLICT: &str = "Resolve other drafts or reload the file before renaming.";

impl RedcodeDesktop {
    fn cursor(&self, cx: &App) -> Option<EditorLocation> {
        let source = self.review_source.as_ref()?;
        let State::Ready(editor, _) = &source.state else {
            return None;
        };
        let state = editor.read(cx);
        Some(position(
            &source.key.3,
            state.text(),
            state.selected_range().start,
        ))
    }

    fn visit_symbol(&mut self, to: &EditorLocation, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor_busy()
            || source_path(&to.path).as_deref() != Some(&to.path)
            || contains_secret(&to.path)
        {
            return;
        }
        let Some(panel) = self.review_source.as_ref().and_then(|s| s.symbols.as_ref()) else {
            return;
        };
        self.editor_workspace.history.visit(panel.at.clone());
        self.activate_at(&to.path, Some(to.line), Some(to.character), window, cx);
    }

    pub(super) fn symbol_history(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editor_busy() {
            return;
        }
        let Some(from) = self.cursor(cx) else { return };
        let Some(at) = self.editor_workspace.history.step(from, forward) else {
            return;
        };
        self.activate_at(&at.path, Some(at.line), Some(at.character), window, cx);
    }

    fn close_symbols(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(source) = &mut self.review_source else {
            return;
        };
        source.symbols = None;
        if let State::Ready(editor, _) = &source.state {
            editor.update(cx, |s, cx| s.focus(window, cx));
        }
        self.notify_workbench(cx);
    }

    pub(super) fn symbol_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.client.is_loopback() {
            return false;
        }
        let keys = event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();
        match key {
            "f12" => self.run_symbol(
                if keys.shift {
                    "references"
                } else {
                    "definition"
                },
                window,
                cx,
            ),
            "f2" => self.run_symbol("rename", window, cx),
            "left" | "right" if keys.alt => self.symbol_history(key == "right", window, cx),
            "escape"
                if self
                    .review_source
                    .as_ref()
                    .is_some_and(|s| s.symbols.is_some()) =>
            {
                self.close_symbols(window, cx)
            }
            _ => return false,
        }
        true
    }

    fn run_symbol(&mut self, operation: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor_busy() || !self.client.is_loopback() {
            return;
        }
        let Some(at) = self.cursor(cx) else {
            return;
        };
        let Some(source) = &mut self.review_source else {
            return;
        };
        let State::Ready(editor, _) = &source.state else {
            return;
        };
        let mut panel = Panel::new(at, operation);
        if operation == "rename" {
            if !source.can_edit
                || self
                    .review_drafts
                    .get(&source.key)
                    .is_some_and(|d| d.status == DraftStatus::Conflict)
            {
                return;
            }
            let state = editor.read(cx);
            let word = state
                .text()
                .word_range(state.selected_range().start)
                .map(|range| state.text().slice(range).to_string())
                .unwrap_or_default();
            let name = cx.new(|cx| InputState::new(window, cx).default_value(word));
            let events = cx.subscribe_in(
                &name,
                window,
                |app, _, event: &InputEvent, window, cx| match event {
                    InputEvent::PressEnter { .. } => app.request_symbol(window, cx),
                    InputEvent::Change => {
                        if let Some(panel) =
                            app.review_source.as_mut().and_then(|s| s.symbols.as_mut())
                        {
                            panel.pending = None;
                            panel.report = None;
                            panel.message = None;
                            app.notify_workbench(cx);
                        }
                    }
                    _ => {}
                },
            );
            name.update(cx, |s, cx| {
                s.set_selected_range(0..s.text().len(), cx);
                s.focus(window, cx);
            });
            panel.rename = Some(Rename {
                name,
                _events: events,
            });
        }
        source.symbols = Some(panel);
        if operation == "rename" {
            self.notify_workbench(cx);
        } else {
            self.request_symbol(window, cx);
        }
    }

    fn request_symbol(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor_busy() {
            return;
        }
        let Some(source) = &mut self.review_source else {
            return;
        };
        let Some(panel) = &mut source.symbols else {
            return;
        };
        if panel.pending.is_some() {
            return;
        }
        let State::Ready(editor, _) = &source.state else {
            return;
        };
        let name = panel
            .rename
            .as_ref()
            .map(|input| input.name.read(cx).text().to_string().trim().to_owned());
        if name.as_ref().is_some_and(String::is_empty) {
            return;
        }
        let text = editor.read(cx).text().clone();
        let at = panel.at.clone();
        let operation = panel.operation;
        let token = Arc::new(());
        panel.pending = Some(token.clone());
        panel.message = None;
        panel.report = None;
        let client = self.client.clone();
        let key = source.key.clone();
        let task = self.runtime.spawn(async move {
            let report = client
                .editor_navigate(&key.1, &at, &snapshot(&text)?, operation, name.as_deref())
                .await
                .ok()?;
            // Never overwrite a kept copy from a file that has not been opened in this window.
            if !report.edits.is_empty() {
                return tokio::task::spawn_blocking(move || {
                    let conflict = report.edits.iter().filter(|e| e.path != key.3).any(|e| {
                        let scope = (key.0.clone(), key.1.clone(), key.2.clone(), e.path.clone());
                        recovery::Store::local(&scope, true)
                            .and_then(|s| s.read())
                            .is_some()
                    });
                    (report, conflict)
                })
                .await
                .ok();
            }
            Some((report, false))
        });
        self.notify_workbench(cx);
        cx.spawn_in(window, async move |owner, cx| {
            let response = task.await.ok().flatten();
            let _ = owner.update_in(cx, |app, window, cx| {
                if !app
                    .review_source
                    .as_ref()
                    .is_some_and(|s| s.current(app, cx))
                {
                    return;
                }
                let busy = app.editor_busy();
                let Some(panel) = app.review_source.as_mut().and_then(|s| s.symbols.as_mut())
                else {
                    return;
                };
                if !panel
                    .pending
                    .as_ref()
                    .is_some_and(|id| Arc::ptr_eq(id, &token))
                {
                    return;
                }
                panel.pending = None;
                panel.message = match response {
                    Some((_, true)) => Some(CONFLICT),
                    Some((report, _)) if report.status == "no-server" => {
                        Some("No local language server available.")
                    }
                    Some((report, _)) if report.status == "unsupported" => {
                        Some("Cannot safely preview this rename.")
                    }
                    Some((report, _)) if report.status == "ready" => {
                        if operation == "definition" && report.items.len() == 1 && !busy {
                            app.visit_symbol(&report.items[0], window, cx);
                            return;
                        }
                        let message = if report.truncated {
                            Some("First 100 matches. Refine your search.")
                        } else if report.items.is_empty()
                            && report.edits.is_empty()
                            && report.hover.is_empty()
                        {
                            Some("No symbol found at this position.")
                        } else {
                            None
                        };
                        panel.report = Some(report);
                        message
                    }
                    _ => Some("Symbol lookup unavailable."),
                };
                app.notify_workbench(cx);
            });
        })
        .detach();
    }

    fn apply_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor_busy() {
            return;
        }
        let Some(source) = &self.review_source else {
            return;
        };
        if !source.can_edit
            || !source.current(self, cx)
            || self
                .review_drafts
                .get(&source.key)
                .is_some_and(|d| d.status == DraftStatus::Conflict)
        {
            return;
        }
        let State::Ready(editor, _) = &source.state else {
            return;
        };
        let Some(panel) = &source.symbols else { return };
        let Some(result) = &panel.report else { return };
        if panel.rename.is_none() || result.edits.is_empty() {
            return;
        }
        let active = editor.clone();
        let key = source.key.clone();
        let mut seen = std::collections::HashSet::new();
        let valid = result.edits.iter().all(|e| {
            if !seen.insert(&e.path)
                || source_path(&e.path).as_deref() != Some(&e.path)
                || e.text.contains(['\0', '\r'])
                || contains_secret(&e.text)
                || contains_secret(&e.path)
            {
                return false;
            }
            if e.path == key.3 {
                active.read(cx).text().to_string() == e.original
            } else {
                !self
                    .review_drafts
                    .contains_key(&self.draft_key(&key.1, &e.path))
                    && uniform_endings(&e.original)
                    && source_text(e.original.as_bytes().to_vec()).is_some()
            }
        });
        let Some(source) = &mut self.review_source else {
            return;
        };
        if !valid {
            if let Some(panel) = &mut source.symbols {
                panel.message = Some(CONFLICT);
            }
            self.notify_workbench(cx);
            return;
        }
        let Some(preview) = source.symbols.take().and_then(|panel| panel.report) else {
            return;
        };
        for edit in preview.edits {
            if edit.path == key.3 {
                self.edit_source(false, window, cx);
                active.update(cx, |s, cx| replace(s, edit.text, window, cx));
            } else {
                self.stage_rename(&key.1, edit, window, cx);
            }
        }
        active.update(cx, |s, cx| s.focus(window, cx));
        self.notify_workbench(cx);
    }

    fn stage_rename(
        &mut self,
        directory: &str,
        edit: RenameEdit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = self.draft_key(directory, &edit.path);
        let (initial, original) =
            source_text(edit.original.into_bytes()).expect("validated rename snapshot");
        let palette = crate::syntax::SyntaxPalette::from_appearance(&self.skin);
        let editor = cx.new(|cx| {
            let mut state = EditorState::new(window, cx)
                .line_number(true)
                .soft_wrap(false)
                .default_value(initial);
            highlight::install(&mut state, &edit.path, palette, cx);
            state
        });
        install(self, &editor, &key, cx);
        let baseline = editor.read(cx).text().clone();
        let markers = editor.update(cx, |s, cx| {
            replace(s, edit.text, window, cx);
            s.create_decorations_collection(Vec::new(), cx)
        });
        let changes = Self::subscribe_draft(key.clone(), &editor, window, cx);
        self.editor_workspace.remember(&key);
        self.review_drafts.insert(
            key,
            Draft {
                editor,
                baseline,
                original,
                markers: Some(markers),
                dirty: true,
                _changes: changes,
                status: DraftStatus::Editing,
                confirm: false,
                disk: None,
                kept: None,
                local: LocalCopy::None,
                checkpoint: None,
            },
        );
    }

    pub(super) fn render_symbols(
        &self,
        source: &Source,
        a: &Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let busy = self.editor_busy();
        let history = &self.editor_workspace.history;
        let mut row = div().flex().flex_wrap().items_center().gap(px(4.));
        for (id, label, disabled) in [
            ("back", "Go back", history.previous.is_empty()),
            ("forward", "Go forward", history.next.is_empty()),
            ("definition", "Definition", false),
            ("references", "References", false),
            (
                "rename",
                "Rename",
                !source.can_edit
                    || self
                        .review_drafts
                        .get(&source.key)
                        .is_some_and(|d| d.status == DraftStatus::Conflict),
            ),
            ("hover", "Symbol info", false),
        ] {
            row = row.child(
                Button::new(a, format!("symbol-{id}"), label)
                    .size(ControlSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .disabled(busy || disabled)
                    .on_click(cx.listener(move |app, _, window, cx| match id {
                        "back" | "forward" => app.symbol_history(id == "forward", window, cx),
                        _ => app.run_symbol(id, window, cx),
                    })),
            );
        }
        let mut body = div().flex().flex_col().gap(px(4.)).child(row);
        let Some(panel) = &source.symbols else {
            return body.into_any_element();
        };
        let mut actions = div().flex().items_center().gap(px(4.));
        let mut list = div()
            .id("symbol-results")
            .flex()
            .flex_col()
            .max_h(px(145.))
            .overflow_y_scroll();
        let preview = panel.report.as_ref().is_some_and(|r| !r.edits.is_empty());
        if let Some(rename) = &panel.rename {
            if preview {
                actions = actions
                    .child(Text::new(a, "Preview rename").role(TextRole::Caption))
                    .child(
                        Button::new(a, "apply-rename", "Apply to drafts")
                            .size(ControlSize::Sm)
                            .disabled(busy)
                            .on_click(
                                cx.listener(|app, _, window, cx| app.apply_rename(window, cx)),
                            ),
                    );
            } else {
                actions = actions
                    .child(div().flex_1().min_w_0().child(a.field(
                        "new-symbol-name",
                        &rename.name,
                        "New symbol name",
                    )))
                    .child(
                        Button::new(a, "preview-rename", "Preview rename")
                            .size(ControlSize::Sm)
                            .disabled(
                                busy || panel.pending.is_some()
                                    || rename.name.read(cx).text().to_string().trim().is_empty(),
                            )
                            .on_click(
                                cx.listener(|app, _, window, cx| app.request_symbol(window, cx)),
                            ),
                    );
            }
        } else {
            actions = actions.child(
                Text::new(
                    a,
                    match panel.operation {
                        "references" => "References",
                        "definition" => "Definition",
                        _ => "Symbol info",
                    },
                )
                .role(TextRole::Caption),
            );
        }
        body = body.child(
            actions.child(
                Button::new(a, "close-symbols", "Close")
                    .size(ControlSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(|app, _, window, cx| app.close_symbols(window, cx))),
            ),
        );
        if let Some(message) = panel
            .message
            .or_else(|| panel.pending.is_some().then_some("Looking up symbol…"))
        {
            body = body.child(Text::new(a, message).role(TextRole::Caption));
        }
        if let Some(report) = &panel.report {
            if !report.hover.is_empty() && !contains_secret(&report.hover) {
                list = list.child(Text::new(a, report.hover.clone()).role(TextRole::Caption));
            }
            for (i, at) in report.items.iter().take(100).enumerate() {
                if at.line == 0
                    || source_path(&at.path).is_none()
                    || contains_secret(&at.path)
                    || contains_secret(&at.label)
                {
                    continue;
                }
                let label = format!(
                    "{}:{}:{} · {}",
                    at.path,
                    at.line,
                    at.character.saturating_add(1),
                    at.label
                );
                let at = at.clone();
                list = list.child(
                    div().flex_none().child(
                        Button::new(a, ("symbol-hit", i), label)
                            .size(ControlSize::Sm)
                            .variant(ButtonVariant::Ghost)
                            .disabled(busy)
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.visit_symbol(&at, window, cx)
                            })),
                    ),
                );
            }
            if let Some(rename) = &panel.rename {
                let name = rename.name.read(cx).text().to_string();
                for edit in &report.edits {
                    list = list.child(
                        Text::new(
                            a,
                            format!("{} · {} → {}", edit.path, edit.count, name.trim()),
                        )
                        .role(TextRole::Caption),
                    );
                }
            }
        }
        body.child(list).into_any_element()
    }
}

fn replace(
    state: &mut EditorState,
    text: String,
    window: &mut Window,
    cx: &mut Context<EditorState>,
) {
    state.set_readonly(false, cx);
    state.set_selected_range(0..state.text().len(), cx);
    state.replace(text, window, cx);
}

#[cfg(test)]
mod tests {
    use super::{History, Rope, State, byte_offset, position};
    use reddb_design_system_gpui::gpui::test::TestWindowExt as _;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        time::{Duration, Instant},
    };

    #[test]
    fn symbol_positions_round_trip_utf16_and_history_stays_in_scope() {
        let text = Rope::from("test\n🚀é foo");
        let offset = "test\n🚀é ".len();
        let at = position("a.ts", &text, offset);
        assert_eq!((at.line, at.character), (2, 4));
        assert_eq!(byte_offset(&text, 2, 4), Some(offset));
        assert_eq!(byte_offset(&text, 2, 100), Some(text.len()));
        assert_eq!(byte_offset(&text, 3, 0), None);
        let mut history = History::default();
        let mut scope = (
            "endpoint".to_string(),
            "root".to_string(),
            None,
            "a.ts".to_string(),
        );
        history.scope(&scope);
        history.visit(at.clone());
        let other = position("b.ts", &text, 0);
        assert_eq!(history.step(other.clone(), false), Some(at.clone()));
        assert_eq!(history.step(at.clone(), true), Some(other));
        scope.2 = Some("another".to_string());
        history.scope(&scope);
        assert!(history.step(at, false).is_none());
    }

    #[test]
    fn rename_previews_then_stages_two_drafts_and_keeps_crlf_baseline() {
        let (mut app, handle, entity) = crate::tests_headless::open_headless_desktop();
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint =
            redcode_client::Endpoint::new(format!("http://{}", server.local_addr().unwrap()), None);
        let http = std::thread::spawn(move || {
            for (prefix, operation, body) in [
                ("GET /api/fs/read/a.ts?location", "read", "/* 🚀 */ foo()"),
                (
                    "POST /api/experimental/fs/editor-navigate?location",
                    "rename",
                    r#"{"data":{"status":"ready","items":[],"hover":"","truncated":false,"edits":[{"path":"a.ts","original":"/* 🚀 */ foo()","text":"/* 🚀 */ bar()","count":1},{"path":"b.ts","original":"function foo() {}\r\n","text":"function bar() {}\n","count":1}]}}"#,
                ),
                (
                    "POST /api/experimental/fs/editor-navigate?location",
                    "definition",
                    r#"{"data":{"status":"ready","items":[{"path":"b.ts","line":1,"character":9,"label":"function bar() {}"}],"hover":"","truncated":false,"edits":[]}}"#,
                ),
            ] {
                let (mut conn, _) = server.accept().unwrap();
                conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let mut request = Vec::new();
                let mut buf = [0; 4096];
                loop {
                    let n = conn.read(&mut buf).unwrap();
                    assert!(n > 0 && request.len() < 8192);
                    request.extend_from_slice(&buf[..n]);
                    let Some(i) = request.windows(4).position(|w| w == b"\r\n\r\n") else {
                        continue;
                    };
                    if prefix.starts_with("GET") {
                        break;
                    }
                    if let Ok(value) =
                        serde_json::from_slice::<serde_json::Value>(&request[i + 4..])
                    {
                        assert_eq!(value["operation"], operation);
                        if operation == "rename" {
                            assert_eq!(value["name"], "bar");
                            assert_eq!(value["text"], "/* 🚀 */ foo()");
                        } else {
                            assert_eq!(value["text"], "/* 🚀 */ bar()");
                        }
                        assert_eq!(value["character"], 10);
                        break;
                    }
                }
                assert!(String::from_utf8_lossy(&request).starts_with(prefix));
                write!(conn,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
            }
        });
        app.update_window(handle, |_, window, cx| {
            entity.update(cx, |desktop, cx| {
                desktop.client = redcode_client::RedcodeClient::new(endpoint);
                desktop.inspector_tab = crate::state::InspectorTab::Review;
                desktop.active_session.diffs.clear();
                desktop.activate_at("a.ts", Some(1), Some(10), window, cx);
            });
        })
        .unwrap();
        for step in 0..5 {
            let until = Instant::now() + Duration::from_secs(20);
            loop {
                app.run_until_parked();
                if app.update(|cx| {
                    let source = entity.read(cx).review_source.as_ref().unwrap();
                    step == 0 && matches!(source.state, State::Ready(..))
                        || step == 1 && source.symbols.is_some()
                        || step == 2 && source.symbols.as_ref().is_some_and(|p| p.report.is_some())
                        || step == 3 && source.symbols.is_none()
                        || step == 4 && source.key.3 == "b.ts"
                }) {
                    break;
                }
                assert!(
                    Instant::now() < until,
                    "symbol navigation timeout at {step}"
                );
                std::thread::sleep(Duration::from_millis(4));
            }
            app.update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                entity.update(cx, |desktop, cx| {
                    if step == 0 {
                        desktop.run_symbol("rename", window, cx);
                        let panel = desktop
                            .review_source
                            .as_ref()
                            .unwrap()
                            .symbols
                            .as_ref()
                            .unwrap();
                        let name = panel.rename.as_ref().unwrap().name.clone();
                        assert_eq!(name.read(cx).text().to_string(), "foo");
                        name.update(cx, |state, cx| state.set_value("bar", window, cx));
                    } else if step == 1 {
                        desktop.request_symbol(window, cx);
                    } else if step == 2 {
                        assert!(desktop.review_drafts.is_empty());
                        desktop.apply_rename(window, cx);
                    } else if step == 3 {
                        let key = &desktop.review_source.as_ref().unwrap().key;
                        let active = &desktop.review_drafts[key];
                        assert!(active.dirty);
                        active
                            .editor
                            .update(cx, |state, cx| super::jump(state, 1, Some(10), window, cx));
                        desktop.run_symbol("definition", window, cx);
                    }
                });
            })
            .unwrap();
        }
        app.run_until_parked();
        app.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            entity.update(cx, |desktop, cx| {
                let other = &desktop.review_drafts[&desktop.review_source.as_ref().unwrap().key];
                assert_eq!(&*other.original, "function foo() {}\r\n");
                assert!(other.dirty);
                assert_eq!(
                    other.editor.read(cx).text().to_string(),
                    "function bar() {}\n"
                );
                assert_eq!(other.editor.read(cx).selected_range(), 9..9);
            });
        })
        .unwrap();
        for (file, action) in [
            (
                "b.ts",
                Box::new(crate::NavigateBack) as Box<dyn super::Action>,
            ),
            ("a.ts", Box::new(crate::NavigateForward)),
            ("b.ts", Box::new(super::Undo)),
        ] {
            app.update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                assert_eq!(entity.read(cx).review_source.as_ref().unwrap().key.3, file);
                window.dispatch_action(action, cx);
            })
            .unwrap();
            app.run_until_parked();
        }
        app.update(|cx| {
            let desktop = entity.read(cx);
            let other = &desktop.review_drafts[&desktop.review_source.as_ref().unwrap().key];
            assert_eq!(
                other.editor.read(cx).text().to_string(),
                "function foo() {}\n"
            );
            assert!(!other.dirty);
        });
        http.join().unwrap();
    }
}
