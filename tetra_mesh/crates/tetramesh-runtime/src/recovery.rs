//! Distributed recovery
//!
//! Implements the failure classification, recovery state machine, per-job
//! recovery, and recovery audit described in Section 33 of the TetraMesh
//! Architecture document.
//!
//! Recovery corresponds to the RECOVERY phase (Phase 9) in the TetraMesh
//! lifecycle; on success the phase engine returns to WORKLOAD_DISTRIBUTION.

use chrono::{DateTime, Utc};
use std::time::{Duration, Instant};
use tetramesh_core::{JobError, JobId, WorkerId};
use uuid::Uuid;

/// Failure classification (Section 33.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FailureClass {
    /// Expected to resolve on retry (network blip, worker overload).
    Transient,
    /// Will not resolve on retry (invalid input, missing capability).
    Permanent,
    /// Partial failure; some jobs succeed, some fail.
    Degraded,
    /// Session cannot continue (coordinator crash, key compromise).
    Catastrophic,
}

/// Failure source (Section 33.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FailureSource {
    Transport,
    Worker,
    Verification,
    Timeout,
    Resource,
    Protocol,
    Security,
}

/// A recovery strategy applied to a job (Section 33.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecoveryStrategy {
    /// Failover to a different transport (USB ↔ Wi-Fi).
    TransportFailover,
    /// Re-dispatch the job, possibly to a different worker.
    RetryDifferentWorker,
    /// Retry with backoff.
    RetryWithBackoff,
    /// Re-assign with an extended deadline (2× original).
    ExtendDeadline,
    /// Suspend remote dispatch and wait (battery/thermal).
    Suspend,
    /// Re-execute on a different worker after checksum mismatch.
    Reexecute,
    /// Re-pair devices (certificate expired).
    Repair,
    /// Terminate the session (auth failure, key compromise).
    Terminate,
}

/// Outcome of a recovery attempt (Section 33.7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecoveryOutcome {
    Success,
    PartialSuccess,
    Failure,
}

/// Per-job recovery state (Section 33.5).
#[derive(Debug, Clone)]
pub struct JobRecoveryState {
    pub job_id: JobId,
    pub original_worker: Option<WorkerId>,
    pub retry_count: u8,
    pub max_retries: u8,
    /// Workers already attempted (avoid re-trying the same worker).
    pub reassigned_workers: Vec<WorkerId>,
    pub phase_at_failure: u32,
    pub last_error: Option<String>,
    pub recovery_started_at: Instant,
}

impl JobRecoveryState {
    /// Create recovery state for a job with the given retry budget.
    pub fn new(job_id: JobId, max_retries: u8, phase_at_failure: u32) -> Self {
        Self {
            job_id,
            original_worker: None,
            retry_count: 0,
            max_retries,
            reassigned_workers: Vec::new(),
            phase_at_failure,
            last_error: None,
            recovery_started_at: Instant::now(),
        }
    }

    /// Whether more retries are available.
    pub fn can_retry(&self) -> bool {
        self.retry_count < self.max_retries
    }

    /// Register a failed attempt against a worker, returning the next worker to
    /// try (excluding already-attempted workers is the caller's responsibility).
    pub fn record_attempt(&mut self, worker: WorkerId) {
        self.retry_count += 1;
        self.reassigned_workers.push(worker);
    }

    /// Whether `worker` has already been attempted.
    pub fn already_tried(&self, worker: &WorkerId) -> bool {
        self.reassigned_workers.contains(worker)
    }
}

/// Recovery audit entry (Section 33.7).
#[derive(Debug, Clone)]
pub struct RecoveryAuditEntry {
    pub timestamp: DateTime<Utc>,
    pub session_id: Option<Uuid>,
    pub failure_class: FailureClass,
    pub failure_source: FailureSource,
    pub affected_jobs: Vec<JobId>,
    pub strategy_applied: RecoveryStrategy,
    pub outcome: RecoveryOutcome,
    pub duration_ms: u64,
}

/// The recovery state machine state (Section 33.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryState {
    Healthy,
    Degraded,
    Failed,
    Catastrophic,
}

/// The recovery manager.
pub struct RecoveryManager {
    state: RecoveryState,
    audit: Vec<RecoveryAuditEntry>,
    /// Default grace period a worker waits before failing jobs after a
    /// coordinator heartbeat timeout (Section 33.6).
    pub coordinator_grace_period: Duration,
}

impl RecoveryManager {
    /// Create a new recovery manager.
    pub fn new() -> Self {
        Self {
            state: RecoveryState::Healthy,
            audit: Vec::new(),
            coordinator_grace_period: Duration::from_secs(60),
        }
    }

    /// Current recovery state.
    pub fn state(&self) -> RecoveryState {
        self.state
    }

    /// Classify a job error into a failure class and source.
    pub fn classify(error: &JobError) -> (FailureClass, FailureSource) {
        match error {
            JobError::WorkerReject(_) => (FailureClass::Transient, FailureSource::Worker),
            JobError::NetworkTimeout => (FailureClass::Transient, FailureSource::Transport),
            JobError::ChecksumMismatch => (FailureClass::Transient, FailureSource::Verification),
            JobError::InvalidInput => (FailureClass::Permanent, FailureSource::Protocol),
            JobError::ResourceExhaustion => (FailureClass::Transient, FailureSource::Resource),
            JobError::Unknown(_) => (FailureClass::Degraded, FailureSource::Worker),
        }
    }

