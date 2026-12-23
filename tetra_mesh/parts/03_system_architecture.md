## 03. System Architecture

TetraMesh is organised into **six layers**. Each layer has one job, a typed interface to its neighbours, and an explicit trust boundary. Layers may be co-located in a single process (desktop) or split across a Kotlin UI process and a native worker (Android), but the *interfaces* are identical.

This split is the foundational decision (ADR-001, ADR-002) and is honoured throughout this document.

### 03.0 Layer Map

```mermaid
graph TB
    subgraph "Layer F: Telemetry & UI"
        UI[PhaseLink Dashboard]
        TELEM[Telemetry Collector]
    end
    subgraph "Layer E: Permission & Security Broker"
        SEC[Security Broker]
        PERM[Permission Manager]
        SHIZBR[Shizuku Bridge - Optional]
    end
    subgraph "Layer D: Cross-Platform Native Runtime"
        RT[TetraMesh Runtime - Rust]
        TK[TetraKernel - Optional]
        JNI[JNI Bridge - Android]
    end
    subgraph "Layer C: Secure Communication Fabric"
        TRANS[Transport Manager]
        USB_T[USB Transport]
        WIFI_T[Wi-Fi Transport]
        TMP[TMP Protocol]
    end
    subgraph "Layer B: Distributed Workload Scheduler"
        SCHED[PhaseLink Scheduler]
        CB[Capability Broker]
        WR[Workload Registry]
        JQ[Job Queue]
    end
    subgraph "Layer A: Tetra Phase Orchestration"
        PHASE[Phase Engine]
        FOLD[Fold/Unfold Engine]
        SUPER[Superposition Executor]
    end
    UI --> TELEM --> RT
    SEC --> PERM --> SHIZBR
    RT --> TK
    RT --> JNI
    TRANS --> USB_T
    TRANS --> WIFI_T
    TRANS --> TMP
    SCHED --> CB
    SCHED --> WR
    SCHED --> JQ
    PHASE --> FOLD
    PHASE --> SUPER
```

### 03.1 Layer A: Tetra Phase Orchestration

**Responsibilities:** Map TetraMesh session lifecycle to Tetra-Lang phase IDs (0-1023). Execute phase transitions: IDLE→DISCOVERY→AUTH→NEGOTIATE→PREPARE→DISTRIBUTE→EXECUTE→VERIFY→COMPLETE (and RECOVERY). Manage phase-scoped local data via fold/unfold. Execute independent computations via superpose. Validate transition legality.

**Modules:**
- `PhaseEngine` — Phase state machine, transition validation, phase-local state
- `FoldEngine` — Opaque payload transformation keyed to phase+session
- `SuperposeEngine` — Multi-phase computation dispatch and collapse

**Interfaces:**
- `PhaseEngine::transition(from, to) → Result<PhaseContext, TransitionError>`
- `FoldEngine::fold(data, phase, key) → FoldedHandle`
- `FoldEngine::unfold(handle, phase, key) → Result<Data, UnfoldError>`
- `SuperposeEngine::execute(phase_fns) → SuperposeResult`

**Data ownership:** Phase engine owns phase state; fold engine owns key material; superpose engine owns intermediate results.

**Threading:** Phase engine is single-threaded (phase transitions are sequential). Fold/unfold operations are thread-safe for concurrent access with different keys. Superpose executes branches concurrently via Rayon thread pool.

**Error handling:** Invalid phase transitions return `TransitionError`. Wrong-phase unfold returns `UnfoldError::PhaseMismatch`. All errors propagate to the scheduler.

**Security boundaries:** Phase ID is a software construct — it does not enforce memory isolation. Fold provides opaque representation, not encryption. Actual security is at Layer C (TLS 1.3) and Layer E (permission checks).

**Dependencies:** None (bottom layer). Layer B depends on this layer.

### 03.2 Layer B: Distributed Workload Scheduler

**Responsibilities:** Accept job submissions; match jobs to workers; estimate local vs remote cost; queue, dispatch, monitor, and cancel jobs; collect and verify results; handle worker failure and recovery.

