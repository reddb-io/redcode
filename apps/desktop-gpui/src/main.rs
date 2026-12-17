#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod agents_hub;
#[path = "../../shared/desktop_navigation.rs"]
mod desktop_navigation;
mod harness_control;
mod app;
mod app_actions;
mod composer;
mod composer_media;
mod daemon;
mod diff;
mod docks;
mod engine;
mod forms;
mod evaluator_setup;
#[path = "../../shared/reasoning_setup.rs"]
mod reasoning_setup;
#[path = "../../shared/turn_context.rs"]
mod turn_context;
#[path = "../../shared/host_tools.rs"]
mod host_tools;
#[path = "../../shared/usage_reporting.rs"]
mod usage_reporting;
mod reporting;
#[path = "../../shared/model_catalog.rs"]
mod model_catalog;
mod model_catalog_ui;
mod provider_setup;
mod home;
mod icons;
mod intelligence;
mod keep_awake;
mod markdown;
mod new_session;
mod persistence;
mod qrcode;
#[path = "../../shared/retention.rs"]
mod retention;
mod settings;
mod cli_agents;
mod settings_deep;
mod state;
mod syntax;
#[cfg(test)]
mod tests_headless;
#[cfg(test)]
mod tests_turns;
mod timeline_projection;
mod timeline_tools;
mod timeline_view;
mod view;
mod views_sub;
mod voice;
mod vt100;
mod workbench;
mod review_source;
mod workbench_deep;

use anyhow::Result;
use app::{
    AttachFiles, CloseActiveTab, CycleAgent, CycleAgentReverse, EnterShellMode, ExitShellMode,
    InterruptSession, JumpTab1, JumpTab2, JumpTab3, JumpTab4, JumpTab5, JumpTab6, JumpTab7,
    JumpTab8, JumpTab9, NavigateBack, NavigateForward, NewDraftSession, NextTab, OpenProjectFolder,
    OpenSettings, PrevTab, PromptHistoryNext, PromptHistoryPrev, RedcodeDesktop, RefreshAll,
    ReopenClosedTab, SendPrompt, SendPromptAlternate, ToggleAutoApprove, ToggleSidebar,
    ToggleThreadSearch, ToggleWorkbench, ZoomIn, ZoomOut, ZoomReset,
};
use persistence::load_prefs_async;
use redcode_app::shell::commands::keys::{Keybind, parse_keybind_for_platform};
use reddb_design_system_gpui::app::OpenCommandPalette;
use reddb_design_system_gpui::gpui::component::TitleBar;
use reddb_design_system_gpui::gpui::*;
use state::resolve_initial_endpoint;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

