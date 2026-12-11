//! Zero-dependency pure-Rust QR Code encoder (ISO/IEC 18004, Byte mode, ECC Level L,
//! Versions 1..=10) and `@reddb-io/design-system` GPUI SVG card renderer.

use reddb_design_system_gpui::{
    Appearance, TextRole,
    base::{Alert, Card, Text, Tone},
    gpui::{
        component::{Icon, Sizable as _},
        *,
    },
};
use std::fmt::Write as _;

struct VersionSpec {
    version: usize,
    max_bytes: usize,
    data_codewords: usize,
    ec_per_block: usize,
    g1_blocks: usize,
    g1_data: usize,
    g2_blocks: usize,
    g2_data: usize,
    alignment: &'static [usize],
}

/// ISO/IEC 18004 Table 9 parameters for Error Correction Level L, Versions 1..=10.
const VERSION_SPECS: [VersionSpec; 10] = [
    VersionSpec {
        version: 1,
        max_bytes: 17,
        data_codewords: 19,
        ec_per_block: 7,
        g1_blocks: 1,
        g1_data: 19,
        g2_blocks: 0,
        g2_data: 0,
        alignment: &[],
    },
    VersionSpec {
        version: 2,
        max_bytes: 32,
        data_codewords: 34,
        ec_per_block: 10,
        g1_blocks: 1,
        g1_data: 34,
        g2_blocks: 0,
        g2_data: 0,
        alignment: &[6, 18],
    },
    VersionSpec {
        version: 3,
        max_bytes: 53,
        data_codewords: 55,
        ec_per_block: 15,
        g1_blocks: 1,
        g1_data: 55,
        g2_blocks: 0,
        g2_data: 0,
        alignment: &[6, 22],
    },
    VersionSpec {
        version: 4,
        max_bytes: 78,
        data_codewords: 80,
        ec_per_block: 20,
        g1_blocks: 1,
        g1_data: 80,
        g2_blocks: 0,
        g2_data: 0,
        alignment: &[6, 26],
    },
    VersionSpec {
        version: 5,
        max_bytes: 106,
        data_codewords: 108,
        ec_per_block: 26,
        g1_blocks: 1,
        g1_data: 108,
        g2_blocks: 0,
        g2_data: 0,
        alignment: &[6, 30],
    },
    VersionSpec {
        version: 6,
        max_bytes: 134,
        data_codewords: 136,
        ec_per_block: 18,
        g1_blocks: 2,
        g1_data: 68,
        g2_blocks: 0,
        g2_data: 0,
        alignment: &[6, 34],
    },
    VersionSpec {
        version: 7,
        max_bytes: 154,
        data_codewords: 156,
        ec_per_block: 20,
        g1_blocks: 2,
        g1_data: 78,
        g2_blocks: 0,
        g2_data: 0,
        alignment: &[6, 22, 38],
    },
    VersionSpec {
        version: 8,
        max_bytes: 192,
        data_codewords: 194,
        ec_per_block: 24,
        g1_blocks: 2,
        g1_data: 97,
        g2_blocks: 0,
        g2_data: 0,
        alignment: &[6, 24, 42],
    },
    VersionSpec {
        version: 9,
        max_bytes: 230,
        data_codewords: 232,
        ec_per_block: 30,
        g1_blocks: 2,
        g1_data: 116,
        g2_blocks: 0,
        g2_data: 0,
        alignment: &[6, 26, 46],
    },
    VersionSpec {
        version: 10,
        max_bytes: 271,
        data_codewords: 274,
        ec_per_block: 18,
        g1_blocks: 2,
        g1_data: 68,
        g2_blocks: 2,
        g2_data: 69,
        alignment: &[6, 28, 50],
    },
];

/// Encoded QR Code module matrix (`true` = dark module, `false` = light module).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QrCode {
    size: usize,
    modules: Vec<bool>,
}

