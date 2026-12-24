//! Worker registry implementation
//!
//! Implements the `WorkerRegistry` component of the compute fabric as described
//! in Sections 5.1-5.2 of the TetraMesh Architecture document. The registry owns
//! the set of connected workers, their health, and their reliability history.
//!
//! Reliability (`reliability_score`) is a 0.0-1.0 exponential moving average of
//! successful job completion, feeding the cost model's `remote_worker_reliability`
//! input (Section 6.4) and the capability broker's `trust_history` (Section 7.6).

use std::collections::HashMap;
use chrono::{DateTime, Duration, Utc};
use tetramesh_core::DeviceId;
use tetramesh_transport::tmp::DeviceCapabilities;

/// Default heartbeat staleness window before a worker is treated as unhealthy.
pub const DEFAULT_HEARTBEAT_TIMEOUT_SECS: i64 = 15;

/// Smoothing factor for the reliability EMA.
pub const RELIABILITY_ALPHA: f64 = 0.3;

/// Worker status derived from heartbeat freshness and active job count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkerStatus {
    /// Heartbeat is fresh and the worker is accepting jobs.
    Healthy,
    /// Heartbeat is stale but the worker has not been formally deregistered.
    Unreachable,
    /// Worker has been explicitly removed from the session.
    Deregistered,
}

/// Registered worker state (Section 5.2).
#[derive(Debug, Clone)]
pub struct WorkerInfo {
    pub worker_id: DeviceId,
    pub capabilities: DeviceCapabilities,
    pub last_heartbeat: DateTime<Utc>,
    pub active_jobs: usize,
    /// Exponential moving average of successful completion, in [0.0, 1.0].
    pub reliability_score: f64,
    pub total_completed: u64,
    pub total_failed: u64,
    pub status: WorkerStatus,
    /// Measured control-plane round-trip latency, when available.
    pub measured_rtt_ms: Option<f64>,
}

impl WorkerInfo {
    /// Whether the worker's heartbeat is within `timeout`.
    pub fn is_healthy(&self, timeout: Duration) -> bool {
        self.status != WorkerStatus::Deregistered
            && Utc::now().signed_duration_since(self.last_heartbeat) <= timeout
    }

    /// Record a successful job completion, updating the reliability EMA.
    pub fn record_success(&mut self) {
        self.total_completed += 1;
        self.active_jobs = self.active_jobs.saturating_sub(1);
        self.reliability_score =
            RELIABILITY_ALPHA * 1.0 + (1.0 - RELIABILITY_ALPHA) * self.reliability_score;
    }

    /// Record a failed job, updating the reliability EMA.
    pub fn record_failure(&mut self) {
        self.total_failed += 1;
        self.active_jobs = self.active_jobs.saturating_sub(1);
        self.reliability_score =
            RELIABILITY_ALPHA * 0.0 + (1.0 - RELIABILITY_ALPHA) * self.reliability_score;
    }
}

/// Worker registry (Section 5.2).
#[derive(Debug, Clone)]
pub struct WorkerRegistry {
    workers: HashMap<DeviceId, WorkerInfo>,
    heartbeat_timeout: Duration,
}

impl WorkerRegistry {
    /// Create a registry with the default heartbeat timeout.
    pub fn new() -> Self {
        Self {
            workers: HashMap::new(),
            heartbeat_timeout: Duration::seconds(DEFAULT_HEARTBEAT_TIMEOUT_SECS),
        }
    }

    /// Create a registry with an explicit heartbeat timeout.
    pub fn with_heartbeat_timeout(timeout: Duration) -> Self {
        Self {
            workers: HashMap::new(),
            heartbeat_timeout: timeout,
        }
    }

    /// Register (or re-register) a worker with its declared capabilities.
    pub fn register(&mut self, worker_id: DeviceId, capabilities: DeviceCapabilities) {
        let now = Utc::now();
        self.workers
            .entry(worker_id.clone())
            .and_modify(|w| {
                w.capabilities = capabilities.clone();
                w.last_heartbeat = now;
                w.status = WorkerStatus::Healthy;
            })
            .or_insert_with(|| WorkerInfo {
                worker_id,
                capabilities,
                last_heartbeat: now,
                active_jobs: 0,
                reliability_score: 1.0,
                total_completed: 0,
                total_failed: 0,
                status: WorkerStatus::Healthy,
                measured_rtt_ms: None,
            });
    }

    /// Record a measured round-trip latency for scheduling decisions.
    pub fn set_measured_rtt(&mut self, worker_id: &DeviceId, rtt_ms: f64) {
        if let Some(w) = self.workers.get_mut(worker_id) {
            if rtt_ms.is_finite() && rtt_ms >= 0.0 {
                w.measured_rtt_ms = Some(rtt_ms);
            }
        }
    }

    /// Update the capability snapshot with live telemetry so the scheduler's
    /// rejection rules (thermal throttling, low battery, memory pressure) use
    /// measured current state rather than stale handshake values. Returns the
    /// updated capabilities for capability-cache refresh.
    pub fn update_runtime_telemetry(
        &mut self,
        worker_id: &DeviceId,
        memory_available_bytes: Option<u64>,
        battery_pct: Option<u8>,
        thermal_state: Option<tetramesh_transport::tmp::ThermalState>,
    ) -> Option<DeviceCapabilities> {
        let worker = self.workers.get_mut(worker_id)?;
        if let Some(memory) = memory_available_bytes {
            worker.capabilities.memory_available_bytes = memory;
        }
        if let Some(battery) = battery_pct {
            worker.capabilities.battery_pct = Some(battery);
        }
        if let Some(thermal) = thermal_state {
            worker.capabilities.thermal_state = thermal;
        }
        Some(worker.capabilities.clone())
    }

