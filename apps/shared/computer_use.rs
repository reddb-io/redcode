//! Native clients share the same permission checks and display model.
//! Hosts are properties of the connected service, never inferred from the local OS.
use serde_json::{Value, json};
use std::collections::HashSet;

pub const TOOLS: &str = "/api/agent-tools";
pub const CAPABILITY: &str = "agent-tool:computer-use";
pub const DRIVERS: [&str; 4] = ["codex", "claude", "acp", "antigravity"];

pub fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 256
        && id != "."
        && id != ".."
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c))
}
fn label(value: &str) -> String {
    value
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(*c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
        .take(160)
        .collect()
}
fn name(v: &Value) -> Option<String> {
    let s = v.as_str()?;
    (!s.trim().is_empty() && label(s) == s).then(|| s.to_owned())
}

#[derive(Clone, PartialEq)]
pub struct Device {
    pub host: String,
    pub platform: String,
    pub supported: bool,
    pub installed: bool,
    pub enabled: bool,
    pub command: bool,
    pub diagnosis: String,
    pub package: String,
    settings: Value,
}
impl Device {
    pub fn read(snapshot: &Value) -> Option<Self> {
        let v = snapshot.get("data").unwrap_or(snapshot);
        let tool = v["tools"]
            .as_array()?
            .iter()
            .find(|t| t["id"] == "computer-use")?;
        Some(Self {
            host: name(&v["host"]["name"])?,
            platform: label(v["host"]["platform"].as_str().unwrap_or("")),
            installed: tool["installed"].as_bool()?,
            supported: tool["supported"].as_bool()?,
            command: tool["command"]
                .as_array()
                .is_some_and(|cmd| !cmd.is_empty()),
            enabled: tool["settings"]["enabled"].as_bool()?,
            settings: tool["settings"].clone(),
            package: label(tool["package"].as_str().unwrap_or("")),
            diagnosis: label(tool["diagnosis"].as_str().unwrap_or("")),
        })
    }
    pub fn ready(&self) -> bool {
        self.supported && self.installed && self.enabled && self.command
    }
    pub fn status(&self) -> &'static str {
        if !self.supported {
            "Unsupported"
        } else if !self.installed {
            "Not installed"
        } else if !self.command {
            "Missing command"
        } else if !self.enabled {
            "Disabled"
        } else {
            "Enabled"
        }
    }
    pub fn summary(&self) -> String {
        let custom = if self.settings.get("command").is_some() {
            " · custom command"
        } else {
            ""
        };
        format!(
            "{} · {} · {}{custom}",
            self.host,
            self.platform,
            self.status()
        )
    }
    pub fn operations(&self, dir: &str) -> Vec<Operation> {
        let mut list = Vec::new();
        if self.supported && !self.installed {
            list.push(Operation::Install)
        }
        if self.installed {
            list.push(Operation::Diagnose)
        }
        if self.enabled || self.supported && self.installed && self.command {
            list.push(Operation::Enable(!self.enabled))
        }
        if self.ready() && absolute(dir) {
            list.extend(DRIVERS.map(|driver| Operation::Launch(driver, dir.to_string())));
        }
        list
    }
    pub fn confirm(&self, op: &Operation) -> String {
        let host = &self.host;
        match op {
            Operation::Install => format!(
                "Install {} on {host}? This downloads software. Access stays disabled until enabled.",
                self.package
            ),
            Operation::Enable(true) => format!(
                "Enable Computer Use on {host}? Authorized runs can observe the screen and control input. Review the host before starting a run."
            ),
            Operation::Enable(false) => {
                format!("Disable Computer Use on {host}? Revoke active runs separately.")
            }
            Operation::Launch(driver, dir) => format!(
                "Allow a new {driver} run in {} to view the screen and control input on {host}? Only this run will receive the binding.",
                label(dir)
            ),
            Operation::Diagnose => format!("Check the installed command on {host}."),
        }
    }
    // The server replaces the settings object. Keep custom commands and timeouts intact.
    pub fn prepare(
        &self,
        fresh: &Value,
        op: &Operation,
    ) -> Result<(&'static str, Option<Value>), &'static str> {
        let next = Device::read(fresh).ok_or("Computer Use is unavailable on this server.")?;
        if next.settings != self.settings
            || next.host != self.host
            || next.platform != self.platform
            || next.package != self.package
            || next.command != self.command
            || next.installed != self.installed
            || next.supported != self.supported
        {
            return Err("The host or tool settings changed. Refresh and review again.");
        }
        let dir = if let Operation::Launch(_, dir) = op {
            dir.as_str()
        } else {
            ""
        };
        if !self.operations(dir).contains(op) {
            return Err("This action is unavailable. Refresh the device.");
        }
        Ok(match op {
            Operation::Install => ("/api/agent-tools/computer-use/install", None),
            Operation::Diagnose => ("/api/agent-tools/computer-use/probe", None),
            Operation::Enable(enabled) => {
                let mut settings = self.settings.clone();
                settings["enabled"] = json!(enabled);
                (
                    "/api/agent-tools/config",
                    Some(json!({"id":"computer-use","settings":settings})),
                )
            }
            Operation::Launch(driver, dir) => (
                "/api/harness/runs",
                Some(
                    json!({"driver":driver,"directory":dir,"permissionMode":"default","computerUse":{"hostID":self.host,"capabilityID":CAPABILITY}}),
                ),
            ),
        })
    }
}
fn absolute(dir: &str) -> bool {
    !dir.chars().any(char::is_control)
        && (dir.starts_with('/')
            || dir.starts_with(r"\\")
            || matches!(
                dir.as_bytes(),
                [b'a'..=b'z' | b'A'..=b'Z', b':', b'/' | b'\\', ..]
            ))
}
#[derive(Clone, PartialEq)]
pub enum Operation {
    Install,
    Diagnose,
    Enable(bool),
    Launch(&'static str, String),
}
impl Operation {
    pub fn approval_title(&self) -> &'static str {
        match self {
            Self::Install => "Install Computer Use?",
            Self::Diagnose => "Check Computer Use?",
            Self::Enable(true) => "Enable Computer Use?",
            Self::Enable(false) => "Disable Computer Use?",
            Self::Launch(_, _) => "Allow screen and input access?",
        }
    }

    pub fn title(&self) -> String {
        match self {
            Self::Install => "Install".into(),
            Self::Diagnose => "Diagnose".into(),
            Self::Enable(true) => "Enable".into(),
            Self::Enable(false) => "Disable".into(),
            Self::Launch(driver, _) => format!("Start {driver} with Computer Use"),
        }
    }
}

#[derive(Clone, PartialEq)]
pub struct Binding {
    pub run: String,
    pub host: String,
}
impl Binding {
    pub fn read(run: &Value) -> Option<Self> {
        let id = run["id"].as_str()?;
        let grant = &run["computerUse"];
        if !safe_id(id) || grant["capabilityID"] != CAPABILITY {
            return None;
        }
        Some(Self {
            run: id.to_owned(),
            host: name(&grant["hostID"])?,
        })
    }
    pub fn path(&self) -> String {
        format!("/api/harness/runs/{}/computer-use", self.run)
    }
    pub fn revoked(&self, reply: &Value) -> bool {
        reply["id"] == self.run && reply["computerUse"].is_null()
    }
    pub fn confirm(&self) -> String {
        format!(
            "Revoke input and screen access on {} for run {}? In-flight Computer Use calls will stop.",
            self.host, self.run
        )
    }
}

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Filter {
    #[default]
    All,
    Active,
    Issues,
}
impl Filter {
    pub const ITEMS: [(Self, &'static str); 3] = [
        (Self::All, "All"),
        (Self::Active, "Running"),
        (Self::Issues, "Problems"),
    ];
}
pub struct Event {
    pub run: String,
    pub driver: String,
    pub title: String,
    pub status: &'static str,
    pub cursor: i64,
    pub surface: &'static str,
}
impl Event {
    pub fn metadata(&self, all_runs: bool) -> String {
        let mut fields = vec![self.surface];
        if all_runs {
            fields.extend(
                [self.driver.as_str(), self.run.as_str()]
                    .into_iter()
                    .filter(|v| !v.is_empty()),
            );
        }
        format!("{} · #{}", fields.join(" · "), self.cursor)
    }
}

pub const REVOKE_TITLE: &str = "Revoke Computer Use?";
pub const OFFLINE_HINT: &str = "Check the connection and server version. Retrying automatically.";

pub fn timeline(detail: &Value, filter: Filter) -> Vec<Event> {
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    for event in detail["events"].as_array().into_iter().flatten().rev() {
        let tool = &event["tool"];
        let Some(id) = tool["id"].as_str().filter(|v| !v.is_empty()) else {
            continue;
        };
        let run = event["runID"].as_str().unwrap_or("");
        if !seen.insert((run, id)) {
            continue;
        }
        let status = match tool["status"].as_str() {
            Some("running") => "Running",
            Some("succeeded") => "Completed",
            Some("failed") => "Failed",
            Some("stopped") => "Stopped",
            _ => "Unknown",
        };
        if filter == Filter::Active && status != "Running"
            || filter == Filter::Issues && !matches!(status, "Stopped" | "Failed")
        {
            continue;
        }
        let raw = tool["name"].as_str().unwrap_or("Tool");
        let kind = raw.to_ascii_lowercase().replace('-', "_");
        let surface = if kind.contains("computer_use")
            || kind.contains("cua_repl")
            || kind.starts_with("computer_")
        {
            "Computer Use"
        } else if kind.contains("browser") || kind.contains("chrome") || kind.contains("playwright")
        {
            "Browser"
        } else {
            "Tool"
        };
        // Tool output, arguments, screen captures and tickets never reach this projection.
        let title = if surface == "Computer Use" && kind.ends_with("observe") {
            "Observe screen".into()
        } else if surface == "Computer Use" && kind.ends_with("interact") {
            "Interact with desktop".into()
        } else if kind.ends_with("cua_repl.js") {
            "Desktop action".into()
        } else {
            label(raw)
        };
        items.push(Event {
            run: run.to_owned(),
            driver: label(event["driver"].as_str().unwrap_or("")),
            title,
            status,
            surface,
            cursor: event["cursor"].as_i64().unwrap_or_default(),
        });
        if items.len() == 40 {
            break;
        }
    }
    items
}

/// A revision covers status changes to existing tool calls as well as newly inserted calls.
pub fn watch_path(run: Option<&str>, cursor: &str) -> Option<String> {
    if run.is_some_and(|s| !safe_id(s)) || (!cursor.is_empty() && !valid_revision(cursor)) {
        return None;
    }
    let mut path = format!("/api/harness/tool-activity?cursor={cursor}");
    if let Some(id) = run {
        path.push_str("&runID=");
        path.push_str(id);
    }
    Some(path)
}
fn valid_revision(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|c| c.is_ascii_hexdigit())
}
pub fn revision<'a>(data: &'a Value, run: Option<&str>) -> Option<&'a str> {
    let cursor = data["cursor"].as_str()?;
    let events = data["events"].as_array()?;
    if !valid_revision(cursor)
        || events.len() > 80
        || !events.iter().all(|event| {
            event["runID"]
                .as_str()
                .is_some_and(|id| safe_id(id) && run.is_none_or(|r| id == r))
        })
    {
        return None;
    }
    Some(cursor)
}

// Only packaged siblings can host a browser. Never look on PATH or in the workspace.
pub fn preview_command() -> Result<std::process::Command, &'static str> {
    if !cfg!(windows) {
        return Err("Browser preview requires Windows and WebView2.");
    }
    let exe = std::env::current_exe().map_err(|_| "Desktop location unavailable.")?;
    let parent = exe.parent().ok_or("Desktop location unavailable.")?;
    let base = if matches!(
        parent.file_name().and_then(|n| n.to_str()),
        Some("desktop-rune" | "desktop-native")
    ) {
        parent.parent().unwrap_or(parent)
    } else {
        parent
    };
    let mut cmd = std::process::Command::new(base.join("redcode-preview.exe"));
    cmd.env_remove("REDCODE_PASSWORD")
        .env_remove("OPENCODE_SERVER_PASSWORD")
        .env_remove("REDCODE_SERVER_PASSWORD");
    Ok(cmd)
}
