//! Parse sshd journal entries into EventDetails.

use crate::notify::{EventDetails, NotificationKind};

/// Parse an sshd journal entry.
/// Returns None if the entry is not an SSH event we care about.
pub fn parse(entry: &serde_json::Value) -> Option<EventDetails> {
    let identifier = entry["SYSLOG_IDENTIFIER"].as_str().unwrap_or("");
    if identifier != "sshd" && identifier != "sshd-session" {
        return None;
    }

    let message = entry["MESSAGE"].as_str()?;
    let event_unix = parse_unix(entry);

    // "Accepted password for USER from IP port PORT ssh2"
    // "Accepted publickey for USER from IP port PORT ssh2"
    if message.starts_with("Accepted ") {
        return parse_accepted(message, event_unix);
    }

    // "Failed password for USER from IP port PORT ssh2"
    // "Failed publickey for USER from IP"
    // "Invalid user USER from IP"
    if message.starts_with("Failed ") || message.starts_with("Invalid user ") {
        return parse_failed(message, event_unix);
    }

    // "Disconnected from user USER IP port PORT"
    // "Disconnected from USER IP"
    if message.starts_with("Disconnected from") {
        return parse_disconnected(message, event_unix);
    }

    None
}

fn parse_accepted(msg: &str, event_unix: i64) -> Option<EventDetails> {
    // "Accepted METHOD for USER from IP port PORT ..."
    let after_accepted = msg.strip_prefix("Accepted ")?;
    let space = after_accepted.find(' ')?;
    let method = after_accepted[..space].to_string();
    let rest = &after_accepted[space + 1..];

    let (user, ip) = parse_for_from(rest)?;
    let mut extra = Vec::new();
    if let Some(port) = extract_port(rest) {
        extra.push(("Port".into(), port));
    }

    Some(EventDetails {
        kind: NotificationKind::SshLogin,
        user,
        method: format!("SSH ({method})"),
        source_ip: Some(ip),
        event_unix,
        extra,
        ..Default::default()
    })
}

fn parse_failed(msg: &str, event_unix: i64) -> Option<EventDetails> {
    let (user, ip, reason) = if let Some(rest) = msg.strip_prefix("Failed ") {
        // "Failed METHOD for USER from IP ..."
        let space = rest.find(' ')?;
        let method_word = &rest[..space];
        let after_method = &rest[space + 1..];
        let (u, i) = parse_for_from(after_method)?;
        (u, i, format!("Failed {method_word}"))
    } else if let Some(rest) = msg.strip_prefix("Invalid user ") {
        // "Invalid user USER from IP"
        let (u, i) = parse_user_from(rest)?;
        (u, i, "Invalid user".into())
    } else {
        return None;
    };

    Some(EventDetails {
        kind: NotificationKind::SshFailed,
        user,
        method: "SSH".into(),
        source_ip: Some(ip),
        reason: Some(reason),
        event_unix,
        ..Default::default()
    })
}

fn parse_disconnected(msg: &str, event_unix: i64) -> Option<EventDetails> {
    // "Disconnected from user USER IP port PORT"
    // "Disconnected from USER IP port PORT"
    let after = msg.strip_prefix("Disconnected from ")?;
    let (user, ip) = if let Some(rest) = after.strip_prefix("user ") {
        parse_user_from(rest)?
    } else {
        parse_user_from(after)?
    };

    Some(EventDetails {
        kind: NotificationKind::SshClosed,
        user,
        method: "SSH".into(),
        source_ip: Some(ip),
        reason: Some("SSH session closed".into()),
        event_unix,
        ..Default::default()
    })
}

fn extract_port(s: &str) -> Option<String> {
    let idx = s.find(" port ")?;
    let after = &s[idx + " port ".len()..];
    let port = after.split_whitespace().next()?;
    if port.chars().all(|c| c.is_ascii_digit()) {
        Some(port.to_string())
    } else {
        None
    }
}

/// Parse "USER from IP ..."
fn parse_for_from(s: &str) -> Option<(String, String)> {
    let from_pos = s.find(" from ")?;
    let user = s[..from_pos].trim().to_string();
    let after_from = &s[from_pos + " from ".len()..];
    let ip = after_from.split_whitespace().next()?.to_string();
    Some((user, ip))
}

/// Parse "USER IP ..." (space-separated, IP is second token)
fn parse_user_from(s: &str) -> Option<(String, String)> {
    let mut parts = s.split_whitespace();
    let user = parts.next()?.to_string();
    // find "from" keyword or take second token as IP
    let mut ip = None;
    for part in parts {
        if part == "from" {
            continue;
        }
        if part.parse::<std::net::IpAddr>().is_ok() || part.contains('.') || part.contains(':') {
            ip = Some(part.to_string());
            break;
        }
    }
    let ip = ip.unwrap_or_else(|| "unknown".to_string());
    Some((user, ip))
}

fn parse_unix(entry: &serde_json::Value) -> i64 {
    entry["__REALTIME_TIMESTAMP"]
        .as_str()
        .and_then(|s| s.parse::<i64>().ok())
        .map(|us| us / 1_000_000)
        .unwrap_or_else(crate::util::time::now_unix)
}
