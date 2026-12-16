//! Local `redcode serve --service` detached launcher & readiness probe for `redcode-desktop`.

use redcode_client::{Endpoint, RedcodeClient, discover_local_service};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const DETACHED_PROCESS: u32 = 0x0000_0008;

/// Resolves the `redcode` CLI executable in priority order:
/// 1. `REDCODE_DESKTOP_CLI` or `REDCODE_BIN` environment variable
/// 2. Sibling `redcode.exe` / `redcode` next to or one folder above the current desktop executable
/// 3. First matching executable on `PATH`
fn resolve_daemon_binary() -> Result<PathBuf, String> {
    for var in ["REDCODE_DESKTOP_CLI", "REDCODE_BIN"] {
        if let Ok(bin) = std::env::var(var) {
            let trimmed = bin.trim();
            if !trimmed.is_empty() {
                return Ok(PathBuf::from(trimmed));
            }
        }
    }

    let names: &[&str] = if cfg!(windows) {
        &["redcode.exe", "redcode"]
    } else {
        &["redcode"]
    };

    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let bundle = dir.ancestors().nth(3).filter(|p| p.ends_with("desktop-native"));
        for d in [Some(dir), dir.parent(), bundle.and_then(|p| p.parent())].into_iter().flatten() {
            for name in names {
                let sibling = d.join(name);
                if sibling.is_file() {
                    return Ok(sibling);
                }
            }
        }
    }

    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in names {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Ok(candidate);
                }
            }
        }
    }

    Err(
        "Could not locate the `redcode` binary. Set REDCODE_BIN, place `redcode` next to the desktop executable, or add it to PATH."
            .to_owned(),
    )
}

fn spawn_local_daemon_child() -> Result<Child, String> {
    let binary = resolve_daemon_binary()?;
    let mut cmd = Command::new(&binary);
    cmd.args(["service", "start"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS);
    }
    if let Ok(child) = cmd.spawn() {
        return Ok(child);
    }
    let mut fallback = Command::new(&binary);
    fallback
        .args(["serve", "--service"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        fallback.creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS);
    }
    fallback.spawn().map_err(|err| {
        format!(
            "Could not launch `{}` (`service start` / `serve --service`): {err}",
            binary.display()
        )
    })
}

/// Stops the local Redcode background service via `redcode service stop`.
pub async fn stop_local_daemon() -> Result<(), String> {
    let binary = resolve_daemon_binary()?;
    tokio::task::spawn_blocking(move || {
        let mut cmd = Command::new(&binary);
        cmd.args(["service", "stop"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let status = cmd
            .status()
            .map_err(|err| format!("Failed to invoke `redcode service stop`: {err}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("`redcode service stop` exited with {status}"))
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Fires `redcode service stop` detached so app exit never blocks the UI thread.
#[cfg(not(test))]
pub fn stop_local_daemon_detached() {
    if let Ok(binary) = resolve_daemon_binary() {
        let mut cmd = Command::new(&binary);
        cmd.args(["service", "stop"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            cmd.creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS);
        }
        let _ = cmd.spawn();
    }
}

/// Spawns `redcode serve --service` in the background (detached from the GPUI desktop process).
#[allow(dead_code)]
pub fn spawn_local_daemon() -> Result<(), String> {
    spawn_local_daemon_child().map(|_| ())
}

async fn probe_local_daemon() -> Option<Endpoint> {
    let (_, reg) = discover_local_service()?;
    let candidate = Endpoint::from_registration(&reg);
    if !crate::app_actions::is_local_endpoint_url(&candidate.url) {
        return None;
    }
    let client = RedcodeClient::new(candidate.clone());
    if matches!(tokio::time::timeout(Duration::from_secs(4), client.server_info()).await, Ok(Ok(_))) {
        Some(candidate)
    } else {
        None
    }
}

/// Spawns the local daemon and polls `service.json` + `/api/info` until ready or `timeout` elapses.
pub async fn start_and_wait_local_daemon(timeout: Duration) -> Result<Endpoint, String> {
    if let Some(ready) = probe_local_daemon().await {
        return Ok(ready);
    }
    wait_for_service(Some(spawn_local_daemon_child()?), timeout).await
}

/// The CLI can exit before its detached service accepts authenticated requests.
/// Re-read the registration on every probe so a port change is picked up.
pub async fn wait_for_service(mut child: Option<Child>, timeout: Duration) -> Result<Endpoint, String> {
    let deadline = Instant::now() + timeout;
    let mut pause = Duration::from_millis(100);
    let mut failure = None;
    while Instant::now() < deadline {
        if let Some(process) = &mut child
            && let Some(status) = process.try_wait().map_err(|err| err.to_string())?
        {
            if !status.success() {
                failure = Some(format!("Redcode service launcher exited with {status}."));
            }
            child = None;
        }
        if let Some(ready) = probe_local_daemon().await {
            return Ok(ready);
        }
        if let Some(message) = failure {
            return Err(message);
        }
        tokio::time::sleep(pause.min(deadline.saturating_duration_since(Instant::now()))).await;
        pause = (pause * 2).min(Duration::from_millis(750));
    }
    Err("Timed out waiting for the registered Redcode service.".into())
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
