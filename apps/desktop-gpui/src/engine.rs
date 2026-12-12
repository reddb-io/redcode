//! Canonical `redcode_app` engine bridge for Redcode Desktop (GPUI).
//!
//! Connects the GPUI shell directly to the 1:1 `rustify`-ported domain logic in
//! `crates/redcode-app/src/` for elapsed turn timers, timeline detail presets,
//! permission preview formatting, ranked settings search, SVG icon catalog lookup,
//! workspace path key normalization, project display names, secret redaction,
//! and diagnostic monitor title formatting.

use redcode_app::runtime::i18n::en::lookup as i18n_lookup;
use redcode_app::session::requests::session_permission_dock::permission_input_lines;
use redcode_app::session_ui::components::clock::format_elapsed;
use redcode_app::session_ui::timeline::detail::{
    TIMELINE_PRESETS, TimelineDetail, timeline_preset,
};
use redcode_app::settings::pages::{page_icon, page_label};
use redcode_app::settings::route::{
    SettingsProjectTab, SettingsRootOrExtensionTab, SettingsRootTab, SettingsServerTab,
    SettingsSubtab, SettingsView,
};
use redcode_app::settings::search_catalog::PROJECT_SETTINGS;
use redcode_app::settings::search_index::{
    SettingsSearchIndexInput, SettingsSearchServer, settings_search_index,
};
use redcode_app::settings::search_results::{SettingsSearchResult, rank_settings};
use redcode_app::ui::context::i18n::use_i18n;
use redcode_app::ui::data_display::project_avatar::data::display_name as avatar_display_name;
use redcode_app::ui::icons::catalog::get_icon;
use redcode_app::util::monitor_label::{MonitorDescriptor, monitor_label};
use redcode_app::util::redact::redact;
use redcode_app::workspaces::path_key::path_key;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

/// Formats an elapsed duration in milliseconds (`"12s"`, `"4m 50s"`, `"1h 3m"`)
/// via `redcode_app::session_ui::components::clock::format_elapsed` and the
/// canonical English `UiI18n` dictionary.
pub fn format_elapsed_ms(ms: i64) -> String {
    let i18n = use_i18n();
    format_elapsed(ms, &i18n)
}

/// Resolves a desktop timeline preset identifier (`"everything"`, `"detailed"`,
/// `"balanced"`/`"compact"`, `"quiet"`, `"text-only"`) into a canonical
/// `redcode_app::session_ui::timeline::detail::TimelineDetail`, validated via
/// `timeline_preset`.
pub fn resolve_timeline_detail(preset_name: &str) -> TimelineDetail {
    let canonical_id = match preset_name.trim().to_ascii_lowercase().as_str() {
        "everything" => "everything",
        "detailed" => "detailed",
        "balanced" | "compact" => "compact",
        "quiet" => "quiet",
        "text-only" | "text_only" | "textonly" => "text-only",
        _ => "compact",
    };

    let candidate = TIMELINE_PRESETS
        .iter()
        .find(|preset| preset.id == canonical_id)
        .map(|preset| preset.value)
        .unwrap_or(TIMELINE_PRESETS[2].value);

    timeline_preset(&candidate)
        .map(|preset| preset.value)
        .unwrap_or(candidate)
}

/// Formats structured permission request metadata into `(label, value)` preview
/// rows using `redcode_app::session::requests::session_permission_dock::permission_input_lines`.
pub fn permission_preview_lines(
    action: &str,
    metadata: &BTreeMap<String, Value>,
) -> Vec<(String, String)> {
    if metadata.is_empty() {
        return Vec::new();
    }

    let mut raw_map = Map::with_capacity(metadata.len());
    for (key, value) in metadata {
        raw_map.insert(key.clone(), value.clone());
    }

    let normalized = if raw_map.contains_key("input") {
        raw_map
    } else {
        let mut wrapped = Map::with_capacity(1);
        wrapped.insert("input".to_owned(), Value::Object(raw_map));
        wrapped
    };

    permission_input_lines(Some(&normalized))
        .into_iter()
        .map(|line| {
            if let Some((label, value)) = line.split_once(": ") {
                (label.to_owned(), value.to_owned())
            } else {
                (action.to_owned(), line)
            }
        })
        .collect()
}

/// Exact row-level search hit resolved via `redcode_app::settings::search_index`,
/// `search_catalog`, and `runtime::i18n::en::lookup`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsSearchRowHit {
    pub section_id: &'static str,
    pub title: String,
    pub description: String,
}

