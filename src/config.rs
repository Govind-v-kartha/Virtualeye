//! Persistent configuration: authorized users (up to 20) and feature switches.

use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::{Arc, RwLock};

use crate::features::FeatureSet;

pub const MAX_USERS: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Admin,
    User,
}

impl Role {
    pub fn label(self) -> &'static str {
        match self {
            Role::Admin => "Admin",
            Role::User => "User",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthorizedUser {
    #[serde(alias = "id")]
    pub chat_id: i64,
    pub username: Option<String>,
    pub first_name: Option<String>,
    pub role: Role,
    pub added_unix: i64,
}

impl AuthorizedUser {
    pub fn display_name(&self) -> String {
        if let Some(n) = &self.first_name {
            if !n.is_empty() {
                return n.clone();
            }
        }
        if let Some(u) = &self.username {
            if !u.is_empty() {
                return format!("@{u}");
            }
        }
        format!("User {}", self.chat_id)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub features: FeatureSet,
    #[serde(default, alias = "authorized_users")]
    pub users: Vec<AuthorizedUser>,
    /// Telegram bot username (cached after first getMe call).
    #[serde(default)]
    pub bot_username: Option<String>,
    /// Send online/offline notifications on start/stop. Default: true.
    #[serde(default = "defaults::lifecycle_true")]
    pub lifecycle_notifications: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            features: FeatureSet::default(),
            users: Vec::new(),
            bot_username: None,
            lifecycle_notifications: true,
        }
    }
}

mod defaults {
    pub fn lifecycle_true() -> bool { true }
}

impl Settings {
    pub fn load(path: &Path) -> Self {
        match std::fs::read(path) {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|e| {
                crate::log_warn!("settings.json corrupt ({e}); using defaults");
                Self::default()
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(e) => {
                crate::log_warn!("cannot read settings.json ({e}); using defaults");
                Self::default()
            }
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let json = serde_json::to_vec_pretty(self)?;
        crate::paths::atomic_write(path, &json)
    }

    pub fn find_user(&self, chat_id: i64) -> Option<&AuthorizedUser> {
        self.users.iter().find(|u| u.chat_id == chat_id)
    }

    pub fn is_authorized(&self, chat_id: i64) -> bool {
        self.find_user(chat_id).is_some()
    }

    pub fn is_admin(&self, chat_id: i64) -> bool {
        self.find_user(chat_id).is_some_and(|u| u.role == Role::Admin)
    }

    pub fn has_any_admin(&self) -> bool {
        self.users.iter().any(|u| u.role == Role::Admin)
    }
}

/// Thread-safe settings handle.
#[derive(Clone, Default)]
pub struct SettingsHandle(Arc<RwLock<Settings>>);

impl SettingsHandle {
    pub fn new(s: Settings) -> Self {
        Self(Arc::new(RwLock::new(s)))
    }

    pub fn get(&self) -> Settings {
        self.0.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn update<F: FnOnce(&mut Settings)>(&self, f: F) {
        let mut guard = self.0.write().unwrap_or_else(|e| e.into_inner());
        f(&mut guard);
    }
}
