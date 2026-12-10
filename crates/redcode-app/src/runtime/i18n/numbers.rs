//! 1:1 port of `packages/app/src/runtime/i18n/numbers.ts`.

pub const DISPLAY_FRACTION_DIGITS: usize = 3;

/// Formats a floating-point number with up to `DISPLAY_FRACTION_DIGITS` (3) decimal places,
/// stripping trailing fractional zeroes (matching JS `Intl.NumberFormat` default maximumFractionDigits).
pub fn display_number_format(value: f64) -> String {
    format_max_fraction(value, DISPLAY_FRACTION_DIGITS)
}

pub fn format_max_fraction(value: f64, max_digits: usize) -> String {
    if !value.is_finite() {
        return value.to_string();
    }
    let factor = 10f64.powi(max_digits as i32);
    // Match JS Intl.NumberFormat default `halfExpand` (round half away from zero).
    let half_expand = (value * factor).round() / factor;
    let rounded = if max_digits == 0 {
        format!("{half_expand:.0}")
    } else {
        let s = format!("{half_expand:.max_digits$}");
        let trimmed = s.trim_end_matches('0').trim_end_matches('.');
        trimmed.to_owned()
    };
    if rounded == "-0" {
        "0".to_owned()
    } else {
        rounded
    }
}

/// Formats a numeric price (or USD currency) with `<$0.001` floor for tiny positive amounts.
pub fn display_price_format(value: f64, currency_usd: bool) -> String {
    let minimum = 10f64.powi(-(DISPLAY_FRACTION_DIGITS as i32));
    let fmt = |v: f64| {
        if currency_usd {
            let abs = v.abs();
            let sign = if v < 0.0 { "-" } else { "" };
            let s = format!("{abs:.DISPLAY_FRACTION_DIGITS$}");
            // Keep at least 2 fraction digits for USD, up to 3 when non-zero.
            let formatted = if let Some((whole, frac)) = s.split_once('.') {
                let f = frac.trim_end_matches('0');
                if f.len() <= 2 {
                    format!("{whole}.{:.2}", format!("{f:0<2}"))
                } else {
                    format!("{whole}.{f}")
                }
            } else {
                s
            };
            format!("{sign}${formatted}")
        } else {
            display_number_format(v)
        }
    };
    if value > 0.0 && value < minimum {
        format!("<{}", fmt(minimum))
    } else {
        fmt(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_numbers_and_prices_with_three_fraction_digit_floor() {
        assert_eq!(display_number_format(1.2500), "1.25");
        assert_eq!(display_number_format(42.0), "42");
        assert_eq!(display_price_format(0.0001, true), "<$0.001");
        assert_eq!(display_price_format(1.5, true), "$1.50");
        assert_eq!(display_price_format(0.0001, false), "<0.001");
    }
}
