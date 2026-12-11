//! M8 — Headless GPUI verification suite (`gpui-kit/test-support`).
//! Mounts the real `RedcodeDesktop` root view inside a headless 1320×860 GPUI window
//! and renders every primary page, all 18 right-workbench GUI extensions, all 12 Agents
//! Central views, all 16 Settings pages, plus Light/Dark scheme and Density transitions.

#![cfg(test)]

use crate::app::RedcodeDesktop;
use crate::persistence::DesktopPrefs;
use crate::state::{AgentsView, InspectorTab, Page, SettingsSection};
use redcode_client::{
    AssistantContent, Endpoint, FileDiffInfo, FormField, FormInfo, FormOption, ModelRef,
    PermissionRequest, SessionInfo, SessionLocation, SessionMessage, TodoInfo, TokenCache,
    TokenUsage,
};
use reddb_design_system_gpui::gpui::test::TestWindowExt as _;
use reddb_design_system_gpui::gpui::{
    self, AppContext as _, Bounds, HeadlessAppContext, WindowBounds, WindowOptions, point, px, size,
};
use reddb_design_system_gpui::{Appearance, Density, Scheme};
use std::collections::BTreeMap;
use std::sync::Arc;

fn open_headless_desktop() -> (
    HeadlessAppContext,
    gpui::AnyWindowHandle,
    gpui::Entity<RedcodeDesktop>,
) {
    let text = gpui::platform::current_platform(true).text_system();
    let mut app = HeadlessAppContext::with_asset_source(text, Arc::new(gpui::assets::Assets));
    let runtime = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("tokio runtime"),
    );
    let endpoint = Endpoint::new("http://127.0.0.1:1", None);
    let prefs = DesktopPrefs::default();

    let (handle, entity) = app
        .update(|cx| {
            let skin = Appearance::initialize(cx, Scheme::Dark);
            gpui::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds {
                        origin: point(px(0.), px(0.)),
                        size: size(px(1320.), px(860.)),
                    })),
                    show: false,
                    focus: false,
                    ..Default::default()
                },
                cx,
                |window, cx| {
                    cx.new(|cx| RedcodeDesktop::new(skin, runtime, endpoint, prefs, window, cx))
                },
            )
        })
        .expect("open headless GPUI window");

    // Seed realistic RedCode state (parent + child subagent session, diffs, todos, permission, form)
    let _ = app.update_window(handle, |_, window, cx| {
        entity.update(cx, |desktop, cx| {
            let parent = SessionInfo {
                id: "ses_root".into(),
                title: Some("RedCode GPUI Parity Verification".into()),
                location: SessionLocation {
                    directory: r"C:\Users\filip\Documents\ChatGPT\RedDB OSS\redcode".into(),
                    workspace_id: None,
                },
                agent: Some("creator".into()),
                model: Some(ModelRef::new("openai", "gpt-5.4", Some("high".into()))),
                cost: Some(4.54),
                tokens: Some(TokenUsage {
                    input: 40_000.0,
                    output: 3_000.0,
                    reasoning: 1_000.0,
                    cache: TokenCache {
                        read: 8_000.0,
                        write: 0.0,
                    },
                }),
                outcome: None,
                time: None,
                share: None,
                parent_id: None,
            };
            let child = SessionInfo {
                id: "ses_child".into(),
                title: Some("Subagent: Audit Routes".into()),
                location: parent.location.clone(),
                agent: Some("explore".into()),
                model: None,
                cost: Some(0.12),
                tokens: None,
                outcome: None,
                time: None,
                share: None,
                parent_id: Some("ses_root".into()),
            };
            desktop.sessions = vec![parent, child];
            desktop.open_tabs = vec!["ses_root".into()];
            desktop.selected_session_id = Some("ses_root".into());
            desktop.active_session.messages = vec![
                SessionMessage::User {
                    id: "m1".into(),
                    text: "Verify all 18 workbench extensions, 12 Agents views, and 16 Settings pages.".into(),
                },
                SessionMessage::Assistant {
                    id: "m2".into(),
                    agent: Some("creator".into()),
                    model: Some(ModelRef::new("openai", "gpt-5.4", Some("high".into()))),
                    cost: Some(0.25),
                    time: None,
                    content: vec![
                        AssistantContent::Tool {
                            id: "t1".into(),
                            name: "shell".into(),
                            state: serde_json::json!({"status": "completed", "input": {"command": "cargo test"}}),
                        },
                        AssistantContent::Text {
                            text: "All **M0–M8** modules compiled cleanly with `0` warnings.".into(),
                        },
                    ],
                    error: None,
                    retry: None,
                    snapshot: None,
                },
            ];
            desktop.active_session.diffs = vec![FileDiffInfo {
                file: "apps/desktop-gpui/src/workbench.rs".into(),
                patch: "@@ -1,2 +1,3 @@\n fn a() {}\n-fn old() {}\n+fn new() {}".into(),
                additions: 1,
                deletions: 1,
                status: "modified".into(),
            }];
            desktop.active_session.todos = vec![TodoInfo {
                id: Some("todo_1".into()),
                title: Some("Verify headless GPUI suite".into()),
                content: "Run headless GPUI tests across all pages".into(),
                status: "in_progress".into(),
                priority: "high".into(),
                phase: Some("build".into()),
                dependencies: vec![],
                parent_id: None,
            }];
            desktop.active_session.permissions = vec![PermissionRequest {
                id: "per_1".into(),
                session_id: "ses_root".into(),
                action: "bash".into(),
                resources: vec!["cargo test".into()],
                message: Some("Run workspace test suite".into()),
                metadata: Default::default(),
            }];
            desktop.active_session.forms = vec![FormInfo {
                id: "frm_1".into(),
                session_id: "ses_root".into(),
                title: "Approve Release Architecture".into(),
                metadata: BTreeMap::new(),
                fields: vec![FormField::String {
                    key: "choice".into(),
                    title: Some("Strategy".into()),
                    description: Some("Pick rollout mode".into()),
                    required: Some(true),
                    placeholder: None,
                    default: Some("native".into()),
                    options: Some(vec![FormOption {
                        value: "native".into(),
                        label: "Native Rust GPUI".into(),
                        description: Some("Zero Electron overhead".into()),
                        tradeoff: Some("Requires Rust toolchain to build".into()),
                        evidence: Some("16/16 tests green".into()),
                    }]),
                    custom: Some(false),
                }],
            }];
            let forms = desktop.active_session.forms.clone();
            desktop.form_drafts.insert(
                "frm_1".into(),
                crate::forms::FormDraft::new(&forms[0], window, cx),
            );
            desktop.goal_dialog_open = true;
            desktop.thread_search_open = true;
            cx.notify();
        });
    });

    (app, handle, entity)
}

