//! Native Linux `/proc` and `/sys` telemetry collectors (CPU, Memory, Processes, Disk, Network, Sockets, Battery).

use std::collections::HashMap;
use std::ffi::CString;
use std::fs;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::Path;
use std::time::Instant;

use tr_core::{
    BatteryInfo, CpuSnapshot, DiskDevice, MemSnapshot, MountInfo, NetInterface, NetSocket,
    ProcessDetail, ProcessInfo, ProcessState, SocketProto,
};

#[derive(Debug, Clone, Copy, Default)]
pub struct CpuRawTimes {
    pub user: u64,
    pub nice: u64,
    pub system: u64,
    pub idle: u64,
    pub iowait: u64,
    pub irq: u64,
    pub softirq: u64,
    pub steal: u64,
}

impl CpuRawTimes {
    fn total(self) -> u64 {
        self.user
            + self.nice
            + self.system
            + self.idle
            + self.iowait
            + self.irq
            + self.softirq
            + self.steal
    }

    fn busy(self) -> u64 {
        self.total().saturating_sub(self.idle + self.iowait)
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ProcRawSample {
    pub cpu_ticks: u64,
    pub read_bytes: u64,
    pub write_bytes: u64,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct DiskRawSample {
    pub sectors_read: u64,
    pub sectors_written: u64,
    pub reads_completed: u64,
    pub writes_completed: u64,
    pub io_ms: u64,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct NetRawSample {
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

pub struct ProcfsState {
    pub hostname: String,
    pub kernel: String,
    pub cpu_model: String,
    pub clk_tck: f64,
    pub page_size: u64,
    pub uid_map: HashMap<u32, String>,
    pub prev_cpu_total: Option<CpuRawTimes>,
    pub prev_cpu_cores: Vec<CpuRawTimes>,
    pub prev_procs: HashMap<i32, ProcRawSample>,
    pub prev_disks: HashMap<String, DiskRawSample>,
    pub prev_nets: HashMap<String, NetRawSample>,
    pub last_sample: Option<Instant>,
}

impl Default for ProcfsState {
    fn default() -> Self {
        Self::new()
    }
}

impl ProcfsState {
    pub fn new() -> Self {
        let hostname = fs::read_to_string("/proc/sys/kernel/hostname")
            .unwrap_or_else(|_| "archlinux".to_string())
            .trim()
            .to_string();
        let kernel = fs::read_to_string("/proc/sys/kernel/osrelease")
            .unwrap_or_else(|_| "linux".to_string())
            .trim()
            .to_string();
        let cpu_model = read_cpu_model();
        let clk_tck = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as f64;
        let page_size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(4096) as u64;
        let uid_map = parse_passwd_uids();

        Self {
            hostname,
            kernel,
            cpu_model,
            clk_tck,
            page_size,
            uid_map,
            prev_cpu_total: None,
            prev_cpu_cores: Vec::new(),
            prev_procs: HashMap::new(),
            prev_disks: HashMap::new(),
            prev_nets: HashMap::new(),
            last_sample: None,
        }
    }

    pub fn collect_cpu(&mut self, package_temp_c: Option<f32>) -> (CpuSnapshot, u64) {
        let raw = fs::read_to_string("/proc/stat").unwrap_or_default();
        let mut cur_total = CpuRawTimes::default();
        let mut cur_cores = Vec::new();

        for line in raw.lines() {
            if let Some(rest) = line.strip_prefix("cpu ") {
                cur_total = parse_cpu_line(rest);
            } else if line.starts_with("cpu") {
                if let Some((_, rest)) = line.split_once(' ') {
                    cur_cores.push(parse_cpu_line(rest));
                }
            }
        }

        let mut total_delta_ticks = 1_u64;
        let (total_pct, user_pct, sys_pct, iowait_pct) = if let Some(prev) = self.prev_cpu_total {
            let dt = cur_total.total().saturating_sub(prev.total()).max(1);
            total_delta_ticks = dt;
            let busy = cur_total.busy().saturating_sub(prev.busy()) as f32;
            let user = (cur_total.user + cur_total.nice)
                .saturating_sub(prev.user + prev.nice) as f32;
            let sys = (cur_total.system + cur_total.irq + cur_total.softirq)
                .saturating_sub(prev.system + prev.irq + prev.softirq) as f32;
            let iow = cur_total.iowait.saturating_sub(prev.iowait) as f32;
            let dtf = dt as f32;
            (
                (busy / dtf * 100.0).clamp(0.0, 100.0),
                (user / dtf * 100.0).clamp(0.0, 100.0),
                (sys / dtf * 100.0).clamp(0.0, 100.0),
                (iow / dtf * 100.0).clamp(0.0, 100.0),
            )
        } else {
            (0.0, 0.0, 0.0, 0.0)
        };

        let mut core_pcts = Vec::with_capacity(cur_cores.len());
        for (i, c) in cur_cores.iter().enumerate() {
            let pct = if let Some(prev) = self.prev_cpu_cores.get(i) {
                let dt = c.total().saturating_sub(prev.total()).max(1) as f32;
                let busy = c.busy().saturating_sub(prev.busy()) as f32;
                (busy / dt * 100.0).clamp(0.0, 100.0)
            } else {
                0.0
            };
            core_pcts.push(pct);
        }

        self.prev_cpu_total = Some(cur_total);
        self.prev_cpu_cores = cur_cores;

        let core_freqs_mhz = read_core_freqs(core_pcts.len());
        let avg_freq_mhz = if core_freqs_mhz.is_empty() {
            0
        } else {
            (core_freqs_mhz.iter().map(|&f| f as u64).sum::<u64>() / core_freqs_mhz.len() as u64)
                as u32
        };

        let load_avg = read_loadavg();
        let uptime_secs = read_uptime();

        (
            CpuSnapshot {
                model_name: self.cpu_model.clone(),
                total_pct,
                user_pct,
                sys_pct,
                iowait_pct,
                core_pcts,
                core_freqs_mhz,
                avg_freq_mhz,
                load_avg,
                package_temp_c,
                uptime_secs,
                total_tasks: 0,
                running_tasks: 0,
            },
            total_delta_ticks,
        )
    }

    pub fn collect_mem(&self) -> MemSnapshot {
        let raw = fs::read_to_string("/proc/meminfo").unwrap_or_default();
        let mut kv: HashMap<&str, u64> = HashMap::new();
        for line in raw.lines() {
            if let Some((k, rest)) = line.split_once(':') {
                if let Some(num_str) = rest.split_whitespace().next() {
                    if let Ok(kb) = num_str.parse::<u64>() {
                        kv.insert(k.trim(), kb * 1024);
                    }
                }
            }
        }

        let total = *kv.get("MemTotal").unwrap_or(&0);
        let free = *kv.get("MemFree").unwrap_or(&0);
        let available = *kv.get("MemAvailable").unwrap_or(&free);
        let buffers = *kv.get("Buffers").unwrap_or(&0);
        let cached = *kv.get("Cached").unwrap_or(&0) + *kv.get("SReclaimable").unwrap_or(&0);
        let used = total.saturating_sub(available);
        let swap_total = *kv.get("SwapTotal").unwrap_or(&0);
        let swap_free = *kv.get("SwapFree").unwrap_or(&0);
        let swap_used = swap_total.saturating_sub(swap_free);
        let zram_used = read_zram_used();

        MemSnapshot {
            total_bytes: total,
            used_bytes: used,
            available_bytes: available,
            free_bytes: free,
            cached_bytes: cached,
            buffers_bytes: buffers,
            swap_total_bytes: swap_total,
            swap_used_bytes: swap_used,
            zram_used_bytes: zram_used,
        }
    }

    pub fn collect_processes(
        &mut self,
        mem_total_bytes: u64,
        dt_secs: f64,
        num_cores: usize,
        total_cpu_delta_ticks: u64,
    ) -> (Vec<ProcessInfo>, usize, usize) {
        let mut procs = Vec::with_capacity(384);
        let mut next_prev = HashMap::with_capacity(384);
        let mut running_count = 0usize;

        let Ok(entries) = fs::read_dir("/proc") else {
            return (procs, 0, 0);
        };

        let cores_f = num_cores.max(1) as f64;
        let cpu_denom = (total_cpu_delta_ticks.max(1) as f64) / cores_f;

        for entry in entries.flatten() {
            let fname = entry.file_name();
            let Some(s) = fname.to_str() else { continue };
            let Ok(pid) = s.parse::<i32>() else { continue };

            let base = entry.path();
            let Ok(stat_str) = fs::read_to_string(base.join("stat")) else {
                continue;
            };
            let Some((name, after_comm)) = parse_proc_stat_name(&stat_str) else {
                continue;
            };
            let fields: Vec<&str> = after_comm.split_whitespace().collect();
            if fields.len() < 22 {
                continue;
            }

            let state_char = fields[0].chars().next().unwrap_or('?');
            let state = ProcessState::from_char(state_char);
            if state == ProcessState::Running {
                running_count += 1;
            }
            let ppid = fields[1].parse::<i32>().unwrap_or(0);
            let utime = fields[11].parse::<u64>().unwrap_or(0);
            let stime = fields[12].parse::<u64>().unwrap_or(0);
            let nice = fields[16].parse::<i32>().unwrap_or(0);
            let threads = fields[17].parse::<u32>().unwrap_or(1);
            let rss_pages = fields[21].parse::<u64>().unwrap_or(0);
            let mem_rss_bytes = rss_pages.saturating_mul(self.page_size);
            let mem_pct = if mem_total_bytes > 0 {
                (mem_rss_bytes as f64 / mem_total_bytes as f64 * 100.0) as f32
            } else {
                0.0
            };

            let cpu_ticks = utime.saturating_add(stime);
            let cpu_time_secs = cpu_ticks as f64 / self.clk_tck;

            let (read_bytes, write_bytes) = read_proc_io(&base);
            let (cpu_pct, disk_read_bps, disk_write_bps) =
                if let Some(prev) = self.prev_procs.get(&pid) {
                    let d_ticks = cpu_ticks.saturating_sub(prev.cpu_ticks) as f64;
                    let pct = ((d_ticks / cpu_denom) * 100.0) as f32;
                    let r_bps = if dt_secs > 0.05 {
                        read_bytes.saturating_sub(prev.read_bytes) as f64 / dt_secs
                    } else {
                        0.0
                    };
                    let w_bps = if dt_secs > 0.05 {
                        write_bytes.saturating_sub(prev.write_bytes) as f64 / dt_secs
                    } else {
                        0.0
                    };
                    (pct.clamp(0.0, 100.0 * cores_f as f32), r_bps, w_bps)
                } else {
                    (0.0, 0.0, 0.0)
                };

            next_prev.insert(
                pid,
                ProcRawSample {
                    cpu_ticks,
                    read_bytes,
                    write_bytes,
                },
            );

            let uid = read_proc_uid(&base);
            let user = self
                .uid_map
                .get(&uid)
                .cloned()
                .unwrap_or_else(|| uid.to_string());

            let cmdline = read_proc_cmdline(&base, &name);

            procs.push(ProcessInfo {
                pid,
                ppid,
                name,
                cmdline,
                user,
                uid,
                state,
                cpu_pct,
                mem_rss_bytes,
                mem_pct,
                disk_read_bps,
                disk_write_bps,
                threads,
                nice,
                cpu_time_secs,
            });
        }

        self.prev_procs = next_prev;
        let total_tasks = procs.len();
        (procs, total_tasks, running_count)
    }

    pub fn collect_disks(&mut self, dt_secs: f64) -> (Vec<DiskDevice>, f64, f64) {
        let raw = fs::read_to_string("/proc/diskstats").unwrap_or_default();
        let mut out = Vec::new();
        let mut next_prev = HashMap::new();
        let mut total_r = 0.0;
        let mut total_w = 0.0;

        for line in raw.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 14 {
                continue;
            }
            let name = parts[2];
            if !is_physical_block_device(name) {
                continue;
            }
            let sample = DiskRawSample {
                reads_completed: parts[3].parse().unwrap_or(0),
                sectors_read: parts[5].parse().unwrap_or(0),
                writes_completed: parts[7].parse().unwrap_or(0),
                sectors_written: parts[9].parse().unwrap_or(0),
                io_ms: parts[12].parse().unwrap_or(0),
            };

            let (r_bps, w_bps, r_iops, w_iops, busy) = if let Some(prev) = self.prev_disks.get(name)
            {
                if dt_secs > 0.05 {
                    let dr = sample.sectors_read.saturating_sub(prev.sectors_read) as f64 * 512.0;
                    let dw =
                        sample.sectors_written.saturating_sub(prev.sectors_written) as f64 * 512.0;
                    let ri = sample
                        .reads_completed
                        .saturating_sub(prev.reads_completed) as f64
                        / dt_secs;
                    let wi = sample
                        .writes_completed
                        .saturating_sub(prev.writes_completed) as f64
                        / dt_secs;
                    let dio = sample.io_ms.saturating_sub(prev.io_ms) as f64;
                    let busy_pct = (dio / (dt_secs * 1000.0) * 100.0).clamp(0.0, 100.0) as f32;
                    (dr / dt_secs, dw / dt_secs, ri, wi, busy_pct)
                } else {
                    (0.0, 0.0, 0.0, 0.0, 0.0)
                }
            } else {
                (0.0, 0.0, 0.0, 0.0, 0.0)
            };

            total_r += r_bps;
            total_w += w_bps;
            next_prev.insert(name.to_string(), sample);
            out.push(DiskDevice {
                name: name.to_string(),
                read_bytes_per_sec: r_bps,
                write_bytes_per_sec: w_bps,
                read_iops: r_iops,
                write_iops: w_iops,
                busy_pct: busy,
            });
        }

        self.prev_disks = next_prev;
        (out, total_r, total_w)
    }

    pub fn collect_mounts(&self) -> Vec<MountInfo> {
        let raw = fs::read_to_string("/proc/mounts").unwrap_or_default();
        let mut mounts = Vec::new();
        let mut seen_mounts = std::collections::HashSet::new();

        for line in raw.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 3 {
                continue;
            }
            let dev = parts[0];
            let mp = parts[1].replace("\\040", " ");
            let fstype = parts[2];

            if !dev.starts_with("/dev/") || !seen_mounts.insert(mp.clone()) {
                continue;
            }
            if matches!(fstype, "squashfs" | "tmpfs" | "devtmpfs" | "overlay") {
                continue;
            }

            if let Some((total, avail)) = statvfs_bytes(&mp) {
                if total == 0 {
                    continue;
                }
                let used = total.saturating_sub(avail);
                mounts.push(MountInfo {
                    device: dev.to_string(),
                    mountpoint: mp,
                    fs_type: fstype.to_string(),
                    total_bytes: total,
                    used_bytes: used,
                    avail_bytes: avail,
                });
            }
        }
        mounts.sort_by(|a, b| a.mountpoint.cmp(&b.mountpoint));
        mounts
    }

    pub fn collect_network(&mut self, dt_secs: f64) -> (Vec<NetInterface>, f64, f64) {
        let raw = fs::read_to_string("/proc/net/dev").unwrap_or_default();
        let ipv4_map = read_ipv4_addrs();
        let mut out = Vec::new();
        let mut next_prev = HashMap::new();
        let mut total_rx = 0.0;
        let mut total_tx = 0.0;

        for line in raw.lines().skip(2) {
            let Some((iface_raw, rest)) = line.split_once(':') else {
                continue;
            };
            let name = iface_raw.trim();
            if name == "lo" {
                continue;
            }
            let cols: Vec<&str> = rest.split_whitespace().collect();
            if cols.len() < 10 {
                continue;
            }
            let rx_bytes: u64 = cols[0].parse().unwrap_or(0);
            let tx_bytes: u64 = cols[8].parse().unwrap_or(0);

            let (rx_bps, tx_bps) = if let Some(prev) = self.prev_nets.get(name) {
                if dt_secs > 0.05 {
                    (
                        rx_bytes.saturating_sub(prev.rx_bytes) as f64 / dt_secs,
                        tx_bytes.saturating_sub(prev.tx_bytes) as f64 / dt_secs,
                    )
                } else {
                    (0.0, 0.0)
                }
            } else {
                (0.0, 0.0)
            };

            let operstate = fs::read_to_string(format!("/sys/class/net/{name}/operstate"))
                .unwrap_or_default();
            let is_up = operstate.trim().eq_ignore_ascii_case("up")
                || ipv4_map.contains_key(name)
                || rx_bps > 0.0
                || tx_bps > 0.0;

            total_rx += rx_bps;
            total_tx += tx_bps;
            next_prev.insert(name.to_string(), NetRawSample { rx_bytes, tx_bytes });

            out.push(NetInterface {
                name: name.to_string(),
                rx_bytes_per_sec: rx_bps,
                tx_bytes_per_sec: tx_bps,
                rx_total_bytes: rx_bytes,
                tx_total_bytes: tx_bytes,
                is_up,
                ipv4: ipv4_map.get(name).cloned(),
            });
        }

        self.prev_nets = next_prev;
        out.sort_by(|a, b| b.is_up.cmp(&a.is_up).then_with(|| a.name.cmp(&b.name)));
        (out, total_rx, total_tx)
    }

    pub fn collect_sockets(&self, procs: &[ProcessInfo]) -> Vec<NetSocket> {
        let inode_map = build_socket_inode_map(procs);
        let mut sockets = Vec::new();
        parse_proc_net_table("/proc/net/tcp", SocketProto::Tcp, &inode_map, &mut sockets);
        parse_proc_net_table(
            "/proc/net/tcp6",
            SocketProto::Tcp6,
            &inode_map,
            &mut sockets,
        );
        parse_proc_net_table("/proc/net/udp", SocketProto::Udp, &inode_map, &mut sockets);
        parse_proc_net_table(
            "/proc/net/udp6",
            SocketProto::Udp6,
            &inode_map,
            &mut sockets,
        );
        sockets.sort_by(|a, b| {
            let a_listen = a.state == "LISTEN";
            let b_listen = b.state == "LISTEN";
            b_listen
                .cmp(&a_listen)
                .then_with(|| a.proto.label().cmp(b.proto.label()))
                .then_with(|| a.local_addr.cmp(&b.local_addr))
        });
        sockets
    }

    pub fn collect_battery(&self) -> BatteryInfo {
        let power_profile = fs::read_to_string("/sys/firmware/acpi/platform_profile")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let Ok(entries) = fs::read_dir("/sys/class/power_supply") else {
            return BatteryInfo {
                present: false,
                power_profile,
                ..Default::default()
            };
        };

        for entry in entries.flatten() {
            let p = entry.path();
            let kind = fs::read_to_string(p.join("type")).unwrap_or_default();
            if kind.trim() != "Battery" {
                continue;
            }
            let pct = fs::read_to_string(p.join("capacity"))
                .ok()
                .and_then(|s| s.trim().parse::<u8>().ok())
                .unwrap_or(0);
            let status = fs::read_to_string(p.join("status"))
                .unwrap_or_else(|_| "Unknown".to_string())
                .trim()
                .to_string();
            let power_w = fs::read_to_string(p.join("power_now"))
                .ok()
                .and_then(|s| s.trim().parse::<u64>().ok())
                .map(|uw| uw as f32 / 1_000_000.0);

            return BatteryInfo {
                present: true,
                pct,
                status,
                power_w,
                power_profile,
            };
        }

        BatteryInfo {
            present: false,
            power_profile,
            ..Default::default()
        }
    }
}

/// Deep on-demand inspection of a single process (open FDs, sockets, env vars, affinity, memory).
pub fn inspect_process(pid: i32, all_sockets: &[NetSocket]) -> Option<ProcessDetail> {
    let base = Path::new("/proc").join(pid.to_string());
    if !base.exists() {
        return None;
    }

    let status_raw = fs::read_to_string(base.join("status")).ok()?;
    let mut name = String::new();
    let mut ppid = 0;
    let mut threads = 1;
    let mut uid = 0u32;
    let mut vm_size = 0u64;
    let mut vm_rss = 0u64;
    let mut vm_swap = 0u64;

    for line in status_raw.lines() {
        if let Some((k, v)) = line.split_once(':') {
            let v = v.trim();
            match k {
                "Name" => name = v.to_string(),
                "PPid" => ppid = v.parse().unwrap_or(0),
                "Threads" => threads = v.parse().unwrap_or(1),
                "Uid" => uid = v.split_whitespace().next().and_then(|s| s.parse().ok()).unwrap_or(0),
                "VmSize" => vm_size = parse_kb_field(v),
                "VmRSS" => vm_rss = parse_kb_field(v),
                "VmSwap" => vm_swap = parse_kb_field(v),
                _ => {}
            }
        }
    }

    let uid_map = parse_passwd_uids();
    let user = uid_map.get(&uid).cloned().unwrap_or_else(|| uid.to_string());
    let cmdline = read_proc_cmdline(&base, &name);
    let exe_path = fs::read_link(base.join("exe"))
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "(permission denied / kernel)".to_string());
    let cwd = fs::read_link(base.join("cwd"))
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "-".to_string());

    let nice = unsafe {
        *libc::__errno_location() = 0;
        let n = libc::getpriority(libc::PRIO_PROCESS, pid as libc::id_t);
        if *libc::__errno_location() == 0 { n } else { 0 }
    };

    let affinity_cores = crate::control::get_cpu_affinity(pid).unwrap_or_default();

    let mut open_files = Vec::new();
    if let Ok(fds) = fs::read_dir(base.join("fd")) {
        for entry in fds.flatten().take(96) {
            if let Some(fd_num) = entry.file_name().to_str().and_then(|s| s.parse::<i32>().ok()) {
                let target = fs::read_link(entry.path())
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|_| "?".to_string());
                open_files.push((fd_num, target));
            }
        }
    }
    open_files.sort_by_key(|(fd, _)| *fd);

