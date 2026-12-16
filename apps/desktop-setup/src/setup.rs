//! The setup binary also owns the installed shortcut and URL handler. Never register an archive path.
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    env, fs, io,
    os::windows::{fs::MetadataExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use windows::{
    Win32::{
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize, IPersistFile,
        },
        UI::{
            Shell::{IShellLinkW, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify, ShellLink},
            WindowsAndMessaging::{MB_OK, MessageBoxW},
        },
    },
    core::{HSTRING, Interface, w},
};
use winreg::{RegKey, enums::HKEY_CURRENT_USER};

const SETUP: &str = "redcode-setup.exe";
const RUNE: &str = "desktop-rune/redcode-rune.exe";
const GPUI: &str = "desktop-native/redcode-desktop.exe";
const MANIFEST: &str = "redcode-native.json";
const OWNER: &str = "io.reddb.redcode.native";
const MARKER: &str = ".redcode-native";
const PROTOCOL: &str = r"Software\Classes\redcode";
const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\RedcodeNative";
const FILES: &[&str] = &[
    SETUP,
    "redcode.exe",
    "redcode-rpc-sidecar.exe",
    "redcode-preview.exe",
    "redcode_path_search.dll",
    "LICENSE.nucleo-matcher.txt",
    "THIRD_PARTY_NOTICES.txt",
    RUNE,
    GPUI,
    "desktop-rune/redcode-rune-LICENSE",
    "desktop-rune/redcode-rune-THIRD_PARTY_NOTICES.md",
];

pub fn message(text: &str) {
    unsafe {
        let _ = MessageBoxW(None, &HSTRING::from(text), w!("Redcode Setup"), MB_OK);
    }
}

fn real(path: &Path, dir: bool) -> Result<()> {
    let m = fs::symlink_metadata(path).with_context(|| format!("Missing {}", path.display()))?;
    ensure!(
        m.file_attributes() & 0x400 == 0 && if dir { m.is_dir() } else { m.is_file() },
        "Unexpected file type or link at {}",
        path.display()
    );
    Ok(())
}

fn digest(path: &Path) -> Result<String> {
    let mut hash = Sha256::new();
    io::copy(&mut fs::File::open(path)?, &mut hash)?;
    Ok(format!("{:x}", hash.finalize()))
}

struct Payload {
    bytes: Vec<u8>,
    version: String,
    name: String,
    files: Value,
}

impl Payload {
    fn read(dir: &Path) -> Result<Self> {
        real(dir, true)?;
        real(&dir.join(MANIFEST), false)?;
        let bytes = fs::read(dir.join(MANIFEST))?;
        let json: Value = serde_json::from_slice(&bytes)?;
        let version = json["version"].as_str().context("Missing version")?;
        let target = json["target"].as_str().context("Missing target")?;
        ensure!(
            json["id"] == OWNER
                && matches!(
                    target,
                    "windows-x64" | "windows-x64-baseline" | "windows-arm64"
                ),
            "Wrong desktop package"
        );
        ensure!(
            !version.is_empty()
                && version.len() < 80
                && version.starts_with(|c: char| c.is_ascii_digit())
                && version
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b".-+".contains(&c)),
            "Invalid version"
        );
        let name = format!(
            "{version}-{target}-{}",
            &format!("{:x}", Sha256::digest(&bytes))[..16]
        );
        Ok(Self {
            bytes,
            name,
            version: version.to_owned(),
            files: json["files"].clone(),
        })
    }

    fn verify(&self, dir: &Path, full: bool) -> Result<()> {
        real(dir, true)?;
        for sub in ["desktop-rune", "desktop-native"] {
            real(&dir.join(sub), true)?;
        }
        for &file in FILES {
            let path = dir.join(file);
            real(&path, false)?;
            let size = fs::metadata(&path)?.len();
            ensure!(
                size > 0 && self.files[file]["size"].as_u64() == Some(size),
                "Incomplete desktop file {file}"
            );
            if full {
                ensure!(
                    self.files[file]["sha256"] == digest(&path)?,
                    "Checksum mismatch for {file}"
                );
            }
        }
        Ok(())
    }

    fn stage(&self, source: &Path, root: &Path, full: bool) -> Result<PathBuf> {
        let destination = root.join(&self.name);
        let repair = destination.try_exists()?;
        if repair {
            real(&destination, true)?;
            real(&destination.join(MANIFEST), false)?;
            ensure!(
                fs::read(destination.join(MANIFEST))? == self.bytes,
                "Unrecognized installation"
            );
            match self.verify(&destination, full) {
                Ok(()) => return Ok(destination),
                Err(e) if !full || source == destination => {
                    return Err(e.context(
                        "Run redcode desktop --refresh from a fresh copy of the full archive",
                    ));
                }
                Err(_) => (),
            }
        }
        let temp = tempfile::Builder::new()
            .prefix(".install-")
            .tempdir_in(root)?;
        for sub in ["desktop-rune", "desktop-native"] {
            real(&source.join(sub), true)?;
            fs::create_dir(temp.path().join(sub))?;
        }
        for &file in FILES {
            real(&source.join(file), false)?;
            fs::copy(source.join(file), temp.path().join(file))
                .with_context(|| format!("Copying {file}"))?;
        }
        self.verify(temp.path(), true)?;
        if repair {
            // Replace only package files, after checking the entire replacement set.
            for sub in ["desktop-rune", "desktop-native"] {
                let path = destination.join(sub);
                if !path.try_exists()? {
                    fs::create_dir(&path)?;
                }
                real(&path, true)?;
            }
            for &file in FILES {
                let path = destination.join(file);
                if path.try_exists()? {
                    real(&path, false)?;
                }
            }
            check_idle(&destination)?;
            for &file in FILES {
                fs::rename(temp.path().join(file), destination.join(file))
                    .with_context(|| format!("Repairing {file}"))?;
            }
            return Ok(destination);
        }
        fs::write(temp.path().join(MANIFEST), &self.bytes)?;
        fs::rename(temp.path(), &destination)?;
        Ok(destination)
    }
}

