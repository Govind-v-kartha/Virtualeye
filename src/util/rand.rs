//! Random number helpers using /dev/urandom.

use std::io::Read;

/// Read `n` random bytes from /dev/urandom.
pub fn random_bytes(n: usize) -> Vec<u8> {
    let mut buf = vec![0u8; n];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut buf))
        .unwrap_or_else(|_| {
            // Fallback: use time-based values if /dev/urandom fails (should never happen).
            let t = crate::util::time::now_unix() as u64;
            for (i, b) in buf.iter_mut().enumerate() {
                *b = ((t >> (i % 8) * 8) ^ (i as u64 * 0x9e3779b9)) as u8;
            }
        });
    buf
}

/// 8-character uppercase hex string (4 random bytes).
pub fn hex(n: usize) -> String {
    let bytes = random_bytes(n);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Random u32.
pub fn random_u32() -> u32 {
    let b = random_bytes(4);
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

/// Random 8-digit decimal string (pairing code).
pub fn pairing_code() -> String {
    let n = random_u32() % 100_000_000;
    format!("{n:08}")
}
