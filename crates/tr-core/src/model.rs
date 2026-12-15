//! Core telemetry and system control data structures for TaskRust-X01.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CpuSnapshot {
    pub model_name: String,
    pub total_pct: f32,
    pub user_pct: f32,
    pub sys_pct: f32,
    pub iowait_pct: f32,
    pub core_pcts: Vec<f32>,
    pub core_freqs_mhz: Vec<u32>,
    pub avg_freq_mhz: u32,
    pub load_avg: [f32; 3],
    pub package_temp_c: Option<f32>,
    pub uptime_secs: u64,
    pub total_tasks: usize,
    pub running_tasks: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MemSnapshot {
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub available_bytes: u64,
    pub free_bytes: u64,
    pub cached_bytes: u64,
    pub buffers_bytes: u64,
    pub swap_total_bytes: u64,
    pub swap_used_bytes: u64,
    pub zram_used_bytes: u64,
}

impl MemSnapshot {
    pub fn used_pct(&self) -> f32 {
        if self.total_bytes == 0 {
            0.0
        } else {
            (self.used_bytes as f64 / self.total_bytes as f64 * 100.0) as f32
        }
    }

    pub fn swap_pct(&self) -> f32 {
        if self.swap_total_bytes == 0 {
            0.0
        } else {
            (self.swap_used_bytes as f64 / self.swap_total_bytes as f64 * 100.0) as f32
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GpuVendor {
    Nvidia,
    Intel,
    Amd,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuSnapshot {
    pub index: u32,
    pub name: String,
    pub vendor: GpuVendor,
    pub util_pct: f32,
    pub mem_util_pct: f32,
    pub vram_used_bytes: u64,
    pub vram_total_bytes: u64,
    pub temp_c: Option<f32>,
    pub power_w: Option<f32>,
    pub power_limit_w: Option<f32>,
    pub clock_mhz: Option<u32>,
    pub mem_clock_mhz: Option<u32>,
    pub fan_pct: Option<u32>,
    pub pstate: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SensorKind {
    Temperature,
    FanRpm,
    PowerWatt,
    Voltage,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SensorReading {
    pub chip: String,
    pub label: String,
    pub kind: SensorKind,
    pub value: f32,
    pub max_value: Option<f32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DiskDevice {
    pub name: String,
    pub read_bytes_per_sec: f64,
    pub write_bytes_per_sec: f64,
    pub read_iops: f64,
    pub write_iops: f64,
    pub busy_pct: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MountInfo {
    pub device: String,
    pub mountpoint: String,
    pub fs_type: String,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub avail_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LargestFileEntry {
    pub path: String,
    pub name: String,
    pub parent: String,
    pub size_bytes: u64,
}

impl MountInfo {
    pub fn used_pct(&self) -> f32 {
        if self.total_bytes == 0 {
            0.0
        } else {
            (self.used_bytes as f64 / self.total_bytes as f64 * 100.0) as f32
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NetInterface {
    pub name: String,
    pub rx_bytes_per_sec: f64,
    pub tx_bytes_per_sec: f64,
    pub rx_total_bytes: u64,
    pub tx_total_bytes: u64,
    pub is_up: bool,
    pub ipv4: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SocketProto {
    Tcp,
    Tcp6,
    Udp,
    Udp6,
}

impl SocketProto {
    pub fn label(self) -> &'static str {
        match self {
            Self::Tcp => "TCP",
            Self::Tcp6 => "TCP6",
            Self::Udp => "UDP",
            Self::Udp6 => "UDP6",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetSocket {
    pub proto: SocketProto,
    pub local_addr: String,
    pub remote_addr: String,
    pub state: String,
    pub pid: Option<i32>,
    pub process_name: String,
    pub inode: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProcessState {
    Running,
    Sleeping,
    DiskSleep,
    Stopped,
    Zombie,
    Idle,
    Unknown,
}

impl ProcessState {
    pub fn from_char(c: char) -> Self {
        match c {
            'R' => Self::Running,
            'S' => Self::Sleeping,
            'D' => Self::DiskSleep,
            'T' | 't' => Self::Stopped,
            'Z' => Self::Zombie,
            'I' => Self::Idle,
            _ => Self::Unknown,
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Running => "RUN",
            Self::Sleeping => "SLP",
            Self::DiskSleep => "DSK",
            Self::Stopped => "STP",
            Self::Zombie => "ZMB",
            Self::Idle => "IDL",
            Self::Unknown => "UNK",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessInfo {
    pub pid: i32,
    pub ppid: i32,
    pub name: String,
    pub cmdline: String,
    pub user: String,
    pub uid: u32,
    pub state: ProcessState,
    pub cpu_pct: f32,
    pub mem_rss_bytes: u64,
    pub mem_pct: f32,
    pub disk_read_bps: f64,
    pub disk_write_bps: f64,
    pub threads: u32,
    pub nice: i32,
    pub cpu_time_secs: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProcessDetail {
    pub pid: i32,
    pub ppid: i32,
    pub name: String,
    pub cmdline: String,
    pub exe_path: String,
    pub cwd: String,
    pub user: String,
    pub threads: u32,
    pub nice: i32,
    pub affinity_cores: Vec<usize>,
    pub open_files: Vec<(i32, String)>,
    pub sockets: Vec<NetSocket>,
    pub env_vars: Vec<(String, String)>,
    pub vm_size_bytes: u64,
    pub vm_rss_bytes: u64,
    pub vm_swap_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SystemdScope {
    System,
    User,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemdUnit {
    pub name: String,
    pub load_state: String,
    pub active_state: String,
    pub sub_state: String,
    pub description: String,
    pub scope: SystemdScope,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BatteryInfo {
    pub present: bool,
    pub pct: u8,
    pub status: String,
    pub power_w: Option<f32>,
    pub power_profile: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SystemSnapshot {
    pub hostname: String,
    pub kernel: String,
    pub cpu: CpuSnapshot,
    pub mem: MemSnapshot,
    pub gpus: Vec<GpuSnapshot>,
    pub sensors: Vec<SensorReading>,
    pub disks: Vec<DiskDevice>,
    pub mounts: Vec<MountInfo>,
    pub net_interfaces: Vec<NetInterface>,
    pub net_sockets: Vec<NetSocket>,
    pub processes: Vec<ProcessInfo>,
    pub battery: BatteryInfo,
    pub total_disk_read_bps: f64,
    pub total_disk_write_bps: f64,
    pub total_net_rx_bps: f64,
    pub total_net_tx_bps: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SerpantinumTheme {
    pub preset: String,
    pub dark: bool,
    pub window_opacity: u8,
    pub element_opacity: u8,
    pub border_radius: u8,
    pub font_family: String,
    pub base: u32,
    pub mantle: u32,
    pub crust: u32,
    pub surface0: u32,
    pub surface1: u32,
    pub surface2: u32,
    pub overlay0: u32,
    pub overlay1: u32,
    pub text: u32,
    pub subtext0: u32,
    pub subtext1: u32,
    pub accent: u32,
    pub mauve: u32,
    pub sapphire: u32,
    pub teal: u32,
    pub blue: u32,
    pub green: u32,
    pub yellow: u32,
    pub peach: u32,
    pub red: u32,
}

impl Default for SerpantinumTheme {
    fn default() -> Self {
        Self {
            preset: "Catppuccin Mocha".to_string(),
            dark: true,
            window_opacity: 94,
            element_opacity: 90,
            border_radius: 10,
            font_family: "JetBrains Mono".to_string(),
            base: 0x1E1E2E,
            mantle: 0x181825,
            crust: 0x11111B,
            surface0: 0x313244,
            surface1: 0x45475A,
            surface2: 0x585B70,
            overlay0: 0x6C7086,
            overlay1: 0x7F849C,
            text: 0xCDD6F4,
            subtext0: 0xA6ADC8,
            subtext1: 0xBAC2DE,
            accent: 0xCBA6F7,
            mauve: 0xCBA6F7,
            sapphire: 0x74C7EC,
            teal: 0x94E2D5,
            blue: 0x89B4FA,
            green: 0xA6E3A1,
            yellow: 0xF9E2AF,
            peach: 0xFAB387,
            red: 0xF38BA8,
        }
    }
}
