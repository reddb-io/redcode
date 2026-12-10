//! Wave 1 — Complete Power Composer & 5 Writing Modes (`build`, `plan`, `design`, `question`, `creator` + `review`):
//! 5 submodules matching `packages/app/src/composer/`:
//! 1. `editor`: Normal (`›`) vs Shell (`!`) mode, agent border tint via DS `SeriesRole`, per-agent model/variant memory
//! 2. `attachments`: CommentChips (review/file/note), Context Files, Attachments (images/PDF/path)
//! 3. `history`: Separate persisted normal vs shell prompt histories (200 entries each) with draft stash
//! 4. `reasoning`: System 1 / System 2 Dual-Reasoning mode (`default | single | observe | dual`) & evaluation status
//! 5. `suggestions`: `@` 6-group context (`reference`, `skill`, `agent`, `resource`, `recent`, `file`),
//!    `/` 16 client-side builtins + custom server commands + `/queue` prefix, `!` shell trigger.

use redcode_client::{
    AgentInfo, CommandInfo, FsEntry, PromptAttachment, ReferenceInfo, SkillInfo,
};
use reddb_design_system_gpui::SeriesRole;

/// The 5 canonical built-in primary writing modes (`packages/app/src/providers/models/agent.ts:6`)
/// plus `review` (`mode: "all"`).
pub const BUILTIN_WRITING_MODES: [&str; 5] = ["build", "plan", "design", "question", "creator"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ComposerMode {
    #[default]
    Normal,
    Shell,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReasoningMode {
    #[default]
    Default,
    Single,
    Observe,
    Dual,
}

impl ReasoningMode {
    pub const ALL: [Self; 4] = [Self::Default, Self::Single, Self::Observe, Self::Dual];

    pub fn api_value(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Single => "single",
            Self::Observe => "observe",
            Self::Dual => "dual",
        }
    }

    pub fn from_api(value: &str) -> Self {
        match value.trim().to_lowercase().as_str() {
            "single" => Self::Single,
            "observe" => Self::Observe,
            "dual" => Self::Dual,
            _ => Self::Default,
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Default => "Auto",
            Self::Single => "Single",
            Self::Observe => "Observe",
            Self::Dual => "Dual",
        }
    }

    pub fn menu_label(self) -> &'static str {
        match self {
            Self::Default => "Use service default",
            Self::Single => "Single · S2 only",
            Self::Observe => "Observe · S1 records without intervening",
            Self::Dual => "Dual · S1 evaluates S2",
        }
    }
}

/// Maps any writing mode / agent ID to its canonical `@reddb-io/design-system` `SeriesRole`
/// matching `--reddb-color-series-1..6` in `packages/app/src/providers/models/agent.ts`.
pub fn agent_series_role(agent_id: &str) -> SeriesRole {
    match agent_id.to_lowercase().as_str() {
        "build" => SeriesRole::One,
        "plan" => SeriesRole::Two,
        "design" => SeriesRole::Three,
        "question" => SeriesRole::Four,
        "creator" => SeriesRole::Five,
        "review" => SeriesRole::Six,
        other => {
            let hash = other.bytes().fold(0usize, |acc, b| acc.wrapping_add(b as usize));
            SeriesRole::CATEGORICAL[hash % SeriesRole::CATEGORICAL.len()]
        }
    }
}

pub fn agent_mode_description(agent_id: &str) -> &'static str {
    match agent_id.to_lowercase().as_str() {
        "build" => "Full implementation & tool execution",
        "plan" => "Read-only architecture & plan authoring",
        "design" => "Product UX/UI design & visual revisions",
        "question" => "Read-only investigation with evidence",
        "creator" => "Interactive components & RedCode plugins",
        "review" => "Autonomous read-only code & PR review",
        _ => "Custom agent mode",
    }
}

/// Ordered list of selectable primary writing modes: the 5 built-ins first, then `review`,
/// then any custom non-hidden non-subagent agents.
pub fn primary_writing_modes(agents: &[AgentInfo]) -> Vec<(String, String)> {
    let mut ordered: Vec<(String, String)> = Vec::new();
    for &builtin in &BUILTIN_WRITING_MODES {
        if let Some(found) = agents.iter().find(|a| a.id == builtin && !a.hidden) {
            ordered.push((found.id.clone(), found.name.clone()));
        } else {
            let title = format!(
                "{}{}",
                builtin.chars().next().unwrap_or('b').to_uppercase(),
                &builtin[1..]
            );
            ordered.push((builtin.to_owned(), title));
        }
    }
    if let Some(rev) = agents.iter().find(|a| a.id == "review" && !a.hidden) {
        ordered.push((rev.id.clone(), rev.name.clone()));
    } else {
        ordered.push(("review".to_owned(), "Review".to_owned()));
    }
    for ag in agents {
        if !ag.hidden
            && ag.mode.as_deref() != Some("subagent")
            && !ordered.iter().any(|(id, _)| id == &ag.id)
        {
            ordered.push((ag.id.clone(), ag.name.clone()));
        }
    }
    ordered
}

