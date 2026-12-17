//! Usage reporter contract shared by both native clients. Only keep public fields.
use serde_json::{Value, json};
pub const DEFAULT_QUEUE: &str = "usage_events";
pub const SAVED: &str = "A credential is saved. Leave blank to keep it.";
pub const PRIVACY: &str =
    "Reports include usage, cost and session identifiers. Message content is excluded.";
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub enabled: bool,
    pub transport: &'static str,
    pub url: String,
    pub queue: String,
    pub configured: bool,
    pub pending: u64,
    pub delivered: u64,
    pub dead: u64,
    pub deliveries: Vec<Delivery>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delivery {
    pub id: String,
    pub status: String,
    pub detail: String,
}
impl Delivery {
    pub fn retryable(&self) -> bool {
        matches!(self.status.as_str(), "pending" | "dead")
    }
}
impl Snapshot {
    pub fn read(value: &Value) -> Option<Self> {
        let root = value.get("data").unwrap_or(value);
        let c = &root["config"];
        let counts = &root["counts"];
        let deliveries = root["deliveries"]
            .as_array()?
            .iter()
            .filter_map(|item| {
                let id = item["id"].as_str()?.to_owned();
                if id.is_empty() || matches!(id.as_str(), "." | "..") {
                    return None;
                }
                let status = item["status"].as_str()?.to_owned();
                if !matches!(
                    status.as_str(),
                    "dead" | "sending" | "pending" | "delivered"
                ) {
                    return None;
                }
                let attempts = item["attempts"].as_u64().unwrap_or_default();
                let cause = match item["error"].as_str() {
                    Some("http") => item["httpStatus"]
                        .as_u64()
                        .map(|n| format!(" · HTTP {n}"))
                        .unwrap_or_else(|| " · HTTP".into()),
                    Some("network") => " · Network".into(),
                    Some("configuration") => " · Configuration".into(),
                    _ => String::new(),
                };
                let detail = format!("{status} · Attempts {attempts}{cause}");
                Some(Delivery { id, status, detail })
            })
            .collect();
        Some(Self {
            enabled: c["enabled"].as_bool()?,
            transport: match c["transport"].as_str()? {
                "webhook" => "webhook",
                "reddb" => "reddb",
                _ => return None,
            },
            url: c["url"].as_str()?.into(),
            queue: c["queue"].as_str()?.into(),
            configured: c["secretConfigured"].as_bool()?,
            pending: counts["pending"].as_u64()?,
            delivered: counts["delivered"].as_u64()?,
            dead: counts["dead"].as_u64()?,
            deliveries,
        })
    }
    pub fn summary(&self) -> String {
        format!(
            "{} pending · {} delivered · {} failed",
            self.pending, self.delivered, self.dead
        )
    }
}

pub fn configuration(
    enabled: bool,
    transport: &str,
    url: &str,
    queue: &str,
    secret: &str,
) -> Result<Value, &'static str> {
    let url = url.trim();
    if enabled && url.is_empty() {
        return Err("Enter a destination URL before enabling reporting.");
    }
    if !matches!(transport, "reddb" | "webhook") {
        return Err("Select a reporting transport.");
    }
    let queue = queue.trim();
    let queue = if queue.is_empty() {
        DEFAULT_QUEUE
    } else {
        queue
    };
    if queue.len() > 128
        || queue
            .bytes()
            .enumerate()
            .any(|(i, b)| !(b.is_ascii_alphabetic() || b == b'_' || i > 0 && b.is_ascii_digit()))
    {
        return Err(
            "Use a queue name of up to 128 letters, digits or underscores, starting with a letter or underscore.",
        );
    }
    if url.encode_utf16().count() > 2048 || secret.encode_utf16().count() > 4096 {
        return Err("The destination or credential is too long.");
    }
    let mut body = json!({"enabled":enabled,"transport":transport,"url":url,"queue":queue});
    if !secret.is_empty() {
        body["secret"] = json!(secret)
    }
    Ok(body)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_credential_and_validates_queue() {
        let v = configuration(true, "webhook", " https://example.test ", "", "").unwrap();
        assert_eq!(
            v,
            json!({"enabled":true,"transport":"webhook","url":"https://example.test","queue":"usage_events"})
        );
        assert!(configuration(false, "reddb", "", "usage-events", "").is_err());
        assert!(configuration(true, "webhook", " ", "valid", "").is_err());
        assert_eq!(
            configuration(true, "reddb", "https://example.test", "events_2", " a ").unwrap()["secret"],
            " a "
        );
    }
    #[test]
    fn uses_server_counts_and_filters_retry_actions() {
        let v = json!({"config":{"enabled":true,"transport":"webhook","queue":"usage_events","url":"https://example.test","secretConfigured":true,"secret":"never-display-this"},"counts":{"pending":4,"delivered":128,"dead":1},"deliveries":[{"id":"ok","status":"delivered"},{"id":"retry","status":"dead","error":"http","httpStatus":503},{"id":"busy","status":"sending"},{"id":"next","status":"pending"}]});
        let state = Snapshot::read(&v).unwrap();
        assert_eq!(Snapshot::read(&json!({"data":v})), Some(state.clone()));
        assert_eq!(state.summary(), "4 pending · 128 delivered · 1 failed");
        assert_eq!(
            state
                .deliveries
                .iter()
                .filter(|d| d.retryable())
                .map(|d| d.id.as_str())
                .collect::<Vec<_>>(),
            ["retry", "next"]
        );
        assert!(state.deliveries[1].detail.contains("503"));
        assert!(!format!("{state:?}").contains("never-display-this"));
        assert_eq!(Snapshot::read(&json!({})), None);
    }
}
