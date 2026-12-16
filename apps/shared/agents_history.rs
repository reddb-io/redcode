//! One service query and interpretation for both native Agents clients.
use serde_json::Value;
use std::{
    collections::BTreeMap,
    time::{SystemTime, UNIX_EPOCH},
};

pub const PERIODS: [(&str, u32); 5] = [("All", 0), ("24h", 1), ("7d", 7), ("30d", 30), ("90d", 90)];
pub fn stats_path(days: u32) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    range_path(days, now)
}
fn range_path(days: u32, now: u64) -> String {
    let mut path =
        "/api/experimental/session/stats?series=daily&tools=summary&timezone=UTC".to_owned();
    if days > 0 {
        // A rolling day is exactly 24 hours. Longer views include today and the
        // preceding calendar dates. Subtracting whole durations adds an extra bar.
        const DAY: u64 = 86_400_000;
        let from = if days == 1 {
            now.saturating_sub(DAY)
        } else {
            (now / DAY).saturating_sub(u64::from(days) - 1) * DAY
        };
        path.push_str(&format!("&from={from}&to={now}"));
    }
    path
}
#[derive(Clone, Debug, Default)]
pub struct Day {
    pub date: String,
    pub sessions: Option<f64>,
    pub cost: Option<f64>,
    pub tokens: Option<f64>,
    pub steps: Option<f64>,
}
pub fn number(n: Option<f64>) -> String {
    n.map_or_else(|| "—".to_owned(), |v| format!("{v:.0}"))
}
pub fn dollars(n: Option<f64>) -> String {
    n.map_or_else(
        || "—".to_owned(),
        |v| {
            if v > 0. && v < 0.01 {
                format!("${v:.4}")
            } else {
                format!("${v:.2}")
            }
        },
    )
}
pub fn tokens(v: &Value) -> Option<f64> {
    let parts = [
        &v["input"],
        &v["output"],
        &v["reasoning"],
        &v["cache"]["read"],
        &v["cache"]["write"],
    ];
    parts.iter().map(|n| n.as_f64()).sum()
}
pub fn daily(stats: &Value) -> Vec<Day> {
    let root = stats.get("data").unwrap_or(stats);
    let mut days = BTreeMap::new();
    for key in ["activity", "series"] {
        for item in root[key].as_array().into_iter().flatten() {
            let Some(date) = item["date"].as_str() else {
                continue;
            };
            if date.len() != 10
                || !date.bytes().enumerate().all(|(i, c)| {
                    if i == 4 || i == 7 {
                        c == b'-'
                    } else {
                        c.is_ascii_digit()
                    }
                })
            {
                continue;
            }
            let day = days.entry(date).or_insert_with(|| Day {
                date: date.into(),
                ..Default::default()
            });
            day.steps = item["steps"].as_f64().or(day.steps);
            if key == "series" {
                day.sessions = item["sessions"].as_f64().filter(|n| *n >= 0.);
                day.tokens = tokens(&item["tokens"]);
                day.cost = item["cost"].as_f64();
            }
        }
    }
    days.into_values().collect()
}

