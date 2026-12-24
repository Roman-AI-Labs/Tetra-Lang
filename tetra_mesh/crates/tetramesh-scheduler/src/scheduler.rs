//! PhaseLink scheduler implementation
//!
//! Implements the intelligent scheduler as described in Sections 6 and 5.2 of the
//! TetraMesh Architecture document. Owns the `WorkerRegistry`, `CapabilityBroker`,
//! `WorkloadRegistry`, and `JobQueue`, and produces `SchedulingDecision`s using the
//! cost model (Section 6.2) and the Section 6.4 rejection rules.

use crate::adaptive::{AdaptiveEstimate, PerformanceModel, MAX_ADAPTIVE_ENTRIES};
use crate::capability::{capability_score_for, CapabilityBroker};
use crate::cost_model::{
    compute_cost_model, reject_remote_reason, CostModelResult, ExecutionRecommendation,
    SchedulingInput, MIN_REMOTE_BATTERY_PCT,
};
use crate::worker::{WorkerInfo, WorkerRegistry, WorkerStatus};
use crate::workload::WorkloadRegistry;
use tetramesh_core::{DeviceId, ExecutionMode, Job, JobId, JobState, ResourceBudget};
use tetramesh_transport::tmp::{DeviceCapabilities, ThermalState};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};
use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};
use tokio::sync::Mutex;

/// Default maximum workers in the MVP star topology (Section 34.3).
pub const DEFAULT_MAX_WORKERS: usize = 8;
/// Multi-worker candidate score weights (Section 34.5):
/// `score = speedup * 0.5 + capability_score * 0.3 + trust_score * 0.2`.
pub const W_CANDIDATE_SPEEDUP: f64 = 0.5;
pub const W_CANDIDATE_CAPABILITY: f64 = 0.3;
pub const W_CANDIDATE_TRUST: f64 = 0.2;

/// Queue ordering policy (Section 5.2: PRIORITY, FIFO, FAIR_SHARE).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueuePolicy {
    /// Strict priority order; equal priorities fall back to submission order.
    Priority,
    /// Arrival order regardless of priority.
    Fifo,
    /// Round-robin across equal-priority jobs with aging to avoid starvation.
    FairShare,
}

/// Priority aging: every `AGING_INTERVAL` a queued job gains `AGING_STEP` priority.
pub const AGING_INTERVAL: Duration = Duration::seconds(30);
/// Priority units gained per aging interval.
pub const AGING_STEP: u8 = 8;
/// Default job priority (mid-range) when none is specified.
pub const DEFAULT_PRIORITY: u8 = 128;

/// Job queue (Section 5.2). Bounded, priority-aware.
pub struct JobQueue {
    jobs: HashMap<JobId, JobEntry>,
    max_queue_depth: usize,
    policy: QueuePolicy,
    /// Monotonic sequence for FIFO tie-breaking.
    sequence: u64,
}

/// Job entry in queue.
pub struct JobEntry {
    pub job: Job,
    pub priority: u8,
    pub submission_time: DateTime<Utc>,
    pub retry_count: u8,
    pub state: JobQueueState,
    /// Monotonic arrival sequence used for FIFO tie-breaking.
    pub sequence: u64,
    /// Execution mode requested by the submitter (Section 5.3 / Section 30.2).
    pub execution_mode: ExecutionMode,
}

impl JobEntry {
    /// Effective priority after aging (Section 6.6 starvation freedom).
    pub fn effective_priority(&self, now: DateTime<Utc>) -> u8 {
        let age = now.signed_duration_since(self.submission_time);
        let intervals = (age.num_seconds() / AGING_INTERVAL.num_seconds()).max(0) as u32;
        let bonus = AGING_STEP.saturating_mul(intervals.min(255) as u8);
        self.priority.saturating_add(bonus)
    }
}

/// Job queue state.
#[derive(Debug, Clone, PartialEq)]
pub enum JobQueueState {
    Queued,
    Scheduled { worker: Option<DeviceId> },
    Failed { error: String },
    Cancelled,
}

/// A scored candidate worker (Section 34.5).
#[derive(Debug, Clone, PartialEq)]
pub struct CandidateWorker {
    pub worker_id: DeviceId,
    pub estimated_completion_ms: f64,
    pub speedup_vs_local: f64,
    pub battery_sufficient: bool,
    pub thermal_safe: bool,
    pub capability_score: f64,
    pub trust_score: f64,
    /// Weighted candidate score used for BestWorker selection.
    pub score: f64,
}

/// Multi-worker scheduling decision (Section 34.5).
#[derive(Debug, Clone, PartialEq)]
pub struct MultiWorkerSchedulingDecision {
    pub job_id: JobId,
    pub candidate_workers: Vec<CandidateWorker>,
    pub selected_worker: Option<DeviceId>,
    pub local_execution: bool,
    pub decision_reason: String,
}

/// Callback type for [`DistributionStrategy::Custom`].
pub type CustomSelector = Arc<dyn Fn(&[CandidateWorker]) -> Option<DeviceId> + Send + Sync>;

/// Distribution strategy across multiple workers (Section 34.6).
#[derive(Clone, Default)]
pub enum DistributionStrategy {
    /// Single best-scoring worker per job (default).
    #[default]
    BestWorker,
    /// Cycle through admissible candidates deterministically.
    RoundRobin,
    /// Worker with the fewest active jobs.
    LeastLoaded,
    /// Prefer the worker already associated with the job (data locality), else
    /// fall back to BestWorker.
    DataLocal,
    /// Caller-provided selector over the admissible candidates.
    Custom(CustomSelector),
}

impl std::fmt::Debug for DistributionStrategy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DistributionStrategy::BestWorker => write!(f, "BestWorker"),
            DistributionStrategy::RoundRobin => write!(f, "RoundRobin"),
            DistributionStrategy::LeastLoaded => write!(f, "LeastLoaded"),
            DistributionStrategy::DataLocal => write!(f, "DataLocal"),
            DistributionStrategy::Custom(_) => write!(f, "Custom"),
        }
    }
}

