## 33. Distributed Recovery

### 33.1 Purpose

Distributed Recovery ensures that TetraMesh sessions are resilient to failures at any layer: transport disconnection, worker crash, job timeout, checksum mismatch, or resource exhaustion. Recovery is the RECOVERY phase (Phase 9) in the TetraMesh lifecycle.

### 33.2 Failure Classification

```rust
enum FailureClass {
    Transient,      // Expected to resolve on retry (network blip, worker overload)
    Permanent,      // Will not resolve on retry (invalid input, missing capability)
    Degraded,       // Partial failure; some jobs succeed, some fail
    Catastrophic,   // Session cannot continue (coordinator crash, key compromise)
}

enum FailureSource {
    Transport,      // USB/Wi-Fi disconnection
    Worker,         // Worker OOM, crash, or rejection
    Verification,   // Checksum mismatch
    Timeout,        // Job exceeded execution deadline
    Resource,       // Battery below floor, memory exhaustion, thermal critical
    Protocol,       // Sequence gap, message corruption, version mismatch
    Security,       // Certificate expiry, auth failure, key mismatch
}
```

### 33.3 Recovery State Machine

```mermaid
stateDiagram-v2
    [*] --> HEALTHY
    HEALTHY --> DEGRADED: transient failure detected
    DEGRADED --> HEALTHY: retry succeeds
    DEGRADED --> DEGRADED: retry count < max
    DEGRADED --> FAILED: retry exhausted
    HEALTHY --> FAILED: permanent failure
    FAILED --> HEALTHY: session reset
    HEALTHY --> CATASTROPHIC: unrecoverable error
    CATASTROPHIC --> [*]: session terminated
```

### 33.4 Recovery Strategies by Failure

| Failure | Strategy | Max Retries | Backoff |
|---------|----------|-------------|---------|
| USB disconnected | Failover to Wi-Fi; retry in-flight jobs | 1 (per transport) | Instant failover |
| Wi-Fi disconnected | Failover to USB; retry in-flight jobs | 1 (per transport) | Instant failover |
| Both transports down | Wait for reconnect; hold jobs in queue | 3 | 5s, 15s, 30s |
| Worker OOM | Retry on different worker | 2 | 1s, 5s |
| Worker crash | Retry on different worker | 2 | 1s, 5s |
| Worker rejected (overloaded) | Retry with backoff | 3 | 1s, 2s, 4s |
| Checksum mismatch | Re-execute on different worker | 1 | Immediate |
| Job timeout | Re-assign with extended deadline | 1 | 2× original deadline |
| Battery < floor | Suspend all remote jobs; wait for charge | ∞ | 60s poll |
| Thermal critical | Abort running jobs; wait for cooldown | ∞ | 30s poll |
| Memory exhaustion | Abort; reclaim; retry with reduced budget | 1 | 10s |
| Sequence gap | Request retransmission | 3 | 500ms, 1s, 2s |
| Certificate expired | Re-pair devices | 0 | — |
| Auth failure | Terminate session | 0 | — |

### 33.5 Per-Job Recovery

```rust
struct JobRecoveryState {
    job_id: Uuid,
    original_worker: WorkerId,
    retry_count: u8,
    max_retries: u8,
    last_error: Option<JobError>,
    reassigned_workers: Vec<WorkerId>,  // Workers already tried (avoid re-trying same)
    phase_at_failure: u32,
    recovery_started_at: Instant,
}
```

When recovery is triggered:
1. The failed job is moved from `Executing` back to `Queued`.
2. The failure is classified (Transient / Permanent / Degraded).
3. If Transient and retries remain, the job is re-dispatched (possibly to a different worker).
4. If Permanent, the job is moved to `Failed` with error details returned to the caller.
5. The phase engine transitions to RECOVERY (Phase 9); upon successful retry, transitions back to WORKLOAD_DISTRIBUTION (Phase 5).

### 33.6 Session-Level Recovery

If the coordinator crashes:
- Worker detects heartbeat timeout.
- Worker transitions active jobs to `Failed` after a grace period (default: 60s).
- Worker retains session state for reconnection.
- Upon coordinator reconnect: session is re-established with the same session ID; jobs may be resubmitted.

If the worker crashes:
- Coordinator detects heartbeat timeout.
- Coordinator re-queues all jobs assigned to that worker.
- Coordinator removes worker from registry.
- If a replacement worker is available, jobs are re-dispatched.

### 33.7 Recovery Audit

Every recovery action is logged:

