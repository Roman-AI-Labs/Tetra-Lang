//! Lightweight, permission-free Android telemetry sampling.
//!
//! The Android worker reports resource metrics to the coordinator in response
//! to TMP `ResourceRequest` messages. All sampling uses unprivileged, read-only
//! sources:
//!
//! - `/proc/stat` for aggregate and per-core CPU time counters (delta between
//!   samples gives utilisation; no root, no Shizuku, no special permission);
//! - `/proc/meminfo` for total/available memory;
//! - `/proc/net/dev` for network byte counters;
//! - `/sys/class/thermal/thermal_zone*/temp` for temperature when readable
//!   (Android may restrict sysfs; Kotlin additionally supplies the public
//!   battery-temperature broadcast, and when neither is available the value is
//!   `None` — never fabricated).
//!
//! On platforms or devices where a source is unavailable, the corresponding
//! field is `None`/empty. Per-core utilisation is only reported when `/proc/stat`
//! exposes per-core lines and two comparable samples have been taken.

use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Cumulative CPU time counters parsed from one `/proc/stat` line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuTimes {
    pub total: u64,
    pub idle: u64,
}

/// Parsed `/proc/stat` CPU snapshot.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProcStatSnapshot {
    pub aggregate: Option<CpuTimes>,
    pub per_core: Vec<CpuTimes>,
}

/// One CPU utilisation sample derived from two `/proc/stat` snapshots.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CpuSample {
    /// Aggregate CPU utilisation percentage (0-100), or `None` until two
    /// samples are available.
    pub aggregate_pct: Option<f32>,
    /// Per-core utilisation percentages (0-100), empty when unavailable.
    pub per_core_pct: Vec<f32>,
}

/// Parsed memory state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MemorySample {
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub used_pct: f32,
}

/// One network-rate sample.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct NetSample {
    pub rx_bytes_s: Option<f64>,
    pub tx_bytes_s: Option<f64>,
}

/// Parse a single `/proc/stat` CPU line (`cpu` or `cpuN`). Returns `None` for
/// malformed/short lines; never panics on arbitrary text.
pub fn parse_cpu_line(line: &str) -> Option<CpuTimes> {
    let mut parts = line.split_whitespace();
    let label = parts.next()?;
    if !label.starts_with("cpu") {
        return None;
    }
    let mut nums = Vec::with_capacity(8);
    for part in parts.take(8) {
        let Ok(v) = part.parse::<u64>() else {
            return None;
        };
        nums.push(v);
    }
    if nums.len() < 4 {
        return None;
    }
    let total = nums
        .iter()
        .fold(0u64, |acc, v| acc.saturating_add(*v));
    let idle = nums[3].saturating_add(nums.get(4).copied().unwrap_or(0));
    Some(CpuTimes { total, idle })
}

/// Parse `/proc/stat` content into aggregate and per-core counters.
pub fn parse_proc_stat(content: &str) -> ProcStatSnapshot {
    let mut snapshot = ProcStatSnapshot::default();
    for line in content.lines() {
        let Some(label) = line.split_whitespace().next() else {
            continue;
        };
        if label == "cpu" {
            if let Some(times) = parse_cpu_line(line) {
                snapshot.aggregate = Some(times);
            }
        } else if let Some(rest) = label.strip_prefix("cpu") {
            if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
                if let Some(times) = parse_cpu_line(line) {
                    snapshot.per_core.push(times);
                }
            }
        }
    }
    snapshot
}

/// Compute utilisation percentage between two cumulative counter snapshots.
/// Returns `None` if counters did not advance or are inconsistent.
pub fn cpu_utilization(prev: CpuTimes, curr: CpuTimes) -> Option<f32> {
    let total_delta = curr.total.checked_sub(prev.total)?;
    if total_delta == 0 {
        return None;
    }
    let idle_delta = curr.idle.saturating_sub(prev.idle).min(total_delta);
    let busy = total_delta - idle_delta;
    let pct = (busy as f64 / total_delta as f64 * 100.0) as f32;
    if pct.is_finite() {
        Some(pct.clamp(0.0, 100.0))
    } else {
        None
    }
}

