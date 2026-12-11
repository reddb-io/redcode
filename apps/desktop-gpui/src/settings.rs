//! M7 — Complete Searchable Settings Shell covering all 16 SettingsRootTab pages
//! from `packages/app/src/settings/pages.ts` + Multi-Server Registry + MCP Management.

use crate::app::RedcodeDesktop;
use crate::icons::RcIcon;
use crate::state::{ConnectionState, InspectorTab, SettingsSection};
use reddb_design_system_gpui::{
    Appearance, ControlSize, Density, MotionLevel, Scheme, TextRole,
    app::{PageHeading, PropertyPanel, SettingsRow, SidebarNavigation},
    base::{
        Alert, Badge, Button, ButtonVariant, Card, CodeBlock, EmptyState, Eyebrow, Heading,
        StatusIndicator, Switch, Text, Tone,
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

struct ShortcutSpec {
    id: &'static str,
    label: &'static str,
    description: &'static str,
    default_combo: &'static str,
}

const SHORTCUT_SPECS: &[ShortcutSpec] = &[
    ShortcutSpec {
        id: "send_prompt",
        label: "Send Prompt / Slash Command",
        description: "Submit the active composer prompt or slash command.",
        default_combo: "Ctrl+Enter",
    },
    ShortcutSpec {
        id: "command_palette",
        label: "Command Palette",
        description: "Open quick command and session switcher.",
        default_combo: "Ctrl+K",
    },
    ShortcutSpec {
        id: "new_session",
        label: "New Draft Session",
        description: "Open the new session draft workspace.",
        default_combo: "Ctrl+N",
    },
    ShortcutSpec {
        id: "thread_search",
        label: "Search in Conversation",
        description: "Find messages inside the active session timeline.",
        default_combo: "Ctrl+F",
    },
    ShortcutSpec {
        id: "toggle_sidebar",
        label: "Toggle Sidebar",
        description: "Show or hide the left sessions navigation rail.",
        default_combo: "Ctrl+B",
    },
    ShortcutSpec {
        id: "toggle_workbench",
        label: "Toggle Right Workbench",
        description: "Show or hide the right-hand extension inspector.",
        default_combo: "Ctrl+Shift+R",
    },
    ShortcutSpec {
        id: "refresh_all",
        label: "Refresh Daemon State",
        description: "Reload sessions, diffs, and daemon status.",
        default_combo: "Ctrl+R",
    },
    ShortcutSpec {
        id: "reopen_closed_tab",
        label: "Reopen Closed Tab",
        description: "Restore the most recently closed session tab.",
        default_combo: "Ctrl+Shift+T",
    },
    ShortcutSpec {
        id: "toggle_auto_approve",
        label: "Toggle Auto-approve Permissions",
        description: "Switch between automatic and manual tool approvals.",
        default_combo: "Ctrl+Shift+A",
    },
    ShortcutSpec {
        id: "cycle_agent",
        label: "Cycle Active Agent",
        description: "Switch to the next available agent writing mode.",
        default_combo: "Ctrl+.",
    },
    ShortcutSpec {
        id: "interrupt_session",
        label: "Interrupt Running Session",
        description: "Cancel active generation or close open dialogs.",
        default_combo: "Esc",
    },
    ShortcutSpec {
        id: "prompt_history_prev",
        label: "Prompt History Previous",
        description: "Recall the previous submitted prompt in composer.",
        default_combo: "Alt+Up",
    },
    ShortcutSpec {
        id: "prompt_history_next",
        label: "Prompt History Next",
        description: "Step forward in composer prompt history.",
        default_combo: "Alt+Down",
    },
];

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

impl RedcodeDesktop {
    pub fn render_full_settings_page(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let p = a.palette();
        let s = a.spatial();
        let needle = self
            .settings_search_input
            .read(cx)
            .value()
            .trim()
            .to_lowercase();

        let visible_sections: Vec<SettingsSection> = if needle.is_empty() {
            SettingsSection::ALL.to_vec()
        } else {
            let ranked_ids = crate::engine::search_settings_section_ids(&needle);
            let mut matched: Vec<SettingsSection> = Vec::new();
            for id in ranked_ids {
                if let Some(&sec) = SettingsSection::ALL
                    .iter()
                    .find(|s| s.id().eq_ignore_ascii_case(id))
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
        let mut nav_list = SidebarNavigation::new(a, "settings-nav-list")
            .title(format!("Settings ({})", visible_sections.len()));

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

        let nav = div()
            .id("settings-nav-scroll")
            .w(px(230.))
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
                    .child(a.field(
                        "settings-search-field",
                        &self.settings_search_input,
                        "Search settings",
                    )),
            )
            .child(nav_list);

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
        let active_preset = match self.timeline_detail.as_str() {
            "balanced" => "compact",
            other => other,
        };
        let mut timeline_detail_row = div().flex().flex_wrap().gap(px(4.));
        for (preset, label) in [
            ("everything", "Everything"),
            ("detailed", "Detailed"),
            ("compact", "Compact"),
            ("quiet", "Quiet"),
            ("text-only", "Text only"),
        ] {
            let active = active_preset == preset;
            let preset_owned = preset.to_owned();
            timeline_detail_row = timeline_detail_row.child(
                Button::new(
                    a,
                    SharedString::from(format!("set-gen-td-{preset}")),
                    label,
                )
                .variant(if active {
                    ButtonVariant::Primary
                } else {
                    ButtonVariant::Secondary
                })
                .size(ControlSize::Sm)
                .on_click(cx.listener(move |app, _, _, cx| {
                    app.timeline_detail = preset_owned.clone();
                    app.persist_prefs();
                    cx.notify();
                })),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(PageHeading::new(a, "General Preferences").eyebrow("SETTINGS"))
            .child(
                Card::new(a)
                    .child(
                        SettingsRow::new(a, "Composer Submit Shortcut")
                            .description("Choose between Ctrl+Enter (safe multiline) or Enter to send.")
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
                            .description("Show Synthetic / Loaded AGENTS.md reminders in timeline.")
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
                            .control(timeline_detail_row),
                    ),
            )
            .into_any_element()
    }

    // ---------- 2. appearance ----------
    fn render_set_appearance(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let cur_scheme = self.skin.scheme();
        let cur_density = self.skin.density();
        let cur_motion = self.skin.motion();

        let scheme_row = div()
            .flex()
            .gap(px(4.))
            .child(
                Button::new(a, "set-scheme-dark", "Dark")
                    .variant(if cur_scheme == Scheme::Dark {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Secondary
                    })
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(|app, _, _, cx| {
                        if app.skin.scheme() != Scheme::Dark {
                            app.toggle_scheme(cx);
                        }
                    })),
            )
            .child(
                Button::new(a, "set-scheme-light", "Light")
                    .variant(if cur_scheme == Scheme::Light {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Secondary
                    })
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(|app, _, _, cx| {
                        if app.skin.scheme() != Scheme::Light {
                            app.toggle_scheme(cx);
                        }
                    })),
            );

        let mut density_row = div().flex().flex_wrap().gap(px(4.));
        for (id, label, d) in [
            ("tiny", "Tiny", Density::Tiny),
            ("compact", "Compact", Density::Compact),
            ("comfortable", "Comfortable", Density::Comfortable),
            ("spacious", "Spacious", Density::Spacious),
        ] {
            density_row = density_row.child(
                Button::new(a, SharedString::from(format!("set-dens-{id}")), label)
                    .variant(if cur_density == d {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Secondary
                    })
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(move |app, _, _, cx| app.set_density(d, cx))),
            );
        }

        let mut motion_row = div().flex().flex_wrap().gap(px(4.));
        for (id, label, m) in [
            ("calm", "Calm", MotionLevel::Calm),
            ("tactile", "Tactile", MotionLevel::Tactile),
            ("expressive", "Expressive", MotionLevel::Expressive),
            ("playful", "Playful", MotionLevel::Playful),
        ] {
            motion_row = motion_row.child(
                Button::new(a, SharedString::from(format!("set-mot-{id}")), label)
                    .variant(if cur_motion == m {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Secondary
                    })
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(move |app, _, _, cx| app.set_motion(m, cx))),
            );
        }

        let active_preset = match self.timeline_detail.as_str() {
            "balanced" => "compact",
            other => other,
        };
        let mut detail_row = div().flex().flex_wrap().gap(px(4.));
        for (preset, label) in [
            ("everything", "Everything"),
            ("detailed", "Detailed"),
            ("compact", "Compact"),
            ("quiet", "Quiet"),
            ("text-only", "Text only"),
        ] {
            let m_owned = preset.to_owned();
            detail_row = detail_row.child(
                Button::new(a, SharedString::from(format!("set-td-{preset}")), label)
                    .variant(if active_preset == preset {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Secondary
                    })
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.timeline_detail = m_owned.clone();
                        app.persist_prefs();
                        cx.notify();
                    })),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(PageHeading::new(a, "Appearance & Design System").eyebrow("SETTINGS"))
            .child(
                Card::new(a)
                    .child(SettingsRow::new(a, "Color Scheme").control(scheme_row))
                    .child(
                        SettingsRow::new(a, "Interface Density")
                            .description("Live @reddb-io/design-system spatial density tokens.")
                            .control(density_row),
                    )
                    .child(SettingsRow::new(a, "Motion Level").control(motion_row))
                    .child(SettingsRow::new(a, "Timeline Detail").control(detail_row)),
            )
            .into_any_element()
    }

    // ---------- 3. voice ----------
    fn render_set_voice(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        div()
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(PageHeading::new(a, "Voice & Transcription").eyebrow("SETTINGS"))
            .child(
                Card::new(a).child(
                    SettingsRow::new(a, "Voice Dictation")
                        .description("Enable server-backed /api/voice transcription in composer.")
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
                    ),
            )
            .into_any_element()
    }

    // ---------- 5. shortcuts ----------
    fn render_set_shortcuts(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let mut root = div()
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
            );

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

        let mut card = Card::new(a);
        for spec in SHORTCUT_SPECS {
            let is_recording = self.recording_shortcut_id.as_deref() == Some(spec.id);
            let is_custom = self.custom_shortcuts.contains_key(spec.id);
            let combo = effective_shortcut_combo(spec, &self.custom_shortcuts);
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
                    Badge::new(
                        a,
                        SharedString::from(format!("sc-combo-{}", spec.id)),
                        combo.to_owned(),
                    )
                    .tone(if conflict.is_some() {
                        Tone::Warning
                    } else if is_custom {
                        Tone::Info
                    } else {
                        Tone::Neutral
                    }),
                );

                if is_custom {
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
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.start_recording_shortcut(rec_id.clone(), cx);
                    })),
                );
            }

            card = card.child(
                SettingsRow::new(a, spec.label)
                    .description(spec.description)
                    .control(controls),
            );
        }

        root.child(card).into_any_element()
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

        for proj in &self.projects {
            root = root.child(
                Card::new(a)
                    .child(
                        Text::new(a, proj.name.clone().unwrap_or_else(|| proj.id.clone()))
                            .role(TextRole::Body)
                            .medium(true),
                    )
                    .when_some(proj.directory.clone().or(proj.worktree.clone()), |c, d| {
                        c.child(Text::new(a, d).role(TextRole::Code).muted(true))
                    }),
            );
        }

        if let Some(ref lsp) = self.lsp_status {
            let pretty = serde_json::to_string_pretty(lsp).unwrap_or_default();
            root = root
                .child(Eyebrow::new(a, "Active Language Servers (/api/lsp)"))
                .child(CodeBlock::new(
                    a,
                    "set-lsp-json",
                    pretty.chars().take(3000).collect::<String>(),
                ));
        }
        root.into_any_element()
    }

    // ---------- 7. workspaces ----------
    fn render_set_workspaces(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        div()
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(PageHeading::new(a, "Workspaces & Worktrees").eyebrow("SETTINGS"))
            .child(
                Card::new(a).child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            Text::new(
                                a,
                                format!("{} tracked worktree(s) in current project.", self.worktrees.len()),
                            )
                            .role(TextRole::Body),
                        )
                        .child(
                            Button::new(a, "set-ws-open-hub", "Manage in Agents → Worktrees")
                                .variant(ButtonVariant::Secondary)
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
                ),
            )
            .into_any_element()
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
                                    .child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("prov-conn-{idx}")),
                                            "Connect Key",
                                        )
                                        .variant(ButtonVariant::Secondary)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.connect_provider_key_action(
                                                pid.clone(),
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
                        "{} models loaded from daemon (/api/model).",
                        self.models.len()
                    )),
            )
            .child(self.render_s1s2_models_config(a, cx));

        for (idx, m) in self.models.iter().take(40).enumerate() {
            let pid = m.provider_id.clone();
            let mid = m.id.clone();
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
                                .child(Text::new(a, m.name.clone()).role(TextRole::Body).medium(true))
                                .child(
                                    Text::new(
                                        a,
                                        format!(
                                            "{}/{} · {}k ctx",
                                            m.provider_id,
                                            m.id,
                                            m.limit.context / 1000
                                        ),
                                    )
                                    .role(TextRole::Caption)
                                    .muted(true),
                                ),
                        )
                        .child(
                            Button::new(
                                a,
                                SharedString::from(format!("set-use-mod-{idx}")),
                                "Use in Session",
                            )
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.switch_model(
                                    redcode_client::ModelRef::new(pid.clone(), mid.clone(), None),
                                    window,
                                    cx,
                                );
                            })),
                        ),
                ),
            );
        }
        root.into_any_element()
    }

    // ---------- 10. reporting ----------
    fn render_set_reporting(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let pretty = self
            .usage_reporter
            .as_ref()
            .and_then(|v| serde_json::to_string_pretty(v).ok())
            .unwrap_or_else(|| "Click Refresh to inspect /api/usage-reporter.".into());
        div()
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(PageHeading::new(a, "Usage Reporting").eyebrow("SETTINGS"))
            .child(
                Button::new(a, "set-rep-ref", "Refresh Reporter")
                    .variant(ButtonVariant::Secondary)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(|app, _, window, cx| {
                        app.load_settings_section_data(SettingsSection::Reporting, window, cx);
                    })),
            )
            .child(CodeBlock::new(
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
                        Button::new(a, "mcp-restart", "Restart All MCP")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.mcp_restart_all_action(window, cx);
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
                                    ),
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
                                Button::new(a, "srv-start-local", "Start Local Daemon")
                                    .variant(ButtonVariant::Ghost)
                                    .size(ControlSize::Sm)
                                    .disabled(self.starting_daemon)
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.start_local_daemon(window, cx);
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
        let mut root = div()
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(PageHeading::new(a, "About RedCode Desktop (Rust / GPUI)").eyebrow("SETTINGS"))
            .child(
                PropertyPanel::new(a)
                    .title("Runtime & Licensing")
                    .property("Application", "RedCode Desktop Native (Rust / GPUI)")
                    .property("Design System", "@reddb-io/design-system v2026.12.22")
                    .property("GUI Extensions", "18 built-in")
                    .property("Agents Views", "12 built-in")
                    .property("Settings Pages", "16 built-in")
                    .property("Daemon Endpoint", self.client.endpoint().url.clone()),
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
}
