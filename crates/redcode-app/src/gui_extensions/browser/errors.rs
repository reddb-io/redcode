//! 1:1 port of `packages/gui-extensions/src/browser/errors.ts`.

use crate::plugin_browser::rpc::{Action, Outcome};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::sync::{Arc, LazyLock};

static NOT_FILE_INPUT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)not.*file input").unwrap());
static NOT_FUNCTION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)not evaluate to a function").unwrap());
static DETACHED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:node|object).*(?:not found|not exist)|(?:find|resolve).*(?:node|object)|detached")
        .unwrap()
});
static CONTEXT_GONE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)context.*(?:destroyed|not found)|find.*context|session.*not found").unwrap()
});
static UNSUPPORTED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)wasn't found|method not found|not implemented|not allowed").unwrap()
});
static NETWORK_CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bERR_[A-Z_]+\b").unwrap());
static CAPTURE_FAILED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)UnknownVizError|capture.*(?:failed|unavailable)").unwrap());

/// Input error or message accepted by [`protocol_error`] and [`browser_failure`].
#[derive(Clone)]
pub enum ErrorLike {
    Error(Arc<dyn std::error::Error + Send + Sync>),
    Text(String),
}

impl ErrorLike {
    pub fn from_error<E: std::error::Error + Send + Sync + 'static>(error: E) -> Self {
        Self::Error(Arc::new(error))
    }

    fn message(&self, limit: usize) -> String {
        let raw = match self {
            Self::Error(err) => err.to_string(),
            Self::Text(text) => text.clone(),
        };
        raw.chars().take(limit).collect()
    }

    fn into_cause(self) -> Option<Arc<dyn std::error::Error + Send + Sync>> {
        match self {
            Self::Error(err) => Some(err),
            Self::Text(_) => None,
        }
    }
}

impl From<&str> for ErrorLike {
    fn from(value: &str) -> Self {
        Self::Text(value.to_string())
    }
}

