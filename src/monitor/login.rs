//! Parse systemd-logind and local PAM/chkpwd journal entries into EventDetails.

use std::collections::HashMap;

use crate::notify::{EventDetails, NotificationKind};

const DEDUP_WINDOW_SECS: i64 = 3;
const UNLOCK_AFTER_LOGIN_SUPPRESS_SECS: i64 = 6;

const IGNORED_USERS: &[&str] = &["gdm", "gdm-greeter", "lightdm", "sddm", "Debian-gdm"];

#[derive(Default)]
pub struct LoginTracker {
    /// Active sessions: session_id -> (username, method)
    sessions: HashMap<String, (String, String)>,
    /// Recent emitted events: (kind_tag, username) -> last event_unix
    recent: HashMap<(u8, String), i64>,
}

impl LoginTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Seed active user sessions on startup so logouts for already-open sessions have usernames.
    pub fn seed_active_sessions(&mut self) {
        for s in crate::sys::session::list_sessions() {
            if !is_ignored_user(&s.user) {
                let method = if s.tty.is_empty() || s.tty == "-" {
                    "Interactive".to_string()
                } else {
                    format!("Interactive ({})", s.tty)
                };
                self.sessions.insert(s.id, (s.user, method));
            }
        }
    }

    pub fn parse(&mut self, entry: &serde_json::Value) -> Option<EventDetails> {
        let ident = entry["SYSLOG_IDENTIFIER"].as_str().unwrap_or("");
        let comm = entry["_COMM"].as_str().unwrap_or("");
        let unit = entry["_SYSTEMD_UNIT"].as_str().unwrap_or("");
        let message = entry["MESSAGE"].as_str()?;
        let event_unix = parse_unix(entry);

        // 1. systemd-logind session creation / termination
        if ident == "systemd-logind" || comm == "systemd-logind" || unit == "systemd-logind.service" {
            return self.parse_logind(entry, message, event_unix);
        }

        // 2. unix_chkpwd failed password check
        if ident == "unix_chkpwd" || comm == "unix_chkpwd" {
            return self.parse_unix_chkpwd(message, event_unix);
        }

        // 3. PAM auth failures & lock-screen unlocks (gdm-password, sudo, su, login, lightdm, sddm)
        if message.contains("pam_unix(") && message.contains("authentication failure") {
            return self.parse_pam_auth_failure(entry, message, event_unix);
        }

        if message.contains("gkr-pam: unlocked login keyring") {
            return self.parse_unlock(entry, event_unix);
        }

        None
    }

    fn parse_logind(
        &mut self,
        entry: &serde_json::Value,
        message: &str,
        event_unix: i64,
    ) -> Option<EventDetails> {
        let session_id = entry["SESSION_ID"]
            .as_str()
            .or_else(|| entry["LEADER"].as_str())
            .map(str::to_string);
        let class = entry["CLASS"].as_str().unwrap_or("");
        let sess_type = entry["TYPE"].as_str().unwrap_or("");

        if let Some(rest) = message.strip_prefix("New session ") {
            let (parsed_sid, parsed_user, parsed_class, parsed_type) = parse_new_session_line(rest);
            let sid = session_id.or(parsed_sid)?;
            let user = entry["USER_ID"]
                .as_str()
                .map(str::to_string)
                .or(parsed_user)?;
            let eff_class = if class.is_empty() { parsed_class.as_deref().unwrap_or("") } else { class };
            let eff_type = if sess_type.is_empty() { parsed_type.as_deref().unwrap_or("") } else { sess_type };

            if matches!(eff_class, "greeter" | "manager") || is_ignored_user(&user) {
                return None;
            }

            let method = match eff_type {
                "" => "Interactive".to_string(),
                t => format!("Interactive ({t})"),
            };
            self.sessions.insert(sid.clone(), (user.clone(), method.clone()));
            if !self.mark_if_fresh(1, &user, event_unix, DEDUP_WINDOW_SECS) {
                return None;
            }
            return Some(EventDetails {
                kind: NotificationKind::Login,
                user,
                method,
                session: Some(sid),
                event_unix,
                ..Default::default()
            });
        }

        // Handle "Session 3 logged out..." or "Removed session 3."
        let logout_sid = if let Some(rest) = message.strip_prefix("Session ") {
            rest.split_whitespace().next().map(|s| s.trim_matches('\'').to_string())
        } else {
            message
                .strip_prefix("Removed session ")
                .map(|rest| rest.trim_end_matches('.').trim_matches('\'').to_string())
        };

        if let Some(sid_from_msg) = logout_sid {
            if !message.contains("logged out") && !message.starts_with("Removed session ") {
                return None;
            }
            let sid = session_id.unwrap_or(sid_from_msg);
            let tracked = self.sessions.remove(&sid);
            // If we already emitted on "Session X logged out" and removed from map, skip duplicate "Removed session X."
            let (user, method) = match tracked {
                Some(pair) => pair,
                None if message.starts_with("Removed session ") => {
                    // Check if we emitted a logout for this session/user moments ago.
                    let fallback_user = entry["USER_ID"].as_str().map(str::to_string)?;
                    if is_ignored_user(&fallback_user) || matches!(class, "greeter" | "manager") {
                        return None;
                    }
                    if !self.mark_if_fresh(2, &fallback_user, event_unix, DEDUP_WINDOW_SECS) {
                        return None;
                    }
                    (fallback_user, "Interactive".to_string())
                }
                None => {
                    let fallback_user = entry["USER_ID"].as_str().map(str::to_string)?;
                    if is_ignored_user(&fallback_user) || matches!(class, "greeter" | "manager") {
                        return None;
                    }
                    (fallback_user, "Interactive".to_string())
                }
            };
            if is_ignored_user(&user) || matches!(class, "greeter" | "manager") {
                return None;
            }
            self.recent.insert((2, user.clone()), event_unix);
            return Some(EventDetails {
                kind: NotificationKind::Logout,
                user,
                method,
                session: Some(sid),
                reason: Some("User-initiated logoff".into()),
                event_unix,
                ..Default::default()
            });
        }

        None
    }

    fn parse_unix_chkpwd(&mut self, message: &str, event_unix: i64) -> Option<EventDetails> {
        let rest = message.strip_prefix("password check failed for user (")?;
        let user = rest.strip_suffix(')')?.trim().to_string();
        if user.is_empty() || is_ignored_user(&user) {
            return None;
        }
        if !self.mark_if_fresh(3, &user, event_unix, DEDUP_WINDOW_SECS) {
            return None;
        }
        Some(EventDetails {
            kind: NotificationKind::FailedLogin,
            user,
            method: "Password".into(),
            reason: Some("Incorrect password".into()),
            event_unix,
            ..Default::default()
        })
    }

    fn parse_pam_auth_failure(
        &mut self,
        entry: &serde_json::Value,
        message: &str,
        event_unix: i64,
    ) -> Option<EventDetails> {
        // e.g. "pam_unix(gdm-password:auth): authentication failure; logname=alice uid=0 euid=0 tty=/dev/tty1 ruser= rhost=  user=alice"
        let service = message
            .strip_prefix("pam_unix(")
            .and_then(|r| r.split(':').next())
            .unwrap_or("")
            .trim();
        if service == "sshd" {
            return None; // Handled by ssh.rs
        }
        let user = extract_kv(message, "user=")
            .or_else(|| extract_kv(message, "logname="))
            .or_else(|| uid_from_entry(entry))
            .unwrap_or_else(|| "unknown".into());
        if is_ignored_user(&user) {
            return None;
        }
        if !self.mark_if_fresh(3, &user, event_unix, DEDUP_WINDOW_SECS) {
            return None;
        }
        let method = match service {
            "gdm-password" | "lightdm" | "sddm" => "Lock Screen / Desktop".into(),
            "sudo" => "sudo".into(),
            "su" | "su-l" => "su".into(),
            "login" => "TTY Login".into(),
            "" => "Password".into(),
            other => other.to_string(),
        };
        let tty = extract_kv(message, "tty=").filter(|t| !t.is_empty());
        let rhost = extract_kv(message, "rhost=").filter(|h| !h.is_empty());
        let mut extra = Vec::new();
        if let Some(t) = tty {
            extra.push(("TTY".into(), t));
        }
        Some(EventDetails {
            kind: NotificationKind::FailedLogin,
            user,
            method,
            source_host: rhost,
            reason: Some("Incorrect password".into()),
            event_unix,
            extra,
            ..Default::default()
        })
    }

    fn parse_unlock(&mut self, entry: &serde_json::Value, event_unix: i64) -> Option<EventDetails> {
        let sid = entry["_SYSTEMD_SESSION"]
            .as_str()
            .or_else(|| entry["_AUDIT_SESSION"].as_str())
            .map(str::to_string);
        let user = sid
            .as_ref()
            .and_then(|s| self.sessions.get(s).map(|(u, _)| u.clone()))
            .or_else(|| uid_from_entry(entry))?;
        if is_ignored_user(&user) {
            return None;
        }
        // Suppress unlock immediately following a fresh login.
        if let Some(&last_login) = self.recent.get(&(1, user.clone())) {
            if event_unix.saturating_sub(last_login) <= UNLOCK_AFTER_LOGIN_SUPPRESS_SECS {
                return None;
            }
        }
        if !self.mark_if_fresh(4, &user, event_unix, DEDUP_WINDOW_SECS) {
            return None;
        }
        Some(EventDetails {
            kind: NotificationKind::Login,
            user,
            method: "Unlock".into(),
            session: sid,
            event_unix,
            ..Default::default()
        })
    }

    fn mark_if_fresh(&mut self, kind_tag: u8, user: &str, event_unix: i64, window: i64) -> bool {
        let key = (kind_tag, user.to_string());
        if let Some(&prev) = self.recent.get(&key) {
            if (event_unix - prev).abs() <= window {
                return false;
            }
        }
        self.recent.insert(key, event_unix);
        if self.recent.len() > 256 {
            self.recent.retain(|_, ts| event_unix - *ts <= 3600);
        }
        true
    }
}

