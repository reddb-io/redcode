//! 1:1 port of `packages/gui-extensions/src/wsl/runtime.ts`.

use super::contract::{WslDistroProbe, WslInstalledDistro, WslOnlineDistro, WslRuntimeCheck};
use super::remote_cli::{
    InstallScriptInput, discover_script, install_script, parse_version, version_script,
};
use crate::gui_extensions::sdk::core::{AbortSignal, ParamValue, Params};
use regex::Regex;
use std::future::Future;
use std::io::Read;
use std::path::PathBuf;
use std::pin::Pin;
use std::process::{Command, Stdio};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type TranslateFn = Arc<dyn Fn(&str, Option<&Params>) -> String + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WslCommandStream {
    Stdout,
    Stderr,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WslCommandLine {
    pub stream: WslCommandStream,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WslCommandResult {
    pub code: Option<i32>,
    pub signal: Option<String>,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Clone, Debug, Default)]
pub struct RunWslOptions {
    pub signal: Option<AbortSignal>,
    /// Ceiling on how long we wait for the child process to exit. When the
    /// LXSS service or a specific distro wedges (e.g. Ubuntu-24.04 with a
    /// pending first-run prompt), `wsl.exe` never returns and any command
    /// that doesn't specify a timeout hangs the entire startup flow. Default
    /// is 20s - enough for slow cold-starts, short enough to fail fast on
    /// a wedge. Callers can override for longer-running jobs.
    pub timeout_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WslCliBuild {
    pub version: String,
    pub binary: Option<String>,
}

const DEFAULT_WSL_TIMEOUT_MS: u64 = 20_000;
const DEFAULT_WSL_INSTALL_TIMEOUT_MS: u64 = 15 * 60_000;

pub fn wsl_args(args: &[String], distro: Option<&str>, user: Option<&str>) -> Vec<String> {
    // `--` hands the command line to the distro's default shell, which expands `$VAR` and `$(...)`
    // inside our inline scripts before `sh -lc` ever runs them. `--exec` runs the command directly.
    let mut out = Vec::with_capacity(args.len() + 5);
    if let Some(d) = distro.filter(|s| !s.is_empty()) {
        out.push("-d".to_owned());
        out.push(d.to_owned());
    }
    if let Some(u) = user.filter(|s| !s.is_empty()) {
        out.push("--user".to_owned());
        out.push(u.to_owned());
    }
    out.push("--exec".to_owned());
    out.extend(args.iter().cloned());
    out
}

pub fn wsl_cli_install_command(cli: &WslCliBuild) -> Result<String, String> {
    let binary = cli
        .binary
        .as_deref()
        .filter(|b| !b.is_empty())
        .map(|b| format!("\"$(wslpath -a {})\"", shell_escape(b)));

    install_script(&InstallScriptInput {
        version: cli.version.clone(),
        binary,
    })
}

pub fn summarize(value: &str) -> String {
    value
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line).trim())
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn shell_escape(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\"'\"'"))
}

pub trait WslRuntimeOps: Send + Sync {
    fn run_wsl_sh(
        &self,
        script: &str,
        distro: Option<&str>,
        opts: Option<RunWslOptions>,
    ) -> BoxFuture<Result<WslCommandResult, String>>;

    fn probe_runtime(&self, opts: Option<RunWslOptions>) -> BoxFuture<WslRuntimeCheck>;

    fn list_installed(
        &self,
        opts: Option<RunWslOptions>,
    ) -> BoxFuture<Result<Vec<WslInstalledDistro>, String>>;

    fn list_online(
        &self,
        opts: Option<RunWslOptions>,
    ) -> BoxFuture<Result<Vec<WslOnlineDistro>, String>>;

    fn install_runtime_elevated(
        &self,
        opts: Option<RunWslOptions>,
    ) -> BoxFuture<Result<(), String>>;

    fn install_distro(
        &self,
        distro: &str,
        opts: Option<RunWslOptions>,
    ) -> BoxFuture<Result<(), String>>;

    fn install_cli(
        &self,
        distro: &str,
        cli: &WslCliBuild,
        opts: Option<RunWslOptions>,
    ) -> BoxFuture<Result<(), String>>;

    fn probe_distro(
        &self,
        name: &str,
        opts: Option<RunWslOptions>,
    ) -> BoxFuture<Result<WslDistroProbe, String>>;

