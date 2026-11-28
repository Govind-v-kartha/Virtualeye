//! Inline keyboard builders and screen text — matches Windows Vigil UI structure.
//!
//! Callback data scheme (all ≤ 64 bytes):
//! `nav:<screen>` · `ft:<feature index>` · `pw:<power action>` ·
//! `act:lock|logout` · `ts:up|down` · `cf:<action>` (confirm) · `cx:<action>` (cancel) ·
//! `um:ls` (user list) · `um:rm:<telegram user id>` (remove user, admins only).

use crate::features::Feature;
use crate::notify::format::esc;
use crate::telegram::types::{InlineKeyboardButton as Btn, InlineKeyboardMarkup as Kb};
use crate::util::time::fmt_duration;

/// Maximum callback_data length (Telegram hard limit).
pub const MAX_CALLBACK_DATA: usize = 64;

// ── nav callbacks ─────────────────────────────────────────────────────────────

pub const NAV_MAIN: &str = "nav:main";
pub const NAV_STATUS: &str = "nav:status";
pub const NAV_NETWORK: &str = "nav:net";
pub const NAV_BATTERY: &str = "nav:bat";
pub const NAV_HISTORY: &str = "nav:hist";
pub const NAV_FEATURES: &str = "nav:feat";
pub const NAV_TAILSCALE: &str = "nav:ts";
pub const NAV_HELP: &str = "nav:help";

// ── action prefixes ───────────────────────────────────────────────────────────

/// Feature toggle prefix: `ft:<index>`.
pub const CB_FEATURE: &str = "ft:";
/// Power action prefix: `pw:<action>`.
pub const CB_POWER: &str = "pw:";
/// Lock/logout direct actions: `act:lock`, `act:logout`.
pub const CB_ACT: &str = "act:";
/// Power confirm prefix: `cf:<action>`.
pub const CB_CONFIRM: &str = "cf:";
/// Power cancel prefix: `cx:<action>`.
pub const CB_CANCEL: &str = "cx:";
/// Tailscale prefix: `ts:up`, `ts:down`.
pub const CB_TAILSCALE: &str = "ts:";
/// Users list callback.
pub const CB_USERS_LIST: &str = "um:ls";
/// Users remove prefix: `um:rm:<id>`.
pub const CB_USERS_REMOVE: &str = "um:rm:";

// ── button helpers ────────────────────────────────────────────────────────────

fn btn(text: &str, data: &str) -> Btn {
    Btn::callback(text, data)
}

fn nav_btn(text: &str, nav: &str) -> Btn {
    Btn::callback(text, nav)
}

fn refresh_back_row(nav: &str) -> Vec<Btn> {
    vec![nav_btn("🔄 Refresh", nav), nav_btn("⬅️ Back", NAV_MAIN)]
}

pub fn back_keyboard() -> Kb {
    Kb::new(vec![vec![nav_btn("⬅️ Back", NAV_MAIN)]])
}

pub fn menu_keyboard() -> Kb {
    Kb::new(vec![vec![nav_btn("🏠 Main menu", NAV_MAIN)]])
}

fn refresh_back_keyboard(nav: &str) -> Kb {
    Kb::new(vec![refresh_back_row(nav)])
}

// ── main menu ─────────────────────────────────────────────────────────────────

pub fn main_keyboard(is_admin: bool) -> Kb {
    let mut rows = vec![
        vec![nav_btn("📊 System Status", NAV_STATUS)],
        vec![nav_btn("🌐 Network", NAV_NETWORK), nav_btn("🔋 Battery", NAV_BATTERY)],
        vec![nav_btn("📜 Login History", NAV_HISTORY), nav_btn("⚙️ Features", NAV_FEATURES)],
    ];
    if is_admin {
        rows.push(vec![btn("⏻ Shutdown", "pw:shutdown"), btn("🔄 Restart", "pw:restart")]);
        rows.push(vec![btn("💤 Sleep", "pw:sleep"), btn("🌙 Hibernate", "pw:hibernate")]);
        rows.push(vec![btn("🔒 Lock", "act:lock"), btn("🚪 Logout", "act:logout")]);
    }
    rows.push(vec![nav_btn("🛡 Tailscale", NAV_TAILSCALE)]);
    if is_admin {
        rows.push(vec![nav_btn("👥 Users", "um:ls"), nav_btn("❓ Help", NAV_HELP)]);
    } else {
        rows.push(vec![nav_btn("❓ Help", NAV_HELP)]);
    }
    Kb::new(rows)
}

pub fn main_menu_text(host: &str, version: &str, queued: usize, login_st: &str, ssh_st: &str, uptime_secs: u64) -> String {
    format!(
        "🖥 <b>VIGIL REMOTE CONTROL</b>\n\
         ━━━━━━━━━━━━━━━━━━\n\
         🟢 <b>Online</b> · <code>{host}</code>\n\
         ⏱ Uptime: {uptime} · v{version}\n\
         🔐 Login monitor: {login} · SSH: {ssh}\n\
         📬 Queued alerts: {queued}",
        host = esc(host, 64),
        version = esc(version, 32),
        uptime = fmt_duration(uptime_secs),
        login = esc(login_st, 32),
        ssh = esc(ssh_st, 32),
    )
}

