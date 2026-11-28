//! Shared application context — passed (cloned) into every thread.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::config::SettingsHandle;
use crate::notify::history::LoginHistory;
use crate::notify::queue::NotificationQueue;
use crate::pairing::PairingState;
use crate::paths::DataPaths;
use crate::telegram::janitor::Janitor;
use crate::util::time::now_unix;
use crate::util::StopFlag;

pub const VERSION: &str = "1.0.0";

#[derive(Default)]
pub struct MonitorState {
    pub login_active: bool,
    pub ssh_active: bool,
}

#[derive(Clone)]
pub struct AppContext {
    pub settings: SettingsHandle,
    pub queue: Arc<NotificationQueue>,
    pub history: Arc<Mutex<LoginHistory>>,
    pub janitor: Arc<Janitor>,
    pub pairing: Arc<PairingState>,
    pub stop: StopFlag,
    pub token: String,
    pub paths: DataPaths,
    pub host: String,
    pub started_unix: i64,
    pub delivered_count: Arc<AtomicU64>,
    pub monitor: Arc<Mutex<MonitorState>>,
    /// Pending power confirmations: (chat_id, action) → expires_unix.
    pub pending_confirms: Arc<Mutex<HashMap<(i64, String), i64>>>,
}

impl AppContext {
    pub fn new(
        settings: SettingsHandle,
        queue: Arc<NotificationQueue>,
        history: Arc<Mutex<LoginHistory>>,
        janitor: Arc<Janitor>,
        pairing: Arc<PairingState>,
        stop: StopFlag,
        token: String,
        paths: DataPaths,
        host: String,
    ) -> Self {
        Self {
            settings,
            queue,
            history,
            janitor,
            pairing,
            stop,
            token,
            paths,
            host,
            started_unix: now_unix(),
            delivered_count: Arc::new(AtomicU64::new(0)),
            monitor: Arc::new(Mutex::new(MonitorState::default())),
            pending_confirms: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn note_delivered(&self) {
        self.delivered_count.fetch_add(1, Ordering::Relaxed);
    }

    pub fn delivered(&self) -> u64 {
        self.delivered_count.load(Ordering::Relaxed)
    }
}
