//! Telegram command and callback handlers.

use crate::config::{AuthorizedUser, Role, MAX_USERS};
use crate::context::{AppContext, VERSION};
use crate::features::Feature;
use crate::notify::format::{esc, format_security};
use crate::pairing::TryPairResult;
use crate::sys::{battery, network, power, tailscale, session};
use crate::telegram::api::{self, ApiError};
use crate::telegram::types::InlineKeyboardMarkup;
use crate::telegram::ui::{
    self, CB_FEATURE, CB_POWER_CONFIRM, CB_POWER, CB_TAILSCALE, CB_TAILSCALE_MENU,
    CB_CANCEL, CB_MENU, CB_STATUS, CB_NETWORK, CB_BATTERY, CB_HISTORY, CB_FEATURES,
};
use crate::util::time::{format_duration, format_unix, now_unix};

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

    let text = ui::menu_text(&ctx.host, VERSION, ctx.queue.len(), login_st, ssh_st);
    let kb = ui::main_menu_keyboard(is_admin);
    reply_or_edit(&ctx.token, chat_id, edit_id, &text, Some(&kb))
}

// ── status ────────────────────────────────────────────────────────────────────

pub fn handle_status(ctx: &AppContext, chat_id: i64, edit_id: Option<i64>) -> Result<Option<i64>, ApiError> {
    let si = crate::sys::sysinfo::read();
    let uptime = format_duration(si.uptime_secs);
    let os = si.os_name.as_deref().unwrap_or("Linux");
    let kernel = si.kernel.as_deref().unwrap_or("?");
    let sessions = session::list_sessions();

    let text = format!(
        "🖥 <b>System Status</b>\n\
         Host: {host}\n\
         OS: {os}\n\
         Kernel: {kernel}\n\
         Uptime: {uptime}\n\
         Active sessions: {nsess}",
        host = esc(&ctx.host),
        os = esc(os),
        kernel = esc(kernel),
        nsess = sessions.len(),
    );
    let kb = ui::back_keyboard();
    reply_or_edit(&ctx.token, chat_id, edit_id, &text, Some(&kb))
}

// ── network ───────────────────────────────────────────────────────────────────

pub fn handle_network(ctx: &AppContext, chat_id: i64, edit_id: Option<i64>) -> Result<Option<i64>, ApiError> {
    let settings = ctx.settings.get();
    if !settings.features.is_enabled(Feature::NetworkInfo) {
        let kb = ui::back_keyboard();
        return reply_or_edit(&ctx.token, chat_id, edit_id, crate::service::text::FEATURE_DISABLED, Some(&kb));
    }
    let ifaces = network::read();
    let body = network::format_interfaces(&ifaces);
    let text = format!("🌐 <b>Network</b>\n{body}");
    let kb = ui::back_keyboard();
    reply_or_edit(&ctx.token, chat_id, edit_id, &text, Some(&kb))
}

// ── battery ───────────────────────────────────────────────────────────────────

pub fn handle_battery(ctx: &AppContext, chat_id: i64, edit_id: Option<i64>) -> Result<Option<i64>, ApiError> {
    let settings = ctx.settings.get();
    if !settings.features.is_enabled(Feature::BatteryInfo) {
        let kb = ui::back_keyboard();
        return reply_or_edit(&ctx.token, chat_id, edit_id, crate::service::text::FEATURE_DISABLED, Some(&kb));
    }
    let text = match battery::read() {
        Some(b) => format!("🔋 <b>Battery</b>\n{}", battery::format_battery(&b)),
        None => "🔋 No battery found (desktop?).".into(),
    };
    let kb = ui::back_keyboard();
    reply_or_edit(&ctx.token, chat_id, edit_id, &text, Some(&kb))
}

// ── history ───────────────────────────────────────────────────────────────────

pub fn handle_history(ctx: &AppContext, chat_id: i64, edit_id: Option<i64>) -> Result<Option<i64>, ApiError> {
    let hist = ctx.history.lock().unwrap_or_else(|e| e.into_inner());
    let entries = hist.last_n(10);
    drop(hist);

    let text = if entries.is_empty() {
        "📋 <b>Login History</b>\n(no events yet)".into()
    } else {
        let lines: Vec<String> = entries
            .iter()
            .rev()
            .map(|e| {
                format!(
                    "• {} — {} ({}) {}",
                    format_unix(e.event_unix),
                    esc(&e.user),
                    esc(&e.method),
                    e.source_ip.as_deref().map(|ip| format!("from {}", esc(ip))).unwrap_or_default()
                )
            })
            .collect();
        format!("📋 <b>Login History</b> (last {})\n{}", entries.len(), lines.join("\n"))
    };
    let kb = ui::back_keyboard();
    reply_or_edit(&ctx.token, chat_id, edit_id, &text, Some(&kb))
}

