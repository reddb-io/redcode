//! 1:1 port of `packages/gui-extensions/src/ssh/command.ts`.

use super::remote_cli::{Failure as RemoteCliFailure, FailureCode as RemoteCliFailureCode};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::io::{self, Read, Write};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const STDOUT_TAIL_LIMIT: usize = 1_048_576;
const STDERR_TAIL_LIMIT: usize = 16_384;
const DEFAULT_SSH_TIMEOUT_MS: u64 = 600_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SshFailureCode {
    Input,
    Connection,
    Platform,
    Version,
    Install,
    Service,
    Unpublished,
    SshMissing,
}

impl SshFailureCode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::Connection => "connection",
            Self::Platform => "platform",
            Self::Version => "version",
            Self::Install => "install",
            Self::Service => "service",
            Self::Unpublished => "unpublished",
            Self::SshMissing => "ssh-missing",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlatformSystemError {
    pub tag: String,
    pub module: String,
    pub method: String,
    pub path_or_descriptor: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SshFailureCause {
    RemoteCli(RemoteCliFailure),
    PlatformError(PlatformSystemError),
    Ssh(SshFailure),
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SshFailure {
    pub code: SshFailureCode,
    pub detail: String,
}

impl SshFailure {
    pub fn new(code: SshFailureCode, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
        }
    }

    pub fn with_code(code: SshFailureCode) -> Self {
        Self {
            code,
            detail: String::new(),
        }
    }

    pub fn message(&self) -> &str {
        &self.detail
    }

    pub fn from_cause(cause: SshFailureCause) -> Self {
        match cause {
            SshFailureCause::RemoteCli(err) => err.into(),
            SshFailureCause::PlatformError(err) => {
                if err.tag == "NotFound" && err.method == "spawn" {
                    Self::new(SshFailureCode::SshMissing, err.message)
                } else {
                    Self::new(SshFailureCode::Connection, err.message)
                }
            }
            SshFailureCause::Ssh(err) => err,
            SshFailureCause::Other(message) => Self::new(SshFailureCode::Connection, message),
        }
    }

    pub fn from_io_spawn_error(err: &io::Error) -> Self {
        if err.kind() == io::ErrorKind::NotFound {
            Self::new(SshFailureCode::SshMissing, err.to_string())
        } else {
            Self::new(SshFailureCode::Connection, err.to_string())
        }
    }
}

impl From<RemoteCliFailure> for SshFailure {
    fn from(value: RemoteCliFailure) -> Self {
        let code = match value.code {
            RemoteCliFailureCode::Platform => SshFailureCode::Platform,
            RemoteCliFailureCode::Version => SshFailureCode::Version,
            RemoteCliFailureCode::Install => SshFailureCode::Install,
        };
        Self::new(code, value.detail)
    }
}

impl fmt::Display for SshFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.detail)
    }
}

impl std::error::Error for SshFailure {}

pub fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedSshTarget {
    pub host: String,
    pub args: Vec<String>,
}

const ALLOWED_SSH_OPTIONS: &[&str] = &[
    "hostname",
    "user",
    "port",
    "identityfile",
    "identityagent",
    "identitiesonly",
    "proxyjump",
    "proxycommand",
    "connecttimeout",
    "addressfamily",
];

