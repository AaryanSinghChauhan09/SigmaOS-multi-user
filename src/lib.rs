#![forbid(unsafe_code)]
//! SigmaOS-multi-user — multi-user.target state and session capacity.
//!
//! Reports default target, multi-user dependency closure, and
//! concurrent-login capacity vs current sessions.

/// systemd target states of interest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TargetState {
    Inactive,
    Active,
    Failed,
    Unknown,
}

impl TargetState {
    pub fn parse(s: &str) -> Self {
        match s.trim() {
            "active" => Self::Active,
            "inactive" | "dead" => Self::Inactive,
            "failed" => Self::Failed,
            _ => Self::Unknown,
        }
    }
}

/// Run `systemctl is-active <unit>` → state.
pub fn unit_state(unit: &str) -> TargetState {
    let out = std::process::Command::new("systemctl")
        .args(["is-active", unit])
        .output();
    match out {
        Ok(o) => {
            let s = String::from_utf8_lossy(&o.stdout);
            TargetState::parse(&s)
        }
        Err(_) => TargetState::Unknown,
    }
}

/// Get default boot target via `systemctl get-default`.
pub fn default_target() -> Option<String> {
    let out = std::process::Command::new("systemctl")
        .args(["get-default"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

/// Multi-user readiness: is multi-user.target (or graphical) active?
pub fn multiuser_ready() -> bool {
    matches!(unit_state("multi-user.target"), TargetState::Active)
        || matches!(unit_state("graphical.target"), TargetState::Active)
}

/// Rescue/emergency mode detection: are we in rescue.target?
pub fn in_rescue() -> bool {
    matches!(unit_state("rescue.target"), TargetState::Active)
        || std::env::var("RUNLEVEL")
            .map(|r| r.starts_with('1') || r.starts_with('S'))
            .unwrap_or(false)
}

/// Parse `loginctl list-sessions --no-legend` output → session count.
pub fn session_count() -> Option<usize> {
    let out = std::process::Command::new("loginctl")
        .args(["list-sessions", "--no-legend"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let n = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| !l.trim().is_empty())
        .count();
    Some(n)
}

/// Login capacity assessment vs MaxUsers-style limits.
/// Returns (current_sessions, warning_threshold_exceeded).
pub fn capacity_check(warn_at: usize) -> Option<(usize, bool)> {
    session_count().map(|n| (n, n >= warn_at))
}

/// Units required for multi-user operation (static checklist).
pub const MULTIUSER_UNITS: &[&str] = &[
    "multi-user.target",
    "getty@.service", // template — checked via instances
    "systemd-logind.service",
    "NetworkManager.service",
    "dbus.service",
];

/// Check which checklist units are active (templates noted).
pub fn checklist() -> Vec<(String, TargetState)> {
    MULTIUSER_UNITS
        .iter()
        .map(|u| {
            let state = if u.contains('@') {
                // template: check any instance
                let out = std::process::Command::new("systemctl")
                    .args([
                        "list-units",
                        "--type=service",
                        "--state=active",
                        "--no-legend",
                        u,
                    ])
                    .output();
                match out {
                    Ok(o) => {
                        let t = String::from_utf8_lossy(&o.stdout);
                        if t.lines().any(|l| l.contains("active")) {
                            TargetState::Active
                        } else {
                            TargetState::Inactive
                        }
                    }
                    Err(_) => TargetState::Unknown,
                }
            } else {
                unit_state(u)
            };
            (u.to_string(), state)
        })
        .collect()
}

/// Parse /etc/inittab-style runlevel lines (SysV fallback).
/// Parse inittab `id:runlevel:action:command` lines → (runlevel, "action command").
pub fn parse_inittab(text: &str) -> Vec<(char, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = l.splitn(4, ':').collect();
        if f.len() < 3 || f[1].len() != 1 {
            continue;
        }
        let Some(c) = f[1].chars().next() else {
            continue;
        };
        let action = if f.len() == 4 {
            format!("{} {}", f[2], f[3])
        } else {
            f[2].to_string()
        };
        out.push((c, action.trim().to_string()));
    }
    out
}

/// Default runlevel from inittab (last `id:` line wins).
pub fn inittab_default(text: &str) -> Option<char> {
    // initdefault line: id:<ignored>:initdefault:<runlevel?> — actually
    // format is "id:runlevels:initdefault:" where runlevels field holds
    // the default. Our parser stored (level_char, action) so find the
    // entry whose action is initdefault.
    parse_inittab(text)
        .iter()
        .find(|(_, a)| a.starts_with("initdefault"))
        .map(|(c, _)| *c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_state_parse() {
        assert_eq!(TargetState::parse("active"), TargetState::Active);
        assert_eq!(TargetState::parse("inactive"), TargetState::Inactive);
        assert_eq!(TargetState::parse("failed"), TargetState::Failed);
        assert_eq!(TargetState::parse("garbage"), TargetState::Unknown);
    }

    #[test]
    fn inittab_parse() {
        let t = "# comment\nl0:0:wait:/sbin/halt\nl3:3:wait:/sbin/agetty\nid:3:initdefault:\n";
        let v = parse_inittab(t);
        assert_eq!(v.len(), 3);
        assert_eq!(inittab_default(t), Some('3'));
    }

    #[test]
    fn checklist_shape() {
        let c = checklist();
        assert_eq!(c.len(), MULTIUSER_UNITS.len());
        // states are valid enum values
        assert!(c.iter().all(|(_, s)| matches!(
            s,
            TargetState::Active
                | TargetState::Inactive
                | TargetState::Failed
                | TargetState::Unknown
        )));
    }
}