/// Stateful `/proc/stat` sampler with a permission-free cpuidle fallback for
/// Android builds where SELinux denies `/proc/stat`.
///
/// The first call establishes a baseline; the next call computes deltas. On
/// Android 16 `/proc/stat` is denied to apps but per-CPU
/// `/sys/devices/system/cpu/cpu*/cpuidle/state*/time` is readable. Idle-state
/// residency deltas divided by elapsed wall time give per-core idle fraction,
/// so busy utilisation = 100 × (1 − idle_delta / elapsed). Values are clamped
/// to 0–100; if neither source is readable the sample stays unavailable.
#[derive(Debug, Default)]
pub struct CpuSampler {
    prev: Option<ProcStatSnapshot>,
    prev_idle: Option<(Instant, Vec<(u32, u64)>)>,
}

impl CpuSampler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Sample CPU utilisation from `/proc/stat`, falling back to cpuidle sysfs
    /// deltas when procfs is restricted/unreadable.
    pub fn sample(&mut self) -> CpuSample {
        if let Ok(text) = std::fs::read_to_string("/proc/stat") {
            let parsed = parse_proc_stat(&text);
            if parsed.aggregate.is_some() || !parsed.per_core.is_empty() {
                return self.sample_from(&text);
            }
        }
        self.sample_cpuidle_fallback()
    }

    fn sample_cpuidle_fallback(&mut self) -> CpuSample {
        let now = Instant::now();
        let Some(curr) = read_cpuidle_idle_us() else {
            return CpuSample::default();
        };
        let sample = match &self.prev_idle {
            Some((prev_at, prev)) => {
                let elapsed_us = now.duration_since(*prev_at).as_secs_f64() * 1_000_000.0;
                let per_core_pct = cpuidle_utilization(prev, &curr, elapsed_us);
                let aggregate_pct = if per_core_pct.is_empty() {
                    None
                } else {
                    let mean = per_core_pct.iter().sum::<f32>() / per_core_pct.len() as f32;
                    mean.is_finite().then(|| mean.clamp(0.0, 100.0))
                };
                CpuSample {
                    aggregate_pct,
                    per_core_pct,
                }
            }
            None => CpuSample::default(),
        };
        self.prev_idle = Some((now, curr));
        sample
    }

    /// Sample from explicit `/proc/stat` content (used by tests and JNI tests).
    pub fn sample_from(&mut self, content: &str) -> CpuSample {
        let curr = parse_proc_stat(content);
        if curr.aggregate.is_none() && curr.per_core.is_empty() {
            return CpuSample::default();
        }
        let sample = match &self.prev {
            Some(prev) => {
                let aggregate_pct = match (prev.aggregate, curr.aggregate) {
                    (Some(p), Some(c)) => cpu_utilization(p, c),
                    _ => None,
                };
                let per_core_pct = if !prev.per_core.is_empty()
                    && prev.per_core.len() == curr.per_core.len()
                {
                    prev.per_core
                        .iter()
                        .zip(curr.per_core.iter())
                        .map(|(p, c)| cpu_utilization(*p, *c).unwrap_or(0.0))
                        .collect()
                } else {
                    Vec::new()
                };
                CpuSample {
                    aggregate_pct,
                    per_core_pct,
                }
            }
            None => CpuSample::default(),
        };
        self.prev = Some(curr);
        sample
    }
}

