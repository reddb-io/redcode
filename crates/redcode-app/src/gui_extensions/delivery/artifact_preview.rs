//! 1:1 port of `packages/gui-extensions/src/delivery/artifact-preview.ts`.

use crate::util::base64::bytes_to_base64;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use url::Url;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

const ORIGIN: &str = "https://artifact.invalid";

fn mime_for_ext(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "css" => "text/css",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        _ => return None,
    })
}

fn has_external_prefix(raw: &str) -> bool {
    if raw.starts_with("//") || raw.starts_with('#') {
        return true;
    }
    let bytes = raw.as_bytes();
    if bytes.is_empty() || !bytes[0].is_ascii_alphabetic() {
        return false;
    }
    for &b in &bytes[1..] {
        if b == b':' {
            return true;
        }
        if !(b.is_ascii_alphanumeric() || matches!(b, b'+' | b'.' | b'-')) {
            return false;
        }
    }
    false
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            )
        {
            out.push(((h << 4) | l) as u8);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn decode_base64(input: &str) -> Vec<u8> {
    const TABLE: [i8; 128] = {
        let mut t = [-1i8; 128];
        let mut i = 0u8;
        while i < 26 {
            t[(b'A' + i) as usize] = i as i8;
            t[(b'a' + i) as usize] = (i + 26) as i8;
            i += 1;
        }
        let mut d = 0u8;
        while d < 10 {
            t[(b'0' + d) as usize] = (d + 52) as i8;
            d += 1;
        }
        t[b'+' as usize] = 62;
        t[b'/' as usize] = 63;
        t
    };
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u32;
    for b in input.bytes() {
        if b == b'=' || b.is_ascii_whitespace() {
            continue;
        }
        if (b as usize) >= 128 {
            continue;
        }
        let val = TABLE[b as usize];
        if val < 0 {
            continue;
        }
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xff) as u8);
        }
    }
    out
}

fn resolve_asset(
    base: &str,
    raw: &str,
    files: &HashMap<String, String>,
) -> Option<String> {
    if has_external_prefix(raw) {
        return None;
    }
    let base_url = Url::parse(&format!("{ORIGIN}/{base}")).ok()?;
    let url = base_url.join(raw).ok()?;
    if url.origin().ascii_serialization() != ORIGIN {
        return None;
    }
    let name = percent_decode(url.path().trim_start_matches('/'));
    files.contains_key(&name).then_some(name)
}

async fn inline_asset<F>(
    base: &str,
    raw: &str,
    allow_css: bool,
    files: &HashMap<String, String>,
    cache: &Arc<Mutex<HashMap<String, String>>>,
    read: &F,
) -> Option<String>
where
    F: Fn(String) -> BoxFuture<String> + Send + Sync,
{
    let name = resolve_asset(base, raw, files)?;
    let ext = name.rsplit('.').next()?.to_ascii_lowercase();
    let mime = mime_for_ext(&ext)?;
    if mime == "text/css" && !allow_css {
        return None;
    }
    if let Some(existing) = cache.lock().unwrap().get(&name).cloned() {
        return Some(existing);
    }
    if cache.lock().unwrap().len() >= 64 {
        return None;
    }
    let content = read(name.clone()).await;
    let uri = if mime != "text/css" {
        format!("data:{mime};base64,{content}")
    } else {
        let css = String::from_utf8_lossy(&decode_base64(&content)).into_owned();
        let rewritten = rewrite_css_urls(&css, &name, files, cache, read).await;
        format!("data:text/css;base64,{}", bytes_to_base64(rewritten.as_bytes()))
    };
    cache.lock().unwrap().insert(name, uri.clone());
    Some(uri)
}

