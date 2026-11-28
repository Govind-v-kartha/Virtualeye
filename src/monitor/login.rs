//! Parse systemd-logind journal entries into EventDetails.

use crate::notify::{EventDetails, NotificationKind};

/// Parse a systemd-logind journal entry.
/// Returns None if the entry is not a login/logout we care about.
pub fn parse(entry: &serde_json::Value) -> Option<EventDetails> {
    // Only handle systemd-logind messages
    let unit = entry["_SYSTEMD_UNIT"].as_str().unwrap_or("");
    if !unit.contains("systemd-logind") && !unit.contains("user@") {
        // Also accept entries from "GID" systemd-logind comm
        let comm = entry["_COMM"].as_str().unwrap_or("");
        if comm != "systemd-logind" {
            return None;
        }
    }

    let message = entry["MESSAGE"].as_str()?;
    let event_unix = parse_unix(entry);
    let session_id = entry["SESSION_ID"]
        .as_str()
        .or_else(|| entry["LEADER"].as_str())
        .map(|s| s.to_string());

    if let Some(rest) = message.strip_prefix("New session ") {
        // "New session 3 of user alice."
        let (sid, user) = parse_session_line(rest)?;
        return Some(EventDetails {
            kind: NotificationKind::Login,
            user,
            method: "Linux Login".into(),
            source_ip: None,
            source_host: None,
            session: Some(session_id.unwrap_or(sid)),
            event_unix,
            extra: Vec::new(),
        });
    }

    if let Some(rest) = message.strip_prefix("Removed session ") {
        // "Removed session 3."
        let sid = rest.trim_end_matches('.').to_string();
        // USER_ID may be present
        let user = entry["USER_ID"]
            .as_str()
            .unwrap_or("unknown")
            .to_string();
        return Some(EventDetails {
            kind: NotificationKind::Logout,
            user,
            method: "Linux Logout".into(),
            source_ip: None,
            source_host: None,
            session: Some(session_id.unwrap_or(sid)),
            event_unix,
            extra: Vec::new(),
        });
    }

    None
}

fn parse_session_line(rest: &str) -> Option<(String, String)> {
    // "3 of user alice." or "3 of user alice"
    let rest = rest.trim_end_matches('.');
    let of_pos = rest.find(" of user ")?;
    let sid = rest[..of_pos].trim().to_string();
    let user = rest[of_pos + " of user ".len()..].trim().to_string();
    Some((sid, user))
}

fn parse_unix(entry: &serde_json::Value) -> i64 {
    entry["__REALTIME_TIMESTAMP"]
        .as_str()
        .and_then(|s| s.parse::<i64>().ok())
        .map(|us| us / 1_000_000)
        .unwrap_or_else(crate::util::time::now_unix)
}
