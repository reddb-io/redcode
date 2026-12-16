//! A trusted toolbar and an isolated web surface. Only the toolbar receives an IPC endpoint.
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tao::{
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::WindowBuilder,
};
use url::Url;
use wry::{
    NewWindowResponse, PermissionResponse, Rect, WebContext, WebView, WebViewBuilder,
    dpi::{LogicalPosition, LogicalSize},
};

const CHROME: &str = include_str!(concat!(env!("OUT_DIR"), "/toolbar.html"));
const START: &str = r#"<!doctype html><html lang="en"><meta charset="utf-8">
<style>body{margin:0;background:#111216;color:#ddd;font:15px 'Segoe UI',sans-serif;display:grid;height:100vh;place-items:center}main{max-width:32em;padding:2em}b{color:#ff2056}p{line-height:1.6;color:#acb1bb}</style>
<main><b>Redcode</b><h2>Browser preview</h2><p id="description">Enter an HTTP or HTTPS address above. Select text and choose Quote selection to add a page note. Copy context when you are ready to share it.</p><p>This window has its own temporary profile. It does not grant agent control.</p></main></html>"#;

fn address(value: &str) -> Option<String> {
    if value.len() > 8192 || value.chars().any(char::is_control) {
        return None;
    }
    let url = Url::parse(value).ok()?;
    (matches!(url.scheme(), "https" | "http")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none())
    .then(|| url.to_string())
}

#[path = "workspace.rs"]
mod workspace;
enum Message {
    Frame([i32; 4]),
    Detached,
    Inspect,
    VerifyNote,
    Command(String),
    Location(String),
    Quote(u64, String),
    Test(bool),
}
fn bounds(x: u32, y: u32, w: u32, h: u32) -> Rect {
    Rect {
        position: LogicalPosition::new(x, y).into(),
        size: LogicalSize::new(w, h.max(1)).into(),
    }
}
fn notify(view: &WebView, name: &str, value: &str) {
    let _ = view.evaluate_script(&format!(
        "window.previewEvent?.({}, {})",
        json!(name),
        json!(value)
    ));
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let arg = std::env::args().nth(1);
    let test = arg.as_deref() == Some("--self-test");
    let parent = (arg.as_deref() == Some("--workspace"))
        .then(workspace::Parent::parse)
        .transpose()?;
    let initial = std::env::args()
        .nth(if parent.is_some() { 4 } else { 1 })
        .as_deref()
        .and_then(address);
    let event_loop = EventLoopBuilder::<Message>::with_user_event().build();
    let builder = WindowBuilder::new()
        .with_title("Redcode · Browser preview")
        .with_visible(false)
        .with_inner_size(tao::dpi::LogicalSize::new(1056., 744.));
    let window = if let Some(parent) = parent {
        parent.attach(builder)
    } else {
        builder.with_min_inner_size(tao::dpi::LogicalSize::new(480., 380.))
    }
    .build(&event_loop)?;
    let profile = tempfile::Builder::new()
        .prefix("redcode-private-")
        .tempdir()?;
    let mut toolbar_ctx = WebContext::new(Some(profile.path().join("toolbar")));
    let mut content_ctx = WebContext::new(Some(profile.path().join("content")));
    let proxy = event_loop.create_proxy();
    // WebView2 reports NavigateToString as a data URL. Consume the exception once,
    // before any page receives input. Never give network content access to toolbar IPC.
    let chrome_boot = std::cell::Cell::new(true);
    let content_boot = std::cell::Cell::new(initial.is_none());
    let toolbar = WebViewBuilder::new_with_web_context(&mut toolbar_ctx)
        .with_bounds(bounds(0, 0, 1056, 76))
        .with_html(CHROME)
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_permission_handler(|_| PermissionResponse::Deny)
        .with_navigation_handler(move |url| {
            chrome_boot.replace(false) && url.starts_with("data:text/html;charset=utf-8;base64,")
        })
        .with_ipc_handler(move |request| {
            if request.body().len() < 16384 {
                let _ = proxy.send_event(Message::Command(request.body().clone()));
            }
        })
        .build_as_child(&window)?;
    let page_proxy = event_loop.create_proxy();
    let builder = WebViewBuilder::new_with_web_context(&mut content_ctx)
        .with_bounds(bounds(0, 76, 1056, 668))
        .with_incognito(true)
        .with_navigation_handler(move |url| {
            (content_boot.replace(false) && url.starts_with("data:text/html;charset=utf-8;base64,"))
                || address(&url).is_some()
        })
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_download_started_handler(|_, _| false)
        .with_permission_handler(|_| PermissionResponse::Deny)
        .with_on_page_load_handler(move |_, url| {
            let _ = page_proxy.send_event(Message::Location(address(&url).unwrap_or_default()));
        });
    let page = match initial {
        Some(url) => builder.with_url(url),
        None => builder.with_html(START),
    }
    .build_as_child(&window)?;
    // The trusted toolbar measures itself after wrapping, resizing or adding quotes.
    let mut toolbar_height = 76;
    let layout = |height: u32| {
        let size = window.inner_size().to_logical::<u32>(window.scale_factor());
        let h = height.min(size.height.saturating_sub(60).max(1));
        let _ = toolbar.set_bounds(bounds(0, 0, size.width, h));
        let _ = page.set_bounds(bounds(0, h, size.width, size.height.saturating_sub(h)));
    };
    layout(toolbar_height);
    if let Some(parent) = parent {
        parent.listen(event_loop.create_proxy());
    } else if !test {
        window.set_visible(true);
    }
    let proxy = event_loop.create_proxy();
    let mut current = String::new();
    let mut revision = 0u64;
    let timeout = Instant::now() + Duration::from_secs(30);
    let check_after = |message: Message, delay: u64| {
        let check = proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(delay));
            let _ = check.send_event(message);
        });
    };
    let mut ready = false;
    // Run-return drops the views before cleaning their private data directory.
    use tao::platform::run_return::EventLoopExtRunReturn;
    let mut event_loop = event_loop;
    let code = event_loop.run_return(|event, _, flow| {
        *flow = if test {
            ControlFlow::WaitUntil(timeout)
        } else {
            ControlFlow::Wait
        };
        if test && Instant::now() >= timeout {
            *flow = ControlFlow::ExitWithCode(3);
            return;
        }
        match event {
            Event::UserEvent(Message::Detached)
            | Event::WindowEvent {
                event: WindowEvent::Destroyed,
                ..
            } => *flow = ControlFlow::Exit,
            Event::UserEvent(Message::Frame(frame)) => {
                if let Some(parent) = parent {
                    parent.place(&window, frame);
                    let visible = frame[2] > frame[0] && frame[3] > frame[1];
                    let _ = toolbar.set_visible(visible);
                    let _ = page.set_visible(visible);
                    layout(toolbar_height);
                }
            }
            Event::UserEvent(Message::Inspect) if test => {
                let check = proxy.clone();
                let _ = page.evaluate_script_with_callback(
                    r#"(() => {
                        const p = document.getElementById("description");
                        if (!p || window.ipc) return false;
                        getSelection().selectAllChildren(p);
                        return String(getSelection()).startsWith("Enter an HTTP");
                    })()"#,
                    move |value| {
                        let _ = check.send_event(if value == "true" {
                            Message::Command(json!({"command":"selection"}).to_string())
                        } else {
                            Message::Test(false)
                        });
                    },
                );
            }
            Event::UserEvent(Message::VerifyNote) if test => {
                let check = proxy.clone();
                let _ = toolbar.evaluate_script_with_callback(
                    r#"Boolean(document.querySelector('input[aria-label=Address]') &&
                        document.querySelectorAll('button').length >= 4 &&
                        document.querySelector('blockquote')?.textContent.startsWith('Enter an HTTP') &&
                        document.querySelector('textarea')?.value === '' &&
                        document.querySelector('main').offsetHeight <= window.innerHeight + 1)"#,
                    move |value| {
                        let _ = check.send_event(Message::Test(value == "true"));
                    },
                );
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => *flow = ControlFlow::Exit,
            Event::WindowEvent {
                event: WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. },
                ..
            } => layout(toolbar_height),
            Event::UserEvent(Message::Test(ok)) if test => {
                *flow = ControlFlow::ExitWithCode(if ok { 0 } else { 4 })
            }
            Event::UserEvent(Message::Location(url)) => {
                revision += 1;
                current = address(&url).unwrap_or_else(|| "about:blank".into());
                if ready {
                    notify(&toolbar, "location", &current)
                }
            }
            Event::UserEvent(Message::Quote(seq, raw)) if seq == revision => {
                if let Ok(value) = serde_json::from_str::<String>(&raw) {
                    notify(
                        &toolbar,
                        "selection",
                        &value.chars().take(2049).collect::<String>(),
                    );
                }
            }
            Event::UserEvent(Message::Command(raw)) => {
                let Ok(cmd) = serde_json::from_str::<Value>(&raw) else {
                    return;
                };
                let result = match cmd["command"].as_str().unwrap_or("") {
                    "ready" => {
                        ready = true;
                        notify(&toolbar, "location", &current);
                        if test {
                            check_after(Message::Inspect, 1500);
                        }
                        Ok(())
                    }
                    "navigate" => match cmd["value"].as_str().and_then(address) {
                        Some(url) => page.load_url(&url),
                        None => {
                            notify(
                                &toolbar,
                                "status",
                                "Enter an HTTP or HTTPS URL without credentials.",
                            );
                            return;
                        }
                    },
                    "reload" => page.reload(),
                    "back" => page.go_back(),
                    "forward" => page.go_forward(),
                    "height" => {
                        if let Some(height) = cmd["value"].as_str().and_then(|h| h.parse::<u32>().ok()) {
                            toolbar_height = height.clamp(48, 720);
                            layout(toolbar_height);
                        }
                        Ok(())
                    }
                    "expand" if test => {
                        check_after(Message::VerifyNote, 350);
                        Ok(())
                    }
                    "selection" => {
                        let proxy = proxy.clone();
                        let seq = revision;
                        page.evaluate_script_with_callback(
                            "String(window.getSelection() || '').slice(0,2049)",
                            move |s| {
                                let _ = proxy.send_event(Message::Quote(seq, s));
                            },
                        )
                    }
                    _ => return,
                };
                if result.is_err() {
                    notify(&toolbar, "status", "Browser action unavailable.")
                }
            }
            _ => {}
        }
    });
    if code != 0 {
        return Err(format!("Preview check failed ({code})").into());
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_web_origins() {
        assert!(address("https://localhost:8000/page").is_some());
        for v in [
            "file:///C:/data",
            "javascript:alert(0)",
            "redcode://session/abc",
            "https://name:pass@host/",
            "data:text/html,bad",
        ] {
            assert!(address(v).is_none())
        }
    }
}