/// Read total cumulative idle microseconds per CPU from
/// `/sys/devices/system/cpu/cpu*/cpuidle/state*/time`. Returns sorted
/// `(cpu_index, idle_us)` pairs; CPUs without readable cpuidle state files are
/// skipped. Returns `None` when no CPU exposes readable idle counters.
pub fn read_cpuidle_idle_us() -> Option<Vec<(u32, u64)>> {
    let entries = std::fs::read_dir("/sys/devices/system/cpu").ok()?;
    let mut cpu_dirs: Vec<(u32, PathBuf)> = Vec::new();
    for entry in entries.filter_map(|e| e.ok()) {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let Some(rest) = name.strip_prefix("cpu") else {
            continue;
        };
        if rest.is_empty() || !rest.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if let Ok(index) = rest.parse::<u32>() {
            cpu_dirs.push((index, entry.path()));
        }
    }
    cpu_dirs.sort_by_key(|(index, _)| *index);
    let mut totals = Vec::new();
    for (index, path) in cpu_dirs {
        let cpuidle = path.join("cpuidle");
        let Ok(states) = std::fs::read_dir(&cpuidle) else {
            continue;
        };
        let mut total_us = 0u64;
        let mut saw_state = false;
        for state in states.filter_map(|e| e.ok()) {
            let name = state.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            if !name.starts_with("state") {
                continue;
            }
            let Ok(raw) = std::fs::read_to_string(state.path().join("time")) else {
                continue;
            };
            if let Ok(value) = raw.trim().parse::<u64>() {
                total_us = total_us.saturating_add(value);
                saw_state = true;
            }
        }
        if saw_state {
            totals.push((index, total_us));
        }
    }
    if totals.is_empty() {
        None
    } else {
        Some(totals)
    }
}

/// Compute per-core busy percentages from cpuidle idle-time deltas.
/// `elapsed_us` is the wall-clock interval between samples. Returns an empty
/// vector when the CPU set changed or the interval is non-positive.
pub fn cpuidle_utilization(
    prev: &[(u32, u64)],
    curr: &[(u32, u64)],
    elapsed_us: f64,
) -> Vec<f32> {
    if !elapsed_us.is_finite() || elapsed_us <= 0.0 || prev.len() != curr.len() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(curr.len());
    for ((cpu, curr_idle), (prev_cpu, prev_idle)) in curr.iter().zip(prev.iter()) {
        if cpu != prev_cpu {
            return Vec::new();
        }
        let idle_delta = curr_idle.saturating_sub(*prev_idle) as f64;
        let busy = (elapsed_us - idle_delta).clamp(0.0, elapsed_us);
        let pct = (busy / elapsed_us * 100.0) as f32;
        if !pct.is_finite() {
            return Vec::new();
        }
        out.push(pct.clamp(0.0, 100.0));
    }
    out
}

/// Parse a Linux/Android CPU list such as `0-7`, `0,2-3`, or `0` and return
/// the number of unique online CPUs.
pub fn parse_cpu_list_count(content: &str) -> Option<u32> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut count = 0u32;
    for part in trimmed.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if let Some((start, end)) = part.split_once('-') {
            let start = start.trim().parse::<u32>().ok()?;
            let end = end.trim().parse::<u32>().ok()?;
            if end < start {
                return None;
            }
            count = count.checked_add(end - start + 1)?;
        } else {
            part.parse::<u32>().ok()?;
            count = count.checked_add(1)?;
        }
    }
    (count > 0).then_some(count)
}

/// Read the online logical CPU count from `/sys/devices/system/cpu/online`.
pub fn read_online_cpu_count() -> Option<u32> {
    parse_cpu_list_count(&std::fs::read_to_string("/sys/devices/system/cpu/online").ok()?)
}

/// Parse `/proc/meminfo` into total/available/used percentage.
pub fn parse_meminfo(content: &str) -> Option<MemorySample> {
    let mut total_kb = None;
    let mut avail_kb = None;
    for line in content.lines() {
        let mut parts = line.split_whitespace();
        match parts.next() {
            Some("MemTotal:") => total_kb = parts.next().and_then(|v| v.parse::<u64>().ok()),
            Some("MemAvailable:") => avail_kb = parts.next().and_then(|v| v.parse::<u64>().ok()),
            _ => {}
        }
    }
    let total = total_kb?.checked_mul(1024)?;
    let available = avail_kb?.checked_mul(1024)?;
    if total == 0 {
        return None;
    }
    let available = available.min(total);
    let used = total - available;
    let used_pct = (used as f64 / total as f64 * 100.0) as f32;
    if !used_pct.is_finite() {
        return None;
    }
    Some(MemorySample {
        total_bytes: total,
        available_bytes: available,
        used_pct: used_pct.clamp(0.0, 100.0),
    })
}

