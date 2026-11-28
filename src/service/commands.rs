//! Telegram command and callback handlers.

use crate::config::{AuthorizedUser, Role, MAX_USERS};
use crate::context::{AppContext, VERSION};
use crate::features::Feature;
use crate::notify::format::{esc, format_security};
use crate::pairing::TryPairResult;
use crate::sys::{battery, network, power, tailscale, session};
use crate::telegram::api::{self, ApiError};
use crate::telegram::types::InlineKeyboardMarkup;
use crate::telegram::ui;
use crate::util::time::{fmt_short_datetime, now_unix};

// ── send helpers ──────────────────────────────────────────────────────────────

fn send(token: &str, chat_id: i64, text: &str, kb: Option<&InlineKeyboardMarkup>) -> Result<i64, ApiError> {
    let r = api::send_message(token, chat_id, text, "HTML", kb)?;
    Ok(r.message_id)
}

fn edit(
    token: &str,
    chat_id: i64,
    message_id: i64,
    text: &str,
    kb: Option<&InlineKeyboardMarkup>,
) -> Result<(), ApiError> {
    api::edit_message_text(token, chat_id, message_id, text, "HTML", kb)
}

fn reply_or_edit(
    token: &str,
    chat_id: i64,
    edit_id: Option<i64>,
    text: &str,
    kb: Option<&InlineKeyboardMarkup>,
) -> Result<Option<i64>, ApiError> {
    if let Some(mid) = edit_id {
        edit(token, chat_id, mid, text, kb)?;
        Ok(None)
    } else {
        let mid = send(token, chat_id, text, kb)?;
        Ok(Some(mid))
    }
}

// ── menu ──────────────────────────────────────────────────────────────────────

pub fn handle_menu(ctx: &AppContext, chat_id: i64, edit_id: Option<i64>) -> Result<Option<i64>, ApiError> {
    let settings = ctx.settings.get();
    let is_admin = settings.is_admin(chat_id);
    let monitor = ctx.monitor.lock().unwrap_or_else(|e| e.into_inner());
    let login_st = if monitor.login_active { "Active" } else { "Inactive" };
    let ssh_st = if monitor.ssh_active { "Active" } else { "Inactive" };
    drop(monitor);
    let si = crate::sys::sysinfo::read();
    let text = ui::main_menu_text(&ctx.host, VERSION, ctx.queue.len(), login_st, ssh_st, si.uptime_secs);
    let kb = ui::main_keyboard(is_admin);
    reply_or_edit(&ctx.token, chat_id, edit_id, &text, Some(&kb))
}

// ── status ────────────────────────────────────────────────────────────────────

pub fn handle_status(ctx: &AppContext, chat_id: i64, edit_id: Option<i64>) -> Result<Option<i64>, ApiError> {
    let si = crate::sys::sysinfo::read();
    let os = si.os_name.as_deref().unwrap_or("Linux").to_string();
    let kernel = si.kernel.as_deref().unwrap_or("?").to_string();
    let raw_sessions = session::list_sessions();
    let session_lines: Vec<String> = raw_sessions
        .iter()
        .map(|s| format!("{} · tty={} · seat={}", s.user, s.tty, s.seat))
        .collect();
    let monitor = ctx.monitor.lock().unwrap_or_else(|e| e.into_inner());
    let login_st = if monitor.login_active { "Active" } else { "Inactive" };
    let ssh_st = if monitor.ssh_active { "Active" } else { "Inactive" };
    drop(monitor);
    let (text, kb) = ui::status_screen(
        &ctx.host,
        &os,
        &kernel,
        si.uptime_secs,
        VERSION,
        login_st,
        ssh_st,
        ctx.queue.len(),
        &session_lines,
    );
    reply_or_edit(&ctx.token, chat_id, edit_id, &text, Some(&kb))
}

// ── network ───────────────────────────────────────────────────────────────────

