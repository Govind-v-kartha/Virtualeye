//! Service runtime: spawns all worker threads and waits for stop signal.

use std::sync::{Arc, Mutex};
use std::thread;

use crate::config::Settings;
use crate::context::AppContext;
use crate::notify::history::LoginHistory;
use crate::notify::queue::NotificationQueue;
use crate::pairing::PairingState;
use crate::paths::DataPaths;
use crate::secrets;
use crate::sys::sysinfo;
use crate::telegram::janitor::Janitor;
use crate::util::StopFlag;

pub fn run_service(paths: DataPaths) -> Result<(), String> {
    let token = secrets::load_token(&paths.token())
        .map_err(|e| format!("cannot read token: {e}"))?;

    crate::logging::init(paths.log_file());

    crate::log_info!("Vigil {} starting", crate::context::VERSION);

    let settings_handle = crate::config::SettingsHandle::new(
        Settings::load(&paths.settings()),
    );

    let queue = Arc::new(
        NotificationQueue::open(&paths.queue())
            .map_err(|e| format!("cannot open queue: {e}"))?,
    );

    let history = Arc::new(Mutex::new(LoginHistory::open(&paths.history())));

    let janitor = Arc::new(Janitor::open(&paths.chat_cleanup()));
    let pairing = Arc::new(PairingState::open(paths.pairing()));
    let stop = StopFlag::new();
    let host = sysinfo::hostname();

    let ctx = AppContext::new(
        settings_handle,
        queue,
        history,
        janitor,
        pairing,
        stop.clone(),
        token,
        paths,
        host,
    );

    // Spawn threads. 512 KB stack: these threads are I/O-bound with shallow call stacks.
    // Linux default is 8 MB; 512 KB reduces RSS by ~6–7 MB across all four threads.
    const STACK: usize = 512 * 1024;

    let ctx_monitor = ctx.clone();
    let monitor_handle = thread::Builder::new()
        .name("vigil-monitor".into())
        .stack_size(STACK)
        .spawn(move || crate::monitor::run(ctx_monitor))
        .map_err(|e| format!("spawn monitor: {e}"))?;

    let ctx_bot = ctx.clone();
    let bot_handle = thread::Builder::new()
        .name("vigil-bot".into())
        .stack_size(STACK)
        .spawn(move || crate::telegram::bot::run_bot(ctx_bot))
        .map_err(|e| format!("spawn bot: {e}"))?;

    let ctx_sender = ctx.clone();
    let sender_handle = thread::Builder::new()
        .name("vigil-sender".into())
        .stack_size(STACK)
        .spawn(move || crate::telegram::bot::run_sender(ctx_sender))
        .map_err(|e| format!("spawn sender: {e}"))?;

    let ctx_janitor = ctx.clone();
    let janitor_handle = thread::Builder::new()
        .name("vigil-janitor".into())
        .stack_size(STACK)
        .spawn(move || crate::telegram::bot::run_janitor(ctx_janitor))
        .map_err(|e| format!("spawn janitor: {e}"))?;

    crate::log_info!("all threads running");

    // Block until SIGTERM/SIGINT (handled via a flag file or signal).
    wait_for_stop(&ctx.stop);

    crate::log_info!("stop signal received; shutting down");
    ctx.stop.stop();

    // Wait for threads.
    let _ = monitor_handle.join();
    let _ = bot_handle.join();
    let _ = sender_handle.join();
    let _ = janitor_handle.join();
    ctx.history.lock().unwrap_or_else(|e| e.into_inner()).flush();

    crate::log_info!("Vigil stopped cleanly");
    Ok(())
}

fn wait_for_stop(stop: &StopFlag) {
    // Install SIGTERM/SIGINT handlers that call stop().
    // Safety: handler only sets an AtomicBool and writes a byte to a pipe.
    // This is the standard pattern for simple Rust daemons.
    use std::sync::atomic::{AtomicBool, Ordering};
    static SHUTDOWN: AtomicBool = AtomicBool::new(false);

    extern "C" fn sighandler(_: libc::c_int) {
        SHUTDOWN.store(true, Ordering::SeqCst);
    }
    unsafe {
        libc::signal(libc::SIGTERM, sighandler as libc::sighandler_t);
        libc::signal(libc::SIGINT, sighandler as libc::sighandler_t);
    }

    while !stop.is_stopped() && !SHUTDOWN.load(Ordering::SeqCst) {
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}