/// Cycles primary writing mode forward (`Tab` / `Mod+.`) or reverse (`Shift+Tab` / `Shift+Mod+.`).
pub fn cycle_primary_mode(current: &str, agents: &[AgentInfo], reverse: bool) -> String {
    let modes = primary_writing_modes(agents);
    if modes.is_empty() {
        return current.to_owned();
    }
    let idx = modes
        .iter()
        .position(|(id, _)| id == current)
        .unwrap_or(0);
    let next = if reverse {
        if idx == 0 { modes.len() - 1 } else { idx - 1 }
    } else {
        (idx + 1) % modes.len()
    };
    modes[next].0.clone()
}

/// Structured review/file/extension comment chip docked in the composer attachments strip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposerCommentChip {
    pub id: String,
    pub origin: String, // "review" | "file" | "browser" | "note"
    pub label: String,  // e.g. "src/view.rs:42-50"
    pub comment: String,
    pub path: Option<String>,
}

/// Formats comment chips into the prompt body when submitting (matching `composer/comment-note.ts`).
pub fn serialize_prompt_with_comments(text: &str, comments: &[ComposerCommentChip]) -> String {
    if comments.is_empty() {
        return text.to_owned();
    }
    let mut out = String::new();
    for chip in comments {
        out.push_str(&format!(
            "[{} comment on {}]: {}\n",
            chip.origin, chip.label, chip.comment
        ));
    }
    if !text.trim().is_empty() {
        out.push('\n');
        out.push_str(text);
    }
    out
}

