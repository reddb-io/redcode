//! 1:1 port of `packages/gui-extensions/src/browser/icon.ts`.

use super::binary_tunnel::BoxFuture;
use super::ipc::MAX_ICON_URL;
use super::network::{BrowserNetwork, FetchedIcon};
use crate::util::base64::bytes_to_base64;
use regex::Regex;
use std::sync::LazyLock;

static CANDIDATE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(?:https?:|data:image/)").unwrap());
static DATA_PREFIX_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^data:").unwrap());
static INLINE_DATA_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)^data:(image/[\w.+-]+)(;base64)?,(.*)$").unwrap());
static SVG_TAG_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<svg[\s>]").unwrap());

/// Pixel dimensions of a decoded raster icon image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IconSize {
    pub width: u32,
    pub height: u32,
}

/// Resize options passed to [`NativeIconImage::resize`], matching Electron's `NativeImage.resize`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IconResizeOptions {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub quality: &'static str,
}

/// Headless abstraction over Electron's `NativeImage` surface used by `icon.ts`.
pub trait NativeIconImage: Send + Sync {
    fn is_empty(&self) -> bool;
    fn size(&self) -> IconSize;
    fn resize(&self, options: IconResizeOptions) -> Box<dyn NativeIconImage>;
    fn to_data_url(&self) -> String;
}

/// Factory matching Electron's `nativeImage.createFromBuffer`.
pub trait NativeImageFactory: Send + Sync {
    fn create_from_buffer(&self, data: &[u8]) -> Box<dyn NativeIconImage>;
}

/// Network icon fetcher abstraction implemented by [`BrowserNetwork`].
pub trait IconNetwork: Send + Sync {
    fn fetch_icon(&self, url: &str) -> BoxFuture<Option<FetchedIcon>>;
}

impl IconNetwork for BrowserNetwork {
    fn fetch_icon(&self, url: &str) -> BoxFuture<Option<FetchedIcon>> {
        let net = self.clone();
        let target = url.to_owned();
        Box::pin(async move { net.icon(&target).await })
    }
}

struct BasicPngImage {
    bytes: Vec<u8>,
    size: Option<IconSize>,
}

impl BasicPngImage {
    fn from_bytes(data: &[u8]) -> Self {
        const PNG_SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
        let size = if data.len() >= 24 && &data[0..8] == PNG_SIG && &data[12..16] == b"IHDR" {
            let width = u32::from_be_bytes([data[16], data[17], data[18], data[19]]);
            let height = u32::from_be_bytes([data[20], data[21], data[22], data[23]]);
            if width > 0 && height > 0 {
                Some(IconSize { width, height })
            } else {
                None
            }
        } else {
            None
        };
        Self {
            bytes: data.to_vec(),
            size,
        }
    }
}

impl NativeIconImage for BasicPngImage {
    fn is_empty(&self) -> bool {
        self.size.is_none()
    }

    fn size(&self) -> IconSize {
        self.size.unwrap_or(IconSize {
            width: 0,
            height: 0,
        })
    }

    fn resize(&self, options: IconResizeOptions) -> Box<dyn NativeIconImage> {
        let next_size = self.size.map(|orig| match (options.width, options.height) {
            (Some(w), None) => IconSize {
                width: w,
                height: ((orig.height as u64 * w as u64) / orig.width.max(1) as u64).max(1) as u32,
            },
            (None, Some(h)) => IconSize {
                width: ((orig.width as u64 * h as u64) / orig.height.max(1) as u64).max(1) as u32,
                height: h,
            },
            (Some(w), Some(h)) => IconSize {
                width: w,
                height: h,
            },
            (None, None) => orig,
        });
        Box::new(Self {
            bytes: self.bytes.clone(),
            size: next_size,
        })
    }

    fn to_data_url(&self) -> String {
        format!("data:image/png;base64,{}", bytes_to_base64(&self.bytes))
    }
}

/// Default headless [`NativeImageFactory`] that recognizes PNG headers and rejects non-image payloads.
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultNativeImageFactory;

impl NativeImageFactory for DefaultNativeImageFactory {
    fn create_from_buffer(&self, data: &[u8]) -> Box<dyn NativeIconImage> {
        Box::new(BasicPngImage::from_bytes(data))
    }
}

/// The first of a page's icon candidates that loads, as a data URL small enough to report and store.
///
/// An SVG stays as it is; any other format is redrawn as a PNG of at most 32px, which also drops
/// anything that is not an image. Never errors: a candidate that fails falls through to the next.
pub async fn load_icon(candidates: &[&str], network: Option<&BrowserNetwork>) -> Option<String> {
    load_icon_with(candidates, network, &DefaultNativeImageFactory).await
}

