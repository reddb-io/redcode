//! Wave 1 — Complete Power Composer & 5 Writing Modes (`build`, `plan`, `design`, `question`, `creator` + `review`):
//! 5 submodules matching `packages/app/src/composer/`:
//! 1. `editor`: Normal (`›`) vs Shell (`!`) mode, agent border tint via DS `SeriesRole`, per-agent model/variant memory
//! 2. `attachments`: CommentChips (review/file/note), Context Files, Attachments (images/PDF/path)
//! 3. `history`: Separate persisted normal vs shell prompt histories (200 entries each) with draft stash
//! 4. `reasoning`: System 1 / System 2 Dual-Reasoning mode (`default | single | observe | dual`) & evaluation status
//! 5. `suggestions`: `@` 6-group context (`reference`, `skill`, `agent`, `resource`, `recent`, `file`),
//!    `/` 16 client-side builtins + custom server commands + `/queue` prefix, `!` shell trigger.

pub fn quote_lines(path: &str, content: &str, range: &str) -> Result<String, &'static str> {
    let (first, last) = range.split_once('-').unwrap_or((range, range));
    let parse = |s: &str| s.trim().parse::<usize>().ok().filter(|n| *n > 0);
    let (Some(start), Some(end)) = (parse(first), parse(last)) else {
        return Err("Enter a line number or range such as 4-12.");
    };
    if start > end || content.contains('\0') {
        return Err("Select a valid range in a text file.");
    }
    let mut quote = format!("{}:{range}\n", crate::engine::redact_sensitive_text(path));
    let mut count = 0;
    for line in content.lines().skip(start - 1).take(end - start + 1) {
        quote.push_str("> ");
        quote.push_str(line);
        quote.push('\n');
        count += 1;
    }
    if count != end - start + 1 {
        return Err("The range exceeds the loaded preview.");
    }
    Ok(crate::engine::redact_sensitive_text(&quote))
}

#[test]
fn quotes_exact_inclusive_lines_without_clipping_or_sending() {
    assert_eq!(quote_lines("src/main.rs", "a\r\nb\r\nc", "2-3").unwrap(), "src/main.rs:2-3\n> b\n> c\n");
    for invalid in ["0", "3-1", "1-4", ""] {
        assert!(quote_lines("a", "a\nb\nc", invalid).is_err());
    }
}

