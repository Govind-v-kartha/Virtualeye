//! System information: hostname, uptime, OS release.

pub struct SysInfo {
    pub hostname: String,
    pub uptime_secs: u64,
    pub os_name: Option<String>,
    pub kernel: Option<String>,
}

pub fn read() -> SysInfo {
    SysInfo {
        hostname: hostname(),
        uptime_secs: uptime_secs(),
        os_name: os_name(),
        kernel: kernel_version(),
    }
}

pub fn hostname() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname")
        .unwrap_or_default()
        .trim()
        .to_string()
        .into()
}

fn uptime_secs() -> u64 {
    let content = std::fs::read_to_string("/proc/uptime").unwrap_or_default();
    content
        .split_whitespace()
        .next()
        .and_then(|s| s.parse::<f64>().ok())
        .map(|f| f as u64)
        .unwrap_or(0)
}

fn os_name() -> Option<String> {
    let content = std::fs::read_to_string("/etc/os-release").ok()?;
    for line in content.lines() {
        if let Some(val) = line.strip_prefix("PRETTY_NAME=") {
            return Some(val.trim_matches('"').to_string());
        }
    }
    None
}

fn kernel_version() -> Option<String> {
    std::fs::read_to_string("/proc/version")
        .ok()
        .map(|s| s.split_whitespace().take(3).collect::<Vec<_>>().join(" "))
}