    fn resolve_cli(
        &self,
        distro: &str,
        opts: Option<RunWslOptions>,
    ) -> BoxFuture<Result<Option<String>, String>>;

    fn read_cli_version(
        &self,
        command: &str,
        distro: &str,
        opts: Option<RunWslOptions>,
    ) -> BoxFuture<Result<Option<String>, String>>;
}

#[derive(Clone)]
pub struct WslRuntime {
    t: TranslateFn,
}

/// WSL commands; `t` resolves the extension's copy for errors the user sees.
pub fn create_wsl_runtime(t: TranslateFn) -> WslRuntime {
    WslRuntime { t }
}

impl WslRuntime {
    fn translate(&self, key: &str, params: Option<&Params>) -> String {
        (self.t)(key, params)
    }

    async fn run_command(
        &self,
        command: String,
        args: Vec<String>,
        opts: RunWslOptions,
        default_timeout_ms: u64,
    ) -> Result<WslCommandResult, String> {
        let timeout_ms = opts.timeout_ms.unwrap_or(default_timeout_ms);
        let signal = opts.signal;
        let t = Arc::clone(&self.t);

        tokio::task::spawn_blocking(move || {
            run_command_blocking(&command, &args, timeout_ms, signal.as_ref(), &t)
        })
        .await
        .map_err(|err| err.to_string())?
    }

    async fn run_wsl(
        &self,
        args: Vec<String>,
        opts: Option<RunWslOptions>,
    ) -> Result<WslCommandResult, String> {
        self.run_command(
            "wsl".to_owned(),
            args,
            opts.unwrap_or_default(),
            DEFAULT_WSL_TIMEOUT_MS,
        )
        .await
    }

    async fn run_powershell(
        &self,
        command: String,
        opts: Option<RunWslOptions>,
    ) -> Result<WslCommandResult, String> {
        self.run_command(
            "powershell.exe".to_owned(),
            vec![
                "-NoProfile".to_owned(),
                "-NonInteractive".to_owned(),
                "-ExecutionPolicy".to_owned(),
                "Bypass".to_owned(),
                "-Command".to_owned(),
                command,
            ],
            opts.unwrap_or_default(),
            DEFAULT_WSL_TIMEOUT_MS,
        )
        .await
    }

    async fn run_interactive_command(
        &self,
        command: String,
        args: Vec<String>,
        opts: Option<RunWslOptions>,
        default_timeout_ms: u64,
    ) -> Result<WslCommandResult, String> {
        self.run_command(
            command,
            args,
            opts.unwrap_or_default(),
            default_timeout_ms,
        )
        .await
    }

    async fn run_wsl_in_distro(
        &self,
        args: &[String],
        distro: Option<&str>,
        opts: Option<RunWslOptions>,
    ) -> Result<WslCommandResult, String> {
        self.run_wsl(wsl_args(args, distro, None), opts).await
    }

    pub async fn run_wsl_sh(
        &self,
        script: &str,
        distro: Option<&str>,
        opts: Option<RunWslOptions>,
    ) -> Result<WslCommandResult, String> {
        self.run_wsl_in_distro(
            &["sh".to_owned(), "-lc".to_owned(), script.to_owned()],
            distro,
            opts,
        )
        .await
    }

    pub async fn probe_runtime(&self, opts: Option<RunWslOptions>) -> WslRuntimeCheck {
        let version = match self.run_wsl(vec!["--version".to_owned()], opts).await {
            Ok(result) => result,
            Err(error) => WslCommandResult {
                code: Some(1),
                signal: None,
                stdout: String::new(),
                stderr: error,
            },
        };

        if version.code != Some(0) {
            let detail = summarize(if version.stderr.is_empty() {
                &version.stdout
            } else {
                &version.stderr
            });
            return WslRuntimeCheck {
                available: false,
                version: None,
                error: Some(if detail.is_empty() {
                    self.translate("error.unavailable", None)
                } else {
                    detail
                }),
            };
        }

        WslRuntimeCheck {
            available: true,
            version: first_line(&version.stdout),
            error: None,
        }
    }

