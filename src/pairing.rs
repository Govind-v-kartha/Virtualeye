//! One-time 8-digit pairing codes. Codes are never written to disk.
//! Brute-force protection: 5 wrong guesses per sender per hour invalidates the code.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::config::Role;
use crate::util::time::now_unix;

const DEFAULT_LIFETIME_SECS: i64 = 600;
const MAX_TOTAL_WRONG: u32 = 5;
const MAX_WRONG_PER_SENDER: u32 = 5;
const WRONG_WINDOW_SECS: i64 = 3600;

#[derive(Debug, Clone)]
pub struct PairingCode {
    pub code: String,
    pub role: Role,
    pub created_unix: i64,
    pub lifetime_secs: i64,
    /// Total wrong-guess count.
    wrong_total: u32,
    /// (chat_id → (count, window_start))
    wrong_by_sender: HashMap<i64, (u32, i64)>,
}

impl PairingCode {
    pub fn new(role: Role) -> Self {
        Self {
            code: crate::util::rand::pairing_code(),
            role,
            created_unix: now_unix(),
            lifetime_secs: DEFAULT_LIFETIME_SECS,
            wrong_total: 0,
            wrong_by_sender: HashMap::new(),
        }
    }

    pub fn is_expired(&self) -> bool {
        now_unix() > self.created_unix + self.lifetime_secs
    }

    pub fn is_locked_out(&self) -> bool {
        self.wrong_total >= MAX_TOTAL_WRONG
    }
}

#[derive(Default)]
pub struct PairingState {
    code: Mutex<Option<PairingCode>>,
}

pub enum TryPairResult {
    /// Code matched; role to assign.
    Matched(Role),
    /// Wrong code or rate-limited.
    Failed { locked_out: bool },
    /// No code active or code expired.
    NoCode,
}

impl PairingState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Generate a new pairing code, discarding any existing one.
    pub fn generate(&self, role: Role) -> String {
        let pc = PairingCode::new(role);
        let code = pc.code.clone();
        *self.code.lock().unwrap_or_else(|e| e.into_inner()) = Some(pc);
        code
    }

    /// Clear any active code.
    pub fn clear(&self) {
        *self.code.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    /// True when a code is active and not expired.
    pub fn has_active(&self) -> bool {
        self.code
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .is_some_and(|pc| !pc.is_expired() && !pc.is_locked_out())
    }

    /// Try to pair with `input` from `sender_id`. Returns role on match.
    pub fn try_pair(&self, input: &str, sender_id: i64) -> TryPairResult {
        let mut guard = self.code.lock().unwrap_or_else(|e| e.into_inner());
        let Some(pc) = guard.as_mut() else { return TryPairResult::NoCode };
        if pc.is_expired() || pc.is_locked_out() {
            *guard = None;
            return TryPairResult::NoCode;
        }
        if pc.code == input.trim() {
            let role = pc.role;
            *guard = None;
            return TryPairResult::Matched(role);
        }
        // Wrong guess.
        pc.wrong_total += 1;
        let now = now_unix();
        let entry = pc.wrong_by_sender.entry(sender_id).or_insert((0, now));
        if now - entry.1 > WRONG_WINDOW_SECS {
            *entry = (0, now);
        }
        entry.0 += 1;
        let locked_out = pc.is_locked_out() || entry.0 >= MAX_WRONG_PER_SENDER;
        if locked_out {
            *guard = None;
        }
        TryPairResult::Failed { locked_out }
    }
}
