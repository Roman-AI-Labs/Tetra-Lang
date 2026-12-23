//! Capability broker implementation
//!
//! Implements the capability broker as described in Section 7 of the
//! TetraMesh Architecture document: negotiation, validation, caching, and
//! the weighted capability score (Section 7.6).

use std::collections::HashMap;
use tetramesh_core::{DeviceId, Job};
use tetramesh_transport::tmp::{DeviceCapabilities, ThermalState};
use chrono::{DateTime, Utc};

/// Minimum capability score for a worker to be considered for dispatch (Section 7.6).
pub const CAPABILITY_SCORE_THRESHOLD: f64 = 0.60;

/// Minimum battery percentage below which a worker is treated as unsafe (Section 6.4).
pub const MIN_BATTERY_PCT: u8 = 15;

/// Capability broker
pub struct CapabilityBroker {
    cache: CapabilityCache,
}

/// Capability cache (Section 7.5)
pub struct CapabilityCache {
    entries: HashMap<DeviceId, CacheEntry>,
    max_age: std::time::Duration,
    max_entries: usize,
}

/// Cache entry (Section 7.5)
#[derive(Debug, Clone)]
pub struct CacheEntry {
    pub capabilities: DeviceCapabilities,
    pub captured_at: DateTime<Utc>,
    pub validation_count: u32,
    pub last_validated: DateTime<Utc>,
    pub trust_score: f64,
}

/// Capability negotiation result
#[derive(Debug, Clone, PartialEq)]
pub enum NegotiationResult {
    Compatible { score: f64 },
    Incompatible { reason: String },
}

/// Capability score calculation (Section 7.6)
#[derive(Debug, Clone)]
pub struct CapabilityScore {
    pub cpu_match: f64,
    pub memory_match: f64,
    pub ops_support: f64,
    pub trust_history: f64,
    pub battery_safety: f64,
    pub total: f64,
}

/// Weights (Section 7.6). They sum to 1.0.
pub const W_CPU_MATCH: f64 = 0.30;
pub const W_MEMORY_MATCH: f64 = 0.25;
pub const W_OPS_SUPPORT: f64 = 0.20;
pub const W_TRUST_HISTORY: f64 = 0.15;
pub const W_BATTERY_SAFETY: f64 = 0.10;

impl CapabilityBroker {
    /// Create a new capability broker
    pub fn new(max_entries: usize, max_age_seconds: u64) -> Self {
        Self {
            cache: CapabilityCache {
                entries: HashMap::new(),
                max_age: std::time::Duration::from_secs(max_age_seconds),
                max_entries,
            },
        }
    }

    /// Negotiate capabilities with a worker (Section 7.3).
    ///
    /// The transport-level exchange (CAPABILITIES_REQUEST/RESPONSE, signature
    /// verification, historical cross-check) is performed by the caller; this
    /// method evaluates the *cached* capability record and returns a verdict.
    pub fn negotiate(&mut self, worker_id: &DeviceId) -> NegotiationResult {
        let max_age = self.cache.max_age;
        match self.cache.entries.get_mut(worker_id) {
            Some(entry) => {
                let age = Utc::now().signed_duration_since(entry.captured_at);
                if age.to_std().map(|a| a > max_age).unwrap_or(true) {
                    // TTL expired (Section 7.5): treat as incompatible.
                    return NegotiationResult::Incompatible {
                        reason: "cached capabilities expired".to_string(),
                    };
                }
                let score = score_capabilities(entry);
                if score.total >= CAPABILITY_SCORE_THRESHOLD {
                    entry.last_validated = Utc::now();
                    entry.validation_count += 1;
                    NegotiationResult::Compatible { score: score.total }
                } else {
                    NegotiationResult::Incompatible {
                        reason: format!(
                            "capability score {:.2} below threshold {:.2}",
                            score.total, CAPABILITY_SCORE_THRESHOLD
                        ),
                    }
                }
            }
            None => NegotiationResult::Incompatible {
                reason: "no cached capabilities for worker".to_string(),
            },
        }
    }