    pub async fn list_installed(
        &self,
        opts: Option<RunWslOptions>,
    ) -> Result<Vec<WslInstalledDistro>, String> {
        let result = self
            .run_wsl(vec!["--list".to_owned(), "--verbose".to_owned()], opts)
            .await?;

        if result.code != Some(0) {
            return Err(non_zero_message(
                &result,
                &self.translate("error.listInstalled", None),
            ));
        }

        Ok(parse_installed_distros(&result.stdout))
    }

    pub async fn list_online(
        &self,
        opts: Option<RunWslOptions>,
    ) -> Result<Vec<WslOnlineDistro>, String> {
        let result = self
            .run_wsl(vec!["--list".to_owned(), "--online".to_owned()], opts)
            .await?;

        if result.code != Some(0) {
            return Err(non_zero_message(
                &result,
                &self.translate("error.listOnline", None),
            ));
        }

        Ok(parse_online_distros(&result.stdout))
    }

    pub async fn install_runtime_elevated(&self, opts: Option<RunWslOptions>) -> Result<(), String> {
        let script = [
            "$ErrorActionPreference = 'Stop'",
            "$process = Start-Process -FilePath 'wsl.exe' -Verb RunAs -ArgumentList @('--install','--no-distribution') -Wait -PassThru",
            "if ($null -ne $process.ExitCode) { exit $process.ExitCode }",
        ]
        .join("; ");

        let result = self
            .run_powershell(script, Some(with_timeout(opts, DEFAULT_WSL_INSTALL_TIMEOUT_MS)))
            .await?;
        require_success(&result, &self.translate("error.installWsl", None))
    }

    pub async fn install_distro(
        &self,
        distro: &str,
        opts: Option<RunWslOptions>,
    ) -> Result<(), String> {
        let result = self
            .run_interactive_command(
                system32("wsl.exe"),
                vec![
                    "--install".to_owned(),
                    "-d".to_owned(),
                    distro.to_owned(),
                    "--web-download".to_owned(),
                    "--no-launch".to_owned(),
                ],
                Some(with_timeout(opts, DEFAULT_WSL_INSTALL_TIMEOUT_MS)),
                DEFAULT_WSL_INSTALL_TIMEOUT_MS,
            )
            .await?;

        let mut params = Params::new();
        params.insert("distro".to_owned(), ParamValue::from(distro));
        require_success(
            &result,
            &self.translate("error.installDistro", Some(&params)),
        )
    }

    pub async fn install_cli(
        &self,
        distro: &str,
        cli: &WslCliBuild,
        opts: Option<RunWslOptions>,
    ) -> Result<(), String> {
        let install_cmd = wsl_cli_install_command(cli)?;
        let result = self
            .run_interactive_command(
                system32("wsl.exe"),
                wsl_args(
                    &["bash".to_owned(), "-lc".to_owned(), install_cmd],
                    Some(distro),
                    None,
                ),
                Some(with_timeout(opts, DEFAULT_WSL_INSTALL_TIMEOUT_MS)),
                DEFAULT_WSL_INSTALL_TIMEOUT_MS,
            )
            .await?;

        require_success(&result, &self.translate("error.installOpencode", None))
    }

    pub async fn probe_distro(
        &self,
        name: &str,
        opts: Option<RunWslOptions>,
    ) -> Result<WslDistroProbe, String> {
        let executable = match self
            .run_wsl_in_distro(&["/bin/true".to_owned()], Some(name), opts.clone())
            .await
        {
            Ok(result) => result,
            Err(error) => WslCommandResult {
                code: Some(1),
                signal: None,
                stdout: String::new(),
                stderr: error,
            },
        };

        if executable.code != Some(0) {
            return Ok(WslDistroProbe {
                name: name.to_owned(),
                can_execute: false,
                has_bash: false,
                has_curl: false,
                error: Some(non_zero_message(
                    &executable,
                    &self.translate("error.executeDistro", None),
                )),
            });
        }

        let (bash, curl) = tokio::join!(
            self.run_wsl_sh(
                "command -v bash >/dev/null && printf yes || printf no",
                Some(name),
                opts.clone(),
            ),
            self.run_wsl_sh(
                "command -v curl >/dev/null && printf yes || printf no",
                Some(name),
                opts,
            ),
        );
        let bash = bash?;
        let curl = curl?;

        Ok(WslDistroProbe {
            name: name.to_owned(),
            can_execute: true,
            has_bash: bash.code == Some(0) && summarize(&bash.stdout) == "yes",
            has_curl: curl.code == Some(0) && summarize(&curl.stdout) == "yes",
            error: None,
        })
    }

