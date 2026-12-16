use redcode_client::computer_use::{
    Binding, CAPABILITY, DRIVERS, Device, Filter, Operation, timeline,
};
use serde_json::{Value, json};

fn snapshot(enabled: bool) -> Value {
    json!({"host":{"name":"station","platform":"win32"},"tools":[{"id":"computer-use",
        "installed":true,"supported":true,"package":"test@1","command":["sample"],
        "settings":{"enabled":enabled,"command":["sample"],"timeout":30000}}]})
}
#[test]
fn enabled_is_distinct_from_a_run_grant() {
    let data = snapshot(false);
    let host = Device::read(&data).unwrap();
    assert!(!host.ready());
    let (route, payload) = host.prepare(&data, &Operation::Enable(true)).unwrap();
    assert_eq!(route, "/api/agent-tools/config");
    assert_eq!(
        payload.unwrap()["settings"],
        json!({"enabled":true,"command":["sample"],"timeout":30000})
    );
    assert!(
        host.prepare(&data, &Operation::Launch("codex", "D:/project".into()))
            .is_err()
    );
    assert!(
        host.prepare(&snapshot(true), &Operation::Enable(true))
            .is_err()
    );
}
#[test]
fn verify_the_current_device_on_every_launch() {
    let data = snapshot(true);
    let host = Device::read(&data).unwrap();
    for driver in DRIVERS {
        let launch = Operation::Launch(driver, "D:/project".into());
        let (path, body) = host.prepare(&data, &launch).unwrap();
        assert_eq!(path, "/api/harness/runs");
        let payload = body.unwrap();
        assert_eq!(
            payload["computerUse"],
            json!({"hostID":"station","capabilityID":CAPABILITY})
        );
        assert_eq!(payload["driver"], driver);
        assert_eq!(payload["permissionMode"], "default");
        let mut changed = data.clone();
        changed["host"]["name"] = json!("other");
        assert!(host.prepare(&changed, &launch).is_err());
    }
    for dir in ["", "relative", "D:relative", "/a\nb"] {
        assert!(
            host.prepare(&data, &Operation::Launch("codex", dir.into()))
                .is_err()
        );
    }
}
#[test]
fn revoke_requires_the_same_run_and_a_removed_binding() {
    let mut row = json!({"id":"r1","computerUse":{"hostID":"station","capabilityID":CAPABILITY}});
    let grant = Binding::read(&row).unwrap();
    assert_eq!(grant.path(), "/api/harness/runs/r1/computer-use");
    assert!(!grant.revoked(&row));
    assert!(!grant.revoked(&json!({"id":"r2"})));
    assert!(grant.revoked(&json!({"id":"r1"})));
    row["id"] = json!("../r1");
    assert!(Binding::read(&row).is_none());
}
#[test]
fn timeline_filters_latest_status_without_leaking_call_payload() {
    let data = json!({"events":[
        {"cursor":1,"tool":{"id":"one","name":"cua_repl.js","status":"running"}},
        {"cursor":2,"tool":{"id":"two","name":"browser_open","status":"running"}},
        {"cursor":3,"tool":{"id":"one","name":"computer_use_observe","status":"succeeded","output":"secret"}},
        {"cursor":4,"tool":{"id":"three","name":"unrecognized","status":"stopped"}}
    ]});
    let events = timeline(&data, Filter::All);
    assert_eq!(events.len(), 3);
    assert_eq!(events[1].title, "Observe screen");
    assert_eq!(events[1].status, "Completed");
    assert!(events.iter().all(|e| !e.title.contains("secret")));
    assert_eq!(timeline(&data, Filter::Active)[0].surface, "Browser");
    assert_eq!(timeline(&data, Filter::Issues)[0].cursor, 4);
}

#[test]
fn live_calls_keep_run_identity_and_reject_a_mismatched_scope() {
    use redcode_client::computer_use::{revision, watch_path};
    let cursor = "1a".repeat(32);
    let data = json!({"cursor":cursor,"events":[
        {"runID":"r1","driver":"codex","cursor":41,"tool":{"id":"1","name":"computer_use_observe","status":"running"}},
        {"runID":"r2","driver":"claude","cursor":42,"tool":{"id":"1","name":"browser_open","status":"failed"}}
    ]});
    assert_eq!(revision(&data, None), Some(cursor.as_str()));
    assert!(revision(&data, Some("r1")).is_none());
    assert!(watch_path(Some("r1&runID=r2"), "").is_none());
    assert!(watch_path(None, "&extra").is_none());
    assert_eq!(
        watch_path(Some("r2"), &cursor).unwrap(),
        format!("/api/harness/tool-activity?cursor={cursor}&runID=r2")
    );
    let events = timeline(&data, Filter::All);
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].run, "r2");
    assert_eq!(events[1].driver, "codex");
    assert_eq!(timeline(&data, Filter::Active)[0].run, "r1");
    assert_eq!(events[0].metadata(true), "Browser · claude · r2 · #42");
    assert_eq!(events[0].metadata(false), "Browser · #42");
    assert_eq!(
        Operation::Launch("codex", "D:/example".into()).approval_title(),
        "Allow screen and input access?"
    );
}
