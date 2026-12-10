//! 1:1 port of `packages/util/src/connection-failure.ts`.

use serde::{Deserialize, Serialize};
use std::future::Future;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionFailureKind {
    Credential,
    Status,
    Timeout,
    Unreachable,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionFailure {
    pub kind: ConnectionFailureKind,
    /// The HTTP status the check observed, when any layer reported one.
    pub status: Option<u16>,
    /// The original failure message, shown under the reason.
    pub detail: String,
}

/// Structured representation of a thrown JS error / plain string / cause chain for classification.
#[derive(Clone, Debug, Default)]
pub enum FailureInput {
    #[default]
    Empty,
    Text(String),
    Error(Box<FailureError>),
    Object {
        status: Option<u16>,
        requests: Vec<FailureInput>,
        cause: Option<Box<FailureInput>>,
    },
}

#[derive(Clone, Debug, Default)]
pub struct FailureError {
    pub name: String,
    pub message: String,
    pub code: Option<String>,
    pub reason: Option<String>,
    pub status: Option<u16>,
    pub requests: Vec<FailureInput>,
    pub cause: Option<Box<FailureInput>>,
}

impl FailureError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            name: "Error".to_owned(),
            message: message.into(),
            ..Self::default()
        }
    }

    pub fn transport(message: impl Into<String>) -> Self {
        Self {
            name: "TransportError".to_owned(),
            message: message.into(),
            reason: Some("Transport".to_owned()),
            ..Self::default()
        }
    }

    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    pub fn with_code(mut self, code: impl Into<String>) -> Self {
        self.code = Some(code.into());
        self
    }

    pub fn with_status(mut self, status: u16) -> Self {
        self.status = Some(status);
        self
    }

    pub fn with_cause(mut self, cause: impl Into<FailureInput>) -> Self {
        self.cause = Some(Box::new(cause.into()));
        self
    }
}

impl From<&str> for FailureInput {
    fn from(value: &str) -> Self {
        Self::Text(value.to_owned())
    }
}

