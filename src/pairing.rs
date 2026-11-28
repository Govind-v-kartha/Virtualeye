//! One-time 8-digit pairing codes. Persisted with mode 600 so `vigil setup`
//! and `vigil pair` share codes with the running service, and deleted on use.
//! Brute-force protection: 5 wrong guesses per sender per hour invalidates the code.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::config::Role;
use crate::util::time::now_unix;

const DEFAULT_LIFETIME_SECS: i64 = 600;
const MAX_TOTAL_WRONG: u32 = 5;
const MAX_WRONG_PER_SENDER: u32 = 5;
const WRONG_WINDOW_SECS: i64 = 3600;

#[derive(Debug, Clone, Serialize, Deserialize)]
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
    path: Option<PathBuf>,
}

pub enum TryPairResult {
    /// Code matched; role to assign.
    Matched(Role),
    /// Wrong code or rate-limited.
    Failed { locked_out: bool },
    /// No code active or code expired.
    NoCode,
}

fn read_from_disk(path: &Path) -> Option<PairingCode> {
    let bytes = std::fs::read(path).ok()?;
    let pc: PairingCode = serde_json::from_slice(&bytes).ok()?;
    if pc.is_expired() || pc.is_locked_out() {
        let _ = std::fs::remove_file(path);
        return None;
    }
    Some(pc)
}

fn persist_code(path: &Path, pc: Option<&PairingCode>) {
    match pc {
        Some(c) => {
            if let Ok(json) = serde_json::to_vec(c) {
                if crate::paths::atomic_write(path, &json).is_ok() {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
                    }
                }
            }
        }
        None => {
            let _ = std::fs::remove_file(path);
        }
    }
}

impl PairingState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn open(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let initial = read_from_disk(&path);
        Self {
            code: Mutex::new(initial),
            path: Some(path),
        }
    }

    /// Generate a new pairing code, discarding any existing one.
    pub fn generate(&self, role: Role) -> String {
        let pc = PairingCode::new(role);
        let code = pc.code.clone();
        if let Some(p) = &self.path {
            persist_code(p, Some(&pc));
        }
        *self.code.lock().unwrap_or_else(|e| e.into_inner()) = Some(pc);
        code
    }

    /// Clear any active code.
    pub fn clear(&self) {
        *self.code.lock().unwrap_or_else(|e| e.into_inner()) = None;
        if let Some(p) = &self.path {
            persist_code(p, None);
        }
    }

    /// True when a code is active and not expired.
    pub fn has_active(&self) -> bool {
        let mut guard = self.code.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(p) = &self.path {
            if let Some(disk_pc) = read_from_disk(p) {
                let replace = guard.as_ref().is_none_or(|m| {
                    m.code != disk_pc.code || m.created_unix != disk_pc.created_unix
                });
                if replace {
                    *guard = Some(disk_pc);
                }
            }
        }
        guard
            .as_ref()
            .is_some_and(|pc| !pc.is_expired() && !pc.is_locked_out())
    }

    /// Try to pair with `input` from `sender_id`. Returns role on match.
    pub fn try_pair(&self, input: &str, sender_id: i64) -> TryPairResult {
        let mut guard = self.code.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(p) = &self.path {
            if let Some(disk_pc) = read_from_disk(p) {
                let replace = guard.as_ref().is_none_or(|m| {
                    m.code != disk_pc.code || m.created_unix != disk_pc.created_unix
                });
                if replace {
                    *guard = Some(disk_pc);
                }
            }
        }
        let Some(pc) = guard.as_mut() else { return TryPairResult::NoCode };
        if pc.is_expired() || pc.is_locked_out() {
            *guard = None;
            if let Some(p) = &self.path {
                persist_code(p, None);
            }
            return TryPairResult::NoCode;
        }
        if pc.code == input.trim() {
            let role = pc.role;
            *guard = None;
            if let Some(p) = &self.path {
                persist_code(p, None);
            }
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
        let sender_attempts = entry.0;
        let locked_out = pc.is_locked_out() || sender_attempts >= MAX_WRONG_PER_SENDER;
        if locked_out {
            *guard = None;
            if let Some(p) = &self.path {
                persist_code(p, None);
            }
        } else if let Some(p) = &self.path {
            persist_code(p, Some(pc));
        }
        TryPairResult::Failed { locked_out }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cross_process_file_pairing() {
        let dir = std::env::temp_dir().join(format!("vigil-pair-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pairing.json");

        // Running daemon starts with no active code.
        let daemon = PairingState::open(&path);
        assert!(!daemon.has_active());

        // Separate CLI process (`vigil setup` / `vigil pair`) generates a code.
        let cli = PairingState::open(&path);
        let code = cli.generate(Role::Admin);
        assert_eq!(code.len(), 8);
        assert!(path.exists());

        // Running daemon picks up the code and pairs the user, then deletes the file.
        assert!(daemon.has_active());
        match daemon.try_pair(&code, 12345) {
            TryPairResult::Matched(Role::Admin) => {}
            _ => panic!("expected Matched(Admin)"),
        }
        assert!(!path.exists());
        assert!(!daemon.has_active());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn wrong_guess_lockout_removes_file() {
        let dir = std::env::temp_dir().join(format!("vigil-pair-lock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pairing.json");

        let state = PairingState::open(&path);
        let _code = state.generate(Role::User);
        for i in 0..4 {
            match state.try_pair("00000000", 999) {
                TryPairResult::Failed { locked_out: false } => {}
                _ => panic!("expected unlocked failure at attempt {i}"),
            }
            assert!(path.exists());
        }
        match state.try_pair("00000000", 999) {
            TryPairResult::Failed { locked_out: true } => {}
            _ => panic!("expected lockout on 5th wrong attempt"),
        }
        assert!(!path.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
