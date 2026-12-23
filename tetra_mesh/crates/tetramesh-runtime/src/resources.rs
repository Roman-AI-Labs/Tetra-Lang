//! Resource budget management
//!
//! Implements the `ResourceBudgetManager` referenced in Section 36.5
//! ("Resource limits: per-job memory, CPU time, and output size caps enforced
//! by `ResourceBudgetManager`") and the resource metrics model of Section 35.5.
//!
//! Enforcement is application-level (not OS-level sandboxing). Jobs operate on
//! provided input buffers only; no file system or network access is permitted.

use serde::{Deserialize, Serialize};
use tetramesh_core::{DeviceId, ResourceBudget};
use tetramesh_transport::tmp::ThermalState;

/// Metrics describing the local device's available resources (Section 35.5).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceSnapshot {
    pub device_id: DeviceId,
    pub cpu: CpuMetrics,
    pub memory: MemoryMetrics,
    pub jobs: JobMetrics,
    pub network: NetworkMetrics,
    pub battery: Option<BatteryMetrics>,
    pub thermal: ThermalMetrics,
    pub worker_reliability: f64,
}

/// CPU metrics (Section 35.5).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CpuMetrics {
    pub available_pct: f32,
    pub core_count: u8,
    pub frequency_mhz: Option<Vec<u32>>,
    pub governor: Option<String>,
}

/// Memory metrics (Section 35.5).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryMetrics {
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub tetramesh_rss_bytes: u64,
}

/// Job metrics (Section 35.5).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobMetrics {
    pub active: usize,
    pub queued: usize,
    pub completed_total: u64,
    pub failed_total: u64,
}

/// Network metrics (Section 35.5).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkMetrics {
    pub rx_bytes_s: f64,
    pub tx_bytes_s: f64,
    pub latency_ms: f64,
}

/// Battery metrics (Section 35.5).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatteryMetrics {
    pub percentage: u8,
    pub health: Option<BatteryHealth>,
    pub charge_cycles: Option<u32>,
    pub is_charging: bool,
}

/// Battery health.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BatteryHealth {
    Good,
    Overheat,
    Dead,
    OverVoltage,
    UnspecifiedFailure,
    Cold,
    Unknown,
}

/// Thermal metrics (Section 35.5).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThermalMetrics {
    pub state: ThermalState,
    pub headroom: Option<f32>,
}

/// Reason a budget check failed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BudgetViolation {
    /// The job's memory budget exceeds the operation's declared maximum input size.
    InputTooLarge { limit: u64, actual: u64 },
    /// The job's output budget exceeds worker memory headroom.
    OutputTooLarge { limit: u64, actual: u64 },
    /// The requested CPU time exceeds the worker's available allowance.
    CpuTimeExceeded { limit_ms: u64, actual_ms: u64 },
    /// Battery is below the floor; remote jobs are suspended (Section 33.4).
    BatteryBelowFloor { floor_pct: u8, actual_pct: u8 },
    /// Thermal state is critical; running jobs must abort (Section 33.4).
    ThermalCritical,
    /// Worker memory headroom is insufficient for the estimated memory budget.
    InsufficientMemory { available: u64, required: u64 },
}

impl std::fmt::Display for BudgetViolation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BudgetViolation::InputTooLarge { limit, actual } => {
                write!(f, "input {actual} exceeds limit {limit}")
            }
            BudgetViolation::OutputTooLarge { limit, actual } => {
                write!(f, "output {actual} exceeds limit {limit}")
            }
            BudgetViolation::CpuTimeExceeded { limit_ms, actual_ms } => {
                write!(f, "cpu time {actual_ms}ms exceeds limit {limit_ms}ms")
            }
            BudgetViolation::BatteryBelowFloor { floor_pct, actual_pct } => {
                write!(f, "battery {actual_pct}% below floor {floor_pct}%")
            }
            BudgetViolation::ThermalCritical => write!(f, "thermal state critical"),
            BudgetViolation::InsufficientMemory { available, required } => {
                write!(f, "memory required {required} exceeds available {available}")
            }
        }
    }
}

