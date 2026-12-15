//! Process control operations: signals (SIGTERM/SIGKILL/SIGSTOP/SIGCONT), renice, and CPU affinity,
//! with safe on-demand Polkit (`pkexec`) escalation when targeting privileged processes.

use std::process::Command;

use anyhow::{Context, Result, bail};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcSignal {
    Term,
    Kill,
    Stop,
    Cont,
}

impl ProcSignal {
    fn raw(self) -> libc::c_int {
        match self {
            Self::Term => libc::SIGTERM,
            Self::Kill => libc::SIGKILL,
            Self::Stop => libc::SIGSTOP,
            Self::Cont => libc::SIGCONT,
        }
    }

    fn flag(self) -> &'static str {
        match self {
            Self::Term => "-TERM",
            Self::Kill => "-KILL",
            Self::Stop => "-STOP",
            Self::Cont => "-CONT",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Term => "SIGTERM",
            Self::Kill => "SIGKILL",
            Self::Stop => "SIGSTOP (Pause)",
            Self::Cont => "SIGCONT (Resume)",
        }
    }
}

pub fn send_signal(pid: i32, sig: ProcSignal) -> Result<String> {
    if pid <= 1 {
        bail!("Refusing to signal critical PID {pid}");
    }
    let rc = unsafe { libc::kill(pid, sig.raw()) };
    if rc == 0 {
        return Ok(format!("Sent {} to PID {pid}", sig.label()));
    }
    let err = std::io::Error::last_os_error();
    if err.raw_os_error() == Some(libc::EPERM) {
        let out = Command::new("pkexec")
            .args(["kill", sig.flag(), &pid.to_string()])
            .output()
            .context("Failed to launch pkexec for signal")?;
        if out.status.success() {
            return Ok(format!("Sent {} to PID {pid} (via pkexec)", sig.label()));
        }
        bail!(
            "pkexec kill failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    bail!("Failed to signal PID {pid}: {err}");
}

pub fn renice_process(pid: i32, nice: i32) -> Result<String> {
    let clamped = nice.clamp(-20, 19);
    let rc = unsafe { libc::setpriority(libc::PRIO_PROCESS, pid as libc::id_t, clamped) };
    if rc == 0 {
        return Ok(format!("Set nice of PID {pid} to {clamped}"));
    }
    let err = std::io::Error::last_os_error();
    if matches!(err.raw_os_error(), Some(libc::EPERM) | Some(libc::EACCES)) {
        let out = Command::new("pkexec")
            .args(["renice", "-n", &clamped.to_string(), "-p", &pid.to_string()])
            .output()
            .context("Failed to launch pkexec for renice")?;
        if out.status.success() {
            return Ok(format!("Set nice of PID {pid} to {clamped} (via pkexec)"));
        }
        bail!(
            "pkexec renice failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    bail!("Failed to renice PID {pid}: {err}");
}

pub fn get_cpu_affinity(pid: i32) -> Result<Vec<usize>> {
    unsafe {
        let mut set: libc::cpu_set_t = std::mem::zeroed();
        libc::CPU_ZERO(&mut set);
        let rc = libc::sched_getaffinity(pid, std::mem::size_of::<libc::cpu_set_t>(), &mut set);
        if rc != 0 {
            bail!(
                "sched_getaffinity failed: {}",
                std::io::Error::last_os_error()
            );
        }
        let max_cpus = (libc::sysconf(libc::_SC_NPROCESSORS_CONF).max(1) as usize).min(1024);
        let mut cores = Vec::new();
        for c in 0..max_cpus {
            if libc::CPU_ISSET(c, &set) {
                cores.push(c);
            }
        }
        Ok(cores)
    }
}

pub fn set_cpu_affinity(pid: i32, cores: &[usize]) -> Result<String> {
    if cores.is_empty() {
        bail!("At least one CPU core must be selected");
    }
    let rc = unsafe {
        let mut set: libc::cpu_set_t = std::mem::zeroed();
        libc::CPU_ZERO(&mut set);
        for &c in cores {
            if c < 1024 {
                libc::CPU_SET(c, &mut set);
            }
        }
        libc::sched_setaffinity(pid, std::mem::size_of::<libc::cpu_set_t>(), &set)
    };
    if rc == 0 {
        return Ok(format!("Updated CPU affinity for PID {pid} ({cores:?})"));
    }
    let err = std::io::Error::last_os_error();
    if err.raw_os_error() == Some(libc::EPERM) {
        let csv = cores
            .iter()
            .map(|c| c.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let out = Command::new("pkexec")
            .args(["taskset", "-pc", &csv, &pid.to_string()])
            .output()
            .context("Failed to launch pkexec for taskset")?;
        if out.status.success() {
            return Ok(format!(
                "Updated CPU affinity for PID {pid} to [{csv}] (via pkexec)"
            ));
        }
        bail!(
            "pkexec taskset failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    bail!("Failed to set CPU affinity for PID {pid}: {err}");
}
