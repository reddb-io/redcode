//! 1:1 port of `packages/gui-extensions/src/ssh/bootstrap.ts`.

use super::command::{
    ParsedSshTarget, RunSshInput, SshFailure, SshFailureCode, quote, run_ssh, ssh_args,
};
use super::remote_cli::{
    self, BoxFuture, DiscoverCache, DiscoverOptions, HttpClient, InstallScriptInput, InstallSource,
};
use super::windows;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};
use url::Url;

// Use commands supported by released V2 CLIs. The registration is the service's
// complete private discovery contract; no remote Python/Node runtime is needed.
const REGISTRATION_SCRIPT: &str = r#"status=$("$cli" service status) || exit 0
if [ "$status" = stopped ]; then exit 0; fi
printf 'OPENCODE_SSH_STATUS=%s\n' "$status"
for file in "$HOME"/.red/code/state/service*.json; do
  if [ ! -f "$file" ]; then continue; fi
  printf 'OPENCODE_SSH_REGISTRATION_BEGIN\n'
  cat "$file"
  printf '\nOPENCODE_SSH_REGISTRATION_END\n'
done
"#;

pub fn discover_script() -> String {
    let discover = remote_cli::discover_script(&DiscoverOptions {
        from_path: true,
        cache: Some(DiscoverCache {
            directory: ".red/code/desktop-ssh".to_owned(),
            prefix: String::new(),
        }),
    });
    format!("set -eu\n{discover}\nif [ -z \"$cli\" ]; then exit 0; fi\n{REGISTRATION_SCRIPT}")
}

pub fn start_script(version: &str, replace: bool) -> Result<String, SshFailure> {
    let binary = binary_path(version)?;
    let verb = if replace { "restart" } else { "start" };
    Ok(format!(
        "set -eu\ncli=\"{binary}\"\n\"$cli\" service {verb}\n{REGISTRATION_SCRIPT}"
    ))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Registration {
    pub url: String,
    pub password: String,
    pub version: String,
    pub pid: i64,
}

fn registration_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(r"(?s)OPENCODE_SSH_REGISTRATION_BEGIN\r?\n(.*?)\r?\nOPENCODE_SSH_REGISTRATION_END")
            .expect("valid registration regex")
    })
}

pub fn parse_registration(output: &str) -> Option<Registration> {
    let status = output
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .rfind(|line| line.starts_with("OPENCODE_SSH_STATUS="))
        .map(|line| &line["OPENCODE_SSH_STATUS=".len()..])?;

    if status.is_empty() {
        return None;
    }

    for captures in registration_regex().captures_iter(output) {
        let Some(body) = captures.get(1) else {
            continue;
        };
        if let Ok(reg) = serde_json::from_str::<Registration>(body.as_str())
            && reg.pid > 0
            && reg.url == status
        {
            return Some(reg);
        }
    }

    None
}

