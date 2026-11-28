//! Power management via systemctl / loginctl.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    Shutdown,
    Restart,
    Sleep,
    Hibernate,
    Lock,
    LogoutAll,
}

impl PowerAction {
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "shutdown" => Some(Self::Shutdown),
            "restart" => Some(Self::Restart),
            "sleep" => Some(Self::Sleep),
            "hibernate" => Some(Self::Hibernate),
            "lock" => Some(Self::Lock),
            "logout" => Some(Self::LogoutAll),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Shutdown => "Shutdown",
            Self::Restart => "Restart",
            Self::Sleep => "Sleep",
            Self::Hibernate => "Hibernate",
            Self::Lock => "Lock Screen",
            Self::LogoutAll => "Log Out All Users",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Shutdown => "shutdown",
            Self::Restart => "restart",
            Self::Sleep => "sleep",
            Self::Hibernate => "hibernate",
            Self::Lock => "lock",
            Self::LogoutAll => "logout",
        }
    }
}

pub fn execute(action: PowerAction) -> Result<(), String> {
    match action {
        PowerAction::Shutdown => run_systemctl("poweroff"),
        PowerAction::Restart => run_systemctl("reboot"),
        PowerAction::Sleep => run_systemctl("suspend"),
        PowerAction::Hibernate => run_systemctl("hibernate"),
        PowerAction::Lock => lock_all_sessions(),
        PowerAction::LogoutAll => logout_all_users(),
    }
}

fn run_systemctl(cmd: &str) -> Result<(), String> {
    let status = std::process::Command::new("systemctl")
        .arg(cmd)
        .status()
        .map_err(|e| format!("systemctl {cmd}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("systemctl {cmd} exited {}", status.code().unwrap_or(-1)))
    }
}

fn lock_all_sessions() -> Result<(), String> {
    let out = std::process::Command::new("loginctl")
        .args(["list-sessions", "--no-legend"])
        .output()
        .map_err(|e| format!("loginctl list-sessions: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut any_error = None;
    for line in stdout.lines() {
        let session_id = line.split_whitespace().next().unwrap_or("").to_string();
        if session_id.is_empty() {
            continue;
        }
        let r = std::process::Command::new("loginctl")
            .args(["lock-session", &session_id])
            .status();
        if let Err(e) = r {
            any_error = Some(format!("lock-session {session_id}: {e}"));
        }
    }
    match any_error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

fn logout_all_users() -> Result<(), String> {
    // terminate all graphical and TTY sessions
    let out = std::process::Command::new("loginctl")
        .args(["list-users", "--no-legend"])
        .output()
        .map_err(|e| format!("loginctl list-users: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut any_error = None;
    for line in stdout.lines() {
        let uid = line.split_whitespace().next().unwrap_or("").to_string();
        if uid.is_empty() {
            continue;
        }
        let r = std::process::Command::new("loginctl")
            .args(["terminate-user", &uid])
            .status();
        if let Err(e) = r {
            any_error = Some(format!("terminate-user {uid}: {e}"));
        }
    }
    match any_error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}
