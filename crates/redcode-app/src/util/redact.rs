//! 1:1 port of `packages/util/src/redact.ts`.
//!
//! Pattern-based secret redaction for durable derived output: compaction checkpoints, session
//! titles and failure reasons. Linear-time scanning with bounded patterns and chunking.

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::sync::LazyLock;
use url::Url;

const MARK: &str = "[redacted:";
/// The most text one pattern pass scans at once.
const CHUNK: usize = 16_384;
/// How far back from a chunk's end a line break or space is looked for, so a chunk does not cut a token in two.
const SPLIT_WINDOW: usize = 2_048;
const REDACTED_URL: &str = "__REDACTED__";
const PEM_BEGIN: &str = "-----BEGIN ";
const PEM_END: &str = "-----END ";
/// Longer than any real PEM private key block.
const PEM_MAX: usize = 16_384;

pub fn placeholder(kind: &str) -> String {
    format!("{MARK}{kind}]")
}

/// `text` with every recognized secret replaced by its kind placeholder.
pub fn redact(text: &str) -> String {
    let without_pem = redact_private_keys(text);
    let mut out = String::with_capacity(without_pem.len());
    for chunk in split(&without_pem) {
        let mut current = chunk.to_owned();
        current = redact_tokens(&current);
        current = redact_url_parts(&current);
        current = redact_authorization(&current);
        current = redact_assignments(&current);
        current = redact_quoted(&current);
        out.push_str(&current);
    }
    out
}

pub fn contains_secret(text: &str) -> bool {
    redact(text) != text
}

/// `redact` over every string of a JSON value; a string under a secret-named key is withheld whole.
pub fn redact_deep(value: &Value) -> Value {
    deep(value, 0)
}

/// Keeps scheme, host, port and path, which are the diagnosis, and drops userinfo, the query
/// string and the fragment, which is where keys and signatures travel.
pub fn redact_url(input: &str) -> String {
    if let Ok(mut parsed) = Url::parse(input) {
        let _ = parsed.set_username("");
        let _ = parsed.set_password(None);
        parsed.set_query(None);
        parsed.set_fragment(None);
        return parsed.to_string();
    }
    let head = input.split(['?', '#']).next().unwrap_or("");
    if head.is_empty() {
        return REDACTED_URL.to_owned();
    }
    UNPARSEABLE_USERINFO.replace(head, "//").into_owned()
}

/// Every URL in `text` through [`redact_url`], for diagnostics where a query string carries nothing worth keeping.
pub fn redact_urls(text: &str) -> String {
    replace_urls(text, redact_url)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    High,
    Low,
}

/// One secret in the scanned text: `&text[start..end] == value`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub start: usize,
    pub end: usize,
    pub kind: String,
    pub value: String,
    pub confidence: Confidence,
}

/// Where `redact` would act, in the original text's offsets, sorted and never overlapping; as in
/// `redact`, the earlier rule wins.
pub fn find_secrets(text: &str) -> Vec<Finding> {
    let mut findings: Vec<Finding> = private_key_blocks(text)
        .into_iter()
        .map(|(start, end)| Finding {
            start,
            end,
            kind: "private-key".to_owned(),
            value: text[start..end].to_owned(),
            confidence: Confidence::High,
        })
        .collect();

    let mut offset = 0;
    for chunk in split(text) {
        for rule in TOKENS.iter() {
            let found = find_tokens(rule, chunk, offset, &findings);
            findings = merge(findings, found);
        }
        let url_found = find_urls(chunk, offset, &findings);
        findings = merge(findings, url_found);

        let assign_found = find_assignments(chunk, offset, &findings);
        findings = merge(findings, assign_found);

        let auth_found = find_authorizations(chunk, offset, &findings);
        findings = merge(findings, auth_found);

        let quoted_found = find_quoted(chunk, offset, &findings);
        findings = merge(findings, quoted_found);

        offset += chunk.len();
    }
    findings
}

#[derive(Clone, Copy)]
enum TrailCheck {
    None,
    NotAsciiAlnum,
    NotGoogleKeyChar,
}

struct TokenRule {
    pattern: Regex,
    kind: &'static str,
    trail: TrailCheck,
    min_len: usize,
    max_len: usize,
    jwt_check: bool,
}

static TOKENS: LazyLock<Vec<TokenRule>> = LazyLock::new(|| {
    // Use unbounded `+` quantifiers and enforce min/max lengths in Rust instead of
    // large `{min,4096}` regex repetitions, which unroll into ~21 MB of NFA/DFA heap.
    vec![
        TokenRule {
            pattern: Regex::new(r"\bsk-ant-[A-Za-z0-9_-]+").unwrap(),
            kind: "anthropic-key",
            trail: TrailCheck::None,
            min_len: 7 + 20,
            max_len: 7 + 400,
            jwt_check: false,
        },
        TokenRule {
            pattern: Regex::new(r"\bsk-or-[A-Za-z0-9_-]+").unwrap(),
            kind: "openrouter-key",
            trail: TrailCheck::None,
            min_len: 6 + 20,
            max_len: 6 + 400,
            jwt_check: false,
        },
        TokenRule {
            pattern: Regex::new(r"\bsk-[A-Za-z0-9_-]+").unwrap(),
            kind: "openai-key",
            trail: TrailCheck::None,
            min_len: 3 + 20,
            max_len: 3 + 400,
            jwt_check: false,
        },
        TokenRule {
            pattern: Regex::new(r"\b(?:ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]+").unwrap(),
            kind: "github-token",
            trail: TrailCheck::None,
            min_len: 4 + 30,
            max_len: 4 + 255,
            jwt_check: false,
        },
        TokenRule {
            pattern: Regex::new(r"\bgithub_pat_[A-Za-z0-9_]+").unwrap(),
            kind: "github-token",
            trail: TrailCheck::None,
            min_len: 11 + 30,
            max_len: 11 + 255,
            jwt_check: false,
        },
        TokenRule {
            pattern: Regex::new(r"\bglpat-[A-Za-z0-9_-]+").unwrap(),
            kind: "gitlab-token",
            trail: TrailCheck::None,
            min_len: 6 + 20,
            max_len: 6 + 255,
            jwt_check: false,
        },
        TokenRule {
            pattern: Regex::new(r"\b(?:AKIA|ASIA)[A-Z0-9]+").unwrap(),
            kind: "aws-access-key",
            trail: TrailCheck::NotAsciiAlnum,
            min_len: 20,
            max_len: 20,
            jwt_check: false,
        },
        TokenRule {
            pattern: Regex::new(r"\bAIza[A-Za-z0-9_-]+").unwrap(),
            kind: "google-api-key",
            trail: TrailCheck::NotGoogleKeyChar,
            min_len: 39,
            max_len: 39,
            jwt_check: false,
        },
        TokenRule {
            pattern: Regex::new(r"\bxox[abprs]-[A-Za-z0-9-]+").unwrap(),
            kind: "slack-token",
            trail: TrailCheck::None,
            min_len: 5 + 10,
            max_len: 5 + 255,
            jwt_check: false,
        },
        TokenRule {
            pattern: Regex::new(r"\b[rs]k_(?:live|test)_[A-Za-z0-9]+").unwrap(),
            kind: "stripe-key",
            trail: TrailCheck::None,
            min_len: 8 + 16,
            max_len: 8 + 255,
            jwt_check: false,
        },
        TokenRule {
            pattern: Regex::new(r"\bnpm_[A-Za-z0-9]+").unwrap(),
            kind: "npm-token",
            trail: TrailCheck::NotAsciiAlnum,
            min_len: 40,
            max_len: 40,
            jwt_check: false,
        },
        TokenRule {
            pattern: Regex::new(r"\beyJ[A-Za-z0-9_-]+\.eyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+")
                .unwrap(),
            kind: "jwt",
            trail: TrailCheck::None,
            min_len: 3 + 8 + 1 + 3 + 8 + 1 + 8,
            max_len: 3 + 2048 + 1 + 3 + 4096 + 1 + 2048,
            jwt_check: true,
        },
    ]
});

