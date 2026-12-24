//! Cost model for job scheduling
//!
//! Implements the cost model and decision thresholds as described in Sections 6.1-6.4
//! of the TetraMesh Architecture document.
//!
//! The cost model reuses the wire-level `Architecture`/`ThermalState`/`ExecutionMode`
//! types from `tetramesh-transport`/`tetramesh-core` rather than defining parallel
//! enums, so a single source of truth exists for the scheduler's inputs.

use tetramesh_core::ExecutionMode;
pub use tetramesh_transport::tmp::{Architecture, ThermalState};

/// Scheduling input for cost model calculation (Section 6.1)
#[derive(Debug, Clone)]
pub struct SchedulingInput {
    pub local_cpu_available: f64,
    pub local_memory_available: u64,
    pub local_workload: usize,
    pub local_architecture: Architecture,
    pub remote_cpu_available: f64,
    pub remote_memory_available: u64,
    pub remote_workload: usize,
    pub remote_architecture: Architecture,
    pub remote_battery_pct: Option<u8>,
    pub remote_thermal_state: ThermalState,
    pub remote_worker_reliability: f64,
    pub network_latency_ms: f64,
    pub transfer_throughput_bytes_s: f64,
    pub estimated_local_execution_ms: f64,
    pub estimated_remote_execution_ms: f64,
    pub input_size_bytes: u64,
    pub output_size_bytes: u64,
    pub execution_mode: ExecutionMode,
    /// Whether the job's operation is present in the remote allowlist (Section 8.3).
    pub operation_in_remote_allowlist: bool,
    /// The job's memory budget, checked against `remote_memory_available` (Section 6.4).
    pub job_memory_budget_bytes: u64,
}

/// Number of worker threads assumed for remote queue-delay estimation (Section 6.2).
pub const REMOTE_WORKER_THREADS: f64 = 4.0;

/// Constant scheduling overhead in milliseconds (Section 6.2).
pub const SCHEDULING_OVERHEAD_MS: f64 = 5.0;

/// Constant result-verification overhead in milliseconds (Section 6.2).
pub const VERIFICATION_OVERHEAD_MS: f64 = 2.0;

/// Minimum admissible speedup before a remote recommendation is made (Section 6.3).
pub const REMOTE_RECOMMENDED_THRESHOLD: f64 = 1.2;

/// Minimum admissable speedup before remote is *strongly* recommended (Section 6.3).
pub const REMOTE_STRONG_THRESHOLD: f64 = 2.0;

/// Speedup floor below which remote is treated as local-only (Section 6.3).
pub const LOCAL_ONLY_THRESHOLD: f64 = 1.0;

/// Speedup floor below which remote is outright rejected (Section 6.3).
pub const REJECT_REMOTE_THRESHOLD: f64 = 0.8;

/// Minimum battery percentage for a viable remote worker (Section 6.4).
pub const MIN_REMOTE_BATTERY_PCT: u8 = 15;

/// Minimum reliability for a viable remote worker (Section 6.4).
pub const MIN_REMOTE_RELIABILITY: f64 = 0.5;

/// Cost model result
#[derive(Debug, Clone)]
pub struct CostModelResult {
    pub local_cost_ms: f64,
    pub remote_cost_ms: f64,
    pub speedup: f64,
    pub recommended_execution: ExecutionRecommendation,
}

/// Execution recommendation
#[derive(Debug, Clone, PartialEq)]
pub enum ExecutionRecommendation {
    LocalOnly,
    RemoteRecommended,
    RemoteStronglyRecommended,
    Marginal,
    RejectRemote(String),
}

impl CostModelResult {
    /// Calculate speedup ratio (measured ratio, not a theoretical estimate; Section 1.6).
    pub fn speedup(&self) -> f64 {
        if self.remote_cost_ms > 0.0 {
            self.local_cost_ms / self.remote_cost_ms
        } else {
            f64::INFINITY
        }
    }
}

/// Business reasons why a remote worker is inadmissible (Section 6.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteRejection {
    BatteryTooLow,
    ThermalThrottling,
    InsufficientMemory,
    UnreliableWorker,
    OperationNotAllowed,
    LocalOnlyMode,
}

impl RemoteRejection {
    pub fn reason(&self) -> String {
        match self {
            RemoteRejection::BatteryTooLow => "remote battery below safe threshold".into(),
            RemoteRejection::ThermalThrottling => "remote device is throttling".into(),
            RemoteRejection::InsufficientMemory => "remote lacks required memory".into(),
            RemoteRejection::UnreliableWorker => "remote reliability below threshold".into(),
            RemoteRejection::OperationNotAllowed => "operation not in remote allowlist".into(),
            RemoteRejection::LocalOnlyMode => "execution mode forbids remote".into(),
        }
    }
}