impl From<String> for ErrorLike {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

impl From<std::io::Error> for ErrorLike {
    fn from(error: std::io::Error) -> Self {
        Self::Error(Arc::new(error))
    }
}

impl From<anyhow::Error> for ErrorLike {
    fn from(error: anyhow::Error) -> Self {
        Self::Error(Arc::new(SimpleError(error.to_string())))
    }
}

#[derive(Debug)]
struct SimpleError(String);

impl fmt::Display for SimpleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SimpleError {}

/// Error returned by [`protocol_error`], preserving the original cause when present.
#[derive(Clone, Debug)]
pub struct ProtocolError {
    pub message: String,
    pub cause: Option<Arc<dyn std::error::Error + Send + Sync>>,
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ProtocolError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.cause
            .as_deref()
            .map(|c| c as &(dyn std::error::Error + 'static))
    }
}

/// Failure payload matching `Extract<Browser.Outcome, { type: "failure" }>`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserFailure {
    pub code: String,
    pub message: String,
}

impl From<BrowserFailure> for Outcome {
    fn from(failure: BrowserFailure) -> Self {
        Self::Failure {
            code: failure.code,
            message: failure.message,
        }
    }
}

pub fn protocol_error(method: &str, error: impl Into<ErrorLike>) -> ProtocolError {
    let error = error.into();
    let detail = error.message(400);

    let recovery = if method == "DOM.setFileInputFiles" && NOT_FILE_INPUT.is_match(&detail) {
        "Target is not a file input. Call browser.snapshot({tabID}) and choose an input[type=file] ref for browser.files.upload, or use browser.files.drop for a drop area."
    } else if method == "Runtime.callFunctionOn" && NOT_FUNCTION.is_match(&detail) {
        "With ref, browser.evaluate needs a function that receives the element, for example (element) => element.textContent."
    } else if DETACHED.is_match(&detail) {
        "The element may have detached. Call browser.snapshot({tabID}) and use a fresh ref from that tab."
    } else if CONTEXT_GONE.is_match(&detail) {
        "The document or frame changed. Call browser.frames({tabID}) and browser.snapshot({tabID}); use current frame IDs and refs."
    } else if UNSUPPORTED.is_match(&detail) {
        "This Chromium target does not support or allow the operation. Check desktop/plugin compatibility and report it; do not retry unchanged or disable browser security."
    } else {
        "Inspect browser.tabs.list({}) and the target tab before deciding to retry; a partially completed action is not automatically safe to repeat."
    };

    ProtocolError {
        message: format!("{recovery} Chromium command {method} failed: {detail}"),
        cause: error.into_cause(),
    }
}

fn action_type(action: &Action) -> &'static str {
    match action {
        Action::TabsList {} => "tabs.list",
        Action::TabsOpen { .. } => "tabs.open",
        Action::TabsFocus { .. } => "tabs.focus",
        Action::TabsClose { .. } => "tabs.close",
        Action::Preview { .. } => "preview",
        Action::Navigate { .. } => "navigate",
        Action::Back { .. } => "back",
        Action::Forward { .. } => "forward",
        Action::Reload { .. } => "reload",
        Action::Stop { .. } => "stop",
        Action::Frames { .. } => "frames",
        Action::Snapshot { .. } => "snapshot",
        Action::Find { .. } => "find",
        Action::Evaluate { .. } => "evaluate",
        Action::Click { .. } => "click",
        Action::Hover { .. } => "hover",
        Action::Drag { .. } => "drag",
        Action::Fill { .. } => "fill",
        Action::FillForm { .. } => "fill_form",
        Action::Select { .. } => "select",
        Action::Check { .. } => "check",
        Action::Press { .. } => "press",
        Action::Scroll { .. } => "scroll",
        Action::Wait { .. } => "wait",
        Action::Screenshot { .. } => "screenshot",
        Action::Dialog { .. } => "dialog",
        Action::FilesUpload { .. } => "files.upload",
        Action::FilesDrop { .. } => "files.drop",
        Action::FilesList { .. } => "files.list",
        Action::FilesGet { .. } => "files.get",
        Action::Console { .. } => "console",
        Action::NetworkList { .. } => "network.list",
        Action::NetworkGet { .. } => "network.get",
        Action::TraceStart { .. } => "trace.start",
        Action::TraceStop { .. } => "trace.stop",
        Action::TraceAnalyze { .. } => "trace.analyze",
        Action::CpuStart { .. } => "cpu.start",
        Action::CpuStop { .. } => "cpu.stop",
        Action::CpuAnalyze { .. } => "cpu.analyze",
        Action::HeapSnapshot { .. } => "heap.snapshot",
        Action::HeapSummary { .. } => "heap.summary",
        Action::HeapQuery { .. } => "heap.query",
        Action::HeapObject { .. } => "heap.object",
        Action::HeapCompare { .. } => "heap.compare",
        Action::Lighthouse { .. } => "lighthouse",
    }
}

