//! Time helpers.

use std::time::{SystemTime, UNIX_EPOCH};

/// Current Unix timestamp (seconds).
pub fn now_unix() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Format a Unix timestamp as a human-readable string in UTC.
pub fn format_unix(ts: i64) -> String {
    // Simple formatting without external crates: YYYY-MM-DD HH:MM:SS UTC
    if ts <= 0 {
        return "unknown".to_string();
    }
    let secs = ts as u64;
    let (y, mo, d, h, min, s) = unix_to_parts(secs);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{min:02}:{s:02} UTC")
}

/// Format a duration in seconds as a human string like "2h 15m" or "3d 4h".
pub fn format_duration(secs: u64) -> String {
    if secs < 60 {
        return format!("{secs}s");
    }
    let mins = secs / 60;
    if mins < 60 {
        return format!("{mins}m {s}s", s = secs % 60);
    }
    let hours = mins / 60;
    if hours < 24 {
        return format!("{hours}h {m}m", m = mins % 60);
    }
    let days = hours / 24;
    format!("{days}d {h}h", h = hours % 24)
}

/// Convert Unix seconds to (year, month, day, hour, min, sec) in UTC.
fn unix_to_parts(ts: u64) -> (u32, u32, u32, u32, u32, u32) {
    let s = ts % 60;
    let mins = ts / 60;
    let m = mins % 60;
    let hours = mins / 60;
    let h = hours % 24;
    let days = hours / 24;

    // Gregorian calendar from day count (days since 1970-01-01).
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if mo <= 2 { y + 1 } else { y };
    (y as u32, mo as u32, d as u32, h as u32, m as u32, s as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_known_timestamp() {
        // 2024-01-01 00:00:00 UTC = 1704067200
        assert_eq!(format_unix(1704067200), "2024-01-01 00:00:00 UTC");
    }

    #[test]
    fn format_duration_ranges() {
        assert_eq!(format_duration(30), "30s");
        assert_eq!(format_duration(90), "1m 30s");
        assert_eq!(format_duration(3661), "1h 1m");
        assert_eq!(format_duration(90061), "1d 1h");
    }
}