    pub async fn resolve_cli(
        &self,
        distro: &str,
        opts: Option<RunWslOptions>,
    ) -> Result<Option<String>, String> {
        let output = self.run_wsl_sh(&discover_script(), Some(distro), opts).await?;
        Ok(first_line(&output.stdout))
    }

    pub async fn read_cli_version(
        &self,
        command: &str,
        distro: &str,
        opts: Option<RunWslOptions>,
    ) -> Result<Option<String>, String> {
        let result = self
            .run_wsl_sh(&version_script(&shell_escape(command)), Some(distro), opts)
            .await?;
        parse_version(&result.stdout)
    }
}

impl WslRuntimeOps for WslRuntime {
    fn run_wsl_sh(
        &self,
        script: &str,
        distro: Option<&str>,
        opts: Option<RunWslOptions>,
    ) -> BoxFuture<Result<WslCommandResult, String>> {
        let this = self.clone();
        let script = script.to_owned();
        let distro = distro.map(str::to_owned);
        Box::pin(async move { this.run_wsl_sh(&script, distro.as_deref(), opts).await })
    }

    fn probe_runtime(&self, opts: Option<RunWslOptions>) -> BoxFuture<WslRuntimeCheck> {
        let this = self.clone();
        Box::pin(async move { this.probe_runtime(opts).await })
    }

    fn list_installed(
        &self,
        opts: Option<RunWslOptions>,
    ) -> BoxFuture<Result<Vec<WslInstalledDistro>, String>> {
        let this = self.clone();
        Box::pin(async move { this.list_installed(opts).await })
    }

    fn list_online(
        &self,
        opts: Option<RunWslOptions>,
    ) -> BoxFuture<Result<Vec<WslOnlineDistro>, String>> {
        let this = self.clone();
        Box::pin(async move { this.list_online(opts).await })
    }

    fn install_runtime_elevated(
        &self,
        opts: Option<RunWslOptions>,
    ) -> BoxFuture<Result<(), String>> {
        let this = self.clone();
        Box::pin(async move { this.install_runtime_elevated(opts).await })
    }

    fn install_distro(
        &self,
        distro: &str,
        opts: Option<RunWslOptions>,
    ) -> BoxFuture<Result<(), String>> {
        let this = self.clone();
        let distro = distro.to_owned();
        Box::pin(async move { this.install_distro(&distro, opts).await })
    }

    fn install_cli(
        &self,
        distro: &str,
        cli: &WslCliBuild,
        opts: Option<RunWslOptions>,
    ) -> BoxFuture<Result<(), String>> {
        let this = self.clone();
        let distro = distro.to_owned();
        let cli = cli.clone();
        Box::pin(async move { this.install_cli(&distro, &cli, opts).await })
    }

    fn probe_distro(
        &self,
        name: &str,
        opts: Option<RunWslOptions>,
    ) -> BoxFuture<Result<WslDistroProbe, String>> {
        let this = self.clone();
        let name = name.to_owned();
        Box::pin(async move { this.probe_distro(&name, opts).await })
    }

    fn resolve_cli(
        &self,
        distro: &str,
        opts: Option<RunWslOptions>,
    ) -> BoxFuture<Result<Option<String>, String>> {
        let this = self.clone();
        let distro = distro.to_owned();
        Box::pin(async move { this.resolve_cli(&distro, opts).await })
    }

    fn read_cli_version(
        &self,
        command: &str,
        distro: &str,
        opts: Option<RunWslOptions>,
    ) -> BoxFuture<Result<Option<String>, String>> {
        let this = self.clone();
        let command = command.to_owned();
        let distro = distro.to_owned();
        Box::pin(async move { this.read_cli_version(&command, &distro, opts).await })
    }
}

