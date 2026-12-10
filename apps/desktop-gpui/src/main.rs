#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod daemon;
mod diff;
mod forms;
mod markdown;
mod state;
mod view;

use anyhow::Result;
use app::{InterruptSession, RedcodeDesktop, RefreshAll, SendPrompt};
use reddb_design_system_gpui::app::OpenCommandPalette;
use reddb_design_system_gpui::gpui::component::TitleBar;
use reddb_design_system_gpui::gpui::*;
use reddb_design_system_gpui::{Density, Scheme};
use state::resolve_initial_endpoint;
use std::sync::Arc;

fn parse_cli_url() -> Option<String> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--url" {
            return args.next();
        }
        if let Some(rest) = arg.strip_prefix("--url=") {
            return Some(rest.to_owned());
        }
    }
    None
}

fn main() -> Result<()> {
    let endpoint = resolve_initial_endpoint(parse_cli_url());
    let runtime = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()?,
    );

    reddb_design_system_gpui::run(Scheme::Dark, move |cx, skin| {
        let skin = skin.region(Some(Density::Compact));
        cx.bind_keys([
            KeyBinding::new("ctrl-enter", SendPrompt, None),
            KeyBinding::new("cmd-enter", SendPrompt, None),
            KeyBinding::new("ctrl-r", RefreshAll, None),
            KeyBinding::new("cmd-r", RefreshAll, None),
            KeyBinding::new("ctrl-k", OpenCommandPalette, None),
            KeyBinding::new("cmd-k", OpenCommandPalette, None),
            KeyBinding::new("escape", InterruptSession, None),
        ]);

        let bounds = Bounds::centered(None, size(px(1280.), px(840.)), cx);
        if let Err(error) = reddb_design_system_gpui::gpui::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(900.), px(640.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Redcode".into()),
                    ..TitleBar::title_bar_options()
                }),
                ..TitleBar::window_options()
            },
            cx,
            |window, cx| {
                cx.new(|cx| RedcodeDesktop::new(skin, runtime, endpoint, window, cx))
            },
        ) {
            eprintln!("Could not open Redcode Desktop (GPUI): {error}");
            cx.quit();
        }
        cx.activate(true);
    });

    Ok(())
}
