//! String constants for Telegram messages — matches Windows Vigil wording.

pub const UNAUTHORIZED: &str =
    "⛔ <b>Not authorized.</b>\nUse a pairing code or contact an admin.";
pub const ADMIN_ONLY: &str =
    "⛔ <b>Admin only.</b>\nThis action requires the Admin role.";
pub const FEATURE_DISABLED: &str =
    "🚫 <b>Feature disabled.</b>\nEnable it in /features.";
pub const OK: &str = "✅ Done.";
pub const ERROR: &str = "❌ Error. Try again.";
pub const CANCEL: &str = "❌ Cancelled.";
pub const PAIRING_PROMPT: &str =
    "Send your 8-digit pairing code to pair this Telegram account.";
pub const PAIRING_INVALID: &str =
    "❌ <b>Invalid pairing code.</b>\nCheck the code and try again.";
pub const PAIRING_LOCKED: &str =
    "🔒 <b>Too many failed attempts.</b>\nTry again later.";
pub const PAIRING_SUCCESS_ADMIN: &str =
    "✅ Paired as <b>Admin</b>.\nYou will now receive security alerts.\nSend /menu to open the control panel.";
pub const PAIRING_SUCCESS_USER: &str =
    "✅ Paired as <b>User</b>.\nYou will now receive security alerts.\nSend /menu to open the control panel.";
pub const MAX_USERS: &str =
    "❌ <b>User limit reached.</b>\nAsk an admin to remove a user first.";
pub const ALREADY_PAIRED: &str =
    "ℹ️ This account is already paired. Send /menu to open the control panel.";