    let mut env_vars = Vec::new();
    if let Ok(bytes) = fs::read(base.join("environ")) {
        for chunk in bytes.split(|&b| b == 0).take(64) {
            if chunk.is_empty() {
                continue;
            }
            let s = String::from_utf8_lossy(chunk);
            if let Some((k, v)) = s.split_once('=') {
                env_vars.push((k.to_string(), v.to_string()));
            }
        }
    }

    let sockets: Vec<NetSocket> = all_sockets
        .iter()
        .filter(|s| s.pid == Some(pid))
        .cloned()
        .collect();

    Some(ProcessDetail {
        pid,
        ppid,
        name,
        cmdline,
        exe_path,
        cwd,
        user,
        threads,
        nice,
        affinity_cores,
        open_files,
        sockets,
        env_vars,
        vm_size_bytes: vm_size,
        vm_rss_bytes: vm_rss,
        vm_swap_bytes: vm_swap,
    })
}

fn parse_kb_field(v: &str) -> u64 {
    v.split_whitespace()
        .next()
        .and_then(|n| n.parse::<u64>().ok())
        .unwrap_or(0)
        * 1024
}

fn parse_cpu_line(rest: &str) -> CpuRawTimes {
    let mut it = rest.split_whitespace().map(|s| s.parse::<u64>().unwrap_or(0));
    CpuRawTimes {
        user: it.next().unwrap_or(0),
        nice: it.next().unwrap_or(0),
        system: it.next().unwrap_or(0),
        idle: it.next().unwrap_or(0),
        iowait: it.next().unwrap_or(0),
        irq: it.next().unwrap_or(0),
        softirq: it.next().unwrap_or(0),
        steal: it.next().unwrap_or(0),
    }
}