static UNPARSEABLE_USERINFO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"//[^/@\s]*@").unwrap());
static URL_BODY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"[A-Za-z][A-Za-z0-9+.-]*://[^\s"'`<>]+"#).unwrap());
static USERINFO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([A-Za-z][A-Za-z0-9+.-]*://)([^/?#@\s]+)@").unwrap());
static QUERY_PARAM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"([?&;])([A-Za-z0-9_.\[\]-]+)=([^&#;\s]+)").unwrap());
static AUTHORIZATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(Bearer|Basic|bearer|basic|BEARER|BASIC)([ \t]{1,8})([A-Za-z0-9._~+/-]+={0,3})")
        .unwrap()
});
static NAME_RAW: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?:"([A-Za-z_][A-Za-z0-9_.-]*)"|'([A-Za-z_][A-Za-z0-9_.-]*)'|([A-Za-z_][A-Za-z0-9_.-]*))[ \t]{0,4}([:=])"#,
    )
    .unwrap()
});
static QUOTED_TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#""([A-Za-z0-9+/_=-]+)"|'([A-Za-z0-9+/_=-]+)'|`([A-Za-z0-9+/_=-]+)`"#).unwrap()
});
static PLACEHOLDER_VALUE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:\*+|x{3,}|\.{3}|…|•+|<[^>]*>|\[redacted[^\]]*\])$").unwrap()
});
static SECRET_HINT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)pass|pwd|secret|token|key|credential|auth|cookie|signature").unwrap());
static KEY_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:api|access|secret|signing|encryption|master|ssh|license|account|service|client|app|auth|session|shared|storage)key")
        .unwrap()
});
static PASS_WORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"passw(?:or)?d|passphrase").unwrap());

fn is_basic_token(s: &str) -> bool {
    let body = s
        .strip_suffix("==")
        .or_else(|| s.strip_suffix('='))
        .unwrap_or(s);
    (8..=4096).contains(&body.len())
        && body
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
}

fn is_capitalized_word(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() >= 2
        && bytes[0].is_ascii_uppercase()
        && bytes[1..].iter().all(|b| b.is_ascii_lowercase())
}

fn is_member_path(s: &str) -> bool {
    let mut count = 0usize;
    for part in s.split('.') {
        count += 1;
        if count > 9 || part.is_empty() || part.len() > 64 {
            return false;
        }
        let bytes = part.as_bytes();
        if !(bytes[0].is_ascii_alphabetic() || bytes[0] == b'_' || bytes[0] == b'$') {
            return false;
        }
        if !bytes[1..]
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'$')
        {
            return false;
        }
    }
    (2..=9).contains(&count)
}

fn is_constant(s: &str) -> bool {
    let mut parts = 0usize;
    for (idx, part) in s.split('_').enumerate() {
        parts += 1;
        if part.is_empty() {
            return false;
        }
        let bytes = part.as_bytes();
        if idx == 0 && !bytes[0].is_ascii_uppercase() {
            return false;
        }
        if !bytes
            .iter()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            return false;
        }
    }
    parts >= 2
}

fn token_match_end(rule: &TokenRule, text: &str, start: usize, raw_end: usize) -> Option<usize> {
    let len = raw_end - start;
    if len < rule.min_len {
        return None;
    }
    if rule.jwt_check {
        let slice = &text[start..raw_end];
        let mut parts = slice.split('.');
        let h = parts.next()?;
        let p = parts.next()?;
        let s = parts.next()?;
        let h_body = h.len().checked_sub(3)?;
        let p_body = p.len().checked_sub(3)?;
        let s_body = s.len();
        if !(8..=2048).contains(&h_body) || !(8..=4096).contains(&p_body) || s_body < 8 {
            return None;
        }
        let clamped_s = s_body.min(2048);
        return Some(start + h.len() + 1 + p.len() + 1 + clamped_s);
    }
    let end = raw_end.min(start + rule.max_len);
    if !trail_ok(rule.trail, text, end) {
        return None;
    }
    Some(end)
}

static LITERALS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    [
        "null", "nil", "none", "true", "false", "undefined", "yes", "no", "on", "off", "string",
        "str", "number", "int", "integer", "bool", "boolean", "any", "unknown", "object",
        "optional", "required", "empty", "await", "new", "this", "self",
    ]
    .into_iter()
    .collect()
});

static DESCRIPTORS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    [
        "file", "path", "dir", "directory", "url", "uri", "endpoint", "type", "name", "id", "ids",
        "env", "var", "header", "length", "len", "count", "limit", "size", "policy", "prompt",
        "field", "format", "provider", "helper", "mode", "source", "method", "label", "hint",
        "expiry", "expires", "expiration", "ttl", "timeout", "version", "enabled", "required",
        "usage", "budget", "estimate", "index", "prefix", "suffix", "pattern", "schema", "kind",
    ]
    .into_iter()
    .collect()
});

fn trail_ok(trail: TrailCheck, text: &str, end: usize) -> bool {
    let Some(&next) = text.as_bytes().get(end) else {
        return true;
    };
    match trail {
        TrailCheck::None => true,
        TrailCheck::NotAsciiAlnum => !next.is_ascii_alphanumeric(),
        TrailCheck::NotGoogleKeyChar => {
            !(next.is_ascii_alphanumeric() || next == b'_' || next == b'-')
        }
    }
}

fn is_url_prev_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'.' | b'-')
}

fn iter_urls(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut matches = Vec::new();
    let mut pos = 0;
    while pos < text.len() {
        let Some(m) = URL_BODY.find_at(text, pos) else {
            break;
        };
        if m.start() > 0 && is_url_prev_char(bytes[m.start() - 1]) {
            pos = m.start() + 1;
            continue;
        }
        let s = m.as_str();
        let Some(sep) = s.find("://") else {
            pos = m.end();
            continue;
        };
        if sep > 32 {
            pos = m.start() + sep;
            continue;
        }
        let max_end = floor_char_boundary(text, (m.start() + sep + 3 + 4096).min(m.end()));
        matches.push((m.start(), max_end));
        pos = max_end;
    }
    matches
}

fn replace_urls(text: &str, mut f: impl FnMut(&str) -> String) -> String {
    let spans = iter_urls(text);
    if spans.is_empty() {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for (start, end) in spans {
        out.push_str(&text[cursor..start]);
        out.push_str(&f(&text[start..end]));
        cursor = end;
    }
    out.push_str(&text[cursor..]);
    out
}

fn redact_tokens(text: &str) -> String {
    let mut current = text.to_owned();
    for rule in TOKENS.iter() {
        let mut out = String::with_capacity(current.len());
        let mut cursor = 0;
        let mut search = 0;
        let mut changed = false;
        while search < current.len() {
            let Some(m) = rule.pattern.find_at(&current, search) else {
                break;
            };
            let Some(end) = token_match_end(rule, &current, m.start(), m.end()) else {
                search = m.start() + 1;
                while search < current.len() && !current.is_char_boundary(search) {
                    search += 1;
                }
                continue;
            };
            changed = true;
            out.push_str(&current[cursor..m.start()]);
            out.push_str(&placeholder(rule.kind));
            cursor = end;
            search = end;
        }
        if changed {
            out.push_str(&current[cursor..]);
            current = out;
        }
    }
    current
}

fn redact_url_parts(text: &str) -> String {
    replace_urls(text, |url| {
        let with_userinfo = if let Some(caps) = USERINFO.captures(url)
            && caps.get(1).unwrap().as_str().len() <= 35
            && caps.get(2).unwrap().as_str().len() <= 512
        {
            let full = caps.get(0).unwrap();
            let scheme = caps.get(1).unwrap().as_str();
            let userinfo = caps.get(2).unwrap().as_str();
            if userinfo.contains(MARK) {
                url.to_owned()
            } else if let Some(colon) = userinfo.find(':') {
                if colon == userinfo.len() - 1 {
                    url.to_owned()
                } else {
                    format!(
                        "{scheme}{}:{}@{}",
                        &userinfo[..colon],
                        placeholder("password"),
                        &url[full.end()..]
                    )
                }
            } else if userinfo.len() >= 20 {
                format!(
                    "{scheme}{}@{}",
                    placeholder("url-credentials"),
                    &url[full.end()..]
                )
            } else {
                url.to_owned()
            }
        } else {
            url.to_owned()
        };

        QUERY_PARAM
            .replace_all(&with_userinfo, |caps: &regex::Captures<'_>| {
                let lead = caps.get(1).unwrap().as_str();
                let name = caps.get(2).unwrap().as_str();
                let value = caps.get(3).unwrap().as_str();
                if name.len() > 64 || value.len() > 4096 {
                    return caps.get(0).unwrap().as_str().to_owned();
                }
                let lower = name.to_ascii_lowercase();
                let kind = if lower == "key" {
                    Some("api-key")
                } else if lower == "sig" {
                    Some("signature")
                } else {
                    classify(name)
                };
                match kind {
                    Some(k) if !value.starts_with(MARK) => {
                        format!("{lead}{name}={}", placeholder(k))
                    }
                    _ => caps.get(0).unwrap().as_str().to_owned(),
                }
            })
            .into_owned()
    })
}