// ── system status ─────────────────────────────────────────────────────────────

pub fn status_screen(
    host: &str,
    os: &str,
    kernel: &str,
    uptime_secs: u64,
    version: &str,
    login_st: &str,
    ssh_st: &str,
    queued: usize,
    sessions: &[String],
) -> (String, Kb) {
    let mut s = String::with_capacity(512);
    s.push_str("📊 <b>SYSTEM STATUS</b>\n");
    s.push_str(&format!("\n🖥 Host: <code>{}</code>", esc(host, 64)));
    s.push_str(&format!("\n🐧 OS: {}", esc(os, 128)));
    s.push_str(&format!("\n🔧 Kernel: {}", esc(kernel, 128)));
    s.push_str(&format!("\n⏱ Uptime: {}", fmt_duration(uptime_secs)));
    if !version.is_empty() {
        s.push_str(&format!(" · v{}", esc(version, 32)));
    }
    s.push_str(&format!("\n🔐 Login monitor: {}", esc(login_st, 32)));
    s.push_str(&format!("\n🔑 SSH monitor: {}", esc(ssh_st, 32)));
    s.push_str(&format!("\n📬 Queued alerts: {queued}"));
    if !sessions.is_empty() {
        s.push_str("\n\n👥 <b>Sessions</b>");
        for sess in sessions.iter().take(10) {
            s.push_str(&format!("\n• {}", esc(sess, 128)));
        }
        if sessions.len() > 10 {
            s.push_str(&format!("\n• … and {} more", sessions.len() - 10));
        }
    }
    (s, refresh_back_keyboard(NAV_STATUS))
}

// ── network ───────────────────────────────────────────────────────────────────

pub fn network_screen(body: &str) -> (String, Kb) {
    let s = format!("🌐 <b>NETWORK STATUS</b>\n{body}");
    (s, refresh_back_keyboard(NAV_NETWORK))
}

// ── battery ───────────────────────────────────────────────────────────────────

pub fn battery_screen(body: &str) -> (String, Kb) {
    let s = format!("🔋 <b>BATTERY STATUS</b>\n{body}");
    (s, refresh_back_keyboard(NAV_BATTERY))
}

// ── login history ─────────────────────────────────────────────────────────────

pub fn history_screen(entries: &[(String, String, Option<String>)]) -> (String, Kb) {
    // entries: (compact_time, user, source_ip)
    let mut s = String::from("📜 <b>LOGIN HISTORY</b>\n");
    if entries.is_empty() {
        s.push_str("\n<i>No login events recorded yet.</i>");
    } else {
        s.push_str(&format!("<i>Last {} events, newest first</i>\n", entries.len()));
        for (when, user, ip) in entries {
            let ip_part = ip.as_deref().map(|i| format!(" · {}", esc(i, 45))).unwrap_or_default();
            s.push_str(&format!("\n• {} · {}{}", esc(when, 20), esc(user, 40), ip_part));
        }
    }
    (s, refresh_back_keyboard(NAV_HISTORY))
}

// ── features ──────────────────────────────────────────────────────────────────

fn dot(on: bool) -> &'static str {
    if on { "🟢" } else { "🔴" }
}

pub fn features_keyboard(features: &[(Feature, bool)]) -> Kb {
    let mut rows: Vec<Vec<Btn>> = features
        .chunks(2)
        .map(|chunk| {
            chunk
                .iter()
                .map(|(f, on)| {
                    btn(&format!("{} {}", dot(*on), f.short_label()), &format!("{CB_FEATURE}{}", f.index()))
                })
                .collect()
        })
        .collect();
    rows.push(vec![nav_btn("⬅️ Back", NAV_MAIN)]);
    Kb::new(rows)
}

pub fn features_screen(features: &[(Feature, bool)]) -> (String, Kb) {
    let mut s = String::from("⚙️ <b>VIGIL FEATURES</b>\n");
    for (f, on) in features {
        s.push_str(&format!("\n{} {}", dot(*on), f.label()));
    }
    s.push_str("\n\n<i>Tap a button to switch a feature on or off.</i>");
    let kb = features_keyboard(features);
    (s, kb)
}

pub fn feature_toggled_text(f: Feature, on: bool) -> String {
    format!("{} {}", f.label(), if on { "enabled" } else { "disabled" })
}

// ── tailscale ─────────────────────────────────────────────────────────────────

pub fn tailscale_keyboard(connected: bool, is_admin: bool) -> Kb {
    let mut rows = Vec::new();
    if is_admin {
        let toggle = if connected {
            btn("⏹ Down", "ts:down")
        } else {
            btn("▶️ Up", "ts:up")
        };
        rows.push(vec![toggle]);
    }
    rows.push(refresh_back_row(NAV_TAILSCALE));
    Kb::new(rows)
}