#[test]
fn headless_gpui_renders_all_18_extensions_12_agents_views_16_settings_pages_and_themes() {
    let (mut app, handle, entity) = open_headless_desktop();

    // 1. Render Threads page + ALL 18 right-workbench GUI extensions
    assert_eq!(InspectorTab::ALL.len(), 18);
    for &ext in &InspectorTab::ALL {
        app.update_window(handle, |_, window, cx| {
            entity.update(cx, |desktop, cx| {
                desktop.page = Page::Threads;
                desktop.inspector_open = true;
                desktop.inspector_tab = ext;
                cx.notify();
            });
            window.render_frame(cx);
        })
        .expect("render workbench extension frame");
    }

    // 2. Render Central Agents Hub across ALL 12 views
    assert_eq!(AgentsView::ALL.len(), 12);
    for &view in &AgentsView::ALL {
        app.update_window(handle, |_, window, cx| {
            entity.update(cx, |desktop, cx| {
                desktop.page = Page::Harnesses;
                desktop.agents_view = view;
                cx.notify();
            });
            window.render_frame(cx);
        })
        .expect("render agents hub view frame");
    }

    // 3. Render Settings Shell across ALL 16 pages
    assert_eq!(SettingsSection::ALL.len(), 16);
    for &section in &SettingsSection::ALL {
        app.update_window(handle, |_, window, cx| {
            entity.update(cx, |desktop, cx| {
                desktop.page = Page::Connection;
                desktop.settings_section = section;
                cx.notify();
            });
            window.render_frame(cx);
        })
        .expect("render settings section frame");
    }

    // 4. Verify Waves 1-5: Home Dashboard, New Session Draft, Shell Mode, S1/S2 Intelligence,
    // Delivery 7 Subtabs, Split Review, Outputs Card, Debug Bottom Bar, Launcher & Vertical Split
    app.update_window(handle, |_, window, cx| {
        entity.update(cx, |desktop, cx| {
            desktop.page = Page::Home;
            desktop.debug_bar_open = true;
            cx.notify();
        });
        window.render_frame(cx);
        entity.update(cx, |desktop, cx| {
            desktop.page = Page::NewSession;
            desktop.draft_workspace = crate::new_session::DraftWorkspaceTarget::CreateWorktree;
            cx.notify();
        });
        window.render_frame(cx);
        entity.update(cx, |desktop, cx| {
            desktop.page = Page::Threads;
            desktop.composer_mode = crate::composer::ComposerMode::Shell;
            desktop.intelligence_dialog_open = true;
            desktop.outputs_card_expanded = true;
            desktop.sidebar_mode = crate::state::SidebarMode::Attention;
            desktop.inspector_open = true;
            desktop.workbench_launcher_open = true;
            desktop.workbench_split_open = true;
            desktop.workbench_bottom_tab = InspectorTab::Terminal;
            desktop.workbench_expanded = true;
            cx.notify();
        });
        window.render_frame(cx);
        entity.update(cx, |desktop, cx| {
            desktop.composer_mode = crate::composer::ComposerMode::Normal;
            desktop.intelligence_dialog_open = false;
            desktop.workbench_launcher_open = false;
            desktop.inspector_tab = InspectorTab::Review;
            desktop.review_split_mode = true;
            desktop.sidebar_mode = crate::state::SidebarMode::ByProject;
            cx.notify();
        });
        window.render_frame(cx);
        for sub in crate::workbench_deep::DeliverySubtab::ALL {
            entity.update(cx, |desktop, cx| {
                desktop.inspector_tab = InspectorTab::Delivery;
                desktop.delivery_subtab = sub;
                cx.notify();
            });
            window.render_frame(cx);
        }
        entity.update(cx, |desktop, cx| {
            desktop.inspector_tab = InspectorTab::Creator;
            desktop.creator_subtab = 1;
            cx.notify();
        });
        window.render_frame(cx);
    })
    .expect("render waves 1-5 frames");

    // 5. Verify live Scheme::Light and Density transitions render cleanly
    app.update_window(handle, |_, window, cx| {
        entity.update(cx, |desktop, cx| {
            desktop.page = Page::Threads;
            desktop.toggle_scheme(cx);
            desktop.set_density(Density::Tiny, cx);
        });
        window.render_frame(cx);
        entity.update(cx, |desktop, cx| {
            desktop.set_density(Density::Spacious, cx);
            desktop.toggle_scheme(cx);
        });
        window.render_frame(cx);
    })
    .expect("render theme and density transitions");
}
