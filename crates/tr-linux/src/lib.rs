pub mod collector;
pub mod control;
pub mod gpu_sensors;
pub mod procfs;
pub mod serpantinum;
pub mod storage_scan;
pub mod systemd;

pub use collector::{CollectorHandle, TelemetryCollector, spawn_collector};
pub use control::{ProcSignal, get_cpu_affinity, renice_process, send_signal, set_cpu_affinity};
pub use procfs::inspect_process;
pub use serpantinum::{SerpantinumWatch, read_serpantinum_theme, watch_serpantinum_theme};
pub use storage_scan::scan_largest_files;
pub use systemd::{SystemdAction, list_systemd_units, read_unit_logs, run_unit_action};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_linux_collector_reads_cpu_mem_processes() {
        let mut c = TelemetryCollector::new();
        std::thread::sleep(std::time::Duration::from_millis(80));
        let snap = c.collect();
        assert!(!snap.hostname.is_empty());
        assert!(!snap.cpu.core_pcts.is_empty());
        assert!(snap.mem.total_bytes > 0);
        assert!(!snap.processes.is_empty());
    }

    #[test]
    fn inspect_self_process_works() {
        let pid = std::process::id() as i32;
        let detail = inspect_process(pid, &[]).expect("inspect current process");
        assert_eq!(detail.pid, pid);
        assert!(!detail.affinity_cores.is_empty());
    }
}
