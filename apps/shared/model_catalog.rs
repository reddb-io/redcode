//! Safe, compact account discovery details for the two native clients.
// Never display raw response bodies, provider instructions, keys or headers.
use serde_json::Value;

pub fn inventory(
    status: &str,
    http: Option<u64>,
    code: Option<&str>,
    request: Option<&str>,
    count: usize,
) -> String {
    let plural = if count == 1 { "model" } else { "models" };
    let mut message = match status {
        "loading" => format!("Discovering models… · {count} {plural}"),
        "stale" | "error" if count > 0 => format!("Using {count} cached {plural}"),
        "stale" | "error" => "Model discovery failed".to_string(),
        _ => return format!("{count} {plural} available"),
    };
    if let Some(n) = http.filter(|n| (100..=599).contains(n)) {
        message.push_str(&format!(" · HTTP {n}"));
    }
    for id in [code, request].into_iter().flatten() {
        if !id.is_empty()
            && id.len() <= 72
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            message.push_str(" · ");
            message.push_str(id);
        }
    }
    message
}

pub fn describe(data: &Value, count: usize) -> String {
    inventory(
        data["status"].as_str().unwrap_or(""),
        data["httpStatus"].as_u64(),
        data["code"].as_str(),
        data["requestID"].as_str(),
        count,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cache_error_is_distinct_from_verified_generation() {
        let info = serde_json::json!({"status":"stale","httpStatus":403,"code":"not_eligible","requestID":"req_12","message":"Bearer private"});
        assert_eq!(
            describe(&info, 1),
            "Using 1 cached model · HTTP 403 · not_eligible · req_12"
        );
        assert_eq!(
            describe(&serde_json::json!({"status":"ready"}), 28),
            "28 models available"
        );
        assert_eq!(
            describe(
                &serde_json::json!({"status":"error","requestID":"not a valid identifier"}),
                0
            ),
            "Model discovery failed"
        );
    }
}