use redcode_app::composer::client_slash_command::{
    ClientSlashCommand, ClientSlashCommandType, parse_client_slash_command, parse_slash_command,
};
use redcode_app::composer::comment_note::{format_comment_note, format_note_comment};
use redcode_app::composer::queue_command::{QUEUE_SLASH, strip_queue_command};
use redcode_app::composer::reasoning::options::{REASONING_CHOICES, reasoning_choice_key};
use redcode_app::composer::reasoning::state::ReasoningChoice;
use redcode_app::composer::schema::{
    ContentPart as EngineContentPart, NoteComment, Prompt as EnginePrompt,
    TextPart as EngineTextPart,
};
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
    pub const ALL: [Self; 4] = [
        Self::from_choice(REASONING_CHOICES[0]),
        Self::from_choice(REASONING_CHOICES[1]),
        Self::from_choice(REASONING_CHOICES[2]),
        Self::from_choice(REASONING_CHOICES[3]),
    ];

    pub const fn from_choice(choice: ReasoningChoice) -> Self {
        match choice {
            ReasoningChoice::Default => Self::Default,
            ReasoningChoice::Single => Self::Single,
            ReasoningChoice::Observe => Self::Observe,
            ReasoningChoice::Dual => Self::Dual,
        }
    }

    #[allow(dead_code)]
    pub const fn into_choice(self) -> ReasoningChoice {
        match self {
            Self::Default => ReasoningChoice::Default,
            Self::Single => ReasoningChoice::Single,
            Self::Observe => ReasoningChoice::Observe,
            Self::Dual => ReasoningChoice::Dual,
        }
    }

    #[allow(dead_code)]
    pub const fn i18n_key(self) -> &'static str {
        reasoning_choice_key(self.into_choice())
    }

    pub fn api_value(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Single => "single",
            Self::Observe => "observe",
            Self::Dual => "dual",
        }
    }

    pub fn from_api(value: &str) -> Self {
        let normalized = serde_json::Value::String(value.trim().to_ascii_lowercase());
        Self::from_choice(ReasoningChoice::from_metadata(Some(&normalized)))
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
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ComposerCommentChip {
    pub id: String,
    pub origin: String, // "review" | "file" | "browser" | "note"
    pub label: String,  // e.g. "src/view.rs:42-50"
    pub comment: String,
    pub path: Option<String>,
}

/// Formats comment chips into the prompt body when submitting via
/// `redcode_app::composer::comment_note` (`format_comment_note` / `format_note_comment`).
pub fn serialize_prompt_with_comments(text: &str, comments: &[ComposerCommentChip]) -> String {
    if comments.is_empty() {
        return text.to_owned();
    }
    let mut out = String::new();
    for chip in comments {
        let formatted = if let Some(ref path) = chip.path {
            format_comment_note(path, None, &chip.comment)
        } else {
            format_note_comment(&NoteComment {
                origin: chip.origin.clone(),
                label: chip.label.clone(),
                icon: "select-element".to_owned(),
                subject: chip.label.clone(),
                href: None,
                live: None,
                comment: chip.comment.clone(),
            })
        };
        out.push_str(&formatted);
        out.push('\n');
    }
    if !text.trim().is_empty() {
        out.push('\n');
        out.push_str(text);
    }
    out
}

/// Strips a leading `/queue <text>` prefix if present (and no custom server command named `queue`
/// exists) via `redcode_app::composer::queue_command::strip_queue_command`.
pub fn strip_queue_prefix(text: &str, commands: &[CommandInfo]) -> Option<String> {
    if commands.iter().any(|c| c.name == QUEUE_SLASH) {
        return None;
    }
    let trimmed = text.trim_start();
    let prompt: EnginePrompt = vec![EngineContentPart::Text(EngineTextPart {
        content: trimmed.to_owned(),
        start: 0.0,
        end: trimmed.encode_utf16().count() as f64,
    })];
    let stripped = strip_queue_command(&prompt)?;
    let mut body = String::new();
    for part in stripped {
        if let EngineContentPart::Text(text_part) = part {
            body.push_str(&text_part.content);
        }
    }
    Some(body.trim().to_owned())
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

/// Clamps `byte_idx` to a valid UTF-8 character boundary within `s`.
pub fn safe_char_boundary(s: &str, byte_idx: usize) -> usize {
    let mut idx = byte_idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

/// Detects an active `/` command or `@` mention trigger at the given byte cursor position.
pub fn detect_composer_popup_at_cursor(
    draft: &str,
    cursor_byte: usize,
    mode: ComposerMode,
) -> Option<ComposerPopup> {
    if mode == ComposerMode::Shell {
        return None;
    }
    let prefix = &draft[..safe_char_boundary(draft, cursor_byte)];
    let trimmed_start = prefix.trim_start();
    if let Some(rest) = trimmed_start.strip_prefix('/')
        && !rest.contains(char::is_whitespace)
    {
        return Some(ComposerPopup::SlashCommands {
            query: rest.to_lowercase(),
        });
    }
    let last_token = prefix.rsplit(char::is_whitespace).next().unwrap_or("");
    if let Some(query) = last_token.strip_prefix('@') {
        return Some(ComposerPopup::Mentions {
            query: query.to_lowercase(),
        });
    }
    None
}

/// Detects an active `/` command or `@` mention trigger at the end of the composer draft.
#[cfg(test)]
pub fn detect_composer_popup(draft: &str, mode: ComposerMode) -> Option<ComposerPopup> {
    detect_composer_popup_at_cursor(draft, draft.len(), mode)
}

/// Replaces the active `@query` token ending at `cursor_byte` with `@replacement `
/// and returns `(new_text, new_cursor_byte)`.
pub fn apply_mention_completion_at_cursor(
    draft: &str,
    cursor_byte: usize,
    replacement: &str,
) -> (String, usize) {
    let boundary = safe_char_boundary(draft, cursor_byte);
    let before = &draft[..boundary];
    let after = &draft[boundary..];
    let clean = replacement.strip_prefix('@').unwrap_or(replacement);

    let token_start = before
        .rfind(char::is_whitespace)
        .map(|idx| {
            idx + before[idx..]
                .chars()
                .next()
                .map_or(1, char::len_utf8)
        })
        .unwrap_or(0);

    let (prefix, inserted) = if before[token_start..].starts_with('@') {
        (&before[..token_start], format!("@{clean} "))
    } else if before.is_empty() || before.ends_with(char::is_whitespace) {
        (before, format!("@{clean} "))
    } else {
        (before, format!(" @{clean} "))
    };

    let tail = after.strip_prefix(' ').unwrap_or(after);
    let new_cursor = prefix.len() + inserted.len();
    let new_text = format!("{prefix}{inserted}{tail}");
    (new_text, new_cursor)
}

/// Replaces the trailing `@query` token in `draft` with the chosen mention token.
#[cfg(test)]
pub fn apply_mention_completion(draft: &str, replacement: &str) -> String {
    apply_mention_completion_at_cursor(draft, draft.len(), replacement).0
}

/// Parses a `/command args...` submission if the prompt starts with `/` via
/// `redcode_app::composer::client_slash_command::parse_slash_command`.
pub fn parse_slash_submission(text: &str) -> Option<(String, String)> {
    let parsed = parse_slash_command(text.trim())?;
    if parsed.name.is_empty() {
        return None;
    }
    Some((parsed.name, parsed.input))
}

/// Resolves built-in client-side slash commands that accept inline arguments
/// (`/btw`, `/goal`, `/reasoning`, `/review`, `/queue`) via
/// `redcode_app::composer::client_slash_command::parse_client_slash_command`.
#[allow(dead_code)]
pub fn parse_builtin_client_command(text: &str) -> Option<(String, String)> {
    let options = [
        ClientSlashCommand {
            id: "btw.ask".to_owned(),
            trigger: "btw".to_owned(),
            arguments: true,
            kind: ClientSlashCommandType::Builtin,
        },
        ClientSlashCommand {
            id: "goal.start".to_owned(),
            trigger: "goal".to_owned(),
            arguments: true,
            kind: ClientSlashCommandType::Builtin,
        },
        ClientSlashCommand {
            id: "reasoning.set".to_owned(),
            trigger: "reasoning".to_owned(),
            arguments: true,
            kind: ClientSlashCommandType::Builtin,
        },
        ClientSlashCommand {
            id: "review.start".to_owned(),
            trigger: "review".to_owned(),
            arguments: true,
            kind: ClientSlashCommandType::Builtin,
        },
        ClientSlashCommand {
            id: "queue.enqueue".to_owned(),
            trigger: QUEUE_SLASH.to_owned(),
            arguments: true,
            kind: ClientSlashCommandType::Builtin,
        },
    ];
    let parsed = parse_client_slash_command(&options, text.trim())?;
    Some((parsed.id, parsed.input))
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

    #[test]
    fn wires_redcode_app_composer_reasoning_slash_queue_and_comments() {
        assert_eq!(ReasoningMode::ALL.len(), REASONING_CHOICES.len());
        assert_eq!(ReasoningMode::from_api("DUAL"), ReasoningMode::Dual);
        assert_eq!(
            ReasoningMode::Dual.i18n_key(),
            "composer.reasoning.option.dual"
        );
        assert_eq!(
            parse_builtin_client_command("/btw why this approach?"),
            Some(("btw.ask".into(), "why this approach?".into()))
        );
        assert_eq!(parse_builtin_client_command("/unknown foo"), None);
        assert_eq!(strip_queue_prefix("/queue", &[]), Some(String::new()));
        assert_eq!(strip_queue_prefix("/queued work", &[]), None);

        let serialized = serialize_prompt_with_comments(
            "Please apply this.",
            &[ComposerCommentChip {
                id: "c1".into(),
                origin: "review".into(),
                label: "src/main.rs:10".into(),
                comment: "avoid unwrap".into(),
                path: Some("src/main.rs".into()),
            }],
        );
        assert!(serialized.contains("src/main.rs"));
        assert!(serialized.contains("avoid unwrap"));
        assert!(serialized.ends_with("Please apply this."));
    }

    #[test]
    fn detects_and_completes_popups_at_mid_prompt_cursor_safely() {
        let draft = "review @src/ap before merging";
        let cursor = "review @src/ap".len();
        assert_eq!(
            detect_composer_popup_at_cursor(draft, cursor, ComposerMode::Normal),
            Some(ComposerPopup::Mentions {
                query: "src/ap".into()
            })
        );
        let (completed, next_cursor) =
            apply_mention_completion_at_cursor(draft, cursor, "src/app.rs");
        assert_eq!(completed, "review @src/app.rs before merging");
        assert_eq!(next_cursor, "review @src/app.rs ".len());

        // Safe clamping inside a multi-byte UTF-8 character.
        let unicode = "café @src/m";
        let mid_e = "caf".len() + 1;
        assert_eq!(safe_char_boundary(unicode, mid_e), "caf".len());
        assert_eq!(
            detect_composer_popup_at_cursor("/comp extra", "/comp".len(), ComposerMode::Normal),
            Some(ComposerPopup::SlashCommands {
                query: "comp".into()
            })
        );
    }
}