fn is_ignored_user(user: &str) -> bool {
    user.is_empty() || IGNORED_USERS.contains(&user)
}

/// Parses both legacy `"3 of user alice."` and modern `"'3' of user 'alice' with class 'user' and type 'wayland'."`.
fn parse_new_session_line(rest: &str) -> (Option<String>, Option<String>, Option<String>, Option<String>) {
    let rest = rest.trim_end_matches('.');
    let Some(of_pos) = rest.find(" of user ") else {
        return (None, None, None, None);
    };
    let sid = rest[..of_pos].trim().trim_matches('\'').to_string();
    let after_user = &rest[of_pos + " of user ".len()..];
    let (user_part, tail) = match after_user.find(" with class ") {
        Some(idx) => (&after_user[..idx], Some(&after_user[idx + " with class ".len()..])),
        None => (after_user, None),
    };
    let user = user_part.trim().trim_matches('\'').to_string();
    let (class, sess_type) = if let Some(t) = tail {
        if let Some(ti) = t.find(" and type ") {
            let c = t[..ti].trim().trim_matches('\'').to_string();
            let ty = t[ti + " and type ".len()..].trim().trim_matches('\'').to_string();
            (Some(c), Some(ty))
        } else {
            (Some(t.trim().trim_matches('\'').to_string()), None)
        }
    } else {
        (None, None)
    };
    (Some(sid), Some(user), class, sess_type)
}