pub fn handle_network(ctx: &AppContext, chat_id: i64, edit_id: Option<i64>) -> Result<Option<i64>, ApiError> {
    let settings = ctx.settings.get();
    if !settings.features.is_enabled(Feature::NetworkInfo) {
        let (t, kb) = ui::disabled_screen(Feature::NetworkInfo);
        return reply_or_edit(&ctx.token, chat_id, edit_id, &t, Some(&kb));
    }
    let ifaces = network::read();
    let body = network::format_interfaces(&ifaces);
    let (text, kb) = ui::network_screen(&body);
    reply_or_edit(&ctx.token, chat_id, edit_id, &text, Some(&kb))
}

// ── battery ───────────────────────────────────────────────────────────────────

pub fn handle_battery(ctx: &AppContext, chat_id: i64, edit_id: Option<i64>) -> Result<Option<i64>, ApiError> {
    let settings = ctx.settings.get();
    if !settings.features.is_enabled(Feature::BatteryInfo) {
        let (t, kb) = ui::disabled_screen(Feature::BatteryInfo);
        return reply_or_edit(&ctx.token, chat_id, edit_id, &t, Some(&kb));
    }
    let body = match battery::read() {
        Some(b) => battery::format_battery(&b),
        None => "\nNo battery found (desktop system).".to_string(),
    };
    let (text, kb) = ui::battery_screen(&body);
    reply_or_edit(&ctx.token, chat_id, edit_id, &text, Some(&kb))
}

// ── history ───────────────────────────────────────────────────────────────────

pub fn handle_history(ctx: &AppContext, chat_id: i64, edit_id: Option<i64>) -> Result<Option<i64>, ApiError> {
    let hist = ctx.history.lock().unwrap_or_else(|e| e.into_inner());
    let raw = hist.last_n(10);
    drop(hist);
    let entries: Vec<(String, String, Option<String>)> = raw
        .iter()
        .rev()
        .map(|e| {
            let when = fmt_short_datetime(e.event_unix);
            let user = esc(&e.user, 40);
            let ip = e.source_ip.as_deref().map(|i| esc(i, 45));
            (when, user, ip)
        })
        .collect();
    let (text, kb) = ui::history_screen(&entries);
    reply_or_edit(&ctx.token, chat_id, edit_id, &text, Some(&kb))
}

// ── features ──────────────────────────────────────────────────────────────────

pub fn handle_features(ctx: &AppContext, chat_id: i64, edit_id: Option<i64>) -> Result<Option<i64>, ApiError> {
    let settings = ctx.settings.get();
    if !settings.is_admin(chat_id) {
        let (t, kb) = ui::admin_only_screen();
        return reply_or_edit(&ctx.token, chat_id, edit_id, &t, Some(&kb));
    }
    let pairs: Vec<(Feature, bool)> = settings.features.iter().collect();
    let (text, kb) = ui::features_screen(&pairs);
    reply_or_edit(&ctx.token, chat_id, edit_id, &text, Some(&kb))
}

pub fn handle_feature_toggle(
    ctx: &AppContext,
    chat_id: i64,
    edit_id: Option<i64>,
    index: usize,
) -> Result<Option<i64>, ApiError> {
    if !ctx.settings.get().is_admin(chat_id) {
        let (t, kb) = ui::admin_only_screen();
        return reply_or_edit(&ctx.token, chat_id, edit_id, &t, Some(&kb));
    }
    let feature = match Feature::from_index(index) {
        Some(f) => f,
        None => return reply_or_edit(&ctx.token, chat_id, edit_id, "❓ Unknown feature.", None),
    };
    let new_state = {
        let mut new_state = false;
        ctx.settings.update(|s| { new_state = s.features.toggle(feature); });
        new_state
    };
    if let Err(e) = ctx.settings.get().save(&ctx.paths.settings()) {
        crate::log_error!("save settings: {e}");
    }
    let updated = ctx.settings.get();
    let pairs: Vec<(Feature, bool)> = updated.features.iter().collect();
    let (mut text, kb) = ui::features_screen(&pairs);
    // Prepend toggle result note.
    let note = format!("\n<i>{} {}</i>", feature.label(), if new_state { "enabled" } else { "disabled" });
    text.push_str(&note);
    reply_or_edit(&ctx.token, chat_id, edit_id, &text, Some(&kb))
}

