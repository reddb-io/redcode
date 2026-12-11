//! 1:1 port of `packages/gui-extensions/src/microsoft-office/fonts.ts`.

use anyhow::{Result, anyhow, bail};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// Script bucket a bundled face provides glyph coverage for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BundledFontScript {
    #[serde(rename = "cjk-sc")]
    CjkSc,
    #[serde(rename = "cjk-tc")]
    CjkTc,
    #[serde(rename = "cjk-jp")]
    CjkJp,
    #[serde(rename = "cjk-kr")]
    CjkKr,
    #[serde(rename = "arabic")]
    Arabic,
    #[serde(rename = "hebrew")]
    Hebrew,
}

impl BundledFontScript {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CjkSc => "cjk-sc",
            Self::CjkTc => "cjk-tc",
            Self::CjkJp => "cjk-jp",
            Self::CjkKr => "cjk-kr",
            Self::Arabic => "arabic",
            Self::Hebrew => "hebrew",
        }
    }

    pub fn is_cjk(self) -> bool {
        self.as_str().starts_with("cjk-")
    }
}

/// Font slant style of a bundled face.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BundledFontStyle {
    Normal,
    Italic,
}

/// The Office application whose font substitution a last-resort pick follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LastResortOffice {
    Powerpoint,
    Word,
}

/// One bundled font binary and the Word font(s) it stands in for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BundledFontFace {
    pub family: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metric_compat_with: Option<&'static str>,
    pub weight: u16,
    pub style: BundledFontStyle,
    pub file: &'static str,
    pub byte_length: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub script: Option<BundledFontScript>,
}

const fn face(
    family: &'static str,
    metric_compat_with: Option<&'static str>,
    weight: u16,
    style: BundledFontStyle,
    file: &'static str,
    byte_length: usize,
    script: Option<BundledFontScript>,
) -> BundledFontFace {
    BundledFontFace {
        family,
        metric_compat_with,
        weight,
        style,
        file,
        byte_length,
        script,
    }
}

