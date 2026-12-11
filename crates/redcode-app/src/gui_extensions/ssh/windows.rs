//! 1:1 port of `packages/gui-extensions/src/ssh/windows.ts`.

use super::remote_cli::{self, Failure, FailureCode};

const PREAMBLE: &str = "$ErrorActionPreference = 'Stop'\n$ProgressPreference = 'SilentlyContinue'\n[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)\n";

const REGISTRATION: &str = "\n$status = (& $cli service status | Out-String).Trim()\nif ($LASTEXITCODE -ne 0 -or $status -eq 'stopped') { exit 0 }\nWrite-Output ('OPENCODE_SSH_STATUS=' + $status)\nforeach ($file in @(Get-ChildItem -LiteralPath (Join-Path $env:USERPROFILE '.red/code/state') -Filter 'service*.json' -ErrorAction SilentlyContinue)) {\n  Write-Output 'OPENCODE_SSH_REGISTRATION_BEGIN'\n  Get-Content -LiteralPath $file.FullName -Raw\n  Write-Output 'OPENCODE_SSH_REGISTRATION_END'\n}\n";

pub fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = chunk.get(1).map_or(0, |&b| u32::from(b));
        let b2 = chunk.get(2).map_or(0, |&b| u32::from(b));
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn encode_utf16le_base64(script: &str) -> String {
    let mut bytes = Vec::with_capacity(script.len() * 2);
    for unit in script.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    encode_base64(&bytes)
}

/// EncodedCommand survives both cmd.exe and PowerShell as the OpenSSH default shell.
pub fn command(script: &str) -> String {
    format!(
        "powershell.exe -NoLogo -NoProfile -NonInteractive -EncodedCommand {}",
        encode_utf16le_base64(script)
    )
}

pub fn probe() -> String {
    command(&format!(
        "{PREAMBLE}\nif ($env:OS -ne 'Windows_NT') {{ exit 2 }}\n$arch = if ($env:PROCESSOR_ARCHITEW6432) {{ $env:PROCESSOR_ARCHITEW6432 }} else {{ $env:PROCESSOR_ARCHITECTURE }}\nswitch ($arch) {{\n  'AMD64' {{ Write-Output 'REDCODE_REMOTE_WINDOWS=windows-x64-baseline' }}\n  'ARM64' {{ Write-Output 'REDCODE_REMOTE_WINDOWS=windows-arm64' }}\n  default {{ Write-Output 'REDCODE_REMOTE_WINDOWS=unsupported' }}\n}}\n"
    ))
}

pub fn discover() -> String {
    format!(
        "{PREAMBLE}\n$cli = (Get-Command redcode -ErrorAction SilentlyContinue | Select-Object -First 1).Source\nif (!$cli) {{\n  $candidate = Join-Path $env:USERPROFILE '.red/code/bin/redcode.exe'\n  if (Test-Path -LiteralPath $candidate) {{ $cli = $candidate }}\n}}\nif (!$cli) {{\n  $cli = Get-ChildItem -Path (Join-Path $env:USERPROFILE '.red/code/desktop-ssh/*/redcode.exe') -ErrorAction SilentlyContinue |\n    Sort-Object LastWriteTime -Descending | Select-Object -First 1 -ExpandProperty FullName\n}}\nif (!$cli) {{ exit 0 }}\n{REGISTRATION}"
    )
}

pub fn start(version: &str, replace: bool) -> Result<String, Failure> {
    let version = remote_cli::require_version(version)?;
    let verb = if replace { "restart" } else { "start" };
    Ok(format!(
        "{PREAMBLE}\n$cli = Join-Path $env:USERPROFILE '.red/code/desktop-ssh/{version}/redcode.exe'\n& $cli service {verb}\nif ($LASTEXITCODE -ne 0) {{ exit $LASTEXITCODE }}\n{REGISTRATION}"
    ))
}

pub fn staged(version: &str) -> Result<String, Failure> {
    let version = remote_cli::require_version(version)?;
    Ok(format!(
        "{PREAMBLE}\n$destination = Join-Path $env:USERPROFILE '.red/code/desktop-ssh/{version}'\nif (Test-Path -LiteralPath (Join-Path $destination 'redcode-rpc-sidecar.exe')) {{\n  $cli = Join-Path $destination 'redcode.exe'\n  if (Test-Path -LiteralPath $cli) {{ & $cli --version }}\n}}\n"
    ))
}

pub fn install(target: &str, version: &str) -> Result<String, Failure> {
    if !matches!(target, "windows-x64-baseline" | "windows-arm64") {
        return Err(Failure::new(FailureCode::Platform, target));
    }
    remote_cli::require_version(version)?;
    let name = format!("redcode-{target}");
    let url = format!("https://registry.npmjs.org/@reddb-io/{name}/-/{name}-{version}.tgz");
    Ok(format!(
        "{PREAMBLE}\n[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12\n$destination = Join-Path $env:USERPROFILE '.red/code/desktop-ssh/{version}'\n$null = New-Item -ItemType Directory -Path $destination -Force\n$stage = Join-Path $destination ('.install-' + [Guid]::NewGuid().ToString('N'))\n$null = New-Item -ItemType Directory -Path $stage\ntry {{\n  foreach ($url in @('{url}')) {{\n    $archive = Join-Path $stage 'archive.tgz'\n    Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $archive -TimeoutSec 180\n    & tar.exe -xzf $archive -C $stage\n    if ($LASTEXITCODE -ne 0) {{ throw 'Archive extraction failed' }}\n  }}\n  foreach ($name in @('redcode.exe', 'redcode-rpc-sidecar.exe')) {{\n    if (!(Test-Path -LiteralPath (Join-Path $stage ('package/bin/' + $name)))) {{ throw 'Incomplete server archive' }}\n  }}\n  $actual = (& (Join-Path $stage 'package/bin/redcode.exe') --version | Out-String).Trim()\n  if ($LASTEXITCODE -ne 0 -or ($actual -split '\\s+')[-1].TrimStart('v') -ne '{version}') {{ throw 'Server version mismatch' }}\n  Get-ChildItem -LiteralPath (Join-Path $stage 'package/bin') -File | Move-Item -Destination $destination -Force\n}} finally {{\n  # The stage is a fresh child of the fixed version directory, never a caller-supplied path.\n  if ([IO.Path]::GetDirectoryName([IO.Path]::GetFullPath($stage)) -ne [IO.Path]::GetFullPath($destination)) {{ throw 'Invalid staging directory' }}\n  Remove-Item -LiteralPath $stage -Recurse -Force\n}}\n"
    ))
}
