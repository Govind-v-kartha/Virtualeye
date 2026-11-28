//! Persistent FIFO notification queue (identical algorithm to Windows version).
//! Pushes are synchronous and durable. Acks are coalesced (at most one write per 2s).
//! Delivers at-least-once; deduplication by optional key.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::{Notification, NotificationKind};
use crate::util::Signal;

const MAX_ITEMS: usize = 1000;
const MAX_RECENT_KEYS: usize = 256;
pub(crate) const ACK_WRITE_INTERVAL: Duration = Duration::from_secs(2);
const SHRINK_ABOVE: usize = 64;
const MAX_DELIVERED_TO: usize = 64;

#[derive(Default, Serialize, Deserialize)]
struct QueueFile {
    next_id: u64,
    items: VecDeque<Notification>,
    #[serde(default)]
    recent_keys: VecDeque<String>,
    #[serde(default)]
    dropped: u64,
}

#[derive(Default)]
struct State {
    file: QueueFile,
    dirty: bool,
    last_write: Option<Instant>,
}

pub struct NotificationQueue {
    path: Option<PathBuf>,
    state: Mutex<State>,
    waker: Mutex<Option<Arc<Signal>>>,
}

pub(crate) fn ack_write_due(queue_empty: bool, last_write: Option<Instant>, now: Instant) -> bool {
    queue_empty || last_write.is_none_or(|t| now.saturating_duration_since(t) >= ACK_WRITE_INTERVAL)
}

impl NotificationQueue {
    pub fn open(path: &Path) -> std::io::Result<Self> {
        let file = match std::fs::read(path) {
            Ok(b) => serde_json::from_slice::<QueueFile>(&b).unwrap_or_else(|e| {
                crate::log_error!("queue.json is corrupt ({e}); starting empty");
                let _ = std::fs::rename(path, path.with_extension("json.corrupt"));
                QueueFile::default()
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => QueueFile::default(),
            Err(e) => return Err(e),
        };
        let state = State { file, ..State::default() };
        Ok(Self { path: Some(path.to_path_buf()), state: Mutex::new(state), waker: Mutex::new(None) })
    }

    pub fn in_memory() -> Self {
        Self { path: None, state: Mutex::new(State::default()), waker: Mutex::new(None) }
    }

    pub fn set_waker(&self, s: Arc<Signal>) {
        *self.waker.lock().unwrap_or_else(|e| e.into_inner()) = Some(s);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn persist(&self, st: &mut State, now: Instant) -> std::io::Result<()> {
        if let Some(p) = &self.path {
            let json = serde_json::to_vec(&st.file).map_err(std::io::Error::other)?;
            crate::paths::atomic_write(p, &json)?;
        }
        st.dirty = false;
        st.last_write = Some(now);
        Ok(())
    }

    fn has_key(st: &QueueFile, k: &str) -> bool {
        st.recent_keys.iter().any(|x| x == k) || st.items.iter().any(|n| n.dedupe_key.as_deref() == Some(k))
    }

    pub fn contains_key(&self, key: &str) -> bool {
        Self::has_key(&self.lock().file, key)
    }

    pub fn push(
        &self,
        kind: NotificationKind,
        event_unix: i64,
        html: String,
        dedupe_key: Option<String>,
    ) -> std::io::Result<Option<u64>> {
        self.push_excluding(kind, event_unix, html, dedupe_key, &[])
    }

    pub fn push_excluding(
        &self,
        kind: NotificationKind,
        event_unix: i64,
        html: String,
        dedupe_key: Option<String>,
        exclude: &[i64],
    ) -> std::io::Result<Option<u64>> {
        let mut delivered_to: Vec<i64> = Vec::new();
        for &chat in exclude.iter().take(MAX_DELIVERED_TO) {
            if !delivered_to.contains(&chat) {
                delivered_to.push(chat);
            }
        }
        let id = {
            let mut guard = self.lock();
            let st = &mut *guard;
            if let Some(k) = &dedupe_key
                && Self::has_key(&st.file, k)
            {
                return Ok(None);
            }
            st.file.next_id += 1;
            let id = st.file.next_id;
            st.file.items.push_back(Notification {
                id,
                kind,
                event_unix,
                queued_unix: crate::util::time::now_unix(),
                html,
                dedupe_key,
                delivered_to,
            });
            let mut evicted = Vec::new();
            while st.file.items.len() > MAX_ITEMS {
                if let Some(old) = st.file.items.pop_front() {
                    evicted.push(old);
                }
                st.file.dropped += 1;
            }
            if let Err(e) = self.persist(st, Instant::now()) {
                st.file.items.pop_back();
                st.file.dropped -= evicted.len() as u64;
                for old in evicted.into_iter().rev() {
                    st.file.items.push_front(old);
                }
                return Err(e);
            }
            id
        };
        if let Some(w) = self.waker.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            w.notify();
        }
        Ok(Some(id))
    }

    pub fn front(&self) -> Option<Notification> {
        self.lock().file.items.front().cloned()
    }

    pub fn get(&self, id: u64) -> Option<Notification> {
        self.lock().file.items.iter().find(|n| n.id == id).cloned()
    }

    pub fn mark_delivered(&self, id: u64, chat_id: i64) -> std::io::Result<()> {
        self.mark_delivered_at(id, chat_id, Instant::now())
    }

    pub(crate) fn mark_delivered_at(&self, id: u64, chat_id: i64, now: Instant) -> std::io::Result<()> {
        let mut guard = self.lock();
        let st = &mut *guard;
        let Some(n) = st.file.items.iter_mut().find(|n| n.id == id) else { return Ok(()) };
        if n.delivered_to.contains(&chat_id) {
            return Ok(());
        }
        n.delivered_to.push(chat_id);
        if n.delivered_to.len() > MAX_DELIVERED_TO {
            n.delivered_to.remove(0);
        }
        st.dirty = true;
        if ack_write_due(false, st.last_write, now) {
            self.persist(st, now)?;
        }
        Ok(())
    }

    pub fn ack(&self, id: u64) -> std::io::Result<()> {
        self.ack_at(id, Instant::now())
    }

    pub(crate) fn ack_at(&self, id: u64, now: Instant) -> std::io::Result<()> {
        let mut guard = self.lock();
        let st = &mut *guard;
        let Some(pos) = st.file.items.iter().position(|n| n.id == id) else { return Ok(()) };
        if let Some(n) = st.file.items.remove(pos)
            && let Some(k) = n.dedupe_key
        {
            st.file.recent_keys.push_back(k);
            while st.file.recent_keys.len() > MAX_RECENT_KEYS {
                st.file.recent_keys.pop_front();
            }
        }
        st.dirty = true;
        if ack_write_due(st.file.items.is_empty(), st.last_write, now) {
            self.persist(st, now)?;
        }
        Ok(())
    }

    pub fn flush(&self) -> std::io::Result<()> {
        let mut guard = self.lock();
        if !guard.dirty {
            return Ok(());
        }
        self.persist(&mut guard, Instant::now())
    }

    pub fn has_pending_writes(&self) -> bool {
        self.lock().dirty
    }

    pub fn len(&self) -> usize {
        self.lock().file.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn dropped(&self) -> u64 {
        self.lock().file.dropped
    }
}
