//! Android resource protection (Section 22).
//!
//! Android devices have constrained battery, thermal, and memory budgets
//! compared to desktop platforms. [`AndroidResourceGuards`] models the guard
//! configuration (Section 22.2) and the decision logic (Section 22.3) that the
//! Kotlin `ResourceProtectionManager` feeds. The guard *values* (battery %,
//! thermal headroom, memory ratio) are read by Kotlin via the public Android
//! APIs and Shizuku telemetry; this module owns the pure policy.

use serde::{Deserialize, Serialize};
use tetramesh_transport::tmp::ThermalState;

use crate::shizuku::ShizukuMode;

/// Guard thresholds (Section 22.2), with the documented defaults.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AndroidResourceGuards {
    /// Suspend all jobs below this battery percentage. Default: 15%.
    pub battery_floor_pct: u8,
    /// True when Android battery saver mode is active (read from PowerManager).
    pub battery_saver_mode: bool,
    /// Thermal headroom below which CPU-bound jobs are rejected. Default: 0.3.
    pub thermal_suspend_threshold: f32,
    /// Thermal headroom below which all running jobs abort. Default: 0.1.
    pub thermal_critical_threshold: f32,
    /// Memory-usage ratio above which jobs are rejected. Default: 0.85.
    pub memory_pressure_threshold: f32,
    /// Memory-usage ratio at/above which everything aborts. Default: 0.95.
    pub memory_critical_threshold: f32,
    /// Maximum concurrent local jobs. Default: 2.
    pub max_concurrent_local_jobs: usize,
    /// Maximum concurrent network connections. Default: 4.
    pub max_network_connections: usize,
}

impl Default for AndroidResourceGuards {
    fn default() -> Self {
        Self {
            battery_floor_pct: 15,
            battery_saver_mode: false,
            thermal_suspend_threshold: 0.3,
            thermal_critical_threshold: 0.1,
            memory_pressure_threshold: 0.85,
            memory_critical_threshold: 0.95,
            max_concurrent_local_jobs: 2,
            max_network_connections: 4,
        }
    }
}

/// A live reading of the device's resource state, supplied by Kotlin.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceReading {
    /// Battery percentage 0-100 (public API).
    pub battery_pct: u8,
    /// Whether the device is charging (exempts the battery floor).
    pub is_charging: bool,
    /// Whether battery saver mode is active (PowerManager).
    pub battery_saver_mode: bool,
    /// Thermal state (public API, enum).
    pub thermal_state: ThermalState,
    /// Thermal headroom 0.0-1.0, only when `shizuku_mode >= STANDARD`
    /// (Section 17.2). `None` means use the enum comparison instead.
    pub thermal_headroom: Option<f32>,
    /// Memory-usage ratio 0.0-1.0 (used / total).
    pub memory_used_ratio: f32,
    /// Shizuku mode, so the policy knows which thermal signal to trust.
    pub shizuku_mode: ShizukuMode,
    /// Device temperature in degrees Celsius when the public Android battery
    /// broadcast supplies it; `None` when unavailable (never fabricated).
    #[serde(default)]
    pub temperature_c: Option<f32>,
    /// Cumulative bytes received across network interfaces from Android
    /// `TrafficStats` (permission-free public API). Optional and
    /// backward-compatible; used as a fallback when `/proc/net/dev` is
    /// restricted by SELinux. The native side converts deltas to rates.
    #[serde(default)]
    pub network_rx_bytes_total: Option<u64>,
    /// Cumulative bytes transmitted across network interfaces from Android
    /// `TrafficStats`. Optional; `None` when unavailable.
    #[serde(default)]
    pub network_tx_bytes_total: Option<u64>,
}

/// Whether a job is CPU-bound or lightweight (Section 22.3 row 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobWeight {
    /// CPU-bound: rejected under thermal pressure.
    CpuBound,
    /// Lightweight (checksum, compression): accepted under thermal pressure.
    Lightweight,
}

/// What the guard decided (Sections 22.3, 22.4).
///
/// Uses struct variants (rather than newtype variants) because serde's
/// internally-tagged representation cannot serialise a newtype variant that
/// wraps a bare string; a `reason` field keeps the JSON unambiguous for the
/// Kotlin `ResourceProtectionManager` and never fabricates a "healthy" verdict.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "verdict", rename_all = "snake_case")]
pub enum ResourceVerdict {
    /// Fully healthy: accept jobs normally.
    Healthy,
    /// Battery saver active: deprioritise remote jobs, keep local ones (22.3).
    Degraded { reason: String },
    /// Reject this specific job (e.g. CPU-bound work under thermal or memory
    /// pressure) while lightweight work may still be admitted.
    Rejected { reason: String },
    /// Suspend: reject incoming jobs and cancel queued jobs (22.3).
    Suspend { reason: String },
}