/// Complete manifest of bundled faces from `@betteroffice/fonts`.
pub const BUNDLED_FONTS: &[BundledFontFace] = &[
    // Carlito (Calibri)
    face("Carlito", Some("Calibri"), 400, BundledFontStyle::Normal, "Carlito-Regular.ttf", 628_032, None),
    face("Carlito", Some("Calibri"), 700, BundledFontStyle::Normal, "Carlito-Bold.ttf", 682_468, None),
    face("Carlito", Some("Calibri"), 400, BundledFontStyle::Italic, "Carlito-Italic.ttf", 615_236, None),
    face("Carlito", Some("Calibri"), 700, BundledFontStyle::Italic, "Carlito-BoldItalic.ttf", 808_508, None),
    // Caladea (Cambria)
    face("Caladea", Some("Cambria"), 400, BundledFontStyle::Normal, "Caladea-Regular.ttf", 81_600, None),
    face("Caladea", Some("Cambria"), 700, BundledFontStyle::Normal, "Caladea-Bold.ttf", 84_492, None),
    face("Caladea", Some("Cambria"), 400, BundledFontStyle::Italic, "Caladea-Italic.ttf", 83_780, None),
    face("Caladea", Some("Cambria"), 700, BundledFontStyle::Italic, "Caladea-BoldItalic.ttf", 83_356, None),
    // Liberation Sans (Arial)
    face("Liberation Sans", Some("Arial"), 400, BundledFontStyle::Normal, "LiberationSans-Regular.ttf", 410_712, None),
    face("Liberation Sans", Some("Arial"), 700, BundledFontStyle::Normal, "LiberationSans-Bold.ttf", 414_456, None),
    face("Liberation Sans", Some("Arial"), 400, BundledFontStyle::Italic, "LiberationSans-Italic.ttf", 415_816, None),
    face("Liberation Sans", Some("Arial"), 700, BundledFontStyle::Italic, "LiberationSans-BoldItalic.ttf", 408_996, None),
    // Liberation Serif (Times New Roman)
    face("Liberation Serif", Some("Times New Roman"), 400, BundledFontStyle::Normal, "LiberationSerif-Regular.ttf", 393_576, None),
    face("Liberation Serif", Some("Times New Roman"), 700, BundledFontStyle::Normal, "LiberationSerif-Bold.ttf", 370_096, None),
    face("Liberation Serif", Some("Times New Roman"), 400, BundledFontStyle::Italic, "LiberationSerif-Italic.ttf", 375_632, None),
    face("Liberation Serif", Some("Times New Roman"), 700, BundledFontStyle::Italic, "LiberationSerif-BoldItalic.ttf", 376_772, None),
    // Liberation Mono (Courier New)
    face("Liberation Mono", Some("Courier New"), 400, BundledFontStyle::Normal, "LiberationMono-Regular.ttf", 319_508, None),
    face("Liberation Mono", Some("Courier New"), 700, BundledFontStyle::Normal, "LiberationMono-Bold.ttf", 307_996, None),
    face("Liberation Mono", Some("Courier New"), 400, BundledFontStyle::Italic, "LiberationMono-Italic.ttf", 281_536, None),
    face("Liberation Mono", Some("Courier New"), 700, BundledFontStyle::Italic, "LiberationMono-BoldItalic.ttf", 284_068, None),
    // Gelasio (Georgia)
    face("Gelasio", Some("Georgia"), 400, BundledFontStyle::Normal, "Gelasio-Regular.ttf", 107_588, None),
    face("Gelasio", Some("Georgia"), 700, BundledFontStyle::Normal, "Gelasio-Bold.ttf", 107_864, None),
    face("Gelasio", Some("Georgia"), 400, BundledFontStyle::Italic, "Gelasio-Italic.ttf", 107_904, None),
    face("Gelasio", Some("Georgia"), 700, BundledFontStyle::Italic, "Gelasio-BoldItalic.ttf", 107_932, None),
    // Inter
    face("Inter", Some("Inter"), 400, BundledFontStyle::Normal, "Inter-Regular.ttf", 341_396, None),
    face("Inter", Some("Inter"), 700, BundledFontStyle::Normal, "Inter-Bold.ttf", 343_104, None),
    face("Inter", Some("Inter"), 400, BundledFontStyle::Italic, "Inter-Italic.ttf", 344_784, None),
    face("Inter", Some("Inter"), 700, BundledFontStyle::Italic, "Inter-BoldItalic.ttf", 346_628, None),
    // Roboto
    face("Roboto", Some("Roboto"), 400, BundledFontStyle::Normal, "Roboto-Regular.ttf", 157_584, None),
    face("Roboto", Some("Roboto"), 700, BundledFontStyle::Normal, "Roboto-Bold.ttf", 158_316, None),
    face("Roboto", Some("Roboto"), 400, BundledFontStyle::Italic, "Roboto-Italic.ttf", 163_212, None),
    face("Roboto", Some("Roboto"), 700, BundledFontStyle::Italic, "Roboto-BoldItalic.ttf", 164_100, None),
    // Source Sans 3 (Source Sans Pro)
    face("Source Sans 3", Some("Source Sans Pro"), 400, BundledFontStyle::Normal, "SourceSans3-Regular.ttf", 379_576, None),
    face("Source Sans 3", Some("Source Sans Pro"), 700, BundledFontStyle::Normal, "SourceSans3-Bold.ttf", 379_468, None),
    face("Source Sans 3", Some("Source Sans Pro"), 400, BundledFontStyle::Italic, "SourceSans3-Italic.ttf", 240_444, None),
    face("Source Sans 3", Some("Source Sans Pro"), 700, BundledFontStyle::Italic, "SourceSans3-BoldItalic.ttf", 240_384, None),
    // DM Sans
    face("DM Sans", Some("DM Sans"), 400, BundledFontStyle::Normal, "DMSans-Regular.ttf", 56_856, None),
    face("DM Sans", Some("DM Sans"), 700, BundledFontStyle::Normal, "DMSans-Bold.ttf", 56_784, None),
    face("DM Sans", Some("DM Sans"), 400, BundledFontStyle::Italic, "DMSans-Italic.ttf", 61_472, None),
    face("DM Sans", Some("DM Sans"), 700, BundledFontStyle::Italic, "DMSans-BoldItalic.ttf", 61_324, None),
    // Open Sans
    face("Open Sans", Some("Open Sans"), 400, BundledFontStyle::Normal, "OpenSans-Regular.ttf", 130_484, None),
    face("Open Sans", Some("Open Sans"), 700, BundledFontStyle::Normal, "OpenSans-Bold.ttf", 130_504, None),
    face("Open Sans", Some("Open Sans"), 400, BundledFontStyle::Italic, "OpenSans-Italic.ttf", 136_020, None),
    face("Open Sans", Some("Open Sans"), 700, BundledFontStyle::Italic, "OpenSans-BoldItalic.ttf", 135_700, None),
    // Montserrat
    face("Montserrat", Some("Montserrat"), 400, BundledFontStyle::Normal, "Montserrat-Regular.ttf", 374_500, None),
    face("Montserrat", Some("Montserrat"), 700, BundledFontStyle::Normal, "Montserrat-Bold.ttf", 374_640, None),
    face("Montserrat", Some("Montserrat"), 400, BundledFontStyle::Italic, "Montserrat-Italic.ttf", 384_612, None),
    face("Montserrat", Some("Montserrat"), 700, BundledFontStyle::Italic, "Montserrat-BoldItalic.ttf", 384_792, None),
    // Poppins
    face("Poppins", Some("Poppins"), 400, BundledFontStyle::Normal, "Poppins-Regular.ttf", 28_468, None),
    face("Poppins", Some("Poppins"), 700, BundledFontStyle::Normal, "Poppins-Bold.ttf", 28_108, None),
    face("Poppins", Some("Poppins"), 400, BundledFontStyle::Italic, "Poppins-Italic.ttf", 30_772, None),
    face("Poppins", Some("Poppins"), 700, BundledFontStyle::Italic, "Poppins-BoldItalic.ttf", 30_388, None),
    // Partial Latin families
    face("Oswald", Some("Oswald"), 400, BundledFontStyle::Normal, "Oswald-Regular.ttf", 78_404, None),
    face("Oswald", Some("Oswald"), 700, BundledFontStyle::Normal, "Oswald-Bold.ttf", 78_736, None),
    face("Heebo", Some("Heebo"), 400, BundledFontStyle::Normal, "Heebo-Regular.ttf", 42_368, None),
    face("Heebo", Some("Heebo"), 700, BundledFontStyle::Normal, "Heebo-Bold.ttf", 42_732, None),
    face("DM Serif Display", Some("DM Serif Display"), 400, BundledFontStyle::Normal, "DMSerifDisplay-Regular.ttf", 70_440, None),
    face("DM Serif Display", Some("DM Serif Display"), 400, BundledFontStyle::Italic, "DMSerifDisplay-Italic.ttf", 68_560, None),
    face("Comic Relief", Some("Comic Sans MS"), 400, BundledFontStyle::Normal, "ComicRelief-Regular.ttf", 80_324, None),
    face("Comic Relief", Some("Comic Sans MS"), 700, BundledFontStyle::Normal, "ComicRelief-Bold.ttf", 94_684, None),
    // RTL script fallbacks
    face("Noto Sans Hebrew", None, 400, BundledFontStyle::Normal, "NotoSansHebrew-Regular.ttf", 26_860, Some(BundledFontScript::Hebrew)),
    face("Noto Sans Hebrew", None, 700, BundledFontStyle::Normal, "NotoSansHebrew-Bold.ttf", 26_860, Some(BundledFontScript::Hebrew)),
    face("Noto Sans Arabic", None, 400, BundledFontStyle::Normal, "NotoSansArabic-Regular.ttf", 234_892, Some(BundledFontScript::Arabic)),
    face("Noto Sans Arabic", None, 700, BundledFontStyle::Normal, "NotoSansArabic-Bold.ttf", 261_460, Some(BundledFontScript::Arabic)),
    face("Noto Naskh Arabic", None, 400, BundledFontStyle::Normal, "NotoNaskhArabic-Regular.ttf", 247_336, Some(BundledFontScript::Arabic)),
    // CJK coverage faces (unshipped add-on)
    face("Noto Sans SC", Some("Microsoft YaHei"), 400, BundledFontStyle::Normal, "NotoSansSC-Regular.otf", 8_331_336, Some(BundledFontScript::CjkSc)),
    face("Noto Serif SC", Some("SimSun"), 400, BundledFontStyle::Normal, "NotoSerifSC-Regular.otf", 11_625_800, Some(BundledFontScript::CjkSc)),
    face("Noto Sans TC", Some("Microsoft JhengHei"), 400, BundledFontStyle::Normal, "NotoSansTC-Regular.otf", 5_683_368, Some(BundledFontScript::CjkTc)),
    face("Noto Sans JP", Some("MS Gothic"), 400, BundledFontStyle::Normal, "NotoSansJP-Regular.otf", 4_533_028, Some(BundledFontScript::CjkJp)),
    face("Noto Sans KR", Some("Malgun Gothic"), 400, BundledFontStyle::Normal, "NotoSansKR-Regular.otf", 4_644_748, Some(BundledFontScript::CjkKr)),
];