/// Result of a budget admission check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BudgetDecision {
    Admitted,
    Rejected(BudgetViolation),
}

impl BudgetDecision {
    /// Whether the job was admitted.
    pub fn is_admitted(&self) -> bool {
        matches!(self, BudgetDecision::Admitted)
    }
}

/// Enforces per-job resource budgets (Section 36.5).
pub struct ResourceBudgetManager {
    /// Minimum battery percentage below which remote jobs are suspended.
    pub battery_floor_pct: u8,
    /// Safety margin subtracted from available memory before admitting a job.
    pub memory_safety_margin_bytes: u64,
}

impl ResourceBudgetManager {
    /// Create a manager with the default safety policy.
    pub fn new() -> Self {
        Self {
            battery_floor_pct: 20,
            memory_safety_margin_bytes: 32 * 1024 * 1024, // 32 MiB
        }
    }

    /// Create a manager with explicit policy values.
    pub fn with_policy(battery_floor_pct: u8, memory_safety_margin_bytes: u64) -> Self {
        Self {
            battery_floor_pct,
            memory_safety_margin_bytes,
        }
    }

    /// Check whether `budget` can be admitted given the current `snapshot`.
    ///
    /// `max_input_size` is the operation's declared input ceiling from the
    /// workload registry (Section 8.3); `None` means unbounded.
    pub fn check(
        &self,
        budget: &ResourceBudget,
        snapshot: &ResourceSnapshot,
        max_input_size: Option<u64>,
    ) -> BudgetDecision {
        // Thermal criticality suspends all compute (Section 33.4).
        if snapshot.thermal.state == ThermalState::Critical {
            return BudgetDecision::Rejected(BudgetViolation::ThermalCritical);
        }

        // Battery floor (mobile workers only; desktop snapshots have no battery).
        if let Some(battery) = &snapshot.battery {
            if !battery.is_charging && battery.percentage < self.battery_floor_pct {
                return BudgetDecision::Rejected(BudgetViolation::BatteryBelowFloor {
                    floor_pct: self.battery_floor_pct,
                    actual_pct: battery.percentage,
                });
            }
        }

        // Input size ceiling from the operation definition.
        if let Some(limit) = max_input_size {
            if budget.memory_bytes > limit {
                return BudgetDecision::Rejected(BudgetViolation::InputTooLarge {
                    limit,
                    actual: budget.memory_bytes,
                });
            }
        }

        // Memory headroom: the estimated working set plus a safety margin must
        // fit within currently available memory.
        let required = budget
            .memory_bytes
            .saturating_add(self.memory_safety_margin_bytes);
        if required > snapshot.memory.available_bytes {
            return BudgetDecision::Rejected(BudgetViolation::InsufficientMemory {
                available: snapshot.memory.available_bytes,
                required,
            });
        }

        // Output size must fit within the worker's memory headroom.
        if budget.output_size_bytes > snapshot.memory.available_bytes {
            return BudgetDecision::Rejected(BudgetViolation::OutputTooLarge {
                limit: snapshot.memory.available_bytes,
                actual: budget.output_size_bytes,
            });
        }

        BudgetDecision::Admitted
    }

    /// Enforce a job's CPU-time budget against a measured execution duration
    /// (Section 36.5: per-job CPU time caps). A budget of `0` means unlimited.
    pub fn check_cpu_time(&self, budget: &ResourceBudget, elapsed_ms: u64) -> BudgetDecision {
        if budget.cpu_time_ms > 0 && elapsed_ms > budget.cpu_time_ms {
            BudgetDecision::Rejected(BudgetViolation::CpuTimeExceeded {
                limit_ms: budget.cpu_time_ms,
                actual_ms: elapsed_ms,
            })
        } else {
            BudgetDecision::Admitted
        }
    }