/// Like [`load_icon`], accepting any [`IconNetwork`] and [`NativeImageFactory`].
pub async fn load_icon_with<N: IconNetwork + ?Sized>(
    candidates: &[&str],
    network: Option<&N>,
    images: &dyn NativeImageFactory,
) -> Option<String> {
    for url in candidates
        .iter()
        .copied()
        .filter(|url| CANDIDATE_RE.is_match(url))
        .take(3)
    {
        let fetched = if DATA_PREFIX_RE.is_match(url) {
            inline(url)
        } else if let Some(net) = network {
            net.fetch_icon(url).await
        } else {
            None
        };

        if let Some(icon) = fetched.and_then(|item| encode(&item, images)) {
            return Some(icon);
        }
    }
    None
}

fn inline(url: &str) -> Option<FetchedIcon> {
    let caps = INLINE_DATA_RE.captures(url)?;
    let mime = caps.get(1)?.as_str().to_ascii_lowercase();
    let is_base64 = caps.get(2).is_some();
    let body = caps.get(3).map_or("", |m| m.as_str());
    let data = if is_base64 {
        decode_base64_lenient(body)
    } else {
        unescape(body)
    };
    Some(FetchedIcon { mime, data })
}

// Lenient base64 decode matching Node's `Buffer.from(body, "base64")`.
fn decode_base64_lenient(input: &str) -> Vec<u8> {
    let mut vals = Vec::with_capacity(input.len());
    for byte in input.bytes() {
        let val = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            _ => continue,
        };
        vals.push(val);
    }

    let mut out = Vec::with_capacity((vals.len() * 3) / 4);
    let mut i = 0;
    while i + 1 < vals.len() {
        let v0 = vals[i] as u32;
        let v1 = vals[i + 1] as u32;
        out.push(((v0 << 2) | (v1 >> 4)) as u8);
        if i + 2 < vals.len() {
            let v2 = vals[i + 2] as u32;
            out.push((((v1 & 0x0f) << 4) | (v2 >> 2)) as u8);
            if i + 3 < vals.len() {
                let v3 = vals[i + 3] as u32;
                out.push((((v2 & 0x03) << 6) | v3) as u8);
            }
        }
        i += 4;
    }
    out
}

