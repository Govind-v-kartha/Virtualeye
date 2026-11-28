//! Telegram bot: long-poll loop, message dispatch, sender loop, janitor loop.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use crate::context::AppContext;
use crate::notify::format::{esc, format_offline, format_online, format_security};
use crate::notify::NotificationKind;
use crate::service::commands::{self, handle_pair};
use crate::telegram::api::{self, ApiError};
use crate::telegram::types::{CallbackQuery, Message, Update};
use crate::telegram::ui::{
    NAV_MAIN, NAV_STATUS, NAV_NETWORK, NAV_BATTERY, NAV_HISTORY, NAV_FEATURES,
    NAV_TAILSCALE, NAV_HELP,
    CB_FEATURE, CB_POWER, CB_ACT, CB_CONFIRM, CB_CANCEL, CB_TAILSCALE,
    CB_USERS_LIST, CB_USERS_REMOVE,
};
use crate::util::time::now_unix;

const LONG_POLL_SECS: u64 = 10;
const STALE_THRESHOLD_SECS: i64 = 300;
const DENIED_ALERT_INTERVAL_SECS: i64 = 3600;

static DENIED_LAST_ALERT: std::sync::OnceLock<Mutex<HashMap<i64, i64>>> = std::sync::OnceLock::new();

fn should_alert_unauthorized(chat_id: i64, now: i64) -> bool {
    let lock = DENIED_LAST_ALERT.get_or_init(|| Mutex::new(HashMap::new()));
    let mut map = lock.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(&prev) = map.get(&chat_id) {
        if now >= prev && now - prev < DENIED_ALERT_INTERVAL_SECS {
            return false;
        }
    }
    if map.len() >= 256 {
        map.retain(|_, t| now - *t < DENIED_ALERT_INTERVAL_SECS);
    }
    map.insert(chat_id, now);
    true
}

const BOT_COMMANDS: &[(&str, &str)] = &[
    ("menu", "Open the control panel"),
    ("status", "System status"),
    ("network", "Network information"),
    ("battery", "Battery status"),
    ("history", "Recent logins"),
    ("features", "Switch features on or off"),
    ("tailscale", "Tailscale status and Up/Down"),
    ("lock", "Lock the screen (immediate)"),
    ("logout", "Log off active sessions"),
    ("shutdown", "Shut down (asks for confirmation)"),
    ("restart", "Restart (asks for confirmation)"),
    ("sleep", "Sleep (asks for confirmation)"),
    ("hibernate", "Hibernate (asks for confirmation)"),
    ("cancel", "Cancel a pending confirmation"),
    ("clear", "Delete menus and replies from this chat"),
    ("users", "Paired Telegram accounts"),
    ("pair", "Pair this Telegram account with a code"),
    ("help", "All commands and the security policy"),
];

// ── bot loop ──────────────────────────────────────────────────────────────────

pub fn run_bot(ctx: AppContext) {
    crate::log_info!("bot loop starting");
    let mut offset: i64 = 0;

    let mut commands_registered = match api::set_my_commands(&ctx.token, BOT_COMMANDS) {
        Ok(()) => true,
        Err(e) => {
            crate::log_warn!("setMyCommands error: {e}");
            false
        }
    };

    // Push an online notification to all users on start.
    push_online(&ctx);

    while !ctx.stop.is_stopped() {
        let updates = match api::get_updates(&ctx.token, offset, LONG_POLL_SECS) {
            Ok(u) => u,
            Err(e) => {
                crate::log_warn!("getUpdates error: {e}");
                ctx.stop.sleep(Duration::from_secs(5));
                continue;
            }
        };

        if !commands_registered {
            commands_registered = api::set_my_commands(&ctx.token, BOT_COMMANDS).is_ok();
        }

        for update in updates {
            offset = update.update_id + 1;
            if ctx.stop.is_stopped() {
                break;
            }
            handle_update(&ctx, update);
        }
    }

    // Push offline notification before stopping.
    push_offline(&ctx);
    crate::log_info!("bot loop stopped");
}

fn handle_update(ctx: &AppContext, update: Update) {
    if let Some(msg) = update.message {
        if let Err(e) = handle_message(ctx, msg) {
            crate::log_warn!("handle_message error: {e}");
        }
    } else if let Some(cb) = update.callback_query {
        if let Err(e) = handle_callback(ctx, cb) {
            crate::log_warn!("handle_callback error: {e}");
        }
    }
}

