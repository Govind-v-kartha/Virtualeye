//! Bot token storage. Stored as a plaintext UTF-8 file at /var/lib/vigil/token
//! with mode 600, owned by root. The file ACL provides the same effective
//! protection as Windows DPAPI machine-scope in a root-only directory.

use std::path::Path;

const MAX_TOKEN_BYTES: u64 = 1024;

pub fn save_token(path: &Path, token: &str) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let token = token.trim();
    if token.is_empty() {
        return Err("Refusing to store an empty bot token".into());
    }
    // Write then restrict permissions.
    crate::paths::atomic_write(path, token.as_bytes())
        .map_err(|e| format!("Cannot write {}: {e}", path.display()))?;
    let perms = std::fs::Permissions::from_mode(0o600);
    std::fs::set_permissions(path, perms).map_err(|e| format!("Cannot chmod {}: {e}", path.display()))
}

pub fn load_token(path: &Path) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => {
            format!("No bot token stored ({} not found). Run 'vigil set-token'.", path.display())
        }
        std::io::ErrorKind::PermissionDenied => {
            format!("Access to {} denied (run as root).", path.display())
        }
        _ => format!("Cannot read {}: {e}", path.display()),
    })?;
    if meta.len() > MAX_TOKEN_BYTES {
        return Err(format!("{} is too large to be a token file", path.display()));
    }
    let raw = std::fs::read_to_string(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    let token = raw.trim().to_string();
    if token.is_empty() {
        return Err(format!("{} contains an empty token", path.display()));
    }
    Ok(token)
}

pub fn token_exists(path: &Path) -> bool {
    path.exists()
}

/// Zeroize a buffer (best-effort; compiler may not remove writes to memory).
pub fn zeroize(buf: &mut [u8]) {
    for b in buf.iter_mut() {
        unsafe { std::ptr::write_volatile(b, 0) };
    }
    std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
}
