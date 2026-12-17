//! Explicit acceptance on the locally registered service. Never exports credentials.
use redcode_client::{Endpoint, RedcodeClient, discover_local_service};
use serde_json::Value;

#[tokio::test]
#[ignore = "uses the selected provider's real account for one short generation"]
async fn active_provider_check() {
    let (_, registration) = discover_local_service().expect("No running service");
    let client = RedcodeClient::new(Endpoint::from_registration(&registration));
    assert!(client.is_loopback());
    let id = std::env::var("REDCODE_TEST_PROVIDER").expect("Choose one saved integration");
    let dir = std::env::current_dir()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let client = client.for_provider_directory(&dir);
    let _ = client.default_model(&dir).await;
    let info = client.get_integration(&id).await.unwrap_or_else(|e| {
        if let redcode_client::ClientError::Status { status, .. } = e {
            panic!("Integration returned HTTP {status}");
        }
        panic!("No integration response")
    });
    let account = |v: &Value| {
        v["data"]["connections"]
            .as_array()?
            .iter()
            .find(|v| v["type"] == "credential")?["id"]
            .as_str()
            .map(str::to_owned)
    };
    let before = account(&info).expect("No explicitly saved connection");
    let result = client
        .check_integration(&id)
        .await
        .ok()
        .expect("Check unavailable");
    let after = client
        .get_integration(&id)
        .await
        .ok()
        .expect("Read after check");
    assert!(
        account(&after).as_ref() == Some(&before),
        "Active account changed"
    );
    let statuses = result["requests"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| r["status"].as_u64())
        .collect::<Vec<_>>();
    let message = result["message"]
        .as_str()
        .unwrap_or_default()
        .to_lowercase();
    let category = [
        "unsupported authorization",
        "unauthorized",
        "no generation",
        "insufficient",
        "credits",
        "quota",
        "rate limit",
        "expired",
        "not found",
        "timeout",
        "not available",
        "generation checked",
        "invalid",
        "limit",
        "requires",
        "permission",
        "authentication",
        "provider returned error",
    ]
    .into_iter()
    .find(|s| message.contains(s));
    eprintln!("Account preserved. HTTP {statuses:?}. Check category {category:?}");
    assert_eq!(result["ok"], true);
}

#[tokio::test]
#[ignore = "checks an installed agent using its own official client"]
async fn agent_account_check() {
    let (_, registration) = discover_local_service().expect("No running service");
    let client = RedcodeClient::new(Endpoint::from_registration(&registration));
    assert!(client.is_loopback());
    let id = std::env::var("REDCODE_TEST_AGENT").expect("Choose a configured CLI instance");
    let result = client
        .probe_harness(&id)
        .await
        .ok()
        .expect("Agent check unavailable");
    eprintln!(
        "installed={} authenticated={} models={}",
        result["installed"],
        result["authenticated"],
        result["models"].as_array().map_or(0, Vec::len)
    );
    assert_eq!(result["installed"], true);
    assert_eq!(result["authenticated"], true);
}