    /// Select a recovery strategy for a classified failure (Section 33.4).
    pub fn select_strategy(
        class: &FailureClass,
        source: &FailureSource,
    ) -> RecoveryStrategy {
        match (class, source) {
            (FailureClass::Catastrophic, _) => RecoveryStrategy::Terminate,
            (FailureClass::Permanent, FailureSource::Security) => RecoveryStrategy::Terminate,
            (FailureClass::Permanent, FailureSource::Protocol) => RecoveryStrategy::Repair,
            (FailureClass::Permanent, _) => RecoveryStrategy::Terminate,
            (_, FailureSource::Transport) => RecoveryStrategy::TransportFailover,
            (_, FailureSource::Verification) => RecoveryStrategy::Reexecute,
            (_, FailureSource::Timeout) => RecoveryStrategy::ExtendDeadline,
            (_, FailureSource::Resource) => RecoveryStrategy::Suspend,
            (_, FailureSource::Worker) => RecoveryStrategy::RetryDifferentWorker,
            (_, FailureSource::Protocol) => RecoveryStrategy::RetryWithBackoff,
            (_, FailureSource::Security) => RecoveryStrategy::Terminate,
        }
    }

    /// Compute the exponential backoff for a retry attempt (used by
    /// `RetryWithBackoff`). Attempts are 1-indexed.
    ///
    /// Base schedule: 1s, 2s, 4s, ... capped at 30s (Section 33.4:
    /// "Worker rejected (overloaded): 1s, 2s, 4s").
    pub fn backoff(attempt: u8) -> Duration {
        let secs = 2u64.saturating_pow(attempt.saturating_sub(1) as u32);
        Duration::from_secs(secs.min(30))
    }

    /// Handle a job failure: classify, select a strategy, and update the
    /// recovery state. Returns the audit entry recorded.
    pub fn handle_failure(
        &mut self,
        error: &JobError,
        affected_jobs: Vec<JobId>,
        session_id: Option<Uuid>,
        duration_ms: u64,
    ) -> RecoveryAuditEntry {
        let (class, source) = Self::classify(error);
        let strategy = Self::select_strategy(&class, &source);

        // Advance the state machine (Section 33.3).
        self.state = match class {
            FailureClass::Transient | FailureClass::Degraded => RecoveryState::Degraded,
            FailureClass::Permanent => RecoveryState::Failed,
            FailureClass::Catastrophic => RecoveryState::Catastrophic,
        };

        let outcome = match strategy {
            RecoveryStrategy::Terminate => RecoveryOutcome::Failure,
            _ => RecoveryOutcome::PartialSuccess,
        };

        let entry = RecoveryAuditEntry {
            timestamp: Utc::now(),
            session_id,
            failure_class: class,
            failure_source: source,
            affected_jobs,
            strategy_applied: strategy,
            outcome,
            duration_ms,
        };
        self.audit.push(entry.clone());
        entry
    }

    /// Record a successful recovery, returning the state to Healthy.
    pub fn record_success(&mut self) {
        self.state = RecoveryState::Healthy;
    }

    /// The recovery audit history (Section 33.7).
    pub fn audit(&self) -> &[RecoveryAuditEntry] {
        &self.audit
    }
}

impl Default for RecoveryManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_classification() {
        assert_eq!(
            RecoveryManager::classify(&JobError::NetworkTimeout),
            (FailureClass::Transient, FailureSource::Transport)
        );
        assert_eq!(
            RecoveryManager::classify(&JobError::InvalidInput),
            (FailureClass::Permanent, FailureSource::Protocol)
        );
    }

    #[test]
    fn test_backoff_schedule() {
        assert_eq!(RecoveryManager::backoff(1), Duration::from_secs(1));
        assert_eq!(RecoveryManager::backoff(2), Duration::from_secs(2));
        assert_eq!(RecoveryManager::backoff(3), Duration::from_secs(4));
        // Capped at 30s.
        assert_eq!(RecoveryManager::backoff(10), Duration::from_secs(30));
    }

    #[test]
    fn test_degraded_then_healthy() {
        let mut mgr = RecoveryManager::new();
        let entry = mgr.handle_failure(
            &JobError::NetworkTimeout,
            vec![JobId(Uuid::new_v4())],
            None,
            5,
        );
        assert_eq!(mgr.state(), RecoveryState::Degraded);
        assert_eq!(entry.strategy_applied, RecoveryStrategy::TransportFailover);

        mgr.record_success();
        assert_eq!(mgr.state(), RecoveryState::Healthy);
    }

    #[test]
    fn test_permanent_failure_state() {
        let mut mgr = RecoveryManager::new();
        mgr.handle_failure(&JobError::InvalidInput, vec![], None, 0);
        assert_eq!(mgr.state(), RecoveryState::Failed);
    }

    #[test]
    fn test_job_recovery_state_retries() {
        let mut st = JobRecoveryState::new(JobId(Uuid::new_v4()), 2, 6);
        assert!(st.can_retry());
        st.record_attempt(WorkerId(tetramesh_core::DeviceId("w1".into())));
        assert!(st.already_tried(&WorkerId(tetramesh_core::DeviceId("w1".into()))));
        st.record_attempt(WorkerId(tetramesh_core::DeviceId("w2".into())));
        assert!(!st.can_retry());
    }
}