```rust
struct RecoveryAuditEntry {
    timestamp: Instant,
    session_id: Uuid,
    failure_class: FailureClass,
    failure_source: FailureSource,
    affected_jobs: Vec<Uuid>,
    strategy_applied: RecoveryStrategy,
    outcome: RecoveryOutcome,       // Success, PartialSuccess, Failure
    duration_ms: u64,
}
```

The recovery audit is visible in the PhaseLink Dashboard under the "Recovery History" tab.

---

## 34. Multi-Device Expansion

### 34.1 Purpose

Multi-Device Expansion enables TetraMesh to coordinate compute across more than two devices. The architecture supports one Coordinator and N Workers in a star topology.

### 34.2 Topology

```mermaid
graph TB
    C[Coordinator - Desktop]
    W1[Worker 1 - Android Phone]
    W2[Worker 2 - Android Tablet]
    W3[Worker 3 - Linux Server]
    W4[Worker 4 - Windows PC]
    C -->|USB/Wi-Fi| W1
    C -->|Wi-Fi| W2
    C -->|Wi-Fi| W3
    C -->|USB/Wi-Fi| W4
```

### 34.3 Topology Constraints

- **Star topology only.** Worker-to-worker communication is NOT supported in MVP. All communication flows through the Coordinator.
- **Max workers:** 8 (MVP), configurable. Governance: each worker connection consumes memory (~20 MB) and a heartbeat slot.
- **One Coordinator per session.** Multiple coordinators are a future research area (Section 43).
- **Worker roles:** Each worker may have a role hint: `Compute`, `Storage`, `Relay` (future). MVP: all workers are `Compute`.

### 34.4 Worker Discovery

```rust
struct WorkerDiscovery {
    discovered: HashMap<DeviceId, DiscoveredWorker>,
    connected: HashMap<DeviceId, ConnectedWorker>,
    pending: HashMap<DeviceId, PendingPairing>,
    max_workers: usize,
}

struct DiscoveredWorker {
    device_info: DeviceInfo,
    discovery_method: DiscoveryMethod,  // mDNS, ADB, manual IP
    discovered_at: Instant,
    signal_strength: Option<i8>,        // Wi-Fi RSSI (dBm)
}
```

Workers are discovered via:
1. **mDNS:** `_tetramesh._tcp.local.` service browsing (Wi-Fi workers).
2. **ADB:** `adb devices` enumeration (USB-connected Android workers).
3. **Manual:** User enters IP:port for known workers.

### 34.5 Multi-Worker Scheduling

The PhaseLink scheduler extends its decision model to N workers:

```rust
struct MultiWorkerSchedulingDecision {
    job_id: Uuid,
    candidate_workers: Vec<CandidateWorker>,
    selected_worker: Option<WorkerId>,
    local_execution: bool,
    decision_reason: String,
}

struct CandidateWorker {
    worker_id: WorkerId,
    estimated_completion_ms: f64,
    speedup_vs_local: f64,
    battery_sufficient: bool,
    thermal_safe: bool,
    capability_score: f64,
    trust_score: f64,
}
```

Selection algorithm:
1. Filter candidates: remove workers with insufficient battery, thermal risk, missing capabilities, or low trust.
2. Score each candidate: `score = speedup * 0.5 + capability_score * 0.3 + trust_score * 0.2`.
3. Select the highest-scoring candidate.
4. If all candidates have `speedup < 1.0`, execute locally.

### 34.6 Load Distribution

```rust
enum DistributionStrategy {
    BestWorker,         // Single best worker per job
    RoundRobin,         // Cycle through available workers
    LeastLoaded,        // Worker with fewest active jobs
    DataLocal,          // Worker that has cached the input data
    Custom(Fn),         // User-defined strategy
}
```

Default: `BestWorker` per job. Batch jobs may use `RoundRobin` or `LeastLoaded`.

### 34.7 Multi-Device Dashboard

The PhaseLink Dashboard adapts to multi-device:

- **Resource Monitor:** One row per connected worker. Scrollable when > 4 workers.
- **Connection Control:** Grid of worker cards showing role, transport, health, and job count.
- **Topology Map:** Live graph showing Coordinator at centre, workers in orbit. Edge thickness = throughput. Edge colour = transport type (blue=USB, green=Wi-Fi).
- **Aggregate Stats:** Total Cores Across Cluster, Total Available Memory, Total Active Jobs, Aggregate Throughput.

### 34.8 Cross-Device Consistency

- **Session identity:** Single session UUID shared across all workers.
- **Phase context:** Coordinator maintains the master phase. Workers are notified of phase transitions but do not independently transition.
- **Capability cache:** Per-worker, per-session.
- **Recovery:** Per-worker recovery (one worker failing does not affect others).

---

