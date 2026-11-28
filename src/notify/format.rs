//! Telegram HTML message formatting — matches Windows Vigil output structure.
//! Host is passed explicitly (Linux has no per-event "computer" field).

use super::{EventDetails, NotificationKind};
use crate::util::time::{fmt_duration, fmt_event_time, fmt_time_relative, now_unix};

/// Threshold: notifications older than this get a late-delivery note.
pub const LATE_DELIVERY_THRESHOLD_SECS: i64 = 60;

// Per-field character limits (before escaping).
const MAX_HOST: usize = 64;
const MAX_USER: usize = 128;
const MAX_METHOD: usize = 64;
const MAX_ADDR: usize = 128;
const MAX_REASON: usize = 300;
const MAX_EXTRA_KEY: usize = 40;
const MAX_EXTRA_VALUE: usize = 300;
const MAX_EXTRAS: usize = 10;
const MAX_SYSTEM_LINES: usize = 30;
const MAX_SYSTEM_VALUE: usize = 500;
const MAX_TITLE: usize = 100;

/// Escape HTML special characters for Telegram HTML parse mode.
pub fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

/// Truncate to `max` chars, strip control chars and bidi overrides, then HTML-escape.
pub fn esc(s: &str, max: usize) -> String {
    let cleaned: String = s
        .trim()
        .chars()
        .filter(|c| !is_bidi_control(*c))
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    escape_html(&truncate_chars(&cleaned, max))
}

fn is_bidi_control(c: char) -> bool {
    matches!(
        c,
        '\u{200E}' | '\u{200F}' | '\u{202A}' | '\u{202B}' | '\u{202C}'
        | '\u{202D}' | '\u{202E}' | '\u{2066}' | '\u{2067}' | '\u{2068}'
        | '\u{2069}'
    )
}

fn truncate_chars(s: &str, max: usize) -> String {
    if max == 0 {
        return String::new();
    }
    let count = s.chars().count();
    if count <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max - 1).collect();
    out.push('…');
    out
}

fn push_line(out: &mut String, line: &str) {
    out.push('\n');
    out.push_str(line);
}

