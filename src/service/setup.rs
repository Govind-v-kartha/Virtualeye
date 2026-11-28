//! Interactive first-run setup wizard.

use std::io::{self, BufRead, Write};

use crate::config::{Role, Settings};
use crate::paths::DataPaths;
use crate::secrets;
use crate::telegram::api;

pub fn run_setup(paths: &DataPaths) -> Result<(), String> {
    println!("=== Vigil Ubuntu Setup ===\n");

    paths.ensure_dirs().map_err(|e| format!("cannot create data dirs: {e}"))?;

    let token = prompt("Bot token (from @BotFather): ")?;
    let token = token.trim().to_string();
    if token.is_empty() {
        return Err("token cannot be empty".into());
    }

    // Validate token.
    println!("Validating token…");
    let bot_username = api::validate_token(&token)?;
    println!("✓ Connected as @{bot_username}");

    // Save token.
    secrets::save_token(&paths.token(), &token)
        .map_err(|e| format!("cannot save token: {e}"))?;

    // Write default settings.
    let mut settings = Settings::default();
    settings.bot_username = Some(bot_username.clone());
    settings.save(&paths.settings()).map_err(|e| format!("cannot save settings: {e}"))?;

    // Generate first admin pairing code.
    let pairing = crate::pairing::PairingState::open(paths.pairing());
    let code = pairing.generate(Role::Admin);

    println!("\n=== Setup Complete ===");
    println!("Bot: @{bot_username}");
    println!("\nAdmin pairing code (expires in 10 minutes):\n");
    println!("  {code}\n");
    println!("Send this code to your bot on Telegram to become an admin.");
    println!(
        "Note: pairing codes are one-time and deleted once used or expired.\n\
         Run `vigil pair` to generate a new code after the service starts."
    );
    println!("\nTo start the service: systemctl start vigil");
    Ok(())
}

fn prompt(msg: &str) -> Result<String, String> {
    print!("{msg}");
    io::stdout().flush().map_err(|e| e.to_string())?;
    let stdin = io::stdin();
    let line = stdin.lock().lines().next().ok_or("EOF")?;
    line.map_err(|e| e.to_string())
}