struct SettingsSectionSpec {
    id: &'static str,
    tab: SettingsRootTab,
    title: &'static str,
    description: &'static str,
    keywords: &'static str,
}

const SETTINGS_SECTION_SPECS: [SettingsSectionSpec; 16] = [
    SettingsSectionSpec {
        id: "general",
        tab: SettingsRootTab::General,
        title: "General",
        description: "Language, timeline detail, conversation width, auto-accept permissions, default shell, and follow-up behavior.",
        keywords: "preferences language locale timeline detail width auto-accept permissions follow-up queue steer terminal placement shell quit background navigation default environment pinch zoom",
    },
    SettingsSectionSpec {
        id: "appearance",
        tab: SettingsRootTab::Appearance,
        title: "Appearance",
        description: "Theme, color scheme, density, motion, and UI, code, and terminal fonts.",
        keywords: "theme color scheme dark light system density compact comfortable spacious font ui font code font terminal font typeface motion",
    },
    SettingsSectionSpec {
        id: "voice",
        tab: SettingsRootTab::Voice,
        title: "Voice",
        description: "Microphone input, speech-to-text transcription, dictation, and voice providers.",
        keywords: "voice mic microphone dictation transcription audio speech whisper elevenlabs deepgram openai batch realtime tts stt recording",
    },
    SettingsSectionSpec {
        id: "notifications",
        tab: SettingsRootTab::Notifications,
        title: "Notifications",
        description: "Desktop alerts and sound effects for completed turns, permissions, and errors.",
        keywords: "notifications desktop alerts sound sounds audio chimes permissions errors agent complete",
    },
    SettingsSectionSpec {
        id: "shortcuts",
        tab: SettingsRootTab::Shortcuts,
        title: "Shortcuts",
        description: "Keyboard shortcuts, keybindings, and command palette bindings.",
        keywords: "shortcut shortcuts keybind keybinds keybinding keyboard hotkey bindings command palette",
    },
    SettingsSectionSpec {
        id: "projects",
        tab: SettingsRootTab::Projects,
        title: "Projects & LSP",
        description: "Project directories, icons, colors, and language server protocol integrations.",
        keywords: "project projects lsp lsps language server directory repository icon color code intelligence",
    },
    SettingsSectionSpec {
        id: "workspaces",
        tab: SettingsRootTab::Workspaces,
        title: "Workspaces",
        description: "Git worktrees, isolated workspaces, and default branch destinations.",
        keywords: "workspace workspaces worktree worktrees git branch checkout isolated environment destination",
    },
    SettingsSectionSpec {
        id: "providers",
        tab: SettingsRootTab::Providers,
        title: "Providers",
        description: "LLM provider connections, API keys, OAuth accounts, and CLI backends.",
        keywords: "provider providers openai anthropic google gemini api key oauth device flow cli connection auth credentials",
    },
    SettingsSectionSpec {
        id: "models",
        tab: SettingsRootTab::Models,
        title: "Models",
        description: "Default models, favorites, reasoning effort variants, and System 1 / System 2 dual-reasoning controls.",
        keywords: "model models favorite star reasoning effort variant s1 s2 system1 system2 dual single observe intelligence thinking context window",
    },
    SettingsSectionSpec {
        id: "reporting",
        tab: SettingsRootTab::Reporting,
        title: "Usage Reporting",
        description: "Token usage, cost analytics, RedDB storage telemetry, and reporting webhooks.",
        keywords: "reporting usage cost tokens billing analytics webhook webhooks reddb telemetry export metrics",
    },
    SettingsSectionSpec {
        id: "agent-tools",
        tab: SettingsRootTab::AgentTools,
        title: "Agent Tools & Rules",
        description: "Execution host tools, shell runtime, web search, browser automation, and computer use.",
        keywords: "agent tools rules shell bash websearch search browser computer-use computer use rift sandbox permissions capabilities",
    },
    SettingsSectionSpec {
        id: "extensions",
        tab: SettingsRootTab::Extensions,
        title: "MCP & Extensions",
        description: "Model Context Protocol servers, skills, plugins, and custom agent tools.",
        keywords: "extensions extension mcp mcps skill skills plugin plugins tools integration server",
    },
    SettingsSectionSpec {
        id: "servers",
        tab: SettingsRootTab::Servers,
        title: "Servers & Pairing",
        description: "Local daemon, remote SSH hosts, WSL bridges, HTTPS tunnels, and mobile QR pairing.",
        keywords: "server servers ssh wsl remote host tunnel pairing qr mobile https daemon endpoint connection",
    },
    SettingsSectionSpec {
        id: "experimental",
        tab: SettingsRootTab::Experimental,
        title: "Experimental",
        description: "Preview flags, Rift runtime experiments, computer-use previews, and dual-reasoning labs.",
        keywords: "experimental labs beta preview flags rift computer-use computer use s1 s2 dual reasoning unstable",
    },
    SettingsSectionSpec {
        id: "gui-extensions",
        tab: SettingsRootTab::GuiExtensions,
        title: "GUI Extensions",
        description: "Workbench panels including review, terminal, browser, creator, design, delivery, and office.",
        keywords: "gui extensions workbench panel panels review terminal browser creator design office delivery debug",
    },
    SettingsSectionSpec {
        id: "about",
        tab: SettingsRootTab::About,
        title: "About",
        description: "Application version, release channel updates, open-source licenses, font notices, and runtime diagnostics.",
        keywords: "about version update updates updater release channel license licenses crates fonts credits diagnostics redcode",
    },
];

