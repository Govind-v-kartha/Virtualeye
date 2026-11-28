//! String constants for Telegram messages.

pub const UNAUTHORIZED: &str =
    "⛔ Not authorized. Use a pairing code or contact an admin.";
pub const ADMIN_ONLY: &str = "⛔ This action requires admin role.";
pub const FEATURE_DISABLED: &str = "ℹ️ This feature is disabled.";
pub const OK: &str = "✅ Done.";
pub const ERROR: &str = "❌ Error.";
pub const CANCEL: &str = "❌ Cancelled.";
pub const PAIRING_PROMPT: &str =
    "Send your 8-digit pairing code to pair this chat.";
pub const PAIRING_INVALID: &str = "❌ Invalid code.";
pub const PAIRING_LOCKED: &str = "🔒 Too many attempts. Try again later.";
pub const PAIRING_SUCCESS_ADMIN: &str =
    "✅ Paired as <b>Admin</b>. You will now receive alerts.";
pub const PAIRING_SUCCESS_USER: &str =
    "✅ Paired as <b>User</b>. You will now receive alerts.";
pub const MAX_USERS: &str = "❌ Maximum number of authorized users reached.";
pub const ALREADY_PAIRED: &str = "ℹ️ This chat is already paired.";
