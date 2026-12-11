//! 1:1 port of `packages/gui-extensions/src/microsoft-office/slide-fonts.ts`.

use super::fonts::{
    BundledFontFace, BundledFontScript, BundledFontStyle, load_face, presentation_face, script_face,
};
use super::slide_text::{DeckFamily, DeckText, FallbackScript, FontStyle};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use tokio::sync::watch;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Asynchronous loader for a bundled font face's raw bytes (defaults to [`load_face`]).
pub type FaceBytesLoader =
    Arc<dyn Fn(BundledFontFace) -> BoxFuture<Result<Vec<u8>, String>> + Send + Sync>;

/// Positioned text run in a laid-out slide (`PositionedTextRun` from `@betteroffice/pptx`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PositionedTextRun {
    pub font_id: u32,
    pub font_family: String,
    pub bold: bool,
    pub italic: bool,
    #[serde(default)]
    pub text: String,
}

/// Line of positioned text runs inside a [`SlidePrimitive::TextBox`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TextLine {
    pub runs: Vec<PositionedTextRun>,
}

/// Draw primitive in a laid-out slide (`SlidePrimitive` from `@betteroffice/pptx`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SlidePrimitive {
    TextBox { lines: Vec<TextLine> },
    Table { primitives: Vec<SlidePrimitive> },
    Chart { primitives: Vec<SlidePrimitive> },
    Other {
        #[serde(default)]
        data: Value,
    },
}

/// Laid-out slide frame returned by [`PresentationHandle::layout_slide`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SlideDisplayList {
    pub width: f64,
    pub height: f64,
    pub primitives: Vec<SlidePrimitive>,
}

/// Font face payload registered with a [`PresentationHandle`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegisteredFontFace {
    pub family: String,
    pub bold: bool,
    pub italic: bool,
    pub bytes: Vec<u8>,
}

/// Headless abstraction over `@betteroffice/pptx`'s `PresentationHandle`.
pub trait PresentationHandle: Send + Sync {
    fn register_font(&self, face: RegisteredFontFace) -> u32;
    fn register_fallback_font(&self, face: RegisteredFontFace) -> u32;
    fn layout_slide(&self, index: usize) -> SlideDisplayList;
}

/// Browser `FontFace` descriptor registered into a worker's [`FontFaceSet`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserFontDescriptor {
    pub family: String,
    pub weight: &'static str,
    pub style: &'static str,
    pub bytes: Vec<u8>,
}

/// Headless abstraction over the worker's `FontFaceSet` + `new FontFace(...).load()`.
pub trait FontFaceSet: Send + Sync {
    fn load_font(
        &self,
        descriptor: BrowserFontDescriptor,
    ) -> BoxFuture<Result<BrowserFontDescriptor, String>>;
    fn add(&self, face: BrowserFontDescriptor);
}

/// A face the deck asks for: a family it names, or the fallback for a script the Latin faces lack.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Want {
    Family(String),
    Script(FallbackScript),
}

/// A face registered with both the engine and the browser.
#[derive(Clone, Debug)]
struct Face {
    want: Want,
    style: FontStyle,
    css: String,
}

struct PreparedFace {
    key: String,
    want: Want,
    style: FontStyle,
    css: String,
    buffer: Vec<u8>,
    browser: BrowserFontDescriptor,
}

struct ReservedFace {
    source: BundledFontFace,
    want: Want,
    style: FontStyle,
    css: String,
    key: String,
}

struct SlideFontsState {
    faces: HashMap<u32, Face>,
    names: HashMap<String, String>,
    registered: HashSet<String>,
    loads: HashMap<String, watch::Receiver<bool>>,
    settled: HashSet<String>,
}

struct SlideFontsInner {
    deck: Arc<dyn PresentationHandle>,
    fonts: Arc<dyn FontFaceSet>,
    load_bytes: FaceBytesLoader,
    state: Mutex<SlideFontsState>,
}