fn translate_en(key: &str) -> String {
    i18n_lookup(key).unwrap_or(key).to_owned()
}

fn root_tab_section_id(tab: SettingsRootTab) -> &'static str {
    tab.as_str()
}

fn settings_view_section_id(view: &SettingsView) -> Option<&'static str> {
    match view {
        SettingsView::Root {
            tab,
            subtab,
            target,
            ..
        } => {
            if let Some(t) = target.as_deref() {
                match t {
                    "settings-shell" => return Some("general"),
                    "settings-websearch" => return Some("agent-tools"),
                    "settings-https-access" | "settings-server-pairing" => return Some("servers"),
                    _ => {}
                }
            }
            if *subtab == Some(SettingsSubtab::Tools) {
                return Some("agent-tools");
            }
            if *subtab == Some(SettingsSubtab::Lsps) {
                return Some("projects");
            }
            match tab {
                SettingsRootOrExtensionTab::Root(root_tab) => Some(root_tab_section_id(*root_tab)),
                SettingsRootOrExtensionTab::Extension(_) => Some("gui-extensions"),
            }
        }
        SettingsView::Server {
            tab,
            subtab,
            target,
            ..
        } => {
            if let Some(t) = target.as_deref() {
                match t {
                    "settings-shell" => return Some("general"),
                    "settings-websearch" => return Some("agent-tools"),
                    _ => {}
                }
            }
            if *subtab == Some(SettingsSubtab::Tools) {
                return Some("agent-tools");
            }
            match tab {
                SettingsServerTab::General => Some("servers"),
                other => Some(root_tab_section_id(other.into_root_tab())),
            }
        }
        SettingsView::Project { tab, subtab, .. } => {
            if *subtab == Some(SettingsSubtab::Lsps) {
                return Some("projects");
            }
            match tab {
                SettingsProjectTab::General => Some("projects"),
                SettingsProjectTab::Workspaces => Some("workspaces"),
                SettingsProjectTab::Extensions => Some("extensions"),
            }
        }
    }
}

