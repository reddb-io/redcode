//! 1:1 port of `packages/gui-extensions/src/wsl/remote-cli.ts`.
//! WSL installs its own Linux binaries; Windows binaries cannot run inside a distro.

pub fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn require_version(version: &str) -> Result<&str, String> {
    if version == "local" || is_valid_version(version) {
        Ok(version)
    } else {
        Err(version.to_owned())
    }
}

fn is_valid_version(version: &str) -> bool {
    let mut bytes = version.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    if !first.is_ascii_digit() {
        return false;
    }
    bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'+' | b'-'))
}

pub fn discover_script() -> String {
    "cli=\"\"\nif [ -x \"$HOME/.red/code/bin/redcode\" ]; then cli=\"$HOME/.red/code/bin/redcode\"; fi\nif [ -n \"$cli\" ]; then printf '%s\\n' \"$cli\"; fi\n".to_owned()
}

/// Adapters supply a quoted shell expression, including remote HOME or wslpath expansion.
pub fn version_script(command: &str) -> String {
    format!("if [ -x {command} ]; then {command} --version 2>/dev/null || true; fi\n")
}

pub fn parse_version(output: &str) -> Result<Option<String>, String> {
    let line = output
        .split('\n')
        .map(|part| part.strip_suffix('\r').unwrap_or(part).trim())
        .find(|part| !part.is_empty());

    let Some(line) = line else {
        return Ok(None);
    };

    let version = match line.rfind(" v") {
        Some(marker) => &line[marker + 2..],
        None => line,
    };

    if version.is_empty() {
        return Err("V2 CLI did not provide a version".to_owned());
    }

    Ok(Some(version.to_owned()))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallScriptInput {
    pub version: String,
    pub binary: Option<String>,
}

/// Installs a matching Redcode release or an explicitly staged development binary.
pub fn install_script(input: &InstallScriptInput) -> Result<String, String> {
    let version = require_version(&input.version)?;

    let body = match &input.binary {
        Some(binary) => format!(
            "mkdir -p \"$stage/package/bin\"\nbinary={binary}\ncp \"$binary\" \"$stage/package/bin/redcode\"\ncp \"$(dirname \"$binary\")/redcode-rpc-sidecar\" \"$stage/package/bin/redcode-rpc-sidecar\""
        ),
        None => format!(
            "arch=$(uname -m)\ncase \"$arch\" in x86_64|amd64) arch=x64-baseline ;; aarch64|arm64) arch=arm64 ;; *) printf 'Unsupported Redcode architecture: %s\\n' \"$arch\" >&2; exit 2 ;; esac\ntarget=\"linux-$arch\"\nif [ -f /etc/alpine-release ] || (ldd --version 2>&1 | grep -qi musl); then target=\"$target-musl\"; fi\nfor package in \"redcode-$target\"; do\n  url=\"https://registry.npmjs.org/@reddb-io/$package/-/$package-{version}.tgz\"\n  curl -fsSL --connect-timeout 15 --max-time 180 \"$url\" -o \"$stage/archive.tgz\"\n  tar -xzf \"$stage/archive.tgz\" -C \"$stage\"\ndone\ntest -f \"$stage/package/bin/redcode-rpc-sidecar\""
        ),
    };

    Ok(format!(
        "set -eu\numask 077\ndestination=\"$HOME/.red/code/bin\"\nmkdir -p \"$destination\"\nstage=$(mktemp -d \"$destination/.install-XXXXXX\")\ntrap 'rm -rf \"$stage\"' EXIT\n{body}\nchmod 755 \"$stage/package/bin/\"*\ntest \"$(\"$stage/package/bin/redcode\" --version | awk '{{print $NF}}' | sed 's/^v//')\" = {}\nmv \"$stage/package/bin/\"* \"$destination/\"\n",
        quote(version)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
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
    fn stages_a_development_cli_with_its_rpc_sidecar_and_rejects_incomplete_bundles() {
        let root_guard = TempDirGuard::new("redcode-wsl-install-");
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

        let source = root.join("source");
        let shell = |version: &str| -> (String, String, i32) {
            let home_init = if cfg!(windows) {
                "HOME=\"$(cygpath -u \"$REDCODE_TEST_HOME\")\""
            } else {
                "HOME=\"$REDCODE_TEST_HOME\""
            };
            let script = install_script(&InstallScriptInput {
                version: version.to_owned(),
                binary: Some("\"$HOME/source/redcode\"".to_owned()),
            })
            .expect("valid install script");
            let full_script = format!("set -eu\n{home_init}\n{script}");
            let output = Command::new(bash)
                .args(["-c", &full_script])
                .env("REDCODE_TEST_HOME", root)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .output()
                .expect("run bash");
            (
                String::from_utf8_lossy(&output.stdout).into_owned(),
                String::from_utf8_lossy(&output.stderr).into_owned(),
                output.status.code().unwrap_or(-1),
            )
        };

        fs::create_dir_all(&source).unwrap();
        fs::write(
            source.join("redcode"),
            "#!/bin/sh\nprintf 'Redcode v0.75.0\\n'\n",
        )
        .unwrap();

        assert_ne!(shell("0.75.0").2, 0);
        assert!(!root.join(".red/code/bin/redcode").exists());

        fs::write(source.join("redcode-rpc-sidecar"), "#!/bin/sh\nexit 0\n").unwrap();
        let (_out, err, code) = shell("0.75.0");
        assert_eq!(code, 0, "stderr: {err}");
        assert_eq!(err, "");

        for name in ["redcode", "redcode-rpc-sidecar"] {
            assert_eq!(
                fs::read_to_string(root.join(".red/code/bin").join(name)).unwrap(),
                fs::read_to_string(source.join(name)).unwrap()
            );
        }

        assert_ne!(shell("0.76.0").2, 0);
    }
}