fn run_command_blocking(
    command: &str,
    args: &[String],
    timeout_ms: u64,
    signal: Option<&AbortSignal>,
    t: &TranslateFn,
) -> Result<WslCommandResult, String> {
    if signal.is_some_and(AbortSignal::is_aborted) {
        return Err("Aborted".to_owned());
    }

    let mut cmd = Command::new(command);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd.spawn().map_err(|err| err.to_string())?;

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let stdout_reader = thread::spawn(move || read_all_bytes(stdout_pipe));
    let stderr_reader = thread::spawn(move || read_all_bytes(stderr_pipe));

    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    let status = loop {
        if signal.is_some_and(AbortSignal::is_aborted) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stdout_reader.join();
            let _ = stderr_reader.join();
            return Err("Aborted".to_owned());
        }

        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = stdout_reader.join();
                    let _ = stderr_reader.join();
                    let mut params = Params::new();
                    params.insert("command".to_owned(), ParamValue::from(command));
                    params.insert("args".to_owned(), ParamValue::from(args.join(" ")));
                    params.insert("timeout".to_owned(), ParamValue::from(timeout_ms as f64));
                    return Err(t("error.commandTimeout", Some(&params)));
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(err.to_string());
            }
        }
    };

    let stdout_bytes = stdout_reader.join().unwrap_or_default();
    let stderr_bytes = stderr_reader.join().unwrap_or_default();

    Ok(WslCommandResult {
        code: status.code(),
        signal: None,
        stdout: decode_output(&stdout_bytes),
        stderr: decode_output(&stderr_bytes),
    })
}

fn read_all_bytes<R: Read>(reader: Option<R>) -> Vec<u8> {
    let Some(mut reader) = reader else {
        return Vec::new();
    };
    let mut bytes = Vec::new();
    let _ = reader.read_to_end(&mut bytes);
    bytes
}

fn require_success(result: &WslCommandResult, fallback: &str) -> Result<(), String> {
    if result.code == Some(0) {
        Ok(())
    } else {
        Err(non_zero_message(result, fallback))
    }
}

fn non_zero_message(result: &WslCommandResult, fallback: &str) -> String {
    let source = if result.stderr.is_empty() {
        &result.stdout
    } else {
        &result.stderr
    };
    let summary = summarize(source);
    if summary.is_empty() {
        fallback.to_owned()
    } else {
        summary
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OutputEncoding {
    Utf8,
    Utf16Le,
}

fn detect_output_encoding(chunk: &[u8]) -> OutputEncoding {
    if chunk.len() >= 2 && chunk[0] == 0xff && chunk[1] == 0xfe {
        return OutputEncoding::Utf16Le;
    }
    let pairs = chunk.len() / 2;
    if pairs < 2 {
        return OutputEncoding::Utf8;
    }
    let odd_zeroes = (0..pairs).filter(|&i| chunk[i * 2 + 1] == 0).count();
    let even_zeroes = (0..pairs).filter(|&i| chunk[i * 2] == 0).count();

    if odd_zeroes >= pairs.div_ceil(3) && even_zeroes * 2 <= odd_zeroes {
        OutputEncoding::Utf16Le
    } else {
        OutputEncoding::Utf8
    }
}

fn decode_output(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    match detect_output_encoding(bytes) {
        OutputEncoding::Utf16Le => {
            let data = if bytes.len() >= 2 && bytes[0] == 0xff && bytes[1] == 0xfe {
                &bytes[2..]
            } else {
                bytes
            };
            let units: Vec<u16> = data
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes(*pair))
                .collect();
            String::from_utf16_lossy(&units)
        }
        OutputEncoding::Utf8 => String::from_utf8_lossy(bytes).into_owned(),
    }
}

fn installed_distro_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(r"^\s*(\*)?\s*(.*?)\s{2,}\S+\s+(\d+)\s*$")
            .expect("valid installed distro regex")
    })
}

fn online_distro_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(r"^([A-Za-z0-9._-]+)\s{2,}(.+)$").expect("valid online distro regex")
    })
}

pub fn parse_installed_distros(output: &str) -> Vec<WslInstalledDistro> {
    let re = installed_distro_regex();
    output
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .filter_map(|line| {
            if line.trim().is_empty() {
                return None;
            }
            let captures = re.captures(line)?;
            let marker = captures.get(1).map(|m| m.as_str());
            let name = captures.get(2)?.as_str();
            let version_str = captures.get(3)?.as_str();
            let trimmed_name = name.trim();
            if trimmed_name.is_empty() || trimmed_name.eq_ignore_ascii_case("name") {
                return None;
            }
            Some(WslInstalledDistro {
                name: trimmed_name.to_owned(),
                version: version_str.parse::<i32>().ok(),
                is_default: marker == Some("*"),
            })
        })
        .collect()
}