// ── power ─────────────────────────────────────────────────────────────────────

pub fn handle_power_menu(ctx: &AppContext, chat_id: i64, edit_id: Option<i64>) -> Result<Option<i64>, ApiError> {
    let settings = ctx.settings.get();
    if !settings.is_admin(chat_id) {
        let (t, kb) = ui::admin_only_screen();
        return reply_or_edit(&ctx.token, chat_id, edit_id, &t, Some(&kb));
    }
    if !settings.features.is_enabled(Feature::PowerManagement) {
        let (t, kb) = ui::disabled_screen(Feature::PowerManagement);
        return reply_or_edit(&ctx.token, chat_id, edit_id, &t, Some(&kb));
    }
    let kb = ui::power_menu_keyboard();
    reply_or_edit(&ctx.token, chat_id, edit_id, "⚡ <b>POWER</b>\nChoose action:", Some(&kb))
}

pub fn handle_power_confirm(
    ctx: &AppContext,
    chat_id: i64,
    edit_id: Option<i64>,
    action: &str,
) -> Result<Option<i64>, ApiError> {
    if !ctx.settings.get().is_admin(chat_id) {
        let (t, kb) = ui::admin_only_screen();
        return reply_or_edit(&ctx.token, chat_id, edit_id, &t, Some(&kb));
    }
    if !ctx.settings.get().features.is_enabled(Feature::PowerManagement) {
        let (t, kb) = ui::disabled_screen(Feature::PowerManagement);
        return reply_or_edit(&ctx.token, chat_id, edit_id, &t, Some(&kb));
    }
    let pa = match power::PowerAction::from_str(action) {
        Some(a) => a,
        None => return reply_or_edit(&ctx.token, chat_id, edit_id, "❓ Unknown action.", None),
    };
    {
        let mut map = ctx.pending_confirms.lock().unwrap_or_else(|e| e.into_inner());
        map.insert((chat_id, action.to_string()), now_unix() + 60);
    }
    let kb = ui::power_confirm_keyboard(action);
    let text = format!(
        "⚡ <b>POWER</b>\nConfirm: <b>{}</b>\n\n<i>Tap Confirm within 60 seconds.</i>",
        esc(pa.label(), 64)
    );
    reply_or_edit(&ctx.token, chat_id, edit_id, &text, Some(&kb))
}

pub fn handle_power_execute(
    ctx: &AppContext,
    chat_id: i64,
    edit_id: Option<i64>,
    action: &str,
) -> Result<Option<i64>, ApiError> {
    let settings = ctx.settings.get();
    if !settings.is_admin(chat_id) {
        let (t, kb) = ui::admin_only_screen();
        return reply_or_edit(&ctx.token, chat_id, edit_id, &t, Some(&kb));
    }
    if !settings.features.is_enabled(Feature::PowerManagement) {
        let (t, kb) = ui::disabled_screen(Feature::PowerManagement);
        return reply_or_edit(&ctx.token, chat_id, edit_id, &t, Some(&kb));
    }
    let pa = match power::PowerAction::from_str(action) {
        Some(a) => a,
        None => return reply_or_edit(&ctx.token, chat_id, edit_id, "❓ Unknown action.", None),
    };
    if let Some(mid) = edit_id {
        let _ = edit(&ctx.token, chat_id, mid, &format!("⚡ Executing: <b>{}</b>…", esc(pa.label(), 64)), None);
    }
    match power::execute(pa) {
        Ok(()) => Ok(None),
        Err(e) => {
            crate::log_error!("power execute {action}: {e}");
            reply_or_edit(&ctx.token, chat_id, edit_id, &format!("❌ Failed: {}", esc(&e, 300)), None)
        }
    }
}