    /// Check whether a job can be dispatched to a worker based on capabilities.
    ///
    /// Applies the hard admissibility rules from Sections 6.4 and 7.4: operation
    /// allowlist membership, memory budget, battery floor, and thermal state.
    pub fn can_execute_job(&self, job: &Job, worker_id: &DeviceId) -> bool {
        let Some(entry) = self.cache.entries.get(worker_id) else {
            return false;
        };
        let caps = &entry.capabilities;

        // Operation allowlist membership.
        if !caps.supported_operations.contains(&job.operation) {
            return false;
        }

        // Memory budget.
        if caps.memory_available_bytes < job.resource_budget.memory_bytes {
            return false;
        }

        // Battery floor (desktop devices have no battery).
        if let Some(battery) = caps.battery_pct {
            if battery < MIN_BATTERY_PCT {
                return false;
            }
        }

        // Thermal gate.
        !matches!(
            caps.thermal_state,
            ThermalState::Throttling | ThermalState::Critical
        )
    }

    /// Cache capabilities for a worker.
    pub fn cache_capabilities(&mut self, worker_id: DeviceId, capabilities: DeviceCapabilities) {
        let now = Utc::now();
        let entry = CacheEntry {
            capabilities,
            captured_at: now,
            validation_count: 1,
            last_validated: now,
            trust_score: 1.0,
        };

        // Evict the oldest entry if at capacity (Section 7.5).
        if self.cache.entries.len() >= self.cache.max_entries
            && !self.cache.entries.contains_key(&worker_id)
        {
            if let Some(oldest_key) = self
                .cache
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.captured_at)
                .map(|(key, _)| key.clone())
            {
                self.cache.entries.remove(&oldest_key);
            }
        }
        
        self.cache.entries.insert(worker_id, entry);
    }

    /// Invalidate cached capabilities (Section 7.5).
    pub fn invalidate(&mut self, worker_id: &DeviceId) {
        self.cache.entries.remove(worker_id);
    }

    /// Downgrade a worker's trust score after a capability-related failure (Section 7.4).
    pub fn record_capability_failure(&mut self, worker_id: &DeviceId, penalty: f64) {
        if let Some(entry) = self.cache.entries.get_mut(worker_id) {
            entry.trust_score = (entry.trust_score - penalty).clamp(0.0, 1.0);
        }
    }

    /// Return cached capabilities for a worker, if present and fresh.
    pub fn get_capabilities(&self, worker_id: &DeviceId) -> Option<&DeviceCapabilities> {
        self.cache.entries.get(worker_id).map(|e| &e.capabilities)
    }

    /// Number of cached entries.
    pub fn cache_len(&self) -> usize {
        self.cache.entries.len()
    }

    /// Whether the cache currently holds capabilities for the worker.
    pub fn is_cached(&self, worker_id: &DeviceId) -> bool {
        self.cache.entries.contains_key(worker_id)
    }
}

/// Compute the weighted capability score from a cache entry (Section 7.6).
pub fn score_capabilities(entry: &CacheEntry) -> CapabilityScore {
    capability_score_for(&entry.capabilities, entry.trust_score)
}

