//! Network interface info via `ip -j addr`.

pub struct InterfaceInfo {
    pub name: String,
    pub addrs: Vec<String>,
}

pub fn read() -> Vec<InterfaceInfo> {
    let out = match std::process::Command::new("ip").args(["-j", "addr"]).output() {
        Ok(o) if o.status.success() => o.stdout,
        _ => return fallback(),
    };
    parse_ip_j_addr(&out)
}

fn parse_ip_j_addr(json: &[u8]) -> Vec<InterfaceInfo> {
    let v: serde_json::Value = match serde_json::from_slice(json) {
        Ok(v) => v,
        Err(_) => return fallback(),
    };
    let arr = match v.as_array() {
        Some(a) => a,
        None => return fallback(),
    };
    let mut result = Vec::new();
    for iface in arr {
        let name = match iface["ifname"].as_str() {
            Some(n) => n.to_string(),
            None => continue,
        };
        if name == "lo" {
            continue;
        }
        let mut addrs = Vec::new();
        if let Some(infos) = iface["addr_info"].as_array() {
            for info in infos {
                if let Some(local) = info["local"].as_str() {
                    let prefix = info["prefixlen"].as_u64().unwrap_or(0);
                    addrs.push(format!("{local}/{prefix}"));
                }
            }
        }
        if !addrs.is_empty() {
            result.push(InterfaceInfo { name, addrs });
        }
    }
    result
}

fn fallback() -> Vec<InterfaceInfo> {
    // Try reading /proc/net/dev for interface names when ip is not available.
    let content = match std::fs::read_to_string("/proc/net/dev") {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };
    content
        .lines()
        .skip(2)
        .filter_map(|line| {
            let name = line.split(':').next()?.trim().to_string();
            if name == "lo" {
                return None;
            }
            Some(InterfaceInfo { name, addrs: vec!["(unavailable)".into()] })
        })
        .collect()
}

pub fn format_interfaces(ifaces: &[InterfaceInfo]) -> String {
    if ifaces.is_empty() {
        return "(no interfaces with addresses)".into();
    }
    ifaces
        .iter()
        .map(|i| format!("<b>{}</b>: {}", i.name, i.addrs.join(", ")))
        .collect::<Vec<_>>()
        .join("\n")
}
