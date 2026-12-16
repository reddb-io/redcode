//! M7 — Complete Searchable Settings Shell covering all 16 SettingsRootTab pages
//! from `packages/app/src/settings/pages.ts` + Multi-Server Registry + MCP Management.

use crate::app::RedcodeDesktop;
use crate::icons::{RcIcon, icon_button};
use crate::new_session::DraftWorkspaceTarget;
use crate::state::{
    ConnectionState, InspectorTab, SettingsSection, directory_basename, truncate_chars,
};
use crate::voice::{VoiceCaptureState, format_recording_elapsed};
use redcode_app::schema::voice::{VoiceMode, VoiceProvider};
use redcode_app::settings::about::notices::{crates::CRATES, fonts::FONTS, notices::NOTICES};
use redcode_app::settings::general::behavior::{
    ShellOption, ShellSelectOption, create_shell_options,
};
use redcode_app::settings::keybinds::controller::{GROUPS as KEYBIND_GROUPS, KeybindGroup};
use redcode_app::settings::voice::{MSG_MICROPHONE_DEFAULT, default_model_for_provider};
use redcode_app::shell::commands::keys::format_keybind_for_platform;
use redcode_client::PromptDelivery;
use reddb_design_system_gpui::{
    Appearance, ControlSize, Density, MotionLevel, Scheme, TextRole,
    app::{PageHeading, PropertyPanel, SettingsRow, SidebarNavigation},
    base::{
        Alert, Badge, Button, ButtonVariant, Card, CodeBlock, Disclosure, Divider, DropdownMenu,
        EmptyState, Eyebrow, Heading, Kbd, KbdSize, Link, MenuAction, StatusIndicator, Switch,
        Text, Tone,
    },
    gpui::{
        component::{
            Selectable as _, Sizable as _, Size,
            button::{Button as KitButton, ButtonVariants as _},
        },
        prelude::FluentBuilder as _,
        *,
    },
};
use serde_json::{Value, json};

struct ShortcutSpec {
    id: &'static str,
    group: KeybindGroup,
    label: &'static str,
    description: &'static str,
    default_combo: &'static str,
}

const SHORTCUT_SPECS: &[ShortcutSpec] = &[
    ShortcutSpec {
        id: "command_palette",
        group: KeybindGroup::General,
        label: "Command Palette",
        description: "Open quick command and session switcher.",
        default_combo: "Ctrl+K",
    },
    ShortcutSpec {
        id: "open_settings",
        group: KeybindGroup::General,
        label: "Open Settings",
        description: "Open the full application settings workspace.",
        default_combo: "Ctrl+,",
    },
    ShortcutSpec {
        id: "refresh_all",
        group: KeybindGroup::General,
        label: "Refresh Daemon State",
        description: "Reload sessions, diffs, and daemon status.",
        default_combo: "Ctrl+R",
    },
    ShortcutSpec {
        id: "new_session",
        group: KeybindGroup::Session,
        label: "New Draft Session",
        description: "Open the new session draft workspace.",
        default_combo: "Ctrl+N",
    },
    ShortcutSpec {
        id: "thread_search",
        group: KeybindGroup::Session,
        label: "Search in Conversation",
        description: "Find messages inside the active session timeline.",
        default_combo: "Ctrl+F",
    },
    ShortcutSpec {
        id: "toggle_auto_approve",
        group: KeybindGroup::Session,
        label: "Toggle Auto-approve Permissions",
        description: "Switch between automatic and manual tool approvals.",
        default_combo: "Ctrl+Shift+A",
    },
    ShortcutSpec {
        id: "interrupt_session",
        group: KeybindGroup::Session,
        label: "Interrupt Running Session",
        description: "Cancel active generation or close open dialogs.",
        default_combo: "Esc",
    },
    ShortcutSpec {
        id: "toggle_sidebar",
        group: KeybindGroup::Navigation,
        label: "Toggle Sidebar",
        description: "Show or hide the left sessions navigation rail.",
        default_combo: "Ctrl+B",
    },
    ShortcutSpec {
        id: "toggle_workbench",
        group: KeybindGroup::Navigation,
        label: "Toggle Right Workbench",
        description: "Show or hide the right-hand extension inspector.",
        default_combo: "Ctrl+Shift+R",
    },
    ShortcutSpec {
        id: "reopen_closed_tab",
        group: KeybindGroup::Navigation,
        label: "Reopen Closed Tab",
        description: "Restore the most recently closed session tab.",
        default_combo: "Ctrl+Shift+T",
    },
    ShortcutSpec {
        id: "cycle_agent",
        group: KeybindGroup::ModelAndAgent,
        label: "Cycle Active Agent",
        description: "Switch to the next available agent writing mode.",
        default_combo: "Ctrl+.",
    },
    ShortcutSpec {
        id: "send_prompt",
        group: KeybindGroup::Prompt,
        label: "Send Prompt / Slash Command",
        description: "Submit the active composer prompt or slash command.",
        default_combo: "Ctrl+Enter",
    },
    ShortcutSpec {
        id: "attach_files",
        group: KeybindGroup::Prompt,
        label: "Attach Files to Prompt",
        description: "Open the file picker to attach files or images to the composer.",
        default_combo: "Ctrl+U",
    },
    ShortcutSpec {
        id: "prompt_history_prev",
        group: KeybindGroup::Prompt,
        label: "Prompt History Previous",
        description: "Recall the previous submitted prompt in composer.",
        default_combo: "Alt+Up",
    },
    ShortcutSpec {
        id: "prompt_history_next",
        group: KeybindGroup::Prompt,
        label: "Prompt History Next",
        description: "Step forward in composer prompt history.",
        default_combo: "Alt+Down",
    },
];

fn normalize_combo_for_platform_formatter(combo: &str) -> String {
    let mut parts = Vec::new();
    for raw in combo.split('+') {
        let token = raw.trim();
        if token.is_empty() {
            continue;
        }
        let mapped = match token.to_ascii_lowercase().as_str() {
            "," => "comma".to_owned(),
            "esc" => "escape".to_owned(),
            "up" => "arrowup".to_owned(),
            "down" => "arrowdown".to_owned(),
            "left" => "arrowleft".to_owned(),
            "right" => "arrowright".to_owned(),
            other => other.to_owned(),
        };
        parts.push(mapped);
    }
    parts.join("+")
}

fn format_shortcut_for_platform(combo: &str) -> String {
    let normalized = normalize_combo_for_platform_formatter(combo);
    let formatted = format_keybind_for_platform(&normalized, cfg!(target_os = "macos"), None);
    if formatted.is_empty() {
        combo.to_owned()
    } else {
        formatted
    }
}

fn combo_to_keystroke(combo: &str) -> Keystroke {
    let mut modifiers = Modifiers::default();
    let mut key = String::new();
    for raw in combo.split('+') {
        let token = raw.trim();
        if token.is_empty() {
            continue;
        }
        match token.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => modifiers.control = true,
            "cmd" | "command" | "meta" | "platform" | "super" => modifiers.platform = true,
            "mod" => {
                if cfg!(target_os = "macos") {
                    modifiers.platform = true;
                } else {
                    modifiers.control = true;
                }
            }
            "alt" | "option" => modifiers.alt = true,
            "shift" => modifiers.shift = true,
            "esc" | "escape" => key = "escape".to_owned(),
            "enter" | "return" => key = "enter".to_owned(),
            "comma" => key = ",".to_owned(),
            "plus" => key = "+".to_owned(),
            "space" => key = "space".to_owned(),
            "up" | "arrowup" => key = "up".to_owned(),
            "down" | "arrowdown" => key = "down".to_owned(),
            "left" | "arrowleft" => key = "left".to_owned(),
            "right" | "arrowright" => key = "right".to_owned(),
            other => key = other.to_owned(),
        }
    }
    if key.is_empty() {
        key = combo.trim().to_ascii_lowercase();
    }
    Keystroke {
        modifiers,
        key,
        key_char: None,
    }
}

fn section_from_id(id: &str) -> Option<SettingsSection> {
    SettingsSection::ALL
        .iter()
        .copied()
        .find(|s| s.id().eq_ignore_ascii_case(id))
}

const VOICE_PROVIDERS: [VoiceProvider; 5] = [
    VoiceProvider::Openai,
    VoiceProvider::Openrouter,
    VoiceProvider::Elevenlabs,
    VoiceProvider::Deepgram,
    VoiceProvider::OpenaiCompatible,
];

fn voice_provider_id(provider: VoiceProvider) -> &'static str {
    match provider {
        VoiceProvider::Openai => "openai",
        VoiceProvider::Openrouter => "openrouter",
        VoiceProvider::Elevenlabs => "elevenlabs",
        VoiceProvider::Deepgram => "deepgram",
        VoiceProvider::OpenaiCompatible => "openai-compatible",
    }
}

fn voice_provider_label(provider: VoiceProvider) -> &'static str {
    match provider {
        VoiceProvider::Openai => "OpenAI",
        VoiceProvider::Openrouter => "OpenRouter",
        VoiceProvider::Elevenlabs => "ElevenLabs",
        VoiceProvider::Deepgram => "Deepgram",
        VoiceProvider::OpenaiCompatible => "Custom",
    }
}

fn voice_provider_from_id(id: &str) -> VoiceProvider {
    match id {
        "openrouter" => VoiceProvider::Openrouter,
        "elevenlabs" => VoiceProvider::Elevenlabs,
        "deepgram" => VoiceProvider::Deepgram,
        "openai-compatible" => VoiceProvider::OpenaiCompatible,
        _ => VoiceProvider::Openai,
    }
}

fn active_voice_provider(config: Option<&Value>) -> VoiceProvider {
    config
        .and_then(|v| v.get("voice"))
        .and_then(|v| v.get("provider"))
        .and_then(Value::as_str)
        .map(voice_provider_from_id)
        .unwrap_or(VoiceProvider::Openai)
}

fn active_voice_mode(config: Option<&Value>) -> VoiceMode {
    match config
        .and_then(|v| v.get("voice"))
        .and_then(|v| v.get("mode"))
        .and_then(Value::as_str)
    {
        Some("realtime") => VoiceMode::Realtime,
        _ => VoiceMode::Batch,
    }
}

fn update_voice_config(config: &mut Option<Value>, provider: VoiceProvider, mode: VoiceMode) {
    let root = config.get_or_insert_with(|| json!({}));
    if !root.is_object() {
        *root = json!({});
    }
    let mode_str = match mode {
        VoiceMode::Batch => "batch",
        VoiceMode::Realtime => "realtime",
    };
    if let Some(obj) = root.as_object_mut() {
        obj.insert(
            "voice".to_owned(),
            json!({
                "provider": voice_provider_id(provider),
                "mode": mode_str,
                "model": default_model_for_provider(provider),
            }),
        );
    }
}

