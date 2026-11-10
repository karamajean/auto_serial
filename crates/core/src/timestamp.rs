//! Wall-clock time of day for log line timestamps.

use chrono::{Local, Timelike};

/// Local time of day in milliseconds since midnight
pub fn now_ms() -> u32 {
    let t = Local::now();
    // `nanosecond()` can exceed 1e9 during a leap second
    t.num_seconds_from_midnight() * 1000 + t.nanosecond() / 1_000_000 % 1000
}

/// `HH:MM:SS.mmm`
pub fn format_ms(ms: u32) -> String {
    let (s, ms) = (ms / 1000, ms % 1000);
    format!("{:02}:{:02}:{:02}.{:03}", s / 3600, s / 60 % 60, s % 60, ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_time_of_day() {
        assert_eq!(format_ms(0), "00:00:00.000");
        assert_eq!(format_ms(((13 * 60 + 5) * 60 + 9) * 1000 + 42), "13:05:09.042");
        assert_eq!(format_ms(24 * 3600 * 1000 - 1), "23:59:59.999");
    }
}