pub fn handle_power_confirmed_execute(
    ctx: &AppContext,
    chat_id: i64,
    edit_id: Option<i64>,
    action: &str,
) -> Result<Option<i64>, ApiError> {
    let now = now_unix();
    let valid = {
        let mut map = ctx.pending_confirms.lock().unwrap_or_else(|e| e.into_inner());
        let key = (chat_id, action.to_string());
        let ok = matches!(map.get(&key), Some(&exp) if now < exp);
        map.remove(&key);
        ok
    };
    if !valid {
        return reply_or_edit(
            &ctx.token,
            chat_id,
            edit_id,
            "⌛ Confirmation expired. Use /menu to start again.",
            Some(&ui::menu_keyboard()),
        );
    }
    handle_power_execute(ctx, chat_id, edit_id, action)
}

// ── tailscale ─────────────────────────────────────────────────────────────────

pub fn handle_tailscale_menu(
    ctx: &AppContext,
    chat_id: i64,
    edit_id: Option<i64>,
) -> Result<Option<i64>, ApiError> {
    let settings = ctx.settings.get();
    if !settings.features.is_enabled(Feature::TailscaleManagement) {
        let (t, kb) = ui::disabled_screen(Feature::TailscaleManagement);
        return reply_or_edit(&ctx.token, chat_id, edit_id, &t, Some(&kb));
    }
    let st = tailscale::status();
    let body = tailscale::format_status(&st);
    let is_admin = settings.is_admin(chat_id);
    let (text, kb) = ui::tailscale_screen(&body, st.connected, is_admin);
    reply_or_edit(&ctx.token, chat_id, edit_id, &text, Some(&kb))
}

pub fn handle_tailscale_toggle(
    ctx: &AppContext,
    chat_id: i64,
    edit_id: Option<i64>,
    up: bool,
) -> Result<Option<i64>, ApiError> {
    let settings = ctx.settings.get();
    if !settings.is_admin(chat_id) {
        let (t, kb) = ui::admin_only_screen();
        return reply_or_edit(&ctx.token, chat_id, edit_id, &t, Some(&kb));
    }
    if !settings.features.is_enabled(Feature::TailscaleManagement) {
        let (t, kb) = ui::disabled_screen(Feature::TailscaleManagement);
        return reply_or_edit(&ctx.token, chat_id, edit_id, &t, Some(&kb));
    }
    let result = if up { tailscale::up() } else { tailscale::down() };
    match result {
        Ok(()) => handle_tailscale_menu(ctx, chat_id, edit_id),
        Err(e) => {
            crate::log_error!("tailscale toggle: {e}");
            reply_or_edit(&ctx.token, chat_id, edit_id, &format!("❌ {}", esc(&e, 300)), None)
        }
    }
}

// ── users ─────────────────────────────────────────────────────────────────────

pub fn handle_users(ctx: &AppContext, chat_id: i64, edit_id: Option<i64>) -> Result<Option<i64>, ApiError> {
    let settings = ctx.settings.get();
    if !settings.is_admin(chat_id) {
        let (t, kb) = ui::admin_only_screen();
        return reply_or_edit(&ctx.token, chat_id, edit_id, &t, Some(&kb));
    }
    let viewer_is_admin = true;
    let list: Vec<(i64, String, &str)> = settings
        .users
        .iter()
        .map(|u| (u.chat_id, u.display_name(), u.role.label()))
        .collect();
    let (text, kb) = ui::users_screen(&list, chat_id, viewer_is_admin);
    reply_or_edit(&ctx.token, chat_id, edit_id, &text, Some(&kb))
}

