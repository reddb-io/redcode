//! Isolated GPUI editor probe. It never opens a workspace, writes a file or starts a server.
use reddb_design_system_gpui::gpui::{
    self, AppContext as _, Bounds, Context, Entity, HeadlessAppContext, IntoElement, Render,
    Window, WindowBounds, WindowOptions,
    component::input::{Editor, EditorState, Redo, Undo},
    point, px, size,
    test::TestWindowExt as _,
};
use reddb_design_system_gpui::{Appearance, Assets, Scheme};
use serde::Deserialize;
use std::{ops::Range, sync::Arc};

#[derive(Deserialize)]
struct Suite {
    version: u64,
    prefix: String,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Case {
    name: String,
    source: String,
    from16: usize,
    to16: usize,
    insert: String,
    expected: Option<String>,
    #[serde(default)]
    prefix_lines: usize,
    base_version: Option<u64>,
}

// Deliberately simple boundary oracle for the lab. A production adapter needs indexed conversions.
fn byte_at(text: &str, offset: usize) -> Option<usize> {
    let mut units = 0;
    for (i, ch) in text.char_indices() {
        if units == offset {
            return Some(i);
        }
        units += ch.len_utf16();
        if units > offset {
            return None;
        }
    }
    (units == offset).then_some(text.len())
}

fn selection(case: &Case, version: u64, source: &str, prefix: &str) -> Option<Range<usize>> {
    if case.base_version.unwrap_or(version) != version || case.from16 > case.to16 {
        return None;
    }
    let rest = case.source.replace("\r\n", "");
    if rest.contains('\r') || (case.source.contains("\r\n") && rest.contains('\n')) {
        return None;
    }
    let base = prefix.encode_utf16().count();
    Some(byte_at(source, base + case.from16)?..byte_at(source, base + case.to16)?)
}

// Projects read-only excerpts. Only a proposal contained in one versioned span
// can become an ordinary edit on the owning source document.
#[derive(Deserialize)]
struct Review {
    files: Vec<Document>,
    excerpts: Vec<Excerpt>,
    separator: String,
    projection: String,
    cases: Vec<Proposal>,
}

#[derive(Deserialize)]
struct Document {
    id: String,
    text: String,
    version: u64,
}

#[derive(Deserialize)]
struct Excerpt {
    id: String,
    line: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Proposal {
    name: String,
    from16: usize,
    to16: usize,
    insert: String,
    base_version: u64,
    target: Option<String>,
    expected: Option<String>,
    reject: Option<String>,
}

struct Span<'a> {
    file: &'a Document,
    view: Range<usize>,
    source: usize,
}

fn review_cases() -> (Vec<Case>, usize) {
    let review: Review = serde_json::from_str(include_str!(
        "../../../experiments/editor-parity/review.json"
    ))
    .unwrap();
    let mut projection = String::new();
    let mut spans = Vec::new();
    for excerpt in review.excerpts {
        let file = review
            .files
            .iter()
            .find(|f| f.id == excerpt.id)
            .expect("unknown file");
        let line = file
            .text
            .split('\n')
            .nth(excerpt.line)
            .expect("missing line");
        if !spans.is_empty() {
            projection.push_str(&review.separator);
        }
        let start = projection.encode_utf16().count();
        projection.push_str(line);
        spans.push(Span {
            file,
            view: start..projection.encode_utf16().count(),
            source: file
                .text
                .split_inclusive('\n')
                .take(excerpt.line)
                .map(|l| l.encode_utf16().count())
                .sum(),
        });
    }
    assert_eq!(projection, review.projection);
    let mut accepted = Vec::new();
    let mut rejected = 0;
    for p in review.cases {
        let target = spans
            .iter()
            .find(|s| p.from16 <= p.to16 && s.view.start <= p.from16 && p.to16 <= s.view.end)
            .ok_or("boundary")
            .and_then(|span| {
                if p.base_version == span.file.version {
                    Ok(span)
                } else {
                    Err("stale")
                }
            });
        match target {
            Err(reason) => {
                assert_eq!(p.reject.as_deref(), Some(reason), "{}", p.name);
                println!("PASS rejected {}", p.name);
                rejected += 1;
            }
            Ok(span) => {
                assert!(p.reject.is_none());
                assert_eq!(p.target.as_deref(), Some(span.file.id.as_str()));
                accepted.push(Case {
                    name: p.name,
                    source: span.file.text.clone(),
                    from16: span.source + (p.from16 - span.view.start),
                    to16: span.source + (p.to16 - span.view.start),
                    insert: p.insert,
                    expected: Some(p.expected.expect("missing source result")),
                    prefix_lines: 0,
                    base_version: None,
                });
            }
        }
    }
    (accepted, rejected)
}

struct Pane(Entity<EditorState>);

impl Render for Pane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Editor::new(&self.0).h(px(440.))
    }
}

