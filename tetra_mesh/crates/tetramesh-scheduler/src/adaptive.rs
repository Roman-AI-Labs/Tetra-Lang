//! Adaptive performance model for PhaseLink (Section 6.5, M14).
//!
//! The scheduler's static cost model estimates execution time from the workload
//! registry and coarse CPU proxies. This module records *measured* wall-clock
//! outcomes from completed local and remote jobs and blends them into future
//! estimates (predictive placement). It never fabricates samples: with no
//! history the static estimate is used unchanged.

use std::collections::HashMap;
use tetramesh_core::{DeviceId, OperationId};

/// Smoothing factor for the exponential moving average of observed times.
pub const ADAPTIVE_ALPHA: f64 = 0.3;

/// Prior sample count controlling how quickly measured history dominates the
/// static estimate: `weight = samples / (samples + ADAPTIVE_PRIOR_SAMPLES)`.
pub const ADAPTIVE_PRIOR_SAMPLES: f64 = 3.0;

/// Maximum number of tracked (operation, worker) entries.
pub const MAX_ADAPTIVE_ENTRIES: usize = 512;

#[derive(Debug, Clone, Copy, Default)]
struct Ema {
    value: f64,
    samples: u32,
}

impl Ema {
    fn update(&mut self, sample: f64) {
        if self.samples == 0 {
            self.value = sample;
        } else {
            self.value = ADAPTIVE_ALPHA * sample + (1.0 - ADAPTIVE_ALPHA) * self.value;
        }
        self.samples = self.samples.saturating_add(1);
    }
}

/// A blended adaptive estimate derived from measured samples.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AdaptiveEstimate {
    /// EMA of the measured wall-clock time in milliseconds.
    pub observed_ms: f64,
    /// Number of measured samples contributing to the estimate.
    pub samples: u32,
    /// Blend weight in `(0, 1)` applied to `observed_ms` over the static base.
    pub weight: f64,
}