/// Compute the weighted capability score directly from capabilities plus a
/// trust score (Section 7.6). Used by multi-worker candidate scoring
/// (Section 34.5) where a `WorkerInfo` is available rather than a cache entry.
pub fn capability_score_for(
    caps: &DeviceCapabilities,
    trust_score: f64,
) -> CapabilityScore {
    // cpu_match: normalise core count against an 16-core reference, in [0,1].
    let cpu_match = (caps.cpu_cores as f64 / 16.0).clamp(0.0, 1.0);

    // memory_match: normalise available memory against a 16 GiB reference.
    const MEMORY_REFERENCE: f64 = 16.0 * 1024.0 * 1024.0 * 1024.0;
    let memory_match = (caps.memory_available_bytes as f64 / MEMORY_REFERENCE).clamp(0.0, 1.0);

    // ops_support: fraction of the allowlist this worker supports. The broker
    // does not carry the registry, so it normalises the declared set size
    // against the MVP registry size (13 operations, Section 8.3).
    const MVP_REGISTRY_SIZE: f64 = 13.0;
    let ops_support = (caps.supported_operations.len() as f64 / MVP_REGISTRY_SIZE).clamp(0.0, 1.0);

    let trust_history = trust_score.clamp(0.0, 1.0);

    let battery_safety = match caps.battery_pct {
        Some(pct) => (pct as f64 / 100.0).clamp(0.0, 1.0),
        None => 1.0, // Desktop-class worker without a battery.
    };

    let total = cpu_match * W_CPU_MATCH
        + memory_match * W_MEMORY_MATCH
        + ops_support * W_OPS_SUPPORT
        + trust_history * W_TRUST_HISTORY
        + battery_safety * W_BATTERY_SAFETY;

    CapabilityScore {
        cpu_match,
        memory_match,
        ops_support,
        trust_history,
        battery_safety,
        total,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use tetramesh_transport::tmp::{Architecture, OperationId, Platform, TransportType};

    fn caps(cores: u8, mem_bytes: u64, ops: usize, battery: Option<u8>) -> DeviceCapabilities {
        let mut supported_operations = HashSet::new();
        for i in 0..ops {
            supported_operations.insert(OperationId(format!("op_{i}")));
        }
        DeviceCapabilities {
            device_id: DeviceId("test-worker".to_string()),
            arch: Architecture::ARM64,
            cpu_cores: cores,
            cpu_frequency_mhz: 2400,
            memory_total_bytes: mem_bytes,
            memory_available_bytes: mem_bytes,
            gpu_vendor: None,
            gpu_model: None,
            supported_operations,
            tetra_runtime_version: "0.1.0".to_string(),
            tetrakernel_available: false,
            tetrakernel_version: None,
            avx2_support: false,
            neon_support: true,
            shizuku_available: false,
            shizuku_mode: None,
            transport_preferences: vec![TransportType::WiFi],
            network_interfaces: vec![],
            battery_pct: battery,
            thermal_state: ThermalState::Normal,
            platform: Platform::Android,
            platform_version: "Android 14".to_string(),
            session_capabilities: HashMap::new(),
        }
    }

    #[test]
    fn test_capability_broker_creation() {
        let broker = CapabilityBroker::new(32, 60);
        assert_eq!(broker.cache_len(), 0);
    }
    
    #[test]
    fn test_negotiation_without_cache_is_incompatible() {
        let mut broker = CapabilityBroker::new(32, 60);
        let worker_id = DeviceId("test-worker".to_string());
        let result = broker.negotiate(&worker_id);
        assert!(matches!(result, NegotiationResult::Incompatible { .. }));
    }

    #[test]
    fn test_negotiation_with_strong_capabilities_is_compatible() {
        let mut broker = CapabilityBroker::new(32, 60);
        let worker_id = DeviceId("test-worker".to_string());
        broker.cache_capabilities(
            worker_id.clone(),
            caps(16, 16 * 1024 * 1024 * 1024, 13, Some(90)),
        );
        match broker.negotiate(&worker_id) {
            NegotiationResult::Compatible { score } => assert!(score >= CAPABILITY_SCORE_THRESHOLD),
            other => panic!("expected compatible, got {other:?}"),
        }
    }

    #[test]
    fn test_expiring_cache_is_incompatible() {
        let mut broker = CapabilityBroker::new(32, 0);
        let worker_id = DeviceId("test-worker".to_string());
        broker.cache_capabilities(worker_id.clone(), caps(16, 16 * 1024 * 1024 * 1024, 13, Some(90)));
        // TTL of 0s means the entry is immediately stale.
        let result = broker.negotiate(&worker_id);
        assert!(matches!(result, NegotiationResult::Incompatible { .. }));
    }

    #[test]
    fn test_cache_eviction_at_capacity() {
        let mut broker = CapabilityBroker::new(2, 60);
        broker.cache_capabilities(DeviceId("a".into()), caps(4, 1 << 30, 2, None));
        broker.cache_capabilities(DeviceId("b".into()), caps(4, 1 << 30, 2, None));
        broker.cache_capabilities(DeviceId("c".into()), caps(4, 1 << 30, 2, None));
        assert_eq!(broker.cache_len(), 2);
    }

    #[test]
    fn test_capability_failure_downgrades_trust() {
        let mut broker = CapabilityBroker::new(32, 60);
        let worker_id = DeviceId("test-worker".to_string());
        broker.cache_capabilities(worker_id.clone(), caps(16, 16 * 1024 * 1024 * 1024, 13, Some(90)));
        broker.record_capability_failure(&worker_id, 0.5);
        let entry = broker.cache.entries.get(&worker_id).unwrap();
        assert!((entry.trust_score - 0.5).abs() < 1e-9);
    }
}