fn resolve_default_shell_options(config: Option<&Value>) -> (Vec<ShellSelectOption>, String) {
    let detected: Vec<ShellOption> = if cfg!(windows) {
        vec![
            ShellOption {
                path: "pwsh.exe".to_owned(),
                name: "pwsh".to_owned(),
                acceptable: true,
            },
            ShellOption {
                path: "powershell.exe".to_owned(),
                name: "powershell".to_owned(),
                acceptable: true,
            },
            ShellOption {
                path: "cmd.exe".to_owned(),
                name: "cmd".to_owned(),
                acceptable: false,
            },
            ShellOption {
                path: "bash.exe".to_owned(),
                name: "bash".to_owned(),
                acceptable: true,
            },
        ]
    } else {
        vec![
            ShellOption {
                path: "/bin/zsh".to_owned(),
                name: "zsh".to_owned(),
                acceptable: true,
            },
            ShellOption {
                path: "/bin/bash".to_owned(),
                name: "bash".to_owned(),
                acceptable: true,
            },
            ShellOption {
                path: "/bin/sh".to_owned(),
                name: "sh".to_owned(),
                acceptable: false,
            },
        ]
    };
    let current = config
        .and_then(|v| v.get("shell"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let options = create_shell_options(&detected, current);
    (options, current.unwrap_or("").to_owned())
}

fn format_keystroke(ks: &Keystroke) -> Option<String> {
    let raw = ks.key.trim();
    if raw.is_empty() {
        return None;
    }
    let lower = raw.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "control"
            | "ctrl"
            | "shift"
            | "alt"
            | "option"
            | "super"
            | "meta"
            | "platform"
            | "cmd"
            | "command"
            | "win"
            | "fn"
    ) {
        return None;
    }

    let mut parts: Vec<String> = Vec::new();
    if ks.modifiers.control {
        parts.push("Ctrl".to_owned());
    }
    if ks.modifiers.platform {
        parts.push(if cfg!(target_os = "macos") {
            "Cmd".to_owned()
        } else {
            "Meta".to_owned()
        });
    }
    if ks.modifiers.alt {
        parts.push("Alt".to_owned());
    }
    if ks.modifiers.shift {
        parts.push("Shift".to_owned());
    }

    let key_label = match lower.as_str() {
        "enter" | "return" => "Enter".to_owned(),
        "escape" | "esc" => "Esc".to_owned(),
        "space" | " " => "Space".to_owned(),
        "tab" => "Tab".to_owned(),
        "backspace" => "Backspace".to_owned(),
        "delete" => "Delete".to_owned(),
        "up" | "arrowup" => "Up".to_owned(),
        "down" | "arrowdown" => "Down".to_owned(),
        "left" | "arrowleft" => "Left".to_owned(),
        "right" | "arrowright" => "Right".to_owned(),
        "pageup" => "PageUp".to_owned(),
        "pagedown" => "PageDown".to_owned(),
        "home" => "Home".to_owned(),
        "end" => "End".to_owned(),
        other if other.len() == 1 => other.to_ascii_uppercase(),
        other => {
            let mut chars = other.chars();
            let first = chars.next()?;
            format!("{}{}", first.to_ascii_uppercase(), chars.as_str())
        }
    };

    parts.push(key_label);
    Some(parts.join("+"))
}

fn effective_shortcut_combo<'a>(
    spec: &'a ShortcutSpec,
    custom: &'a std::collections::BTreeMap<String, String>,
) -> &'a str {
    custom
        .get(spec.id)
        .map(String::as_str)
        .filter(|combo| !combo.trim().is_empty())
        .unwrap_or(spec.default_combo)
}

fn shortcut_conflict_label(
    target_id: &str,
    custom: &std::collections::BTreeMap<String, String>,
) -> Option<&'static str> {
    let target = SHORTCUT_SPECS.iter().find(|s| s.id == target_id)?;
    let target_combo = effective_shortcut_combo(target, custom);
    SHORTCUT_SPECS
        .iter()
        .find(|other| {
            other.id != target_id
                && effective_shortcut_combo(other, custom).eq_ignore_ascii_case(target_combo)
        })
        .map(|other| other.label)
}

fn handle_shortcut_key_event(
    app: &mut RedcodeDesktop,
    action_id: &str,
    event: &KeyDownEvent,
    cx: &mut Context<RedcodeDesktop>,
) {
    if app.recording_shortcut_id.as_deref() != Some(action_id) {
        return;
    }
    let ks = &event.keystroke;
    let no_mods =
        !ks.modifiers.control && !ks.modifiers.alt && !ks.modifiers.shift && !ks.modifiers.platform;
    let key_lower = ks.key.trim().to_ascii_lowercase();

    if no_mods && matches!(key_lower.as_str(), "escape" | "esc") {
        app.cancel_recording_shortcut(cx);
        cx.stop_propagation();
        return;
    }
    if no_mods && matches!(key_lower.as_str(), "backspace" | "delete") {
        app.set_custom_shortcut(action_id.to_owned(), None, cx);
        cx.stop_propagation();
        return;
    }
    if let Some(combo) = format_keystroke(ks) {
        app.set_custom_shortcut(action_id.to_owned(), Some(combo), cx);
        cx.stop_propagation();
    }
}

fn settings_section_icon(sec: SettingsSection) -> RcIcon {
    match sec {
        SettingsSection::General => RcIcon::Sliders,
        SettingsSection::Appearance => RcIcon::Theme,
        SettingsSection::Voice => RcIcon::Microphone,
        SettingsSection::Notifications => RcIcon::Bell,
        SettingsSection::Shortcuts => RcIcon::Keyboard,
        SettingsSection::Projects => RcIcon::Folder,
        SettingsSection::Workspaces => RcIcon::Worktree,
        SettingsSection::Providers => RcIcon::Globe,
        SettingsSection::Models => RcIcon::Models,
        SettingsSection::Reporting => RcIcon::Activity,
        SettingsSection::AgentTools => RcIcon::Wrench,
        SettingsSection::Extensions => RcIcon::Extensions,
        SettingsSection::Servers => RcIcon::Server,
        SettingsSection::Experimental => RcIcon::Flask,
        SettingsSection::GuiExtensions => RcIcon::GridPlus,
        SettingsSection::About => RcIcon::Info,
    }
}

