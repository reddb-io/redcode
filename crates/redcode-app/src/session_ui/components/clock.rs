//! 1:1 port of `packages/session-ui/src/components/clock.ts`.

use crate::ui::context::i18n::{UiI18nParamValue, UiI18nParams, UiI18nSource};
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
pub fn format_elapsed<I: UiI18nSource + ?Sized>(ms: i64, i18n: &I) -> String {
    let total = (ms / 1000).max(0);
    if total < 60 {
        let mut params = UiI18nParams::new();
        params.insert("count".to_owned(), UiI18nParamValue::from(total));
        return i18n.t("ui.message.duration.seconds", Some(&params));
    }
    if total < 3600 {
        let mut params = UiI18nParams::new();
        params.insert("minutes".to_owned(), UiI18nParamValue::from(total / 60));
        params.insert("seconds".to_owned(), UiI18nParamValue::from(total % 60));
        return i18n.t("ui.message.duration.minutesSeconds", Some(&params));
    }
    let mut params = UiI18nParams::new();
    params.insert("hours".to_owned(), UiI18nParamValue::from(total / 3600));
    params.insert(
        "minutes".to_owned(),
        UiI18nParamValue::from((total % 3600) / 60),
    );
    i18n.t("ui.message.duration.hoursMinutes", Some(&params))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::context::i18n::use_i18n;

    struct TestI18n;

    impl UiI18nSource for TestI18n {
        fn t(&self, key: &str, params: Option<&UiI18nParams>) -> String {
            let p = |name: &str| {
                params
                    .and_then(|map| map.get(name))
                    .map(UiI18nParamValue::as_display_string)
                    .unwrap_or_default()
            };
            match key {
                "ui.message.duration.seconds" => format!("{}s", p("count")),
                "ui.message.duration.minutesSeconds" => {
                    format!("{}m {}s", p("minutes"), p("seconds"))
                }
                "ui.message.duration.hoursMinutes" => format!("{}h {}m", p("hours"), p("minutes")),
                other => other.to_string(),
            }
        }

        fn plural(&self, key: &str, _count: u64, _params: Option<&UiI18nParams>) -> String {
            key.to_owned()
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

        // Also works directly with the full UiI18n fallback context
        let default_i18n = use_i18n();
        assert_eq!(format_elapsed(12_900, &default_i18n), "12s");
    }
}