pub fn tailscale_screen(body: &str, connected: bool, is_admin: bool) -> (String, Kb) {
    let s = format!("🛡 <b>TAILSCALE</b>\n{body}");
    (s, tailscale_keyboard(connected, is_admin))
}

// ── power ─────────────────────────────────────────────────────────────────────

pub fn power_menu_keyboard() -> Kb {
    Kb::new(vec![
        vec![btn("💤 Sleep", "pw:sleep"), btn("❄️ Hibernate", "pw:hibernate")],
        vec![btn("🔄 Restart", "pw:restart"), btn("⏻ Shutdown", "pw:shutdown")],
        vec![nav_btn("⬅️ Back", NAV_MAIN)],
    ])
}

pub fn power_confirm_keyboard(action: &str) -> Kb {
    Kb::new(vec![vec![
        btn("✅ Confirm", &format!("{CB_CONFIRM}{action}")),
        btn("❌ Cancel", &format!("{CB_CANCEL}{action}")),
    ]])
}

// ── users ─────────────────────────────────────────────────────────────────────

pub fn users_screen(users: &[(i64, String, &str)], viewer: i64, viewer_is_admin: bool) -> (String, Kb) {
    // users: (chat_id, display_name, role_label)
    let mut s = format!("👥 <b>TELEGRAM USERS</b> ({})\n", users.len());
    if users.is_empty() {
        s.push_str("\n<i>Nobody is paired.</i>");
    }
    for (id, name, role) in users {
        let you = if *id == viewer { " <i>(you)</i>" } else { "" };
        let badge = if *role == "Admin" { "👑" } else { "👤" };
        s.push_str(&format!("\n{badge} <b>{}</b> · <code>{id}</code> · {role}{you}", esc(name, 64)));
    }
    s.push_str("\n\n<i>Admins can remove users. Add via pairing code.</i>");

    let mut rows: Vec<Vec<Btn>> = Vec::new();
    if viewer_is_admin {
        for (id, name, _) in users {
            if *id == viewer {
                continue;
            }
            let label = truncate_btn_label(name, 32);
            rows.push(vec![btn(&format!("🗑 Remove {label}"), &format!("um:rm:{id}"))]);
        }
    }
    rows.push(vec![btn("🔄 Refresh", CB_USERS_LIST), nav_btn("⬅️ Back", NAV_MAIN)]);
    (s, Kb::new(rows))
}

fn truncate_btn_label(s: &str, max: usize) -> String {
    let mut chars = s.chars();
    let mut out = String::new();
    for _ in 0..max {
        match chars.next() {
            Some(c) => out.push(c),
            None => return out,
        }
    }
    if chars.next().is_some() {
        out.push('…');
    }
    out
}

// ── pairing ───────────────────────────────────────────────────────────────────

pub fn paired_screen(host: &str) -> (String, Kb) {
    (
        format!("✅ Paired with {}. Send /menu to start.", esc(host, 64)),
        Kb::new(vec![vec![nav_btn("🏠 Open Menu", NAV_MAIN)]]),
    )
}

// ── help ──────────────────────────────────────────────────────────────────────

pub fn help_screen() -> (String, Kb) {
    let s = "❓ <b>HELP — VIGIL REMOTE CONTROL</b>\n\
             \n<b>Information</b>\n\
             /menu — control panel with buttons\n\
             /status — system status\n\
             /network — network information\n\
             /battery — battery status\n\
             /history — last 10 login events\n\
             /features — switch features on or off\n\
             \n<b>Power</b> (admin only, asks for confirmation)\n\
             /shutdown · /restart · /sleep · /hibernate\n\
             /cancel — cancel a pending confirmation\n\
             \n<b>Session</b> (admin only, immediate)\n\
             /lock — lock the session\n\
             /logout — log off the active user\n\
             \n<b>Tailscale</b>\n\
             /tailscale — status with Up/Down buttons\n\
             \n<b>Users</b>\n\
             /users — paired Telegram accounts\n\
             /pair CODE — pair a new account\n\
             \n<b>Security</b>\n\
             🔐 Only paired accounts (checked by numeric Telegram ID) can use this bot. \
             Commands older than 5 minutes are ignored."
        .to_string();
    (s, back_keyboard())
}

// ── misc ──────────────────────────────────────────────────────────────────────

pub fn disabled_screen(f: Feature) -> (String, Kb) {
    let kb = Kb::new(vec![vec![nav_btn("⚙️ Features", NAV_FEATURES), nav_btn("⬅️ Back", NAV_MAIN)]]);
    (format!("🚫 <b>{} is disabled.</b>\nEnable it in /features.", f.label()), kb)
}

pub fn admin_only_screen() -> (String, Kb) {
    (crate::service::text::ADMIN_ONLY.to_string(), back_keyboard())
}

pub fn unknown_command_screen() -> (String, Kb) {
    ("❓ Unknown command. Send /help for the list.".to_string(), back_keyboard())
}

pub fn nothing_to_cancel() -> String {
    "ℹ️ Nothing to cancel.".to_string()
}
