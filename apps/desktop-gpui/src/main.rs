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
    AttachFiles, CycleAgent, CycleAgentReverse, EnterShellMode, ExitShellMode, InterruptSession,
    NewDraftSession, OpenSettings, PromptHistoryNext, PromptHistoryPrev, RedcodeDesktop,
    RefreshAll, ReopenClosedTab, SendPrompt, SendPromptAlternate, ToggleAutoApprove, ToggleSidebar,
    ToggleThreadSearch, ToggleWorkbench,
};
use persistence::load_prefs;
use redcode_app::shell::commands::keys::{Keybind, parse_keybind_for_platform};
use reddb_design_system_gpui::app::OpenCommandPalette;
use reddb_design_system_gpui::gpui::component::TitleBar;
use reddb_design_system_gpui::gpui::*;
use state::resolve_initial_endpoint;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

struct RecordedKeybinding {
    combo: String,
    context: Option<Rc<KeyBindingContextPredicate>>,
    action_name: &'static str,
}

struct AppliedDesktopKeybindings(Vec<RecordedKeybinding>);

impl Global for AppliedDesktopKeybindings {}

fn keybind_to_gpui(kb: &Keybind) -> Option<String> {
    let lower = kb.key.trim().to_ascii_lowercase();
    let key = match lower.as_str() {
        "" => return None,
        "comma" => ",",
        "plus" => "+",
        "minus" => "-",
        "period" | "dot" => ".",
        "esc" | "escape" => "escape",
        "return" | "enter" => "enter",
        "arrowup" | "up" => "up",
        "arrowdown" | "down" => "down",
        "arrowleft" | "left" => "left",
        "arrowright" | "right" => "right",
        "spacebar" | "space" | " " => "space",
        other => other,
    };
    let mut parts: Vec<&str> = Vec::with_capacity(5);
    if kb.ctrl {
        parts.push("ctrl");
    }
    if kb.meta {
        parts.push("cmd");
    }
    if kb.alt {
        parts.push("alt");
    }
    if kb.shift {
        parts.push("shift");
    }
    parts.push(key);
    Some(parts.join("-"))
}

fn resolve_combos(
    id: &str,
    defaults: &[&str],
    custom: &BTreeMap<String, String>,
) -> Vec<String> {
    if let Some(raw) = custom.get(id) {
        let trimmed = raw.trim();
        if trimmed.eq_ignore_ascii_case("none") {
            return Vec::new();
        }
        if !trimmed.is_empty() {
            let parsed: Vec<String> =
                parse_keybind_for_platform(trimmed, cfg!(target_os = "macos"))
                    .iter()
                    .filter_map(keybind_to_gpui)
                    .collect();
            if !parsed.is_empty() {
                return parsed;
            }
        }
    }
    defaults.iter().map(|s| (*s).to_owned()).collect()
}

