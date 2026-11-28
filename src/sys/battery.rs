//! Battery & AC status from /sys/class/power_supply/ (matches Windows Vigil layout).

use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcStatus {
    Connected,
    Disconnected,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatteryInfo {
    pub present: bool,
    pub percent: Option<u8>,
    pub charging: bool,
    pub full: bool,
    pub ac: AcStatus,
    pub seconds_left: Option<u32>,
}

pub fn read() -> BatteryInfo {
    let base = Path::new("/sys/class/power_supply");
    let Ok(entries) = std::fs::read_dir(base) else {
        return BatteryInfo {
            present: false,
            percent: None,
            charging: false,
            full: false,
            ac: AcStatus::Unknown,
            seconds_left: None,
        };
    };

    let mut ac_online: Option<bool> = None;
    let mut bat_path = None;

    for entry in entries.flatten() {
        let path = entry.path();
        let ptype = read_trimmed(&path.join("type")).unwrap_or_default();
        if ptype == "Mains" {
            if let Some(v) = read_u64(&path.join("online")) {
                ac_online = Some(ac_online.unwrap_or(false) || v == 1);
            }
        } else if ptype == "Battery" && bat_path.is_none() {
            // Skip peripheral batteries (mouse/keyboard/HID) when scope is "Device".
            let scope = read_trimmed(&path.join("scope")).unwrap_or_default();
            if scope != "Device" {
                bat_path = Some(path);
            }
        }
    }

    let Some(path) = bat_path else {
        let ac = match ac_online {
            Some(true) => AcStatus::Connected,
            Some(false) => AcStatus::Disconnected,
            None => AcStatus::Unknown,
        };
        return BatteryInfo {
            present: false,
            percent: None,
            charging: false,
            full: false,
            ac,
            seconds_left: None,
        };
    };

    let percent = read_u8(&path.join("capacity")).map(|p| p.min(100));
    let status_str = read_trimmed(&path.join("status")).unwrap_or_default();
    let energy_now = read_f64(&path.join("energy_now"));
    let power_now = read_f64(&path.join("power_now"));
    let charge_now = read_f64(&path.join("charge_now"));
    let current_now = read_f64(&path.join("current_now"));

    interpret_linux(ac_online, &status_str, percent, energy_now, power_now, charge_now, current_now)
}

pub fn interpret_linux(
    ac_online: Option<bool>,
    status_str: &str,
    percent: Option<u8>,
    energy_now: Option<f64>,
    power_now: Option<f64>,
    charge_now: Option<f64>,
    current_now: Option<f64>,
) -> BatteryInfo {
    let status_lower = status_str.trim().to_ascii_lowercase();
    let charging = status_lower == "charging";
    let discharging = status_lower == "discharging";
    let ac = match ac_online {
        Some(true) => AcStatus::Connected,
        Some(false) => AcStatus::Disconnected,
        None => {
            if charging || status_lower == "full" || status_lower == "not charging" {
                AcStatus::Connected
            } else if discharging {
                AcStatus::Disconnected
            } else {
                AcStatus::Unknown
            }
        }
    };
    let full = status_lower == "full" || (ac == AcStatus::Connected && !charging && percent == Some(100));
    let seconds_left = if discharging && ac != AcStatus::Connected {
        estimate_seconds_left(energy_now, power_now).or_else(|| estimate_seconds_left(charge_now, current_now))
    } else {
        None
    };

    BatteryInfo {
        present: true,
        percent,
        charging,
        full,
        ac,
        seconds_left,
    }
}

fn estimate_seconds_left(amount: Option<f64>, rate: Option<f64>) -> Option<u32> {
    let (a, r) = (amount?, rate?);
    if a <= 0.0 || r <= 0.0 {
        return None;
    }
    let secs = (a / r) * 3600.0;
    if secs.is_finite() && secs > 0.0 && secs < (100.0 * 3600.0) {
        Some(secs as u32)
    } else {
        None
    }
}

fn read_trimmed(p: &Path) -> Option<String> {
    std::fs::read_to_string(p).ok().map(|s| s.trim().to_string())
}

fn read_u8(p: &Path) -> Option<u8> {
    read_trimmed(p)?.parse().ok()
}

fn read_u64(p: &Path) -> Option<u64> {
    read_trimmed(p)?.parse().ok()
}

fn read_f64(p: &Path) -> Option<f64> {
    read_trimmed(p)?.parse().ok()
}

fn format_remaining(secs: u32) -> String {
    let (h, m) = (secs / 3600, (secs % 3600) / 60);
    if h > 0 { format!("{h}h {m}m") } else { format!("{m}m") }
}

pub fn format_battery(b: &BatteryInfo) -> String {
    if !b.present {
        return "\n🔌 No battery detected — this system runs on AC power.".into();
    }
    let pct = b.percent.map(|p| format!("{p}%")).unwrap_or_else(|| "unknown".into());
    let status = if b.full {
        "Fully charged".to_string()
    } else if b.charging {
        "Charging".to_string()
    } else if b.ac == AcStatus::Connected {
        "Not charging (plugged in)".to_string()
    } else {
        match b.seconds_left {
            Some(left) if left > 0 => format!("Discharging (≈ {} left)", format_remaining(left)),
            _ => "Discharging".to_string(),
        }
    };
    let power = match b.ac {
        AcStatus::Connected => "AC Connected",
        AcStatus::Disconnected => "On battery",
        AcStatus::Unknown => "Unknown",
    };
    format!("\nBattery: {pct}\nStatus: {status}\nPower: {power}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_on_ac_format() {
        let b = interpret_linux(Some(true), "Full", Some(100), None, None, Some(2888000.0), Some(0.0));
        assert!(b.present && b.full && !b.charging);
        assert_eq!(b.ac, AcStatus::Connected);
        let text = format_battery(&b);
        assert_eq!(text, "\nBattery: 100%\nStatus: Fully charged\nPower: AC Connected");
    }

    #[test]
    fn charging_format() {
        let b = interpret_linux(Some(true), "Charging", Some(45), None, None, None, None);
        assert!(b.charging && !b.full);
        assert_eq!(
            format_battery(&b),
            "\nBattery: 45%\nStatus: Charging\nPower: AC Connected"
        );
    }

    #[test]
    fn discharging_with_remaining_time() {
        // 2,000,000 uAh / 1,000,000 uA = 2 hours = 2h 0m
        let b = interpret_linux(Some(false), "Discharging", Some(60), None, None, Some(2_000_000.0), Some(1_000_000.0));
        assert_eq!(b.seconds_left, Some(7200));
        assert_eq!(
            format_battery(&b),
            "\nBattery: 60%\nStatus: Discharging (≈ 2h 0m left)\nPower: On battery"
        );
    }

    #[test]
    fn not_charging_charge_limit_on_ac() {
        let b = interpret_linux(Some(true), "Not charging", Some(80), None, None, None, None);
        assert!(!b.charging && !b.full);
        assert_eq!(
            format_battery(&b),
            "\nBattery: 80%\nStatus: Not charging (plugged in)\nPower: AC Connected"
        );
    }
}