impl From<String> for FailureInput {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

impl From<FailureError> for FailureInput {
    fn from(value: FailureError) -> Self {
        Self::Error(Box::new(value))
    }
}

const CREDENTIAL: &[&str] = &[
    "unauthorized",
    "unauthorised",
    "forbidden",
    "invalid api key",
    "invalid_api_key",
    "incorrect api key",
    "authentication",
    "missing api key",
];

const TIMEOUT: &[&str] = &["timeouterror", "timed out", "timeout", "etimedout"];

const UNREACHABLE: &[&str] = &[
    "econnrefused",
    "enotfound",
    "eai_again",
    "econnreset",
    "ehostunreach",
    "enetunreach",
    "failed to fetch",
    "fetch failed",
    "unable to connect",
    "network request failed",
    "load failed",
    "socket hang up",
];

/// Sorts a failed reasoning connection check (a generate call or an S1 probe) into the reason a
/// setup screen shows next to Retry: a rejected credential, an HTTP status, no answer in time, or
/// an unreachable address.
pub fn connection_failure(error: &FailureInput) -> ConnectionFailure {
    let mut chain = Vec::new();
    collect_causes(error, 0, &mut chain);

    let text = chain
        .iter()
        .map(|item| describe(item))
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();

    let status = chain
        .iter()
        .find_map(|item| status_of(item))
        .or_else(|| matched_status(&text));

    let detail = match error {
        FailureInput::Error(err) => err.message.clone(),
        FailureInput::Text(s) => s.clone(),
        FailureInput::Empty | FailureInput::Object { .. } => String::new(),
    };

    if matches!(status, Some(401 | 403)) || CREDENTIAL.iter().any(|item| text.contains(item)) {
        return ConnectionFailure {
            kind: ConnectionFailureKind::Credential,
            status,
            detail,
        };
    }
    if TIMEOUT.iter().any(|item| text.contains(item)) {
        return ConnectionFailure {
            kind: ConnectionFailureKind::Timeout,
            status,
            detail,
        };
    }
    if status.is_some() {
        return ConnectionFailure {
            kind: ConnectionFailureKind::Status,
            status,
            detail,
        };
    }
    let has_transport_reason = chain.iter().any(|item| {
        matches!(
            item,
            FailureInput::Error(err) if err.reason.as_deref() == Some("Transport")
        )
    });
    if UNREACHABLE.iter().any(|item| text.contains(item)) || has_transport_reason {
        return ConnectionFailure {
            kind: ConnectionFailureKind::Unreachable,
            status,
            detail,
        };
    }

    ConnectionFailure {
        kind: ConnectionFailureKind::Unknown,
        status,
        detail,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoleConnectionFailure<Role> {
    pub role: Role,
    pub failure: ConnectionFailure,
}

/// Runs the checks in order and stops at the first failure, returning its role and reason;
/// `None` when all pass.
pub async fn first_connection_failure<Role, F, Fut>(
    checks: impl IntoIterator<Item = (Role, F)>,
) -> Option<RoleConnectionFailure<Role>>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = Result<(), FailureInput>>,
{
    for (role, run) in checks {
        if let Err(err) = run().await {
            return Some(RoleConnectionFailure {
                role,
                failure: connection_failure(&err),
            });
        }
    }
    None
}

fn collect_causes<'a>(error: &'a FailureInput, depth: usize, out: &mut Vec<&'a FailureInput>) {
    if matches!(error, FailureInput::Empty) || depth >= 5 {
        return;
    }
    out.push(error);
    match error {
        FailureInput::Error(err) => {
            if let Some(cause) = err.cause.as_deref() {
                collect_causes(cause, depth + 1, out);
            }
        }
        FailureInput::Object { cause, .. } => {
            if let Some(cause) = cause.as_deref() {
                collect_causes(cause, depth + 1, out);
            }
        }
        FailureInput::Text(_) | FailureInput::Empty => {}
    }
}

fn describe(value: &FailureInput) -> String {
    match value {
        FailureInput::Text(s) => s.clone(),
        FailureInput::Error(err) => format!(
            "{} {} {}",
            err.name,
            err.message,
            err.code.as_deref().unwrap_or("")
        ),
        FailureInput::Empty | FailureInput::Object { .. } => String::new(),
    }
}

fn status_of(value: &FailureInput) -> Option<u16> {
    match value {
        FailureInput::Error(err) => {
            if let Some(observed) = err.requests.iter().rev().find_map(status_of) {
                return Some(observed);
            }
            err.status
        }
        FailureInput::Object {
            status, requests, ..
        } => {
            if let Some(observed) = requests.iter().rev().find_map(status_of) {
                return Some(observed);
            }
            *status
        }
        FailureInput::Text(_) | FailureInput::Empty => None,
    }
}

/// Matches JS `/(?:http|status)[\s:(]*([1-5]\d{2})\b/` on already-lowercased text.
fn matched_status(text: &str) -> Option<u16> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let prefix_len = if bytes[i..].starts_with(b"http") {
            4
        } else if bytes[i..].starts_with(b"status") {
            6
        } else {
            i += 1;
            continue;
        };
        let mut j = i + prefix_len;
        while j < bytes.len() && (bytes[j].is_ascii_whitespace() || bytes[j] == b':' || bytes[j] == b'(') {
            j += 1;
        }
        if j + 3 <= bytes.len()
            && (b'1'..=b'5').contains(&bytes[j])
            && bytes[j + 1].is_ascii_digit()
            && bytes[j + 2].is_ascii_digit()
        {
            let after = bytes.get(j + 3).copied();
            let boundary_ok =
                after.is_none_or(|b| !(b.is_ascii_alphanumeric() || b == b'_'));
            if boundary_ok && let Ok(code) = text[j..j + 3].parse::<u16>() {
                return Some(code);
            }
        }
        i += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::pin::Pin;
    use std::rc::Rc;
    use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};

