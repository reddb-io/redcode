//! Opt-in acceptance against the disposable Docker/K3s worker lab.
//! Point REDCODE_WORKSPACE_LAB_PORT at its loopback forward and supply the
//! test-only coordinator password on stdin. Never use a personal checkout.
use redcode_client::{
    Endpoint, RedcodeClient,
    agents_workspace::{Recipe, controls, starts},
};
use serde_json::json;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[tokio::test]
#[ignore = "requires an isolated Redcode worker lab with a registered lightworker"]
async fn native_workspace_round_trip() {
    let port = std::env::var("REDCODE_WORKSPACE_LAB_PORT")
        .unwrap()
        .parse::<u16>()
        .unwrap();
    let mut password = String::new();
    std::io::stdin().read_line(&mut password).unwrap();
    assert!(!password.trim().is_empty());
    let client = RedcodeClient::new(Endpoint::new(
        format!("http://127.0.0.1:{port}"),
        Some(password.trim().into()),
    ));
    let worker = Some("lightworker");
    let snapshot = client.list_workers().await.unwrap();
    assert!(
        snapshot
            .workers
            .iter()
            .any(|w| Some(w.worker.id()) == worker && w.connection == "online")
    );
    let dir = "/lab/checkout";
    let (project, root) = client.worktree_project(dir).await.unwrap();
    assert_eq!(root, dir);
    let tag = format!(
        "desktop-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis()
    );
    let draft = Recipe::new(dir);
    let mut input = [
        tag.as_str(),
        "Native lab",
        "compose.yaml",
        "",
        "true",
        "true",
        "test -f README.md",
        "60",
        "",
    ];
    let created = client
        .save_project_environments_recipes(dir, draft.save(&input).unwrap())
        .await
        .unwrap();
    let edit = Recipe::edit(dir, &created).unwrap();
    input[1] = "Updated lab";
    let updated = client
        .save_project_environments_recipes(dir, edit.save(&input).unwrap())
        .await
        .unwrap();
    assert_eq!(updated["revision"], 2);
    assert!(
        client
            .save_project_environments_recipes(dir, edit.save(&input).unwrap())
            .await
            .is_err()
    );
    client
        .run_project_environment(
            dir,
            json!({"revision":2,"recipeID":tag,"requestID":tag,"action":"validate"}),
        )
        .await
        .unwrap();
    let mut validated = false;
    for _ in 0..30 {
        let data = client.list_project_environments_for(dir).await.unwrap();
        if data["environments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["recipeID"] == tag && e["validatedAt"].is_string())
        {
            validated = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    assert!(validated);

    let new = client
        .create_worktree_for_project(&project, Some(&tag), None)
        .await
        .unwrap();
    let path = new["directory"].as_str().unwrap();
    let review = client
        .inspect_worktree(&project, path, &root)
        .await
        .unwrap();
    assert_eq!(review["managed"], true);
    assert_eq!(review["dirty"], false);
    let head = review["head"].as_str().unwrap();
    let archive = client.archive_worktree(&project, path, head).await.unwrap();
    let archives = client.worktree_archives(&project).await.unwrap();
    let record = archives
        .iter()
        .find(|a| a["reference"] == archive["reference"])
        .unwrap();
    let restored = client
        .restore_worktree(&project, &root, record)
        .await
        .unwrap();
    let restored_path = restored["directory"].as_str().unwrap();
    let inspected = client
        .inspect_worktree(&project, restored_path, &root)
        .await
        .unwrap();
    assert_eq!(inspected["head"], head);
    client
        .remove_worktree_for_project(&project, restored_path, false)
        .await
        .unwrap();

    let (memory, previous) = client.execution_memory(worker).await;
    assert!(memory.unwrap()["entries"].is_array());
    let previous = previous.unwrap();
    let sample = starts(worker, None)
        .into_iter()
        .find(|c| c.label == "Samples")
        .unwrap();
    client.capture_action(sample, "samples").await.unwrap();
    for _ in 0..45 {
        let (_, now) = client.execution_memory(worker).await;
        if let Some(c) = now.unwrap().iter().find(|c| {
            c["kind"] == "samples"
                && c["state"] == "completed"
                && !previous.iter().any(|o| o["id"] == c["id"])
        }) {
            assert!(c["size"].as_u64().unwrap() > 0);
            let (_, local) = client.execution_memory(None).await;
            assert!(local.unwrap().iter().all(|r| r["id"] != c["id"]));
            let delete = controls(worker, c)
                .into_iter()
                .find(|op| op.label == "Delete")
                .unwrap();
            client.capture_action(delete, "samples").await.unwrap();
            return;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    panic!("Worker did not complete the sample");
}