fn is_auth_credential(scheme: &str, token: &str) -> bool {
    let body_len = token.trim_end_matches('=').len();
    if !(6..=4096).contains(&body_len) {
        return false;
    }
    if scheme.eq_ignore_ascii_case("basic") && !is_basic_token(token) {
        return false;
    }
    let has_non_alpha = token.bytes().any(|b| !b.is_ascii_alphabetic());
    let has_lower = token.bytes().any(|b| b.is_ascii_lowercase());
    let has_upper = token.bytes().any(|b| b.is_ascii_uppercase());
    has_non_alpha || (has_lower && has_upper && !is_capitalized_word(token))
}

fn redact_authorization(text: &str) -> String {
    AUTHORIZATION
        .replace_all(text, |caps: &regex::Captures<'_>| {
            let scheme = caps.get(1).unwrap().as_str();
            let space = caps.get(2).unwrap().as_str();
            let token = caps.get(3).unwrap().as_str();
            if is_auth_credential(scheme, token) {
                format!("{scheme}{space}{}", placeholder("authorization"))
            } else {
                caps.get(0).unwrap().as_str().to_owned()
            }
        })
        .into_owned()
}

struct ParsedValue<'a> {
    text: &'a str,
    start: usize,
    end: usize,
    quoted: bool,
    spaced: bool,
    call: bool,
}

fn is_name_prev(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'$')
}

fn next_name_match(text: &str, mut pos: usize) -> Option<(usize, usize, &str, u8)> {
    let bytes = text.as_bytes();
    while pos < text.len() {
        let caps = NAME_RAW.captures_at(text, pos)?;
        let full = caps.get(0).unwrap();
        let start = full.start();
        let prev_bad = (start > 0 && is_name_prev(bytes[start - 1]))
            || (start > 1 && bytes[start - 1] == b'-' && is_name_prev(bytes[start - 2]));
        if prev_bad {
            pos = start + 1;
            while pos < text.len() && !text.is_char_boundary(pos) {
                pos += 1;
            }
            continue;
        }
        let name = caps
            .get(1)
            .or_else(|| caps.get(2))
            .or_else(|| caps.get(3))
            .unwrap()
            .as_str();
        if name.len() > 64 {
            pos = full.end();
            continue;
        }
        let sep = caps.get(4).unwrap().as_str().as_bytes()[0];
        return Some((start, full.end(), name, sep));
    }
    None
}

fn is_delimiter(b: u8) -> bool {
    b.is_ascii_whitespace()
        || matches!(
            b,
            b',' | b';'
                | b'&'
                | b'"'
                | b'\''
                | b'`'
                | b'('
                | b')'
                | b'['
                | b']'
                | b'{'
                | b'}'
                | b'<'
                | b'>'
                | b'|'
        )
}

fn is_entropy_body(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'_' | b'-')
}

fn read_value<'a>(text: &'a str, position: usize, separator: u8, secret: bool) -> Option<ParsedValue<'a>> {
    let bytes = text.as_bytes();
    let next = bytes.get(position).copied();
    if next == Some(separator) || next == Some(b'>') || next == Some(b'~') {
        return None;
    }
    let from = if separator == b':' && next == Some(b'=') {
        position + 1
    } else {
        position
    };
    let mut blank = 0;
    while blank < 4 && matches!(bytes.get(from + blank), Some(b' ' | b'\t')) {
        blank += 1;
    }
    let index = from + blank;
    let spaced = separator == b':' && blank > 0;
    let quote = bytes.get(index).copied().filter(|&b| matches!(b, b'"' | b'\'' | b'`'));

    if !secret {
        if quote.is_some() {
            return None;
        }
        let mut i = index;
        let max_body = (index + 512).min(bytes.len());
        while i < max_body && is_entropy_body(bytes[i]) {
            i += 1;
        }
        let mut eq = 0;
        while eq < 2 && bytes.get(i) == Some(&b'=') {
            i += 1;
            eq += 1;
        }
        if i < bytes.len() && !is_delimiter(bytes[i]) {
            return None;
        }
        return Some(ParsedValue {
            text: &text[index..i],
            start: index,
            end: i,
            quoted: false,
            spaced,
            call: false,
        });
    }

    if let Some(q) = quote {
        let start = index + 1;
        let mut i = start;
        let mut units = 0usize;
        while i < bytes.len() && units <= 4096 {
            let b = bytes[i];
            if b == q {
                return Some(ParsedValue {
                    text: &text[start..i],
                    start,
                    end: i,
                    quoted: true,
                    spaced,
                    call: false,
                });
            }
            if b == b'\r' || b == b'\n' {
                return None;
            }
            if b == b'\\' {
                if i + 1 >= bytes.len() || matches!(bytes[i + 1], b'\r' | b'\n') {
                    return None;
                }
                i += 2;
                units += 1;
                continue;
            }
            let ch_len = text[i..].chars().next().map_or(1, char::len_utf8);
            i += ch_len;
            units += 1;
        }
        return None;
    }

    let mut i = index;
    let mut units = 0usize;
    while i < bytes.len() && units < 4096 {
        let b = bytes[i];
        if is_delimiter(b) {
            break;
        }
        let ch_len = text[i..].chars().next().map_or(1, char::len_utf8);
        i += ch_len;
        units += 1;
    }
    let call = bytes.get(i) == Some(&b'(');
    Some(ParsedValue {
        text: &text[index..i],
        start: index,
        end: i,
        quoted: false,
        spaced,
        call,
    })
}

fn redact_assignments(text: &str) -> String {
    let mut out = String::new();
    let mut cursor = 0;
    let mut search = 0;
    while let Some((_, match_end, name, sep)) = next_name_match(text, search) {
        search = match_end;
        let kind = classify(name);
        let Some(value) = read_value(text, match_end, sep, kind.is_some()) else {
            continue;
        };
        if value.text.is_empty() || value.text.starts_with(MARK) {
            continue;
        }
        if kind.is_some() {
            search = value.end;
        }
        let redacted = match kind {
            Some(k) => plausible(&value).then_some(k),
            None => high_entropy(value.text).then_some("secret"),
        };
        let Some(kind_name) = redacted else {
            continue;
        };
        out.push_str(&text[cursor..value.start]);
        out.push_str(&placeholder(kind_name));
        cursor = value.end;
        search = value.end;
    }
    if cursor == 0 {
        return text.to_owned();
    }
    out.push_str(&text[cursor..]);
    out
}

fn redact_quoted(text: &str) -> String {
    QUOTED_TOKEN
        .replace_all(text, |caps: &regex::Captures<'_>| {
            let full = caps.get(0).unwrap().as_str();
            let quote = &full[..1];
            let token = caps
                .get(1)
                .or_else(|| caps.get(2))
                .or_else(|| caps.get(3))
                .unwrap()
                .as_str();
            if high_entropy(token) {
                format!("{quote}{}{quote}", placeholder("secret"))
            } else {
                full.to_owned()
            }
        })
        .into_owned()
}