fn word_family_alias(key: &str) -> Option<&'static str> {
    match key {
        "helvetica" | "arimo" | "liberation sans" | "nimbus sans" | "helvetica neue" => {
            Some("arial")
        }
        "times" | "tinos" | "liberation serif" | "nimbus roman" => Some("times new roman"),
        "courier" | "cousine" | "liberation mono" | "nimbus mono ps" => Some("courier new"),
        "carlito" => Some("calibri"),
        "caladea" => Some("cambria"),
        // Simplified Chinese — sans
        "simhei" | "dengxian" | "微软雅黑" | "黑体" | "等线" => Some("microsoft yahei"),
        // Simplified Chinese — serif
        "nsimsun" | "fangsong" | "kaiti" | "宋体" | "仿宋" | "楷体" => Some("simsun"),
        // Traditional Chinese
        "微軟正黑體" | "pmingliu" | "mingliu" | "dfkai-sb" | "新細明體" | "細明體" | "標楷體" => {
            Some("microsoft jhenghei")
        }
        // Japanese
        "ms pgothic" | "meiryo" | "yu gothic" | "ｍｓ ゴシック" | "ｍｓ ｐゴシック"
        | "メイリオ" | "游ゴシック" | "ms mincho" | "ms pmincho" | "yu mincho"
        | "ｍｓ 明朝" | "ｍｓ ｐ明朝" | "游明朝" => Some("ms gothic"),
        // Korean
        "맑은 고딕" | "gulim" | "dotum" | "batang" | "gungsuh" | "굴림" | "돋움" | "바탕"
        | "궁서" => Some("malgun gothic"),
        _ => None,
    }
}

