## 05. TetraMesh Compute Fabric

### 5.1 Architecture

```mermaid
graph TB
    CC[ComputeCoordinator] --> WR[WorkerRegistry]
    CC --> CB[CapabilityBroker]
    CC --> JQ[JobQueue]
    CC --> JD[JobDispatcher]
    CC --> RC[ResultCollector]
    CC --> RV[ResultVerifier]
    CC --> FRM[FailureRecoveryManager]
    CC --> RBM[ResourceBudgetManager]
    JD --> CW1[ComputeWorker - Local]
    JD --> CW2[ComputeWorker - Remote]
```

### 5.2 Components

- **ComputeCoordinator:** Central orchestrator per session. Owns WorkerRegistry, JobQueue, phase context.
- **ComputeWorker:** Executes allowlisted operations. Types: Local (same process), Remote (via transport).
- **WorkerRegistry:** Maintains connected workers. Operations: register, deregister, query_by_capability, health_check.
- **CapabilityBroker:** Negotiates and caches device capabilities (Section 07).
- **JobQueue:** Priority queue. Policies: PRIORITY, FIFO, FAIR_SHARE. Bounded capacity.
- **JobDispatcher:** Routes jobs to selected workers with configurable timeout.
- **ResultCollector:** Receives results, stores until verification.
- **ResultVerifier:** Validates integrity (checksum, schema, bounds).
- **FailureRecoveryManager:** Handles failures, retries, re-queuing (Section 33).
- **ResourceBudgetManager:** Tracks and enforces per-job and per-session limits.

### 5.3 Execution Modes

```rust
enum ExecutionMode {
    LocalOnly,      // Never dispatch
    RemoteOnly,     // Require remote (fail if unavailable)
    Auto,           // Scheduler decides based on cost model
    Balanced,       // Distribute evenly across workers
    Performance,    // Optimise for wall-clock time
    BatterySaver,   // Prefer device with more battery
    ThermalSafe,    // Avoid devices near thermal throttle
    Custom(Config), // User-defined preferences
}
```

### 5.4 Job Structure

```rust
struct Job {
    job_id: Uuid,
    session_id: Uuid,
    phase_id: u32,              // Current orchestration phase
    originating_device: DeviceId,
    assigned_worker: Option<WorkerId>,
    operation: OperationId,     // Versioned, allowlisted
    input_checksum: [u8; 32],   // SHA-256 of input
    expected_output_schema: OutputSchema,
    priority: Priority,         // 0 (lowest) to 255 (highest)
    resource_budget: ResourceBudget,
    execution_deadline: Duration,
    cancellation_token: CancellationToken,
    retry_budget: u8,           // Max retry attempts
    state: JobState,
    created_at: Instant,
}

enum JobState {
    Queued,
    Dispatched { worker: WorkerId, dispatched_at: Instant },
    Executing { progress: Option<f32> },
    Completed { result: JobResult },
    Failed { error: JobError, retries: u8 },
    Cancelled,
}
```

### 5.5 Job Lifecycle

```mermaid
stateDiagram-v2
    [*] --> Queued: submit()
    Queued --> Dispatched: scheduler assigns worker
    Queued --> Cancelled: user cancels
    Dispatched --> Executing: worker accepts
    Dispatched --> Failed: worker rejects / timeout
    Executing --> Completed: result received, verified
    Executing --> Failed: error / timeout / checksum mismatch
    Failed --> Queued: retry (budget > 0)
    Failed --> [*]: retry exhausted
    Completed --> [*]: result delivered
    Cancelled --> [*]: cleanup
```

### 5.6 Ownership and Buffer Management

- **Input buffers:** Owned by JobQueue until dispatch; transferred to worker
- **Output buffers:** Owned by worker during execution; transferred to ResultCollector
- **Cancellation:** Input/output buffers dropped on cancel
- **Memory budget:** Enforced by ResourceBudgetManager; jobs exceeding budget rejected

### 5.7 Retry Behaviour

| Failure Type | Retry? | Max | Backoff |
|-------------|--------|-----|---------|
| Worker reject (overloaded) | Yes | 3 | Exponential: 1s, 2s, 4s |
| Network timeout | Yes | 2 | 5s, 10s |
| Checksum mismatch | Yes | 1 | Reassign different worker |
| Invalid input | No | 0 | — |
| Cancellation | No | 0 | — |
| Resource exhaustion | Yes (diff worker) | 2 | 30s, 60s |

### 5.8 Idempotency

Jobs **should** be idempotent where possible. The system guarantees **at-most-once** with best-effort delivery. Non-idempotent operations are not guaranteed exactly-once. Result verification detects duplicate or corrupted results.

---

## 06. Intelligent Scheduler — PhaseLink

### 6.1 Scheduler Inputs

```rust
struct SchedulingInput {
    local_cpu_available: f64,
    local_memory_available: u64,
    local_workload: usize,
    local_architecture: Arch,
    remote_cpu_available: f64,
    remote_memory_available: u64,
    remote_workload: usize,
    remote_architecture: Arch,
    remote_battery_pct: u8,
    remote_thermal_state: ThermalState,
    remote_worker_reliability: f64,  // 0.0-1.0 historical completion rate
    network_latency_ms: f64,
    transfer_throughput_bytes_s: f64,
    estimated_local_execution_ms: f64,
    estimated_remote_execution_ms: f64,
    input_size_bytes: u64,
    output_size_bytes: u64,
    execution_mode: ExecutionMode,
}
```

### 6.2 Cost Model

```
L_cost = estimated_local_execution_ms + scheduling_overhead(5ms)

transfer_overhead = (input_size + output_size) / throughput * 1000
queue_delay = remote_workload * avg_job_duration / remote_worker_threads
R_cost = transfer_overhead + estimated_remote_execution + queue_delay + verification_overhead
D_cost = R_cost + scheduling_overhead(5ms)

speedup = L_cost / D_cost   // > 1.0 means remote beneficial
```

### 6.3 Decision Thresholds

| Speedup Range | Decision |
|--------------|----------|
| speedup < 0.8 | Reject remote — local significantly faster |
| 0.8 ≤ speedup < 1.0 | Local only — remote overhead dominates |
| 1.0 ≤ speedup < 1.2 | Marginal — consider user preference |
| speedup ≥ 1.2 | Remote recommended |
| speedup ≥ 2.0 | Remote strongly recommended |

### 6.4 When Remote MUST Be Rejected

- `remote_battery_pct < 15%`
- `remote_thermal_state >= Throttling`
- `remote_memory_available < job_resource_budget.memory`
- `remote_worker_reliability < 0.5` (more than half of jobs failed)
- Job not in remote allowlist
- `execution_mode == LocalOnly`

### 6.5 MVP Scheduler

```
fn schedule(job, local, remote):
    if job.mode == LocalOnly: return dispatch_local(job)
    if job.mode == RemoteOnly: return dispatch_remote(job)
    if should_reject_remote(remote): return dispatch_local(job)
    speedup = compute_speedup(job, local, remote)
    if speedup >= 1.2: return dispatch_remote(job)
    else: return dispatch_local(job)
```

Future (M14+): adaptive learning from historical performance, workload-specific cost models, predictive placement.

### 6.6 Scheduling Properties

| Property | Guarantee |
|----------|-----------|
| Fairness | Round-robin across equal-priority jobs |
| Starvation freedom | Bounded: max queue depth; aging into higher priority |
| Backpressure | Queue depth signal → UI; submission rejected at capacity |
| Priority inversion | Mitigated: high-priority preempt queue position |

---