fn split_camel_and_words(name: &str) -> Vec<String> {
    let bytes = name.as_bytes();
    let mut separated = String::with_capacity(name.len() + 8);
    for (i, ch) in name.char_indices() {
        if i > 0
            && ch.is_ascii_uppercase()
            && (bytes[i - 1].is_ascii_lowercase() || bytes[i - 1].is_ascii_digit())
        {
            separated.push('_');
        }
        separated.push(ch.to_ascii_lowercase());
    }
    separated
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

fn classify(name: &str) -> Option<&'static str> {
    if !SECRET_HINT.is_match(name) {
        return None;
    }
    let words = split_camel_and_words(name);
    let last = words.last()?.as_str();
    if DESCRIPTORS.contains(last) {
        return None;
    }
    if words
        .iter()
        .any(|w| PASS_WORD.is_match(w) || w == "pass" || w == "pwd")
    {
        return Some("password");
    }
    let joined = words.concat();
    if joined.contains("privatekey") {
        return Some("private-key");
    }
    if words.iter().any(|w| w.ends_with("token")) {
        return Some("token");
    }
    if words.iter().any(|w| w.contains("secret")) {
        return Some("secret");
    }
    if KEY_NAME.is_match(&joined) {
        return Some("api-key");
    }
    if words.iter().any(|w| w.starts_with("credential")) {
        return Some("credential");
    }
    if last == "auth" || last == "authorization" {
        return Some("authorization");
    }
    if last == "cookie" {
        return Some("cookie");
    }
    if last == "signature" {
        return Some("signature");
    }
    None
}

fn plausible(value: &ParsedValue<'_>) -> bool {
    let text = value.text;
    if text.is_empty() || PLACEHOLDER_VALUE.is_match(text) {
        return false;
    }
    if value.quoted {
        let starts_template = text.starts_with('$')
            || text.starts_with("{{")
            || text.starts_with('<')
            || text.starts_with('%');
        return !starts_template && !text.contains("${");
    }
    let first = text.as_bytes()[0];
    if value.call
        || matches!(
            first,
            b'$' | b'%' | b'{' | b'[' | b'(' | b'<' | b'*' | b'&' | b'@'
        )
        || LITERALS.contains(text.to_ascii_lowercase().as_str())
    {
        return false;
    }
    if is_member_path(text)
        || is_constant(text)
        || ((1..=5).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit()))
    {
        return false;
    }
    !value.spaced || (text.len() >= 6 && text.bytes().any(|b| !b.is_ascii_alphabetic()))
}

fn high_entropy(text: &str) -> bool {
    let len = text.len();
    if !(32..=512).contains(&len) {
        return false;
    }
    if !text
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'_' | b'=' | b'-'))
    {
        return false;
    }
    if text.starts_with("sha1-")
        || text.starts_with("sha256-")
        || text.starts_with("sha384-")
        || text.starts_with("sha512-")
    {
        return false;
    }
    if text.contains('/') && !text.contains('+') && !text.contains('=') {
        return false;
    }
    let mut has_lower = false;
    let mut has_upper = false;
    let mut digits = 0usize;
    let mut changes = 0usize;
    let mut prev_class: Option<u8> = None;
    for b in text.bytes() {
        let class = if b.is_ascii_lowercase() {
            has_lower = true;
            0
        } else if b.is_ascii_uppercase() {
            has_upper = true;
            1
        } else if b.is_ascii_digit() {
            digits += 1;
            2
        } else {
            3
        };
        if let Some(prev) = prev_class
            && prev != class
        {
            changes += 1;
        }
        prev_class = Some(class);
    }
    if !has_lower || !has_upper || digits < 2 {
        return false;
    }
    (changes as f64 / len as f64) >= 0.3
}

fn redact_private_keys(text: &str) -> String {
    let blocks = private_key_blocks(text);
    if blocks.is_empty() {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for (start, end) in blocks {
        out.push_str(&text[cursor..start]);
        out.push_str(&placeholder("private-key"));
        cursor = end;
    }
    out.push_str(&text[cursor..]);
    out
}

fn private_key_blocks(text: &str) -> Vec<(usize, usize)> {
    let mut blocks = Vec::new();
    let mut end: Option<usize> = Some(0);
    let mut search = text.find(PEM_BEGIN);
    while let Some(s) = search {
        let label_start = s + PEM_BEGIN.len();
        let label_limit = floor_char_boundary(text, (label_start + 96).min(text.len()));
        let label_end = text[label_start..label_limit].find("-----");
        let Some(le) = label_end else {
            search = text[label_start..].find(PEM_BEGIN).map(|i| label_start + i);
            continue;
        };
        let body = label_start + le + 5;
        if !text[s..body].contains("PRIVATE KEY") {
            search = text[label_start..].find(PEM_BEGIN).map(|i| label_start + i);
            continue;
        }
        if let Some(e) = end
            && e < body
        {
            end = text[body..].find(PEM_END).map(|i| body + i);
        }
        let stop = match end {
            Some(e) if e - body <= PEM_MAX => close_of(text, e),
            _ => unterminated(text, body),
        };
        blocks.push((s, stop));
        search = text[stop..].find(PEM_BEGIN).map(|i| stop + i);
    }
    blocks
}

fn close_of(text: &str, end: usize) -> usize {
    let start = end + PEM_END.len();
    let limit = floor_char_boundary(text, (start + 96).min(text.len()));
    match text[start..limit].find("-----") {
        Some(close) => start + close + 5,
        None => start,
    }
}

fn unterminated(text: &str, body: usize) -> usize {
    let bytes = text.as_bytes();
    let mut i = body;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=' | b'\n') {
            i += 1;
        } else if (b == b'\r' && bytes.get(i + 1) == Some(&b'\n'))
            || (b == b'\\' && bytes.get(i + 1) == Some(&b'n'))
        {
            i += 2;
        } else {
            break;
        }
    }
    i
}

