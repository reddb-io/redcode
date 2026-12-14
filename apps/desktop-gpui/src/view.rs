//! Canonical `@reddb-io/design-system` GPUI view for Redcode Desktop — 1:1 visual, chrome,
//! and icon parity with `packages/app/src/` using zero hardcoded colors.

use crate::app::{
    AttachFiles, CloseActiveTab, ContextMenuTarget, CycleAgent, CycleAgentReverse, EnterShellMode,
    ExitShellMode, InterruptSession, JumpTab1, JumpTab2, JumpTab3, JumpTab4, JumpTab5, JumpTab6,
    JumpTab7, JumpTab8, JumpTab9, NavigateBack, NavigateForward, NewDraftSession, NextTab,
    OpenProjectFolder, OpenSettings, PrevTab, PromptHistoryNext, PromptHistoryPrev, RedcodeDesktop,
    RefreshAll, ReopenClosedTab, SendPrompt, SendPromptAlternate, ToggleAutoApprove, ToggleSidebar,
    ToggleThreadSearch, ToggleWorkbench, ZoomIn, ZoomOut, ZoomReset,
};
use crate::composer::{
    ComposerMode, ComposerPopup, agent_mode_description, agent_series_role,
    filter_mentions, filter_slash_commands, primary_writing_modes,
};
use crate::composer_media::{
    render_composer_attachment_chips, render_drop_zone_banner, render_voice_capture_control,
};
use crate::engine::format_elapsed_ms;
use crate::timeline_projection::CanonicalTimelineEntry;
use crate::icons::{
    GhostMenuItem, RcIcon, capitalize_first, ghost_chip_dropdown_lazy,
    ghost_chip_dropdown_with_suffix_lazy, ghost_icon_dropdown_lazy, icon_button,
    icon_button_with_count,
};
use crate::state::{
    AgentsView, ConnectionState, InspectorTab, Page, SettingsSection, SidebarMode,
    compute_context_percent, directory_basename, format_relative_age, monogram,
    online_worker_count, session_display_title, summarize_todos, truncate_chars, visible_session_tabs,
};
use crate::timeline_view::{canonical_entry_matches, render_canonical_timeline_entry};
use std::sync::Arc;
use redcode_client::{ModelRef, PromptDelivery, SessionMessage};
use reddb_design_system_gpui::{
    Appearance, ControlSize, Scheme, TextRole,
    app::{CommandPalette, OpenCommandPalette, SidebarPanel, SplitView},
    base::{
        Alert, Badge, Button, ButtonVariant, Card, Dialog, DialogSize, EmptyState, Eyebrow,
        StatusIndicator, Text, Tone,
    },
    gpui::{
        component::{
            Disableable as _, Selectable as _, Sizable as _, Size, TitleBar,
            button::{Button as KitButton, ButtonVariants as _},
            input::Textarea,
            scroll::ScrollableElement as _,
        },
        prelude::FluentBuilder as _,
        *,
    },
};

impl Render for RedcodeDesktop {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let perf_t0 = live_perf::is_enabled().then(std::time::Instant::now);
        self.track_window_bounds(window);
        let a = self.skin.clone();
        let palette_actions = if self.palette_open {
            self.build_palette_actions(cx)
        } else {
            Vec::new()
        };
        let palette_entity = cx.entity().downgrade();
        let settings_modal_entity = cx.entity().downgrade();
        let titlebar = self
            .titlebar_view
            .clone()
            .cached(StyleRefinement::default().w_full().h(px(34.)));
        let body = self.render_application_workspace(&a, window, cx);

        let out = a.canvas()
            .size_full()
            .flex()
            .flex_col()
            .on_action(cx.listener(|app, _: &SendPrompt, window, cx| {
                app.send_prompt(window, cx);
            }))
            .on_action(cx.listener(|app, _: &SendPromptAlternate, window, cx| {
                app.send_prompt_with_alternate(true, window, cx);
            }))
            .on_action(cx.listener(|app, _: &RefreshAll, window, cx| {
                app.refresh_all(window, cx);
            }))
            .on_action(cx.listener(|app, _: &NewDraftSession, window, cx| {
                app.open_new_session_draft(window, cx);
            }))
            .on_action(cx.listener(|app, _: &ToggleSidebar, _, cx| {
                app.toggle_sidebar(cx);
            }))
            .on_action(cx.listener(|app, _: &ToggleWorkbench, _, cx| {
                app.toggle_inspector(cx);
            }))
            .on_action(cx.listener(|app, _: &ToggleAutoApprove, window, cx| {
                app.toggle_auto_approve(window, cx);
            }))
            .on_action(cx.listener(|app, _: &EnterShellMode, window, cx| {
                app.enter_shell_mode(window, cx);
            }))
            .on_action(cx.listener(|app, _: &ExitShellMode, _, cx| {
                app.exit_shell_mode(cx);
            }))
            .on_action(cx.listener(|app, _: &CycleAgent, window, cx| {
                app.cycle_active_agent(false, window, cx);
            }))
            .on_action(cx.listener(|app, _: &CycleAgentReverse, window, cx| {
                app.cycle_active_agent(true, window, cx);
            }))
            .on_action(cx.listener(|app, _: &ReopenClosedTab, window, cx| {
                app.reopen_closed_tab(window, cx);
            }))
            .on_action(cx.listener(|app, _: &CloseActiveTab, window, cx| {
                if let Some(sid) = app.selected_session_id.clone() {
                    app.close_tab(&sid, window, cx);
                }
            }))
            .on_action(cx.listener(|app, _: &NextTab, window, cx| {
                app.cycle_tab(1, window, cx);
            }))
            .on_action(cx.listener(|app, _: &PrevTab, window, cx| {
                app.cycle_tab(-1, window, cx);
            }))
            .on_action(cx.listener(|app, _: &NavigateBack, window, cx| {
                app.navigate_back(window, cx);
            }))
            .on_action(cx.listener(|app, _: &NavigateForward, window, cx| {
                app.navigate_forward(window, cx);
            }))
            .on_action(cx.listener(|app, _: &OpenProjectFolder, window, cx| {
                app.choose_project_folder(window, cx);
            }))
            .on_action(cx.listener(|app, _: &JumpTab1, window, cx| app.jump_to_tab(1, window, cx)))
            .on_action(cx.listener(|app, _: &JumpTab2, window, cx| app.jump_to_tab(2, window, cx)))
            .on_action(cx.listener(|app, _: &JumpTab3, window, cx| app.jump_to_tab(3, window, cx)))
            .on_action(cx.listener(|app, _: &JumpTab4, window, cx| app.jump_to_tab(4, window, cx)))
            .on_action(cx.listener(|app, _: &JumpTab5, window, cx| app.jump_to_tab(5, window, cx)))
            .on_action(cx.listener(|app, _: &JumpTab6, window, cx| app.jump_to_tab(6, window, cx)))
            .on_action(cx.listener(|app, _: &JumpTab7, window, cx| app.jump_to_tab(7, window, cx)))
            .on_action(cx.listener(|app, _: &JumpTab8, window, cx| app.jump_to_tab(8, window, cx)))
            .on_action(cx.listener(|app, _: &JumpTab9, window, cx| app.jump_to_tab(9, window, cx)))
            .on_action(cx.listener(|app, _: &OpenSettings, _, cx| {
                app.toggle_settings_modal(cx);
            }))
            .on_action(cx.listener(|app, _: &AttachFiles, window, cx| {
                app.pick_composer_attachments(window, cx);
            }))
            .on_action(cx.listener(|app, _: &ToggleThreadSearch, window, cx| {
                app.thread_search_open = !app.thread_search_open;
                if app.thread_search_open {
                    app.thread_search_input
                        .update(cx, |st, cx| st.focus(window, cx));
                } else {
                    app.thread_search_match_index = 0;
                }
                cx.notify();
            }))
            .on_action(cx.listener(|app, _: &PromptHistoryPrev, window, cx| {
                app.prompt_history_prev(window, cx);
            }))
            .on_action(cx.listener(|app, _: &PromptHistoryNext, window, cx| {
                app.prompt_history_next(window, cx);
            }))
            .on_action(cx.listener(|app, _: &OpenCommandPalette, _, cx| {
                app.palette_open = !app.palette_open;
                cx.notify();
            }))
            .on_action(cx.listener(|app, _: &ZoomIn, _, cx| {
                app.zoom_in(cx);
            }))
            .on_action(cx.listener(|app, _: &ZoomOut, _, cx| {
                app.zoom_out(cx);
            }))
            .on_action(cx.listener(|app, _: &ZoomReset, _, cx| {
                app.zoom_reset(cx);
            }))
            .on_key_down(cx.listener(|app, event: &KeyDownEvent, window, cx| {
                let mods = &event.keystroke.modifiers;
                if (mods.control || mods.platform) && !mods.alt {
                    let key = event.keystroke.key.as_str();
                    if app.composer_input.focus_handle(cx).is_focused(window) {
                        if key == "z" && !mods.shift && app.composer_undo(window, cx) {
                            cx.stop_propagation();
                            return;
                        }
                        if ((key == "z" && mods.shift) || (key == "y" && !mods.shift))
                            && app.composer_redo(window, cx)
                        {
                            cx.stop_propagation();
                            return;
                        }
                    }
                }
                if mods.control || mods.alt || mods.platform || mods.shift {
                    return;
                }
                if !app.active_session.forms.is_empty()
                    && app.page == Page::Threads
                    && !app.palette_open
                    && !app.settings_modal_open
                    && !app.model_picker_open
                    && !app.fork_dialog_open
                    && let Ok(digit) = event.keystroke.key.parse::<usize>()
                    && (1..=9).contains(&digit)
                    && app.pick_active_form_option_by_digit(digit, cx)
                {
                    cx.stop_propagation();
                }
            }))
            .on_action(cx.listener(|app, _: &InterruptSession, window, cx| {
                if app.context_menu.is_some() {
                    app.close_context_menu(cx);
                } else if app.model_picker_open {
                    app.model_picker_open = false;
                    cx.notify();
                } else if app.fork_dialog_open {
                    app.fork_dialog_open = false;
                    cx.notify();
                } else if app.pending_delete_session_id.is_some() {
                    app.pending_delete_session_id = None;
                    cx.notify();
                } else if app.settings_modal_open {
                    app.settings_modal_open = false;
                    cx.notify();
                } else if app.recording_shortcut_id.is_some() {
                    app.recording_shortcut_id = None;
                    cx.notify();
                } else if app.renaming_session_id.is_some() {
                    app.cancel_rename_session(cx);
                } else if app.active_composer_popup(cx).is_some() {
                    app.dismiss_composer_popup(cx);
                } else if app.palette_open {
                    app.palette_open = false;
                    cx.notify();
                } else if app.intelligence_dialog_open {
                    app.intelligence_dialog_open = false;
                    cx.notify();
                } else if app.goal_dialog_open {
                    app.goal_dialog_open = false;
                    cx.notify();
                } else if app.sidebar_open && (app.selection.picking || app.selection.delegates) {
                    app.close_session_selection(window, cx);
                } else if app.thread_search_open {
                    app.thread_search_open = false;
                    app.thread_search_match_index = 0;
                    cx.notify();
                } else if app.composer_mode == ComposerMode::Shell {
                    app.exit_shell_mode(cx);
                } else if app.editing_queue_item_id.is_some() {
                    app.editing_queue_item_id = None;
                    app.composer_input
                        .update(cx, |f, cx| f.set_value("", window, cx));
                    app.status_banner = None;
                    cx.notify();
                } else {
                    app.stop_or_take_back(window, cx);
                }
            }))
            .child(titlebar)
            .when_some(self.status_banner.clone(), |root, msg| {
                root.child(self.render_status_banner(&a, msg, cx))
            })
            .child(div().flex_1().min_h_0().w_full().child(body))
            .child(self.render_debug_bottom_bar(&a, cx))
            .when(self.palette_open, |root| {
                root.child(
                    CommandPalette::new(
                        &a,
                        "redcode-command-palette",
                        "Redcode Commands",
                        palette_actions,
                        true,
                        move |open, _, cx| {
                            let _ = palette_entity.update(cx, |app, cx| {
                                app.palette_open = open;
                                cx.notify();
                            });
                        },
                    )
                    .placeholder("Type a command or jump to a session…"),
                )
            })
            .when(self.settings_modal_open, |root| {
                root.child(
                    Dialog::new(&a, "redcode-settings-modal", "Settings")
                        .size(DialogSize::Wide)
                        .open(true)
                        .on_open_change(move |open, _, cx| {
                            let open = *open;
                            let _ = settings_modal_entity.update(cx, |app, cx| {
                                app.settings_modal_open = open;
                                cx.notify();
                            });
                        })
                        .content(
                            div()
                                .w_full()
                                .h(px(620.))
                                .child(self.render_full_settings_page(&a, cx)),
                        ),
                )
            })
            .when_some(self.pending_delete_session_id.clone(), |root, del_sid| {
                let del_entity = cx.entity().downgrade();
                let del_title = self
                    .sessions
                    .iter()
                    .find(|s| s.id == del_sid)
                    .map(session_display_title)
                    .unwrap_or_else(|| del_sid.clone());
                let sid_confirm = del_sid.clone();
                root.child(
                    Dialog::new(&a, "redcode-delete-session-dialog", "Delete Session?")
                        .size(DialogSize::Small)
                        .open(true)
                        .on_open_change(move |open, _, cx| {
                            if !*open {
                                let _ = del_entity.update(cx, |app, cx| {
                                    app.pending_delete_session_id = None;
                                    cx.notify();
                                });
                            }
                        })
                        .content(
                            div()
                                .w_full()
                                .flex()
                                .flex_col()
                                .gap(a.spatial().gap_md())
                                .child(Text::new(
                                    &a,
                                    format!(
                                        "Permanently delete \"{del_title}\"? This removes the conversation history and cannot be undone."
                                    ),
                                ))
                                .child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .justify_end()
                                        .gap(a.spatial().gap_sm())
                                        .child(
                                            Button::new(&a, "del-ses-cancel", "Cancel")
                                                .variant(ButtonVariant::Ghost)
                                                .size(ControlSize::Sm)
                                                .on_click(cx.listener(|app, _, _, cx| {
                                                    app.pending_delete_session_id = None;
                                                    cx.notify();
                                                })),
                                        )
                                        .child(
                                            Button::new(&a, "del-ses-confirm", "Delete Permanently")
                                                .variant(ButtonVariant::Primary)
                                                .size(ControlSize::Sm)
                                                .on_click(cx.listener(move |app, _, window, cx| {
                                                    app.pending_delete_session_id = None;
                                                    app.delete_session(
                                                        sid_confirm.clone(),
                                                        window,
                                                        cx,
                                                    );
                                                })),
                                        ),
                                ),
                        ),
                )
            })
            .when(self.model_picker_open, |root| {
                root.child(self.render_model_picker_dialog(&a, cx))
            })
            .when(self.fork_dialog_open, |root| {
                root.child(self.render_fork_turn_dialog(&a, cx))
            })
            .when(self.context_menu.is_some(), |root| {
                root.child(self.render_context_menu_overlay(&a, cx))
            })
            .when(!self.toast_queue.is_empty(), |root| {
                root.child(self.render_toast_overlay(&a, cx))
            });
        if let Some(t0) = perf_t0 {
            live_perf::emit(format!(
                "APP_ROOT_RENDER us={} sessions={} msgs={} diffs={} insp={}",
                t0.elapsed().as_micros(),
                self.sessions.len(),
                self.active_session.messages.len(),
                self.active_session.diffs.len(),
                self.inspector_open,
            ));
        }
        out
    }
}

impl RedcodeDesktop {
    pub(crate) fn render_titlebar_elem(
        &self,
        a: &Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.render_titlebar(a, cx).into_any_element()
    }

