//! Manual Windows release benchmark. Run one case per process to isolate allocator state.
use super::RedcodeDesktop;
use crate::state::Page;
use crate::tests_headless::{mem_mb, open_headless_desktop};
use crate::timeline_projection::CanonicalTimelineEntry;
use redcode_client::{AssistantContent, Endpoint, RedcodeClient, SessionMessage};
use reddb_design_system_gpui::gpui::{self, test::TestWindowExt as _};
use serde_json::{Value, json};
use std::{
    cell::Cell,
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    rc::Rc,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const AGENTS: usize = 4;
const TICKS: u32 = 40;
const INTERVAL: Duration = Duration::from_millis(125);

pub(super) fn whole_window() -> bool {
    std::env::var("REDCODE_BENCH_FULL_WINDOW").as_deref() == Ok("1")
}

#[repr(C)]
#[derive(Default, Copy, Clone)]
struct FileTime {
    low: u32,
    high: u32,
}

fn cpu_ms() -> f64 {
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn GetProcessTimes(
            process: isize,
            created: *mut FileTime,
            exit: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
    }
    let [mut created, mut exit, mut kernel, mut user] = [FileTime::default(); 4];
    // The Windows counters are cumulative 100 ns units across all threads.
    let ticks = |t: FileTime| ((t.high as u64) << 32) | t.low as u64;
    unsafe {
        assert_ne!(
            GetProcessTimes(
                GetCurrentProcess(),
                &mut created,
                &mut exit,
                &mut kernel,
                &mut user
            ),
            0
        );
    }
    (ticks(kernel) + ticks(user)) as f64 / 10_000.0
}

struct Sample {
    started: Instant,
    cpu: f64,
    notifications: usize,
}

impl Sample {
    fn start(count: &Cell<usize>) -> Self {
        Self {
            started: Instant::now(),
            cpu: cpu_ms(),
            notifications: count.get(),
        }
    }

    fn finish(self, count: &Cell<usize>, frames: usize) -> Value {
        let elapsed_ms = self.started.elapsed().as_secs_f64() * 1000.;
        let cpu = cpu_ms() - self.cpu;
        let (resident, private) = mem_mb();
        assert!(resident > 0. && private > 0.);
        json!({
            "cpuMs": cpu, "elapsedMs": elapsed_ms, "cores": cpu / elapsed_ms,
            "residentMiB": resident, "privateMiB": private,
            "rootNotifications": count.get() - self.notifications, "renderedFrames": frames
        })
    }
}

// Use the production HTTP client, event decoder, session projection and window.
// Close each short request so the single listener can also serve concurrent detail requests.
fn server() -> (
    RedcodeClient,
    mpsc::Receiver<TcpStream>,
    thread::JoinHandle<()>,
) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = Endpoint::new(format!("http://{}", listener.local_addr().unwrap()), None);
    let (tx, rx) = mpsc::channel();
    let worker = thread::spawn(move || {
        for conn in listener.incoming() {
            let mut conn = conn.unwrap();
            conn.set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            let mut lines = BufReader::new(&conn).lines();
            let first = lines.next().unwrap().unwrap();
            let path = first
                .split_whitespace()
                .nth(1)
                .unwrap()
                .split('?')
                .next()
                .unwrap();
            for line in lines {
                if line.unwrap().is_empty() {
                    break;
                }
            }
            if path == "/end" {
                break;
            }
            if path == "/api/event" {
                conn.set_nodelay(true).unwrap();
                write!(conn, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n").unwrap();
                writeln!(
                    conn,
                    "data: {}\n",
                    json!({"type":"server.connected","data":{}})
                )
                .unwrap();
                tx.send(conn).unwrap();
                continue;
            }
            let body = if path == "/api/session/ses_root/message" {
                let (range, next) = if first.contains("cursor=older%2Bpage") {
                    assert!(!first.contains("order="));
                    (0..15, None)
                } else {
                    assert!(first.contains("order=desc") && first.contains("limit=15&"));
                    (15..30, Some("older+page"))
                };
                let messages: Vec<_> = range.rev().map(|i| json!({
                    "type":"user","id":format!("msg_{i}"),"text":format!("Row {i}")
                })).collect();
                json!({"data":messages,"cursor":{"next":next}})
            } else if path.contains("/ses_scale_") && path.ends_with("/message") {
                let id = path.split('/').nth(3).unwrap().strip_prefix("ses_scale_").unwrap();
                json!({"data":[
                    {"type":"assistant","id":format!("msg_reply_{id}"),"agent":"build",
                     "content":[{"type":"text","text":format!("Workspace {id} ready")}]},
                    {"type":"user","id":format!("msg_user_{id}"),"text":format!("Review workspace {id}")}
                ]})
            } else if path.ends_with("/goal") {
                json!({"data":null})
            } else {
                json!({"data":[]})
            }.to_string();
            write!(conn, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
    });
    (RedcodeClient::new(endpoint), rx, worker)
}

fn frame(app: &mut gpui::HeadlessAppContext, handle: gpui::AnyWindowHandle) {
    app.update_window(handle, |_, window, cx| window.render_frame(cx))
        .unwrap();
}

fn run(count: usize) {
    let (mut app, handle, entity) = open_headless_desktop();
    let (client, connection, worker) = server();
    let notifications = Rc::new(Cell::new(0usize));
    let observes = Rc::clone(&notifications);
    let _subscription =
        app.update(|cx| cx.observe(&entity, move |_, _| observes.set(observes.get() + 1)));
    app.update_window(handle, |_, window, cx| {
        entity.update(cx, |desktop, cx| {
            // Ignore the bootstrap reads started by the shared headless helper.
            desktop.generation += 1;
            desktop.client = client;
            desktop.page = Page::Threads;
            let template = desktop.sessions[0].clone();
            desktop.sessions = (0..count)
                .map(|i| {
                    let mut session = template.clone();
                    session.id = format!("ses_scale_{i}");
                    session.title = Some(format!("Workspace {i}"));
                    session
                })
                .collect();
            desktop.open_tabs = desktop.sessions.iter().map(|s| s.id.clone()).collect();
            desktop.active_sessions.clear();
            desktop.attention_sessions.clear();
            desktop.active_session = Default::default();
            desktop.selected_session_id = None;
            desktop.start_sse_loop(window, cx);
        });
    })
    .unwrap();
    app.run_until_parked();
    let mut stream = connection.recv_timeout(Duration::from_secs(20)).unwrap();
    let address = stream.local_addr().unwrap();
    let mut switches = Vec::new();
    for index in [0, 1, 0, 1, 0] {
        let start = Instant::now();
        app.update_window(handle, |_, window, cx| {
            entity.update(cx, |desktop, cx| {
                desktop.select_session(format!("ses_scale_{index}"), window, cx)
            });
        })
        .unwrap();
        loop {
            app.run_until_parked();
            let ready = app.update(|cx| {
                let desktop = entity.read(cx);
                let reply = matches!(
                    desktop.active_session.messages.last(),
                    Some(SessionMessage::Assistant { id, .. }) if id == &format!("msg_reply_{index}")
                );
                desktop.sse_connected && !desktop.active_session.loading && reply
            });
            if ready {
                break;
            }
            assert!(
                start.elapsed() < Duration::from_secs(30),
                "session did not load"
            );
            thread::sleep(Duration::from_millis(2));
        }
        frame(&mut app, handle);
        switches.push(start.elapsed().as_secs_f64() * 1000.);
    }
    app.run_until_parked();
    let idle = Sample::start(&notifications);
    let mut idle_frames = 0;
    while idle.started.elapsed() < INTERVAL * TICKS {
        let before = notifications.get();
        app.run_until_parked();
        if notifications.get() != before {
            frame(&mut app, handle);
            idle_frames += 1;
        }
        thread::sleep(Duration::from_millis(4));
    }
    let quiet = idle.finish(&notifications, idle_frames);

    let busy = Sample::start(&notifications);
    for index in 0..AGENTS {
        let sid = format!("ses_scale_{index}");
        let mid = format!("msg_live_{index}");
        for item in [
            json!({"type":"session.execution.started","data":{"sessionID":sid}}),
            json!({"type":"session.step.started","data":{"sessionID":sid,"assistantMessageID":mid,"agent":"build"}}),
            json!({"type":"session.text.started","data":{"sessionID":sid,"assistantMessageID":mid,"ordinal":0}}),
        ] {
            writeln!(stream, "data: {item}\n").unwrap();
        }
    }

    let mut expected = String::new();
    let mut updates = Vec::new();
    let mut render = Vec::new();
    for tick in 0..TICKS {
        let text = format!(" tick{tick}");
        expected.push_str(&text);
        let batch: String = (0..AGENTS)
            .map(|i| {
                format!(
                    "data: {}\n\n",
                    json!({
                        "type":"session.text.delta", "data":{"sessionID":format!("ses_scale_{i}"),
                            "assistantMessageID":format!("msg_live_{i}"),"ordinal":0,"delta":text}
                    })
                )
            })
            .collect();
        let deadline = busy.started + INTERVAL * (tick + 1);
        thread::sleep(deadline.saturating_duration_since(Instant::now()));
        let start = Instant::now();
        stream.write_all(batch.as_bytes()).unwrap();
        loop {
            app.run_until_parked();
            if app.update(|cx| has_reply(entity.read(cx), &expected)) {
                break;
            }
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "missing delta {tick}"
            );
            thread::sleep(Duration::from_millis(2));
        }
        let draw = Instant::now();
        frame(&mut app, handle);
        render.push(draw.elapsed().as_secs_f64() * 1000.);
        updates.push(start.elapsed().as_secs_f64() * 1000.);
        app.update(|cx| {
            let cache = entity.read(cx).timeline_cache.borrow();
            let timeline = &cache.as_ref().expect("projected timeline").projected;
            assert!(timeline.entries.iter().any(|row| matches!(
                row, CanonicalTimelineEntry::AssistantReply { text, .. } if text.trim() == expected.trim()
            )), "stale timeline after delta {tick}");
        });
    }
    let streaming = busy.finish(&notifications, updates.len());
    app.update(|cx| {
        let desktop = entity.read(cx);
        assert_eq!(desktop.open_tabs.len(), count);
        assert_eq!(desktop.active_sessions.len(), AGENTS);
        assert!(has_reply(desktop, &expected));
    });
    let report = json!({
        "fullWindow": whole_window(),
        "count":count, "agents":AGENTS, "samples":TICKS, "idle":quiet, "streaming": streaming,
        "switchMs":switches, "deltaToFrameMs":updates, "renderMs":render
    });
    println!("MULTI_SESSION {report}");
    TcpStream::connect(address)
        .unwrap()
        .write_all(b"GET /end HTTP/1.1\r\n\r\n")
        .unwrap();
    worker.join().unwrap();
}

fn has_reply(desktop: &RedcodeDesktop, expected: &str) -> bool {
    let Some(SessionMessage::Assistant { id, content, .. }) =
        desktop.active_session.messages.last()
    else {
        return false;
    };
    id == "msg_live_0"
        && matches!(content.last(), Some(AssistantContent::Text { text }) if text == expected)
}

#[test]
fn returning_to_a_recent_tab_shows_fifteen_rows_then_prepends_the_previous_page() {
    let (mut app, handle, entity) = open_headless_desktop();
    let (client, connection, worker) = server();
    app.update_window(handle, |_, window, cx| {
        entity.update(cx, |desktop, cx| {
            desktop.generation += 1;
            desktop.client = client;
            desktop.start_sse_loop(window, cx);
            desktop.active_session.messages = (0..30).map(|i| serde_json::from_value(json!({
                "type":"user","id":format!("msg_{i}"),"text":format!("Row {i}")
            })).unwrap()).collect();
            desktop.select_session("ses_child".into(), window, cx);
            desktop.select_session("ses_root".into(), window, cx);
            // Before any request can complete, the restored preview belongs to this tab.
            assert_eq!(desktop.active_session.messages.len(), 15);
            assert!(matches!(&desktop.active_session.messages[0], SessionMessage::User { id, .. } if id == "msg_15"));
        });
    }).unwrap();
    app.run_until_parked();
    let stream = connection.recv_timeout(Duration::from_secs(20)).unwrap();
    let started = Instant::now();
    for page in [15, 30] {
        loop {
            app.run_until_parked();
            if app.update(|cx| {
                let desktop = entity.read(cx);
                !desktop.active_session.loading
                    && desktop.active_session.messages.len() == page
                    && desktop.older_messages_label().is_some() == (page == 15)
            }) {
                break;
            }
            assert!(
                started.elapsed() < Duration::from_secs(20),
                "missing page of {page} rows"
            );
            thread::sleep(Duration::from_millis(2));
        }
        frame(&mut app, handle);
        app.update_window(handle, |_, window, cx| {
            entity.update(cx, |desktop, cx| {
                for (i, row) in desktop.active_session.messages.iter().enumerate() {
                    assert!(matches!(row, SessionMessage::User { id, .. } if id == &format!("msg_{}",30-page+i)));
                }
                desktop.load_older_messages(window, cx);
                desktop.load_older_messages(window, cx);
            })
        }).unwrap();
    }
    TcpStream::connect(stream.local_addr().unwrap())
        .unwrap()
        .write_all(b"GET /end HTTP/1.1\r\n\r\n")
        .unwrap();
    worker.join().unwrap();
}

#[test]
#[ignore = "manual process profiling"]
fn eight_tabs() {
    run(8);
}

#[test]
#[ignore = "manual process profiling"]
fn full_tab_bar() {
    run(24);
}

// Compare the first projected frame at equal content and window size, before
// HTTP revalidation. See the multi-session evaluation for the Chromium fixture.
#[test]
#[ignore = "manual preview rendering benchmark"]
fn preview_frame() {
    let path = std::env::var_os("REDCODE_PREVIEW_FIXTURE").expect("provide the markdown fixture");
    let mut tabs: [(String, Vec<SessionMessage>); 2] =
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    for (_, rows) in &mut tabs {
        super::compact_session_messages(rows);
    }
    let (mut app, handle, entity) = open_headless_desktop();
    app.update_window(handle, |_, window, cx| {
        entity.update(cx, |desktop, _| {
            desktop.generation += 1;
            desktop.page = Page::Threads;
            desktop.inspector_open = false;
            let template = desktop.sessions[0].clone();
            desktop.sessions = tabs.iter().map(|(id, _)| {
                let mut session = template.clone();
                session.id = id.clone();
                session
            }).collect();
            desktop.open_tabs = tabs.iter().map(|(id, _)| id.clone()).collect();
        });
        let mut samples = Vec::new();
        // Alternate which size runs first and balance both sizes across both tabs.
        for pair in 0..22 {
            let limits = if pair % 2 == 0 { [10, 15] } else { [15, 10] };
            for (index, limit) in limits.into_iter().enumerate() {
                let (id, rows) = &tabs[index];
                let preview = rows[rows.len() - limit..].to_vec();
                entity.update(cx, |desktop, cx| {
                    desktop.leave_thread(window, cx);
                    desktop.selected_session_id = Some(id.clone());
                    desktop.active_session.messages = preview;
                    desktop.active_session.loading = true;
                    cx.notify();
                });
                let start = Instant::now();
                window.render_frame(cx);
                let ms = start.elapsed().as_secs_f64() * 1000.;
                let cache = entity.read(cx).timeline_cache.borrow();
                let timeline = &cache.as_ref().expect("projected timeline").projected;
                let marker = format!("Renderer review {id} / 199");
                assert!(timeline.entries.iter().any(|entry| matches!(
                    entry, CanonicalTimelineEntry::AssistantReply { text, .. } if text.contains(&marker)
                )), "missing destination answer for {id}");
                if pair >= 2 {
                    samples.push(json!({"pair":pair-1, "limit":limit, "tab":index, "frameMs":ms}));
                }
            }
        }
        println!("PREVIEW_FRAMES {}", Value::Array(samples));
    })
    .unwrap();
}
