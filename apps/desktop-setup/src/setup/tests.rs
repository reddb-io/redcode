use super::*;
use serde_json::json;

struct TestHome {
    temp: tempfile::TempDir,
    key: String,
}

impl TestHome {
    fn new() -> Result<Self> {
        let temp = tempfile::tempdir()?;
        let key = format!(
            r"Software\RedcodeSetupTest-{}",
            temp.path().file_name().unwrap().to_string_lossy()
        );
        Ok(Self { temp, key })
    }

    fn app(&self) -> Result<Install> {
        Ok(Install {
            root: self
                .temp
                .path()
                .join("Local ' João/Programs/Redcode Native"),
            shortcut: self.temp.path().join("Menu/Redcode Native.lnk"),
            registry: RegKey::predef(HKEY_CURRENT_USER)
                .create_subkey(&self.key)?
                .0,
        })
    }

    fn package(&self, version: &str) -> Result<PathBuf> {
        let dir = self.temp.path().join(format!("archive-{version}"));
        let mut files = json!({});
        for &name in FILES {
            let path = dir.join(name);
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(&path, name)?;
            files[name] = json!({"size":name.len(),"sha256":digest(&path)?});
        }
        let manifest =
            json!({"id": OWNER, "version":version, "target":"windows-x64", "files":files});
        fs::write(dir.join(MANIFEST), manifest.to_string())?;
        Ok(dir)
    }
}

impl Drop for TestHome {
    fn drop(&mut self) {
        let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(&self.key);
    }
}

#[test]
fn native_setup_installs_updates_and_uninstalls_only_owned_files() -> Result<()> {
    let home = TestHome::new()?;
    let app = home.app()?;
    let first = home.package("0.94.3")?;
    let installed = app.prepare(&first, true)?;
    assert_eq!(app.prepare(&first, false)?, installed);
    assert!(app.shortcut.is_file());
    assert!(!installed.join("desktop").exists());
    assert!(installed.join(GPUI).is_file() && installed.join(RUNE).is_file());
    let key = format!(r"{PROTOCOL}\shell\open\command");
    let command = app.registry.open_subkey(&key)?.get_value::<String, _>("")?;
    assert_eq!(command, handler(&installed));
    fs::remove_dir_all(&first)?;
    assert_eq!(app.prepare(&installed, false)?, installed);
    fs::write(installed.join("personal.txt"), "preserve")?;
    let next = app.prepare(&home.package("0.94.4")?, true)?;
    assert!(installed.join("personal.txt").is_file());
    assert!(!installed.join(SETUP).exists());
    assert_eq!(
        app.registry.open_subkey(&key)?.get_value::<String, _>("")?,
        handler(&next)
    );
    let held = fs::File::open(next.join(RUNE))?;
    assert!(app.uninstall(&next).is_err());
    assert!(app.shortcut.exists());
    drop(held);
    app.uninstall(&next)?;
    assert!(installed.join("personal.txt").is_file());
    assert!(!app.shortcut.exists() && !next.exists());
    assert!(app.registry.open_subkey(UNINSTALL).is_err());
    assert!(app.registry.open_subkey(PROTOCOL).is_err());
    Ok(())
}

#[test]
fn rejects_bad_packages_before_registration_and_preserves_newer_handlers() -> Result<()> {
    let home = TestHome::new()?;
    let app = home.app()?;
    let source = home.package("0.94.3")?;
    fs::write(source.join(RUNE), vec![0; RUNE.len()])?;
    assert!(app.prepare(&source, true).is_err());
    assert!(app.registry.open_subkey(PROTOCOL).is_err());
    assert!(!app.shortcut.exists());
    let installed = app.prepare(&home.package("0.94.4")?, true)?;
    let key = format!(r"{PROTOCOL}\shell\open\command");
    app.registry
        .create_subkey(&key)?
        .0
        .set_value("", &"another installation")?;
    app.uninstall(&installed)?;
    assert_eq!(
        app.registry.open_subkey(&key)?.get_value::<String, _>("")?,
        "another installation"
    );
    Ok(())
}

#[test]
fn refresh_repairs_known_files_from_a_verified_archive() -> Result<()> {
    let home = TestHome::new()?;
    let app = home.app()?;
    let archive = home.package("0.94.3")?;
    let dir = app.prepare(&archive, true)?;
    fs::write(dir.join("personal.txt"), "preserve")?;
    fs::remove_file(dir.join(GPUI))?;
    fs::write(dir.join(RUNE), vec![0; RUNE.len()])?;
    assert!(app.prepare(&archive, false).is_err());
    assert!(app.prepare(&dir, true).is_err());
    fs::write(archive.join(GPUI), "invalid")?;
    assert!(app.prepare(&archive, true).is_err());
    assert!(!dir.join(GPUI).exists());
    fs::write(archive.join(GPUI), GPUI)?;
    assert_eq!(app.prepare(&archive, true)?, dir);
    Payload::read(&dir)?.verify(&dir, true)?;
    assert_eq!(fs::read_to_string(dir.join("personal.txt"))?, "preserve");
    Ok(())
}