/// Manages font loading, registration, and private CSS family renaming for one open PowerPoint deck.
#[derive(Clone)]
pub struct SlideFonts {
    inner: Arc<SlideFontsInner>,
}

fn to_bundled_script(script: FallbackScript) -> BundledFontScript {
    match script {
        FallbackScript::Hebrew => BundledFontScript::Hebrew,
        FallbackScript::Arabic => BundledFontScript::Arabic,
    }
}

fn want_key(want: &Want) -> String {
    match want {
        Want::Script(FallbackScript::Hebrew) => "script:hebrew".to_owned(),
        Want::Script(FallbackScript::Arabic) => "script:arabic".to_owned(),
        Want::Family(family) => format!("family:{}", family.to_lowercase()),
    }
}

fn face_key(want: &Want, style: FontStyle) -> String {
    format!("{}|{}|{}", want_key(want), style.bold, style.italic)
}

fn same_style(left: FontStyle, right: FontStyle) -> bool {
    left.bold == right.bold && left.italic == right.italic
}

fn collect_text_runs<'a>(primitives: &'a [SlidePrimitive], out: &mut Vec<&'a PositionedTextRun>) {
    for primitive in primitives {
        match primitive {
            SlidePrimitive::TextBox { lines } => {
                for line in lines {
                    for run in &line.runs {
                        out.push(run);
                    }
                }
            }
            SlidePrimitive::Table { primitives } | SlidePrimitive::Chart { primitives } => {
                collect_text_runs(primitives, out);
            }
            SlidePrimitive::Other { .. } => {}
        }
    }
}

fn default_face_loader() -> FaceBytesLoader {
    Arc::new(|source| {
        Box::pin(async move { load_face(&source).await.map_err(|e| e.to_string()) })
    })
}

/// Creates a [`SlideFonts`] coordinator using the default bundled font loader.
pub fn slide_fonts(
    deck: Arc<dyn PresentationHandle>,
    fonts: Arc<dyn FontFaceSet>,
) -> SlideFonts {
    slide_fonts_with_loader(deck, fonts, default_face_loader())
}

/// Creates a [`SlideFonts`] coordinator with a caller-provided bundled font byte loader.
pub fn slide_fonts_with_loader(
    deck: Arc<dyn PresentationHandle>,
    fonts: Arc<dyn FontFaceSet>,
    load_bytes: FaceBytesLoader,
) -> SlideFonts {
    SlideFonts {
        inner: Arc::new(SlideFontsInner {
            deck,
            fonts,
            load_bytes,
            state: Mutex::new(SlideFontsState {
                faces: HashMap::new(),
                names: HashMap::new(),
                registered: HashSet::new(),
                loads: HashMap::new(),
                settled: HashSet::new(),
            }),
        }),
    }
}

impl SlideFontsInner {
    /// Synchronously resolves source metadata and private CSS name in deterministic order before loading bytes.
    fn reserve(&self, want: &Want, requested: FontStyle) -> Option<ReservedFace> {
        let source = match want {
            Want::Script(script) => {
                script_face(to_bundled_script(*script), requested.bold, requested.italic)?
            }
            Want::Family(family) => presentation_face(family, requested.bold, requested.italic),
        };

        // A family without the requested style gets the face it has, which the browser then slants or emboldens.
        let style = FontStyle {
            bold: source.weight == 700,
            italic: source.style == BundledFontStyle::Italic,
        };

        let wkey = want_key(want);
        let key = face_key(want, style);

        let mut state = self.state.lock().unwrap();
        // The worker holds this deck's faces alone, so the names only need to differ from each other.
        let css = if let Some(existing) = state.names.get(&wkey) {
            existing.clone()
        } else {
            let assigned = format!("slide-{}", state.names.len());
            state.names.insert(wkey, assigned.clone());
            assigned
        };

        if state.registered.contains(&key) {
            return None;
        }

        Some(ReservedFace {
            source,
            want: want.clone(),
            style,
            css,
            key,
        })
    }

