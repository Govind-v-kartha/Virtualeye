//! Journal monitor: spawns journalctl and feeds login/ssh events into the queue.

use std::io::{BufRead, BufReader};

use crate::context::AppContext;
use crate::features::Feature;
use crate::monitor::login::LoginTracker;
use crate::notify::format::format_event;

pub fn run(ctx: AppContext) {
    crate::log_info!("journal monitor starting");
    {
        let mut m = ctx.monitor.lock().unwrap_or_else(|e| e.into_inner());
        m.login_active = true;
        m.ssh_active = true;
    }

    loop {
        if ctx.stop.is_stopped() {
            break;
        }
        run_once(&ctx);
        // If journalctl exits unexpectedly, wait before restarting.
        if !ctx.stop.sleep(std::time::Duration::from_secs(5)) {
            break;
        }
    }

    {
        let mut m = ctx.monitor.lock().unwrap_or_else(|e| e.into_inner());
        m.login_active = false;
        m.ssh_active = false;
    }
    crate::log_info!("journal monitor stopped");
}

fn run_once(ctx: &AppContext) {
    let cursor = load_cursor(&ctx.paths);
    let mut cmd = std::process::Command::new("journalctl");
    cmd.args([
        "--output=json",
        "-f",
        "-n",
        "0",
        "-t",
        "systemd-logind",
        "-t",
        "sshd",
        "-t",
        "sshd-session",
        "-t",
        "unix_chkpwd",
        "-t",
        "gdm-password]",
        "-t",
        "gdm-password",
        "-t",
        "sudo",
        "-t",
        "su",
        "-t",
        "login",
        "-t",
        "lightdm",
        "-t",
        "sddm",
    ]);
    if let Some(c) = &cursor {
        cmd.arg(format!("--after-cursor={c}"));
    }
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::null());

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            crate::log_error!("cannot spawn journalctl: {e}");
            return;
        }
    };

    let stdout = match child.stdout.take() {
        Some(s) => s,
        None => {
            crate::log_error!("journalctl stdout missing");
            let _ = child.kill();
            return;
        }
    };

    let reader = BufReader::new(stdout);
    let mut tracker = LoginTracker::new();
    tracker.seed_active_sessions();
    let mut last_cursor: Option<String> = None;
    let mut cursor_dirty = false;

    for line in reader.lines() {
        if ctx.stop.is_stopped() {
            break;
        }

        let line = match line {
            Ok(l) if !l.is_empty() => l,
            _ => continue,
        };

        let entry: serde_json::Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(_) => continue,
        };

        // Track cursor for resume.
        if let Some(c) = entry["__CURSOR"].as_str() {
            last_cursor = Some(c.to_string());
            cursor_dirty = true;
        }

        process_entry(ctx, &mut tracker, &entry);

        // Persist cursor periodically.
        if cursor_dirty {
            if let Some(c) = &last_cursor {
                save_cursor(&ctx.paths, c);
                cursor_dirty = false;
            }
        }
    }

    let _ = child.kill();
    let _ = child.wait();
}

fn process_entry(ctx: &AppContext, tracker: &mut LoginTracker, entry: &serde_json::Value) {
    let settings = ctx.settings.get();

    // Try as systemd-logind / local PAM login, unlock, logout, or failed password.
    if settings.features.is_enabled(Feature::LoginMonitoring) {
        if let Some(detail) = tracker.parse(entry) {
            let enabled = match detail.kind {
                crate::notify::NotificationKind::Login => {
                    settings.features.is_enabled(Feature::LoginNotifications)
                }
                crate::notify::NotificationKind::Logout => {
                    settings.features.is_enabled(Feature::LogoutNotifications)
                }
                crate::notify::NotificationKind::FailedLogin => {
                    settings.features.is_enabled(Feature::FailedLoginNotifications)
                }
                _ => true,
            };
            if enabled {
                push_event(ctx, detail);
            }
            return;
        }
    }

    // Try as sshd event.
    if settings.features.is_enabled(Feature::SshMonitoring) {
        if let Some(detail) = crate::monitor::ssh::parse(entry) {
            let enabled = match detail.kind {
                crate::notify::NotificationKind::SshFailed => {
                    settings.features.is_enabled(Feature::FailedLoginNotifications)
                }
                _ => true,
            };
            if enabled {
                push_event(ctx, detail);
            }
        }
    }
}

fn push_event(ctx: &AppContext, detail: crate::notify::EventDetails) {
    let kind = detail.kind;
    let event_unix = detail.event_unix;
    let html = format_event(&detail, &ctx.host);

    if let Err(e) = ctx.queue.push(kind, event_unix, html, None) {
        crate::log_error!("queue push failed: {e}");
        return;
    }

    // Also record in history if it's a login/logout type.
    if matches!(
        kind,
        crate::notify::NotificationKind::Login
            | crate::notify::NotificationKind::Logout
            | crate::notify::NotificationKind::FailedLogin
            | crate::notify::NotificationKind::SshLogin
            | crate::notify::NotificationKind::SshFailed
            | crate::notify::NotificationKind::SshClosed
    ) {
        let hist = ctx.history.lock().unwrap_or_else(|e| e.into_inner());
        hist.push(&detail);
        hist.flush_if_due();
    }
}

fn cursor_path(paths: &crate::paths::DataPaths) -> std::path::PathBuf {
    paths.journal_cursor()
}

fn load_cursor(paths: &crate::paths::DataPaths) -> Option<String> {
    let p = cursor_path(paths);
    std::fs::read_to_string(p).ok().map(|s| s.trim().to_string())
}

fn save_cursor(paths: &crate::paths::DataPaths, cursor: &str) {
    let p = cursor_path(paths);
    let _ = std::fs::write(&p, cursor);
}