fn unvendored_noto_serif(key: &str) -> Option<&'static str> {
    match key {
        "noto serif tc" => Some("Noto Sans TC"),
        "noto serif jp" => Some("Noto Sans JP"),
        "noto serif kr" => Some("Noto Sans KR"),
        _ => None,
    }
}

fn width_matched_substitute(key: &str) -> Option<&'static str> {
    match key {
        "verdana" => Some("Montserrat"),
        _ => None,
    }
}

fn is_lighter_than_regular(word: &str) -> bool {
    matches!(
        word,
        "thin" | "hairline" | "extralight" | "ultralight" | "semilight" | "light" | "medium"
    )
}

fn is_heavier_than_regular(word: &str) -> bool {
    matches!(
        word,
        "black" | "heavy" | "extrabold" | "ultrabold" | "extrablack" | "ultra"
    )
}

fn split_family_words(family: &str) -> Vec<&str> {
    static SEP_RE: OnceLock<Regex> = OnceLock::new();
    SEP_RE
        .get_or_init(|| Regex::new(r"[\s-]+").expect("valid separator regex"))
        .split(family.trim())
        .collect()
}

fn looks_serif(family: &str) -> bool {
    let lower = family.to_lowercase();
    [
        "antiqua",
        "bookman",
        "calisto",
        "schoolbook",
        "goudy",
        "perpetua",
        "rockwell",
        "caslon",
        "constantia",
        "didot",
        "baskerville",
        "times",
        "georgia",
        "garamond",
        "palatino",
        "bodoni",
        "cambria",
        "minion",
        "mincho",
        "明朝",
        "明體",
        "宋",
        "ming",
        "song",
        "serif",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

fn looks_mono(family: &str) -> bool {
    static MONO_RE: OnceLock<Regex> = OnceLock::new();
    let lower = family.to_lowercase();
    if [
        "consolas",
        "monaco",
        "menlo",
        "console",
        "andale",
        "inconsolata",
        "cascadia",
        "typewriter",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
    {
        return true;
    }
    MONO_RE
        .get_or_init(|| Regex::new(r"(^|[\s-])mono([\s-]|$)").expect("valid mono regex"))
        .is_match(&lower)
}

fn resolve_metric_compat_family(word_family: &str) -> Option<&'static str> {
    let key = word_family.trim().to_lowercase();
    let target = word_family_alias(&key).unwrap_or(key.as_str());
    BUNDLED_FONTS.iter().find_map(|f| {
        let compat = f.metric_compat_with?;
        compat.eq_ignore_ascii_case(target).then_some(f.family)
    })
}

fn resolve_metric_compat_face(
    word_family: &str,
    bold: bool,
    italic: bool,
) -> Option<BundledFontFace> {
    let family = resolve_metric_compat_family(word_family)?;
    let weight = if bold { 700 } else { 400 };
    let style = if italic {
        BundledFontStyle::Italic
    } else {
        BundledFontStyle::Normal
    };
    BUNDLED_FONTS
        .iter()
        .copied()
        .find(|f| f.family == family && f.weight == weight && f.style == style)
        .or_else(|| {
            BUNDLED_FONTS
                .iter()
                .copied()
                .find(|f| f.family == family && f.weight == 400 && f.style == BundledFontStyle::Normal)
        })
}

fn resolve_bundled_family_face(
    family: &str,
    bold: bool,
    italic: bool,
) -> Option<BundledFontFace> {
    let key = family.trim().to_lowercase();
    let bundled = BUNDLED_FONTS
        .iter()
        .find_map(|f| (f.family.to_lowercase() == key).then_some(f.family))
        .or_else(|| unvendored_noto_serif(&key))
        .or_else(|| resolve_metric_compat_family(family))?;
    let weight = if bold { 700 } else { 400 };
    let style = if italic {
        BundledFontStyle::Italic
    } else {
        BundledFontStyle::Normal
    };
    BUNDLED_FONTS
        .iter()
        .copied()
        .find(|f| f.family == bundled && f.weight == weight && f.style == style)
}

fn resolve_script_fallback_face(
    script: BundledFontScript,
    bold: bool,
    italic: bool,
) -> Option<BundledFontFace> {
    let faces: Vec<BundledFontFace> = BUNDLED_FONTS
        .iter()
        .copied()
        .filter(|f| f.script == Some(script))
        .collect();
    if faces.is_empty() {
        return None;
    }
    let weight = if bold { 700 } else { 400 };
    let style = if italic {
        BundledFontStyle::Italic
    } else {
        BundledFontStyle::Normal
    };
    faces
        .iter()
        .copied()
        .find(|f| f.weight == weight && f.style == style)
        .or_else(|| {
            faces
                .iter()
                .copied()
                .find(|f| f.weight == weight && f.style == BundledFontStyle::Normal)
        })
        .or_else(|| {
            faces
                .iter()
                .copied()
                .find(|f| f.weight == 400 && f.style == BundledFontStyle::Normal)
        })
        .or_else(|| faces.first().copied())
}

fn light_variant_of(family: &str, italic: bool) -> Option<BundledFontFace> {
    let words = split_family_words(family);
    if words.len() < 2 {
        return None;
    }
    if !is_lighter_than_regular(&words[words.len() - 1].to_lowercase()) {
        return None;
    }
    let base = words[..words.len() - 1].join(" ");
    resolve_metric_compat_face(&base, false, italic)
}

fn heavy_variant_of(family: &str, italic: bool) -> Option<BundledFontFace> {
    let words = split_family_words(family);
    if words.len() < 2 || !is_heavier_than_regular(&words[words.len() - 1].to_lowercase()) {
        return None;
    }
    let base = words[..words.len() - 1].join(" ");
    resolve_metric_compat_face(&base, true, italic)
}

fn resolve_last_resort_face(
    family: &str,
    bold: bool,
    italic: bool,
    office: LastResortOffice,
) -> BundledFontFace {
    if let Some(light) = light_variant_of(family, italic) {
        return light;
    }
    if let Some(heavy) = heavy_variant_of(family, italic) {
        return heavy;
    }
    if looks_mono(family) {
        return resolve_metric_compat_face("Courier New", bold, italic)
            .expect("Courier New is bundled");
    }
    if let Some(matched) = width_matched_substitute(&family.trim().to_lowercase())
        && let Some(face) = resolve_metric_compat_face(matched, bold, italic)
    {
        return face;
    }
    let sans = match office {
        LastResortOffice::Word => "Arial",
        LastResortOffice::Powerpoint => "Calibri",
    };
    let base = if looks_serif(family) {
        "Times New Roman"
    } else {
        sans
    };
    resolve_metric_compat_face(base, bold, italic).expect("default last-resort face is bundled")
}

// Every face loads from the app's own files, so no font request leaves the machine. The Chinese, Japanese and Korean
// faces are an add-on the app does not ship (see `fonts-cjk.ts`), yet the font package still maps East Asian families
// such as Microsoft YaHei or Yu Gothic Medium to them, so every lookup passes through `shipped_face`.
fn shipped(script: BundledFontScript) -> bool {
    !script.is_cjk()
}

fn shipped_face(face: Option<BundledFontFace>) -> Option<BundledFontFace> {
    face.filter(|f| f.script.is_none_or(shipped))
}

/// The substitute an application picks for a family it lacks. Only a weight variant of an East Asian family, such as
/// Yu Mincho Light, resolves to a face the app does not ship; its name without the weight still tells serif from sans.
fn last_resort_face(
    family: &str,
    bold: bool,
    italic: bool,
    office: LastResortOffice,
) -> BundledFontFace {
    let face = resolve_last_resort_face(family, bold, italic, office);
    if shipped_face(Some(face)).is_some() {
        return face;
    }

    let words = split_family_words(family);
    let base = if words.len() >= 2 {
        words[..words.len() - 1].join(" ")
    } else {
        String::new()
    };

    shipped_face(Some(resolve_last_resort_face(&base, bold, italic, office)))
        .unwrap_or_else(|| resolve_last_resort_face("", bold, italic, office))
}

/// Lazy loader for a single resolved bundled font face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FontLoader {
    face: BundledFontFace,
}

impl FontLoader {
    pub fn face(&self) -> BundledFontFace {
        self.face
    }

    pub async fn load(&self) -> Result<Vec<u8>> {
        load_face(&self.face).await
    }
}

/// Structural bundled font provider matching `@betteroffice/docx/layout`'s `BundledFontProvider`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BundledFontProvider;

impl BundledFontProvider {
    pub fn resolve(&self, family: &str, bold: bool, italic: bool) -> Option<FontLoader> {
        shipped_face(resolve_metric_compat_face(family, bold, italic))
            .map(|face| FontLoader { face })
    }

    pub fn resolve_family(&self, family: &str, bold: bool, italic: bool) -> Option<FontLoader> {
        shipped_face(resolve_bundled_family_face(family, bold, italic))
            .map(|face| FontLoader { face })
    }

    pub fn resolve_script_fallback(
        &self,
        script: BundledFontScript,
        bold: bool,
        italic: bool,
    ) -> Option<FontLoader> {
        script_face(script, bold, italic).map(|face| FontLoader { face })
    }

    pub fn resolve_last_resort(
        &self,
        family: &str,
        bold: bool,
        italic: bool,
        _office: Option<LastResortOffice>,
    ) -> FontLoader {
        FontLoader {
            face: last_resort_face(family, bold, italic, LastResortOffice::Word),
        }
    }
}

/// The faces Word substitutes for a document's fonts: metric-compatible ones first, then Word's own fallbacks.
pub fn word_fonts() -> BundledFontProvider {
    BundledFontProvider
}

/// The face PowerPoint draws a family with: its metric-compatible or bundled face, else PowerPoint's substitute.
pub fn presentation_face(family: &str, bold: bool, italic: bool) -> BundledFontFace {
    shipped_face(resolve_metric_compat_face(family, bold, italic))
        .or_else(|| shipped_face(resolve_bundled_family_face(family, bold, italic)))
        .unwrap_or_else(|| last_resort_face(family, bold, italic, LastResortOffice::Powerpoint))
}

/// The face that covers a script the Latin faces lack, or None when the app ships none.
pub fn script_face(
    script: BundledFontScript,
    bold: bool,
    italic: bool,
) -> Option<BundledFontFace> {
    if shipped(script) {
        resolve_script_fallback_face(script, bold, italic)
    } else {
        None
    }
}

fn bytes_cache() -> &'static Mutex<HashMap<String, Arc<[u8]>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<[u8]>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn is_cjk_file(file: &str) -> bool {
    BUNDLED_FONTS
        .iter()
        .any(|f| f.file == file && f.script.is_some_and(BundledFontScript::is_cjk))
}