    fn block_on_ready<F: Future>(fut: F) -> F::Output {
        fn noop_clone(_: *const ()) -> RawWaker {
            RawWaker::new(std::ptr::null(), &VTABLE)
        }
        fn noop(_: *const ()) {}
        static VTABLE: RawWakerVTable = RawWakerVTable::new(noop_clone, noop, noop, noop);
        let waker = unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) };
        let mut cx = Context::from_waker(&waker);
        let mut fut = std::pin::pin!(fut);
        match Pin::as_mut(&mut fut).poll(&mut cx) {
            Poll::Ready(out) => out,
            Poll::Pending => panic!("future unexpectedly pending in unit test"),
        }
    }

    #[test]
    fn a_rejected_key_is_a_credential_failure_with_its_status() {
        assert_eq!(
            connection_failure(&FailureError::new("System One HTTP 401").into()),
            ConnectionFailure {
                kind: ConnectionFailureKind::Credential,
                status: Some(401),
                detail: "System One HTTP 401".into(),
            }
        );
        assert_eq!(
            connection_failure(&FailureError::new("Invalid API key provided").into()).kind,
            ConnectionFailureKind::Credential
        );
    }

    #[test]
    fn another_http_status_keeps_the_code() {
        let rate_limited = connection_failure(
            &FailureError::new("Generative connection failed (HTTP 429): slow down").into(),
        );
        assert_eq!(rate_limited.kind, ConnectionFailureKind::Status);
        assert_eq!(rate_limited.status, Some(429));

        let bad_gateway = connection_failure(
            &FailureError::new("UnexpectedStatus: 502")
                .with_cause(FailureInput::Object {
                    status: Some(502),
                    requests: Vec::new(),
                    cause: None,
                })
                .into(),
        );
        assert_eq!(bad_gateway.kind, ConnectionFailureKind::Status);
        assert_eq!(bad_gateway.status, Some(502));
    }

    #[test]
    fn an_abort_by_the_check_deadline_is_a_timeout() {
        let cause = FailureError::new("The operation timed out.").with_name("TimeoutError");
        let err = FailureError::transport("Transport: The operation timed out.").with_cause(cause);
        assert_eq!(
            connection_failure(&err.into()).kind,
            ConnectionFailureKind::Timeout
        );
    }

    #[test]
    fn network_errors_anywhere_in_the_cause_chain_are_unreachable() {
        let cause = FailureError::new("Unable to connect").with_code("ECONNREFUSED");
        let err = FailureError::transport("Transport").with_cause(cause);
        assert_eq!(
            connection_failure(&err.into()),
            ConnectionFailure {
                kind: ConnectionFailureKind::Unreachable,
                status: None,
                detail: "Transport".into(),
            }
        );
        assert_eq!(
            connection_failure(&FailureError::transport("Transport").into()).kind,
            ConnectionFailureKind::Unreachable
        );
    }

    #[test]
    fn checks_run_in_order_and_stop_at_the_first_failure() {
        let ran: Rc<RefCell<Vec<&'static str>>> = Rc::new(RefCell::new(Vec::new()));
        type CheckFn = Box<dyn FnOnce() -> Pin<Box<dyn Future<Output = Result<(), FailureInput>>>>>;

        let ran1 = Rc::clone(&ran);
        let ran2 = Rc::clone(&ran);
        let ran3 = Rc::clone(&ran);

        let checks: Vec<(&'static str, CheckFn)> = vec![
            (
                "principal",
                Box::new(move || {
                    Box::pin(async move {
                        ran1.borrow_mut().push("principal");
                        Ok(())
                    })
                }),
            ),
            (
                "fast",
                Box::new(move || {
                    Box::pin(async move {
                        ran2.borrow_mut().push("fast");
                        Err(FailureError::new("System One HTTP 503").into())
                    })
                }),
            ),
            (
                "evaluator",
                Box::new(move || {
                    Box::pin(async move {
                        ran3.borrow_mut().push("evaluator");
                        Ok(())
                    })
                }),
            ),
        ];

        let failed = block_on_ready(first_connection_failure(checks));
        assert_eq!(*ran.borrow(), vec!["principal", "fast"]);
        assert_eq!(
            failed,
            Some(RoleConnectionFailure {
                role: "fast",
                failure: ConnectionFailure {
                    kind: ConnectionFailureKind::Status,
                    status: Some(503),
                    detail: "System One HTTP 503".into(),
                },
            })
        );

        let all_ok = block_on_ready(first_connection_failure([(
            "principal",
            || async { Ok(()) },
        )]));
        assert_eq!(all_ok, None);
    }

    #[test]
    fn anything_else_keeps_its_message_as_the_detail() {
        assert_eq!(
            connection_failure(&FailureError::new("Invalid System One response").into()),
            ConnectionFailure {
                kind: ConnectionFailureKind::Unknown,
                status: None,
                detail: "Invalid System One response".into(),
            }
        );
        assert_eq!(connection_failure(&"plain".into()).detail, "plain");
    }
}
