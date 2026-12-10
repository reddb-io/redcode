//! M7 — Complete Searchable Settings Shell covering all 16 SettingsRootTab pages
//! from `packages/app/src/settings/pages.ts` + Multi-Server Registry + MCP Management.

use crate::app::RedcodeDesktop;
use crate::icons::RcIcon;
use crate::state::{ConnectionState, InspectorTab, SettingsSection};
use reddb_design_system_gpui::{
    Appearance, ButtonStyle, ControlSize, Density, MotionLevel, Scheme, TextRole,
    app::{PageHeading, PropertyPanel, SettingsRow},
    base::{
        Badge, Button, ButtonVariant, Card, CodeBlock, EmptyState, Eyebrow, Heading,
        StatusIndicator, Text, Tone,
    },
    gpui::{prelude::FluentBuilder as _, *},
};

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

        let mut nav = div()
            .id("settings-nav-scroll")
            .w(px(230.))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .border_r_1()
            .border_color(p.border.gpui())
            .bg(p.navigation.gpui())
            .p(s.inset_sm())
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(a.field(
                "settings-search-field",
                &self.settings_search_input,
                "Search settings",
            ))
            .child(div().pt(px(4.)).child(Eyebrow::new(a, "Settings (16)")));

        for &sec in &SettingsSection::ALL {
            if !needle.is_empty()
                && !sec.label().to_lowercase().contains(&needle)
                && !sec.id().to_lowercase().contains(&needle)
            {
                continue;
            }
            let selected = self.settings_section == sec;
            nav = nav.child(
                div()
                    .id(SharedString::from(format!("set-nav-{}", sec.id())))
                    .w_full()
                    .h(px(30.))
                    .px(px(8.))
                    .rounded(a.radius())
                    .bg(if selected {
                        p.selected.gpui()
                    } else {
                        transparent_black()
                    })
                    .hover(|st| st.bg(p.hover.gpui()).text_color(p.ink.gpui()))
                    .text_color(if selected {
                        p.ink.gpui()
                    } else {
                        p.muted.gpui()
                    })
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .cursor_pointer()
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.select_settings_section(sec, window, cx);
                    }))
                    .child(settings_section_icon(sec).render(px(14.)))
                    .child(
                        Text::new(a, sec.label())
                            .role(TextRole::Caption)
                            .medium(selected)
                            .muted(!selected),
                    ),
            );
        }

        let detail = match self.settings_section {
            SettingsSection::General => self.render_set_general(a, cx),
            SettingsSection::Appearance => self.render_set_appearance(a, cx),
            SettingsSection::Voice => self.render_set_voice(a, cx),
            SettingsSection::Notifications => self.render_set_notifications(a, cx),
            SettingsSection::Shortcuts => self.render_set_shortcuts(a),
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
                                a.button(
                                    "set-send-enter",
                                    if self.send_on_enter {
                                        "Enter sends"
                                    } else {
                                        "Ctrl+Enter sends"
                                    },
                                    ButtonStyle::Segment {
                                        selected: self.send_on_enter,
                                    },
                                    None,
                                )
                                .on_click(cx.listener(|app, _, _, cx| {
                                    app.send_on_enter = !app.send_on_enter;
                                    let submit = app.send_on_enter;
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
                                a.button(
                                    "set-auto-approve",
                                    if self.auto_approve { "Enabled" } else { "Ask" },
                                    ButtonStyle::Segment {
                                        selected: self.auto_approve,
                                    },
                                    None,
                                )
                                .on_click(cx.listener(|app, _, window, cx| {
                                    app.toggle_auto_approve(window, cx);
                                })),
                            ),
                    )
                    .child(
                        SettingsRow::new(a, "Internal System Notices")
                            .description("Show Synthetic / Loaded AGENTS.md reminders in timeline.")
                            .control(
                                a.button(
                                    "set-sys-notices",
                                    if self.show_system_notices {
                                        "Shown"
                                    } else {
                                        "Hidden"
                                    },
                                    ButtonStyle::Segment {
                                        selected: self.show_system_notices,
                                    },
                                    None,
                                )
                                .on_click(cx.listener(|app, _, _, cx| {
                                    app.toggle_system_notices(cx);
                                })),
                            ),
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
                a.button(
                    "set-scheme-dark",
                    "Dark",
                    ButtonStyle::Segment {
                        selected: cur_scheme == Scheme::Dark,
                    },
                    None,
                )
                .on_click(cx.listener(|app, _, _, cx| {
                    if app.skin.scheme() != Scheme::Dark {
                        app.toggle_scheme(cx);
                    }
                })),
            )
            .child(
                a.button(
                    "set-scheme-light",
                    "Light",
                    ButtonStyle::Segment {
                        selected: cur_scheme == Scheme::Light,
                    },
                    None,
                )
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
                a.button(
                    SharedString::from(format!("set-dens-{id}")),
                    label,
                    ButtonStyle::Segment {
                        selected: cur_density == d,
                    },
                    None,
                )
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
                a.button(
                    SharedString::from(format!("set-mot-{id}")),
                    label,
                    ButtonStyle::Segment {
                        selected: cur_motion == m,
                    },
                    None,
                )
                .on_click(cx.listener(move |app, _, _, cx| app.set_motion(m, cx))),
            );
        }

        let mut detail_row = div().flex().gap(px(4.));
        for mode in ["minimal", "balanced", "verbose"] {
            let m_owned = mode.to_owned();
            detail_row = detail_row.child(
                a.button(
                    SharedString::from(format!("set-td-{mode}")),
                    mode,
                    ButtonStyle::Segment {
                        selected: self.timeline_detail == mode,
                    },
                    None,
                )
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
                            a.button(
                                "set-voice-toggle",
                                if self.voice_enabled {
                                    "Enabled"
                                } else {
                                    "Disabled"
                                },
                                ButtonStyle::Segment {
                                    selected: self.voice_enabled,
                                },
                                None,
                            )
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.voice_enabled = !app.voice_enabled;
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
                                a.button(
                                    "set-notif-toggle",
                                    if self.notifications_enabled {
                                        "On"
                                    } else {
                                        "Off"
                                    },
                                    ButtonStyle::Segment {
                                        selected: self.notifications_enabled,
                                    },
                                    None,
                                )
                                .on_click(cx.listener(|app, _, _, cx| {
                                    app.notifications_enabled = !app.notifications_enabled;
                                    app.persist_prefs();
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(
                        SettingsRow::new(a, "Completion Sound")
                            .description("Play an audio chime on session completion.")
                            .control(
                                a.button(
                                    "set-sound-toggle",
                                    if self.sound_enabled { "On" } else { "Off" },
                                    ButtonStyle::Segment {
                                        selected: self.sound_enabled,
                                    },
                                    None,
                                )
                                .on_click(cx.listener(|app, _, _, cx| {
                                    app.sound_enabled = !app.sound_enabled;
                                    app.persist_prefs();
                                    cx.notify();
                                })),
                            ),
                    ),
            )
            .into_any_element()
    }

    // ---------- 5. shortcuts ----------
    fn render_set_shortcuts(&self, a: &Appearance) -> AnyElement {
        let s = a.spatial();
        let panel = PropertyPanel::new(a)
            .title("Keyboard Shortcuts")
            .property("Send Prompt / Slash Command", "Ctrl+Enter")
            .property("Command Palette", "Ctrl+K")
            .property("Search in Conversation", "Ctrl+F")
            .property("Refresh Daemon State", "Ctrl+R")
            .property("Reopen Closed Tab", "Ctrl+Shift+T")
            .property("Interrupt Running Session", "Esc")
            .property("Prompt History Previous / Next", "Alt+Up / Alt+Down");
        div()
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(PageHeading::new(a, "Keyboard Shortcuts").eyebrow("SETTINGS"))
            .child(panel)
            .into_any_element()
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
            );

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
                                .gap(px(4.))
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
                                    a.button(
                                        SharedString::from(format!("gext-tog-{}", ext.id())),
                                        if enabled { "Enabled" } else { "Disabled" },
                                        ButtonStyle::Segment { selected: enabled },
                                        None,
                                    )
                                    .on_click(cx.listener(move |app, _, _, cx| {
                                        app.toggle_gui_extension_enabled(ext_id.clone(), cx);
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
