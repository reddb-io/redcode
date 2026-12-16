#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {
    eprintln!("Redcode Setup is available on Windows.");
    std::process::exit(1);
}

#[cfg(windows)]
mod setup;

#[cfg(windows)]
fn main() {
    if let Err(error) = setup::run() {
        eprintln!("Redcode Setup failed. {error:#}");
        if std::env::args_os().len() == 1
            || std::env::args_os()
                .nth(1)
                .is_some_and(|a| a == "--uninstall" || a == "--open" || a == "--url")
        {
            setup::message(&format!("{error:#}"));
        }
        std::process::exit(1);
    }
}
