//! Auto-deletes ephemeral Telegram messages (menus, replies, status).
//! Permanent messages (login/logout/security alerts) are never tracked here.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

const DELETE_AFTER_SECS: i64 = 300; // 5 minutes
const MAX_TRACKED: usize = 500;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackedMessage {
    pub chat_id: i64,
    pub message_id: i64,
    pub queued_unix: i64,
}

#[derive(Default, Serialize, Deserialize)]
struct CleanupFile {
    messages: VecDeque<TrackedMessage>,
}

struct State {
    file: CleanupFile,
    dirty: bool,
    last_write: Option<Instant>,
}

pub struct Janitor {
    path: Option<PathBuf>,
    state: Mutex<State>,
}

impl Janitor {
    pub fn open(path: &Path) -> Self {
        let file = match std::fs::read(path) {
            Ok(b) => serde_json::from_slice::<CleanupFile>(&b).unwrap_or_default(),
            Err(_) => CleanupFile::default(),
        };
        Self { path: Some(path.to_path_buf()), state: Mutex::new(State { file, dirty: false, last_write: None }) }
    }

    pub fn in_memory() -> Self {
        Self { path: None, state: Mutex::new(State { file: CleanupFile::default(), dirty: false, last_write: None }) }
    }

    /// Track a message for future deletion.
    pub fn track(&self, chat_id: i64, message_id: i64) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let msg = TrackedMessage { chat_id, message_id, queued_unix: crate::util::time::now_unix() };
        guard.file.messages.push_back(msg);
        while guard.file.messages.len() > MAX_TRACKED {
            guard.file.messages.pop_front();
        }
        guard.dirty = true;
        self.persist_if_due(&mut guard);
    }

    /// Remove tracking for a message (e.g. it was edited/kept instead).
    pub fn untrack(&self, chat_id: i64, message_id: i64) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.file.messages.retain(|m| !(m.chat_id == chat_id && m.message_id == message_id));
        guard.dirty = true;
        self.persist_if_due(&mut guard);
    }

    /// Messages due for deletion (older than DELETE_AFTER_SECS).
    pub fn due(&self) -> Vec<TrackedMessage> {
        let now = crate::util::time::now_unix();
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .file
            .messages
            .iter()
            .filter(|m| now - m.queued_unix >= DELETE_AFTER_SECS)
            .cloned()
            .collect()
    }

    /// Remove a successfully deleted message from tracking.
    pub fn remove(&self, chat_id: i64, message_id: i64) {
        self.untrack(chat_id, message_id);
    }

    /// Take and untrack all messages for `chat_id` (used by `/clear`).
    pub fn take_for_chat(&self, chat_id: i64) -> Vec<i64> {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut ids = Vec::new();
        guard.file.messages.retain(|m| {
            if m.chat_id == chat_id {
                ids.push(m.message_id);
                false
            } else {
                true
            }
        });
        if !ids.is_empty() {
            guard.dirty = true;
            self.persist_if_due(&mut guard);
        }
        ids
    }

    fn persist_if_due(&self, st: &mut State) {
        if !st.dirty {
            return;
        }
        let now = Instant::now();
        let due = st.last_write.is_none_or(|t| now.saturating_duration_since(t) >= Duration::from_secs(5));
        if !due {
            return;
        }
        self.persist_inner(st, now);
    }

    pub fn flush(&self) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if guard.dirty {
            let now = Instant::now();
            self.persist_inner(&mut guard, now);
        }
    }

    fn persist_inner(&self, st: &mut State, now: Instant) {
        if let Some(p) = &self.path {
            if let Ok(json) = serde_json::to_vec(&st.file) {
                let _ = crate::paths::atomic_write(p, &json);
            }
        }
        st.dirty = false;
        st.last_write = Some(now);
    }
}