pub fn parse_target(input: &str) -> Result<ParsedSshTarget, SshFailure> {
    let mut tokens: VecDeque<String> = VecDeque::new();
    let mut word = String::new();
    let mut active_quote: Option<char> = None;
    let mut started = false;

    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];

        if matches!(c, '\n' | '\r' | '\0') {
            return Err(SshFailure::with_code(SshFailureCode::Input));
        }

        if c == '\\' && active_quote != Some('\'') && i + 1 < chars.len() {
            let next = chars[i + 1];
            if next.is_whitespace() || matches!(next, '\\' | '"' | '\'') {
                i += 1;
                word.push(chars[i]);
                started = true;
                i += 1;
                continue;
            }
        }

        if let Some(q) = active_quote {
            if c == q {
                active_quote = None;
            } else {
                word.push(c);
            }
            i += 1;
            continue;
        }

        if matches!(c, '\'' | '"') {
            active_quote = Some(c);
            started = true;
            i += 1;
            continue;
        }

        if c.is_whitespace() {
            if started {
                tokens.push_back(std::mem::take(&mut word));
            }
            word.clear();
            started = false;
            i += 1;
            continue;
        }

        word.push(c);
        started = true;
        i += 1;
    }

    if active_quote.is_some() {
        return Err(SshFailure::with_code(SshFailureCode::Input));
    }

    if started {
        tokens.push_back(word);
    }

    if tokens.front().map(String::as_str) == Some("ssh") {
        tokens.pop_front();
    }

    let mut args: Vec<String> = Vec::new();

    while tokens.front().is_some_and(|token| token.starts_with('-')) {
        let token = tokens.pop_front().unwrap_or_default();

        if matches!(token.as_str(), "-4" | "-6" | "-C" | "-A" | "-a") {
            args.push(token);
            continue;
        }

        let Some(flag) = token.get(..2) else {
            return Err(SshFailure::with_code(SshFailureCode::Input));
        };

        if !matches!(flag, "-p" | "-l" | "-i" | "-F" | "-J" | "-o") {
            return Err(SshFailure::with_code(SshFailureCode::Input));
        }

        let value = if token.len() > 2 {
            Some(token[2..].to_owned())
        } else {
            tokens.pop_front()
        };

        let Some(value) = value else {
            return Err(SshFailure::with_code(SshFailureCode::Input));
        };

        if value.is_empty() || value.starts_with('-') {
            return Err(SshFailure::with_code(SshFailureCode::Input));
        }

        if flag == "-p" {
            let valid_port = value.bytes().all(|b| b.is_ascii_digit())
                && value
                    .parse::<u32>()
                    .is_ok_and(|port| (1..=65_535).contains(&port));
            if !valid_port {
                return Err(SshFailure::with_code(SshFailureCode::Input));
            }
        }

        if flag == "-o" {
            let option_key = value
                .split(|c: char| c == '=' || c.is_whitespace())
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            if !ALLOWED_SSH_OPTIONS.contains(&option_key.as_str()) {
                return Err(SshFailure::with_code(SshFailureCode::Input));
            }
        }

        args.push(flag.to_owned());
        args.push(value);
    }

    if tokens.len() != 1 {
        return Err(SshFailure::with_code(SshFailureCode::Input));
    }

    let host = tokens.pop_front().unwrap_or_default();
    let valid_host = !host.is_empty()
        && !host.starts_with('-')
        && host.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(b, b'_' | b'@' | b'.' | b':' | b'[' | b']' | b'%' | b'-')
        });

    if !valid_host {
        return Err(SshFailure::with_code(SshFailureCode::Input));
    }

    if let Some(at_index) = host.rfind('@')
        && host[..at_index].contains(':')
    {
        return Err(SshFailure::with_code(SshFailureCode::Input));
    }

    Ok(ParsedSshTarget { host, args })
}

pub const fn ssh_executable() -> &'static str {
    if cfg!(windows) { "ssh.exe" } else { "ssh" }
}