fn read_cpu_model() -> String {
    let raw = fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    for line in raw.lines() {
        if let Some(val) = line.strip_prefix("model name") {
            if let Some((_, m)) = val.split_once(':') {
                return m.trim().to_string();
            }
        }
    }
    "Linux CPU".to_string()
}

fn read_core_freqs(count: usize) -> Vec<u32> {
    let mut freqs = Vec::with_capacity(count);
    for i in 0..count {
        let p = format!("/sys/devices/system/cpu/cpu{i}/cpufreq/scaling_cur_freq");
        let khz = fs::read_to_string(p)
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0);
        freqs.push(khz / 1000);
    }
    freqs
}

fn read_loadavg() -> [f32; 3] {
    let raw = fs::read_to_string("/proc/loadavg").unwrap_or_default();
    let mut it = raw.split_whitespace().map(|s| s.parse::<f32>().unwrap_or(0.0));
    [
        it.next().unwrap_or(0.0),
        it.next().unwrap_or(0.0),
        it.next().unwrap_or(0.0),
    ]
}

fn read_uptime() -> u64 {
    fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| s.split_whitespace().next()?.parse::<f64>().ok())
        .unwrap_or(0.0) as u64
}

fn read_zram_used() -> u64 {
    fs::read_to_string("/sys/block/zram0/mm_stat")
        .ok()
        .and_then(|s| s.split_whitespace().nth(2)?.parse::<u64>().ok())
        .unwrap_or(0)
}