pub fn handle_user_remove(
    ctx: &AppContext,
    chat_id: i64,
    edit_id: Option<i64>,
    target_id: i64,
) -> Result<Option<i64>, ApiError> {
    if !ctx.settings.get().is_admin(chat_id) {
        let (t, kb) = ui::admin_only_screen();
        return reply_or_edit(&ctx.token, chat_id, edit_id, &t, Some(&kb));
    }
    if target_id == chat_id {
        return reply_or_edit(&ctx.token, chat_id, edit_id, "❌ Cannot remove yourself.", Some(&ui::back_keyboard()));
    }
    ctx.settings.update(|s| s.users.retain(|u| u.chat_id != target_id));
    if let Err(e) = ctx.settings.get().save(&ctx.paths.settings()) {
        crate::log_error!("save settings after remove: {e}");
    }
    crate::log_info!("user removed: target_id={target_id} by admin={chat_id}");
    handle_users(ctx, chat_id, edit_id)
}

// ── help ──────────────────────────────────────────────────────────────────────

pub fn handle_help(ctx: &AppContext, chat_id: i64, edit_id: Option<i64>) -> Result<Option<i64>, ApiError> {
    let (text, kb) = ui::help_screen();
    reply_or_edit(&ctx.token, chat_id, edit_id, &text, Some(&kb))
}

// ── pairing ───────────────────────────────────────────────────────────────────

pub fn handle_pair(
    ctx: &AppContext,
    chat_id: i64,
    from: &crate::telegram::types::User,
    code: &str,
) -> Result<(), ApiError> {
    if ctx.settings.get().is_authorized(chat_id) {
        api::send_message(&ctx.token, chat_id, crate::service::text::ALREADY_PAIRED, "HTML", None)?;
        return Ok(());
    }
    if ctx.settings.get().users.len() >= MAX_USERS {
        api::send_message(&ctx.token, chat_id, crate::service::text::MAX_USERS, "HTML", None)?;
        return Ok(());
    }
    match ctx.pairing.try_pair(code, chat_id) {
        TryPairResult::Matched(role) => {
            let au = AuthorizedUser {
                chat_id,
                username: from.username.clone(),
                first_name: from.first_name.clone(),
                role,
                added_unix: now_unix(),
            };
            ctx.settings.update(|s| s.users.push(au));
            if let Err(e) = ctx.settings.get().save(&ctx.paths.settings()) {
                crate::log_error!("save settings after pair: {e}");
            }
            let msg = match role {
                Role::Admin => crate::service::text::PAIRING_SUCCESS_ADMIN,
                Role::User => crate::service::text::PAIRING_SUCCESS_USER,
            };
            api::send_message(&ctx.token, chat_id, msg, "HTML", None)?;
            let name = from
                .first_name
                .clone()
                .or_else(|| from.username.as_ref().map(|u| format!("@{u}")))
                .unwrap_or_else(|| "Someone".into());
            let html = format_security(
                "👤",
                "New User Paired",
                &[("User".into(), esc(&name, 128)), ("Role".into(), esc(role.label(), 32))],
                &ctx.host,
            );
            let _ = ctx.queue.push_excluding(
                crate::notify::NotificationKind::Security,
                now_unix(),
                html,
                None,
                &[chat_id],
            );
            crate::log_info!("paired chat_id={chat_id} role={}", role.label());
        }
        TryPairResult::Failed { locked_out: false } => {
            api::send_message(&ctx.token, chat_id, crate::service::text::PAIRING_INVALID, "HTML", None)?;
            crate::log_warn!("bad pairing code from chat_id={chat_id}");
        }
        TryPairResult::Failed { locked_out: true } => {
            api::send_message(&ctx.token, chat_id, crate::service::text::PAIRING_LOCKED, "HTML", None)?;
            crate::log_warn!("pairing locked for chat_id={chat_id}");
        }
        TryPairResult::NoCode => {
            api::send_message(&ctx.token, chat_id, crate::service::text::PAIRING_INVALID, "HTML", None)?;
        }
    }
    Ok(())
}
