#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod agents_hub;
mod app;
mod app_actions;
mod composer;
mod composer_media;
mod daemon;
mod diff;
mod docks;
mod engine;
mod forms;
mod home;
mod icons;
mod intelligence;
mod markdown;
mod new_session;
mod persistence;
mod qrcode;
mod settings;
mod settings_deep;
mod state;
#[cfg(test)]
mod tests_headless;
mod timeline_projection;
mod timeline_tools;
mod timeline_view;
mod view;
mod voice;
mod vt100;
mod workbench;
mod workbench_deep;

use anyhow::Result;
use app::{
    CycleAgent, CycleAgentReverse, EnterShellMode, ExitShellMode, InterruptSession,
    NewDraftSession, PromptHistoryNext, PromptHistoryPrev, RedcodeDesktop, RefreshAll,
    ReopenClosedTab, SendPrompt, SendPromptAlternate, ToggleAutoApprove, ToggleSidebar,
    ToggleThreadSearch, ToggleWorkbench,
};
use persistence::load_prefs;
use reddb_design_system_gpui::app::OpenCommandPalette;
use reddb_design_system_gpui::gpui::component::TitleBar;
use reddb_design_system_gpui::gpui::*;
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
    let prefs = load_prefs();
    let initial_scheme = prefs.parsed_scheme();
    let initial_density = prefs.parsed_density();
    let initial_motion = prefs.parsed_motion();

    let runtime = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()?,
    );

    reddb_design_system_gpui::run(initial_scheme, move |cx, skin| {
        let skin = skin
            .region(Some(initial_density))
            .with_motion(initial_motion);
        cx.bind_keys([
            KeyBinding::new("ctrl-enter", SendPrompt, None),
            KeyBinding::new("cmd-enter", SendPrompt, None),
            KeyBinding::new("alt-enter", SendPromptAlternate, None),
            KeyBinding::new("ctrl-r", RefreshAll, None),
            KeyBinding::new("cmd-r", RefreshAll, None),
            KeyBinding::new("ctrl-k", OpenCommandPalette, None),
            KeyBinding::new("cmd-k", OpenCommandPalette, None),
            KeyBinding::new("ctrl-n", NewDraftSession, None),
            KeyBinding::new("cmd-n", NewDraftSession, None),
            KeyBinding::new("ctrl-b", ToggleSidebar, None),
            KeyBinding::new("cmd-b", ToggleSidebar, None),
            KeyBinding::new("ctrl-shift-r", ToggleWorkbench, None),
            KeyBinding::new("cmd-shift-r", ToggleWorkbench, None),
            KeyBinding::new("ctrl-shift-a", ToggleAutoApprove, None),
            KeyBinding::new("cmd-shift-a", ToggleAutoApprove, None),
            KeyBinding::new("ctrl-shift-x", EnterShellMode, None),
            KeyBinding::new("cmd-shift-x", EnterShellMode, None),
            KeyBinding::new("ctrl-shift-e", ExitShellMode, None),
            KeyBinding::new("cmd-shift-e", ExitShellMode, None),
            KeyBinding::new("ctrl-.", CycleAgent, None),
            KeyBinding::new("cmd-.", CycleAgent, None),
            KeyBinding::new("ctrl-shift-.", CycleAgentReverse, None),
            KeyBinding::new("cmd-shift-.", CycleAgentReverse, None),
            KeyBinding::new("ctrl-shift-t", ReopenClosedTab, None),
            KeyBinding::new("cmd-shift-t", ReopenClosedTab, None),
            KeyBinding::new("ctrl-f", ToggleThreadSearch, None),
            KeyBinding::new("cmd-f", ToggleThreadSearch, None),
            KeyBinding::new("alt-up", PromptHistoryPrev, None),
            KeyBinding::new("alt-down", PromptHistoryNext, None),
            KeyBinding::new("escape", InterruptSession, None),
        ]);

        let bounds = Bounds::centered(None, size(px(1320.), px(860.)), cx);
        if let Err(error) = reddb_design_system_gpui::gpui::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(920.), px(640.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Redcode".into()),
                    ..TitleBar::title_bar_options()
                }),
                ..TitleBar::window_options()
            },
            cx,
            |window, cx| {
                cx.new(|cx| RedcodeDesktop::new(skin, runtime, endpoint, prefs, window, cx))
            },
        ) {
            eprintln!("Could not open Redcode Desktop (GPUI): {error}");
            cx.quit();
        }
        cx.activate(true);
    });

    Ok(())
}
