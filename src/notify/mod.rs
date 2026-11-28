//! Notification model and event types.

pub mod format;
pub mod history;
pub mod queue;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotificationKind {
    Login,
    FailedLogin,
    Logout,
    SshLogin,
    SshFailed,
    SshClosed,
    Security,
    System,
    Online,
    Offline,
}

impl NotificationKind {
    pub fn is_permanent(self) -> bool {
        matches!(
            self,
            NotificationKind::Login
                | NotificationKind::FailedLogin
                | NotificationKind::Logout
                | NotificationKind::SshLogin
                | NotificationKind::SshFailed
                | NotificationKind::SshClosed
                | NotificationKind::Security
        )
    }
}

/// A classified login event (input to the notification pipeline).
#[derive(Debug, Clone, Default)]
pub struct EventDetails {
    pub kind: NotificationKind,
    pub user: String,
    pub method: String,
    pub source_ip: Option<String>,
    pub source_host: Option<String>,
    pub session: Option<String>,
    pub reason: Option<String>,
    pub event_unix: i64,
    pub extra: Vec<(String, String)>,
}

impl Default for NotificationKind {
    fn default() -> Self {
        NotificationKind::Login
    }
}

/// A queued notification (what gets serialized to queue.json).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Notification {
    pub id: u64,
    pub kind: NotificationKind,
    pub event_unix: i64,
    pub queued_unix: i64,
    pub html: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dedupe_key: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub delivered_to: Vec<i64>,
}
