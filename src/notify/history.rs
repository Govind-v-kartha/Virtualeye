//! Login history ring buffer (last 50 events). Coalesced writes.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::notify::{EventDetails, NotificationKind};
use crate::util::time::format_unix;

const MAX_HISTORY: usize = 50;
const FLUSH_INTERVAL: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub kind: NotificationKind,
    pub user: String,
    pub method: String,
    pub source_ip: Option<String>,
    pub event_unix: i64,
}

impl HistoryEntry {
    pub fn from_event(d: &EventDetails) -> Self {
        Self {
            kind: d.kind,
            user: d.user.clone(),
            method: d.method.clone(),
            source_ip: d.source_ip.clone(),
            event_unix: d.event_unix,
        }
    }

    pub fn format_line(&self) -> String {
        let ts = format_unix(self.event_unix);
        let icon = match self.kind {
            NotificationKind::Login => "🔓",
            NotificationKind::Logout => "🔒",
            NotificationKind::FailedLogin => "⚠️",
            NotificationKind::SshLogin => "🔓 SSH",
            NotificationKind::SshFailed => "⚠️ SSH",
            NotificationKind::SshClosed => "🔌 SSH",
            _ => "ℹ️",
        };
        let ip = self.source_ip.as_deref().map(|ip| format!(" from {ip}")).unwrap_or_default();
        format!("{icon} {user} [{method}]{ip} — {ts}", user = self.user, method = self.method)
    }
}

#[derive(Default, Serialize, Deserialize)]
struct HistoryFile {
    entries: VecDeque<HistoryEntry>,
}

struct State {
    file: HistoryFile,
    dirty: bool,
    last_write: Option<Instant>,
}

pub struct LoginHistory {
    path: Option<PathBuf>,
    state: Mutex<State>,
}

impl LoginHistory {
    pub fn open(path: &Path) -> Self {
        let file = match std::fs::read(path) {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_default(),
            Err(_) => HistoryFile::default(),
        };
        Self { path: Some(path.to_path_buf()), state: Mutex::new(State { file, dirty: false, last_write: None }) }
    }

    pub fn in_memory() -> Self {
        Self { path: None, state: Mutex::new(State { file: HistoryFile::default(), dirty: false, last_write: None }) }
    }

    pub fn push(&self, d: &EventDetails) {
        let entry = HistoryEntry::from_event(d);
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.file.entries.push_front(entry);
        while guard.file.entries.len() > MAX_HISTORY {
            guard.file.entries.pop_back();
        }
        guard.dirty = true;
    }

    pub fn last_n(&self, n: usize) -> Vec<HistoryEntry> {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).file.entries.iter().take(n).cloned().collect()
    }

    pub fn flush_if_due(&self) {
        let now = Instant::now();
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if !guard.dirty {
            return;
        }
        let due = guard.last_write.is_none_or(|t| now.saturating_duration_since(t) >= FLUSH_INTERVAL);
        if !due {
            return;
        }
        self.persist(&mut guard, now);
    }

    pub fn flush(&self) {
        let now = Instant::now();
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if guard.dirty {
            self.persist(&mut guard, now);
        }
    }

    fn persist(&self, st: &mut State, now: Instant) {
        if let Some(p) = &self.path {
            if let Ok(json) = serde_json::to_vec(&st.file) {
                let _ = crate::paths::atomic_write(p, &json);
            }
        }
        st.dirty = false;
        st.last_write = Some(now);
    }
}