impl QrCode {
    /// Encodes a UTF-8 string in Byte mode with Reed-Solomon ECC Level L (Versions 1..=10, up to 271 bytes).
    pub fn encode(data: &str) -> Result<Self, String> {
        let bytes = data.as_bytes();
        let spec = VERSION_SPECS
            .iter()
            .find(|s| bytes.len() <= s.max_bytes)
            .ok_or_else(|| {
                format!(
                    "QR payload is {} bytes; maximum supported is 271 bytes (Version 10-L).",
                    bytes.len()
                )
            })?;

        let data_codewords = encode_byte_mode(bytes, spec);
        let interleaved = build_interleaved_codewords(&data_codewords, spec);

        let size = 17 + 4 * spec.version;
        let mut base = vec![false; size * size];
        let mut is_function = vec![false; size * size];

        place_function_patterns(spec, size, &mut base, &mut is_function);
        place_data_bits(size, &interleaved, &is_function, &mut base);

        let mut best_penalty = usize::MAX;
        let mut best_modules = Vec::new();

        for mask in 0..8u8 {
            let mut candidate = base.clone();
            apply_mask(size, mask, &is_function, &mut candidate);
            write_format_info(size, mask, &mut candidate);
            let penalty = evaluate_penalty(size, &candidate);
            if penalty < best_penalty {
                best_penalty = penalty;
                best_modules = candidate;
            }
        }

        Ok(Self {
            size,
            modules: best_modules,
        })
    }

    /// Returns the matrix width/height in modules (e.g. `21` for Version 1, `33` for Version 4).
    pub fn size(&self) -> usize {
        self.size
    }

    /// Returns `true` if the module at `(x, y)` is dark. Out-of-bounds coordinates return `false`.
    pub fn get(&self, x: usize, y: usize) -> bool {
        if x < self.size && y < self.size {
            self.modules[y * self.size + x]
        } else {
            false
        }
    }

    /// Renders a crisp, zero-hardcoded-color SVG with a 2-module quiet zone and `fill="currentColor"`,
    /// ready for GPUI `Icon::default().data(...)` tinted via DS `Appearance::palette()`.
    pub fn to_svg_bytes(&self, pixel_size: usize) -> Vec<u8> {
        let size = self.size();
        let quiet = 2usize;
        let view_box = size + quiet * 2;
        let px_dim = pixel_size.max(view_box);

        let mut svg = String::with_capacity(size * size * 2 + 256);
        let _ = write!(
            svg,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{px_dim}" height="{px_dim}" viewBox="0 0 {view_box} {view_box}" shape-rendering="crispEdges"><path fill="currentColor" d=""#,
        );

        for y in 0..size {
            let mut x = 0;
            while x < size {
                if self.get(x, y) {
                    let start = x;
                    while x < size && self.get(x, y) {
                        x += 1;
                    }
                    let run = x - start;
                    let _ = write!(
                        svg,
                        "M{} {}h{run}v1h-{run}z",
                        start + quiet,
                        y + quiet
                    );
                } else {
                    x += 1;
                }
            }
        }

        svg.push_str(r#""/></svg>"#);
        svg.into_bytes()
    }
}

use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{LazyLock, RwLock};

static QR_SVG_ASSETS: LazyLock<RwLock<HashMap<String, Vec<u8>>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

/// Looks up a previously encoded QR SVG asset served via `RedcodeAssets`.
pub fn load_qr_svg_asset(path: &str) -> Option<Vec<u8>> {
    if !path.starts_with("redcode/qr/") {
        return None;
    }
    QR_SVG_ASSETS
        .read()
        .ok()
        .and_then(|map| map.get(path).cloned())
}

fn cached_qr_svg_path(payload: &str, size_px: usize) -> Result<SharedString, String> {
    let mut hasher = DefaultHasher::new();
    payload.hash(&mut hasher);
    size_px.hash(&mut hasher);
    let path = format!("redcode/qr/{:016x}-{size_px}.svg", hasher.finish());
    if let Ok(map) = QR_SVG_ASSETS.read()
        && map.contains_key(&path)
    {
        return Ok(SharedString::from(path));
    }
    let qr = QrCode::encode(payload)?;
    let svg_bytes = qr.to_svg_bytes(size_px);
    if let Ok(mut map) = QR_SVG_ASSETS.write() {
        if map.len() >= 32 {
            map.clear();
        }
        map.insert(path.clone(), svg_bytes);
    }
    Ok(SharedString::from(path))
}

/// Renders a scannable QR Code inside a `@reddb-io/design-system` `Card`, strictly tinted via
/// `Appearance::palette()` (`p.canvas` quiet-zone surface + `p.ink` vector modules).
pub fn render_qr_card(
    a: &Appearance,
    id: impl Into<ElementId>,
    payload: &str,
    caption: &str,
) -> AnyElement {
    let p = a.palette();
    let s = a.spatial();

    match cached_qr_svg_path(payload, 168) {
        Ok(asset_path) => Card::new(a)
            .id(id)
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(s.gap_sm())
                    .child(
                        div()
                            .p(s.inset_sm())
                            .rounded(a.radius())
                            .border_1()
                            .border_color(p.border.gpui())
                            .bg(p.canvas.gpui())
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                Icon::default()
                                    .path(asset_path)
                                    .with_size(px(168.))
                                    .text_color(p.ink.gpui()),
                            ),
                    )
                    .child(
                        Text::new(a, caption.to_owned())
                            .role(TextRole::Caption)
                            .muted(true),
                    ),
            )
            .into_any_element(),
        Err(err) => Card::new(a)
            .child(
                Alert::new(a, id, format!("QR code unavailable: {err}"))
                    .title("QR Encoding Warning")
                    .tone(Tone::Warning),
            )
            .into_any_element(),
    }
}

