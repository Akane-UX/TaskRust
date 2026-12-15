//! Stateful background telemetry collector that decouples `/proc`, `/sys`, and NVML I/O from the GPUI thread.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, bounded};
use tr_core::SystemSnapshot;

use crate::gpu_sensors::{NvmlClient, poll_hwmon_sensors, poll_intel_igpu};
use crate::procfs::ProcfsState;

pub struct TelemetryCollector {
    procfs: ProcfsState,
    nvml: Option<NvmlClient>,
    tick_count: u64,
    cached_mounts: Vec<tr_core::MountInfo>,
    cached_sockets: Vec<tr_core::NetSocket>,
}

impl Default for TelemetryCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl TelemetryCollector {
    pub fn new() -> Self {
        let mut c = Self {
            procfs: ProcfsState::new(),
            nvml: NvmlClient::try_load(),
            tick_count: 0,
            cached_mounts: Vec::new(),
            cached_sockets: Vec::new(),
        };
        // Prime initial baseline so the first rendered snapshot has valid CPU deltas.
        let _ = c.collect();
        c
    }

    pub fn collect(&mut self) -> SystemSnapshot {
        let now = Instant::now();
        let dt_secs = self
            .procfs
            .last_sample
            .map(|prev| now.duration_since(prev).as_secs_f64())
            .unwrap_or(1.0)
            .max(0.05);
        self.procfs.last_sample = Some(now);

        let (sensors, cpu_pkg_temp) = poll_hwmon_sensors();
        let (mut cpu, cpu_delta_ticks) = self.procfs.collect_cpu(cpu_pkg_temp);
        let mem = self.procfs.collect_mem();

        let (processes, total_tasks, running_tasks) = self.procfs.collect_processes(
            mem.total_bytes,
            dt_secs,
            cpu.core_pcts.len().max(1),
            cpu_delta_ticks,
        );
        cpu.total_tasks = total_tasks;
        cpu.running_tasks = running_tasks;

        let mut gpus = self.nvml.as_ref().map(|n| n.poll()).unwrap_or_default();
        let intel_gpus = poll_intel_igpu(gpus.len() as u32);
        gpus.extend(intel_gpus);

        let (disks, total_disk_read_bps, total_disk_write_bps) = self.procfs.collect_disks(dt_secs);
        let (net_interfaces, total_net_rx_bps, total_net_tx_bps) =
            self.procfs.collect_network(dt_secs);

        // Refresh mounts & socket inode mapping every 2 ticks to keep CPU overhead ultra-low (< 1%).
        if self.tick_count % 2 == 0 {
            self.cached_mounts = self.procfs.collect_mounts();
            self.cached_sockets = self.procfs.collect_sockets(&processes);
        }
        self.tick_count = self.tick_count.wrapping_add(1);

        let battery = self.procfs.collect_battery();

        SystemSnapshot {
            hostname: self.procfs.hostname.clone(),
            kernel: self.procfs.kernel.clone(),
            cpu,
            mem,
            gpus,
            sensors,
            disks,
            mounts: self.cached_mounts.clone(),
            net_interfaces,
            net_sockets: self.cached_sockets.clone(),
            processes,
            battery,
            total_disk_read_bps,
            total_disk_write_bps,
            total_net_rx_bps,
            total_net_tx_bps,
        }
    }
}

pub struct CollectorHandle {
    pub rx: Receiver<Arc<SystemSnapshot>>,
    pub interval_ms: Arc<AtomicU64>,
    pub paused: Arc<AtomicBool>,
    pub stop: Arc<AtomicBool>,
}

impl Drop for CollectorHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub fn spawn_collector(initial_interval_ms: u64) -> CollectorHandle {
    let (tx, rx) = bounded::<Arc<SystemSnapshot>>(2);
    let interval_ms = Arc::new(AtomicU64::new(initial_interval_ms.clamp(250, 5000)));
    let paused = Arc::new(AtomicBool::new(false));
    let stop = Arc::new(AtomicBool::new(false));

    let iv = interval_ms.clone();
    let pz = paused.clone();
    let st = stop.clone();

    thread::Builder::new()
        .name("tr-collector".to_string())
        .spawn(move || {
            let mut collector = TelemetryCollector::new();
            // Short warm-up sleep so the first emitted snapshot already has non-zero CPU delta.
            thread::sleep(Duration::from_millis(120));
            let first = Arc::new(collector.collect());
            let _ = tx.try_send(first);

            while !st.load(Ordering::Relaxed) {
                let wait_ms = iv.load(Ordering::Relaxed).clamp(250, 5000);
                // Sleep in 50ms slices so interval/pause/stop changes feel instantaneous.
                let mut elapsed = 0u64;
                while elapsed < wait_ms && !st.load(Ordering::Relaxed) {
                    let step = (wait_ms - elapsed).min(50);
                    thread::sleep(Duration::from_millis(step));
                    elapsed += step;
                }
                if st.load(Ordering::Relaxed) {
                    break;
                }
                if pz.load(Ordering::Relaxed) {
                    continue;
                }
                let snap = Arc::new(collector.collect());
                let _ = tx.try_send(snap);
            }
        })
        .expect("spawn tr-collector thread");

    CollectorHandle {
        rx,
        interval_ms,
        paused,
        stop,
    }
}
