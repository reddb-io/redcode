//! Wave 1 — Real New Session Draft screen (`packages/app/src/new-session/`):
//! Centered brand mark, full 5-mode tinted Composer, Project selector, Workspace destination
//! selector (Local / New Worktree + Branch Picker `from <branch>` / Existing Worktrees),
//! Draft MCP preview toggles, onboarding tips, and PreparingSession state.

use crate::app::RedcodeDesktop;
use crate::composer::{
    ComposerMode, agent_mode_description, agent_series_role, primary_writing_modes,
};
use crate::composer_media::{
    render_composer_attachment_chips, render_drop_zone_banner, render_voice_capture_control,
};
use crate::engine::{normalize_workspace_key, project_display_name};
use crate::icons::{
    GhostMenuItem, RcIcon, capitalize_first, ghost_chip_dropdown, ghost_chip_dropdown_with_suffix,
    ghost_icon_dropdown,
};
use crate::state::{Page, SettingsSection, truncate_chars};
use crate::view::extract_draft_mentions;
use reddb_design_system_gpui::{
    Appearance, ControlSize, TextRole,
    base::{Badge, Button, ButtonVariant, Card, Heading, Text, Tone},
    gpui::{
        component::{
            Disableable as _, Selectable as _, Sizable as _, Size,
            button::{Button as KitButton, ButtonVariants as _},
            input::Textarea,
        },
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
        let current_dir_key = normalize_workspace_key(&current_dir);
        let current_project_name = self.projects.iter().find_map(|pr| {
            let dir = pr.directory.as_deref().or(pr.worktree.as_deref())?;
            if normalize_workspace_key(dir) == current_dir_key {
                pr.name.as_deref()
            } else {
                None
            }
        });
        let project_label = project_display_name(&current_dir, current_project_name);

        // Project selector menu (deduplicated via canonical workspace keys)
        let weak = cx.entity().downgrade();
        let mut proj_actions: Vec<GhostMenuItem> = Vec::new();
        let mut seen_keys = std::collections::BTreeSet::new();
        for pr in &self.projects {
            if let Some(dir) = pr.directory.clone().or_else(|| pr.worktree.clone()) {
                let key = normalize_workspace_key(&dir);
                let is_current = key == current_dir_key;
                if seen_keys.insert(key) {
                    let w = weak.clone();
                    let name = project_display_name(&dir, pr.name.as_deref());
                    let mark = if is_current { "✓ " } else { "" };
                    proj_actions.push(GhostMenuItem::new(format!("{mark}{name}"), move |window, cx| {
                        let _ = w.update(cx, |app, cx| {
                            app.select_draft_directory(dir.clone(), window, cx);
                        });
                    }));
                }
            }
        }
        for ses in &self.sessions {
            let dir = ses.location.directory.clone();
            let key = normalize_workspace_key(&dir);
            let is_current = key == current_dir_key;
            if seen_keys.insert(key) {
                let w = weak.clone();
                let name = project_display_name(&dir, None);
                let mark = if is_current { "✓ " } else { "" };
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
            let wt_key = normalize_workspace_key(&wt_dir);
            let wt_label = project_display_name(&wt_dir, wt.branch.as_deref());
            let is_cur = matches!(
                &self.draft_workspace,
                DraftWorkspaceTarget::ExistingWorktree(d) if normalize_workspace_key(d) == wt_key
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
                format!(
                    "Worktree · {}",
                    truncate_chars(&project_display_name(d, None), 18)
                )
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
        let active_variant = self
            .draft_model
            .as_ref()
            .and_then(|m| m.variant.clone())
            .or_else(|| {
                self.agent_models
                    .get(&agent)
                    .and_then(|m| m.variant.clone())
            });
        let effort_suffix = active_variant
            .as_deref()
            .map(capitalize_first)
            .map(SharedString::from);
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

        // Unified `+` Add Menu matching thread composer
        let draft_add_actions = vec![
            GhostMenuItem::new("Images & files… (Ctrl+U)", {
                let w = weak.clone();
                move |window, cx| {
                    let _ = w.update(cx, |app, cx| {
                        app.pick_composer_attachments(window, cx);
                    });
                }
            }),
            GhostMenuItem::new("Commands (/)", {
                let w = weak.clone();
                move |window, cx| {
                    let _ = w.update(cx, |app, cx| {
                        app.composer_mode = ComposerMode::Normal;
                        app.set_composer_text_and_focus("/".to_owned(), window, cx);
                    });
                }
            }),
            GhostMenuItem::new("Context (@)", {
                let w = weak.clone();
                move |window, cx| {
                    let _ = w.update(cx, |app, cx| {
                        app.composer_mode = ComposerMode::Normal;
                        let cur = app.composer_input.read(cx).value().to_string();
                        let next = if cur.is_empty() || cur.ends_with(char::is_whitespace) {
                            format!("{cur}@")
                        } else {
                            format!("{cur} @")
                        };
                        app.set_composer_text_and_focus(next, window, cx);
                    });
                }
            }),
            GhostMenuItem::new("Shell command (!) (Ctrl+Shift+X)", {
                let w = weak.clone();
                move |window, cx| {
                    let _ = w.update(cx, |app, cx| {
                        app.enter_shell_mode(window, cx);
                    });
                }
            }),
        ];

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

        // 5-mode sleek borderless ghost pill strip built on canonical DS KitButton
        let mut mode_strip = div().flex().flex_wrap().items_center().gap(px(4.));
        for (id, name) in modes.iter().take(6) {
            let selected = id == &agent;
            let dot_color = a.series_color(agent_series_role(id)).gpui();
            let id_click = id.clone();
            mode_strip = mode_strip.child(
                KitButton::new(SharedString::from(format!("draft-mode-{id}")))
                    .ghost()
                    .compact()
                    .with_size(Size::XSmall)
                    .selected(selected)
                    .toggled(selected)
                    .accessibility_label(format!("{name} mode: {}", agent_mode_description(id)))
                    .tooltip(agent_mode_description(id))
                    .h(px(26.))
                    .px(px(10.))
                    .rounded_full()
                    .when(selected, |btn| btn.bg(p.selected.gpui()))
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.draft_agent = id_click.clone();
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(div().size(px(6.)).flex_none().rounded_full().bg(dot_color))
                            .child(
                                Text::new(a, name.clone())
                                    .role(TextRole::Caption)
                                    .medium(selected)
                                    .muted(!selected),
                            ),
                    ),
            );
        }

        let is_shell_mode = self.composer_mode == ComposerMode::Shell;
        let draft_now = self.composer_input.read(cx).value().to_string();
        let active_popup = self.active_composer_popup(cx);
        let draft_mentions = if is_shell_mode {
            Vec::new()
        } else {
            extract_draft_mentions(&draft_now)
        };
        let has_draft = !draft_now.trim().is_empty()
            || !self.composer_comments.is_empty()
            || !self.composer_attachments.is_empty();
        let no_providers = self.providers.is_empty();
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let drop_border = p.primary.gpui();
        let pill_border = if is_shell_mode {
            p.primary.gpui()
        } else {
            tinted_border
        };
        let font_family = if is_shell_mode {
            a.mono_family()
        } else {
            a.sans_family()
        };
        let text_size = a.text_size(if is_shell_mode {
            TextRole::Code
        } else {
            TextRole::Body
        });
        let paste_weak = cx.entity().downgrade();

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
                            .when_some(active_popup, |col, popup| {
                                col.child(self.render_composer_popup(a, popup, cx))
                            })
                            .child(
                                div()
                                    .id("draft-composer-drop-zone")
                                    .w_full()
                                    .rounded(px(16.))
                                    .bg(p.raised.gpui())
                                    .border_1()
                                    .border_color(pill_border)
                                    .drag_over::<ExternalPaths>(move |style, _, _, _| {
                                        style.border_color(drop_border).border_2()
                                    })
                                    .on_drop(cx.listener(
                                        |app, paths: &ExternalPaths, window, cx| {
                                            app.handle_dropped_paths(
                                                paths.paths().to_vec(),
                                                window,
                                                cx,
                                            );
                                        },
                                    ))
                                    .capture_key_down(cx.listener(Self::handle_composer_key_down))
                                    .px(px(12.))
                                    .pt(px(8.))
                                    .pb(px(8.))
                                    .flex()
                                    .flex_col()
                                    .gap(px(6.))
                                    .when(self.composer_drag_over, |box_div| {
                                        box_div.child(render_drop_zone_banner(a))
                                    })
                                    .when_some(
                                        if is_shell_mode {
                                            None
                                        } else {
                                            render_composer_attachment_chips(
                                                self,
                                                a,
                                                &draft_mentions,
                                                cx,
                                            )
                                        },
                                        |box_div, chips| box_div.child(chips),
                                    )
                                    .child(
                                        div()
                                            .id("draft-composer-editor-box")
                                            .w_full()
                                            .flex()
                                            .items_start()
                                            .gap(px(6.))
                                            .when(is_shell_mode, |row| {
                                                row.child(
                                                    div()
                                                        .pt(px(4.))
                                                        .text_size(a.text_size(TextRole::Code))
                                                        .font_weight(FontWeight::BOLD)
                                                        .text_color(p.primary.gpui())
                                                        .child("$"),
                                                )
                                            })
                                            .child(
                                                div().flex_1().min_w_0().child(
                                                    Textarea::new(&self.composer_input)
                                                        .with_size(Size::Small)
                                                        .aria_label(if is_shell_mode {
                                                            "Shell command input"
                                                        } else {
                                                            "New session prompt composer"
                                                        })
                                                        .appearance(false)
                                                        .bordered(false)
                                                        .on_paste(move |item, window, cx| {
                                                            paste_weak
                                                                .update(cx, |app, cx| {
                                                                    app.handle_composer_paste(
                                                                        item, window, cx,
                                                                    )
                                                                })
                                                                .unwrap_or(false)
                                                        })
                                                        .w_full()
                                                        .font_family(font_family)
                                                        .text_size(text_size)
                                                        .text_color(p.ink.gpui()),
                                                ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .h(px(28.))
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap(px(4.))
                                            .child(if is_shell_mode {
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(6.))
                                                    .child(
                                                        Badge::new(
                                                            a,
                                                            "draft-shell-mode-badge",
                                                            "Shell (!)",
                                                        )
                                                        .tone(Tone::Warning),
                                                    )
                                                    .child(
                                                        Text::new(a, "Enter runs · Esc exits")
                                                            .role(TextRole::Caption)
                                                            .muted(true),
                                                    )
                                            } else {
                                                div()
                                                    .min_w_0()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(2.))
                                                    .overflow_hidden()
                                                    .child(ghost_icon_dropdown(
                                                        a,
                                                        "draft-add-menu",
                                                        RcIcon::Plus,
                                                        "Add files, commands (/), context (@), or shell (!)",
                                                        Anchor::BottomLeft,
                                                        draft_add_actions,
                                                    ))
                                                    .child(ghost_chip_dropdown(
                                                        a,
                                                        "draft-agent-dd",
                                                        Some(mode_color),
                                                        None,
                                                        capitalize_first(&agent),
                                                        true,
                                                        true,
                                                        "Writing mode (Ctrl+.)",
                                                        Anchor::BottomLeft,
                                                        mode_actions,
                                                    ))
                                                    .when(!model_actions.is_empty(), |r| {
                                                        r.child(ghost_chip_dropdown_with_suffix(
                                                            a,
                                                            "draft-model-dd",
                                                            None,
                                                            Some((
                                                                RcIcon::Sparkles,
                                                                Some(mode_color),
                                                            )),
                                                            truncate_chars(&model_label, 22),
                                                            effort_suffix.clone(),
                                                            true,
                                                            true,
                                                            "Choose model",
                                                            Anchor::BottomLeft,
                                                            model_actions,
                                                        ))
                                                    })
                                                    .child(
                                                        self.render_reasoning_footer_control(a, cx),
                                                    )
                                            })
                                            .child(
                                                div()
                                                    .flex_none()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(3.))
                                                    .when(is_shell_mode, |row| {
                                                        row.child(
                                                            Button::new(
                                                                a,
                                                                "btn-draft-exit-shell",
                                                                "Esc",
                                                            )
                                                            .variant(ButtonVariant::Ghost)
                                                            .size(ControlSize::Sm)
                                                            .on_click(cx.listener(|app, _, _, cx| {
                                                                app.exit_shell_mode(cx);
                                                            })),
                                                        )
                                                    })
                                                    .when(!is_shell_mode, |row| {
                                                        row.child(self.render_permission_dropdown(
                                                            a,
                                                            "draft-permission-dd",
                                                            cx,
                                                        ))
                                                        .child(render_voice_capture_control(
                                                            self, a, now_ms, cx,
                                                        ))
                                                    })
                                                    .child({
                                                        let launch_btn =
                                                            KitButton::new("btn-draft-launch")
                                                                .primary()
                                                                .compact()
                                                                .with_size(Size::Size(px(28.)))
                                                                .size(px(28.))
                                                                .p_0()
                                                                .rounded(px(999.))
                                                                .rounded_full()
                                                                .disabled(self.preparing_worktree)
                                                                .accessibility_label(
                                                                    "Create session and send prompt",
                                                                )
                                                                .tooltip(
                                                                    "Create session & send prompt (Enter)",
                                                                )
                                                                .on_click(cx.listener(
                                                                    |app, _, window, cx| {
                                                                        app.submit_new_session_draft(
                                                                            window, cx,
                                                                        );
                                                                    },
                                                                ))
                                                                .child(
                                                                    RcIcon::ArrowUp.render(px(15.)),
                                                                );
                                                        if has_draft {
                                                            launch_btn
                                                                .bg(p.primary.gpui())
                                                                .border_color(p.primary.gpui())
                                                                .text_color(p.on_primary.gpui())
                                                        } else {
                                                            launch_btn
                                                                .bg(p.ink.gpui())
                                                                .border_color(p.ink.gpui())
                                                                .text_color(p.canvas.gpui())
                                                        }
                                                    }),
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