// Percent-decodes to bytes. A stray `%`, as in `width="100%"`, stays as it is rather than failing the whole icon.
fn unescape(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn encode(fetched: &FetchedIcon, images: &dyn NativeImageFactory) -> Option<String> {
    // An SVG in an <img> runs no script and loads nothing, so it needs no redrawing; one with no drawing is no icon.
    if fetched.mime == "image/svg+xml" {
        let utf8 = String::from_utf8_lossy(&fetched.data);
        if !SVG_TAG_RE.is_match(&utf8) {
            return None;
        }
        let url = format!("data:image/svg+xml;base64,{}", bytes_to_base64(&fetched.data));
        return (url.len() <= MAX_ICON_URL).then_some(url);
    }

    let image = images.create_from_buffer(&fetched.data);
    if image.is_empty() {
        return None;
    }
    let size = image.size();

    // The longer side fits 32px; resizing one side keeps the shape.
    let fitted = if size.width.max(size.height) <= 32 {
        image
    } else if size.width >= size.height {
        image.resize(IconResizeOptions {
            width: Some(32),
            height: None,
            quality: "best",
        })
    } else {
        image.resize(IconResizeOptions {
            width: None,
            height: Some(32),
            quality: "best",
        })
    };

    let url = fitted.to_data_url();
    (url.len() <= MAX_ICON_URL).then_some(url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    struct MockIconNet {
        responses: HashMap<String, Option<FetchedIcon>>,
        requested: Mutex<Vec<String>>,
    }

    impl IconNetwork for MockIconNet {
        fn fetch_icon(&self, url: &str) -> BoxFuture<Option<FetchedIcon>> {
            self.requested.lock().unwrap().push(url.to_owned());
            let res = self.responses.get(url).cloned().flatten();
            Box::pin(async move { res })
        }
    }

    struct RecordingImage {
        size: IconSize,
        empty: bool,
        url: String,
        resizes: Arc<Mutex<Vec<IconResizeOptions>>>,
    }

    impl NativeIconImage for RecordingImage {
        fn is_empty(&self) -> bool {
            self.empty
        }

        fn size(&self) -> IconSize {
            self.size
        }

        fn resize(&self, options: IconResizeOptions) -> Box<dyn NativeIconImage> {
            self.resizes.lock().unwrap().push(options);
            Box::new(Self {
                size: IconSize {
                    width: options.width.unwrap_or(self.size.width),
                    height: options.height.unwrap_or(self.size.height),
                },
                empty: self.empty,
                url: self.url.clone(),
                resizes: Arc::clone(&self.resizes),
            })
        }

        fn to_data_url(&self) -> String {
            self.url.clone()
        }
    }

    struct MockFactory {
        size: IconSize,
        empty: bool,
        url: String,
        resizes: Arc<Mutex<Vec<IconResizeOptions>>>,
    }

    impl NativeImageFactory for MockFactory {
        fn create_from_buffer(&self, _data: &[u8]) -> Box<dyn NativeIconImage> {
            Box::new(RecordingImage {
                size: self.size,
                empty: self.empty,
                url: self.url.clone(),
                resizes: Arc::clone(&self.resizes),
            })
        }
    }

    #[tokio::test]
    async fn inline_svg_handles_stray_percent_and_drops_non_svg_markup() {
        let svg_with_percent = r#"data:image/svg+xml,%3Csvg width="100%" viewBox="0 0 16 16"%3E%3C/svg%3E"#;
        let encoded = load_icon(&["ftp://ignored", "data:text/html,nope", svg_with_percent], None)
            .await
            .expect("valid svg data url loads");
        assert!(encoded.starts_with("data:image/svg+xml;base64,"));

        // SVG without an <svg> element is dropped.
        assert_eq!(
            load_icon(&["data:image/svg+xml,<script>alert(1)</script>"], None).await,
            None
        );

        // Oversized SVG exceeding MAX_ICON_URL is dropped.
        let huge = format!("data:image/svg+xml,<svg>{}</svg>", "a".repeat(MAX_ICON_URL));
        assert_eq!(load_icon(&[&huge], None).await, None);
    }

    #[tokio::test]
    async fn tries_at_most_three_valid_candidates_and_resizes_along_longer_axis() {
        let mut responses = HashMap::new();
        responses.insert("https://a.test/1.png".to_owned(), None);
        responses.insert(
            "https://a.test/2.png".to_owned(),
            Some(FetchedIcon {
                mime: "image/png".to_owned(),
                data: vec![1, 2, 3],
            }),
        );
        responses.insert(
            "https://a.test/4.png".to_owned(),
            Some(FetchedIcon {
                mime: "image/png".to_owned(),
                data: vec![9],
            }),
        );
        let net = MockIconNet {
            responses,
            requested: Mutex::new(Vec::new()),
        };

        let resizes = Arc::new(Mutex::new(Vec::new()));
        let wide_factory = MockFactory {
            size: IconSize {
                width: 64,
                height: 32,
            },
            empty: false,
            url: "data:image/png;base64,WIDE".to_owned(),
            resizes: Arc::clone(&resizes),
        };

        let result = load_icon_with(
            &[
                "javascript:bad",
                "https://a.test/1.png",
                "https://a.test/2.png",
                "https://a.test/3.png",
                "https://a.test/4.png",
            ],
            Some(&net),
            &wide_factory,
        )
        .await;
        assert_eq!(result.as_deref(), Some("data:image/png;base64,WIDE"));
        assert_eq!(
            *net.requested.lock().unwrap(),
            vec!["https://a.test/1.png", "https://a.test/2.png"]
        );
        assert_eq!(
            *resizes.lock().unwrap(),
            vec![IconResizeOptions {
                width: Some(32),
                height: None,
                quality: "best"
            }]
        );

        // Tall image resizes by height=32.
        let tall_resizes = Arc::new(Mutex::new(Vec::new()));
        let tall_factory = MockFactory {
            size: IconSize {
                width: 16,
                height: 64,
            },
            empty: false,
            url: "data:image/png;base64,TALL".to_owned(),
            resizes: Arc::clone(&tall_resizes),
        };
        let tall = load_icon_with(
            &["data:image/png;base64,AAAA"],
            None::<&MockIconNet>,
            &tall_factory,
        )
        .await;
        assert_eq!(tall.as_deref(), Some("data:image/png;base64,TALL"));
        assert_eq!(
            *tall_resizes.lock().unwrap(),
            vec![IconResizeOptions {
                width: None,
                height: Some(32),
                quality: "best"
            }]
        );

        // Fourth candidate beyond the 3-candidate cap is never tried.
        let cap_net = MockIconNet {
            responses: HashMap::from([(
                "https://a.test/4.png".to_owned(),
                Some(FetchedIcon {
                    mime: "image/svg+xml".to_owned(),
                    data: b"<svg></svg>".to_vec(),
                }),
            )]),
            requested: Mutex::new(Vec::new()),
        };
        let capped = load_icon_with(
            &[
                "https://a.test/1.png",
                "https://a.test/2.png",
                "https://a.test/3.png",
                "https://a.test/4.png",
            ],
            Some(&cap_net),
            &DefaultNativeImageFactory,
        )
        .await;
        assert_eq!(capped, None);
        assert_eq!(cap_net.requested.lock().unwrap().len(), 3);
    }
}