pub fn ssh_args(target: &ParsedSshTarget) -> Vec<String> {
    let mut args = vec![
        "-T".to_owned(),
        "-o".to_owned(),
        "ConnectTimeout=10".to_owned(),
        "-o".to_owned(),
        "ServerAliveInterval=15".to_owned(),
        "-o".to_owned(),
        "ServerAliveCountMax=3".to_owned(),
        "-o".to_owned(),
        "RemoteCommand=none".to_owned(),
        "-o".to_owned(),
        "RequestTTY=no".to_owned(),
        "-o".to_owned(),
        "PermitLocalCommand=no".to_owned(),
    ];
    args.extend(target.args.iter().cloned());
    args
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TunnelRemote {
    pub host: String,
    pub port: u16,
    pub windows: bool,
}

pub fn tunnel_args(
    target: &ParsedSshTarget,
    local_port: u16,
    remote: &TunnelRemote,
) -> Vec<String> {
    // A multiplexed `ssh -N` may exit after handing forwarding to its master.
    // Keep a session open on stdin instead; the scoped process owns that pipe.
    let mut args = vec![
        "-o".to_owned(),
        "ControlMaster=no".to_owned(),
        "-o".to_owned(),
        "ControlPersist=no".to_owned(),
    ];
    if remote.windows {
        args.push("-S".to_owned());
        args.push("none".to_owned());
        args.push("-N".to_owned());
    }
    args.extend(ssh_args(target));
    args.push("-o".to_owned());
    args.push("ExitOnForwardFailure=yes".to_owned());
    args.push("-L".to_owned());
    args.push(format!("127.0.0.1:{local_port}:{}:{}", remote.host, remote.port));
    args.push(target.host.clone());
    if !remote.windows {
        args.push("sh -c 'exec cat >/dev/null'".to_owned());
    }
    args
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunSshInput {
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub stdin: Option<Vec<u8>>,
    pub timeout_ms: Option<u64>,
}

pub async fn run_ssh(input: RunSshInput) -> Result<String, SshFailure> {
    tokio::task::spawn_blocking(move || run_ssh_blocking(input))
        .await
        .map_err(|err| SshFailure::new(SshFailureCode::Connection, err.to_string()))?
}

fn run_ssh_blocking(input: RunSshInput) -> Result<String, SshFailure> {
    let mut cmd = Command::new(ssh_executable());
    cmd.args(&input.args);
    cmd.envs(&input.env);
    cmd.stdin(if input.stdin.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    });
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());

    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd.spawn().map_err(|err| SshFailure::from_io_spawn_error(&err))?;

    let stdin_writer = match (input.stdin, child.stdin.take()) {
        (Some(bytes), Some(mut stdin)) => Some(thread::spawn(move || {
            let _ = stdin.write_all(&bytes);
            let _ = stdin.flush();
        })),
        _ => None,
    };

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();

    let stdout_reader = thread::spawn(move || read_tail(stdout_pipe, STDOUT_TAIL_LIMIT));
    let stderr_reader = thread::spawn(move || read_tail(stderr_pipe, STDERR_TAIL_LIMIT));

    let timeout = Duration::from_millis(input.timeout_ms.unwrap_or(DEFAULT_SSH_TIMEOUT_MS));
    let deadline = Instant::now() + timeout;

    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    if let Some(handle) = stdin_writer {
                        let _ = handle.join();
                    }
                    let _ = stdout_reader.join();
                    let _ = stderr_reader.join();
                    return Err(SshFailure::new(
                        SshFailureCode::Connection,
                        "SSH command timed out",
                    ));
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(SshFailure::new(SshFailureCode::Connection, err.to_string()));
            }
        }
    };

    if let Some(handle) = stdin_writer {
        let _ = handle.join();
    }
    let stdout = stdout_reader.join().unwrap_or_default();
    let stderr = stderr_reader.join().unwrap_or_default();

    let code = status.code();
    if code != Some(0) {
        return Err(SshFailure::new(
            SshFailureCode::Connection,
            command_failure_detail(code, &CommandOutput { stdout, stderr }),
        ));
    }

    Ok(stdout)
}

