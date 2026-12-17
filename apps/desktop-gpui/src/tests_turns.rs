//! Run via the desktop turn fixture. The only accepted target is its disposable loopback server.
use crate::{composer::ReasoningMode, state::Page, tests_headless::open_headless_desktop};
use redcode_client::{Endpoint, RedcodeClient};
use reddb_design_system_gpui::gpui::test::TestWindowExt as _;
use std::time::{Duration, Instant};

#[test]
#[ignore = "requires the isolated turn-smoke.ts daemon"]
fn native_turn_round_trip() {
    let url = std::env::var("REDCODE_TEST_TURNS_URL").unwrap();
    assert!(
        url.strip_prefix("http://127.0.0.1:")
            .is_some_and(|port| port.parse::<u16>().is_ok())
    );
    let sid = std::env::var("REDCODE_TEST_TURNS_ID").unwrap();
    let client = RedcodeClient::new(Endpoint::new(
        url,
        Some(std::env::var("REDCODE_SERVER_PASSWORD").unwrap()),
    ));
    let (mut app, handle, entity) = open_headless_desktop();
    macro_rules! step {
        ($d:ident,$w:ident,$cx:ident,$b:block) => {
            app.update_window(handle, |_, $w, cx| entity.update(cx, |$d, $cx| $b))
                .unwrap()
        };
    }
    macro_rules! wait_for {
        ($d:ident,$b:expr) => {{
            let until = Instant::now() + Duration::from_secs(10);
            loop {
                app.run_until_parked();
                let done = app.update(|cx| {
                    let $d = entity.read(cx);
                    $b
                });
                if done {
                    break;
                }
                assert!(
                    Instant::now() < until,
                    "Timed out waiting for {}",
                    stringify!($b)
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        }};
    }
    macro_rules! click {
        ($id:expr) => {
            app.update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                window.click($id, cx);
            })
            .unwrap()
        };
    }
    step!(d, w, cx, {
        d.detached = true;
        d.client = client.clone();
        d.goal_dialog_open = false;
        d.thread_search_open = false;
        d.active_session.permissions.clear();
        d.active_session.forms.clear();
        d.sessions[0].id = sid.clone();
        d.open_tabs = vec![sid.clone()];
        d.selected_session_id = Some(sid.clone());
        d.active_session.inbox = d.runtime.block_on(client.list_inbox(&sid)).unwrap();
        assert_eq!(d.active_session.inbox.len(), 2);
        d.set_composer_text_and_focus("Unsent note".into(), w, cx);
        d.set_reasoning_mode(ReasoningMode::Single, w, cx);
        cx.notify()
    });
    wait_for!(d, d.evaluator_setup.modes.is_empty());
    step!(d, w, cx, {
        assert_eq!(
            d.reasoning_mode,
            ReasoningMode::Single,
            "{:?}",
            d.status_banner
        );
        assert_eq!(
            d.intelligence_status.as_ref().unwrap()["effective"]["source"],
            "session"
        );
        d.set_reasoning_mode(ReasoningMode::Default, w, cx);
    });
    wait_for!(d, d.evaluator_setup.modes.is_empty());
    step!(d, _w, _cx, {
        assert_eq!(
            d.intelligence_status.as_ref().unwrap()["effective"]["source"],
            "default"
        );
    });
    click!("ibx-edit-0");
    step!(d, w, cx, {
        assert!(d.queue_edit.is_some());
        assert_eq!(
            d.composer_input.read(cx).value().as_str(),
            "First follow-up"
        );
        assert_eq!(
            d.window_preferences().session_drafts.get(&sid).unwrap(),
            "Unsent note"
        );
        d.cancel_queue_edit(w, cx);
        assert_eq!(d.composer_input.read(cx).value().as_str(), "Unsent note");
    });
    // An injected failure while appending the second replacement must not delete either original.
    click!("ibx-down-0");
    wait_for!(d, d.queue_pending.is_empty());
    step!(d, _w, _cx, {
        assert!(d.status_banner.is_some());
        let rows = d.runtime.block_on(client.list_inbox(&sid)).unwrap();
        assert_eq!(
            rows.iter().map(|r| r.preview_text()).collect::<Vec<_>>(),
            ["First follow-up", "Second follow-up"]
        );
    });
    click!("ibx-down-0");
    wait_for!(d, d.queue_pending.is_empty());
    step!(d, _w, _cx, {
        assert_eq!(
            d.active_session.inbox[0].preview_text(),
            "Second follow-up",
            "{:?}",
            d.status_banner
        );
    });
    click!("ibx-edit-0");
    step!(d, w, cx, {
        assert!(d.queue_edit.is_some());
        d.set_composer_text_and_focus("Revised".into(), w, cx);
        d.send_prompt(w, cx)
    });
    wait_for!(d, d.queue_pending.is_empty());
    step!(d, _w, cx, {
        assert_eq!(
            d.composer_input.read(cx).value().as_str(),
            "Unsent note",
            "{:?}",
            d.status_banner
        );
        let rows = d.runtime.block_on(client.list_inbox(&sid)).unwrap();
        assert_eq!(
            rows.iter().map(|r| r.preview_text()).collect::<Vec<_>>(),
            ["Revised", "First follow-up"]
        );
    });
    click!("ibx-undo-0");
    wait_for!(d, d.queue_pending.is_empty());
    step!(d, w, cx, {
        assert_eq!(
            d.composer_input.read(cx).value().as_str(),
            "Unsent note\n\nRevised",
            "{:?}",
            d.status_banner
        );
        d.send_prompt(w, cx)
    });
    wait_for!(d, d.queue_pending.is_empty());
    step!(d, w, cx, {
        assert!(
            d.status_banner
                .as_deref()
                .is_some_and(|s| s.contains("Failed to send")),
            "{:?}",
            d.status_banner
        );
        assert_eq!(
            d.composer_input.read(cx).value().as_str(),
            "Unsent note\n\nRevised"
        );
        d.leave_thread(w, cx);
        d.selected_session_id = None;
        d.page = Page::NewSession;
        d.restore_composer(None, w, cx);
        d.set_composer_text_and_focus("Another draft".into(), w, cx);
        d.leave_thread(w, cx);
        d.page = Page::Threads;
        d.selected_session_id = Some(sid.clone());
        d.restore_composer(Some(&sid), w, cx);
        assert_eq!(
            d.composer_input.read(cx).value().as_str(),
            "Unsent note\n\nRevised"
        );
        d.delivery_mode = redcode_client::PromptDelivery::Queue;
        let prefs = d.window_preferences();
        let path = std::env::current_dir()
            .unwrap()
            .join("round-trip-prefs.json");
        d.runtime
            .block_on(crate::persistence::save_prefs_to_async(&path, &prefs))
            .unwrap();
        let disk = d
            .runtime
            .block_on(crate::persistence::load_prefs_from_async(&path));
        assert!(disk.follow_up_queue);
        assert_eq!(disk.session_drafts[&sid], "Unsent note\n\nRevised");
        assert_eq!(disk.new_draft.unwrap().1, "Another draft");
        d.active_session.inbox = d.runtime.block_on(client.list_inbox(&sid)).unwrap();
        assert_eq!(d.active_session.inbox.len(), 1);
    });
    step!(d, w, cx, {
        d.active_sessions.insert(sid.clone());
        d.set_composer_text_and_focus(String::new(), w, cx);
        d.send_prompt(w, cx);
        assert!(d.queue_pending.is_empty());
        d.notify_composer(cx);
        cx.notify();
    });
    click!("btn-alt-delivery");
    wait_for!(d, d.queue_pending.is_empty());
    step!(d, _w, cx, {
        assert_eq!(d.active_session.inbox.len(), 1);
        assert!(
            d.status_banner
                .as_ref()
                .is_some_and(|s| s.contains("steer")),
            "{:?}",
            d.status_banner
        );
        d.active_sessions.remove(&sid);
        cx.notify();
    });
    click!("ibx-cancel-0");
    wait_for!(d, d.queue_pending.is_empty());
    step!(d, _w, _cx, {
        assert!(
            d.runtime
                .block_on(client.list_inbox(&sid))
                .unwrap()
                .is_empty(),
            "{:?}",
            d.status_banner
        );
    });
    // Inspect the admitted payload instead of starting a paid model in this fixture.
    step!(d, w, cx, {
        d.active_sessions.insert(sid.clone());
        d.set_composer_text_and_focus("Deferred request".into(), w, cx);
        d.composer_attachments
            .push(redcode_client::PromptAttachment {
                path: r"C:\example folder\note.txt".into(),
                name: "note.txt".into(),
                mime: None,
            });
        d.send_prompt(w, cx);
    });
    wait_for!(d, d.queue_pending.is_empty());
    step!(d, w, cx, {
        assert!(d.composer_input.read(cx).value().is_empty());
        assert!(d.composer_attachments.is_empty());
        d.set_composer_text_and_focus("Interrupt request".into(), w, cx);
        d.send_prompt_with_alternate(true, w, cx);
        d.set_composer_text_and_focus("Newer draft".into(), w, cx);
    });
    wait_for!(d, d.queue_pending.is_empty());
    step!(d, _w, cx, {
        assert_eq!(d.composer_input.read(cx).value().as_str(), "Newer draft");
        d.active_sessions.remove(&sid);
    });
    step!(d, w, cx, {
        d.settings_modal_open = true;
        d.select_settings_section(crate::state::SettingsSection::Models, w, cx);
    });
    wait_for!(d, !d.evaluator_setup.busy);
    step!(d, _w, _cx, {
        assert!(
            d.evaluator_setup.status["settings"].is_object(),
            "{:?}",
            d.evaluator_setup.note
        );
    });
    click!("eval-discover-0");
    wait_for!(d, !d.evaluator_setup.busy);
    step!(d, w, cx, {
        d.evaluator_search
            .update(cx, |input, cx| input.set_value("sample-24", w, cx));
        cx.notify()
    });
    click!("eval-option-0");
    step!(d, _w, _cx, {
        assert_eq!(
            d.evaluator_setup.selected.as_ref().unwrap()["model"],
            "sample-24"
        );
    });
    click!("evaluator-save");
    wait_for!(d, !d.evaluator_setup.busy);
    step!(d, _w, _cx, {
        assert_eq!(
            d.evaluator_setup.note,
            "Verification failed. Settings unchanged."
        );
        assert_eq!(
            d.evaluator_setup.status["settings"]["evaluator"]["model"],
            "old"
        );
    });
    click!("evaluator-enable");
    wait_for!(d, !d.evaluator_setup.busy);
    step!(d, w, cx, {
        assert_eq!(d.evaluator_setup.note, "System One verified and saved.");
        assert_eq!(
            d.evaluator_setup.status["settings"]["evaluator"]["model"],
            "sample-24"
        );
        assert_eq!(d.evaluator_setup.status["settings"]["enabled"], true);
        d.settings_modal_open = false;
        d.set_reasoning_mode(ReasoningMode::Dual, w, cx);
    });
    wait_for!(d, d.evaluator_setup.modes.is_empty());
    step!(d, _w, _cx, {
        assert_eq!(
            d.reasoning_mode,
            ReasoningMode::Dual,
            "{:?}",
            d.status_banner
        );
    });
    for expected in ["", "", "Take back"] {
        step!(d, w, cx, {
            d.set_composer_text_and_focus(String::new(), w, cx);
            d.active_session.messages = vec![redcode_client::SessionMessage::User {
                id: "msg_interrupted".into(),
                text: "Take back".into(),
                attachments: vec![],
                files: vec![],
                comments: vec![],
            }];
            d.stop_or_take_back(w, cx);
        });
        wait_for!(d, d.queue_pending.is_empty());
        step!(d, _w, cx, {
            assert_eq!(
                d.composer_input.read(cx).value().as_str(),
                expected,
                "{:?}",
                d.status_banner
            );
        });
    }
    step!(d, w, cx, {
        d.leave_thread(w, cx);
        d.selected_session_id = None;
        d.page = Page::NewSession;
        d.restore_composer(None, w, cx);
        assert_eq!(d.composer_input.read(cx).value().as_str(), "Another draft");
        d.draft_directory = Some("missing-project".into());
        d.draft_workspace = crate::new_session::DraftWorkspaceTarget::CreateWorktree;
        d.submit_new_session_draft(w, cx);
    });
    wait_for!(d, !d.preparing_worktree);
    step!(d, _w, cx, {
        assert!(
            d.status_banner
                .as_ref()
                .is_some_and(|s| s.contains("Worktree"))
        );
        assert_eq!(d.composer_input.read(cx).value().as_str(), "Another draft");
    });
}

