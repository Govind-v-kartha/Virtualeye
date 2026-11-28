# Vigil Ubuntu

Linux port of [Vigil](https://github.com/4fnanK/Vigil) — login/SSH monitor and remote PC control via Telegram.

Monitors Linux logins and SSH sessions via systemd journal, sends real-time Telegram alerts, and lets you control your machine remotely.

## Features

| Feature | Windows | Ubuntu |
|---------|---------|--------|
| Login monitoring | Windows Event Log | journald (systemd-logind) |
| SSH monitoring | OpenSSH Event Log | journald (sshd) |
| Login/logout alerts | ✅ | ✅ |
| Failed login alerts | ✅ | ✅ |
| Power management (shutdown/reboot/sleep/hibernate/lock/logout) | ✅ | ✅ |
| Network info | ✅ | ✅ |
| Battery info | ✅ | ✅ |
| Tailscale management | ✅ | ✅ |
| Inline Telegram menus | ✅ | ✅ |
| Persistent notification queue | ✅ | ✅ |
| At-least-once delivery | ✅ | ✅ |
| Pairing codes (8-digit) | ✅ | ✅ |
| Multi-user (up to 20) with admin/user roles | ✅ | ✅ |

## Requirements

- Ubuntu 20.04+ (or any systemd-based Linux)
- Root access (for journald and system controls)
- Rust 1.88+ (to build from source)
- A Telegram bot token from [@BotFather](https://t.me/BotFather)

## Quick Start

```bash
# 1. Build
./build.sh

# 2. Install (as root)
sudo ./install.sh

# 3. First-run setup (enter bot token, get admin pairing code)
sudo vigil setup

# 4. Send the displayed pairing code to your bot on Telegram

# 5. Start the service
sudo systemctl start vigil
sudo systemctl status vigil
```

## Commands

```
vigil setup           First-run wizard (enter token, get pairing code)
vigil start           Start the service (used by systemd)
vigil pair [admin]    Generate a pairing code while running
vigil set-token <T>   Replace the bot token
vigil status          Show settings and feature state
vigil version         Print version
```

## Data Files

| Path | Contents |
|------|----------|
| `/var/lib/vigil/settings.json` | Features and authorized users |
| `/var/lib/vigil/token` | Bot token (chmod 600) |
| `/var/lib/vigil/queue.json` | Pending notification queue |
| `/var/lib/vigil/history.json` | Login history (last 50 events) |
| `/var/lib/vigil/chat-cleanup.json` | Ephemeral message tracking |
| `/var/lib/vigil/cursor.json` | Journal cursor (resume position) |
| `/var/log/vigil/vigil.log` | Service log (1 MiB, 1 backup) |

## Bot Commands

Send any message to your bot to open the interactive menu. Available actions:

- **Status** — hostname, OS, uptime, active sessions
- **Network** — IP addresses per interface
- **Battery** — charge level and status
- **History** — last 10 login events
- **Features** — toggle individual features on/off (admin)
- **Tailscale** — view status, connect/disconnect (admin)
- **Power** — lock, logout all, sleep, hibernate, restart, shutdown (admin)
- **Users** — list authorized users (admin)

## Pairing

1. Run `vigil setup` or `vigil pair admin` to get an 8-digit code.
2. Send the code to the bot on Telegram within 10 minutes.
3. The first user to pair as admin controls all settings.
4. Add more users by generating `vigil pair` (user role) or `vigil pair admin`.

Brute-force protection: 5 wrong guesses per sender per hour, or 5 total wrong guesses, invalidates the code.

## Differences from Windows Version

| Aspect | Windows | Ubuntu |
|--------|---------|--------|
| Login source | Windows Event Log | systemd journal (`journalctl`) |
| Secret storage | DPAPI (CryptProtectData) | Plaintext file chmod 600 in root-only `/var/lib/vigil/` |
| TLS | SChannel (OS) | rustls (pure Rust, no OpenSSL) |
| Service management | SCM Windows Service | systemd |
| IPC | Named pipe | None (single binary, no tray) |
| Power commands | Win32 InitiateShutdown | `systemctl poweroff/reboot/suspend/hibernate`, `loginctl` |
| Session lock | LockWorkStation | `loginctl lock-session` |

## Development

```bash
# Build debug
cargo build

# Debug logging
VIGIL_DEBUG=1 vigil start

# Run tests
cargo test
```

## License

MIT