fn create_shortcut(path: &Path, dir: &Path) -> Result<()> {
    // The COM objects must be released before uninitializing this thread's apartment.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let result = (|| -> windows::core::Result<()> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(dir.join(SETUP).as_os_str()))?;
            link.SetArguments(w!("--open"))?;
            link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
            link.SetIconLocation(&HSTRING::from(dir.join(RUNE).as_os_str()), 0)?;
            link.cast::<IPersistFile>()?
                .Save(&HSTRING::from(path.as_os_str()), true)?;
            Ok(())
        })();
        CoUninitialize();
        result?;
    }
    Ok(())
}

fn notify() {
    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
}

fn handler(dir: &Path) -> String {
    format!("\"{}\" --url \"%1\"", dir.join(SETUP).display())
}

struct Install {
    root: PathBuf,
    shortcut: PathBuf,
    registry: RegKey,
}

impl Install {
    fn user() -> Result<Self> {
        Ok(Self {
            root: PathBuf::from(env::var_os("LOCALAPPDATA").context("Missing LOCALAPPDATA")?)
                .join(r"Programs\Redcode Native"),
            shortcut: PathBuf::from(env::var_os("APPDATA").context("Missing APPDATA")?)
                .join(r"Microsoft\Windows\Start Menu\Programs\Redcode Native.lnk"),
            registry: RegKey::predef(HKEY_CURRENT_USER),
        })
    }

    fn check_owner(&self) -> Result<()> {
        real(&self.root, true)?;
        let marker = self.root.join(MARKER);
        real(&marker, false)?;
        ensure!(
            fs::read_to_string(marker)? == OWNER,
            "Unknown installation owner"
        );
        Ok(())
    }

    fn prepare(&self, source: &Path, full: bool) -> Result<PathBuf> {
        let payload = Payload::read(source)?;
        if !self.root.try_exists()? {
            fs::create_dir_all(self.root.parent().context("Missing parent")?)?;
            fs::create_dir(&self.root)?;
            fs::write(self.root.join(MARKER), OWNER)?;
        }
        self.check_owner()?;
        let lock = fs::File::open(self.root.join(MARKER))?;
        lock.lock()?;
        let dir = payload.stage(source, &self.root, full)?;
        let active = self
            .registry
            .open_subkey(UNINSTALL)
            .and_then(|k| k.get_value::<String, _>("InstallLocation"))
            .ok();
        let current = self
            .registry
            .open_subkey(format!(r"{PROTOCOL}\shell\open\command"))
            .and_then(|k| k.get_value::<String, _>(""))
            .ok();
        if full
            || active.as_deref() != dir.to_str()
            || !self.shortcut.is_file()
            || current != Some(handler(&dir))
        {
            self.register(&dir, &payload.version, current.as_deref())?;
        }
        // Prune only complete, recognized versions. Locked executables wait for a subsequent run.
        for entry in fs::read_dir(&self.root)?.flatten() {
            let old = entry.path();
            if old != dir && old != source && old.is_dir() {
                let _ = remove_payload(&old);
            }
        }
        Ok(dir)
    }