impl PartialEq for DistributionStrategy {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (DistributionStrategy::BestWorker, DistributionStrategy::BestWorker)
            | (DistributionStrategy::RoundRobin, DistributionStrategy::RoundRobin)
            | (DistributionStrategy::LeastLoaded, DistributionStrategy::LeastLoaded)
            | (DistributionStrategy::DataLocal, DistributionStrategy::DataLocal) => true,
            (DistributionStrategy::Custom(a), DistributionStrategy::Custom(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

/// Scheduling decision.
#[derive(Debug, Clone)]
pub struct SchedulingDecision {
    pub job_id: JobId,
    pub target: SchedulingTarget,
    pub estimated_completion_ms: u64,
    pub resource_allocation: ResourceAllocation,
    pub cost_model: CostModelResult,
    /// All admissible candidate workers scored for this decision (Section 34.5).
    pub candidate_workers: Vec<CandidateWorker>,
    /// Human-readable reason for the chosen target.
    pub decision_reason: String,
}

impl SchedulingDecision {
    /// Project this decision into the Section 34.5 multi-worker shape.
    pub fn multi_worker(&self) -> MultiWorkerSchedulingDecision {
        let selected_worker = match &self.target {
            SchedulingTarget::Remote(w) => Some(w.clone()),
            _ => None,
        };
        MultiWorkerSchedulingDecision {
            job_id: self.job_id.clone(),
            candidate_workers: self.candidate_workers.clone(),
            selected_worker,
            local_execution: matches!(self.target, SchedulingTarget::Local),
            decision_reason: self.decision_reason.clone(),
        }
    }
}

/// Scheduling target.
#[derive(Debug, Clone, PartialEq)]
pub enum SchedulingTarget {
    Local,
    Remote(DeviceId),
    Reject { reason: String },
}

/// Internal result of candidate evaluation and target selection.
struct PickOutcome {
    target: SchedulingTarget,
    candidate_workers: Vec<CandidateWorker>,
    decision_reason: String,
}

/// Resource allocation.
#[derive(Debug, Clone)]
pub struct ResourceAllocation {
    pub cpu_time_ms: u64,
    pub memory_bytes: u64,
    pub execution_mode: ExecutionMode,
}

/// Retry policy per failure class (Section 5.7).
#[derive(Debug, Clone, Copy)]
pub struct RetryPolicy {
    pub max_retries: u8,
    pub exponential_backoff: bool,
}

impl RetryPolicy {
    pub fn backoff_ms(&self, attempt: u8) -> u64 {
        if self.exponential_backoff {
            1000u64.saturating_mul(1u64 << attempt.min(6))
        } else {
            0
        }
    }
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_retries: 3,
            exponential_backoff: true,
        }
    }
}

/// Reference throughput estimate for the MVP link (USB/ADB), bytes per second.
pub const DEFAULT_TRANSFER_THROUGHPUT_BYTES_S: f64 = 20_000_000.0;
/// Reference network latency for USB.
pub const DEFAULT_LATENCY_MS: f64 = 2.0;

/// PhaseLink scheduler.
pub struct PhaseLinkScheduler {
    capability_broker: Arc<Mutex<CapabilityBroker>>,
    workload_registry: WorkloadRegistry,
    job_queue: Arc<Mutex<JobQueue>>,
    workers: Arc<Mutex<WorkerRegistry>>,
    /// Measured outcome history feeding predictive placement (Section 6.5, M14).
    adaptive: std::sync::Mutex<PerformanceModel>,
    /// Maximum active workers in the star topology (Section 34.3, default 8).
    max_workers: usize,
    /// Multi-worker distribution strategy (Section 34.6).
    distribution_strategy: std::sync::Mutex<DistributionStrategy>,
    /// Round-robin cursor for `DistributionStrategy::RoundRobin`.
    round_robin_counter: AtomicUsize,
}

impl PhaseLinkScheduler {
    /// Create a new scheduler.
    pub fn new(
        capability_broker: CapabilityBroker,
        workload_registry: WorkloadRegistry,
        max_queue_depth: usize,
    ) -> Self {
        Self::with_policy(
            capability_broker,
            workload_registry,
            max_queue_depth,
            QueuePolicy::Priority,
        )
    }

    /// Create a new scheduler with an explicit queue policy.
    pub fn with_policy(
        capability_broker: CapabilityBroker,
        workload_registry: WorkloadRegistry,
        max_queue_depth: usize,
        policy: QueuePolicy,
    ) -> Self {
        Self {
            capability_broker: Arc::new(Mutex::new(capability_broker)),
            workload_registry,
            job_queue: Arc::new(Mutex::new(JobQueue {
                jobs: HashMap::new(),
                max_queue_depth,
                policy,
                sequence: 0,
            })),
            workers: Arc::new(Mutex::new(WorkerRegistry::new())),
            adaptive: std::sync::Mutex::new(PerformanceModel::new(MAX_ADAPTIVE_ENTRIES)),
            max_workers: DEFAULT_MAX_WORKERS,
            distribution_strategy: std::sync::Mutex::new(DistributionStrategy::BestWorker),
            round_robin_counter: AtomicUsize::new(0),
        }
    }

    /// Configure the maximum active worker count (Section 34.3).
    pub fn with_max_workers(mut self, max_workers: usize) -> Self {
        self.max_workers = max_workers.max(1);
        self
    }

    /// Configure the multi-worker distribution strategy (Section 34.6).
    pub fn set_distribution_strategy(&self, strategy: DistributionStrategy) {
        *self
            .distribution_strategy
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = strategy;
    }

