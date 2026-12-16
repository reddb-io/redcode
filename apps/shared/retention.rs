//! Inactive desktop history. Both clients use the same idle thresholds.
pub const RECENT: usize = 15;
pub const MINIMUM: usize = 3;

/// Returns the hot message budget and the next transition in seconds since suspension.
pub fn idle_window(seconds: u64) -> (usize, Option<u64>) {
    match seconds {
        0..300 => (RECENT, Some(300)),
        300..1800 => (10, Some(1800)),
        _ => (MINIMUM, None),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn retention_has_two_deadlines_and_no_idle_timer_afterwards() {
        for (age, rows, deadline) in [
            (0, 15, Some(300)),
            (299, 15, Some(300)),
            (300, 10, Some(1800)),
            (1799, 10, Some(1800)),
            (1800, 3, None),
            (u64::MAX, 3, None),
        ] {
            assert_eq!(super::idle_window(age), (rows, deadline));
        }
    }
}