    // Only restore the legacy per-user installation. Never save a command from a
    // temporary archive or replay arbitrary arguments from the registry.
    fn previous_app(&self, command: &str) -> Option<PathBuf> {
        let exe = PathBuf::from(command.strip_prefix('"')?.strip_suffix("\" \"%1\"")?);
        let base = self.root.parent()?.join("Redcode");
        let version = exe.parent()?.parent()?;
        if version.parent()? != base.join("app") || exe != version.join(r"desktop\Redcode.exe") {
            return None;
        }
        for dir in [&base, &base.join("app"), version, exe.parent()?] {
            real(dir, true).ok()?;
        }
        real(&exe, false).ok()?;
        let record: Value =
            serde_json::from_slice(&fs::read(base.join(".redcode-desktop.json")).ok()?).ok()?;
        (record["id"] == "io.reddb.redcode").then_some(exe)
    }

    fn register(&self, dir: &Path, version: &str, current: Option<&str>) -> Result<()> {
        let programs = self.shortcut.parent().context("Missing Start Menu")?;
        fs::create_dir_all(programs)?;
        let temp = tempfile::tempdir_in(programs)?;
        let link = temp.path().join("Redcode Native.lnk");
        create_shortcut(&link, dir)?;
        fs::rename(link, &self.shortcut)?;
        let (key, _) = self.registry.create_subkey(UNINSTALL)?;
        key.set_value("DisplayName", &"Redcode Native")?;
        key.set_value("DisplayVersion", &version)?;
        key.set_value("Publisher", &"RedDB")?;
        if let Some(command) = current.filter(|c| self.previous_app(c).is_some()) {
            key.set_value("PreviousProtocol", &command)?;
        }
        key.set_value("InstallLocation", &dir.as_os_str())?;
        key.set_value(
            "UninstallString",
            &format!("\"{}\" --uninstall", dir.join(SETUP).display()),
        )?;
        let icon = format!("\"{}\",0", dir.join(RUNE).display());
        key.set_value("DisplayIcon", &icon)?;
        let (url, _) = self.registry.create_subkey(PROTOCOL)?;
        url.set_value("", &"URL:Redcode")?;
        url.set_value("URL Protocol", &"")?;
        url.create_subkey("DefaultIcon")?.0.set_value("", &icon)?;
        url.create_subkey(r"shell\open\command")?
            .0
            .set_value("", &handler(dir))?;
        notify();
        Ok(())
    }

    fn uninstall(&self, dir: &Path) -> Result<()> {
        self.check_owner()?;
        let lock = fs::File::open(self.root.join(MARKER))?;
        lock.lock()?;
        let active: String = self
            .registry
            .open_subkey(UNINSTALL)?
            .get_value("InstallLocation")?;
        ensure!(
            dir.parent() == Some(self.root.as_path()) && Path::new(&active) == dir,
            "Only the current installed Redcode can uninstall"
        );
        let payload = Payload::read(dir)?;
        ensure!(
            self.root.join(payload.name) == dir,
            "Unexpected installation directory"
        );
        check_idle(dir)?;
        // Do not disturb another installation that has taken over the link scheme.
        if self
            .registry
            .open_subkey(format!(r"{PROTOCOL}\shell\open\command"))
            .and_then(|k| k.get_value::<String, _>(""))
            .ok()
            == Some(handler(dir))
        {
            let previous = self
                .registry
                .open_subkey(UNINSTALL)?
                .get_value::<String, _>("PreviousProtocol")
                .ok()
                .and_then(|s| self.previous_app(&s));
            if let Some(exe) = previous {
                let url = self.registry.create_subkey(PROTOCOL)?.0;
                url.create_subkey(r"shell\open\command")?
                    .0
                    .set_value("", &format!("\"{}\" \"%1\"", exe.display()))?;
                url.create_subkey("DefaultIcon")?
                    .0
                    .set_value("", &format!("\"{}\",0", exe.display()))?;
            } else {
                self.registry.delete_subkey_all(PROTOCOL)?;
            }
        }
        if self.shortcut.exists() {
            fs::remove_file(&self.shortcut)?;
        }
        self.registry.delete_subkey_all(UNINSTALL)?;
        notify();
        for entry in fs::read_dir(&self.root)?.flatten() {
            let path = entry.path();
            if path != dir && path.is_dir() {
                let _ = remove_payload(&path);
            }
        }
        remove_payload(dir)?;
        drop(lock);
        if fs::read_dir(&self.root)?.count() == 1 {
            fs::remove_file(self.root.join(MARKER))?;
            fs::remove_dir(&self.root)?;
        }
        Ok(())
    }
}