// ── message handling ──────────────────────────────────────────────────────────

fn handle_message(ctx: &AppContext, msg: Message) -> Result<(), ApiError> {
    let from = match &msg.from {
        Some(f) => f.clone(),
        None => return Ok(()),
    };
    if from.is_bot {
        return Ok(());
    }

    let chat_id = msg.chat.id;
    let now = now_unix();

    // Reject stale commands.
    if now - msg.date > STALE_THRESHOLD_SECS {
        crate::log_debug!("stale message from {chat_id}, age={}s", now - msg.date);
        return Ok(());
    }

    let text = msg.text.as_deref().unwrap_or("").trim().to_string();
    let authorized = ctx.settings.get().is_authorized(chat_id);

    // Handle pairing via /pair CODE or bare 8-digit code.
    if text.starts_with("/pair ") || text.starts_with("/start ") {
        let code = text.splitn(2, ' ').nth(1).unwrap_or("").trim();
        return handle_pair(ctx, chat_id, &from, code);
    }

    // 8-digit standalone code (pairing attempt).
    if text.chars().all(|c| c.is_ascii_digit()) && text.len() == 8 {
        if !authorized {
            return handle_pair(ctx, chat_id, &from, &text);
        }
    }

    if !authorized {
        // Log unauthorized access, leave group chats, and alert paired users (1/hr per sender).
        let uname = from.username.as_deref().unwrap_or("?");
        crate::log_warn!("SECURITY: unauthorized message from chat_id={chat_id} username={uname}");
        if msg.chat.chat_type != "private" {
            let _ = api::leave_chat(&ctx.token, chat_id);
        } else {
            let _ = api::send_message(
                &ctx.token,
                chat_id,
                "⛔ Access denied. This bot is private.",
                "HTML",
                None,
            );
            if should_alert_unauthorized(chat_id, now) {
                let mut who = from.first_name.clone().unwrap_or_else(|| "Unknown".into());
                if let Some(u) = &from.username {
                    who.push_str(&format!(" (@{u})"));
                }
                let html = format_security(
                    "🚨",
                    "UNAUTHORIZED BOT ACCESS",
                    &[
                        ("From".into(), format!("{} · <code>{}</code>", esc(&who, 64), chat_id)),
                        ("Message".into(), esc(&text, 64)),
                    ],
                    &ctx.host,
                );
                let _ = ctx.queue.push(NotificationKind::Security, now, html, None);
            }
        }
        return Ok(());
    }

    // Authorized users: dispatch slash commands or show menu/hint.
    let mut parts = text.split_whitespace();
    let raw_cmd = parts.next().unwrap_or("");
    let cmd_name = raw_cmd.split('@').next().unwrap_or("");
    let arg = parts.next().unwrap_or("").to_ascii_lowercase();

    let new_mid = match cmd_name {
        "/start" | "/menu" => commands::handle_menu(ctx, chat_id, None)?,
        "/status"          => commands::handle_status(ctx, chat_id, None)?,
        "/network"         => commands::handle_network(ctx, chat_id, None)?,
        "/battery"         => commands::handle_battery(ctx, chat_id, None)?,
        "/history"         => commands::handle_history(ctx, chat_id, None)?,
        "/features"        => commands::handle_features(ctx, chat_id, None)?,
        "/tailscale" => match arg.as_str() {
            "up"   => commands::handle_tailscale_toggle(ctx, chat_id, None, true)?,
            "down" => commands::handle_tailscale_toggle(ctx, chat_id, None, false)?,
            _      => commands::handle_tailscale_menu(ctx, chat_id, None)?,
        },
        "/users"           => commands::handle_users(ctx, chat_id, None)?,
        "/help"            => commands::handle_help(ctx, chat_id, None)?,
        "/pair" => {
            let (t, kb) = crate::telegram::ui::already_paired_screen();
            let r = api::send_message(&ctx.token, chat_id, &t, "HTML", Some(&kb))?;
            Some(r.message_id)
        }
        "/shutdown"        => commands::handle_power_confirm(ctx, chat_id, None, "shutdown")?,
        "/restart"         => commands::handle_power_confirm(ctx, chat_id, None, "restart")?,
        "/sleep"           => commands::handle_power_confirm(ctx, chat_id, None, "sleep")?,
        "/hibernate"       => commands::handle_power_confirm(ctx, chat_id, None, "hibernate")?,
        "/lock"            => commands::handle_power_execute(ctx, chat_id, None, "lock")?,
        "/logout"          => commands::handle_power_execute(ctx, chat_id, None, "logout")?,
        "/cancel"          => commands::handle_power_cancel(ctx, chat_id, None, None)?,
        "/clear"           => {
            let _ = api::delete_message(&ctx.token, chat_id, msg.message_id);
            commands::handle_clear(ctx, chat_id)?
        }
        c if c.starts_with('/') => {
            let (t, kb) = crate::telegram::ui::unknown_command_screen();
            let r = api::send_message(&ctx.token, chat_id, &t, "HTML", Some(&kb))?;
            Some(r.message_id)
        }
        _ => {
            let (t, kb) = crate::telegram::ui::plain_text_hint();
            let r = api::send_message(&ctx.token, chat_id, &t, "HTML", Some(&kb))?;
            Some(r.message_id)
        }
    };
    if let Some(mid) = new_mid {
        ctx.janitor.track(chat_id, mid);
    }
    Ok(())
}