pub fn binary_path(version: &str) -> Result<String, SshFailure> {
    let version = remote_cli::require_version(version)?;
    Ok(format!("$HOME/.red/code/desktop-ssh/{version}/redcode"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectionAddress {
    pub host: String,
    pub port: u16,
    pub password: String,
    pub windows: bool,
}

fn connection_address(
    address: &str,
    password: &str,
    is_windows: bool,
) -> Result<ConnectionAddress, SshFailure> {
    let url = Url::parse(address)
        .map_err(|err| SshFailure::new(SshFailureCode::Connection, err.to_string()))?;

    let host_str = url.host_str().unwrap_or("");
    if url.scheme() != "http"
        || !matches!(
            host_str,
            "127.0.0.1" | "localhost" | "0.0.0.0" | "[::]" | "[::1]"
        )
    {
        return Err(SshFailure::with_code(SshFailureCode::Service));
    }

    let host = if host_str == "[::1]" {
        "[::1]"
    } else {
        "127.0.0.1"
    };

    Ok(ConnectionAddress {
        host: host.to_owned(),
        port: url.port().unwrap_or(80),
        password: password.to_owned(),
        windows: is_windows,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BootstrapStage {
    Checking,
    Downloading,
    Uploading,
    Starting,
}

impl BootstrapStage {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Checking => "checking",
            Self::Downloading => "downloading",
            Self::Uploading => "uploading",
            Self::Starting => "starting",
        }
    }
}

pub type StageCallback = Arc<dyn Fn(BootstrapStage) -> BoxFuture<()> + Send + Sync>;

pub struct BootstrapInput {
    pub target: ParsedSshTarget,
    pub version: String,
    pub development: bool,
    pub env: BTreeMap<String, String>,
    pub replace: bool,
    pub stage: StageCallback,
}

pub trait SshRunner: Send + Sync {
    fn run(&self, input: RunSshInput) -> BoxFuture<Result<String, SshFailure>>;
}

pub struct DefaultSshRunner;

impl SshRunner for DefaultSshRunner {
    fn run(&self, input: RunSshInput) -> BoxFuture<Result<String, SshFailure>> {
        Box::pin(run_ssh(input))
    }
}

pub async fn bootstrap(
    input: BootstrapInput,
    http: &dyn HttpClient,
) -> Result<ConnectionAddress, SshFailure> {
    bootstrap_with_runner(input, &DefaultSshRunner, http).await
}

pub async fn bootstrap_with_runner(
    input: BootstrapInput,
    runner: &dyn SshRunner,
    http: &dyn HttpClient,
) -> Result<ConnectionAddress, SshFailure> {
    let base_args = ssh_args(&input.target);

    let run_unix = |script: String| {
        let mut args = base_args.clone();
        args.push(input.target.host.clone());
        args.push("sh -l -s".to_owned());
        runner.run(RunSshInput {
            args,
            env: input.env.clone(),
            stdin: Some(script.into_bytes()),
            timeout_ms: None,
        })
    };

    (input.stage)(BootstrapStage::Checking).await;

    let mut probe_args = base_args.clone();
    probe_args.push(input.target.host.clone());
    probe_args.push(windows::probe());
    let platform = runner
        .run(RunSshInput {
            args: probe_args,
            env: input.env.clone(),
            stdin: None,
            timeout_ms: Some(30_000),
        })
        .await
        .unwrap_or_default();

    let windows_target = platform
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .find(|line| line.starts_with("REDCODE_REMOTE_WINDOWS="))
        .and_then(|line| line.split_once('='))
        .map(|(_, val)| val)
        .filter(|val| !val.is_empty());

    if let Some(win_arch) = windows_target {
        if win_arch == "unsupported" {
            return Err(SshFailure::with_code(SshFailureCode::Platform));
        }

        let execute_windows = |script: String| {
            let mut args = base_args.clone();
            args.push(input.target.host.clone());
            args.push(windows::command(&script));
            runner.run(RunSshInput {
                args,
                env: input.env.clone(),
                stdin: None,
                timeout_ms: None,
            })
        };

        let registered = parse_registration(&execute_windows(windows::discover()).await?);
        if let Some(ref reg) = registered {
            if input.development || reg.version == input.version {
                return connection_address(&reg.url, &reg.password, true);
            }
            if !input.replace {
                return Err(SshFailure::new(SshFailureCode::Version, &reg.version));
            }
        }

        let staged_out = execute_windows(windows::staged(&input.version)?).await?;
        let staged = remote_cli::parse_version(&staged_out)
            .map_err(|err| SshFailure::new(SshFailureCode::Connection, err))?
            .as_deref()
            == Some(input.version.as_str());

        let version = if input.development && !staged {
            remote_cli::latest_release(http).await?
        } else {
            input.version.clone()
        };

        if !staged {
            (input.stage)(BootstrapStage::Downloading).await;
            execute_windows(windows::install(win_arch, &version)?)
                .await
                .map_err(|_| SshFailure::with_code(SshFailureCode::Install))?;
        }

        (input.stage)(BootstrapStage::Starting).await;
        let current =
            parse_registration(&execute_windows(windows::start(&version, input.replace)?).await?)
                .ok_or_else(|| SshFailure::with_code(SshFailureCode::Service))?;

        if !input.development && current.version != input.version {
            return Err(SshFailure::new(SshFailureCode::Version, &current.version));
        }

        return connection_address(&current.url, &current.password, true);
    }

    let registered = parse_registration(&run_unix(discover_script()).await?);

    if let Some(ref reg) = registered {
        if input.development || reg.version == input.version {
            (input.stage)(BootstrapStage::Starting).await;
            return connection_address(&reg.url, &reg.password, false);
        }
        if !input.replace {
            return Err(SshFailure::new(SshFailureCode::Version, &reg.version));
        }
    }

    let destination = binary_path(&input.version)?;
    let check_script = format!(
        "if [ -x \"{destination}-rpc-sidecar\" ]; then\n{}fi\n",
        remote_cli::version_script(&format!("\"{destination}\""))
    );
    let existing = run_unix(check_script).await?;
    let staged = remote_cli::parse_version(&existing)
        .map_err(|err| SshFailure::new(SshFailureCode::Connection, err))?
        .as_deref()
        == Some(input.version.as_str());

    // Source worktree versions are unpublished. Use the published Redcode channel
    // while retaining support for explicitly staged, matching development builds.
    let version = if input.development && !staged {
        remote_cli::latest_release(http).await?
    } else {
        input.version.clone()
    };

    let directory = format!(".red/code/desktop-ssh/{version}");

    if !staged {
        let output = run_unix(remote_cli::PROBE_SCRIPT.to_owned())
            .await
            .map_err(|_| SshFailure::with_code(SshFailureCode::Platform))?;

        let target = output
            .split('\n')
            .map(|line| line.strip_suffix('\r').unwrap_or(line))
            .rfind(|line| line.starts_with("OPENCODE_REMOTE_TARGET="))
            .and_then(|line| line.split_once('='))
            .map(|(_, val)| val);

        let url = remote_cli::archive_url(target.unwrap_or(""), &version, false)?;
        (input.stage)(BootstrapStage::Downloading).await;

        let download_script = remote_cli::install_script(&InstallScriptInput {
            version: version.clone(),
            directory: Some(directory.clone()),
            source: InstallSource::Download { url: url.clone() },
        })?;

        if let Err(error) = run_unix(download_script).await {
            (input.stage)(BootstrapStage::Uploading).await;
            let response = http
                .get(&url)
                .await
                .map_err(|err| SshFailure::new(SshFailureCode::Connection, err))?;

            if !(200..300).contains(&response.status) {
                let code = if response.status == 404 {
                    SshFailureCode::Unpublished
                } else {
                    SshFailureCode::Install
                };
                let detail = serde_json::json!({
                    "version": version,
                    "target": target,
                    "url": url,
                    "status": response.status,
                })
                .to_string();
                return Err(SshFailure::new(code, detail));
            }

            let upload_script = remote_cli::install_script(&InstallScriptInput {
                version: version.clone(),
                directory: Some(directory),
                source: InstallSource::Archive { companion: false },
            })?;

            // The upload uses stdin; the script itself must be the remote command.
            let mut upload_args = base_args.clone();
            upload_args.push(input.target.host.clone());
            upload_args.push(format!("sh -c {}", quote(&upload_script)));

            runner
                .run(RunSshInput {
                    args: upload_args,
                    env: input.env.clone(),
                    stdin: Some(response.body),
                    timeout_ms: None,
                })
                .await
                .map_err(|_| SshFailure::new(SshFailureCode::Install, error.message()))?;
        }
    }

    (input.stage)(BootstrapStage::Starting).await;
    let registration = parse_registration(&run_unix(start_script(&version, input.replace)?).await?)
        .ok_or_else(|| SshFailure::with_code(SshFailureCode::Service))?;

    if !input.development && registration.version != input.version {
        return Err(SshFailure::new(
            SshFailureCode::Version,
            &registration.version,
        ));
    }

    connection_address(&registration.url, &registration.password, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TempDirGuard(PathBuf);

    impl TempDirGuard {
        fn new(prefix: &str) -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(1);
            let id = COUNTER.fetch_add(1, Ordering::Relaxed);
            let pid = std::process::id();
            let dir = std::env::temp_dir().join(format!("{prefix}{pid}-{id}"));
            fs::create_dir_all(&dir).expect("create temp dir");
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn ignores_stopped_services_and_registrations_that_do_not_match_the_healthy_endpoint() {
        let registration = Registration {
            url: "http://127.0.0.1:1234".to_owned(),
            password: "secret".to_owned(),
            version: "2.0.0".to_owned(),
            pid: 42,
        };
        let json = serde_json::to_string(&registration).unwrap();
        let frame = format!(
            "OPENCODE_SSH_REGISTRATION_BEGIN\n{json}\nOPENCODE_SSH_REGISTRATION_END\n"
        );

        assert_eq!(
            parse_registration(&format!("OPENCODE_SSH_STATUS=stopped\n{frame}")),
            None
        );
        assert_eq!(
            parse_registration(&format!(
                "OPENCODE_SSH_STATUS=http://127.0.0.1:9999\n{frame}"
            )),
            None
        );
        assert_eq!(
            parse_registration(&format!(
                "OPENCODE_SSH_STATUS={}\nOPENCODE_SSH_REGISTRATION_BEGIN\ninvalid\nOPENCODE_SSH_REGISTRATION_END\n",
                registration.url
            )),
            None
        );
        assert_eq!(
            parse_registration(&format!("OPENCODE_SSH_STATUS={}\n{frame}", registration.url)),
            Some(registration)
        );
    }

    #[test]
    fn rejects_unsafe_versions_and_platforms_in_remote_installation_paths() {
        assert!(binary_path("2.0.0\"; whoami").is_err());
        assert_eq!(
            remote_cli::archive_url("linux-x64-baseline-musl", "2.0.0-beta.1", false).unwrap(),
            "https://registry.npmjs.org/@reddb-io/redcode-linux-x64-baseline-musl/-/redcode-linux-x64-baseline-musl-2.0.0-beta.1.tgz"
        );
        assert!(
            remote_cli::install_script(&InstallScriptInput {
                version: "2.0.0\"; whoami".to_owned(),
                directory: None,
                source: InstallSource::Archive { companion: false },
            })
            .is_err()
        );
        assert!(remote_cli::archive_url("linux-x64;whoami", "2.0.0", false).is_err());
        assert!(windows::install("windows-x64;whoami", "0.80.0").is_err());
        assert!(windows::start("0.80.0';whoami", false).is_err());
        assert!(
            windows::command(&windows::install("windows-x64-baseline", "0.80.0").unwrap()).len()
                < 8191
        );
    }

    #[cfg(windows)]
    #[test]
    fn windows_ssh_scripts_discover_a_healthy_service_and_stage_start_a_native_cli_in_paths_with_spaces()
    {
        let root_guard = TempDirGuard::new("redcode windows 'ssh-");
        let root = root_guard.path();

        let execute = |script: &str| {
            let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
            let path_val = format!(
                "{};{system_root}\\System32;{system_root}\\System32\\WindowsPowerShell\\v1.0",
                root.join(".red/code/bin").display()
            );
            let mut cmd = Command::new("powershell.exe");
            cmd.args([
                "-NoProfile",
                "-NonInteractive",
                "-EncodedCommand",
                &windows::encode_utf16le_base64(script),
            ]);
            cmd.env_clear();
            for (k, v) in std::env::vars() {
                if !k.eq_ignore_ascii_case("path") && !k.eq_ignore_ascii_case("userprofile") {
                    cmd.env(k, v);
                }
            }
            cmd.env("USERPROFILE", root);
            cmd.env("PATH", path_val);
            let output = cmd.output().expect("powershell execution");
            (
                String::from_utf8_lossy(&output.stdout).into_owned(),
                String::from_utf8_lossy(&output.stderr).into_owned(),
                output.status.code().unwrap_or(-1),
            )
        };

        let bin = root.join(".red/code/desktop-ssh/0.80.0");
        let state = root.join(".red/code/state");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(&state).unwrap();

        let source = root.join("cli.rs");
        fs::write(
            &source,
            r##"use std::{env, fs, path::PathBuf};
fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--version") {
        println!("Redcode v0.80.0");
    } else if args.first().map(String::as_str) == Some("service") {
        if args.get(1).map(String::as_str) != Some("status") {
            let home = PathBuf::from(env::var("USERPROFILE").unwrap());
            let path = home.join(".red/code/state/service.json");
            fs::write(
                path,
                r#"{"url":"http://127.0.0.1:35555","password":"fixture-private","version":"0.80.0","pid":42}"#,
            )
            .unwrap();
        }
        println!("http://127.0.0.1:35555");
    }
}
"##,
        )
        .unwrap();

        let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned());
        let compiled = Command::new(rustc)
            .arg(&source)
            .arg("-o")
            .arg(bin.join("redcode.exe"))
            .output()
            .expect("compile fixture redcode.exe");
        assert!(
            compiled.status.success(),
            "rustc failed: {}",
            String::from_utf8_lossy(&compiled.stderr)
        );

        fs::write(bin.join("redcode-rpc-sidecar.exe"), "fixture").unwrap();

        let (stdout, _stderr, code) = execute(&windows::staged("0.80.0").unwrap());
        assert_eq!(code, 0);
        assert_eq!(stdout.trim(), "Redcode v0.80.0");

        let (stdout, _stderr, code) = execute(&windows::start("0.80.0", false).unwrap());
        assert_eq!(code, 0);
        let reg = parse_registration(&stdout).expect("started registration");
        assert_eq!(reg.version, "0.80.0");
        assert_eq!(reg.password, "fixture-private");
        assert_eq!(reg.pid, 42);

        fs::create_dir_all(root.join(".red/code/bin")).unwrap();
        fs::copy(bin.join("redcode.exe"), root.join(".red/code/bin/redcode.exe")).unwrap();

        let (stdout, stderr, code) = execute(&windows::discover());
        assert_eq!(code, 0);
        assert_eq!(stderr, "");
        let discovered = parse_registration(&stdout).expect("discovered registration");
        assert_eq!(discovered.url, "http://127.0.0.1:35555");

        fs::remove_file(bin.join("redcode-rpc-sidecar.exe")).unwrap();
        let (stdout, _stderr, _code) = execute(&windows::staged("0.80.0").unwrap());
        assert_eq!(stdout, "");
    }

    #[test]
    fn installs_a_cli_archive_with_its_rpc_sidecar_and_a_separately_uploaded_design_archive() {
        let root_guard = TempDirGuard::new("redcode-ssh-install-");
        let root = root_guard.path();

        let bash = if cfg!(windows) {
            let git_bash = "C:/Program Files/Git/bin/bash.exe";
            if Path::new(git_bash).exists() {
                git_bash
            } else {
                "bash"
            }
        } else {
            "bash"
        };

        let shell = |script: &str, archive: Option<&[u8]>| -> (String, String, i32) {
            let home_init = if cfg!(windows) {
                "HOME=\"$(cygpath -u \"$REDCODE_TEST_HOME\")\""
            } else {
                "HOME=\"$REDCODE_TEST_HOME\""
            };
            let full_script = format!("set -eu\n{home_init}\n{script}");
            let mut cmd = Command::new(bash);
            cmd.args(["-c", &full_script])
                .env("REDCODE_TEST_HOME", root)
                .stdin(if archive.is_some() {
                    Stdio::piped()
                } else {
                    Stdio::null()
                })
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());

            let mut child = cmd.spawn().expect("spawn bash");
            if let Some(bytes) = archive
                && let Some(mut stdin) = child.stdin.take()
            {
                stdin.write_all(bytes).expect("write archive stdin");
            }
            let output = child.wait_with_output().expect("wait bash");
            (
                String::from_utf8_lossy(&output.stdout).into_owned(),
                String::from_utf8_lossy(&output.stderr).into_owned(),
                output.status.code().unwrap_or(-1),
            )
        };

        let bin = root.join("package").join("bin");
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join("redcode"), "#!/bin/sh\nprintf 'Redcode v0.75.0\\n'\n").unwrap();
        fs::write(bin.join("redcode-rpc-sidecar"), "#!/bin/sh\nexit 0\n").unwrap();

        let (_out, _err, code) = shell("cd \"$HOME\"; tar -czf cli.tgz package", None);
        assert_eq!(code, 0);
        let cli_archive = fs::read(root.join("cli.tgz")).unwrap();

        let install_cli = remote_cli::install_script(&InstallScriptInput {
            version: "0.75.0".to_owned(),
            directory: None,
            source: InstallSource::Archive { companion: false },
        })
        .unwrap();
        let (_out, err, code) = shell(&install_cli, Some(&cli_archive));
        assert_eq!(code, 0, "stderr: {err}");
        assert_eq!(err, "");
        assert!(root.join(".red/code/bin/redcode-rpc-sidecar").exists());

        fs::remove_dir_all(&bin).unwrap();
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join("redcode-design"), "#!/bin/sh\nexit 0\n").unwrap();
        let (_out, _err, code) = shell("cd \"$HOME\"; tar -czf design.tgz package", None);
        assert_eq!(code, 0);
        let design_archive = fs::read(root.join("design.tgz")).unwrap();

        let install_design = remote_cli::install_script(&InstallScriptInput {
            version: "0.75.0".to_owned(),
            directory: None,
            source: InstallSource::Archive { companion: true },
        })
        .unwrap();
        let (_out, err, code) = shell(&install_design, Some(&design_archive));
        assert_eq!(code, 0, "stderr: {err}");
        assert_eq!(err, "");
        assert!(root.join(".red/code/bin/redcode-design").exists());

        let wrong_version = remote_cli::install_script(&InstallScriptInput {
            version: "0.76.0".to_owned(),
            directory: None,
            source: InstallSource::Archive { companion: false },
        })
        .unwrap();
        let (_out, _err, code) = shell(&wrong_version, Some(&cli_archive));
        assert_ne!(code, 0);

        let wrong_archive = remote_cli::install_script(&InstallScriptInput {
            version: "0.75.0".to_owned(),
            directory: None,
            source: InstallSource::Archive { companion: false },
        })
        .unwrap();
        let (_out, _err, code) = shell(&wrong_archive, Some(&design_archive));
        assert_ne!(code, 0);
    }
}
