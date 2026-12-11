//! 1:1 port of `packages/gui-extensions/src/context/format.ts`.
//!
//! Per Rule 8 (English-only), formatting renders using English (`en`) conventions.

const EM_DASH: &str = "—";

const SHORT_MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Formatter for session context metrics (numbers, percentages, and medium date-time stamps).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionContextFormatter {
    locale: String,
}

/// Creates a [`SessionContextFormatter`] configured for the given locale identifier
/// (formatted in English conventions).
pub fn create_session_context_formatter(locale: impl Into<String>) -> SessionContextFormatter {
    let raw = locale.into();
    let locale = if raw.trim().is_empty() {
        "en".to_string()
    } else {
        raw
    };
    SessionContextFormatter { locale }
}

impl SessionContextFormatter {
    pub fn locale(&self) -> &str {
        &self.locale
    }

    /// Formats a number with thousands grouping, returning `"—"` when absent.
    pub fn number(&self, value: Option<f64>) -> String {
        match value {
            None => EM_DASH.to_string(),
            Some(v) => format_en_number(v),
        }
    }

    /// Formats a percentage value with a trailing `"%"`, returning `"—"` when absent.
    pub fn percent(&self, value: Option<f64>) -> String {
        match value {
            None => EM_DASH.to_string(),
            Some(v) => format!("{}%", format_en_number(v)),
        }
    }

    /// Formats a Unix epoch timestamp in milliseconds as an English medium date-time
    /// (`Mon D, YYYY, H:MM AM/PM` UTC), returning `"—"` when absent or zero.
    pub fn time(&self, value: Option<i64>) -> String {
        match value {
            None | Some(0) => EM_DASH.to_string(),
            Some(ms) => format_en_datetime_med_utc(ms),
        }
    }

    /// Floating-point overload of [`Self::time`] matching JS falsy checks (`0`, `NaN`, or absent -> `"—"`).
    pub fn time_f64(&self, value: Option<f64>) -> String {
        match value {
            Some(v) if v.is_finite() && v != 0.0 => format_en_datetime_med_utc(v as i64),
            _ => EM_DASH.to_string(),
        }
    }
}

fn group_thousands(digits: &str) -> String {
    let len = digits.len();
    if len <= 3 {
        return digits.to_string();
    }
    let mut out = String::with_capacity(len + (len - 1) / 3);
    for (idx, ch) in digits.chars().enumerate() {
        if idx > 0 && (len - idx).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn format_en_number(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value.is_infinite() {
        return if value.is_sign_negative() {
            "-∞".to_string()
        } else {
            "∞".to_string()
        };
    }

    let normalized = if value == 0.0 { 0.0 } else { value };
    let negative = normalized.is_sign_negative();
    let abs = normalized.abs();

    let (rounded, formatted) = if abs.fract() == 0.0 || abs >= 1e15 {
        (abs, format!("{abs:.0}"))
    } else {
        let r = (abs * 1000.0).round() / 1000.0;
        (r, format!("{r:.3}"))
    };

    let (int_part, frac_part) = formatted.split_once('.').unwrap_or((&formatted, ""));
    let frac_trimmed = frac_part.trim_end_matches('0');
    let grouped = group_thousands(int_part);
    let sign = if negative && rounded > 0.0 { "-" } else { "" };

    if frac_trimmed.is_empty() {
        format!("{sign}{grouped}")
    } else {
        format!("{sign}{grouped}.{frac_trimmed}")
    }
}

/// Converts days since Unix epoch (1970-01-01) to Gregorian `(year, month, day)`.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    (year, month as u32, day as u32)
}

fn format_en_datetime_med_utc(epoch_ms: i64) -> String {
    let total_seconds = epoch_ms.div_euclid(1_000);
    let days = total_seconds.div_euclid(86_400);
    let secs_of_day = total_seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour24 = (secs_of_day / 3_600) as u32;
    let minute = ((secs_of_day % 3_600) / 60) as u32;
    let meridiem = if hour24 < 12 { "AM" } else { "PM" };
    let hour12 = match hour24 % 12 {
        0 => 12,
        h => h,
    };
    let month_name = SHORT_MONTHS[(month - 1) as usize];
    format!("{month_name} {day}, {year}, {hour12}:{minute:02} {meridiem}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_numbers_and_handles_missing_and_special_values() {
        let fmt = create_session_context_formatter("en-US");
        assert_eq!(fmt.locale(), "en-US");
        assert_eq!(fmt.number(None), "—");
        assert_eq!(fmt.number(Some(0.0)), "0");
        assert_eq!(fmt.number(Some(-0.0)), "0");
        assert_eq!(fmt.number(Some(42.0)), "42");
        assert_eq!(fmt.number(Some(1_000.0)), "1,000");
        assert_eq!(fmt.number(Some(1_234_567.0)), "1,234,567");
        assert_eq!(fmt.number(Some(-12_345.5)), "-12,345.5");
        assert_eq!(fmt.number(Some(1_234.567_8)), "1,234.568");
        assert_eq!(fmt.number(Some(f64::NAN)), "NaN");
        assert_eq!(fmt.number(Some(f64::INFINITY)), "∞");
        assert_eq!(fmt.number(Some(f64::NEG_INFINITY)), "-∞");
    }

    #[test]
    fn formats_percents_and_returns_em_dash_when_missing() {
        let fmt = create_session_context_formatter("en");
        assert_eq!(fmt.percent(None), "—");
        assert_eq!(fmt.percent(Some(0.0)), "0%");
        assert_eq!(fmt.percent(Some(75.0)), "75%");
        assert_eq!(fmt.percent(Some(12.345)), "12.345%");
        assert_eq!(fmt.percent(Some(1_200.0)), "1,200%");
    }

    #[test]
    fn formats_timestamps_and_treats_zero_or_missing_as_em_dash() {
        let fmt = create_session_context_formatter("");
        assert_eq!(fmt.locale(), "en");
        assert_eq!(fmt.time(None), "—");
        assert_eq!(fmt.time(Some(0)), "—");
        assert_eq!(fmt.time_f64(None), "—");
        assert_eq!(fmt.time_f64(Some(0.0)), "—");
        assert_eq!(fmt.time_f64(Some(f64::NAN)), "—");

        // 2024-02-29 14:05:00 UTC = 19782 days * 86400 + 14 * 3600 + 5 * 60 = 1709215500s
        let leap_ms = 1_709_215_500_000i64;
        assert_eq!(fmt.time(Some(leap_ms)), "Feb 29, 2024, 2:05 PM");
        assert_eq!(fmt.time_f64(Some(leap_ms as f64)), "Feb 29, 2024, 2:05 PM");

        // 1970-01-01 00:01:00 UTC
        assert_eq!(fmt.time(Some(60_000)), "Jan 1, 1970, 12:01 AM");
        // 1970-01-01 12:00:00 UTC
        assert_eq!(fmt.time(Some(43_200_000)), "Jan 1, 1970, 12:00 PM");
    }
}