// ── callback handling ─────────────────────────────────────────────────────────

fn handle_callback(ctx: &AppContext, cb: CallbackQuery) -> Result<(), ApiError> {
    let chat_id = cb.from.id;
    let authorized = ctx.settings.get().is_authorized(chat_id);

    // Always answer to avoid Telegram spinner.
    let _ = api::answer_callback_query(&ctx.token, &cb.id, None);

    if !authorized {
        let uname = cb.from.username.as_deref().unwrap_or("?");
        crate::log_warn!("SECURITY: unauthorized callback from chat_id={chat_id} username={uname}");
        return Ok(());
    }

    let data = cb.data.as_deref().unwrap_or("");
    let edit_msg_id = cb.message.as_ref().map(|m| m.message_id);

    // Track old message for janitor before we replace it.
    // The edit calls update it in place; no new message to track.

    let new_msg_id = dispatch_callback(ctx, chat_id, edit_msg_id, data)?;

    // If we sent a NEW message (not edit), track it.
    if let Some(mid) = new_msg_id {
        ctx.janitor.track(chat_id, mid);
    }

    Ok(())
}

fn dispatch_callback(
    ctx: &AppContext,
    chat_id: i64,
    edit_id: Option<i64>,
    data: &str,
) -> Result<Option<i64>, ApiError> {
    // nav: screens
    if data == NAV_MAIN    { return commands::handle_menu(ctx, chat_id, edit_id); }
    if data == NAV_STATUS  { return commands::handle_status(ctx, chat_id, edit_id); }
    if data == NAV_NETWORK { return commands::handle_network(ctx, chat_id, edit_id); }
    if data == NAV_BATTERY { return commands::handle_battery(ctx, chat_id, edit_id); }
    if data == NAV_HISTORY { return commands::handle_history(ctx, chat_id, edit_id); }
    if data == NAV_FEATURES{ return commands::handle_features(ctx, chat_id, edit_id); }
    if data == NAV_TAILSCALE{ return commands::handle_tailscale_menu(ctx, chat_id, edit_id); }
    if data == NAV_HELP    { return commands::handle_help(ctx, chat_id, edit_id); }

    // users
    if data == CB_USERS_LIST { return commands::handle_users(ctx, chat_id, edit_id); }
    if let Some(id) = data.strip_prefix(CB_USERS_REMOVE) {
        if let Ok(target) = id.parse::<i64>() {
            return commands::handle_user_remove(ctx, chat_id, edit_id, target);
        }
    }

    // feature toggle: ft:<index>
    if let Some(rest) = data.strip_prefix(CB_FEATURE) {
        if let Ok(idx) = rest.parse::<usize>() {
            return commands::handle_feature_toggle(ctx, chat_id, edit_id, idx);
        }
    }

    // power confirm: cf:<action>
    if let Some(action) = data.strip_prefix(CB_CONFIRM) {
        return commands::handle_power_confirmed_execute(ctx, chat_id, edit_id, action);
    }

    // power cancel: cx:<action>
    if let Some(action) = data.strip_prefix(CB_CANCEL) {
        return commands::handle_power_cancel(ctx, chat_id, edit_id, Some(action));
    }

    // power action: pw:<action> → show confirm
    if let Some(action) = data.strip_prefix(CB_POWER) {
        return commands::handle_power_confirm(ctx, chat_id, edit_id, action);
    }

    // act:lock or act:logout — immediate
    if let Some(action) = data.strip_prefix(CB_ACT) {
        return commands::handle_power_execute(ctx, chat_id, edit_id, action);
    }

    // tailscale toggle: ts:up / ts:down
    if let Some(dir) = data.strip_prefix(CB_TAILSCALE) {
        return commands::handle_tailscale_toggle(ctx, chat_id, edit_id, dir == "up");
    }

    Ok(None)
}

