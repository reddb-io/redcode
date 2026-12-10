//! 1:1 port of `packages/app/src/session/session-model-helpers.ts`.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectiveModel {
    pub provider_id: String,
    pub model_id: String,
    pub variant: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptModelMirror {
    pub provider_id: String,
    pub model_id: String,
    pub variant: Option<String>,
}

pub fn sync_prompt_model(
    effective: Option<&EffectiveModel>,
    current: Option<&PromptModelMirror>,
    mut set: impl FnMut(PromptModelMirror),
) {
    let Some(model) = effective else {
        return;
    };
    let next = PromptModelMirror {
        provider_id: model.provider_id.clone(),
        model_id: model.model_id.clone(),
        variant: model.variant.clone(),
    };
    if current == Some(&next) {
        return;
    }
    set(next);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn syncs_effective_model_to_prompt_mirror_only_when_changed() {
        let sonnet = EffectiveModel {
            provider_id: "anthropic".to_string(),
            model_id: "claude-sonnet-4".to_string(),
            variant: Some("high".to_string()),
        };
        let sonnet_mirror = PromptModelMirror {
            provider_id: "anthropic".to_string(),
            model_id: "claude-sonnet-4".to_string(),
            variant: Some("high".to_string()),
        };

        let mut writes = Vec::new();
        sync_prompt_model(Some(&sonnet), None, |m| writes.push(m));
        assert_eq!(writes, vec![sonnet_mirror.clone()]);

        let mut unchanged_writes = Vec::new();
        sync_prompt_model(Some(&sonnet), Some(&sonnet_mirror), |m| {
            unchanged_writes.push(m);
        });
        assert!(unchanged_writes.is_empty());

        let gpt = EffectiveModel {
            provider_id: "openai".to_string(),
            model_id: "gpt".to_string(),
            variant: None,
        };
        let mut replace_writes = Vec::new();
        sync_prompt_model(Some(&gpt), Some(&sonnet_mirror), |m| replace_writes.push(m));
        assert_eq!(
            replace_writes,
            vec![PromptModelMirror {
                provider_id: "openai".to_string(),
                model_id: "gpt".to_string(),
                variant: None,
            }]
        );
    }
}
