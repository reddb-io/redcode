//! 1:1 port of `packages/gui-extensions/src/microsoft-office/slide-text.ts`.

use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};

/// A text style a deck draws with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FontStyle {
    pub bold: bool,
    pub italic: bool,
}

/// A family the deck names, with the styles its text asks for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckFamily {
    pub name: String,
    pub styles: Vec<FontStyle>,
}

/// The scripts the bundled Latin faces may lack, which have a bundled fallback face.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FallbackScript {
    Hebrew,
    Arabic,
}

/// What a deck's text needs from the fonts, and which slides it hides.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckText {
    /// Most important first: the face registered first also draws every family the deck names but nobody found.
    pub families: Vec<DeckFamily>,
    pub scripts: Vec<FallbackScript>,
    /// One flag per slide, in deck order.
    pub hidden: Vec<bool>,
}

/// Structural subset of `@betteroffice/pptx`'s `TextStyleSnapshot`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextStyleSnapshot {
    #[serde(default)]
    pub bold: Option<bool>,
    #[serde(default)]
    pub italic: Option<bool>,
    #[serde(default)]
    pub font_family: Option<String>,
}

/// Structural subset of `@betteroffice/pptx`'s `TextRunSnapshot`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextRunSnapshot {
    pub text: String,
    #[serde(default)]
    pub style: TextStyleSnapshot,
}

/// Structural subset of `@betteroffice/pptx`'s `ParagraphSnapshot`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParagraphSnapshot {
    #[serde(default)]
    pub runs: Vec<TextRunSnapshot>,
}

/// Structural subset of `@betteroffice/pptx`'s `StorySnapshot`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorySnapshot {
    #[serde(default)]
    pub paragraphs: Vec<ParagraphSnapshot>,
}

/// Structural subset of `@betteroffice/pptx`'s `ShapeSnapshot`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShapeSnapshot {
    #[serde(default)]
    pub text_stories: Vec<StorySnapshot>,
    #[serde(default)]
    pub children: Vec<ShapeSnapshot>,
}

/// Structural subset of `@betteroffice/pptx`'s `SlideSnapshot`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlideSnapshot {
    #[serde(default)]
    pub shapes: Vec<ShapeSnapshot>,
}