/// Return the first business rule (Section 6.4) that forbids remote execution, if any.
pub fn reject_remote_reason(input: &SchedulingInput) -> Option<RemoteRejection> {
    if matches!(input.execution_mode, ExecutionMode::LocalOnly) {
        return Some(RemoteRejection::LocalOnlyMode);
    }
    if let Some(battery) = input.remote_battery_pct {
        if battery < MIN_REMOTE_BATTERY_PCT {
            return Some(RemoteRejection::BatteryTooLow);
        }
    }
    if matches!(
        input.remote_thermal_state,
        ThermalState::Throttling | ThermalState::Critical
    ) {
        return Some(RemoteRejection::ThermalThrottling);
    }
    if input.remote_memory_available < input.job_memory_budget_bytes {
        return Some(RemoteRejection::InsufficientMemory);
    }
    if input.remote_worker_reliability < MIN_REMOTE_RELIABILITY {
        return Some(RemoteRejection::UnreliableWorker);
    }
    if !input.operation_in_remote_allowlist {
        return Some(RemoteRejection::OperationNotAllowed);
    }
    None
}

/// Check if remote execution must be rejected based on the Section 6.4 rules.
pub fn should_reject_remote(input: &SchedulingInput) -> bool {
    reject_remote_reason(input).is_some()
}

/// Compute cost model for a job (Section 6.2).
pub fn compute_cost_model(input: &SchedulingInput) -> CostModelResult {
    // L_cost = estimated_local_execution_ms + scheduling_overhead(5ms)
    let local_cost = input.estimated_local_execution_ms + SCHEDULING_OVERHEAD_MS;

    // transfer_overhead = (input_size + output_size) / throughput * 1000
    let throughput = input.transfer_throughput_bytes_s.max(1.0);
    let transfer_overhead =
        (input.input_size_bytes + input.output_size_bytes) as f64 / throughput * 1000.0;

    // queue_delay = remote_workload * avg_job_duration / remote_worker_threads
    let queue_delay = input.remote_workload as f64 * input.estimated_remote_execution_ms
        / REMOTE_WORKER_THREADS;

    // R_cost = transfer_overhead + estimated_remote_execution + queue_delay
    //          + verification_overhead + measured network round-trip latency
    let latency_overhead = input.network_latency_ms.max(0.0);
    let remote_cost = transfer_overhead
        + input.estimated_remote_execution_ms
        + queue_delay
        + VERIFICATION_OVERHEAD_MS
        + latency_overhead;

    // D_cost = R_cost + scheduling_overhead(5ms)
    let remote_cost = remote_cost + SCHEDULING_OVERHEAD_MS;

    let speedup = if remote_cost > 0.0 {
        local_cost / remote_cost
    } else {
        f64::INFINITY
    };
    
    let recommended_execution = determine_recommendation(input, speedup);

    CostModelResult {
        local_cost_ms: local_cost,
        remote_cost_ms: remote_cost,
        speedup,
        recommended_execution,
    }
}