    async fn fetch_prepared(&self, reserved: ReservedFace) -> Option<PreparedFace> {
        let buffer = (self.load_bytes)(reserved.source).await.ok()?;
        let descriptor = BrowserFontDescriptor {
            family: reserved.css.clone(),
            weight: if reserved.style.bold { "700" } else { "400" },
            style: if reserved.style.italic {
                "italic"
            } else {
                "normal"
            },
            bytes: buffer.clone(),
        };
        let browser = self.fonts.load_font(descriptor).await.ok()?;

        Some(PreparedFace {
            key: reserved.key,
            want: reserved.want,
            style: reserved.style,
            css: reserved.css,
            buffer,
            browser,
        })
    }

    fn register_prepared(&self, prepared: PreparedFace) {
        {
            let mut state = self.state.lock().unwrap();
            if !state.registered.insert(prepared.key) {
                return;
            }
        }

        self.fonts.add(prepared.browser);

        let family = match &prepared.want {
            Want::Script(_) => prepared.css.clone(),
            Want::Family(name) => name.clone(),
        };
        let reg_face = RegisteredFontFace {
            family,
            bold: prepared.style.bold,
            italic: prepared.style.italic,
            bytes: prepared.buffer,
        };
        let font_id = match &prepared.want {
            Want::Script(_) => self.deck.register_fallback_font(reg_face),
            Want::Family(_) => self.deck.register_font(reg_face),
        };

        self.state.lock().unwrap().faces.insert(
            font_id,
            Face {
                want: prepared.want,
                style: prepared.style,
                css: prepared.css,
            },
        );
    }

    async fn request(self: &Arc<Self>, want: Want, style: FontStyle) {
        let key = face_key(&want, style);
        let mut rx = {
            let mut state = self.state.lock().unwrap();
            if let Some(rx) = state.loads.get(&key) {
                rx.clone()
            } else {
                let (tx, rx) = watch::channel(false);
                state.loads.insert(key.clone(), rx.clone());
                let inner = Arc::clone(self);
                let key_clone = key.clone();
                let want_clone = want.clone();
                tokio::spawn(async move {
                    if let Some(reserved) = inner.reserve(&want_clone, style)
                        && let Some(prepared) = inner.fetch_prepared(reserved).await
                    {
                        inner.register_prepared(prepared);
                    }
                    inner.state.lock().unwrap().settled.insert(key_clone);
                    let _ = tx.send(true);
                });
                rx
            }
        };

        while !*rx.borrow() {
            if rx.changed().await.is_err() {
                break;
            }
        }
    }

    fn missing(&self, primitives: &[SlidePrimitive]) -> Vec<(Want, FontStyle)> {
        let mut runs = Vec::new();
        collect_text_runs(primitives, &mut runs);
        let state = self.state.lock().unwrap();
        let mut wanted = Vec::new();
        for run in runs {
            let Some(face) = state.faces.get(&run.font_id) else {
                continue;
            };
            let style = FontStyle {
                bold: run.bold,
                italic: run.italic,
            };
            if same_style(face.style, style) || state.settled.contains(&face_key(&face.want, style))
            {
                continue;
            }
            wanted.push((face.want.clone(), style));
        }
        wanted
    }

    fn rename_primitive(faces: &HashMap<u32, Face>, primitive: SlidePrimitive) -> SlidePrimitive {
        match primitive {
            SlidePrimitive::TextBox { lines } => SlidePrimitive::TextBox {
                lines: lines
                    .into_iter()
                    .map(|line| TextLine {
                        runs: line
                            .runs
                            .into_iter()
                            .map(|mut run| {
                                if let Some(face) = faces.get(&run.font_id) {
                                    run.font_family = face.css.clone();
                                }
                                run
                            })
                            .collect(),
                    })
                    .collect(),
            },
            SlidePrimitive::Table { primitives } => SlidePrimitive::Table {
                primitives: primitives
                    .into_iter()
                    .map(|p| Self::rename_primitive(faces, p))
                    .collect(),
            },
            SlidePrimitive::Chart { primitives } => SlidePrimitive::Chart {
                primitives: primitives
                    .into_iter()
                    .map(|p| Self::rename_primitive(faces, p))
                    .collect(),
            },
            other @ SlidePrimitive::Other { .. } => other,
        }
    }
}