/// Structural subset of `@betteroffice/pptx`'s `DeckSnapshot`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckSnapshot {
    #[serde(default)]
    pub slides: Vec<SlideSnapshot>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunStyle {
    #[serde(default)]
    pub bold: Option<bool>,
    #[serde(default)]
    pub italic: Option<bool>,
    #[serde(default)]
    pub font_family: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BodyRun {
    pub text: String,
    #[serde(default)]
    pub properties: Option<RunStyle>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BodyParagraph {
    pub runs: Vec<BodyRun>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Body {
    pub paragraphs: Vec<BodyParagraph>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableCell {
    #[serde(default)]
    pub text: Option<Body>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableRow {
    pub cells: Vec<TableCell>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Table {
    #[serde(default)]
    pub rows: Option<Vec<TableRow>>,
}

/// A slide object: a shape, group, picture or graphic frame.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Drawing {
    #[serde(default)]
    pub text: Option<Body>,
    #[serde(default)]
    pub children: Option<Vec<Drawing>>,
    /// A table's cells; other frames, such as charts, carry no rows.
    #[serde(default)]
    pub data: Option<Table>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeFont {
    pub latin: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectedFontScheme {
    pub major_font: ThemeFont,
    pub minor_font: ThemeFont,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectedTheme {
    #[serde(default)]
    pub font_scheme: Option<InspectedFontScheme>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InspectedThemeEntry {
    #[serde(default)]
    pub theme: Option<InspectedTheme>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MasterTextStyleLevel {
    #[serde(default)]
    pub default_run: Option<RunStyle>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectedMaster {
    #[serde(rename = "shapes")]
    pub drawings: Vec<Drawing>,
    #[serde(default)]
    pub text_styles: Option<BTreeMap<String, Vec<MasterTextStyleLevel>>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InspectedLayout {
    #[serde(rename = "shapes")]
    pub drawings: Vec<Drawing>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InspectedSlide {
    #[serde(default)]
    pub hidden: Option<bool>,
    #[serde(rename = "shapes")]
    pub drawings: Vec<Drawing>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inspected {
    pub slides: Vec<InspectedSlide>,
    #[serde(default)]
    pub layouts: Option<Vec<InspectedLayout>>,
    #[serde(default)]
    pub masters: Option<Vec<InspectedMaster>>,
    #[serde(default)]
    pub themes: Option<Vec<InspectedThemeEntry>>,
}

/// Decodes raw JSON returned by a PPTX presentation inspector.
pub fn decode_inspected(value: &serde_json::Value) -> Option<Inspected> {
    serde_json::from_value(value.clone()).ok()
}

fn has_hebrew(text: &str) -> bool {
    text.chars()
        .any(|c| matches!(c, '\u{0590}'..='\u{05FF}' | '\u{FB1D}'..='\u{FB4F}'))
}

fn has_arabic(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(
            c,
            '\u{0600}'..='\u{06FF}'
                | '\u{0750}'..='\u{077F}'
                | '\u{08A0}'..='\u{08FF}'
                | '\u{FB50}'..='\u{FDFF}'
                | '\u{FE70}'..='\u{FEFF}'
        )
    })
}

/// Reads the families, styles and scripts a deck's text uses, from its slides, layouts, masters and theme.
/// When no inspector is provided or its inspection does not decode, the slides' own runs stand in,
/// without theme fonts or hidden flags.
pub fn deck_text(bytes: &[u8], snapshot: &DeckSnapshot) -> DeckText {
    deck_text_with_inspector(bytes, snapshot, |_| None)
}

/// Like [`deck_text`], using a caller-supplied presentation inspector on the media-stripped PPTX bytes.
pub fn deck_text_with_inspector<F>(bytes: &[u8], snapshot: &DeckSnapshot, inspect: F) -> DeckText
where
    F: FnOnce(&[u8]) -> Option<serde_json::Value>,
{
    let stripped = without_media(bytes);
    let Some(inspected) = inspect(&stripped).and_then(|value| decode_inspected(&value)) else {
        return from_snapshot(snapshot);
    };
    from_inspected(&inspected)
}

fn from_inspected(inspected: &Inspected) -> DeckText {
    let scheme = inspected
        .themes
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .find_map(|entry| entry.theme.as_ref()?.font_scheme.as_ref());
    let major = scheme.map(|s| s.major_font.latin.as_str()).unwrap_or("");
    let minor = scheme.map(|s| s.minor_font.latin.as_str()).unwrap_or("");

    let mut runs = Vec::new();
    for slide in &inspected.slides {
        for drawing in &slide.drawings {
            collect_drawing_runs(drawing, &mut runs);
        }
    }
    for layout in inspected.layouts.as_deref().unwrap_or(&[]) {
        for drawing in &layout.drawings {
            collect_drawing_runs(drawing, &mut runs);
        }
    }
    for master in inspected.masters.as_deref().unwrap_or(&[]) {
        for drawing in &master.drawings {
            collect_drawing_runs(drawing, &mut runs);
        }
    }
    for master in inspected.masters.as_deref().unwrap_or(&[]) {
        if let Some(text_styles) = &master.text_styles {
            for levels in text_styles.values() {
                for level in levels {
                    if let Some(default_run) = &level.default_run {
                        runs.push(Run {
                            text: "",
                            bold: default_run.bold,
                            italic: default_run.italic,
                            font_family: default_run.font_family.as_deref(),
                        });
                    }
                }
            }
        }
    }

    let hidden = inspected
        .slides
        .iter()
        .map(|slide| slide.hidden.unwrap_or(false))
        .collect();

    summarize(
        &runs,
        |family| match family {
            None | Some("") => minor,
            Some(f) if f.starts_with("+mn") => minor,
            Some(f) if f.starts_with("+mj") => major,
            Some(f) if f.starts_with('+') => "",
            Some(f) => f,
        },
        minor,
        hidden,
    )
}

/// A file in the deck's zip package: where its central directory record and its local data sit.
struct Entry {
    name: String,
    record: usize,
    length: usize,
    local: usize,
}

fn read_u16_le(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

fn read_u32_le(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

fn write_u16_le(bytes: &mut [u8], offset: usize, value: u16) {
    bytes[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

fn write_u32_le(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

/// The package without its pictures and media. The inspection reads only the deck's text and styles, but returns every
/// picture as base64, which for a deck of photos costs tens of megabytes of engine memory the worker never gives back.
/// Entries keep their compressed bytes. A package this cannot read, such as a ZIP64 one, stays as it is.
pub fn without_media(bytes: &[u8]) -> Cow<'_, [u8]> {
    let Some(end) = end_of_directory(bytes) else {
        return Cow::Borrowed(bytes);
    };

    let count_u16 = read_u16_le(bytes, end + 10);
    let directory_u32 = read_u32_le(bytes, end + 16);

    if count_u16 == 0xffff || directory_u32 == 0xffff_ffff || (directory_u32 as usize) > end {
        return Cow::Borrowed(bytes);
    }

    let count = count_u16 as usize;
    let directory = directory_u32 as usize;

    let Some(entries) = read_entries(bytes, directory, end, count) else {
        return Cow::Borrowed(bytes);
    };

    if !entries
        .iter()
        .any(|entry| entry.name.starts_with("ppt/media/"))
    {
        return Cow::Borrowed(bytes);
    }

    // An entry's local header and data run up to the next entry's, or to the central directory.
    let mut starts: Vec<usize> = entries.iter().map(|entry| entry.local).collect();
    starts.sort_unstable();

    struct KeptPart<'a> {
        entry: &'a Entry,
        start: usize,
        end: usize,
    }

    let kept: Vec<KeptPart<'_>> = entries
        .iter()
        .filter(|entry| !entry.name.starts_with("ppt/media/"))
        .map(|entry| KeptPart {
            entry,
            start: entry.local,
            end: starts
                .iter()
                .copied()
                .find(|&start| start > entry.local)
                .unwrap_or(directory),
        })
        .collect();

    // Where each kept entry's local data and directory record land in the new package.
    let locals = offsets(kept.iter().map(|part| part.end - part.start));
    let records = offsets(kept.iter().map(|part| part.entry.length));
    let size = *locals.last().unwrap_or(&0);
    let directory_size = *records.last().unwrap_or(&0);
    let mut out = vec![0u8; size + directory_size + 22];

    for (index, part) in kept.iter().enumerate() {
        let local = locals[index];
        let record = size + records[index];

        out[local..local + (part.end - part.start)]
            .copy_from_slice(&bytes[part.start..part.end]);
        out[record..record + part.entry.length]
            .copy_from_slice(&bytes[part.entry.record..part.entry.record + part.entry.length]);
        write_u32_le(&mut out, record + 42, local as u32);
    }

    let tail = size + directory_size;
    out[tail..tail + 22].copy_from_slice(&bytes[end..end + 22]);
    write_u16_le(&mut out, tail + 8, kept.len() as u16);
    write_u16_le(&mut out, tail + 10, kept.len() as u16);
    write_u32_le(&mut out, tail + 12, directory_size as u32);
    write_u32_le(&mut out, tail + 16, size as u32);
    write_u16_le(&mut out, tail + 20, 0);

    Cow::Owned(out)
}

/// Where each length starts when they are laid end to end, then where the last ends.
fn offsets(lengths: impl Iterator<Item = usize>) -> Vec<usize> {
    let mut list = vec![0usize];
    for length in lengths {
        let next = *list.last().unwrap_or(&0) + length;
        list.push(next);
    }
    list
}

/// Where the end of central directory record starts, searched back from the end past any comment.
fn end_of_directory(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < 22 {
        return None;
    }
    let last = bytes.len() - 22;
    let first = last.saturating_sub(0xffff);

    (first..=last)
        .rev()
        .find(|&at| read_u32_le(bytes, at) == 0x0605_4b50)
}

/// The central directory's records, from `directory` up to the end record at `end`; None when one is malformed: it
/// runs past the directory, or its local header does not sit before it.
fn read_entries(bytes: &[u8], directory: usize, end: usize, count: usize) -> Option<Vec<Entry>> {
    let mut at = directory;
    let mut entries = Vec::new();

    for _ in 0..count {
        if at.checked_add(46).is_none_or(|n| n > end) || read_u32_le(bytes, at) != 0x0201_4b50 {
            return None;
        }

        let name_length = read_u16_le(bytes, at + 28) as usize;
        let extra_length = read_u16_le(bytes, at + 30) as usize;
        let comment_length = read_u16_le(bytes, at + 32) as usize;
        let length = 46 + name_length + extra_length + comment_length;
        let local_u32 = read_u32_le(bytes, at + 42);

        // A local header is 30 bytes before its name and data.
        if at.checked_add(length).is_none_or(|n| n > end)
            || u64::from(local_u32) + 30 > directory as u64
        {
            return None;
        }

        let name = String::from_utf8_lossy(&bytes[at + 46..at + 46 + name_length]).into_owned();
        entries.push(Entry {
            name,
            record: at,
            length,
            local: local_u32 as usize,
        });
        at += length;
    }

    Some(entries)
}

struct Run<'a> {
    text: &'a str,
    bold: Option<bool>,
    italic: Option<bool>,
    font_family: Option<&'a str>,
}

fn collect_drawing_runs<'a>(drawing: &'a Drawing, out: &mut Vec<Run<'a>>) {
    if let Some(body) = &drawing.text {
        collect_body_runs(body, out);
    }
    if let Some(rows) = drawing.data.as_ref().and_then(|table| table.rows.as_ref()) {
        for row in rows {
            for cell in &row.cells {
                if let Some(body) = &cell.text {
                    collect_body_runs(body, out);
                }
            }
        }
    }
    if let Some(children) = &drawing.children {
        for child in children {
            collect_drawing_runs(child, out);
        }
    }
}

fn collect_body_runs<'a>(body: &'a Body, out: &mut Vec<Run<'a>>) {
    for paragraph in &body.paragraphs {
        for run in &paragraph.runs {
            out.push(Run {
                text: run.text.as_str(),
                bold: run.properties.as_ref().and_then(|p| p.bold),
                italic: run.properties.as_ref().and_then(|p| p.italic),
                font_family: run
                    .properties
                    .as_ref()
                    .and_then(|p| p.font_family.as_deref()),
            });
        }
    }
}

fn collect_snapshot_runs<'a>(shapes: &'a [ShapeSnapshot], out: &mut Vec<Run<'a>>) {
    for shape in shapes {
        for story in &shape.text_stories {
            for paragraph in &story.paragraphs {
                for run in &paragraph.runs {
                    out.push(Run {
                        text: run.text.as_str(),
                        bold: run.style.bold,
                        italic: run.style.italic,
                        font_family: run.style.font_family.as_deref(),
                    });
                }
            }
        }
        collect_snapshot_runs(&shape.children, out);
    }
}

fn from_snapshot(snapshot: &DeckSnapshot) -> DeckText {
    let mut runs = Vec::new();
    for slide in &snapshot.slides {
        collect_snapshot_runs(&slide.shapes, &mut runs);
    }

    summarize(
        &runs,
        |family| family.unwrap_or(""),
        "",
        vec![false; snapshot.slides.len()],
    )
}

struct FamilyAcc {
    key: String,
    name: String,
    weight: usize,
    styles: Vec<FontStyle>,
}

/// Groups runs by the family they resolve to: the theme's body font first, then by how much text each draws. The
/// masters' default runs count too, so a theme font that placeholders inherit without naming it is still found.
fn summarize<'a>(
    runs: &[Run<'a>],
    resolve: impl Fn(Option<&'a str>) -> &'a str,
    theme: &str,
    hidden: Vec<bool>,
) -> DeckText {
    let mut index_by_key: HashMap<String, usize> = HashMap::new();
    let mut families: Vec<FamilyAcc> = Vec::new();
    let body = theme.trim().to_lowercase();
    let mut text = String::new();

    for run in runs {
        text.push_str(run.text);
        let name = resolve(run.font_family).trim();
        if name.is_empty() {
            continue;
        }

        let style = FontStyle {
            bold: run.bold.unwrap_or(false),
            italic: run.italic.unwrap_or(false),
        };
        let key = name.to_lowercase();
        let idx = if let Some(&existing) = index_by_key.get(&key) {
            existing
        } else {
            let idx = families.len();
            index_by_key.insert(key.clone(), idx);
            families.push(FamilyAcc {
                key,
                name: name.to_string(),
                weight: 0,
                styles: Vec::new(),
            });
            idx
        };

        let family = &mut families[idx];
        family.weight += run.text.encode_utf16().count();
        if !family.styles.contains(&style) {
            family.styles.push(style);
        }
    }

    families.sort_by(|left, right| compare_rank(left, right, &body));

    let families = families
        .into_iter()
        .map(|mut entry| {
            // Regular first, so a family's first face is the one its unstyled text draws with.
            entry.styles.sort_by_key(|&style| style_rank(style));
            DeckFamily {
                name: entry.name,
                styles: entry.styles,
            }
        })
        .collect();

    let mut scripts = Vec::new();
    if has_hebrew(&text) {
        scripts.push(FallbackScript::Hebrew);
    }
    if has_arabic(&text) {
        scripts.push(FallbackScript::Arabic);
    }

    DeckText {
        families,
        scripts,
        hidden,
    }
}

fn compare_rank(left: &FamilyAcc, right: &FamilyAcc, body: &str) -> Ordering {
    let left_is_body = left.key == body;
    let right_is_body = right.key == body;
    match (left_is_body, right_is_body) {
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        _ => right.weight.cmp(&left.weight),
    }
}

fn style_rank(style: FontStyle) -> u8 {
    u8::from(style.bold) + if style.italic { 2 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct TestFile<'a> {
        name: &'a str,
        text: &'a str,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct ReadFile {
        name: String,
        text: String,
        crc: u32,
    }

    const FILES: &[TestFile<'_>] = &[
        TestFile {
            name: "[Content_Types].xml",
            text: "<Types/>",
        },
        TestFile {
            name: "ppt/media/image1.png",
            text: "png bytes",
        },
        TestFile {
            name: "ppt/presentation.xml",
            text: "<p:presentation/>",
        },
        TestFile {
            name: "ppt/media/image2.jpeg",
            text: "jpeg bytes",
        },
        TestFile {
            name: "ppt/slides/slide1.xml",
            text: "<p:sld>Hello</p:sld>",
        },
    ];

    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for &byte in bytes {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xedb8_8320 & mask);
            }
        }
        !crc
    }

    fn crc(text: &str) -> u32 {
        crc32(text.as_bytes())
    }

    /// A stored (uncompressed) zip package of the files, without a comment.
    fn zip(entries: &[TestFile<'_>]) -> Vec<u8> {
        struct Part<'a> {
            name: &'a [u8],
            data: &'a [u8],
            crc: u32,
        }

        let parts: Vec<Part<'_>> = entries
            .iter()
            .map(|entry| Part {
                name: entry.name.as_bytes(),
                data: entry.text.as_bytes(),
                crc: crc(entry.text),
            })
            .collect();

        let locals: Vec<Vec<u8>> = parts
            .iter()
            .map(|part| {
                let mut local = vec![0u8; 30 + part.name.len() + part.data.len()];
                write_u32_le(&mut local, 0, 0x0403_4b50);
                write_u16_le(&mut local, 4, 20);
                write_u32_le(&mut local, 14, part.crc);
                write_u32_le(&mut local, 18, part.data.len() as u32);
                write_u32_le(&mut local, 22, part.data.len() as u32);
                write_u16_le(&mut local, 26, part.name.len() as u16);
                local[30..30 + part.name.len()].copy_from_slice(part.name);
                local[30 + part.name.len()..].copy_from_slice(part.data);
                local
            })
            .collect();

        let mut starts = Vec::with_capacity(locals.len());
        let mut cursor = 0usize;
        for local in &locals {
            starts.push(cursor);
            cursor += local.len();
        }
        let directory = cursor;

        let records: Vec<Vec<u8>> = parts
            .iter()
            .enumerate()
            .map(|(index, part)| {
                let mut entry = vec![0u8; 46 + part.name.len()];
                write_u32_le(&mut entry, 0, 0x0201_4b50);
                write_u16_le(&mut entry, 4, 20);
                write_u16_le(&mut entry, 6, 20);
                write_u32_le(&mut entry, 16, part.crc);
                write_u32_le(&mut entry, 20, part.data.len() as u32);
                write_u32_le(&mut entry, 24, part.data.len() as u32);
                write_u16_le(&mut entry, 28, part.name.len() as u16);
                write_u32_le(&mut entry, 42, starts[index] as u32);
                entry[46..].copy_from_slice(part.name);
                entry
            })
            .collect();

        let size: usize = records.iter().map(Vec::len).sum();
        let mut tail = vec![0u8; 22];
        write_u32_le(&mut tail, 0, 0x0605_4b50);
        write_u16_le(&mut tail, 8, parts.len() as u16);
        write_u16_le(&mut tail, 10, parts.len() as u16);
        write_u32_le(&mut tail, 12, size as u32);
        write_u32_le(&mut tail, 16, directory as u32);

        let mut out = Vec::with_capacity(directory + size + 22);
        for chunk in locals {
            out.extend_from_slice(&chunk);
        }
        for chunk in records {
            out.extend_from_slice(&chunk);
        }
        out.extend_from_slice(&tail);
        out
    }

    /// Reads every entry of a stored package through its central directory and local headers, as an unzipper does.
    fn read_zip(bytes: &[u8]) -> Vec<ReadFile> {
        let last = bytes.len() - 22;
        assert_eq!(read_u32_le(bytes, last), 0x0605_4b50);
        assert_eq!(read_u16_le(bytes, last + 8), read_u16_le(bytes, last + 10));

        let count = read_u16_le(bytes, last + 10) as usize;
        let directory = read_u32_le(bytes, last + 16) as usize;
        assert_eq!(directory + read_u32_le(bytes, last + 12) as usize, last);

        let mut at = directory;
        let mut files = Vec::with_capacity(count);
        for _ in 0..count {
            assert_eq!(read_u32_le(bytes, at), 0x0201_4b50);

            let name_length = read_u16_le(bytes, at + 28) as usize;
            let name = String::from_utf8(bytes[at + 46..at + 46 + name_length].to_vec()).unwrap();
            let local = read_u32_le(bytes, at + 42) as usize;
            let size = read_u32_le(bytes, at + 20) as usize;

            assert_eq!(read_u32_le(bytes, local), 0x0403_4b50);
            let local_name_len = read_u16_le(bytes, local + 26) as usize;
            assert_eq!(
                String::from_utf8(bytes[local + 30..local + 30 + local_name_len].to_vec()).unwrap(),
                name
            );

            let data = local + 30 + local_name_len + read_u16_le(bytes, local + 28) as usize;
            let text = String::from_utf8(bytes[data..data + size].to_vec()).unwrap();

            assert_eq!(crc(&text), read_u32_le(bytes, at + 16));
            files.push(ReadFile {
                name,
                text,
                crc: read_u32_le(bytes, local + 14),
            });

            let length = 46
                + name_length
                + read_u16_le(bytes, at + 30) as usize
                + read_u16_le(bytes, at + 32) as usize;
            at += length;
        }
        files
    }

    fn end_offset(bytes: &[u8]) -> usize {
        bytes.len() - 22
    }

    fn record_offset(bytes: &[u8], index: usize) -> usize {
        let directory = read_u32_le(bytes, end_offset(bytes) + 16) as usize;
        let mut current = directory;
        for _ in 0..index {
            current += 46 + read_u16_le(bytes, current + 28) as usize;
        }
        current
    }

    #[allow(clippy::ptr_arg)]
    fn assert_unchanged(input: &[u8], result: &Cow<'_, [u8]>) {
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(result.as_ref(), input);
        assert!(std::ptr::eq(result.as_ptr(), input.as_ptr()));
    }

    #[test]
    fn drops_the_media_entries_and_keeps_every_other_entry_readable() {
        let archive = zip(FILES);
        let stripped = without_media(&archive);

        let expected: Vec<ReadFile> = FILES
            .iter()
            .filter(|file| !file.name.starts_with("ppt/media/"))
            .map(|file| ReadFile {
                name: file.name.to_string(),
                text: file.text.to_string(),
                crc: crc(file.text),
            })
            .collect();

        assert_eq!(read_zip(&stripped), expected);
    }

    #[test]
    fn reads_a_package_that_is_a_slice_of_a_larger_buffer() {
        let archive = zip(FILES);
        let mut padded = vec![0u8; archive.len() + 16];
        padded[7..7 + archive.len()].copy_from_slice(&archive);

        let stripped = without_media(&padded[7..7 + archive.len()]);
        let names: Vec<String> = read_zip(&stripped)
            .into_iter()
            .map(|file| file.name)
            .collect();

        assert_eq!(
            names,
            vec![
                "[Content_Types].xml",
                "ppt/presentation.xml",
                "ppt/slides/slide1.xml",
            ]
        );
    }

    #[test]
    fn returns_a_package_without_media_as_it_is() {
        let non_media: Vec<TestFile<'_>> = FILES
            .iter()
            .copied()
            .filter(|file| !file.name.starts_with("ppt/media/"))
            .collect();
        let archive = zip(&non_media);
        let result = without_media(&archive);

        assert_unchanged(&archive, &result);
    }

    #[test]
    fn returns_bytes_that_are_not_a_zip_package_as_they_are() {
        let empty: &[u8] = &[];
        let text = b"not a zip archive, only some text that is long enough to search";

        assert_unchanged(empty, &without_media(empty));
        assert_unchanged(text, &without_media(text));
    }

    #[test]
    fn returns_a_zip64_package_as_it_is() {
        let mut counted = zip(FILES);
        let mut offset = zip(FILES);
        let mut local = zip(FILES);

        let counted_end = end_offset(&counted);
        write_u16_le(&mut counted, counted_end + 10, 0xffff);
        let offset_end = end_offset(&offset);
        write_u32_le(&mut offset, offset_end + 16, 0xffff_ffff);
        let local_rec = record_offset(&local, 2);
        write_u32_le(&mut local, local_rec + 42, 0xffff_ffff);

        assert_unchanged(&counted, &without_media(&counted));
        assert_unchanged(&offset, &without_media(&offset));
        assert_unchanged(&local, &without_media(&local));
    }

    #[test]
    fn returns_a_truncated_package_as_it_is() {
        let archive = zip(FILES);
        let cut = &archive[..archive.len() - 30];

        assert_unchanged(cut, &without_media(cut));
    }

    #[test]
    fn returns_a_package_with_a_malformed_central_directory_as_it_is() {
        let mut missing = zip(FILES);
        let mut misplaced = zip(FILES);
        let mut long_name = zip(FILES);
        let mut long_extra = zip(FILES);
        let mut past_directory = zip(FILES);
        let mut at_directory = zip(FILES);

        // More records than the directory holds: the end record follows the last one.
        let missing_end = end_offset(&missing);
        write_u16_le(&mut missing, missing_end + 10, (FILES.len() + 1) as u16);

        let misplaced_end = end_offset(&misplaced);
        write_u32_le(&mut misplaced, misplaced_end + 16, 3);

        // The last record's name, then its extra field, run past the directory into the end record and beyond the file.
        let long_name_rec = record_offset(&long_name, FILES.len() - 1);
        write_u16_le(&mut long_name, long_name_rec + 28, 0xffff);

        let long_extra_rec = record_offset(&long_extra, FILES.len() - 1);
        write_u16_le(&mut long_extra, long_extra_rec + 30, 40);

        // A kept entry's local header at or past the directory.
        let past_dir_val = read_u32_le(&past_directory, end_offset(&past_directory) + 16);
        let past_rec = record_offset(&past_directory, 0);
        write_u32_le(&mut past_directory, past_rec + 42, past_dir_val + 100);

        let at_dir_val = read_u32_le(&at_directory, end_offset(&at_directory) + 16);
        let at_rec = record_offset(&at_directory, 2);
        write_u32_le(&mut at_directory, at_rec + 42, at_dir_val);

        assert_unchanged(&missing, &without_media(&missing));
        assert_unchanged(&misplaced, &without_media(&misplaced));
        assert_unchanged(&long_name, &without_media(&long_name));
        assert_unchanged(&long_extra, &without_media(&long_extra));
        assert_unchanged(&past_directory, &without_media(&past_directory));
        assert_unchanged(&at_directory, &without_media(&at_directory));
    }

    #[test]
    fn deck_text_resolves_theme_fonts_scripts_and_hidden_slides() {
        let inspected = json!({
            "slides": [
                {
                    "hidden": false,
                    "shapes": [
                        {
                            "text": {
                                "paragraphs": [
                                    {
                                        "runs": [
                                            { "text": "Heading", "properties": { "bold": true, "fontFamily": "+mj-lt" } },
                                            { "text": " שלום مرحبا", "properties": { "italic": true, "fontFamily": "Inter" } },
                                            { "text": "Body", "properties": { "fontFamily": "+mn-lt" } },
                                            { "text": "Skip", "properties": { "fontFamily": "+other" } }
                                        ]
                                    }
                                ]
                            },
                            "data": {
                                "rows": [
                                    {
                                        "cells": [
                                            {
                                                "text": {
                                                    "paragraphs": [
                                                        {
                                                            "runs": [
                                                                { "text": "Inter regular text", "properties": { "fontFamily": "inter" } }
                                                            ]
                                                        }
                                                    ]
                                                }
                                            }
                                        ]
                                    }
                                ]
                            }
                        }
                    ]
                },
                {
                    "hidden": true,
                    "shapes": []
                }
            ],
            "masters": [
                {
                    "shapes": [],
                    "textStyles": {
                        "title": [{ "defaultRun": { "bold": true, "fontFamily": "+mj-lt" } }]
                    }
                }
            ],
            "themes": [
                {
                    "theme": {
                        "fontScheme": {
                            "majorFont": { "latin": "Georgia" },
                            "minorFont": { "latin": "Calibri" }
                        }
                    }
                }
            ]
        });

        let result = deck_text_with_inspector(&[], &DeckSnapshot::default(), |_| Some(inspected));
        assert_eq!(result.hidden, vec![false, true]);
        assert_eq!(
            result.scripts,
            vec![FallbackScript::Hebrew, FallbackScript::Arabic]
        );
        // Minor/body theme font first ("Calibri"), then Inter (heaviest text), then Georgia.
        let family_names: Vec<&str> = result.families.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(family_names, vec!["Calibri", "Inter", "Georgia"]);
        // Regular before italic for Inter.
        assert_eq!(
            result.families[1].styles,
            vec![
                FontStyle {
                    bold: false,
                    italic: false
                },
                FontStyle {
                    bold: false,
                    italic: true
                },
            ]
        );
    }

    #[test]
    fn deck_text_falls_back_to_snapshot_when_inspection_unavailable() {
        let snapshot = DeckSnapshot {
            slides: vec![SlideSnapshot {
                shapes: vec![ShapeSnapshot {
                    text_stories: vec![StorySnapshot {
                        paragraphs: vec![ParagraphSnapshot {
                            runs: vec![TextRunSnapshot {
                                text: "Hello".into(),
                                style: TextStyleSnapshot {
                                    bold: Some(true),
                                    italic: Some(false),
                                    font_family: Some("Arial".into()),
                                },
                            }],
                        }],
                    }],
                    children: Vec::new(),
                }],
            }],
        };

        let result = deck_text(&[], &snapshot);
        assert_eq!(
            result,
            DeckText {
                families: vec![DeckFamily {
                    name: "Arial".into(),
                    styles: vec![FontStyle {
                        bold: true,
                        italic: false
                    }],
                }],
                scripts: Vec::new(),
                hidden: vec![false],
            }
        );
    }
}
