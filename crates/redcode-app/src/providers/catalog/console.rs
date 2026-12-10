//! 1:1 port of `packages/app/src/providers/catalog/console.ts`.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConsoleProvider {
    pub id: String,
    pub integration_id: Option<String>,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConsoleProviderGroup {
    pub root: ConsoleProvider,
    pub workspace: String,
    pub prefix: String,
    pub providers: Vec<ConsoleProvider>,
}

pub fn console_provider_group(providers: &[ConsoleProvider]) -> Option<ConsoleProviderGroup> {
    let root = providers
        .iter()
        .find(|p| p.id == "opencode" && p.integration_id.as_deref() == Some("opencode"))?;
    let suffix = " / OpenCode";
    let workspace = root.name.strip_suffix(suffix)?.trim();
    if workspace.is_empty() {
        return None;
    }
    let prefix = format!("{workspace} / ");
    let matching: Vec<ConsoleProvider> = providers
        .iter()
        .filter(|p| p.integration_id.as_deref() == Some("opencode") && p.name.starts_with(&prefix))
        .cloned()
        .collect();

    Some(ConsoleProviderGroup {
        root: root.clone(),
        workspace: workspace.to_string(),
        prefix,
        providers: matching,
    })
}

pub fn console_provider_name<'a>(prefix: &str, name: &'a str) -> &'a str {
    name.strip_prefix(prefix).unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_only_providers_managed_by_the_active_console_workspace() {
        let direct = ConsoleProvider {
            id: "openai".into(),
            integration_id: Some("openai".into()),
            name: "Anomaly / OpenAI".into(),
        };

        let group = console_provider_group(&[
            ConsoleProvider {
                id: "opencode".into(),
                integration_id: Some("opencode".into()),
                name: "Anomaly / OpenCode".into(),
            },
            ConsoleProvider {
                id: "console-openai".into(),
                integration_id: Some("opencode".into()),
                name: "Anomaly / OpenAI".into(),
            },
            ConsoleProvider {
                id: "console-google".into(),
                integration_id: Some("opencode".into()),
                name: "Anomaly / Google".into(),
            },
            direct.clone(),
        ])
        .expect("Expected Console provider group");

        assert_eq!(group.workspace, "Anomaly");
        let ids: Vec<&str> = group.providers.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, vec!["opencode", "console-openai", "console-google"]);
        assert_eq!(
            console_provider_name(&group.prefix, &group.providers[1].name),
            "OpenAI"
        );
        assert!(!group.providers.contains(&direct));
    }
}
