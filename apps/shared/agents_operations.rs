//! Session fleet and scheduler policies shared by the two native clients.
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn id_ok(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}
fn nonce(prefix: &str) -> String {
    format!(
        "{prefix}_{}_{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    )
}
pub fn run() -> Value {
    json!({"id":nonce("arun")})
}

pub fn timestamp(value: &Value) -> String {
    let Some(ms) = value.as_u64().filter(|n| *n <= 8_640_000_000_000_000) else {
        return "—".into();
    };
    // Convert Unix days to the proleptic Gregorian calendar using 400-year eras.
    let z = ms / 86_400_000 + 719468;
    let era = z / 146097;
    let day = z % 146097;
    let year = (day - day / 1460 + day / 36524 - day / 146096) / 365;
    let ordinal = day - (365 * year + year / 4 - year / 100);
    let m = (5 * ordinal + 2) / 153;
    let d = ordinal - (153 * m + 2) / 5 + 1;
    let month = if m < 10 { m + 3 } else { m - 9 };
    let y = era * 400 + year + u64::from(month < 3);
    format!(
        "{y:04}-{month:02}-{d:02} {:02}:{:02} UTC",
        (ms / 3600000) % 24,
        (ms / 60000) % 60
    )
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Trigger {
    #[default]
    Interval,
    Once,
    Fixed,
    Event,
}
impl Trigger {
    pub const ALL: [Self; 4] = [Self::Interval, Self::Once, Self::Fixed, Self::Event];
    pub fn label(self) -> &'static str {
        match self {
            Self::Interval => "Interval",
            Self::Once => "Once",
            Self::Fixed => "Fixed time",
            Self::Event => "MCP event",
        }
    }
    pub fn fields(self) -> &'static [&'static str] {
        match self {
            Self::Interval => &["Title", "Every (minutes)", "Instruction"],
            Self::Once => &["Title", "Start in (minutes)", "Instruction"],
            Self::Fixed => &[
                "Title",
                "Time (HH:MM)",
                "Instruction",
                "Time zone (e.g. America/Sao_Paulo)",
                "Weekdays (1 = Mon, 7 = Sun)",
            ],
            Self::Event => &["Title", "MCP server", "Instruction", "Event name"],
        }
    }
    pub fn defaults(self) -> [&'static str; 5] {
        match self {
            Self::Once => ["", "30", "", "", ""],
            Self::Interval => ["", "15", "", "", ""],
            Self::Fixed => ["", "09:00", "", "UTC", "1,2,3,4,5"],
            Self::Event => [""; 5],
        }
    }
    pub fn create(self, args: &[&str], process: &str) -> Result<Value, &'static str> {
        let args = args.iter().map(|s| s.trim()).collect::<Vec<_>>();
        if args.len() < self.fields().len()
            || args[..self.fields().len()].iter().any(|s| s.is_empty())
        {
            return Err("Complete all schedule fields.");
        }
        if args[0].chars().count() > 160 || args[2].chars().count() > 16000 {
            return Err("Use up to 160 characters for the title and 16000 for the instruction.");
        }
        let schedule = match self {
            Self::Once | Self::Interval => {
                let minutes = args[1]
                    .parse::<u64>()
                    .ok()
                    .filter(|n| (1..=525600).contains(n))
                    .ok_or("Enter 1 to 525600 whole minutes.")?;
                if self == Self::Once {
                    let now = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map_err(|_| "System time is unavailable.")?
                        .as_millis() as u64;
                    json!({"type":"once","at":now+minutes*60000})
                } else {
                    json!({"type":"interval","everyMs":minutes*60000})
                }
            }
            Self::Fixed => {
                let time = args[1];
                let (hour, min) = time.split_once(':').ok_or("Use HH:MM in 24-hour time.")?;
                if hour.len() != 2
                    || min.len() != 2
                    || !hour.bytes().chain(min.bytes()).all(|b| b.is_ascii_digit())
                    || hour > "23"
                    || min > "59"
                {
                    return Err("Use HH:MM in 24-hour time.");
                }
                let zone = args[3];
                if zone.len() > 100
                    || !zone.as_bytes()[0].is_ascii_alphabetic()
                    || !zone
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_+-/".contains(&b))
                {
                    return Err("Use a named time zone such as UTC.");
                }
                let days = args[4]
                    .split(',')
                    .map(|s| s.trim().parse::<u8>().ok().filter(|n| (1..=7).contains(n)))
                    .collect::<Option<BTreeSet<_>>>()
                    .ok_or("Use comma-separated weekdays from 1 to 7.")?;
                json!({"type":"fixed_time","timeOfDay":time,"timeZone":zone,"weekdays":days})
            }
            Self::Event => {
                if args[1].chars().count() > 160 || args[3].chars().count() > 256 {
                    return Err("Check the MCP server and event names.");
                }
                json!({"type":"mcp_event","server":args[1],"event":args[3]})
            }
        };
        let mut body =
            json!({"id":nonce("auto"),"title":args[0],"prompt":args[2],"schedule":schedule});
        let name = process.trim();
        if !name.is_empty() {
            if self == Self::Event {
                return Err("Process conditions require a time schedule.");
            }
            body["condition"] = json!({"probe":{"type":"process","name":name,"state":"running"},"when":"matches","mode":"on_match"});
        }
        Ok(body)
    }
}
pub fn schedule_label(v: &Value) -> String {
    let schedule = &v["schedule"];
    let name = v["trigger"]
        .as_str()
        .or_else(|| schedule["type"].as_str())
        .or_else(|| schedule.as_str())
        .unwrap_or("manual");
    let mut text = match name {
        "interval" => schedule["everyMs"]
            .as_u64()
            .map(|ms| format!("Every {} min", ms / 60000))
            .unwrap_or("Interval".into()),
        "fixed_time" => match (
            schedule["timeOfDay"].as_str(),
            schedule["timeZone"].as_str(),
        ) {
            (Some(time), Some(zone)) => format!("{time} · {zone}"),
            _ => "Fixed time".into(),
        },
        "mcp_event" => match (
            v["event"]["server"]
                .as_str()
                .or_else(|| schedule["server"].as_str()),
            v["event"]["name"]
                .as_str()
                .or_else(|| schedule["event"].as_str()),
        ) {
            (Some(server), Some(event)) => format!("MCP · {server} / {event}"),
            _ => "MCP event".into(),
        },
        "once" => "Once".into(),
        _ => name.to_owned(),
    };
    if v["conditional"] == true || v["condition"].is_object() {
        text.push_str(" · Conditional")
    }
    text
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bulk {
    Archive,
    Interrupt,
}
impl Bulk {
    pub fn label(self) -> &'static str {
        match self {
            Self::Archive => "Archive",
            Self::Interrupt => "Interrupt",
        }
    }
}

