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

#[test]
fn home_survives_session_refresh_and_repeated_navigation() {
    let (mut app, handle, entity) = open_headless_desktop_at(960., 680.);
    app.update_window(handle, |_, window, cx| {
        entity.update(cx, |desktop, cx| {
            desktop.detached = true;
            desktop.goal_dialog_open = false;
            let id = desktop.sessions[0].id.clone();
            desktop.open_tabs = vec![id.clone()];
            desktop.selected_session_id = Some(id.clone());
            desktop.page = Page::Threads;
            assert_eq!(desktop.reconcile_session_tabs(), Some(id.clone()));
            for page in [Page::Threads, Page::Harnesses, Page::Connection] {
                desktop.page = page;
                desktop.open_home_page(window, cx);
                desktop.open_home_page(window, cx);
                assert_eq!(desktop.page, Page::Home);
                assert_eq!(desktop.reconcile_session_tabs(), None);
                assert_eq!(desktop.open_tabs, [id.clone()]);
                assert_eq!(desktop.selected_session_id.as_ref(), Some(&id));
                assert_eq!(desktop.window_preferences().selected_session_id, None);
            }
            desktop.open_tabs.push(desktop.sessions[1].id.clone());
            desktop.close_tab(&id, window, cx);
            assert_eq!(desktop.page, Page::Home);
            assert_eq!(desktop.selected_session_id, None);
            assert_eq!(desktop.open_tabs.len(), 1);
            desktop.open_tabs.clear();
            desktop.page = Page::NewSession;
            desktop.open_home_page(window, cx);
            assert_eq!(desktop.reconcile_session_tabs(), None);
            assert!(desktop.open_tabs.is_empty());
            assert_eq!(desktop.page, Page::Home);
            desktop.page = Page::Threads;
            desktop.selected_session_id = Some("missing".into());
            assert_eq!(desktop.reconcile_session_tabs(), None);
            assert_eq!(desktop.page, Page::Home);
        });
        assert_eq!(window.viewport_size(), size(px(960.), px(680.)));
        window.render_frame(cx);
        window.click(("rail-destination", 1usize), cx);
        window.render_frame(cx);
        assert_eq!(entity.read(cx).settings_section, SettingsSection::Servers);
        for _ in 0..2 {
            window.click(("rail-destination", 0usize), cx);
            window.render_frame(cx);
            assert_eq!(entity.read(cx).page, Page::Home);
        }
    })
    .expect("render Home after navigation");
}

pub(crate) fn open_headless_desktop() -> (
    HeadlessAppContext,
    gpui::AnyWindowHandle,
    gpui::Entity<RedcodeDesktop>,
) {
    open_headless_desktop_at(1320., 860.)
}

