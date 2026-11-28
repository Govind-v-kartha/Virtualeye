//! Well-known file locations. All persistent state lives under /var/lib/vigil
//! (chmod 700, owned root:root). Logs under /var/log/vigil/.

use std::path::{Path, PathBuf};

pub const SERVICE_NAME: &str = "vigil";
pub const DATA_DIR: &str = "/var/lib/vigil";
pub const LOG_DIR: &str = "/var/log/vigil";
pub const INSTALL_DIR: &str = "/usr/local/bin";
pub const SYSTEMD_UNIT_DIR: &str = "/etc/systemd/system";
pub const SYSTEMD_UNIT_FILE: &str = "/etc/systemd/system/vigil.service";
pub const BINARY_NAME: &str = "vigil";

#[derive(Debug, Clone)]
pub struct DataPaths {
    pub root: PathBuf,
    pub log_root: PathBuf,
}

impl DataPaths {
    pub fn default_paths() -> Self {
        Self { root: PathBuf::from(DATA_DIR), log_root: PathBuf::from(LOG_DIR) }
    }

    pub fn new(root: impl Into<PathBuf>, log_root: impl Into<PathBuf>) -> Self {
        Self { root: root.into(), log_root: log_root.into() }
    }

    pub fn settings(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    /// Bot token (plaintext, chmod 600).
    pub fn token(&self) -> PathBuf {
        self.root.join("token")
    }

    pub fn queue(&self) -> PathBuf {
        self.root.join("queue.json")
    }

    pub fn history(&self) -> PathBuf {
        self.root.join("history.json")
    }

    pub fn telegram_state(&self) -> PathBuf {
        self.root.join("telegram-state.json")
    }

    pub fn chat_cleanup(&self) -> PathBuf {
        self.root.join("chat-cleanup.json")
    }

    /// journald cursor (last processed position).
    pub fn journal_cursor(&self) -> PathBuf {
        self.root.join("cursor.json")
    }

    /// Active one-time pairing code (chmod 600, deleted once consumed/expired).
    pub fn pairing(&self) -> PathBuf {
        self.root.join("pairing.json")
    }

    pub fn log_file(&self) -> PathBuf {
        self.log_root.join("vigil.log")
    }

    pub fn security_log(&self) -> PathBuf {
        self.log_root.join("security.log")
    }

    /// Marker file: when present, power actions are simulated (dry-run).
    pub fn dry_run_marker(&self) -> PathBuf {
        self.root.join("DRY_RUN")
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.root)?;
        set_permissions_700(&self.root)?;
        std::fs::create_dir_all(&self.log_root)?;
        set_permissions_700(&self.log_root)?;
        Ok(())
    }
}

fn set_permissions_700(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let perms = std::fs::Permissions::from_mode(0o700);
    std::fs::set_permissions(path, perms)
}

/// Write `data` to `path` atomically: write sibling temp file, fsync, rename.
pub fn atomic_write(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("dat");
    let tmp = path.with_extension(format!("{ext}.tmp"));
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)
}
