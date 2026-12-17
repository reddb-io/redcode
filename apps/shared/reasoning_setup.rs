//! Common Redcode intelligence contract. Only a user's explicit selection
//! may trigger discovery or a network probe. Preserve server-owned settings.
use serde_json::{Value, json};

pub fn connections(status: &Value) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    let saved = &status["settings"]["evaluator"];
    if saved["model"].is_string() {
        out.push((
            format!(
                "Saved · {}",
                saved["transport"].as_str().unwrap_or_default()
            ),
            saved.clone(),
        ));
    }
    for entry in status["evaluators"].as_array().into_iter().flatten() {
        let v = &entry["evaluator"];
        if entry["configured"] != true || !v["transport"].is_string() || !v["baseURL"].is_string() {
            continue;
        }
        if out.iter().any(|(_, c)| {
            ["transport", "credentialID", "baseURL"]
                .iter()
                .all(|key| c[*key] == v[*key])
        }) {
            continue;
        }
        out.push((
            entry["name"].as_str().unwrap_or("Connection").to_owned(),
            v.clone(),
        ))
    }
    out
}

pub fn options(connection: &Value, response: &Value) -> Vec<(String, Value)> {
    response["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|model| {
            let id = model["id"].as_str().filter(|s| !s.is_empty())?;
            let name = model["name"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(id);
            let mut candidate = connection.clone();
            candidate["model"] = json!(id);
            if model["endpoint"].is_string() {
                candidate["endpoint"] = model["endpoint"].clone()
            }
            Some((
                if id == name {
                    id.into()
                } else {
                    format!("{name} · {id}")
                },
                candidate,
            ))
        })
        .collect()
}

pub fn verified_save(
    settings: &Value,
    evaluator: &Value,
    check: &Value,
    principal: Option<&Value>,
) -> Option<Value> {
    if check["ok"] != true
        || !settings["enabled"].is_boolean()
        || !settings["onboarding"].is_string()
        || !evaluator["model"].is_string()
    {
        return None;
    }
    let mut next = settings.clone();
    if let Some(model) = principal {
        for key in ["providerID", "id"] {
            model[key].as_str().filter(|v| !v.trim().is_empty())?;
        }
        next["enabled"] = json!(true);
        if settings["enabled"] != true {
            next["reasoning"] = json!("single");
        }
        next["onboarding"] = json!("completed");
        next["principal"] = model.clone();
    }
    next["evaluator"] = evaluator.clone();
    if check["endpoint"].is_string() {
        next["evaluator"]["endpoint"] = check["endpoint"].clone()
    }
    Some(json!({"settings":next}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selected_account_and_endpoint_survive_explicit_discovery_only() {
        let status = json!({"settings":{"enabled":true,"onboarding":"completed","principal":{"id":"p"}},"evaluators":[
            {"name":"A","configured":false,"evaluator":{"transport":"openrouter","baseURL":"https://example.invalid"}},
            {"name":"B","configured":true,"evaluator":{"transport":"openrouter","baseURL":"https://example.invalid","credentialID":"B"}}]});
        let c = connections(&status);
        assert_eq!(c.len(), 1);
        let opts = options(
            &c[0].1,
            &json!({"models":[{"id":"test","endpoint":"decisions"}]}),
        );
        let candidate = &opts[0].1;
        assert!(
            verified_save(&status["settings"], candidate, &json!({"ok":false}), None).is_none()
        );
        let saved =
            verified_save(&status["settings"], candidate, &json!({"ok":true}), None).unwrap();
        assert_eq!(saved["settings"]["evaluator"]["credentialID"], "B");
        assert_eq!(saved["settings"]["evaluator"]["endpoint"], "decisions");
        assert_eq!(saved["settings"]["principal"]["id"], "p");
        let start = json!({"enabled":false,"onboarding":"pending"});
        let principal = json!({"providerID":"fixture","id":"writer"});
        let enabled =
            verified_save(&start, candidate, &json!({"ok":true}), Some(&principal)).unwrap();
        assert_eq!(enabled["settings"]["enabled"], true);
        assert_eq!(enabled["settings"]["reasoning"], "single");
        assert_eq!(enabled["settings"]["principal"], principal);
        assert_eq!(
            verified_save(&start, candidate, &json!({"ok":true}), None).unwrap()["settings"]["enabled"],
            false
        );
    }
}