pub fn browser_failure(action: &Action, error: impl Into<ErrorLike>) -> BrowserFailure {
    let detail = error.into().message(1_700);
    let kind = action_type(action);
    let navigation = matches!(
        action,
        Action::TabsOpen { .. }
            | Action::Navigate { .. }
            | Action::Back { .. }
            | Action::Forward { .. }
            | Action::Reload { .. }
    );
    let network = if navigation {
        NETWORK_CODE.find(&detail).map(|m| m.as_str())
    } else {
        None
    };

    let hint = match network {
        Some("ERR_CONNECTION_REFUSED") => Some(
            "The browser could not connect to the site. Check its hostname/port on the connected server. localhost means that server, not the desktop.",
        ),
        Some("ERR_NAME_NOT_RESOLVED") => Some(
            "The connected server could not resolve the hostname. Check the URL spelling and the server's DNS/network connection.",
        ),
        Some(code) if code.starts_with("ERR_CERT_") || code.starts_with("ERR_SSL_") => Some(
            "The desktop rejected the site's TLS connection. Ask the user to fix the certificate or trust configuration; do not bypass certificate checks.",
        ),
        Some("ERR_ABORTED") => Some(
            "Navigation was interrupted or became a download. Inspect browser.tabs.list({}) and browser.files.list({tabID}) before deciding to navigate again.",
        ),
        Some(_) => Some(
            "The site failed to load through the connected server. Check its URL/network and the OC2 connection before retrying; inspect the current tab first.",
        ),
        None if matches!(action, Action::Screenshot { .. }) && CAPTURE_FAILED.is_match(&detail) => {
            Some(
                "Chromium could not capture a rendered frame. Call browser.tabs.focus({tabID}) and keep the desktop window visible. If it is already visible, report the capture failure instead of repeating it unchanged.",
            )
        }
        None => None,
    };

    let is_network = network.is_some();
    let body = match hint {
        Some(h) => {
            let short_detail: String = detail.chars().take(400).collect();
            format!("{h} Details: {short_detail}")
        }
        None => detail,
    };
    let full = format!("browser.{kind} failed. {body}");
    let message: String = full.chars().take(2_048).collect();

    BrowserFailure {
        code: if is_network {
            "navigation_failed".to_string()
        } else {
            "operation_failed".to_string()
        },
        message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin_browser::rpc::TabID;
    use crate::util::uuid::uuid;
    use std::error::Error as StdError;

    fn sample_tab_id() -> TabID {
        TabID::make(format!("tab_{}", uuid()))
    }

    fn err(msg: impl Into<String>) -> ErrorLike {
        ErrorLike::from_error(SimpleError(msg.into()))
    }

    #[test]
    fn navigation_failures_explain_the_server_network_and_never_recommend_disabling_tls() {
        let tab_id = sample_tab_id();
        let action = Action::Navigate {
            tab_id,
            url: "https://example.com".to_string(),
        };
        let refused = browser_failure(&action, err("net::ERR_CONNECTION_REFUSED"));
        assert_eq!(refused.code, "navigation_failed");
        assert!(refused.message.contains("localhost means that server"));
        assert!(refused.message.contains("hostname/port"));

        let tls = browser_failure(&action, err("net::ERR_CERT_AUTHORITY_INVALID"));
        assert!(tls.message.contains("do not bypass certificate checks"));

        let aborted = browser_failure(&action, err("net::ERR_ABORTED"));
        assert!(aborted.message.contains("browser.files.list({tabID})"));
    }

    #[test]
    fn native_protocol_errors_keep_the_cause_and_give_a_valid_recovery_operation() {
        let tab_id = sample_tab_id();
        assert!(
            protocol_error("DOM.resolveNode", err("Could not find node with given id"))
                .message
                .contains("browser.snapshot({tabID})")
        );
        assert!(
            protocol_error(
                "Runtime.evaluate",
                err("Cannot find context with specified id")
            )
            .message
            .contains("browser.frames({tabID})")
        );
        assert!(
            protocol_error(
                "Runtime.callFunctionOn",
                err("Given expression does not evaluate to a function")
            )
            .message
            .contains("(element) => element.textContent")
        );

        let unsupported = protocol_error("Target.getBrowserContexts", err("Not allowed"));
        assert!(unsupported.message.contains("does not support or allow"));
        assert!(unsupported.message.contains("do not retry unchanged"));
        assert!(unsupported.source().is_some());

        let failure = browser_failure(
            &Action::Screenshot {
                tab_id,
                r#ref: None,
                full_page: None,
                format: None,
                quality: None,
                max_width: None,
            },
            err("UnknownVizError"),
        );
        assert!(failure.message.contains("browser.tabs.focus({tabID})"));
        assert!(failure.message.contains("report the capture failure"));
    }

    #[test]
    fn long_page_errors_retain_the_operation_context_without_classifying_script_text_as_a_navigation_error()
     {
        let tab_id = sample_tab_id();
        let failure = browser_failure(
            &Action::Evaluate {
                tab_id,
                frame_id: None,
                r#ref: None,
                script: "throw Error()".to_string(),
            },
            err(format!("ERR_CONNECTION_REFUSED {}", "x".repeat(10_000))),
        );

        assert_eq!(failure.code, "operation_failed");
        assert!(failure.message.starts_with("browser.evaluate failed."));
        assert!(failure.message.chars().count() <= 2_048);
    }
}