fn extract_kv(msg: &str, key: &str) -> Option<String> {
    let mut search_from = 0;
    while let Some(rel) = msg[search_from..].find(key) {
        let pos = search_from + rel;
        let at_boundary = pos == 0 || msg.as_bytes()[pos - 1].is_ascii_whitespace();
        if at_boundary {
            let after = &msg[pos + key.len()..];
            if after.is_empty() || after.starts_with(char::is_whitespace) {
                return None;
            }
            let val = after.split_whitespace().next().unwrap_or("");
            return if val.is_empty() { None } else { Some(val.to_string()) };
        }
        search_from = pos + key.len();
    }
    None
}

fn uid_from_entry(entry: &serde_json::Value) -> Option<String> {
    let uid_str = entry["_AUDIT_LOGINUID"]
        .as_str()
        .or_else(|| entry["_SYSTEMD_OWNER_UID"].as_str())
        .or_else(|| entry["_UID"].as_str())?;
    let uid: libc::uid_t = uid_str.parse().ok()?;
    if uid == u32::MAX {
        return None;
    }
    uid_to_username(uid)
}

fn uid_to_username(uid: libc::uid_t) -> Option<String> {
    // SAFETY: getpwuid returns a pointer to static libc storage or null; copy name immediately.
    // On single-thread monitor loop, no concurrent getpwuid calls occur.
    let pw = unsafe { libc::getpwuid(uid) };
    if pw.is_null() {
        return None;
    }
    let name_ptr = unsafe { (*pw).pw_name };
    if name_ptr.is_null() {
        return None;
    }
    let cstr = unsafe { std::ffi::CStr::from_ptr(name_ptr) };
    cstr.to_str().ok().map(str::to_string)
}

