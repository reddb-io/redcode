//! M2 — Power Composer: `/` slash command autocomplete, `@` file/agent/skill mentions,
//! prompt history navigation, attachments, delivery queue/steer bar, and `/goal` control panel.

use redcode_client::{AgentInfo, CommandInfo, FsEntry, PromptAttachment, SkillInfo};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ComposerPopup {
    SlashCommands { query: String },
    Mentions { query: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MentionCandidate {
    pub kind: &'static str,
    pub label: String,
    pub insert_text: String,
    pub detail: String,
}

/// Detects an active `/` command or `@` mention trigger at the end of the composer draft.
pub fn detect_composer_popup(draft: &str) -> Option<ComposerPopup> {
    let trimmed_start = draft.trim_start();
    if let Some(rest) = trimmed_start.strip_prefix('/')
        && !rest.contains(char::is_whitespace)
    {
        return Some(ComposerPopup::SlashCommands {
            query: rest.to_lowercase(),
        });
    }
    let last_token = draft.rsplit(char::is_whitespace).next().unwrap_or("");
    if let Some(query) = last_token.strip_prefix('@') {
        return Some(ComposerPopup::Mentions {
            query: query.to_lowercase(),
        });
    }
    None
}

/// Replaces the trailing `@query` token in `draft` with the chosen mention token.
pub fn apply_mention_completion(draft: &str, replacement: &str) -> String {
    if let Some(idx) = draft.rfind('@') {
        let prefix = &draft[..idx];
        format!("{prefix}@{replacement} ")
    } else {
        format!("{draft} @{replacement} ")
    }
}

/// Parses a `/command args...` submission if the prompt starts with `/`.
pub fn parse_slash_submission(text: &str) -> Option<(String, String)> {
    let trimmed = text.trim();
    let rest = trimmed.strip_prefix('/')?;
    if rest.is_empty() {
        return None;
    }
    let mut parts = rest.splitn(2, char::is_whitespace);
    let name = parts.next()?.trim();
    if name.is_empty() {
        return None;
    }
    let args = parts.next().map(str::trim).unwrap_or("").to_owned();
    Some((name.to_owned(), args))
}

/// Returns built-in + server-registered slash commands matching `query`.
pub fn filter_slash_commands(commands: &[CommandInfo], query: &str) -> Vec<CommandInfo> {
    let mut merged: Vec<CommandInfo> = vec![
        CommandInfo {
            name: "goal".into(),
            description: Some("Open autonomous /goal runner for this session".into()),
            template: None,
            agent: None,
            subtask: None,
        },
        CommandInfo {
            name: "compact".into(),
            description: Some("Compact conversation context window".into()),
            template: None,
            agent: None,
            subtask: None,
        },
        CommandInfo {
            name: "fork".into(),
            description: Some("Fork this session into a new tab".into()),
            template: None,
            agent: None,
            subtask: None,
        },
        CommandInfo {
            name: "review".into(),
            description: Some("Start an autonomous read-only PR review".into()),
            template: None,
            agent: Some("review".into()),
            subtask: None,
        },
    ];
    for cmd in commands {
        if !merged.iter().any(|c| c.name == cmd.name) {
            merged.push(cmd.clone());
        }
    }
    let needle = query.trim().to_lowercase();
    merged
        .into_iter()
        .filter(|c| {
            needle.is_empty()
                || c.name.to_lowercase().contains(&needle)
                || c.description
                    .as_deref()
                    .unwrap_or_default()
                    .to_lowercase()
                    .contains(&needle)
        })
        .take(10)
        .collect()
}

/// Builds ranked `@` mention suggestions from project files, agents, and skills.
pub fn filter_mentions(
    query: &str,
    files: &[FsEntry],
    agents: &[AgentInfo],
    skills: &[SkillInfo],
) -> Vec<MentionCandidate> {
    let needle = query.trim().to_lowercase();
    let mut out = Vec::new();

    for agent in agents.iter().filter(|a| !a.hidden) {
        if needle.is_empty()
            || agent.id.to_lowercase().contains(&needle)
            || agent.name.to_lowercase().contains(&needle)
        {
            out.push(MentionCandidate {
                kind: "agent",
                label: agent.name.clone(),
                insert_text: agent.id.clone(),
                detail: agent
                    .description
                    .clone()
                    .unwrap_or_else(|| "Agent".to_owned()),
            });
        }
    }

    for skill in skills {
        if needle.is_empty()
            || skill.name.to_lowercase().contains(&needle)
            || skill.id.to_lowercase().contains(&needle)
        {
            out.push(MentionCandidate {
                kind: "skill",
                label: skill.name.clone(),
                insert_text: skill.name.clone(),
                detail: skill
                    .description
                    .clone()
                    .unwrap_or_else(|| "Skill".to_owned()),
            });
        }
    }

    for entry in files {
        if needle.is_empty()
            || entry.path.to_lowercase().contains(&needle)
            || entry.name.to_lowercase().contains(&needle)
        {
            out.push(MentionCandidate {
                kind: if entry.is_dir() { "dir" } else { "file" },
                label: entry.path.clone(),
                insert_text: entry.path.clone(),
                detail: entry.kind.clone(),
            });
        }
    }

    out.truncate(12);
    out
}

/// Infers a MIME type for an attached local file or image.
pub fn attachment_from_path(path: &std::path::Path) -> PromptAttachment {
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "json" => "application/json",
        "md" | "markdown" => "text/markdown",
        "rs" | "ts" | "tsx" | "js" | "py" | "toml" | "yaml" | "yml" | "txt" => "text/plain",
        _ => "application/octet-stream",
    };
    PromptAttachment {
        path: path.display().to_string(),
        name,
        mime: Some(mime.to_owned()),
    }
}

/// Prompt history ring for `↑`/`↓` recall in the composer.
#[derive(Clone, Debug, Default)]
pub struct PromptHistory {
    entries: Vec<String>,
    cursor: Option<usize>,
}

impl PromptHistory {
    pub fn push(&mut self, text: String) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        if self.entries.last().map(String::as_str) != Some(trimmed) {
            self.entries.push(trimmed.to_owned());
            if self.entries.len() > 100 {
                self.entries.remove(0);
            }
        }
        self.cursor = None;
    }

    pub fn previous(&mut self) -> Option<&str> {
        if self.entries.is_empty() {
            return None;
        }
        let next = match self.cursor {
            None => self.entries.len() - 1,
            Some(0) => 0,
            Some(idx) => idx - 1,
        };
        self.cursor = Some(next);
        self.entries.get(next).map(String::as_str)
    }

    pub fn next(&mut self) -> Option<&str> {
        let idx = self.cursor?;
        if idx + 1 >= self.entries.len() {
            self.cursor = None;
            Some("")
        } else {
            self.cursor = Some(idx + 1);
            self.entries.get(idx + 1).map(String::as_str)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_slash_commands_and_at_mentions() {
        assert_eq!(
            detect_composer_popup("/rev"),
            Some(ComposerPopup::SlashCommands {
                query: "rev".into()
            })
        );
        assert_eq!(
            detect_composer_popup("Please check @src/app"),
            Some(ComposerPopup::Mentions {
                query: "src/app".into()
            })
        );
        assert_eq!(
            apply_mention_completion("Fix @app", "apps/desktop-gpui/src/app.rs"),
            "Fix @apps/desktop-gpui/src/app.rs "
        );
        assert_eq!(
            parse_slash_submission("/review --base main"),
            Some(("review".into(), "--base main".into()))
        );
    }

    #[test]
    fn navigates_prompt_history_up_and_down() {
        let mut h = PromptHistory::default();
        h.push("first prompt".into());
        h.push("second prompt".into());
        assert_eq!(h.previous(), Some("second prompt"));
        assert_eq!(h.previous(), Some("first prompt"));
        assert_eq!(h.next(), Some("second prompt"));
        assert_eq!(h.next(), Some(""));
    }
}
