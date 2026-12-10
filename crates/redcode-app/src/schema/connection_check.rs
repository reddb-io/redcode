//! 1:1 port of `packages/schema/src/connection-check.ts`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RequestFailure {
    Timeout,
    Network,
    Body,
}

impl RequestFailure {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Timeout => "timeout",
            Self::Network => "network",
            Self::Body => "body",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub url: String,
    pub method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<i64>,
    pub duration_ms: f64,
    pub bytes: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub models: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure: Option<RequestFailure>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub ok: bool,
    pub message: String,
    pub requests: Vec<Request>,
}

#[derive(Deserialize)]
struct RequestsEnvelope {
    requests: Vec<Request>,
}

/// Extracts `requests` from an error JSON/object or its `.cause` chain (up to depth 5).
pub fn requests_from(error: Option<&Value>) -> Vec<Request> {
    requests_from_depth(error, 0)
}

fn requests_from_depth(error: Option<&Value>, depth: usize) -> Vec<Request> {
    if depth >= 5 {
        return Vec::new();
    }
    let Some(val) = error else {
        return Vec::new();
    };
    if let Ok(env) = serde_json::from_value::<RequestsEnvelope>(val.clone()) {
        return env.requests;
    }
    if let Some(cause) = val.as_object().and_then(|o| o.get("cause")) {
        return requests_from_depth(Some(cause), depth + 1);
    }
    Vec::new()
}

fn format_en_us_int(value: i64) -> String {
    let neg = value < 0;
    let digits = value.unsigned_abs().to_string();
    let bytes = digits.as_bytes();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + usize::from(neg));
    if neg {
        out.push('-');
    }
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

pub fn describe(requests: &[Request]) -> String {
    if requests.is_empty() {
        return "No remote HTTP request was observed. API availability was not verified."
            .to_owned();
    }
    requests
        .iter()
        .map(|request| {
            let status_part = match request.status {
                None => "No HTTP response".to_owned(),
                Some(code) => format!("HTTP {code}"),
            };
            let duration = (request.duration_ms + 0.5).floor() as i64;
            let bytes = format_en_us_int(request.bytes);
            let models_part = match request.models {
                None => String::new(),
                Some(m) => format!(" · {m} models"),
            };
            let failure_part = match request.failure {
                None => String::new(),
                Some(f) => format!(" · {}", f.as_str()),
            };
            format!(
                "{} {}\n{status_part} · {duration} ms · {bytes} bytes{models_part}{failure_part}",
                request.method, request.url
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn extracts_requests_from_cause_chain_and_formats_report() {
        assert_eq!(
            describe(&[]),
            "No remote HTTP request was observed. API availability was not verified."
        );
        let err = json!({
            "cause": {
                "requests": [{
                    "url": "https://api.example.com/v1/models",
                    "method": "GET",
                    "status": 200,
                    "durationMs": 123.6,
                    "bytes": 12345,
                    "models": 12
                }]
            }
        });
        let reqs = requests_from(Some(&err));
        assert_eq!(reqs.len(), 1);
        assert_eq!(
            describe(&reqs),
            "GET https://api.example.com/v1/models\nHTTP 200 · 124 ms · 12,345 bytes · 12 models"
        );
    }
}