/// Read memory metrics from `/proc/meminfo`, or `None` if unavailable.
pub fn read_memory() -> Option<MemorySample> {
    parse_meminfo(&std::fs::read_to_string("/proc/meminfo").ok()?)
}

/// Parse `/proc/net/dev` total (rx_bytes, tx_bytes), excluding loopback.
pub fn parse_net_dev(content: &str) -> Option<(u64, u64)> {
    let mut rx = 0u64;
    let mut tx = 0u64;
    let mut saw_interface = false;
    for line in content.lines().skip(2) {
        let Some((iface, data)) = line.split_once(':') else {
            continue;
        };
        if iface.trim() == "lo" {
            continue;
        }
        let fields: Vec<&str> = data.split_whitespace().collect();
        if fields.len() < 16 {
            continue;
        }
        if let (Ok(r), Ok(t)) = (fields[0].parse::<u64>(), fields[8].parse::<u64>()) {
            rx = rx.saturating_add(r);
            tx = tx.saturating_add(t);
            saw_interface = true;
        }
    }
    saw_interface.then_some((rx, tx))
}

/// Stateful network-rate sampler from `/proc/net/dev`.
#[derive(Debug, Default)]
pub struct NetworkSampler {
    prev: Option<(u64, u64, Instant)>,
}

impl NetworkSampler {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn sample(&mut self) -> NetSample {
        match std::fs::read_to_string("/proc/net/dev") {
            Ok(text) => self.sample_from_at(&text, Instant::now()),
            Err(_) => NetSample::default(),
        }
    }

    pub fn sample_from_at(&mut self, content: &str, now: Instant) -> NetSample {
        let Some((rx, tx)) = parse_net_dev(content) else {
            return NetSample::default();
        };
        let sample = match self.prev {
            Some((prev_rx, prev_tx, prev_at))
                if now >= prev_at && rx >= prev_rx && tx >= prev_tx =>
            {
                let elapsed = now.duration_since(prev_at).as_secs_f64();
                if elapsed > 0.0 {
                    let rx_rate = (rx - prev_rx) as f64 / elapsed;
                    let tx_rate = (tx - prev_tx) as f64 / elapsed;
                    if rx_rate.is_finite() && tx_rate.is_finite() {
                        NetSample {
                            rx_bytes_s: Some(rx_rate),
                            tx_bytes_s: Some(tx_rate),
                        }
                    } else {
                        NetSample::default()
                    }
                } else {
                    NetSample::default()
                }
            }
            _ => NetSample::default(),
        };
        self.prev = Some((rx, tx, now));
        sample
    }
}

/// Validate a temperature reading in degrees Celsius. Rejects non-finite and
/// physically implausible values instead of displaying them.
pub fn sanitize_temperature_c(raw: f32) -> Option<f32> {
    if !raw.is_finite() {
        return None;
    }
    if !(-40.0..=150.0).contains(&raw) {
        return None;
    }
    Some(raw)
}

/// Best-effort read of a readable Linux/Android thermal zone sensor. Returns
/// `None` when sysfs is unavailable or no plausible value can be read. No root
/// or special permission is required; unreadable zones are skipped.
pub fn read_thermal_zone_c() -> Option<f32> {
    let entries = std::fs::read_dir("/sys/class/thermal").ok()?;
    let mut zones: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with("thermal_zone"))
                .unwrap_or(false)
        })
        .collect();
    zones.sort();
    for zone in zones.into_iter().take(32) {
        let Ok(raw) = std::fs::read_to_string(zone.join("temp")) else {
            continue;
        };
        let Ok(value) = raw.trim().parse::<f64>() else {
            continue;
        };
        if !value.is_finite() {
            continue;
        }
        // sysfs thermal zones normally report millidegrees Celsius; tolerate
        // drivers that report tenths or whole degrees.
        let celsius = if value.abs() >= 1000.0 {
            value / 1000.0
        } else if value.abs() >= 100.0 {
            value / 10.0
        } else {
            value
        };
        if let Some(c) = sanitize_temperature_c(celsius as f32) {
            return Some(c);
        }
    }
    None
}