fn is_shipped_asset_file(file: &str) -> bool {
    BUNDLED_FONTS
        .iter()
        .any(|f| f.file == file && f.script.is_none_or(shipped))
}

fn default_asset_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(custom) = std::env::var_os("REDCODE_OFFICE_FONTS_DIR") {
        dirs.push(PathBuf::from(custom));
    }
    dirs.push(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../packages/gui-extensions/node_modules/@betteroffice/fonts/assets"),
    );
    dirs.push(PathBuf::from(
        "packages/gui-extensions/node_modules/@betteroffice/fonts/assets",
    ));
    dirs
}

fn load_bytes_from_path(face: &BundledFontFace, path: &Path) -> Result<Vec<u8>> {
    let key = format!("{}|{}", path.display(), face.byte_length);
    if let Some(cached) = bytes_cache().lock().unwrap().get(&key).cloned() {
        return Ok(cached.to_vec());
    }

    let bytes = std::fs::read(path)
        .map_err(|err| anyhow!("Failed to read bundled font {}: {err}", face.file))?;
    if bytes.len() != face.byte_length {
        bail!(
            "Bundled font {} has {} bytes; expected {}",
            face.file,
            bytes.len(),
            face.byte_length
        );
    }

    let arc: Arc<[u8]> = Arc::from(bytes.as_slice());
    bytes_cache().lock().unwrap().insert(key, arc);
    Ok(bytes)
}