fn parse_passwd_uids() -> HashMap<u32, String> {
    let mut map = HashMap::new();
    if let Ok(raw) = fs::read_to_string("/etc/passwd") {
        for line in raw.lines() {
            let parts: Vec<&str> = line.split(':').collect();
            if parts.len() >= 3 {
                if let Ok(uid) = parts[2].parse::<u32>() {
                    map.insert(uid, parts[0].to_string());
                }
            }
        }
    }
    map
}

fn parse_proc_stat_name(stat: &str) -> Option<(String, &str)> {
    let open = stat.find('(')?;
    let close = stat.rfind(')')?;
    if close <= open {
        return None;
    }
    let name = stat[open + 1..close].to_string();
    let rest = stat.get(close + 2..)?;
    Some((name, rest))
}

fn read_proc_io(base: &Path) -> (u64, u64) {
    let Ok(raw) = fs::read_to_string(base.join("io")) else {
        return (0, 0);
    };
    let mut r = 0;
    let mut w = 0;
    for line in raw.lines() {
        if let Some(v) = line.strip_prefix("read_bytes:") {
            r = v.trim().parse().unwrap_or(0);
        } else if let Some(v) = line.strip_prefix("write_bytes:") {
            w = v.trim().parse().unwrap_or(0);
        }
    }
    (r, w)
}