#[test]
#[ignore = "requires the isolated, billable context-live.ts runner"]
fn real_attachment_round_trip() {
    let url = std::env::var("REDCODE_TEST_TURNS_URL").unwrap();
    assert!(
        url.strip_prefix("http://127.0.0.1:")
            .is_some_and(|port| port.parse::<u16>().is_ok())
    );
    let sid = std::env::var("REDCODE_TEST_TURNS_ID").unwrap();
    let client = RedcodeClient::new(Endpoint::new(
        url,
        Some(std::env::var("REDCODE_SERVER_PASSWORD").unwrap()),
    ));
    let (mut app, handle, entity) = open_headless_desktop();
    app.update_window(handle, |_, window, cx| {
        entity.update(cx, |d, cx| {
            d.detached = true;
            d.client = client.clone();
            d.goal_dialog_open = false;
            d.thread_search_open = false;
            d.active_session.permissions.clear();
            d.active_session.forms.clear();
            d.sessions[0].id = sid.clone();
            d.open_tabs = vec![sid.clone()];
            d.selected_session_id = Some(sid.clone());
            d.active_session.inbox = d.runtime.block_on(client.list_inbox(&sid)).unwrap();
            assert_eq!(d.active_session.inbox.len(), 1);
            cx.notify()
        });
        window.render_frame(cx);
        window.click("ibx-undo-0", cx);
    })
    .unwrap();
    for send in [false, true] {
        let until = Instant::now() + Duration::from_secs(25);
        loop {
            app.run_until_parked();
            if app.update(|cx| entity.read(cx).queue_pending.is_empty()) {
                break;
            }
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(20));
        }
        app.update_window(handle, |_, window, cx| {
            entity.update(cx, |d, cx| {
                assert!(d.active_session.inbox.is_empty(), "{:?}", d.status_banner);
                if send {
                    assert!(
                        d.composer_input.read(cx).value().is_empty(),
                        "{:?}",
                        d.status_banner
                    );
                    assert!(d.composer_attachments.is_empty() && d.composer_comments.is_empty());
                } else {
                    assert_eq!(d.composer_attachments.len(), 2);
                    assert_eq!(d.composer_comments.len(), 1);
                    assert!(
                        d.composer_input
                            .read(cx)
                            .value()
                            .starts_with("Read both notes")
                    );
                    d.leave_thread(window, cx);
                    // Start from the serialized profile, with no parked state left in memory.
                    let file = std::path::PathBuf::from(
                        std::env::var_os("REDCODE_TEST_CONTEXT_PREFS").unwrap(),
                    );
                    let prefs = d.window_preferences();
                    let mut loaded = d.runtime.block_on(async {
                        crate::persistence::save_prefs_to_async(&file, &prefs)
                            .await
                            .unwrap();
                        crate::persistence::load_prefs_from_async(&file).await
                    });
                    d.session_drafts.clear();
                    let draft = d.session_drafts.entry(sid.clone()).or_default();
                    draft.text = loaded.session_drafts.remove(&sid).unwrap();
                    loaded.contexts.remove(&sid).unwrap().load(draft);
                    d.restore_composer(Some(&sid), window, cx);
                    assert_eq!(d.composer_comments.len(), 1);
                    assert_eq!(d.composer_attachments.len(), 2);
                    assert!(
                        d.composer_input
                            .read(cx)
                            .value()
                            .starts_with("Read both notes")
                    );
                    cx.notify();
                }
            });
            window.render_frame(cx);
            if !send {
                window.click("btn-send-prompt", cx)
            }
        })
        .unwrap();
    }
}