/// Strips a leading `/queue <text>` prefix if present (and no custom server command named `queue` exists).
pub fn strip_queue_prefix(text: &str, commands: &[CommandInfo]) -> Option<String> {
    if commands.iter().any(|c| c.name == "queue") {
        return None;
    }
    let trimmed = text.trim_start();
    let rest = trimmed.strip_prefix("/queue")?;
    if rest.is_empty() {
        return Some(String::new());
    }
    if rest.starts_with(char::is_whitespace) {
        Some(rest.trim().to_owned())
    } else {
        None
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ComposerPopup {
    SlashCommands { query: String },
    Mentions { query: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MentionCandidate {
    pub kind: &'static str, // "reference" | "skill" | "agent" | "resource" | "recent" | "file"
    pub label: String,
    pub insert_text: String,
    pub detail: String,
}

/// Detects an active `/` command or `@` mention trigger at the end of the composer draft.
pub fn detect_composer_popup(draft: &str, mode: ComposerMode) -> Option<ComposerPopup> {
    if mode == ComposerMode::Shell {
        return None;
    }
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

/// Returns all 16 client-side built-in slash commands + `/queue` + server-registered commands matching `query`.
pub fn filter_slash_commands(commands: &[CommandInfo], query: &str) -> Vec<CommandInfo> {
    let builtins: &[(&str, &str)] = &[
        ("goal", "Start or manage autonomous /goal objective"),
        ("new", "Open a new draft session (project & worktree picker)"),
        ("undo", "Revert last turn and restore prompt to composer"),
        ("redo", "Clear staged revert and restore timeline"),
        ("compact", "Compact conversation context window"),
        ("fork", "Fork this session into a new tab"),
        ("export", "Export session transcript to JSON"),
        ("open", "Open file browser in right workbench"),
        ("mcp", "Manage MCP servers and tools"),
        ("model", "Choose or configure models"),
        ("connect", "Connect an LLM provider (API key, OAuth, CLI)"),
        ("reload", "Refresh sessions, agents, models, and project files"),
        ("agent", "Cycle active writing mode (build/plan/design/question/creator)"),
        ("reasoning", "Switch System 1 / System 2 dual-reasoning mode"),
        ("intelligence", "Inspect S1/S2 dual-reasoning evaluations & roles"),
        ("btw", "Ask a parallel side-question without mutating the thread"),
        ("queue", "Queue this prompt to run after the current turn"),
        ("review", "Start an autonomous read-only PR review"),
    ];
    let mut merged: Vec<CommandInfo> = builtins
        .iter()
        .map(|(name, desc)| CommandInfo {
            name: (*name).to_owned(),
            description: Some((*desc).to_owned()),
            template: None,
            agent: None,
            subtask: None,
        })
        .collect();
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
        .take(12)
        .collect()
}

/// Builds ranked 6-group `@` mention suggestions matching `packages/app/src/composer/model.ts`:
/// `reference` -> `skill` -> `agent` (subagents) -> `recent` -> `file`.
pub fn filter_mentions(
    query: &str,
    references: &[ReferenceInfo],
    skills: &[SkillInfo],
    agents: &[AgentInfo],
    recent_files: &[String],
    files: &[FsEntry],
) -> Vec<MentionCandidate> {
    let needle = query.trim().to_lowercase();
    let mut out = Vec::new();

    // 1. Workspace references
    for r in references.iter().filter(|r| !r.hidden) {
        let label = r.name.clone().unwrap_or_else(|| r.id.clone());
        let path = r.path.clone().unwrap_or_else(|| label.clone());
        if needle.is_empty()
            || label.to_lowercase().contains(&needle)
            || path.to_lowercase().contains(&needle)
        {
            out.push(MentionCandidate {
                kind: "reference",
                label,
                insert_text: path.clone(),
                detail: path,
            });
        }
    }

    // 2. Skills
    for skill in skills {
        if needle.is_empty()
            || skill.name.to_lowercase().contains(&needle)
            || skill.id.to_lowercase().contains(&needle)
        {
            out.push(MentionCandidate {
                kind: "skill",
                label: skill.name.clone(),
                insert_text: skill.id.clone(),
                detail: skill
                    .description
                    .clone()
                    .unwrap_or_else(|| "Skill".to_owned()),
            });
        }
    }

    // 3. Agents (subagents & review)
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
                    .unwrap_or_else(|| agent_mode_description(&agent.id).to_owned()),
            });
        }
    }

    // 4. Recent open files
    for path in recent_files {
        if needle.is_empty() || path.to_lowercase().contains(&needle) {
            out.push(MentionCandidate {
                kind: "recent",
                label: path.clone(),
                insert_text: path.clone(),
                detail: "Recent file".to_owned(),
            });
        }
    }

    // 5. Project files & directories
    for entry in files {
        if recent_files.iter().any(|r| r == &entry.path) {
            continue;
        }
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

    out.truncate(14);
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

/// Prompt history ring (up to 200 entries) supporting draft stashing across `↑`/`↓`.
#[derive(Clone, Debug, Default)]
pub struct PromptHistory {
    entries: Vec<String>,
    cursor: Option<usize>,
    stashed_draft: String,
}

impl PromptHistory {
    pub fn push(&mut self, text: String) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        if self.entries.last().map(String::as_str) != Some(trimmed) {
            self.entries.push(trimmed.to_owned());
            if self.entries.len() > 200 {
                self.entries.remove(0);
            }
        }
        self.cursor = None;
        self.stashed_draft.clear();
    }

    pub fn previous(&mut self, current_draft: &str) -> Option<&str> {
        if self.entries.is_empty() {
            return None;
        }
        if self.cursor.is_none() {
            self.stashed_draft = current_draft.to_owned();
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
            Some(self.stashed_draft.as_str())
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
    fn detects_slash_commands_and_at_mentions_in_normal_mode_only() {
        assert_eq!(
            detect_composer_popup("/comp", ComposerMode::Normal),
            Some(ComposerPopup::SlashCommands {
                query: "comp".into()
            })
        );
        assert_eq!(detect_composer_popup("/comp", ComposerMode::Shell), None);
        assert_eq!(
            detect_composer_popup("fix @src/main", ComposerMode::Normal),
            Some(ComposerPopup::Mentions {
                query: "src/main".into()
            })
        );
        assert_eq!(
            apply_mention_completion("fix @src/m", "src/main.rs"),
            "fix @src/main.rs "
        );
        assert_eq!(
            parse_slash_submission("/goal ship desktop"),
            Some(("goal".into(), "ship desktop".into()))
        );
    }

    #[test]
    fn cycles_five_builtin_writing_modes_and_parses_queue_prefix() {
        let modes = primary_writing_modes(&[]);
        assert_eq!(modes.len(), 6); // 5 builtins + review
        assert_eq!(cycle_primary_mode("build", &[], false), "plan");
        assert_eq!(cycle_primary_mode("build", &[], true), "review");
        assert_eq!(
            strip_queue_prefix("/queue run tests after", &[]),
            Some("run tests after".into())
        );
        assert_eq!(
            agent_series_role("creator"),
            SeriesRole::Five
        );
    }

    #[test]
    fn navigates_prompt_history_up_and_down_preserving_draft() {
        let mut h = PromptHistory::default();
        h.push("first prompt".into());
        h.push("second prompt".into());
        assert_eq!(h.previous("in-progress"), Some("second prompt"));
        assert_eq!(h.previous("second prompt"), Some("first prompt"));
        assert_eq!(h.next(), Some("second prompt"));
        assert_eq!(h.next(), Some("in-progress"));
    }
}