pub(crate) fn open_headless_desktop_at(width: f32, height: f32) -> (
    HeadlessAppContext,
    gpui::AnyWindowHandle,
    gpui::Entity<RedcodeDesktop>,
) {
    let text = gpui::platform::current_platform(true).text_system();
    let mut app = HeadlessAppContext::with_asset_source(
        text,
        Arc::new(reddb_design_system_gpui::Assets::with_custom(
            crate::icons::RedcodeAssets,
        )),
    );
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
            crate::syntax::install_markdown_highlighter(&skin, cx);
            gpui::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds {
                        origin: point(px(0.), px(0.)),
                        size: size(px(width), px(height)),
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
                metadata: None,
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
                metadata: None,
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
            assert_eq!(desktop.page, Page::Home);
            assert!(desktop.open_tabs.is_empty());
            desktop.sessions = vec![parent, child];
            assert_eq!(desktop.reconcile_session_tabs(), None);
            assert_eq!(desktop.page, Page::Home);
            assert!(desktop.open_tabs.is_empty());
            // The remaining fixtures exercise an explicitly opened conversation.
            desktop.page = Page::Threads;
            desktop.open_tabs = vec!["ses_root".into()];
            desktop.selected_session_id = Some("ses_root".into());
            desktop.active_session.messages = vec![
                SessionMessage::User {
                    id: "m1".into(),
                    text: "Verify all 18 workbench extensions, 12 Agents views, and 16 Settings pages.".into(),
                    attachments: Vec::new(),
                    files: Vec::new(),
                    comments: Vec::new(),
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
                    when: None,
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
fn model_search_reaches_every_page_from_draft_and_thread() {
    let (mut app, handle, entity) = open_headless_desktop_at(1067., 735.);
    app.update_window(handle, |_, window, cx| {
        assert_eq!(window.viewport_size(), size(px(1067.), px(735.)));
        entity.update(cx, |desktop, cx| {
            desktop.detached = true;
            desktop.goal_dialog_open = false;
            desktop.thread_search_open = false;
            desktop.active_session.permissions.clear();
            desktop.active_session.forms.clear();
            desktop.page = Page::NewSession;
            desktop.models = (0..348).map(|idx| serde_json::from_value(serde_json::json!({
                "id": format!("m-{idx:03}"), "name": format!("Model {idx:03}"),
                "enabled": true, "providerID": "example", "reasoningVariantIDs":["low","high"]
            })).unwrap()).collect();
            cx.notify();
        });
        window.render_frame(cx);
        window.click("draft-model-dd", cx);
        window.render_frame(cx);
        assert!(entity.read(cx).model_picker_open);
        assert!(window.find("mp-next").visible());
        window.click("mp-next", cx);
        assert_eq!(entity.read(cx).model_cursor, 24);
    })
    .unwrap();
    app.update_window(handle, |_, window, cx| {
        window.press("down", cx);
        assert_eq!(entity.read(cx).model_cursor, 25);
        window.input("m-347", cx);
        window.render_frame(cx);
        assert_eq!(
            entity
                .read(cx)
                .model_picker_input
                .read(cx)
                .value()
                .to_string(),
            "m-347"
        );
    })
    .unwrap();
    app.update_window(handle, |_, window, cx| {
        assert_eq!(entity.read(cx).model_cursor, 0);
        window.press("enter", cx);
        assert_eq!(
            entity.read(cx).draft_model,
            Some(ModelRef::new("example", "m-347", None))
        );
        entity.update(cx, |desktop, cx| {
            desktop.page = Page::Threads;
            cx.notify();
        });
        window.render_frame(cx);
        window.click("composer-model-select", cx);
        window.render_frame(cx);
        assert!(entity.read(cx).model_picker_open);
    })
    .unwrap();
    app.update_window(handle, |_, window, cx| {
        window.input("example", cx);
        assert_eq!(
            entity
                .read(cx)
                .model_picker_input
                .read(cx)
                .value()
                .to_string(),
            "example"
        );
        window.press("escape", cx);
        assert!(!entity.read(cx).model_picker_open);
    })
    .expect("exercise the model picker");
}

#[test]
fn providers_offer_cli_setup_and_server_advertised_login_without_overlapping() {
    let (mut app, handle, entity) = open_headless_desktop_at(1067., 735.);
    app.update_window(handle, |_,window,cx|{
        assert_eq!(window.viewport_size(), size(px(1067.), px(735.)));
        entity.update(cx,|desktop,cx|{
            desktop.detached=true;
            desktop.goal_dialog_open=false;
            desktop.settings_modal_open=true;
            desktop.settings_section=SettingsSection::Providers;
            desktop.integrations=Some(serde_json::json!({"data":[
                {"id":"openai","name":"OpenAI","methods":[{"id":"chatgpt-token-sharing","type":"oauth","label":"Sign in with ChatGPT"}],"connections":[]},
                {"id":"github","name":"GitHub","methods":[{"id":"device","type":"oauth","label":"Device sign-in"}],"connections":[]}
            ]}));
            desktop.harnesses=Some(serde_json::from_value(serde_json::json!({"runs":[],"providers":[
                {"driver":"codex","id":"codex-work","label":"Work","executable":"codex","installed":true},
                {"driver":"antigravity","id":"agy-dev","label":"Dev","executable":"agy","installed":true}
            ]})).unwrap());
            cx.notify();
        });
        window.render_frame(cx);
        let first=window.find("auth-openai-chatgpt-token-sharing").bounds();
        let second=window.find("auth-github-device").bounds();
        assert!(!first.intersects(&second));
        assert!(window.find("cli-0-Sign in").visible());
        assert!(window.find("cli-1-Sign in").visible());
        window.click("add-cli-acp",cx);
        window.render_frame(cx);
        assert!(entity.read(cx).cli_setup.is_some());
        assert!(window.find("cli-save").visible());
    }).expect("exercise provider setup");
}

pub(crate) fn provider_request_recorder(count:usize) -> (Endpoint,std::sync::mpsc::Receiver<(String,serde_json::Value)>) {
    use std::{io::{BufRead, BufReader, Read, Write}, net::TcpListener, time::Duration};
    use serde_json::Value;
    // The fake server records only synthetic requests. Never start a browser or a CLI.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = Endpoint::new(format!("http://{}", listener.local_addr().unwrap()), None);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for _ in 0..count {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let path = line.split_whitespace().nth(1).unwrap().to_owned();
            let mut length = 0;
            loop {
                line.clear();
                if reader.read_line(&mut line).unwrap() == 0 || line.trim().is_empty() {
                    break;
                }
                if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
                    length = v.trim().parse().unwrap();
                }
            }
            let mut data = vec![0; length];
            reader.read_exact(&mut data).unwrap();
            tx.send((
                path,
                if data.is_empty() {
                    Value::Null
                } else {
                    serde_json::from_slice::<Value>(&data).unwrap()
                },
            ))
            .unwrap();
            write!(
                stream,
                "HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
        }
    });
    (endpoint, rx)
}

#[test]
fn provider_buttons_send_the_selected_method_and_agent_instance() {
    use std::time::Duration;
    use serde_json::json;
    let (endpoint,rx) = provider_request_recorder(2);
    let (mut app, handle, entity) = open_headless_desktop();
    app.update_window(handle, |_,window,cx|{
        entity.update(cx,|desktop,cx|{
            desktop.detached=true;
            desktop.client=redcode_client::RedcodeClient::new(endpoint);
            desktop.goal_dialog_open=false;
            desktop.settings_modal_open=true;
            desktop.settings_section=SettingsSection::Providers;
            desktop.integrations=Some(json!({"data":[
                {"id":"openai","name":"OpenAI","methods":[{"id":"chatgpt-token-sharing","type":"oauth","label":"Sign in with ChatGPT"}],"connections":[]}
            ]}));
            desktop.harnesses=Some(serde_json::from_value(json!({"runs":[],"providers":[
                {"driver":"antigravity","id":"agy-dev","label":"Dev","executable":"agy","installed":true}
            ]})).unwrap());
            cx.notify();
        });
        window.render_frame(cx);
        window.click("auth-openai-chatgpt-token-sharing",cx);
        let (path,payload)=rx.recv_timeout(Duration::from_secs(4)).unwrap();
        assert_eq!(path.split('?').next(),Some("/api/integration/openai/connect/oauth"));
        assert_eq!(payload,json!({"methodID":"chatgpt-token-sharing"}));
        window.render_frame(cx);
        window.click("cli-0-Start",cx);
        let (path,payload)=rx.recv_timeout(Duration::from_secs(4)).unwrap();
        assert_eq!(path,"/api/harness/runs");
        assert_eq!(payload["providerInstanceID"],"agy-dev");
        assert_eq!(payload["driver"],"antigravity");
        assert_eq!(payload["permissionMode"],"default");
    }).unwrap();
}

#[test]
fn session_menu_floats_on_the_edge_and_leaves_the_rail_in_place() {
    let (mut app, handle, entity) = open_headless_desktop_at(920., 640.);
    app.update_window(handle, |_, window, cx| {
        assert_eq!(window.viewport_size(), size(px(920.), px(640.)));
        for density in Density::ALL {
            entity.update(cx, |desktop, cx| {
                // Exercising the real toggle must not write to the user's preferences.
                desktop.detached = true;
                desktop.skin = desktop.skin.region(Some(density))
                    .with_motion(reddb_design_system_gpui::MotionLevel::Calm);
                desktop.page = Page::Threads;
                desktop.sidebar_open = true;
                desktop.inspector_open = false;
                desktop.sidebar_width = px(304.);
                cx.notify();
            });
            window.render_frame(cx);
            let rail = window.find("redcode-primary-rail").bounds();
            let sidebar = window.find("workspace-navigation").bounds();
            let edge = window.find("sidebar-edge").bounds();
            assert_eq!(edge.size.width, edge.size.height);
            assert!(edge.size.width <= px(32.));
            assert_eq!(rail.right(), sidebar.left());
            assert_eq!(edge.center().x, sidebar.right());
            assert_eq!(sidebar.size.width, px(304.));
            window.click("sidebar-edge", cx);
            window.render_frame(cx);
            assert!(!entity.read(cx).sidebar_open);
            assert!(window.try_find("workspace-navigation").is_none());
            assert_eq!(window.find("redcode-primary-rail").bounds(), rail);
            assert_eq!(window.find("sidebar-edge").bounds().center().x, rail.right());
            assert!(window.find(("rail-destination", 0usize)).visible());
            window.click("sidebar-edge", cx);
            window.render_frame(cx);
            assert_eq!(window.find("workspace-navigation").bounds(), sidebar);
            entity.update(cx, |d, cx| { d.inspector_open = true; cx.notify(); });
            window.render_frame(cx);
            let narrow = window.find("workspace-navigation").bounds();
            assert!(narrow.size.width < sidebar.size.width);
            assert_eq!(window.find("sidebar-edge").bounds().center().x, narrow.right());
            assert_eq!(entity.read(cx).sidebar_width, px(304.));
            entity.update(cx, |d, cx| { d.inspector_open = false; cx.notify(); });
            window.render_frame(cx);
            assert_eq!(window.find("workspace-navigation").bounds(), sidebar);
        }
    })
    .expect("toggle the session panel without moving the rail");
}

#[test]
fn session_and_workbench_tools_expand_inside_their_columns() {
    for (width, height) in [(920., 640.), (1320., 860.)] {
        check_workbench_tools(width, height);
    }
}

fn check_workbench_tools(width: f32, height: f32) {
    let (mut app, handle, entity) = open_headless_desktop_at(width, height);
    app.update_window(handle, |_, window, cx| {
        entity.update(cx, |desktop, cx| {
            desktop.skin = desktop.skin.with_motion(reddb_design_system_gpui::MotionLevel::Calm);
            desktop.page = Page::Threads;
            desktop.goal_dialog_open = false;
            desktop.thread_search_open = false;
            desktop.inspector_open = true;
            desktop.inspector_width = px(280.);
            desktop.workbench_expanded = false;
            desktop.workbench_launcher_open = false;
            desktop.workbench_split_open = false;
            cx.notify();
        });
        window.render_frame(cx);
        let thread = gpui::ElementId::from("thread-tools");
        let layout = gpui::ElementId::from("wb-layout");
        let trigger = (thread.clone(), "trigger");
        let split = (layout.clone(), "wb-split-bottom");
        assert!(window.find((thread.clone(), "tb-term")).visible());
        assert!(window.try_find((thread.clone(), "tb-fork")).is_none());
        assert!(window.try_find(split.clone()).is_none());
        window.click(trigger.clone(), cx);
        window.render_frame(cx);
        assert!(window.find((thread.clone(), "tb-fork")).visible());
        window.click((layout.clone(), "trigger"), cx);
        window.render_frame(cx);
        assert_eq!(window.viewport_size(), size(px(width), px(height)));
        let saved_width = entity.read(cx).sidebar_width;
        for density in Density::ALL {
            entity.update(cx, |desktop, cx| {
                desktop.skin = desktop.skin.region(Some(density));
                cx.notify();
            });
            window.render_frame(cx);
            let session_tools = window.find((thread.clone(), "commands")).bounds();
            let layout_tools = window.find((layout.clone(), "commands")).bounds();
            assert_eq!(entity.read(cx).sidebar_width, saved_width);
            assert!(session_tools.left() >= window.find("workspace-navigation").bounds().right());
            assert!(session_tools.right() < layout_tools.left());
            assert!(layout_tools.right() <= window.viewport_size().width);
            assert!(window.find((thread.clone(), "tb-fork")).visible());
            assert!(window.find(split.clone()).visible());
            assert!(window.find((layout.clone(), "wb-expand-toggle")).visible());
        }
        window.click(split, cx);
        assert!(entity.read(cx).workbench_split_open);
        window.click((thread.clone(), "tb-search"), cx);
        assert!(entity.read(cx).thread_search_open);
        window.click(trigger, cx);
        window.render_frame(cx);
        assert!(window.try_find((thread, "tb-copy-id")).is_none());
    })
    .expect("exercise the native session and workbench toolbars");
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

#[test]
fn bench_render_and_resize_frame_times() {
    use std::time::Instant;

    let (mut app, handle, entity) = open_headless_desktop();

    // Seed 60 sessions + 150 realistic messages to match a heavy live workspace
    app.update_window(handle, |_, window, cx| {
        entity.update(cx, |desktop, cx| {
            let mut sessions = Vec::new();
            for i in 0..60 {
                sessions.push(SessionInfo {
                    metadata: None,
                    id: format!("ses_{i:04}"),
                    title: Some(format!("Session #{i} — Rust GPUI Migration & Architecture")),
                    location: SessionLocation {
                        directory: format!(r"C:\repos\project-{}", i % 6),
                        workspace_id: None,
                    },
                    agent: Some("creator".into()),
                    model: Some(ModelRef::new("openai", "gpt-5.4", Some("high".into()))),
                    cost: Some(1.23),
                    tokens: None,
                    outcome: None,
                    time: None,
                    share: None,
                    parent_id: None,
                });
            }
            let mut messages = Vec::new();
            let long_para = "Here is a **detailed architectural summary** inspecting `apps/desktop-gpui/src/view.rs`, `markdown.rs`, and `workbench_deep.rs` across Windows DirectX swapchains, virtualized lists, retained sub-views, and background Tokio workers. ".repeat(10);
            for i in 0..75 {
                messages.push(SessionMessage::User {
                    id: format!("u_{i}"),
                    text: format!("Question #{i}: please inspect `apps/desktop-gpui/src/view.rs` and explain how resize works."),
                    attachments: Vec::new(),
                    files: Vec::new(),
                    comments: Vec::new(),
                });
                messages.push(SessionMessage::Assistant {
                    id: format!("a_{i}"),
                    agent: Some("creator".into()),
                    model: Some(ModelRef::new("openai", "gpt-5.4", Some("high".into()))),
                    cost: Some(0.05),
                    time: None,
                    content: vec![
                        AssistantContent::Tool {
                            id: format!("t_{i}"),
                            name: "shell".into(),
                            state: serde_json::json!({"status": "completed", "input": {"command": "cargo test --release"}}),
                        },
                        AssistantContent::Text {
                            text: format!(
                                "## Turn {i}\n{long_para}\n```rust\nfn tick(x: usize) -> usize {{ x + {i} }}\n```\n- Bullet one with `inline_code`\n- Bullet two with **bold text**\n"
                            ),
                        },
                    ],
                    error: None,
                    retry: None,
                    snapshot: None,
                });
            }
            let mut large_patch = String::from("@@ -1,200 +1,220 @@\n");
            for line_ix in 0..240 {
                match line_ix % 4 {
                    0 => large_patch.push_str(&format!(" fn existing_line_{line_ix}() {{ /* context */ }}\n")),
                    1 => large_patch.push_str(&format!("-let old_value_{line_ix} = compute_legacy();\n")),
                    2 => large_patch.push_str(&format!("+let fast_value_{line_ix} = compute_cached();\n")),
                    _ => large_patch.push_str(&format!(" // unchanged comment {line_ix}\n")),
                }
            }
            desktop.active_session.diffs = vec![FileDiffInfo {
                file: "apps/desktop-gpui/src/view.rs".into(),
                patch: large_patch,
                additions: 60,
                deletions: 60,
                status: "modified".into(),
            }];
            desktop.sessions = sessions;
            desktop.open_tabs = vec!["ses_0000".into(), "ses_0001".into(), "ses_0002".into()];
            desktop.selected_session_id = Some("ses_0000".into());
            desktop.active_session.messages = messages;
            desktop.page = Page::Threads;
            desktop.inspector_open = true;
            desktop.inspector_tab = InspectorTab::Review;
            cx.notify();
        });
        // Warmup frame
        let t0 = Instant::now();
        window.render_frame(cx);
        let warmup_ms = t0.elapsed().as_secs_f64() * 1000.0;

        // Measure 20 consecutive frames with alternating window sizes (simulated resize!)
        let mut times = Vec::with_capacity(20);
        for step in 0..20 {
            let w = 1100.0 + (step as f32) * 15.0;
            let h = 760.0 + (step as f32) * 8.0;
            window.resize(size(px(w), px(h)));
            entity.update(cx, |_, cx| cx.notify());
            let t = Instant::now();
            window.render_frame(cx);
            times.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        let avg = times.iter().sum::<f64>() / times.len() as f64;
        let max = times.iter().copied().fold(0.0_f64, f64::max);
        let min = times.iter().copied().fold(f64::MAX, f64::min);
        eprintln!(
            "CASE_E (60S+150M + sidebar + review workbench): warmup={warmup_ms:.2}ms avg={avg:.2}ms min={min:.2}ms max={max:.2}ms"
        );

        // CASE_KEYSTROKE (production retained draw — no forced window.refresh()):
        // composer-only notification while 60S+150M + sidebar + review workbench are ALL open
        window.draw(cx).clear(cx);
        let mut times_key = Vec::with_capacity(20);
        for _ in 0..20 {
            entity.update(cx, |desktop, cx| desktop.notify_composer(cx));
            let t = Instant::now();
            window.draw(cx).clear(cx);
            times_key.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        eprintln!(
            "CASE_KEYSTROKE_RETAINED (composer-only notify, real window.draw): avg={:.2}ms",
            times_key.iter().sum::<f64>() / times_key.len() as f64
        );

        // CASE_RESIZE_REAL (production retained draw — window.resize without forced refresh):
        let mut times_real_resize = Vec::with_capacity(20);
        for step in 0..20 {
            let w = 1100.0 + (step as f32) * 15.0;
            let h = 760.0 + (step as f32) * 8.0;
            window.resize(size(px(w), px(h)));
            let t = Instant::now();
            window.draw(cx).clear(cx);
            times_real_resize.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        eprintln!(
            "CASE_RESIZE_REAL (60S+150M+sidebar+workbench, real window.draw): avg={:.2}ms",
            times_real_resize.iter().sum::<f64>() / times_real_resize.len() as f64
        );

        // CASE D: inspector CLOSED
        entity.update(cx, |desktop, cx| {
            desktop.inspector_open = false;
            cx.notify();
        });
        window.render_frame(cx);
        let mut times_d = Vec::with_capacity(20);
        for step in 0..20 {
            window.resize(size(px(1100.0 + (step as f32) * 15.0), px(760.0 + (step as f32) * 8.0)));
            entity.update(cx, |_, cx| cx.notify());
            let t = Instant::now();
            window.render_frame(cx);
            times_d.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        eprintln!(
            "CASE_D (60S+150M + sidebar, NO workbench): avg={:.2}ms",
            times_d.iter().sum::<f64>() / times_d.len() as f64
        );

        // CASE F: sidebar CLOSED, inspector CLOSED
        entity.update(cx, |desktop, cx| {
            desktop.sidebar_open = false;
            cx.notify();
        });
        window.render_frame(cx);
        let mut times_f = Vec::with_capacity(20);
        for step in 0..20 {
            window.resize(size(px(1100.0 + (step as f32) * 15.0), px(760.0 + (step as f32) * 8.0)));
            entity.update(cx, |_, cx| cx.notify());
            let t = Instant::now();
            window.render_frame(cx);
            times_f.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        eprintln!(
            "CASE_F (60S+150M, NO sidebar, NO workbench): avg={:.2}ms",
            times_f.iter().sum::<f64>() / times_f.len() as f64
        );

        // CASE C: 0 sessions, 0 messages, sidebar OPEN, inspector CLOSED
        entity.update(cx, |desktop, cx| {
            desktop.sidebar_open = true;
            desktop.sessions.clear();
            desktop.open_tabs.clear();
            desktop.selected_session_id = None;
            desktop.active_session.messages.clear();
            cx.notify();
        });
        window.render_frame(cx);
        let mut times_c = Vec::with_capacity(20);
        for step in 0..20 {
            window.resize(size(px(1100.0 + (step as f32) * 15.0), px(760.0 + (step as f32) * 8.0)));
            entity.update(cx, |_, cx| cx.notify());
            let t = Instant::now();
            window.render_frame(cx);
            times_c.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        eprintln!(
            "CASE_C (0S+0M empty RedcodeDesktop): avg={:.2}ms",
            times_c.iter().sum::<f64>() / times_c.len() as f64
        );
    })
    .expect("bench redcode");

    // CASE A: Bare empty GPUI div() window
    {
        struct BareDiv;
        impl gpui::Render for BareDiv {
            fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
                use gpui::Styled as _;
                gpui::div().size_full()
            }
        }
        let text = gpui::platform::current_platform(true).text_system();
        let mut bare_app = HeadlessAppContext::with_asset_source(text, Arc::new(gpui::assets::Assets));
        let (bh, be) = bare_app
            .update(|cx| {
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
                    |_, cx| cx.new(|_| BareDiv),
                )
            })
            .expect("bare window");
        bare_app.update_window(bh, |_, window, cx| {
            window.render_frame(cx);
            let mut times_a = Vec::with_capacity(20);
            for step in 0..20 {
                window.resize(size(px(1100.0 + (step as f32) * 15.0), px(760.0 + (step as f32) * 8.0)));
                be.update(cx, |_, cx| cx.notify());
                let t = Instant::now();
                window.render_frame(cx);
                times_a.push(t.elapsed().as_secs_f64() * 1000.0);
            }
            eprintln!(
                "CASE_A (Bare empty GPUI div): avg={:.2}ms",
                times_a.iter().sum::<f64>() / times_a.len() as f64
            );
        }).expect("bare bench");
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn mem_mb() -> (f64, f64) {
    #[repr(C)]
    #[allow(non_snake_case)]
    struct ProcessMemoryCountersEx {
        cb: u32,
        PageFaultCount: u32,
        PeakWorkingSetSize: usize,
        WorkingSetSize: usize,
        QuotaPeakPagedPoolUsage: usize,
        QuotaPagedPoolUsage: usize,
        QuotaPeakNonPagedPoolUsage: usize,
        QuotaNonPagedPoolUsage: usize,
        PagefileUsage: usize,
        PeakPagefileUsage: usize,
        PrivateUsage: usize,
    }
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(
            process: isize,
            counters: *mut ProcessMemoryCountersEx,
            cb: u32,
        ) -> i32;
    }
    let mut info = ProcessMemoryCountersEx {
        cb: std::mem::size_of::<ProcessMemoryCountersEx>() as u32,
        PageFaultCount: 0,
        PeakWorkingSetSize: 0,
        WorkingSetSize: 0,
        QuotaPeakPagedPoolUsage: 0,
        QuotaPagedPoolUsage: 0,
        QuotaPeakNonPagedPoolUsage: 0,
        QuotaNonPagedPoolUsage: 0,
        PagefileUsage: 0,
        PeakPagefileUsage: 0,
        PrivateUsage: 0,
    };
    unsafe {
        assert_ne!(K32GetProcessMemoryInfo(GetCurrentProcess(), &mut info, info.cb), 0);
    }
    (
        info.WorkingSetSize as f64 / (1024.0 * 1024.0),
        info.PrivateUsage as f64 / (1024.0 * 1024.0),
    )
}

#[cfg(target_os = "windows")]
#[test]
#[ignore]
fn profile_memory_checkpoints() {
    let log = |tag: &str, prev: &mut f64| {
        let (ws, priv_mb) = mem_mb();
        eprintln!(
            "MEM {tag:<24} WS={ws:6.2}MB  Priv={priv_mb:6.2}MB  delta={:+.2}MB",
            priv_mb - *prev
        );
        *prev = priv_mb;
    };

    let mut prev = 0.0;
    log("0_START", &mut prev);

    let text = gpui::platform::current_platform(true).text_system();
    let mut app = HeadlessAppContext::with_asset_source(
        text,
        Arc::new(reddb_design_system_gpui::Assets::with_custom(
            crate::icons::RedcodeAssets,
        )),
    );
    log("1_HEADLESS_CTX", &mut prev);

    let runtime = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .max_blocking_threads(4)
            .enable_all()
            .build()
            .expect("tokio"),
    );
    log("2_TOKIO_RUNTIME", &mut prev);

    let _client = redcode_client::RedcodeClient::new(Endpoint::new("http://127.0.0.1:1", None));
    log("3_REDCODE_CLIENT", &mut prev);

    let skin = app.update(|cx| {
        let s = Appearance::initialize(cx, Scheme::Dark);
        crate::syntax::install_markdown_highlighter(&s, cx);
        s
    });
    log("4_APPEARANCE_INIT", &mut prev);

    let prefs = DesktopPrefs::default();
    app.update(|cx| crate::apply_keybindings(&prefs.custom_shortcuts, cx));
    log("5_KEYBINDINGS", &mut prev);

    let endpoint = Endpoint::new("http://127.0.0.1:1", None);
    let (handle, entity) = app
        .update(|cx| {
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
        .expect("open window");
    log("6_DESKTOP_NEW", &mut prev);

    app.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
    })
    .expect("first render");
    log("7_FIRST_RENDER_EMPTY", &mut prev);

    app.update_window(handle, |_, window, cx| {
        entity.update(cx, |desktop, cx| {
            desktop.sessions = vec![SessionInfo {
                metadata: None,
                id: "s1".into(),
                title: Some("Mem test".into()),
                location: SessionLocation {
                    directory: r"C:\repo".into(),
                    workspace_id: None,
                },
                agent: Some("build".into()),
                model: None,
                cost: None,
                tokens: None,
                outcome: None,
                time: None,
                share: None,
                parent_id: None,
            }];
            desktop.selected_session_id = Some("s1".into());
            desktop.inspector_open = false;
            cx.notify();
        });
        window.render_frame(cx);
    })
    .expect("session only render");
    log("8a_SESSION_ONLY", &mut prev);

    app.update_window(handle, |_, window, cx| {
        entity.update(cx, |desktop, cx| {
            desktop.active_session.messages = vec![SessionMessage::Assistant {
                id: "m1".into(),
                agent: Some("build".into()),
                model: None,
                cost: None,
                time: None,
                content: vec![AssistantContent::Text {
                    text: "Here is code:\n```rust\nfn main() { println!(\"hi\"); }\n```".into(),
                }],
                error: None,
                retry: None,
                snapshot: None,
            }];
            cx.notify();
        });
        window.render_frame(cx);
    })
    .expect("md render");
    log("8b_MD_CODE", &mut prev);

    app.update_window(handle, |_, window, cx| {
        entity.update(cx, |desktop, cx| {
            desktop.inspector_open = true;
            desktop.inspector_tab = InspectorTab::Review;
            desktop.active_session.diffs = vec![FileDiffInfo {
                file: "src/lib.rs".into(),
                patch: "@@ -1,1 +1,1 @@\n-fn a() {}\n+fn b() {}\n".into(),
                additions: 1,
                deletions: 1,
                status: "modified".into(),
            }];
            cx.notify();
        });
        window.render_frame(cx);
    })
    .expect("diff render");
    log("8c_REVIEW_DIFF", &mut prev);
}
