//! Real local resource telemetry (Section 29.2).
//!
//! On Linux (including Android hosts during tests) values are read from
//! procfs: `/proc/stat` (system CPU), `/proc/self/stat` (process CPU),
//! `/proc/meminfo` (available memory), `/proc/self/status` (RSS), and
//! `/proc/net/dev` (network byte counters). No values are fabricated: when a
//! source is unavailable on the current platform the corresponding field is
//! zero and the dashboard is expected to treat it as unmeasured/unknown.

use std::time::Instant;

/// One measured telemetry sample.
#[derive(Debug, Clone, Default)]
pub struct TelemetrySample {
    pub cpu_usage_pct: f32,
    pub cpu_usage_system_pct: f32,
    pub memory_rss_bytes: u64,
    pub memory_total_bytes: u64,
    pub memory_available_bytes: u64,
    pub memory_usage_pct: Option<f32>,
    pub network_rx_bytes_s: f64,
    pub network_tx_bytes_s: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct CpuTimes {
    total: u64,
    idle: u64,
}

/// Stateful sampler computing deltas between calls.
#[derive(Debug, Default)]
pub struct LocalTelemetrySampler {
    prev_cpu: Option<CpuTimes>,
    prev_proc_ticks: Option<u64>,
    prev_net: Option<(u64, u64)>,
    prev_at: Option<Instant>,
}

impl LocalTelemetrySampler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Take a new measured sample.
    pub fn sample(&mut self) -> TelemetrySample {
        let now = Instant::now();
        let elapsed_s = self
            .prev_at
            .map(|prev| now.duration_since(prev).as_secs_f64())
            .unwrap_or(0.0);

        let cpu_times = read_proc_stat().unwrap_or_default();
        let system_pct = match self.prev_cpu {
            Some(prev) if cpu_times.total > prev.total => {
                let total_delta = cpu_times.total - prev.total;
                let idle_delta = cpu_times.idle.saturating_sub(prev.idle);
                let busy = total_delta.saturating_sub(idle_delta);
                (busy as f64 / total_delta as f64 * 100.0) as f32
            }
            _ => 0.0,
        };
        self.prev_cpu = Some(cpu_times);

        let proc_ticks = read_process_cpu_ticks().unwrap_or(0);
        let process_pct = match (self.prev_proc_ticks, elapsed_s > 0.0) {
            (Some(prev), true) if proc_ticks >= prev => {
                let ticks = proc_ticks - prev;
                let hz = clock_ticks_per_sec();
                (ticks as f64 / hz / elapsed_s * 100.0) as f32
            }
            _ => 0.0,
        };
        self.prev_proc_ticks = Some(proc_ticks);

        let net = read_net_dev().unwrap_or((0, 0));
        let (rx_rate, tx_rate) = match (self.prev_net, elapsed_s > 0.0) {
            (Some((prx, ptx)), true) if net.0 >= prx && net.1 >= ptx => (
                (net.0 - prx) as f64 / elapsed_s,
                (net.1 - ptx) as f64 / elapsed_s,
            ),
            _ => (0.0, 0.0),
        };
        self.prev_net = Some(net);
        self.prev_at = Some(now);

        let (total_mem, available_mem) = read_meminfo().unwrap_or((0, 0));
        let memory_usage_pct = if total_mem > 0 {
            let available = available_mem.min(total_mem);
            let used = total_mem.saturating_sub(available);
            let pct = (used as f64 / total_mem as f64 * 100.0) as f32;
            pct.is_finite().then(|| pct.clamp(0.0, 100.0))
        } else {
            None
        };
        TelemetrySample {
            cpu_usage_pct: process_pct.clamp(0.0, 100.0),
            cpu_usage_system_pct: system_pct.clamp(0.0, 100.0),
            memory_rss_bytes: read_process_rss().unwrap_or(0),
            memory_total_bytes: total_mem,
            memory_available_bytes: available_mem,
            memory_usage_pct,
            network_rx_bytes_s: rx_rate,
            network_tx_bytes_s: tx_rate,
        }
    }
}

fn clock_ticks_per_sec() -> f64 {
    #[cfg(unix)]
    {
        // SAFETY: sysconf(_SC_CLK_TCK) has no pointer arguments and returns a
        // positive ticks-per-second value (or -1 on error).
        // SAFETY: `sysconf` with `_SC_CLK_TCK` is a pure libc query taking no
        // pointers and returning a process-independent scalar.
        let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
        if ticks > 0 {
            ticks as f64
        } else {
            100.0
        }
    }
    #[cfg(not(unix))]
    {
        100.0
    }
}

/// Parse `/proc/stat` aggregate CPU line.
fn parse_proc_stat(content: &str) -> Option<CpuTimes> {
    let line = content.lines().find(|l| l.starts_with("cpu "))?;
    let nums: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .filter_map(|v| v.parse::<u64>().ok())
        .collect();
    if nums.len() < 4 {
        return None;
    }
    let total: u64 = nums.iter().sum();
    let idle = nums[3] + nums.get(4).copied().unwrap_or(0);
    Some(CpuTimes { total, idle })
}