// ---------- ISO/IEC 18004 Encoding Internals ----------

fn push_bits(bits: &mut Vec<bool>, value: usize, count: usize) {
    for shift in (0..count).rev() {
        bits.push(((value >> shift) & 1) != 0);
    }
}

fn encode_byte_mode(bytes: &[u8], spec: &VersionSpec) -> Vec<u8> {
    let capacity_bits = spec.data_codewords * 8;
    let mut bits = Vec::with_capacity(capacity_bits);

    // Mode indicator: Byte mode = 0100
    push_bits(&mut bits, 0b0100, 4);
    // Character count indicator: 8 bits for Versions 1..=9, 16 bits for Version 10
    let count_bits = if spec.version < 10 { 8 } else { 16 };
    push_bits(&mut bits, bytes.len(), count_bits);

    for &byte in bytes {
        push_bits(&mut bits, usize::from(byte), 8);
    }

    // Terminator (up to 4 zero bits)
    let terminator = 4usize.min(capacity_bits.saturating_sub(bits.len()));
    push_bits(&mut bits, 0, terminator);

    // Pad to byte boundary
    while !bits.len().is_multiple_of(8) {
        bits.push(false);
    }

    let mut codewords = Vec::with_capacity(spec.data_codewords);
    for chunk in bits.as_chunks::<8>().0 {
        let mut b = 0u8;
        for &bit in chunk {
            b = (b << 1) | u8::from(bit);
        }
        codewords.push(b);
    }

    // Pad codewords alternating 0xEC and 0x11
    let mut pad_toggle = false;
    while codewords.len() < spec.data_codewords {
        codewords.push(if pad_toggle { 0x11 } else { 0xEC });
        pad_toggle = !pad_toggle;
    }

    codewords
}

/// Multiplication in GF(2^8) modulo x^8 + x^4 + x^3 + x^2 + 1 (0x11D).
fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut out = 0u8;
    for _ in 0..8 {
        if (b & 1) != 0 {
            out ^= a;
        }
        let carry = a & 0x80;
        a <<= 1;
        if carry != 0 {
            a ^= 0x1D;
        }
        b >>= 1;
    }
    out
}

/// Builds the monic Reed-Solomon generator polynomial of degree `degree`
/// as coefficients `[1, c_1, ..., c_degree]`.
fn rs_generator(degree: usize) -> Vec<u8> {
    let mut poly = vec![1u8];
    let mut root = 1u8;
    for _ in 0..degree {
        let mut next = vec![0u8; poly.len() + 1];
        for (i, &coeff) in poly.iter().enumerate() {
            next[i] ^= coeff;
            next[i + 1] ^= gf_mul(coeff, root);
        }
        poly = next;
        root = gf_mul(root, 2);
    }
    poly
}