static SETTINGS_SEARCH_INDEX: LazyLock<Vec<SettingsSearchResult>> = LazyLock::new(|| {
    let local_server = SettingsSearchServer {
        key: "local".to_owned(),
        name: "Local server".to_owned(),
        connected: true,
        projects: Vec::new(),
    };

    // 1. Canonical client + server settings rows built by `redcode_app::settings::search_index`.
    let mut items = settings_search_index(SettingsSearchIndexInput {
        servers: std::slice::from_ref(&local_server),
        desktop: true,
        browser: false,
        mobile: false,
        translate: translate_en,
        extensions: &[],
    });

    // Drop synthetic server-entity wrapper rows so row results stay focused on real settings.
    items.retain(|item| item.entity != Some(true));

    // 2. Canonical project-scoped catalog rows (e.g., LSPs, project name/icon/color) indexed
    // without requiring a project-name prefix so desktop users can jump straight to Projects/Workspaces.
    for entry in PROJECT_SETTINGS {
        let root_tab = if entry.subtab == Some(SettingsSubtab::Lsps) {
            SettingsRootTab::Projects
        } else {
            match entry.tab {
                SettingsProjectTab::General => SettingsRootTab::Projects,
                SettingsProjectTab::Workspaces => SettingsRootTab::Workspaces,
                SettingsProjectTab::Extensions => SettingsRootTab::Extensions,
            }
        };
        items.push(SettingsSearchResult {
            id: format!("project-catalog:{}:{}", root_tab.as_str(), entry.label),
            title: translate_en(entry.label),
            description: entry.description.map(translate_en).unwrap_or_default(),
            keywords: entry.keywords.unwrap_or("").to_owned(),
            owner: String::new(),
            page: translate_en(entry.section.unwrap_or_else(|| page_label(root_tab))),
            server: None,
            project: None,
            project_name: None,
            project_info: None,
            entity: None,
            top_level: Some(entry.target.is_none() && entry.subtab.is_none()),
            icon: Some(page_icon(root_tab).to_owned()),
            view: SettingsView::Root {
                tab: root_tab.into(),
                subtab: entry.subtab,
                target: entry.target.map(str::to_owned),
                search_activation: None,
            },
        });
    }

    // 3. Canonical desktop section specs covering all 16 root pages (including desktop-specific
    // keywords like OAuth, S1/S2 dual reasoning, Whisper, ElevenLabs, RedDB, Rift, SSH, WSL).
    for spec in &SETTINGS_SECTION_SPECS {
        let canonical_page = translate_en(page_label(spec.tab));
        items.push(SettingsSearchResult {
            id: format!("section:{}", spec.id),
            title: spec.title.to_owned(),
            keywords: spec.keywords.to_owned(),
            description: spec.description.to_owned(),
            owner: String::new(),
            page: canonical_page,
            server: None,
            project: None,
            project_name: None,
            project_info: None,
            entity: None,
            top_level: Some(true),
            icon: Some(page_icon(spec.tab).to_owned()),
            view: SettingsView::Root {
                tab: spec.tab.into(),
                subtab: None,
                target: None,
                search_activation: None,
            },
        });
    }

    items
});

/// Ranks the 16 canonical `SettingsSection` IDs matching `query` via
/// `redcode_app::settings::search_index` + `search_results::rank_settings`.
///
/// An empty or whitespace-only query returns all 16 section IDs in canonical order.
pub fn search_settings_section_ids(query: &str) -> Vec<&'static str> {
    if query.trim().is_empty() {
        return SETTINGS_SECTION_SPECS.iter().map(|spec| spec.id).collect();
    }

    let origin = SettingsView::Root {
        tab: SettingsRootTab::General.into(),
        subtab: None,
        target: None,
        search_activation: None,
    };

    let ranked = rank_settings(query, &SETTINGS_SEARCH_INDEX, &origin);
    let mut out = Vec::with_capacity(SETTINGS_SECTION_SPECS.len());
    for item in ranked {
        if let Some(section_id) = settings_view_section_id(&item.view)
            && !out.contains(&section_id)
        {
            out.push(section_id);
        }
    }
    out
}

/// Returns ranked row-level settings matches for `query` using the canonical
/// `redcode_app::settings::search_index`, `search_catalog`, and English i18n dictionary.
pub fn search_settings_rows(query: &str) -> Vec<SettingsSearchRowHit> {
    if query.trim().is_empty() {
        return Vec::new();
    }

    let origin = SettingsView::Root {
        tab: SettingsRootTab::General.into(),
        subtab: None,
        target: None,
        search_activation: None,
    };

    let ranked = rank_settings(query, &SETTINGS_SEARCH_INDEX, &origin);
    let mut seen: BTreeSet<(&'static str, String)> = BTreeSet::new();
    let mut out = Vec::new();
    for item in ranked {
        let Some(section_id) = settings_view_section_id(&item.view) else {
            continue;
        };
        let title = item.title.trim().to_owned();
        if title.is_empty() {
            continue;
        }
        let dedup_key = (section_id, title.to_ascii_lowercase());
        if !seen.insert(dedup_key) {
            continue;
        }
        let description = if !item.description.trim().is_empty() {
            item.description.trim().to_owned()
        } else {
            item.page.trim().to_owned()
        };
        out.push(SettingsSearchRowHit {
            section_id,
            title,
            description,
        });
    }
    out
}

/// Looks up the inner SVG artwork markup for a catalog icon name via
/// `redcode_app::ui::icons::catalog::get_icon`.
#[allow(dead_code)]
pub fn catalog_icon_svg(name: &str) -> Option<&'static str> {
    get_icon(name).map(|artwork| artwork.body)
}

