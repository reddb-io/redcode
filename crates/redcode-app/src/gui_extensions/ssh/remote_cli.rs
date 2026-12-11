//! 1:1 port of `packages/gui-extensions/src/ssh/remote-cli.ts`.

use serde::Deserialize;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

pub const LATEST_RELEASE_URL: &str = "https://registry.npmjs.org/@reddb-io%2fredcode/latest";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FailureCode {
    Platform,
    Version,
    Install,
}

impl FailureCode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Platform => "platform",
            Self::Version => "version",
            Self::Install => "install",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub code: FailureCode,
    pub detail: String,
}

impl Failure {
    pub fn new(code: FailureCode, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
        }
    }

    pub fn message(&self) -> &str {
        &self.detail
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.detail)
    }
}

impl std::error::Error for Failure {}

pub fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

pub fn require_version(version: &str) -> Result<String, Failure> {
    if version == "local" || is_valid_version(version) {
        Ok(version.to_owned())
    } else {
        Err(Failure::new(FailureCode::Version, version))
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoverCache {
    pub directory: String,
    pub prefix: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscoverOptions {
    pub from_path: bool,
    pub cache: Option<DiscoverCache>,
}

pub fn discover_script(options: &DiscoverOptions) -> String {
    let cli_init = if options.from_path {
        "$(command -v redcode || true)"
    } else {
        "\"\""
    };

    let cache_block = match &options.cache {
        Some(cache) => format!(
            "if [ -z \"$cli\" ]; then\n  for binary in \"$HOME\"/{}/{}*/redcode; do\n    if [ -x \"$binary\" ]; then cli=\"$binary\"; fi\n  done\nfi\n",
            quote(&cache.directory),
            quote(&cache.prefix),
        ),
        None => String::new(),
    };

    format!(
        "cli={cli_init}\nif [ -z \"$cli\" ] && [ -x \"$HOME/.red/code/bin/redcode\" ]; then cli=\"$HOME/.red/code/bin/redcode\"; fi\n{cache_block}if [ -n \"$cli\" ]; then printf '%s\\n' \"$cli\"; fi\n"
    )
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

pub const PROBE_SCRIPT: &str = r#"set -eu
os=$(uname -s | tr '[:upper:]' '[:lower:]')
arch=$(uname -m)
case "$os" in linux|darwin) ;; *) exit 2 ;; esac
case "$arch" in x86_64|amd64) arch=x64 ;; aarch64|arm64) arch=arm64 ;; *) exit 2 ;; esac
target="$os-$arch"
if [ "$arch" = x64 ]; then target="$target-baseline"; fi
if [ "$os" = linux ]; then
  if [ -f /etc/alpine-release ] || (ldd --version 2>&1 | grep -qi musl); then target="$target-musl"; fi
fi
printf 'OPENCODE_REMOTE_TARGET=%s\n' "$target"
"#;