impl RedcodeDesktop {
    pub fn open_thread_window(&mut self, id: String, cx: &mut Context<Self>) {
        let mut prefs = self.window_preferences();
        prefs.open_tabs = vec![id.clone()];
        prefs.selected_session_id = Some(id);
        prefs.session_drafts.clear();
        prefs.auto_spawn_daemon = false;
        prefs.quit_daemon_on_exit = false;
        let skin = self.skin.clone();
        let runtime = self.runtime.clone();
        let endpoint = self.client.endpoint().clone();
        let bounds = Bounds::centered(None, size(px(1120.), px(800.)), cx);
        let result = reddb_design_system_gpui::gpui::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(920.), px(640.))),
                titlebar: Some(TitlebarOptions { title: Some("Redcode".into()), ..TitleBar::title_bar_options() }),
                ..TitleBar::window_options()
            },
            cx,
            move |window, cx| cx.new(|cx| {
                let mut app = RedcodeDesktop::new(skin, runtime, endpoint, prefs, window, cx);
                app.detached = true;
                app
            }),
        );
        if let Err(error) = result {
            self.status_banner = Some(format!("Could not open session window: {error}"));
            cx.notify();
        }
    }
}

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
        ("close_tab", &["ctrl-w", "cmd-w"], || Box::new(CloseActiveTab)),
        ("next_tab", &["ctrl-tab", "ctrl-alt-right"], || Box::new(NextTab)),
        ("prev_tab", &["ctrl-shift-tab", "ctrl-alt-left"], || Box::new(PrevTab)),
        ("nav_back", &["alt-left", "cmd-["], || Box::new(NavigateBack)),
        ("nav_forward", &["alt-right", "cmd-]"], || Box::new(NavigateForward)),
        ("open_project", &["ctrl-o", "cmd-o"], || Box::new(OpenProjectFolder)),
        ("jump_tab_1", &["ctrl-1", "cmd-1"], || Box::new(JumpTab1)),
        ("jump_tab_2", &["ctrl-2", "cmd-2"], || Box::new(JumpTab2)),
        ("jump_tab_3", &["ctrl-3", "cmd-3"], || Box::new(JumpTab3)),
        ("jump_tab_4", &["ctrl-4", "cmd-4"], || Box::new(JumpTab4)),
        ("jump_tab_5", &["ctrl-5", "cmd-5"], || Box::new(JumpTab5)),
        ("jump_tab_6", &["ctrl-6", "cmd-6"], || Box::new(JumpTab6)),
        ("jump_tab_7", &["ctrl-7", "cmd-7"], || Box::new(JumpTab7)),
        ("jump_tab_8", &["ctrl-8", "cmd-8"], || Box::new(JumpTab8)),
        ("jump_tab_9", &["ctrl-9", "cmd-9"], || Box::new(JumpTab9)),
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
        ("zoom_in", &["ctrl-=", "cmd-=", "ctrl-+", "cmd-+"], || Box::new(ZoomIn)),
        ("zoom_out", &["ctrl--", "cmd--"], || Box::new(ZoomOut)),
        ("zoom_reset", &["ctrl-0", "cmd-0"], || Box::new(ZoomReset)),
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

fn has_cli_flag(flag: &str) -> bool {
    std::env::args().skip(1).any(|a| a == flag)
}

struct BareDsTestWindow {
    skin: reddb_design_system_gpui::Appearance,
    workspace: reddb_design_system_gpui::app::ApplicationWorkspace,
    clicks: usize,
}

impl BareDsTestWindow {
    fn new(skin: reddb_design_system_gpui::Appearance, cx: &mut Context<Self>) -> Self {
        let workspace = reddb_design_system_gpui::app::ApplicationWorkspace::new(
            "bare-ds-workspace",
            "DS Bare Resize Test",
            "Navigation",
            cx,
        );
        Self {
            skin,
            workspace,
            clicks: 0,
        }
    }
}

impl Render for BareDsTestWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use reddb_design_system_gpui::{
            ControlSize, TextRole,
            base::{Button, ButtonVariant, Card, Heading, Text},
        };
        let a = self.skin.clone();
        let s = a.spatial();
        let content = div()
            .size_full()
            .p(s.inset_lg())
            .flex()
            .items_center()
            .justify_center()
            .child(
                div().w(px(460.)).child(
                    Card::new(&a).child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(s.gap_sm())
                            .child(Heading::new(&a, "Bare Design System Window (--bare-ds-test)"))
                            .child(
                                Text::new(
                                    &a,
                                    "Zero RedCode app state, zero daemon, zero markdown, zero lists. Resize this window to isolate Windows WM_SIZE / DirectX ResizeBuffers latency in gpui-pre-windows.",
                                )
                                .role(TextRole::Body)
                                .muted(true),
                            )
                            .child(
                                Button::new(
                                    &a,
                                    "bare-ds-btn",
                                    format!("Test click ({})", self.clicks),
                                )
                                .variant(ButtonVariant::Primary)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.clicks += 1;
                                    cx.notify();
                                })),
                            ),
                    ),
                ),
            )
            .into_any_element();

        let body = self.workspace.frame(&a).content(content);
        a.canvas()
            .size_full()
            .flex()
            .flex_col()
            .child(TitleBar::new().child(Text::new(&a, "RedDB Design System — Bare Resize Test").role(TextRole::Caption)))
            .child(div().flex_1().min_h_0().w_full().child(body))
    }
}