#[test]
fn uninstall_restores_a_working_legacy_link_after_native_upgrades() -> Result<()> {
    let home = TestHome::new()?;
    let app = home.app()?;
    let base = app.root.parent().unwrap().join("Redcode");
    let exe = base.join(r"app\0.92.16-windows-x64\desktop\Redcode.exe");
    fs::create_dir_all(exe.parent().unwrap())?;
    fs::write(
        base.join(".redcode-desktop.json"),
        r#"{"id":"io.reddb.redcode"}"#,
    )?;
    fs::write(&exe, "legacy")?;
    let old = format!("\"{}\" \"%1\"", exe.display());
    let key = format!(r"{PROTOCOL}\shell\open\command");
    app.registry.create_subkey(&key)?.0.set_value("", &old)?;
    assert!(app.previous_app(&format!("{old} --extra")).is_none());
    assert!(app.previous_app(r#""C:\Temp\Redcode.exe" "%1""#).is_none());
    app.prepare(&home.package("0.94.3")?, true)?;
    let installed = app.prepare(&home.package("0.94.4")?, true)?;
    app.uninstall(&installed)?;
    assert_eq!(
        app.registry.open_subkey(&key)?.get_value::<String, _>("")?,
        old
    );
    let installed = app.prepare(&home.package("0.94.5")?, true)?;
    fs::remove_file(exe)?;
    app.uninstall(&installed)?;
    assert!(app.registry.open_subkey(PROTOCOL).is_err());
    Ok(())
}

#[test]
fn rejects_unowned_root() -> Result<()> {
    let home = TestHome::new()?;
    let app = home.app()?;
    fs::create_dir_all(&app.root)?;
    fs::write(app.root.join("mine"), "hello")?;
    assert!(app.prepare(&home.package("0.94.3")?, true).is_err());
    assert_eq!(fs::read_to_string(app.root.join("mine"))?, "hello");
    Ok(())
}

#[test]
fn links_are_one_argument_and_keep_their_query() {
    let root = Path::new("test");
    let callback = "REDCODE://console/authorized?window=abc%202&k=2";
    let command = desktop_command(root, Some("native"), Some(callback)).unwrap();
    assert_eq!(command.get_program(), root.join(RUNE));
    assert_eq!(
        command.get_args().collect::<Vec<_>>(),
        ["redcode-rune://console/authorized?window=abc%202&k=2"]
    );
    for bad in [
        "https://site",
        "redcode://",
        "redcode://a\" --uninstall",
        "redcode://a\nb",
    ] {
        assert!(desktop_command(root, Some("native"), Some(bad)).is_err());
        assert!(desktop_command(root, Some("rune"), Some(bad)).is_err());
    }
}

#[test]
fn session_and_project_links_follow_the_selected_client() {
    let root = Path::new("test");
    for uri in [
        "redcode://session/ses_123",
        "redcode://open-project?directory=D%3A%5CRepo",
        "redcode://new-session?directory=/repo&prompt=hello%20there",
    ] {
        let gpui = desktop_command(root, Some("native"), Some(uri)).unwrap();
        assert_eq!(gpui.get_program(), root.join(GPUI));
        assert_eq!(gpui.get_args().collect::<Vec<_>>(), ["--link", uri]);
        let rune = desktop_command(root, None, Some(uri)).unwrap();
        assert_eq!(rune.get_program(), root.join(RUNE));
        assert_eq!(rune.get_args().count(), 1);
        assert_eq!(
            rune.get_args().next().unwrap().to_string_lossy(),
            uri.replacen("redcode:", "redcode-rune:", 1)
        );
    }
}

#[test]
fn verify_real_archive_when_supplied() -> Result<()> {
    let Some(source) = env::var_os("REDCODE_TEST_NATIVE_PACKAGE") else {
        return Ok(());
    };
    let home = TestHome::new()?;
    let app = home.app()?;
    let installed = app.prepare(Path::new(&source), true)?;
    assert!(installed.join(SETUP).is_file());
    let result = Command::new(installed.join(SETUP))
        .arg("--verify")
        .status()?;
    assert!(result.success());
    app.uninstall(&installed)?;
    Ok(())
}