/// Loads a bundled face's bytes from a specific asset directory, validating its byte length and caching the result.
pub async fn load_face_from_dir(face: &BundledFontFace, dir: &Path) -> Result<Vec<u8>> {
    if face.script.is_some_and(BundledFontScript::is_cjk) || is_cjk_file(face.file) {
        bail!(
            "Bundled font {} needs the optional CJK add-on — install @betteroffice/fonts-cjk",
            face.file
        );
    }
    if !is_shipped_asset_file(face.file) {
        bail!("Unknown bundled font asset: {}", face.file);
    }
    load_bytes_from_path(face, &dir.join(face.file))
}

/// A bundled face's bytes. Cached in-process so each face loads once.
pub async fn load_face(face: &BundledFontFace) -> Result<Vec<u8>> {
    if face.script.is_some_and(BundledFontScript::is_cjk) || is_cjk_file(face.file) {
        bail!(
            "Bundled font {} needs the optional CJK add-on — install @betteroffice/fonts-cjk",
            face.file
        );
    }
    if !is_shipped_asset_file(face.file) {
        bail!("Unknown bundled font asset: {}", face.file);
    }

    for dir in default_asset_dirs() {
        let path = dir.join(face.file);
        if path.is_file() {
            return load_bytes_from_path(face, &path);
        }
    }

    bail!("Bundled font asset not found on disk: {}", face.file)
}