impl AdaptiveEstimate {
    /// Blend a static estimate with this measured estimate.
    pub fn blend(&self, static_ms: f64) -> f64 {
        if !self.observed_ms.is_finite() || !static_ms.is_finite() {
            return static_ms;
        }
        let weight = self.weight.clamp(0.0, 1.0);
        static_ms * (1.0 - weight) + self.observed_ms.max(0.0) * weight
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct RemoteRecord {
    ms: Ema,
    successes: u64,
    failures: u64,
    last_updated: u64,
}

/// Bounded historical performance model keyed by operation and worker.
#[derive(Debug)]
pub struct PerformanceModel {
    local: HashMap<OperationId, Ema>,
    local_last_updated: HashMap<OperationId, u64>,
    remote: HashMap<(OperationId, DeviceId), RemoteRecord>,
    max_entries: usize,
    tick: u64,
}

impl PerformanceModel {
    /// Create an empty model with the given maximum entry count.
    pub fn new(max_entries: usize) -> Self {
        Self {
            local: HashMap::new(),
            local_last_updated: HashMap::new(),
            remote: HashMap::new(),
            max_entries: max_entries.max(1),
            tick: 0,
        }
    }

    /// Record a measured local execution time (milliseconds).
    pub fn record_local(&mut self, operation: &OperationId, wall_ms: f64) {
        if !wall_ms.is_finite() || wall_ms < 0.0 {
            return;
        }
        self.tick = self.tick.wrapping_add(1);
        if !self.local.contains_key(operation) && self.local.len() >= self.max_entries {
            if let Some(oldest) = self
                .local_last_updated
                .iter()
                .min_by_key(|(_, tick)| **tick)
                .map(|(op, _)| op.clone())
            {
                self.local.remove(&oldest);
                self.local_last_updated.remove(&oldest);
            }
        }
        self.local.entry(operation.clone()).or_default().update(wall_ms);
        self.local_last_updated
            .insert(operation.clone(), self.tick);
    }

    /// Record a measured remote execution outcome (milliseconds).
    pub fn record_remote(
        &mut self,
        operation: &OperationId,
        worker_id: &DeviceId,
        wall_ms: f64,
        success: bool,
    ) {
        if !wall_ms.is_finite() || wall_ms < 0.0 {
            return;
        }
        self.tick = self.tick.wrapping_add(1);
        let key = (operation.clone(), worker_id.clone());
        if !self.remote.contains_key(&key) && self.remote.len() >= self.max_entries {
            if let Some(oldest) = self
                .remote
                .iter()
                .min_by_key(|(_, rec)| rec.last_updated)
                .map(|(k, _)| k.clone())
            {
                self.remote.remove(&oldest);
            }
        }
        let record = self.remote.entry(key).or_default();
        if success {
            record.ms.update(wall_ms);
            record.successes = record.successes.saturating_add(1);
        } else {
            record.failures = record.failures.saturating_add(1);
        }
        record.last_updated = self.tick;
    }

    /// Measured estimate for local execution of `operation`, if any samples exist.
    pub fn local_estimate(&self, operation: &OperationId) -> Option<AdaptiveEstimate> {
        let ema = self.local.get(operation)?;
        Some(AdaptiveEstimate {
            observed_ms: ema.value,
            samples: ema.samples,
            weight: ema.samples as f64 / (ema.samples as f64 + ADAPTIVE_PRIOR_SAMPLES),
        })
    }

    /// Measured estimate for remote execution on `worker_id`, if any successes exist.
    pub fn remote_estimate(
        &self,
        operation: &OperationId,
        worker_id: &DeviceId,
    ) -> Option<AdaptiveEstimate> {
        let record = self.remote.get(&(operation.clone(), worker_id.clone()))?;
        if record.ms.samples == 0 {
            return None;
        }
        Some(AdaptiveEstimate {
            observed_ms: record.ms.value,
            samples: record.ms.samples,
            weight: record.ms.samples as f64 / (record.ms.samples as f64 + ADAPTIVE_PRIOR_SAMPLES),
        })
    }

    /// Number of tracked entries (local + remote).
    pub fn entry_count(&self) -> usize {
        self.local.len() + self.remote.len()
    }

    /// Discard all historical samples.
    pub fn clear(&mut self) {
        self.local.clear();
        self.local_last_updated.clear();
        self.remote.clear();
    }
}

impl Default for PerformanceModel {
    fn default() -> Self {
        Self::new(MAX_ADAPTIVE_ENTRIES)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn op() -> OperationId {
        OperationId("matrix_mul".into())
    }

    fn worker(id: &str) -> DeviceId {
        DeviceId(id.into())
    }

    #[test]
    fn test_no_history_returns_none() {
        let model = PerformanceModel::default();
        assert!(model.local_estimate(&op()).is_none());
        assert!(model.remote_estimate(&op(), &worker("w1")).is_none());
    }

    #[test]
    fn test_ema_and_blend() {
        let mut model = PerformanceModel::default();
        model.record_local(&op(), 100.0);
        model.record_local(&op(), 50.0);
        let est = model.local_estimate(&op()).unwrap();
        // EMA: 100 -> 0.3*50 + 0.7*100 = 85
        assert!((est.observed_ms - 85.0).abs() < 1e-9);
        assert_eq!(est.samples, 2);
        assert!((est.weight - 2.0 / 5.0).abs() < 1e-9);
        // Blend with static 100: 100*0.6 + 85*0.4 = 94
        assert!((est.blend(100.0) - 94.0).abs() < 1e-9);
    }

    #[test]
    fn test_failures_do_not_contaminate_time_estimate() {
        let mut model = PerformanceModel::default();
        model.record_remote(&op(), &worker("w1"), 20.0, true);
        model.record_remote(&op(), &worker("w1"), 9999.0, false);
        let est = model.remote_estimate(&op(), &worker("w1")).unwrap();
        assert!((est.observed_ms - 20.0).abs() < 1e-9);
        assert_eq!(est.samples, 1);
    }

    #[test]
    fn test_invalid_samples_ignored() {
        let mut model = PerformanceModel::default();
        model.record_local(&op(), f64::NAN);
        model.record_local(&op(), -5.0);
        model.record_remote(&op(), &worker("w1"), f64::INFINITY, true);
        assert_eq!(model.entry_count(), 0);
    }

    #[test]
    fn test_bounded_entries_evict_oldest() {
        let mut model = PerformanceModel::new(2);
        model.record_local(&OperationId("a".into()), 1.0);
        model.record_local(&OperationId("b".into()), 1.0);
        model.record_local(&OperationId("c".into()), 1.0);
        assert_eq!(model.local.len(), 2);
        assert!(model.local_estimate(&OperationId("a".into())).is_none());
        assert!(model.local_estimate(&OperationId("c".into())).is_some());
    }
}
