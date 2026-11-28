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

pub fn execute(action: PowerAction) -> Result<String, String> {
    match action {
        PowerAction::Shutdown => run_systemctl("poweroff", "Shutdown initiated."),
        PowerAction::Restart => run_systemctl("reboot", "Restart initiated."),
        PowerAction::Sleep => run_systemctl("suspend", "Going to sleep."),
        PowerAction::Hibernate => run_systemctl("hibernate", "Hibernating."),
        PowerAction::Lock => lock_all_sessions(),
        PowerAction::LogoutAll => logout_all_users(),
    }
}

fn systemctl_args(cmd: &str) -> [&str; 2] {
    // `-i` (--check-inhibitors=no) overrides desktop session block inhibitors (e.g. gnome-session).
    [cmd, "-i"]
}

fn run_systemctl(cmd: &str, ok_msg: &str) -> Result<String, String> {
    let args = systemctl_args(cmd);
    let out = std::process::Command::new("systemctl")
        .args(args)
        .output()
        .map_err(|e| format!("systemctl {cmd}: {e}"))?;
    if out.status.success() {
        Ok(ok_msg.into())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if err.is_empty() {
            Err(format!("systemctl {cmd} exited {}", out.status.code().unwrap_or(-1)))
        } else {
            Err(err)
        }
    }
}

fn lock_all_sessions() -> Result<String, String> {
    let out = std::process::Command::new("loginctl")
        .args(["list-sessions", "--no-legend"])
        .output()
        .map_err(|e| format!("loginctl list-sessions: {e}"))?;
    if !out.status.success() {
        return Err(format!("loginctl list-sessions exited {}", out.status.code().unwrap_or(-1)));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut locked = 0usize;
    let mut last_error = None;
    for line in stdout.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        let Some(&session_id) = parts.first() else { continue };
        let class = parts.get(5).copied().unwrap_or("");
        // Background systemd --user manager & display-manager greeters do not support lock screen.
        if matches!(class, "manager" | "greeter") {
            continue;
        }
        match std::process::Command::new("loginctl")
            .args(["lock-session", session_id])
            .output()
        {
            Ok(res) if res.status.success() => locked += 1,
            Ok(res) => {
                let msg = String::from_utf8_lossy(&res.stderr).trim().to_string();
                last_error = Some(if msg.is_empty() {
                    format!("lock-session {session_id} exited {}", res.status.code().unwrap_or(-1))
                } else {
                    msg
                });
            }
            Err(e) => last_error = Some(format!("lock-session {session_id}: {e}")),
        }
    }
    if locked > 0 {
        Ok(if locked == 1 {
            "Screen locked.".into()
        } else {
            format!("Locked {locked} sessions.")
        })
    } else {
        Err(last_error.unwrap_or_else(|| "No active user session to lock.".into()))
    }
}

fn logout_all_users() -> Result<String, String> {
    let out = std::process::Command::new("loginctl")
        .args(["list-users", "--no-legend"])
        .output()
        .map_err(|e| format!("loginctl list-users: {e}"))?;
    if !out.status.success() {
        return Err(format!("loginctl list-users exited {}", out.status.code().unwrap_or(-1)));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut terminated = 0usize;
    let mut last_error = None;
    for line in stdout.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        let Some(&uid) = parts.first() else { continue };
        let user = parts.get(1).copied().unwrap_or("");
        if matches!(user, "gdm" | "gdm-greeter" | "lightdm" | "sddm" | "Debian-gdm") {
            continue;
        }
        match std::process::Command::new("loginctl")
            .args(["terminate-user", uid])
            .output()
        {
            Ok(res) if res.status.success() => terminated += 1,
            Ok(res) => {
                let msg = String::from_utf8_lossy(&res.stderr).trim().to_string();
                last_error = Some(if msg.is_empty() {
                    format!("terminate-user {uid} exited {}", res.status.code().unwrap_or(-1))
                } else {
                    msg
                });
            }
            Err(e) => last_error = Some(format!("terminate-user {uid}: {e}")),
        }
    }
    if terminated > 0 {
        Ok("User sessions logged out.".into())
    } else {
        Err(last_error.unwrap_or_else(|| "No active user session to log out.".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn systemctl_ignores_inhibitors() {
        assert_eq!(systemctl_args("reboot"), ["reboot", "-i"]);
        assert_eq!(systemctl_args("poweroff"), ["poweroff", "-i"]);
        assert_eq!(systemctl_args("suspend"), ["suspend", "-i"]);
        assert_eq!(systemctl_args("hibernate"), ["hibernate", "-i"]);
    }
}