pub fn parse_online_distros(output: &str) -> Vec<WslOnlineDistro> {
    let re = online_distro_regex();
    output
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line).trim())
        .filter_map(|trimmed| {
            if trimmed.is_empty() {
                return None;
            }
            let captures = re.captures(trimmed)?;
            let name = captures.get(1)?.as_str();
            let label = captures.get(2)?.as_str();
            if name.eq_ignore_ascii_case("name") {
                return None;
            }
            Some(WslOnlineDistro {
                name: name.to_owned(),
                label: label.trim().to_owned(),
            })
        })
        .collect()
}

fn first_line(value: &str) -> Option<String> {
    value
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line).trim())
        .find(|line| !line.is_empty())
        .map(str::to_owned)
}

fn system32(command: &str) -> String {
    let root = std::env::var("SystemRoot")
        .ok()
        .or_else(|| std::env::var("windir").ok());
    let Some(root) = root else {
        return command.to_owned();
    };
    let resolved = PathBuf::from(root).join("System32").join(command);
    if resolved.exists() {
        resolved.to_string_lossy().into_owned()
    } else {
        command.to_owned()
    }
}

fn with_timeout(opts: Option<RunWslOptions>, timeout_ms: u64) -> RunWslOptions {
    let opts = opts.unwrap_or_default();
    RunWslOptions {
        signal: opts.signal,
        timeout_ms: Some(opts.timeout_ms.unwrap_or(timeout_ms)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wsl_args_bypasses_the_distro_default_shell() {
        assert_eq!(
            wsl_args(
                &[
                    "sh".to_owned(),
                    "-lc".to_owned(),
                    "printf \"%s\\n\" \"$HOME\"".to_owned(),
                ],
                Some("Debian"),
                None,
            ),
            vec![
                "-d",
                "Debian",
                "--exec",
                "sh",
                "-lc",
                "printf \"%s\\n\" \"$HOME\"",
            ]
        );
        assert_eq!(
            wsl_args(
                &["bash".to_owned(), "-se".to_owned()],
                Some("Debian"),
                Some("root"),
            ),
            vec!["-d", "Debian", "--user", "root", "--exec", "bash", "-se"]
        );
    }

    fn script_test_distro(items: Vec<WslInstalledDistro>) -> Option<String> {
        items
            .into_iter()
            .filter(|item| !super::super::model::is_hidden_distro(&item.name))
            .max_by_key(|item| item.is_default)
            .map(|item| item.name)
    }

    #[test]
    fn script_test_uses_a_user_distro_even_when_docker_is_default() {
        let mut items = parse_installed_distros(
            "  NAME  STATE  VERSION\n* docker-desktop  Stopped  2\n  docker-desktop-data  Stopped  2",
        );
        assert_eq!(items.len(), 2);
        assert_eq!(script_test_distro(items.clone()), None);
        items.extend(parse_installed_distros("  NAME  STATE  VERSION\n  Ubuntu  Running  2"));
        assert_eq!(script_test_distro(items).as_deref(), Some("Ubuntu"));
    }

    // Exercise the real wsl.exe argv path: with `--`, WSL routes the command line through the distro's
    // default shell, which expands `$cli` to "" before `sh` runs the script (#48640).
    #[tokio::test]
    async fn inline_scripts_keep_their_own_variable_expansion_inside_wsl() {
        if !cfg!(windows) {
            return;
        }
        let runtime = create_wsl_runtime(Arc::new(|key, _| key.to_owned()));
        if !runtime.probe_runtime(None).await.available {
            return;
        }
        let installed = runtime.list_installed(None).await.expect("list WSL distributions");
        let Some(distro) = script_test_distro(installed) else {
            eprintln!("No user WSL distribution installed for the shell integration test");
            return;
        };

        let result = runtime
            .run_wsl_sh(
                "cli=\"from-script\"\nprintf \"%s\\n\" \"$cli\"",
                Some(&distro),
                Some(RunWslOptions {
                    signal: None,
                    timeout_ms: Some(30_000),
                }),
            )
            .await
            .expect("run_wsl_sh should succeed");
        assert_eq!(result.code, Some(0));
        assert_eq!(result.stdout.trim(), "from-script");
    }
}
