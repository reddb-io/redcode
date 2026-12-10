//! Wave 1 — Real New Session Draft screen (`packages/app/src/new-session/`):
//! Centered brand mark, full 5-mode tinted Composer, Project selector, Workspace destination
//! selector (Local / New Worktree + Branch Picker `from <branch>` / Existing Worktrees),
//! Draft MCP preview toggles, onboarding tips, and PreparingSession state.

use crate::app::RedcodeDesktop;
use crate::composer::{
    ComposerMode, ReasoningMode, agent_mode_description, agent_series_role, primary_writing_modes,
};
use crate::icons::{
    GhostMenuItem, RcIcon, capitalize_first, ghost_chip_dropdown, icon_button,
};
use crate::state::{Page, SettingsSection, directory_basename, truncate_chars};
use reddb_design_system_gpui::{
    Appearance, ControlSize, TextRole,
    base::{Badge, Button, ButtonVariant, Card, Heading, Text, Tone},
    gpui::{
        component::{input::Textarea, tooltip::Tooltip},
        prelude::FluentBuilder as _,
        *,
    },
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum DraftWorkspaceTarget {
    #[default]
    Local,
    CreateWorktree,
    ExistingWorktree(String),
}

impl RedcodeDesktop {
    pub fn render_new_session_page(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let p = a.palette();
        let s = a.spatial();

        let current_dir = self.draft_directory.clone().unwrap_or_else(|| {
            self.projects
                .first()
                .and_then(|pr| pr.directory.clone().or_else(|| pr.worktree.clone()))
                .or_else(|| self.sessions.first().map(|s| s.location.directory.clone()))
                .unwrap_or_else(|| self.new_session_dir_input.read(cx).value().to_string())
        });
        let project_label = directory_basename(&current_dir);

        // Project selector menu
        let weak = cx.entity().downgrade();
        let mut proj_actions: Vec<GhostMenuItem> = Vec::new();
        let mut seen_dirs = std::collections::BTreeSet::new();
        for pr in &self.projects {
            if let Some(dir) = pr.directory.clone().or_else(|| pr.worktree.clone())
                && seen_dirs.insert(dir.clone())
            {
                let w = weak.clone();
                let name = pr
                    .name
                    .clone()
                    .unwrap_or_else(|| directory_basename(&dir));
                let mark = if dir == current_dir { "✓ " } else { "" };
                proj_actions.push(GhostMenuItem::new(format!("{mark}{name}"), move |window, cx| {
                    let _ = w.update(cx, |app, cx| {
                        app.select_draft_directory(dir.clone(), window, cx);
                    });
                }));
            }
        }
        for ses in &self.sessions {
            let dir = ses.location.directory.clone();
            if seen_dirs.insert(dir.clone()) {
                let w = weak.clone();
                let name = directory_basename(&dir);
                let mark = if dir == current_dir { "✓ " } else { "" };
                proj_actions.push(GhostMenuItem::new(format!("{mark}{name}"), move |window, cx| {
                    let _ = w.update(cx, |app, cx| {
                        app.select_draft_directory(dir.clone(), window, cx);
                    });
                }));
            }
        }
        proj_actions.push(GhostMenuItem::new("+ Add project folder…", {
            let w = weak.clone();
            move |window, cx| {
                let _ = w.update(cx, |app, cx| {
                    app.choose_project_folder(window, cx);
                });
            }
        }));

        // Workspace selector menu (Local / New Worktree / Existing Worktrees)
        let mut ws_actions: Vec<GhostMenuItem> = vec![
            GhostMenuItem::new(
                if self.draft_workspace == DraftWorkspaceTarget::Local {
                    "✓ Local checkout"
                } else {
                    "Local checkout"
                },
                {
                    let w = weak.clone();
                    move |_, cx| {
                        let _ = w.update(cx, |app, cx| {
                            app.draft_workspace = DraftWorkspaceTarget::Local;
                            cx.notify();
                        });
                    }
                },
            ),
            GhostMenuItem::new(
                if self.draft_workspace == DraftWorkspaceTarget::CreateWorktree {
                    "✓ New isolated worktree"
                } else {
                    "New isolated worktree"
                },
                {
                    let w = weak.clone();
                    move |window, cx| {
                        let _ = w.update(cx, |app, cx| {
                            app.draft_workspace = DraftWorkspaceTarget::CreateWorktree;
                            app.load_draft_branches(window, cx);
                            cx.notify();
                        });
                    }
                },
            ),
        ];
        for wt in &self.worktrees {
            let wt_dir = wt.path.clone();
            let wt_label = wt
                .branch
                .clone()
                .unwrap_or_else(|| directory_basename(&wt_dir));
            let is_cur = matches!(
                &self.draft_workspace,
                DraftWorkspaceTarget::ExistingWorktree(d) if d == &wt_dir
            );
            let w = weak.clone();
            ws_actions.push(GhostMenuItem::new(
                format!(
                    "{}Worktree: {wt_label}",
                    if is_cur { "✓ " } else { "" }
                ),
                move |_, cx| {
                    let _ = w.update(cx, |app, cx| {
                        app.draft_workspace = DraftWorkspaceTarget::ExistingWorktree(wt_dir.clone());
                        cx.notify();
                    });
                },
            ));
        }

        let ws_trigger_label = match &self.draft_workspace {
            DraftWorkspaceTarget::Local => "Local".to_owned(),
            DraftWorkspaceTarget::CreateWorktree => "New worktree".to_owned(),
            DraftWorkspaceTarget::ExistingWorktree(d) => {
                format!("Worktree · {}", truncate_chars(&directory_basename(d), 18))
            }
        };

        // Branch picker when creating a new worktree
        let branch_actions: Vec<GhostMenuItem> = self
            .draft_branches
            .iter()
            .take(30)
            .map(|b| {
                let w = weak.clone();
                let bname = b.name.clone();
                let is_cur = self.draft_branch.as_deref() == Some(b.name.as_str())
                    || (self.draft_branch.is_none() && b.current);
                GhostMenuItem::new(
                    format!("{}{}", if is_cur { "✓ " } else { "" }, b.name),
                    move |_, cx| {
                        let _ = w.update(cx, |app, cx| {
                            app.draft_branch = Some(bname.clone());
                            cx.notify();
                        });
                    },
                )
            })
            .collect();
        let active_branch = self
            .draft_branch
            .clone()
            .or_else(|| {
                self.draft_branches
                    .iter()
                    .find(|b| b.current)
                    .map(|b| b.name.clone())
            })
            .unwrap_or_else(|| "main".into());

        // 5 Writing Modes selector + agent-tinted composer border
        let agent = self.draft_agent.clone();
        let mode_color = a.series_color(agent_series_role(&agent)).gpui();
        let tinted_border = a.workspace_colors().edge.gpui().blend(mode_color.opacity(0.45));

        let modes = primary_writing_modes(&self.agents);
        let mode_actions: Vec<GhostMenuItem> = modes
            .iter()
            .map(|(id, name)| {
                let w = weak.clone();
                let id_c = id.clone();
                let mark = if id == &agent { "✓ " } else { "" };
                GhostMenuItem::new(
                    format!("{mark}{name} — {}", agent_mode_description(id)),
                    move |_, cx| {
                        let _ = w.update(cx, |app, cx| {
                            app.draft_agent = id_c.clone();
                            cx.notify();
                        });
                    },
                )
            })
            .collect();

        // Model selector for draft
        let model_label = self
            .draft_model
            .as_ref()
            .and_then(|m| m.model_id.clone())
            .or_else(|| {
                self.agent_models
                    .get(&agent)
                    .and_then(|m| m.model_id.clone())
            })
            .unwrap_or_else(|| "Default model".into());
        let model_actions: Vec<GhostMenuItem> = self
            .models
            .iter()
            .filter(|m| m.enabled)
            .take(28)
            .map(|m| {
                let w = weak.clone();
                let pid = m.provider_id.clone();
                let mid = m.id.clone();
                GhostMenuItem::new(format!("{} · {}", m.name, m.provider_id), move |_, cx| {
                    let _ = w.update(cx, |app, cx| {
                        app.draft_model = Some(redcode_client::ModelRef::new(
                            pid.clone(),
                            mid.clone(),
                            None,
                        ));
                        cx.notify();
                    });
                })
            })
            .collect();

        // Reasoning mode selector for draft
        let reasoning_actions: Vec<GhostMenuItem> = ReasoningMode::ALL
            .iter()
            .map(|&mode| {
                let w = weak.clone();
                let mark = if self.reasoning_mode == mode {
                    "✓ "
                } else {
                    ""
                };
                GhostMenuItem::new(format!("{mark}{}", mode.menu_label()), move |_, cx| {
                    let _ = w.update(cx, |app, cx| {
                        app.reasoning_mode = mode;
                        cx.notify();
                    });
                })
            })
            .collect();

        let preparing_banner = self.preparing_worktree.then(|| {
            Card::new(a).child(
                div()
                    .flex()
                    .items_center()
                    .gap(s.gap_sm())
                    .child(Badge::new(a, "prep-wt-badge", "Preparing worktree").tone(Tone::Info))
                    .child(
                        Text::new(
                            a,
                            format!(
                                "Creating isolated worktree from `{active_branch}` and starting session…"
                            ),
                        )
                        .role(TextRole::Caption)
                        .muted(true),
                    ),
            )
        });

        // 5-mode quick pill strip so the user can see & switch all 5 writing modes at a glance
        let mut mode_strip = div().flex().flex_wrap().items_center().gap(px(6.));
        for (id, name) in modes.iter().take(6) {
            let selected = id == &agent;
            let dot_color = a.series_color(agent_series_role(id)).gpui();
            let id_click = id.clone();
            mode_strip = mode_strip.child(
                div()
                    .id(SharedString::from(format!("draft-mode-{id}")))
                    .h(px(28.))
                    .px(px(10.))
                    .rounded(a.radius())
                    .border_1()
                    .border_color(if selected {
                        dot_color
                    } else {
                        p.border.gpui()
                    })
                    .bg(if selected {
                        p.selected.gpui()
                    } else {
                        p.raised.gpui()
                    })
                    .hover(|st| st.bg(p.hover.gpui()))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .cursor_pointer()
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.draft_agent = id_click.clone();
                        cx.notify();
                    }))
                    .child(div().size(px(7.)).rounded_full().bg(dot_color))
                    .child(
                        Text::new(a, name.clone())
                            .role(TextRole::Caption)
                            .medium(selected)
                            .muted(!selected),
                    ),
            );
        }

        let no_providers = self.providers.is_empty();

        div()
            .id("new-session-page")
            .size_full()
            .bg(p.sunken.gpui())
            .p(px(6.))
            .child(
                div()
                    .id("new-session-scroll")
                    .size_full()
                    .rounded(a.panel_radius())
                    .bg(p.canvas.gpui())
                    .border_1()
                    .border_color(p.border.gpui())
                    .overflow_y_scroll()
                    .px(s.inset_lg())
                    .py(px(48.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        div()
                            .w_full()
                            .max_w(px(820.))
                            .flex()
                            .flex_col()
                            .gap(s.gap_md())
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(s.gap_sm())
                                            .child(a.brand_mark())
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .child(
                                                        Heading::new(a, "New Session").level(2),
                                                    )
                                                    .child(
                                                        Text::new(
                                                            a,
                                                            agent_mode_description(&agent),
                                                        )
                                                        .role(TextRole::Caption)
                                                        .muted(true),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        Button::new(a, "btn-new-ses-home", "Back to Home")
                                            .variant(ButtonVariant::Ghost)
                                            .size(ControlSize::Sm)
                                            .on_click(cx.listener(|app, _, window, cx| {
                                                app.open_home_page(window, cx);
                                            })),
                                    ),
                            )
                            .child(mode_strip)
                            .children(preparing_banner)
                            .child(
                                div()
                                    .w_full()
                                    .rounded(a.panel_radius())
                                    .bg(p.raised.gpui())
                                    .border_1()
                                    .border_color(tinted_border)
                                    .px(s.inset_md())
                                    .py(s.inset_sm())
                                    .flex()
                                    .flex_col()
                                    .gap(s.gap_sm())
                                    .child(
                                        div()
                                            .id("draft-composer-editor-box")
                                            .min_h(px(54.))
                                            .px(px(6.))
                                            .pt(px(6.))
                                            .pb(px(2.))
                                            .cursor_text()
                                            .on_click(cx.listener(|app, _, window, cx| {
                                                app.composer_input.update(cx, |st, cx| {
                                                    st.focus(window, cx);
                                                });
                                            }))
                                            .flex()
                                            .items_start()
                                            .gap(px(6.))
                                            .child(
                                                div()
                                                    .pt(px(2.))
                                                    .text_size(a.text_size(TextRole::Body))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(if self.composer_mode == ComposerMode::Shell {
                                                        p.primary.gpui()
                                                    } else {
                                                        p.muted.gpui()
                                                    })
                                                    .child(if self.composer_mode == ComposerMode::Shell {
                                                        "$"
                                                    } else {
                                                        "›"
                                                    }),
                                            )
                                            .child(
                                                div().flex_1().min_w_0().child(
                                                    Textarea::new(&self.composer_input)
                                                        .appearance(false)
                                                        .bordered(false)
                                                        .px_0()
                                                        .py_0()
                                                        .w_full()
                                                        .text_size(a.text_size(TextRole::Body)),
                                                ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .h(px(34.))
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap(px(6.))
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(2.))
                                                    .child(icon_button(
                                                        a,
                                                        "draft-attach-btn",
                                                        RcIcon::Plus,
                                                        "Attach files",
                                                        false,
                                                        false,
                                                        cx.listener(|app, _, window, cx| {
                                                            app.pick_composer_attachments(
                                                                window, cx,
                                                            );
                                                        }),
                                                    ))
                                                    .child(ghost_chip_dropdown(
                                                        a,
                                                        "draft-agent-dd",
                                                        Some(mode_color),
                                                        None,
                                                        capitalize_first(&agent),
                                                        true,
                                                        true,
                                                        "Choose writing mode (Ctrl+.)",
                                                        Anchor::BottomLeft,
                                                        mode_actions,
                                                    ))
                                                    .when(!model_actions.is_empty(), |r| {
                                                        r.child(ghost_chip_dropdown(
                                                            a,
                                                            "draft-model-dd",
                                                            None,
                                                            Some(RcIcon::Models),
                                                            truncate_chars(&model_label, 22),
                                                            true,
                                                            false,
                                                            "Choose model",
                                                            Anchor::BottomLeft,
                                                            model_actions,
                                                        ))
                                                    })
                                                    .child(ghost_chip_dropdown(
                                                        a,
                                                        "draft-reasoning-dd",
                                                        None,
                                                        Some(RcIcon::Brain),
                                                        self.reasoning_mode.short_label(),
                                                        true,
                                                        false,
                                                        "System 1 / System 2 reasoning mode",
                                                        Anchor::BottomLeft,
                                                        reasoning_actions,
                                                    )),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(6.))
                                                    .child(
                                                        Text::new(
                                                            a,
                                                            if self.send_on_enter {
                                                                "⏎ Send"
                                                            } else {
                                                                "Ctrl+⏎ Send"
                                                            },
                                                        )
                                                        .role(TextRole::Caption)
                                                        .muted(true),
                                                    )
                                                    .child(
                                                        div()
                                                            .id("btn-draft-launch")
                                                            .size(px(28.))
                                                            .rounded(a.radius())
                                                            .bg(p.primary.gpui())
                                                            .text_color(p.on_primary.gpui())
                                                            .flex()
                                                            .items_center()
                                                            .justify_center()
                                                            .cursor_pointer()
                                                            .tooltip(|w, cx| {
                                                                Tooltip::new(
                                                                    "Create session & send prompt",
                                                                )
                                                                .build(w, cx)
                                                            })
                                                            .on_click(cx.listener(
                                                                |app, _, window, cx| {
                                                                    app.submit_new_session_draft(
                                                                        window, cx,
                                                                    );
                                                                },
                                                            ))
                                                            .child(RcIcon::ArrowUp.render(px(15.))),
                                                    ),
                                            ),
                                    ),
                            )
                            // Project + Workspace + Branch bar directly below composer (1:1 with new-session/view.react.tsx)
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .justify_between()
                                    .gap(s.gap_sm())
                                    .child(
                                        div()
                                            .flex()
                                            .flex_wrap()
                                            .items_center()
                                            .gap(px(4.))
                                            .child(ghost_chip_dropdown(
                                                a,
                                                "draft-project-select",
                                                None,
                                                Some(RcIcon::Folder),
                                                project_label,
                                                true,
                                                false,
                                                "Select project directory",
                                                Anchor::TopLeft,
                                                proj_actions,
                                            ))
                                            .child(ghost_chip_dropdown(
                                                a,
                                                "draft-workspace-select",
                                                None,
                                                Some(match self.draft_workspace {
                                                    DraftWorkspaceTarget::Local => RcIcon::Monitor,
                                                    _ => RcIcon::Worktree,
                                                }),
                                                ws_trigger_label,
                                                true,
                                                false,
                                                "Select workspace target",
                                                Anchor::TopLeft,
                                                ws_actions,
                                            ))
                                            .when(
                                                self.draft_workspace
                                                    == DraftWorkspaceTarget::CreateWorktree,
                                                |r| {
                                                    r.child(if branch_actions.is_empty() {
                                                        div()
                                                            .flex()
                                                            .items_center()
                                                            .gap(px(4.))
                                                            .text_color(p.muted.gpui())
                                                            .child(
                                                                RcIcon::BranchOut.render(px(13.)),
                                                            )
                                                            .child(
                                                                Text::new(
                                                                    a,
                                                                    format!(
                                                                        "from {active_branch}"
                                                                    ),
                                                                )
                                                                .role(TextRole::Caption)
                                                                .muted(true),
                                                            )
                                                            .into_any_element()
                                                    } else {
                                                        ghost_chip_dropdown(
                                                            a,
                                                            "draft-branch-select",
                                                            None,
                                                            Some(RcIcon::BranchOut),
                                                            format!("from {active_branch}"),
                                                            true,
                                                            false,
                                                            "Select base branch for new worktree",
                                                            Anchor::TopLeft,
                                                            branch_actions,
                                                        )
                                                    })
                                                },
                                            ),
                                    )
                                    .child(
                                        Button::new(
                                            a,
                                            "draft-open-mcp-btn",
                                            format!("MCP ({})", self.mcp_servers.len()),
                                        )
                                        .variant(ButtonVariant::Ghost)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(|app, _, window, cx| {
                                            app.page = Page::Connection;
                                            app.select_settings_section(
                                                SettingsSection::Extensions,
                                                window,
                                                cx,
                                            );
                                            cx.notify();
                                        })),
                                    ),
                            )
                            // Onboarding tips at bottom
                            .when(no_providers, |col| {
                                col.child(
                                    Card::new(a).child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap(s.gap_sm())
                                            .child(
                                                Text::new(
                                                    a,
                                                    "Tip: Connect an LLM provider (API key, OAuth, or CLI login) to unlock all models.",
                                                )
                                                .role(TextRole::Caption)
                                                .muted(true),
                                            )
                                            .child(
                                                Button::new(
                                                    a,
                                                    "draft-tip-connect",
                                                    "Connect provider",
                                                )
                                                .variant(ButtonVariant::Secondary)
                                                .size(ControlSize::Sm)
                                                .on_click(cx.listener(|app, _, window, cx| {
                                                    app.page = Page::Connection;
                                                    app.select_settings_section(
                                                        SettingsSection::Providers,
                                                        window,
                                                        cx,
                                                    );
                                                    cx.notify();
                                                })),
                                            ),
                                    ),
                                )
                            }),
                    ),
            )
            .into_any_element()
    }
}
