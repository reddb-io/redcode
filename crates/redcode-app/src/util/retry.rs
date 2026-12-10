//! 1:1 port of `packages/util/src/retry.ts`.

use std::fmt;
use std::time::Duration;

pub type RetryPredicate<E> = Box<dyn Fn(&E) -> bool>;

pub struct RetryOptions<E> {
    pub attempts: usize,
    pub delay_ms: u64,
    pub factor: f64,
    pub max_delay_ms: u64,
    pub retry_if: Option<RetryPredicate<E>>,
}

impl<E> Default for RetryOptions<E> {
    fn default() -> Self {
        Self {
            attempts: 3,
            delay_ms: 500,
            factor: 2.0,
            max_delay_ms: 10_000,
            retry_if: None,
        }
    }
}

/// Error descriptor matching JS `Error` + `code` + `cause` chain for transient classification.
#[derive(Clone, Debug)]
pub struct RetryError {
    pub message: String,
    pub code: Option<String>,
    pub cause: Option<Box<RetryError>>,
}

impl RetryError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            code: None,
            cause: None,
        }
    }

    pub fn with_code(mut self, code: impl Into<String>) -> Self {
        self.code = Some(code.into());
        self
    }

    pub fn with_cause(mut self, cause: RetryError) -> Self {
        self.cause = Some(Box::new(cause));
        self
    }
}

impl fmt::Display for RetryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for RetryError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.cause
            .as_deref()
            .map(|c| c as &(dyn std::error::Error + 'static))
    }
}

const TRANSIENT_MESSAGES: &[&str] = &[
    "load failed",
    "network connection was lost",
    "network request failed",
    "failed to fetch",
    "econnreset",
    "econnrefused",
    "etimedout",
    "socket hang up",
];

pub fn is_transient_error(error: &RetryError) -> bool {
    is_transient_error_depth(error, 0)
}

fn is_transient_error_depth(error: &RetryError, depth: usize) -> bool {
    let code = error.code.as_deref().unwrap_or("");
    let message = format!("{} {code}", error.message).to_ascii_lowercase();
    if TRANSIENT_MESSAGES.iter().any(|item| message.contains(item)) {
        return true;
    }
    if depth >= 5 {
        return false;
    }
    error
        .cause
        .as_deref()
        .is_some_and(|cause| is_transient_error_depth(cause, depth + 1))
}

pub fn retry<T>(
    mut operation: impl FnMut() -> Result<T, RetryError>,
    options: RetryOptions<RetryError>,
) -> Result<T, RetryError> {
    let attempts = options.attempts;
    let delay = options.delay_ms as f64;
    let factor = options.factor;
    let max_delay = options.max_delay_ms as f64;
    let mut last_error: Option<RetryError> = None;

    for attempt in 0..attempts {
        match operation() {
            Ok(value) => return Ok(value),
            Err(error) => {
                let should_retry = match &options.retry_if {
                    Some(predicate) => predicate(&error),
                    None => is_transient_error(&error),
                };
                if attempt + 1 == attempts || !should_retry {
                    return Err(error);
                }
                last_error = Some(error);
                let wait_ms = (delay * factor.powi(attempt as i32)).min(max_delay);
                if wait_ms > 0.0 {
                    std::thread::sleep(Duration::from_millis(wait_ms as u64));
                }
            }
        }
    }

    Err(last_error.unwrap_or_else(|| RetryError::new("retry exhausted")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::net::{TcpListener, TcpStream};

    #[test]
    fn retries_transient_failures_up_to_the_configured_attempt_count() {
        let mut failures = Vec::new();
        let value = retry(
            || {
                failures.push("attempt");
                if failures.len() < 3 {
                    return Err(RetryError::new("Failed to fetch"));
                }
                Ok("ready")
            },
            RetryOptions {
                delay_ms: 0,
                ..RetryOptions::default()
            },
        )
        .expect("should succeed on third attempt");

        assert_eq!(value, "ready");
        assert_eq!(failures.len(), 3);
    }

    #[test]
    fn retries_a_real_network_failure_wrapped_as_the_cause_of_a_transport_error() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().expect("local addr");
        let handle = std::thread::spawn(move || {
            for _ in 0..3 {
                if let Ok((stream, _)) = listener.accept() {
                    drop(stream);
                }
            }
        });

        let mut failures = Vec::new();
        let err = retry(
            || {
                let mut stream = TcpStream::connect(addr).map_err(|io| {
                    RetryError::new("Transport").with_cause(
                        RetryError::new(io.to_string()).with_code("ECONNREFUSED"),
                    )
                })?;
                let mut buf = [0u8; 16];
                match stream.read(&mut buf) {
                    Ok(0) => {
                        let cause =
                            RetryError::new("socket hang up").with_code("ECONNRESET");
                        failures.push(cause.clone());
                        Err(RetryError::new("Transport").with_cause(cause))
                    }
                    Err(io) => {
                        let cause =
                            RetryError::new(io.to_string()).with_code("ECONNRESET");
                        failures.push(cause.clone());
                        Err(RetryError::new("Transport").with_cause(cause))
                    }
                    Ok(_) => Ok(()),
                }
            },
            RetryOptions {
                delay_ms: 0,
                ..RetryOptions::default()
            },
        )
        .expect_err("should fail after 3 retries");

        let _ = handle.join();
        assert_eq!(err.message, "Transport");
        assert_eq!(failures.len(), 3);
    }

    #[test]
    fn does_not_retry_a_transport_error_whose_cause_is_not_transient() {
        let mut failures = Vec::new();
        let err = retry(
            || -> Result<(), RetryError> {
                failures.push("attempt");
                Err(RetryError::new("Transport").with_cause(RetryError::new("invalid response")))
            },
            RetryOptions::default(),
        )
        .expect_err("non-transient cause must not retry");
        assert_eq!(err.message, "Transport");
        assert_eq!(failures.len(), 1);
    }

    #[test]
    fn does_not_retry_other_failures() {
        let mut failures = Vec::new();
        let err = retry(
            || -> Result<(), RetryError> {
                failures.push("attempt");
                Err(RetryError::new("invalid response"))
            },
            RetryOptions::default(),
        )
        .expect_err("other failure must not retry");
        assert_eq!(err.message, "invalid response");
        assert_eq!(failures.len(), 1);
    }

    #[test]
    fn uses_a_caller_owned_retry_condition() {
        let mut failures = Vec::new();
        let err = retry(
            || -> Result<(), RetryError> {
                failures.push("attempt");
                Err(RetryError::new("retry me"))
            },
            RetryOptions {
                attempts: 2,
                delay_ms: 0,
                retry_if: Some(Box::new(|_| true)),
                ..RetryOptions::default()
            },
        )
        .expect_err("should exhaust custom retries");
        assert_eq!(err.message, "retry me");
        assert_eq!(failures.len(), 2);
    }
}