fn rs_remainder(data: &[u8], poly: &[u8]) -> Vec<u8> {
    let ec_len = poly.len() - 1;
    let mut rem = vec![0u8; ec_len];
    for &byte in data {
        let factor = byte ^ rem[0];
        rem.rotate_left(1);
        rem[ec_len - 1] = 0;
        if factor != 0 {
            for (r, &g) in rem.iter_mut().zip(&poly[1..]) {
                *r ^= gf_mul(g, factor);
            }
        }
    }
    rem
}

fn build_interleaved_codewords(data: &[u8], spec: &VersionSpec) -> Vec<u8> {
    let poly = rs_generator(spec.ec_per_block);
    let mut data_blocks: Vec<&[u8]> = Vec::with_capacity(spec.g1_blocks + spec.g2_blocks);
    let mut ec_blocks: Vec<Vec<u8>> = Vec::with_capacity(spec.g1_blocks + spec.g2_blocks);

    let mut offset = 0usize;
    for _ in 0..spec.g1_blocks {
        let slice = &data[offset..offset + spec.g1_data];
        offset += spec.g1_data;
        ec_blocks.push(rs_remainder(slice, &poly));
        data_blocks.push(slice);
    }
    for _ in 0..spec.g2_blocks {
        let slice = &data[offset..offset + spec.g2_data];
        offset += spec.g2_data;
        ec_blocks.push(rs_remainder(slice, &poly));
        data_blocks.push(slice);
    }

    let max_data_len = spec.g1_data.max(spec.g2_data);
    let total_cw = spec.data_codewords + (spec.g1_blocks + spec.g2_blocks) * spec.ec_per_block;
    let mut out = Vec::with_capacity(total_cw);

    for i in 0..max_data_len {
        for blk in &data_blocks {
            if let Some(&b) = blk.get(i) {
                out.push(b);
            }
        }
    }
    for i in 0..spec.ec_per_block {
        for ec in &ec_blocks {
            out.push(ec[i]);
        }
    }
    out
}

fn set_fn_module(
    size: usize,
    x: usize,
    y: usize,
    dark: bool,
    modules: &mut [bool],
    is_function: &mut [bool],
) {
    let idx = y * size + x;
    modules[idx] = dark;
    is_function[idx] = true;
}

fn place_finder(
    size: usize,
    cx: isize,
    cy: isize,
    modules: &mut [bool],
    is_function: &mut [bool],
) {
    for dy in -4..=4isize {
        for dx in -4..=4isize {
            let x = cx + dx;
            let y = cy + dy;
            if x >= 0 && y >= 0 && (x as usize) < size && (y as usize) < size {
                let dist = dx.abs().max(dy.abs());
                let dark = dist != 2 && dist != 4;
                set_fn_module(size, x as usize, y as usize, dark, modules, is_function);
            }
        }
    }
}

fn place_alignment(
    size: usize,
    cx: usize,
    cy: usize,
    modules: &mut [bool],
    is_function: &mut [bool],
) {
    for dy in -2..=2isize {
        for dx in -2..=2isize {
            let x = (cx as isize + dx) as usize;
            let y = (cy as isize + dy) as usize;
            let dark = dx.abs().max(dy.abs()) != 1;
            set_fn_module(size, x, y, dark, modules, is_function);
        }
    }
}

fn version_info_bits(version: usize) -> u32 {
    let mut rem = version as u32;
    for _ in 0..12 {
        rem = (rem << 1) ^ ((rem >> 11) * 0x1F25);
    }
    ((version as u32) << 12) | rem
}

fn format_info_bits(mask: u8) -> u16 {
    // Error Correction Level L format indicator is 0b01
    let data: u16 = (0b01 << 3) | u16::from(mask & 0b111);
    let mut rem = data;
    for _ in 0..10 {
        rem = (rem << 1) ^ ((rem >> 9) * 0x537);
    }
    ((data << 10) | rem) ^ 0x5412
}

