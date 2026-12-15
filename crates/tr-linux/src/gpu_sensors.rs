//! GPU telemetry (NVIDIA via dynamic NVML `libnvidia-ml.so.1` + Intel iGPU via `/sys/class/drm`)
//! and Linux `hwmon` temperature/fan/power sensors.

use std::ffi::{CStr, c_char, c_int, c_uint, c_void};
use std::fs;
use std::path::Path;

use tr_core::{GpuSnapshot, GpuVendor, SensorKind, SensorReading};

// Minimal NVML C ABI structs & function pointers loaded dynamically via libc::dlopen.
#[repr(C)]
#[derive(Default)]
struct NvmlUtilization {
    gpu: c_uint,
    memory: c_uint,
}

#[repr(C)]
#[derive(Default)]
struct NvmlMemory {
    total: u64,
    free: u64,
    used: u64,
}

type NvmlReturn = c_int;
type NvmlDevice = *mut c_void;

type FnInit = unsafe extern "C" fn() -> NvmlReturn;
type FnShutdown = unsafe extern "C" fn() -> NvmlReturn;
type FnGetCount = unsafe extern "C" fn(*mut c_uint) -> NvmlReturn;
type FnGetHandle = unsafe extern "C" fn(c_uint, *mut NvmlDevice) -> NvmlReturn;
type FnGetName = unsafe extern "C" fn(NvmlDevice, *mut c_char, c_uint) -> NvmlReturn;
type FnGetUtil = unsafe extern "C" fn(NvmlDevice, *mut NvmlUtilization) -> NvmlReturn;
type FnGetMem = unsafe extern "C" fn(NvmlDevice, *mut NvmlMemory) -> NvmlReturn;
type FnGetTemp = unsafe extern "C" fn(NvmlDevice, c_uint, *mut c_uint) -> NvmlReturn;
type FnGetPower = unsafe extern "C" fn(NvmlDevice, *mut c_uint) -> NvmlReturn;
type FnGetClock = unsafe extern "C" fn(NvmlDevice, c_uint, *mut c_uint) -> NvmlReturn;
type FnGetFan = unsafe extern "C" fn(NvmlDevice, *mut c_uint) -> NvmlReturn;
type FnGetPstate = unsafe extern "C" fn(NvmlDevice, *mut c_uint) -> NvmlReturn;

pub struct NvmlClient {
    lib: *mut c_void,
    shutdown: Option<FnShutdown>,
    get_count: FnGetCount,
    get_handle: FnGetHandle,
    get_name: FnGetName,
    get_util: FnGetUtil,
    get_mem: FnGetMem,
    get_temp: FnGetTemp,
    get_power: Option<FnGetPower>,
    get_power_limit: Option<FnGetPower>,
    get_clock: Option<FnGetClock>,
    get_fan: Option<FnGetFan>,
    get_pstate: Option<FnGetPstate>,
}

// SAFETY: NVML C API is thread-safe and NvmlClient is owned exclusively by the collector thread.
unsafe impl Send for NvmlClient {}

impl NvmlClient {
    pub fn try_load() -> Option<Self> {
        unsafe {
            let lib = libc::dlopen(
                c"libnvidia-ml.so.1".as_ptr(),
                libc::RTLD_LAZY | libc::RTLD_LOCAL,
            );
            if lib.is_null() {
                return None;
            }

            macro_rules! sym {
                ($name:expr, $ty:ty) => {{
                    let ptr = libc::dlsym(lib, $name.as_ptr());
                    if ptr.is_null() {
                        None
                    } else {
                        Some(std::mem::transmute::<*mut c_void, $ty>(ptr))
                    }
                }};
            }

            let init: FnInit = sym!(c"nvmlInit_v2", FnInit).or_else(|| sym!(c"nvmlInit", FnInit))?;
            if init() != 0 {
                libc::dlclose(lib);
                return None;
            }

            let shutdown = sym!(c"nvmlShutdown", FnShutdown);
            let get_count = sym!(c"nvmlDeviceGetCount_v2", FnGetCount)?;
            let get_handle = sym!(c"nvmlDeviceGetHandleByIndex_v2", FnGetHandle)?;
            let get_name = sym!(c"nvmlDeviceGetName", FnGetName)?;
            let get_util = sym!(c"nvmlDeviceGetUtilizationRates", FnGetUtil)?;
            let get_mem = sym!(c"nvmlDeviceGetMemoryInfo", FnGetMem)?;
            let get_temp = sym!(c"nvmlDeviceGetTemperature", FnGetTemp)?;
            let get_power = sym!(c"nvmlDeviceGetPowerUsage", FnGetPower);
            let get_power_limit = sym!(c"nvmlDeviceGetEnforcedPowerLimit", FnGetPower);
            let get_clock = sym!(c"nvmlDeviceGetClockInfo", FnGetClock);
            let get_fan = sym!(c"nvmlDeviceGetFanSpeed", FnGetFan);
            let get_pstate = sym!(c"nvmlDeviceGetPerformanceState", FnGetPstate);

            Some(Self {
                lib,
                shutdown,
                get_count,
                get_handle,
                get_name,
                get_util,
                get_mem,
                get_temp,
                get_power,
                get_power_limit,
                get_clock,
                get_fan,
                get_pstate,
            })
        }
    }