impl ResourceVerdict {
    /// Whether incoming jobs should be accepted.
    pub fn accepts_jobs(&self) -> bool {
        matches!(
            self,
            ResourceVerdict::Healthy | ResourceVerdict::Degraded { .. }
        )
    }

    /// The human-readable reason, if any.
    pub fn reason(&self) -> Option<&str> {
        match self {
            ResourceVerdict::Healthy => None,
            ResourceVerdict::Degraded { reason }
            | ResourceVerdict::Rejected { reason }
            | ResourceVerdict::Suspend { reason } => Some(reason),
        }
    }
}

impl AndroidResourceGuards {
    /// Evaluate the overall device resource verdict (Section 22.4 `evaluate()`).
    ///
    /// Order matters and mirrors the reference implementation: battery floor,
    /// then memory-critical, then saver mode, else healthy.
    pub fn evaluate(&self, reading: &ResourceReading) -> ResourceVerdict {
        if !reading.is_charging && reading.battery_pct < self.battery_floor_pct {
            return ResourceVerdict::Suspend {
                reason: format!(
                    "Battery {}% below floor {}%",
                    reading.battery_pct, self.battery_floor_pct
                ),
            };
        }
        if reading.memory_used_ratio > self.memory_critical_threshold {
            return ResourceVerdict::Suspend {
                reason: format!("Memory critical ({:.0}% used)", reading.memory_used_ratio * 100.0),
            };
        }
        if reading.battery_saver_mode {
            return ResourceVerdict::Degraded {
                reason: "Battery saver active".into(),
            };
        }
        ResourceVerdict::Healthy
    }

    /// Decide whether a specific job may run, given its weight (Section 22.3).
    pub fn admit_job(&self, reading: &ResourceReading, weight: JobWeight) -> ResourceVerdict {
        let base = self.evaluate(reading);
        if !base.accepts_jobs() {
            return base;
        }

        // Thermal handling. With Shizuku STANDARD+ we use headroom; otherwise
        // the basic enum comparison (Section 17.2).
        let thermal_throttled = if reading.shizuku_mode.telemetry_available() {
            reading
                .thermal_headroom
                .map(|h| h < self.thermal_suspend_threshold)
                .unwrap_or(false)
        } else {
            matches!(reading.thermal_state, ThermalState::Throttling | ThermalState::Critical)
        };

        if thermal_throttled {
            // Reject CPU-bound jobs, accept lightweight ones (Section 22.3).
            if weight == JobWeight::CpuBound {
                return ResourceVerdict::Rejected {
                    reason: "Thermal throttling: CPU-bound job rejected".into(),
                };
            }
        }

        // Memory pressure (non-critical): reject only if it exceeds the
        // pressure threshold AND the base verdict is otherwise healthy.
        if reading.memory_used_ratio > self.memory_pressure_threshold
            && weight == JobWeight::CpuBound
        {
            return ResourceVerdict::Rejected {
                reason: "Memory pressure: CPU-bound job rejected".into(),
            };
        }

        base
    }