#[cfg(test)]
mod tests {
    use super::*;

    // East Asian families the font package maps to its CJK add-on, which the app does not ship: by name, by alias, and
    // as weight variants that resolve through their base family.
    const EAST_ASIAN: &[&str] = &[
        "Microsoft YaHei",
        "DengXian",
        "等线",
        "等线 Light",
        "Microsoft YaHei Light",
        "Yu Gothic Medium",
        "Malgun Gothic Semilight",
        "MS Mincho",
    ];

    #[tokio::test]
    async fn presentation_face_draws_east_asian_families_with_a_face_the_app_ships() {
        let faces: Vec<BundledFontFace> = EAST_ASIAN
            .iter()
            .map(|family| presentation_face(family, false, false))
            .collect();

        let scripts: Vec<Option<BundledFontScript>> = faces.iter().map(|f| f.script).collect();
        assert_eq!(scripts, vec![None; EAST_ASIAN.len()]);

        for face in &faces {
            let bytes = load_face(face).await.expect("shipped face loads bytes");
            assert!(!bytes.is_empty());
        }
    }

    #[test]
    fn presentation_face_keeps_a_serif_east_asian_family_serif_when_only_its_weight_variant_is_named() {
        assert_eq!(
            presentation_face("Yu Mincho Light", false, false).family,
            "Liberation Serif"
        );
        assert_eq!(
            presentation_face("Yu Gothic Light", false, false).family,
            "Carlito"
        );
    }