    pub fn poll(&self) -> Vec<GpuSnapshot> {
        let mut out = Vec::new();
        unsafe {
            let mut count: c_uint = 0;
            if (self.get_count)(&mut count) != 0 {
                return out;
            }
            for idx in 0..count {
                let mut dev: NvmlDevice = std::ptr::null_mut();
                if (self.get_handle)(idx, &mut dev) != 0 || dev.is_null() {
                    continue;
                }
                let mut name_buf = [0 as c_char; 96];
                let name = if (self.get_name)(dev, name_buf.as_mut_ptr(), 96) == 0 {
                    CStr::from_ptr(name_buf.as_ptr())
                        .to_string_lossy()
                        .into_owned()
                } else {
                    format!("NVIDIA GPU #{idx}")
                };

                let mut util = NvmlUtilization::default();
                let (gpu_util, mem_util) = if (self.get_util)(dev, &mut util) == 0 {
                    (util.gpu as f32, util.memory as f32)
                } else {
                    (0.0, 0.0)
                };

                let mut mem = NvmlMemory::default();
                let (vram_used, vram_total) = if (self.get_mem)(dev, &mut mem) == 0 {
                    (mem.used, mem.total)
                } else {
                    (0, 0)
                };

                let mut temp: c_uint = 0;
                let temp_c = if (self.get_temp)(dev, 0, &mut temp) == 0 {
                    Some(temp as f32)
                } else {
                    None
                };

                let power_w = self.get_power.and_then(|f| {
                    let mut mw: c_uint = 0;
                    (f(dev, &mut mw) == 0).then_some(mw as f32 / 1000.0)
                });
                let power_limit_w = self.get_power_limit.and_then(|f| {
                    let mut mw: c_uint = 0;
                    (f(dev, &mut mw) == 0).then_some(mw as f32 / 1000.0)
                });
                // NVML_CLOCK_GRAPHICS = 0, NVML_CLOCK_MEM = 2
                let clock_mhz = self.get_clock.and_then(|f| {
                    let mut mhz: c_uint = 0;
                    (f(dev, 0, &mut mhz) == 0).then_some(mhz)
                });
                let mem_clock_mhz = self.get_clock.and_then(|f| {
                    let mut mhz: c_uint = 0;
                    (f(dev, 2, &mut mhz) == 0).then_some(mhz)
                });
                let fan_pct = self.get_fan.and_then(|f| {
                    let mut pct: c_uint = 0;
                    (f(dev, &mut pct) == 0).then_some(pct)
                });
                let pstate = self.get_pstate.and_then(|f| {
                    let mut ps: c_uint = 0;
                    (f(dev, &mut ps) == 0).then_some(format!("P{ps}"))
                });

                out.push(GpuSnapshot {
                    index: idx,
                    name,
                    vendor: GpuVendor::Nvidia,
                    util_pct: gpu_util,
                    mem_util_pct: mem_util,
                    vram_used_bytes: vram_used,
                    vram_total_bytes: vram_total,
                    temp_c,
                    power_w,
                    power_limit_w,
                    clock_mhz,
                    mem_clock_mhz,
                    fan_pct,
                    pstate,
                });
            }
        }
        out
    }
}

impl Drop for NvmlClient {
    fn drop(&mut self) {
        unsafe {
            if let Some(shutdown) = self.shutdown {
                let _ = shutdown();
            }
            if !self.lib.is_null() {
                libc::dlclose(self.lib);
            }
        }
    }
}