fn main() {
    let mut suite: Suite = serde_json::from_str(include_str!(
        "../../../experiments/editor-parity/cases.json"
    ))
    .unwrap();
    let (proposals, rejected) = review_cases();
    suite.cases.extend(proposals);
    let text = gpui::platform::current_platform(true).text_system();
    let mut app = HeadlessAppContext::with_asset_source(text, Arc::new(Assets));
    let (handle, pane) = app
        .update(|cx| {
            let _skin = Appearance::initialize(cx, Scheme::Dark);
            gpui::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds {
                        origin: point(px(0.), px(0.)),
                        size: size(px(820.), px(460.)),
                    })),
                    show: false,
                    focus: false,
                    ..Default::default()
                },
                cx,
                |window, cx| {
                    let initial = cx.new(|cx| EditorState::new(window, cx));
                    cx.new(|_| Pane(initial))
                },
            )
        })
        .unwrap();

    for case in &suite.cases {
        let eol = if case.source.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let prefix = suite.prefix.repeat(case.prefix_lines);
        let doc = format!("{}{}", prefix, case.source.replace("\r\n", "\n"));
        let Some(range) = selection(case, suite.version, &doc, &prefix) else {
            assert!(
                case.expected.is_none(),
                "unexpected rejection: {}",
                case.name
            );
            println!("PASS rejected {}", case.name);
            continue;
        };
        let expected = format!(
            "{}{}",
            prefix,
            case.expected.as_ref().expect("invalid edit admitted")
        );
        let caret = range.start + case.insert.len();
        let mut visible = None;
        app.update_window(handle, |_, window, cx| {
            let buffer = cx.new(|cx| {
                EditorState::new(window, cx)
                    .line_number(true)
                    .soft_wrap(false)
                    .default_value(doc.clone())
            });
            pane.update(cx, |pane, cx| {
                pane.0 = buffer.clone();
                cx.notify();
            });
            buffer.update(cx, |state, cx| state.focus(window, cx));
            window.render_frame(cx);
            visible = buffer.read(cx).visible_row_range();
            buffer.update(cx, |state, cx| {
                state.set_selected_range(range.clone(), cx);
                state.replace(case.insert.clone(), window, cx);
            });
            window.render_frame(cx);
            let actual = buffer.read(cx).value().to_string().replace('\n', eol);
            assert!(actual == expected, "wrong edit: {}", case.name);
            assert_eq!(buffer.read(cx).cursor(), caret, "caret: {}", case.name);
            window.dispatch_action(Box::new(Undo), cx);
        })
        .unwrap();
        app.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let state = pane.read(cx).0.read(cx);
            assert!(state.value().as_ref() == doc, "undo: {}", case.name);
            window.dispatch_action(Box::new(Redo), cx);
        })
        .unwrap();
        app.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let state = pane.read(cx).0.read(cx);
            assert!(
                state.value().to_string().replace('\n', eol) == expected,
                "redo: {}",
                case.name
            );
        })
        .unwrap();
        if case.prefix_lines > 0 {
            let rows = visible.expect("viewport must be measured").len();
            assert!((1..case.prefix_lines).contains(&rows));
            println!("GPUI visible rows before edit: {rows}");
        }
        println!("PASS edit + caret + undo + redo {}", case.name);
    }
    println!("GPUI: {} cases passed", suite.cases.len() + rejected);
}
