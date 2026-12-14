//! The editor asks for contiguous visible rows. Reuse the diff scanner and
//! hold a shared rope snapshot so typing never copies a large file.
use super::*;
use crate::syntax::{SyntaxPalette, highlight_source};
use reddb_design_system_gpui::gpui::component::input::{
    FoldRange, HighlightStyleResolver, InputEdit, InputHighlighter,
};
use std::rc::Rc;

struct SourceHighlighter {
    text: Rope,
    language: SharedString,
    palette: SyntaxPalette,
}

impl InputHighlighter for SourceHighlighter {
    fn language(&self) -> SharedString {
        self.language.clone()
    }

    fn update(
        &mut self,
        _: Option<InputEdit>,
        text: &Rope,
        _: bool,
        _: &mut Window,
        _: &mut Context<EditorState>,
    ) {
        self.text = text.clone();
    }

    fn styles(
        &self,
        range: &Range<usize>,
        _: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        if range.end > self.text.len() || range.len() > 65536 {
            return vec![(range.clone(), HighlightStyle::default())];
        }
        // Include preceding rows for multiline comments on ordinary files.
        let start = if range.end <= 65536 { 0 } else { range.start };
        let text = self.text.slice(start..range.end).to_string();
        runs(&self.language, &text, self.palette, start, range)
    }

    fn fold_ranges(&self, _: &Rope) -> Vec<FoldRange> {
        Vec::new()
    }
}

fn runs(
    lang: &str,
    text: &str,
    palette: SyntaxPalette,
    offset: usize,
    range: &Range<usize>,
) -> Vec<(Range<usize>, HighlightStyle)> {
    let mut cursor = range.start;
    let mut result = Vec::new();
    for (span, style) in highlight_source(lang, text, palette) {
        let start = (span.start + offset).max(cursor);
        let end = (span.end + offset).min(range.end);
        if start >= end {
            continue;
        }
        if start > cursor {
            result.push((cursor..start, HighlightStyle::default()));
        }
        result.push((start..end, style));
        cursor = end;
    }
    if cursor < range.end {
        result.push((cursor..range.end, HighlightStyle::default()));
    }
    result
}

pub(super) fn install(
    state: &mut EditorState,
    file: &str,
    palette: SyntaxPalette,
    cx: &mut Context<EditorState>,
) {
    let lang = std::path::Path::new(file)
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("text")
        .to_ascii_lowercase();
    state.set_highlighter(lang, cx);
    let text = state.text().clone();
    state.set_highlighter_factory(
        Rc::new(move |language| {
            Some(Box::new(SourceHighlighter {
                text: text.clone(),
                language: language.to_owned().into(),
                palette,
            }))
        }),
        cx,
    );
}

impl RedcodeDesktop {
    pub(crate) fn refresh_editor_palette(&self, cx: &mut Context<Self>) {
        let palette = SyntaxPalette::from_appearance(&self.skin);
        if let Some(source) = &self.review_source
            && let State::Ready(editor, _) = &source.state
            && !self.review_drafts.contains_key(&source.key)
        {
            editor.update(cx, |state, cx| install(state, &source.file, palette, cx));
        }
        for (key, draft) in &self.review_drafts {
            draft
                .editor
                .update(cx, |state, cx| install(state, &key.3, palette, cx));
            if let Some(disk) = &draft.disk {
                disk.editor
                    .update(cx, |state, cx| install(state, &key.3, palette, cx));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::runs;
    use crate::syntax::SyntaxPalette;
    #[test]
    fn visible_styles_cover_utf8_and_unstyled_gaps() {
        let (mut app, _, entity) = crate::tests_headless::open_headless_desktop();
        app.update(|cx| {
            let palette = SyntaxPalette::from_appearance(&entity.read(cx).skin);
            for (ext, body) in [("rs", "fn f() { let x = 2; }"), ("ts", "const x = 'é'")] {
                let text = format!("// 🚀\n{body}");
                let start = text.len() - body.len();
                let spans = runs(ext, &text, palette, 0, &(start..text.len()));
                assert_eq!(spans[0].0.start, start);
                assert_eq!(spans[0].1.color, Some(palette.keyword));
                assert_eq!(spans.last().unwrap().0.end, text.len());
                assert!(spans.windows(2).all(|w| w[0].0.end == w[1].0.start));
                assert!(
                    spans
                        .iter()
                        .all(|(span, _)| text.get(span.clone()).is_some())
                );
            }
        });
    }
}
