//! Run the desktop action policies without requiring a GPU or an active provider.
#[path = "../../../apps/shared/agent_batch.rs"]
mod agent_batch;
#[path = "../../../apps/desktop-rune/rename.rs"]
mod rename;
use rename::Source;
use serde_json::json;
use std::collections::BTreeMap;

#[test]
fn queue_is_bounded_and_idempotent_after_partial_delivery() {
    assert_eq!(agent_batch::PARALLEL_SENDS, 4);
    for state in ["ready", "running", "waiting"] {
        assert!(agent_batch::eligible(state));
    }
    for state in ["interrupted", "failed", "unknown", "starting"] {
        assert!(!agent_batch::eligible(state));
    }
    let mut batch = agent_batch::Batch::default();
    batch
        .targets
        .extend(["agent-a".into(), "agent-b".into(), "agent-a".into()]);
    assert!(batch.prepare("  ").is_empty());
    let ids = batch.prepare("next");
    assert_eq!(ids.len(), 2);
    assert_ne!(ids[0].1, ids[1].1);
    assert!(batch.prepare("next").is_empty());
    let fail = || BTreeMap::from([("agent-b".into(), "Unavailable".into())]);
    batch.finish(fail());
    assert_eq!(batch.prepare("next"), vec![ids[1].clone()]);
    batch.finish(fail());
    assert_ne!(batch.prepare("changed")[0].1, ids[1].1);
    batch.finish(BTreeMap::new());
    assert!(batch.targets.is_empty());
}

fn file() -> Source {
    let raw = "\u{feff}// 🚀 entry\r\nentry()\r\n";
    Source {
        path: "entry.ts".into(),
        raw: raw.into(),
        text: rename::normalized(raw).unwrap(),
        lines: Some((2, 2)),
    }
}

#[test]
fn search_uses_utf16_columns_and_one_based_lines() {
    let s = file();
    assert_eq!(s.occurrences(""), vec![(2, 0, "entry".into())]);
    assert_eq!(
        s.occurrences("entry"),
        vec![(1, 6, "entry".into()), (2, 0, "entry".into())]
    );
    assert!(rename::normalized("mixed\nendings\r\n").is_none());
}

#[test]
fn rename_retains_each_original_and_fails_as_a_unit() {
    let s = file();
    let mut response = json!({"status":"ready","truncated":false,"edits":[
        {"path":"entry.ts","count":1,"original":s.text,"text":"// 🚀 entry\nrenamed()\n"},
        {"path":"second.ts","count":1,"original":"entry()\r\n","text":"renamed()\n"}
    ]});
    let drafts = rename::preview(&response, &s).unwrap();
    assert_eq!(drafts.len(), 2);
    assert_eq!(drafts[0].path, "entry.ts");
    assert_eq!(drafts[0].original, s.raw);
    assert_eq!(drafts[1].count, 1);
    assert_eq!(
        drafts[0].changes(),
        vec![(2, "entry()".into(), "renamed()".into())]
    );
    for path in [
        "../other.ts",
        "bad\\file",
        "/file",
        "d:/file",
        ".git/config",
        "ENTRY.ts",
        "entry.ts",
    ] {
        response["edits"][1]["path"] = json!(path);
        assert!(rename::preview(&response, &s).is_err());
    }
    response["edits"][1]["path"] = json!("other.ts");
    response["truncated"] = json!(true);
    assert!(rename::preview(&response, &s).is_err());
    response["truncated"] = json!(false);
    response["edits"][0]["original"] = json!("stale()");
    assert!(rename::preview(&response, &s).is_err());
}
