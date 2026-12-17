//! Persistent local workspace preferences (scheme, density, motion, split widths, open tabs).

use crate::state::InspectorTab;
use redcode_client::ModelRef;
use reddb_design_system_gpui::{Density, MotionLevel, Scheme};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub use crate::desktop_navigation::{SIDEBAR_DEFAULT_WIDTH, SIDEBAR_MAX_WIDTH, SIDEBAR_MIN_WIDTH};

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedServer {
    pub id: String,
    pub label: String,
    pub url: String,
    #[serde(default)]
    pub password: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SshTarget {
    pub id: String,
    pub label: String,
    pub host: String,
    #[serde(default = "default_ssh_port")]
    pub port: u16,
    #[serde(default)]
    pub user: String,
    #[serde(default)]
    pub directory: String,
}

fn default_ssh_port() -> u16 {
    22
}

fn default_conversation_width() -> String {
    "comfortable".into()
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedTabs {
    pub open: Vec<String>,
    pub selected: Option<String>,
    pub pins: Vec<String>,
    pub drafts: BTreeMap<String, String>,
    pub contexts: BTreeMap<String, crate::app::rich_context::SavedContext>,
    pub new_draft: Option<(Option<String>, String)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DesktopPrefs {
    pub scheme: String,
    pub density: String,
    pub motion: String,
    pub sidebar_open: bool,
    pub sidebar_width: f32,
    pub inspector_open: bool,
    pub inspector_width: f32,
    pub inspector_tab: String,
    pub open_inspector_tabs: Vec<String>,
    pub open_tabs: Vec<String>,
    pub selected_session_id: Option<String>,
    pub auto_approve: bool,
    pub show_system_notices: bool,
    pub send_on_enter: bool,
    pub follow_up_queue: bool,
    pub notifications_enabled: bool,
    pub sound_enabled: bool,
    pub voice_enabled: bool,
    pub timeline_detail: String,
    pub disabled_extensions: Vec<String>,
    pub saved_servers: Vec<SavedServer>,
    pub custom_shortcuts: BTreeMap<String, String>,
    #[serde(default)]
    pub favorite_models: Vec<String>,
    #[serde(default)]
    pub recent_models: Vec<String>,
    #[serde(default)]
    pub agent_models: BTreeMap<String, ModelRef>,
    #[serde(default = "default_true")]
    pub auto_spawn_daemon: bool,
    #[serde(default)]
    pub quit_daemon_on_exit: bool,
    #[serde(default)]
    pub pinned_sessions: Vec<String>,
    #[serde(default)]
    pub window_width: Option<f32>,
    #[serde(default)]
    pub window_height: Option<f32>,
    #[serde(default)]
    pub session_drafts: BTreeMap<String, String>,
    pub contexts: BTreeMap<String, crate::app::rich_context::SavedContext>,
    pub new_draft: Option<(Option<String>, String)>,
    pub tab_scope: Option<String>,
    pub parked_tabs: BTreeMap<String, SavedTabs>,
    #[serde(default = "default_conversation_width")]
    pub conversation_width: String,
    #[serde(default = "default_true")]
    pub notify_agent: bool,
    #[serde(default = "default_true")]
    pub notify_permissions: bool,
    #[serde(default = "default_true")]
    pub notify_errors: bool,
    #[serde(default)]
    pub ssh_targets: Vec<SshTarget>,
}

impl Default for DesktopPrefs {
    fn default() -> Self {
        Self {
            scheme: "dark".into(),
            density: "compact".into(),
            motion: "tactile".into(),
            sidebar_open: true,
            sidebar_width: SIDEBAR_DEFAULT_WIDTH,
            inspector_open: true,
            inspector_width: 440.0,
            inspector_tab: "review".into(),
            open_inspector_tabs: vec!["review".into()],
            open_tabs: Vec::new(),
            selected_session_id: None,
            auto_approve: false,
            show_system_notices: false,
            send_on_enter: true,
            follow_up_queue: false,
            notifications_enabled: true,
            sound_enabled: false,
            voice_enabled: false,
            timeline_detail: "balanced".into(),
            disabled_extensions: Vec::new(),
            saved_servers: Vec::new(),
            custom_shortcuts: BTreeMap::new(),
            favorite_models: Vec::new(),
            recent_models: Vec::new(),
            agent_models: BTreeMap::new(),
            auto_spawn_daemon: true,
            quit_daemon_on_exit: false,
            pinned_sessions: Vec::new(),
            window_width: None,
            window_height: None,
            session_drafts: BTreeMap::new(),
            contexts: BTreeMap::new(),
            new_draft: None,
            tab_scope: None,
            parked_tabs: BTreeMap::new(),
            conversation_width: default_conversation_width(),
            notify_agent: true,
            notify_permissions: true,
            notify_errors: true,
            ssh_targets: Vec::new(),
        }
    }
}

impl DesktopPrefs {
    pub fn parsed_scheme(&self) -> Scheme {
        match self.scheme.as_str() {
            "light" => Scheme::Light,
            _ => Scheme::Dark,
        }
    }

    pub fn parsed_density(&self) -> Density {
        match self.density.as_str() {
            "tiny" => Density::Tiny,
            "comfortable" => Density::Comfortable,
            "spacious" => Density::Spacious,
            _ => Density::Compact,
        }
    }

    pub fn parsed_motion(&self) -> MotionLevel {
        match self.motion.as_str() {
            "calm" => MotionLevel::Calm,
            "expressive" => MotionLevel::Expressive,
            "playful" => MotionLevel::Playful,
            _ => MotionLevel::Tactile,
        }
    }

    pub fn parsed_inspector_tab(&self) -> InspectorTab {
        InspectorTab::from_id(&self.inspector_tab).unwrap_or(InspectorTab::Review)
    }

    pub fn set_inspector_tab(&mut self, tab: InspectorTab) {
        self.inspector_tab = tab.id().to_owned();
    }

    pub fn set_scheme(&mut self, scheme: Scheme) {
        self.scheme = match scheme {
            Scheme::Light => "light".into(),
            Scheme::Dark => "dark".into(),
        };
    }

    pub fn set_density(&mut self, density: Density) {
        self.density = match density {
            Density::Tiny => "tiny".into(),
            Density::Compact => "compact".into(),
            Density::Comfortable => "comfortable".into(),
            Density::Spacious => "spacious".into(),
        };
    }

    pub fn set_motion(&mut self, motion: MotionLevel) {
        self.motion = match motion {
            MotionLevel::Calm => "calm".into(),
            MotionLevel::Tactile => "tactile".into(),
            MotionLevel::Expressive => "expressive".into(),
            MotionLevel::Playful => "playful".into(),
        };
    }
}

pub fn default_prefs_path() -> Option<PathBuf> {
    if let Ok(explicit) = std::env::var("REDCODE_DESKTOP_PREFS")
        && !explicit.trim().is_empty()
    {
        return Some(PathBuf::from(explicit));
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)?;
    Some(home.join(".red").join("code").join("desktop-gpui.json"))
}

pub async fn load_prefs_from_async(path: &Path) -> DesktopPrefs {
    tokio::fs::read_to_string(path)
        .await
        .ok()
        .and_then(|raw| serde_json::from_str::<DesktopPrefs>(&raw).ok())
        .unwrap_or_default()
}

pub async fn load_prefs_async() -> DesktopPrefs {
    match default_prefs_path() {
        Some(path) => load_prefs_from_async(&path).await,
        None => DesktopPrefs::default(),
    }
}

pub async fn save_prefs_to_async(path: &Path, prefs: &DesktopPrefs) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let json = serde_json::to_string_pretty(prefs)
        .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;
    tokio::fs::write(path, json).await
}

pub async fn save_prefs_async(prefs: &DesktopPrefs) {
    if let Some(path) = default_prefs_path() {
        let _ = save_prefs_to_async(&path, prefs).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn round_trips_desktop_preferences_on_disk() {
        let dir =
            std::env::temp_dir().join(format!("redcode-gpui-prefs-test-{}", std::process::id()));
        let file = dir.join("desktop-gpui.json");
        let _ = tokio::fs::remove_dir_all(&dir).await;

        let mut prefs = DesktopPrefs::default();
        prefs.set_scheme(Scheme::Light);
        prefs.set_density(Density::Tiny);
        prefs.set_motion(MotionLevel::Expressive);
        prefs.sidebar_width = 290.0;
        prefs.inspector_width = 480.0;
        prefs.open_tabs = vec!["ses_a".into(), "ses_b".into()];
        prefs.selected_session_id = Some("ses_b".into());
        prefs.auto_approve = true;
        prefs.show_system_notices = true;
        prefs.favorite_models = vec!["gpt-5.4".into()];
        prefs.recent_models = vec!["gpt-5.4".into(), "claude-sonnet-4".into()];
        prefs.agent_models.insert(
            "build".into(),
            ModelRef::new("openai", "gpt-5.4", Some("high".into())),
        );
        prefs.auto_spawn_daemon = false;

        save_prefs_to_async(&file, &prefs)
            .await
            .expect("save prefs");
        let loaded = load_prefs_from_async(&file).await;
        assert_eq!(loaded, prefs);
        assert_eq!(loaded.parsed_scheme(), Scheme::Light);
        assert_eq!(loaded.parsed_density(), Density::Tiny);
        assert_eq!(loaded.parsed_motion(), MotionLevel::Expressive);

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }
}