fn main() -> Result<()> {
    reddb_design_system_gpui::gpui::live_perf::init_from_env();
    if has_cli_flag("--perf-trace") {
        reddb_design_system_gpui::gpui::live_perf::enable(
            std::env::temp_dir().join("redcode-gpui-perf.log"),
        );
    }
    let bare_ds_test = has_cli_flag("--bare-ds-test");
    let pending_link = std::env::args().skip(1)
        .find(|s| s.get(..10).is_some_and(|prefix| prefix.eq_ignore_ascii_case("redcode://")))
        .map(|s| redcode_desktop_link::parse(&s).ok_or_else(|| anyhow::anyhow!("Invalid Redcode link")))
        .transpose()?;
    let endpoint = resolve_initial_endpoint(parse_cli_url());
    let runtime = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .max_blocking_threads(4)
            .thread_name("redcode-io")
            .enable_all()
            .build()?,
    );
    // A read-only check of the packaged client, using the same service probe as the window.
    if has_cli_flag("--check-session") {
        let Some(redcode_desktop_link::Link::Session(id)) = pending_link else {
            anyhow::bail!("Expected a Redcode session link");
        };
        return runtime.block_on(async move {
            let endpoint = daemon::wait_for_service(None, std::time::Duration::from_secs(45))
                .await.map_err(anyhow::Error::msg)?;
            let client = redcode_client::RedcodeClient::new(endpoint);
            let session = client.session_info(&id).await.map_err(|e| anyhow::anyhow!("{e}"))?
                .ok_or_else(|| anyhow::anyhow!("Session not found"))?;
            println!("{}", session.id);
            Ok(())
        });
    }
    let prefs = runtime.block_on(load_prefs_async());
    let initial_scheme = prefs.parsed_scheme();
    let initial_density = prefs.parsed_density();
    let initial_motion = prefs.parsed_motion();

    if bare_ds_test {
        reddb_design_system_gpui::gpui::application()
            .with_assets(reddb_design_system_gpui::Assets::with_custom(
                icons::RedcodeAssets,
            ))
            .run(move |cx| {
                let skin = reddb_design_system_gpui::Appearance::initialize(cx, initial_scheme)
                    .region(Some(initial_density))
                    .with_motion(initial_motion);
                let bounds = Bounds::centered(None, size(px(1080.), px(720.)), cx);
                if let Err(error) = reddb_design_system_gpui::gpui::open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        window_min_size: Some(size(px(480.), px(360.))),
                        titlebar: Some(TitlebarOptions {
                            title: Some("DS Bare Resize Test".into()),
                            ..TitleBar::title_bar_options()
                        }),
                        ..TitleBar::window_options()
                    },
                    cx,
                    |_, cx| cx.new(|cx| BareDsTestWindow::new(skin, cx)),
                ) {
                    eprintln!("Could not open Bare DS Test window: {error}");
                    cx.quit();
                }
                cx.activate(true);
            });
        return Ok(());
    }

    reddb_design_system_gpui::gpui::application()
        .with_assets(reddb_design_system_gpui::Assets::with_custom(
            icons::RedcodeAssets,
        ))
        .run(move |cx| {
            let skin = reddb_design_system_gpui::Appearance::initialize(cx, initial_scheme)
                .region(Some(initial_density))
                .with_motion(initial_motion);
            syntax::install_markdown_highlighter(&skin, cx);
            apply_keybindings(&prefs.custom_shortcuts, cx);

            let win_w = prefs
                .window_width
                .unwrap_or(1320.)
                .clamp(920., 3840.);
            let win_h = prefs
                .window_height
                .unwrap_or(860.)
                .clamp(640., 2160.);
            let bounds = Bounds::centered(None, size(px(win_w), px(win_h)), cx);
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
                    cx.new(|cx| {
                        let mut app = RedcodeDesktop::new(skin, runtime, endpoint, prefs, window, cx);
                        app.pending_link = pending_link;
                        app
                    })
                },
            ) {
                eprintln!("Could not open Redcode Desktop (GPUI): {error}");
                cx.quit();
            }
            cx.activate(true);
        });

    Ok(())
}