fn place_function_patterns(
    spec: &VersionSpec,
    size: usize,
    modules: &mut [bool],
    is_function: &mut [bool],
) {
    // Timing patterns
    for i in 0..size {
        set_fn_module(size, 6, i, i.is_multiple_of(2), modules, is_function);
        set_fn_module(size, i, 6, i.is_multiple_of(2), modules, is_function);
    }

    // Three 7x7 finder patterns + 1-module quiet separators
    let s = size as isize;
    place_finder(size, 3, 3, modules, is_function);
    place_finder(size, s - 4, 3, modules, is_function);
    place_finder(size, 3, s - 4, modules, is_function);

    // Alignment patterns (Versions 2..=10)
    if let Some(&last) = spec.alignment.last() {
        for &cy in spec.alignment {
            for &cx in spec.alignment {
                let overlaps_finder =
                    (cx == 6 && cy == 6) || (cx == 6 && cy == last) || (cx == last && cy == 6);
                if !overlaps_finder {
                    place_alignment(size, cx, cy, modules, is_function);
                }
            }
        }
    }

    // Reserve format info strips (written with final mask bits later)
    for i in 0..=8 {
        if i != 6 {
            set_fn_module(size, 8, i, false, modules, is_function);
            set_fn_module(size, i, 8, false, modules, is_function);
        }
    }
    for i in 0..8 {
        set_fn_module(size, size - 1 - i, 8, false, modules, is_function);
    }
    for i in 0..7 {
        set_fn_module(size, 8, size - 1 - i, false, modules, is_function);
    }

    // Fixed dark module at (8, size - 8)
    set_fn_module(size, 8, size - 8, true, modules, is_function);

    // Version info blocks for Versions 7..=10
    if spec.version >= 7 {
        let bits = version_info_bits(spec.version);
        for i in 0..18usize {
            let dark = ((bits >> i) & 1) != 0;
            let a = size - 11 + (i % 3);
            let b = i / 3;
            set_fn_module(size, a, b, dark, modules, is_function);
            set_fn_module(size, b, a, dark, modules, is_function);
        }
    }
}

fn place_data_bits(
    size: usize,
    codewords: &[u8],
    is_function: &[bool],
    modules: &mut [bool],
) {
    let total_bits = codewords.len() * 8;
    let mut bit_idx = 0usize;
    let mut right = size - 1;
    let mut upward = true;

    loop {
        if right == 6 {
            right = 5;
        }
        for step in 0..size {
            let y = if upward { size - 1 - step } else { step };
            for dx in 0..2 {
                let x = right - dx;
                let idx = y * size + x;
                if !is_function[idx] {
                    let dark = if bit_idx < total_bits {
                        let byte = codewords[bit_idx / 8];
                        ((byte >> (7 - (bit_idx % 8))) & 1) != 0
                    } else {
                        false
                    };
                    modules[idx] = dark;
                    bit_idx += 1;
                }
            }
        }
        upward = !upward;
        if right < 2 {
            break;
        }
        right -= 2;
    }
}

fn mask_condition(mask: u8, x: usize, y: usize) -> bool {
    match mask {
        0 => (x + y).is_multiple_of(2),
        1 => y.is_multiple_of(2),
        2 => x.is_multiple_of(3),
        3 => (x + y).is_multiple_of(3),
        4 => ((y / 2) + (x / 3)).is_multiple_of(2),
        5 => (x * y) % 2 + (x * y) % 3 == 0,
        6 => ((x * y) % 2 + (x * y) % 3).is_multiple_of(2),
        _ => ((x + y) % 2 + (x * y) % 3).is_multiple_of(2),
    }
}

fn apply_mask(size: usize, mask: u8, is_function: &[bool], modules: &mut [bool]) {
    for y in 0..size {
        for x in 0..size {
            let idx = y * size + x;
            if !is_function[idx] && mask_condition(mask, x, y) {
                modules[idx] = !modules[idx];
            }
        }
    }
}

