# Vigil Ubuntu — Setup Guide

## Requirements

- Ubuntu 20.04 or newer (any systemd-based Linux)
- Root access (`sudo`)
- Rust 1.88+ — install from [rustup.rs](https://rustup.rs)
- A Telegram bot token from [@BotFather](https://t.me/BotFather)
- `libssl-dev` (build time) and `libssl3` (runtime, pre-installed on Ubuntu 20.04+)

---

## 1. Install Rust

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source ~/.cargo/env
rustc --version   # must be 1.88 or higher
```

---

## 2. Clone and Build

```bash
sudo apt install libssl-dev   # required to build (links system TLS)
git clone https://github.com/Govind-v-kartha/Virtualeye.git
cd Virtualeye
./build.sh
```

Build output: `target/release/vigil`

> **Binary size:** ~1.5–3 MB · **Idle RAM:** ~4–8 MB (uses system OpenSSL, not a bundled TLS stack)

---

## 3. Install

```bash
sudo ./install.sh
```

This installs:
- Binary → `/usr/local/bin/vigil`
- Systemd unit → `/etc/systemd/system/vigil.service`
- Creates data dir → `/var/lib/vigil/` (chmod 700)
- Creates log dir → `/var/log/vigil/`
- Enables service on boot (`systemctl enable vigil`)

---

## 4. First-Run Setup

```bash
sudo vigil setup
```

You will be prompted for your bot token. The setup:
1. Validates the token with Telegram
2. Saves it to `/var/lib/vigil/token` (chmod 600, root-only)
3. Writes default `settings.json`
4. Prints an **8-digit admin pairing code**

Send that code to your bot on Telegram within 10 minutes to become admin.

---

## 5. Start the Service

```bash
sudo systemctl start vigil
sudo systemctl status vigil
```

The service starts automatically on every boot. No login required.

---

## 6. Using the Bot

Send `/menu` to your bot (or any message) → interactive control panel appears.

**Slash commands**

| Command | What it does |
|---------|-------------|
| `/menu` | Open the control panel |
| `/status` | Hostname, OS, kernel, uptime, sessions |
| `/network` | IP addresses per interface |
| `/battery` | Charge % and status |
| `/history` | Last 10 login/SSH events (IST timestamps) |
| `/features` | Toggle features on/off (admin only) |
| `/tailscale` | View status, Up/Down (admin only) |
| `/users` | List and remove authorized users (admin only) |
| `/help` | Full command reference |
| `/shutdown` `/restart` `/sleep` `/hibernate` | Power actions with confirm step (admin only) |
| `/lock` `/logout` | Immediate session actions (admin only) |

All timestamps are in **IST (UTC+5:30)**.

---

## 7. Add More Users

Generate a pairing code while the service is running:

```bash
# Admin role
sudo vigil pair admin

# User role (can receive alerts but cannot change settings or use power controls)
sudo vigil pair
```

Send the code to the bot on Telegram from the new user's account.

---

## Useful Commands

```bash
# Live logs
sudo journalctl -u vigil -f

# Service log file
sudo tail -f /var/log/vigil/vigil.log

# Stop / restart
sudo systemctl stop vigil
sudo systemctl restart vigil

# Check current settings and features
sudo vigil status

# Replace bot token
sudo vigil set-token <NEW_TOKEN>

# Uninstall (keeps data files)
sudo ./uninstall.sh
```

---

## Features

| Feature | Default | Description |
|---------|---------|-------------|
| Login monitoring | ON | Alerts on Linux GUI/TTY logins (systemd-logind) |
| SSH monitoring | ON | Alerts on SSH logins/failures |
| Login notifications | ON | Send alert on successful login |
| Failed login notifications | **OFF** | Send alert on failed login attempt |
| Logout notifications | ON | Send alert on logout |
| Power management | ON | Remote shutdown/sleep/lock via Telegram |
| Network info | ON | Show IP addresses |
| Battery info | ON | Show charge level |
| Tailscale management | ON | View and control Tailscale connection |

Toggle any feature via the **Features** button in the bot menu (admin only).

---

## Data Files

| Path | Contents |
|------|----------|
| `/var/lib/vigil/token` | Bot token (chmod 600) |
| `/var/lib/vigil/settings.json` | Features and authorized users |
| `/var/lib/vigil/queue.json` | Pending notification queue |
| `/var/lib/vigil/history.json` | Login history (last 50 events) |
| `/var/lib/vigil/cursor.json` | Journal cursor (resume position after restart) |
| `/var/log/vigil/vigil.log` | Service log (1 MiB, 1 backup) |

---

## Troubleshooting

**Bot not responding**
```bash
sudo systemctl status vigil
sudo journalctl -u vigil -n 50
```

**Token error on setup**
- Check the token is correct (copy from BotFather, no spaces)
- Make sure the bot is not blocked or deleted

**No login alerts**
- Check `journalctl -u vigil` for journal errors
- Make sure the service runs as root (required for journald access)
- Verify `login_monitoring` and `login_notifications` are ON in the bot features menu

**Permission denied on `/var/lib/vigil/`**
- Service must run as root. Check `/etc/systemd/system/vigil.service` has `User=root`

**Rebuilding after update**
```bash
cd Virtualeye
git pull
./build.sh
sudo cp target/release/vigil /usr/local/bin/vigil
sudo systemctl restart vigil
```
