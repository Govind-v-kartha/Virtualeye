//! Time helpers: Unix timestamps, IST (UTC+5:30) local-time formatting via libc.

use std::time::{SystemTime, UNIX_EPOCH};

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// IST offset: UTC+5:30 = 19800 seconds.
const IST_OFFSET_SECS: i64 = 5 * 3600 + 30 * 60;

/// Current Unix timestamp (seconds).
pub fn now_unix() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Broken-down local time (IST).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    pub year: u32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

/// Convert Unix seconds to IST (UTC+5:30) broken-down time.
pub fn to_local(unix: i64) -> LocalTime {
    let ist = unix + IST_OFFSET_SECS;
    let ist_u = if ist < 0 { 0u64 } else { ist as u64 };

    let s = ist_u % 60;
    let mins = ist_u / 60;
    let m = mins % 60;
    let hours = mins / 60;
    let h = hours % 24;
    let days = hours / 24;

    // Howard Hinnant's Gregorian calendar algorithm (days since 1970-01-01).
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

    LocalTime {
        year: y as u32,
        month: mo as u32,
        day: d as u32,
        hour: h as u32,
        minute: m as u32,
        second: s as u32,
    }
}

/// `14:30:25` (IST).
pub fn fmt_time(unix: i64) -> String {
    let t = to_local(unix);
    format!("{:02}:{:02}:{:02}", t.hour, t.minute, t.second)
}

/// `25 Nov 2026` (IST).
pub fn fmt_date(unix: i64) -> String {
    let t = to_local(unix);
    let m = MONTHS.get((t.month as usize).wrapping_sub(1)).copied().unwrap_or("???");
    format!("{:02} {} {}", t.day, m, t.year)
}

/// `25 Nov 2026, 14:30:25` (IST).
pub fn fmt_datetime(unix: i64) -> String {
    format!("{}, {}", fmt_date(unix), fmt_time(unix))
}

/// `25 Nov 14:30` — compact 12-char form for history lines.
pub fn fmt_short_datetime(unix: i64) -> String {
    let t = to_local(unix);
    let m = MONTHS.get((t.month as usize).wrapping_sub(1)).copied().unwrap_or("???");
    format!("{:02} {} {:02}:{:02}", t.day, m, t.hour, t.minute)
}

/// `14:30:25` when `unix` falls on the same IST day as `reference`; otherwise `25 Nov 2026, 14:30:25`.
pub fn fmt_time_relative(unix: i64, reference: i64) -> String {
    let (a, b) = (to_local(unix), to_local(reference));
    if (a.year, a.month, a.day) == (b.year, b.month, b.day) {
        fmt_time(unix)
    } else {
        fmt_datetime(unix)
    }
}

/// `14:30:25 · 25 Nov 2026` — event timestamp format matching Windows bot.
pub fn fmt_event_time(unix: i64) -> String {
    format!("{} · {}", fmt_time(unix), fmt_date(unix))
}

/// Compact human duration: `45s`, `12m 5s`, `3h 12m`, `2d 4h 12m`.
pub fn fmt_duration(secs: u64) -> String {
    let (d, h, m, s) = (secs / 86_400, (secs % 86_400) / 3_600, (secs % 3_600) / 60, secs % 60);
    if d > 0 {
        format!("{d}d {h}h {m}m")
    } else if h > 0 {
        format!("{h}h {m}m")
    } else if m > 0 {
        format!("{m}m {s}s")
    } else {
        format!("{s}s")
    }
}

/// Format Unix seconds as `YYYY-MM-DD HH:MM:SS IST` (kept for legacy callers).
pub fn format_unix(ts: i64) -> String {
    if ts <= 0 {
        return "unknown".to_string();
    }
    let t = to_local(ts);
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02} IST", t.year, t.month, t.day, t.hour, t.minute, t.second)
}

/// Compact human duration (alias kept for legacy callers).
pub fn format_duration(secs: u64) -> String {
    fmt_duration(secs)
}

#[cfg(test)]
mod tests {
    use super::*;

    // 1795588515 = 2026-11-25 06:35:15 UTC = 2026-11-25 12:05:15 IST
    const T: i64 = 1_795_588_515;

    #[test]
    fn ist_offset_correct() {
        let t = to_local(T);
        assert_eq!(t.year, 2026);
        assert_eq!(t.month, 11);
        assert_eq!(t.day, 25);
        assert_eq!(t.hour, 12);
        assert_eq!(t.minute, 5);
        assert_eq!(t.second, 15);
    }

    #[test]
    fn fmt_time_shape() {
        let s = fmt_time(T);
        assert_eq!(s, "12:05:15");
        assert_eq!(s.len(), 8);
        assert_eq!(&s[2..3], ":");
    }

    #[test]
    fn fmt_date_shape() {
        let s = fmt_date(T);
        assert_eq!(s, "25 Nov 2026");
        assert!(s.contains("2026"));
    }

    #[test]
    fn fmt_event_time_shape() {
        let s = fmt_event_time(T);
        assert_eq!(s, "12:05:15 · 25 Nov 2026");
        assert!(s.contains(" · "));
    }

    #[test]
    fn fmt_short_datetime_shape() {
        let s = fmt_short_datetime(T);
        assert_eq!(s, "25 Nov 12:05");
        assert_eq!(s.len(), 12);
        assert_eq!(&s[2..3], " ");
        assert_eq!(&s[9..10], ":");
    }

    #[test]
    fn fmt_time_relative_same_day() {
        // same IST day → time only
        let s = fmt_time_relative(T, T + 1800);
        assert_eq!(s.len(), 8);
        // different day → full datetime
        let s = fmt_time_relative(T, T + 3 * 86_400);
        assert!(s.contains("Nov") && s.contains("2026"));
    }

    #[test]
    fn durations() {
        assert_eq!(fmt_duration(45), "45s");
        assert_eq!(fmt_duration(12 * 60 + 5), "12m 5s");
        assert_eq!(fmt_duration(3 * 3600 + 12 * 60), "3h 12m");
        assert_eq!(fmt_duration(2 * 86_400 + 4 * 3600 + 12 * 60), "2d 4h 12m");
    }

    #[test]
    fn format_unix_ist_label() {
        let s = format_unix(T);
        assert!(s.ends_with("IST"));
        assert!(s.contains("12:05:15"));
    }
}
