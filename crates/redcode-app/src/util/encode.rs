//! 1:1 port of `packages/util/src/encode.ts`.

use crate::util::base64::{base64_to_bytes, bytes_to_base64};
use anyhow::Result;

pub const DEFAULT_SAMPLED_CHECKSUM_LIMIT: usize = 500_000;

/// Unpadded URL-safe UTF-8 base64 encoding.
pub fn base64_encode(value: &str) -> String {
    bytes_to_base64(value.as_bytes())
        .replace('+', "-")
        .replace('/', "_")
        .trim_end_matches('=')
        .to_owned()
}

/// Decodes unpadded (or padded) URL-safe UTF-8 base64.
pub fn base64_decode(value: &str) -> Result<String> {
    let std_b64 = value.replace('-', "+").replace('_', "/");
    let bytes = base64_to_bytes(&std_b64)?;
    Ok(String::from_utf8(bytes)?)
}

fn to_radix_36(mut n: u32) -> String {
    const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if n == 0 {
        return "0".to_owned();
    }
    let mut buf = Vec::new();
    while n > 0 {
        buf.push(DIGITS[(n % 36) as usize] as char);
        n /= 36;
    }
    buf.into_iter().rev().collect()
}

/// FNV-1a 32-bit checksum over UTF-16 code units (exact JS `charCodeAt` semantics), formatted base-36.
pub fn checksum(content: &str) -> Option<String> {
    if content.is_empty() {
        return None;
    }
    let mut hash: u32 = 0x811c_9dc5;
    for unit in content.encode_utf16() {
        hash ^= unit as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    Some(to_radix_36(hash))
}

fn checksum_utf16_slice(units: &[u16]) -> Option<String> {
    if units.is_empty() {
        return None;
    }
    let mut hash: u32 = 0x811c_9dc5;
    for &unit in units {
        hash ^= unit as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    Some(to_radix_36(hash))
}

/// Sampled checksum matching JS UTF-16 `content.length` boundary and 5×4096-unit windows.
pub fn sampled_checksum(content: &str, limit: usize) -> Option<String> {
    if content.is_empty() {
        return None;
    }
    let units: Vec<u16> = content.encode_utf16().collect();
    let len = units.len();
    if len <= limit {
        return checksum_utf16_slice(&units);
    }

    let size: usize = 4096;
    let points = [
        0usize,
        ((len as f64) * 0.25).floor() as usize,
        ((len as f64) * 0.5).floor() as usize,
        ((len as f64) * 0.75).floor() as usize,
        len.saturating_sub(size),
    ];
    let samples: Vec<String> = points
        .into_iter()
        .map(|point| {
            let max_start = len.saturating_sub(size);
            let shifted = point.saturating_sub(size / 2);
            let start = shifted.min(max_start);
            let end = (start + size).min(len);
            checksum_utf16_slice(&units[start..end]).unwrap_or_default()
        })
        .collect();
    Some(format!("{len}:{}", samples.join(":")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_unpadded_url_safe_utf8_base64() {
        assert_eq!(base64_encode("hello"), "aGVsbG8");
        assert_eq!(base64_encode("✓ à la mode"), "4pyTIMOgIGxhIG1vZGU");
        assert_eq!(base64_decode("4pyTIMOgIGxhIG1vZGU").unwrap(), "✓ à la mode");
        assert_eq!(base64_decode("dXNlcjpwYXNz").unwrap(), "user:pass");
    }

    #[test]
    fn rejects_invalid_base64() {
        assert!(base64_decode("%%%").is_err());
    }

    #[test]
    fn keeps_stable_fnv_checksums() {
        assert_eq!(checksum(""), None);
        assert_eq!(checksum("hello").as_deref(), Some("m3bicr"));
        assert_eq!(checksum("✓ à la mode").as_deref(), Some("jmczk0"));
    }

    #[test]
    fn samples_large_values_without_changing_the_size_boundary() {
        let value = "abcdef".repeat(100);
        assert_eq!(sampled_checksum(&value, value.len()), checksum(&value));
        assert_eq!(
            sampled_checksum(&value, value.len() - 1).as_deref(),
            Some("600:1isj1k5:1isj1k5:1isj1k5:1isj1k5:1isj1k5")
        );
    }
}
