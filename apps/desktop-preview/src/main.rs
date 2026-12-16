#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
mod windows;

#[cfg(windows)]
fn show_start_error() {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(
            hwnd: *mut std::ffi::c_void,
            text: *const u16,
            title: *const u16,
            flags: u32,
        ) -> i32;
    }
    let title: Vec<_> = "Redcode · Browser preview\0".encode_utf16().collect();
    let text: Vec<_> = "Browser preview could not start. Check the Microsoft Edge WebView2 Runtime and access to the temporary folder. You can keep using Redcode.\0".encode_utf16().collect();
    // SAFETY: both UTF-16 buffers are terminated and live until the modal call returns.
    unsafe {
        MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), 0x30);
    }
}

fn main() {
    #[cfg(windows)]
    if let Err(error) = windows::run() {
        eprintln!("Preview unavailable: {error}");
        if std::env::args().nth(1).as_deref() != Some("--self-test") {
            show_start_error();
        }
        std::process::exit(1);
    }
}