/// Normalizes a workspace or project directory path into a comparable canonical key via
/// `redcode_app::workspaces::path_key::path_key`.
pub fn normalize_workspace_key(path: &str) -> String {
    path_key(path)
}

/// Resolves the human-facing display name for a project/worktree via
/// `redcode_app::ui::data_display::project_avatar::data::display_name`.
pub fn project_display_name(worktree: &str, name: Option<&str>) -> String {
    avatar_display_name(name, worktree)
}

const MAX_REDACT_CACHE_BYTES: usize = 1024 * 1024;
const MAX_REDACT_CACHE_ENTRIES: usize = 512;

struct RedactCacheState {
    /// `None` means audited clean (input had no secrets) -> zero extra heap string stored!
    entries: std::collections::HashMap<(u64, u64, usize), Option<std::sync::Arc<str>>>,
    stored_bytes: usize,
}

static REDACT_CACHE: std::sync::LazyLock<std::sync::RwLock<RedactCacheState>> =
    std::sync::LazyLock::new(|| {
        std::sync::RwLock::new(RedactCacheState {
            entries: std::collections::HashMap::new(),
            stored_bytes: 0,
        })
    });

/// Redacts recognized API keys, bearer tokens, URL credentials, and private keys via
/// `redcode_app::util::redact::redact`, backed by a bounded lock-sharded cache so repeated
/// renders/resizes never re-run multi-pass secret regexes on unchanged strings.
pub fn redact_sensitive_text(input: &str) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    use std::sync::Arc;

    if input.is_empty() {
        return String::new();
    }

    let mut h1 = DefaultHasher::new();
    input.hash(&mut h1);
    let mut h2 = DefaultHasher::new();
    0x9e37_79b9_7f4a_7c15u64.hash(&mut h2);
    input.hash(&mut h2);
    let key = (h1.finish(), h2.finish(), input.len());

    if let Ok(cache) = REDACT_CACHE.read()
        && let Some(entry) = cache.entries.get(&key)
    {
        return match entry {
            None => input.to_owned(),
            Some(redacted) => redacted.as_ref().to_owned(),
        };
    }

    let redacted = redact(input);
    if input.len() <= 32_768
        && let Ok(mut cache) = REDACT_CACHE.write()
    {
        let stored: Option<Arc<str>> = if redacted == input {
            None
        } else {
            Some(Arc::from(redacted.as_str()))
        };
        let entry_bytes = stored.as_ref().map_or(0, |s| s.len());
        if cache.entries.len() >= MAX_REDACT_CACHE_ENTRIES
            || cache.stored_bytes + entry_bytes > MAX_REDACT_CACHE_BYTES
        {
            cache.entries.clear();
            cache.stored_bytes = 0;
        }
        cache.stored_bytes += entry_bytes;
        cache.entries.insert(key, stored);
    }
    redacted
}

/// Releases cached redaction entries on session switch to keep idle RAM flat.
pub fn clear_redact_cache() {
    if let Ok(mut cache) = REDACT_CACHE.write() {
        cache.entries.clear();
        cache.entries.shrink_to_fit();
        cache.stored_bytes = 0;
    }
}