/// Applies all default and user-customized desktop keybindings without clobbering
/// `gpui-base` input keybindings.
pub fn apply_keybindings(custom: &BTreeMap<String, String>, cx: &mut App) {
    let unbinds: Vec<KeyBinding> = cx
        .try_global::<AppliedDesktopKeybindings>()
        .map(|previous| {
            previous
                .0
                .iter()
                .filter_map(|entry| {
                    KeyBinding::load(
                        &entry.combo,
                        Box::new(Unbind(SharedString::from(entry.action_name))),
                        entry.context.clone(),
                        false,
                        None,
                        cx,
                    )
                    .ok()
                })
                .collect()
        })
        .unwrap_or_default();
    if !unbinds.is_empty() {
        cx.bind_keys(unbinds);
    }

    let input_ctx = KeyBindingContextPredicate::parse("Input").ok().map(Rc::new);
    let not_input_ctx = KeyBindingContextPredicate::parse("!Input").ok().map(Rc::new);

    let mut bindings: Vec<KeyBinding> = Vec::new();
    let mut recorded: Vec<RecordedKeybinding> = Vec::new();

    let mut register = |combo: String,
                        context: Option<Rc<KeyBindingContextPredicate>>,
                        action: Box<dyn Action>,
                        cx: &App| {
        let action_name = action.name();
        if let Ok(binding) = KeyBinding::load(&combo, action, context.clone(), false, None, cx) {
            bindings.push(binding);
            recorded.push(RecordedKeybinding {
                combo,
                context,
                action_name,
            });
        }
    };

    // SendPrompt: prevent ctrl-enter / cmd-enter from double-firing alongside TextareaState's
    // InputEvent::PressEnter { secondary: true } when an Input has focus.
    for combo in resolve_combos("send_prompt", &["ctrl-enter", "cmd-enter"], custom) {
        let ctx = if matches!(combo.as_str(), "ctrl-enter" | "cmd-enter") {
            not_input_ctx.clone()
        } else {
            None
        };
        register(combo, ctx, Box::new(SendPrompt), cx);
    }

    type KeybindSpec = (&'static str, &'static [&'static str], fn() -> Box<dyn Action>);

    // Actions bound in BOTH `None` and `Some("Input")` so gpui-base's Input context does not
    // swallow them (e.g. ctrl-f Search, ctrl-. ToggleCodeActions).
    let input_override_specs: &[KeybindSpec] = &[
        (
            "thread_search",
            &["ctrl-f", "cmd-f"],
            || Box::new(ToggleThreadSearch),
        ),
        (
            "cycle_agent",
            &["ctrl-.", "cmd-."],
            || Box::new(CycleAgent),
        ),
        (
            "cycle_agent_reverse",
            &["ctrl-shift-.", "cmd-shift-."],
            || Box::new(CycleAgentReverse),
        ),
        (
            "open_settings",
            &["ctrl-,", "cmd-,"],
            || Box::new(OpenSettings),
        ),
        (
            "attach_files",
            &["ctrl-u", "cmd-u"],
            || Box::new(AttachFiles),
        ),
    ];
    for &(id, defaults, make_action) in input_override_specs {
        for combo in resolve_combos(id, defaults, custom) {
            register(combo.clone(), None, make_action(), cx);
            if let Some(ref ictx) = input_ctx {
                register(combo, Some(ictx.clone()), make_action(), cx);
            }
        }
    }

    let global_specs: &[KeybindSpec] = &[
        (
            "send_prompt_alternate",
            &["alt-enter"],
            || Box::new(SendPromptAlternate),
        ),
        ("refresh_all", &["ctrl-r", "cmd-r"], || Box::new(RefreshAll)),
        (
            "command_palette",
            &["ctrl-k", "cmd-k"],
            || Box::new(OpenCommandPalette),
        ),
        (
            "new_session",
            &["ctrl-n", "cmd-n"],
            || Box::new(NewDraftSession),
        ),
        (
            "toggle_sidebar",
            &["ctrl-b", "cmd-b"],
            || Box::new(ToggleSidebar),
        ),
        (
            "toggle_workbench",
            &["ctrl-shift-r", "cmd-shift-r"],
            || Box::new(ToggleWorkbench),
        ),
        (
            "toggle_auto_approve",
            &["ctrl-shift-a", "cmd-shift-a"],
            || Box::new(ToggleAutoApprove),
        ),
        (
            "enter_shell_mode",
            &["ctrl-shift-x", "cmd-shift-x"],
            || Box::new(EnterShellMode),
        ),
        (
            "exit_shell_mode",
            &["ctrl-shift-e", "cmd-shift-e"],
            || Box::new(ExitShellMode),
        ),
        (
            "reopen_closed_tab",
            &["ctrl-shift-t", "cmd-shift-t"],
            || Box::new(ReopenClosedTab),
        ),
        (
            "prompt_history_prev",
            &["alt-up"],
            || Box::new(PromptHistoryPrev),
        ),
        (
            "prompt_history_next",
            &["alt-down"],
            || Box::new(PromptHistoryNext),
        ),
        (
            "interrupt_session",
            &["escape"],
            || Box::new(InterruptSession),
        ),
    ];
    for &(id, defaults, make_action) in global_specs {
        for combo in resolve_combos(id, defaults, custom) {
            register(combo, None, make_action(), cx);
        }
    }

    cx.bind_keys(bindings);
    cx.set_global(AppliedDesktopKeybindings(recorded));
}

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
        apply_keybindings(&prefs.custom_shortcuts, cx);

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