    #[test]
    fn presentation_face_still_resolves_latin_families_to_their_metric_compatible_faces() {
        let calibri_bold = presentation_face("Calibri", true, false);
        assert_eq!(calibri_bold.family, "Carlito");
        assert_eq!(calibri_bold.weight, 700);

        assert_eq!(
            presentation_face("Calibri Light", false, false).family,
            "Carlito"
        );

        let arial_italic = presentation_face("Arial", false, true);
        assert_eq!(arial_italic.family, "Liberation Sans");
        assert_eq!(arial_italic.style, BundledFontStyle::Italic);
    }

    #[test]
    fn word_fonts_offers_no_metric_compatible_face_for_an_east_asian_family() {
        let fonts = word_fonts();

        let resolved: Vec<Option<FontLoader>> = EAST_ASIAN
            .iter()
            .map(|family| fonts.resolve(family, false, false))
            .collect();
        assert_eq!(resolved, vec![None; EAST_ASIAN.len()]);

        let resolved_families: Vec<Option<FontLoader>> = EAST_ASIAN
            .iter()
            .map(|family| fonts.resolve_family(family, false, false))
            .collect();
        assert_eq!(resolved_families, vec![None; EAST_ASIAN.len()]);

        assert_eq!(
            fonts.resolve_script_fallback(BundledFontScript::CjkSc, false, false),
            None
        );
    }

    #[tokio::test]
    async fn word_fonts_loads_a_last_resort_face_for_every_east_asian_weight_variant() {
        let fonts = word_fonts();

        let mut loaded = Vec::with_capacity(EAST_ASIAN.len());
        for family in EAST_ASIAN {
            let bytes = fonts
                .resolve_last_resort(family, false, false, Some(LastResortOffice::Word))
                .load()
                .await
                .expect("last-resort face loads bytes");
            loaded.push(!bytes.is_empty());
        }

        assert_eq!(loaded, vec![true; EAST_ASIAN.len()]);
    }

    #[tokio::test]
    async fn word_fonts_still_loads_metric_compatible_faces_for_latin_families() {
        let bytes = word_fonts()
            .resolve("Times New Roman", false, false)
            .expect("Times New Roman resolves")
            .load()
            .await
            .expect("Times New Roman loads bytes");

        assert!(!bytes.is_empty());
    }

    #[test]
    fn script_face_returns_rtl_faces_and_rejects_cjk() {
        assert_eq!(
            script_face(BundledFontScript::Hebrew, false, false).map(|f| f.family),
            Some("Noto Sans Hebrew")
        );
        assert_eq!(
            script_face(BundledFontScript::Arabic, true, false).map(|f| (f.family, f.weight)),
            Some(("Noto Sans Arabic", 700))
        );
        assert_eq!(script_face(BundledFontScript::CjkJp, false, false), None);
    }
}