pub fn archive_url(target: &str, version: &str, companion: bool) -> Result<String, Failure> {
    if !matches!(
        target,
        "linux-x64-baseline"
            | "linux-x64-baseline-musl"
            | "linux-arm64"
            | "linux-arm64-musl"
            | "darwin-x64-baseline"
            | "darwin-x64-baseline-musl"
            | "darwin-arm64"
            | "darwin-arm64-musl"
    ) {
        return Err(Failure::new(FailureCode::Platform, target));
    }

    let version = require_version(version)?;
    let prefix = if companion { "design-" } else { "" };
    let name = format!("redcode-{prefix}{target}");
    Ok(format!(
        "https://registry.npmjs.org/@reddb-io/{name}/-/{name}-{version}.tgz"
    ))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallSource {
    Download { url: String },
    Archive { companion: bool },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallScriptInput {
    pub version: String,
    pub directory: Option<String>,
    pub source: InstallSource,
}

pub fn install_script(input: &InstallScriptInput) -> Result<String, Failure> {
    let version = require_version(&input.version)?;
    let directory = input.directory.as_deref().unwrap_or(".red/code/bin");
    let staged = stage_binary(&input.source);
    let verify = match input.source {
        InstallSource::Archive { companion: true } => {
            "test -f \"$stage/package/bin/redcode-design\"".to_owned()
        }
        _ => format!(
            "test -f \"$stage/package/bin/redcode-rpc-sidecar\"\n{}",
            verify_script("\"$stage/package/bin/redcode\"", &version)
        ),
    };

    Ok(format!(
        "set -eu\numask 077\ndestination=\"$HOME\"/{}\nmkdir -p \"$destination\"\nstage=$(mktemp -d \"$destination/.install-XXXXXX\")\ntrap 'rm -rf \"$stage\"' EXIT\n{staged}\nchmod 755 \"$stage/package/bin/\"*\n{verify}\nmv \"$stage/package/bin/\"* \"$destination/\"\n",
        quote(directory)
    ))
}

fn stage_binary(source: &InstallSource) -> String {
    match source {
        InstallSource::Archive { .. } => {
            "cat > \"$stage/archive.tgz\"\ntar -xzf \"$stage/archive.tgz\" -C \"$stage\"".to_owned()
        }
        InstallSource::Download { url } => format!(
            "url={}\nif command -v curl >/dev/null 2>&1; then\n  curl -fsSL --connect-timeout 15 --max-time 180 \"$url\" -o \"$stage/archive.tgz\"\nelse\n  wget -T 180 -O \"$stage/archive.tgz\" \"$url\"\nfi\ntar -xzf \"$stage/archive.tgz\" -C \"$stage\"",
            quote(url)
        ),
    }
}

fn verify_script(command: &str, version: &str) -> String {
    format!(
        "test \"$({command} --version | awk '{{print $NF}}' | sed 's/^v//')\" = {}",
        quote(version)
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

pub trait HttpClient: Send + Sync {
    fn get(&self, url: &str) -> BoxFuture<Result<HttpResponse, String>>;
}

#[derive(Deserialize)]
struct ReleasePayload {
    version: String,
}

fn is_valid_release_version(version: &str) -> bool {
    let (core, pre) = match version.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (version, None),
    };
    let mut parts = core.split('.');
    let valid_core = matches!(
        (parts.next(), parts.next(), parts.next(), parts.next()),
        (Some(a), Some(b), Some(c), None)
            if !a.is_empty()
                && a.bytes().all(|ch| ch.is_ascii_digit())
                && !b.is_empty()
                && b.bytes().all(|ch| ch.is_ascii_digit())
                && !c.is_empty()
                && c.bytes().all(|ch| ch.is_ascii_digit())
    );
    if !valid_core {
        return false;
    }
    match pre {
        None => true,
        Some(p) => {
            !p.is_empty()
                && p.bytes()
                    .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, b'.' | b'-'))
        }
    }
}

pub fn parse_release_version(body: &[u8]) -> Result<String, Failure> {
    let payload: ReleasePayload = serde_json::from_slice(body)
        .map_err(|_| Failure::new(FailureCode::Install, LATEST_RELEASE_URL))?;
    if !is_valid_release_version(&payload.version) {
        return Err(Failure::new(FailureCode::Install, LATEST_RELEASE_URL));
    }
    Ok(payload.version)
}

pub async fn latest_release(http: &dyn HttpClient) -> Result<String, Failure> {
    let response = tokio::time::timeout(Duration::from_secs(30), http.get(LATEST_RELEASE_URL))
        .await
        .map_err(|_| Failure::new(FailureCode::Install, LATEST_RELEASE_URL))?
        .map_err(|_| Failure::new(FailureCode::Install, LATEST_RELEASE_URL))?;

    if !(200..300).contains(&response.status) {
        return Err(Failure::new(FailureCode::Install, LATEST_RELEASE_URL));
    }

    parse_release_version(&response.body)
}