// ── sender loop ───────────────────────────────────────────────────────────────

pub fn run_sender(ctx: AppContext) {
    crate::log_info!("sender loop starting");
    let waker = std::sync::Arc::new(crate::util::Signal::new());
    ctx.queue.set_waker(waker.clone());

    while !ctx.stop.is_stopped() {
        // Wait for queue waker or timeout.
        waker.wait_timeout(Duration::from_secs(60));
        waker.reset();

        if ctx.stop.is_stopped() {
            break;
        }

        drain_queue(&ctx);
    }

    // Final drain before stopping.
    drain_queue(&ctx);
    let _ = ctx.queue.flush();
    crate::log_info!("sender loop stopped");
}

fn drain_queue(ctx: &AppContext) {
    loop {
        let notif = match ctx.queue.front() {
            Some(n) => n,
            None => break,
        };

        let users = ctx.settings.get().users.clone();
        if users.is_empty() {
            break;
        }

        let mut all_delivered = true;
        for user in &users {
            if notif.delivered_to.contains(&user.chat_id) {
                continue;
            }
            match api::send_message(&ctx.token, user.chat_id, &notif.html, "HTML", None) {
                Ok(r) => {
                    ctx.note_delivered();
                    // Permanent notifications are not tracked for auto-deletion.
                    if !notif.kind.is_permanent() {
                        ctx.janitor.track(user.chat_id, r.message_id);
                    }
                    if let Err(e) = ctx.queue.mark_delivered(notif.id, user.chat_id) {
                        crate::log_warn!("mark_delivered {}: {e}", notif.id);
                    }
                }
                Err(e) => {
                    crate::log_warn!("send to {}: {e}", user.chat_id);
                    all_delivered = false;
                }
            }
        }

        if all_delivered {
            if let Err(e) = ctx.queue.ack(notif.id) {
                crate::log_warn!("ack {}: {e}", notif.id);
            }
        } else {
            // Not all sent; will retry next cycle.
            break;
        }
    }
}

// ── janitor loop ──────────────────────────────────────────────────────────────

pub fn run_janitor(ctx: AppContext) {
    crate::log_info!("janitor loop starting");
    while !ctx.stop.sleep(Duration::from_secs(60)) {
        let due = ctx.janitor.due();
        for m in due {
            match api::delete_message(&ctx.token, m.chat_id, m.message_id) {
                Ok(()) | Err(_) => {
                    // Remove from tracking regardless — message may already be gone.
                    ctx.janitor.remove(m.chat_id, m.message_id);
                }
            }
        }
        ctx.janitor.flush();
    }
    crate::log_info!("janitor loop stopped");
}

// ── online / offline notifications ───────────────────────────────────────────

fn push_online(ctx: &AppContext) {
    let settings = ctx.settings.get();
    if !settings.lifecycle_notifications || settings.users.is_empty() {
        return;
    }
    let html = format_online(&ctx.host, crate::context::VERSION);
    let _ = ctx.queue.push(NotificationKind::Online, now_unix(), html, None);
}

fn push_offline(ctx: &AppContext) {
    let settings = ctx.settings.get();
    if !settings.lifecycle_notifications || settings.users.is_empty() {
        return;
    }
    let uptime = now_unix().saturating_sub(ctx.started_unix).max(0) as u64;
    let html = format_offline(&ctx.host, "Service stopping", uptime);
    // Send directly (can't rely on queue sender being alive).
    for user in &settings.users {
        let _ = api::send_message(&ctx.token, user.chat_id, &html, "HTML", None);
    }
}
