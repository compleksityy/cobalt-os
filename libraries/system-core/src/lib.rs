//! Hardware and system information.
//!
//! A reading is either [`Reading::Known`] or [`Reading::Unavailable`] with the
//! reason. The UI must never show a guessed number as a measured one.
//!
//! On Linux the data comes from `/proc` and `/sys`. On other platforms every
//! reading is reported as unavailable, because those files do not exist.

use serde::{Deserialize, Serialize};

/// A value that may not be available on this machine.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum Reading<T> {
    Known { value: T },
    Unavailable { reason: String },
}

impl<T> Reading<T> {
    pub fn known(value: T) -> Self {
        Reading::Known { value }
    }

    pub fn unavailable(reason: impl Into<String>) -> Self {
        Reading::Unavailable {
            reason: reason.into(),
        }
    }

    pub fn value(&self) -> Option<&T> {
        match self {
            Reading::Known { value } => Some(value),
            Reading::Unavailable { .. } => None,
        }
    }

    pub fn value_copied(&self) -> Option<T>
    where
        T: Copy,
    {
        self.value().copied()
    }

    pub fn is_known(&self) -> bool {
        matches!(self, Reading::Known { .. })
    }

    pub fn reason(&self) -> Option<&str> {
        match self {
            Reading::Known { .. } => None,
            Reading::Unavailable { reason } => Some(reason),
        }
    }

    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Reading<U> {
        match self {
            Reading::Known { value } => Reading::Known { value: f(value) },
            Reading::Unavailable { reason } => Reading::Unavailable { reason },
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct CpuInfo {
    pub model: String,
    pub logical_cores: usize,
    /// Deprecated: use the `-microcode` variants. Kept for compatibility.
    pub usage_percent: Reading<f32>,
    pub temperature_c: Reading<f32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Memory {
    pub total_kib: u64,
    pub available_kib: u64,
}

impl Memory {
    pub fn used_kib(&self) -> u64 {
        self.total_kib.saturating_sub(self.available_kib)
    }

    pub fn used_percent(&self) -> f32 {
        if self.total_kib == 0 {
            return 0.0;
        }
        (self.used_kib() as f64 / self.total_kib as f64 * 100.0) as f32
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum GpuVendor {
    Nvidia,
    Amd,
    Intel,
    Other(u16),
}

impl GpuVendor {
    pub fn from_pci_vendor(id: u16) -> Self {
        match id {
            0x10DE => GpuVendor::Nvidia,
            0x1002 => GpuVendor::Amd,
            0x8086 => GpuVendor::Intel,
            other => GpuVendor::Other(other),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            GpuVendor::Nvidia => "NVIDIA",
            GpuVendor::Amd => "AMD",
            GpuVendor::Intel => "Intel",
            GpuVendor::Other(_) => "Other",
        }
    }

    pub fn driver_hint(self) -> &'static str {
        match self {
            GpuVendor::Nvidia => {
                "NVIDIA: the open kernel module or the proprietary driver; both use the nvidia stack."
            }
            GpuVendor::Amd => "AMD: amdgpu, included in Mesa and the kernel.",
            GpuVendor::Intel => "Intel: i915 or xe, included in Mesa and the kernel.",
            GpuVendor::Other(_) => "Vendor is not in the known list.",
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct GpuInfo {
    pub vendor: GpuVendor,
    /// PCI address such as `0000:01:00.0`.
    pub pci_address: String,
    /// Driver in use, from sysfs `driver` link.
    pub driver: Reading<String>,
    pub model: Reading<String>,
    pub temperature_c: Reading<f32>,
    pub vram_total_mib: Reading<u64>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct DiskInfo {
    pub name: String,
    pub model: String,
    pub size_bytes: u64,
    pub rotational: bool,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct HardwareReport {
    pub os_name: String,
    pub kernel: String,
    pub cpu: CpuInfo,
    pub memory: Memory,
    pub memory_used_percent: f32,
    pub uptime_seconds: u64,
    pub gpus: Vec<GpuInfo>,
    pub disks: Vec<DiskInfo>,
    /// Reasons why some parts of the report are empty.
    pub notes: Vec<String>,
}

/// Read CPU model from the text of `/proc/cpuinfo`.
pub fn parse_cpu_model(cpuinfo: &str) -> Option<String> {
    for line in cpuinfo.lines() {
        if let Some(rest) = line.strip_prefix("model name") {
            if let Some(v) = rest.split_once(':').map(|(_, v)| v) {
                let v = v.trim();
                if !v.is_empty() {
                    return Some(v.to_string());
                }
            }
        }
    }
    None
}

/// Count processors in the text of `/proc/cpuinfo`.
pub fn parse_cpu_count(cpuinfo: &str) -> usize {
    cpuinfo
        .lines()
        .filter(|l| l.starts_with("processor") && l.contains(':'))
        .count()
}

/// Read memory totals from the text of `/proc/meminfo`.
pub fn parse_meminfo(meminfo: &str) -> Option<Memory> {
    let field = |name: &str| -> Option<u64> {
        meminfo.lines().find_map(|line| {
            let (key, rest) = line.split_once(':')?;
            if key.trim() != name {
                return None;
            }
            rest.split_whitespace().next()?.parse::<u64>().ok()
        })
    };
    Some(Memory {
        total_kib: field("MemTotal")?,
        available_kib: field("MemAvailable").unwrap_or_else(|| field("MemFree").unwrap_or(0)),
    })
}

/// Cumulative jiffies from the first line of `/proc/stat`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CpuTimes {
    pub total: u64,
    pub idle: u64,
}

pub fn parse_cpu_times(stat: &str) -> Option<CpuTimes> {
    let line = stat.lines().find(|l| l.starts_with("cpu "))?;
    let values: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .filter_map(|v| v.parse().ok())
        .collect();
    if values.len() < 4 {
        return None;
    }
    // Fields: user nice system idle iowait irq softirq steal guest guest_nice
    let idle = values[3] + values.get(4).copied().unwrap_or(0);
    Some(CpuTimes {
        total: values.iter().sum(),
        idle,
    })
}

/// Busy percentage between two samples. `None` when no time passed.
pub fn cpu_usage_between(prev: CpuTimes, cur: CpuTimes) -> Option<f32> {
    let total = cur.total.checked_sub(prev.total)?;
    if total == 0 {
        return None;
    }
    let idle = cur.idle.saturating_sub(prev.idle);
    Some(((total.saturating_sub(idle) as f64 / total as f64) * 100.0) as f32)
}

/// Read the kernel version from the text of `/proc/sys/kernel/osrelease`.
pub fn parse_kernel(version: &str) -> String {
    version.trim().to_string()
}

/// Read the PRETTY_NAME field of `/etc/os-release`.
pub fn parse_os_name(os_release: &str) -> Option<String> {
    os_release.lines().find_map(|line| {
        let (k, v) = line.split_once('=')?;
        if k.trim() != "PRETTY_NAME" {
            return None;
        }
        Some(v.trim().trim_matches('"').to_string())
    })
}

/// Temperature in degrees Celsius from a sysfs millidegree value.
pub fn parse_millidegrees(raw: &str) -> Option<f32> {
    let v: f32 = raw.trim().parse().ok()?;
    let celsius = v / 1000.0;
    // A sensor that reports exactly 0, or an absurd value, is not usable.
    // Linux drivers commonly report 0 for a sensor that is not present.
    if celsius <= 0.0 || celsius > 125.0 {
        return None;
    }
    Some((celsius * 10.0).round() / 10.0)
}

/// Human-readable byte size, using binary units.
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// A clock and a date for a Unix timestamp, in UTC.
///
/// The session sends local time; this is the fallback for a machine that has no
/// time zone database, and it keeps the date arithmetic in one tested place.
pub fn format_utc(seconds_since_epoch: u64) -> (String, String) {
    let days = seconds_since_epoch / 86_400;
    let minutes_of_day = (seconds_since_epoch % 86_400) / 60;
    let clock = format!("{:02}:{:02}", minutes_of_day / 60, minutes_of_day % 60);
    // Days since 1970-01-01 to a civil date, by the standard era algorithm.
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let weekdays = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    let date = format!(
        "{} {} {} {}",
        weekdays[(days % 7) as usize],
        d,
        months[(m - 1) as usize],
        year
    );
    (clock, date)
}

/// Human-readable duration.
pub fn format_uptime(seconds: u64) -> String {
    let days = seconds / 86_400;
    let hours = (seconds % 86_400) / 3_600;
    let minutes = (seconds % 3_600) / 60;
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else {
        format!("{minutes}m")
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    use std::fs;
    use std::path::Path;

    fn read(path: &str) -> Option<String> {
        fs::read_to_string(path).ok()
    }

    fn cpu_temperature() -> Reading<f32> {
        let zones = fs::read_dir("/sys/class/thermal").ok();
        let Some(zones) = zones else {
            return Reading::unavailable("no thermal zones in /sys/class/thermal");
        };
        let mut best: Option<(f32, String)> = None;
        for entry in zones.flatten() {
            let base = entry.path();
            let kind = read(base.join("type").to_str()?).unwrap_or_default();
            let kind = kind.trim().to_string();
            if !(kind.starts_with("x86_pkg_temp")
                || kind.starts_with("cpu")
                || kind.starts_with("k10temp")
                || kind.starts_with("zenpower"))
            {
                continue;
            }
            let Some(temp) = read(base.join("temp").to_str()?).and_then(|t| parse_millidegrees(&t))
            else {
                continue;
            };
            let better = best.as_ref().is_none_or(|(t, _)| temp > *t);
            if better {
                best = Some((temp, kind));
            }
        }
        match best {
            Some((temp, _)) => Reading::known(temp),
            None => Reading::unavailable("no CPU thermal zone reports a temperature"),
        }
    }

    fn gpu_list() -> Vec<GpuInfo> {
        let mut gpus = Vec::new();
        let Ok(entries) = fs::read_dir("/sys/class/drm") else {
            return gpus;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            // Only cardN, not cardN-HDMI-A-1.
            if !name.starts_with("card") || name.contains('-') {
                continue;
            }
            let device = entry.path().join("device");
            let Some(vendor_hex) = read(device.join("vendor").to_str()?)
                .and_then(|s| u16::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok())
            else {
                continue;
            };
            let driver = fs::read_link(device.join("driver"))
                .ok()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
                .map(Reading::known)
                .unwrap_or_else(|| Reading::unavailable("no driver link in sysfs"));
            let pci_address = fs::read_link(&device)
                .ok()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
                .unwrap_or_else(|| name.clone());
            let temperature_c = find_gpu_temp(&device);
            gpus.push(GpuInfo {
                vendor: GpuVendor::from_pci_vendor(vendor_hex),
                pci_address,
                driver,
                model: Reading::unavailable(
                    "the GPU model name needs a PCI ID database, which is not bundled yet",
                ),
                temperature_c,
                vram_total_mib: vram_mib(&device),
            });
        }
        gpus
    }

    fn find_gpu_temp(device: &Path) -> Reading<f32> {
        let Ok(hwmons) = fs::read_dir(device.join("hwmon")) else {
            return Reading::unavailable("no hwmon node for this GPU");
        };
        for hw in hwmons.flatten() {
            if let Some(raw) = read(hw.path().join("temp1_input").to_str()?) {
                if let Some(c) = parse_millidegrees(&raw) {
                    return Reading::known(c);
                }
            }
        }
        Reading::unavailable("the kernel exposes no GPU temperature sensor")
    }

    fn vram_mib(device: &Path) -> Reading<u64> {
        if let Some(raw) = read(device.join("mem_info_vram_total").to_str()?) {
            if let Ok(bytes) = raw.trim().parse::<u64>() {
                return Reading::known(bytes / (1024 * 1024));
            }
        }
        Reading::unavailable("VRAM size is not reported by this driver")
    }

    fn disks() -> Vec<DiskInfo> {
        let mut out = Vec::new();
        let Ok(entries) = fs::read_dir("/sys/block") else {
            return out;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("loop") || name.starts_with("ram") || name.starts_with("zram") {
                continue;
            }
            let base = entry.path();
            let model = read(base.join("device/model").to_str()?)
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|| name.clone());
            let sectors = read(base.join("size").to_str()?)
                .and_then(|s| s.trim().parse::<u64>().ok())
                .unwrap_or(0);
            let rotational = read(base.join("queue/rotational").to_str()?)
                .map(|s| s.trim() == "1")
                .unwrap_or(false);
            out.push(DiskInfo {
                name,
                model,
                size_bytes: sectors * 512,
                rotational,
            });
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    pub fn collect() -> HardwareReport {
        let mut notes = Vec::new();
        let cpuinfo = read("/proc/cpuinfo").unwrap_or_default();
        let model = parse_cpu_model(&cpuinfo).unwrap_or_else(|| "Unknown CPU".to_string());
        let logical_cores = parse_cpu_count(&cpuinfo);
        let memory = read("/proc/meminfo")
            .and_then(|t| parse_meminfo(&t))
            .unwrap_or(Memory {
                total_kib: 0,
                available_kib: 0,
            });
        let uptime_seconds = read("/proc/uptime")
            .and_then(|t| t.split_whitespace().next()?.parse::<f64>().ok())
            .map(|f| f as u64)
            .unwrap_or(0);
        let os_name = read("/etc/os-release")
            .and_then(|t| parse_os_name(&t))
            .unwrap_or_else(|| "Linux".to_string());
        let kernel = read("/proc/sys/kernel/osrelease")
            .map(|t| parse_kernel(&t))
            .unwrap_or_default();
        let gpus = gpu_list();
        if gpus.is_empty() {
            notes.push("No DRM card found in /sys/class/drm.".to_string());
        }
        notes.push(
            "CPU usage is sampled over time; the panel calls sample_usage() twice.".to_string(),
        );
        HardwareReport {
            os_name,
            kernel,
            cpu: CpuInfo {
                model,
                logical_cores,
                usage_percent: Reading::unavailable(
                    "usage needs two samples; see cpu_usage_between",
                ),
                temperature_c: cpu_temperature(),
            },
            memory,
            memory_used_percent: memory.used_percent(),
            uptime_seconds,
            gpus,
            disks: disks(),
            notes,
        }
    }

    /// Sample `/proc/stat` for a usage figure.
    pub fn sample_cpu_times() -> Option<CpuTimes> {
        read("/proc/stat").and_then(|t| parse_cpu_times(&t))
    }
}

#[cfg(not(target_os = "linux"))]
mod platform {
    use super::*;

    pub fn collect() -> HardwareReport {
        let reason = "this platform has no /proc or /sys; hardware readings need Linux";
        HardwareReport {
            os_name: std::env::consts::OS.to_string(),
            kernel: std::env::consts::ARCH.to_string(),
            cpu: CpuInfo {
                model: "Unavailable".to_string(),
                logical_cores: std::thread::available_parallelism()
                    .map(|n| n.get())
                    .unwrap_or(0),
                usage_percent: Reading::unavailable(reason),
                temperature_c: Reading::unavailable(reason),
            },
            memory: Memory {
                total_kib: 0,
                available_kib: 0,
            },
            memory_used_percent: 0.0,
            uptime_seconds: 0,
            gpus: Vec::new(),
            disks: Vec::new(),
            notes: vec![reason.to_string()],
        }
    }

    pub fn sample_cpu_times() -> Option<CpuTimes> {
        None
    }
}

/// Collect a full hardware report.
pub fn collect() -> HardwareReport {
    platform::collect()
}

/// Sample CPU time counters. Call twice with a delay for a usage figure.
pub fn sample_cpu_times() -> Option<CpuTimes> {
    platform::sample_cpu_times()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CPUINFO: &str = "\
processor\t: 0
vendor_id\t: GenuineIntel
model name\t: AMD Ryzen 7 5800X 8-Core Processor
cpu MHz\t\t: 3800.000

processor\t: 1
vendor_id\t: GenuineIntel
model name\t: AMD Ryzen 7 5800X 8-Core Processor
";

    const MEMINFO: &str = "\
MemTotal:       32768000 kB
MemFree:         8192000 kB
MemAvailable:   24576000 kB
SwapTotal:       8388608 kB
";

    #[test]
    fn utc_time_and_date_are_formatted() {
        assert_eq!(
            format_utc(0),
            ("00:00".to_string(), "Thu 1 Jan 1970".to_string())
        );
        // 2026-12-08T21:42:00Z, checked against `date -u`.
        assert_eq!(
            format_utc(1_796_766_120),
            ("21:42".to_string(), "Tue 8 Dec 2026".to_string())
        );
    }

    #[test]
    fn reads_cpu_model_and_count() {
        assert_eq!(
            parse_cpu_model(CPUINFO).unwrap(),
            "AMD Ryzen 7 5800X 8-Core Processor"
        );
        assert_eq!(parse_cpu_count(CPUINFO), 2);
        assert!(parse_cpu_model("nothing here").is_none());
    }

    #[test]
    fn reads_memory_and_falls_back_to_memfree() {
        let m = parse_meminfo(MEMINFO).unwrap();
        assert_eq!(m.total_kib, 32_768_000);
        assert_eq!(m.available_kib, 24_576_000);
        assert!((m.used_percent() - 25.0).abs() < 0.1);

        let without_available = "MemTotal: 1000 kB\nMemFree: 250 kB\n";
        assert_eq!(parse_meminfo(without_available).unwrap().available_kib, 250);
        assert!(parse_meminfo("garbage").is_none());
    }

    #[test]
    fn cpu_usage_is_busy_time_over_total_time() {
        let prev = CpuTimes {
            total: 1000,
            idle: 800,
        };
        let cur = CpuTimes {
            total: 2000,
            idle: 1500,
        };
        // 300 busy jiffies of 1000 total jiffies.
        assert_eq!(cpu_usage_between(prev, cur), Some(30.0));
        assert_eq!(cpu_usage_between(cur, cur), None);
    }

    #[test]
    fn parses_proc_stat() {
        let stat = "cpu  100 0 100 700 100 0 0 0 0 0\ncpu0 1 2 3 4\n";
        let t = parse_cpu_times(stat).unwrap();
        assert_eq!(t.idle, 800);
        assert_eq!(t.total, 1000);
        assert!(parse_cpu_times("intr 1 2 3").is_none());
    }

    #[test]
    fn temperatures_reject_absurd_values() {
        assert_eq!(parse_millidegrees("48500"), Some(48.5));
        assert_eq!(parse_millidegrees("0"), None);
        assert_eq!(parse_millidegrees("999000"), None);
        assert_eq!(parse_millidegrees("nonsense"), None);
    }

    #[test]
    fn vendor_mapping_is_explicit() {
        assert_eq!(GpuVendor::from_pci_vendor(0x10DE), GpuVendor::Nvidia);
        assert_eq!(GpuVendor::from_pci_vendor(0x1002), GpuVendor::Amd);
        assert_eq!(GpuVendor::from_pci_vendor(0x8086), GpuVendor::Intel);
        assert_eq!(GpuVendor::from_pci_vendor(0x1234).label(), "Other");
    }

    #[test]
    fn reading_never_invents_a_value() {
        let r: Reading<f32> = Reading::unavailable("no sensor");
        assert_eq!(r.value_copied(), None);
        assert_eq!(r.reason(), Some("no sensor"));
        assert_eq!(r.map(|v| v * 2.0).value_copied(), None);
        assert!(Reading::known(1.0).is_known());
    }

    #[test]
    fn os_release_parsing() {
        let text = "NAME=Fedora\nPRETTY_NAME=\"Fedora Linux 45 (Workstation)\"\n";
        assert_eq!(
            parse_os_name(text).unwrap(),
            "Fedora Linux 45 (Workstation)"
        );
    }

    #[test]
    fn formatting_is_readable() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1024), "1.0 KiB");
        assert_eq!(format_bytes(32 * 1024 * 1024 * 1024), "32.0 GiB");
        assert_eq!(format_uptime(90), "1m");
        assert_eq!(format_uptime(3_700), "1h 1m");
        assert_eq!(format_uptime(90_000), "1d 1h");
    }

    #[test]
    fn collect_does_not_panic_on_this_platform() {
        let report = collect();
        assert!(!report.notes.is_empty());
    }
}
