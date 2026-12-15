//! `systemd` service listing, unit lifecycle actions (with `pkexec` for system units), and `journalctl` viewer.

use std::process::Command;

use anyhow::{Context, Result, bail};
use tr_core::{SystemdScope, SystemdUnit};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemdAction {
    Start,
    Stop,
    Restart,
    Reload,
    Enable,
    Disable,
}

impl SystemdAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Restart => "restart",
            Self::Reload => "reload",
            Self::Enable => "enable",
            Self::Disable => "disable",
        }
    }
}

pub fn list_systemd_units(scope: SystemdScope) -> Vec<SystemdUnit> {
    let mut cmd = Command::new("systemctl");
    if scope == SystemdScope::User {
        cmd.arg("--user");
    }
    cmd.args([
        "list-units",
        "--type=service",
        "--all",
        "--no-pager",
        "--no-legend",
        "--plain",
    ]);

    let Ok(out) = cmd.output() else {
        return Vec::new();
    };
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut units = Vec::new();

    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.splitn(5, char::is_whitespace);
        let Some(name) = parts.next() else { continue };
        let rest = trimmed[name.len()..].trim_start();
        let tokens: Vec<&str> = rest.split_whitespace().collect();
        if tokens.len() < 3 {
            continue;
        }
        let load_state = tokens[0].to_string();
        let active_state = tokens[1].to_string();
        let sub_state = tokens[2].to_string();
        let description = if tokens.len() > 3 {
            tokens[3..].join(" ")
        } else {
            String::new()
        };

        units.push(SystemdUnit {
            name: name.to_string(),
            load_state,
            active_state,
            sub_state,
            description,
            scope,
        });
    }

    units.sort_by(|a, b| {
        let rank = |s: &str| match s {
            "failed" => 0,
            "active" => 1,
            "activating" | "reloading" => 2,
            _ => 3,
        };
        rank(&a.active_state)
            .cmp(&rank(&b.active_state))
            .then_with(|| a.name.cmp(&b.name))
    });

    units
}

pub fn run_unit_action(scope: SystemdScope, unit: &str, action: SystemdAction) -> Result<String> {
    if unit.is_empty() || unit.contains(char::is_whitespace) {
        bail!("Invalid unit name");
    }

    let out = match scope {
        SystemdScope::User => Command::new("systemctl")
            .args(["--user", action.as_str(), unit])
            .output()
            .context("Failed to execute systemctl --user")?,
        SystemdScope::System => Command::new("pkexec")
            .args(["systemctl", action.as_str(), unit])
            .output()
            .context("Failed to execute pkexec systemctl")?,
    };

    if out.status.success() {
        Ok(format!("systemctl {} {} succeeded", action.as_str(), unit))
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        bail!("Failed to {} {}: {}", action.as_str(), unit, err);
    }
}

pub fn read_unit_logs(scope: SystemdScope, unit: &str, lines: usize) -> Vec<String> {
    let mut cmd = Command::new("journalctl");
    if scope == SystemdScope::User {
        cmd.arg("--user");
    }
    cmd.args([
        "-u",
        unit,
        "-n",
        &lines.to_string(),
        "--no-pager",
        "-o",
        "short-iso",
    ]);

    match cmd.output() {
        Ok(out) => {
            let text = String::from_utf8_lossy(&out.stdout);
            let collected: Vec<String> = text.lines().map(|l| l.to_string()).collect();
            if collected.is_empty() {
                vec!["(No journal entries available for this unit)".to_string()]
            } else {
                collected
            }
        }
        Err(e) => vec![format!("Failed to read journalctl: {e}")],
    }
}
