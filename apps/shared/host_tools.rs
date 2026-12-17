//! Settings contract shared by both desktop renderers. Keep command arguments out of the UI and logs.
use serde_json::{Value, json};

#[derive(Default)]
pub struct Tools {
    pub host: String,
    pub items: Vec<Tool>,
    pub note: &'static str,
    pub busy: bool,
    seq: u64,
}
pub struct Tool {
    pub id: &'static str,
    pub title: &'static str,
    pub installed: bool,
    pub supported: bool,
    pub enabled: bool,
    pub needs_attention: bool,
    settings: Value,
}
#[derive(Clone)]
pub enum Operation {
    Load,
    Configure(Value),
    Install(&'static str),
    Probe(&'static str),
}
impl std::fmt::Debug for Operation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Load => "Load",
            Self::Configure(..) => "Configure",
            Self::Probe(..) => "Probe",
            Self::Install(..) => "Install",
        })
    }
}
impl Tool {
    fn parse(v: &Value) -> Option<Self> {
        let (id, title) = match v["id"].as_str()? {
            "rift" => ("rift", "Rift"),
            "browser-control" => ("browser-control", "Browser Control"),
            "computer-use" => ("computer-use", "Computer Use"),
            "terminal-control" => ("terminal-control", "Terminal Control"),
            _ => return None,
        };
        Some(Self {
            id,
            title,
            installed: v["installed"].as_bool()?,
            supported: v["supported"].as_bool()?,
            enabled: v["settings"]["enabled"].as_bool()?,
            needs_attention: v["diagnosis"].as_str().is_some_and(|msg| !msg.is_empty()),
            settings: v["settings"].clone(),
        })
    }
    pub fn status(&self) -> String {
        let mode = if !self.supported {
            "Unsupported on this host"
        } else if self.installed {
            "Installed"
        } else {
            "Not installed"
        };
        let enabled = if self.enabled { "Enabled" } else { "Disabled" };
        let warning = if self.installed && self.needs_attention {
            " · Check host setup"
        } else {
            ""
        };
        format!("{mode} · {enabled} for agents{warning}")
    }
    pub fn actions(&self) -> Vec<(&'static str, &'static str, Operation)> {
        let mut actions = Vec::new();
        if self.enabled || (self.installed && self.supported) {
            let mut settings = self.settings.clone();
            settings["enabled"] = json!(!self.enabled);
            actions.push((
                "toggle",
                if self.enabled { "Disable" } else { "Enable" },
                Operation::Configure(json!({"id": self.id,"settings":settings})),
            ));
        }
        if self.installed {
            actions.push(("probe", "Check", Operation::Probe(self.id)));
        }
        if self.supported {
            actions.push((
                "install",
                if self.installed {
                    "Reinstall managed version"
                } else {
                    "Install managed version"
                },
                Operation::Install(self.id),
            ));
        }
        actions
    }
}
impl Tools {
    pub fn clear(&mut self) {
        *self = Self {
            seq: self.seq.wrapping_add(1),
            ..Self::default()
        };
    }
    pub fn start(&mut self) -> Option<u64> {
        if self.busy {
            return None;
        }
        self.busy = true;
        self.seq = self.seq.wrapping_add(1);
        self.note = "";
        Some(self.seq)
    }
    pub fn finish(&mut self, seq: u64, result: Option<Value>) {
        if self.seq != seq || !self.busy {
            return;
        }
        self.busy = false;
        let value = result.as_ref().map(|v| v.get("data").unwrap_or(v));
        if let Some((host, tools)) =
            value.and_then(|v| Some((v["host"]["name"].as_str()?, v["tools"].as_array()?)))
        {
            self.host = host.to_owned();
            self.items = tools.iter().filter_map(Tool::parse).collect();
            if self.items.is_empty() {
                self.note = "No supported tool definitions were returned.";
            }
        } else {
            self.items.clear();
            self.note = "Could not confirm tool settings. Refresh before trying again.";
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn enable_preserves_host_options_and_ignores_stale_replies() {
        let mut state = Tools::default();
        let obsolete = state.start().unwrap();
        state.clear();
        let now = state.start().unwrap();
        state.finish(obsolete, None);
        assert!(state.busy);
        let settings =
            json!({"command":["rift","--stdio"],"copyAll":true,"enabled":false,"timeout":24000});
        state.finish(now,Some(json!({"host":{"name":"A"},"tools":[{"id":"rift","settings":settings,"supported":true,"installed":true}]})));
        let actions = state.items[0].actions();
        let Operation::Configure(payload) = &actions[0].2 else {
            panic!()
        };
        let mut expected = settings;
        expected["enabled"] = json!(true);
        assert_eq!(payload, &json!({"id":"rift","settings":expected}));
        assert!(!format!("{:?}", actions[0].2).contains("stdio"));
    }
    #[test]
    fn unsupported_tool_cannot_install_or_enable() {
        let v = json!({"id":"terminal-control","settings":{"enabled":false},"supported":false,"installed":false});
        assert!(Tool::parse(&v).unwrap().actions().is_empty());
    }
}
