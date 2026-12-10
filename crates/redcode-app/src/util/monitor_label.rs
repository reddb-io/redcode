//! 1:1 port of `packages/util/src/monitor-label.ts`.

use crate::util::redact::{redact, redact_urls};
use regex::Regex;
use std::sync::LazyLock;

static ANSI_CSI: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\x1b\[[0-?]*[ -/]*[@-~]").unwrap());

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonitorDescriptor<'a> {
    pub id: &'a str,
    pub command: &'a str,
}

fn clean(value: &str) -> String {
    let without_ansi = ANSI_CSI.replace_all(value, "");
    let without_ctrl: String = without_ansi
        .chars()
        .map(|ch| {
            let code = ch as u32;
            if code <= 0x1f || (0x7f..=0x9f).contains(&code) {
                ' '
            } else {
                ch
            }
        })
        .collect();
    let collapsed = without_ctrl
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    redact(&redact_urls(&collapsed))
}

/// Compact diagnostic label; remove terminal controls and known secrets before displaying it.
pub fn monitor_label(monitor: MonitorDescriptor<'_>) -> String {
    let id_clean = clean(monitor.id);
    let id: String = id_clean.chars().take(80).collect();
    let id = if id.is_empty() {
        "monitor".to_owned()
    } else {
        id
    };
    let text = clean(monitor.command);
    if text.is_empty() {
        return id;
    }
    let count = text.chars().count();
    let short = if count > 100 {
        let prefix: String = text.chars().take(99).collect();
        format!("{prefix}…")
    } else {
        text
    };
    format!("{short} ({id})")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_the_monitored_operation_without_url_credentials_query_strings_or_terminal_controls() {
        assert_eq!(
            monitor_label(MonitorDescriptor {
                id: "mon_build",
                command: "\x1b[31mGET https://user:pass@example.com/health?token=secret",
            }),
            "GET https://example.com/health (mon_build)"
        );
        assert_eq!(
            monitor_label(MonitorDescriptor {
                id: "mon_empty",
                command: "\n",
            }),
            "mon_empty"
        );
    }
}