async fn rewrite_css_urls<F>(
    css: &str,
    css_name: &str,
    files: &HashMap<String, String>,
    cache: &Arc<Mutex<HashMap<String, String>>>,
    read: &F,
) -> String
where
    F: Fn(String) -> BoxFuture<String> + Send + Sync,
{
    let lower = css.to_ascii_lowercase();
    let bytes = css.as_bytes();
    let mut out = String::with_capacity(css.len());
    let mut i = 0;

    while i < bytes.len() {
        let Some(rel) = lower[i..].find("url(") else {
            out.push_str(&css[i..]);
            break;
        };
        let start = i + rel;
        out.push_str(&css[i..start]);
        let mut j = start + 4;
        while j < bytes.len() && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        let quote = if j < bytes.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
            let q = bytes[j];
            j += 1;
            Some(q)
        } else {
            None
        };
        let url_start = j;
        while j < bytes.len() {
            let b = bytes[j];
            if let Some(q) = quote {
                if b == q {
                    break;
                }
            } else if b == b')' || b == b'"' || b == b'\'' {
                break;
            }
            j += 1;
        }
        let raw_url = css[url_start..j].trim();
        if let Some(q) = quote {
            if j < bytes.len() && bytes[j] == q {
                j += 1;
            } else {
                out.push_str(&css[start..j]);
                i = j;
                continue;
            }
        }
        while j < bytes.len() && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        if j < bytes.len() && bytes[j] == b')' {
            let end = j + 1;
            if let Some(uri) = Box::pin(inline_asset(css_name, raw_url, false, files, cache, read)).await
            {
                out.push_str(&format!("url(\"{uri}\")"));
            } else {
                out.push_str(&css[start..end]);
            }
            i = end;
        } else {
            out.push_str(&css[start..j]);
            i = j;
        }
    }
    out
}

/// Inline local images and stylesheets without granting the preview access to the server.
pub async fn isolated_artifact_html<F>(
    entry: &str,
    html: &str,
    files: &HashMap<String, String>,
    read: F,
) -> String
where
    F: Fn(String) -> BoxFuture<String> + Send + Sync,
{
    let cache = Arc::new(Mutex::new(HashMap::<String, String>::new()));
    let bytes = html.as_bytes();
    let mut out = String::with_capacity(html.len() + 160);
    let mut i = 0;

    while i < bytes.len() {
        let mut matched_attr: Option<(&str, usize)> = None;
        for attr in ["src", "href"] {
            let len = attr.len();
            if i + len <= bytes.len()
                && html[i..i + len].eq_ignore_ascii_case(attr)
                && (i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_'))
            {
                let mut j = i + len;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b'=' {
                    j += 1;
                    while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    if j < bytes.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
                        matched_attr = Some((&html[i..i + len], j));
                        break;
                    }
                }
            }
        }

        if let Some((attr_name, quote_pos)) = matched_attr {
            let quote = bytes[quote_pos];
            let val_start = quote_pos + 1;
            if let Some(rel_end) = html[val_start..].find(quote as char) {
                let val_end = val_start + rel_end;
                let raw_val = &html[val_start..val_end];
                if let Some(uri) = inline_asset(entry, raw_val, true, files, &cache, &read).await {
                    out.push_str(attr_name);
                    out.push('=');
                    out.push(quote as char);
                    out.push_str(&uri);
                    out.push(quote as char);
                } else {
                    out.push_str(&html[i..=val_end]);
                }
                i = val_end + 1;
                continue;
            }
        }

        let ch = html[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    format!(
        "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline' data:; font-src data:\">{out}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn isolated_preview_embeds_local_styles_and_images_and_blocks_external_resources() {
        let files = HashMap::from([
            ("index.html".into(), "a".into()),
            ("styles/main.css".into(), "b".into()),
            ("images/icon.png".into(), "c".into()),
        ]);
        let css = bytes_to_base64(b"body{background:url(\"../images/icon.png\")}");
        let reads = Arc::new(Mutex::new(Vec::<String>::new()));
        let reads_ref = reads.clone();

        let html = isolated_artifact_html(
            "index.html",
            r#"<link href="styles/main.css"><img src="images/icon.png"><img src="https://elsewhere.invalid/x">"#,
            &files,
            move |name| {
                let reads_ref = reads_ref.clone();
                let css = css.clone();
                Box::pin(async move {
                    reads_ref.lock().unwrap().push(name.clone());
                    if name.ends_with(".css") {
                        css
                    } else {
                        bytes_to_base64(b"image")
                    }
                })
            },
        )
        .await;

        assert!(html.contains("default-src 'none'"));
        assert!(html.contains(r#"href="data:text/css;base64,"#));
        assert!(html.contains(r#"src="data:image/png;base64,"#));
        assert!(html.contains(r#"src="https://elsewhere.invalid/x""#));
        let mut logged = reads.lock().unwrap().clone();
        logged.sort();
        assert_eq!(logged, vec!["images/icon.png", "styles/main.css"]);
    }
}