    fn render_titlebar(&self, a: &Appearance, cx: &mut Context<Self>) -> TitleBar {
        let p = a.palette();
        let scheme_tip = match a.scheme() {
            Scheme::Dark => "Switch to Light theme",
            Scheme::Light => "Switch to Dark theme",
        };
        let back_disabled = !self.can_go_back();
        let fwd_disabled = !self.can_go_forward();

        let mut tab_strip = div()
            .flex_1()
            .min_w_0()
            .ml(px(4.))
            .flex()
            .items_center()
            .gap(px(2.))
            .overflow_hidden();

        for (idx, session) in visible_session_tabs(&self.open_tabs, &self.sessions)
            .into_iter()
            .enumerate()
        {
            let id = &session.id;
            let active =
                self.page == Page::Threads && self.selected_session_id.as_deref() == Some(id.as_str());
            let busy = self.active_sessions.contains(id)
                || (self.selected_session_id.as_deref() == Some(id.as_str())
                    && self.active_session.sending);
            let title = truncate_chars(&session_display_title(session), 22);
            let proj_mono = monogram(&directory_basename(&session.location.directory));
            let sid_select = id.clone();
            let sid_close = id.clone();

            let sid_mid_close = id.clone();
            let sid_ctx = id.clone();
            let pinned = self.is_session_pinned(id);

            tab_strip = tab_strip.child(
                div()
                    .h(px(28.))
                    .max_w(px(196.))
                    .min_w(px(76.))
                    .px(px(2.))
                    .rounded(a.radius())
                    .border_1()
                    .border_color(if active {
                        p.border.gpui()
                    } else {
                        transparent_black()
                    })
                    .bg(if active {
                        p.canvas.gpui()
                    } else {
                        transparent_black()
                    })
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(move |app, _, window, cx| {
                            app.close_tab(&sid_mid_close, window, cx);
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |app, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            app.open_context_menu(
                                ContextMenuTarget::Tab(sid_ctx.clone()),
                                event.position,
                                cx,
                            );
                        }),
                    )
                    .child(
                        KitButton::new(SharedString::from(format!("tb-tab-{idx}")))
                            .ghost()
                            .compact()
                            .with_size(Size::XSmall)
                            .toggled(active)
                            .flex_1()
                            .min_w_0()
                            .h(px(24.))
                            .px(px(6.))
                            .rounded(a.radius())
                            .accessibility_label(title.clone())
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.page = Page::Threads;
                                app.select_session(sid_select.clone(), window, cx);
                            }))
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(
                                        div()
                                            .size(px(16.))
                                            .flex_none()
                                            .rounded(px(3.))
                                            .bg(p.raised.gpui())
                                            .border_1()
                                            .border_color(p.border.gpui())
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(
                                                div()
                                                    .text_size(px(9.))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(if active {
                                                        p.ink.gpui()
                                                    } else {
                                                        p.muted.gpui()
                                                    })
                                                    .child(if pinned {
                                                        "★".to_owned()
                                                    } else {
                                                        proj_mono
                                                    }),
                                            ),
                                    )
                                    .when(busy, |row| {
                                        row.child(
                                            div()
                                                .size(px(5.))
                                                .flex_none()
                                                .rounded_full()
                                                .bg(p.success.gpui()),
                                        )
                                    })
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .text_size(px(12.))
                                            .font_weight(if active {
                                                FontWeight::MEDIUM
                                            } else {
                                                FontWeight::NORMAL
                                            })
                                            .text_color(if active {
                                                p.ink.gpui()
                                            } else {
                                                p.muted.gpui()
                                            })
                                            .whitespace_nowrap()
                                            .child(title),
                                    ),
                            ),
                    )
                    .child(
                        KitButton::new(SharedString::from(format!("tb-tab-close-{idx}")))
                            .ghost()
                            .compact()
                            .with_size(Size::XSmall)
                            .size(px(18.))
                            .p_0()
                            .rounded(a.radius())
                            .text_color(p.muted.gpui())
                            .accessibility_label("Close tab")
                            .tooltip("Close tab (Ctrl+W)")
                            .on_click(cx.listener(move |app, _, window, cx| {
                                cx.stop_propagation();
                                app.close_tab(&sid_close, window, cx);
                            }))
                            .child(RcIcon::Close.render(px(11.))),
                    ),
            );
        }

        let closed_for_menu = self.closed_tabs.clone();
        let sessions_for_closed: Vec<(String, String)> = closed_for_menu
            .iter()
            .rev()
            .take(10)
            .map(|cid| {
                let lbl = self
                    .sessions
                    .iter()
                    .find(|s| &s.id == cid)
                    .map(|s| truncate_chars(&session_display_title(s), 30))
                    .unwrap_or_else(|| cid.clone());
                (cid.clone(), lbl)
            })
            .collect();
        let weak_closed = cx.entity().downgrade();

        tab_strip = tab_strip
            .child(icon_button(
                a,
                "tb-new-session",
                RcIcon::Plus,
                "New session draft (Ctrl+N)",
                self.page == Page::NewSession,
                false,
                cx.listener(|app, _, window, cx| {
                    app.open_new_session_draft(window, cx);
                }),
            ))
            .when(!sessions_for_closed.is_empty(), |row| {
                let items_src = sessions_for_closed.clone();
                let w = weak_closed.clone();
                row.child(ghost_icon_dropdown_lazy(
                    a,
                    "tb-reopen-tab",
                    RcIcon::ChevronDown,
                    "Recently closed tabs (Ctrl+Shift+T)",
                    Anchor::TopRight,
                    move |_, _| {
                        let mut menu = vec![GhostMenuItem::new("Reopen Latest (Ctrl+Shift+T)", {
                            let w_ref = w.clone();
                            move |window, cx| {
                                let _ = w_ref.update(cx, |app, cx| {
                                    app.reopen_closed_tab(window, cx);
                                });
                            }
                        })];
                        for (cid, lbl) in &items_src {
                            let id_open = cid.clone();
                            let w_ref = w.clone();
                            menu.push(GhostMenuItem::new(lbl.clone(), move |window, cx| {
                                let _ = w_ref.update(cx, |app, cx| {
                                    app.closed_tabs.retain(|x| x != &id_open);
                                    app.select_session(id_open.clone(), window, cx);
                                });
                            }));
                        }
                        menu
                    },
                ))
            });

        TitleBar::new()
            .h(px(38.))
            .bg(p.sunken.gpui())
            .border_color(p.border.gpui())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .child(div().px(px(6.)).flex_none().child(a.brand_mark()))
                    .child(icon_button(
                        a,
                        "tb-sidebar",
                        if self.sidebar_open {
                            RcIcon::LayoutLeftFull
                        } else {
                            RcIcon::LayoutLeft
                        },
                        "Toggle sidebar",
                        self.sidebar_open,
                        false,
                        cx.listener(|app, _, _, cx| {
                            app.toggle_sidebar(cx);
                        }),
                    ))
                    .child(icon_button(
                        a,
                        "tb-back",
                        RcIcon::ArrowLeft,
                        "Navigate back",
                        false,
                        back_disabled,
                        cx.listener(|app, _, window, cx| {
                            app.navigate_back(window, cx);
                        }),
                    ))
                    .child(icon_button(
                        a,
                        "tb-forward",
                        RcIcon::ArrowRight,
                        "Navigate forward",
                        false,
                        fwd_disabled,
                        cx.listener(|app, _, window, cx| {
                            app.navigate_forward(window, cx);
                        }),
                    ))
                    .child(tab_strip),
            )
            .child(
                div()
                    .flex_none()
                    .mr_2()
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .child(icon_button(
                        a,
                        "tb-palette",
                        RcIcon::Search,
                        "Command palette (Ctrl+K)",
                        self.palette_open,
                        false,
                        cx.listener(|app, _, _, cx| {
                            app.palette_open = true;
                            cx.notify();
                        }),
                    ))
                    .child(icon_button(
                        a,
                        "tb-refresh",
                        RcIcon::Refresh,
                        "Refresh (Ctrl+R)",
                        false,
                        false,
                        cx.listener(|app, _, window, cx| {
                            app.refresh_all(window, cx);
                        }),
                    ))
                    .child(icon_button(
                        a,
                        "tb-scheme",
                        RcIcon::Theme,
                        scheme_tip,
                        false,
                        false,
                        cx.listener(|app, _, _, cx| {
                            app.toggle_scheme(cx);
                        }),
                    ))
                    .child(icon_button(
                        a,
                        "tb-settings",
                        RcIcon::Settings,
                        "Settings (Ctrl+,)",
                        self.settings_modal_open,
                        false,
                        cx.listener(|app, _, _, cx| {
                            app.toggle_settings_modal(cx);
                        }),
                    )),
            )
    }

    fn render_status_banner(
        &self,
        a: &Appearance,
        msg: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = a.spatial();
        let disconnected = matches!(self.connection, ConnectionState::Disconnected(_));
        div()
            .flex_none()
            .px(s.inset_md())
            .py(px(6.))
            .border_b_1()
            .border_color(a.palette().border.gpui())
            .bg(a.palette().sunken.gpui())
            .flex()
            .items_center()
            .justify_between()
            .gap(s.gap_sm())
            .child(
                div().flex_1().min_w_0().child(
                    Alert::new(a, "workspace-status-banner", msg).tone(if disconnected {
                        Tone::Warning
                    } else {
                        Tone::Info
                    }),
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(s.gap_sm())
                    .when(disconnected, |row| {
                        row.child(
                            Button::new(
                                a,
                                "banner-start-daemon",
                                if self.starting_daemon {
                                    "Starting…"
                                } else {
                                    "Start Daemon"
                                },
                            )
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .disabled(self.starting_daemon)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.start_local_daemon(window, cx);
                            })),
                        )
                    })
                    .child(
                        Button::new(a, "banner-dismiss", "Dismiss")
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.status_banner = None;
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }

    fn render_rail_tile(
        a: &Appearance,
        id: &'static str,
        label: &'static str,
        icon: RcIcon,
        active: bool,
        badge_count: usize,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        let p = a.palette();
        let fg = if active { p.ink.gpui() } else { p.muted.gpui() };
        KitButton::new(id)
            .ghost()
            .compact()
            .with_size(Size::Small)
            .selected(active)
            .toggled(active)
            .w(px(46.))
            .h(px(46.))
            .p_0()
            .rounded(a.radius())
            .text_color(fg)
            .when(active, |el| el.bg(p.selected.gpui()))
            .accessibility_label(label)
            .tooltip(label)
            .on_click(on_click)
            .child(
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(3.))
                    .when(active, |el| {
                        el.child(
                            div()
                                .absolute()
                                .left(px(0.))
                                .top(px(6.))
                                .bottom(px(6.))
                                .w(px(2.))
                                .rounded_full()
                                .bg(p.ink.gpui()),
                        )
                    })
                    .child(icon.render(px(16.)))
                    .child(
                        div()
                            .text_size(px(10.))
                            .font_weight(if active {
                                FontWeight::MEDIUM
                            } else {
                                FontWeight::NORMAL
                            })
                            .child(label),
                    )
                    .when(badge_count > 0, |el| {
                        let txt = if badge_count > 99 {
                            "99+".to_owned()
                        } else {
                            badge_count.to_string()
                        };
                        el.child(
                            div()
                                .absolute()
                                .top(px(2.))
                                .right(px(2.))
                                .px(px(4.))
                                .h(px(13.))
                                .rounded_full()
                                .bg(p.primary.gpui())
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    div()
                                        .text_size(px(9.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.on_primary.gpui())
                                        .child(txt),
                                ),
                        )
                    }),
            )
            .into_any_element()
    }

    fn render_primary_rail(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let p = a.palette();
        let pending_count =
            self.active_session.permissions.len() + self.active_session.forms.len();
        let online_workers = self.workers.as_ref().map_or(0, online_worker_count);
        let running_agents = self.active_sessions.len();
        let is_help = self.page == Page::Connection
            && matches!(
                self.settings_section,
                SettingsSection::Shortcuts | SettingsSection::About
            );
        let is_settings = self.page == Page::Connection && !is_help;

        div()
            .id("redcode-primary-rail")
            .w(px(54.))
            .h_full()
            .flex_none()
            .bg(p.sunken.gpui())
            .border_r_1()
            .border_color(p.border.gpui())
            .py(px(6.))
            .flex()
            .flex_col()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .child(Self::render_rail_tile(
                        a,
                        "rail-home",
                        "Home",
                        RcIcon::Home,
                        matches!(self.page, Page::Home | Page::Threads | Page::NewSession),
                        pending_count,
                        cx.listener(|app, _, window, cx| {
                            if app.page == Page::Threads {
                                app.open_home_page(window, cx);
                            } else if app.selected_session_id.is_some() {
                                app.page = Page::Threads;
                                cx.notify();
                            } else {
                                app.open_new_session_draft(window, cx);
                            }
                        }),
                    ))
                    .child(Self::render_rail_tile(
                        a,
                        "rail-server",
                        "Server",
                        RcIcon::Server,
                        self.page == Page::Workers,
                        online_workers,
                        cx.listener(|app, _, window, cx| {
                            app.page = Page::Workers;
                            app.select_agents_view(AgentsView::Servers, window, cx);
                            cx.notify();
                        }),
                    ))
                    .child(Self::render_rail_tile(
                        a,
                        "rail-agents",
                        "Agents",
                        RcIcon::Activity,
                        self.page == Page::Harnesses,
                        running_agents,
                        cx.listener(|app, _, window, cx| {
                            app.page = Page::Harnesses;
                            let v = app.agents_view;
                            app.load_agents_view_data(v, window, cx);
                            cx.notify();
                        }),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .child(Self::render_rail_tile(
                        a,
                        "rail-settings",
                        "Settings",
                        RcIcon::Settings,
                        is_settings,
                        0,
                        cx.listener(|app, _, window, cx| {
                            app.page = Page::Connection;
                            if matches!(
                                app.settings_section,
                                SettingsSection::Shortcuts | SettingsSection::About
                            ) {
                                app.settings_section = SettingsSection::General;
                            }
                            let s = app.settings_section;
                            app.load_settings_section_data(s, window, cx);
                            cx.notify();
                        }),
                    ))
                    .child(Self::render_rail_tile(
                        a,
                        "rail-help",
                        "Help",
                        RcIcon::Help,
                        is_help,
                        0,
                        cx.listener(|app, _, window, cx| {
                            app.page = Page::Connection;
                            app.select_settings_section(SettingsSection::Shortcuts, window, cx);
                            cx.notify();
                        }),
                    )),
            )
            .into_any_element()
    }

    fn render_application_workspace(
        &mut self,
        a: &Appearance,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let rail_view = self.render_primary_rail(a, cx);
        let sidebar_view = if matches!(self.page, Page::Home | Page::Threads | Page::NewSession)
            && self.sidebar_open
        {
            Some(
                self.sidebar_view
                    .clone()
                    .cached(StyleRefinement::default().size_full())
                    .into_any_element(),
            )
        } else {
            None
        };
        let sidebar_width = self.sidebar_width;
        let resize_weak = cx.entity().downgrade();

        match self.page {
            Page::Home => {
                let content = self.render_home_dashboard(a, cx);
                let mut frame = self.workspace.frame(a).rail(rail_view);
                if let Some(nav) = sidebar_view {
                    frame = frame.resizable_navigation(
                        "Sessions",
                        "Resize sessions sidebar",
                        sidebar_width,
                        px(210.)..=px(420.),
                        nav,
                        move |next_width, _, cx| {
                            let _ = resize_weak.update(cx, |app, cx| {
                                app.set_sidebar_width(next_width, cx);
                            });
                        },
                    );
                }
                frame.content(content)
            }
            Page::NewSession => {
                let content = self.render_new_session_page(a, cx);
                let mut frame = self.workspace.frame(a).rail(rail_view);
                if let Some(nav) = sidebar_view {
                    frame = frame.resizable_navigation(
                        "Sessions",
                        "Resize sessions sidebar",
                        sidebar_width,
                        px(210.)..=px(420.),
                        nav,
                        move |next_width, _, cx| {
                            let _ = resize_weak.update(cx, |app, cx| {
                                app.set_sidebar_width(next_width, cx);
                            });
                        },
                    );
                }
                frame.content(content)
            }
            Page::Threads => {
                let content = if let Some(id) = self.unavailable_thread().map(str::to_owned) {
                    div()
                        .size_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(12.))
                        .child(EmptyState::new(a, "missing-session", "This session cannot be found"))
                        .child(
                            div()
                                .flex()
                                .gap(px(8.))
                                .when(!self.composer_input.read(cx).value().is_empty(), |row| {
                                    row.child(
                                        KitButton::new("copy-missing-draft")
                                            .ghost()
                                            .on_click(cx.listener(|app, _, _, cx| {
                                                let text = app.composer_input.read(cx).value().to_string();
                                                cx.write_to_clipboard(ClipboardItem::new_string(text));
                                            }))
                                            .child("Copy draft"),
                                    )
                                })
                                .child(
                                    KitButton::new("close-missing-tab")
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.close_tab(&id, window, cx);
                                        }))
                                        .child("Close Tab"),
                                ),
                        )
                        .into_any_element()
                } else if self.selected_session_id.is_some() {
                    self.render_thread_with_inspector(a, window, cx)
                } else {
                    let empty_state = if let ConnectionState::Disconnected(ref reason) = self.connection {
                        let desc = if reason.trim().is_empty() {
                            "Unable to reach the RedCode daemon. Start the local daemon, retry connecting, or adjust server settings."
                                .to_owned()
                        } else {
                            format!(
                                "Unable to reach the RedCode daemon ({}). Start the local daemon, retry connecting, or adjust server settings.",
                                truncate_chars(reason.trim(), 120)
                            )
                        };
                        EmptyState::new(a, "workspace-daemon-offline", "RedCode Daemon Offline")
                            .description(desc)
                            .action(
                                Button::new(
                                    a,
                                    "offline-start-daemon",
                                    if self.starting_daemon {
                                        "Starting…"
                                    } else {
                                        "Start Local Daemon"
                                    },
                                )
                                .variant(ButtonVariant::Primary)
                                .size(ControlSize::Sm)
                                .disabled(self.starting_daemon)
                                .on_click(cx.listener(|app, _, window, cx| {
                                    app.start_local_daemon(window, cx);
                                })),
                            )
                            .action(
                                Button::new(a, "offline-retry-connection", "Retry Connection")
                                    .variant(ButtonVariant::Secondary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.refresh_all(window, cx);
                                    })),
                            )
                            .action(
                                Button::new(a, "offline-server-settings", "Server Settings")
                                    .variant(ButtonVariant::Ghost)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.select_settings_section(
                                            SettingsSection::Servers,
                                            window,
                                            cx,
                                        );
                                        app.settings_modal_open = true;
                                        cx.notify();
                                    })),
                            )
                    } else {
                        EmptyState::new(a, "workspace-empty-sessions", "No session open")
                            .description(
                                "Pick a session from the sidebar, press +, or open a project folder.",
                            )
                    };
                    div()
                        .size_full()
                        .bg(a.palette().sunken.gpui())
                        .p(px(6.))
                        .child(
                            div()
                                .size_full()
                                .rounded(a.panel_radius())
                                .bg(a.palette().canvas.gpui())
                                .border_1()
                                .border_color(a.palette().border.gpui())
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    div()
                                        .w_full()
                                        .max_w(px(520.))
                                        .px(a.spatial().inset_lg())
                                        .child(empty_state),
                                ),
                        )
                        .into_any_element()
                };

                let mut frame = self.workspace.frame(a).rail(rail_view);
                if let Some(nav) = sidebar_view {
                    frame = frame.resizable_navigation(
                        "Sessions",
                        "Resize sessions sidebar",
                        sidebar_width,
                        px(210.)..=px(420.),
                        nav,
                        move |next_width, _, cx| {
                            let _ = resize_weak.update(cx, |app, cx| {
                                app.set_sidebar_width(next_width, cx);
                            });
                        },
                    );
                }
                frame.content(content)
            }
            Page::Workers | Page::Harnesses => {
                let content = self.render_agents_hub_page(a, cx);
                self.workspace.frame(a).rail(rail_view).content(content)
            }
            Page::Connection => {
                let content = self.render_full_settings_page(a, cx);
                self.workspace.frame(a).rail(rail_view).content(content)
            }
        }
    }

    pub(crate) fn render_sessions_sidebar_panel(
        &self,
        a: &Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = a.palette();
        let s = a.spatial();
        let filter = self.session_filter_input.read(cx).value().to_string();
        let groups = self.cached_sidebar_groups(&filter);

        let header = div()
            .px(s.inset_sm())
            .pt(s.inset_sm())
            .pb(px(4.))
            .flex()
            .items_center()
            .gap(px(4.))
            .child(div().flex_1().min_w_0().child(a.field(
                "sidebar-filter-sessions",
                &self.session_filter_input,
                if self.selection.delegates { "Find subagents" } else { "Filter sessions" },
            )))
            .child(icon_button(
                a,
                "sidebar-search-btn",
                RcIcon::Search,
                "Search in conversation (Ctrl+F)",
                self.thread_search_open,
                false,
                cx.listener(|app, _, window, cx| {
                    app.thread_search_open = !app.thread_search_open;
                    if app.thread_search_open {
                        app.thread_search_input
                            .update(cx, |st, cx| st.focus(window, cx));
                    } else {
                        app.thread_search_match_index = 0;
                    }
                    cx.notify();
                }),
            ))
            .child(icon_button(
                a,
                "sidebar-new-session",
                RcIcon::Plus,
                "New session draft (Ctrl+N)",
                self.page == Page::NewSession,
                false,
                cx.listener(|app, _, window, cx| {
                    app.open_new_session_draft(window, cx);
                }),
            ));

        if self.selection.delegates || (self.selection.picking && self.sessions.is_empty()) {
            return self.render_session_choices(a, header, Vec::new(), &filter, cx);
        }
        let att_active = self.sidebar_mode == SidebarMode::Attention;
        let proj_active = self.sidebar_mode == SidebarMode::ByProject;
        let controls = div()
            .px(s.inset_sm())
            .border_b_1()
            .border_color(p.border.gpui())
            .grid()
            .grid_cols(2)
            .items_center()
            .gap(px(4.))
            .child(
                KitButton::new("mode-attention")
                    .ghost()
                    .compact()
                    .with_size(Size::XSmall)
                    .selected(att_active)
                    .toggled(att_active)
                    .h(px(28.))
                    .px(px(4.))
                    .rounded(px(0.))
                    .border_b_2()
                    .border_color(if att_active {
                        p.ink.gpui()
                    } else {
                        transparent_black()
                    })
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.sidebar_mode = SidebarMode::Attention;
                        app.notify_sidebar(cx);
                    }))
                    .child(
                        Text::new(a, "By attention")
                            .role(TextRole::Caption)
                            .medium(att_active)
                            .muted(!att_active),
                    ),
            )
            .child(
                KitButton::new("mode-project")
                    .ghost()
                    .compact()
                    .with_size(Size::XSmall)
                    .selected(proj_active)
                    .toggled(proj_active)
                    .h(px(28.))
                    .px(px(4.))
                    .rounded(px(0.))
                    .border_b_2()
                    .border_color(if proj_active {
                        p.ink.gpui()
                    } else {
                        transparent_black()
                    })
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.sidebar_mode = SidebarMode::ByProject;
                        app.notify_sidebar(cx);
                    }))
                    .child(
                        Text::new(a, "By project")
                            .role(TextRole::Caption)
                            .medium(proj_active)
                            .muted(!proj_active),
                    ),
            )
            .child(
                KitButton::new("mode-subagents").ghost().compact().with_size(Size::XSmall)
                    .on_click(cx.listener(|app, _, window, cx| app.open_session_selection(true, window, cx)))
                    .child("Subagents"),
            )
            .child(
                KitButton::new("mode-select").ghost().compact().with_size(Size::XSmall)
                    .accessibility_label("Select sessions")
                    .on_click(cx.listener(|app, _, window, cx| app.open_session_selection(false, window, cx)))
                    .child("Select"),
            );

        #[derive(Clone)]
        enum SidebarRow {
            PinnedHeader,
            ProjectsHeader,
            ProjectHeader {
                idx: usize,
                directory: String,
                label: String,
                monogram: String,
                collapsed: bool,
            },
            SessionRow {
                id: String,
                title: String,
                age: String,
                active: bool,
                is_running: bool,
                needs_attention: bool,
                pinned: bool,
            },
            ShowMore {
                idx: usize,
                directory: String,
                extra: usize,
                show_all: bool,
            },
            RecentsHeader,
            RecentRow {
                id: String,
                title: String,
                monogram: String,
                age: String,
                active: bool,
            },
            AttentionRow {
                id: String,
                title: String,
                dir_name: String,
                age: String,
                active: bool,
                is_running: bool,
                needs_attention: bool,
            },
        }

        let body_el: AnyElement = if self.sessions.is_empty() {
            div()
                .p(s.inset_sm())
                .child(
                    Text::new(a, "No sessions yet")
                        .role(TextRole::Caption)
                        .muted(true),
                )
                .into_any_element()
        } else {
            let mut rows: Vec<SidebarRow> = Vec::new();
            let needle_pin = filter.trim().to_lowercase();
            let pinned_list: Vec<&redcode_client::SessionInfo> = self
                .sessions
                .iter()
                .filter(|s| {
                    self.pinned_sessions.contains(&s.id)
                        && (needle_pin.is_empty()
                            || session_display_title(s)
                                .to_lowercase()
                                .contains(&needle_pin)
                            || s.location.directory.to_lowercase().contains(&needle_pin))
                })
                .collect();
            if !pinned_list.is_empty() {
                rows.push(SidebarRow::PinnedHeader);
                for session in pinned_list {
                    let sid = session.id.clone();
                    rows.push(SidebarRow::SessionRow {
                        active: self.selected_session_id.as_deref() == Some(sid.as_str()),
                        is_running: self.active_sessions.contains(&sid),
                        needs_attention: self.attention_sessions.contains(&sid),
                        pinned: true,
                        title: truncate_chars(&session_display_title(session), 22),
                        age: format_relative_age(
                            session.time.as_ref().and_then(|t| t.updated.or(t.created)),
                        ),
                        id: sid,
                    });
                }
            }
            let is_by_project = self.sidebar_mode == SidebarMode::ByProject;
            if is_by_project && !groups.is_empty() {
                rows.push(SidebarRow::ProjectsHeader);
                let primary_count = groups
                    .iter()
                    .rposition(|g| g.sessions.len() > 1 || g.directory.starts_with("\0group:"))
                    .map_or(1, |idx| idx + 1);
                let (primary, rest) = groups.split_at(primary_count.min(groups.len()));

                for (g_idx, group) in primary.iter().enumerate() {
                    let collapsed = self.collapsed_projects.contains(&group.directory);
                    let show_all = self.expanded_projects.contains(&group.directory);
                    rows.push(SidebarRow::ProjectHeader {
                        idx: g_idx,
                        directory: group.directory.clone(),
                        label: truncate_chars(&group.label, 22),
                        monogram: group.monogram.clone(),
                        collapsed,
                    });
                    if !collapsed {
                        let visible_limit = if show_all { group.sessions.len() } else { 5 };
                        for session in group.sessions.iter().take(visible_limit) {
                            let sid = session.id.clone();
                            rows.push(SidebarRow::SessionRow {
                                active: self.selected_session_id.as_deref() == Some(sid.as_str()),
                                is_running: self.active_sessions.contains(&sid),
                                needs_attention: self.attention_sessions.contains(&sid),
                                pinned: self.pinned_sessions.contains(&sid),
                                title: truncate_chars(&session_display_title(session), 24),
                                age: format_relative_age(
                                    session.time.as_ref().and_then(|t| t.updated.or(t.created)),
                                ),
                                id: sid,
                            });
                        }
                        if group.sessions.len() > 5 {
                            rows.push(SidebarRow::ShowMore {
                                idx: g_idx,
                                directory: group.directory.clone(),
                                extra: group.sessions.len() - 5,
                                show_all,
                            });
                        }
                    }
                }

                if !rest.is_empty() {
                    rows.push(SidebarRow::RecentsHeader);
                    for group in rest.iter().take(12) {
                        for session in &group.sessions {
                            let sid = session.id.clone();
                            rows.push(SidebarRow::RecentRow {
                                active: self.selected_session_id.as_deref() == Some(sid.as_str()),
                                title: truncate_chars(&session_display_title(session), 21),
                                monogram: monogram(&group.label),
                                age: format_relative_age(
                                    session.time.as_ref().and_then(|t| t.updated.or(t.created)),
                                ),
                                id: sid,
                            });
                        }
                    }
                }
            } else if !is_by_project {
                let needle = filter.trim().to_lowercase();
                let mut prioritized: Vec<&redcode_client::SessionInfo> = self
                    .sessions
                    .iter()
                    .filter(|session| {
                        if self.pinned_sessions.contains(&session.id) {
                            return false;
                        }
                        if needle.is_empty() {
                            return true;
                        }
                        let title_full = session_display_title(session);
                        title_full.to_lowercase().contains(&needle)
                            || session.location.directory.to_lowercase().contains(&needle)
                    })
                    .collect();
                prioritized.sort_by_key(|s| {
                    if self.attention_sessions.contains(&s.id) {
                        0u8
                    } else if self.active_sessions.contains(&s.id) {
                        1u8
                    } else {
                        2u8
                    }
                });
                for session in prioritized {
                    let sid = session.id.clone();
                    rows.push(SidebarRow::AttentionRow {
                        active: self.selected_session_id.as_deref() == Some(sid.as_str()),
                        is_running: self.active_sessions.contains(&sid),
                        needs_attention: self.attention_sessions.contains(&sid),
                        title: truncate_chars(&session_display_title(session), 24),
                        dir_name: truncate_chars(&directory_basename(&session.location.directory), 22),
                        age: format_relative_age(
                            session.time.as_ref().and_then(|t| t.updated.or(t.created)),
                        ),
                        id: sid,
                    });
                }
            }

            if self.selection.picking {
                let ids = rows.into_iter().filter_map(|row| match row {
                    SidebarRow::SessionRow { id, .. } | SidebarRow::AttentionRow { id, .. }
                        | SidebarRow::RecentRow { id, .. } => Some(id),
                    _ => None,
                }).collect();
                return self.render_session_choices(a, header, ids, &filter, cx);
            }
            let row_count = rows.len();
            self.track_sidebar_rows(is_by_project, &filter, rows.iter().map(|row| match row {
                SidebarRow::PinnedHeader => (0, ""),
                SidebarRow::ProjectsHeader => (1, ""),
                SidebarRow::ProjectHeader { directory, .. } => (2, directory.as_str()),
                SidebarRow::SessionRow { id, pinned, .. } => (if *pinned { 3 } else { 4 }, id.as_str()),
                SidebarRow::ShowMore { directory, .. } => (5, directory.as_str()),
                SidebarRow::RecentsHeader => (6, ""),
                SidebarRow::RecentRow { id, .. } => (7, id.as_str()),
                SidebarRow::AttentionRow { id, .. } => (8, id.as_str()),
            }));
            let rows_arc = Arc::new(rows);
            let list_entity = cx.entity().clone();
            let list_a = a.clone();
            let inset_x = s.inset_sm();

            uniform_list(
                if is_by_project {
                    "sidebar-projects-ulist"
                } else {
                    "sidebar-attention-ulist"
                },
                row_count,
                move |range, _window, cx| {
                    let a = &list_a;
                    let p = a.palette();
                    list_entity.update(cx, |_app, cx| {
                        let mut rendered = Vec::with_capacity(range.len());
                        for idx in range {
                            let Some(row) = rows_arc.get(idx) else {
                                continue;
                            };
                            let el: AnyElement = match row {
                                SidebarRow::PinnedHeader => div()
                                    .w_full()
                                    .h(px(28.))
                                    .px(inset_x)
                                    .flex()
                                    .items_center()
                                    .child(div().px(px(4.)).child(Eyebrow::new(a, "★ Pinned")))
                                    .into_any_element(),
                                SidebarRow::ProjectsHeader => div()
                                    .w_full()
                                    .h(px(32.))
                                    .px(inset_x)
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(div().px(px(4.)).child(Eyebrow::new(a, "Projects")))
                                    .child(icon_button(
                                        a,
                                        "sidebar-open-folder",
                                        RcIcon::FolderAdd,
                                        "Open project folder",
                                        false,
                                        false,
                                        cx.listener(|app, _, window, cx| {
                                            app.choose_project_folder(window, cx);
                                        }),
                                    ))
                                    .into_any_element(),
                                SidebarRow::ProjectHeader {
                                    idx: g_idx,
                                    directory,
                                    label,
                                    monogram: mono,
                                    collapsed,
                                } => {
                                    let dir_toggle = directory.clone();
                                    let dir_new = directory.clone();
                                    let dir_ctx = directory.clone();
                                    let collapsed = *collapsed;
                                    let g_idx = *g_idx;
                                    div()
                                        .w_full()
                                        .h(px(32.))
                                        .px(inset_x)
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(4.))
                                        .on_mouse_down(
                                            MouseButton::Right,
                                            cx.listener(move |app, ev: &MouseDownEvent, _, cx| {
                                                cx.stop_propagation();
                                                if dir_ctx.starts_with("\0group:") { return; }
                                                app.open_context_menu(
                                                    ContextMenuTarget::Project(dir_ctx.clone()),
                                                    ev.position,
                                                    cx,
                                                );
                                            }),
                                        )
                                        .child(
                                            KitButton::new(SharedString::from(format!(
                                                "proj-hdr-{g_idx}"
                                            )))
                                            .ghost()
                                            .compact()
                                            .with_size(Size::XSmall)
                                            .aria_expanded(!collapsed)
                                            .flex_1()
                                            .min_w_0()
                                            .h(px(28.))
                                            .px(px(6.))
                                            .rounded(a.radius())
                                            .on_click(cx.listener(move |app, _, _, cx| {
                                                app.toggle_project_collapsed(
                                                    dir_toggle.clone(),
                                                    cx,
                                                );
                                            }))
                                            .child(
                                                div()
                                                    .w_full()
                                                    .min_w_0()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(6.))
                                                    .child(
                                                        div().text_color(p.muted.gpui()).child(
                                                            if collapsed {
                                                                RcIcon::ChevronRight.render(px(12.))
                                                            } else {
                                                                RcIcon::ChevronDown.render(px(12.))
                                                            },
                                                        ),
                                                    )
                                                    .child(
                                                        div()
                                                            .size(px(18.))
                                                            .rounded(a.radius())
                                                            .bg(p.raised.gpui())
                                                            .border_1()
                                                            .border_color(p.border.gpui())
                                                            .flex()
                                                            .items_center()
                                                            .justify_center()
                                                            .child(
                                                                a.text(TextRole::Caption)
                                                                    .font_weight(
                                                                        FontWeight::SEMIBOLD,
                                                                    )
                                                                    .text_color(p.muted.gpui())
                                                                    .child(mono.clone()),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .overflow_hidden()
                                                            .child(
                                                                Text::new(a, label.clone())
                                                                    .role(TextRole::Caption)
                                                                    .medium(true),
                                                            ),
                                                    ),
                                            ),
                                        )
                                        .when(!directory.starts_with("\0group:"), |header| header.child(
                                            Button::new(
                                                a,
                                                SharedString::from(format!("proj-add-{g_idx}")),
                                                "+",
                                            )
                                            .variant(ButtonVariant::Ghost)
                                            .size(ControlSize::Sm)
                                            .on_click(cx.listener(move |app, _, window, cx| {
                                                cx.stop_propagation();
                                                app.create_session_in(
                                                    Some(dir_new.clone()),
                                                    None,
                                                    window,
                                                    cx,
                                                );
                                            })),
                                        ))
                                        .into_any_element()
                                }
                                SidebarRow::SessionRow {
                                    id,
                                    title,
                                    age,
                                    active,
                                    is_running,
                                    needs_attention,
                                    pinned,
                                } => {
                                    let sid = id.clone();
                                    let sid_ctx = id.clone();
                                    let active = *active;
                                    let is_running = *is_running;
                                    let needs_attention = *needs_attention;
                                    let pinned = *pinned;
                                    let row_title = if pinned {
                                        format!("★ {title}")
                                    } else {
                                        title.clone()
                                    };
                                    div()
                                        .w_full()
                                        .h(px(32.))
                                        .px(inset_x)
                                        .flex()
                                        .items_center()
                                        .on_mouse_down(
                                            MouseButton::Right,
                                            cx.listener(move |app, ev: &MouseDownEvent, _, cx| {
                                                cx.stop_propagation();
                                                app.open_context_menu(
                                                    ContextMenuTarget::Session(sid_ctx.clone()),
                                                    ev.position,
                                                    cx,
                                                );
                                            }),
                                        )
                                        .child(
                                            KitButton::new(SharedString::from(format!(
                                                "ses-row-{idx}-{sid}"
                                            )))
                                            .ghost()
                                            .compact()
                                            .with_size(Size::XSmall)
                                            .selected(active)
                                            .w_full()
                                            .h(px(28.))
                                            .pl(px(22.))
                                            .pr(px(8.))
                                            .rounded(a.radius())
                                            .when(active, |btn| btn.bg(p.selected.gpui()))
                                            .on_click(cx.listener(move |app, _, window, cx| {
                                                app.select_session(sid.clone(), window, cx);
                                            }))
                                            .child(
                                                div()
                                                    .w_full()
                                                    .min_w_0()
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap(px(6.))
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .flex()
                                                            .items_center()
                                                            .gap(px(6.))
                                                            .when(
                                                                needs_attention || is_running,
                                                                |r| {
                                                                    r.child(
                                                                        div()
                                                                            .size(px(6.))
                                                                            .rounded_full()
                                                                            .bg(if needs_attention {
                                                                                p.primary.gpui()
                                                                            } else {
                                                                                p.success.gpui()
                                                                            }),
                                                                    )
                                                                },
                                                            )
                                                            .child(
                                                                div()
                                                                    .flex_1()
                                                                    .min_w_0()
                                                                    .overflow_hidden()
                                                                    .child(
                                                                        Text::new(a, row_title)
                                                                            .role(TextRole::Caption)
                                                                            .medium(
                                                                                active
                                                                                    || needs_attention,
                                                                            )
                                                                            .muted(
                                                                                !active
                                                                                    && !needs_attention
                                                                                    && !is_running,
                                                                            ),
                                                                    ),
                                                            ),
                                                    )
                                                    .when(!age.is_empty(), |row| {
                                                        row.child(
                                                            Text::new(a, age.clone())
                                                                .role(TextRole::Caption)
                                                                .muted(true),
                                                        )
                                                    }),
                                            ),
                                        )
                                        .into_any_element()
                                }
                                SidebarRow::ShowMore {
                                    idx: g_idx,
                                    directory,
                                    extra,
                                    show_all,
                                } => {
                                    let dir_more = directory.clone();
                                    let g_idx = *g_idx;
                                    let extra = *extra;
                                    let show_all = *show_all;
                                    div()
                                        .w_full()
                                        .h(px(32.))
                                        .px(inset_x)
                                        .pl(px(26.))
                                        .flex()
                                        .items_center()
                                        .child(
                                            Button::new(
                                                a,
                                                SharedString::from(format!("proj-more-{g_idx}")),
                                                if show_all {
                                                    "Show less".into()
                                                } else {
                                                    format!("Show more {extra}")
                                                },
                                            )
                                            .variant(ButtonVariant::Ghost)
                                            .size(ControlSize::Sm)
                                            .on_click(cx.listener(move |app, _, _, cx| {
                                                app.toggle_project_show_all(dir_more.clone(), cx);
                                            })),
                                        )
                                        .into_any_element()
                                }
                                SidebarRow::RecentsHeader => div()
                                    .w_full()
                                    .h(px(32.))
                                    .px(inset_x)
                                    .pt(px(6.))
                                    .flex()
                                    .items_center()
                                    .child(div().px(px(4.)).child(Eyebrow::new(a, "Recents")))
                                    .into_any_element(),
                                SidebarRow::RecentRow {
                                    id,
                                    title,
                                    monogram: mono,
                                    age,
                                    active,
                                } => {
                                    let sid = id.clone();
                                    let sid_ctx = id.clone();
                                    let active = *active;
                                    div()
                                        .w_full()
                                        .h(px(32.))
                                        .px(inset_x)
                                        .flex()
                                        .items_center()
                                        .on_mouse_down(
                                            MouseButton::Right,
                                            cx.listener(move |app, ev: &MouseDownEvent, _, cx| {
                                                cx.stop_propagation();
                                                app.open_context_menu(
                                                    ContextMenuTarget::Session(sid_ctx.clone()),
                                                    ev.position,
                                                    cx,
                                                );
                                            }),
                                        )
                                        .child(
                                            KitButton::new(SharedString::from(format!("rec-{sid}")))
                                                .ghost()
                                                .compact()
                                                .with_size(Size::XSmall)
                                                .selected(active)
                                                .w_full()
                                                .h(px(28.))
                                                .px(px(6.))
                                                .rounded(a.radius())
                                                .when(active, |btn| btn.bg(p.selected.gpui()))
                                                .on_click(cx.listener(move |app, _, window, cx| {
                                                    app.select_session(sid.clone(), window, cx);
                                                }))
                                                .child(
                                                    div()
                                                        .w_full()
                                                        .min_w_0()
                                                        .flex()
                                                        .items_center()
                                                        .justify_between()
                                                        .gap(px(6.))
                                                        .child(
                                                            div()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .flex()
                                                                .items_center()
                                                                .gap(px(6.))
                                                                .child(
                                                                    div()
                                                                        .size(px(18.))
                                                                        .flex_none()
                                                                        .rounded(a.radius())
                                                                        .bg(p.raised.gpui())
                                                                        .border_1()
                                                                        .border_color(
                                                                            p.border.gpui(),
                                                                        )
                                                                        .flex()
                                                                        .items_center()
                                                                        .justify_center()
                                                                        .child(
                                                                            a.text(TextRole::Caption)
                                                                                .font_weight(
                                                                                    FontWeight::SEMIBOLD,
                                                                                )
                                                                                .text_color(
                                                                                    p.muted.gpui(),
                                                                                )
                                                                                .child(mono.clone()),
                                                                        ),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .flex_1()
                                                                        .min_w_0()
                                                                        .overflow_hidden()
                                                                        .child(
                                                                            Text::new(
                                                                                a,
                                                                                title.clone(),
                                                                            )
                                                                            .role(TextRole::Caption)
                                                                            .medium(active)
                                                                            .muted(!active),
                                                                        ),
                                                                ),
                                                        )
                                                        .when(!age.is_empty(), |r| {
                                                            r.child(
                                                                Text::new(a, age.clone())
                                                                    .role(TextRole::Caption)
                                                                    .muted(true),
                                                            )
                                                        }),
                                                ),
                                        )
                                        .into_any_element()
                                }
                                SidebarRow::AttentionRow {
                                    id,
                                    title,
                                    dir_name,
                                    age,
                                    active,
                                    is_running,
                                    needs_attention,
                                } => {
                                    let sid = id.clone();
                                    let sid_click = sid.clone();
                                    let sid_ctx = sid.clone();
                                    let active = *active;
                                    let is_running = *is_running;
                                    let needs_attention = *needs_attention;
                                    div()
                                        .w_full()
                                        .h(px(52.))
                                        .px(inset_x)
                                        .py(px(2.))
                                        .flex()
                                        .items_center()
                                        .on_mouse_down(
                                            MouseButton::Right,
                                            cx.listener(move |app, ev: &MouseDownEvent, _, cx| {
                                                cx.stop_propagation();
                                                app.open_context_menu(
                                                    ContextMenuTarget::Session(sid_ctx.clone()),
                                                    ev.position,
                                                    cx,
                                                );
                                            }),
                                        )
                                        .child(
                                            KitButton::new(SharedString::from(format!("att-{sid}")))
                                                .ghost()
                                                .compact()
                                                .with_size(Size::XSmall)
                                                .selected(active)
                                                .w_full()
                                                .h(px(48.))
                                                .px(px(8.))
                                                .py(px(4.))
                                                .rounded(a.radius())
                                                .when(active, |btn| btn.bg(p.selected.gpui()))
                                                .on_click(cx.listener(move |app, _, window, cx| {
                                                    app.select_session(
                                                        sid_click.clone(),
                                                        window,
                                                        cx,
                                                    );
                                                }))
                                                .child(
                                                    div()
                                                        .w_full()
                                                        .min_w_0()
                                                        .flex()
                                                        .flex_col()
                                                        .gap(px(2.))
                                                        .child(
                                                            div()
                                                                .flex()
                                                                .items_center()
                                                                .justify_between()
                                                                .gap(px(6.))
                                                                .child(
                                                                    div()
                                                                        .flex_1()
                                                                        .min_w_0()
                                                                        .flex()
                                                                        .items_center()
                                                                        .gap(px(6.))
                                                                        .when(
                                                                            needs_attention
                                                                                || is_running,
                                                                            |r| {
                                                                                r.child(
                                                                                    div()
                                                                                        .size(px(6.))
                                                                                        .rounded_full()
                                                                                        .bg(if needs_attention {
                                                                                            p.primary.gpui()
                                                                                        } else {
                                                                                            p.success.gpui()
                                                                                        }),
                                                                                )
                                                                            },
                                                                        )
                                                                        .child(
                                                                            Text::new(
                                                                                a,
                                                                                title.clone(),
                                                                            )
                                                                            .role(TextRole::Caption)
                                                                            .medium(
                                                                                active
                                                                                    || needs_attention,
                                                                            )
                                                                            .muted(
                                                                                !active
                                                                                    && !needs_attention
                                                                                    && !is_running,
                                                                            ),
                                                                        ),
                                                                )
                                                                .when(!age.is_empty(), |r| {
                                                                    r.child(
                                                                        Text::new(a, age.clone())
                                                                            .role(TextRole::Caption)
                                                                            .muted(true),
                                                                    )
                                                                }),
                                                        )
                                                        .child(
                                                            div()
                                                                .flex()
                                                                .items_center()
                                                                .justify_between()
                                                                .gap(px(4.))
                                                                .child(
                                                                    Text::new(a, dir_name.clone())
                                                                        .role(TextRole::Caption)
                                                                        .muted(true),
                                                                )
                                                                .when(needs_attention, |r| {
                                                                    r.child(
                                                                        Badge::new(
                                                                            a,
                                                                            SharedString::from(
                                                                                format!(
                                                                                    "att-badge-{sid}"
                                                                                ),
                                                                            ),
                                                                            "Needs input",
                                                                        )
                                                                        .tone(Tone::Warning),
                                                                    )
                                                                })
                                                                .when(
                                                                    !needs_attention && is_running,
                                                                    |r| {
                                                                        r.child(
                                                                            Badge::new(
                                                                                a,
                                                                                SharedString::from(
                                                                                    format!(
                                                                                        "run-badge-{sid}"
                                                                                    ),
                                                                                ),
                                                                                "Running",
                                                                            )
                                                                            .tone(Tone::Success),
                                                                        )
                                                                    },
                                                                ),
                                                        ),
                                                ),
                                        )
                                        .into_any_element()
                                }
                            };
                            rendered.push(el);
                        }
                        rendered
                    })
                },
            )
            .track_scroll(&self.sidebar_scroll_handle)
            .size_full()
            .into_any_element()
        };

        SidebarPanel::new("sessions-sidebar-panel", "Sessions", body_el)
            .virtualized(true)
            .header(header)
            .controls(controls)
            .render(a)
    }

    fn render_thread_with_inspector(
        &self,
        a: &Appearance,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = a.palette();
        let thread = div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .rounded(a.panel_radius())
            .bg(p.canvas.gpui())
            .border_1()
            .border_color(p.border.gpui())
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(
                div().flex_1().min_h_0().w_full().overflow_hidden().child(
                    self.thread_view
                        .clone()
                        .cached(StyleRefinement::default().size_full()),
                ),
            )
            .child(
                // Composer has dynamic content height (multi-line textarea, popups, docks), so it
                // must NOT use `.cached(w_full())` without a fixed height — otherwise gpui-fast
                // skips measuring its children on cache hit and collapses the composer to 0px.
                div().flex_none().w_full().child(self.composer_view.clone()),
            )
            .into_any_element();

        if !self.inspector_open {
            return div()
                .size_full()
                .min_w_0()
                .min_h_0()
                .bg(p.sunken.gpui())
                .p(px(6.))
                .child(thread)
                .into_any_element();
        }
        let inspector = div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .rounded(a.panel_radius())
            .bg(p.canvas.gpui())
            .border_1()
            .border_color(p.border.gpui())
            .overflow_hidden()
            .child(
                self.workbench_view
                    .clone()
                    .cached(StyleRefinement::default().size_full()),
            )
            .into_any_element();

        let viewport_w = window.viewport_size().width;
        let reserved = px(58.) + if self.sidebar_open { self.sidebar_width } else { px(0.) };
        let available = (viewport_w - reserved).max(px(640.));
        let min_thread = px(380.);
        let max_thread = (available - px(280.)).max(min_thread);
        let thread_extent = (available - self.inspector_width).clamp(min_thread, max_thread);
        let avail_for_cb = available;
        let weak = cx.entity().downgrade();

        div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .bg(p.sunken.gpui())
            .p(px(6.))
            .child(
                SplitView::new(
                    "thread-inspector-split",
                    "Resize workbench panel",
                    Axis::Horizontal,
                    thread_extent,
                    min_thread..=max_thread,
                    self.inspector_divider.clone(),
                )
                .render(thread, inspector, move |new_thread_w, _, cx| {
                    let new_insp = (avail_for_cb - new_thread_w).clamp(px(280.), px(760.));
                    let _ = weak.update(cx, |app, cx| {
                        app.set_inspector_width(new_insp, cx);
                    });
                }),
            )
            .into_any_element()
    }

    pub(crate) fn render_thread_timeline_only(
        &self,
        a: &Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = a.palette();
        let s = a.spatial();

        let current = self
            .selected_session_id
            .as_deref()
            .and_then(|id| self.sessions.iter().find(|s| s.id == id));

        let Some(session) = current else {
            return div()
                .size_full()
                .min_w_0()
                .min_h_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    EmptyState::new(a, "no-session-selected", "No session selected").description(
                        "Pick a session from the sidebar or press + New.",
                    ),
                )
                .into_any_element();
        };

        let context_pct = compute_context_percent(session, &self.models);
        let cost_label = session
            .cost
            .filter(|v| *v > 0.0001)
            .map(|v| format!("${v:.2}"));
        let diff_count = self.active_session.diffs.len();
        let is_running =
            self.active_sessions.contains(&session.id) || self.active_session.sending;
        let running_elapsed = if is_running {
            let started_ms = self
                .active_session
                .messages
                .iter()
                .rev()
                .find_map(|m| match m {
                    SessionMessage::Assistant { time: Some(t), .. } if t.completed.is_none() => {
                        t.created
                    }
                    _ => None,
                })
                .or_else(|| session.time.as_ref().and_then(|t| t.updated));
            started_ms.and_then(|start| {
                let start_ms = if start < 10_000_000_000 {
                    start.saturating_mul(1000)
                } else {
                    start
                };
                let now_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .ok()?
                    .as_millis() as u64;
                let diff = now_ms.saturating_sub(start_ms);
                (diff > 0 && diff < 86_400_000).then(|| format_elapsed_ms(diff as i64))
            })
        } else {
            None
        };
        let has_pending_requests =
            !self.active_session.permissions.is_empty() || !self.active_session.forms.is_empty();
        let is_renaming = self.renaming_session_id.as_deref() == Some(session.id.as_str());

        let menu_weak = cx.entity().downgrade();
        let sid_for_menu = session.id.clone();

        let search_needle = if self.thread_search_open {
            self.thread_search_input
                .read(cx)
                .value()
                .trim()
                .to_lowercase()
        } else {
            String::new()
        };
        let total_matches = if search_needle.is_empty() {
            0
        } else {
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            let queued_compaction_ids: Vec<String> = self
                .active_session
                .inbox
                .iter()
                .filter(|item| {
                    item.kind
                        .as_deref()
                        .is_some_and(|k| k.eq_ignore_ascii_case("compaction"))
                })
                .map(|item| item.id.clone())
                .collect();
            let projected = self.cached_canonical_timeline(
                &session.id,
                is_running,
                &queued_compaction_ids,
                now_ms,
            );
            projected
                .entries
                .iter()
                .filter(|entry| canonical_entry_matches(entry, &search_needle))
                .count()
        };
        let current_match_idx = if total_matches == 0 {
            0
        } else {
            self.thread_search_match_index % total_matches
        };

        let delivery_active = self.inspector_open
            && !self.workbench_launcher_open
            && self.inspector_tab == InspectorTab::Delivery;
        let creator_active = self.inspector_open
            && !self.workbench_launcher_open
            && self.inspector_tab == InspectorTab::Creator;
        let term_active = self.inspector_open
            && !self.workbench_launcher_open
            && self.inspector_tab == InspectorTab::Terminal;
        let review_active = self.inspector_open
            && !self.workbench_launcher_open
            && self.inspector_tab == InspectorTab::Review;
        let context_active = self.inspector_open
            && !self.workbench_launcher_open
            && self.inspector_tab == InspectorTab::Context;
        let browser_active = self.inspector_open
            && !self.workbench_launcher_open
            && self.inspector_tab == InspectorTab::Browser;
        let file_active = self.inspector_open
            && !self.workbench_launcher_open
            && self.inspector_tab == InspectorTab::File;

        let header = div()
            .flex_none()
            .px(s.inset_sm())
            .py(px(6.))
            .border_b_1()
            .border_color(p.border.gpui())
            .bg(p.canvas.gpui())
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .h(px(32.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(icon_button(
                                a,
                                "hdr-project-btn",
                                RcIcon::Folder,
                                format!("Open folder: {}", session.location.directory),
                                false,
                                false,
                                cx.listener(|app, _, _, cx| {
                                    app.open_active_directory_in_os(cx);
                                }),
                            ))
                            .child(self.render_session_ancestor_trail(session, a, cx))
                            .child({
                                let sid_inline_ren = session.id.clone();
                                KitButton::new("hdr-session-title-rename")
                                    .ghost()
                                    .compact()
                                    .with_size(Size::XSmall)
                                    .h(px(24.))
                                    .px(px(6.))
                                    .min_w_0()
                                    .rounded(a.radius())
                                    .tooltip("Rename session")
                                    .on_click(cx.listener(move |app, _, window, cx| {
                                        app.begin_rename_session(
                                            sid_inline_ren.clone(),
                                            window,
                                            cx,
                                        );
                                    }))
                                    .child(
                                        Text::new(
                                            a,
                                            truncate_chars(&session_display_title(session), 26),
                                        )
                                        .role(TextRole::Caption)
                                        .medium(true),
                                    )
                            })
                            .child(self.render_session_running_menu(session, a, cx))
                            .when_some(context_pct, |row, pct| {
                                let pct_color = if pct >= 85 {
                                    p.danger.gpui()
                                } else if pct >= 65 {
                                    p.primary.gpui()
                                } else {
                                    p.muted.gpui()
                                };
                                row.child(
                                    KitButton::new("session-ctx-pct")
                                        .ghost()
                                        .compact()
                                        .with_size(Size::XSmall)
                                        .h(px(24.))
                                        .px(px(6.))
                                        .rounded(a.radius())
                                        .text_color(pct_color)
                                        .tooltip("Inspect context window usage")
                                        .on_click(cx.listener(|app, _, window, cx| {
                                            app.open_inspector_ext(
                                                InspectorTab::Context,
                                                window,
                                                cx,
                                            );
                                        }))
                                        .child(
                                            div()
                                                .text_size(px(11.))
                                                .text_color(pct_color)
                                                .child(format!("{pct}%")),
                                        ),
                                )
                            })
                            .when_some(cost_label, |row, cost| {
                                row.child(Text::new(a, format!("· {cost}")).role(TextRole::Caption).muted(true))
                            })
                            .when(is_running, |row| {
                                let label = match &running_elapsed {
                                    Some(dur) => format!("Running · {dur}"),
                                    None => "Running".to_owned(),
                                };
                                row.child(StatusIndicator::new(a, label).tone(Tone::Success))
                            })
                            .when(!is_running && has_pending_requests, |row| {
                                row.child(
                                    StatusIndicator::new(a, "Waiting approval").tone(Tone::Warning),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(2.))
                            .child(icon_button(
                                a,
                                "tb-fork",
                                RcIcon::BranchOut,
                                "Fork session (choose turn)",
                                false,
                                false,
                                cx.listener(|app, _, window, cx| {
                                    let has_turns = app
                                        .active_session
                                        .messages
                                        .iter()
                                        .any(|m| matches!(m, SessionMessage::User { .. }));
                                    if has_turns {
                                        app.fork_dialog_open = true;
                                        cx.notify();
                                    } else {
                                        app.fork_active_session(window, cx);
                                    }
                                }),
                            ))
                            .child(icon_button(
                                a,
                                "tb-copy-id",
                                RcIcon::Copy,
                                "Copy session ID",
                                false,
                                false,
                                cx.listener(|app, _, _, cx| {
                                    app.copy_active_session_id(cx);
                                }),
                            ))
                            .child(icon_button(
                                a,
                                "tb-search",
                                RcIcon::Search,
                                "Search in conversation (Ctrl+F)",
                                self.thread_search_open,
                                false,
                                cx.listener(|app, _, window, cx| {
                                    app.thread_search_open = !app.thread_search_open;
                                    if app.thread_search_open {
                                        app.thread_search_input
                                            .update(cx, |st, cx| st.focus(window, cx));
                                    } else {
                                        app.thread_search_match_index = 0;
                                    }
                                    cx.notify();
                                }),
                            ))
                            .child(div().mx(px(3.)).w(px(1.)).h(px(16.)).bg(p.border.gpui()))
                            .child(icon_button_with_count(
                                a,
                                "tb-review",
                                if review_active {
                                    RcIcon::ReviewActive
                                } else {
                                    RcIcon::Review
                                },
                                "Toggle review & changes",
                                diff_count,
                                review_active,
                                cx.listener(|app, _, window, cx| {
                                    app.toggle_inspector_ext(InspectorTab::Review, window, cx);
                                }),
                            ))
                            .child(icon_button(
                                a,
                                "tb-term",
                                if term_active {
                                    RcIcon::TerminalActive
                                } else {
                                    RcIcon::Terminal
                                },
                                "Toggle terminal",
                                term_active,
                                false,
                                cx.listener(|app, _, window, cx| {
                                    app.toggle_inspector_ext(InspectorTab::Terminal, window, cx);
                                }),
                            ))
                            .child(icon_button(
                                a,
                                "tb-files",
                                if file_active {
                                    RcIcon::FileTreeActive
                                } else {
                                    RcIcon::FileTree
                                },
                                "Toggle file tree",
                                file_active,
                                false,
                                cx.listener(|app, _, window, cx| {
                                    app.toggle_inspector_ext(InspectorTab::File, window, cx);
                                }),
                            ))
                            .child(icon_button(
                                a,
                                "tb-context",
                                RcIcon::Layers,
                                "Toggle context window",
                                context_active,
                                false,
                                cx.listener(|app, _, window, cx| {
                                    app.toggle_inspector_ext(InspectorTab::Context, window, cx);
                                }),
                            ))
                            .child(icon_button(
                                a,
                                "tb-browser",
                                RcIcon::Globe,
                                "Toggle browser panel",
                                browser_active,
                                false,
                                cx.listener(|app, _, window, cx| {
                                    app.toggle_inspector_ext(InspectorTab::Browser, window, cx);
                                }),
                            ))
                            .child(icon_button(
                                a,
                                "tb-delivery",
                                RcIcon::Activity,
                                "Toggle delivery & mission control",
                                delivery_active,
                                false,
                                cx.listener(|app, _, window, cx| {
                                    app.toggle_inspector_ext(InspectorTab::Delivery, window, cx);
                                }),
                            ))
                            .child(icon_button(
                                a,
                                "tb-creator",
                                RcIcon::GridPlus,
                                "Toggle Creator components & plugins",
                                creator_active,
                                false,
                                cx.listener(|app, _, window, cx| {
                                    app.toggle_inspector_ext(InspectorTab::Creator, window, cx);
                                }),
                            ))
                            .child(div().mx(px(3.)).w(px(1.)).h(px(16.)).bg(p.border.gpui()))
                            .child(icon_button(
                                a,
                                "tb-sidebar-right",
                                RcIcon::SidebarRight,
                                "Toggle workbench panel",
                                self.inspector_open,
                                false,
                                cx.listener(|app, _, _, cx| {
                                    app.toggle_inspector(cx);
                                }),
                            ))
                            .when(is_running, |row| {
                                row.child(
                                    KitButton::new("tb-stop")
                                        .ghost()
                                        .compact()
                                        .with_size(Size::Small)
                                        .size(px(28.))
                                        .p_0()
                                        .rounded(a.radius())
                                        .text_color(p.danger.gpui())
                                        .accessibility_label("Stop generation")
                                        .tooltip("Stop generation (Esc)")
                                        .on_click(cx.listener(|app, _, window, cx| {
                                            app.interrupt_active_session(window, cx);
                                        }))
                                        .child(RcIcon::Stop.render(px(14.))),
                                )
                            })
                            .child(ghost_icon_dropdown_lazy(
                                a,
                                "session-actions-menu",
                                RcIcon::MoreHorizontal,
                                "Session actions",
                                Anchor::TopRight,
                                move |_, cx| {
                                    let Some(entity) = menu_weak.upgrade() else {
                                        return Vec::new();
                                    };
                                    let (notices_label, visible_tab_pos) = {
                                        let app = entity.read(cx);
                                        let notices = if app.show_system_notices {
                                            "Hide Internal Notices"
                                        } else {
                                            "Show Internal Notices"
                                        };
                                        let visible = visible_session_tabs(&app.open_tabs, &app.sessions);
                                        let pos = if visible.len() > 1 {
                                            visible
                                                .iter()
                                                .position(|session| session.id == sid_for_menu)
                                                .map(|p| (p, visible.len()))
                                        } else {
                                            None
                                        };
                                        (notices, pos)
                                    };
                                    let weak = entity.downgrade();
                                    let sid_rename = sid_for_menu.clone();
                                    let sid_archive = sid_for_menu.clone();
                                    let sid_delete = sid_for_menu.clone();
                                    let mut items = vec![
                                        GhostMenuItem::new("Rename Session…", {
                                            let w_ref = weak.clone();
                                            move |w, cx| {
                                                let _ = w_ref.update(cx, |app, cx| {
                                                    app.begin_rename_session(sid_rename.clone(), w, cx);
                                                });
                                            }
                                        }),
                                        GhostMenuItem::new("Fork Session…", {
                                            let w_ref = weak.clone();
                                            move |w, cx| {
                                                let _ = w_ref.update(cx, |app, cx| {
                                                    let has_turns = app
                                                        .active_session
                                                        .messages
                                                        .iter()
                                                        .any(|m| matches!(m, SessionMessage::User { .. }));
                                                    if has_turns {
                                                        app.fork_dialog_open = true;
                                                        cx.notify();
                                                    } else {
                                                        app.fork_active_session(w, cx);
                                                    }
                                                });
                                            }
                                        }),
                                        GhostMenuItem::new("Copy Session ID", {
                                            let w_ref = weak.clone();
                                            move |_, cx| {
                                                let _ = w_ref.update(cx, |app, cx| {
                                                    app.copy_active_session_id(cx);
                                                });
                                            }
                                        }),
                                        GhostMenuItem::new(notices_label, {
                                            let w_ref = weak.clone();
                                            move |_, cx| {
                                                let _ = w_ref.update(cx, |app, cx| {
                                                    app.toggle_system_notices(cx);
                                                });
                                            }
                                        }),
                                        GhostMenuItem::new(
                                            "Pin / Unpin Session",
                                            {
                                                let w_ref = weak.clone();
                                                let sid_pin = sid_for_menu.clone();
                                                move |_, cx| {
                                                    let _ = w_ref.update(cx, |app, cx| {
                                                        app.toggle_pin_session(
                                                            sid_pin.clone(),
                                                            cx,
                                                        );
                                                    });
                                                }
                                            },
                                        ),
                                        GhostMenuItem::new("Archive Session", {
                                            let w_ref = weak.clone();
                                            move |w, cx| {
                                                let _ = w_ref.update(cx, |app, cx| {
                                                    app.archive_session(sid_archive.clone(), w, cx);
                                                });
                                            }
                                        }),
                                        GhostMenuItem::new("Delete Session…", {
                                            let w_ref = weak.clone();
                                            move |_, cx| {
                                                let _ = w_ref.update(cx, |app, cx| {
                                                    app.request_delete_session(
                                                        sid_delete.clone(),
                                                        cx,
                                                    );
                                                });
                                            }
                                        }),
                                    ];
                                    if let Some((pos, len)) = visible_tab_pos {
                                        let sid_left = sid_for_menu.clone();
                                        let sid_right = sid_for_menu.clone();
                                        let mut move_left = GhostMenuItem::new("Move Tab Left", {
                                            let w_ref = weak.clone();
                                            move |_, cx| {
                                                let _ = w_ref.update(cx, |app, cx| {
                                                    app.move_open_tab(sid_left.clone(), -1, cx);
                                                });
                                            }
                                        });
                                        move_left.disabled = pos == 0;
                                        let mut move_right = GhostMenuItem::new("Move Tab Right", {
                                            let w_ref = weak.clone();
                                            move |_, cx| {
                                                let _ = w_ref.update(cx, |app, cx| {
                                                    app.move_open_tab(sid_right.clone(), 1, cx);
                                                });
                                            }
                                        });
                                        move_right.disabled = pos + 1 >= len;
                                        items.push(move_left);
                                        items.push(move_right);
                                    }
                                    items
                                },
                            )),
                    ),
            )
            .when(is_renaming, |hdr| {
                hdr.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(s.gap_sm())
                        .child(div().flex_1().min_w_0().child(a.field(
                            "rename-session-input",
                            &self.rename_input,
                            if self.editing_group { "Thread group · clear to ungroup" } else { "Session title" },
                        )))
                        .child(
                            Button::new(a, "btn-rename-save", "Save")
                                .variant(ButtonVariant::Primary)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(|app, _, window, cx| {
                                    app.commit_rename_session(window, cx);
                                })),
                        )
                        .child(
                            Button::new(a, "btn-rename-cancel", "Cancel")
                                .variant(ButtonVariant::Ghost)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(|app, _, _, cx| {
                                    app.cancel_rename_session(cx);
                                })),
                        ),
                )
            })
            .when(self.thread_search_open, |hdr| {
                let has_needle = !search_needle.is_empty();
                hdr.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(s.gap_sm())
                        .child(div().flex_1().min_w_0().child(a.field(
                            "thread-search-input",
                            &self.thread_search_input,
                            "Search in conversation",
                        )))
                        .when(has_needle, |bar| {
                            let badge = if total_matches > 0 {
                                Badge::new(
                                    a,
                                    "thread-search-count",
                                    format!("{} / {}", current_match_idx + 1, total_matches),
                                )
                                .tone(Tone::Info)
                            } else {
                                Badge::new(a, "thread-search-count", "0 matches")
                                    .tone(Tone::Warning)
                            };
                            bar.child(badge)
                                .child(icon_button(
                                    a,
                                    "btn-thread-search-prev",
                                    RcIcon::ArrowLeft,
                                    "Previous match",
                                    false,
                                    total_matches == 0,
                                    cx.listener(move |app, _, _, cx| {
                                        app.step_thread_search(-1, total_matches, cx);
                                    }),
                                ))
                                .child(icon_button(
                                    a,
                                    "btn-thread-search-next",
                                    RcIcon::ArrowRight,
                                    "Next match",
                                    false,
                                    total_matches == 0,
                                    cx.listener(move |app, _, _, cx| {
                                        app.step_thread_search(1, total_matches, cx);
                                    }),
                                ))
                        })
                        .child(
                            Button::new(a, "btn-close-thread-search", "Close")
                                .variant(ButtonVariant::Ghost)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(|app, _, _, cx| {
                                    app.thread_search_open = false;
                                    app.thread_search_match_index = 0;
                                    cx.notify();
                                })),
                        ),
                )
            });

        div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .bg(p.canvas.gpui())
            .flex()
            .flex_col()
            .child(header)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(
                        self.thread_list_view
                            .clone()
                            .cached(StyleRefinement::default().size_full()),
                    )
                    .child(self.jump_to_latest_view.clone()),
            )
            .into_any_element()
    }

    pub(crate) fn render_thread_list_only(
        &self,
        a: &Appearance,
        desktop: &Entity<Self>,
        cx: &App,
    ) -> AnyElement {
        let s = a.spatial();
        let current = self
            .selected_session_id
            .as_deref()
            .and_then(|id| self.sessions.iter().find(|s| s.id == id));

        let Some(session) = current else {
            return div().size_full().into_any_element();
        };

        let is_running =
            self.active_sessions.contains(&session.id) || self.active_session.sending;
        let search_needle = if self.thread_search_open {
            self.thread_search_input
                .read(cx)
                .value()
                .trim()
                .to_lowercase()
        } else {
            String::new()
        };
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let queued_compaction_ids: Vec<String> = self
            .active_session
            .inbox
            .iter()
            .filter(|item| {
                item.kind
                    .as_deref()
                    .is_some_and(|k| k.eq_ignore_ascii_case("compaction"))
            })
            .map(|item| item.id.clone())
            .collect();
        let projected = self.cached_canonical_timeline(
            &session.id,
            is_running,
            &queued_compaction_ids,
            now_ms,
        );
        let filtered_indices: Option<Arc<Vec<usize>>> = if search_needle.is_empty() {
            None
        } else {
            Some(Arc::new(
                projected
                    .entries
                    .iter()
                    .enumerate()
                    .filter_map(|(i, entry)| {
                        canonical_entry_matches(entry, &search_needle).then_some(i)
                    })
                    .collect(),
            ))
        };
        let entry_count = filtered_indices
            .as_ref()
            .map_or(projected.entries.len(), |v| v.len());
        let total_matches = if search_needle.is_empty() {
            0
        } else {
            entry_count
        };
        let current_match_idx = if total_matches == 0 {
            0
        } else {
            self.thread_search_match_index % total_matches
        };

        let has_turn_changes = !self.active_session.diffs.is_empty() && !is_running;
        let total_slots = 1 + entry_count + usize::from(has_turn_changes);
        let prepended = self.take_history_prepend();
        {
            let mut prev_key = self.timeline_list_key.borrow_mut();
            let next_key = (session.id.clone(), total_slots, search_needle.clone());
            match prev_key.as_ref() {
                Some((prev_sid, prev_slots, prev_needle))
                    if prev_sid == &session.id
                        && prev_needle == &search_needle
                        && total_slots == *prev_slots =>
                {
                    // Same session & slot count (scroll or resize): keep existing ListState
                    // item heights and scroll layer tiles intact.
                }
                Some((prev_sid, prev_slots, prev_needle))
                    if prev_sid == &session.id
                        && prev_needle == &search_needle
                        && total_slots > *prev_slots =>
                {
                    let prev_count = *prev_slots;
                    // Slot zero is the header. Insert history above the reader's anchor.
                    let insertion = if prepended { 1 } else { prev_count };
                    self.timeline_list_state
                        .splice(insertion..insertion, total_slots - prev_count);
                    *prev_key = Some(next_key);
                }
                _ => {
                    let pin_bottom = search_needle.is_empty() && self.timeline_pinned_bottom;
                    self.timeline_list_state.reset(total_slots);
                    self.timeline_list_state.set_follow_mode(FollowMode::Tail);
                    if pin_bottom {
                        self.timeline_list_state.scroll_to_end();
                    }
                    *prev_key = Some(next_key);
                }
            }
        }

        if search_needle.is_empty() && entry_count > 0 {
            self.restore_thread_position(&session.id, &projected);
        }
        let list_entity = desktop.clone();
        let list_weak = desktop.downgrade();
        let list_appearance = a.clone();
        let list_session = session.clone();
        let list_projected = Arc::clone(&projected);
        let list_filtered_indices = filtered_indices.clone();
        let list_entry_count = entry_count;
        let list_search_needle = search_needle.clone();
        let list_hidden_notices = projected.hidden_system_count;
        let list_inset_x = s.inset_lg();
        let list_inset_y = s.inset_md();
        let conv_max_w = match self.conversation_width.as_str() {
            "wide" => px(1020.),
            "full" => px(4096.),
            _ => px(740.),
        };

        let msg_list = list(self.timeline_list_state.clone(), move |slot_idx, _window, cx| {
            let slot_t0 = live_perf::is_enabled().then(std::time::Instant::now);
            let app = list_entity.read(cx);
            let a = &list_appearance;
            let inner = if slot_idx == 0 {
                let mut top_col = div()
                    .w_full()
                    .max_w(conv_max_w)
                    .mx_auto()
                    .pt(list_inset_y)
                    .pb(px(8.))
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .child(app.render_outputs_summary_card(a, &list_weak))
                    .child(app.render_subagent_timeline_strip(a, &list_weak));

                if let Some(label) = app.older_messages_label() {
                    let desktop = list_weak.clone();
                    top_col = top_col.child(
                        Button::new(a, "thread-load-earlier", label)
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(move |_, window, cx| {
                                let _ = desktop.update(cx, |app, cx| app.load_older_messages(window, cx));
                            }),
                    );
                }
                if list_hidden_notices > 0 {
                    let w = list_weak.clone();
                    top_col = top_col.child(
                        div().flex().items_center().justify_end().child(
                            Button::new(
                                a,
                                "btn-show-hidden-notices",
                                format!(
                                    "{} internal notice{} hidden · Show",
                                    list_hidden_notices,
                                    if list_hidden_notices == 1 { "" } else { "s" }
                                ),
                            )
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(move |_, _, cx| {
                                let _ = w.update(cx, |app, cx| {
                                    app.toggle_system_notices(cx);
                                });
                            }),
                        ),
                    );
                }

                if list_entry_count == 0 {
                    if app.active_session.loading {
                        top_col = top_col.child(
                            Text::new(a, "Loading conversation…")
                                .role(TextRole::Body)
                                .muted(true),
                        );
                    } else if list_search_needle.is_empty() {
                        top_col = top_col.child(
                            EmptyState::new(
                                a,
                                "empty-thread",
                                session_display_title(&list_session),
                            )
                            .description(
                                "Ask anything below with Ctrl+Enter (Shift+Enter for new line).",
                            ),
                        );
                    } else {
                        top_col = top_col.child(
                            EmptyState::new(
                                a,
                                "empty-thread-search",
                                "No matching messages",
                            )
                            .description(
                                "Try a different search query or close search to view the full thread.",
                            ),
                        );
                    }
                }
                top_col.into_any_element()
            } else if slot_idx <= list_entry_count {
                let entry_idx = slot_idx - 1;
                let raw_idx = list_filtered_indices
                    .as_ref()
                    .map_or(entry_idx, |indices| indices[entry_idx]);
                let entry = list_projected.entries[raw_idx].clone();
                let is_active_match =
                    !list_search_needle.is_empty() && entry_idx == current_match_idx;
                let is_streaming_tail = is_running && entry_idx + 1 == list_entry_count;
                let slot_pb = match &entry {
                    CanonicalTimelineEntry::Thinking { .. }
                    | CanonicalTimelineEntry::WorkSummary { .. }
                    | CanonicalTimelineEntry::Notice { .. }
                    | CanonicalTimelineEntry::TurnChanges { .. } => px(2.),
                    CanonicalTimelineEntry::TurnDivider { .. } => px(6.),
                    CanonicalTimelineEntry::User { .. } => px(8.),
                    CanonicalTimelineEntry::AssistantReply { .. }
                    | CanonicalTimelineEntry::Shell { .. }
                    | CanonicalTimelineEntry::Error { .. }
                    | CanonicalTimelineEntry::Retry { .. }
                    | CanonicalTimelineEntry::Compaction { .. } => px(10.),
                };
                div()
                    .w_full()
                    .max_w(conv_max_w)
                    .mx_auto()
                    .pb(slot_pb)
                    .child(render_canonical_timeline_entry(
                        app,
                        &list_session,
                        a,
                        entry,
                        &list_search_needle,
                        is_active_match,
                        is_streaming_tail,
                        now_ms,
                        &list_weak,
                    ))
                    .into_any_element()
            } else {
                div()
                    .w_full()
                    .max_w(conv_max_w)
                    .mx_auto()
                    .pb(list_inset_y)
                    .child(app.render_turn_changes_card(a, &list_weak))
                    .into_any_element()
            };

            let el = div().w_full().px(list_inset_x).child(inner).into_any_element();
            if let Some(t0) = slot_t0 {
                let us = t0.elapsed().as_micros();
                if us >= 100 {
                    live_perf::emit(format!("APP_TIMELINE_SLOT slot={slot_idx} us={us}"));
                }
            }
            el
        })
        .size_full()
        .min_h_0();

        div()
            .id("thread-message-list")
            .role(Role::Log)
            .size_full()
            .min_h_0()
            .min_w_0()
            .child(msg_list)
            .vertical_scrollbar(&self.timeline_list_state)
            .into_any_element()
    }

    pub(crate) fn render_composer_region(
        &self,
        a: &Appearance,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = a.palette();
        let s = a.spatial();

        let current = self
            .selected_session_id
            .as_deref()
            .and_then(|id| self.sessions.iter().find(|s| s.id == id));

        let Some(session) = current else {
            return div().into_any_element();
        };

        let agent = session.agent.clone().unwrap_or_else(|| "build".into());
        let model_label = session
            .model
            .as_ref()
            .and_then(|m| m.model_id.clone())
            .unwrap_or_else(|| "Default model".into());
        let active_variant = session.model.as_ref().and_then(|m| m.variant.clone());
        let is_running =
            self.active_sessions.contains(&session.id) || self.active_session.sending;
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);

        let draft_now = self.composer_input.read(cx).value().to_string();
        let active_popup = self.active_composer_popup(cx);
        let is_shell_mode = self.composer_mode == ComposerMode::Shell;
        let draft_mentions = if is_shell_mode {
            Vec::new()
        } else {
            extract_draft_mentions(&draft_now)
        };
        let is_stopping = is_running
            && draft_now.trim().is_empty()
            && self.composer_comments.is_empty()
            && !is_shell_mode;
        let composer_focused = self.composer_input.focus_handle(cx).is_focused(window);
        let mode_color = a.series_color(agent_series_role(&agent)).gpui();
        let has_models = !self.models.is_empty();

        let composer_border = if is_shell_mode {
            p.primary.gpui()
        } else if composer_focused {
            a.workspace_colors().focus.gpui()
        } else {
            a.workspace_colors().edge.gpui().blend(mode_color.opacity(0.35))
        };
        let parent_sid = session.parent_id.clone();

        let add_weak = cx.entity().downgrade();
        let agent_weak = cx.entity().downgrade();
        let model_weak = cx.entity().downgrade();

        let composer_max_w = match self.conversation_width.as_str() {
            "wide" => px(1020.),
            "full" => px(4096.),
            _ => px(740.),
        };
        div()
            .flex_none()
            .w_full()
            .bg(p.canvas.gpui())
            .px(s.inset_lg())
            .pb(s.inset_md())
            .pt(px(6.))
            .child(
                div()
                    .w_full()
                    .max_w(composer_max_w)
                    .mx_auto()
                    .flex()
                    .flex_col()
                    .gap(s.gap_sm())
                    .child(self.render_live_turn_status(a, cx))
                    .child(self.render_task_activity_strip(a, cx))
                    .child(self.render_inbox_queue_strip(a, cx))
                    .when(self.intelligence_dialog_open, |col| {
                        col.child(self.render_intelligence_dialog(a, cx))
                    })
                    .when(self.goal_dialog_open, |col| {
                        col.child(self.render_goal_dialog(a, cx))
                    })
                    .child(self.render_full_interaction_dock(a, cx))
                    .when_some(active_popup, |col, popup| {
                        col.child(self.render_composer_popup(a, popup, cx))
                    })
                    .when_some(parent_sid, |col, pid| {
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
                                            "Viewing child subagent session. Prompts are owned by the parent session.",
                                        )
                                        .role(TextRole::Caption)
                                        .muted(true),
                                    )
                                    .child(
                                        Button::new(a, "btn-back-to-parent", "Back to parent")
                                            .variant(ButtonVariant::Secondary)
                                            .size(ControlSize::Sm)
                                            .on_click(cx.listener(move |app, _, window, cx| {
                                                app.select_session(pid.clone(), window, cx);
                                            })),
                                    ),
                            ),
                        )
                    })
                    .child({
                        let drop_border = p.primary.gpui();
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
                            .id("composer-drop-zone")
                            .w_full()
                            .rounded(px(16.))
                            .bg(p.raised.gpui())
                            .border_1()
                            .border_color(composer_border)
                            .drag_over::<ExternalPaths>(move |style, _, _, _| {
                                style.border_color(drop_border).border_2()
                            })
                            .on_drop(cx.listener(|app, paths: &ExternalPaths, window, cx| {
                                app.handle_dropped_paths(paths.paths().to_vec(), window, cx);
                            }))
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
                            // Attachments (with image thumbnails & upload progress), Inline @Mentions & Comment Chips
                            .when_some(
                                if is_shell_mode {
                                    None
                                } else {
                                    render_composer_attachment_chips(self, a, &draft_mentions, cx)
                                },
                                |box_div, chips| box_div.child(chips),
                            )
                            .when(self.editing_queue_item_id.is_some(), |box_div| {
                                box_div.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            Badge::new(
                                                a,
                                                "editing-queued-badge",
                                                "Editing queued prompt · Enter saves · Alt+Enter steers · Esc cancels",
                                            )
                                            .tone(Tone::Info),
                                        ),
                                )
                            })
                            .child(
                                div()
                                    .id("composer-editor-hitbox")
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
                                                    "Prompt composer"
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
                                                Badge::new(a, "shell-mode-badge", "Shell (!)")
                                                    .tone(Tone::Warning),
                                            )
                                            .child(
                                                Text::new(a, "Enter runs · Esc exits")
                                                    .role(TextRole::Caption)
                                                    .muted(true),
                                            )
                                    } else {
                                        let effort_suffix = active_variant
                                            .as_deref()
                                            .map(capitalize_first)
                                            .map(SharedString::from);
                                        div()
                                            .min_w_0()
                                            .flex()
                                            .items_center()
                                            .gap(px(2.))
                                            .overflow_hidden()
                                            .child(ghost_icon_dropdown_lazy(
                                                a,
                                                "composer-add-menu",
                                                RcIcon::Plus,
                                                "Add files, commands (/), context (@), or shell (!)",
                                                Anchor::BottomLeft,
                                                move |_, _| {
                                                    vec![
                                                        GhostMenuItem::new(
                                                            "Images & files… (Ctrl+U)",
                                                            {
                                                                let w = add_weak.clone();
                                                                move |window, cx| {
                                                                    let _ = w.update(
                                                                        cx,
                                                                        |app, cx| {
                                                                            app.pick_composer_attachments(
                                                                                window, cx,
                                                                            );
                                                                        },
                                                                    );
                                                                }
                                                            },
                                                        ),
                                                        GhostMenuItem::new("Commands (/)", {
                                                            let w = add_weak.clone();
                                                            move |window, cx| {
                                                                let _ = w.update(cx, |app, cx| {
                                                                    app.composer_mode =
                                                                        ComposerMode::Normal;
                                                                    app.set_composer_text_and_focus(
                                                                        "/".to_owned(),
                                                                        window,
                                                                        cx,
                                                                    );
                                                                });
                                                            }
                                                        }),
                                                        GhostMenuItem::new("Context (@)", {
                                                            let w = add_weak.clone();
                                                            move |window, cx| {
                                                                let _ = w.update(cx, |app, cx| {
                                                                    app.composer_mode =
                                                                        ComposerMode::Normal;
                                                                    let cur = app
                                                                        .composer_input
                                                                        .read(cx)
                                                                        .value()
                                                                        .to_string();
                                                                    let next = if cur.is_empty()
                                                                        || cur.ends_with(
                                                                            char::is_whitespace,
                                                                        )
                                                                    {
                                                                        format!("{cur}@")
                                                                    } else {
                                                                        format!("{cur} @")
                                                                    };
                                                                    app.set_composer_text_and_focus(
                                                                        next, window, cx,
                                                                    );
                                                                });
                                                            }
                                                        }),
                                                        GhostMenuItem::new(
                                                            "Shell command (!) (Ctrl+Shift+X)",
                                                            {
                                                                let w = add_weak.clone();
                                                                move |window, cx| {
                                                                    let _ =
                                                                        w.update(cx, |app, cx| {
                                                                            app.enter_shell_mode(
                                                                                window, cx,
                                                                            );
                                                                        });
                                                                }
                                                            },
                                                        ),
                                                        GhostMenuItem::new(
                                                            "Autonomous /goal runner",
                                                            {
                                                                let w = add_weak.clone();
                                                                move |window, cx| {
                                                                    let _ =
                                                                        w.update(cx, |app, cx| {
                                                                            app.goal_dialog_open =
                                                                                !app.goal_dialog_open;
                                                                            if app.goal_dialog_open
                                                                                && let Some(sid) = app
                                                                                    .selected_session_id
                                                                                    .clone()
                                                                            {
                                                                                app.reload_session_goal(
                                                                                    sid, window, cx,
                                                                                );
                                                                            }
                                                                            cx.notify();
                                                                        });
                                                                }
                                                            },
                                                        ),
                                                    ]
                                                },
                                            ))
                                            .child(ghost_chip_dropdown_lazy(
                                                a,
                                                "composer-agent-select",
                                                Some(mode_color),
                                                None,
                                                capitalize_first(&agent),
                                                true,
                                                true,
                                                "Writing mode (Ctrl+.)",
                                                Anchor::BottomLeft,
                                                move |_, cx| {
                                                    let Some(entity) = agent_weak.upgrade() else {
                                                        return Vec::new();
                                                    };
                                                    let (choices, cur_agent) = {
                                                        let app = entity.read(cx);
                                                        let cur = app
                                                            .selected_session_id
                                                            .as_deref()
                                                            .and_then(|id| {
                                                                app.sessions
                                                                    .iter()
                                                                    .find(|s| s.id == id)
                                                            })
                                                            .and_then(|s| s.agent.clone())
                                                            .unwrap_or_else(|| "build".into());
                                                        (primary_writing_modes(&app.agents), cur)
                                                    };
                                                    let weak = entity.downgrade();
                                                    choices
                                                        .into_iter()
                                                        .map(|(id, name)| {
                                                            let w_ref = weak.clone();
                                                            let desc = agent_mode_description(&id);
                                                            let label = if id == cur_agent {
                                                                format!("✓ {name} — {desc}")
                                                            } else {
                                                                format!("{name} — {desc}")
                                                            };
                                                            GhostMenuItem::new(label, move |w, cx| {
                                                                let _ = w_ref.update(cx, |app, cx| {
                                                                    app.switch_agent(
                                                                        id.clone(),
                                                                        w,
                                                                        cx,
                                                                    );
                                                                });
                                                            })
                                                        })
                                                        .collect()
                                                },
                                            ))
                                            .when(has_models, |row| {
                                                let m_weak = model_weak.clone();
                                                row.child(ghost_chip_dropdown_with_suffix_lazy(
                                                    a,
                                                    "composer-model-select",
                                                    None,
                                                    Some((RcIcon::Sparkles, Some(mode_color))),
                                                    truncate_chars(&model_label, 22),
                                                    effort_suffix.clone(),
                                                    true,
                                                    true,
                                                    "Model & reasoning effort",
                                                    Anchor::BottomLeft,
                                                    move |_, cx| {
                                                        let Some(entity) = m_weak.upgrade() else {
                                                            return Vec::new();
                                                        };
                                                        let weak = entity.downgrade();
                                                        let app = entity.read(cx);
                                                        let cur_model = app
                                                            .selected_session_id
                                                            .as_deref()
                                                            .and_then(|id| {
                                                                app.sessions
                                                                    .iter()
                                                                    .find(|s| s.id == id)
                                                            })
                                                            .and_then(|s| s.model.clone());
                                                        let cur_variant = cur_model
                                                            .as_ref()
                                                            .and_then(|m| m.variant.clone());
                                                        let mut items: Vec<GhostMenuItem> =
                                                            Vec::new();

                                                        // Effort variants at top of menu
                                                        let variants: Vec<String> = cur_model
                                                            .as_ref()
                                                            .and_then(|mref| {
                                                                let mid = mref.model_id.as_deref()?;
                                                                app.models
                                                                    .iter()
                                                                    .find(|m| {
                                                                        m.id == mid
                                                                            || m.model_id.as_deref()
                                                                                == Some(mid)
                                                                    })
                                                                    .map(|m| m.variant_ids())
                                                            })
                                                            .unwrap_or_default();
                                                        if !variants.is_empty() {
                                                            items.push(GhostMenuItem::new(
                                                                if cur_variant.is_none() {
                                                                    "Effort · ✓ Default effort"
                                                                } else {
                                                                    "Effort · Default effort"
                                                                },
                                                                {
                                                                    let w_ref = weak.clone();
                                                                    move |w, cx| {
                                                                        let _ = w_ref.update(
                                                                            cx,
                                                                            |app, cx| {
                                                                                app.switch_reasoning_variant(
                                                                                    None, w, cx,
                                                                                );
                                                                            },
                                                                        );
                                                                    }
                                                                },
                                                            ));
                                                            for v in variants {
                                                                let w_ref = weak.clone();
                                                                let is_cur = cur_variant.as_deref()
                                                                    == Some(v.as_str());
                                                                let label = if is_cur {
                                                                    format!("Effort · ✓ {v}")
                                                                } else {
                                                                    format!("Effort · {v}")
                                                                };
                                                                items.push(GhostMenuItem::new(
                                                                    label,
                                                                    move |w, cx| {
                                                                        let _ = w_ref.update(
                                                                            cx,
                                                                            |app, cx| {
                                                                                app.switch_reasoning_variant(
                                                                                    Some(v.clone()),
                                                                                    w,
                                                                                    cx,
                                                                                );
                                                                            },
                                                                        );
                                                                    },
                                                                ));
                                                            }
                                                        }

                                                        // Enabled models sorted Favorites -> Recents -> Catalog
                                                        let mut enabled: Vec<
                                                            &redcode_client::ModelInfo,
                                                        > = app
                                                            .models
                                                            .iter()
                                                            .filter(|m| m.enabled)
                                                            .collect();
                                                        let total_enabled = enabled.len();
                                                        items.push(GhostMenuItem::new(
                                                            format!("🔍 Search all models ({total_enabled})…"),
                                                            {
                                                                let w_search = weak.clone();
                                                                move |w, cx| {
                                                                    let _ = w_search.update(cx, |app, cx| {
                                                                        app.model_picker_open = true;
                                                                        app.model_picker_input.update(
                                                                            cx,
                                                                            |st, cx| {
                                                                                st.set_value("", w, cx);
                                                                                st.focus(w, cx);
                                                                            },
                                                                        );
                                                                        cx.notify();
                                                                    });
                                                                }
                                                            },
                                                        ));
                                                        enabled.sort_by_key(|m| {
                                                            if app.favorite_models.contains(&m.id) {
                                                                0usize
                                                            } else if let Some(pos) = app
                                                                .recent_models
                                                                .iter()
                                                                .position(|r| r == &m.id)
                                                            {
                                                                1 + pos
                                                            } else {
                                                                100
                                                            }
                                                        });
                                                        enabled.truncate(64);
                                                        for m in enabled {
                                                            let w_ref = weak.clone();
                                                            let pid = m.provider_id.clone();
                                                            let mid = m.id.clone();
                                                            let is_cur = cur_model
                                                                .as_ref()
                                                                .is_some_and(|cur| {
                                                                    cur.model_id.as_deref()
                                                                        == Some(m.id.as_str())
                                                                        && (cur
                                                                            .provider_id
                                                                            .is_none()
                                                                            || cur
                                                                                .provider_id
                                                                                .as_deref()
                                                                                == Some(
                                                                                    m.provider_id
                                                                                        .as_str(),
                                                                                ))
                                                                });
                                                            let star = if app
                                                                .favorite_models
                                                                .contains(&m.id)
                                                            {
                                                                "★ "
                                                            } else {
                                                                ""
                                                            };
                                                            let check =
                                                                if is_cur { "✓ " } else { "" };
                                                            let display = format!(
                                                                "{check}{star}{} · {}",
                                                                m.name, m.provider_id
                                                            );
                                                            items.push(GhostMenuItem::new(
                                                                display,
                                                                move |w, cx| {
                                                                    let _ = w_ref.update(
                                                                        cx,
                                                                        |app, cx| {
                                                                            app.switch_model(
                                                                                ModelRef::new(
                                                                                    pid.clone(),
                                                                                    mid.clone(),
                                                                                    None,
                                                                                ),
                                                                                w,
                                                                                cx,
                                                                            );
                                                                        },
                                                                    );
                                                                },
                                                            ));
                                                        }
                                                        if let Some(cur_mid) = cur_model
                                                            .as_ref()
                                                            .and_then(|m| m.model_id.clone())
                                                        {
                                                            let is_fav = app
                                                                .favorite_models
                                                                .contains(&cur_mid);
                                                            let w_fav = weak.clone();
                                                            items.push(GhostMenuItem::new(
                                                                if is_fav {
                                                                    "☆ Remove current model from Favorites"
                                                                } else {
                                                                    "★ Pin current model to Favorites"
                                                                },
                                                                move |_, cx| {
                                                                    let _ = w_fav.update(
                                                                        cx,
                                                                        |app, cx| {
                                                                            app.toggle_favorite_model(
                                                                                cur_mid.clone(),
                                                                                cx,
                                                                            );
                                                                        },
                                                                    );
                                                                },
                                                            ));
                                                        }
                                                        items.push(GhostMenuItem::new(
                                                            "Manage models & S1/S2…",
                                                            {
                                                                let w_m = weak.clone();
                                                                move |w, cx| {
                                                                    let _ = w_m.update(
                                                                        cx,
                                                                        |app, cx| {
                                                                            app.page =
                                                                                Page::Connection;
                                                                            app.select_settings_section(
                                                                                SettingsSection::Models,
                                                                                w,
                                                                                cx,
                                                                            );
                                                                            cx.notify();
                                                                        },
                                                                    );
                                                                }
                                                            },
                                                        ));
                                                        items
                                                    },
                                                ))
                                            })
                                            .when(self.models.is_empty(), |row| {
                                                row.child(
                                                    div()
                                                        .px(px(5.))
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(4.))
                                                        .text_color(p.muted.gpui())
                                                        .child(RcIcon::Sparkles.render(px(13.)))
                                                        .child(
                                                            Text::new(
                                                                a,
                                                                truncate_chars(&model_label, 22),
                                                            )
                                                            .role(TextRole::Caption)
                                                            .muted(true),
                                                        ),
                                                )
                                            })
                                            .child(self.render_reasoning_footer_control(a, cx))
                                    })
                                    .child(
                                        div()
                                            .flex_none()
                                            .flex()
                                            .items_center()
                                            .gap(px(3.))
                                            .when(is_shell_mode, |row| {
                                                row.child(
                                                    Button::new(a, "btn-exit-shell", "Esc")
                                                        .variant(ButtonVariant::Ghost)
                                                        .size(ControlSize::Sm)
                                                        .on_click(cx.listener(|app, _, _, cx| {
                                                            app.exit_shell_mode(cx);
                                                        })),
                                                )
                                            })
                                            .when(
                                                !is_shell_mode
                                                    && is_running
                                                    && !draft_now.trim().is_empty(),
                                                |row| {
                                                    let alt_label = match self.delivery_mode {
                                                        PromptDelivery::Steer => "Queue",
                                                        PromptDelivery::Queue => "Steer",
                                                    };
                                                    row.child(
                                                        Button::new(
                                                            a,
                                                            "btn-alt-delivery",
                                                            alt_label,
                                                        )
                                                        .variant(ButtonVariant::Ghost)
                                                        .size(ControlSize::Sm)
                                                        .on_click(cx.listener(
                                                            |app, _, window, cx| {
                                                                app.send_prompt_with_alternate(
                                                                    true, window, cx,
                                                                );
                                                            },
                                                        )),
                                                    )
                                                },
                                            )
                                            .when(!is_shell_mode, |row| {
                                                row.child(self.render_permission_dropdown(
                                                    a,
                                                    "composer-auto-approve",
                                                    cx,
                                                ))
                                                .child(render_voice_capture_control(
                                                    self, a, now_ms, cx,
                                                ))
                                            })
                                            .child({
                                                let has_draft = !draft_now.trim().is_empty()
                                                    || !self.composer_comments.is_empty()
                                                    || !self.composer_attachments.is_empty();
                                                let tip = if is_stopping {
                                                    "Stop generation & take back (Esc)"
                                                } else if is_shell_mode {
                                                    "Run shell command (Enter)"
                                                } else {
                                                    "Send (Enter · Shift+Enter for newline)"
                                                };
                                                let btn = KitButton::new("btn-send-prompt")
                                                    .compact()
                                                    .with_size(Size::Size(px(28.)))
                                                    .size(px(28.))
                                                    .p_0()
                                                    .rounded(px(999.))
                                                    .rounded_full()
                                                    .disabled(self.active_session.sending)
                                                    .accessibility_label(if is_stopping {
                                                        "Stop generation"
                                                    } else if is_shell_mode {
                                                        "Run shell command"
                                                    } else {
                                                        "Send prompt"
                                                    })
                                                    .tooltip(tip)
                                                    .on_click(cx.listener(
                                                        move |app, _, window, cx| {
                                                            if is_stopping {
                                                                app.stop_or_take_back(window, cx);
                                                            } else {
                                                                app.send_prompt(window, cx);
                                                            }
                                                        },
                                                    ))
                                                    .child(if is_stopping {
                                                        RcIcon::Stop.render(px(13.))
                                                    } else if is_shell_mode {
                                                        RcIcon::ArrowUndoDown.render(px(14.))
                                                    } else {
                                                        RcIcon::ArrowUp.render(px(15.))
                                                    });
                                                if is_stopping {
                                                    btn.danger()
                                                        .bg(p.danger.gpui())
                                                        .border_color(p.danger.gpui())
                                                        .text_color(p.on_primary.gpui())
                                                } else if has_draft {
                                                    btn.primary()
                                                        .bg(p.primary.gpui())
                                                        .border_color(p.primary.gpui())
                                                        .text_color(p.on_primary.gpui())
                                                } else {
                                                    btn.primary()
                                                        .bg(p.ink.gpui())
                                                        .border_color(p.ink.gpui())
                                                        .text_color(p.canvas.gpui())
                                                }
                                            }),
                                    ),
                            )
                    }),
            )
            .into_any_element()
    }

    fn render_task_activity_strip(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let fallback_todos: Vec<redcode_client::TodoInfo> = if self.active_session.todos.is_empty() {
            self.task_graph
                .as_ref()
                .and_then(|v| {
                    v.get("tasks")
                        .or_else(|| v.get("nodes"))
                        .or_else(|| v.get("todos"))
                        .and_then(|x| x.as_array())
                })
                .map(|arr| {
                    arr.iter()
                        .filter_map(|item| {
                            let content = item
                                .get("content")
                                .or_else(|| item.get("title"))
                                .or_else(|| item.get("name"))
                                .and_then(|x| x.as_str())?
                                .to_owned();
                            Some(redcode_client::TodoInfo {
                                id: item.get("id").and_then(|x| x.as_str()).map(str::to_owned),
                                title: item.get("title").and_then(|x| x.as_str()).map(str::to_owned),
                                content,
                                status: item
                                    .get("status")
                                    .and_then(|x| x.as_str())
                                    .unwrap_or("pending")
                                    .to_owned(),
                                priority: item
                                    .get("priority")
                                    .and_then(|x| x.as_str())
                                    .unwrap_or("medium")
                                    .to_owned(),
                                phase: item.get("phase").and_then(|x| x.as_str()).map(str::to_owned),
                                dependencies: Vec::new(),
                                parent_id: None,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let active_todos: &[redcode_client::TodoInfo] = if !self.active_session.todos.is_empty() {
            &self.active_session.todos
        } else {
            &fallback_todos
        };
        if active_todos.is_empty() {
            return div().into_any_element();
        }
        let p = a.palette();
        let s = a.spatial();
        let summary = summarize_todos(active_todos);
        let mut counts = Vec::new();
        if summary.in_progress > 0 {
            counts.push(format!("{} active", summary.in_progress));
        }
        if summary.waiting > 0 {
            counts.push(format!("{} waiting", summary.waiting));
        }
        if summary.blocked > 0 {
            counts.push(format!("{} blocked", summary.blocked));
        }
        if summary.completed > 0 {
            counts.push(format!("{} done", summary.completed));
        }

        let mut container = div()
            .w_full()
            .rounded(a.radius())
            .bg(p.raised.gpui())
            .border_1()
            .border_color(p.border.gpui())
            .px(s.inset_sm())
            .py(px(6.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                KitButton::new("task-activity-strip-toggle")
                    .ghost()
                    .compact()
                    .with_size(Size::XSmall)
                    .w_full()
                    .h(px(24.))
                    .px(px(2.))
                    .rounded(a.radius())
                    .aria_expanded(self.todos_expanded)
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.toggle_todos_expanded(cx);
                    }))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(s.gap_sm())
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(s.gap_sm())
                                    .child(
                                        Text::new(a, "Task activity")
                                            .role(TextRole::Caption)
                                            .medium(true),
                                    )
                                    .child(
                                        Text::new(a, counts.join(" · "))
                                            .role(TextRole::Caption)
                                            .muted(true),
                                    ),
                            )
                            .child(
                                Text::new(a, if self.todos_expanded { "⌃" } else { "⌄" })
                                    .role(TextRole::Caption)
                                    .muted(true),
                            ),
                    ),
            );

        if self.todos_expanded {
            let mut list = div()
                .max_h(px(200.))
                .id("task-activity-list-scroll")
                .overflow_y_scroll()
                .pt(px(4.))
                .border_t_1()
                .border_color(p.border.gpui())
                .flex()
                .flex_col()
                .gap(px(4.));
            for (idx, todo) in active_todos.iter().take(40).enumerate() {
                let tone = match todo.status.as_str() {
                    "completed" => Tone::Success,
                    "in_progress" => Tone::Info,
                    "blocked" => Tone::Warning,
                    "cancelled" => Tone::Danger,
                    _ => Tone::Neutral,
                };
                list = list.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(s.gap_sm())
                        .child(
                            div().flex_1().min_w_0().overflow_hidden().child(
                                Text::new(a, truncate_chars(todo.display_label(), 72))
                                    .role(TextRole::Caption)
                                    .muted(todo.status == "completed" || todo.status == "cancelled"),
                            ),
                        )
                        .child(
                            Badge::new(
                                a,
                                SharedString::from(format!("todo-status-{idx}")),
                                todo.status.clone(),
                            )
                            .tone(tone),
                        ),
                );
            }
            container = container.child(list);
        }

        container.into_any_element()
    }

    pub(crate) fn handle_composer_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mods = &event.keystroke.modifiers;
        if mods.control || mods.alt || mods.platform {
            return;
        }
        let key = event.keystroke.key.as_str();
        if self.active_composer_popup(cx).is_some() {
            match key {
                "up" if !mods.shift => {
                    self.move_composer_popup_selection(-1, cx);
                    window.prevent_default();
                    cx.stop_propagation();
                    return;
                }
                "down" if !mods.shift => {
                    self.move_composer_popup_selection(1, cx);
                    window.prevent_default();
                    cx.stop_propagation();
                    return;
                }
                "tab" if !mods.shift => {
                    if self.accept_active_composer_popup(window, cx) {
                        window.prevent_default();
                        cx.stop_propagation();
                        return;
                    }
                }
                "escape" => {
                    self.dismiss_composer_popup(cx);
                    window.prevent_default();
                    cx.stop_propagation();
                    return;
                }
                _ => {}
            }
        }
        if self.composer_mode == ComposerMode::Shell
            && key == "backspace"
            && !mods.shift
            && self.composer_input.read(cx).value().is_empty()
        {
            self.exit_shell_mode(cx);
            window.prevent_default();
            cx.stop_propagation();
        }
    }

    pub(crate) fn render_permission_dropdown(
        &self,
        a: &Appearance,
        id: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let weak = cx.entity().downgrade();
        let auto_now = self.auto_approve;
        ghost_chip_dropdown_lazy(
            a,
            id,
            None,
            Some(RcIcon::Shield),
            if auto_now { "Auto" } else { "Ask" },
            true,
            auto_now,
            "Tool permissions (Ctrl+Shift+A)",
            Anchor::BottomRight,
            move |_, cx| {
                let is_auto = weak
                    .upgrade()
                    .map(|e| e.read(cx).auto_approve)
                    .unwrap_or(auto_now);
                let ask_label = if !is_auto {
                    "✓ Ask before running tools"
                } else {
                    "Ask before running tools"
                };
                let auto_label = if is_auto {
                    "✓ Auto-approve tool permissions"
                } else {
                    "Auto-approve tool permissions"
                };
                vec![
                    GhostMenuItem::new(ask_label, {
                        let w = weak.clone();
                        move |window, cx| {
                            let _ = w.update(cx, |app, cx| {
                                if app.auto_approve {
                                    app.toggle_auto_approve(window, cx);
                                }
                            });
                        }
                    }),
                    GhostMenuItem::new(auto_label, {
                        let w = weak.clone();
                        move |window, cx| {
                            let _ = w.update(cx, |app, cx| {
                                if !app.auto_approve {
                                    app.toggle_auto_approve(window, cx);
                                }
                            });
                        }
                    }),
                ]
            },
        )
    }

    pub(crate) fn render_composer_popup(
        &self,
        a: &Appearance,
        popup: ComposerPopup,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = a.palette();
        let s = a.spatial();
        let mut panel = div()
            .w_full()
            .rounded(a.radius())
            .bg(p.raised.gpui())
            .border_1()
            .border_color(p.border.gpui())
            .p(s.inset_sm())
            .flex()
            .flex_col()
            .gap(px(4.));

        match popup {
            ComposerPopup::SlashCommands { query } => {
                let items = filter_slash_commands(&self.commands, &query);
                let selected_idx = if items.is_empty() {
                    0
                } else {
                    self.popup_selected_index.min(items.len() - 1)
                };
                panel = panel.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(s.gap_sm())
                        .child(Eyebrow::new(a, "Slash Commands (/)"))
                        .child(
                            Text::new(a, "↑↓ navigate · Tab/Enter select · Esc dismiss")
                                .role(TextRole::Caption)
                                .muted(true),
                        ),
                );
                if items.is_empty() {
                    panel = panel.child(
                        Text::new(a, "No matching commands")
                            .role(TextRole::Caption)
                            .muted(true),
                    );
                } else {
                    for (idx, cmd) in items.into_iter().enumerate() {
                        let name = cmd.name.clone();
                        let is_selected = idx == selected_idx;
                        panel = panel.child(
                            KitButton::new(SharedString::from(format!("slash-opt-{idx}")))
                                .ghost()
                                .compact()
                                .with_size(Size::XSmall)
                                .selected(is_selected)
                                .toggled(is_selected)
                                .w_full()
                                .h(px(26.))
                                .px(px(6.))
                                .rounded(a.radius())
                                .when(is_selected, |btn| btn.bg(p.selected.gpui()))
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    app.apply_slash_completion(name.clone(), window, cx);
                                }))
                                .child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(s.gap_sm())
                                        .child(
                                            Text::new(a, format!("/{}", cmd.name))
                                                .role(TextRole::Code),
                                        )
                                        .when_some(cmd.description, |r, d| {
                                            r.child(
                                                Text::new(a, truncate_chars(&d, 56))
                                                    .role(TextRole::Caption)
                                                    .muted(true),
                                            )
                                        }),
                                ),
                        );
                    }
                }
            }
            ComposerPopup::Mentions { query } => {
                let items = filter_mentions(
                    &query,
                    &self.references,
                    &self.skills,
                    &self.agents,
                    &self.recent_files,
                    &self.project_files,
                );
                let selected_idx = if items.is_empty() {
                    0
                } else {
                    self.popup_selected_index.min(items.len() - 1)
                };
                panel = panel.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(s.gap_sm())
                        .child(Eyebrow::new(a, "Context Mentions (@)"))
                        .child(
                            Text::new(a, "↑↓ navigate · Tab/Enter select · Esc dismiss")
                                .role(TextRole::Caption)
                                .muted(true),
                        ),
                );
                if items.is_empty() {
                    panel = panel.child(
                        Text::new(a, "No matching files, agents, or skills")
                            .role(TextRole::Caption)
                            .muted(true),
                    );
                } else {
                    for (idx, m) in items.into_iter().enumerate() {
                        let ins = m.insert_text.clone();
                        let is_selected = idx == selected_idx;
                        panel = panel.child(
                            KitButton::new(SharedString::from(format!("mention-opt-{idx}")))
                                .ghost()
                                .compact()
                                .with_size(Size::XSmall)
                                .selected(is_selected)
                                .toggled(is_selected)
                                .w_full()
                                .h(px(26.))
                                .px(px(6.))
                                .rounded(a.radius())
                                .when(is_selected, |btn| btn.bg(p.selected.gpui()))
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    app.apply_mention_item(ins.clone(), window, cx);
                                }))
                                .child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(s.gap_sm())
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(6.))
                                                .child(
                                                    Badge::new(
                                                        a,
                                                        SharedString::from(format!("mkind-{idx}")),
                                                        m.kind,
                                                    )
                                                    .tone(Tone::Neutral),
                                                )
                                                .child(
                                                    Text::new(a, truncate_chars(&m.label, 48))
                                                        .role(TextRole::Code),
                                                ),
                                        )
                                        .child(
                                            Text::new(a, truncate_chars(&m.detail, 32))
                                                .role(TextRole::Caption)
                                                .muted(true),
                                        ),
                                ),
                        );
                    }
                }
            }
        }
        panel.into_any_element()
    }

    fn render_inbox_queue_strip(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        if self.active_session.inbox.is_empty() {
            return div().into_any_element();
        }
        let s = a.spatial();
        let queue_len = self.active_session.inbox.len();
        let mut card = Card::new(a).child(Eyebrow::new(
            a,
            format!("Queued / Steering Prompts ({queue_len})"),
        ));
        for (idx, item) in self.active_session.inbox.iter().enumerate() {
            let preview = item.preview_text();
            let id_edit = item.id.clone();
            let text_edit = preview.clone();
            let id_undo = item.id.clone();
            let text_undo = preview.clone();
            let id_steer = item.id.clone();
            let id_cancel = item.id.clone();
            card = card.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(s.gap_sm())
                    .child(
                        KitButton::new(SharedString::from(format!("ibx-edit-{idx}")))
                            .ghost()
                            .compact()
                            .with_size(Size::XSmall)
                            .flex_1()
                            .min_w_0()
                            .h(px(26.))
                            .px(px(4.))
                            .rounded(a.radius())
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.edit_queue_item_in_composer(
                                    id_edit.clone(),
                                    text_edit.clone(),
                                    window,
                                    cx,
                                );
                            }))
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(
                                        Badge::new(
                                            a,
                                            SharedString::from(format!("ibx-del-{idx}")),
                                            item.delivery
                                                .clone()
                                                .unwrap_or_else(|| "queue".into()),
                                        )
                                        .tone(Tone::Info),
                                    )
                                    .child(
                                        Text::new(a, truncate_chars(&preview, 52))
                                            .role(TextRole::Caption),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(2.))
                            .when(queue_len > 1, |row| {
                                row.child(icon_button(
                                    a,
                                    SharedString::from(format!("ibx-up-{idx}")),
                                    RcIcon::ArrowUp,
                                    "Move queued prompt up",
                                    false,
                                    idx == 0,
                                    cx.listener(move |app, _, _, cx| {
                                        if idx > 0 {
                                            app.move_queue_item(idx, idx - 1, cx);
                                        }
                                    }),
                                ))
                                .child(icon_button(
                                    a,
                                    SharedString::from(format!("ibx-down-{idx}")),
                                    RcIcon::ArrowDownToLine,
                                    "Move queued prompt down",
                                    false,
                                    idx + 1 >= queue_len,
                                    cx.listener(move |app, _, _, cx| {
                                        if idx + 1 < queue_len {
                                            app.move_queue_item(idx, idx + 1, cx);
                                        }
                                    }),
                                ))
                            })
                            .child(
                                Button::new(
                                    a,
                                    SharedString::from(format!("ibx-steer-{idx}")),
                                    "Steer",
                                )
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    app.promote_inbox_to_steer(id_steer.clone(), window, cx);
                                })),
                            )
                            .child(icon_button(
                                a,
                                SharedString::from(format!("ibx-undo-{idx}")),
                                RcIcon::Undo,
                                "Return queued prompt to draft",
                                false,
                                false,
                                cx.listener(move |app, _, window, cx| {
                                    app.undo_queue_item_to_draft(
                                        id_undo.clone(),
                                        text_undo.clone(),
                                        window,
                                        cx,
                                    );
                                }),
                            ))
                            .child(icon_button(
                                a,
                                SharedString::from(format!("ibx-cancel-{idx}")),
                                RcIcon::Trash,
                                "Remove queued prompt",
                                false,
                                false,
                                cx.listener(move |app, _, window, cx| {
                                    app.cancel_inbox_item(id_cancel.clone(), window, cx);
                                }),
                            )),
                    ),
            );
        }
        card.into_any_element()
    }

    fn render_goal_dialog(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let goal_state = self.active_session.goal.as_ref();
        let active = goal_state.is_some_and(|g| g.active);

        Card::new(a)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(Eyebrow::new(a, "Autonomous /goal Runner"))
                    .child(
                        Button::new(a, "btn-close-goal", "Close")
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.goal_dialog_open = false;
                                cx.notify();
                            })),
                    ),
            )
            .when_some(goal_state.and_then(|g| g.goal.clone()), |c, objective| {
                c.child(
                    Text::new(
                        a,
                        format!(
                            "Goal ({}) · {}",
                            goal_state
                                .and_then(|g| g.status.as_deref())
                                .unwrap_or("running"),
                            objective
                        ),
                    )
                    .role(TextRole::Caption)
                    .medium(true),
                )
            })
            .when_some(goal_state.and_then(|g| g.iteration.zip(g.max_iterations)), |c, (used, max)| {
                c.child(Text::new(a, format!("{used} of {max} steps used")).role(TextRole::Caption))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(s.gap_sm())
                    .child(div().flex_1().min_w_0().child(a.field(
                        "goal-objective-input",
                        &self.goal_input,
                        "Goal objective",
                    )))
                    .when(!active, |row| row.child(
                        Button::new(a, "btn-start-goal", "Start /goal")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.start_session_goal(window, cx);
                            })),
                    ))
                    .when(active, |r| {
                        r.child(
                            Button::new(a, "btn-pause-goal", "Pause")
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(|app, _, window, cx| {
                                    app.control_session_goal("pause", window, cx);
                                })),
                        )
                    })
                    .when(goal_state.is_some_and(|g| matches!(g.status.as_deref(), Some("paused" | "blocked"))), |r| {
                        r.child(
                            Button::new(a, "btn-resume-goal", "Resume")
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(|app, _, window, cx| {
                                    app.control_session_goal("resume", window, cx);
                                })),
                        )
                    })
                    .when(!active && goal_state.is_some(), |r| {
                        r.child(
                            Button::new(a, "btn-drop-goal", "Remove goal")
                                .variant(ButtonVariant::Ghost)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(|app, _, window, cx| {
                                    app.control_session_goal("drop", window, cx);
                                })),
                        )
                    }),
            )
            .into_any_element()
    }

    fn render_toast_overlay(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let mut col = div()
            .absolute()
            .right(px(16.))
            .bottom(px(28.))
            .w(px(340.))
            .flex()
            .flex_col()
            .gap(px(6.));
        for toast in &self.toast_queue {
            let tid = toast.id;
            let msg = if toast.body.is_empty() {
                toast.title.clone()
            } else {
                format!("{} — {}", toast.title, toast.body)
            };
            col = col.child(
                div()
                    .w_full()
                    .rounded(a.panel_radius())
                    .bg(a.palette().raised.gpui())
                    .border_1()
                    .border_color(a.palette().border.gpui())
                    .p(px(6.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(s.gap_sm())
                    .child(
                        div().flex_1().min_w_0().child(
                            Alert::new(a, SharedString::from(format!("toast-{tid}")), msg)
                                .tone(toast.tone),
                        ),
                    )
                    .child(icon_button(
                        a,
                        SharedString::from(format!("toast-x-{tid}")),
                        RcIcon::Close,
                        "Dismiss notification",
                        false,
                        false,
                        cx.listener(move |app, _, _, cx| {
                            app.dismiss_toast(tid, cx);
                        }),
                    )),
            );
        }
        col.into_any_element()
    }

    fn render_context_menu_overlay(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let Some((target, pos)) = self.context_menu.clone() else {
            return div().into_any_element();
        };
        let p = a.palette();
        type MenuActionHandler =
            Box<dyn Fn(&mut RedcodeDesktop, &mut Window, &mut Context<RedcodeDesktop>) + 'static>;
        let mut menu_items: Vec<AnyElement> = Vec::new();
        let mut push_item = |id: String, label: String, handler: MenuActionHandler| {
            menu_items.push(
                KitButton::new(SharedString::from(id))
                    .ghost()
                    .compact()
                    .with_size(Size::XSmall)
                    .w_full()
                    .h(px(26.))
                    .px(px(8.))
                    .rounded(a.radius())
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.close_context_menu(cx);
                        handler(app, window, cx);
                    }))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .child(Text::new(a, label).role(TextRole::Caption)),
                    )
                    .into_any_element(),
            );
        };

        if let ContextMenuTarget::Tab(id) | ContextMenuTarget::Session(id) = &target {
            let sid = id.clone();
            push_item("ctx-thread-window".into(), "Open in New Window".into(),
                Box::new(move |app, _, cx| app.open_thread_window(sid.clone(), cx)));
            let sid = id.clone();
            push_item("ctx-thread-group".into(), "Set Thread Group…".into(),
                Box::new(move |app, w, cx| app.begin_group_session(sid.clone(), w, cx)));
        }
        match target {
            ContextMenuTarget::Tab(sid) => {
                let pinned = self.is_session_pinned(&sid);
                let s1 = sid.clone();
                push_item(
                    "ctx-tab-pin".into(),
                    if pinned { "Unpin Session".into() } else { "Pin Session".into() },
                    Box::new(move |app, _, cx| app.toggle_pin_session(s1.clone(), cx)),
                );
                let s2 = sid.clone();
                push_item(
                    "ctx-tab-rename".into(),
                    "Rename Session…".into(),
                    Box::new(move |app, w, cx| app.begin_rename_session(s2.clone(), w, cx)),
                );
                let s3 = sid.clone();
                push_item(
                    "ctx-tab-close".into(),
                    "Close Tab".into(),
                    Box::new(move |app, w, cx| app.close_tab(&s3, w, cx)),
                );
                let s4 = sid.clone();
                push_item(
                    "ctx-tab-close-others".into(),
                    "Close Other Tabs".into(),
                    Box::new(move |app, w, cx| app.close_other_tabs(&s4, w, cx)),
                );
            }
            ContextMenuTarget::Session(sid) => {
                let pinned = self.is_session_pinned(&sid);
                let s1 = sid.clone();
                push_item(
                    "ctx-ses-pin".into(),
                    if pinned { "Unpin Session".into() } else { "Pin Session".into() },
                    Box::new(move |app, _, cx| app.toggle_pin_session(s1.clone(), cx)),
                );
                let s2 = sid.clone();
                push_item(
                    "ctx-ses-rename".into(),
                    "Rename Session…".into(),
                    Box::new(move |app, w, cx| app.begin_rename_session(s2.clone(), w, cx)),
                );
                let s3 = sid.clone();
                push_item(
                    "ctx-ses-export".into(),
                    "Export Transcript…".into(),
                    Box::new(move |app, w, cx| {
                        app.select_session(s3.clone(), w, cx);
                        app.export_active_session(w, cx);
                    }),
                );
                let s4 = sid.clone();
                push_item(
                    "ctx-ses-archive".into(),
                    "Archive Session".into(),
                    Box::new(move |app, w, cx| app.archive_session(s4.clone(), w, cx)),
                );
                let s5 = sid.clone();
                push_item(
                    "ctx-ses-delete".into(),
                    "Delete Session…".into(),
                    Box::new(move |app, _, cx| app.request_delete_session(s5.clone(), cx)),
                );
            }
            ContextMenuTarget::Project(dir) => {
                let d1 = dir.clone();
                push_item(
                    "ctx-proj-new".into(),
                    "New Session in Project".into(),
                    Box::new(move |app, w, cx| app.create_session_in(Some(d1.clone()), None, w, cx)),
                );
                let d2 = dir.clone();
                push_item(
                    "ctx-proj-open".into(),
                    "Open Folder in Explorer".into(),
                    Box::new(move |app, _, cx| app.open_directory_in_os(d2.clone(), cx)),
                );
                let d3 = dir.clone();
                let collapsed = self.collapsed_projects.contains(&dir);
                push_item(
                    "ctx-proj-toggle".into(),
                    if collapsed { "Expand Project".into() } else { "Collapse Project".into() },
                    Box::new(move |app, _, cx| app.toggle_project_collapsed(d3.clone(), cx)),
                );
            }
        }

        let menu_x = pos.x.max(px(8.));
        let menu_y = pos.y.max(px(36.));

        div()
            .id("redcode-context-menu-backdrop")
            .absolute()
            .inset_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|app, _, _, cx| {
                    app.close_context_menu(cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|app, _, _, cx| {
                    app.close_context_menu(cx);
                }),
            )
            .child(
                div()
                    .absolute()
                    .left(menu_x)
                    .top(menu_y)
                    .w(px(210.))
                    .rounded(a.panel_radius())
                    .bg(p.raised.gpui())
                    .border_1()
                    .border_color(p.border.gpui())
                    .p(px(4.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .children(menu_items),
            )
            .into_any_element()
    }

    fn render_model_picker_dialog(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let needle = self
            .model_picker_input
            .read(cx)
            .value()
            .trim()
            .to_lowercase();
        let cur_model = self
            .selected_session_id
            .as_deref()
            .and_then(|id| self.sessions.iter().find(|s| s.id == id))
            .and_then(|s| s.model.clone());
        let mut models: Vec<&redcode_client::ModelInfo> = self
            .models
            .iter()
            .filter(|m| {
                m.enabled
                    && (needle.is_empty()
                        || m.name.to_lowercase().contains(&needle)
                        || m.id.to_lowercase().contains(&needle)
                        || m.provider_id.to_lowercase().contains(&needle))
            })
            .collect();
        models.sort_by(|a_m, b_m| {
            let rank = |m: &redcode_client::ModelInfo| -> usize {
                if self.favorite_models.contains(&m.id) {
                    0
                } else if let Some(pos) = self.recent_models.iter().position(|r| r == &m.id) {
                    1 + pos
                } else {
                    100
                }
            };
            rank(a_m)
                .cmp(&rank(b_m))
                .then_with(|| a_m.provider_id.cmp(&b_m.provider_id))
                .then_with(|| a_m.name.cmp(&b_m.name))
        });

        let mut list = div()
            .id("model-picker-scroll")
            .w_full()
            .h(px(420.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(4.));

        for (idx, m) in models.iter().enumerate() {
            let pid = m.provider_id.clone();
            let mid = m.id.clone();
            let mid_fav = m.id.clone();
            let is_fav = self.favorite_models.contains(&m.id);
            let is_cur = cur_model
                .as_ref()
                .is_some_and(|cur| cur.model_id.as_deref() == Some(m.id.as_str()));
            let variants = m.variant_ids();
            let ctx_k = if m.limit.context > 0 {
                format!("{}k ctx", m.limit.context / 1000)
            } else {
                String::new()
            };
            let mut row = div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap(s.gap_sm())
                .px(px(6.))
                .py(px(4.))
                .rounded(a.radius())
                .when(is_cur, |d| d.bg(a.palette().selected.gpui()))
                .child(
                    KitButton::new(SharedString::from(format!("mp-pick-{idx}")))
                        .ghost()
                        .compact()
                        .with_size(Size::XSmall)
                        .flex_1()
                        .min_w_0()
                        .h(px(28.))
                        .px(px(6.))
                        .rounded(a.radius())
                        .on_click(cx.listener(move |app, _, window, cx| {
                            app.model_picker_open = false;
                            app.switch_model(
                                ModelRef::new(pid.clone(), mid.clone(), None),
                                window,
                                cx,
                            );
                        }))
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(s.gap_sm())
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.))
                                        .child(
                                            Text::new(
                                                a,
                                                if is_cur {
                                                    format!("✓ {}", m.name)
                                                } else {
                                                    m.name.clone()
                                                },
                                            )
                                            .role(TextRole::Caption)
                                            .medium(is_cur),
                                        )
                                        .child(
                                            Badge::new(
                                                a,
                                                SharedString::from(format!("mp-prov-{idx}")),
                                                m.provider_id.clone(),
                                            )
                                            .tone(Tone::Neutral),
                                        ),
                                )
                                .when(!ctx_k.is_empty(), |r| {
                                    r.child(
                                        Text::new(a, ctx_k)
                                            .role(TextRole::Caption)
                                            .muted(true),
                                    )
                                }),
                        ),
                )
                .child(
                    Button::new(
                        a,
                        SharedString::from(format!("mp-fav-{idx}")),
                        if is_fav { "★" } else { "☆" },
                    )
                    .variant(ButtonVariant::Ghost)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.toggle_favorite_model(mid_fav.clone(), cx);
                    })),
                );
            if !variants.is_empty() {
                let mut vrow = div().flex().items_center().gap(px(3.));
                for (vi, v) in variants.iter().take(4).enumerate() {
                    let pid_v = m.provider_id.clone();
                    let mid_v = m.id.clone();
                    let v_clone = v.clone();
                    vrow = vrow.child(
                        Button::new(
                            a,
                            SharedString::from(format!("mp-v-{idx}-{vi}")),
                            v.clone(),
                        )
                        .variant(ButtonVariant::Secondary)
                        .size(ControlSize::Sm)
                        .on_click(cx.listener(move |app, _, window, cx| {
                            app.model_picker_open = false;
                            app.switch_model(
                                ModelRef::new(pid_v.clone(), mid_v.clone(), Some(v_clone.clone())),
                                window,
                                cx,
                            );
                        })),
                    );
                }
                row = row.child(vrow);
            }
            list = list.child(row);
        }

        let mp_entity = cx.entity().downgrade();
        Dialog::new(
            a,
            "redcode-model-picker-dialog",
            format!("Select Model ({} matching)", models.len()),
        )
        .size(DialogSize::Medium)
        .open(true)
        .on_open_change(move |open, _, cx| {
            if !*open {
                let _ = mp_entity.update(cx, |app, cx| {
                    app.model_picker_open = false;
                    cx.notify();
                });
            }
        })
        .content(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(s.gap_sm())
                .child(a.field(
                    "model-picker-search",
                    &self.model_picker_input,
                    "Filter models",
                ))
                .child(list),
        )
        .into_any_element()
    }

    fn render_fork_turn_dialog(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let turns: Vec<(String, String)> = self
            .active_session
            .messages
            .iter()
            .filter_map(|m| match m {
                SessionMessage::User { id, text, .. } => Some((id.clone(), text.clone())),
                _ => None,
            })
            .collect();

        let mut list = div()
            .id("fork-turn-list")
            .w_full()
            .max_h(px(360.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                Button::new(a, "fork-entire-session", "Fork entire conversation (latest)")
                    .variant(ButtonVariant::Primary)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(|app, _, window, cx| {
                        app.fork_dialog_open = false;
                        app.fork_active_session_before(None, window, cx);
                    })),
            );

        for (idx, (mid, text)) in turns.iter().enumerate() {
            let before_id = mid.clone();
            let preview = truncate_chars(text.lines().next().unwrap_or(text), 72);
            list = list.child(
                KitButton::new(SharedString::from(format!("fork-turn-{idx}")))
                    .ghost()
                    .compact()
                    .with_size(Size::XSmall)
                    .w_full()
                    .h(px(30.))
                    .px(px(8.))
                    .rounded(a.radius())
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.fork_dialog_open = false;
                        app.fork_active_session_before(Some(before_id.clone()), window, cx);
                    }))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .gap(s.gap_sm())
                            .child(
                                Badge::new(
                                    a,
                                    SharedString::from(format!("fork-tidx-{idx}")),
                                    format!("#{}", idx + 1),
                                )
                                .tone(Tone::Neutral),
                            )
                            .child(Text::new(a, preview).role(TextRole::Caption)),
                    ),
            );
        }

        let fk_entity = cx.entity().downgrade();
        Dialog::new(a, "redcode-fork-dialog", "Fork Session from Turn")
            .size(DialogSize::Medium)
            .open(true)
            .on_open_change(move |open, _, cx| {
                if !*open {
                    let _ = fk_entity.update(cx, |app, cx| {
                        app.fork_dialog_open = false;
                        cx.notify();
                    });
                }
            })
            .content(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(s.gap_sm())
                    .child(
                        Text::new(
                            a,
                            "Choose whether to fork the entire session or branch right before a specific user prompt.",
                        )
                        .role(TextRole::Caption)
                        .muted(true),
                    )
                    .child(list),
            )
            .into_any_element()
    }
}

pub(crate) fn extract_draft_mentions(draft: &str) -> Vec<String> {
    let mut mentions = Vec::new();
    for word in draft.split_whitespace() {
        if let Some(raw) = word.strip_prefix('@')
            && !raw.is_empty()
            && !raw.starts_with('@')
        {
            let token = raw.to_owned();
            if !mentions.contains(&token) {
                mentions.push(token);
            }
        }
    }
    mentions
}