fn read_proc_stat() -> Option<CpuTimes> {
    parse_proc_stat(&std::fs::read_to_string("/proc/stat").ok()?)
}

/// Parse `/proc/self/stat` utime+stime clock ticks.
pub(crate) fn parse_process_cpu_ticks(content: &str) -> Option<u64> {
    let rparen = content.rfind(')')?;
    let rest = content.get(rparen + 1..)?.trim();
    let fields: Vec<&str> = rest.split_whitespace().collect();
    // After comm, token 0 is field 3 (state); utime is field 14 (index 11),
    // stime is field 15 (index 12).
    let utime = fields.get(11)?.parse::<u64>().ok()?;
    let stime = fields.get(12)?.parse::<u64>().ok()?;
    Some(utime.saturating_add(stime))
}

fn read_process_cpu_ticks() -> Option<u64> {
    parse_process_cpu_ticks(&std::fs::read_to_string("/proc/self/stat").ok()?)
}

/// Parse `/proc/meminfo` returning (MemTotal, MemAvailable) in bytes.
pub(crate) fn parse_meminfo(content: &str) -> Option<(u64, u64)> {
    let mut total_kb = None;
    let mut avail_kb = None;
    for line in content.lines() {
        let mut parts = line.split_whitespace();
        match parts.next() {
            Some("MemTotal:") => total_kb = parts.next().and_then(|v| v.parse::<u64>().ok()),
            Some("MemAvailable:") => {
                avail_kb = parts.next().and_then(|v| v.parse::<u64>().ok())
            }
            _ => {}
        }
    }
    Some((total_kb? * 1024, avail_kb? * 1024))
}

fn read_meminfo() -> Option<(u64, u64)> {
    parse_meminfo(&std::fs::read_to_string("/proc/meminfo").ok()?)
}

/// Parse `/proc/self/status` VmRSS in bytes.
pub(crate) fn parse_process_rss(content: &str) -> Option<u64> {
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let kb = rest.split_whitespace().next()?.parse::<u64>().ok()?;
            return Some(kb * 1024);
        }
    }
    None
}

fn read_process_rss() -> Option<u64> {
    parse_process_rss(&std::fs::read_to_string("/proc/self/status").ok()?)
}

/// Parse `/proc/net/dev` returning total (rx_bytes, tx_bytes) excluding lo.
pub(crate) fn parse_net_dev(content: &str) -> Option<(u64, u64)> {
    let mut rx = 0u64;
    let mut tx = 0u64;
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
        }
    }
    Some((rx, tx))
}

fn read_net_dev() -> Option<(u64, u64)> {
    parse_net_dev(&std::fs::read_to_string("/proc/net/dev").ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc_stat_cpu_line() {
        let sample = "cpu  100 0 50 1000 20 0 0 0 0 0\ncpu0 50 0 25 500 10 0 0 0 0 0\n";
        let parsed = parse_proc_stat(sample).unwrap();
        assert_eq!(parsed.total, 1170);
        assert_eq!(parsed.idle, 1020);
    }

    #[test]
    fn parses_process_cpu_ticks_after_comm_with_spaces() {
        // Field 3 is `S`; fields 14/15 are utime=10 and stime=7.
        let sample = "1234 (my proc) S 1 1 1 0 -1 0 0 0 0 0 10 7 0 0";
        assert_eq!(parse_process_cpu_ticks(sample), Some(17));
    }

    #[test]
    fn parses_meminfo_and_rss_and_net_dev() {
        let mem = "MemTotal:       8000000 kB\nMemFree:        1000000 kB\nMemAvailable:   4000000 kB\n";
        assert_eq!(parse_meminfo(mem), Some((8_000_000 * 1024, 4_000_000 * 1024)));
        let status = "Name:\ttetramesh\nVmRSS:\t    2048 kB\n";
        assert_eq!(parse_process_rss(status), Some(2048 * 1024));
        let net = "Inter-|   Receive                                                |  Transmit\n face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed\n    lo: 999 1 0 0 0 0 0 0 999 1 0 0 0 0 0 0\n  eth0: 1000 10 0 0 0 0 0 0 2000 20 0 0 0 0 0 0\n";
        assert_eq!(parse_net_dev(net), Some((1000, 2000)));
    }

    #[test]
    fn sampler_returns_measured_system_values_on_linux() {
        let mut sampler = LocalTelemetrySampler::new();
        let first = sampler.sample();
        let second = sampler.sample();
        if cfg!(target_os = "linux") {
            assert!(first.memory_available_bytes > 0);
            assert!(first.memory_rss_bytes > 0);
            assert!(second.cpu_usage_system_pct >= 0.0);
        }
    }
}