// ── features ──────────────────────────────────────────────────────────────────

pub fn handle_features(ctx: &AppContext, chat_id: i64, edit_id: Option<i64>) -> Result<Option<i64>, ApiError> {
    let settings = ctx.settings.get();
    if !settings.is_admin(chat_id) {
        let kb = ui::back_keyboard();
        return reply_or_edit(&ctx.token, chat_id, edit_id, crate::service::text::ADMIN_ONLY, Some(&kb));
    }
    let pairs: Vec<(Feature, bool)> = settings.features.iter().collect();
    let kb = ui::features_keyboard(&pairs);
    let text = "⚙️ <b>Features</b>\nTap to toggle:".into();
    reply_or_edit(&ctx.token, chat_id, edit_id, &text, Some(&kb))
}

pub fn handle_feature_toggle(
    ctx: &AppContext,
    chat_id: i64,
    edit_id: Option<i64>,
    index: usize,
) -> Result<Option<i64>, ApiError> {
    let settings = ctx.settings.get();
    if !settings.is_admin(chat_id) {
        let kb = ui::back_keyboard();
        return reply_or_edit(&ctx.token, chat_id, edit_id, crate::service::text::ADMIN_ONLY, Some(&kb));
    }
    let feature = match Feature::from_index(index) {
        Some(f) => f,
        None => {
            return reply_or_edit(&ctx.token, chat_id, edit_id, "Unknown feature.", None);
        }
    };

    let new_state = {
        let mut new_state = false;
        ctx.settings.update(|s| {
            new_state = s.features.toggle(feature);
        });
        new_state
    };

    if let Err(e) = ctx.settings.get().save(&ctx.paths.settings()) {
        crate::log_error!("save settings: {e}");
    }

    // Refresh the features menu in place.
    let updated = ctx.settings.get();
    let pairs: Vec<(Feature, bool)> = updated.features.iter().collect();
    let kb = ui::features_keyboard(&pairs);
    let state_str = if new_state { "enabled" } else { "disabled" };
    let text = format!(
        "⚙️ <b>Features</b>\n<i>{} {state_str}</i>\nTap to toggle:",
        esc(feature.label())
    );
    reply_or_edit(&ctx.token, chat_id, edit_id, &text, Some(&kb))
}

// ── power ─────────────────────────────────────────────────────────────────────

pub fn handle_power_menu(ctx: &AppContext, chat_id: i64, edit_id: Option<i64>) -> Result<Option<i64>, ApiError> {
    let settings = ctx.settings.get();
    if !settings.is_admin(chat_id) {
        let kb = ui::back_keyboard();
        return reply_or_edit(&ctx.token, chat_id, edit_id, crate::service::text::ADMIN_ONLY, Some(&kb));
    }
    if !settings.features.is_enabled(Feature::PowerManagement) {
        let kb = ui::back_keyboard();
        return reply_or_edit(&ctx.token, chat_id, edit_id, crate::service::text::FEATURE_DISABLED, Some(&kb));
    }
    let kb = ui::power_menu_keyboard();
    reply_or_edit(&ctx.token, chat_id, edit_id, "⚡ <b>Power</b>\nChoose action:", Some(&kb))
}

