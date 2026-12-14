//! Tabs share the review editor and draft owner. Search always targets saved files.
use super::*;
use redcode_client::client::{EditorQuery, EditorResults};
use reddb_design_system_gpui::gpui::component::input::InputState;

#[derive(Default)]
pub(crate) struct Workspace {
    pub(super) history: symbols::History,
    tabs: Vec<DraftKey>,
    search: Option<Search>,
}

struct Search {
    input: Entity<InputState>,
    _events: Subscription,
    kind: EditorQuery,
    pending: Option<Arc<()>>,
    results: Option<EditorResults>,
    scope: DraftKey,
}

impl Workspace {
    pub(super) fn remember(&mut self, key: &DraftKey) {
        self.history.scope(key);
        self.search = None;
        self.tabs
            .retain(|tab| tab.0 == key.0 && tab.1 == key.1 && tab.2 == key.2);
        if !self.tabs.contains(key) {
            self.tabs.push(key.clone());
        }
    }
}

fn line_bytes(text: &str, line: usize) -> Option<Range<usize>> {
    let index = line.checked_sub(1)?;
    let start = if index == 0 {
        0
    } else {
        text.match_indices('\n').nth(index - 1)?.0 + 1
    };
    let len = text[start..].find('\n').unwrap_or(text.len() - start);
    Some(start..start + len)
}

pub(super) fn jump(editor: &mut EditorState, line: usize, cx: &mut Context<EditorState>) {
    if let Some(range) = line_bytes(&editor.text().to_string(), line) {
        editor.set_selected_range(range, cx);
    }
}

const MODES: [(EditorQuery, &str); 5] = [
    (EditorQuery::Files, "Files"),
    (EditorQuery::Text, "Text"),
    (EditorQuery::Symbols, "Symbols"),
    (EditorQuery::Outline, "Outline"),
    (EditorQuery::Problems, "Problems"),
];

fn needs_file(kind: EditorQuery) -> bool {
    matches!(kind, EditorQuery::Outline | EditorQuery::Problems)
}

impl RedcodeDesktop {
    pub(super) fn editor_busy(&self) -> bool {
        self.review_source
            .as_ref()
            .and_then(|s| self.review_drafts.get(&s.key))
            .is_some_and(Draft::busy)
    }

    fn editor_scope(&self, cx: &App) -> DraftKey {
        self.draft_key(
            &self.active_directory(cx),
            self.review_source.as_ref().map_or("", |s| &s.key.3),
        )
    }

