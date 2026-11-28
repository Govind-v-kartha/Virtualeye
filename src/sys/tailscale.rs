//! Tailscale status and control via the tailscale CLI.

pub struct TailscaleStatus {
    pub connected: bool,
    pub ip: Option<String>,
    pub hostname: Option<String>,
    pub exit_node: Option<String>,
}

pub fn status() -> TailscaleStatus {
    let out = match std::process::Command::new("tailscale").args(["status", "--json"]).output() {
        Ok(o) => o,
        Err(_) => return TailscaleStatus { connected: false, ip: None, hostname: None, exit_node: None },
    };
    if !out.status.success() {
        return TailscaleStatus { connected: false, ip: None, hostname: None, exit_node: None };
    }
    parse_status(&out.stdout)
}

fn parse_status(json: &[u8]) -> TailscaleStatus {
    let v: serde_json::Value = match serde_json::from_slice(json) {
        Ok(v) => v,
        Err(_) => return TailscaleStatus { connected: false, ip: None, hostname: None, exit_node: None },
    };
    let connected = v["BackendState"].as_str() == Some("Running");
    let ip = v["TailscaleIPs"]
        .as_array()
        .and_then(|arr| arr.first())
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let hostname = v["Self"]["HostName"].as_str().map(|s| s.to_string());
    let exit_node = if v["ExitNodeStatus"]["ID"].as_str().is_some_and(|s| !s.is_empty()) {
        v["ExitNodeStatus"]["TailscaleIPs"]
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
    } else {
        None
    };
    TailscaleStatus { connected, ip, hostname, exit_node }
}

pub fn up() -> Result<(), String> {
    run_tailscale(&["up"])
}

pub fn down() -> Result<(), String> {
    run_tailscale(&["down"])
}

fn run_tailscale(args: &[&str]) -> Result<(), String> {
    let status = std::process::Command::new("tailscale")
        .args(args)
        .status()
        .map_err(|e| format!("tailscale {}: {e}", args.join(" ")))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("tailscale {} exited {}", args.join(" "), status.code().unwrap_or(-1)))
    }
}

pub fn format_status(s: &TailscaleStatus) -> String {
    if s.connected {
        let ip = s.ip.as_deref().unwrap_or("?");
        let host = s.hostname.as_deref().unwrap_or("?");
        let exit = s
            .exit_node
            .as_deref()
            .map(|n| format!("\nExit node: {n}"))
            .unwrap_or_default();
        format!("Connected\nIP: {ip}\nHostname: {host}{exit}")
    } else {
        "Disconnected".into()
    }
}