/// Determine execution recommendation based on speedup and conditions (Section 6.3).
fn determine_recommendation(input: &SchedulingInput, speedup: f64) -> ExecutionRecommendation {
    // LocalOnly is an explicit user override (Section 6.5): never dispatch remotely.
    if matches!(input.execution_mode, ExecutionMode::LocalOnly) {
        return ExecutionRecommendation::LocalOnly;
    }

    // RemoteOnly is a user override (Section 6.5): dispatch to remote regardless of
    // the cost model, unless a *hard safety* constraint (critical battery or thermal
    // state) makes remote physically inadvisable.
    if matches!(input.execution_mode, ExecutionMode::RemoteOnly) {
        let critical = matches!(
            input.remote_thermal_state,
            ThermalState::Critical
        ) || matches!(input.remote_battery_pct, Some(p) if p < MIN_REMOTE_BATTERY_PCT);
        if critical {
            return ExecutionRecommendation::RejectRemote(
                "remote in critical safety state".to_string(),
            );
        }
        return ExecutionRecommendation::RemoteStronglyRecommended;
    }

    // Hard rejection rules (Section 6.4) take precedence in Auto-like modes.
    if let Some(reason) = reject_remote_reason(input) {
        return ExecutionRecommendation::RejectRemote(reason.reason());
    }

    // Apply speedup thresholds (Section 6.3).
    match speedup {
        s if s < REJECT_REMOTE_THRESHOLD => ExecutionRecommendation::LocalOnly,
        s if s < LOCAL_ONLY_THRESHOLD => ExecutionRecommendation::LocalOnly,
        s if s < REMOTE_RECOMMENDED_THRESHOLD => ExecutionRecommendation::Marginal,
        s if s < REMOTE_STRONG_THRESHOLD => ExecutionRecommendation::RemoteRecommended,
        _ => ExecutionRecommendation::RemoteStronglyRecommended,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_input() -> SchedulingInput {
        SchedulingInput {
            local_cpu_available: 50.0,
            local_memory_available: 4 * 1024 * 1024 * 1024,
            local_workload: 2,
            local_architecture: Architecture::ARM64,
            remote_cpu_available: 100.0,
            remote_memory_available: 8 * 1024 * 1024 * 1024,
            remote_workload: 1,
            remote_architecture: Architecture::X86_64,
            remote_battery_pct: Some(80),
            remote_thermal_state: ThermalState::Normal,
            remote_worker_reliability: 1.0,
            network_latency_ms: 2.0,
            transfer_throughput_bytes_s: 30_000_000.0,
            estimated_local_execution_ms: 100.0,
            estimated_remote_execution_ms: 50.0,
            input_size_bytes: 1024,
            output_size_bytes: 1024,
            execution_mode: ExecutionMode::Auto,
            operation_in_remote_allowlist: true,
            job_memory_budget_bytes: 1024 * 1024,
        }
    }

    #[test]
    fn test_speedup_calculation() {
        let result = CostModelResult {
            local_cost_ms: 100.0,
            remote_cost_ms: 50.0,
            speedup: 0.0,
            recommended_execution: ExecutionRecommendation::LocalOnly,
        };
        
        assert_eq!(result.speedup(), 2.0);
    }

    #[test]
    fn test_local_faster_recommendation() {
        let mut input = base_input();
        input.estimated_local_execution_ms = 50.0;
        input.estimated_remote_execution_ms = 100.0;

        let result = compute_cost_model(&input);
        assert!(matches!(
            result.recommended_execution,
            ExecutionRecommendation::LocalOnly
        ));
    }

    #[test]
    fn test_remote_faster_recommendation() {
        let input = base_input();
        let result = compute_cost_model(&input);
        assert!(matches!(
            result.recommended_execution,
            ExecutionRecommendation::RemoteRecommended
        ));
    }

    #[test]
    fn test_network_latency_affects_recommendation() {
        let mut input = base_input();
        // Remote execution is 50ms faster in compute, but a 150ms RTT makes
        // dispatching remotely slower than local execution.
        input.network_latency_ms = 150.0;
        let result = compute_cost_model(&input);
        assert!(matches!(
            result.recommended_execution,
            ExecutionRecommendation::LocalOnly
        ));
        assert!(result.remote_cost_ms > result.local_cost_ms);
    }

    #[test]
    fn test_battery_rejects_remote() {
        let mut input = base_input();
        input.remote_battery_pct = Some(10);
        assert_eq!(
            reject_remote_reason(&input),
            Some(RemoteRejection::BatteryTooLow)
        );
        let result = compute_cost_model(&input);
        assert!(matches!(
            result.recommended_execution,
            ExecutionRecommendation::RejectRemote(_)
        ));
    }

    #[test]
    fn test_thermal_rejects_remote() {
        let mut input = base_input();
        input.remote_thermal_state = ThermalState::Throttling;
        assert_eq!(
            reject_remote_reason(&input),
            Some(RemoteRejection::ThermalThrottling)
        );
    }

    #[test]
    fn test_memory_rejects_remote() {
        let mut input = base_input();
        input.job_memory_budget_bytes = u64::MAX;
        assert_eq!(
            reject_remote_reason(&input),
            Some(RemoteRejection::InsufficientMemory)
        );
    }

    #[test]
    fn test_reliability_rejects_remote() {
        let mut input = base_input();
        input.remote_worker_reliability = 0.4;
        assert_eq!(
            reject_remote_reason(&input),
            Some(RemoteRejection::UnreliableWorker)
        );
    }

    #[test]
    fn test_allowlist_rejects_remote() {
        let mut input = base_input();
        input.operation_in_remote_allowlist = false;
        assert_eq!(
            reject_remote_reason(&input),
            Some(RemoteRejection::OperationNotAllowed)
        );
    }

    #[test]
    fn test_local_only_mode() {
        let mut input = base_input();
        input.execution_mode = ExecutionMode::LocalOnly;
        assert_eq!(
            reject_remote_reason(&input),
            Some(RemoteRejection::LocalOnlyMode)
        );
        let result = compute_cost_model(&input);
        assert!(matches!(
            result.recommended_execution,
            ExecutionRecommendation::LocalOnly
        ));
    }

    #[test]
    fn test_remote_only_mode_overrides_speedup() {
        let mut input = base_input();
        input.execution_mode = ExecutionMode::RemoteOnly;
        input.estimated_local_execution_ms = 10.0;
        input.estimated_remote_execution_ms = 1000.0;
        let result = compute_cost_model(&input);
        assert!(matches!(
            result.recommended_execution,
            ExecutionRecommendation::RemoteStronglyRecommended
        ));
    }
}