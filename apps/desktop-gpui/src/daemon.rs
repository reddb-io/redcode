//! Local `redcode serve --service` detached launcher & readiness probe for `redcode-desktop`.

use redcode_client::{Endpoint, RedcodeClient, discover_local_service};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const DETACHED_PROCESS: u32 = 0x0000_0008;

/// Spawns `redcode serve --service` in the background (detached from the GPUI desktop process).
pub fn spawn_local_daemon() -> Result<(), String> {
    let mut cmd = build_daemon_command();
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS);
    }
    cmd.spawn()
        .map(|_| ())
        .map_err(|err| format!("Could not launch `redcode serve --service`: {err}"))
}

fn build_daemon_command() -> Command {
    if let Ok(bin) = std::env::var("REDCODE_BIN")
        && !bin.trim().is_empty()
    {
        let mut cmd = Command::new(bin);
        cmd.args(["serve", "--service"]);
        return cmd;
    }

    #[cfg(windows)]
    {
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", "redcode", "serve", "--service"]);
        cmd
    }

    #[cfg(not(windows))]
    {
        let mut cmd = Command::new("redcode");
        cmd.args(["serve", "--service"]);
        cmd
    }
}

/// Spawns the local daemon and polls `service.json` + `/api/info` until ready or `timeout` elapses.
pub async fn start_and_wait_local_daemon(timeout: Duration) -> Result<Endpoint, String> {
    spawn_local_daemon()?;
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        let candidate = discover_local_service()
            .map(|(_, reg)| Endpoint::from_registration(&reg))
            .unwrap_or_else(|| Endpoint::new("http://127.0.0.1:35555", None));
        let client = RedcodeClient::new(candidate.clone());
        if client.server_info().await.is_ok() {
            return Ok(candidate);
        }
        tokio::time::sleep(Duration::from_millis(350)).await;
    }
    Err("Timed out waiting for `redcode serve --service` to become ready on :35555.".into())
}

/// Formats combined stdout/stderr text into bounded display lines for `data::TerminalSession`.
pub fn format_terminal_lines(output: &str, max_lines: usize) -> Vec<String> {
    let all: Vec<&str> = output.lines().collect();
    let start = all.len().saturating_sub(max_lines);
    all[start..].iter().map(|s| (*s).to_owned()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_tail_lines_within_terminal_cap() {
        let text = "line1\nline2\nline3\nline4\nline5";
        let lines = format_terminal_lines(text, 3);
        assert_eq!(lines, vec!["line3", "line4", "line5"]);
    }
}
