//! 1:1 port of `packages/app/src/runtime/server/global-sync/utils.ts`.

use crate::runtime::server::types::{
    Agent, AgentMode, AgentModelRef, AgentPermissionRule, Model, ModelApi, ModelCacheCost,
    ModelCapabilities, ModelCost, ModelInterleaved, ModelLimit, ModelModalities, ModelStatus,
    PermissionAction, Project, ProjectTime, Provider, ProviderListResponse, ProviderSource,
    WorktreeDirectory,
};
pub use crate::workspaces::path_key::{PathKey as DirectoryKey, path_key as directory_key};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::BTreeMap;

pub fn cmp(a: &str, b: &str) -> i8 {
    match a.cmp(b) {
        Ordering::Less => -1,
        Ordering::Greater => 1,
        Ordering::Equal => 0,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RawAgentRequest {
    #[serde(default)]
    pub settings: BTreeMap<String, Value>,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default)]
    pub body: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawAgentPermission {
    pub action: String,
    pub resource: String,
    pub effect: PermissionAction,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawAgentModel {
    pub id: String,
    #[serde(rename = "providerID")]
    pub provider_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RawAgentInfo {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub mode: AgentMode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<RawAgentModel>,
    pub request: RawAgentRequest,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    #[serde(default)]
    pub permissions: Vec<RawAgentPermission>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steps: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AgentListInput {
    Raw(Vec<RawAgentInfo>),
    Normalized(Vec<Agent>),
}

pub fn normalize_agent_list(input: AgentListInput) -> Vec<Agent> {
    match input {
        AgentListInput::Normalized(agents) => agents,
        AgentListInput::Raw(raw) => raw
            .into_iter()
            .map(|agent| {
                let temperature = agent
                    .request
                    .settings
                    .get("temperature")
                    .and_then(Value::as_f64);
                let top_p = agent.request.settings.get("topP").and_then(Value::as_f64);
                let variant = agent.model.as_ref().and_then(|m| m.variant.clone());
                let model = agent.model.map(|m| AgentModelRef {
                    provider_id: m.provider_id,
                    model_id: m.id,
                });
                Agent {
                    name: agent.id,
                    description: agent.description,
                    mode: agent.mode,
                    native: None,
                    hidden: agent.hidden,
                    temperature,
                    top_p,
                    color: agent.color,
                    permission: agent
                        .permissions
                        .into_iter()
                        .map(|rule| AgentPermissionRule {
                            permission: rule.action,
                            pattern: rule.resource,
                            action: rule.effect,
                        })
                        .collect(),
                    model,
                    variant,
                    prompt: agent.system,
                    options: agent.request.settings,
                    steps: agent.steps,
                }
            })
            .collect(),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RawProviderInfo {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub canonical: Option<String>,
    #[serde(rename = "integrationID", skip_serializing_if = "Option::is_none")]
    pub integration_id: Option<String>,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<BTreeMap<String, Value>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawModelCapabilities {
    pub tools: bool,
    #[serde(default)]
    pub input: Vec<String>,
    #[serde(default)]
    pub output: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RawModelVariant {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<BTreeMap<String, Value>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RawModelCost {
    pub input: f64,
    pub output: f64,
    pub cache: ModelCacheCost,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tier: Option<Value>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RawModelTime {
    pub released: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RawModelInfo {
    pub id: String,
    #[serde(rename = "modelID")]
    pub model_id: String,
    #[serde(rename = "providerID")]
    pub provider_id: String,
    #[serde(rename = "pinOf", skip_serializing_if = "Option::is_none")]
    pub pin_of: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offers: Option<Vec<Value>>,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub family: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    pub capabilities: RawModelCapabilities,
    #[serde(default)]
    pub variants: Vec<RawModelVariant>,
    pub time: RawModelTime,
    #[serde(default)]
    pub cost: Vec<RawModelCost>,
    pub status: ModelStatus,
    #[serde(default)]
    pub enabled: bool,
    pub limit: ModelLimit,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<BTreeMap<String, Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headers: Option<BTreeMap<String, String>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ProviderListInput {
    Raw(Vec<RawProviderInfo>),
    Normalized(ProviderListResponse),
}

fn format_iso_date_utc(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let days = secs.div_euclid(86_400);
    // Howard Hinnant civil-from-days algorithm (matches JS Date.toISOString().slice(0, 10)).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}")
}

pub fn normalize_provider_list(
    input: ProviderListInput,
    catalog: Option<&[RawModelInfo]>,
) -> ProviderListResponse {
    let providers = match input {
        ProviderListInput::Normalized(resp) => return resp,
        ProviderListInput::Raw(list) => list,
    };

    let mut all: BTreeMap<String, Provider> = BTreeMap::new();
    for provider in &providers {
        all.insert(
            provider.id.clone(),
            Provider {
                id: provider.id.clone(),
                canonical: provider.canonical.clone(),
                integration_id: provider.integration_id.clone(),
                name: provider.name.clone(),
                source: ProviderSource::Custom,
                env: Vec::new(),
                key: None,
                options: provider.settings.clone().unwrap_or_default(),
                models: BTreeMap::new(),
            },
        );
    }

    let models = catalog.unwrap_or(&[]);
    for model in models {
        if model.status == ModelStatus::Deprecated {
            continue;
        }
        let Some(provider) = all.get_mut(&model.provider_id) else {
            continue;
        };
        let cost = model
            .cost
            .iter()
            .find(|item| item.tier.is_none())
            .or_else(|| model.cost.first());
        let has_in = |k: &str| model.capabilities.input.iter().any(|item| item == k);
        let has_out = |k: &str| model.capabilities.output.iter().any(|item| item == k);

        let variants: BTreeMap<String, BTreeMap<String, Value>> = model
            .variants
            .iter()
            .map(|variant| (variant.id.clone(), variant.settings.clone().unwrap_or_default()))
            .collect();

        provider.models.insert(
            model.id.clone(),
            Model {
                id: model.id.clone(),
                provider_id: model.provider_id.clone(),
                pin_of: model.pin_of.clone().filter(|s| !s.is_empty()),
                offers: model.offers.clone().filter(|o| !o.is_empty()),
                api: ModelApi {
                    id: model.model_id.clone(),
                    url: String::new(),
                    npm: model
                        .package
                        .clone()
                        .unwrap_or_else(|| provider.id.clone()),
                },
                name: model.name.clone(),
                family: model.family.clone(),
                capabilities: ModelCapabilities {
                    temperature: false,
                    reasoning: false,
                    attachment: model.capabilities.input.iter().any(|item| item != "text"),
                    toolcall: model.capabilities.tools,
                    input: ModelModalities {
                        text: has_in("text"),
                        audio: has_in("audio"),
                        image: has_in("image"),
                        video: has_in("video"),
                        pdf: has_in("pdf"),
                    },
                    output: ModelModalities {
                        text: has_out("text"),
                        audio: has_out("audio"),
                        image: has_out("image"),
                        video: has_out("video"),
                        pdf: has_out("pdf"),
                    },
                    interleaved: ModelInterleaved::Flag(false),
                },
                cost: ModelCost {
                    input: cost.map_or(0.0, |c| c.input),
                    output: cost.map_or(0.0, |c| c.output),
                    cache: ModelCacheCost {
                        read: cost.map_or(0.0, |c| c.cache.read),
                        write: cost.map_or(0.0, |c| c.cache.write),
                    },
                    tiers: None,
                    experimental_over_200k: None,
                },
                limit: model.limit.clone(),
                status: model.status,
                options: model.settings.clone().unwrap_or_default(),
                headers: model.headers.clone().unwrap_or_default(),
                release_date: format_iso_date_utc(model.time.released),
                variants: Some(variants),
            },
        );
    }

    let connected: Vec<String> = providers.iter().map(|p| p.id.clone()).collect();
    let mut default = BTreeMap::new();
    for provider in &providers {
        if let Some(model) = models
            .iter()
            .find(|item| item.provider_id == provider.id && item.status != ModelStatus::Deprecated)
        {
            default.insert(provider.id.clone(), model.id.clone());
        }
    }

    ProviderListResponse {
        all,
        connected,
        default,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CurrentProject {
    pub id: String,
    pub canonical: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vcs: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default)]
    pub sandboxes: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<ProjectTime>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ProjectInfoInput {
    Project(Project),
    Current(CurrentProject),
}

pub fn normalize_project_info(project: ProjectInfoInput) -> Project {
    match project {
        ProjectInfoInput::Project(project) => project,
        ProjectInfoInput::Current(current) => Project {
            id: current.id,
            worktree: current.canonical.clone(),
            worktrees: vec![WorktreeDirectory {
                directory: current.canonical,
                branch: None,
            }],
            vcs: current.vcs,
            name: current.name,
            sandboxes: current.sandboxes,
            time: current.time,
            extra: current.extra,
        },
    }
}

pub fn update_project_info(project: &Project, update: CurrentProject) -> Project {
    let mut extra = project.extra.clone();
    extra.extend(update.extra);
    Project {
        id: update.id,
        worktree: update.canonical,
        worktrees: project.worktrees.clone(),
        vcs: update.vcs.or_else(|| project.vcs.clone()),
        name: update.name.or_else(|| project.name.clone()),
        sandboxes: update.sandboxes,
        time: update.time.or_else(|| project.time.clone()),
        extra,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn adapts_current_agents_to_the_app_agent_shape() {
        let mut settings = BTreeMap::new();
        settings.insert("temperature".into(), json!(0.2));
        settings.insert("topP".into(), json!(0.9));

        let result = normalize_agent_list(AgentListInput::Raw(vec![RawAgentInfo {
            id: "build".into(),
            name: Some("Build".into()),
            description: None,
            mode: AgentMode::Primary,
            hidden: Some(false),
            color: Some("primary".into()),
            model: Some(RawAgentModel {
                id: "gpt-5".into(),
                provider_id: "openai".into(),
                variant: Some("high".into()),
            }),
            request: RawAgentRequest {
                settings: settings.clone(),
                headers: BTreeMap::new(),
                body: BTreeMap::new(),
            },
            system: Some("Build software".into()),
            permissions: vec![RawAgentPermission {
                action: "read".into(),
                resource: "*".into(),
                effect: PermissionAction::Allow,
            }],
            steps: None,
        }]));

        assert_eq!(
            result,
            vec![Agent {
                name: "build".into(),
                description: None,
                mode: AgentMode::Primary,
                native: None,
                hidden: Some(false),
                temperature: Some(0.2),
                top_p: Some(0.9),
                color: Some("primary".into()),
                permission: vec![AgentPermissionRule {
                    permission: "read".into(),
                    pattern: "*".into(),
                    action: PermissionAction::Allow,
                }],
                model: Some(AgentModelRef {
                    provider_id: "openai".into(),
                    model_id: "gpt-5".into(),
                }),
                variant: Some("high".into()),
                prompt: Some("Build software".into()),
                options: settings,
                steps: None,
            }]
        );
    }

    #[test]
    fn groups_current_models_into_the_app_provider_catalog() {
        let result = normalize_provider_list(
            ProviderListInput::Raw(vec![RawProviderInfo {
                id: "openai".into(),
                name: "OpenAI".into(),
                package: Some("@ai-sdk/openai".into()),
                ..Default::default()
            }]),
            Some(&[
                RawModelInfo {
                    id: "gpt-5".into(),
                    model_id: "gpt-5".into(),
                    provider_id: "openai".into(),
                    name: "GPT-5".into(),
                    capabilities: RawModelCapabilities {
                        tools: true,
                        input: vec!["text".into(), "image".into()],
                        output: vec!["text".into()],
                    },
                    variants: vec![RawModelVariant {
                        id: "high".into(),
                        settings: None,
                    }],
                    time: RawModelTime { released: 1 },
                    cost: vec![RawModelCost {
                        input: 1.0,
                        output: 2.0,
                        cache: ModelCacheCost {
                            read: 0.1,
                            write: 0.2,
                        },
                        tier: None,
                    }],
                    status: ModelStatus::Active,
                    enabled: true,
                    limit: ModelLimit {
                        context: 128_000.0,
                        input: None,
                        output: 8_192.0,
                    },
                    ..Default::default()
                },
                RawModelInfo {
                    id: "gpt-old".into(),
                    model_id: "gpt-old".into(),
                    provider_id: "openai".into(),
                    name: "GPT Old".into(),
                    capabilities: RawModelCapabilities {
                        tools: false,
                        input: vec!["text".into()],
                        output: vec!["text".into()],
                    },
                    variants: Vec::new(),
                    time: RawModelTime { released: 0 },
                    cost: Vec::new(),
                    status: ModelStatus::Deprecated,
                    enabled: true,
                    limit: ModelLimit {
                        context: 1.0,
                        input: None,
                        output: 1.0,
                    },
                    ..Default::default()
                },
            ]),
        );

        assert_eq!(result.connected, vec!["openai".to_string()]);
        assert_eq!(
            result.default,
            BTreeMap::from([("openai".to_string(), "gpt-5".to_string())])
        );
        let openai = result.all.get("openai").unwrap();
        assert!(!openai.models.contains_key("gpt-old"));
        let gpt5 = openai.models.get("gpt-5").unwrap();
        assert_eq!(gpt5.id, "gpt-5");
        assert_eq!(gpt5.provider_id, "openai");
        assert!(gpt5.capabilities.toolcall);
        assert!(gpt5.capabilities.attachment);
        assert_eq!(gpt5.cost.input, 1.0);
        assert_eq!(gpt5.cost.output, 2.0);
        assert_eq!(
            gpt5.variants,
            Some(BTreeMap::from([("high".to_string(), BTreeMap::new())]))
        );
        assert_eq!(gpt5.release_date, "1970-01-01");
    }

    #[test]
    fn keeps_the_project_vcs_backend() {
        let base = CurrentProject {
            id: "prj".into(),
            canonical: "/repo".into(),
            time: Some(ProjectTime {
                created: 1.0,
                updated: 1.0,
                active: Some(1.0),
                initialized: None,
            }),
            sandboxes: Vec::new(),
            ..Default::default()
        };
        let mut git = base.clone();
        git.vcs = Some("git".into());
        let mut hg = base.clone();
        hg.vcs = Some("hg".into());

        assert_eq!(
            normalize_project_info(ProjectInfoInput::Current(git)).vcs.as_deref(),
            Some("git")
        );
        assert_eq!(
            normalize_project_info(ProjectInfoInput::Current(hg)).vcs.as_deref(),
            Some("hg")
        );
        assert_eq!(
            normalize_project_info(ProjectInfoInput::Current(base)).vcs,
            None
        );
    }

    #[test]
    fn directory_key_normalizes_paths() {
        let cases = [
            (r"C:\Repos\sst\opencode", "C:/Repos/sst/opencode"),
            ("C:/Repos/sst/opencode", "C:/Repos/sst/opencode"),
            (r"/tmp/foo\bar", r"/tmp/foo\bar"),
            ("C:/Repos/sst/opencode/", "C:/Repos/sst/opencode"),
            ("C:/", "C:/"),
            ("/", "/"),
        ];
        for (input, expected) in cases {
            assert_eq!(directory_key(input).as_str(), expected);
        }
    }
}
