//! The desktop navigation contract. Each renderer owns its native controls.
pub const HOME: usize = 0;
pub const SERVER: usize = 1;
pub const AGENTS: usize = 2;
pub const SETTINGS: usize = 3;
pub const HELP: usize = 4;
pub const LABELS: [&str; 5] = ["Home", "Server", "Agents", "Settings", "Help"];
pub const SUPPORT_URL: &str = "https://github.com/reddb-io/redcode/issues/new";
pub const SIDEBAR_MIN_WIDTH: f32 = 208.;
pub const SIDEBAR_DEFAULT_WIDTH: f32 = 272.;
pub const SIDEBAR_MAX_WIDTH: f32 = 400.;