    /// Whether remote dispatch should be suspended entirely for this snapshot
    /// (battery below floor or thermal critical).
    pub fn remote_dispatch_suspended(&self, snapshot: &ResourceSnapshot) -> bool {
        if snapshot.thermal.state == ThermalState::Critical {
            return true;
        }
        if let Some(battery) = &snapshot.battery {
            if !battery.is_charging && battery.percentage < self.battery_floor_pct {
                return true;
            }
        }
        false
    }
}

impl Default for ResourceBudgetManager {
    fn default() -> Self {
        Self::new()
    }
}

/// Construct a desktop snapshot (no battery) with the given memory availability.
pub fn desktop_snapshot(device_id: DeviceId, available_bytes: u64) -> ResourceSnapshot {
    ResourceSnapshot {
        device_id,
        cpu: CpuMetrics {
            available_pct: 100.0,
            core_count: 8,
            frequency_mhz: None,
            governor: None,
        },
        memory: MemoryMetrics {
            total_bytes: available_bytes,
            available_bytes,
            tetramesh_rss_bytes: 0,
        },
        jobs: JobMetrics {
            active: 0,
            queued: 0,
            completed_total: 0,
            failed_total: 0,
        },
        network: NetworkMetrics {
            rx_bytes_s: 0.0,
            tx_bytes_s: 0.0,
            latency_ms: 0.0,
        },
        battery: None,
        thermal: ThermalMetrics {
            state: ThermalState::Normal,
            headroom: None,
        },
        worker_reliability: 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn budget(memory: u64, output: u64) -> ResourceBudget {
        ResourceBudget {
            cpu_time_ms: 1000,
            memory_bytes: memory,
            output_size_bytes: output,
        }
    }

    #[test]
    fn test_admit_within_limits() {
        let mgr = ResourceBudgetManager::new();
        let snap = desktop_snapshot(DeviceId("dev".into()), 1_000_000_000);
        assert!(mgr.check(&budget(1024, 1024), &snap, None).is_admitted());
    }

    #[test]
    fn test_reject_input_too_large() {
        let mgr = ResourceBudgetManager::new();
        let snap = desktop_snapshot(DeviceId("dev".into()), 1_000_000_000);
        let decision = mgr.check(&budget(2048, 1024), &snap, Some(1024));
        assert!(matches!(
            decision,
            BudgetDecision::Rejected(BudgetViolation::InputTooLarge { .. })
        ));
    }

    #[test]
    fn test_reject_thermal_critical() {
        let mgr = ResourceBudgetManager::new();
        let mut snap = desktop_snapshot(DeviceId("dev".into()), 1_000_000_000);
        snap.thermal.state = ThermalState::Critical;
        assert!(mgr.remote_dispatch_suspended(&snap));
        let decision = mgr.check(&budget(1024, 1024), &snap, None);
        assert!(matches!(
            decision,
            BudgetDecision::Rejected(BudgetViolation::ThermalCritical)
        ));
    }

    #[test]
    fn test_cpu_time_budget_enforced() {
        let mgr = ResourceBudgetManager::new();
        let b = budget(1024, 1024);
        assert!(mgr.check_cpu_time(&b, 500).is_admitted());
        assert!(matches!(
            mgr.check_cpu_time(&b, 1001),
            BudgetDecision::Rejected(BudgetViolation::CpuTimeExceeded { .. })
        ));
    }

    #[test]
    fn test_reject_battery_below_floor() {
        let mgr = ResourceBudgetManager::with_policy(20, 0);
        let mut snap = desktop_snapshot(DeviceId("dev".into()), 1_000_000_000);
        snap.battery = Some(BatteryMetrics {
            percentage: 10,
            health: Some(BatteryHealth::Good),
            charge_cycles: None,
            is_charging: false,
        });
        let decision = mgr.check(&budget(1024, 1024), &snap, None);
        assert!(matches!(
            decision,
            BudgetDecision::Rejected(BudgetViolation::BatteryBelowFloor { .. })
        ));
        assert!(mgr.remote_dispatch_suspended(&snap));
    }
}