#[test]
fn attachment_controls_fit_and_remove_only_their_card() {
    use reddb_design_system_gpui::{
        Density,
        gpui::{px, size},
    };
    for (width, height, density) in [(1320., 860., Density::Compact), (960., 680., Density::Tiny)] {
        let (mut app, handle, entity) =
            crate::tests_headless::open_headless_desktop_at(width, height);
        app.update_window(handle, |_, window, cx| {
            entity.update(cx, |d, cx| {
                d.detached = true;
                d.skin = d.skin.region(Some(density));
                d.goal_dialog_open = false;
                d.thread_search_open = false;
                d.active_session.permissions.clear();
                d.active_session.forms.clear();
                d.active_session.inbox.clear();
                let mut draft = crate::app::SessionComposerDraft::default();
                draft.append_payload(&serde_json::json!({
                    "text": "generated",
                    "metadata": {
                        "displayText": "Review this draft",
                        "comments": [{"origin":"review","path":"src/core.rs","comment":"Check this section","selection":{"startLine":2,"endLine":5}}],
                        "attachments": [{"path":"D:/project/sample.txt","name":"sample.txt","mime":"text/plain"}]
                    },
                    "files": [{"uri":"data:text/plain;base64,SGk=","name":"an unusually long note name with spaces.txt"}]
                }));
                d.apply_input(draft, window, cx);
                cx.notify();
            });
            window.render_frame(cx);
            let viewport = window.viewport_size();
            assert_eq!(viewport, size(px(width), px(height)));
            let send = window.find("btn-send-prompt").bounds();
            let controls = ["cmt-chip-0", "att-rm-0", "att-rm-1", "btn-send-prompt"];
            for (i, key) in controls.iter().enumerate() {
                let item = window.find(*key);
                let bounds = item.bounds();
                assert!(item.visible(), "{key} at {width} {bounds:?} send={send:?}");
                assert!(bounds.right() <= px(width) && bounds.bottom() <= px(height) && bounds.left() >= px(0.) && bounds.top() >= px(0.), "{key} {bounds:?} at {width}");
                if *key != "btn-send-prompt" {
                    assert!(bounds.bottom() <= send.top(), "{key} {bounds:?} send {send:?}");
                }
                for other in &controls[..i] {
                    assert!(!bounds.intersects(&window.find(*other).bounds()), "{key} overlaps {other}");
                }
            }
            window.click("att-rm-1", cx);
            window.render_frame(cx);
            assert_eq!(entity.read(cx).composer_attachments.len(), 1);
            assert!(!entity.read(cx).composer_context.is_path_reference("D:/project/sample.txt"));
            window.click("cmt-chip-0", cx);
            window.render_frame(cx);
            assert!(entity.read(cx).composer_comments.is_empty());
            assert!(window.find("att-rm-0").visible());
            assert_eq!(entity.read(cx).composer_input.read(cx).value().as_str(), "Review this draft");
        }).unwrap();
    }
}