fn parse_unix(entry: &serde_json::Value) -> i64 {
    entry["__REALTIME_TIMESTAMP"]
        .as_str()
        .and_then(|s| s.parse::<i64>().ok())
        .map(|us| us / 1_000_000)
        .unwrap_or_else(crate::util::time::now_unix)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn modern_wayland_login_and_logout() {
        let mut tracker = LoginTracker::new();
        let login_entry = json!({
            "SYSLOG_IDENTIFIER": "systemd-logind",
            "MESSAGE": "New session '3' of user 'govind-v-kartha' with class 'user' and type 'wayland'.",
            "SESSION_ID": "3",
            "USER_ID": "govind-v-kartha",
            "CLASS": "user",
            "__REALTIME_TIMESTAMP": "1795851754593182"
        });
        let ev = tracker.parse(&login_entry).unwrap();
        assert_eq!(ev.kind, NotificationKind::Login);
        assert_eq!(ev.user, "govind-v-kartha");
        assert_eq!(ev.method, "Interactive (wayland)");
        assert_eq!(ev.session.as_deref(), Some("3"));

        // Logout sequence: Session 3 logged out -> Removed session 3.
        let logout1 = json!({
            "SYSLOG_IDENTIFIER": "systemd-logind",
            "MESSAGE": "Session 3 logged out. Waiting for processes to exit.",
            "SESSION_ID": "3",
            "__REALTIME_TIMESTAMP": "1795852000000000"
        });
        let ev1 = tracker.parse(&logout1).unwrap();
        assert_eq!(ev1.kind, NotificationKind::Logout);
        assert_eq!(ev1.user, "govind-v-kartha");
        assert_eq!(ev1.reason.as_deref(), Some("User-initiated logoff"));

        let logout2 = json!({
            "SYSLOG_IDENTIFIER": "systemd-logind",
            "MESSAGE": "Removed session 3.",
            "SESSION_ID": "3",
            "USER_ID": "govind-v-kartha",
            "__REALTIME_TIMESTAMP": "1795852001000000"
        });
        assert!(tracker.parse(&logout2).is_none());
    }

    #[test]
    fn greeter_ignored() {
        let mut tracker = LoginTracker::new();
        let greeter = json!({
            "SYSLOG_IDENTIFIER": "systemd-logind",
            "MESSAGE": "New session 'c1' of user 'gdm-greeter' with class 'greeter' and type 'wayland'.",
            "SESSION_ID": "c1",
            "USER_ID": "gdm-greeter",
            "CLASS": "greeter",
            "__REALTIME_TIMESTAMP": "1795851754593182"
        });
        assert!(tracker.parse(&greeter).is_none());
    }

    #[test]
    fn failed_password_deduplicated() {
        let mut tracker = LoginTracker::new();
        let chkpwd = json!({
            "SYSLOG_IDENTIFIER": "unix_chkpwd",
            "MESSAGE": "password check failed for user (govind-v-kartha)",
            "__REALTIME_TIMESTAMP": "1795852732392425"
        });
        let pam = json!({
            "SYSLOG_IDENTIFIER": "gdm-password]",
            "MESSAGE": "pam_unix(gdm-password:auth): authentication failure; logname=govind-v-kartha uid=0 euid=0 tty=/dev/tty1 ruser= rhost=  user=govind-v-kartha",
            "__REALTIME_TIMESTAMP": "1795852732392673"
        });
        let ev = tracker.parse(&chkpwd).unwrap();
        assert_eq!(ev.kind, NotificationKind::FailedLogin);
        assert_eq!(ev.user, "govind-v-kartha");
        assert_eq!(ev.reason.as_deref(), Some("Incorrect password"));
        // Same second pam_unix failure for same user is deduplicated.
        assert!(tracker.parse(&pam).is_none());
    }
}