/// A single timeline with independently scaled values. Missing points break the line.
pub struct Overlay {
    pub points: Vec<(Option<f32>, Option<f32>)>,
    pub back_label: String,
    pub line_label: String,
    pub range: String,
}
impl Overlay {
    pub fn new(days: &[Day], spend: bool) -> Option<Self> {
        let days = &days[days.len().saturating_sub(90)..];
        let amount = |d: &Day| if spend { d.cost } else { d.tokens };
        let sessions = days.iter().filter_map(|d| d.sessions).reduce(f64::max)?;
        let peak = days.iter().filter_map(amount).reduce(f64::max)?;
        let scale = |v: f64, max: f64| {
            if max > 0. {
                (v / max).clamp(0., 1.) as f32
            } else {
                0.
            }
        };
        let points = days
            .iter()
            .map(|d| {
                (
                    d.sessions.map(|v| scale(v, sessions)),
                    amount(d).map(|v| scale(v, peak)),
                )
            })
            .collect();
        Some(Self {
            points,
            back_label: format!("Sessions · peak {}", number(Some(sessions))),
            line_label: if spend {
                format!("Spend · peak {}", dollars(Some(peak)))
            } else {
                format!("Tokens · peak {}", number(Some(peak)))
            },
            range: format!(
                "{} – {} · UTC · Independent scales",
                days.first()?.date,
                days.last()?.date
            ),
        })
    }
    // Each day is a band of tightly spaced cells. Increase cell density with
    // available width so a short time range never produces isolated dots.
    pub fn draw(
        &self,
        width: f32,
        height: f32,
        mut cell: impl FnMut([f32; 4]),
        mut line: impl FnMut([f32; 2], [f32; 2]),
    ) {
        let w = width.max(1.);
        let h = (height - 12.).max(1.);
        let band = w / self.points.len() as f32;
        let columns = (band / 8.).floor().max(1.) as usize;
        let dx = band / columns as f32;
        let rows = (h / 8.).round().max(1.) as usize;
        let dy = h / rows as f32;
        let side = (dx.min(dy) * 0.78).max(0.5);
        for (i, (sessions, _)) in self.points.iter().enumerate() {
            let Some(level) = sessions else {
                continue;
            };
            for j in 0..(*level * rows as f32).ceil() as usize {
                for k in 0..columns {
                    let x = i as f32 * band + (k as f32 + 0.5) * dx;
                    let y = 6. + h - (j as f32 + 0.5) * dy;
                    cell([x - side / 2., y - side / 2., side, side]);
                }
            }
        }
        let mut prior = None;
        for (i, (_, value)) in self.points.iter().enumerate() {
            let Some(level) = value else {
                prior = None;
                continue;
            };
            let x = (i as f32 + 0.5) * band;
            let y = 6. + (1. - level) * h;
            if let Some(start) = prior {
                line(start, [x, y]);
            }
            line([x - 1.5, y], [x + 1.5, y]);
            prior = Some([x, y]);
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Sample {
    pub cpu: Option<f64>,
    pub host: Option<f64>,
    pub server: Option<f64>,
}
impl Sample {
    pub fn from_service(resources: &Value, system: &Value) -> Self {
        let memory = &resources["memory"];
        let used = memory["usedBytes"]
            .as_f64()
            .or_else(|| Some(memory["totalBytes"].as_f64()? - memory["freeBytes"].as_f64()?));
        Self {
            cpu: resources["cpu"]["utilization"].as_f64().map(|n| n * 100.),
            host: used.filter(|n| *n >= 0.).map(|n| n / 1073741824.),
            server: system["memory"].as_f64().map(|n| n / 1073741824.),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn daily_overlay_uses_independent_scales_and_preserves_gaps() {
        let days = daily(&json!({"series":[
            {"date":"2026-01-01","sessions":3,"cost":0.5},
            {"date":"2026-01-02","sessions":0},
            {"date":"2026-01-03","sessions":1,"cost":2.0}
        ]}));
        let plot = Overlay::new(&days, true).unwrap();
        assert_eq!(plot.points[0], (Some(1.), Some(0.25)));
        assert_eq!(plot.points[1], (Some(0.), None));
        assert!(Overlay::new(&days, false).is_none());
        let mut cells = 0;
        let mut lines = 0;
        plot.draw(600., 140., |_| cells += 1, |_, _| lines += 1);
        assert!(cells > 300);
        assert_eq!(lines, 2);
        let legacy = daily(&json!({"series":[{"date":"2026-01-01","steps":42,"cost":1.0}]}));
        assert!(Overlay::new(&legacy, true).is_none());
    }
    #[test]
    fn seven_days_start_at_utc_midnight_six_days_ago() {
        let day = 86_400_000;
        let now = day * 20 + 4000;
        assert!(range_path(7, now).contains(&format!("&from={}&", 14 * day)));
        assert!(range_path(1, now).contains(&format!("&from={}&", 19 * day + 4000)));
    }
    #[test]
    fn daily_cost_has_no_activity_fallback() {
        let days = daily(
            &json!({"data":{"activity":[{"date":"2026-12-03","steps":4},{"date":"2026-12-01","steps":8}],
            "series":[{"date":"2026-12-03","steps":5,"cost":0.0,"tokens":{"input":1,"output":2,"reasoning":3,"cache":{"read":4,"write":5}}}]}}),
        );
        assert_eq!(days.len(), 2);
        assert_eq!(days[0].cost, None);
        assert_eq!(days[0].steps, Some(8.));
        assert_eq!(days[1].cost, Some(0.));
        assert_eq!(days[1].tokens, Some(15.));
        assert_eq!(days[1].steps, Some(5.));
    }
    #[test]
    fn missing_resource_samples_are_gaps() {
        let sample = Sample::from_service(
            &json!({"cpu":{"utilization":0.5},"memory":{"totalBytes":2147483648u64,"freeBytes":1073741824}}),
            &Value::Null,
        );
        assert_eq!(sample.host, Some(1.0));
        assert_eq!(sample.cpu, Some(50.0));
        assert_eq!(sample.server, None);
        assert!(!stats_path(0).contains("&from="));
        assert!(stats_path(7).contains("series=daily"));
    }
}