pub fn handle_power_confirm(
    ctx: &AppContext,
    chat_id: i64,
    edit_id: Option<i64>,
    action: &str,
) -> Result<Option<i64>, ApiError> {
    let settings = ctx.settings.get();
    if !settings.is_admin(chat_id) {
        return reply_or_edit(&ctx.token, chat_id, edit_id, crate::service::text::ADMIN_ONLY, None);
    }
    let pa = match power::PowerAction::from_str(action) {
        Some(a) => a,
        None => return reply_or_edit(&ctx.token, chat_id, edit_id, "Unknown action.", None),
    };
    let kb = ui::power_confirm_keyboard(action);
    let text = format!("⚡ Confirm: <b>{}</b>?", esc(pa.label()));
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
        return reply_or_edit(&ctx.token, chat_id, edit_id, crate::service::text::ADMIN_ONLY, None);
    }
    if !settings.features.is_enabled(Feature::PowerManagement) {
        return reply_or_edit(&ctx.token, chat_id, edit_id, crate::service::text::FEATURE_DISABLED, None);
    }
    let pa = match power::PowerAction::from_str(action) {
        Some(a) => a,
        None => return reply_or_edit(&ctx.token, chat_id, edit_id, "Unknown action.", None),
    };
    if let Some(mid) = edit_id {
        let _ = edit(&ctx.token, chat_id, mid, &format!("⚡ Executing: <b>{}</b>…", esc(pa.label())), None);
    }
    match power::execute(pa) {
        Ok(()) => Ok(None),
        Err(e) => {
            crate::log_error!("power execute {action}: {e}");
            reply_or_edit(&ctx.token, chat_id, edit_id, &format!("❌ Failed: {}", esc(&e)), None)
        }
    }
}

// ── tailscale ─────────────────────────────────────────────────────────────────

pub fn handle_tailscale_menu(
    ctx: &AppContext,
    chat_id: i64,
    edit_id: Option<i64>,
) -> Result<Option<i64>, ApiError> {
    let settings = ctx.settings.get();
    if !settings.features.is_enabled(Feature::TailscaleManagement) {
        let kb = ui::back_keyboard();
        return reply_or_edit(&ctx.token, chat_id, edit_id, crate::service::text::FEATURE_DISABLED, Some(&kb));
    }
    let st = tailscale::status();
    let body = tailscale::format_status(&st);
    let text = format!("🔗 <b>Tailscale</b>\n{}", esc(&body));
    let kb = if settings.is_admin(chat_id) {
        ui::tailscale_keyboard(st.connected)
    } else {
        ui::back_keyboard()
    };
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
        return reply_or_edit(&ctx.token, chat_id, edit_id, crate::service::text::ADMIN_ONLY, None);
    }
    if !settings.features.is_enabled(Feature::TailscaleManagement) {
        return reply_or_edit(&ctx.token, chat_id, edit_id, crate::service::text::FEATURE_DISABLED, None);
    }
    let result = if up { tailscale::up() } else { tailscale::down() };
    match result {
        Ok(()) => handle_tailscale_menu(ctx, chat_id, edit_id),
        Err(e) => {
            crate::log_error!("tailscale toggle: {e}");
            reply_or_edit(&ctx.token, chat_id, edit_id, &format!("❌ {}", esc(&e)), None)
        }
    }
}

// ── users ─────────────────────────────────────────────────────────────────────

pub fn handle_users(ctx: &AppContext, chat_id: i64, edit_id: Option<i64>) -> Result<Option<i64>, ApiError> {
    let settings = ctx.settings.get();
    if !settings.is_admin(chat_id) {
        let kb = ui::back_keyboard();
        return reply_or_edit(&ctx.token, chat_id, edit_id, crate::service::text::ADMIN_ONLY, Some(&kb));
    }
    if settings.users.is_empty() {
        let kb = ui::back_keyboard();
        return reply_or_edit(&ctx.token, chat_id, edit_id, "👥 <b>Users</b>\n(none)", Some(&kb));
    }
    let lines: Vec<String> = settings
        .users
        .iter()
        .map(|u| format!("• {} [{}] — {}", esc(&u.display_name()), esc(u.role.label()), u.chat_id))
        .collect();
    let text = format!("👥 <b>Users</b> ({}/{})\n{}", settings.users.len(), MAX_USERS, lines.join("\n"));
    let kb = ui::back_keyboard();
    reply_or_edit(&ctx.token, chat_id, edit_id, &text, Some(&kb))
}

// ── pairing ───────────────────────────────────────────────────────────────────

pub fn handle_pair(
    ctx: &AppContext,
    chat_id: i64,
    from: &crate::telegram::types::User,
    code: &str,
) -> Result<(), ApiError> {
    // Already paired?
    if ctx.settings.get().is_authorized(chat_id) {
        api::send_message(&ctx.token, chat_id, crate::service::text::ALREADY_PAIRED, "HTML", None)?;
        return Ok(());
    }

    // User limit.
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
                &[("User".into(), esc(&name)), ("Role".into(), esc(role.label()))],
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
