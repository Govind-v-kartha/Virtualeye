//! Shared utilities: signals, stop flag, random, time.

pub mod rand;
pub mod time;

use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// An event that can be waited on and signalled (replaces Win32 manual-reset event).
#[derive(Clone, Default)]
pub struct Signal(Arc<(Mutex<bool>, Condvar)>);

impl Signal {
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the signal (all waiters wake up).
    pub fn notify(&self) {
        let (lock, cvar) = &*self.0;
        *lock.lock().unwrap_or_else(|e| e.into_inner()) = true;
        cvar.notify_all();
    }

    /// Wait until signalled or `timeout` elapses. Returns true when signalled.
    pub fn wait_timeout(&self, timeout: Duration) -> bool {
        let (lock, cvar) = &*self.0;
        let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        if *guard {
            return true;
        }
        let (guard, _) = cvar.wait_timeout(guard, timeout).unwrap_or_else(|e| e.into_inner());
        *guard
    }

    /// Non-blocking check.
    pub fn is_set(&self) -> bool {
        *self.0 .0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Clear the signal.
    pub fn reset(&self) {
        *self.0 .0.lock().unwrap_or_else(|e| e.into_inner()) = false;
    }
}

/// Shared stop flag: set once to stop all threads.
#[derive(Clone, Default)]
pub struct StopFlag(Arc<(Mutex<bool>, Condvar)>);

impl StopFlag {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn stop(&self) {
        let (lock, cvar) = &*self.0;
        *lock.lock().unwrap_or_else(|e| e.into_inner()) = true;
        cvar.notify_all();
    }

    pub fn is_stopped(&self) -> bool {
        *self.0 .0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Sleep for `d`, returning early when stopped. Returns true when stopped.
    pub fn sleep(&self, d: Duration) -> bool {
        let (lock, cvar) = &*self.0;
        let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        if *guard {
            return true;
        }
        let (guard, _) = cvar.wait_timeout(guard, d).unwrap_or_else(|e| e.into_inner());
        *guard
    }
}
