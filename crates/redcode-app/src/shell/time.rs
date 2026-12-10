//! 1:1 port of `packages/app/src/shell/time.ts`.

use std::time::{SystemTime, UNIX_EPOCH};

const MONTHS_EN_SHORT: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = month as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + i64::from(m <= 2), m as u32, d as u32)
}

fn parse_iso_timestamp_ms(input: &str) -> Option<i64> {
    let s = input.trim();
    if s.len() < 10 {
        return None;
    }
    let year: i64 = s.get(0..4)?.parse().ok()?;
    if s.as_bytes().get(4) != Some(&b'-') {
        return None;
    }
    let month: u32 = s.get(5..7)?.parse().ok()?;
    if s.as_bytes().get(7) != Some(&b'-') {
        return None;
    }
    let day: u32 = s.get(8..10)?.parse().ok()?;
    let days = days_from_civil(year, month, day);

    let rest = s.get(10..).unwrap_or("");
    if rest.is_empty() {
        return Some(days * 86_400_000);
    }
    let rest = rest.strip_prefix('T').or_else(|| rest.strip_prefix(' '))?;
    let hour: i64 = rest.get(0..2)?.parse().ok()?;
    if rest.as_bytes().get(2) != Some(&b':') {
        return None;
    }
    let minute: i64 = rest.get(3..5)?.parse().ok()?;
    let after_min = rest.get(5..).unwrap_or("");
    let (second, after_sec) = if let Some(r) = after_min.strip_prefix(':') {
        let sec: i64 = r.get(0..2)?.parse().ok()?;
        (sec, r.get(2..).unwrap_or(""))
    } else {
        (0, after_min)
    };

    let (millis, tz) = if let Some(r) = after_sec.strip_prefix('.') {
        let digits: String = r.chars().take_while(char::is_ascii_digit).collect();
        let rem = &r[digits.len()..];
        let ms = if digits.is_empty() {
            0
        } else {
            let mut padded = digits;
            while padded.len() < 3 {
                padded.push('0');
            }
            padded[..3].parse::<i64>().ok()?
        };
        (ms, rem)
    } else {
        (0, after_sec)
    };

    let tz_offset_ms: i64 = if tz.is_empty() || tz == "Z" || tz == "z" {
        0
    } else {
        let sign = match tz.as_bytes().first()? {
            b'+' => 1i64,
            b'-' => -1i64,
            _ => return None,
        };
        let tz_body = &tz[1..];
        let (th, tm) = if let Some((h, m)) = tz_body.split_once(':') {
            (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?)
        } else if tz_body.len() == 4 {
            (
                tz_body[0..2].parse::<i64>().ok()?,
                tz_body[2..4].parse::<i64>().ok()?,
            )
        } else {
            return None;
        };
        sign * (th * 3600 + tm * 60) * 1000
    };

    let local_ms = ((days * 86_400 + hour * 3600 + minute * 60 + second) * 1000) + millis;
    Some(local_ms - tz_offset_ms)
}

fn format_short_date(year: i64, month: u32, day: u32, same_year: bool, _locale: &str) -> String {
    let month_name = MONTHS_EN_SHORT
        .get(month.saturating_sub(1) as usize)
        .copied()
        .unwrap_or("Jan");
    if same_year {
        format!("{month_name} {day}")
    } else {
        format!("{month_name} {day}, {year}")
    }
}

pub fn get_relative_time_at<F>(date_string: &str, now_ms: i64, mut t: F, locale: &str) -> String
where
    F: FnMut(&str, Option<i64>) -> String,
{
    let Some(date_ms) = parse_iso_timestamp_ms(date_string) else {
        return date_string.to_string();
    };
    let diff_ms = now_ms - date_ms;
    let diff_seconds = diff_ms.div_euclid(1000);
    let diff_minutes = diff_seconds.div_euclid(60);
    let diff_hours = diff_minutes.div_euclid(60);
    let diff_days = diff_hours.div_euclid(24);

    if diff_seconds < 60 {
        return t("common.time.justNow", None);
    }
    if diff_minutes < 60 {
        return t("common.time.minutesAgo.short", Some(diff_minutes));
    }
    if diff_hours < 24 {
        return t("common.time.hoursAgo.short", Some(diff_hours));
    }
    if diff_days < 7 {
        return t("common.time.daysAgo.short", Some(diff_days));
    }

    let (date_year, date_month, date_day) = civil_from_days(date_ms.div_euclid(86_400_000));
    let (now_year, _, _) = civil_from_days(now_ms.div_euclid(86_400_000));
    format_short_date(date_year, date_month, date_day, date_year == now_year, locale)
}

pub fn get_relative_time<F>(date_string: &str, t: F, locale: &str) -> String
where
    F: FnMut(&str, Option<i64>) -> String,
{
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    get_relative_time_at(date_string, now_ms, t, locale)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_iso_utc(ms: i64) -> String {
        let days = ms.div_euclid(86_400_000);
        let rem = ms.rem_euclid(86_400_000);
        let (y, m, d) = civil_from_days(days);
        let h = rem / 3_600_000;
        let min = (rem % 3_600_000) / 60_000;
        let sec = (rem % 60_000) / 1000;
        let millis = rem % 1000;
        format!("{y:04}-{m:02}-{d:02}T{h:02}:{min:02}:{sec:02}.{millis:03}Z")
    }

    #[test]
    fn formats_relative_times_and_calendar_dates() {
        // 2026-09-22T12:00:00.000Z (JS `new Date(2026, 8, 22, 12)` has month 8 = September)
        let now_ms = days_from_civil(2026, 9, 22) * 86_400_000 + 12 * 3_600_000;
        let translate = |key: &str, count: Option<i64>| match count {
            Some(c) => format!("{key}:{c}"),
            None => format!("{key}:"),
        };

        let cases = [
            (30_000i64, "common.time.justNow:"),
            (5 * 60_000, "common.time.minutesAgo.short:5"),
            (3 * 3_600_000, "common.time.hoursAgo.short:3"),
            (6 * 86_400_000, "common.time.daysAgo.short:6"),
            (7 * 86_400_000, "Sep 15"),
            (400 * 86_400_000, "Aug 18, 2025"),
        ];

        for (ago, expected) in cases {
            let iso = to_iso_utc(now_ms - ago);
            assert_eq!(
                get_relative_time_at(&iso, now_ms, translate, "en-US"),
                expected,
                "ago={ago}"
            );
        }
    }
}