fn non_empty(v: &Option<String>) -> Option<&str> {
    v.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

fn title_for(kind: NotificationKind) -> (&'static str, &'static str) {
    match kind {
        NotificationKind::Login => ("🔐", "NEW LINUX LOGIN"),
        NotificationKind::FailedLogin => ("⚠️", "FAILED LINUX LOGIN"),
        NotificationKind::Logout => ("🚪", "LINUX LOGOUT"),
        NotificationKind::SshLogin => ("🔐", "NEW SSH LOGIN"),
        NotificationKind::SshFailed => ("⚠️", "FAILED SSH LOGIN"),
        NotificationKind::SshClosed => ("🚪", "SSH SESSION CLOSED"),
        NotificationKind::System => ("ℹ️", "SYSTEM EVENT"),
        NotificationKind::Security => ("🚨", "SECURITY EVENT"),
        NotificationKind::Online => ("🟢", "VIGIL ONLINE"),
        NotificationKind::Offline => ("🔴", "VIGIL GOING OFFLINE"),
    }
}

fn is_ssh(kind: NotificationKind) -> bool {
    matches!(kind, NotificationKind::SshLogin | NotificationKind::SshFailed | NotificationKind::SshClosed)
}

/// `SSH (publickey)` → `publickey`; anything else unchanged.
fn ssh_auth_method(method: &str) -> &str {
    let m = method.trim();
    m.strip_prefix("SSH (")
        .and_then(|r| r.strip_suffix(')'))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(m)
}

/// Render a login/logout/failed/SSH event as a Telegram HTML message.
///
/// Structure matches Windows Vigil — adapted for Linux (host instead of computer,
/// Linux-specific event titles).
pub fn render_event(d: &EventDetails, host: &str) -> String {
    use NotificationKind as K;
    let (emoji, title) = title_for(d.kind);
    let mut out = String::with_capacity(512);
    out.push_str(emoji);
    out.push_str(" <b>");
    out.push_str(title);
    out.push_str("</b>\n");

    let host_val = if host.trim().is_empty() { "unknown" } else { host };
    push_line(&mut out, &format!("🖥 Host: <code>{}</code>", esc(host_val, MAX_HOST)));
    let user = if d.user.trim().is_empty() { "unknown" } else { d.user.as_str() };
    push_line(&mut out, &format!("👤 User: <code>{}</code>", esc(user, MAX_USER)));

    let method = d.method.trim();
    if !method.is_empty() {
        if is_ssh(d.kind) {
            push_line(&mut out, &format!("🔑 Auth Method: {}", esc(ssh_auth_method(method), MAX_METHOD)));
        } else {
            push_line(&mut out, &format!("🔑 Login Method: {}", esc(method, MAX_METHOD)));
        }
    }
    if let Some(ip) = non_empty(&d.source_ip) {
        push_line(&mut out, &format!("🌍 Source IP: {}", esc(ip, MAX_ADDR)));
    }
    if let Some(h) = non_empty(&d.source_host) {
        push_line(&mut out, &format!("💻 Client: {}", esc(h, MAX_ADDR)));
    }
    if let Some(sess) = non_empty(&d.session) {
        push_line(&mut out, &format!("📋 Session: {}", esc(sess, MAX_ADDR)));
    }
    if let Some(reason) = non_empty(&d.reason) {
        let label = match d.kind {
            K::FailedLogin | K::SshFailed => "❗ Reason",
            K::Logout | K::SshClosed => "📝 Type",
            _ => "📝 Details",
        };
        push_line(&mut out, &format!("{label}: {}", esc(reason, MAX_REASON)));
    }
    for (k, v) in d.extra.iter().take(MAX_EXTRAS) {
        let key = k.trim();
        if key.eq_ignore_ascii_case("key") || key.to_ascii_lowercase().contains("fingerprint") {
            push_line(&mut out, &format!("🗝 {}: <code>{}</code>", esc(key, MAX_EXTRA_KEY), esc(v, MAX_EXTRA_VALUE)));
        } else if key.is_empty() {
            push_line(&mut out, &format!("🔹 {}", esc(v, MAX_EXTRA_VALUE)));
        } else {
            push_line(&mut out, &format!("🔹 {}: {}", esc(key, MAX_EXTRA_KEY), esc(v, MAX_EXTRA_VALUE)));
        }
    }
    push_line(&mut out, &format!("🕒 Time: {}", fmt_event_time(d.event_unix)));
    match d.kind {
        K::Login | K::SshLogin => push_line(&mut out, "✅ Status: Successful"),
        K::FailedLogin | K::SshFailed => push_line(&mut out, "❌ Status: Failed"),
        K::Logout | K::SshClosed | K::System | K::Security | K::Online | K::Offline => {}
    }
    out
}

/// Render a system/lifecycle message: `<emoji> <b>TITLE</b>` + key/value lines + time.
pub fn render_system(emoji: &str, title: &str, lines: &[(String, String)], event_unix: i64) -> String {
    let mut out = String::with_capacity(256);
    let e = esc(emoji, 8);
    if !e.is_empty() {
        out.push_str(&e);
        out.push(' ');
    }
    out.push_str("<b>");
    out.push_str(&esc(title, MAX_TITLE));
    out.push_str("</b>\n");
    for (k, v) in lines.iter().take(MAX_SYSTEM_LINES) {
        let key = k.trim();
        if key.is_empty() {
            push_line(&mut out, &esc(v, MAX_SYSTEM_VALUE));
        } else {
            push_line(&mut out, &format!("{}: {}", esc(key, MAX_EXTRA_KEY), esc(v, MAX_SYSTEM_VALUE)));
        }
    }
    push_line(&mut out, &format!("🕒 Time: {}", fmt_event_time(event_unix)));
    out
}

/// Online startup message.
pub fn format_online(host: &str, version: &str) -> String {
    render_system(
        "🟢",
        "VIGIL ONLINE",
        &[
            ("Host".into(), host.into()),
            ("Version".into(), version.into()),
            ("Telegram".into(), "🟢 Online".into()),
        ],
        now_unix(),
    )
}

/// Offline shutdown message.
pub fn format_offline(host: &str, reason: &str, uptime_secs: u64) -> String {
    render_system(
        "🔴",
        "VIGIL GOING OFFLINE",
        &[
            ("Host".into(), host.into()),
            ("Reason".into(), reason.into()),
            ("Uptime".into(), fmt_duration(uptime_secs)),
        ],
        now_unix(),
    )
}

/// Footnote appended when a notification is delivered late (>60s after the event).
/// Returns `None` when the delay is under the threshold or negative.
pub fn late_delivery_note(event_unix: i64, sent_unix: i64) -> Option<String> {
    let delay = sent_unix.checked_sub(event_unix)?;
    if delay < LATE_DELIVERY_THRESHOLD_SECS {
        return None;
    }
    Some(format!(
        "\n\n📨 <i>Delivered late — queued while offline (sent {})</i>",
        fmt_time_relative(sent_unix, event_unix)
    ))
}

/// Security/pairing alert helper: `<emoji> <b>TITLE</b>` + field lines + time, with host.
pub fn format_security(emoji: &str, title: &str, lines: &[(String, String)], host: &str) -> String {
    let mut all = vec![("Host".into(), host.into())];
    all.extend_from_slice(lines);
    render_system(emoji, title, &all, now_unix())
}

/// Alias kept for callers that use the old name.
#[inline]
pub fn format_event(d: &EventDetails, host: &str) -> String {
    render_event(d, host)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notify::NotificationKind;

    const T: i64 = 1_795_588_515; // 2026-11-25 06:35:15 UTC = 12:05:15 IST

    fn ev(kind: NotificationKind) -> EventDetails {
        EventDetails {
            kind,
            user: "alex".into(),
            method: "Interactive".into(),
            source_ip: None,
            source_host: None,
            session: None,
            reason: None,
            event_unix: T,
            extra: vec![],
        }
    }

    fn lines_of(s: &str) -> Vec<&str> {
        s.lines().collect()
    }

    #[test]
    fn escape() {
        assert_eq!(escape_html(r#"<b>evil&"x"</b>"#), "&lt;b&gt;evil&amp;&quot;x&quot;&lt;/b&gt;");
        assert_eq!(esc("a\nb\tc", 10), "a b c");
        assert_eq!(esc("abcdefghij", 5), "abcd…");
        assert_eq!(esc("evil\u{202E}gnp.exe\u{2066}x\u{200F}", 40), "evilgnp.exex");
    }

    #[test]
    fn linux_login_layout() {
        let mut d = ev(NotificationKind::Login);
        d.source_ip = Some("192.168.1.20".into());
        d.source_host = Some("LAPTOP-X".into());
        let s = render_event(&d, "ubuntu-server");
        let l = lines_of(&s);
        assert_eq!(l[0], "🔐 <b>NEW LINUX LOGIN</b>");
        assert_eq!(l[1], "");
        assert_eq!(l[2], "🖥 Host: <code>ubuntu-server</code>");
        assert_eq!(l[3], "👤 User: <code>alex</code>");
        assert_eq!(l[4], "🔑 Login Method: Interactive");
        assert_eq!(l[5], "🌍 Source IP: 192.168.1.20");
        assert_eq!(l[6], "💻 Client: LAPTOP-X");
        assert!(l[7].starts_with("🕒 Time: ") && l[7].contains(" · ") && l[7].contains("2026"));
        assert_eq!(l[8], "✅ Status: Successful");
        assert_eq!(l.len(), 9);
    }

    #[test]
    fn failed_login() {
        let mut d = ev(NotificationKind::FailedLogin);
        d.reason = Some("Incorrect password".into());
        d.extra = vec![("Source".into(), "Lock Screen".into())];
        let s = render_event(&d, "srv");
        assert!(s.starts_with("⚠️ <b>FAILED LINUX LOGIN</b>"));
        assert!(s.contains("\n❗ Reason: Incorrect password"));
        assert!(s.contains("\n🔹 Source: Lock Screen"));
        assert!(s.ends_with("\n❌ Status: Failed"));
    }

    #[test]
    fn logout_no_status_line() {
        let mut d = ev(NotificationKind::Logout);
        d.reason = Some("User-initiated logoff".into());
        let s = render_event(&d, "srv");
        assert!(s.starts_with("🚪 <b>LINUX LOGOUT</b>"));
        assert!(s.contains("\n📝 Type: User-initiated logoff"));
        assert!(!s.contains("Status:"));
    }

    #[test]
    fn ssh_login_auth_method_stripped() {
        let mut d = ev(NotificationKind::SshLogin);
        d.method = "SSH (publickey)".into();
        d.source_ip = Some("100.64.0.22".into());
        d.extra = vec![("Key".into(), "ED25519 SHA256:abc".into())];
        let s = render_event(&d, "srv");
        assert!(s.starts_with("🔐 <b>NEW SSH LOGIN</b>"));
        assert!(s.contains("\n🔑 Auth Method: publickey"));
        assert!(s.contains("\n🌍 Source IP: 100.64.0.22"));
        assert!(s.contains("\n🗝 Key: <code>ED25519 SHA256:abc</code>"));
        assert!(s.ends_with("\n✅ Status: Successful"));
    }

    #[test]
    fn ssh_failed_and_closed() {
        let mut d = ev(NotificationKind::SshFailed);
        d.method = "SSH (password)".into();
        let s = render_event(&d, "srv");
        assert!(s.starts_with("⚠️ <b>FAILED SSH LOGIN</b>"));
        assert!(s.ends_with("\n❌ Status: Failed"));

        let s = render_event(&ev(NotificationKind::SshClosed), "srv");
        assert!(s.starts_with("🚪 <b>SSH SESSION CLOSED</b>"));
        assert!(!s.contains("Status:"));
    }

    #[test]
    fn hostile_values_escaped_and_bounded() {
        let mut d = ev(NotificationKind::FailedLogin);
        d.user = "<b>evil&".into();
        d.extra = (0..50).map(|i| (format!("k{i}"), "<i>".into())).collect();
        let s = render_event(&d, "srv");
        assert!(s.contains("<code>&lt;b&gt;evil&amp;</code>"));
        assert!(!s.contains("<b>evil"));
        assert!(s.chars().count() < 4096);
        assert_eq!(s.matches("🔹").count(), MAX_EXTRAS);
    }

    #[test]
    fn system_message() {
        let s = render_system(
            "🟢",
            "VIGIL ONLINE",
            &[("Version".into(), "1.0.0".into()), ("".into(), "plain line".into())],
            T,
        );
        let l = lines_of(&s);
        assert_eq!(l[0], "🟢 <b>VIGIL ONLINE</b>");
        assert_eq!(l[1], "");
        assert_eq!(l[2], "Version: 1.0.0");
        assert_eq!(l[3], "plain line");
        assert!(l[4].starts_with("🕒 Time: "));
    }

    #[test]
    fn late_note_thresholds() {
        assert_eq!(late_delivery_note(T, T), None);
        assert_eq!(late_delivery_note(T, T + 59), None);
        assert_eq!(late_delivery_note(T, T - 3600), None);
        let n = late_delivery_note(T, T + 60).unwrap();
        assert!(n.starts_with("\n\n📨 <i>Delivered late — queued while offline (sent "));
        assert!(n.ends_with(")</i>"));
    }
}