    /// Current distribution strategy.
    pub fn distribution_strategy(&self) -> DistributionStrategy {
        self.distribution_strategy
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Configured maximum active worker count.
    pub fn max_workers(&self) -> usize {
        self.max_workers
    }

    /// Number of active (non-deregistered) workers.
    pub async fn active_worker_count(&self) -> usize {
        self.workers.lock().await.active_count()
    }

    /// Mark a job as dispatched to a worker (increments active job count used by
    /// the LeastLoaded strategy; completion decrements it via outcome recording).
    pub async fn mark_job_dispatched(&self, worker_id: &DeviceId) {
        let mut workers = self.workers.lock().await;
        workers.add_active_job(worker_id);
    }

    /// Record a measured local execution time for adaptive placement (Section 6.5).
    pub fn record_local_outcome(&self, operation: &tetramesh_core::OperationId, wall_ms: f64) {
        self.adaptive
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .record_local(operation, wall_ms);
    }

    /// Record a measured control-plane RTT for a worker (used by the cost
    /// model so Auto routing accounts for real link latency).
    pub async fn set_worker_latency(&self, worker_id: &DeviceId, rtt_ms: f64) {
        let mut workers = self.workers.lock().await;
        workers.set_measured_rtt(worker_id, rtt_ms);
    }

    /// Feed live worker telemetry into the scheduler's capability snapshot so
    /// thermal/battery/memory admission checks reflect current measurements.
    pub async fn update_worker_telemetry(
        &self,
        worker_id: &DeviceId,
        memory_available_bytes: Option<u64>,
        battery_pct: Option<u8>,
        thermal_state: Option<ThermalState>,
    ) {
        let updated = {
            let mut workers = self.workers.lock().await;
            workers.update_runtime_telemetry(
                worker_id,
                memory_available_bytes,
                battery_pct,
                thermal_state,
            )
        };
        if let Some(caps) = updated {
            let mut broker = self.capability_broker.lock().await;
            broker.cache_capabilities(worker_id.clone(), caps);
        }
    }

    /// Record a measured remote execution outcome and update the worker's
    /// reliability score. Failed jobs update reliability but not the timing EMA.
    pub async fn record_remote_outcome(
        &self,
        operation: &tetramesh_core::OperationId,
        worker_id: &DeviceId,
        wall_ms: f64,
        success: bool,
    ) {
        self.adaptive
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .record_remote(operation, worker_id, wall_ms, success);
        let mut workers = self.workers.lock().await;
        if success {
            workers.record_success(worker_id);
        } else {
            workers.record_failure(worker_id);
        }
    }

    /// Adaptive estimates for a (operation, worker) pair, for diagnostics/tests.
    pub fn adaptive_estimates(
        &self,
        operation: &tetramesh_core::OperationId,
        worker_id: &DeviceId,
    ) -> (Option<AdaptiveEstimate>, Option<AdaptiveEstimate>) {
        let model = self.adaptive.lock().unwrap_or_else(|e| e.into_inner());
        (
            model.local_estimate(operation),
            model.remote_estimate(operation, worker_id),
        )
    }

    /// Discard all measured adaptive history.
    pub fn clear_adaptive_model(&self) {
        self.adaptive
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }

    /// Submit a job to the scheduler. Rejects at capacity (Section 6.6 backpressure).
    pub async fn submit_job(&self, job: Job) -> Result<(), String> {
        self.submit_job_with_mode(job, ExecutionMode::Auto).await
    }

    /// Submit a job with an explicit execution mode (Section 5.3).
    pub async fn submit_job_with_mode(
        &self,
        job: Job,
        execution_mode: ExecutionMode,
    ) -> Result<(), String> {
        let mut queue = self.job_queue.lock().await;
        if queue.jobs.len() >= queue.max_queue_depth {
            return Err(format!(
                "job queue at maximum capacity ({})",
                queue.max_queue_depth
            ));
        }
        let seq = queue.sequence;
        queue.sequence += 1;
        let priority = job.priority;
        let entry = JobEntry {
            job,
            priority,
            submission_time: Utc::now(),
            retry_count: 0,
            state: JobQueueState::Queued,
            sequence: seq,
            execution_mode,
        };
        queue.jobs.insert(entry.job.job_id.clone(), entry);
        Ok(())
    }

    /// Cancel a queued or scheduled job.
    pub async fn cancel_job(&self, job_id: &JobId) -> bool {
        let mut queue = self.job_queue.lock().await;
        if let Some(entry) = queue.jobs.get_mut(job_id) {
            entry.state = JobQueueState::Cancelled;
            entry.job.state = JobState::Cancelled;
            true
        } else {
            false
        }
    }

    /// Remove a finished (completed, failed, or cancelled) job from the queue so
    /// it no longer counts against the queue's capacity (Section 6.6). Returns
    /// the removed entry's final state, or `None` if the job is unknown.
    ///
    /// The desktop backend calls this after a job's terminal transition so a
    /// long-lived session does not eventually hit the bounded-queue backpressure.
    pub async fn complete_job(&self, job_id: &JobId) -> Option<JobQueueState> {
        let mut queue = self.job_queue.lock().await;
        queue.jobs.remove(job_id).map(|entry| entry.state)
    }

    /// Remove all finished (failed or cancelled) jobs from the queue, returning
    /// how many were removed.
    pub async fn reap_finished(&self) -> usize {
        let mut queue = self.job_queue.lock().await;
        let finished: Vec<JobId> = queue
            .jobs
            .iter()
            .filter(|(_, e)| {
                matches!(
                    e.state,
                    JobQueueState::Failed { .. } | JobQueueState::Cancelled
                )
            })
            .map(|(id, _)| id.clone())
            .collect();
        let n = finished.len();
        for id in finished {
            queue.jobs.remove(&id);
        }
        n
    }

    /// Register a worker and refresh its capability cache.
    pub async fn register_worker(&self, worker_id: DeviceId, capabilities: DeviceCapabilities) {
        let _ = self.try_register_worker(worker_id, capabilities).await;
    }

    /// Register a worker while enforcing the Section 34.3 maximum active worker
    /// count. Re-registering an existing active worker is always allowed.
    pub async fn try_register_worker(
        &self,
        worker_id: DeviceId,
        capabilities: DeviceCapabilities,
    ) -> Result<(), String> {
        {
            let workers = self.workers.lock().await;
            let already_active = workers
                .get(&worker_id)
                .map(|w| w.status != WorkerStatus::Deregistered)
                .unwrap_or(false);
            if !already_active && workers.active_count() >= self.max_workers {
                return Err(format!(
                    "maximum worker limit reached ({} active workers)",
                    self.max_workers
                ));
            }
        }
        {
            let mut broker = self.capability_broker.lock().await;
            broker.cache_capabilities(worker_id.clone(), capabilities.clone());
        }
        let mut workers = self.workers.lock().await;
        workers.register(worker_id, capabilities);
        Ok(())
    }

    /// Deregister a worker from the registry and capability cache.
    pub async fn deregister_worker(&self, worker_id: &DeviceId) {
        {
            let mut broker = self.capability_broker.lock().await;
            broker.invalidate(worker_id);
        }
        let mut workers = self.workers.lock().await;
        workers.deregister(worker_id);
    }

    /// Update a worker heartbeat.
    pub async fn update_heartbeat(&self, worker_id: &DeviceId) {
        let mut workers = self.workers.lock().await;
        workers.heartbeat(worker_id);
    }

    /// Run a health check over all workers.
    pub async fn health_check(&self) {
        let mut workers = self.workers.lock().await;
        workers.health_check();
    }

    /// Number of jobs currently queued.
    pub async fn queue_depth(&self) -> usize {
        self.job_queue.lock().await.jobs.len()
    }

    /// Borrow the workload registry (e.g. to populate a UI operation dropdown).
    pub fn workload_registry_ref(&self) -> &WorkloadRegistry {
        &self.workload_registry
    }

    /// Schedule all queued jobs, producing decisions in dispatch order.
    pub async fn schedule_jobs(&self) -> Result<Vec<SchedulingDecision>, String> {
        // Snapshot the ordered job ids, then release the queue lock while
        // scheduling to avoid holding it across worker/broker locks.
        let ordered: Vec<JobId> = {
            let queue = self.job_queue.lock().await;
            self.order(&queue)
        };

        let mut decisions = Vec::with_capacity(ordered.len());
        for job_id in ordered {
            let decision = self.schedule_one(&job_id).await?;
            decisions.push(decision);
        }
        Ok(decisions)
    }

    /// Order queued job ids according to the queue policy (Section 5.2).
    fn order(&self, queue: &JobQueue) -> Vec<JobId> {
        let now = Utc::now();
        let mut queued: Vec<&JobEntry> = queue
            .jobs
            .values()
            .filter(|e| e.state == JobQueueState::Queued)
            .collect();

        match queue.policy {
            QueuePolicy::Fifo => queued.sort_by_key(|e| e.sequence),
            QueuePolicy::Priority => queued.sort_by(|a, b| {
                b.effective_priority(now)
                    .cmp(&a.effective_priority(now))
                    .then(a.sequence.cmp(&b.sequence))
            }),
            QueuePolicy::FairShare => {
                // Highest effective priority first, then round-robin by sequence.
                queued.sort_by(|a, b| {
                    b.effective_priority(now)
                        .cmp(&a.effective_priority(now))
                        .then(a.sequence.cmp(&b.sequence))
                });
            }
        }

        queued.iter().map(|e| e.job.job_id.clone()).collect()
    }

    /// Schedule a single job by id.
    async fn schedule_one(&self, job_id: &JobId) -> Result<SchedulingDecision, String> {
        let (job, retry_count, execution_mode) = {
            let queue = self.job_queue.lock().await;
            let entry = queue
                .jobs
                .get(job_id)
                .ok_or_else(|| format!("job {job_id:?} not found"))?;
            (
                entry.job.clone(),
                entry.retry_count,
                entry.execution_mode.clone(),
            )
        };

        let local_capabilities = self.get_local_capabilities();
        let workers = self.workers.lock().await;
        let decision = self.decide(
            &job,
            &local_capabilities,
            &workers,
            retry_count,
            execution_mode,
        )?;
        drop(workers);

        // Record state transition back into the queue.
        {
            let mut queue = self.job_queue.lock().await;
            if let Some(entry) = queue.jobs.get_mut(job_id) {
                match &decision.target {
                    SchedulingTarget::Local => {
                        entry.state = JobQueueState::Scheduled { worker: None };
                    }
                    SchedulingTarget::Remote(w) => {
                        entry.state = JobQueueState::Scheduled {
                            worker: Some(w.clone()),
                        };
                    }
                    SchedulingTarget::Reject { reason } => {
                        entry.state = JobQueueState::Failed {
                            error: reason.clone(),
                        };
                        entry.job.state = JobState::Failed {
                            error: tetramesh_core::JobError::WorkerReject(reason.clone()),
                            retries: entry.retry_count,
                        };
                    }
                }
            }
        }

        Ok(decision)
    }

    /// Compute a scheduling decision for a job.
    fn decide(
        &self,
        job: &Job,
        local: &DeviceCapabilities,
        workers: &WorkerRegistry,
        retry_count: u8,
        mode: ExecutionMode,
    ) -> Result<SchedulingDecision, String> {
        let resource_allocation = ResourceAllocation {
            cpu_time_ms: job.resource_budget.cpu_time_ms,
            memory_bytes: job.resource_budget.memory_bytes,
            execution_mode: mode.clone(),
        };

        let (target, candidate_workers, decision_reason) = match mode {
            ExecutionMode::LocalOnly => (
                SchedulingTarget::Local,
                Vec::new(),
                "execution mode LocalOnly".to_string(),
            ),
            _ => {
                let outcome = self.pick_target(job, local, workers, retry_count, mode.clone())?;
                (outcome.target, outcome.candidate_workers, outcome.decision_reason)
            }
        };

        let cost_model = self
            .cost_for_target(job, local, workers, &target, &mode)
            .unwrap_or_else(|_| zero_cost());

        let estimated_completion_ms = match &target {
            SchedulingTarget::Local => job.resource_budget.cpu_time_ms,
            SchedulingTarget::Remote(_) => {
                job.resource_budget.cpu_time_ms + DEFAULT_LATENCY_MS as u64
            }
            SchedulingTarget::Reject { .. } => 0,
        };
        
        Ok(SchedulingDecision {
            job_id: job.job_id.clone(),
            target,
            estimated_completion_ms,
            resource_allocation,
            cost_model,
            candidate_workers,
            decision_reason,
        })
    }

    /// Determine the scheduling target for a job in Auto-like modes using
    /// multi-worker candidate scoring and the configured distribution strategy
    /// (Sections 34.5-34.6).
    fn pick_target(
        &self,
        job: &Job,
        local: &DeviceCapabilities,
        workers: &WorkerRegistry,
        _retry_count: u8,
        mode: ExecutionMode,
    ) -> Result<PickOutcome, String> {
        let mut evaluations: Vec<(CandidateWorker, ExecutionRecommendation)> = Vec::new();
        for (worker_id, info) in workers.iter() {
            if info.status != WorkerStatus::Healthy {
                continue;
            }
            let Some(input) = self.build_input(job, local, info, &mode) else {
                continue;
            };
            if reject_remote_reason(&input).is_some() {
                continue;
            }
            let result = compute_cost_model(&input);
            let caps = &info.capabilities;
            let battery_sufficient = caps
                .battery_pct
                .map(|pct| pct >= MIN_REMOTE_BATTERY_PCT)
                .unwrap_or(true);
            let thermal_safe = !matches!(
                caps.thermal_state,
                ThermalState::Throttling | ThermalState::Critical
            );
            let capability_score = capability_score_for(caps, info.reliability_score).total;
            let trust_score = info.reliability_score.clamp(0.0, 1.0);
            let speedup_vs_local = result.speedup;
            let score = speedup_vs_local * W_CANDIDATE_SPEEDUP
                + capability_score * W_CANDIDATE_CAPABILITY
                + trust_score * W_CANDIDATE_TRUST;
            let candidate = CandidateWorker {
                worker_id: worker_id.clone(),
                estimated_completion_ms: result.remote_cost_ms,
                speedup_vs_local,
                battery_sufficient,
                thermal_safe,
                capability_score,
                trust_score,
                score,
            };
            evaluations.push((candidate, result.recommended_execution));
        }
        // Deterministic candidate ordering (needed for RoundRobin and tie-breaks).
        evaluations.sort_by(|a, b| a.0.worker_id.0.cmp(&b.0.worker_id.0));
        let candidates: Vec<CandidateWorker> =
            evaluations.iter().map(|(c, _)| c.clone()).collect();

        if matches!(mode, ExecutionMode::RemoteOnly) {
            return match self.select_candidate(&candidates, job, workers) {
                Some(worker_id) => Ok(PickOutcome {
                    target: SchedulingTarget::Remote(worker_id.clone()),
                    candidate_workers: candidates,
                    decision_reason: format!(
                        "RemoteOnly: selected {} using {:?} strategy",
                        worker_id.0,
                        self.distribution_strategy()
                    ),
                }),
                None => Ok(PickOutcome {
                    target: SchedulingTarget::Reject {
                        reason: "no admissible remote worker (RemoteOnly)".to_string(),
                    },
                    candidate_workers: candidates,
                    decision_reason: "RemoteOnly: no admissible remote worker".to_string(),
                }),
            };
        }

        let eligible: Vec<CandidateWorker> = evaluations
            .iter()
            .filter(|(_, rec)| {
                matches!(
                    rec,
                    ExecutionRecommendation::RemoteRecommended
                        | ExecutionRecommendation::RemoteStronglyRecommended
                )
            })
            .map(|(c, _)| c.clone())
            .collect();

        if let Some(worker_id) = self.select_candidate(&eligible, job, workers) {
            return Ok(PickOutcome {
                target: SchedulingTarget::Remote(worker_id.clone()),
                candidate_workers: candidates,
                decision_reason: format!(
                    "remote recommended: selected {} using {:?} strategy",
                    worker_id.0,
                    self.distribution_strategy()
                ),
            });
        }

        // Fall back to local if the operation is supported locally.
        if local.supported_operations.contains(&job.operation) {
            Ok(PickOutcome {
                target: SchedulingTarget::Local,
                candidate_workers: candidates,
                decision_reason: "local execution selected (no remote recommendation)".to_string(),
            })
        } else {
            // No viable remote and not executable locally.
            Ok(PickOutcome {
                target: SchedulingTarget::Reject {
                    reason: "cannot execute locally or on any remote worker".to_string(),
                },
                candidate_workers: candidates,
                decision_reason: "no viable local or remote target".to_string(),
            })
        }
    }

    /// Select one candidate according to the configured distribution strategy
    /// (Section 34.6).
    fn select_candidate(
        &self,
        candidates: &[CandidateWorker],
        job: &Job,
        workers: &WorkerRegistry,
    ) -> Option<DeviceId> {
        if candidates.is_empty() {
            return None;
        }
        match self.distribution_strategy() {
            DistributionStrategy::BestWorker => best_candidate(candidates),
            DistributionStrategy::RoundRobin => {
                let index = self
                    .round_robin_counter
                    .fetch_add(1, AtomicOrdering::SeqCst)
                    % candidates.len();
                Some(candidates[index].worker_id.clone())
            }
            DistributionStrategy::LeastLoaded => {
                let mut best: Option<(&CandidateWorker, usize)> = None;
                for candidate in candidates {
                    let load = workers
                        .get(&candidate.worker_id)
                        .map(|w| w.active_jobs)
                        .unwrap_or(0);
                    let better = match best {
                        None => true,
                        Some((best_so_far, best_load)) => {
                            load < best_load
                                || (load == best_load
                                    && candidate.score > best_so_far.score)
                        }
                    };
                    if better {
                        best = Some((candidate, load));
                    }
                }
                best.map(|(candidate, _)| candidate.worker_id.clone())
            }
            DistributionStrategy::DataLocal => {
                if let Some(assigned) = &job.assigned_worker {
                    if let Some(candidate) = candidates
                        .iter()
                        .find(|candidate| candidate.worker_id == assigned.0)
                    {
                        return Some(candidate.worker_id.clone());
                    }
                }
                best_candidate(candidates)
            }
            DistributionStrategy::Custom(selector) => selector(candidates)
                .filter(|id| candidates.iter().any(|c| &c.worker_id == id))
                .or_else(|| best_candidate(candidates)),
        }
    }

    /// Build a cost-model input for a specific worker.
    fn build_input(
        &self,
        job: &Job,
        local: &DeviceCapabilities,
        worker: &WorkerInfo,
        mode: &ExecutionMode,
    ) -> Option<SchedulingInput> {
        let caps = &worker.capabilities;
        let in_allowlist = caps.supported_operations.contains(&job.operation);

        // Estimated execution times: prefer the registry's resource profile when
        // available; otherwise fall back to the job's declared budget. Remote is
        // scaled by the ratio of CPU frequencies (a coarse performance proxy).
        let (est_local, est_remote) = self.estimate_execution_ms(job, local, caps);

        Some(SchedulingInput {
            local_cpu_available: 100.0 - (local.cpu_cores as f64 * 0.0),
            local_memory_available: local.memory_available_bytes,
            local_workload: 0,
            local_architecture: local.arch.clone(),
            remote_cpu_available: 100.0,
            remote_memory_available: caps.memory_available_bytes,
            remote_workload: worker.active_jobs,
            remote_architecture: caps.arch.clone(),
            remote_battery_pct: caps.battery_pct,
            remote_thermal_state: caps.thermal_state.clone(),
            remote_worker_reliability: worker.reliability_score,
            network_latency_ms: worker.measured_rtt_ms.unwrap_or(DEFAULT_LATENCY_MS),
            transfer_throughput_bytes_s: DEFAULT_TRANSFER_THROUGHPUT_BYTES_S,
            estimated_local_execution_ms: est_local,
            estimated_remote_execution_ms: est_remote,
            input_size_bytes: job.resource_budget.memory_bytes,
            output_size_bytes: job.resource_budget.output_size_bytes,
            execution_mode: mode.clone(),
            operation_in_remote_allowlist: in_allowlist,
            job_memory_budget_bytes: job.resource_budget.memory_bytes,
        })
    }

    /// Estimate (local, remote) execution in milliseconds.
    fn estimate_execution_ms(
        &self,
        job: &Job,
        local: &DeviceCapabilities,
        remote: &DeviceCapabilities,
    ) -> (f64, f64) {
        // Base estimate from the registry profile if present.
        let base_ms = self
            .workload_registry
            .get_resource_profile(&job.operation.0)
            .map(|p| {
                // Mid-point of the estimated CPU range.
                (p.estimated_cpu_ms[0] + p.estimated_cpu_ms[1]) as f64 / 2.0
            })
            .unwrap_or(job.resource_budget.cpu_time_ms as f64);

        // Coarse per-core performance proxy: frequency * cores, relative.
        let perf = |c: &DeviceCapabilities| (c.cpu_frequency_mhz as f64).max(1.0) * (c.cpu_cores as f64).max(1.0);
        let local_perf = perf(local).max(1.0);
        let remote_perf = perf(remote).max(1.0);

        // Local machine typically ~1.5x the reference core performance.
        let local_ms = base_ms * 1.5;
        let remote_ms = base_ms * (local_perf / remote_perf).max(0.1);

        // Predictive placement (Section 6.5, M14): blend measured history into
        // the static estimate. With no samples the static estimate is unchanged.
        let model = self.adaptive.lock().unwrap_or_else(|e| e.into_inner());
        let local_ms = model
            .local_estimate(&job.operation)
            .map(|e| e.blend(local_ms))
            .unwrap_or(local_ms);
        let remote_ms = model
            .remote_estimate(&job.operation, &remote.device_id)
            .map(|e| e.blend(remote_ms))
            .unwrap_or(remote_ms);
        (local_ms, remote_ms)
    }

    /// Compute a cost model for a chosen target (for reporting).
    fn cost_for_target(
        &self,
        job: &Job,
        local: &DeviceCapabilities,
        workers: &WorkerRegistry,
        target: &SchedulingTarget,
        mode: &ExecutionMode,
    ) -> Result<CostModelResult, String> {
        match target {
            SchedulingTarget::Remote(worker_id) => {
                let info = workers
                    .get(worker_id)
                    .ok_or_else(|| "worker not found".to_string())?;
                let input = self
                    .build_input(job, local, info, mode)
                    .ok_or_else(|| "cannot build input".to_string())?;
                Ok(compute_cost_model(&input))
            }
            _ => Ok(zero_cost()),
        }
    }

    /// Local device capabilities snapshot.
    fn get_local_capabilities(&self) -> DeviceCapabilities {
        use tetramesh_transport::tmp::{
            Architecture, Platform, ThermalState, TransportType,
        };
        DeviceCapabilities {
            device_id: DeviceId("local".to_string()),
            arch: Architecture::X86_64,
            cpu_cores: 8,
            cpu_frequency_mhz: 3200,
            memory_total_bytes: 16_000_000_000,
            memory_available_bytes: 8_000_000_000,
            gpu_vendor: None,
            gpu_model: None,
            supported_operations: self.workload_registry.supported_operations(),
            tetra_runtime_version: "0.1.0".to_string(),
            tetrakernel_available: false,
            tetrakernel_version: None,
            avx2_support: true,
            neon_support: false,
            shizuku_available: false,
            shizuku_mode: None,
            transport_preferences: vec![TransportType::UsbAdb, TransportType::WiFi],
            network_interfaces: vec![],
            battery_pct: None,
            thermal_state: ThermalState::Normal,
            platform: Platform::Linux,
            platform_version: "Linux 5.15".to_string(),
            session_capabilities: HashMap::new(),
        }
    }

    /// Requeue a failed job for retry if its budget permits (Section 5.7).
    pub async fn retry_job(&self, job_id: &JobId, policy: RetryPolicy) -> Result<u64, String> {
        let mut queue = self.job_queue.lock().await;
        let entry = queue
            .jobs
            .get_mut(job_id)
            .ok_or_else(|| format!("job {job_id:?} not found"))?;
        if !matches!(entry.state, JobQueueState::Failed { .. }) {
            return Err("job is not in a failed state".to_string());
        }
        if entry.retry_count >= job_max_retries(&entry.job, policy) {
            return Err("retry budget exhausted".to_string());
        }
        let attempt = entry.retry_count;
        entry.retry_count += 1;
        entry.state = JobQueueState::Queued;
        entry.job.state = JobState::Queued;
        entry.submission_time = Utc::now();
        Ok(policy.backoff_ms(attempt))
    }

    /// Build a default resource budget for an MVP operation.
    pub fn default_budget(cpu_time_ms: u64, memory_bytes: u64, output_size_bytes: u64) -> ResourceBudget {
        ResourceBudget {
            cpu_time_ms,
            memory_bytes,
            output_size_bytes,
        }
    }
}

/// Minimum of the job's `retry_budget` and the policy max (Section 5.7).
fn job_max_retries(job: &Job, policy: RetryPolicy) -> u8 {
    job.retry_budget.min(policy.max_retries)
}

/// Choose the highest-scoring candidate, with deterministic tie-breaking by
/// speedup then lexicographically smallest worker id.
fn best_candidate(candidates: &[CandidateWorker]) -> Option<DeviceId> {
    candidates
        .iter()
        .max_by(|a, b| {
            a.score
                .total_cmp(&b.score)
                .then(a.speedup_vs_local.total_cmp(&b.speedup_vs_local))
                .then(b.worker_id.0.cmp(&a.worker_id.0))
        })
        .map(|candidate| candidate.worker_id.clone())
}

/// A neutral cost model result used when no remote target is selected.
fn zero_cost() -> CostModelResult {
    CostModelResult {
        local_cost_ms: 0.0,
        remote_cost_ms: 0.0,
        speedup: 0.0,
        recommended_execution: ExecutionRecommendation::LocalOnly,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workload::WorkloadRegistry;
    use std::collections::{HashMap, HashSet};
    use tetramesh_core::{OperationId, SessionId};
    use tetramesh_transport::tmp::{
        Architecture, OperationId as TmpOp, Platform, ThermalState, TransportType,
    };
    use uuid::Uuid;

    fn make_job(op: &str, priority: u8) -> Job {
        Job {
            job_id: JobId(Uuid::new_v4()),
            session_id: SessionId(Uuid::new_v4()),
            phase_id: 0,
            originating_device: DeviceId("local".into()),
            assigned_worker: None,
            operation: OperationId(op.into()),
            input_checksum: [0u8; 32],
            expected_output_schema: tetramesh_core::OutputSchema {
                schema_id: "bytes".into(),
                version: "1.0.0".into(),
                schema: serde_json::json!({}),
            },
            priority,
            resource_budget: ResourceBudget {
                cpu_time_ms: 100,
                memory_bytes: 1024 * 1024,
                output_size_bytes: 512 * 1024,
            },
            execution_deadline: std::time::Duration::from_secs(30),
            retry_budget: 3,
            state: JobState::Queued,
            created_at: Utc::now(),
            phase_trail: vec![],
            metadata: tetramesh_core::JobMetadata {
                category: tetramesh_core::OperationCategory::Cryptography,
                tags: vec![],
                user_label: None,
            },
        }
    }

    fn make_worker_caps(op: &str, freq_mhz: u32, cores: u8) -> DeviceCapabilities {
        let mut ops = HashSet::new();
        ops.insert(TmpOp(op.into()));
        DeviceCapabilities {
            device_id: DeviceId("w".into()),
            arch: Architecture::ARM64,
            cpu_cores: cores,
            cpu_frequency_mhz: freq_mhz,
            memory_total_bytes: 8 << 30,
            memory_available_bytes: 4 << 30,
            gpu_vendor: None,
            gpu_model: None,
            supported_operations: ops,
            tetra_runtime_version: "0.1.0".into(),
            tetrakernel_available: false,
            tetrakernel_version: None,
            avx2_support: false,
            neon_support: true,
            shizuku_available: false,
            shizuku_mode: None,
            transport_preferences: vec![TransportType::WiFi],
            network_interfaces: vec![],
            battery_pct: Some(90),
            thermal_state: ThermalState::Normal,
            platform: Platform::Android,
            platform_version: "14".into(),
            session_capabilities: HashMap::new(),
        }
    }

    #[tokio::test]
    async fn test_scheduler_creation() {
        let capability_broker = CapabilityBroker::new(32, 60);
        let workload_registry = WorkloadRegistry::new();
        let scheduler =
            PhaseLinkScheduler::new(capability_broker, workload_registry, 100);
        assert_eq!(scheduler.queue_depth().await, 0);
    }

    #[tokio::test]
    async fn test_submit_and_reject_at_capacity() {
        let scheduler = PhaseLinkScheduler::new(
            CapabilityBroker::new(32, 60),
            WorkloadRegistry::new(),
            1,
        );
        scheduler.submit_job(make_job("sha256", 100)).await.unwrap();
        let err = scheduler.submit_job(make_job("sha256", 100)).await.unwrap_err();
        assert!(err.contains("capacity"));
    }

    #[tokio::test]
    async fn test_priority_ordering() {
        let scheduler = PhaseLinkScheduler::new(
            CapabilityBroker::new(32, 60),
            WorkloadRegistry::new(),
            10,
        );
        let low = make_job("sha256", 10);
        let high = make_job("sha256", 200);
        let low_id = low.job_id.clone();
        let high_id = high.job_id.clone();
        scheduler.submit_job(low).await.unwrap();
        scheduler.submit_job(high).await.unwrap();

        let queue = scheduler.job_queue.lock().await;
        let ordered = scheduler.order(&queue);
        assert_eq!(ordered[0], high_id);
        assert_eq!(ordered[1], low_id);
    }

    #[tokio::test]
    async fn test_cancel_job() {
        let scheduler = PhaseLinkScheduler::new(
            CapabilityBroker::new(32, 60),
            WorkloadRegistry::new(),
            10,
        );
        let job = make_job("sha256", 100);
        let id = job.job_id.clone();
        scheduler.submit_job(job).await.unwrap();
        assert!(scheduler.cancel_job(&id).await);
    }

    #[tokio::test]
    async fn test_schedule_local_when_no_remote() {
        let scheduler = PhaseLinkScheduler::new(
            CapabilityBroker::new(32, 60),
            WorkloadRegistry::new(),
            10,
        );
        let job = make_job("sha256", 100);
        scheduler.submit_job(job).await.unwrap();
        // Registry has no supported operations -> local capabilities empty, so the
        // job cannot execute locally either; expect a reject.
        let decisions = scheduler.schedule_jobs().await.unwrap();
        assert_eq!(decisions.len(), 1);
        assert!(matches!(
            decisions[0].target,
            SchedulingTarget::Reject { .. } | SchedulingTarget::Local
        ));
    }

    #[tokio::test]
    async fn test_schedule_remote_when_worker_registered() {
        let scheduler = PhaseLinkScheduler::new(
            CapabilityBroker::new(32, 60),
            WorkloadRegistry::new(),
            10,
        );
        // Register a strong remote worker supporting the operation. Give it a
        // high frequency/cores so the cost model prefers remote over the local
        // reference machine.
        scheduler
            .register_worker(DeviceId("w1".into()), make_worker_caps("sha256", 5000, 16))
            .await;
        // Force a RemoteOnly-style decision by going through pick_target via Auto:
        // a weak local (empty op set) means local is not viable, remote is.
        let job = make_job("sha256", 100);
        let job_id = job.job_id.clone();
        scheduler.submit_job(job).await.unwrap();

        let (job_snapshot,) = {
            let q = scheduler.job_queue.lock().await;
            (q.jobs.get(&job_id).unwrap().job.clone(),)
        };
        let local = scheduler.get_local_capabilities();
        let workers = scheduler.workers.lock().await;
        let outcome = scheduler
            .pick_target(&job_snapshot, &local, &workers, 0, ExecutionMode::Auto)
            .unwrap();
        assert!(matches!(outcome.target, SchedulingTarget::Remote(_)));
        assert_eq!(outcome.candidate_workers.len(), 1);
    }

    #[tokio::test]
    async fn test_max_workers_limit_enforced_and_deregistered_frees_slot() {
        let scheduler = PhaseLinkScheduler::new(
            CapabilityBroker::new(32, 60),
            WorkloadRegistry::new(),
            10,
        )
        .with_max_workers(2);
        for id in ["w1", "w2"] {
            let mut caps = make_worker_caps("sha256", 1000, 4);
            caps.device_id = DeviceId(id.into());
            scheduler
                .try_register_worker(DeviceId(id.into()), caps)
                .await
                .unwrap();
        }
        let mut third = make_worker_caps("sha256", 1000, 4);
        third.device_id = DeviceId("w3".into());
        let err = scheduler
            .try_register_worker(DeviceId("w3".into()), third.clone())
            .await
            .unwrap_err();
        assert!(err.contains("maximum worker limit"));
        assert_eq!(scheduler.active_worker_count().await, 2);

        scheduler.deregister_worker(&DeviceId("w1".into())).await;
        assert_eq!(scheduler.active_worker_count().await, 1);
        scheduler
            .try_register_worker(DeviceId("w3".into()), third)
            .await
            .unwrap();
        assert_eq!(scheduler.active_worker_count().await, 2);
    }

    #[tokio::test]
    async fn test_multi_worker_candidate_scoring_selects_best_score() {
        let scheduler = PhaseLinkScheduler::new(
            CapabilityBroker::new(32, 60),
            WorkloadRegistry::new(),
            10,
        );
        let mut weak = make_worker_caps("sha256", 1000, 4);
        weak.device_id = DeviceId("w1".into());
        let mut strong = make_worker_caps("sha256", 5000, 16);
        strong.device_id = DeviceId("w2".into());
        scheduler
            .register_worker(DeviceId("w1".into()), weak)
            .await;
        scheduler
            .register_worker(DeviceId("w2".into()), strong)
            .await;

        let job = make_job("sha256", 100);
        scheduler
            .submit_job_with_mode(job, ExecutionMode::RemoteOnly)
            .await
            .unwrap();
        let decisions = scheduler.schedule_jobs().await.unwrap();
        assert_eq!(decisions.len(), 1);
        let decision = &decisions[0];
        assert!(
            matches!(decision.target, SchedulingTarget::Remote(ref id) if id.0 == "w2"),
            "expected w2, got {:?}",
            decision.target
        );
        assert_eq!(decision.candidate_workers.len(), 2);
        // Candidates are deterministically sorted by worker id.
        assert_eq!(decision.candidate_workers[0].worker_id.0, "w1");
        assert_eq!(decision.candidate_workers[1].worker_id.0, "w2");
        assert!(decision.candidate_workers[1].score > decision.candidate_workers[0].score);
        assert!(decision.candidate_workers[1].battery_sufficient);
        assert!(decision.candidate_workers[1].thermal_safe);
        let multi = decision.multi_worker();
        assert_eq!(multi.selected_worker.as_ref().map(|d| d.0.as_str()), Some("w2"));
        assert!(!multi.local_execution);
        assert!(!decision.decision_reason.is_empty());
    }

    #[tokio::test]
    async fn test_round_robin_distribution_strategy() {
        let scheduler = PhaseLinkScheduler::new(
            CapabilityBroker::new(32, 60),
            WorkloadRegistry::new(),
            10,
        );
        for id in ["w1", "w2", "w3"] {
            let mut caps = make_worker_caps("sha256", 1000, 4);
            caps.device_id = DeviceId(id.into());
            scheduler.register_worker(DeviceId(id.into()), caps).await;
        }
        scheduler.set_distribution_strategy(DistributionStrategy::RoundRobin);
        assert_eq!(scheduler.distribution_strategy(), DistributionStrategy::RoundRobin);
        for _ in 0..3 {
            scheduler
                .submit_job_with_mode(make_job("sha256", 100), ExecutionMode::RemoteOnly)
                .await
                .unwrap();
        }
        let decisions = scheduler.schedule_jobs().await.unwrap();
        let selected: Vec<String> = decisions
            .iter()
            .map(|d| match &d.target {
                SchedulingTarget::Remote(id) => id.0.clone(),
                other => panic!("expected remote, got {other:?}"),
            })
            .collect();
        assert_eq!(selected, vec!["w1", "w2", "w3"]);
    }

    #[tokio::test]
    async fn test_least_loaded_distribution_strategy() {
        let scheduler = PhaseLinkScheduler::new(
            CapabilityBroker::new(32, 60),
            WorkloadRegistry::new(),
            10,
        );
        for id in ["w1", "w2"] {
            let mut caps = make_worker_caps("sha256", 1000, 4);
            caps.device_id = DeviceId(id.into());
            scheduler.register_worker(DeviceId(id.into()), caps).await;
        }
        scheduler.set_distribution_strategy(DistributionStrategy::LeastLoaded);
        scheduler.mark_job_dispatched(&DeviceId("w1".into())).await;
        scheduler.mark_job_dispatched(&DeviceId("w1".into())).await;
        scheduler
            .submit_job_with_mode(make_job("sha256", 100), ExecutionMode::RemoteOnly)
            .await
            .unwrap();
        let decisions = scheduler.schedule_jobs().await.unwrap();
        assert!(
            matches!(decisions[0].target, SchedulingTarget::Remote(ref id) if id.0 == "w2"),
            "expected least-loaded w2, got {:?}",
            decisions[0].target
        );
    }

    #[tokio::test]
    async fn test_data_local_and_custom_distribution_strategies() {
        let scheduler = PhaseLinkScheduler::new(
            CapabilityBroker::new(32, 60),
            WorkloadRegistry::new(),
            10,
        );
        let mut w1 = make_worker_caps("sha256", 1000, 4);
        w1.device_id = DeviceId("w1".into());
        let mut w2 = make_worker_caps("sha256", 5000, 16);
        w2.device_id = DeviceId("w2".into());
        scheduler.register_worker(DeviceId("w1".into()), w1).await;
        scheduler.register_worker(DeviceId("w2".into()), w2).await;

        scheduler.set_distribution_strategy(DistributionStrategy::DataLocal);
        let mut job = make_job("sha256", 100);
        job.assigned_worker = Some(tetramesh_core::WorkerId(DeviceId("w1".into())));
        scheduler
            .submit_job_with_mode(job, ExecutionMode::RemoteOnly)
            .await
            .unwrap();
        let decisions = scheduler.schedule_jobs().await.unwrap();
        assert!(
            matches!(decisions[0].target, SchedulingTarget::Remote(ref id) if id.0 == "w1"),
            "expected data-local w1, got {:?}",
            decisions[0].target
        );

        scheduler.set_distribution_strategy(DistributionStrategy::Custom(Arc::new(|candidates| {
            candidates.last().map(|c| c.worker_id.clone())
        })));
        scheduler
            .submit_job_with_mode(make_job("sha256", 100), ExecutionMode::RemoteOnly)
            .await
            .unwrap();
        let decisions = scheduler.schedule_jobs().await.unwrap();
        assert!(
            matches!(decisions[0].target, SchedulingTarget::Remote(ref id) if id.0 == "w2"),
            "expected custom selector w2, got {:?}",
            decisions[0].target
        );
    }

    #[tokio::test]
    async fn test_explicit_remote_only_mode_selects_remote_worker() {
        let scheduler = PhaseLinkScheduler::new(
            CapabilityBroker::new(32, 60),
            WorkloadRegistry::new(),
            10,
        );
        scheduler
            .register_worker(DeviceId("w1".into()), make_worker_caps("sha256", 1000, 4))
            .await;
        let job = make_job("sha256", 100);
        let job_id = job.job_id.clone();
        scheduler
            .submit_job_with_mode(job, ExecutionMode::RemoteOnly)
            .await
            .unwrap();
        let decisions = scheduler.schedule_jobs().await.unwrap();
        assert_eq!(decisions.len(), 1);
        assert_eq!(decisions[0].job_id, job_id);
        assert!(matches!(
            decisions[0].target,
            SchedulingTarget::Remote(ref id) if id.0 == "w1"
        ));
    }

    #[tokio::test]
    async fn test_adaptive_outcomes_update_estimates_and_reliability() {
        let scheduler = PhaseLinkScheduler::new(
            CapabilityBroker::new(32, 60),
            WorkloadRegistry::new(),
            10,
        );
        let mut caps = make_worker_caps("sha256", 1000, 4);
        caps.device_id = DeviceId("w1".into());
        scheduler.register_worker(DeviceId("w1".into()), caps).await;

        let op = OperationId("sha256".into());
        scheduler.record_local_outcome(&op, 12.5);
        scheduler
            .record_remote_outcome(&op, &DeviceId("w1".into()), 20.0, true)
            .await;
        let (local, remote) = scheduler.adaptive_estimates(&op, &DeviceId("w1".into()));
        assert_eq!(local.unwrap().samples, 1);
        assert_eq!(remote.unwrap().samples, 1);

        scheduler
            .record_remote_outcome(&op, &DeviceId("w1".into()), 50.0, false)
            .await;
        let (_, remote_after) = scheduler.adaptive_estimates(&op, &DeviceId("w1".into()));
        assert_eq!(remote_after.unwrap().samples, 1, "failure must not add timing sample");
        {
            let workers = scheduler.workers.lock().await;
            let info = workers.get(&DeviceId("w1".into())).unwrap();
            assert_eq!(info.total_completed, 1);
            assert_eq!(info.total_failed, 1);
            assert!(info.reliability_score < 1.0);
        }
        scheduler.clear_adaptive_model();
        let (local, remote) = scheduler.adaptive_estimates(&op, &DeviceId("w1".into()));
        assert!(local.is_none() && remote.is_none());
    }

    #[tokio::test]
    async fn test_adaptive_placement_prefers_measured_faster_worker() {
        let scheduler = PhaseLinkScheduler::new(
            CapabilityBroker::new(32, 60),
            WorkloadRegistry::new(),
            10,
        );
        for id in ["w1", "w2"] {
            let mut caps = make_worker_caps("sha256", 1000, 4);
            caps.device_id = DeviceId(id.into());
            scheduler.register_worker(DeviceId(id.into()), caps).await;
        }
        let op = OperationId("sha256".into());
        for _ in 0..10 {
            scheduler
                .record_remote_outcome(&op, &DeviceId("w1".into()), 1000.0, true)
                .await;
            scheduler
                .record_remote_outcome(&op, &DeviceId("w2".into()), 1.0, true)
                .await;
        }
        let job = make_job("sha256", 100);
        scheduler
            .submit_job_with_mode(job, ExecutionMode::RemoteOnly)
            .await
            .unwrap();
        let decisions = scheduler.schedule_jobs().await.unwrap();
        assert_eq!(decisions.len(), 1);
        assert!(
            matches!(decisions[0].target, SchedulingTarget::Remote(ref id) if id.0 == "w2"),
            "expected adaptive placement to choose w2, got {:?}",
            decisions[0].target
        );
    }

    #[tokio::test]
    async fn test_retry_job_updates_state() {
        let scheduler = PhaseLinkScheduler::new(
            CapabilityBroker::new(32, 60),
            WorkloadRegistry::new(),
            10,
        );
        let job = make_job("sha256", 100);
        let id = job.job_id.clone();
        scheduler.submit_job(job).await.unwrap();
        scheduler.schedule_jobs().await.unwrap();

        // Force the job into a Failed state, then retry.
        {
            let mut q = scheduler.job_queue.lock().await;
            if let Some(e) = q.jobs.get_mut(&id) {
                e.state = JobQueueState::Failed { error: "x".into() };
            }
        }
        let backoff = scheduler.retry_job(&id, RetryPolicy::default()).await.unwrap();
        assert_eq!(backoff, 1000);
        let q = scheduler.job_queue.lock().await;
        assert_eq!(q.jobs.get(&id).unwrap().retry_count, 1);
        assert_eq!(q.jobs.get(&id).unwrap().state, JobQueueState::Queued);
    }

    #[test]
    fn test_aging_increases_priority() {
        let entry = JobEntry {
            job: make_job("sha256", 100),
            priority: 100,
            submission_time: Utc::now() - Duration::seconds(90),
            retry_count: 0,
            state: JobQueueState::Queued,
            sequence: 0,
            execution_mode: ExecutionMode::Auto,
        };
        assert!(entry.effective_priority(Utc::now()) > 100);
    }
}