// Windows denies write access to running executables. Check the set before removing
// any files or registration. Never terminate an agent or background service.
fn check_idle(dir: &Path) -> Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    for &file in FILES {
        let path = dir.join(file);
        if file != SETUP && path.try_exists()? && (file.ends_with(".exe") || file.ends_with(".dll"))
        {
            real(&path, false)?;
            fs::OpenOptions::new()
                .write(true)
                .share_mode(0)
                .open(path)
                .with_context(|| format!("Close Redcode and its service before removing {file}"))?;
        }
    }
    Ok(())
}

fn remove_payload(dir: &Path) -> Result<()> {
    let payload = Payload::read(dir)?;
    ensure!(dir.ends_with(&payload.name), "Unknown package directory");
    for sub in ["desktop-rune", "desktop-native"] {
        if dir.join(sub).try_exists()? {
            real(&dir.join(sub), true)?;
        }
    }
    check_idle(dir)?;
    for &file in FILES.iter().rev() {
        let path = dir.join(file);
        if !path.try_exists()? {
            continue;
        }
        real(&path, false)?;
        if file == SETUP && env::current_exe()? == path {
            self_replace::self_delete_outside_path(dir)?;
        } else {
            fs::remove_file(path).context("Close Redcode Native and retry")?;
        }
    }
    fs::remove_file(dir.join(MANIFEST))?;
    for sub in ["desktop-rune", "desktop-native"] {
        let _ = fs::remove_dir(dir.join(sub));
    }
    // A directory with extra files belongs to the user.
    let _ = fs::remove_dir(dir);
    Ok(())
}

#[cfg(test)]
mod tests;

fn desktop_command(dir: &Path, engine: Option<&str>, url: Option<&str>) -> Result<Command> {
    let route = url
        .map(|raw| redcode_desktop_link::parse(raw).context("Unsupported Redcode link"))
        .transpose()?;
    // Login returns belong to the Rune window that initiated that login.
    let gpui = engine == Some("native")
        && !matches!(route, Some(redcode_desktop_link::Link::ConsoleReturn(_)));
    let mut command = Command::new(dir.join(if gpui { GPUI } else { RUNE }));
    if let Some(link) = url {
        if gpui {
            command.arg("--link").arg(link);
        } else {
            let (_, rest) = link.split_once("://").context("Invalid Redcode link")?;
            command.arg(format!("redcode-rune://{rest}"));
        }
    }
    Ok(command)
}

fn launch(dir: &Path, url: Option<&str>) -> Result<()> {
    let engine = env::var("REDCODE_DESKTOP_ENGINE")
        .ok()
        .filter(|v| !v.is_empty())
        .or_else(|| {
            let file =
                PathBuf::from(env::var_os("USERPROFILE")?).join(".red/code/state/desktop.json");
            let config: Value = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
            Some(config["engine"].as_str()?.to_owned())
        });
    desktop_command(dir, engine.as_deref(), url)?
        .env("REDCODE_DESKTOP_CLI", dir.join("redcode.exe"))
        .env_remove("REDCODE_DESKTOP_CLI_DEV")
        .env_remove("REDCODE_DESKTOP_SERVER_CHANNEL")
        .current_dir(dir)
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}

pub fn run() -> Result<()> {
    let exe = env::current_exe()?;
    let dir = exe.parent().context("Missing executable directory")?;
    let app = Install::user()?;
    let args: Vec<_> = env::args().skip(1).collect();
    match args.as_slice() {
        [] => launch(&app.prepare(dir, true)?, None),
        [action] if action == "--open" => launch(dir, None),
        [action, link] if action == "--url" => launch(dir, Some(link)),
        [action] if action == "--uninstall" => app.uninstall(dir),
        [action] if matches!(action.as_str(), "--prepare" | "--install") => {
            let installed = app.prepare(dir, action == "--install")?;
            println!("{}", installed.display());
            Ok(())
        }
        [action] if action == "--verify" => Payload::read(dir)?.verify(dir, true),
        _ => bail!("Unsupported Redcode Setup arguments"),
    }
}