fn read_tail<R: Read>(reader: Option<R>, max_bytes: usize) -> String {
    let Some(mut reader) = reader else {
        return String::new();
    };
    let mut tail = String::new();
    let mut buf = [0u8; 8192];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let text = String::from_utf8_lossy(&buf[..n]);
                tail.push_str(&text);
                if tail.len() > max_bytes {
                    let mut cut = tail.len() - max_bytes;
                    while !tail.is_char_boundary(cut) {
                        cut += 1;
                    }
                    tail.drain(..cut);
                }
            }
            Err(_) => break,
        }
    }
    tail
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandOutput {
    pub stdout: String,
    pub stderr: String,
}

pub fn command_failure_detail(code: Option<i32>, output: &CommandOutput) -> String {
    // The CLI may report failures on stdout. Never include its private bootstrap
    // response in diagnostic text, even if shutdown fails after printing it.
    const BEGIN: &str = "OPENCODE_SSH_REGISTRATION_BEGIN";
    const END: &str = "OPENCODE_SSH_REGISTRATION_END";

    let mut cleaned = String::with_capacity(output.stdout.len());
    let mut rest = output.stdout.as_str();
    while let Some(start) = rest.find(BEGIN) {
        cleaned.push_str(&rest[..start]);
        let after = &rest[start + BEGIN.len()..];
        if let Some(end) = after.find(END) {
            rest = &after[end + END.len()..];
        } else {
            rest = "";
            break;
        }
    }
    cleaned.push_str(rest);

    let stderr = output.stderr.trim();
    let stdout = cleaned.trim();
    let parts: Vec<&str> = [stderr, stdout]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect();

    if parts.is_empty() {
        serde_json::json!({ "exitCode": code }).to_string()
    } else {
        parts.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::ssh::target::{ConnectionTargetInput, connection_target};

    #[test]
    fn structured_ssh_fields_preserve_windows_key_paths_and_existing_jump_hosts_without_a_shell() {
        let parsed = parse_target(&connection_target(&ConnectionTargetInput {
            target: "ssh -J gateway [2001:db8::1]".to_owned(),
            user: "filip".to_owned(),
            port: "2222".to_owned(),
            identity: "C:\\Users\\filip\\.ssh\\work's key".to_owned(),
        }))
        .expect("should parse structured target");

        assert_eq!(
            parsed,
            ParsedSshTarget {
                host: "[2001:db8::1]".to_owned(),
                args: vec![
                    "-l".to_owned(),
                    "filip".to_owned(),
                    "-p".to_owned(),
                    "2222".to_owned(),
                    "-o".to_owned(),
                    "IdentitiesOnly=yes".to_owned(),
                    "-i".to_owned(),
                    "C:\\Users\\filip\\.ssh\\work's key".to_owned(),
                    "-J".to_owned(),
                    "gateway".to_owned(),
                ],
            }
        );

        let injected = connection_target(&ConnectionTargetInput {
            target: "host".to_owned(),
            user: String::new(),
            port: "22 -L 1234:x:80".to_owned(),
            identity: String::new(),
        });
        assert!(parse_target(&injected).is_err());
    }

    #[test]
    fn classifies_a_missing_ssh_executable_from_the_platform_error() {
        let error = PlatformSystemError {
            tag: "NotFound".to_owned(),
            module: "ChildProcessSpawner".to_owned(),
            method: "spawn".to_owned(),
            path_or_descriptor: "ssh".to_owned(),
            message: "spawn ssh ENOENT".to_owned(),
        };

        assert_eq!(
            SshFailure::from_cause(SshFailureCause::PlatformError(error)).code,
            SshFailureCode::SshMissing
        );
    }

    #[test]
    fn forwarding_overrides_bootstrap_persistence_before_reusing_the_control_socket() {
        let args = tunnel_args(
            &ParsedSshTarget {
                host: "devbox".to_owned(),
                args: vec![
                    "-o".to_owned(),
                    "ControlMaster=auto".to_owned(),
                    "-o".to_owned(),
                    "ControlPersist=60".to_owned(),
                    "-o".to_owned(),
                    "ControlPath=/test/socket".to_owned(),
                ],
            },
            1234,
            &TunnelRemote {
                host: "127.0.0.1".to_owned(),
                port: 5678,
                windows: false,
            },
        );

        assert_eq!(
            &args[0..4],
            &["-o", "ControlMaster=no", "-o", "ControlPersist=no"][..]
        );
        assert!(args.iter().any(|arg| arg == "ControlPath=/test/socket"));
        assert_eq!(
            &args[args.len() - 4..],
            &[
                "-L",
                "127.0.0.1:1234:127.0.0.1:5678",
                "devbox",
                "sh -c 'exec cat >/dev/null'",
            ][..]
        );
    }

    #[test]
    fn retains_cli_stdout_failures_without_exposing_private_connection_details() {
        assert_eq!(
            command_failure_detail(
                Some(1),
                &CommandOutput {
                    stdout: "OPENCODE_SSH_REGISTRATION_BEGIN\n{\"password\":\"secret\"}\nOPENCODE_SSH_REGISTRATION_END\nFailed to read next file".to_owned(),
                    stderr: String::new(),
                },
            ),
            "Failed to read next file"
        );
        assert_eq!(
            command_failure_detail(
                Some(1),
                &CommandOutput {
                    stdout: "OPENCODE_SSH_REGISTRATION_BEGIN\n{\"password\":\"secret\"}".to_owned(),
                    stderr: "read interrupted".to_owned(),
                },
            ),
            "read interrupted"
        );
        assert_eq!(
            command_failure_detail(
                Some(255),
                &CommandOutput {
                    stdout: String::new(),
                    stderr: String::new(),
                },
            ),
            "{\"exitCode\":255}"
        );
    }

    #[test]
    fn windows_forwarding_keeps_an_independent_connection_without_requiring_a_unix_shell() {
        let args = tunnel_args(
            &ParsedSshTarget {
                host: "user@windows".to_owned(),
                args: vec![],
            },
            1234,
            &TunnelRemote {
                host: "127.0.0.1".to_owned(),
                port: 35555,
                windows: true,
            },
        );

        assert!(args.iter().any(|arg| arg == "-N"));
        assert_eq!(&args[4..7], &["-S", "none", "-N"][..]);
        assert_eq!(
            &args[args.len() - 3..],
            &["-L", "127.0.0.1:1234:127.0.0.1:35555", "user@windows"][..]
        );
    }

    #[test]
    fn preserves_aliases_and_connection_options_without_invoking_a_shell() {
        assert_eq!(
            parse_target("ssh -p 2222 -i \"~/.ssh/work key\" -J gateway user@devbox").unwrap(),
            ParsedSshTarget {
                host: "user@devbox".to_owned(),
                args: vec![
                    "-p".to_owned(),
                    "2222".to_owned(),
                    "-i".to_owned(),
                    "~/.ssh/work key".to_owned(),
                    "-J".to_owned(),
                    "gateway".to_owned(),
                ],
            }
        );
        assert_eq!(
            parse_target("devbox").unwrap(),
            ParsedSshTarget {
                host: "devbox".to_owned(),
                args: vec![],
            }
        );
        assert_eq!(parse_target("ssh user@[::1]").unwrap().host, "user@[::1]");
        assert!(
            ssh_args(&parse_target("devbox").unwrap())
                .iter()
                .any(|arg| arg == "PermitLocalCommand=no")
        );
    }

    #[test]
    fn rejects_remote_commands_shell_syntax_and_transport_overrides() {
        for input in [
            "",
            "ssh host whoami",
            "host;whoami",
            "ssh user:password@host",
            "ssh -t host",
            "ssh -o RemoteCommand=whoami host",
            "ssh -L 1234:x:80 host",
            "ssh -p 70000 host",
            "ssh -i \"key host",
            "host\nwhoami",
        ] {
            assert!(parse_target(input).is_err(), "expected error for {input:?}");
        }

        assert_eq!(quote("a'b"), "'a'\\''b'");
    }
}
