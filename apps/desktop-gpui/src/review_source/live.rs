use super::*;
use redcode_client::client::EditorDiagnostics;
use reddb_design_system_gpui::gpui::component::input::{RopeExt, TextDecoration};
use std::time::Duration;

pub(super) struct Live {
    token: Arc<()>,
    abort: tokio::task::AbortHandle,
    report: Option<EditorDiagnostics>,
}

impl Drop for Live {
    fn drop(&mut self) {
        self.abort.abort();
    }
}

fn line_range(text: &Rope, line: usize) -> Option<Range<usize>> {
    let row = line.checked_sub(1)?;
    (row < text.lines_len()).then(|| text.line_start_offset(row)..text.line_end_offset(row))
}

fn decorations(report: &EditorDiagnostics, text: &Rope, skin: &Appearance) -> Vec<TextDecoration> {
    let palette = skin.palette();
    report
        .items
        .iter()
        .filter_map(|item| {
            let color = match item.severity.as_str() {
                "error" => palette.danger.gpui(),
                "warning" => skin
                    .series_color(reddb_design_system_gpui::SeriesRole::Five)
                    .gpui(),
                _ => palette.primary.gpui(),
            };
            Some(TextDecoration::new(
                line_range(text, item.line)?,
                HighlightStyle {
                    underline: Some(UnderlineStyle {
                        color: Some(color),
                        thickness: px(1.),
                        wavy: true,
                    }),
                    ..Default::default()
                },
            ))
        })
        .collect()
}

impl RedcodeDesktop {
    pub(super) fn toggle_live(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(source) = &mut self.review_source else {
            return;
        };
        if source.live.take().is_some() {
            if let Some(markers) = &source.markers {
                markers.clear(cx);
            }
            self.notify_workbench(cx);
        } else {
            self.schedule_live(window, cx);
        }
    }

    pub(super) fn schedule_live(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(source) = &self.review_source else {
            return;
        };
        if !self.client.is_loopback() || !source.current(self, cx) {
            return;
        }
        let State::Ready(editor, _) = &source.state else {
            return;
        };
        let snapshot = editor.read(cx).text().clone();
        if let Some(markers) = &source.markers {
            markers.clear(cx);
        }
        let key = source.key.clone();
        let client = self.client.clone();
        let token = Arc::new(());
        let request = self.runtime.spawn(async move {
            tokio::time::sleep(Duration::from_millis(500)).await;
            if snapshot.len() > 512 * 1024 {
                return None;
            }
            let text = snapshot.to_string();
            if text.contains(['\r', '\0']) || contains_secret(&text) {
                return None;
            }
            client.editor_check(&key.1, &key.3, &text).await.ok()
        });
        self.review_source.as_mut().unwrap().live = Some(Live {
            token: token.clone(),
            abort: request.abort_handle(),
            report: None,
        });
        self.notify_workbench(cx);
        cx.spawn_in(window, async move |owner, cx| {
            let Ok(response) = request.await else { return };
            let _ = owner.update_in(cx, |app, _, cx| {
                let Some(source) = &app.review_source else {
                    return;
                };
                if !source.current(app, cx) {
                    return;
                }
                let Some(source) = &mut app.review_source else {
                    return;
                };
                let Some(live) = &mut source.live else { return };
                if !Arc::ptr_eq(&token, &live.token) {
                    return;
                }
                let State::Ready(editor, _) = &source.state else {
                    return;
                };
                let mut report = response.unwrap_or_else(|| EditorDiagnostics {
                    status: "unavailable".into(),
                    items: Vec::new(),
                    truncated: false,
                });
                report.items.truncate(100);
                report.items.retain(|item| {
                    report.status == "ready"
                        && !contains_secret(&item.message)
                        && line_range(editor.read(cx).text(), item.line).is_some()
                });
                if let Some(markers) = &source.markers {
                    let spans = decorations(&report, editor.read(cx).text(), &app.skin);
                    markers.set(spans, cx);
                }
                live.report = Some(report);
                app.notify_workbench(cx);
            });
        })
        .detach();
    }

    pub(super) fn render_live(
        &self,
        source: &Source,
        a: &Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut row = div().flex().items_center().gap(px(6.)).child(
            Button::new(a, "live-checks", "Live checks")
                .size(ControlSize::Sm)
                .variant(if source.live.is_some() {
                    ButtonVariant::Secondary
                } else {
                    ButtonVariant::Ghost
                })
                .on_click(cx.listener(|app, _, window, cx| app.toggle_live(window, cx))),
        );
        let Some(live) = &source.live else {
            return row.into_any_element();
        };
        let status = match &live.report {
            None => "Checking…".into(),
            Some(r) if r.status == "no-server" => "No local language server available.".into(),
            Some(r) if r.status != "ready" => "Unable to check this buffer.".into(),
            Some(r) if r.items.is_empty() => "No issues reported.".into(),
            Some(r) if r.truncated => "First 100 issues".into(),
            Some(r) => format!("Issues · {}", r.items.len()),
        };
        row = row.child(Text::new(a, status).role(TextRole::Caption));
        let mut body = div().flex_none().flex().flex_col().child(row);
        if let Some(report) = &live.report
            && !report.items.is_empty()
        {
            let mut list = div()
                .id("live-results")
                .max_h(px(112.))
                .overflow_y_scroll()
                .flex()
                .flex_col();
            for (i, issue) in report.items.iter().enumerate() {
                let severity = match issue.severity.as_str() {
                    "error" => "Error",
                    "warning" => "Warning",
                    _ => "Info",
                };
                let line = issue.line;
                let token = live.token.clone();
                list = list.child(
                    div().flex_none().child(
                        Button::new(
                            a,
                            ("live-result", i),
                            format!("L{line} · {severity} · {}", issue.message),
                        )
                        .size(ControlSize::Sm)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(
                            move |app, _, window, cx| {
                                if let Some(Source {
                                    live: Some(live),
                                    state: State::Ready(editor, _),
                                    ..
                                }) = &app.review_source
                                    && Arc::ptr_eq(&token, &live.token)
                                {
                                    editor.update(cx, |state, cx| {
                                        if let Some(range) = line_range(state.text(), line) {
                                            state.set_selected_range(range, cx);
                                            state.focus(window, cx);
                                        }
                                    });
                                }
                            },
                        )),
                    ),
                );
            }
            body = body.child(list);
        }
        body.into_any_element()
    }
}