impl SlideFonts {
    /// Registers the faces the deck's text names, in the order `text` ranks them: the engine draws
    /// every family it cannot find with the first. Resolves once each face has loaded or failed.
    pub async fn load(&self, text: &DeckText) {
        let regular = FontStyle {
            bold: false,
            italic: false,
        };
        // The engine lays no text out without a face, so a deck that names none gets PowerPoint's own default.
        let default_families = [DeckFamily {
            name: "Calibri".to_owned(),
            styles: vec![regular],
        }];
        let families = if text.families.is_empty() {
            &default_families[..]
        } else {
            &text.families[..]
        };

        let mut wants: Vec<(Want, FontStyle)> = Vec::new();
        for family in families {
            for &style in &family.styles {
                wants.push((Want::Family(family.name.clone()), style));
            }
        }
        for &script in &text.scripts {
            wants.push((Want::Script(script), regular));
        }

        // Reserve private CSS names synchronously in `wants` order, then load bytes & browser faces concurrently.
        let reserved: Vec<Option<ReservedFace>> = wants
            .iter()
            .map(|(want, style)| self.inner.reserve(want, *style))
            .collect();

        let mut tasks = Vec::with_capacity(reserved.len());
        for entry in reserved {
            let inner = Arc::clone(&self.inner);
            tasks.push(tokio::spawn(async move {
                match entry {
                    Some(res) => inner.fetch_prepared(res).await,
                    None => None,
                }
            }));
        }

        let mut prepared = Vec::with_capacity(tasks.len());
        for task in tasks {
            prepared.push(task.await.ok().flatten());
        }

        for item in prepared.into_iter().flatten() {
            self.inner.register_prepared(item);
        }

        let mut state = self.inner.state.lock().unwrap();
        let (_done_tx, done_rx) = watch::channel(true);
        for (want, style) in &wants {
            let key = face_key(want, *style);
            state.loads.insert(key.clone(), done_rx.clone());
            state.settled.insert(key);
        }
    }