fn read_proc_uid(base: &Path) -> u32 {
    let Ok(raw) = fs::read_to_string(base.join("status")) else {
        return 0;
    };
    for line in raw.lines() {
        if let Some(v) = line.strip_prefix("Uid:") {
            return v
                .split_whitespace()
                .next()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
        }
    }
    0
}

fn read_proc_cmdline(base: &Path, fallback_name: &str) -> String {
    match fs::read(base.join("cmdline")) {
        Ok(bytes) if !bytes.is_empty() => {
            let parts: Vec<String> = bytes
                .split(|&b| b == 0)
                .filter(|c| !c.is_empty())
                .map(|c| String::from_utf8_lossy(c).into_owned())
                .collect();
            if parts.is_empty() {
                format!("[{fallback_name}]")
            } else {
                parts.join(" ")
            }
        }
        _ => format!("[{fallback_name}]"),
    }
}

fn is_physical_block_device(name: &str) -> bool {
    if name.starts_with("nvme") {
        // nvme0n1 is a disk; nvme0n1p1 is a partition
        return !name.contains('p') || name.ends_with("n1");
    }
    if (name.starts_with("sd") || name.starts_with("vd") || name.starts_with("hd"))
        && name.len() == 3
    {
        return true;
    }
    if name.starts_with("mmcblk") && !name.contains('p') {
        return true;
    }
    false
}