    /// Whether running jobs must be aborted immediately (Sections 22.3, 22.4:
    /// memory > 95% or thermal headroom < critical threshold).
    pub fn must_abort(&self, reading: &ResourceReading) -> bool {
        if reading.memory_used_ratio > self.memory_critical_threshold {
            return true;
        }
        if reading.shizuku_mode.telemetry_available() {
            if let Some(h) = reading.thermal_headroom {
                if h < self.thermal_critical_threshold {
                    return true;
                }
            }
        }
        matches!(reading.thermal_state, ThermalState::Critical)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(battery: u8, mem: f32, saver: bool) -> ResourceReading {
        ResourceReading {
            battery_pct: battery,
            is_charging: false,
            battery_saver_mode: saver,
            thermal_state: ThermalState::Normal,
            thermal_headroom: None,
            memory_used_ratio: mem,
            shizuku_mode: ShizukuMode::Standard,
            temperature_c: None,
            network_rx_bytes_total: None,
            network_tx_bytes_total: None,
        }
    }

    #[test]
    fn healthy_when_all_nominal() {
        let g = AndroidResourceGuards::default();
        assert_eq!(g.evaluate(&reading(80, 0.4, false)), ResourceVerdict::Healthy);
    }

    #[test]
    fn verdict_serialises_with_reason() {
        // Regression: an internally-tagged *newtype* variant wrapping a string
        // cannot be serialised by serde, which previously made `update_resources`
        // silently fall back to a fabricated "healthy". Struct variants (with a
        // `reason` field) serialise correctly.
        let g = AndroidResourceGuards::default();

        let healthy = serde_json::to_string(&g.evaluate(&reading(80, 0.4, false))).unwrap();
        assert_eq!(healthy, "{\"verdict\":\"healthy\"}");

        let suspend = serde_json::to_string(&g.evaluate(&reading(10, 0.4, false))).unwrap();
        assert!(suspend.contains("\"verdict\":\"suspend\""), "{suspend}");
        assert!(suspend.contains("\"reason\""), "{suspend}");

        let degraded = serde_json::to_string(&g.evaluate(&reading(80, 0.4, true))).unwrap();
        assert!(degraded.contains("\"verdict\":\"degraded\""), "{degraded}");
        assert!(degraded.contains("\"reason\""), "{degraded}");

        // Round-trips back to the same verdict.
        let back: ResourceVerdict = serde_json::from_str(&suspend).unwrap();
        assert!(matches!(back, ResourceVerdict::Suspend { .. }));
        assert_eq!(back.reason(), Some("Battery 10% below floor 15%"));
    }

    #[test]
    fn low_battery_suspends() {
        let g = AndroidResourceGuards::default();
        let v = g.evaluate(&reading(10, 0.4, false));
        assert!(matches!(v, ResourceVerdict::Suspend { .. }));
        assert!(!v.accepts_jobs());
    }

    #[test]
    fn charging_exempts_battery_floor() {
        let g = AndroidResourceGuards::default();
        let mut r = reading(5, 0.4, false);
        r.is_charging = true;
        assert_eq!(g.evaluate(&r), ResourceVerdict::Healthy);
    }

    #[test]
    fn memory_critical_suspends() {
        let g = AndroidResourceGuards::default();
        let v = g.evaluate(&reading(80, 0.97, false));
        assert!(matches!(v, ResourceVerdict::Suspend { .. }));
        assert!(g.must_abort(&reading(80, 0.97, false)));
    }

    #[test]
    fn battery_saver_degrades() {
        let g = AndroidResourceGuards::default();
        let v = g.evaluate(&reading(80, 0.4, true));
        assert!(matches!(v, ResourceVerdict::Degraded { .. }));
        assert!(v.accepts_jobs());
    }

    #[test]
    fn thermal_headroom_rejects_cpu_bound_only() {
        let g = AndroidResourceGuards::default();
        let mut r = reading(80, 0.4, false);
        r.thermal_headroom = Some(0.2); // below 0.3 suspend threshold
        let verdict = g.admit_job(&r, JobWeight::CpuBound);
        assert!(matches!(verdict, ResourceVerdict::Rejected { .. }));
        assert!(!verdict.accepts_jobs());
        // Lightweight job still accepted under thermal pressure.
        assert_eq!(g.admit_job(&r, JobWeight::Lightweight), ResourceVerdict::Healthy);
    }

    #[test]
    fn thermal_enum_used_without_shizuku() {
        let g = AndroidResourceGuards::default();
        let mut r = reading(80, 0.4, false);
        r.shizuku_mode = ShizukuMode::Unavailable;
        r.thermal_state = ThermalState::Throttling;
        let verdict = g.admit_job(&r, JobWeight::CpuBound);
        assert!(matches!(verdict, ResourceVerdict::Rejected { .. }));
        assert!(!verdict.accepts_jobs());
    }

    #[test]
    fn thermal_critical_headroom_aborts() {
        let g = AndroidResourceGuards::default();
        let mut r = reading(80, 0.4, false);
        r.thermal_headroom = Some(0.05); // below critical 0.1
        assert!(g.must_abort(&r));
    }

    #[test]
    fn memory_pressure_rejects_cpu_bound() {
        let g = AndroidResourceGuards::default();
        let r = reading(80, 0.90, false); // above 0.85, below 0.95
        let verdict = g.admit_job(&r, JobWeight::CpuBound);
        assert!(matches!(verdict, ResourceVerdict::Rejected { .. }));
        assert!(!verdict.accepts_jobs());
        assert_eq!(g.admit_job(&r, JobWeight::Lightweight), ResourceVerdict::Healthy);
    }
}