    fn toggle_editor_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let scope = self.editor_scope(cx);
        if self
            .editor_workspace
            .search
            .take()
            .is_none_or(|search| search.scope != scope)
        {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search saved files…"));
            let events = cx.subscribe_in(
                &input,
                window,
                |app, _, event: &InputEvent, window, cx| match event {
                    InputEvent::PressEnter { .. } => app.run_editor_search(window, cx),
                    InputEvent::Change => {
                        if let Some(search) = &mut app.editor_workspace.search {
                            search.pending = None;
                            search.results = None;
                            app.notify_workbench(cx);
                        }
                    }
                    _ => {}
                },
            );
            window.focus(&input.read(cx).focus_handle(cx), cx);
            self.editor_workspace.search = Some(Search {
                input,
                _events: events,
                kind: EditorQuery::Files,
                pending: None,
                results: None,
                scope,
            });
        }
        self.notify_workbench(cx);
    }

    fn run_editor_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let scope = self.editor_scope(cx);
        let Some(search) = &mut self.editor_workspace.search else {
            return;
        };
        let kind = search.kind;
        let query = search.input.read(cx).value().trim().to_owned();
        if scope != search.scope
            || scope.1.is_empty()
            || (needs_file(kind) && scope.3.is_empty())
            || (kind == EditorQuery::Text && query.is_empty())
            || search.pending.is_some()
        {
            return;
        }
        let token = Arc::new(());
        search.pending = Some(token.clone());
        search.results = None;
        self.notify_workbench(cx);
        let client = self.client.clone();
        let request = self.runtime.spawn(async move {
            client
                .editor_search(
                    &scope.1,
                    kind,
                    &query,
                    needs_file(kind).then_some(scope.3.as_str()),
                )
                .await
        });
        cx.spawn_in(window, async move |owner, cx| {
            let response = request.await.ok().and_then(Result::ok);
            let _ = owner.update_in(cx, |app, _, cx| {
                let scope = app.editor_scope(cx);
                let Some(search) = &mut app.editor_workspace.search else {
                    return;
                };
                if search.scope != scope
                    || !search
                        .pending
                        .as_ref()
                        .is_some_and(|id| Arc::ptr_eq(id, &token))
                {
                    return;
                }
                search.pending = None;
                search.results = Some(response.unwrap_or(EditorResults {
                    status: "unavailable".into(),
                    items: Vec::new(),
                    truncated: false,
                }));
                app.notify_workbench(cx);
            });
        })
        .detach();
    }

    fn activate_editor_tab(
        &mut self,
        path: &str,
        line: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.activate_at(path, line, None, window, cx);
    }

    pub(super) fn activate_at(
        &mut self,
        path: &str,
        line: Option<usize>,
        character: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editor_busy() || source_path(path).is_none() {
            return;
        }
        if let Some(source) = &self.review_source
            && self
                .review_drafts
                .get(&source.key)
                .is_some_and(|d| !d.dirty && d.kept.is_none())
        {
            self.review_drafts.remove(&source.key);
        }
        let file = self
            .active_session
            .diffs
            .iter()
            .find(|d| d.status != "deleted" && source_path(&d.file).as_deref() == Some(path))
            .map(|d| d.file.clone());
        if let Some(file) = &file {
            self.active_session.selected_diff_file = Some(file.clone());
        }
        self.review_pending_range = None;
        self.open_editor_file(file.as_deref().unwrap_or(path), line, character, window, cx);
    }

    fn close_editor_tab(&mut self, key: &DraftKey, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor_busy()
            || self
                .review_drafts
                .get(key)
                .is_some_and(|d| d.dirty || d.kept.is_some() || d.busy())
        {
            return;
        }
        let Some(i) = self
            .editor_workspace
            .tabs
            .iter()
            .position(|item| item == key)
        else {
            return;
        };
        self.editor_workspace.tabs.remove(i);
        self.review_drafts.remove(key);
        if self.review_source.as_ref().is_some_and(|s| s.key == *key) {
            self.review_source = None;
            self.editor_workspace.search = None;
            if let Some(next) = self
                .editor_workspace
                .tabs
                .get(i)
                .or_else(|| self.editor_workspace.tabs.last())
                .cloned()
            {
                self.activate_editor_tab(&next.3, None, window, cx);
            }
        }
        self.notify_workbench(cx);
    }

    pub(crate) fn render_editor_tools(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let scope = self.editor_scope(cx);
        let busy = self.editor_busy();
        let search = self
            .editor_workspace
            .search
            .as_ref()
            .filter(|s| s.scope == scope);
        let mut row = div()
            .id("editor-tabs")
            .flex()
            .items_center()
            .gap(px(4.))
            .overflow_x_scroll()
            .child(
                Button::new(
                    a,
                    "editor-search",
                    if search.is_some() {
                        "Close search"
                    } else {
                        "Search workspace"
                    },
                )
                .size(ControlSize::Sm)
                .disabled(busy)
                .on_click(cx.listener(|app, _, window, cx| app.toggle_editor_search(window, cx))),
            );
        for (i, key) in self.editor_workspace.tabs.iter().enumerate() {
            if key.0 != scope.0 || key.1 != scope.1 || key.2 != scope.2 {
                continue;
            }
            let dirty = self
                .review_drafts
                .get(key)
                .is_some_and(|d| d.dirty || d.kept.is_some());
            let path = key.3.clone();
            let active = self.review_source.as_ref().is_some_and(|s| s.key == *key);
            let basename = crate::state::directory_basename(&path);
            let duplicate = self
                .editor_workspace
                .tabs
                .iter()
                .any(|tab| tab != key && crate::state::directory_basename(&tab.3) == basename);
            let label = format!(
                "{}{}",
                if dirty { "● " } else { "" },
                if duplicate {
                    path.clone()
                } else {
                    basename.to_string()
                }
            );
            let key = key.clone();
            row = row.child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .child(
                        Button::new(a, ("editor-tab", i), label)
                            .size(ControlSize::Sm)
                            .variant(if active {
                                ButtonVariant::Secondary
                            } else {
                                ButtonVariant::Ghost
                            })
                            .disabled(busy)
                            .on_click(cx.listener(move |app, _, window, cx| {
                                if !active {
                                    app.activate_editor_tab(&path, None, window, cx);
                                }
                            })),
                    )
                    .child(icon_button(
                        a,
                        ("close-editor-tab", i),
                        RcIcon::Close,
                        if dirty {
                            "Save or discard edits before closing"
                        } else {
                            "Close tab"
                        },
                        false,
                        busy || dirty,
                        cx.listener(move |app, _, window, cx| {
                            app.close_editor_tab(&key, window, cx)
                        }),
                    )),
            );
        }
        let mut body = div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(4.))
            .p(px(5.))
            .child(row);
        let Some(search) = search else {
            return body.into_any_element();
        };
        let mut modes = div().flex().flex_wrap().gap(px(3.));
        for (idx, (kind, label)) in MODES.iter().copied().enumerate() {
            modes = modes.child(
                Button::new(a, ("editor-mode", idx), label)
                    .size(ControlSize::Sm)
                    .variant(if kind == search.kind {
                        ButtonVariant::Secondary
                    } else {
                        ButtonVariant::Ghost
                    })
                    .disabled(needs_file(kind) && scope.3.is_empty())
                    .on_click(cx.listener(move |app, _, window, cx| {
                        if let Some(search) = &mut app.editor_workspace.search {
                            search.pending = None;
                            search.results = None;
                            search.kind = kind;
                            window.focus(&search.input.read(cx).focus_handle(cx), cx);
                            app.notify_workbench(cx);
                        }
                    })),
            );
        }
        body = body.child(modes).child(
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .child(div().flex_1().min_w_0().child(a.field(
                    "editor-query",
                    &search.input,
                    "Search saved files…",
                )))
                .child(
                    Button::new(a, "run-editor-search", "Search")
                        .size(ControlSize::Sm)
                        .disabled(
                            search.pending.is_some()
                                || (search.kind == EditorQuery::Text
                                    && search.input.read(cx).value().trim().is_empty()),
                        )
                        .on_click(
                            cx.listener(|app, _, window, cx| app.run_editor_search(window, cx)),
                        ),
                ),
        );
        let mut list = div()
            .id("editor-results")
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .max_h(px(210.));
        let mut message = if search.pending.is_some() {
            "Searching…"
        } else {
            "Search saved files. Press Enter to run."
        };
        if let Some(results) = &search.results {
            message = match results.status.as_str() {
                "no-server" => "No language server is available for this search.",
                "ready" if results.items.is_empty() => "No matches.",
                "ready" if results.truncated => "First 100 matches. Refine your search.",
                "ready" => "Saved files",
                _ => "Search unavailable.",
            };
            for (idx, hit) in results.items.iter().take(100).enumerate() {
                let Some(path) = source_path(&hit.path) else {
                    continue;
                };
                if hit.line == 0 || contains_secret(&hit.label) || contains_secret(&path) {
                    continue;
                }
                let line = (search.kind != EditorQuery::Files).then_some(hit.line);
                let label = if line.is_some() {
                    format!("{}:{}  {}", path, hit.line, hit.label)
                } else {
                    path.clone()
                };
                list = list.child(
                    div().flex_none().child(
                        Button::new(a, ("editor-hit", idx), label)
                            .size(ControlSize::Sm)
                            .variant(ButtonVariant::Ghost)
                            .disabled(busy)
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.activate_editor_tab(&path, line, window, cx)
                            })),
                    ),
                );
            }
        }
        body.child(Text::new(a, message).role(TextRole::Caption))
            .child(list)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{EditorQuery, State};
    use reddb_design_system_gpui::gpui::test::TestWindowExt as _;

    #[test]
    fn workspace_symbol_opens_an_unmodified_file_and_protects_dirty_tabs() {
        use std::{
            io::{Read, Write},
            net::TcpListener,
            time::{Duration, Instant},
        };
        let (mut app, handle, entity) = crate::tests_headless::open_headless_desktop();
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint =
            redcode_client::Endpoint::new(format!("http://{}", server.local_addr().unwrap()), None);
        let http = std::thread::spawn(move || {
            let results = r#"{"data":{"status":"ready","items":[{"path":"src/demo.rs","line":2,"label":"demo"}],"truncated":false}}"#;
            for (prefix, body) in [
                ("POST /api/experimental/fs/editor-search?location", results),
                (
                    "GET /api/fs/read/src/demo.rs?location",
                    "// 🚀\r\nfn demo() {}\r\n",
                ),
                (
                    "POST /api/experimental/fs/editor-check?location",
                    r#"{"data":{"status":"ready","items":[{"line":2,"message":"Missing name","severity":"error"}],"truncated":false}}"#,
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
                    if let Some(i) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                        if prefix.starts_with("GET") {
                            break;
                        }
                        if let Ok(value) =
                            serde_json::from_slice::<serde_json::Value>(&request[i + 4..])
                        {
                            if prefix.contains("editor-check") {
                                assert_eq!(value["path"], "src/demo.rs");
                                assert_eq!(value["text"], "// 🚀\nfn updated() {}\n");
                            } else {
                                assert_eq!(value["kind"], "symbols");
                                assert_eq!(value["query"], "demo");
                            }
                            break;
                        }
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
                desktop.toggle_editor_search(window, cx);
                let search = desktop.editor_workspace.search.as_mut().unwrap();
                search.kind = EditorQuery::Symbols;
                search
                    .input
                    .update(cx, |input, cx| input.set_value("demo", window, cx));
            });
            window.render_frame(cx);
        })
        .unwrap();
        app.update_window(handle, |_, window, cx| {
            entity.update(cx, |desktop, cx| desktop.run_editor_search(window, cx))
        })
        .unwrap();
        let until = Instant::now() + Duration::from_secs(20);
        for loaded in [false, true] {
            loop {
                app.run_until_parked();
                if app.update(|cx| {
                    let desktop = entity.read(cx);
                    if loaded {
                        desktop
                            .review_source
                            .as_ref()
                            .is_some_and(|s| matches!(s.state, State::Ready(..)))
                    } else {
                        desktop
                            .editor_workspace
                            .search
                            .as_ref()
                            .unwrap()
                            .results
                            .is_some()
                    }
                }) {
                    break;
                }
                assert!(Instant::now() < until, "editor navigation timeout");
                std::thread::yield_now();
            }
            app.update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                entity.update(cx, |desktop, cx| {
                    if !loaded {
                        let hit = &desktop
                            .editor_workspace
                            .search
                            .as_ref()
                            .unwrap()
                            .results
                            .as_ref()
                            .unwrap()
                            .items[0];
                        desktop.activate_editor_tab(&hit.path.clone(), Some(hit.line), window, cx);
                        return;
                    }
                    let source = desktop.review_source.as_ref().unwrap();
                    let key = source.key.clone();
                    let State::Ready(editor, _) = &source.state else {
                        unreachable!()
                    };
                    let editor = editor.clone();
                    assert_eq!(editor.read(cx).selected_value().as_ref(), "fn demo() {}");
                    assert_eq!(editor.read(cx).language_name().as_ref(), "rs");
                    assert!(desktop.active_session.diffs.is_empty());
                    desktop.toggle_live(window, cx);
                    desktop.edit_source(false, window, cx);
                    editor.update(cx, |e, cx| {
                        e.replace("fn updated() {}".to_owned(), window, cx)
                    });
                    assert!(desktop.editor_workspace.tabs.contains(&key));
                });
            })
            .unwrap();
        }
        loop {
            app.run_until_parked();
            if app.update(|cx| {
                let source = entity.read(cx).review_source.as_ref().unwrap();
                !source.markers.as_ref().unwrap().get_ranges(cx).is_empty()
            }) {
                break;
            }
            assert!(Instant::now() < until, "live diagnostic timeout");
            std::thread::sleep(Duration::from_millis(5));
        }
        app.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            entity.update(cx, |desktop, cx| {
                let source = desktop.review_source.as_ref().unwrap();
                let key = source.key.clone();
                let markers = source.markers.as_ref().unwrap().clone();
                let ranges = markers.get_ranges(cx);
                assert_eq!(
                    &"// 🚀\nfn updated() {}\n"[ranges[0].clone()],
                    "fn updated() {}"
                );
                desktop.toggle_live(window, cx);
                assert!(markers.get_ranges(cx).is_empty());
                assert!(desktop.review_drafts[&key].dirty);
                desktop.close_editor_tab(&key, window, cx);
                assert!(desktop.editor_workspace.tabs.contains(&key));
                desktop.toggle_editor_search(window, cx);
                desktop.review_source = None;
                desktop.toggle_editor_search(window, cx);
                let search = desktop.editor_workspace.search.as_ref().unwrap();
                assert!(search.scope.3.is_empty());
                assert!(search.results.is_none());
                desktop.activate_editor_tab(&key.3, None, window, cx);
                assert!(desktop.review_source.as_ref().unwrap().live.is_none());
                assert!(desktop.editor_workspace.search.is_none());
                assert_eq!(desktop.review_source.as_ref().unwrap().key, key);
                assert!(desktop.review_drafts[&key].dirty);
            })
        })
        .unwrap();
        http.join().unwrap();
    }

    #[test]
    fn saved_line_positions_are_one_based_utf8_and_bounded() {
        let text = "🚀\naβ\nlast";
        assert_eq!(&text[super::line_bytes(text, 2).unwrap()], "aβ");
        assert_eq!(&text[super::line_bytes(text, 3).unwrap()], "last");
        assert!(super::line_bytes(text, 0).is_none());
        assert!(super::line_bytes(text, 4).is_none());
    }
}