/// Polls Intel iGPU (`i915` / `xe`) via `/sys/class/drm/card*`.
pub fn poll_intel_igpu(start_index: u32) -> Vec<GpuSnapshot> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir("/sys/class/drm") else {
        return out;
    };

    let mut idx = start_index;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_s) = name.to_str() else { continue };
        if !name_s.starts_with("card") || name_s.contains('-') {
            continue;
        }
        let card_path = entry.path();
        let vendor = fs::read_to_string(card_path.join("device/vendor"))
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if vendor != "0x8086" {
            continue;
        }

        let cur_mhz = read_u32_any(&[
            card_path.join("gt_act_freq_mhz"),
            card_path.join("gt_cur_freq_mhz"),
            card_path.join("device/tile0/gt0/freq0/act_freq"),
        ]);
        let max_mhz = read_u32_any(&[
            card_path.join("gt_max_freq_mhz"),
            card_path.join("gt_RP0_freq_mhz"),
            card_path.join("device/tile0/gt0/freq0/max_freq"),
        ]);
        let min_mhz = read_u32_any(&[
            card_path.join("gt_min_freq_mhz"),
            card_path.join("gt_RPn_freq_mhz"),
        ])
        .unwrap_or(100);

        // Estimate active load from frequency scaling ratio when privileged PMU is not open.
        let util_pct = match (cur_mhz, max_mhz) {
            (Some(cur), Some(max)) if max > min_mhz => {
                if cur <= min_mhz {
                    0.0
                } else {
                    ((cur.saturating_sub(min_mhz) as f32 / (max - min_mhz) as f32) * 100.0)
                        .clamp(0.0, 100.0)
                }
            }
            _ => 0.0,
        };

        out.push(GpuSnapshot {
            index: idx,
            name: format!("Intel Integrated Graphics ({name_s})"),
            vendor: GpuVendor::Intel,
            util_pct,
            mem_util_pct: 0.0,
            vram_used_bytes: 0,
            vram_total_bytes: 0,
            temp_c: None,
            power_w: None,
            power_limit_w: None,
            clock_mhz: cur_mhz,
            mem_clock_mhz: None,
            fan_pct: None,
            pstate: max_mhz.map(|m| format!("Max {m} MHz")),
        });
        idx += 1;
    }
    out
}

/// Scans `/sys/class/hwmon/hwmon*` for temperature, fan RPM, and power readings.
/// Also returns the best-guess CPU package temperature.
pub fn poll_hwmon_sensors() -> (Vec<SensorReading>, Option<f32>) {
    let mut readings = Vec::new();
    let mut cpu_pkg_temp: Option<f32> = None;

    let Ok(entries) = fs::read_dir("/sys/class/hwmon") else {
        return (readings, None);
    };

    for entry in entries.flatten() {
        let dir = entry.path();
        let chip = fs::read_to_string(dir.join("name"))
            .unwrap_or_else(|_| entry.file_name().to_string_lossy().into_owned())
            .trim()
            .to_string();

        let Ok(files) = fs::read_dir(&dir) else {
            continue;
        };
        let mut names: Vec<String> = files
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        names.sort();

        for fname in names {
            if fname.starts_with("temp") && fname.ends_with("_input") {
                let prefix = fname.trim_end_matches("_input");
                if let Some(milli) = read_i64(&dir.join(&fname)) {
                    let temp_c = milli as f32 / 1000.0;
                    if !(-20.0..=140.0).contains(&temp_c) {
                        continue;
                    }
                    let label = fs::read_to_string(dir.join(format!("{prefix}_label")))
                        .ok()
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| prefix.to_string());
                    let max_value = read_i64(&dir.join(format!("{prefix}_max")))
                        .or_else(|| read_i64(&dir.join(format!("{prefix}_crit"))))
                        .map(|v| v as f32 / 1000.0);

                    if cpu_pkg_temp.is_none()
                        && (chip.contains("coretemp")
                            || chip.contains("k10temp")
                            || chip.contains("zenpower")
                            || label.to_ascii_lowercase().contains("package")
                            || label.to_ascii_lowercase().contains("tctl"))
                    {
                        cpu_pkg_temp = Some(temp_c);
                    }

                    readings.push(SensorReading {
                        chip: chip.clone(),
                        label,
                        kind: SensorKind::Temperature,
                        value: temp_c,
                        max_value,
                    });
                }
            } else if fname.starts_with("fan") && fname.ends_with("_input") {
                let prefix = fname.trim_end_matches("_input");
                if let Some(rpm) = read_i64(&dir.join(&fname)) {
                    let label = fs::read_to_string(dir.join(format!("{prefix}_label")))
                        .ok()
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| prefix.to_string());
                    readings.push(SensorReading {
                        chip: chip.clone(),
                        label,
                        kind: SensorKind::FanRpm,
                        value: rpm.max(0) as f32,
                        max_value: None,
                    });
                }
            } else if fname.starts_with("power") && fname.ends_with("_average") {
                let prefix = fname.trim_end_matches("_average");
                if let Some(uw) = read_i64(&dir.join(&fname)) {
                    let label = fs::read_to_string(dir.join(format!("{prefix}_label")))
                        .ok()
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| prefix.to_string());
                    readings.push(SensorReading {
                        chip: chip.clone(),
                        label,
                        kind: SensorKind::PowerWatt,
                        value: uw.max(0) as f32 / 1_000_000.0,
                        max_value: None,
                    });
                }
            }
        }
    }

    (readings, cpu_pkg_temp)
}

fn read_u32_any(paths: &[std::path::PathBuf]) -> Option<u32> {
    for p in paths {
        if let Ok(s) = fs::read_to_string(p) {
            if let Ok(v) = s.trim().parse::<u32>() {
                return Some(v);
            }
        }
    }
    None
}

fn read_i64(path: &Path) -> Option<i64> {
    fs::read_to_string(path).ok()?.trim().parse::<i64>().ok()
}
