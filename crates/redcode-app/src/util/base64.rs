//! 1:1 port of `packages/util/src/base64.ts`.

use anyhow::{Result, bail};

const STANDARD_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Encodes bytes as standard RFC 4648 base64 with `=` padding.
pub fn bytes_to_base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;

        out.push(STANDARD_ALPHABET[((triple >> 18) & 0x3f) as usize] as char);
        out.push(STANDARD_ALPHABET[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(STANDARD_ALPHABET[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(STANDARD_ALPHABET[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn decode_val(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// Decodes standard base64 into bytes (rejecting invalid characters or malformed lengths).
pub fn base64_to_bytes(value: &str) -> Result<Vec<u8>> {
    let clean: Vec<u8> = value
        .bytes()
        .filter(|b| !matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
        .collect();
    if clean.is_empty() {
        return Ok(Vec::new());
    }
    let stripped = match clean.iter().rposition(|&b| b != b'=') {
        Some(last) => &clean[..=last],
        None => bail!("invalid base64: padding only"),
    };
    let padding = clean.len() - stripped.len();
    if padding > 2 || (padding > 0 && !clean.len().is_multiple_of(4)) || stripped.len() % 4 == 1 {
        bail!("invalid base64 length");
    }

    let mut out = Vec::with_capacity((stripped.len() * 3) / 4);
    let mut i = 0;
    while i < stripped.len() {
        let rem = stripped.len() - i;
        let v0 = decode_val(stripped[i]).ok_or_else(|| anyhow::anyhow!("invalid base64 char"))? as u32;
        let v1 = decode_val(stripped[i + 1]).ok_or_else(|| anyhow::anyhow!("invalid base64 char"))? as u32;
        if rem == 2 {
            out.push(((v0 << 2) | (v1 >> 4)) as u8);
            break;
        }
        let v2 = decode_val(stripped[i + 2]).ok_or_else(|| anyhow::anyhow!("invalid base64 char"))? as u32;
        if rem == 3 {
            out.push(((v0 << 2) | (v1 >> 4)) as u8);
            out.push((((v1 & 0x0f) << 4) | (v2 >> 2)) as u8);
            break;
        }
        let v3 = decode_val(stripped[i + 3]).ok_or_else(|| anyhow::anyhow!("invalid base64 char"))? as u32;
        let triple = (v0 << 18) | (v1 << 12) | (v2 << 6) | v3;
        out.push(((triple >> 16) & 0xff) as u8);
        out.push(((triple >> 8) & 0xff) as u8);
        out.push((triple & 0xff) as u8);
        i += 4;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_as_standard_base64_and_decodes_back_to_the_same_bytes() {
        let bytes: Vec<u8> = (0..70_000usize).map(|index| (index % 256) as u8).collect();
        let encoded = bytes_to_base64(&bytes);
        assert_eq!(encoded.len(), bytes.len().div_ceil(3) * 4);
        assert_eq!(base64_to_bytes(&encoded).expect("decode"), bytes);
        assert_eq!(bytes_to_base64(b"hello"), "aGVsbG8=");
        assert_eq!(base64_to_bytes("aGVsbG8=").expect("decode hello"), b"hello");
    }
}
