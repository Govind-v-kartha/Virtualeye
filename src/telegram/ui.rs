//! Inline keyboard builders and message templates.

use crate::features::Feature;
use crate::notify::format::esc;
use crate::telegram::types::{InlineKeyboardButton as Btn, InlineKeyboardMarkup as Kb};

// Callback data prefixes.
pub const CB_FEATURE: &str = "feat:";
pub const CB_POWER: &str = "pow:";
pub const CB_POWER_CONFIRM: &str = "powc:";
pub const CB_TAILSCALE: &str = "ts:";
pub const CB_USERS: &str = "usr:";
pub const CB_CANCEL: &str = "cancel";
pub const CB_MENU: &str = "menu";
pub const CB_STATUS: &str = "status";
pub const CB_NETWORK: &str = "network";
pub const CB_BATTERY: &str = "battery";
pub const CB_HISTORY: &str = "history";
pub const CB_FEATURES: &str = "features";
pub const CB_TAILSCALE_MENU: &str = "ts_menu";

pub fn main_menu_keyboard(is_admin: bool) -> Kb {
    let mut rows = vec![
        vec![Btn::callback("📊 Status", CB_STATUS), Btn::callback("🌐 Network", CB_NETWORK)],
        vec![Btn::callback("🔋 Battery", CB_BATTERY), Btn::callback("📋 History", CB_HISTORY)],
        vec![Btn::callback("⚙️ Features", CB_FEATURES), Btn::callback("🔗 Tailscale", CB_TAILSCALE_MENU)],
    ];
    if is_admin {
        rows.push(vec![
            Btn::callback("🔒 Lock", "pow:lock"),
            Btn::callback("🚪 Logout", "pow:logout"),
            Btn::callback("⚡ Power", "pow:menu"),
        ]);
        rows.push(vec![Btn::callback("👥 Users", CB_USERS)]);
    }
    Kb::new(rows)
}

pub fn power_menu_keyboard() -> Kb {
    Kb::new(vec![
        vec![Btn::callback("💤 Sleep", "pow:sleep"), Btn::callback("❄️ Hibernate", "pow:hibernate")],
        vec![Btn::callback("🔄 Restart", "pow:restart"), Btn::callback("⏹ Shutdown", "pow:shutdown")],
        vec![Btn::callback("🔙 Back", CB_MENU)],
    ])
}

pub fn power_confirm_keyboard(action: &str) -> Kb {
    Kb::new(vec![vec![
        Btn::callback("✅ Confirm", &format!("{CB_POWER_CONFIRM}{action}")),
        Btn::callback("❌ Cancel", CB_CANCEL),
    ]])
}

pub fn tailscale_keyboard(connected: bool) -> Kb {
    let toggle = if connected { Btn::callback("⬇️ Down", "ts:down") } else { Btn::callback("⬆️ Up", "ts:up") };
    Kb::new(vec![vec![toggle, Btn::callback("🔙 Back", CB_MENU)]])
}

pub fn features_keyboard(features: &[(Feature, bool)]) -> Kb {
    let mut rows: Vec<Vec<Btn>> = features
        .chunks(2)
        .map(|chunk| {
            chunk
                .iter()
                .map(|(f, on)| {
                    let icon = if *on { "✅" } else { "❌" };
                    Btn::callback(format!("{icon} {}", f.short_label()), format!("{CB_FEATURE}{}", f.index()))
                })
                .collect()
        })
        .collect();
    rows.push(vec![Btn::callback("🔙 Back", CB_MENU)]);
    Kb::new(rows)
}

pub fn back_keyboard() -> Kb {
    Kb::new(vec![vec![Btn::callback("🔙 Back", CB_MENU)]])
}

pub fn cancel_keyboard() -> Kb {
    Kb::new(vec![vec![Btn::callback("❌ Cancel", CB_CANCEL)]])
}

pub fn menu_text(host: &str, version: &str, queued: usize, monitor_state: &str, ssh_state: &str) -> String {
    format!(
        "🖥 <b>VIGIL</b> — {host}\n\
         📦 <b>Version:</b> {version}\n\
         👁 <b>Login monitor:</b> {monitor_state}\n\
         🔐 <b>SSH monitor:</b> {ssh_state}\n\
         📬 <b>Queued alerts:</b> {queued}",
        host = esc(host),
        version = esc(version),
        monitor_state = esc(monitor_state),
        ssh_state = esc(ssh_state),
    )
}