    /// Deregister a worker, marking it removed.
    pub fn deregister(&mut self, worker_id: &DeviceId) {
        if let Some(w) = self.workers.get_mut(worker_id) {
            w.status = WorkerStatus::Deregistered;
        }
    }

    /// Refresh a worker's heartbeat, marking it healthy again.
    pub fn heartbeat(&mut self, worker_id: &DeviceId) {
        if let Some(w) = self.workers.get_mut(worker_id) {
            w.last_heartbeat = Utc::now();
            if w.status == WorkerStatus::Unreachable {
                w.status = WorkerStatus::Healthy;
            }
        }
    }

    /// Mark a worker as assigned `n` new active jobs.
    pub fn add_active_job(&mut self, worker_id: &DeviceId) {
        if let Some(w) = self.workers.get_mut(worker_id) {
            w.active_jobs += 1;
        }
    }

    /// Record a successful completion on a worker.
    pub fn record_success(&mut self, worker_id: &DeviceId) {
        if let Some(w) = self.workers.get_mut(worker_id) {
            w.record_success();
        }
    }

    /// Record a failure on a worker.
    pub fn record_failure(&mut self, worker_id: &DeviceId) {
        if let Some(w) = self.workers.get_mut(worker_id) {
            w.record_failure();
        }
    }

    /// Look up a worker.
    pub fn get(&self, worker_id: &DeviceId) -> Option<&WorkerInfo> {
        self.workers.get(worker_id)
    }

    /// Iterate over all known workers.
    pub fn iter(&self) -> impl Iterator<Item = (&DeviceId, &WorkerInfo)> {
        self.workers.iter()
    }

    /// Drain stale heartbeats to `Unreachable` (Section 5.2 health_check).
    pub fn health_check(&mut self) {
        let timeout = self.heartbeat_timeout;
        let now = Utc::now();
        for w in self.workers.values_mut() {
            if w.status == WorkerStatus::Deregistered {
                continue;
            }
            if now.signed_duration_since(w.last_heartbeat) > timeout {
                w.status = WorkerStatus::Unreachable;
            } else {
                w.status = WorkerStatus::Healthy;
            }
        }
    }

    /// Query workers that are healthy and declare the given operation.
    pub fn query_by_capability(&self, operation: &tetramesh_transport::tmp::OperationId) -> Vec<&WorkerInfo> {
        self.workers
            .values()
            .filter(|w| {
                w.status == WorkerStatus::Healthy
                    && w.capabilities.supported_operations.contains(operation)
            })
            .collect()
    }

    /// Number of registered workers (including unhealthy but not deregistered).
    pub fn len(&self) -> usize {
        self.workers.len()
    }

    /// Number of workers that have not been deregistered (Section 34.3 max-worker
    /// governance counts active workers).
    pub fn active_count(&self) -> usize {
        self.workers
            .values()
            .filter(|w| w.status != WorkerStatus::Deregistered)
            .count()
    }

    /// Whether the registry is empty.
    pub fn is_empty(&self) -> bool {
        self.workers.is_empty()
    }
}

impl Default for WorkerRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};
    use tetramesh_transport::tmp::{
        Architecture, OperationId, Platform, ThermalState, TransportType,
    };

    fn caps(ops: usize) -> DeviceCapabilities {
        let mut supported_operations = HashSet::new();
        for i in 0..ops {
            supported_operations.insert(OperationId(format!("op_{i}")));
        }
        DeviceCapabilities {
            device_id: DeviceId("w".into()),
            arch: Architecture::ARM64,
            cpu_cores: 8,
            cpu_frequency_mhz: 2400,
            memory_total_bytes: 8 << 30,
            memory_available_bytes: 4 << 30,
            gpu_vendor: None,
            gpu_model: None,
            supported_operations,
            tetra_runtime_version: "0.1.0".into(),
            tetrakernel_available: false,
            tetrakernel_version: None,
            avx2_support: false,
            neon_support: true,
            shizuku_available: false,
            shizuku_mode: None,
            transport_preferences: vec![TransportType::WiFi],
            network_interfaces: vec![],
            battery_pct: Some(80),
            thermal_state: ThermalState::Normal,
            platform: Platform::Android,
            platform_version: "14".into(),
            session_capabilities: HashMap::new(),
        }
    }

    #[test]
    fn test_register_and_lookup() {
        let mut reg = WorkerRegistry::new();
        let id = DeviceId("w1".into());
        reg.register(id.clone(), caps(3));
        assert_eq!(reg.len(), 1);
        assert!(reg.get(&id).is_some());
    }

    #[test]
    fn test_reliability_ema_decreases_on_failure() {
        let mut reg = WorkerRegistry::new();
        let id = DeviceId("w1".into());
        reg.register(id.clone(), caps(3));
        reg.record_failure(&id);
        let r = reg.get(&id).unwrap().reliability_score;
        assert!(r < 1.0 && r > 0.0);
    }

    #[test]
    fn test_query_by_capability() {
        let mut reg = WorkerRegistry::new();
        reg.register(DeviceId("w1".into()), caps(3));
        let results = reg.query_by_capability(&OperationId("op_0".into()));
        assert_eq!(results.len(), 1);
        let none = reg.query_by_capability(&OperationId("missing".into()));
        assert!(none.is_empty());
    }

    #[test]
    fn test_deregister() {
        let mut reg = WorkerRegistry::new();
        let id = DeviceId("w1".into());
        reg.register(id.clone(), caps(3));
        reg.deregister(&id);
        assert_eq!(reg.get(&id).unwrap().status, WorkerStatus::Deregistered);
    }
}