/// Canonical DS single-choice selector matching Electron's `<Select size="sm">` in `SettingsRow`.
/// Inherits `ControlSize`, `Density`, `Scheme`, `Theme`, and `Motion` directly from `Appearance`
/// with zero duplicated legend text.
pub(crate) fn settings_select(
    a: &Appearance,
    id: impl Into<ElementId>,
    current_label: impl Into<SharedString>,
    options: Vec<(String, String)>,
    on_select: impl Fn(String, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let current = current_label.into();
    let cb = std::rc::Rc::new(on_select);
    let actions = options
        .into_iter()
        .map(|(val, label)| {
            let cb = cb.clone();
            MenuAction::new(label, move |window, cx| cb(val.clone(), window, cx))
        })
        .collect();
    DropdownMenu::new(a, id, format!("{current} ▾"), actions).into_any_element()
}

impl RedcodeDesktop {
    pub fn render_full_settings_page(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let surface_a = a.with_control_size(ControlSize::Sm);
        let a = &surface_a;
        let p = a.palette();
        let s = a.spatial();
        let needle = self
            .settings_search_input
            .read(cx)
            .value()
            .trim()
            .to_lowercase();

        let row_hits = if needle.is_empty() {
            Vec::new()
        } else {
            crate::engine::search_settings_rows(&needle)
        };

        let visible_sections: Vec<SettingsSection> = if needle.is_empty() {
            SettingsSection::ALL.to_vec()
        } else {
            let ranked_ids = crate::engine::search_settings_section_ids(&needle);
            let mut matched: Vec<SettingsSection> = Vec::new();
            for id in ranked_ids {
                if let Some(sec) = section_from_id(id)
                    && !matched.contains(&sec)
                {
                    matched.push(sec);
                }
            }
            if matched.is_empty() {
                for &sec in &SettingsSection::ALL {
                    if sec.label().to_lowercase().contains(&needle)
                        || sec.id().to_lowercase().contains(&needle)
                    {
                        matched.push(sec);
                    }
                }
            }
            matched
        };

        let active_section = if !needle.is_empty()
            && !visible_sections.is_empty()
            && !visible_sections.contains(&self.settings_section)
        {
            visible_sections[0]
        } else {
            self.settings_section
        };

        let nav_height = a.control_height(Some(ControlSize::Sm));
        let nav_title = if needle.is_empty() {
            format!("Settings ({})", visible_sections.len())
        } else {
            format!(
                "Settings ({} · {} match{})",
                visible_sections.len(),
                row_hits.len(),
                if row_hits.len() == 1 { "" } else { "es" }
            )
        };
        let mut nav_list = SidebarNavigation::new(a, "settings-nav-list").title(nav_title);

        if visible_sections.is_empty() {
            nav_list = nav_list.child(EmptyState::new(
                a,
                "settings-search-empty",
                "No matching settings",
            ));
        } else {
            for sec in visible_sections {
                let selected = active_section == sec;
                let row_content = div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_start()
                    .gap(s.gap_sm())
                    .child(settings_section_icon(sec).render(px(14.)))
                    .child(
                        Text::new(a, sec.label())
                            .role(TextRole::Caption)
                            .medium(selected)
                            .muted(!selected),
                    );
                nav_list = nav_list.child(
                    KitButton::new(SharedString::from(format!("set-nav-{}", sec.id())))
                        .accessibility_label(sec.label())
                        .ghost()
                        .selected(selected)
                        .compact()
                        .with_size(Size::Size(nav_height))
                        .w_full()
                        .h(nav_height)
                        .px(s.inset_sm())
                        .rounded(a.radius())
                        .bg(if selected {
                            p.selected.gpui()
                        } else {
                            transparent_black()
                        })
                        .text_color(if selected {
                            p.ink.gpui()
                        } else {
                            p.muted.gpui()
                        })
                        .on_click(cx.listener(move |app, _, window, cx| {
                            app.select_settings_section(sec, window, cx);
                        }))
                        .child(row_content),
                );
            }
        }

        let mut deep_matches = div()
            .px(s.inset_sm())
            .pb(s.inset_sm())
            .flex()
            .flex_col()
            .gap(px(4.));
        if !row_hits.is_empty() {
            deep_matches = deep_matches
                .child(Divider::new(a, "settings-row-hits-div"))
                .child(Eyebrow::new(
                    a,
                    format!("Row Matches ({})", row_hits.len()),
                ));
            for (idx, hit) in row_hits.iter().take(10).enumerate() {
                if let Some(target_sec) = section_from_id(hit.section_id) {
                    let is_active = active_section == target_sec;
                    let subtitle = if hit.description.is_empty() {
                        target_sec.label().to_owned()
                    } else {
                        format!(
                            "{} · {}",
                            target_sec.label(),
                            truncate_chars(&hit.description, 36)
                        )
                    };
                    deep_matches = deep_matches.child(
                        KitButton::new(SharedString::from(format!("set-hit-{idx}")))
                            .accessibility_label(format!(
                                "{} in {}",
                                hit.title,
                                target_sec.label()
                            ))
                            .ghost()
                            .compact()
                            .selected(is_active)
                            .w_full()
                            .px(s.inset_sm())
                            .py(px(5.))
                            .rounded(a.radius())
                            .bg(if is_active {
                                p.selected.gpui()
                            } else {
                                transparent_black()
                            })
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.select_settings_section(target_sec, window, cx);
                            }))
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_col()
                                    .items_start()
                                    .gap(px(1.))
                                    .child(
                                        Text::new(a, truncate_chars(&hit.title, 28))
                                            .role(TextRole::Caption)
                                            .medium(true),
                                    )
                                    .child(
                                        Text::new(a, truncate_chars(&subtitle, 32))
                                            .role(TextRole::Caption)
                                            .muted(true),
                                    ),
                            ),
                    );
                }
            }
        }

        let nav = div()
            .id("settings-nav-scroll")
            .w(px(244.))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .border_r_1()
            .border_color(p.border.gpui())
            .bg(p.navigation.gpui())
            .flex()
            .flex_col()
            .child(
                div()
                    .px(s.inset_sm())
                    .pt(s.inset_sm())
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(div().flex_1().min_w_0().child(a.field(
                        "settings-search-field",
                        &self.settings_search_input,
                        "Search settings",
                    )))
                    .when(!needle.is_empty(), |row| {
                        row.child(icon_button(
                            a,
                            "settings-search-clear",
                            RcIcon::Close,
                            "Clear settings search",
                            false,
                            false,
                            cx.listener(|app, _, window, cx| {
                                app.settings_search_input
                                    .update(cx, |f, cx| f.set_value("", window, cx));
                                cx.notify();
                            }),
                        ))
                    }),
            )
            .child(nav_list)
            .when(!row_hits.is_empty(), |col| col.child(deep_matches));

        let detail = match active_section {
            SettingsSection::General => self.render_set_general(a, cx),
            SettingsSection::Appearance => self.render_set_appearance(a, cx),
            SettingsSection::Voice => self.render_set_voice(a, cx),
            SettingsSection::Notifications => self.render_set_notifications(a, cx),
            SettingsSection::Shortcuts => self.render_set_shortcuts(a, cx),
            SettingsSection::Projects => self.render_set_projects(a, cx),
            SettingsSection::Workspaces => self.render_set_workspaces(a, cx),
            SettingsSection::Providers => self.render_set_providers(a, cx),
            SettingsSection::Models => self.render_set_models(a, cx),
            SettingsSection::Reporting => self.render_set_reporting(a, cx),
            SettingsSection::AgentTools => self.render_set_agent_tools(a, cx),
            SettingsSection::Extensions => self.render_set_extensions(a, cx),
            SettingsSection::Servers => self.render_set_servers(a, cx),
            SettingsSection::Experimental => self.render_set_experimental(a, cx),
            SettingsSection::GuiExtensions => self.render_set_gui_extensions(a, cx),
            SettingsSection::About => self.render_set_about(a, cx),
        };

        div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .bg(p.canvas.gpui())
            .flex()
            .child(nav)
            .child(
                div()
                    .id("settings-detail-scroll")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_y_scroll()
                    .p(s.inset_lg())
                    .child(div().max_w(px(820.)).child(detail)),
            )
            .into_any_element()
    }

    // ---------- 1. general ----------
    fn render_set_general(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let active_preset_label = match self.timeline_detail.as_str() {
            "everything" => "Everything",
            "detailed" => "Detailed",
            "quiet" => "Quiet",
            "text-only" => "Text only",
            _ => "Compact",
        };
        let weak_gen_preset = cx.entity().downgrade();
        let timeline_detail_toggle = settings_select(
            a,
            "set-gen-timeline-detail",
            active_preset_label,
            vec![
                ("everything".into(), "Everything".into()),
                ("detailed".into(), "Detailed".into()),
                ("compact".into(), "Compact".into()),
                ("quiet".into(), "Quiet".into()),
                ("text-only".into(), "Text only".into()),
            ],
            move |val, _, cx| {
                let _ = weak_gen_preset.update(cx, |app, cx| {
                    app.timeline_detail = val;
                    app.persist_prefs();
                    cx.notify();
                });
            },
        );

        let delivery_label = match self.delivery_mode {
            PromptDelivery::Queue => "Queue",
            PromptDelivery::Steer => "Steer",
        };
        let weak_gen_deliv = cx.entity().downgrade();
        let delivery_toggle = settings_select(
            a,
            "set-gen-delivery-mode",
            delivery_label,
            vec![
                ("queue".into(), "Queue".into()),
                ("steer".into(), "Steer".into()),
            ],
            move |val, _, cx| {
                let _ = weak_gen_deliv.update(cx, |app, cx| {
                    app.delivery_mode = match val.as_str() {
                        "steer" => PromptDelivery::Steer,
                        _ => PromptDelivery::Queue,
                    };
                    cx.notify();
                });
            },
        );

        let (shell_options, current_shell) =
            resolve_default_shell_options(self.server_config.as_ref());
        let shell_selected = if current_shell.is_empty() {
            "auto".to_owned()
        } else {
            current_shell
        };
        let shell_pairs: Vec<(String, String)> = shell_options
            .iter()
            .map(|opt| {
                if opt.id == "auto" {
                    ("auto".to_owned(), "Auto".to_owned())
                } else if opt.terminal_only {
                    (opt.value.clone(), format!("{} (Terminal)", opt.name))
                } else {
                    (opt.value.clone(), opt.name.clone())
                }
            })
            .collect();
        let shell_current_label = shell_pairs
            .iter()
            .find(|(v, _)| v == &shell_selected)
            .map(|(_, l)| l.clone())
            .unwrap_or_else(|| "Auto".to_owned());
        let weak_gen_shell = cx.entity().downgrade();
        let shell_toggle = settings_select(
            a,
            "set-gen-default-shell",
            shell_current_label,
            shell_pairs,
            move |val, window, cx| {
                let _ = weak_gen_shell.update(cx, |app, cx| {
                    let root = app.server_config.get_or_insert_with(|| json!({}));
                    if !root.is_object() {
                        *root = json!({});
                    }
                    let patch = if val == "auto" || val.is_empty() {
                        if let Some(obj) = root.as_object_mut() {
                            obj.remove("shell");
                        }
                        json!({ "shell": Value::Null })
                    } else {
                        if let Some(obj) = root.as_object_mut() {
                            obj.insert("shell".to_owned(), Value::String(val.clone()));
                        }
                        json!({ "shell": val.clone() })
                    };
                    let ok_msg = if val == "auto" || val.is_empty() {
                        "Default shell saved to Auto (system default).".to_owned()
                    } else {
                        format!("Default shell saved as `{val}`.")
                    };
                    app.patch_server_config(patch, ok_msg, window, cx);
                    cx.notify();
                });
            },
        );

        div()
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(PageHeading::new(a, "General Preferences").eyebrow("SETTINGS"))
            .child(
                Card::new(a)
                    .child(
                        SettingsRow::new(a, "Composer Submit Shortcut")
                            .description(
                                "Choose between Ctrl+Enter (safe multiline) or Enter to send.",
                            )
                            .control(
                                Switch::new(
                                    a,
                                    "set-send-enter",
                                    if self.send_on_enter {
                                        "Enter sends"
                                    } else {
                                        "Ctrl+Enter sends"
                                    },
                                    self.send_on_enter,
                                )
                                .on_change(cx.listener(|app, checked: &bool, _, cx| {
                                    let submit = *checked;
                                    app.send_on_enter = submit;
                                    app.composer_input.update(cx, |state, cx| {
                                        state.set_submit_on_enter(submit, cx);
                                    });
                                    app.persist_prefs();
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(
                        SettingsRow::new(a, "Default Follow-Up Delivery")
                            .description(
                                "Choose whether messages sent while a turn is running queue or steer immediately.",
                            )
                            .control(delivery_toggle),
                    )
                    .child(
                        SettingsRow::new(a, "Auto-approve Permissions")
                            .description("Automatically approve incoming tool permission requests.")
                            .control(
                                Switch::new(
                                    a,
                                    "set-auto-approve",
                                    if self.auto_approve { "Enabled" } else { "Ask" },
                                    self.auto_approve,
                                )
                                .on_change(cx.listener(|app, checked: &bool, window, cx| {
                                    if app.auto_approve != *checked {
                                        app.toggle_auto_approve(window, cx);
                                    }
                                })),
                            ),
                    )
                    .child(
                        SettingsRow::new(a, "Internal System Notices")
                            .description(
                                "Show Synthetic / Loaded AGENTS.md reminders in timeline.",
                            )
                            .control(
                                Switch::new(
                                    a,
                                    "set-sys-notices",
                                    if self.show_system_notices {
                                        "Shown"
                                    } else {
                                        "Hidden"
                                    },
                                    self.show_system_notices,
                                )
                                .on_change(cx.listener(|app, checked: &bool, _, cx| {
                                    if app.show_system_notices != *checked {
                                        app.toggle_system_notices(cx);
                                    }
                                })),
                            ),
                    )
                    .child(
                        SettingsRow::new(a, "Timeline Detail")
                            .description(
                                "Control how much reasoning and tool activity appears in the timeline.",
                            )
                            .control(timeline_detail_toggle),
                    )
                    .child(
                        SettingsRow::new(a, "Default Shell")
                            .description(
                                "Shell used by integrated terminals and agent shell tools.",
                            )
                            .control(shell_toggle),
                    ),
            )
            .into_any_element()
    }

    // ---------- 2. appearance ----------
    fn render_set_appearance(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let scheme_label = match self.skin.scheme() {
            Scheme::Dark => "Dark",
            Scheme::Light => "Light",
        };
        let weak_scheme = cx.entity().downgrade();
        let scheme_select = settings_select(
            a,
            "set-app-scheme",
            scheme_label,
            vec![
                ("dark".into(), "Dark".into()),
                ("light".into(), "Light".into()),
            ],
            move |val, _, cx| {
                let _ = weak_scheme.update(cx, |app, cx| {
                    let target = match val.as_str() {
                        "light" => Scheme::Light,
                        _ => Scheme::Dark,
                    };
                    if app.skin.scheme() != target {
                        app.toggle_scheme(cx);
                    }
                });
            },
        );

        let density_label = match self.skin.density() {
            Density::Tiny => "Tiny",
            Density::Compact => "Compact",
            Density::Comfortable => "Comfortable",
            Density::Spacious => "Spacious",
        };
        let weak_density = cx.entity().downgrade();
        let density_select = settings_select(
            a,
            "set-app-density",
            density_label,
            vec![
                ("tiny".into(), "Tiny".into()),
                ("compact".into(), "Compact".into()),
                ("comfortable".into(), "Comfortable".into()),
                ("spacious".into(), "Spacious".into()),
            ],
            move |val, _, cx| {
                let _ = weak_density.update(cx, |app, cx| {
                    let next = match val.as_str() {
                        "tiny" => Density::Tiny,
                        "compact" => Density::Compact,
                        "spacious" => Density::Spacious,
                        _ => Density::Comfortable,
                    };
                    app.set_density(next, cx);
                });
            },
        );

        let motion_label = match self.skin.motion() {
            MotionLevel::Calm => "Calm",
            MotionLevel::Tactile => "Tactile",
            MotionLevel::Expressive => "Expressive",
            MotionLevel::Playful => "Playful",
        };
        let weak_motion = cx.entity().downgrade();
        let motion_select = settings_select(
            a,
            "set-app-motion",
            motion_label,
            vec![
                ("calm".into(), "Calm".into()),
                ("tactile".into(), "Tactile".into()),
                ("expressive".into(), "Expressive".into()),
                ("playful".into(), "Playful".into()),
            ],
            move |val, _, cx| {
                let _ = weak_motion.update(cx, |app, cx| {
                    let next = match val.as_str() {
                        "calm" => MotionLevel::Calm,
                        "expressive" => MotionLevel::Expressive,
                        "playful" => MotionLevel::Playful,
                        _ => MotionLevel::Tactile,
                    };
                    app.set_motion(next, cx);
                });
            },
        );

        let detail_label = match self.timeline_detail.as_str() {
            "everything" => "Everything",
            "detailed" => "Detailed",
            "quiet" => "Quiet",
            "text-only" => "Text only",
            _ => "Compact",
        };
        let weak_detail = cx.entity().downgrade();
        let detail_select = settings_select(
            a,
            "set-app-timeline-detail",
            detail_label,
            vec![
                ("everything".into(), "Everything".into()),
                ("detailed".into(), "Detailed".into()),
                ("compact".into(), "Compact".into()),
                ("quiet".into(), "Quiet".into()),
                ("text-only".into(), "Text only".into()),
            ],
            move |val, _, cx| {
                let _ = weak_detail.update(cx, |app, cx| {
                    app.timeline_detail = val;
                    app.persist_prefs();
                    cx.notify();
                });
            },
        );

        let width_label = match self.conversation_width.as_str() {
            "wide" => "Wide",
            "full" => "Full",
            _ => "Comfortable",
        };
        let weak_width = cx.entity().downgrade();
        let width_select = settings_select(
            a,
            "set-app-conv-width",
            width_label,
            vec![
                ("comfortable".into(), "Comfortable".into()),
                ("wide".into(), "Wide".into()),
                ("full".into(), "Full".into()),
            ],
            move |val, _, cx| {
                let _ = weak_width.update(cx, |app, cx| {
                    app.conversation_width = val;
                    app.persist_prefs();
                    cx.notify();
                });
            },
        );

        div()
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(PageHeading::new(a, "Appearance").eyebrow("SETTINGS"))
            .child(
                Card::new(a)
                    .child(
                        SettingsRow::new(a, "Color Scheme")
                            .description("Switch between Dark and Light color palettes.")
                            .control(scheme_select),
                    )
                    .child(
                        SettingsRow::new(a, "Interface Density")
                            .description("Adjust spacing and control density across the interface.")
                            .control(density_select),
                    )
                    .child(
                        SettingsRow::new(a, "Motion Level")
                            .description("Control animation expressiveness across surfaces.")
                            .control(motion_select),
                    )
                    .child(
                        SettingsRow::new(a, "Timeline Detail")
                            .description("Choose how much reasoning and tool output appears inline.")
                            .control(detail_select),
                    )
                    .child(
                        SettingsRow::new(a, "Conversation Width")
                            .description("Adjust thread reading width across ultrawide displays.")
                            .control(width_select),
                    ),
            )
            .into_any_element()
    }

    // ---------- 3. voice ----------
    fn render_set_voice(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let provider = active_voice_provider(self.server_config.as_ref());
        let mode = active_voice_mode(self.server_config.as_ref());
        let default_model = default_model_for_provider(provider);

        let weak_vprov = cx.entity().downgrade();
        let provider_toggle = settings_select(
            a,
            "set-voice-provider",
            voice_provider_label(provider),
            VOICE_PROVIDERS
                .iter()
                .copied()
                .map(|p| (voice_provider_id(p).to_owned(), voice_provider_label(p).to_owned()))
                .collect(),
            move |val, window, cx| {
                let _ = weak_vprov.update(cx, |app, cx| {
                    let next_provider = voice_provider_from_id(val.as_str());
                    update_voice_config(&mut app.server_config, next_provider, VoiceMode::Batch);
                    let voice_patch = app
                        .server_config
                        .as_ref()
                        .and_then(|c| c.get("voice"))
                        .cloned()
                        .unwrap_or_else(|| {
                            json!({ "provider": voice_provider_id(next_provider), "mode": "batch" })
                        });
                    app.patch_server_config(
                        json!({ "voice": voice_patch }),
                        format!(
                            "Voice provider saved as {} (default model: {}).",
                            voice_provider_label(next_provider),
                            default_model_for_provider(next_provider)
                        ),
                        window,
                        cx,
                    );
                    cx.notify();
                });
            },
        );

        let mode_label = match mode {
            VoiceMode::Batch => "Batch",
            VoiceMode::Realtime => "Realtime",
        };
        let weak_vmode = cx.entity().downgrade();
        let mode_toggle = settings_select(
            a,
            "set-voice-mode",
            mode_label,
            vec![
                ("batch".into(), "Batch".into()),
                ("realtime".into(), "Realtime".into()),
            ],
            move |val, window, cx| {
                let _ = weak_vmode.update(cx, |app, cx| {
                    let current_provider = active_voice_provider(app.server_config.as_ref());
                    let next_mode = match val.as_str() {
                        "realtime" => VoiceMode::Realtime,
                        _ => VoiceMode::Batch,
                    };
                    update_voice_config(&mut app.server_config, current_provider, next_mode);
                    let voice_patch = app
                        .server_config
                        .as_ref()
                        .and_then(|c| c.get("voice"))
                        .cloned()
                        .unwrap_or_else(|| json!({ "mode": val }));
                    app.patch_server_config(
                        json!({ "voice": voice_patch }),
                        format!("Voice transcription mode saved ({val})."),
                        window,
                        cx,
                    );
                    cx.notify();
                });
            },
        );

        let (mic_status_label, mic_status_tone, is_recording, is_transcribing) =
            match &self.voice_state {
                VoiceCaptureState::Idle => (
                    format!("{MSG_MICROPHONE_DEFAULT} · Ready (16 kHz PCM16)"),
                    Tone::Success,
                    false,
                    false,
                ),
                VoiceCaptureState::Recording { started_epoch_ms } => {
                    let now_ms = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis() as u64)
                        .unwrap_or(*started_epoch_ms);
                    let elapsed = format_recording_elapsed(*started_epoch_ms, now_ms);
                    (
                        format!("{MSG_MICROPHONE_DEFAULT} · Recording ({elapsed})"),
                        Tone::Danger,
                        true,
                        false,
                    )
                }
                VoiceCaptureState::Transcribing => (
                    format!("{MSG_MICROPHONE_DEFAULT} · Transcribing audio…"),
                    Tone::Info,
                    false,
                    true,
                ),
                VoiceCaptureState::Error(err) => (
                    format!("{MSG_MICROPHONE_DEFAULT} · {err}"),
                    Tone::Warning,
                    false,
                    false,
                ),
            };

        div()
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                PageHeading::new(a, "Voice & Transcription")
                    .eyebrow("SETTINGS")
                    .description("Configure microphone capture, speech-to-text provider, and realtime vs batch transcription."),
            )
            .child(
                Card::new(a)
                    .child(
                        SettingsRow::new(a, "Voice Dictation")
                            .description(
                                "Enable server-backed /api/voice transcription in the composer.",
                            )
                            .control(
                                Switch::new(
                                    a,
                                    "set-voice-toggle",
                                    if self.voice_enabled {
                                        "Enabled"
                                    } else {
                                        "Disabled"
                                    },
                                    self.voice_enabled,
                                )
                                .on_change(cx.listener(|app, checked: &bool, _, cx| {
                                    app.voice_enabled = *checked;
                                    app.persist_prefs();
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(
                        SettingsRow::new(a, "Transcription Provider")
                            .description(format!("Default model: {default_model}"))
                            .control(provider_toggle),
                    )
                    .child(
                        SettingsRow::new(a, "Default Transcription Model")
                            .description(
                                "Canonical model selected automatically for the active voice provider.",
                            )
                            .control(
                                Badge::new(a, "set-voice-default-model", default_model)
                                    .tone(Tone::Info),
                            ),
                    )
                    .child(
                        SettingsRow::new(a, "Transcription Mode")
                            .description(
                                "Batch uploads 16 kHz WAV audio on stop; Realtime streams audio live when supported.",
                            )
                            .control(mode_toggle),
                    )
                    .child(
                        SettingsRow::new(a, "Microphone Input")
                            .description(format!("Active device: {MSG_MICROPHONE_DEFAULT}"))
                            .control(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap(s.gap_sm())
                                    .child(
                                        StatusIndicator::new(a, mic_status_label)
                                            .tone(mic_status_tone),
                                    )
                                    .child(
                                        Button::new(
                                            a,
                                            "set-voice-test-rec",
                                            if is_recording {
                                                "Stop & Transcribe"
                                            } else if is_transcribing {
                                                "Transcribing…"
                                            } else {
                                                "Test Voice Recording"
                                            },
                                        )
                                        .variant(if is_recording {
                                            ButtonVariant::Primary
                                        } else {
                                            ButtonVariant::Secondary
                                        })
                                        .tone(if is_recording {
                                            Tone::Danger
                                        } else {
                                            Tone::Neutral
                                        })
                                        .size(ControlSize::Sm)
                                        .disabled(is_transcribing)
                                        .on_click(cx.listener(|app, _, window, cx| {
                                            app.toggle_voice_recording(window, cx);
                                        })),
                                    ),
                            ),
                    ),
            )
            .into_any_element()
    }

    // ---------- 4. notifications ----------
    fn render_set_notifications(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        div()
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(PageHeading::new(a, "Notifications & Alerts").eyebrow("SETTINGS"))
            .child(
                Card::new(a)
                    .child(
                        SettingsRow::new(a, "Desktop Notifications")
                            .description("Alert when a background session finishes or needs approval.")
                            .control(
                                Switch::new(
                                    a,
                                    "set-notif-toggle",
                                    if self.notifications_enabled { "On" } else { "Off" },
                                    self.notifications_enabled,
                                )
                                .on_change(cx.listener(|app, checked: &bool, _, cx| {
                                    app.notifications_enabled = *checked;
                                    app.persist_prefs();
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(
                        SettingsRow::new(a, "Completion Sound")
                            .description("Play an audio chime on session completion.")
                            .control(
                                Switch::new(
                                    a,
                                    "set-sound-toggle",
                                    if self.sound_enabled { "On" } else { "Off" },
                                    self.sound_enabled,
                                )
                                .on_change(cx.listener(|app, checked: &bool, _, cx| {
                                    app.sound_enabled = *checked;
                                    app.persist_prefs();
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(
                        SettingsRow::new(a, "Agent Completions")
                            .description("Notify when a background agent run settles.")
                            .control(
                                Switch::new(
                                    a,
                                    "set-notif-agent",
                                    if self.notify_agent { "On" } else { "Off" },
                                    self.notify_agent,
                                )
                                .on_change(cx.listener(|app, checked: &bool, _, cx| {
                                    app.notify_agent = *checked;
                                    app.persist_prefs();
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(
                        SettingsRow::new(a, "Permissions & Forms")
                            .description("Notify when a tool permission or decision form needs input.")
                            .control(
                                Switch::new(
                                    a,
                                    "set-notif-perm",
                                    if self.notify_permissions { "On" } else { "Off" },
                                    self.notify_permissions,
                                )
                                .on_change(cx.listener(|app, checked: &bool, _, cx| {
                                    app.notify_permissions = *checked;
                                    app.persist_prefs();
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(
                        SettingsRow::new(a, "Errors & Disconnects")
                            .description("Notify when a session fails or daemon loses connection.")
                            .control(
                                Switch::new(
                                    a,
                                    "set-notif-err",
                                    if self.notify_errors { "On" } else { "Off" },
                                    self.notify_errors,
                                )
                                .on_change(cx.listener(|app, checked: &bool, _, cx| {
                                    app.notify_errors = *checked;
                                    app.persist_prefs();
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(
                        SettingsRow::new(a, "Test Notification")
                            .description("Preview a desktop toast and completion chime.")
                            .control(
                                Button::new(a, "set-notif-test", "Send Test Toast")
                                    .variant(ButtonVariant::Secondary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, _, cx| {
                                        app.push_toast(
                                            "Test Notification",
                                            "Redcode Desktop notifications are active.",
                                            Tone::Info,
                                            true,
                                            cx,
                                        );
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }

    // ---------- 5. shortcuts ----------
    fn render_set_shortcuts(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let mut root = div()
            .id("settings-shortcuts-root")
            .track_focus(&self.shortcut_recorder_focus)
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .when_some(self.recording_shortcut_id.clone(), |el, active_id| {
                el.on_key_down(cx.listener(move |app, event: &KeyDownEvent, _, cx| {
                    handle_shortcut_key_event(app, &active_id, event, cx);
                }))
            })
            .child(
                PageHeading::new(a, "Keyboard Shortcuts")
                    .eyebrow("SETTINGS")
                    .description(
                        "Click Record on any action to capture a custom key combination.",
                    )
                    .action(
                        Button::new(a, "sc-reset-all", "Reset all to defaults")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .disabled(
                                self.custom_shortcuts.is_empty()
                                    && self.recording_shortcut_id.is_none(),
                            )
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.reset_custom_shortcuts(cx);
                            })),
                    ),
            )
            .child(a.field(
                "sc-filter-input",
                &self.shortcuts_filter_input,
                "Search keyboard shortcuts",
            ));

        let sc_needle = self
            .shortcuts_filter_input
            .read(cx)
            .value()
            .trim()
            .to_lowercase();

        if let Some(active_id) = self.recording_shortcut_id.as_deref() {
            let action_label = SHORTCUT_SPECS
                .iter()
                .find(|spec| spec.id == active_id)
                .map(|spec| spec.label)
                .unwrap_or(active_id);
            root = root.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(s.gap_sm())
                    .child(
                        Alert::new(
                            a,
                            "sc-recording-alert",
                            format!(
                                "Capturing shortcut for \"{action_label}\" — press keys… (Esc cancels, Backspace clears)."
                            ),
                        )
                        .title("Recording Keyboard Shortcut")
                        .tone(Tone::Info),
                    )
                    .child(
                        div().flex().justify_end().child(
                            Button::new(a, "sc-cancel-recording", "Cancel Recording")
                                .variant(ButtonVariant::Ghost)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(|app, _, _, cx| {
                                    app.cancel_recording_shortcut(cx);
                                })),
                        ),
                    ),
            );
        }

        for group in KEYBIND_GROUPS {
            let group_specs: Vec<&ShortcutSpec> = SHORTCUT_SPECS
                .iter()
                .filter(|spec| {
                    spec.group == group
                        && (sc_needle.is_empty()
                            || spec.label.to_lowercase().contains(&sc_needle)
                            || spec.description.to_lowercase().contains(&sc_needle)
                            || spec.default_combo.to_lowercase().contains(&sc_needle))
                })
                .collect();
            if group_specs.is_empty() {
                continue;
            }
            let mut card = Card::new(a);
            for spec in group_specs {
                let is_recording = self.recording_shortcut_id.as_deref() == Some(spec.id);
                let is_custom = self.custom_shortcuts.contains_key(spec.id);
                let combo = effective_shortcut_combo(spec, &self.custom_shortcuts);
                let formatted = format_shortcut_for_platform(combo);
                let stroke = combo_to_keystroke(combo);
                let conflict = shortcut_conflict_label(spec.id, &self.custom_shortcuts);

                let mut controls = div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_end()
                    .gap(px(6.));

                if let Some(conflict_label) = conflict {
                    controls = controls.child(
                        Badge::new(
                            a,
                            SharedString::from(format!("sc-conflict-{}", spec.id)),
                            format!("Conflicts with {conflict_label}"),
                        )
                        .tone(Tone::Warning),
                    );
                }

                if is_recording {
                    let capture_id = spec.id.to_owned();
                    controls = controls.child(
                        div()
                            .on_key_down(cx.listener(move |app, event: &KeyDownEvent, _, cx| {
                                handle_shortcut_key_event(app, &capture_id, event, cx);
                            }))
                            .child(
                                Button::new(
                                    a,
                                    SharedString::from(format!("sc-rec-{}", spec.id)),
                                    "Press keys… (Esc cancels, Backspace clears)",
                                )
                                .variant(ButtonVariant::Primary)
                                .tone(Tone::Info)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(|app, _, _, cx| {
                                    app.cancel_recording_shortcut(cx);
                                })),
                            ),
                    );
                } else {
                    controls = controls.child(
                        Kbd::new(
                            a,
                            SharedString::from(format!("sc-kbd-{}", spec.id)),
                            stroke,
                        )
                        .size(KbdSize::Medium)
                        .label(formatted),
                    );

                    if is_custom {
                        controls = controls.child(
                            Badge::new(
                                a,
                                SharedString::from(format!("sc-custom-{}", spec.id)),
                                "Custom",
                            )
                            .tone(Tone::Info),
                        );
                        let clear_id = spec.id.to_owned();
                        controls = controls.child(
                            Button::new(
                                a,
                                SharedString::from(format!("sc-clear-{}", spec.id)),
                                "Reset",
                            )
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |app, _, _, cx| {
                                app.set_custom_shortcut(clear_id.clone(), None, cx);
                            })),
                        );
                    }

                    let rec_id = spec.id.to_owned();
                    controls = controls.child(
                        Button::new(
                            a,
                            SharedString::from(format!("sc-rec-{}", spec.id)),
                            "Record",
                        )
                        .variant(ButtonVariant::Secondary)
                        .size(ControlSize::Sm)
                        .on_click(cx.listener(move |app, _, window, cx| {
                            app.start_recording_shortcut(rec_id.clone(), cx);
                            app.shortcut_recorder_focus.focus(window, cx);
                        })),
                    );
                }

                card = card.child(
                    SettingsRow::new(a, spec.label)
                        .description(spec.description)
                        .control(controls),
                );
            }

            root = root
                .child(Eyebrow::new(a, group.as_str()))
                .child(card);
        }

        root.into_any_element()
    }

    // ---------- 6. projects & LSP ----------
    fn render_set_projects(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let mut root = div()
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(PageHeading::new(a, "Projects & LSP Status").eyebrow("SETTINGS"))
            .child(
                div()
                    .flex()
                    .gap(s.gap_sm())
                    .child(
                        Button::new(a, "set-proj-open", "+ Open Folder")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.choose_project_folder(window, cx);
                            })),
                    )
                    .child(
                        Button::new(a, "set-proj-ref", "Refresh")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.load_settings_section_data(
                                    SettingsSection::Projects,
                                    window,
                                    cx,
                                );
                            })),
                    ),
            );

        for (p_idx, proj) in self.projects.iter().enumerate() {
            let pid_ren = proj.id.clone();
            let pid_del = proj.id.clone();
            let cur_name = proj.name.clone().unwrap_or_else(|| proj.id.clone());
            let renaming = self.renaming_project_id.as_deref() == Some(proj.id.as_str());
            let mut card = Card::new(a).child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(s.gap_sm())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(Text::new(a, cur_name.clone()).role(TextRole::Body).medium(true))
                            .when_some(
                                proj.directory.clone().or(proj.worktree.clone()),
                                |c, d| c.child(Text::new(a, d).role(TextRole::Code).muted(true)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .child(
                                Button::new(
                                    a,
                                    SharedString::from(format!("proj-ren-btn-{p_idx}")),
                                    if renaming { "Cancel" } else { "Rename" },
                                )
                                .variant(ButtonVariant::Ghost)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    if app.renaming_project_id.as_deref() == Some(pid_ren.as_str())
                                    {
                                        app.renaming_project_id = None;
                                    } else {
                                        app.renaming_project_id = Some(pid_ren.clone());
                                        app.project_rename_input.update(cx, |st, cx| {
                                            st.set_value(cur_name.clone(), window, cx);
                                            st.focus(window, cx);
                                        });
                                    }
                                    cx.notify();
                                })),
                            )
                            .child(icon_button(
                                a,
                                SharedString::from(format!("proj-del-btn-{p_idx}")),
                                RcIcon::Trash,
                                "Remove project from daemon registry",
                                false,
                                false,
                                cx.listener(move |app, _, window, cx| {
                                    app.delete_project_action(pid_del.clone(), window, cx);
                                }),
                            )),
                    ),
            );
            if renaming {
                card = card.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(s.gap_sm())
                        .child(div().flex_1().min_w_0().child(a.field(
                            SharedString::from(format!("proj-ren-in-{p_idx}")),
                            &self.project_rename_input,
                            "Project name",
                        )))
                        .child(
                            Button::new(
                                a,
                                SharedString::from(format!("proj-ren-save-{p_idx}")),
                                "Save",
                            )
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.commit_rename_project(window, cx);
                            })),
                        ),
                );
            }
            root = root.child(card);
        }

        if let Some(ref lsp) = self.lsp_status {
            root = root.child(Eyebrow::new(a, "Active Language Servers (/api/lsp)"));
            let arr = lsp
                .get("data")
                .unwrap_or(lsp)
                .as_array()
                .or_else(|| lsp.get("servers").and_then(Value::as_array));
            if let Some(servers) = arr
                && !servers.is_empty()
            {
                for (li, srv) in servers.iter().take(20).enumerate() {
                    let name = srv
                        .get("name")
                        .or_else(|| srv.get("id"))
                        .and_then(Value::as_str)
                        .unwrap_or("LSP")
                        .to_owned();
                    let status = srv
                        .get("status")
                        .and_then(Value::as_str)
                        .unwrap_or("connected")
                        .to_owned();
                    let root_dir = srv.get("root").and_then(Value::as_str).map(str::to_owned);
                    root = root.child(
                        Card::new(a).child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(s.gap_sm())
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .child(Text::new(a, name).role(TextRole::Caption).medium(true))
                                        .when_some(root_dir, |c, r| {
                                            c.child(Text::new(a, r).role(TextRole::Code).muted(true))
                                        }),
                                )
                                .child(
                                    Badge::new(
                                        a,
                                        SharedString::from(format!("lsp-st-{li}")),
                                        status.clone(),
                                    )
                                    .tone(if status == "connected" || status == "ready" {
                                        Tone::Success
                                    } else {
                                        Tone::Warning
                                    }),
                                ),
                        ),
                    );
                }
            } else {
                let pretty = serde_json::to_string_pretty(lsp).unwrap_or_default();
                root = root.child(CodeBlock::new(
                    a,
                    "set-lsp-json",
                    pretty.chars().take(3000).collect::<String>(),
                ));
            }
        }
        root.into_any_element()
    }

    // ---------- 7. workspaces ----------
    fn render_set_workspaces(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let target_label = match self.draft_workspace {
            DraftWorkspaceTarget::Local => "Local",
            DraftWorkspaceTarget::CreateWorktree | DraftWorkspaceTarget::ExistingWorktree(_) => {
                "Worktree"
            }
        };
        let weak_ws_target = cx.entity().downgrade();
        let target_toggle = settings_select(
            a,
            "set-ws-default-target",
            target_label,
            vec![
                ("local".into(), "Local".into()),
                ("worktree".into(), "Worktree".into()),
            ],
            move |val, window, cx| {
                let _ = weak_ws_target.update(cx, |app, cx| {
                    app.draft_workspace = match val.as_str() {
                        "worktree" => {
                            app.load_draft_branches(window, cx);
                            DraftWorkspaceTarget::CreateWorktree
                        }
                        _ => DraftWorkspaceTarget::Local,
                    };
                    cx.notify();
                });
            },
        );

        let mut root = div()
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                PageHeading::new(a, "Workspaces & Worktrees")
                    .eyebrow("SETTINGS")
                    .description(format!(
                        "{} tracked worktree(s) in current project.",
                        self.worktrees.len()
                    ))
                    .action(
                        Button::new(a, "set-ws-refresh", "Refresh")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.load_settings_section_data(
                                    SettingsSection::Workspaces,
                                    window,
                                    cx,
                                );
                            })),
                    )
                    .action(
                        Button::new(a, "set-ws-open-hub", "Open in Agents Hub")
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.page = crate::state::Page::Harnesses;
                                app.select_agents_view(
                                    crate::state::AgentsView::Worktrees,
                                    window,
                                    cx,
                                );
                            })),
                    ),
            )
            .child(
                Card::new(a)
                    .child(
                        SettingsRow::new(a, "Default Session Environment")
                            .description(
                                "Start new sessions directly in your local checkout or in an isolated Git worktree.",
                            )
                            .control(target_toggle),
                    )
                    .child(Divider::new(a, "set-ws-create-div"))
                    .child(Eyebrow::new(a, "Create Isolated Worktree"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(s.gap_sm())
                            .child(div().flex_1().min_w_0().child(a.field(
                                "set-ws-worktree-input",
                                &self.worktree_name_input,
                                "Worktree branch or name",
                            )))
                            .child(
                                Button::new(a, "set-ws-worktree-create", "Create Worktree")
                                    .variant(ButtonVariant::Primary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.create_worktree_from_input(window, cx);
                                    })),
                            ),
                    ),
            );

        if self.worktrees.is_empty() {
            root = root.child(
                EmptyState::new(a, "set-ws-empty", "No tracked worktrees")
                    .description("Create an isolated Git worktree above or click Refresh."),
            );
        } else {
            root = root.child(Eyebrow::new(
                a,
                format!("Tracked Worktrees ({})", self.worktrees.len()),
            ));
            for (idx, wt) in self.worktrees.iter().enumerate() {
                let wt_path = wt.path.clone();
                let wt_label = directory_basename(&wt.path);
                let branch_label = wt
                    .branch
                    .clone()
                    .filter(|b| !b.trim().is_empty())
                    .unwrap_or_else(|| "detached".to_owned());
                root = root.child(
                    Card::new(a).child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(s.gap_sm())
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_wrap()
                                            .items_center()
                                            .gap(px(6.))
                                            .child(
                                                Text::new(a, wt_label)
                                                    .role(TextRole::Body)
                                                    .medium(true),
                                            )
                                            .child(
                                                Badge::new(
                                                    a,
                                                    SharedString::from(format!("ws-branch-{idx}")),
                                                    branch_label,
                                                )
                                                .tone(Tone::Info),
                                            )
                                            .when(wt.primary == Some(true), |row| {
                                                row.child(
                                                    Badge::new(
                                                        a,
                                                        SharedString::from(format!(
                                                            "ws-primary-{idx}"
                                                        )),
                                                        "Primary",
                                                    )
                                                    .tone(Tone::Success),
                                                )
                                            })
                                            .when_some(wt.dirty, |row, dirty| {
                                                row.child(
                                                    Badge::new(
                                                        a,
                                                        SharedString::from(format!(
                                                            "ws-dirty-{idx}"
                                                        )),
                                                        if dirty { "Dirty" } else { "Clean" },
                                                    )
                                                    .tone(if dirty {
                                                        Tone::Warning
                                                    } else {
                                                        Tone::Neutral
                                                    }),
                                                )
                                            }),
                                    )
                                    .child(
                                        Text::new(a, wt.path.clone())
                                            .role(TextRole::Code)
                                            .muted(true),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("ws-new-ses-{idx}")),
                                            "New Session",
                                        )
                                        .variant(ButtonVariant::Secondary)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.create_session_in(
                                                Some(wt_path.clone()),
                                                None,
                                                window,
                                                cx,
                                            );
                                        })),
                                    )
                                    .when(wt.primary != Some(true), |row| {
                                        let rm_path = wt.path.clone();
                                        row.child(icon_button(
                                            a,
                                            SharedString::from(format!("ws-rm-wt-{idx}")),
                                            RcIcon::Trash,
                                            "Remove worktree",
                                            false,
                                            false,
                                            cx.listener(move |app, _, window, cx| {
                                                app.remove_worktree_action(
                                                    rm_path.clone(),
                                                    window,
                                                    cx,
                                                );
                                            }),
                                        ))
                                    }),
                            ),
                    ),
                );
            }
        }

        root.into_any_element()
    }

    // ---------- 8. providers ----------
    fn render_set_providers(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let mut root = div()
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(PageHeading::new(a, "Model Providers").eyebrow("SETTINGS"))
            .child(self.render_provider_auth_deep(a, cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(s.gap_sm())
                    .child(div().flex_1().min_w_0().child(a.field(
                        "set-prov-api-key",
                        &self.provider_key_input,
                        "API key to connect",
                    )))
                    .child(
                        Button::new(a, "set-prov-ref", "Refresh Providers")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.load_settings_section_data(
                                    SettingsSection::Providers,
                                    window,
                                    cx,
                                );
                            })),
                    ),
            )
            .child(
                Card::new(a)
                    .child(Heading::new(a, "Connect OpenAI-Compatible / Custom Provider").level(4))
                    .child(a.field(
                        "ext-prov-name",
                        &self.ext_provider_name_input,
                        "Provider ID",
                    ))
                    .child(a.field(
                        "ext-prov-url",
                        &self.ext_provider_url_input,
                        "Base URL",
                    ))
                    .child(a.field(
                        "ext-prov-key",
                        &self.ext_provider_key_input,
                        "API Key",
                    ))
                    .child(
                        Button::new(a, "ext-prov-connect", "+ Connect Custom Provider")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.connect_external_provider_from_inputs(window, cx);
                            })),
                    ),
            );

        if self.providers.is_empty() {
            root = root.child(EmptyState::new(
                a,
                "set-prov-empty",
                "Click Refresh Providers to load /api/provider",
            ));
        } else {
            for (idx, prov) in self.providers.iter().enumerate() {
                let connected = prov.connected.unwrap_or(false)
                    || prov.status.as_deref() == Some("connected");
                let pid = prov.id.clone();
                root = root.child(
                    Card::new(a).child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(s.gap_sm())
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        Text::new(
                                            a,
                                            prov.name.clone().unwrap_or_else(|| prov.id.clone()),
                                        )
                                        .role(TextRole::Body)
                                        .medium(true),
                                    )
                                    .child(
                                        Text::new(a, prov.id.clone())
                                            .role(TextRole::Code)
                                            .muted(true),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(
                                        Badge::new(
                                            a,
                                            SharedString::from(format!("prov-st-{idx}")),
                                            if connected { "Connected" } else { "Available" },
                                        )
                                        .tone(if connected {
                                            Tone::Success
                                        } else {
                                            Tone::Neutral
                                        }),
                                    )
                                    .child({
                                        let pid_conn = pid.clone();
                                        Button::new(
                                            a,
                                            SharedString::from(format!("prov-conn-{idx}")),
                                            "Connect Key",
                                        )
                                        .variant(ButtonVariant::Secondary)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.connect_provider_key_action(
                                                pid_conn.clone(),
                                                window,
                                                cx,
                                            );
                                        }))
                                    })
                                    .child({
                                        let pid_ref = pid.clone();
                                        Button::new(
                                            a,
                                            SharedString::from(format!("prov-ref-{idx}")),
                                            "Refresh",
                                        )
                                        .variant(ButtonVariant::Ghost)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.provider_maintenance_action(
                                                pid_ref.clone(),
                                                "refresh",
                                                window,
                                                cx,
                                            );
                                        }))
                                    })
                                    .child({
                                        let pid_chk = pid.clone();
                                        Button::new(
                                            a,
                                            SharedString::from(format!("prov-chk-{idx}")),
                                            "Check",
                                        )
                                        .variant(ButtonVariant::Ghost)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.provider_maintenance_action(
                                                pid_chk.clone(),
                                                "check",
                                                window,
                                                cx,
                                            );
                                        }))
                                    })
                                    .when(connected, |row| {
                                        let pid_rm = pid.clone();
                                        row.child(icon_button(
                                            a,
                                            SharedString::from(format!("prov-rm-{idx}")),
                                            RcIcon::Trash,
                                            "Remove provider configuration",
                                            false,
                                            false,
                                            cx.listener(move |app, _, window, cx| {
                                                app.provider_maintenance_action(
                                                    pid_rm.clone(),
                                                    "remove",
                                                    window,
                                                    cx,
                                                );
                                            }),
                                        ))
                                    }),
                            ),
                    ),
                );
            }
        }
        root.into_any_element()
    }

    // ---------- 9. models ----------
    fn render_set_models(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let mut root = div()
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                PageHeading::new(a, "Model Catalog")
                    .eyebrow("SETTINGS")
                    .description(format!(
                        "{} models loaded from daemon (/api/model) · {} favorite(s).",
                        self.models.len(),
                        self.favorite_models.len()
                    ))
                    .action(
                        Button::new(a, "set-mod-refresh-cat", "Refresh Catalog")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.refresh_model_catalog_action(window, cx);
                            })),
                    ),
            )
            .child(self.render_s1s2_models_config(a, cx));

        let model_filter = self
            .settings_search_input
            .read(cx)
            .value()
            .trim()
            .to_lowercase();
        let mut ordered_models: Vec<&redcode_client::ModelInfo> = self
            .models
            .iter()
            .filter(|m| {
                model_filter.is_empty()
                    || m.name.to_lowercase().contains(&model_filter)
                    || m.id.to_lowercase().contains(&model_filter)
                    || m.provider_id.to_lowercase().contains(&model_filter)
            })
            .collect();
        ordered_models.sort_by_key(|m| u8::from(!self.favorite_models.contains(&m.id)));

        for (idx, m) in ordered_models.into_iter().take(200).enumerate() {
            let pid = m.provider_id.clone();
            let mid = m.id.clone();
            let fav_mid = m.id.clone();
            let is_fav = self.favorite_models.contains(&m.id);
            root = root.child(
                Card::new(a).child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(s.gap_sm())
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap(s.gap_sm())
                                .child(icon_button(
                                    a,
                                    SharedString::from(format!("set-mod-fav-{idx}")),
                                    if is_fav {
                                        RcIcon::StarFilled
                                    } else {
                                        RcIcon::Star
                                    },
                                    if is_fav {
                                        "Remove from favorite models"
                                    } else {
                                        "Add to favorite models"
                                    },
                                    is_fav,
                                    false,
                                    cx.listener(move |app, _, _, cx| {
                                        app.toggle_favorite_model(fav_mid.clone(), cx);
                                    }),
                                ))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .child(
                                            Text::new(a, m.name.clone())
                                                .role(TextRole::Body)
                                                .medium(true),
                                        )
                                        .child(
                                            Text::new(a, m.id.clone())
                                                .role(TextRole::Code)
                                                .muted(true),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(
                                    Badge::new(
                                        a,
                                        SharedString::from(format!("set-mod-prov-{idx}")),
                                        m.provider_id.clone(),
                                    )
                                    .tone(Tone::Neutral),
                                )
                                .child(
                                    Text::new(a, format!("{}k ctx", m.limit.context / 1000))
                                        .role(TextRole::Code)
                                        .muted(true),
                                )
                                .child({
                                    let pid_def = pid.clone();
                                    let mid_def = mid.clone();
                                    Button::new(
                                        a,
                                        SharedString::from(format!("set-def-mod-{idx}")),
                                        "Set Default",
                                    )
                                    .variant(ButtonVariant::Ghost)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(move |app, _, window, cx| {
                                        let spec = format!("{pid_def}/{mid_def}");
                                        app.patch_server_config(
                                            json!({ "model": spec }),
                                            format!("Global default model saved as {spec}."),
                                            window,
                                            cx,
                                        );
                                    }))
                                })
                                .child(
                                    Button::new(
                                        a,
                                        SharedString::from(format!("set-use-mod-{idx}")),
                                        "Use",
                                    )
                                    .variant(ButtonVariant::Secondary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(move |app, _, window, cx| {
                                        app.switch_model(
                                            redcode_client::ModelRef::new(
                                                pid.clone(),
                                                mid.clone(),
                                                None,
                                            ),
                                            window,
                                            cx,
                                        );
                                    })),
                                ),
                        ),
                ),
            );
        }
        root.into_any_element()
    }

    // ---------- 10. reporting ----------
    fn render_set_reporting(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let rep_root = self
            .usage_reporter
            .as_ref()
            .map(|v| v.get("data").unwrap_or(v));
        let enabled = rep_root
            .and_then(|v| v.get("enabled").and_then(Value::as_bool))
            .unwrap_or(false);
        let transport = rep_root
            .and_then(|v| v.get("transport").and_then(Value::as_str))
            .unwrap_or("unconfigured")
            .to_owned();
        let endpoint = rep_root
            .and_then(|v| v.get("url").and_then(Value::as_str))
            .unwrap_or("—")
            .to_owned();
        let failed_deliveries: Vec<(String, String)> = rep_root
            .and_then(|v| {
                v.get("failedDeliveries")
                    .or_else(|| v.get("deliveries"))
                    .and_then(Value::as_array)
            })
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| {
                        let id = item.get("id").and_then(Value::as_str)?.to_owned();
                        let err = item
                            .get("error")
                            .or_else(|| item.get("status"))
                            .and_then(Value::as_str)
                            .unwrap_or("failed")
                            .to_owned();
                        Some((id, err))
                    })
                    .collect()
            })
            .unwrap_or_default();

        let pretty = self
            .usage_reporter
            .as_ref()
            .and_then(|v| serde_json::to_string_pretty(v).ok())
            .unwrap_or_else(|| "Click Refresh to inspect /api/usage-reporter.".into());
        let mut root = div()
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                PageHeading::new(a, "Usage Reporting & Webhooks")
                    .eyebrow("SETTINGS")
                    .action(
                        Button::new(a, "set-rep-flush", "Flush Now")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.flush_usage_reporter_action(window, cx);
                            })),
                    )
                    .action(
                        Button::new(a, "set-rep-ref", "Refresh")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.load_settings_section_data(
                                    SettingsSection::Reporting,
                                    window,
                                    cx,
                                );
                            })),
                    ),
            )
            .child(
                PropertyPanel::new(a)
                    .title("Reporter Configuration")
                    .property("Enabled", if enabled { "Yes" } else { "No" })
                    .property("Transport", transport)
                    .property("Destination URL", endpoint)
                    .property("Failed Deliveries", failed_deliveries.len().to_string()),
            )
            .child(
                Card::new(a)
                    .child(Heading::new(a, "Configure Usage Reporter").level(4))
                    .child(
                        SettingsRow::new(a, "Enable Reporting")
                            .description("Stream anonymized or full usage events to your endpoint.")
                            .control(
                                Switch::new(
                                    a,
                                    "set-rep-en-draft",
                                    if self.usage_enabled_draft {
                                        "Enabled"
                                    } else {
                                        "Disabled"
                                    },
                                    self.usage_enabled_draft,
                                )
                                .on_change(cx.listener(|app, checked: &bool, _, cx| {
                                    app.usage_enabled_draft = *checked;
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(
                        SettingsRow::new(a, "Transport")
                            .description("Choose Webhook HTTP POST or RedDB Queue sink.")
                            .control({
                                let weak_rep = cx.entity().downgrade();
                                let label = if self.usage_transport == "reddb" {
                                    "RedDB"
                                } else {
                                    "Webhook"
                                };
                                settings_select(
                                    a,
                                    "set-rep-transport",
                                    label,
                                    vec![
                                        ("webhook".into(), "Webhook".into()),
                                        ("reddb".into(), "RedDB".into()),
                                    ],
                                    move |val, _, cx| {
                                        let _ = weak_rep.update(cx, |app, cx| {
                                            app.usage_transport = if val == "reddb" {
                                                "reddb"
                                            } else {
                                                "webhook"
                                            };
                                            cx.notify();
                                        });
                                    },
                                )
                            }),
                    )
                    .child(a.field("set-rep-url", &self.usage_url_input, "Destination URL"))
                    .child(a.field("set-rep-queue", &self.usage_queue_input, "Queue / Table"))
                    .child(a.field("set-rep-secret", &self.usage_secret_input, "Secret / Token"))
                    .child(
                        Button::new(a, "set-rep-save", "Save Configuration")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.save_usage_reporter_config(window, cx);
                            })),
                    ),
            );

        if !failed_deliveries.is_empty() {
            root = root.child(Eyebrow::new(a, "Failed Deliveries"));
            for (idx, (did, err)) in failed_deliveries.into_iter().take(12).enumerate() {
                let id_orig = did.clone();
                let id_cur = did.clone();
                root = root.child(
                    Card::new(a).child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(s.gap_sm())
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(Text::new(a, did).role(TextRole::Code).medium(true))
                                    .child(Text::new(a, err).role(TextRole::Caption).muted(true)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("rep-retry-orig-{idx}")),
                                            "Retry",
                                        )
                                        .variant(ButtonVariant::Secondary)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.retry_usage_delivery_action(
                                                id_orig.clone(),
                                                false,
                                                window,
                                                cx,
                                            );
                                        })),
                                    )
                                    .child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("rep-retry-cur-{idx}")),
                                            "Retry Current",
                                        )
                                        .variant(ButtonVariant::Ghost)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.retry_usage_delivery_action(
                                                id_cur.clone(),
                                                true,
                                                window,
                                                cx,
                                            );
                                        })),
                                    ),
                            ),
                    ),
                );
            }
        }

        root.child(CodeBlock::new(
            a,
            "set-rep-json",
            pretty.chars().take(4000).collect::<String>(),
        ))
        .into_any_element()
    }

    // ---------- 11. agent-tools & saved permissions & vault credentials ----------
    fn render_set_agent_tools(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let mut root = div()
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(PageHeading::new(a, "Agent Tools, Saved Permissions & Vault").eyebrow("SETTINGS"))
            .child(self.render_agent_tools_controls(a, cx))
            .child(
                Button::new(a, "set-at-ref", "Refresh Policies & Vault")
                    .variant(ButtonVariant::Secondary)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(|app, _, window, cx| {
                        app.load_settings_section_data(SettingsSection::AgentTools, window, cx);
                    })),
            )
            .child(Eyebrow::new(
                a,
                format!("Saved Permission Rules ({})", self.saved_permissions.len()),
            ));

        for (idx, rule) in self.saved_permissions.iter().enumerate() {
            let rid = rule.id.clone();
            root = root.child(
                Card::new(a).child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            Text::new(
                                a,
                                format!(
                                    "{} · {} ({})",
                                    rule.action.as_deref().unwrap_or("*"),
                                    rule.resource.as_deref().unwrap_or("*"),
                                    rule.effect.as_deref().unwrap_or("allow")
                                ),
                            )
                            .role(TextRole::Code),
                        )
                        .child(
                            Button::new(
                                a,
                                SharedString::from(format!("rm-perm-{idx}")),
                                "Revoke",
                            )
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.remove_saved_permission_action(rid.clone(), window, cx);
                            })),
                        ),
                ),
            );
        }

        root = root.child(Eyebrow::new(
            a,
            format!("Vault Credentials ({})", self.credentials.len()),
        ));
        for cred in &self.credentials {
            root = root.child(
                Card::new(a).child(
                    Text::new(
                        a,
                        format!(
                            "{} ({})",
                            cred.name.as_deref().unwrap_or(&cred.id),
                            cred.provider.as_deref().unwrap_or("secret")
                        ),
                    )
                    .role(TextRole::Caption),
                ),
            );
        }

        // Quick WebSearch test tool
        root = root.child(
            Card::new(a)
                .child(Eyebrow::new(a, "Daemon WebSearch Tool (/api/websearch)"))
                .child(
                    div()
                        .flex()
                        .gap(s.gap_sm())
                        .child(div().flex_1().min_w_0().child(a.field(
                            "set-ws-q",
                            &self.websearch_input,
                            "WebSearch query",
                        )))
                        .child(
                            Button::new(a, "set-ws-go", "Search")
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(|app, _, window, cx| {
                                    app.run_websearch_action(window, cx);
                                })),
                        ),
                ),
        );
        if let Some(ref ws_res) = self.websearch_result {
            let pretty = serde_json::to_string_pretty(ws_res).unwrap_or_default();
            root = root.child(CodeBlock::new(
                a,
                "set-ws-res",
                pretty.chars().take(3000).collect::<String>(),
            ));
        }

        root.into_any_element()
    }

    // ---------- 12. extensions (MCP servers & tools) ----------
    fn render_set_extensions(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let mut root = div()
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(PageHeading::new(a, "MCP Servers & Extensions").eyebrow("SETTINGS"))
            .child(
                div()
                    .flex()
                    .gap(s.gap_sm())
                    .child(
                        Button::new(a, "mcp-ref", "Refresh MCP")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.load_settings_section_data(
                                    SettingsSection::Extensions,
                                    window,
                                    cx,
                                );
                            })),
                    )
                    .child(
                        Button::new(a, "mcp-reload", "Reload Config")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.mcp_reload_action(window, cx);
                            })),
                    )
                    .child(
                        Button::new(a, "mcp-restart", "Restart All MCP")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.mcp_restart_all_action(window, cx);
                            })),
                    )
                    .child(
                        Button::new(a, "plug-check-upd", "Check Plugin Updates")
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.check_plugins_action(window, cx);
                            })),
                    ),
            )
            .child(
                Card::new(a)
                    .child(Heading::new(a, "Add / Replace MCP Server").level(4))
                    .child(
                        SettingsRow::new(a, "Transport")
                            .description("Local stdio command or remote HTTP/SSE endpoint.")
                            .control({
                                let weak_mcp = cx.entity().downgrade();
                                let label = if self.mcp_transport == "remote" {
                                    "Remote HTTP / SSE URL"
                                } else {
                                    "Local Stdio Command"
                                };
                                settings_select(
                                    a,
                                    "mcp-add-transport",
                                    label,
                                    vec![
                                        ("local".into(), "Local Stdio Command".into()),
                                        ("remote".into(), "Remote HTTP / SSE URL".into()),
                                    ],
                                    move |val, _, cx| {
                                        let _ = weak_mcp.update(cx, |app, cx| {
                                            app.mcp_transport = if val == "remote" {
                                                "remote"
                                            } else {
                                                "local"
                                            };
                                            cx.notify();
                                        });
                                    },
                                )
                            }),
                    )
                    .child(a.field("mcp-add-name", &self.mcp_name_input, "Server Name"))
                    .child(a.field(
                        "mcp-add-target",
                        &self.mcp_cmd_or_url_input,
                        "Command or URL",
                    ))
                    .child(
                        Button::new(a, "mcp-add-submit", "+ Add MCP Server")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.add_mcp_server_from_inputs(window, cx);
                            })),
                    ),
            );

        if self.mcp_servers.is_empty() {
            root = root.child(EmptyState::new(
                a,
                "mcp-empty",
                "No MCP servers loaded (click Refresh MCP)",
            ));
        } else {
            for (idx, srv) in self.mcp_servers.iter().enumerate() {
                let status = srv.status_label();
                let is_connected = status == "connected" || status == "ready";
                let name = srv.name.clone();
                root = root.child(
                    Card::new(a).child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(s.gap_sm())
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(Text::new(a, srv.name.clone()).role(TextRole::Body).medium(true))
                                    .child(
                                        Text::new(
                                            a,
                                            srv.url
                                                .clone()
                                                .or_else(|| srv.command.as_ref().map(|c| c.join(" ")))
                                                .unwrap_or_else(|| status.clone()),
                                        )
                                        .role(TextRole::Code)
                                        .muted(true),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(StatusIndicator::new(a, status).tone(if is_connected {
                                        Tone::Success
                                    } else {
                                        Tone::Warning
                                    }))
                                    .child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("mcp-tog-{idx}")),
                                            if is_connected { "Disconnect" } else { "Connect" },
                                        )
                                        .variant(ButtonVariant::Secondary)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.mcp_connect_toggle(
                                                name.clone(),
                                                !is_connected,
                                                window,
                                                cx,
                                            );
                                        })),
                                    )
                                    .child({
                                        let rm_name = srv.name.clone();
                                        icon_button(
                                            a,
                                            SharedString::from(format!("mcp-rm-{idx}")),
                                            RcIcon::Trash,
                                            "Remove MCP server",
                                            false,
                                            false,
                                            cx.listener(move |app, _, window, cx| {
                                                app.mcp_remove_action(
                                                    rm_name.clone(),
                                                    window,
                                                    cx,
                                                );
                                            }),
                                        )
                                    }),
                            ),
                    ),
                );
            }
        }

        if !self.mcp_tools.is_empty() {
            root = root.child(Eyebrow::new(
                a,
                format!("Connected MCP Tools ({})", self.mcp_tools.len()),
            ));
            for tool in self.mcp_tools.iter().take(25) {
                root = root.child(
                    Text::new(
                        a,
                        format!(
                            "• {} ({})",
                            tool.name,
                            tool.server.as_deref().unwrap_or("mcp")
                        ),
                    )
                    .role(TextRole::Caption),
                );
            }
        }
        if !self.server_plugins.is_empty() {
            root = root.child(Eyebrow::new(
                a,
                format!("Installed Plugins ({})", self.server_plugins.len()),
            ));
            for (pi, plug) in self.server_plugins.iter().enumerate() {
                let pid = plug.id.clone();
                root = root.child(
                    Card::new(a).child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(s.gap_sm())
                            .child(
                                Text::new(a, plug.name.clone().unwrap_or_else(|| plug.id.clone()))
                                    .role(TextRole::Body)
                                    .medium(true),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(
                                        Badge::new(
                                            a,
                                            SharedString::from(format!("set-plug-v-{pi}")),
                                            plug.version.clone().unwrap_or_else(|| "installed".into()),
                                        )
                                        .tone(Tone::Success),
                                    )
                                    .child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("set-plug-upd-{pi}")),
                                            "Update",
                                        )
                                        .variant(ButtonVariant::Secondary)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.update_plugin_action(pid.clone(), window, cx);
                                        })),
                                    ),
                            ),
                    ),
                );
            }
        }
        if !self.skills.is_empty() {
            root = root.child(Eyebrow::new(
                a,
                format!("Workspace Skills ({})", self.skills.len()),
            ));
            for skill in self.skills.iter().take(30) {
                root = root.child(
                    Text::new(
                        a,
                        format!(
                            "• {} — {}",
                            skill.name,
                            skill.description.as_deref().unwrap_or("Skill")
                        ),
                    )
                    .role(TextRole::Caption),
                );
            }
        }
        root.into_any_element()
    }

    // ---------- 13. servers (Multi-Server Registry + Local Daemon + Pairing) ----------
    fn render_set_servers(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let status_text = match &self.connection {
            ConnectionState::Connected(info) => format!("Connected · v{}", info.version),
            ConnectionState::Connecting => "Connecting…".into(),
            ConnectionState::Disconnected(err) => format!("Disconnected · {err}"),
        };

        let mut root = div()
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(PageHeading::new(a, "Servers, Multi-Server Registry & Pairing").eyebrow("SETTINGS"))
            .child(self.render_https_tunnel_card(a, cx))
            .child(
                Card::new(a)
                    .child(Heading::new(a, "Active Server Endpoint").level(4))
                    .child(Text::new(a, status_text).role(TextRole::Caption).muted(true))
                    .child(a.field("srv-label", &self.server_label_input, "Profile label"))
                    .child(a.field("srv-url", &self.server_url_input, "Server URL"))
                    .child(a.field("srv-pwd", &self.server_password_input, "Password"))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(s.gap_sm())
                            .child(
                                Button::new(a, "srv-connect", "Connect")
                                    .variant(ButtonVariant::Primary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.reconnect_from_inputs(window, cx);
                                    })),
                            )
                            .child(
                                Button::new(a, "srv-save-profile", "Save Server Profile")
                                    .variant(ButtonVariant::Secondary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, _, cx| {
                                        app.save_current_server_profile(cx);
                                    })),
                            )
                            .child(
                                Button::new(a, "srv-discover", "Discover Local")
                                    .variant(ButtonVariant::Secondary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.discover_local(window, cx);
                                    })),
                            )
                            .child(
                                Button::new(a, "srv-start-local", "Start Daemon")
                                    .variant(ButtonVariant::Ghost)
                                    .size(ControlSize::Sm)
                                    .disabled(self.starting_daemon)
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.start_local_daemon(window, cx);
                                    })),
                            )
                            .child(
                                Button::new(a, "srv-restart-local", "Restart Daemon")
                                    .variant(ButtonVariant::Ghost)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.restart_local_daemon_action(window, cx);
                                    })),
                            )
                            .child(
                                Button::new(a, "srv-stop-local", "Stop Daemon")
                                    .variant(ButtonVariant::Ghost)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.stop_local_daemon_action(window, cx);
                                    })),
                            ),
                    )
                    .child(
                        SettingsRow::new(a, "Auto-Start Local Daemon")
                            .description(
                                "Automatically launch the local Redcode service if not running.",
                            )
                            .control(
                                Switch::new(
                                    a,
                                    "set-auto-spawn-daemon",
                                    if self.auto_spawn_daemon {
                                        "Enabled"
                                    } else {
                                        "Disabled"
                                    },
                                    self.auto_spawn_daemon,
                                )
                                .on_change(cx.listener(|app, checked: &bool, _, cx| {
                                    app.auto_spawn_daemon = *checked;
                                    app.persist_prefs();
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(
                        SettingsRow::new(a, "Stop Daemon on Exit")
                            .description(
                                "Stop the desktop-managed local service when quitting Redcode.",
                            )
                            .control(
                                Switch::new(
                                    a,
                                    "set-quit-daemon-exit",
                                    if self.quit_daemon_on_exit {
                                        "Stop on quit"
                                    } else {
                                        "Keep running"
                                    },
                                    self.quit_daemon_on_exit,
                                )
                                .on_change(cx.listener(|app, checked: &bool, _, cx| {
                                    app.quit_daemon_on_exit = *checked;
                                    app.persist_prefs();
                                    cx.notify();
                                })),
                            ),
                    ),
            );

        root = root.child(Eyebrow::new(
            a,
            format!("Saved Servers ({})", self.saved_servers.len()),
        ));
        if self.saved_servers.is_empty() {
            root = root.child(
                Text::new(a, "No saved remote/LAN servers yet. Click Save Server Profile above.")
                    .role(TextRole::Caption)
                    .muted(true),
            );
        } else {
            for (idx, srv) in self.saved_servers.iter().enumerate() {
                let s_conn = srv.clone();
                let u_rm = srv.url.clone();
                root = root.child(
                    Card::new(a).child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(Text::new(a, srv.label.clone()).role(TextRole::Body).medium(true))
                                    .child(Text::new(a, srv.url.clone()).role(TextRole::Code).muted(true)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(px(4.))
                                    .child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("srv-use-{idx}")),
                                            "Switch",
                                        )
                                        .variant(ButtonVariant::Secondary)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.connect_saved_server(s_conn.clone(), window, cx);
                                        })),
                                    )
                                    .child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("srv-rm-{idx}")),
                                            "Remove",
                                        )
                                        .variant(ButtonVariant::Ghost)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, _, cx| {
                                            app.remove_saved_server(&u_rm, cx);
                                        })),
                                    ),
                            ),
                    ),
                );
            }
        }

        root.into_any_element()
    }

    // ---------- 14. experimental ----------
    fn render_set_experimental(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let pretty = self
            .server_config
            .as_ref()
            .and_then(|v| serde_json::to_string_pretty(v).ok())
            .unwrap_or_else(|| "Click Refresh to inspect daemon /api/config.".into());
        div()
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(PageHeading::new(a, "Experimental & Server Config").eyebrow("SETTINGS"))
            .child(
                Button::new(a, "set-exp-ref", "Refresh Config")
                    .variant(ButtonVariant::Secondary)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(|app, _, window, cx| {
                        app.load_settings_section_data(
                            SettingsSection::Experimental,
                            window,
                            cx,
                        );
                    })),
            )
            .child(CodeBlock::new(
                a,
                "set-exp-json",
                pretty.chars().take(5000).collect::<String>(),
            ))
            .into_any_element()
    }

    // ---------- 15. gui-extensions (all 18 built-in right-column extensions) ----------
    fn render_set_gui_extensions(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let mut root = div()
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                PageHeading::new(a, "GUI Extensions (18 Built-in)")
                    .eyebrow("SETTINGS")
                    .description("Enable, disable, or jump straight to any right-workbench extension."),
            )
            .child(self.render_gui_extensions_webview_card(a, cx));

        for &ext in &InspectorTab::ALL {
            let enabled = !self.disabled_extensions.contains(ext.id());
            let ext_id = ext.id().to_owned();
            root = root.child(
                Card::new(a).child(
                    SettingsRow::new(a, format!("{} ({})", ext.label(), ext.id()))
                        .description(ext.description())
                        .control(
                            div()
                                .flex()
                                .items_center()
                                .gap(s.gap_sm())
                                .child(
                                    Button::new(
                                        a,
                                        SharedString::from(format!("gext-open-{}", ext.id())),
                                        "Open",
                                    )
                                    .variant(ButtonVariant::Ghost)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(move |app, _, window, cx| {
                                        app.page = crate::state::Page::Threads;
                                        app.open_inspector_ext(ext, window, cx);
                                    })),
                                )
                                .child(
                                    Switch::new(
                                        a,
                                        SharedString::from(format!("gext-tog-{}", ext.id())),
                                        if enabled { "Enabled" } else { "Disabled" },
                                        enabled,
                                    )
                                    .on_change(cx.listener(move |app, checked: &bool, _, cx| {
                                        let currently_enabled =
                                            !app.disabled_extensions.contains(&ext_id);
                                        if currently_enabled != *checked {
                                            app.toggle_gui_extension_enabled(ext_id.clone(), cx);
                                        }
                                    })),
                                ),
                        ),
                ),
            );
        }
        root.into_any_element()
    }

    // ---------- 16. about ----------
    fn render_set_about(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let crates_summary = CRATES
            .iter()
            .map(|k| format!("{} v{} ({})", k.name, k.version, k.license))
            .collect::<Vec<_>>()
            .join("\n");
        let software_notices = NOTICES
            .iter()
            .map(|n| format!("{} — {}\n{}", n.name, n.license, n.notice))
            .collect::<Vec<_>>()
            .join("\n\n");
        let fonts_summary = FONTS
            .families
            .iter()
            .map(|f| format!("{} — {}", f.name, f.copyright.join(" · ")))
            .collect::<Vec<_>>()
            .join("\n");

        let mut root = div()
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(PageHeading::new(a, "About Redcode Desktop (Rust / GPUI)").eyebrow("SETTINGS"))
            .child(Link::new(
                a,
                "about-opencode",
                redcode_app::runtime::i18n::en::lookup("settings.about.redcode.upstream")
                    .unwrap_or("OpenCode"),
                "https://github.com/anomalyco/opencode",
                |url, _, _, cx| cx.open_url(url),
            ))
            .child(
                PropertyPanel::new(a)
                    .title("Runtime & Licensing")
                    .property("Application", "Redcode Desktop Native")
                    .property("GUI Extensions", "18 built-in")
                    .property("Agents Views", "12 built-in")
                    .property("Settings Pages", "16 built-in")
                    .property(
                        "Open-Source Crates",
                        format!("{} bundled crate notices", CRATES.len()),
                    )
                    .property(
                        "Bundled Fonts",
                        format!("{} SIL OFL 1.1 font families", FONTS.families.len()),
                    )
                    .property("Daemon Endpoint", self.client.endpoint().url.clone()),
            )
            .child(
                Disclosure::new(
                    a,
                    "about-crates-disclosure",
                    format!(
                        "Open-Source Licenses & Crates ({} crates · {} notices)",
                        CRATES.len(),
                        NOTICES.len()
                    ),
                )
                .content(
                    div()
                        .flex()
                        .flex_col()
                        .gap(s.gap_sm())
                        .child(Eyebrow::new(a, "Third-Party Software Notices"))
                        .child(CodeBlock::new(
                            a,
                            "about-software-notices",
                            software_notices,
                        ))
                        .child(Eyebrow::new(
                            a,
                            format!("Bundled Rust Crates ({})", CRATES.len()),
                        ))
                        .child(CodeBlock::new(
                            a,
                            "about-crates-list",
                            crates_summary.chars().take(4000).collect::<String>(),
                        )),
                ),
            )
            .child(
                Disclosure::new(
                    a,
                    "about-fonts-disclosure",
                    format!(
                        "Font Notices ({} families · SIL Open Font License 1.1)",
                        FONTS.families.len()
                    ),
                )
                .content(
                    div()
                        .flex()
                        .flex_col()
                        .gap(s.gap_sm())
                        .child(Eyebrow::new(a, "Included Font Families"))
                        .child(CodeBlock::new(a, "about-fonts-families", fonts_summary))
                        .child(Eyebrow::new(a, "SIL Open Font License 1.1"))
                        .child(CodeBlock::new(
                            a,
                            "about-fonts-ofl",
                            FONTS.license.chars().take(3000).collect::<String>(),
                        )),
                ),
            )
            .child(
                Button::new(a, "set-about-ref", "Load System Info (/api/system)")
                    .variant(ButtonVariant::Secondary)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(|app, _, window, cx| {
                        app.load_settings_section_data(SettingsSection::About, window, cx);
                    })),
            );

        if let Some(ref sys) = self.system_info {
            let pretty = serde_json::to_string_pretty(sys).unwrap_or_default();
            root = root.child(CodeBlock::new(
                a,
                "about-sys-json",
                pretty.chars().take(4000).collect::<String>(),
            ));
        }
        root.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[::core::prelude::v1::test]
    fn formats_keystrokes_and_ignores_bare_modifiers() {
        let ctrl_shift_k = Keystroke {
            modifiers: Modifiers {
                control: true,
                shift: true,
                ..Default::default()
            },
            key: "k".into(),
            key_char: None,
        };
        assert_eq!(format_keystroke(&ctrl_shift_k).as_deref(), Some("Ctrl+Shift+K"));

        let alt_up = Keystroke {
            modifiers: Modifiers {
                alt: true,
                ..Default::default()
            },
            key: "up".into(),
            key_char: None,
        };
        assert_eq!(format_keystroke(&alt_up).as_deref(), Some("Alt+Up"));

        let bare_ctrl = Keystroke {
            modifiers: Modifiers {
                control: true,
                ..Default::default()
            },
            key: "control".into(),
            key_char: None,
        };
        assert_eq!(format_keystroke(&bare_ctrl), None);
    }

    #[::core::prelude::v1::test]
    fn detects_custom_shortcut_conflicts() {
        let mut custom = BTreeMap::new();
        assert_eq!(shortcut_conflict_label("command_palette", &custom), None);

        custom.insert("command_palette".to_owned(), "Ctrl+F".to_owned());
        assert_eq!(
            shortcut_conflict_label("command_palette", &custom),
            Some("Search in Conversation")
        );
        assert_eq!(
            shortcut_conflict_label("thread_search", &custom),
            Some("Command Palette")
        );
    }

    #[::core::prelude::v1::test]
    fn converts_shortcut_combos_to_keystrokes_and_platform_labels() {
        let open_settings = SHORTCUT_SPECS
            .iter()
            .find(|s| s.id == "open_settings")
            .expect("open_settings shortcut present");
        assert_eq!(open_settings.default_combo, "Ctrl+,");
        assert_eq!(open_settings.group, KeybindGroup::General);

        let attach_files = SHORTCUT_SPECS
            .iter()
            .find(|s| s.id == "attach_files")
            .expect("attach_files shortcut present");
        assert_eq!(attach_files.default_combo, "Ctrl+U");
        assert_eq!(attach_files.group, KeybindGroup::Prompt);

        let ks_comma = combo_to_keystroke("Ctrl+,");
        assert!(ks_comma.modifiers.control);
        assert_eq!(ks_comma.key, ",");

        let formatted_comma = format_shortcut_for_platform("Ctrl+,");
        assert!(formatted_comma.contains(','));

        let ks_alt_up = combo_to_keystroke("Alt+Up");
        assert!(ks_alt_up.modifiers.alt);
        assert_eq!(ks_alt_up.key, "up");
        assert!(format_shortcut_for_platform("Alt+Up").contains('↑'));
    }

    #[::core::prelude::v1::test]
    fn resolves_voice_provider_defaults_and_shell_options() {
        let mut cfg = None;
        assert_eq!(active_voice_provider(cfg.as_ref()), VoiceProvider::Openai);
        assert_eq!(active_voice_mode(cfg.as_ref()), VoiceMode::Batch);

        update_voice_config(&mut cfg, VoiceProvider::Elevenlabs, VoiceMode::Realtime);
        assert_eq!(
            active_voice_provider(cfg.as_ref()),
            VoiceProvider::Elevenlabs
        );
        assert_eq!(active_voice_mode(cfg.as_ref()), VoiceMode::Realtime);
        assert_eq!(
            cfg.as_ref()
                .and_then(|v| v.get("voice"))
                .and_then(|v| v.get("model"))
                .and_then(Value::as_str),
            Some(default_model_for_provider(VoiceProvider::Elevenlabs))
        );

        let (shells, current) = resolve_default_shell_options(cfg.as_ref());
        assert_eq!(current, "");
        assert_eq!(shells.first().map(|s| s.id.as_str()), Some("auto"));
        assert!(shells.len() >= 3);
    }
}
