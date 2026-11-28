//! Active login sessions via loginctl.

pub struct Session {
    pub id: String,
    pub user: String,
    pub seat: String,
    pub class: String,
    pub tty: String,
}

pub fn list_sessions() -> Vec<Session> {
    let out = match std::process::Command::new("loginctl")
        .args(["list-sessions", "--no-legend"])
        .output()
    {
        Ok(o) if o.status.success() => o.stdout,
        _ => return Vec::new(),
    };
    let text = String::from_utf8_lossy(&out);
    text.lines()
        .filter_map(|line| {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 3 {
                return None;
            }
            let class = parts.get(5).copied().unwrap_or("").to_string();
            if matches!(class.as_str(), "manager" | "greeter") {
                return None;
            }
            Some(Session {
                id: parts[0].to_string(),
                user: parts[2].to_string(),
                seat: parts.get(3).copied().unwrap_or("").to_string(),
                class,
                tty: parts.get(6).copied().unwrap_or("").to_string(),
            })
        })
        .collect()
}

pub fn format_sessions(sessions: &[Session]) -> String {
    if sessions.is_empty() {
        return "(no active sessions)".into();
    }
    sessions
        .iter()
        .map(|s| format!("Session {}: user={} seat={} tty={}", s.id, s.user, s.seat, s.tty))
        .collect::<Vec<_>>()
        .join("\n")
}
