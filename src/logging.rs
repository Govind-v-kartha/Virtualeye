//! Structured logging to /var/log/vigil/vigil.log with rotation (1 MiB, 1 backup).
//! Also mirrors ERROR/WARN to stderr.

use std::fs::{File, OpenOptions, rename};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

const MAX_SIZE: u64 = 1024 * 1024; // 1 MiB

static LOGGER: Mutex<Option<Logger>> = Mutex::new(None);

struct Logger {
    path: PathBuf,
    file: File,
    written: u64,
}

impl Logger {
    fn open(path: PathBuf) -> std::io::Result<Self> {
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        let written = file.metadata()?.len();
        Ok(Self { path, file, written })
    }

    fn write(&mut self, line: &str) {
        if self.written >= MAX_SIZE {
            self.rotate();
        }
        let _ = writeln!(self.file, "{line}");
        self.written += line.len() as u64 + 1;
    }

    fn rotate(&mut self) {
        let backup = self.path.with_extension("log.1");
        let _ = rename(&self.path, &backup);
        if let Ok(f) = OpenOptions::new().create(true).write(true).truncate(true).open(&self.path) {
            self.file = f;
            self.written = 0;
        }
    }
}

pub fn init(log_path: PathBuf) {
    match Logger::open(log_path) {
        Ok(l) => *LOGGER.lock().unwrap_or_else(|e| e.into_inner()) = Some(l),
        Err(e) => eprintln!("vigil: cannot open log file: {e}"),
    }
}

fn write_log(level: &str, msg: &str) {
    let ts = crate::util::time::format_unix(crate::util::time::now_unix());
    let line = format!("[{ts}] [{level}] {msg}");
    if let Some(logger) = LOGGER.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        logger.write(&line);
    }
    if level == "ERROR" || level == "WARN" {
        eprintln!("{line}");
    }
}

pub fn info(msg: &str) {
    write_log("INFO", msg);
}

pub fn warn(msg: &str) {
    write_log("WARN", msg);
}

pub fn error(msg: &str) {
    write_log("ERROR", msg);
}

pub fn debug(msg: &str) {
    if std::env::var("VIGIL_DEBUG").is_ok() {
        write_log("DEBUG", msg);
    }
}

#[macro_export]
macro_rules! log_info {
    ($($arg:tt)*) => { $crate::logging::info(&format!($($arg)*)) };
}
#[macro_export]
macro_rules! log_warn {
    ($($arg:tt)*) => { $crate::logging::warn(&format!($($arg)*)) };
}
#[macro_export]
macro_rules! log_error {
    ($($arg:tt)*) => { $crate::logging::error(&format!($($arg)*)) };
}
#[macro_export]
macro_rules! log_debug {
    ($($arg:tt)*) => { $crate::logging::debug(&format!($($arg)*)) };
}