/// Convert a duration to milliseconds without overflow.
pub fn duration_ms(d: Duration) -> u64 {
    d.as_millis().min(u64::MAX as u128) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_aggregate_and_per_core_proc_stat() {
        let sample = "\
cpu  100 0 50 1000 20 0 0 0 0 0
cpu0 50 0 25 500 10 0 0 0 0 0
cpu1 50 0 25 500 10 0 0 0 0 0
intr 12345
";
        let snap = parse_proc_stat(sample);
        let agg = snap.aggregate.unwrap();
        assert_eq!(agg.total, 1170);
        assert_eq!(agg.idle, 1020);
        assert_eq!(snap.per_core.len(), 2);
        assert_eq!(snap.per_core[0].total, 585);
    }

    #[test]
    fn malformed_proc_stat_is_ignored() {
        let snap = parse_proc_stat("cpu\ngarbage line\ncpuX 1 2 3 4\ncpu0 1 2\n");
        assert!(snap.aggregate.is_none());
        assert!(snap.per_core.is_empty());
    }

    #[test]
    fn cpu_utilization_is_bounded_and_delta_based() {
        let prev = CpuTimes {
            total: 100,
            idle: 50,
        };
        let curr = CpuTimes {
            total: 200,
            idle: 100,
        };
        let pct = cpu_utilization(prev, curr).unwrap();
        assert!((pct - 50.0).abs() < 0.001, "pct={pct}");

        // Idle counter decreasing is invalid input; clamped to 100% busy.
        let weird = CpuTimes {
            total: 200,
            idle: 0,
        };
        assert_eq!(cpu_utilization(prev, weird), Some(100.0));

        // No elapsed CPU time -> unknown rather than fabricated 0%.
        assert_eq!(cpu_utilization(prev, prev), None);
    }

    #[test]
    fn cpu_sampler_requires_two_samples_and_reports_per_core() {
        let mut sampler = CpuSampler::new();
        let first = "\
cpu  100 0 0 100 0 0 0 0 0 0
cpu0 50 0 0 50 0 0 0 0 0 0
cpu1 50 0 0 50 0 0 0 0 0 0
";
        let initial = sampler.sample_from(first);
        assert!(initial.aggregate_pct.is_none());
        assert!(initial.per_core_pct.is_empty());

        let second = "\
cpu  150 0 0 150 0 0 0 0 0 0
cpu0 50 0 0 50 0 0 0 0 0 0
cpu1 100 0 0 50 0 0 0 0 0 0
";
        let measured = sampler.sample_from(second);
        assert_eq!(measured.aggregate_pct, Some(50.0));
        assert_eq!(measured.per_core_pct, vec![0.0, 100.0]);
        assert!(measured
            .per_core_pct
            .iter()
            .all(|v| (0.0..=100.0).contains(v)));
    }

    #[test]
    fn cpu_sampler_handles_missing_proc_stat() {
        let mut sampler = CpuSampler::new();
        let sample = sampler.sample_from("");
        assert!(sample.aggregate_pct.is_none());
        assert!(sample.per_core_pct.is_empty());
    }

    #[test]
    fn parses_memory_and_bounds_utilisation() {
        let mem = "MemTotal:       8000000 kB\nMemFree:        1000000 kB\nMemAvailable:   2000000 kB\n";
        let parsed = parse_meminfo(mem).unwrap();
        assert_eq!(parsed.total_bytes, 8_000_000 * 1024);
        assert_eq!(parsed.available_bytes, 2_000_000 * 1024);
        assert!((parsed.used_pct - 75.0).abs() < 0.001);
        assert!((0.0..=100.0).contains(&parsed.used_pct));

        // available > total clamps to 0% used rather than negative.
        let odd = "MemTotal: 1000 kB\nMemAvailable: 2000 kB\n";
        let parsed = parse_meminfo(odd).unwrap();
        assert_eq!(parsed.available_bytes, 1000 * 1024);
        assert_eq!(parsed.used_pct, 0.0);
    }

    #[test]
    fn missing_memory_fields_return_none() {
        assert!(parse_meminfo("MemFree: 100 kB\n").is_none());
        assert!(parse_meminfo("MemTotal: 0 kB\nMemAvailable: 0 kB\n").is_none());
    }

    #[test]
    fn parses_net_dev_and_measures_rates() {
        let text = "Inter-| Receive | Transmit\n face |bytes packets errs drop fifo frame compressed multicast|bytes packets errs drop fifo colls carrier compressed\n    lo: 999 1 0 0 0 0 0 0 999 1 0 0 0 0 0 0\n  eth0: 1000 10 0 0 0 0 0 0 2000 20 0 0 0 0 0 0\n";
        assert_eq!(parse_net_dev(text), Some((1000, 2000)));
        let mut sampler = NetworkSampler::new();
        let t0 = Instant::now();
        let first = sampler.sample_from_at(text, t0);
        assert!(first.rx_bytes_s.is_none());
        let text2 = "Inter-| Receive | Transmit\n face |bytes packets errs drop fifo frame compressed multicast|bytes packets errs drop fifo colls carrier compressed\n  eth0: 3000 10 0 0 0 0 0 0 5000 20 0 0 0 0 0 0\n";
        let second = sampler.sample_from_at(text2, t0 + Duration::from_secs(2));
        assert_eq!(second.rx_bytes_s, Some(1000.0));
        assert_eq!(second.tx_bytes_s, Some(1500.0));
    }

    #[test]
    fn cpuidle_utilization_uses_idle_deltas_and_bounds() {
        let prev = vec![(0, 1_000_000), (1, 500_000)];
        let curr = vec![(0, 1_500_000), (1, 1_500_000)];
        // 2s elapsed = 2,000,000 us; cpu0 idle delta 500k -> 75% busy,
        // cpu1 idle delta 1,000k -> 50% busy.
        let pct = cpuidle_utilization(&prev, &curr, 2_000_000.0);
        assert_eq!(pct.len(), 2);
        assert!((pct[0] - 75.0).abs() < 0.01, "cpu0={}", pct[0]);
        assert!((pct[1] - 50.0).abs() < 0.01, "cpu1={}", pct[1]);

        // Idle delta exceeding elapsed (counter anomaly) clamps to 0% busy.
        let weird = vec![(0, 9_000_000), (1, 9_000_000)];
        let pct = cpuidle_utilization(&prev, &weird, 1_000_000.0);
        assert_eq!(pct, vec![0.0, 0.0]);

        // Changed CPU set or non-positive interval returns unavailable.
        assert!(cpuidle_utilization(&prev, &curr[..1], 2_000_000.0).is_empty());
        assert!(cpuidle_utilization(&prev, &curr, 0.0).is_empty());
    }

    #[test]
    fn parses_online_cpu_lists() {
        assert_eq!(parse_cpu_list_count("0-7\n"), Some(8));
        assert_eq!(parse_cpu_list_count("0,2-3"), Some(3));
        assert_eq!(parse_cpu_list_count("0"), Some(1));
        assert_eq!(parse_cpu_list_count(""), None);
        assert_eq!(parse_cpu_list_count("3-1"), None);
        assert_eq!(parse_cpu_list_count("garbage"), None);
    }

    #[test]
    fn temperature_sanitisation_rejects_invalid_values() {
        assert_eq!(sanitize_temperature_c(31.5), Some(31.5));
        assert_eq!(sanitize_temperature_c(-20.0), Some(-20.0));
        assert_eq!(sanitize_temperature_c(f32::NAN), None);
        assert_eq!(sanitize_temperature_c(f32::INFINITY), None);
        assert_eq!(sanitize_temperature_c(-100.0), None);
        assert_eq!(sanitize_temperature_c(500.0), None);
    }
}