**Modules:** ComputeCoordinator, ComputeWorker, WorkerRegistry, CapabilityBroker, JobQueue, JobDispatcher, ResultCollector, ResultVerifier, FailureRecoveryManager, ResourceBudgetManager (detailed in Sections 05-08).

**Dependencies:** Layer A (phase context for job lifecycle), Layer C (transport for dispatch), Layer D (local execution).

### 03.3 Layer C: Secure Communication Fabric

**Responsibilities:** Establish authenticated TLS 1.3 sessions; serialise/deserialise TMP messages; manage transport selection and failover; monitor connection health (detailed in Sections 10-14).

### 03.4 Layer D: Cross-Platform Native Runtime

**Responsibilities:** Provide unified Rust runtime for Windows, Linux, Android ARM64; execute allowlisted operations; interface with TetraKernel; Android JNI bridge (detailed in Sections 20-25).

### 03.5 Layer E: Permission and Security Broker

**Responsibilities:** Enforce workload allowlist; validate device pairing; manage Shizuku lifecycle (Android only); audit privileged operations (detailed in Sections 15-19, 36).

### 03.6 Layer F: Telemetry and User Interface

**Responsibilities:** Collect real resource metrics; present PhaseLink dashboard; never fabricate activity or present estimates as measurements (detailed in Sections 26-31).

### 03.7 End-to-End Data Flow

```mermaid
sequenceDiagram
    participant UI as PhaseLink UI
    participant SCHED as PhaseLink Scheduler
    participant PHASE as Phase Engine
    participant RT as Native Runtime
    participant TRANS as Transport
    participant REMOTE as Remote Device
    UI->>SCHED: Submit job (mode=AUTO)
    SCHED->>PHASE: transition(DISCOVERY→CAPABILITY_NEGOTIATION)
    PHASE-->>SCHED: PhaseContext{phase=3}
    SCHED->>TRANS: Request capabilities
    TRANS->>REMOTE: TMP::CAPABILITIES_REQUEST
    REMOTE-->>TRANS: TMP::CAPABILITIES_RESPONSE
    SCHED->>SCHED: Evaluate local vs remote cost
    alt remote is faster
        SCHED->>PHASE: transition(NEGOTIATION→WORKLOAD_DISTRIBUTION)
        SCHED->>TRANS: TMP::JOB_SUBMIT(payload)
        TRANS->>REMOTE: Job payload
        REMOTE-->>TRANS: TMP::JOB_RESULT(data, checksum)
        SCHED->>PHASE: transition(DISTRIBUTION→RESULT_VERIFICATION)
    else local execution
        SCHED->>RT: Execute locally
        RT-->>SCHED: Local result
    end
    SCHED->>PHASE: transition(VERIFICATION→COMPLETION)
    SCHED-->>UI: JobComplete{result, speedup, phase_trail}
```

### 03.8 Trust Boundary

```mermaid
graph LR
    subgraph "Trust Domain: Local"
        UI_P[UI Process]
        RT_P[Runtime]
        TK_P[TetraKernel]
    end
    subgraph "Boundary"
        NET[Network - TLS 1.3]
    end
    subgraph "Trust Domain: Remote"
        REM_RT[Remote Runtime]
        REM_UI[Remote UI]
    end
    UI_P --> RT_P --> TK_P
    RT_P --> NET
    NET --> REM_RT --> REM_UI
```

### 03.9 Platform Matrix

| Layer | Windows | Linux | Android | Shared Code |
|-------|---------|-------|---------|-------------|
| A: Phase Orchestration | ✅ | ✅ | ✅ | 100% Rust |
| B: Scheduler | ✅ | ✅ | ✅ | 100% Rust |
| C: Transport | ✅ | ✅ | ✅ | 90% Rust, 10% platform |
| D: Runtime | ✅ | ✅ | ✅ (NDK) | 95% Rust |
| E: Security | ✅ | ✅ | ✅ | 100% Rust |
| F: UI | Tauri | Tauri | Compose | 0% (platform UI) |

---
