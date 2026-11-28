//! Vigil Ubuntu — Linux login/SSH monitor and remote control via Telegram.
//! Single binary; run as root (or with CAP_JOURNAL_READ for journald access).

mod config;
mod context;
mod features;
mod logging;
mod monitor;
mod notify;
mod pairing;
mod paths;
mod secrets;
mod service;
mod sys;
mod telegram;
mod util;

use paths::DataPaths;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("start");

    let paths = DataPaths::default_paths();

    let result = match cmd {
        "setup" => service::setup::run_setup(&paths),
        "start" | "run" => service::runtime::run_service(paths),
        "set-token" => cmd_set_token(&paths, args.get(2).map(|s| s.as_str())),
        "pair" => cmd_pair(&paths, args.get(2).map(|s| s.as_str())),
        "status" => cmd_status(&paths),
        "version" | "--version" | "-V" => {
            println!("vigil {}", context::VERSION);
            Ok(())
        }
        "--help" | "-h" | "help" => {
            print_help();
            Ok(())
        }
        other => Err(format!("unknown command: {other}. Run `vigil --help`.")),
    };

    if let Err(e) = result {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}

fn cmd_set_token(paths: &DataPaths, token: Option<&str>) -> Result<(), String> {
    let token = match token {
        Some(t) if !t.is_empty() => t,
        _ => return Err("usage: vigil set-token <TOKEN>".into()),
    };
    paths.ensure_dirs().map_err(|e| format!("cannot create dirs: {e}"))?;
    secrets::save_token(&paths.token(), token).map_err(|e| format!("cannot save token: {e}"))?;
    println!("Validating token…");
    let uname = telegram::api::validate_token(token)?;
    println!("✓ Token saved. Bot: @{uname}");
    Ok(())
}

fn cmd_pair(paths: &DataPaths, role_arg: Option<&str>) -> Result<(), String> {
    let _token = secrets::load_token(&paths.token())
        .map_err(|e| format!("cannot read token: {e}"))?;
    let role = match role_arg.unwrap_or("user").to_ascii_lowercase().as_str() {
        "admin" => config::Role::Admin,
        "user" | "" => config::Role::User,
        other => return Err(format!("unknown role: {other}. Use admin or user.")),
    };
    let pairing = pairing::PairingState::open(paths.pairing());
    let code = pairing.generate(role);
    println!("Pairing code ({} role, expires in 10 min):\n\n  {code}\n", role.label());
    println!("Send this code to the Vigil bot on Telegram.");
    Ok(())
}

fn cmd_status(paths: &DataPaths) -> Result<(), String> {
    let settings = config::Settings::load(&paths.settings());
    let si = sys::sysinfo::read();
    println!("=== Vigil Status ===");
    println!("Version: {}", context::VERSION);
    println!("Host: {}", si.hostname);
    if let Some(os) = si.os_name {
        println!("OS: {os}");
    }
    println!("Uptime: {}", util::time::format_duration(si.uptime_secs));
    println!("Users: {}", settings.users.len());
    println!("\nFeatures:");
    for (f, on) in settings.features.iter() {
        let state = if on { "enabled" } else { "disabled" };
        println!("  {}: {state}", f.label());
    }
    Ok(())
}

fn print_help() {
    println!(
        "vigil {} — Linux login/SSH monitor via Telegram\n\
         \n\
         Usage: vigil [COMMAND]\n\
         \n\
         Commands:\n\
           setup           First-run setup wizard\n\
           start           Start the service (default)\n\
           set-token <T>   Replace the bot token\n\
           pair [admin]    Generate a pairing code (admin or user)\n\
           status          Show current status and settings\n\
           version         Print version\n",
        context::VERSION
    );
}
