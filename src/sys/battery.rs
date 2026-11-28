//! Battery info from /sys/class/power_supply/.

use std::path::Path;

pub struct BatteryInfo {
    pub percent: Option<u8>,
    pub status: Option<String>, // "Charging", "Discharging", "Full", "Unknown"
    pub energy_wh: Option<f64>,
    pub energy_full_wh: Option<f64>,
}

pub fn read() -> Option<BatteryInfo> {
    let base = Path::new("/sys/class/power_supply");
    let entries = std::fs::read_dir(base).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        let type_path = path.join("type");
        let ptype = std::fs::read_to_string(&type_path).unwrap_or_default();
        if ptype.trim() != "Battery" {
            continue;
        }
        let percent = read_u8(&path.join("capacity"));
        let status = std::fs::read_to_string(path.join("status"))
            .ok()
            .map(|s| s.trim().to_string());
        let energy_wh = read_uw_to_wh(&path.join("energy_now"));
        let energy_full_wh = read_uw_to_wh(&path.join("energy_full"));
        return Some(BatteryInfo { percent, status, energy_wh, energy_full_wh });
    }
    None
}

fn read_u8(p: &Path) -> Option<u8> {
    std::fs::read_to_string(p).ok()?.trim().parse().ok()
}

fn read_uw_to_wh(p: &Path) -> Option<f64> {
    let uw: f64 = std::fs::read_to_string(p).ok()?.trim().parse().ok()?;
    Some(uw / 1_000_000.0)
}

pub fn format_battery(b: &BatteryInfo) -> String {
    let pct = b.percent.map(|p| format!("{p}%")).unwrap_or_else(|| "?".into());
    let status = b.status.as_deref().unwrap_or("Unknown");
    if let (Some(now), Some(full)) = (b.energy_wh, b.energy_full_wh) {
        format!("{pct} ({status}) — {now:.1} / {full:.1} Wh")
    } else {
        format!("{pct} ({status})")
    }
}