#[derive(Default, Clone)]
pub struct Selection {
    pub ids: BTreeSet<String>,
    pub review: Option<(Bulk, Vec<String>)>,
}
impl Selection {
    pub fn toggle(&mut self, id: &str) {
        if self.review.is_none() && id_ok(id) && !self.ids.remove(id) {
            self.ids.insert(id.into());
        }
    }
    pub fn prepare(&mut self, op: Bulk, visible: &[String]) {
        let ids = visible
            .iter()
            .filter(|id| self.ids.contains(*id))
            .cloned()
            .collect::<BTreeSet<_>>();
        if !ids.is_empty() {
            self.review = Some((op, ids.into_iter().collect()));
        }
    }
    pub fn finish(&mut self, done: &BTreeSet<String>) -> String {
        let total = self.review.take().map_or(0, |(_, v)| v.len());
        self.ids.retain(|id| !done.contains(id));
        format!(
            "{} completed · {} skipped or failed",
            done.len(),
            total.saturating_sub(done.len())
        )
    }
}

// The selection is an upper bound. New sessions never enter a confirmed batch.
// Archiving requires complete activity and attention data, including child sessions.
pub fn eligible(
    op: Bulk,
    ids: &[String],
    sessions: &Value,
    active: &Value,
    attention: &Value,
) -> BTreeSet<String> {
    let rows = sessions.get("data").unwrap_or(sessions);
    let busy = active.get("data").unwrap_or(active);
    let (Some(rows), Some(busy)) = (rows.as_array(), busy.as_object()) else {
        return BTreeSet::new();
    };
    let mut parents = BTreeMap::new();
    for s in rows {
        if let Some(id) = s["id"].as_str() {
            parents.insert(id, s["parentID"].as_str());
        }
    }
    let mut result = ids
        .iter()
        .filter(|id| id_ok(id) && parents.contains_key(id.as_str()))
        .cloned()
        .collect::<BTreeSet<_>>();
    if op == Bulk::Interrupt {
        result.retain(|id| busy.contains_key(id));
        return result;
    }
    let Some(waiting) = attention["data"].as_array() else {
        return BTreeSet::new();
    };
    if [sessions, active, attention].iter().any(|v| {
        v.get("unavailable")
            .is_some_and(|r| r.as_array().is_none_or(|a| !a.is_empty()))
    }) {
        return BTreeSet::new();
    }
    let mut blocked = busy.keys().map(String::as_str).collect::<Vec<_>>();
    for row in waiting {
        let s = &row["session"];
        let Some(id) = s["id"].as_str() else {
            return BTreeSet::new();
        };
        parents.entry(id).or_insert_with(|| s["parentID"].as_str());
        blocked.push(id);
    }
    for id in blocked {
        let mut seen = BTreeSet::new();
        let mut cursor = Some(id);
        while let Some(id) = cursor {
            if !seen.insert(id) {
                return BTreeSet::new();
            }
            result.remove(id);
            let Some(parent) = parents.get(id) else {
                return BTreeSet::new();
            };
            cursor = *parent;
        }
    }
    result
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EnvironmentAction {
    Start,
    Stop,
    Register,
}
impl EnvironmentAction {
    pub fn label(self) -> &'static str {
        match self {
            Self::Start => "Start",
            Self::Stop => "Stop",
            Self::Register => "Register worker",
        }
    }
    pub fn path(self, id: &str) -> String {
        let name = match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Register => "register",
        };
        format!("/api/worker-environments/{id}/{name}")
    }
    pub fn allowed(self, env: &Value) -> bool {
        match self {
            Self::Start => {
                env["phase"] == "complete"
                    && matches!(
                        env["state"].as_str(),
                        Some("stopped" | "archived" | "reconcile")
                    )
            }
            Self::Stop => matches!(
                env["state"].as_str(),
                Some("ready" | "failed" | "reconcile")
            ),
            Self::Register => env["state"] == "ready",
        }
    }
    pub fn targets(env: &Value) -> impl Iterator<Item = Self> + '_ {
        [Self::Start, Self::Stop, Self::Register]
            .into_iter()
            .filter(move |op| env["id"].as_str().is_some_and(id_ok) && op.allowed(env))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn worker_lifecycle_is_bound_to_state_and_phase() {
        use EnvironmentAction::*;
        let mut env = json!({"id":"dev","state":"stopped","phase":"setup"});
        assert_eq!(EnvironmentAction::targets(&env).count(), 0);
        env["phase"] = json!("complete");
        assert_eq!(
            EnvironmentAction::targets(&env).collect::<Vec<_>>(),
            [Start]
        );
        env["state"] = json!("ready");
        assert_eq!(
            EnvironmentAction::targets(&env).collect::<Vec<_>>(),
            [Stop, Register]
        );
        env["id"] = json!("");
        assert_eq!(EnvironmentAction::targets(&env).count(), 0);
    }
    #[test]
    fn schedules_follow_server_contract() {
        assert_eq!(timestamp(&json!(0)), "1970-01-01 00:00 UTC");
        assert_eq!(timestamp(&json!(1709164800000u64)), "2024-02-29 00:00 UTC");
        let fixed = Trigger::Fixed
            .create(
                &["Review", "09:05", "Summarize", "America/Sao_Paulo", "5,1,1"],
                "editor",
            )
            .unwrap();
        assert_eq!(
            fixed["schedule"],
            json!({"type":"fixed_time","timeOfDay":"09:05","timeZone":"America/Sao_Paulo","weekdays":[1,5]})
        );
        assert_eq!(fixed["condition"]["probe"]["state"], "running");
        assert!(
            Trigger::Fixed
                .create(&["Review", "24:01", "Run", "UTC", "1"], "")
                .is_err()
        );
        assert!(
            Trigger::Fixed
                .create(&["Review", "00:01", "Run", "UTC", "0"], "")
                .is_err()
        );
        assert!(Trigger::Interval.create(&["T", "0", "P"], "").is_err());
        assert_eq!(
            Trigger::Interval.create(&["T", "15", "P"], "").unwrap()["schedule"]["everyMs"],
            900000
        );
        assert!(Trigger::Once.create(&["T", "5", "P"], "").unwrap()["schedule"]["at"].is_u64());
        assert_eq!(
            Trigger::Event
                .create(&["T", "docs", "P", "update"], "")
                .unwrap()["schedule"]["event"],
            "update"
        );
        assert!(run()["id"].as_str().unwrap().starts_with("arun_"));
    }
    #[test]
    fn bulk_never_includes_hidden_or_new_targets_and_keeps_failures() {
        let mut s = Selection::default();
        for id in ["parent", "other", "hidden"] {
            s.toggle(id);
        }
        s.prepare(Bulk::Archive, &["parent".into(), "other".into()]);
        let ids = &s.review.as_ref().unwrap().1;
        let sessions =
            json!({"data":[{"id":"parent"},{"id":"other"},{"id":"hidden"},{"id":"new"}]});
        let waiting = json!({"data":[{"session":{"id":"child","parentID":"parent"}}]});
        let done = eligible(Bulk::Archive, ids, &sessions, &json!({"data":{}}), &waiting);
        assert_eq!(done, BTreeSet::from(["other".to_owned()]));
        assert!(
            eligible(
                Bulk::Archive,
                ids,
                &sessions,
                &json!({"data":{}}),
                &json!({"data":[],"unavailable":[{}]})
            )
            .is_empty()
        );
        assert_eq!(
            eligible(
                Bulk::Interrupt,
                ids,
                &sessions,
                &json!({"data":{"parent":{},"new":{}}}),
                &Value::Null
            ),
            BTreeSet::from(["parent".into()])
        );
        s.finish(&done);
        assert_eq!(s.ids, BTreeSet::from(["hidden".into(), "parent".into()]));
    }
}
