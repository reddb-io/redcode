//! 1:1 port of `packages/session-ui/src/components/clock.ts`.

use crate::ui::context::i18n::UiI18n;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static LAST_TICK_MS: AtomicI64 = AtomicI64::new(0);
static DEMANDED: AtomicBool = AtomicBool::new(false);

fn current_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// The shared 1s clock every live timer reads. Marks demand on read and returns
/// `max(last_tick_ms, current_epoch_ms - 999)` matching JS `now()`.
pub fn now() -> i64 {
    DEMANDED.store(true, Ordering::Relaxed);
    let current = current_epoch_ms();
    let prev = LAST_TICK_MS.load(Ordering::Relaxed);
    if prev == 0 {
        LAST_TICK_MS.store(current, Ordering::Relaxed);
        return current;
    }
    prev.max(current - 999)
}

/// Advances the shared 1s clock when at least one reader demanded it since the previous tick.
/// Returns `true` if the interval should keep running.
pub fn tick_clock() -> bool {
    if !DEMANDED.swap(false, Ordering::Relaxed) {
        return false;
    }
    LAST_TICK_MS.store(current_epoch_ms(), Ordering::Relaxed);
    true
}

/// "12s", "4m 50s", "1h 3m": the elapsed-time format of turn headers and live timers.
pub fn format_elapsed<I: UiI18n + ?Sized>(ms: i64, i18n: &I) -> String {
    let total = (ms / 1000).max(0);
    if total < 60 {
        let mut params = BTreeMap::new();
        params.insert("count", total.to_string());
        return i18n.t("ui.message.duration.seconds", &params);
    }
    if total < 3600 {
        let mut params = BTreeMap::new();
        params.insert("minutes", (total / 60).to_string());
        params.insert("seconds", (total % 60).to_string());
        return i18n.t("ui.message.duration.minutesSeconds", &params);
    }
    let mut params = BTreeMap::new();
    params.insert("hours", (total / 3600).to_string());
    params.insert("minutes", ((total % 3600) / 60).to_string());
    i18n.t("ui.message.duration.hoursMinutes", &params)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestI18n;

    impl UiI18n for TestI18n {
        fn t(&self, key: &str, params: &BTreeMap<&str, String>) -> String {
            match key {
                "ui.message.duration.seconds" => format!("{}s", params["count"]),
                "ui.message.duration.minutesSeconds" => {
                    format!("{}m {}s", params["minutes"], params["seconds"])
                }
                "ui.message.duration.hoursMinutes" => {
                    format!("{}h {}m", params["hours"], params["minutes"])
                }
                other => other.to_string(),
            }
        }

        fn locale(&self) -> &str {
            "en"
        }
    }

    #[test]
    fn formats_seconds_minutes_and_hours() {
        let i18n = TestI18n;
        assert_eq!(format_elapsed(-500, &i18n), "0s");
        assert_eq!(format_elapsed(12_900, &i18n), "12s");
        assert_eq!(format_elapsed(290_000, &i18n), "4m 50s");
        assert_eq!(format_elapsed(3_780_000, &i18n), "1h 3m");
    }
}