    /// Lays a slide out. When its text asks for a style a registered face lacks, such as a bold the
    /// title style inherits, that face loads and the slide lays out again. The frame names the
    /// browser's faces, ready to paint.
    pub async fn layout(&self, index: usize) -> SlideDisplayList {
        for rounds in (0..=2).rev() {
            let frame = self.inner.deck.layout_slide(index);
            let wanted = if rounds == 0 {
                Vec::new()
            } else {
                self.inner.missing(&frame.primitives)
            };

            if wanted.is_empty() {
                let faces = self.inner.state.lock().unwrap().faces.clone();
                return SlideDisplayList {
                    width: frame.width,
                    height: frame.height,
                    primitives: frame
                        .primitives
                        .into_iter()
                        .map(|p| SlideFontsInner::rename_primitive(&faces, p))
                        .collect(),
                };
            }

            let mut tasks = Vec::with_capacity(wanted.len());
            for (want, style) in wanted {
                let inner = Arc::clone(&self.inner);
                tasks.push(tokio::spawn(async move {
                    inner.request(want, style).await;
                }));
            }
            for task in tasks {
                let _ = task.await;
            }
        }

        unreachable!("loop always terminates at rounds == 0")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

    struct MockFontSet {
        added: Mutex<Vec<BrowserFontDescriptor>>,
        fail_family: Mutex<Option<String>>,
    }

    impl MockFontSet {
        fn new() -> Self {
            Self {
                added: Mutex::new(Vec::new()),
                fail_family: Mutex::new(None),
            }
        }
    }

    impl FontFaceSet for MockFontSet {
        fn load_font(
            &self,
            descriptor: BrowserFontDescriptor,
        ) -> BoxFuture<Result<BrowserFontDescriptor, String>> {
            let fail = self.fail_family.lock().unwrap().clone();
            Box::pin(async move {
                if fail.as_deref() == Some(descriptor.family.as_str()) {
                    return Err("load failed".to_owned());
                }
                Ok(descriptor)
            })
        }

        fn add(&self, face: BrowserFontDescriptor) {
            self.added.lock().unwrap().push(face);
        }
    }

    struct MockPresentation {
        next_id: AtomicU32,
        registered: Mutex<Vec<(u32, RegisteredFontFace, bool)>>,
        layout_calls: AtomicUsize,
    }

    impl MockPresentation {
        fn new() -> Self {
            Self {
                next_id: AtomicU32::new(1),
                registered: Mutex::new(Vec::new()),
                layout_calls: AtomicUsize::new(0),
            }
        }
    }

    impl PresentationHandle for MockPresentation {
        fn register_font(&self, face: RegisteredFontFace) -> u32 {
            let id = self.next_id.fetch_add(1, Ordering::SeqCst);
            self.registered.lock().unwrap().push((id, face, false));
            id
        }

        fn register_fallback_font(&self, face: RegisteredFontFace) -> u32 {
            let id = self.next_id.fetch_add(1, Ordering::SeqCst);
            self.registered.lock().unwrap().push((id, face, true));
            id
        }

        fn layout_slide(&self, _index: usize) -> SlideDisplayList {
            self.layout_calls.fetch_add(1, Ordering::SeqCst);
            let regs = self.registered.lock().unwrap();
            // First regular font is id=1. If a bold variant of the same family was registered later, use it!
            let bold_id = regs
                .iter()
                .find(|(_, f, fb)| !fb && f.bold && !f.italic)
                .map(|(id, _, _)| *id)
                .unwrap_or(1);

            SlideDisplayList {
                width: 960.0,
                height: 540.0,
                primitives: vec![
                    SlidePrimitive::TextBox {
                        lines: vec![TextLine {
                            runs: vec![
                                PositionedTextRun {
                                    font_id: 1,
                                    font_family: "Arial".to_owned(),
                                    bold: false,
                                    italic: false,
                                    text: "body".to_owned(),
                                },
                                PositionedTextRun {
                                    font_id: bold_id,
                                    font_family: "Arial".to_owned(),
                                    bold: true,
                                    italic: false,
                                    text: "title".to_owned(),
                                },
                            ],
                        }],
                    },
                    SlidePrimitive::Table {
                        primitives: vec![SlidePrimitive::TextBox {
                            lines: vec![TextLine {
                                runs: vec![PositionedTextRun {
                                    font_id: 1,
                                    font_family: "Arial".to_owned(),
                                    bold: false,
                                    italic: false,
                                    text: "cell".to_owned(),
                                }],
                            }],
                        }],
                    },
                ],
            }
        }
    }

    fn fake_loader(calls: Arc<AtomicUsize>) -> FaceBytesLoader {
        Arc::new(move |face| {
            calls.fetch_add(1, Ordering::SeqCst);
            Box::pin(async move { Ok(face.file.as_bytes().to_vec()) })
        })
    }

    #[tokio::test]
    async fn loads_ranked_families_and_scripts_in_order_and_defaults_empty_deck_to_calibri() {
        let deck = Arc::new(MockPresentation::new());
        let fonts = Arc::new(MockFontSet::new());
        let load_calls = Arc::new(AtomicUsize::new(0));
        let mgr = slide_fonts_with_loader(
            Arc::clone(&deck) as Arc<dyn PresentationHandle>,
            Arc::clone(&fonts) as Arc<dyn FontFaceSet>,
            fake_loader(Arc::clone(&load_calls)),
        );

        // Empty deck falls back to Calibri regular.
        mgr.load(&DeckText {
            families: Vec::new(),
            scripts: vec![FallbackScript::Hebrew],
            hidden: Vec::new(),
        })
        .await;

        let regs = deck.registered.lock().unwrap();
        assert_eq!(regs.len(), 2);
        assert_eq!(regs[0].1.family, "Calibri");
        assert!(!regs[0].2);
        // Script fallback registers under its private CSS name as a fallback font.
        assert_eq!(regs[1].1.family, "slide-1");
        assert!(regs[1].2);

        let added = fonts.added.lock().unwrap();
        assert_eq!(added.len(), 2);
        assert_eq!(added[0].family, "slide-0");
        assert_eq!(added[0].weight, "400");
        assert_eq!(added[1].family, "slide-1");
    }

    #[tokio::test]
    async fn layout_lazily_loads_missing_bold_style_relays_out_and_renames_families_recursively() {
        let deck = Arc::new(MockPresentation::new());
        let fonts = Arc::new(MockFontSet::new());
        let load_calls = Arc::new(AtomicUsize::new(0));
        let mgr = slide_fonts_with_loader(
            Arc::clone(&deck) as Arc<dyn PresentationHandle>,
            Arc::clone(&fonts) as Arc<dyn FontFaceSet>,
            fake_loader(Arc::clone(&load_calls)),
        );

        mgr.load(&DeckText {
            families: vec![DeckFamily {
                name: "Arial".to_owned(),
                styles: vec![FontStyle {
                    bold: false,
                    italic: false,
                }],
            }],
            scripts: Vec::new(),
            hidden: vec![false],
        })
        .await;

        // First layout sees bold run drawn with regular font_id=1, triggers bold load, and lays out a second time.
        let frame = mgr.layout(0).await;
        assert_eq!(deck.layout_calls.load(Ordering::SeqCst), 2);
        assert_eq!(deck.registered.lock().unwrap().len(), 2);
        assert!(deck.registered.lock().unwrap()[1].1.bold);

        // All runs (including nested table cells) are renamed to private CSS name "slide-0".
        match &frame.primitives[0] {
            SlidePrimitive::TextBox { lines } => {
                assert_eq!(lines[0].runs[0].font_family, "slide-0");
                assert_eq!(lines[0].runs[1].font_family, "slide-0");
                assert_eq!(lines[0].runs[1].font_id, 2);
            }
            other => panic!("unexpected primitive: {other:?}"),
        }
        match &frame.primitives[1] {
            SlidePrimitive::Table { primitives } => match &primitives[0] {
                SlidePrimitive::TextBox { lines } => {
                    assert_eq!(lines[0].runs[0].font_family, "slide-0");
                }
                other => panic!("unexpected table child: {other:?}"),
            },
            other => panic!("unexpected primitive: {other:?}"),
        }
    }

    #[tokio::test]
    async fn failed_browser_font_load_skips_registration_and_settles_without_retrying() {
        let deck = Arc::new(MockPresentation::new());
        let fonts = Arc::new(MockFontSet::new());
        *fonts.fail_family.lock().unwrap() = Some("slide-0".to_owned());
        let load_calls = Arc::new(AtomicUsize::new(0));
        let mgr = slide_fonts_with_loader(
            Arc::clone(&deck) as Arc<dyn PresentationHandle>,
            Arc::clone(&fonts) as Arc<dyn FontFaceSet>,
            fake_loader(Arc::clone(&load_calls)),
        );

        mgr.load(&DeckText {
            families: vec![DeckFamily {
                name: "Arial".to_owned(),
                styles: vec![FontStyle {
                    bold: false,
                    italic: false,
                }],
            }],
            scripts: Vec::new(),
            hidden: vec![false],
        })
        .await;

        assert!(deck.registered.lock().unwrap().is_empty());
        assert!(fonts.added.lock().unwrap().is_empty());
        let frame = mgr.layout(0).await;
        assert_eq!(deck.layout_calls.load(Ordering::SeqCst), 1);
        match &frame.primitives[0] {
            SlidePrimitive::TextBox { lines } => {
                assert_eq!(lines[0].runs[0].font_family, "Arial");
            }
            other => panic!("unexpected primitive: {other:?}"),
        }
    }
}