fn floor_char_boundary(text: &str, mut idx: usize) -> usize {
    if idx >= text.len() {
        return text.len();
    }
    while idx > 0 && !text.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn split(text: &str) -> Vec<&str> {
    let mut chunks = Vec::new();
    let mut start = 0;
    while text.len() - start > CHUNK {
        let end = boundary(text, start + CHUNK);
        chunks.push(&text[start..end]);
        start = end;
    }
    chunks.push(&text[start..]);
    chunks
}

fn boundary(text: &str, limit: usize) -> usize {
    let limit = floor_char_boundary(text, limit);
    let win_start = floor_char_boundary(text, limit.saturating_sub(SPLIT_WINDOW));
    let window = &text[win_start..limit];
    if let Some(line) = window.rfind('\n') {
        return win_start + line + 1;
    }
    let space = window.rfind(' ');
    let tab = window.rfind('\t');
    match (space, tab) {
        (Some(a), Some(b)) => win_start + a.max(b) + 1,
        (Some(a), None) => win_start + a + 1,
        (None, Some(b)) => win_start + b + 1,
        (None, None) => limit,
    }
}

fn deep(value: &Value, depth: usize) -> Value {
    match value {
        Value::String(s) => Value::String(redact(s)),
        Value::Array(arr) if depth <= 32 => {
            Value::Array(arr.iter().map(|item| deep(item, depth + 1)).collect())
        }
        Value::Object(map) if depth <= 32 => {
            let mut out = Map::with_capacity(map.len());
            for (key, item) in map {
                let next = match item {
                    Value::String(s) => Value::String(redact_field(key, s)),
                    other => deep(other, depth + 1),
                };
                out.insert(key.clone(), next);
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

fn redact_field(key: &str, text: &str) -> String {
    if let Some(kind) = classify(key) {
        let pv = ParsedValue {
            text,
            start: 0,
            end: text.len(),
            quoted: true,
            spaced: false,
            call: false,
        };
        if plausible(&pv) {
            return placeholder(kind);
        }
    }
    redact(text)
}

fn make_finding(start: usize, value: &str, kind: &str, confidence: Confidence) -> Finding {
    Finding {
        start,
        end: start + value.len(),
        kind: kind.to_owned(),
        value: value.to_owned(),
        confidence,
    }
}

fn overlaps(taken: &[Finding], start: usize, end: usize) -> bool {
    let idx = taken.partition_point(|item| item.end <= start);
    idx < taken.len() && taken[idx].start < end
}

fn merge(mut taken: Vec<Finding>, found: Vec<Finding>) -> Vec<Finding> {
    if found.is_empty() {
        return taken;
    }
    taken.extend(found);
    taken.sort_by_key(|item| item.start);
    taken
}

fn find_tokens(rule: &TokenRule, chunk: &str, offset: usize, taken: &[Finding]) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos < chunk.len() {
        let Some(m) = rule.pattern.find_at(chunk, pos) else {
            break;
        };
        let Some(end) = token_match_end(rule, chunk, m.start(), m.end()) else {
            pos = m.start() + 1;
            while pos < chunk.len() && !chunk.is_char_boundary(pos) {
                pos += 1;
            }
            continue;
        };
        let item = make_finding(
            offset + m.start(),
            &chunk[m.start()..end],
            rule.kind,
            Confidence::High,
        );
        if !overlaps(taken, item.start, item.end) {
            out.push(item);
        }
        pos = end;
    }
    out
}

fn find_urls(chunk: &str, offset: usize, taken: &[Finding]) -> Vec<Finding> {
    let mut out = Vec::new();
    for (u_start, u_end) in iter_urls(chunk) {
        let url = &chunk[u_start..u_end];
        let at = offset + u_start;
        if let Some(caps) = USERINFO.captures(url)
            && caps.get(1).unwrap().as_str().len() <= 35
            && caps.get(2).unwrap().as_str().len() <= 512
        {
            let scheme = caps.get(1).unwrap().as_str();
            let userinfo = caps.get(2).unwrap().as_str();
            if let Some(colon) = userinfo.find(':') {
                if colon < userinfo.len() - 1 {
                    let item = make_finding(
                        at + scheme.len() + colon + 1,
                        &userinfo[colon + 1..],
                        "password",
                        Confidence::High,
                    );
                    if !overlaps(taken, item.start, item.end) {
                        out.push(item);
                    }
                }
            } else if userinfo.len() >= 20 {
                let item = make_finding(
                    at + scheme.len(),
                    userinfo,
                    "url-credentials",
                    Confidence::High,
                );
                if !overlaps(taken, item.start, item.end) {
                    out.push(item);
                }
            }
        }
        for caps in QUERY_PARAM.captures_iter(url) {
            let full = caps.get(0).unwrap();
            let lead = caps.get(1).unwrap().as_str();
            let name = caps.get(2).unwrap().as_str();
            let value = caps.get(3).unwrap().as_str();
            if name.len() > 64 || value.len() > 4096 {
                continue;
            }
            let lower = name.to_ascii_lowercase();
            let kind = if lower == "key" {
                Some("api-key")
            } else if lower == "sig" {
                Some("signature")
            } else {
                classify(name)
            };
            let Some(k) = kind else {
                continue;
            };
            if value.starts_with(MARK) {
                continue;
            }
            let start = at + full.start() + lead.len() + name.len() + 1;
            let item = make_finding(start, value, k, Confidence::High);
            if !overlaps(taken, item.start, item.end) {
                out.push(item);
            }
        }
    }
    out
}

fn find_authorizations(chunk: &str, offset: usize, taken: &[Finding]) -> Vec<Finding> {
    let mut out = Vec::new();
    for caps in AUTHORIZATION.captures_iter(chunk) {
        let full = caps.get(0).unwrap();
        let scheme = caps.get(1).unwrap().as_str();
        let space = caps.get(2).unwrap().as_str();
        let token = caps.get(3).unwrap().as_str();
        if !is_auth_credential(scheme, token) {
            continue;
        }
        let item = make_finding(
            offset + full.start() + scheme.len() + space.len(),
            token,
            "authorization",
            Confidence::Low,
        );
        if !overlaps(taken, item.start, item.end) {
            out.push(item);
        }
    }
    out
}

fn find_assignments(chunk: &str, offset: usize, taken: &[Finding]) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut search = 0;
    while let Some((_, match_end, name, sep)) = next_name_match(chunk, search) {
        search = match_end;
        let kind = classify(name);
        let Some(value) = read_value(chunk, match_end, sep, kind.is_some()) else {
            continue;
        };
        if value.text.is_empty() || value.text.starts_with(MARK) {
            continue;
        }
        if kind.is_some() {
            search = value.end;
        }
        let found = match kind {
            Some(k) => plausible(&value).then_some((k, Confidence::High)),
            None => high_entropy(value.text).then_some(("secret", Confidence::Low)),
        };
        let Some((k, conf)) = found else {
            continue;
        };
        search = value.end;
        let item = make_finding(offset + value.start, value.text, k, conf);
        if !overlaps(taken, item.start, item.end) {
            out.push(item);
        }
    }
    out
}

fn find_quoted(chunk: &str, offset: usize, taken: &[Finding]) -> Vec<Finding> {
    let mut out = Vec::new();
    for caps in QUOTED_TOKEN.captures_iter(chunk) {
        let full = caps.get(0).unwrap();
        let token = caps
            .get(1)
            .or_else(|| caps.get(2))
            .or_else(|| caps.get(3))
            .unwrap()
            .as_str();
        if !high_entropy(token) {
            continue;
        }
        let item = make_finding(offset + full.start() + 1, token, "secret", Confidence::Low);
        if !overlaps(taken, item.start, item.end) {
            out.push(item);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::Instant;

    fn repeat(unit: &str, length: usize) -> String {
        let times = length.div_ceil(unit.len());
        unit.repeat(times)[..length].to_owned()
    }

    fn pem_header(edge: &str) -> String {
        format!("-----{edge} RSA PRIVATE KEY-----")
    }

    fn github_token() -> String {
        format!("ghp_{}", repeat("A1b", 36))
    }

    #[test]
    fn replaces_every_secret_family_with_its_kind_and_is_idempotent() {
        let cases: Vec<(&str, String, String)> = vec![
            (
                "OpenAI key",
                format!("key sk-proj-{}", repeat("Ab3", 45)),
                "key [redacted:openai-key]".into(),
            ),
            (
                "Anthropic key",
                format!("sk-ant-api03-{}", repeat("Xy9_", 60)),
                "[redacted:anthropic-key]".into(),
            ),
            (
                "OpenRouter key",
                format!("sk-or-v1-{}", repeat("0f", 64)),
                "[redacted:openrouter-key]".into(),
            ),
            (
                "GitHub classic token",
                format!("ghp_{}", repeat("A1b", 36)),
                "[redacted:github-token]".into(),
            ),
            (
                "GitHub OAuth token",
                format!("gho_{}", repeat("Q7z", 36)),
                "[redacted:github-token]".into(),
            ),
            (
                "GitHub server token",
                format!("ghs_{}", repeat("m4K", 36)),
                "[redacted:github-token]".into(),
            ),
            (
                "GitHub fine-grained token",
                format!("github_pat_{}", repeat("11ABC", 82)),
                "[redacted:github-token]".into(),
            ),
            (
                "GitLab token",
                format!("glpat-{}", repeat("Zx8", 20)),
                "[redacted:gitlab-token]".into(),
            ),
            (
                "AWS access key id",
                format!("{}ABCDEFGH23456789", "AKIA"),
                "[redacted:aws-access-key]".into(),
            ),
            (
                "AWS session key id",
                format!("{}ZYXWVUTS98765432", "ASIA"),
                "[redacted:aws-access-key]".into(),
            ),
            (
                "AWS secret key",
                format!(
                    "aws_secret_access_key = {}",
                    repeat("wJalrXUtnFEMI/K7MDENG+bPxRfiCY", 40)
                ),
                "aws_secret_access_key = [redacted:secret]".into(),
            ),
            (
                "Google API key",
                format!("{}Sy{}", "AIza", repeat("B1c", 33)),
                "[redacted:google-api-key]".into(),
            ),
            (
                "Slack token",
                format!("{}-1234-5678-{}", "xoxb", repeat("abcDEF", 18)),
                "[redacted:slack-token]".into(),
            ),
            (
                "Stripe secret key",
                format!("{}_live_{}", "sk", repeat("4eC39Hq", 28)),
                "[redacted:stripe-key]".into(),
            ),
            (
                "Stripe restricted key",
                format!("{}_live_{}", "rk", repeat("9Tb2mXw", 28)),
                "[redacted:stripe-key]".into(),
            ),
            (
                "npm token",
                format!("{}_{}", "npm", repeat("aB3", 36)),
                "[redacted:npm-token]".into(),
            ),
            (
                "JWT",
                format!(
                    "session {}.eyJzdWIiOiIxMjM0In0.{}",
                    "eyJhbGciOiJIUzI1NiJ9",
                    repeat("Sf1Kx_wR-J", 43)
                ),
                "session [redacted:jwt]".into(),
            ),
            (
                "PEM private key",
                format!(
                    "{}\n{}\n{}\n{}\nafter",
                    pem_header("BEGIN"),
                    repeat("MIIEow", 64),
                    repeat("z9+/", 64),
                    pem_header("END")
                ),
                "[redacted:private-key]\nafter".into(),
            ),
            (
                "Bearer header",
                format!("curl -H 'Authorization: Bearer {}def-ghi123'", "abc."),
                "curl -H 'Authorization: Bearer [redacted:authorization]'".into(),
            ),
            (
                "Basic header",
                format!("Authorization: Basic {}d29yZA==", "dXNlcjpwYXNz"),
                "Authorization: Basic [redacted:authorization]".into(),
            ),
            (
                "URL userinfo and credential query parameters",
                format!(
                    "https://admin:{}2@db.internal:5432/app?token={}123&page=2&sig={}z",
                    "hunter", "abc", "zz"
                ),
                "https://admin:[redacted:password]@db.internal:5432/app?token=[redacted:token]&page=2&sig=[redacted:signature]".into(),
            ),
            (
                "URL api key parameter",
                format!("https://maps.example.com/api?key={}b2c3&q=x", "k1"),
                "https://maps.example.com/api?key=[redacted:api-key]&q=x".into(),
            ),
            (
                "env assignment",
                format!("export OPENAI_API_KEY={}xyz", "abc123"),
                "export OPENAI_API_KEY=[redacted:api-key]".into(),
            ),
            (
                "JSON assignment",
                format!(
                    r#"{{"password": "{}2", "api_key":"{}1234", "max_tokens": 4096}}"#,
                    "hunter", "k-"
                ),
                r#"{"password": "[redacted:password]", "api_key":"[redacted:api-key]", "max_tokens": 4096}"#.into(),
            ),
            (
                "YAML assignment",
                format!("db_password: {}!", "s3cr3t"),
                "db_password: [redacted:password]".into(),
            ),
            (
                "command-line flag",
                format!("--password={}2 --user bob", "hunter"),
                "--password=[redacted:password] --user bob".into(),
            ),
            (
                "client secret",
                format!("clientSecret: '{}Q-p'", "x7"),
                "clientSecret: '[redacted:secret]'".into(),
            ),
            (
                "quoted high-entropy value",
                format!(
                    r#"const x = "{}{}""#,
                    "aB3dE5fG7hJ9kL1m", "N3pQ5rS7tU9vW1xY"
                ),
                r#"const x = "[redacted:secret]""#.into(),
            ),
            (
                "Azure connection string",
                format!(
                    "AccountKey={}==;EndpointSuffix=core.windows.net",
                    repeat("abcDEF123+/", 44)
                ),
                "AccountKey=[redacted:api-key];EndpointSuffix=core.windows.net".into(),
            ),
            (
                "Cloudflare token",
                format!("CLOUDFLARE_API_TOKEN={}", repeat("0a1b2c", 40)),
                "CLOUDFLARE_API_TOKEN=[redacted:token]".into(),
            ),
        ];

        for (family, text, expected) in cases {
            assert_eq!(redact(&text), expected, "family: {family}");
            assert!(contains_secret(&text), "containsSecret: {family}");
            assert_eq!(redact(&expected), expected, "idempotent: {family}");
        }
    }

    #[test]
    fn leaves_paths_hashes_ids_code_data_urls_and_prose_unchanged() {
        let kept = [
            "Edit packages/core/src/session/compaction.ts:234 and ./src/main.ts, then run `bun test`.".to_owned(),
            "Reverted 3f9a0c1d2e4b5a6978c0d1e2f3a4b5c6d7e8f901 on main.".to_owned(),
            "Session 550e8400-e29b-41d4-a716-446655440000 failed.".to_owned(),
            "Unexpected token: } in JSON".to_owned(),
            "O usuário pediu para corrigir o erro de autenticação antes do deploy.".to_owned(),
            "認証トークンの期限が切れています。再ログインしてください。".to_owned(),
            "Пароль не нужен, используйте ключ из настроек.".to_owned(),
            "请把密钥轮换一下，然后重新部署。".to_owned(),
            "const token = process.env.GITHUB_TOKEN; const apiKey = getKey(); password: string".to_owned(),
            "function handleUserAuthenticationCallbackResponse2() {}".to_owned(),
            format!(
                r#"<img src="data:image/png;base64,{}">"#,
                repeat("iVBORw0KGgoAAAANSUhEUgAAAAEAAAAB", 2_000)
            ),
            format!(
                r#"<img src="data:image/png;base64,{}==>"#,
                repeat("iVBORw0KGgoAAAANSUhEUgAAAAEAAAAB", 96)
            ),
            "Bearer tokens and Basic set-up are fine. Token: expired".to_owned(),
            format!(
                "integrity: sha512-{}== ",
                repeat("AbC1dEf2GhI3jKl4MnO5pQr6StU7vWx8YzA9", 86)
            )
            .trim_end()
            .to_owned(),
            "key: menu.title".to_owned(),
            "max_tokens=4096 token_count: 12 password_min_length: 8".to_owned(),
            "ssh://git@github.com/owner/repo.git".to_owned(),
        ];

        for text in &kept {
            assert_eq!(redact(text), *text);
            assert!(!contains_secret(text));
        }
    }

    #[test]
    fn redacts_a_secret_beyond_the_first_chunk_of_a_long_text() {
        let key = github_token();
        let text = format!(
            "{}{key} {}",
            "lorem ipsum ".repeat(5_000),
            "dolor sit ".repeat(5_000)
        );
        let redacted = redact(&text);
        assert!(!redacted.contains(&key));
        assert!(redacted.contains("[redacted:github-token]"));
        assert_eq!(
            redacted.len(),
            text.len() - key.len() + "[redacted:github-token]".len()
        );
    }

    #[test]
    fn stays_linear_on_adversarial_inputs() {
        let pem = pem_header("BEGIN");
        let long_quoted = format!("'{}", repeat("A1b", 600));
        let units = [
            "a-",
            "a:",
            "x=",
            "?a=",
            "a.",
            "\"",
            "\"a\":",
            "token=$",
            "sk-",
            "eyJa.",
            "Bearer ",
            "https://",
            "-----BEGIN ",
            pem.as_str(),
            "password=",
            long_quoted.as_str(),
        ];
        // Scale 100k chars in debug mode (still tests linear complexity cleanly across all 16 shapes).
        for unit in units {
            let text = unit.repeat(100_000usize.div_ceil(unit.len()));
            let started = Instant::now();
            let _ = redact(&text);
            assert!(
                started.elapsed().as_millis() < 3_000,
                "slow on unit {unit:?}"
            );
        }
    }

    #[test]
    fn redact_deep_withholds_secret_named_keys_and_redacts_every_other_string() {
        let input = json!({
            "password": format!("{}2", "hunter"),
            "nested": [{ "command": format!("export TOKEN={}123", "abc") }],
            "filePath": "/project/src/main.ts",
            "count": 3,
        });
        assert_eq!(
            redact_deep(&input),
            json!({
                "password": "[redacted:password]",
                "nested": [{ "command": "export TOKEN=[redacted:token]" }],
                "filePath": "/project/src/main.ts",
                "count": 3,
            })
        );
    }

    #[test]
    fn redact_url_helpers_keep_scheme_host_port_path_and_drop_userinfo_query_fragment() {
        assert_eq!(
            redact_url(&format!(
                "https://admin:{}2@db.example.com:8443/a/b?token=x#frag",
                "hunter"
            )),
            "https://db.example.com:8443/a/b"
        );
        assert_eq!(redact_url("not a url?secret=1"), "not a url");
        assert_eq!(
            redact_url(&format!("//admin:{}2@db.example.com/path?x=1", "hunter")),
            "//db.example.com/path"
        );
        assert_eq!(redact_url("?token=abc"), "__REDACTED__");
        assert_eq!(redact_url("#frag"), "__REDACTED__");
        assert_eq!(
            redact_urls("see https://a:b@x.example/p?q=1 and http://y.example/#h"),
            "see https://x.example/p and http://y.example/"
        );
        assert_eq!(placeholder("jwt"), "[redacted:jwt]");
    }

    #[test]
    fn redact_decisions_userinfo_operators_kinds_placeholders_entropy_and_auth() {
        let credentials = format!("{}0123456789abcdefXYZ", "deploy");
        assert_eq!(
            redact(&format!("https://{credentials}@api.example.com/x")),
            "https://[redacted:url-credentials]@api.example.com/x"
        );
        assert_eq!(
            redact("https://git@github.com/o/r"),
            "https://git@github.com/o/r"
        );
        assert_eq!(
            redact("https://user:@host.example/"),
            "https://user:@host.example/"
        );

        for text in [
            r#"if token == "abcdef12345""#,
            "tokens.map(token => tokenize(token))",
            "password =~ /^x/",
            "token::value",
        ] {
            assert_eq!(redact(text), text);
        }
        assert_eq!(
            redact(&format!(r#"password := "{}{}""#, "hunter2", "hunter2")),
            r#"password := "[redacted:password]""#
        );

        let secret = format!("{}Value9", "s3cr3t");
        let names = [
            ("DB_PASS", "password"),
            ("MYSQL_PWD", "password"),
            ("GPG_PASSPHRASE", "password"),
            ("SSH_PRIVATE_KEY", "private-key"),
            ("REFRESH_TOKEN", "token"),
            ("CLIENT_SECRET", "secret"),
            ("ACCESS_KEY", "api-key"),
            ("DB_CREDENTIALS", "credential"),
            ("PROXY_AUTH", "authorization"),
            ("SESSION_COOKIE", "cookie"),
            ("WEBHOOK_SIGNATURE", "signature"),
        ];
        for (name, kind) in names {
            let line = format!("{name}={secret}");
            assert_eq!(redact(&line), format!("{name}=[redacted:{kind}]"));
            assert_eq!(
                find_secrets(&line),
                vec![Finding {
                    start: name.len() + 1,
                    end: name.len() + 1 + secret.len(),
                    kind: kind.into(),
                    value: secret.clone(),
                    confidence: Confidence::High,
                }]
            );
        }

        let kept_under_secret = [
            "password=***",
            r#"api_key: "<your-key>""#,
            r#"token: "xxxx""#,
            r#"password: "...""#,
            r#"password: "•••""#,
            r#"password: "[redacted]""#,
            r#"secret="${SECRET_VALUE}""#,
            r#"token="{{ .Values.token }}""#,
            r#"password="%DB_PASS%""#,
            "api_key=getKey()",
            "token=$TOKEN",
            "password=null",
            "token=true",
            "api_key=config.apiKey",
            "token=GITHUB_TOKEN",
            "password=1234",
            "password: hunter",
            "token_file=/etc/tok",
            "author=jane",
            "keyboard=dvorak1",
        ];
        for text in kept_under_secret {
            assert_eq!(redact(text), text, "should keep: {text}");
            assert_eq!(find_secrets(text), vec![], "should find nothing: {text}");
        }
        assert_eq!(
            redact(&format!("password: {}22", "hunter")),
            "password: [redacted:password]"
        );

        let random = ["Ab1Cd2", "Ef3Gh4", "Ij5Kl6", "Mn7Op8", "Qr9St0", "Uv"];
        assert_eq!(
            redact(&format!(r#"const p = "{}""#, random.join("+"))),
            r#"const p = "[redacted:secret]""#
        );
        let slash = format!(r#"const p = "{}""#, random.join("/"));
        assert_eq!(redact(&slash), slash);
        let sri = format!(r#"const p = "sha256-{}""#, random.join("+"));
        assert_eq!(redact(&sri), sri);
        let lower = format!(r#"const p = "{}""#, random.join("+").to_ascii_lowercase());
        assert_eq!(redact(&lower), lower);

        assert_eq!(
            redact("Send the Bearer Tokens later"),
            "Send the Bearer Tokens later"
        );
        assert_eq!(
            redact(&format!("x BEARER {}GHIJ", "abcdef")),
            "x BEARER [redacted:authorization]"
        );
        assert_eq!(
            redact("Authorization: Basic not-base64!"),
            "Authorization: Basic not-base64!"
        );
    }

    #[test]
    fn private_keys_multi_unterminated_oversized_and_certificates() {
        let begin = pem_header("BEGIN");
        let end = pem_header("END");
        let body = format!("{}\n{}", repeat("MIIEow", 128), repeat("z9+/", 64));
        let pem = format!("{begin}\n{body}\n{end}");
        let double = format!("{pem}\nmiddle\n{pem}");
        assert_eq!(
            redact(&double),
            "[redacted:private-key]\nmiddle\n[redacted:private-key]"
        );
        let kinds: Vec<String> = find_secrets(&double).into_iter().map(|f| f.kind).collect();
        assert_eq!(kinds, vec!["private-key", "private-key"]);

        assert_eq!(
            redact(&format!("key: {begin}\n{body} and more")),
            "key: [redacted:private-key] and more"
        );
        let escaped = format!(r#"{{"k":"{begin}\n{}"}}"#, body.replace('\n', r"\n"));
        assert_eq!(redact(&escaped), r#"{"k":"[redacted:private-key]"}"#);
        assert_eq!(
            find_secrets(&escaped),
            vec![Finding {
                start: 6,
                end: escaped.len() - 2,
                kind: "private-key".into(),
                value: escaped[6..escaped.len() - 2].to_owned(),
                confidence: Confidence::High,
            }]
        );

        assert_eq!(
            redact(&format!("{begin}\n{}\n{end}", repeat("MIIEow", 17_000))),
            format!("[redacted:private-key]{end}")
        );
        let truncated = format!("{begin}\nMIIB{}\n-----END RSA PRIVATE KEY", repeat("q", 64));
        assert_eq!(redact(&truncated), "[redacted:private-key]RSA PRIVATE KEY");

        let cert = "-----BEGIN CERTIFICATE-----\nMIIBszCCAVmgAwIBAgIU\n-----END CERTIFICATE-----";
        assert_eq!(redact(cert), cert);
        assert_eq!(redact("-----BEGIN nothing here"), "-----BEGIN nothing here");
        assert_eq!(
            redact(&format!("{cert}\n{begin}\n{body}\n{end}")),
            format!("{cert}\n[redacted:private-key]")
        );
    }

    #[test]
    fn scanning_chunk_boundaries_without_whitespace_and_with_tabs() {
        let key = github_token();
        let text = format!("{}{key}{}", ",".repeat(20_000), ",".repeat(20_000));
        assert_eq!(
            redact(&text),
            format!("{}[redacted:github-token]{}", ",".repeat(20_000), ",".repeat(20_000))
        );
        let spans: Vec<(usize, usize)> = find_secrets(&text)
            .into_iter()
            .map(|f| (f.start, f.end))
            .collect();
        assert_eq!(spans, vec![(20_000, 20_000 + key.len())]);

        let tabbed = format!("{}{key}", "a\t".repeat(10_000));
        assert_eq!(
            redact(&tabbed),
            format!("{}[redacted:github-token]", "a\t".repeat(10_000))
        );
        assert_eq!(find_secrets(&tabbed)[0].start, 20_000);
    }

    #[test]
    fn redact_deep_arrays_primitives_plausible_fields_and_depth_limit() {
        let key = github_token();
        assert_eq!(
            redact_deep(&json!(["plain", key, [key]])),
            json!(["plain", "[redacted:github-token]", ["[redacted:github-token]"]])
        );
        assert_eq!(redact_deep(&json!(key)), json!("[redacted:github-token]"));
        assert_eq!(redact_deep(&Value::Null), Value::Null);
        assert_eq!(redact_deep(&json!(42)), json!(42));

        assert_eq!(
            redact_deep(&json!({
                "password": "${DB_PASSWORD}",
                "token": 12_345,
                "tokenFile": "/run/secrets/token",
                "apiKeys": [format!("x {key}")],
            })),
            json!({
                "password": "${DB_PASSWORD}",
                "token": 12_345,
                "tokenFile": "/run/secrets/token",
                "apiKeys": ["x [redacted:github-token]"],
            })
        );

        fn nest(depth: usize, leaf: Value) -> Value {
            if depth == 0 {
                leaf
            } else {
                json!({ "next": nest(depth - 1, leaf) })
            }
        }
        assert_eq!(
            redact_deep(&nest(10, json!({ "note": format!("export TOKEN={}123", "abc") }))),
            nest(10, json!({ "note": "export TOKEN=[redacted:token]" }))
        );
        let deep_val = nest(40, json!({ "note": "benign" }));
        assert_eq!(redact_deep(&deep_val), deep_val);
    }

    #[test]
    fn properties_over_every_token_family_and_context() {
        let families = [
            ("openai-key", format!("sk-proj-{}", repeat("Ab3", 45))),
            ("anthropic-key", format!("sk-ant-api03-{}", repeat("Xy9_", 60))),
            ("openrouter-key", format!("sk-or-v1-{}", repeat("0f", 64))),
            ("github-token", format!("ghp_{}", repeat("A1b", 36))),
            ("github-token", format!("github_pat_{}", repeat("11ABC", 82))),
            ("gitlab-token", format!("glpat-{}", repeat("Zx8", 20))),
            ("aws-access-key", format!("{}ABCDEFGH23456789", "AKIA")),
            ("google-api-key", format!("{}Sy{}", "AIza", repeat("B1c", 33))),
            ("slack-token", format!("{}-1234-5678-{}", "xoxb", repeat("abcDEF", 18))),
            ("stripe-key", format!("{}_live_{}", "sk", repeat("4eC39Hq", 28))),
            ("npm-token", format!("{}_{}", "npm", repeat("aB3", 36))),
            (
                "jwt",
                format!(
                    "{}.eyJzdWIiOiIxMjM0In0.{}",
                    "eyJhbGciOiJIUzI1NiJ9",
                    repeat("Sf1Kx_wR-J", 43)
                ),
            ),
        ];

        for (kind, value) in families {
            let contexts = [
                value.clone(),
                format!("export X_TOKEN={value}"),
                format!(r#"{{"token": "{value}"}}"#),
                format!("curl -H 'Authorization: Bearer {value}'"),
                format!("https://api.example.com/?token={value}"),
                format!("{value} and again {value}"),
            ];
            for text in contexts {
                let redacted = redact(&text);
                assert!(!redacted.contains(&value));
                assert!(redacted.contains(&format!("[redacted:{kind}]")));
                assert_eq!(redact(&redacted), redacted);
                assert!(contains_secret(&text));
                let found = find_secrets(&text);
                assert!(found.iter().any(|f| f.value == value && f.kind == kind));
                assert!(
                    found
                        .iter()
                        .filter(|f| f.value == value)
                        .all(|f| f.confidence == Confidence::High)
                );
                assert!(found.iter().all(|f| text[f.start..f.end] == f.value));
                assert!(found.windows(2).all(|w| w[0].end <= w[1].start));
            }
        }
    }

    #[test]
    fn find_secrets_suite_matches_redact_find_test_ts() {
        let gh = github_token();
        let text = format!("push with {gh} now");
        let found = find_secrets(&text);
        assert_eq!(
            found,
            vec![Finding {
                start: 10,
                end: 10 + gh.len(),
                kind: "github-token".into(),
                value: gh.clone(),
                confidence: Confidence::High,
            }]
        );
        assert_eq!(&text[found[0].start..found[0].end], found[0].value);

        let pem = format!(
            "{}\nMIIB{}\n{}",
            pem_header("BEGIN"),
            repeat("q", 64),
            pem_header("END")
        );
        let password = format!("{}2hunter2", "hunter");
        let jwt = format!(
            "eyJ{}.eyJ{}.{}",
            repeat("a", 12),
            repeat("b", 12),
            repeat("c", 12)
        );
        let api_key = format!("{}123def456", "abc");
        let json_pw = format!("{}etvalue9", "s3cr");
        let multi = [
            format!("key:\n{pem}"),
            format!("postgres://admin:{password}@db.local/app"),
            format!("token {jwt}"),
            format!("API_KEY={api_key}"),
            format!(r#"{{"password": "{json_pw}"}}"#),
        ]
        .join("\n");
        let summary: Vec<(String, String, Confidence)> = find_secrets(&multi)
            .into_iter()
            .map(|f| (f.kind, f.value, f.confidence))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("private-key".into(), pem, Confidence::High),
                ("password".into(), password, Confidence::High),
                ("jwt".into(), jwt, Confidence::High),
                ("api-key".into(), api_key, Confidence::High),
                ("password".into(), json_pw, Confidence::High),
            ]
        );

        let checksum = repeat("aB1", 36);
        let bearer = format!("{}-123", "abc.def");
        let low_summary: Vec<(String, String, Confidence)> = find_secrets(&format!(
            "checksum={checksum}\nAuthorization: Bearer {bearer}"
        ))
        .into_iter()
        .map(|f| (f.kind, f.value, f.confidence))
        .collect();
        assert_eq!(
            low_summary,
            vec![
                ("secret".into(), checksum, Confidence::Low),
                ("authorization".into(), bearer, Confidence::Low),
            ]
        );

        let win: Vec<(String, String, Confidence)> = find_secrets(&format!("GITHUB_TOKEN={gh}"))
            .into_iter()
            .map(|f| (f.kind, f.value, f.confidence))
            .collect();
        assert_eq!(win, vec![("github-token".into(), gh.clone(), Confidence::High)]);

        let long_text = format!(
            "{}{gh} and {}API_KEY={}123def456",
            "word ".repeat(5_000),
            "more ".repeat(1_000),
            "abc"
        );
        let long_found = find_secrets(&long_text);
        let starts: Vec<usize> = long_found.iter().map(|f| f.start).collect();
        assert_eq!(
            starts,
            vec![
                long_text.find(&gh).unwrap(),
                long_text.find("abc123def456").unwrap(),
            ]
        );
        assert!(long_found.iter().all(|f| long_text[f.start..f.end] == f.value));

        let plain = "Fix the failing tests in src/app.ts and run bun test";
        assert!(find_secrets(plain).is_empty());
        assert_eq!(redact(plain), plain);

        let creds = format!("{}0123456789abcdefXYZ", "deploy");
        let curl = format!(
            "curl https://{creds}@h.example/p?key=abcd1234&sig=zzzz&access_token=[redacted:token]"
        );
        let curl_summary: Vec<(String, String, Confidence)> = find_secrets(&curl)
            .into_iter()
            .map(|f| (f.kind, f.value, f.confidence))
            .collect();
        assert_eq!(
            curl_summary,
            vec![
                ("url-credentials".into(), creds, Confidence::High),
                ("api-key".into(), "abcd1234".into(), Confidence::High),
                ("signature".into(), "zzzz".into(), Confidence::High),
            ]
        );
        assert!(find_secrets("https://user:@host.example/").is_empty());
        assert!(find_secrets("https://git@github.com/o/r").is_empty());

        let bearer_only: Vec<(String, String, Confidence)> =
            find_secrets(&format!("x BEARER {}GHIJ", "abcdef"))
                .into_iter()
                .map(|f| (f.kind, f.value, f.confidence))
                .collect();
        assert_eq!(
            bearer_only,
            vec![("authorization".into(), "abcdefGHIJ".into(), Confidence::Low)]
        );
        assert!(find_secrets("Authorization: Basic not-base64!").is_empty());
        assert!(find_secrets("Send the Bearer Tokens later").is_empty());

        let random = ["Ab1Cd2", "Ef3Gh4", "Ij5Kl6", "Mn7Op8", "Qr9St0", "Uv"].join("+");
        let quoted_line = format!(r#"const p = "{random}""#);
        assert_eq!(
            find_secrets(&quoted_line),
            vec![Finding {
                start: 11,
                end: 11 + random.len(),
                kind: "secret".into(),
                value: random,
                confidence: Confidence::Low,
            }]
        );

        let first = format!("ghp_{}", repeat("A1b", 36));
        let second = format!("ghp_{}", repeat("C2d", 36));
        let third = format!("ghp_{}", repeat("E3f", 36));
        let overlap_summary: Vec<(String, String, Confidence)> =
            find_secrets(&format!("A={first} B={second} GITHUB_TOKEN={third}"))
                .into_iter()
                .map(|f| (f.kind, f.value, f.confidence))
                .collect();
        assert_eq!(
            overlap_summary,
            vec![
                ("github-token".into(), first, Confidence::High),
                ("github-token".into(), second, Confidence::High),
                ("github-token".into(), third, Confidence::High),
            ]
        );

        let heuristic_only = format!(
            "checksum={}\nx BEARER {}GHIJ\nconst p = \"{}\"",
            repeat("aB1", 36),
            "abcdef",
            repeat("Ab1Cd2+", 40)
        );
        let h_found = find_secrets(&heuristic_only);
        assert_eq!(h_found.len(), 3);
        assert!(h_found.iter().all(|f| f.confidence == Confidence::Low));
    }
}
