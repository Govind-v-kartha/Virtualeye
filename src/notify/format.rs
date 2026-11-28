//! Telegram HTML message formatting for all event types.

use crate::notify::{EventDetails, NotificationKind};
use crate::util::time::{format_unix, now_unix};

/// Escape HTML special characters for Telegram HTML parse mode.
pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

pub fn format_event(d: &EventDetails, host: &str) -> String {
    let ts = format_unix(d.event_unix);
    let (title, icon) = match d.kind {
        NotificationKind::Login => ("NEW LINUX LOGIN", "🔓"),
        NotificationKind::FailedLogin => ("FAILED LOGIN", "⚠️"),
        NotificationKind::Logout => ("LINUX LOGOUT", "🔒"),
        NotificationKind::SshLogin => ("NEW SSH LOGIN", "🔓"),
        NotificationKind::SshFailed => ("FAILED SSH LOGIN", "⚠️"),
        NotificationKind::SshClosed => ("SSH SESSION CLOSED", "🔌"),
        NotificationKind::Security => ("SECURITY ALERT", "🚨"),
        NotificationKind::System => ("SYSTEM", "ℹ️"),
        NotificationKind::Online => ("VIGIL ONLINE", "✅"),
        NotificationKind::Offline => ("VIGIL GOING OFFLINE", "🔴"),
    };

    let mut lines = vec![
        format!("{icon} <b>{title}</b>"),
        format!("🖥 <b>Host:</b> {}", esc(host)),
        format!("👤 <b>User:</b> {}", esc(&d.user)),
    ];

    if !d.method.is_empty() {
        lines.push(format!("🔑 <b>Method:</b> {}", esc(&d.method)));
    }
    if let Some(ip) = &d.source_ip {
        lines.push(format!("🌐 <b>Source IP:</b> {}", esc(ip)));
    }
    if let Some(h) = &d.source_host {
        lines.push(format!("🏠 <b>From:</b> {}", esc(h)));
    }
    if let Some(s) = &d.session {
        lines.push(format!("📋 <b>Session:</b> {}", esc(s)));
    }
    for (k, v) in &d.extra {
        lines.push(format!("  <b>{}:</b> {}", esc(k), esc(v)));
    }
    lines.push(format!("🕐 <b>Time:</b> {}", esc(&ts)));

    let late_secs = now_unix() - d.event_unix;
    if late_secs > 60 {
        let late = crate::util::time::format_duration(late_secs as u64);
        lines.push(format!("⏳ <i>Delivered {late} late</i>"));
    }

    lines.join("\n")
}

pub fn format_online(host: &str, version: &str) -> String {
    format!(
        "✅ <b>VIGIL ONLINE</b>\n🖥 <b>Host:</b> {}\n🔖 <b>Version:</b> {}\n🕐 <b>Time:</b> {}",
        esc(host),
        esc(version),
        format_unix(now_unix())
    )
}

pub fn format_offline(host: &str) -> String {
    format!(
        "🔴 <b>VIGIL GOING OFFLINE</b>\n🖥 <b>Host:</b> {}\n🕐 <b>Time:</b> {}",
        esc(host),
        format_unix(now_unix())
    )
}

pub fn format_security(icon: &str, title: &str, lines: &[(String, String)], host: &str) -> String {
    let mut out = vec![format!("{icon} <b>{}</b>", esc(title)), format!("🖥 <b>Host:</b> {}", esc(host))];
    for (k, v) in lines {
        out.push(format!("  <b>{}:</b> {}", esc(k), esc(v)));
    }
    out.push(format!("🕐 <b>Time:</b> {}", format_unix(now_unix())));
    out.join("\n")
}