/// Formats a sanitized diagnostic monitor title with ANSI control sequences, URL secrets,
/// and recognized tokens stripped via `redcode_app::util::monitor_label::monitor_label`.
pub fn format_monitor_title(op: &str) -> String {
    monitor_label(MonitorDescriptor {
        id: "monitor",
        command: op,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use redcode_app::session_ui::timeline::detail::{TimelineExpansion, TimelinePlacement};
    use serde_json::json;

    #[test]
    fn formats_elapsed_durations_via_redcode_app_clock() {
        assert_eq!(format_elapsed_ms(-250), "0s");
        assert_eq!(format_elapsed_ms(12_900), "12s");
        assert_eq!(format_elapsed_ms(290_000), "4m 50s");
        assert_eq!(format_elapsed_ms(3_780_000), "1h 3m");
    }

    #[test]
    fn resolves_all_five_timeline_detail_presets() {
        let everything = resolve_timeline_detail("everything");
        assert_eq!(everything.shell.placement, TimelinePlacement::Separate);
        assert_eq!(everything.thinking.details, TimelineExpansion::Expanded);
        assert_eq!(
            timeline_preset(&everything).map(|p| p.id),
            Some("everything")
        );

        let detailed = resolve_timeline_detail("detailed");
        assert_eq!(detailed.shell.placement, TimelinePlacement::Separate);
        assert_eq!(detailed.thinking.placement, TimelinePlacement::Grouped);
        assert_eq!(timeline_preset(&detailed).map(|p| p.id), Some("detailed"));

        let balanced = resolve_timeline_detail("balanced");
        let compact = resolve_timeline_detail("compact");
        assert_eq!(balanced, compact);
        assert_eq!(timeline_preset(&balanced).map(|p| p.id), Some("compact"));

        let quiet = resolve_timeline_detail("quiet");
        assert_eq!(quiet.shell.placement, TimelinePlacement::Hidden);
        assert_eq!(quiet.edit.placement, TimelinePlacement::Grouped);
        assert_eq!(timeline_preset(&quiet).map(|p| p.id), Some("quiet"));

        let text_only = resolve_timeline_detail("text-only");
        assert_eq!(text_only.edit.placement, TimelinePlacement::Hidden);
        assert_eq!(timeline_preset(&text_only).map(|p| p.id), Some("text-only"));

        // Unknown preset falls back cleanly to compact.
        assert_eq!(resolve_timeline_detail("unknown-preset"), compact);
    }

    #[test]
    fn extracts_permission_preview_lines_from_metadata() {
        let mut nested = BTreeMap::new();
        nested.insert(
            "input".to_owned(),
            json!({
                "args": ["--workspace"],
                "command": "cargo test",
            }),
        );
        let lines = permission_preview_lines("bash", &nested);
        assert_eq!(
            lines,
            vec![
                ("args".to_owned(), r#"["--workspace"]"#.to_owned()),
                ("command".to_owned(), "cargo test".to_owned()),
            ]
        );

        // Flat metadata map without an outer "input" wrapper is normalized cleanly.
        let mut flat = BTreeMap::new();
        flat.insert("path".to_owned(), json!("src/main.rs"));
        assert_eq!(
            permission_preview_lines("edit", &flat),
            vec![("path".to_owned(), "src/main.rs".to_owned())]
        );

        // Empty and malformed non-object inputs return empty previews.
        assert!(permission_preview_lines("bash", &BTreeMap::new()).is_empty());
        let mut malformed = BTreeMap::new();
        malformed.insert("input".to_owned(), json!("not-an-object"));
        assert!(permission_preview_lines("bash", &malformed).is_empty());
    }

    #[test]
    fn searches_all_sixteen_settings_sections_with_rank_settings() {
        let all = search_settings_section_ids("");
        assert_eq!(all.len(), 16);
        assert_eq!(all[0], "general");
        assert_eq!(all[15], "about");

        assert!(search_settings_section_ids("font").contains(&"appearance"));
        assert!(search_settings_section_ids("theme").contains(&"appearance"));
        assert!(search_settings_section_ids("language").contains(&"general"));
        assert!(search_settings_section_ids("keybind").contains(&"shortcuts"));
        assert!(search_settings_section_ids("sound").contains(&"notifications"));
        assert!(search_settings_section_ids("whisper").contains(&"voice"));
        assert!(search_settings_section_ids("elevenlabs").contains(&"voice"));
        assert!(search_settings_section_ids("s1").contains(&"models"));
        assert!(search_settings_section_ids("dual").contains(&"models"));
        assert!(search_settings_section_ids("mcp").contains(&"extensions"));
        assert!(search_settings_section_ids("lsp").contains(&"projects"));
        assert!(search_settings_section_ids("worktree").contains(&"workspaces"));
        assert!(search_settings_section_ids("webhook").contains(&"reporting"));
        assert!(search_settings_section_ids("reddb").contains(&"reporting"));
        assert!(search_settings_section_ids("computer-use").contains(&"agent-tools"));
        assert!(search_settings_section_ids("rift").contains(&"experimental"));
        assert!(search_settings_section_ids("ssh").contains(&"servers"));
        assert!(search_settings_section_ids("wsl").contains(&"servers"));
        assert!(search_settings_section_ids("update").contains(&"about"));
        assert!(search_settings_section_ids("pinch").contains(&"general"));
        assert!(search_settings_section_ids("auto-accept").contains(&"general"));
        assert!(search_settings_section_ids("oauth").contains(&"providers"));
        assert!(search_settings_section_ids("zzz-no-such-setting-xyz").is_empty());
    }

    #[test]
    fn searches_row_level_settings_hits_from_canonical_catalog() {
        assert!(search_settings_rows("").is_empty());
        assert!(search_settings_rows("   ").is_empty());

        let font_hits = search_settings_rows("font");
        assert!(
            font_hits
                .iter()
                .any(|hit| hit.section_id == "appearance" && hit.title.contains("Font")),
            "expected appearance font row hit, got {font_hits:?}"
        );

        let worktree_hits = search_settings_rows("worktree");
        assert!(
            worktree_hits
                .iter()
                .any(|hit| hit.section_id == "workspaces" || hit.section_id == "general"),
            "expected worktree row hit, got {worktree_hits:?}"
        );

        let auto_accept_hits = search_settings_rows("auto-accept");
        assert!(
            auto_accept_hits
                .iter()
                .any(|hit| hit.section_id == "general" && hit.title.to_lowercase().contains("auto-accept")),
            "expected auto-accept row hit, got {auto_accept_hits:?}"
        );

        let pinch_hits = search_settings_rows("pinch");
        assert!(
            pinch_hits
                .iter()
                .any(|hit| hit.section_id == "general" && hit.title.to_lowercase().contains("pinch")),
            "expected pinch zoom row hit, got {pinch_hits:?}"
        );

        let voice_hits = search_settings_rows("voice");
        assert!(
            voice_hits.iter().any(|hit| hit.section_id == "voice"),
            "expected voice row hit, got {voice_hits:?}"
        );

        let oauth_hits = search_settings_rows("oauth");
        assert!(
            oauth_hits.iter().any(|hit| hit.section_id == "providers"),
            "expected oauth provider row hit, got {oauth_hits:?}"
        );
    }

    #[test]
    fn looks_up_catalog_icon_svg_artwork() {
        let folder = catalog_icon_svg("folder").expect("folder icon should exist");
        assert!(folder.contains("<path"));

        let mic = catalog_icon_svg("microphone").expect("microphone icon should exist");
        assert!(mic.contains("stroke=\"currentColor\""));

        let github = catalog_icon_svg("github").expect("additional github icon should exist");
        assert!(!github.is_empty());

        assert_eq!(catalog_icon_svg("nonexistent-icon-id"), None);
    }

    #[test]
    fn normalizes_workspace_keys_across_windows_and_posix() {
        assert_eq!(
            normalize_workspace_key(r"C:\Users\filip\redcode\"),
            "C:/Users/filip/redcode"
        );
        assert_eq!(
            normalize_workspace_key("C:/Users/filip/redcode///"),
            "C:/Users/filip/redcode"
        );
        assert_eq!(normalize_workspace_key("/repo/redcode/"), "/repo/redcode");
        assert_eq!(normalize_workspace_key("/"), "/");
        assert_eq!(normalize_workspace_key(r"C:\"), "C:/");
    }

    #[test]
    fn resolves_project_display_names_via_project_avatar_data() {
        assert_eq!(
            project_display_name(r"C:\Users\filip\redcode\", None),
            "redcode"
        );
        assert_eq!(
            project_display_name("/repo/redcode", Some("RedCode")),
            "RedCode"
        );
        assert_eq!(project_display_name("/repo/redcode/", Some("")), "redcode");
        assert_eq!(project_display_name("/", None), "/");
    }

    #[test]
    fn redacts_sensitive_tokens_and_credentials() {
        let key_input = "ANTHROPIC_API_KEY=sk-ant-abcdefghijklmnopqrstuvwxyz0123456789";
        let redacted = redact_sensitive_text(key_input);
        assert!(!redacted.contains("sk-ant-"));
        assert!(redacted.contains("[redacted:anthropic-key]"));

        let safe = "Running cargo test --workspace";
        assert_eq!(redact_sensitive_text(safe), safe);
    }

    #[test]
    fn formats_sanitized_monitor_titles() {
        assert_eq!(
            format_monitor_title("\x1b[31mGET https://user:pass@example.com/health?token=secret"),
            "GET https://example.com/health (monitor)"
        );
        assert_eq!(format_monitor_title("   \n\t  "), "monitor");
    }
}