fn statvfs_bytes(path: &str) -> Option<(u64, u64)> {
    let cpath = CString::new(path).ok()?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(cpath.as_ptr(), &mut st) };
    if rc != 0 {
        return None;
    }
    let frsize = st.f_frsize as u64;
    Some((
        (st.f_blocks as u64).saturating_mul(frsize),
        (st.f_bavail as u64).saturating_mul(frsize),
    ))
}

fn read_ipv4_addrs() -> HashMap<String, String> {
    let mut map = HashMap::new();
    unsafe {
        let mut ifap: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut ifap) != 0 {
            return map;
        }
        let mut cur = ifap;
        while !cur.is_null() {
            let ifa = &*cur;
            if !ifa.ifa_name.is_null() && !ifa.ifa_addr.is_null() {
                if (*ifa.ifa_addr).sa_family as i32 == libc::AF_INET {
                    let name = std::ffi::CStr::from_ptr(ifa.ifa_name)
                        .to_string_lossy()
                        .into_owned();
                    let sin = &*(ifa.ifa_addr as *const libc::sockaddr_in);
                    let ip = Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr));
                    map.insert(name, ip.to_string());
                }
            }
            cur = ifa.ifa_next;
        }
        libc::freeifaddrs(ifap);
    }
    map
}

fn build_socket_inode_map(procs: &[ProcessInfo]) -> HashMap<u64, (i32, String)> {
    let mut map = HashMap::new();
    for p in procs {
        let fd_dir = format!("/proc/{}/fd", p.pid);
        let Ok(entries) = fs::read_dir(fd_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if let Ok(target) = fs::read_link(entry.path()) {
                if let Some(s) = target.to_str() {
                    if let Some(rest) = s.strip_prefix("socket:[") {
                        if let Some(num) = rest.strip_suffix(']') {
                            if let Ok(inode) = num.parse::<u64>() {
                                map.insert(inode, (p.pid, p.name.clone()));
                            }
                        }
                    }
                }
            }
        }
    }
    map
}