fn write_format_info(size: usize, mask: u8, modules: &mut [bool]) {
    let bits = format_info_bits(mask);

    // Copy 1: around top-left finder
    for i in 0..6usize {
        modules[i * size + 8] = ((bits >> i) & 1) != 0;
    }
    modules[7 * size + 8] = ((bits >> 6) & 1) != 0;
    modules[8 * size + 8] = ((bits >> 7) & 1) != 0;
    modules[8 * size + 7] = ((bits >> 8) & 1) != 0;
    for i in 9..15usize {
        modules[8 * size + (14 - i)] = ((bits >> i) & 1) != 0;
    }

    // Copy 2: split across top-right and bottom-left finders
    for i in 0..8usize {
        modules[8 * size + (size - 1 - i)] = ((bits >> i) & 1) != 0;
    }
    for i in 8..15usize {
        modules[(size - 15 + i) * size + 8] = ((bits >> i) & 1) != 0;
    }

    // Dark module stays dark
    modules[(size - 8) * size + 8] = true;
}

fn evaluate_penalty(size: usize, modules: &[bool]) -> usize {
    let mut penalty = 0usize;

    // N1: 5+ consecutive same-color modules in rows and columns
    for y in 0..size {
        let mut run_color = modules[y * size];
        let mut run_len = 1usize;
        for x in 1..size {
            let c = modules[y * size + x];
            if c == run_color {
                run_len += 1;
            } else {
                if run_len >= 5 {
                    penalty += 3 + (run_len - 5);
                }
                run_color = c;
                run_len = 1;
            }
        }
        if run_len >= 5 {
            penalty += 3 + (run_len - 5);
        }
    }
    for x in 0..size {
        let mut run_color = modules[x];
        let mut run_len = 1usize;
        for y in 1..size {
            let c = modules[y * size + x];
            if c == run_color {
                run_len += 1;
            } else {
                if run_len >= 5 {
                    penalty += 3 + (run_len - 5);
                }
                run_color = c;
                run_len = 1;
            }
        }
        if run_len >= 5 {
            penalty += 3 + (run_len - 5);
        }
    }

    // N2: 2x2 blocks of identical color
    for y in 0..(size - 1) {
        for x in 0..(size - 1) {
            let c = modules[y * size + x];
            if c == modules[y * size + x + 1]
                && c == modules[(y + 1) * size + x]
                && c == modules[(y + 1) * size + x + 1]
            {
                penalty += 3;
            }
        }
    }

    // N3: finder-like 1:1:3:1:1 pattern bordered by 4 light modules
    const PAT_A: [bool; 11] = [
        true, false, true, true, true, false, true, false, false, false, false,
    ];
    const PAT_B: [bool; 11] = [
        false, false, false, false, true, false, true, true, true, false, true,
    ];
    for y in 0..size {
        let row = &modules[y * size..(y + 1) * size];
        for win in row.windows(11) {
            if win == PAT_A || win == PAT_B {
                penalty += 40;
            }
        }
    }
    for x in 0..size {
        for y in 0..=(size - 11) {
            let mut match_a = true;
            let mut match_b = true;
            for (k, (&pa, &pb)) in PAT_A.iter().zip(PAT_B.iter()).enumerate() {
                let m = modules[(y + k) * size + x];
                if m != pa {
                    match_a = false;
                }
                if m != pb {
                    match_b = false;
                }
                if !match_a && !match_b {
                    break;
                }
            }
            if match_a || match_b {
                penalty += 40;
            }
        }
    }

    // N4: dark module balance deviation from 50%
    let dark = modules.iter().filter(|&&m| m).count() as isize;
    let total = modules.len() as isize;
    let k = (20 * dark - 10 * total).abs() / total;
    penalty += (k as usize) * 10;

    penalty
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_finder_at(qr: &QrCode, ox: usize, oy: usize) {
        for dy in 0..7 {
            for dx in 0..7 {
                let dist = (dx as isize - 3).abs().max((dy as isize - 3).abs());
                let expected = dist != 2;
                assert_eq!(
                    qr.get(ox + dx, oy + dy),
                    expected,
                    "finder mismatch at ({}, {}) for origin ({ox}, {oy})",
                    ox + dx,
                    oy + dy
                );
            }
        }
    }

    #[::core::prelude::v1::test]
    fn encodes_version_1_and_version_4_with_valid_finder_patterns() {
        // Version 1-L holds up to 17 bytes (21x21)
        let v1 = QrCode::encode("REDCODE-V1").expect("encode v1");
        assert_eq!(v1.size(), 21);
        assert_finder_at(&v1, 0, 0);
        assert_finder_at(&v1, 14, 0);
        assert_finder_at(&v1, 0, 14);
        assert!(v1.get(8, 13), "fixed dark module at (8, size - 8)");

        // Version 4-L holds 54..=78 bytes (33x33)
        let v4_payload = "https://redcode.opentunnel.xyz:35555/auth/connect/ABCD-EFGH-1234";
        assert!((54..=78).contains(&v4_payload.len()));
        let v4 = QrCode::encode(v4_payload).expect("encode v4");
        assert_eq!(v4.size(), 33);
        assert_finder_at(&v4, 0, 0);
        assert_finder_at(&v4, 26, 0);
        assert_finder_at(&v4, 0, 26);
        assert!(v4.get(8, 25), "fixed dark module at (8, size - 8)");
    }

    #[::core::prelude::v1::test]
    fn matrix_output_is_deterministic_and_rs_syndrome_is_zero() {
        let url = "https://192.168.1.10:35555/auth/connect/ABCD-1234";
        let a = QrCode::encode(url).expect("encode first");
        let b = QrCode::encode(url).expect("encode second");
        assert_eq!(a, b);
        assert_eq!(a.size(), 29); // 49 bytes -> Version 3 (29x29)

        // Verify Reed-Solomon syndromes evaluate to 0 at every root alpha^0..alpha^(ec-1)
        let spec = &VERSION_SPECS[0];
        let data = encode_byte_mode(b"HELLO", spec);
        let poly = rs_generator(spec.ec_per_block);
        let ec = rs_remainder(&data, &poly);
        let mut codeword = data;
        codeword.extend_from_slice(&ec);

        let mut alpha = 1u8;
        for i in 0..spec.ec_per_block {
            let mut acc = 0u8;
            for &coeff in &codeword {
                acc = gf_mul(acc, alpha) ^ coeff;
            }
            assert_eq!(acc, 0, "RS syndrome must be zero at root alpha^{i}");
            alpha = gf_mul(alpha, 2);
        }

        // Verify BCH format & version info reference values (ISO/IEC 18004 Annex C & D)
        assert_eq!(format_info_bits(0), 0x77C4);
        assert_eq!(version_info_bits(7), 0x07C94);
    }

    #[::core::prelude::v1::test]
    fn renders_valid_current_color_svg_for_pairing_url() {
        let url = "https://192.168.1.10:35555/auth/connect/ABCD-1234";
        let qr = QrCode::encode(url).expect("encode pairing url");
        let svg_bytes = qr.to_svg_bytes(168);
        let svg = String::from_utf8(svg_bytes).expect("valid utf8 svg");

        assert!(svg.starts_with("<svg "));
        assert!(svg.ends_with("</svg>"));
        assert!(svg.contains(r#"fill="currentColor""#));
        assert!(svg.contains(r#"viewBox="0 0 33 33""#)); // 29 + 2*2 quiet zone
        assert!(svg.contains("<path "));
        assert!(!svg.contains('#'), "SVG must not contain hardcoded hex colors");
    }

    #[::core::prelude::v1::test]
    fn encodes_version_10_max_capacity_and_rejects_overflow() {
        let max_payload = "a".repeat(271);
        let v10 = QrCode::encode(&max_payload).expect("encode 271-byte v10");
        assert_eq!(v10.size(), 57);
        assert_finder_at(&v10, 0, 0);
        assert_finder_at(&v10, 50, 0);
        assert_finder_at(&v10, 0, 50);

        let too_large = "a".repeat(272);
        assert!(QrCode::encode(&too_large).is_err());
    }
}