fn parse_proc_net_table(
    path: &str,
    proto: SocketProto,
    inode_map: &HashMap<u64, (i32, String)>,
    out: &mut Vec<NetSocket>,
) {
    let Ok(raw) = fs::read_to_string(path) else {
        return;
    };
    let is_v6 = matches!(proto, SocketProto::Tcp6 | SocketProto::Udp6);

    for line in raw.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 10 {
            continue;
        }
        let local_addr = parse_hex_addr(cols[1], is_v6);
        let remote_addr = parse_hex_addr(cols[2], is_v6);
        let state = tcp_state_name(cols[3], matches!(proto, SocketProto::Udp | SocketProto::Udp6));
        let inode: u64 = cols[9].parse().unwrap_or(0);
        let (pid, process_name) = inode_map
            .get(&inode)
            .map(|(p, n)| (Some(*p), n.clone()))
            .unwrap_or((None, "-".to_string()));

        out.push(NetSocket {
            proto,
            local_addr,
            remote_addr,
            state,
            pid,
            process_name,
            inode,
        });
    }
}

fn parse_hex_addr(hex: &str, is_v6: bool) -> String {
    let Some((ip_hex, port_hex)) = hex.split_once(':') else {
        return hex.to_string();
    };
    let port = u16::from_str_radix(port_hex, 16).unwrap_or(0);
    if !is_v6 {
        let ip_u32 = u32::from_str_radix(ip_hex, 16).unwrap_or(0);
        let ip = Ipv4Addr::from(ip_u32.swap_bytes());
        format!("{ip}:{port}")
    } else if ip_hex.len() == 32 {
        let mut bytes = [0u8; 16];
        for i in 0..4 {
            let word = u32::from_str_radix(&ip_hex[i * 8..(i + 1) * 8], 16).unwrap_or(0);
            let b = word.to_le_bytes();
            bytes[i * 4..i * 4 + 4].copy_from_slice(&b);
        }
        let ip = Ipv6Addr::from(bytes);
        format!("[{ip}]:{port}")
    } else {
        format!("{ip_hex}:{port}")
    }
}

fn tcp_state_name(code: &str, is_udp: bool) -> String {
    if is_udp {
        return match code {
            "01" => "ESTABLISHED",
            "07" => "LISTEN",
            _ => "OPEN",
        }
        .to_string();
    }
    match code {
        "01" => "ESTABLISHED",
        "02" => "SYN_SENT",
        "03" => "SYN_RECV",
        "04" => "FIN_WAIT1",
        "05" => "FIN_WAIT2",
        "06" => "TIME_WAIT",
        "07" => "CLOSE",
        "08" => "CLOSE_WAIT",
        "09" => "LAST_ACK",
        "0A" => "LISTEN",
        "0B" => "CLOSING",
        _ => "UNKNOWN",
    }
    .to_string()
}
