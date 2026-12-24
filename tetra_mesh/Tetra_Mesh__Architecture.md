# TETRAMESH: MASTER ARCHITECTURE DIRECTIVE (verbatim reference)
# Roman AI Labs — Creator: Daniel Harding
# Document: Tetra_Mesh__Architecture.md — Revision 2.0
# Status: Architecture Design Only
#
# This file preserves the original directive verbatim so it is never lost.
# It is a reference only; it is NOT part of the deliverable document.

This task is ARCHITECTURE AND DOCUMENTATION ONLY.
- DO NOT implement the application.
- DO NOT modify Tetra-Lang.
- DO NOT modify TetraKernel.
- DO NOT modify system settings.
- DO NOT install packages without approval.
- DO NOT execute privileged commands.
- DO NOT change Android permissions.
- DO NOT create a functional remote execution service yet.
Create exactly: Tetra_Mesh__Architecture.md

Sections required: 01..45 (Executive Summary, Repository/Compiler Audit,
System Architecture, Tetra Phase Computation, Compute Fabric, Scheduler,
Capability Broker, Workload Registry, AI Extension, Secure Transport, USB,
Wi-Fi, TMP protocol, Shizuku PermissionBridge, Operating Modes, Capability
Matrix, Service Lifecycle, Security Boundary, Permission Centre, Android App,
Android Resource Protection, TetraKernel Integration, Windows Desktop, Linux
Desktop, PhaseLink Dashboard, Main Dashboard, Phase Explorer, Resource Monitor,
Workload Control Centre, Connection Control Centre, Adaptive Transport Manager,
Distributed Recovery, Multi-Device Expansion, Data Models, Security, Privacy,
Benchmarking, Testing, Build System, Repository Structure, Milestones, Research,
ADRs, Document Validation, Final Execution).

Primary mission: secure bidirectional distributed compute between PC and
Android over USB/Wi-Fi, using genuine Tetra-Lang phase capabilities where
supported by the existing compiler. Never misrepresent the distinction between
distributed execution and physical resource pooling.

Build method for this session: section parts are authored as independent files
(NO overwrite/truncation) and concatenated into the final document.
# TETRAMESH: MASTER ARCHITECTURE

**Roman AI Labs** | **Creator:** Daniel Harding | **Revision:** 2.23
**Document:** Tetra_Mesh__Architecture.md | **Status:** Architecture Design — Implementation-Ready

> **SCOPE BOUNDARY:** This document is ARCHITECTURE ONLY. It does not implement application code, modify Tetra-Lang, modify TetraKernel, modify system settings, install packages, execute privileged commands, change Android permissions, or create a functional remote execution service. It is a blueprint for implementation.

---

## Table of Contents

1. [Executive Summary](#01-executive-summary)
2. [Repository and Compiler Audit](#02-repository-and-compiler-audit)
3. [System Architecture](#03-system-architecture)
4. [Tetra Phase Computation](#04-tetra-phase-computation)
5. [TetraMesh Compute Fabric](#05-tetramesh-compute-fabric)
6. [Intelligent Scheduler — PhaseLink](#06-intelligent-scheduler--phaselink)
7. [Capability Broker](#07-capability-broker)
8. [Workload Registry](#08-workload-registry)
9. [AI Compute Extension](#09-ai-compute-extension)
10. [Secure Transport Fabric](#10-secure-transport-fabric)
11. [USB Communication](#11-usb-communication)
12. [Secure Wi-Fi](#12-secure-wi-fi)
13. [Bluetooth Mesh Communication](#13-bluetooth-mesh-communication)
14. [TetraMesh Protocol (TMP)](#14-tetramesh-protocol-tmp)
15. [Shizuku PermissionBridge](#15-shizuku-permissionbridge)
16. [Shizuku Operating Modes](#16-shizuku-operating-modes)
17. [Shizuku Capability Matrix](#17-shizuku-capability-matrix)
18. [Shizuku Service Lifecycle](#18-shizuku-service-lifecycle)
19. [Shizuku Security Boundary](#19-shizuku-security-boundary)
20. [Android Permission Centre](#20-android-permission-centre)
21. [Android Application](#21-android-application)
22. [Android Resource Protection](#22-android-resource-protection)
23. [TetraKernel Integration](#23-tetrakernel-integration)
24. [Windows Desktop](#24-windows-desktop)
25. [Linux Desktop](#25-linux-desktop)
26. [Premium PhaseLink Dashboard](#26-premium-phaselink-dashboard)
27. [Main Dashboard](#27-main-dashboard)
28. [Phase Explorer](#28-phase-explorer)
29. [Resource Monitor](#29-resource-monitor)
30. [Workload Control Centre](#30-workload-control-centre)
31. [Connection Control Centre](#31-connection-control-centre)
32. [Adaptive Transport Manager](#32-adaptive-transport-manager)
33. [Distributed Recovery](#33-distributed-recovery)
34. [Multi-Device Expansion](#34-multi-device-expansion)
35. [Data Models](#35-data-models)
36. [Security Architecture](#36-security-architecture)
37. [Privacy](#37-privacy)
38. [Performance Benchmarking](#38-performance-benchmarking)
39. [Testing Strategy](#39-testing-strategy)
40. [Build System](#40-build-system)
41. [Repository Structure](#41-repository-structure)
42. [Development Milestones](#42-development-milestones)
43. [Future Research](#43-future-research)
44. [Architecture Decision Records](#44-architecture-decision-records)
45. [Document Validation](#45-document-validation)
46. [Open Questions and Risk Register](#46-open-questions-and-risk-register)
A. [Appendix A — Native Tetra-Lang Integration](#appendix-a--native-tetra-lang-integration)

---```


## 01. Executive Summary

### 1.1 Product Vision

TetraMesh is a secure, bidirectional distributed computing platform connecting a PC (Windows or Linux) and an Android device over USB or Wi-Fi. Either device may act as Coordinator, Worker, or both. The system intelligently distributes supported computational workloads between connected devices, with real-time visualisation of available, reserved, and actively utilised resources via the premium **PhaseLink** dashboard.

### 1.2 Intended Users

- **Researchers** requiring cross-device compute for numerical workloads
- **Developers** building AI/ML preprocessing pipelines across desktop and mobile
- **Performance engineers** exploring heterogeneous compute distribution
- **Privacy-conscious users** who want local-only distributed computing without cloud dependency
- **Advanced Android users** who may optionally leverage Shizuku for enhanced device telemetry

### 1.3 Core Functionality: MVP vs Final

| Capability | MVP | Final |
|-----------|-----|-------|
| USB communication (ADB forward) | ✅ | ✅ |
| Wi-Fi communication (TLS 1.3) | ✅ | ✅ |
| Bidirectional job dispatch | ✅ | ✅ |
| Secure device pairing | ✅ | ✅ |
| Matrix multiplication | ✅ | ✅ |
| Vector arithmetic | ✅ | ✅ |
| Checksum operations | ✅ | ✅ |
| Compression/decompression | ✅ | ✅ |
| Image preprocessing | — | ✅ |
| Tetra phase orchestration | ✅ | ✅ |
| TetraKernel acceleration (optional) | — | ✅ |
| Shizuku PermissionBridge (optional) | — | ✅ |
| AI preprocessing workloads | — | ✅ |
| Multi-device topology | — | ✅ |
| Consumer USB (non-ADB) | — | ✅ |

### 1.4 Technical Approach

1. **Tetra-Lang phase system** as the execution orchestration abstraction — a software-defined lifecycle state machine, NOT a physical 4D claim
2. **Rust** as the cross-platform native runtime (desktop + Android NDK)
3. **Kotlin / Jetpack Compose** for Android UI
4. **Tauri** for desktop UI (Windows and Linux)
5. **TLS 1.3** with mutual authentication for all network transport
6. **Explicit workload allowlist** — no arbitrary code execution
7. **Optional TetraKernel** for phase-scoped arenas, zero-copy IPC, deterministic memoisation
8. **Optional Shizuku** for enhanced Android device telemetry (never required for core functionality)

### 1.5 Security Model

- No root requirement on any platform
- No cloud dependency for basic operation
- No arbitrary remote execution — only allowlisted compute operations
- TLS 1.3 mutual authentication on all network paths
- ADB authorisation is explicit, user-initiated, and auditable
- Shizuku capabilities are narrow, audited, and revocable
- All advanced Android operations require local user consent

### 1.6 Performance Objectives

- **USB throughput:** Target ≥ 80% of ADB forward theoretical bandwidth
- **Wi-Fi latency overhead:** < 5ms added by protocol framing (measured, not estimated)
- **Job dispatch latency:** < 50ms end-to-end for a null operation (local→remote→response)
- **Measured speedup:** `speedup = local_wall_time / distributed_wall_time`. Must exceed 1.0 to recommend remote execution
- **Resource overhead:** Desktop application RSS < 200 MB idle; Android native worker RSS < 128 MB

### 1.7 Major Engineering Challenges

1. **Cross-compilation pipeline:** Tetra → Rust → native binaries for x86_64 (Windows/Linux) and ARM64 (Android)
2. **Android NDK JNI boundary:** Safe, performant Rust↔Kotlin interop with proper error propagation
3. **Transport reliability:** Graceful handling of USB cable removal and Wi-Fi disconnection
4. **Scheduling correctness:** Proving remote execution is only recommended when measured benefit exceeds overhead
5. **Phase semantics mapping:** Honest mapping between Tetra-Lang's software phase dimension and application lifecycle states — without claiming physical 4D
6. **Shizuku security:** Narrow capability interface that cannot be exploited remotely

### 1.8 Research Contributions

- **Software-defined phase dimension as orchestration abstraction:** Using Tetra-Lang's phase system to model distributed compute lifecycle
- **Honest distributed computing claims:** Distinguishing resource sharing from resource pooling; measured performance only
- **Narrow-privilege Android integration:** A model for optional, user-controlled elevated capabilities via Shizuku
- **Phase-bound opaque payloads:** Using fold/unfold for session-scoped data handles in distributed systems

---
## 02. Repository and Compiler Audit

### 2.1 Inspection Methodology

The Tetra-Lang repository at `/home/daniel/Desktop/Code/Tetra/` was inspected on 2024-12-21. All findings below are based on actual source file examination, not assumptions. The TetraMesh workspace is at `/home/daniel/Desktop/Code/Tetra/tetra_mesh/`.

### 2.2 Tetra-Lang Compiler Architecture

**Source references verified:**

| Component | Path | Lines | Status |
|-----------|------|-------|--------|
| Lexer | `src/compiler/lexer/` | ~600 | **VERIFIED** — Complete token set including 4D tokens |
| Parser | `src/compiler/parser/` | ~1200 | **VERIFIED** — Full AST with phase types |
| Typechecker | `src/compiler/typechecker/` | ~400 | **VERIFIED** — Basic type checking |
| Optimizer | `src/compiler/optimizer.rs` | ~800 | **VERIFIED** — Peephole optimizations |
| Code Generator | `src/compiler/codegen/generator.rs` | 3868 | **VERIFIED** — Tetra AST → Rust source |
| Runtime | `src/runtime/` | ~3000 | **VERIFIED** — Phase ops, folding, superposition |

**Build verified:** `cargo build --release --bin tetra_c` compiles successfully. The compiler accepts `.tetra` source and emits Rust code which is then compiled by `rustc`.

### 2.3 Tetra Feature Compatibility Matrix

| Feature | Status | Source Evidence | Notes |
|---------|--------|----------------|-------|
| `@Phase(n)` annotations | **VERIFIED** | `token.rs` — `PhaseAnnotation(u32)` | Phase 0-1023 supported |
| `Phase(n..m)` ranges | **VERIFIED** | `token.rs` — `PhaseRange(u32, u32)` | Validated in AST |
| `fold(data, Phase(...))` | **VERIFIED** | `ast.rs` `FoldExpr`, `runtime/folding.rs` | Scalar fold E2E verified (PhaseBridge 4D) |
| `unfold(folded_data)` | **VERIFIED** | `ast.rs` `UnfoldExpr`, `runtime/folding.rs` | Scalar unfold E2E verified |
| `superpose { ... }` | **VERIFIED** | `ast.rs` `SuperposeExpr`, `runtime/superposition_exec.rs` | Sequential multi-phase collapse verified |
| `transition` | **VERIFIED** | `ast.rs` `TransitionDecl`, `runtime/phase_transition.rs` | Phase transition state machine |
| `assert_phase` | **VERIFIED** | `ast.rs` `AssertPhaseStmt`, `runtime/tetra_rt.rs` | Runtime phase assertion |
| `current_phase()` | **VERIFIED** | `ast.rs` `Expr::CurrentPhase`, `runtime/tetra_rt.rs` | Returns current phase ID |
| Phase-scoped memory | **VERIFIED** | `runtime/memory.rs`, `generator.rs:823` | Thread-local per-phase store |
| Rust code generation | **VERIFIED** | `codegen/generator.rs` | Full AST→Rust codegen path |
| MultiVector (Cl(4,0)) | **VERIFIED** | `ast.rs` `TypeExpr::MultiVector` | 16×f64 geometric algebra carrier |
| Fold key mixing | **VERIFIED** | `generator.rs` `mix_fold_key()` | On pseudoscalar component |
| HTTP builtins (loopback) | **VERIFIED** | `generator.rs` | PhaseServer 4D verified, 127.0.0.1 only |
| `emit_u64` output | **VERIFIED** | `generator.rs` | Single integer stdout primitive |
| C interoperability | **PARTIAL** | `bin/tetra_c.rs`; no formal C ABI export layer | FFI through generated Rust code |
| Network orchestration | **PROPOSED** | `runtime/network.rs` exists as library code | Not wired into compiler codegen |
| Job scheduling | **UNSUPPORTED** | No scheduler abstraction in compiler/runtime | Must be built in TetraMesh |
| Worker state management | **UNSUPPORTED** | No worker abstraction | Must be built in TetraMesh |

### 2.4 TetraKernel Audit

**Source references verified:**

| Component | Path | Status |
|-----------|------|--------|
| C ABI header | `tetra_kernel/android/app/src/main/jni/include/tetrakernel.h` | **VERIFIED** |
| Compiled library | `tetra_kernel/build/libtetrakernel.so` | **VERIFIED** — 30KB shared object |
| Unit tests | `tetra_kernel/build/test_tetrakernel` | **VERIFIED** — 150 tests pass |
| Android NDK integration | `tetra_kernel/android/` | **VERIFIED** — Gradle build, JNI bridge, APK builds |
| Phase-scoped arenas | `tetrakernel.h` `tk_arena_*` | **VERIFIED** |
| Zero-copy ring buffers | `tetrakernel.h` `tk_ring_*` | **VERIFIED** — `/dev/shm` SPSC |
| Deterministic memoisation | `tetrakernel.h` `tk_memo_*` | **VERIFIED** — LRU, 256-entry hash table |
| AVX2 batch ops | `tetrakernel.h` `tk_batch_*`, `tk_has_avx2()` | **VERIFIED** — CPUID-gated |
| Kill-switch | `tetrakernel.h` `TK_DISABLED()`, `TK_DISABLE=1` | **VERIFIED** — Env-var gated, instant fallback |
| Telemetry | `tetrakernel.h` `tk_telemetry_snapshot_t` | **VERIFIED** — Arena, ring, memo counters |

### 2.5 What the Compiler Can and Cannot Support for TetraMesh

**CAN support:**
- Phase lifecycle state management (0-1023 phases) — `transition`, `assert_phase`, `current_phase`
- Phase-scoped local data — `fold`/`unfold` for opaque, phase-bound payload handles
- Independent phase-scoped computation evaluation — `superpose` for multi-phase collapse
- Deterministic opaque transforms — folding engine produces same output for same input+key+phase
- FFI integration — codegen emits Rust, which has mature C FFI

**CANNOT currently support:**
- Direct network socket code generation (no `std::net` in codegen)
- Job queue abstractions (no scheduler in the language)
- Worker/coordinator role negotiation (must be built in TetraMesh runtime)

### 2.6 Gap Analysis for TetraMesh

| Required Capability | Gap | Mitigation |
|--------------------|-----|------------|
| Network transport | Compiler has no socket codegen | Build in Rust runtime, call from Tetra via FFI or embed in generated code |
| Job scheduling | No scheduler in compiler/runtime | Build PhaseLink Scheduler in Rust |
| Device discovery | No mDNS/SSDP in compiler | Build in Rust runtime, expose to Tetra via FFI |
| TLS 1.3 | No TLS codegen | Use rustls in Rust runtime |
| Serialisation protocol | No built-in protocol | Define TMP with MessagePack; codegen serde derives |
| Android JNI bridge | No Android target in codegen | Build NDK native library, JNI wrappers in Kotlin |

---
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
## 04. Tetra Phase Computation

### 4.1 Honest Distinction

**Tetra-Lang phases are a software-defined execution context abstraction.** They are NOT a claim of physical four-dimensional computation. They provide:
1. A structured lifecycle state machine for distributed orchestration
2. Opaque, phase-bound data handles via fold/unfold
3. Multi-context computation dispatch via superpose

In TetraMesh, each application session maps to a Tetra phase range. Phase transitions = orchestration state changes. Fold/unfold = opaque payload handles bound to specific orchestration phases. Superpose = evaluating independent computation branches across phase contexts.

**What we do NOT claim:** Phases are not physical dimensions; fold/unfold is not network encryption (that's TLS); superpose is not quantum computation (it's sequential/parallel evaluation); phase-scoped memory is not hardware isolation.

### 4.2 TetraMesh Phase Lifecycle

```
PHASE 0: IDLE                    — No active session
PHASE 1: DISCOVERY               — Scanning for peer devices
PHASE 2: AUTHENTICATION          — Mutual TLS handshake, device identity verification
PHASE 3: CAPABILITY_NEGOTIATION  — Exchanging device capabilities
PHASE 4: WORKLOAD_PREPARATION    — Validating job against workload registry
PHASE 5: WORKLOAD_DISTRIBUTION   — Dispatching job to worker
PHASE 6: REMOTE_EXECUTION        — Worker executing job
PHASE 7: RESULT_VERIFICATION     — Integrity check, checksum validation
PHASE 8: COMPLETION              — Session complete, results delivered
PHASE 9: RECOVERY                — Error, timeout, or disconnection recovery
```

### 4.3 Phase Transition State Machine

```mermaid
stateDiagram-v2
    [*] --> IDLE
    IDLE --> DISCOVERY: start_session()
    DISCOVERY --> AUTHENTICATION: peer_found
    DISCOVERY --> IDLE: timeout/cancel
    AUTHENTICATION --> CAPABILITY_NEGOTIATION: auth_success
    AUTHENTICATION --> IDLE: auth_failure
    CAPABILITY_NEGOTIATION --> WORKLOAD_PREPARATION: capabilities_ok
    CAPABILITY_NEGOTIATION --> IDLE: incompatible
    WORKLOAD_PREPARATION --> WORKLOAD_DISTRIBUTION: job_validated
    WORKLOAD_PREPARATION --> IDLE: job_rejected
    WORKLOAD_DISTRIBUTION --> REMOTE_EXECUTION: dispatch_ok
    WORKLOAD_DISTRIBUTION --> RECOVERY: dispatch_failure
    REMOTE_EXECUTION --> RESULT_VERIFICATION: result_received
    REMOTE_EXECUTION --> RECOVERY: timeout/error
    RESULT_VERIFICATION --> COMPLETION: verification_pass
    RESULT_VERIFICATION --> RECOVERY: verification_fail
    COMPLETION --> IDLE: session_close
    RECOVERY --> WORKLOAD_DISTRIBUTION: retry_possible
    RECOVERY --> IDLE: retry_exhausted
```

### 4.4 Transition Validation Rules

| From | To | Allowed? | Condition |
|------|-----|----------|-----------|
| IDLE | DISCOVERY | ✅ | User-initiated |
| DISCOVERY | AUTHENTICATION | ✅ | Peer discovered |
| DISCOVERY | IDLE | ✅ | Timeout or user cancel |
| AUTHENTICATION | CAPABILITY_NEGOTIATION | ✅ | Mutual TLS established |
| AUTHENTICATION | IDLE | ✅ | Auth failure |
| CAPABILITY_NEGOTIATION | WORKLOAD_PREPARATION | ✅ | Compatible capabilities |
| CAPABILITY_NEGOTIATION | IDLE | ✅ | Incompatible or user cancel |
| WORKLOAD_PREPARATION | WORKLOAD_DISTRIBUTION | ✅ | Job in allowlist, resources available |
| WORKLOAD_DISTRIBUTION | REMOTE_EXECUTION | ✅ | Worker accepted job |
| REMOTE_EXECUTION | RESULT_VERIFICATION | ✅ | Result received within deadline |
| RESULT_VERIFICATION | COMPLETION | ✅ | Checksum matches, result valid |
| RESULT_VERIFICATION | RECOVERY | ✅ | Checksum mismatch |
| ANY | RECOVERY | ✅ | Transport failure, timeout, resource exhaustion |
| RECOVERY | WORKLOAD_DISTRIBUTION | ✅ | Retry budget remaining |
| RECOVERY | IDLE | ✅ | Retry exhausted or unrecoverable |
| COMPLETION | IDLE | ✅ | Session close |

### 4.5 Relationship to Tetra Language Semantics

The application lifecycle phases are **not** identical to Tetra-Lang's phase semantics — they are a **usage pattern** of Tetra's phase dimension:
- Tetra-Lang phases (0-1023) provide a discrete software dimension
- TetraMesh maps orchestration states (0-9) onto this dimension
- `fold(data, Phase(3))` creates an opaque handle bound to CAPABILITY_NEGOTIATION phase
- `unfold(handle)` only succeeds when current_phase matches the binding phase
- `superpose { Phase(6): exec_a(), Phase(6): exec_b() }` evaluates independent branches
- `transition` enforces valid state machine transitions

### 4.6 Fold/Unfold for TetraMesh

**Purpose:** Bind opaque payload handles to specific orchestration phases.

Conceptual Tetra-esque pseudocode:
```
// Coordinator folds job payload for distribution phase
let job_handle = fold(job_payload, Phase(5));  // Bound to DISTRIBUTION

// Remote worker works correctly in phase
transition_to(Phase(5));
let job = unfold(job_handle);  // ✅ Succeeds — phase matches

// Wrong phase fails
transition_to(Phase(2));
let job = unfold(job_handle);  // ❌ FAILS — phase mismatch
```

### 4.7 Superpose for Independent Computation

**Purpose:** Evaluate multiple independent computations across phase contexts.

```
let results = superpose {
    Phase(6): execute_locally(data),
    Phase(6): execute_remotely(data),
};
let result = collapse_fastest(results);
```

This is NOT quantum superposition. It is structured concurrent evaluation with phase tagging.

### 4.8 Verified Tetra-Lang Compiler Integration (Revision 2.10)

TetraMesh now integrates the **genuine, unmodified Tetra-Lang compiler** for its compiler-supported phase subset. This is not a claim that the wider incomplete `std::` / external `tetra_rt` example surface is fully implemented.

**Source and build path:**
- `resources/tetramesh_tetra_phase.tetra` is authored in Tetra-Lang and uses only compiler-supported constructs that generate self-contained Rust: `phase_transition`, `phase_get`, `phase_write`, `phase_read`, `fold_scalar`, `unfold_scalar`, `folded_observe`, and labeled `superpose { Phase(n): expr, ... }`.
- `crates/tetramesh-core/build.rs` invokes the actual Tetra-Lang pipeline from the unmodified sibling `tetra` crate: `Parser::parse_program` → `TypeChecker::check_program` → `CodeGenerator::generate`.
- The generated Rust is written to `OUT_DIR/tetramesh_tetra_phase.rs` and included as `tetramesh_core::tetra_lang::generated`. Tetra-Lang source files are never modified by TetraMesh.
- `tetramesh_core::tetra_lang::TetraPhaseRuntime` provides checked wrappers over the generated functions:
  - `enter_phase(Phase)` / `current_phase()` map TetraMesh phases 0–9 onto the generated thread-local phase state.
  - `fold_u64_bits(value, bound_phase, key)` creates a `PhaseBoundHandle` (folded bits, bound phase, observable projection).
  - `unfold_u64_bits(&handle, key)` succeeds only when the current generated phase equals the handle's bound phase; otherwise it returns `FoldError::PhaseMismatch`.
  - `phase_local_write` / `phase_local_read` expose the generated phase-local memory isolation.
  - `superpose_phase_sum(a, b, c)` and `superpose_phase_id_sum()` exercise the compiler-generated labeled superposition across phases 5, 6, and 7 (transition into each declared phase, evaluate, restore the prior phase, collapse with `+`).

**Runtime use in TetraMesh:**
- **Desktop coordinator:** when dispatching a remote job, `DesktopApp::execute_remote_job` folds the job input-checksum bits into a phase-bound handle bound to `WORKLOAD_DISTRIBUTION` (phase 5), stores it for the in-flight job, verifies the handle unfolds only in its bound phase during result verification, and removes it on terminal completion/failure. The Phase Explorer reports live handle counts via `PhaseDetail::fold_handles_active` (Section 28.3).
- **Android worker:** before executing a `TMP::JobSubmit`, the worker derives the same deterministic session/job handle key, folds the input-checksum bits for phase 5, and verifies the phase-bound unfold before passing the job to `run_job_with_budget`.

**Honest limits (Section 4.1 preserved):**
- The generated `fold_scalar`/`unfold_scalar` is an opaque XOR-mixing phase-opacity handle, **not encryption**. TLS 1.3 mutual authentication (Section 10.6) remains the confidentiality/integrity boundary.
- Labeled `superpose` in the compiler-generated subset is deterministic sequential phase-context evaluation collapsed with `+`; it is not quantum computation or automatic multi-core parallel execution.
- The generated phase state is thread-local; TetraMesh restores the prior phase after each synchronous fold/unfold/superpose operation and never relies on thread-local state for cross-thread session correctness.

**Verification:** `tetramesh-core` unit tests exercise generated phase transitions, phase-local memory isolation, phase-bound fold/unfold recovery and wrong-phase rejection, and labeled superpose phase switching/restoration. The real-TLS desktop ↔ Android worker E2E test exercises the phase-bound handle path in both the coordinator and worker.

### 4.9 Accepted Tetra-Lang Compiler Improvements (Revision 2.16)

Following review and explicit acceptance of `docs/proposals/tetra_lang_modifications.md`,
the Tetra-Lang compiler/runtime was improved (P1–P6; P7 optional) and TetraMesh
was updated to use the new capabilities. The TetraKernel source repository
remains untouched by these changes.

**Compiler/runtime changes (in the sibling `tetra` crate):**
- **Self-contained `transition` declarations (P1):** generated transition
  functions validate the source phase in debug builds and persist the target
  phase through the inline `mv_phase_*` runtime; they no longer reference the
  missing `tetra_rt::PhaseTransition` type or undefined `#[tetra_transition]`
  attribute.
- **Consistent self-contained phase codegen (P2):** `phase_id_expr` matches the
  real `tetra_rt::PhaseId` tuple struct; `fold`/`unfold` lower to the inline
  phase-bound `MvFolded<T>` carrier; `jump`, `continue`, `assert_phase`,
  `current_phase`, and `expr ->@Phase(n)` lower to `mv_phase_*` helpers.
- **Per-generator codegen state (P3):** the `static mut SINCOS_EMITTED` global
  was replaced with a per-`CodeGenerator` `sincos_emitted` flag, removing UB and
  fixing multi-program compilation in one process.
- **Embeddable runtime mode (P4):** `CodegenConfig` gained `RuntimeMode`
  (`Embedded` default, `External` with configurable `runtime_path`) and
  `phase_runtime_source()` so hosts can include one shared thread-local runtime.
- **Phase-local memory lifecycle (P5):** added `phase_has`, `phase_clear`,
  `phase_reset` builtins and corresponding runtime helpers.
- **Compiler hygiene (P6):** added standalone `rustc` compile tests for
  generated phase programs and a `for (item in collection)` parser fix; a
  proposal for optional diagnostics (P7) remains tracked.

**TetraMesh use of the new features:**
- `resources/tetramesh_tetra_phase.tetra` now declares all 18 validated
  lifecycle transitions (IDLE↔DISCOVERY↔AUTH↔NEGOTIATION↔PREPARATION↔DISTRIBUTION↔
  EXECUTION↔VERIFICATION↔COMPLETION and RECOVERY edges). `DesktopApp::advance_phase`
  executes the validated transition through these generated Tetra-Lang
  declarations after Rust-side validation.
- `TetraPhaseRuntime` exposes `apply_lifecycle_transition`, `phase_local_has`,
  `phase_local_clear`, and `phase_local_reset`; the Android worker clears its
  phase-5 job context slot after verification.
- `tetramesh-core` unit tests cover every declared lifecycle edge, undeclared
  transition rejection, and phase-local clear/reset/has behavior.

**Honest scope:** the Tetra-Lang phase subset remains a software lifecycle
abstraction; generated fold opacity is not encryption (TLS 1.3 remains the
security boundary), and superpose remains deterministic sequential collapse.
The Tetra repository's pre-existing unrelated runtime/security/static-analysis
test failures are recorded in `AGENT_BLOCKERS.md`; compiler/codegen tests and
generated-code compile tests pass.

---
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
## 07. Capability Broker

### 7.1 Purpose

The Capability Broker negotiates, caches, and validates device capabilities between peers. Every device declares its available capabilities during CAPABILITY_NEGOTIATION (Phase 3). The broker compares the requesting job's requirements against the remote device's declared capabilities and returns a boolean compatibility verdict plus a suitability score.

No capability claim is trusted without validation. The broker cross-references declared capabilities against observed performance and can downgrade or revoke claims.

### 7.2 Capability Declaration

```rust
struct DeviceCapabilities {
    device_id: DeviceId,
    arch: Architecture,            // x86_64, ARM64, ARM32
    cpu_cores: u8,
    cpu_frequency_mhz: u32,
    memory_total_bytes: u64,
    memory_available_bytes: u64,   // Sampled, not static
    gpu_vendor: Option<String>,
    gpu_model: Option<String>,
    supported_operations: HashSet<OperationId>,
    tetra_runtime_version: SemVer,
    tetrakernel_available: bool,
    tetrakernel_version: Option<SemVer>,
    avx2_support: bool,
    neon_support: bool,
    shizuku_available: bool,
    shizuku_mode: Option<ShizukuMode>,
    transport_preferences: Vec<TransportType>,
    network_interfaces: Vec<NetworkInterface>,
    battery_pct: u8,               // Android only; None for desktop
    thermal_state: ThermalState,
    platform: Platform,            // Windows, Linux, Android
    platform_version: String,
    session_capabilities: HashMap<String, serde_json::Value>,
}
```

### 7.3 Capability Negotiation Flow

```mermaid
sequenceDiagram
    participant C as Coordinator
    participant CB as CapabilityBroker
    participant W as Worker
    C->>CB: negotiate(worker_id)
    CB->>W: TMP::CAPABILITIES_REQUEST { nonce }
    W-->>CB: TMP::CAPABILITIES_RESPONSE { capabilities, signature }
    CB->>CB: verify_signature(capabilities, nonce)
    CB->>CB: cross_check_against_history(worker_id, capabilities)
    alt capabilities valid & compatible
        CB->>CB: cache(worker_id, capabilities)
        CB-->>C: NegotiationResult::Compatible { score }
    else capabilities invalid
        CB-->>C: NegotiationResult::Incompatible { reason }
    end
```

### 7.4 Capability Validation

- **Signature verification:** Capabilities payload is signed with the remote device's session key, preventing tampering.
- **Historical cross-check:** If a device previously claimed 8 cores but only delivered performance consistent with 4 cores, the broker downgrades the capability score.
- **Schema validation:** Capabilities must conform to the versioned schema; unknown fields are rejected.
- **Freshness:** Capabilities expire after the session or after a configurable TTL (default: 60 seconds for dynamic fields like `memory_available_bytes`).

### 7.5 Capability Cache

```rust
struct CapabilityCache {
    entries: HashMap<DeviceId, CacheEntry>,
    max_age: Duration,              // Default: 60s
    max_entries: usize,             // Default: 32
}

struct CacheEntry {
    capabilities: DeviceCapabilities,
    captured_at: Instant,
    validation_count: u32,
    last_validated: Instant,
    trust_score: f64,               // 0.0 = untrustworthy, 1.0 = fully trusted
}
```

The cache is invalidated when:
- TTL expires
- Transport disconnects
- Worker fails a job with a capability-related error
- Manual invalidation via UI

### 7.6 Capability Score Calculation

```
capability_score = weighted_sum(
    cpu_match       = 0.30,  // Architecture + core count
    memory_match    = 0.25,  // Available memory vs job budget
    ops_support     = 0.20,  // Operation in allowlist
    trust_history   = 0.15,  // Historical reliability
    battery_safety  = 0.10,  // Battery above threshold
)
```

Capability score threshold for dispatch: ≥ 0.60. Below this, the worker is not considered.

---

## 08. Workload Registry

### 8.1 Purpose

The Workload Registry is the authoritative catalogue of all operations that TetraMesh may execute. Every operation is versioned, categorised, and associated with explicit resource requirements. The registry is the **allowlist** — an operation not in the registry cannot be dispatched to any worker.

The registry is compiled into the TetraMesh binary at build time. It cannot be modified at runtime. This is a deliberate security decision (ADR-008).

### 8.2 Operation Definition

```rust
struct OperationDefinition {
    id: OperationId,                // e.g., "matrix_mul", "sha256_batch"
    version: SemVer,                // Semantic version
    category: OperationCategory,
    display_name: String,
    description: String,
    input_schema: JsonSchema,
    output_schema: JsonSchema,
    resource_profile: ResourceProfile,
    required_capabilities: Vec<CapabilityRequirement>,
    requires_tetrakernel: bool,
    requires_shizuku: bool,
    estimated_cost_model: CostModelFn,
    validation_fn: ValidationFn,
    execution_fn: ExecutionFn,
}

enum OperationCategory {
    LinearAlgebra,      // Matrix/vector operations
    Cryptography,       // Hashing, key derivation
    Compression,        // zlib, gzip, brotli
    ImageProcessing,    // Resize, filter, encode/decode
    DataTransform,      // Encode, decode, serialise/deserialise
    Scientific,         // FFT, numerical integration
    AIMLPreprocessing,  // Tensor reshape, normalisation
    Custom,             // User-defined with explicit review
}
```

### 8.3 MVP Workload Registry

| Operation ID | Category | Requires TK? | Requires Shizuku? | MVP |
|-------------|----------|-------------|-------------------|-----|
| `matrix_mul` | LinearAlgebra | No | No | ✅ |
| `matrix_add` | LinearAlgebra | No | No | ✅ |
| `vector_dot` | LinearAlgebra | No | No | ✅ |
| `vector_norm` | LinearAlgebra | No | No | ✅ |
| `sha256` | Cryptography | No | No | ✅ |
| `sha256_batch` | Cryptography | No (TK optional) | No | ✅ |
| `blake3` | Cryptography | No | No | ✅ |
| `zlib_compress` | Compression | No | No | ✅ |
| `zlib_decompress` | Compression | No | No | ✅ |
| `gzip_compress` | Compression | No | No | ✅ |
| `gzip_decompress` | Compression | No | No | ✅ |
| `checksum_verify` | Cryptography | No | No | ✅ |
| `image_resize` | ImageProcessing | No | No | — |
| `image_filter` | ImageProcessing | No | No | — |
| `tensor_normalize` | AIMLPreprocessing | No | No | — |
| `tk_batch_matmul` | LinearAlgebra | Yes | No | — |
| `shizuku_device_info` | DataTransform | No | Yes | — |

### 8.4 Resource Profile

```rust
struct ResourceProfile {
    estimated_cpu_ms: Range<u64>,       // Best/worst case
    estimated_memory_bytes: Range<u64>,
    estimated_output_bytes: Range<u64>,
    is_io_bound: bool,
    is_cpu_bound: bool,
    scales_with_input: bool,
    parallelizable: bool,
    max_input_size_bytes: Option<u64>,
}
```

### 8.5 Versioning Policy

- **Major version bump:** Breaking change to input or output schema.
- **Minor version bump:** New optional fields, performance improvement with identical output.
- **Patch bump:** Bug fix, no schema change.

Coordinator and worker MUST negotiate the maximum shared version. If version mismatch prevents execution, the job is rejected with `VersionMismatch { local, remote }`.

### 8.6 Registry Integrity

- The registry is serialised and hashed at build time.
- The hash (`REGISTRY_INTEGRITY_HASH`) is embedded in the binary.
- At startup, the runtime verifies the registry hash matches the embedded constant.
- Any tampering triggers a fatal error and refuses to start.

---

## 09. AI Compute Extension

### 9.1 Scope

The AI Compute Extension is **NOT a general-purpose ML inference engine.** It is a preprocessing pipeline accelerator for AI/ML workloads. TetraMesh prepares data for model consumption; it does not run models.

### 9.2 Supported Operations (Roadmap)

| Operation | Description | Phase |
|-----------|-------------|-------|
| `tensor_reshape` | Reshape tensor dimensions | M10 |
| `tensor_slice` | Extract tensor slices | M10 |
| `normalize_minmax` | Min-Max normalisation | M10 |
| `normalize_zscore` | Z-score standardisation | M10 |
| `image_to_tensor` | Convert image to tensor representation | M12 |
| `tokenize_text` | Basic NLP tokenisation (whitespace, BPE) | M12 |
| `augment_image` | Flip, rotate, crop augmentation | M14 |
| `batch_pad` | Pad variable-length sequences to batch | M14 |

### 9.3 Design Constraints

- **No model weights on device.** The extension never loads neural network weights.
- **No inference.** Data transformation only; the output is always a tensor or preprocessed batch.
- **Deterministic output.** Same input + same parameters = same output, verified by checksum.
- **Memory bounded.** Maximum tensor size capped by `ResourceBudgetManager` per job.

### 9.4 AI Preprocessing Pipeline

```mermaid
graph LR
    RAW[Raw Data] --> VALIDATE[Schema Validation]
    VALIDATE --> TRANSFORM[Transform Operation]
    TRANSFORM --> VERIFY[Output Verification]
    VERIFY --> PACKED[Packed Tensor]
    PACKED --> DELIVER[Deliver to Consumer]
```

### 9.5 Integration Points

- **Tetra phase context:** AI preprocessing jobs are tagged with `JobMetadata { category: AIMLPreprocessing }` and execute within the normal phase lifecycle.
- **Scheduler:** AI jobs use the same cost model but receive a preprocessing-specific adjustment: `transfer_overhead` is usually low (small outputs), but `estimated_remote_execution_ms` may be high for CPU-bound normalisation.
- **TetraKernel:** Optional acceleration. `tk_batch_*` functions can accelerate tensor operations on AVX2-capable hardware. Zero-copy ring buffers (`tk_ring_*`) reduce memory overhead for large tensor transfers.

### 9.6 Explicit Non-Goals

- ❌ Running ONNX, TensorFlow Lite, or PyTorch models
- ❌ Gradient computation or backpropagation
- ❌ Model training or fine-tuning
- ❌ Inference serving
- ❌ Weight storage or distribution

---

## 10. Secure Transport Fabric

### 10.1 Architecture

```mermaid
graph TB
    subgraph "Transport Manager"
        TM[TransportManager]
        TS[TransportSelector]
        FH[FailoverHandler]
        HC[HealthChecker]
    end
    subgraph "Transports"
        USB_T[USB Transport]
        WIFI_T[Wi-Fi Transport]
        BT_T[Bluetooth Transport]
    end
    subgraph "Protocol"
        TMP[TMP Serialisation]
        TLS[TLS 1.3]
    end
    TM --> TS --> FH
    TM --> HC
    TS --> USB_T
    TS --> WIFI_T
    TS --> BT_T
    USB_T --> TMP
    WIFI_T --> TMP
    BT_T --> TMP
    TMP --> TLS
```

### 10.2 Transport Manager

The TransportManager is the single entry point for all inter-device communication. It abstracts transport selection, connection lifecycle, health monitoring, and failover.

```rust
struct TransportManager {
    transports: HashMap<TransportType, Box<dyn Transport>>,
    active_transport: Option<TransportType>,
    selector: TransportSelector,
    failover: FailoverHandler,
    health: HealthChecker,
    config: TransportConfig,
}

trait Transport: Send + Sync {
    fn connect(&mut self, target: &DeviceId) -> Result<Connection, TransportError>;
    fn disconnect(&mut self, connection: Connection) -> Result<(), TransportError>;
    fn send(&self, conn: &Connection, msg: TmpMessage) -> Result<(), TransportError>;
    fn receive(&self, conn: &Connection) -> Result<TmpMessage, TransportError>;
    fn is_healthy(&self, conn: &Connection) -> bool;
    fn latency_ms(&self, conn: &Connection) -> f64;
    fn throughput_bytes_s(&self, conn: &Connection) -> f64;
    fn transport_type(&self) -> TransportType;
}
```

### 10.3 Transport Selection

```rust
enum TransportType {
    UsbAdb,          // USB via ADB forward (tcp:PORT)
    UsbConsumer,     // USB direct (future: custom USB driver)
    WiFi,            // Wi-Fi direct or LAN
    Bluetooth,       // Bluetooth LE mesh networking
}

struct TransportSelector {
    preference_order: Vec<TransportType>,  // Configurable by user: [UsbAdb, WiFi, Bluetooth] or any combo
    fallback_enabled: bool,
    max_failover_attempts: u8,
    concurrent_transports: bool,          // Enable simultaneous use of multiple transports
}
```

Selection logic:
1. Users can configure which transports to enable via toggles (1, 2, or all 3).
2. When multiple transports are enabled, they operate concurrently for redundancy and load distribution.
3. Primary transport is selected from `preference_order`.
4. Secondary transports serve as backup or for parallel processing—jobs can be split across USB, Wi-Fi, and Bluetooth simultaneously.
5. All enabled transports may be connected simultaneously; the active transport is determined by health and performance metrics.
6. Toggle combination examples:
   - USB only: Lowest latency, cabled connection
   - Wi-Fi only: No cable needed, high throughput
   - Bluetooth only: Lowest power, ad-hoc mesh networking
   - USB + Wi-Fi: Cable primary with wireless fallback
   - USB + Wi-Fi + Bluetooth (all three): Maximum redundancy, full mesh cluster

### 10.4 Health Checking

```rust
struct HealthChecker {
    heartbeat_interval: Duration,   // Default: 5s
    heartbeat_timeout: Duration,    // Default: 15s (3 missed heartbeats)
    missed_heartbeats: HashMap<ConnectionId, u8>,
    max_missed: u8,                 // Default: 3
}
```

Heartbeat message: `TMP::HEARTBEAT { sequence: u64, timestamp: Timestamp }`.
Response: `TMP::HEARTBEAT_ACK { sequence: u64, timestamp: Timestamp }`.

When `max_missed` heartbeats go unacknowledged, the connection is marked unhealthy and failover is triggered.

### 10.5 Failover Behaviour

```mermaid
stateDiagram-v2
    [*] --> Active
    Active --> Degraded: health check fails
    Degraded --> Active: health restored
    Degraded --> Failover: max_missed reached
    Failover --> NewTransport: alternate available
    Failover --> Disconnected: no alternate
    NewTransport --> Active: health check passes
    Disconnected --> Active: manual reconnect
```

Failover preserves:
- **Job queue state** (jobs reassigned to new transport)
- **Session identity** (same DeviceId, same session key)
- **Phase context** (current phase ID unchanged; transport failure may trigger RECOVERY)

Failover does NOT preserve:
- In-flight messages (lost; must be retried at application layer)
- Partial transfer state (re-send from last acknowledged sequence number)

With multiple concurrent transports enabled:
- Failover only occurs when ALL enabled transports fail
- Jobs can be distributed across healthy transports simultaneously
- Load balancing can occur between transports based on performance metrics

### 10.6 TLS 1.3 Mutual Authentication

All transport channels (USB, Wi-Fi, and Bluetooth) use TLS 1.3 with mutual authentication via `rustls`.

```rust
struct TlsConfig {
    server_config: rustls::ServerConfig,
    client_config: rustls::ClientConfig,
    certificate_chain: Vec<Certificate>,
    private_key: PrivateKey,
    trusted_peers: Vec<Certificate>,    // Peer certs pinned at pairing
    require_mutual_auth: bool,           // Always true
    alpn_protocols: Vec<Vec<u8>>,       // ["tmp/1.0"]
}
```

Key properties:
- **Certificate pinning:** Peer certificates are exchanged and pinned during initial pairing. No CA infrastructure.
- **ALPN:** `tmp/1.0` protocol negotiation.
- **Cipher suites:** `TLS13_AES_256_GCM_SHA384` (required), `TLS13_CHACHA20_POLY1305_SHA256` (optional).
- **Session resumption:** Supported via TLS 1.3 session tickets (rotated every 60 minutes).

### 10.7 Connection Establishment

```mermaid
sequenceDiagram
    participant C as Client (Coordinator)
    participant S as Server (Worker)
    C->>S: TCP connect
    S->>C: ServerHello (TLS 1.3)
    C->>S: ClientHello + Certificate
    S->>C: CertificateRequest
    C->>S: Certificate + CertificateVerify
    S->>S: Verify client cert against pinned store
    S->>C: ServerFinished
    C->>C: Verify server cert against pinned store
    C->>S: ClientFinished
    C->>S: TMP::AUTHENTICATE { device_id, nonce }
    S->>C: TMP::AUTHENTICATE_ACK { device_id, signature }
    Note over C,S: Mutual authentication complete
```

### 10.8 Security Properties

| Property | Guarantee |
|----------|-----------|
| Confidentiality | AES-256-GCM; all payloads encrypted |
| Integrity | GCM authentication tag; MAC verification |
| Mutual authentication | Both peers present valid pinned certificates |
| Forward secrecy | ECDHE key exchange (X25519) |
| Replay protection | Sequence numbers + nonces in TMP layer |
| Certificate pinning | No external CA; peer certs exchanged out-of-band at pairing |

---

## 11. USB Communication

### 11.1 Transport Mechanism

USB communication uses **ADB forward** as the MVP transport. The Android device exposes a TCP port via `adb forward tcp:<local> tcp:<remote>`, and the desktop connects to `localhost:<local>`.

```
Desktop (x86_64)                     Android (ARM64)
│                                      │
│  TetraMesh Runtime                   │  TetraMesh Runtime (NDK)
│  → 127.0.0.1:<local_port> ──TCP──→  │  → localhost:<remote_port>
│                                      │
│  TLS 1.3 over TCP                   │
│  MessagePack-serialised TMP         │
```

### 11.2 ADB Forward Setup

```rust
struct UsbAdbTransport {
    local_port: u16,
    remote_port: u16,
    adb_path: PathBuf,              // Path to adb binary
    connection: Option<TlsConnection>,
}

impl UsbAdbTransport {
    fn setup(&mut self) -> Result<(), UsbError> {
        // 1. Execute: adb forward tcp:{local} tcp:{remote}
        // 2. Connect TLS to 127.0.0.1:{local}
        // 3. Perform mutual TLS handshake
        // 4. Return established connection
    }
}
```

### 11.3 USB Transport Properties

| Property | Value |
|----------|-------|
| Latency (RTT) | ~0.5-2ms (ADB forwarded TCP) |
| Throughput | Up to ~30 MB/s (USB 3.0 ADB) |
| Reliability | Connection-oriented (TCP) |
| Reconnection | Auto-detect cable removal; ADB re-forwards on reconnect |
| Power | Charging during operation (byproduct, not required) |

### 11.4 USB Disconnection Handling

When the USB cable is removed:
1. The TCP connection drops.
2. ADB forward is invalidated.
3. `TransportManager` detects health check failure (3 missed heartbeats).
4. `FailoverHandler` switches to Wi-Fi or Bluetooth if available.
5. Jobs in-flight are retried on the new transport.
6. When USB reconnects, `TransportSelector` may switch back (if `prefer_usb` is true).

### 11.5 Consumer USB (Future — M18+)

Direct USB communication without ADB dependency:
- Android: USB accessory mode or custom kernel module
- Desktop: libusb raw endpoint access
- Protocol: Same TMP over a custom USB bulk transfer protocol
- Benefit: No ADB dependency; works on unmodified consumer devices with USB accessory support
- Challenge: Android USB host/peripheral mode negotiation; USB driver maintenance across kernel versions

This is a stretch goal and NOT part of MVP.

---

## 12. Secure Wi-Fi

### 12.1 Transport Mechanism

Wi-Fi communication uses direct TCP connections with TLS 1.3 (mutual authentication). Both devices must be on the same local network, or one device must be reachable at a known IP.

```
Desktop (x86_64)                     Android (ARM64)
│                                      │
│  TetraMesh Runtime                   │  TetraMesh Runtime (NDK)
│  → <android_ip>:<port> ──TCP──→     │  → 0.0.0.0:<port>
│                                      │
│  TLS 1.3 over TCP                   │
│  MessagePack-serialised TMP         │
```

### 12.2 Wi-Fi Discovery

Devices discover each other via mDNS (multicast DNS):

```rust
struct WiFiDiscovery {
    service_type: String,           // "_tetramesh._tcp.local."
    service_name: String,           // "TetraMesh-<device_id_short>"
    mdns_responder: MdnsResponder,
    mdns_browser: MdnsBrowser,
}
```

Discovery flow:
1. Worker publishes `_tetramesh._tcp.local.` service on the local network.
2. Coordinator browses for `_tetramesh._tcp.local.` services.
3. Upon discovery, the coordinator resolves the worker's IP and port.
4. Coordinator initiates TLS connection to the resolved address.

### 12.3 Wi-Fi Transport Properties

| Property | Value |
|----------|-------|
| Latency (RTT) | ~1-5ms (local Wi-Fi); 10-50ms (routed) |
| Throughput | Up to ~100 MB/s (Wi-Fi 6 local) |
| Reliability | Connection-oriented (TCP) |
| Discovery | mDNS (zeroconf) |
| Security | TLS 1.3 mutual auth (same as USB) |

### 12.4 Wi-Fi Connection Management

```rust
struct WiFiTransport {
    bind_address: SocketAddr,           // 0.0.0.0:<port>
    mdns: WiFiDiscovery,
    listener: TcpListener,
    connections: HashMap<DeviceId, TlsConnection>,
    max_connections: usize,             // Default: 8
}
```

### 12.5 Wi-Fi Specific Security Considerations

- **Network isolation:** Wi-Fi operates only on the local network segment; no cloud relay.
- **Port selection:** Random high port (49152-65535) assigned at runtime.
- **mDNS scope:** Local-link only (TTL=1); not routable beyond the local network.
- **IP binding:** Worker binds to `0.0.0.0`; coordinator connects to the specific discovered IP.
- **No UPnP or NAT traversal:** Deliberate — keeps the system local-only. No port forwarding.

### 12.6 Wi-Fi Disconnection Handling

Same failover mechanism as USB (Section 11.4). If Wi-Fi is the only transport and it disconnects, the session enters RECOVERY phase. If Wi-Fi is a backup and USB/Bluetooth is healthy, the session continues on the primary transport.

---

## 13. Bluetooth Mesh Communication

### 13.1 Transport Mechanism

Bluetooth Low Energy (BLE) mesh networking enables secure communication between devices without requiring them to be on the same Wi-Fi network or physically connected via USB. This is particularly useful for ad-hoc networks, when Wi-Fi is unavailable, or for low-power background coordination. BLE mesh allows multiple devices to form a mesh cluster where messages can hop through intermediate nodes, extending range beyond direct BLE range.

```
Desktop (x86_64)                     Android (ARM64)
│                                      │
│  TetraMesh Runtime                   │  TetraMesh Runtime (NDK)
│  → BLE Mesh Network ──GATT──→       │  → BLE Mesh Network
│                                      │
│  TLS 1.3 over GATT                  │
│  MessagePack-serialised TMP         │
```

### 13.2 Bluetooth Mesh Discovery

Devices discover each other via BLE advertising and scanning. Each TetraMesh node advertises a specific GATT service UUID and can be discovered by nearby devices:

```rust
struct BluetoothDiscovery {
    service_uuid: String,           // "0000tetramesh-0000-1000-8000-00805f9b34fb"
    device_name_prefix: String,     // "TetraMesh-"
    ble_advertiser: BleAdvertiser,
    ble_scanner: BleScanner,
    mesh_network_id: Option<Uuid>,  // Assigned when joining the mesh cluster
}
```

Discovery flow:
1. Worker advertises BLE service with device identifier.
2. Coordinator scans for TetraMesh BLE services.
3. Upon discovery, the coordinator establishes GATT connection.
4. Coordinator initiates TLS connection over GATT characteristic.
5. Devices exchange mesh network credentials and join the cluster.

### 13.3 Bluetooth Mesh Cluster Formation

When multiple devices are connected via Bluetooth mesh:

```mermaid
graph TB
    C[Coordinator - Desktop]
    W1[Worker 1 - Android Phone]
    W2[Worker 2 - Android Tablet]
    W3[Worker 3 - Nearby Phone]
    
    C -->|"BLE (direct)"| W1
    C -->|"BLE (direct)"| W2
    W1 -->|"BLE (mesh relay)"| W3
    W2 -.->|"BLE (mesh relay)"| W3
    C -.->|"BLE (via W1/W2 mesh)"| W3
```

Key cluster properties:
- **Mesh topology:** Messages can route through intermediate nodes
- **Self-healing:** If one BLE link drops, messages find alternate paths
- **Range extension:** Each node acts as a relay, extending coverage beyond direct BLE range
- **Max cluster size:** 8 nodes per mesh cluster (MVP); scalable to 32+ with optimizations

### 13.4 Bluetooth Transport Properties

| Property | Value |
|----------|-------|
| Latency (RTT) | ~5-20ms (BLE GATT direct); 20-80ms (mesh relay) |
| Throughput | Up to ~1 MB/s (BLE 5.0 direct); ~200 KB/s (mesh relay) |
| Reliability | Connection-oriented (GATT) with mesh retransmission |
| Discovery | BLE advertising/scanning |
| Range | ~10-30 meters direct; extended via mesh hop relay |
| Power | Very low power consumption (BLE) |
| Max connections | 4 concurrent BLE connections per device |

### 13.5 Bluetooth Connection Management

```rust
struct BluetoothTransport {
    service_uuid: String,
    ble_discovery: BluetoothDiscovery,
    connections: HashMap<DeviceId, TlsConnection>,
    mesh_routing_table: HashMap<DeviceId, Vec<DeviceId>>,  // Mesh routing paths
    max_connections: usize,             // Default: 4 (BLE limitations)
    is_mesh_relay: bool,               // Whether this node relays messages
}
```

### 13.6 Bluetooth Security Considerations

- **Encryption:** All BLE communications are encrypted using SMP (Security Manager Protocol)
- **Pairing:** Devices pair using LE Secure Connections (P-256 elliptic curve cryptography)
- **Authorization:** Access control via GATT service permissions
- **Privacy:** MAC address randomization to prevent tracking
- **Mesh security:** Mesh messages are encrypted with network key and application key (dual-layer encryption)

### 13.7 Bluetooth Disconnection Handling

When Bluetooth connection is lost:
1. GATT connection drops.
2. `TransportManager` detects health check failure (3 missed heartbeats).
3. `FailoverHandler` switches to USB or Wi-Fi if available.
4. If mesh routing is active, messages re-route through alternate nodes.
5. Jobs in-flight are retried on the new transport.
6. When Bluetooth reconnects, it can resume as either primary or secondary transport.

### 13.8 Concurrent Transport Benefits

With multiple transports enabled simultaneously via user toggles:
- **Redundancy:** If one transport fails, others continue operation seamlessly
- **Load Balancing:** Distribute jobs across available transports based on performance
- **Performance Optimization:** Use fastest transport (USB) for critical jobs, Wi-Fi for bulk data, Bluetooth for coordination/telemetry
- **Power Management:** Use Bluetooth for low-power background tasks, USB/Wi-Fi for intensive workloads
- **Range Extension:** Bluetooth mesh extends reach beyond Wi-Fi range

### 13.9 Transport Toggle Configuration

Users can enable/disable each transport independently:

```
[Toggles in PhaseLink Dashboard]
┌─────────────────────────────────┐
│ Transport Toggles               │
├─────────────────────────────────┤
│ [✓] USB (ADB)    Latency: 1ms  │
│ [✓] Wi-Fi        Latency: 3ms  │
│ [✓] Bluetooth    Latency: 15ms │
├─────────────────────────────────┤
│ Status: All 3 transports active │
│ Mode: Full Mesh Cluster         │
└─────────────────────────────────┘
```

Any combination works:

| Combination | Use Case |
|------------|----------|
| USB only | Tethered compute, charging while working |
| Wi-Fi only | Wireless high-throughput |
| Bluetooth only | Ultra-portable, low-power mesh |
| USB + Wi-Fi | Cable primary, wireless backup |
| USB + Bluetooth | Cable data + wireless mesh control |
| Wi-Fi + Bluetooth | Wireless data + mesh extended range |
| All three | Maximum redundancy, full mesh cluster |

---

## 14. TetraMesh Protocol (TMP)

### 14.1 Protocol Overview

TMP is a binary, message-oriented protocol serialised with MessagePack. It operates over TLS 1.3 and defines the complete message vocabulary for device pairing, capability exchange, job management, mesh networking, and health monitoring.

### 14.2 Message Structure

```rust
#[derive(Serialize, Deserialize)]
struct TmpMessage {
    header: TmpHeader,
    body: TmpBody,
}

#[derive(Serialize, Deserialize)]
struct TmpHeader {
    version: u8,                    // Protocol version (1)
    message_id: Uuid,
    correlation_id: Option<Uuid>,   // For request-response correlation
    timestamp: Timestamp,
    sender_id: DeviceId,
    recipient_id: DeviceId,
    session_id: Uuid,
    phase_id: u32,
    sequence_number: u64,           // Monotonically increasing per session
    flags: TmpFlags,
    transport_type: TransportType,  // Indicates which transport was used
}

bitflags! {
    struct TmpFlags: u8 {
        const NONE            = 0x00;
        const COMPRESSED      = 0x01;   // Payload is zlib compressed
        const PRIORITY        = 0x02;   // High priority message
        const EXPECT_REPLY    = 0x04;   // Sender expects a response
        const IS_REPLY        = 0x08;   // This message is a response
        const IS_RETRY        = 0x10;   // Retransmission of a prior message
        const LAST_IN_BATCH   = 0x20;   // Final message in a batch
        const MULTICAST       = 0x40;   // Sent via mesh network to multiple recipients
    }
}
```

### 14.3 Message Types

```rust
#[derive(Serialize, Deserialize)]
enum TmpBody {
    // Connection lifecycle
    Hello { device_info: DeviceInfo },
    HelloAck { device_id: DeviceId, session_id: Uuid },
    Goodbye { reason: DisconnectReason },

    // Authentication
    Authenticate { device_id: DeviceId, nonce: [u8; 32] },
    AuthenticateAck { signature: Vec<u8> },

    // Capability exchange
    CapabilitiesRequest { nonce: [u8; 32] },
    CapabilitiesResponse { capabilities: DeviceCapabilities, signature: Vec<u8> },

    // Job management
    JobSubmit { job: JobPayload },
    JobAccept { job_id: Uuid, estimated_completion_ms: u64 },
    JobReject { job_id: Uuid, reason: RejectionReason },
    JobProgress { job_id: Uuid, progress_pct: f32 },
    JobResult { job_id: Uuid, result: JobResultPayload },
    JobCancel { job_id: Uuid, reason: String },

    // Health monitoring
    Heartbeat { sequence: u64, timestamp: Timestamp },
    HeartbeatAck { sequence: u64, timestamp: Timestamp },

    // Resource telemetry
    ResourceUpdate { metrics: ResourceMetrics },
    ResourceRequest {},
    ResourceResponse { metrics: ResourceMetrics },

    // Mesh network management
    MeshJoin { network_id: Uuid, node_id: DeviceId },
    MeshLeave { node_id: DeviceId, reason: String },
    MeshBroadcast { message: Vec<u8>, ttl: u8 },
    MeshRouteUpdate { routes: HashMap<DeviceId, Vec<DeviceId>> },

    // Error reporting
    Error { error_code: ErrorCode, message: String, details: Option<Vec<u8>> },
}
```

**Remote resource telemetry (Revision 2.22):** `ResourceMetrics` in
`ResourceRequest`/`ResourceResponse`/`ResourceUpdate` carries optional,
backward-compatible fields (all `#[serde(default)]`): aggregate
`cpu_usage_pct`, `per_core_cpu_usage_pct`, `memory_total_bytes`,
`memory_available_bytes`, `memory_usage_pct`, `network_rx_bytes_s`,
`network_tx_bytes_s`, `battery_pct`, `thermal_state`, `temperature_c`,
`active_jobs`, `completed_jobs`, `failed_jobs`, and `execution_time_ms`.
Missing fields decode as `None`/empty and are displayed as unknown; the
coordinator sanitises/clamps values before display (Section 29.6).

### 14.4 Message Flow Examples

**Job Submission:**
```
Coordinator → Worker:
  TMP::JOB_SUBMIT { job_id, operation, input_data, resource_budget }
  Flags: EXPECT_REPLY

Worker → Coordinator:
  TMP::JOB_ACCEPT { job_id, estimated_completion_ms }  [if accepted]
  OR
  TMP::JOB_REJECT { job_id, reason }                   [if rejected]
  Flags: IS_REPLY
```

**Mesh Broadcast:**
```
Coordinator → All Workers via Mesh:
  TMP::MESH_BROADCAST { message: <data>, ttl: 4 }
  Flags: MULTICAST

Each Worker → Coordinator:
  TMP::HEARTBEAT_ACK { sequence: broadcast_sequence }
```

### 14.5 Compression

Payload compression is optional and controlled by the `COMPRESSED` flag:
- When set, the MessagePack body is compressed with zlib (level 6) before TLS encryption.
- Compression is applied per-message; there is no session-level compression state.
- The scheduler decides whether to compress based on: `input_size > threshold` and `(compression_time + transmission_time) < uncompressed_transmission_time`.
- Default compression threshold: 4096 bytes.

### 14.6 Sequence Number Semantics

- Sequence numbers start at 0 for each new session.
- Each message increments the sender's sequence number by 1.
- The recipient tracks the last seen sequence number per sender.
- Gaps indicate message loss; the recipient sends `TMP::ERROR { error_code: SEQUENCE_GAP }`.
- The sender retransmits from the last acknowledged sequence.

### 14.7 Protocol Versioning

- Version field in header (currently `1`).
- Incompatible version → `TMP::ERROR { error_code: VERSION_MISMATCH, details: [supported_version] }`.
- New versions MUST be backward-compatible with Version 1 (additive changes only).

### 14.8 Wire Format

```
+----------------+------------------+
| 4 bytes         | N bytes           |
| MessagePack     | MessagePack       |
| length prefix   | TmpMessage        |
| (u32, big-end)  | (binary blobs as  |
|                 |  MessagePack bin) |
+----------------+------------------+
```

Length-prefixed framing enables streaming deserialisation. The length prefix is a 4-byte big-endian unsigned integer specifying the byte length of the following MessagePack payload.

### 14.9 Error Codes

| Code | Name | Description |
|------|------|-------------|
| 0x01 | VERSION_MISMATCH | Incompatible TMP version |
| 0x02 | AUTH_FAILED | Certificate validation failed |
| 0x03 | SEQUENCE_GAP | Missing sequence number |
| 0x04 | INVALID_MESSAGE | Malformed or schema-invalid message |
| 0x05 | OPERATION_UNKNOWN | Requested operation not in allowlist |
| 0x06 | RESOURCE_EXCEEDED | Job exceeds resource budget |
| 0x07 | WORKER_OVERLOADED | Worker cannot accept more jobs |
| 0x08 | TIMEOUT | Operation timed out |
| 0x09 | CHECKSUM_MISMATCH | Result integrity check failed |
| 0x0A | SESSION_EXPIRED | Session expired or invalidated |
| 0x0B | TRANSPORT_ERROR | Underlying transport failure |
| 0x0C | SHIZUKU_UNAVAILABLE | Shizuku service not available |
| 0x0D | PERMISSION_DENIED | Operation requires elevated permission |
| 0x0E | MESH_ERROR | Bluetooth mesh network error |
| 0x0F | TRANSPORT_UNAVAILABLE | Requested transport not available |

---
## 15. Shizuku PermissionBridge

### 15.1 What Is Shizuku

[Shizuku](https://github.com/RikkaApps/Shizuku) is an open-source Android framework that allows normal applications to use system APIs directly with ADB-level or root-level privileges. It operates by running a privileged process that normal apps communicate with via a local IPC mechanism.

TetraMesh's Shizuku integration is **optional and never required for core functionality.** When available, it provides enhanced device telemetry that would otherwise require ADB shell commands or elevated permissions.

### 15.2 PermissionBridge Architecture

```mermaid
graph TB
    subgraph "Android App Process (unprivileged)"
        TM_APP[TetraMesh App - Kotlin]
        PB[PermissionBridge - Kotlin]
    end
    subgraph "Shizuku Process (privileged)"
        SHIZ_SVC[ShizukuService]
    end
    subgraph "Android System APIs"
        BATTERY[ BatteryManager - Hidden APIs]
        THERMAL[ThermalManager - Hidden APIs]
        CPU[CpuInfo - /proc/stat]
        PROC[Process Stats - /proc]
    end
    TM_APP --> PB
    PB -->|Shizuku Binder IPC| SHIZ_SVC
    SHIZ_SVC --> BATTERY
    SHIZ_SVC --> THERMAL
    SHIZ_SVC --> CPU
    SHIZ_SVC --> PROC
```

### 15.3 PermissionBridge Interface

```kotlin
interface PermissionBridge {
    // Lifecycle
    fun initialize(): BridgeResult<Unit>
    fun shutdown(): BridgeResult<Unit>
    fun isAvailable(): Boolean
    fun currentMode(): ShizukuMode

    // Telemetry
    fun getBatteryHealth(): BridgeResult<BatteryHealth>
    fun getBatteryChargeCycles(): BridgeResult<Int>
    fun getThermalHeadroom(): BridgeResult<Float>     // 0.0 (throttled) to 1.0 (full)
    fun getCpuGovernor(): BridgeResult<String>
    fun getCpuFrequencyPerCore(): BridgeResult<List<Long>>
    fun getProcessMemoryBreakdown(pid: Int): BridgeResult<MemoryBreakdown>

    // Capability
    fun listAvailableSystemApis(): List<String>
    fun checkApiPermission(api: String): Boolean

    // Monitoring
    fun registerTelemetryListener(listener: TelemetryListener): BridgeResult<Unit>
    fun unregisterTelemetryListener(listener: TelemetryListener): BridgeResult<Unit>
}
```

### 15.4 Capability Boundary

The PermissionBridge does NOT expose:
- ❌ File system access
- ❌ Network manipulation
- ❌ Application installation/uninstallation
- ❌ Screen capture or input injection
- ❌ Location data
- ❌ Contact, SMS, or call data
- ❌ Any camera or microphone access
- ❌ Arbitrary shell command execution

It ONLY exposes a narrow set of **read-only telemetry APIs** that are relevant to compute scheduling decisions.

### 15.5 Audit Trail

All Shizuku API calls are logged:

```rust
struct ShizukuAuditLog {
    timestamp: Timestamp,
    api_called: String,
    caller_component: String,
    result_summary: String,
    duration_micros: u64,
    session_id: Uuid,
}
```

The audit log is stored locally and is visible in the PhaseLink Dashboard under the Shizuku audit tab. It is never transmitted to a remote device.

---

## 16. Shizuku Operating Modes

### 16.1 Mode Definitions

```rust
enum ShizukuMode {
    Standard,       // Shizuku available; user has granted permissions
    Advanced,       // Standard + additional system APIs available (Android 13+)
    Degraded,       // Shizuku installed but permissions revoked or service died
}
```

### 16.2 STANDARD Mode

**Requirements:**
- Shizuku app installed and running
- User has granted TetraMesh access via Shizuku manager
- Android API level ≥ 26 (Android 8.0)

**Available capabilities:**
- Battery health and charge cycle count
- Thermal headroom reading
- CPU governor and frequency per core
- Fine-grained process memory statistics

**Behaviour:**
- Enhanced telemetry feeds into PhaseLink scheduler for better scheduling decisions.
- If Shizuku becomes unavailable, mode transitions to DEGRADED with no impact on active jobs.

### 16.3 ADVANCED Mode

**Requirements:**
- STANDARD prerequisites
- Android API level ≥ 33 (Android 13)
- User has explicitly enabled ADVANCED mode in TetraMesh settings

**Additional capabilities (beyond STANDARD):**
- Per-app CPU time tracking
- System-wide I/O scheduler statistics
- Detailed GPU utilisation metrics (on supported devices)
- Wake lock statistics

**Behaviour:**
- ADVANCED mode is opt-in with a clear warning dialog.
- The user may revoke ADVANCED mode at any time without affecting STANDARD mode.

### 16.4 DEGRADED Mode

**Triggers:**
- Shizuku service dies
- User revokes TetraMesh's Shizuku permission
- Shizuku app is uninstalled
- Shizuku update changes API behaviour

**Behaviour:**
- All Shizuku-dependent telemetry reports `UNAVAILABLE`.
- Scheduler downgrades to basic telemetry (public Android APIs only: `BatteryManager`, `ActivityManager` basic info).
- No running jobs are affected.
- The UI displays a non-intrusive banner: "Enhanced telemetry unavailable — Shizuku disconnected."

### 16.5 Mode Transitions

```mermaid
stateDiagram-v2
    [*] --> UNAVAILABLE: No Shizuku
    UNAVAILABLE --> STANDARD: Shizuku available + user grants
    STANDARD --> ADVANCED: User enables ADVANCED + API ≥ 33
    ADVANCED --> STANDARD: User disables ADVANCED
    STANDARD --> DEGRADED: Permission revoked or service died
    ADVANCED --> DEGRADED: Permission revoked or service died
    DEGRADED --> STANDARD: Permission restored + service alive
    DEGRADED --> UNAVAILABLE: Shizuku uninstalled
    STANDARD --> UNAVAILABLE: Shizuku uninstalled
```

---

## 17. Shizuku Capability Matrix

### 17.1 Full Capability Table

| Capability | No Shizuku | STANDARD | ADVANCED | Scheduling Impact |
|-----------|------------|----------|----------|-------------------|
| Battery percentage | ✅ (public API) | ✅ | ✅ | Remote eligibility |
| Battery health | ❌ | ✅ | ✅ | Long-term reliability scoring |
| Battery charge cycles | ❌ | ✅ | ✅ | Device wear estimation |
| Thermal state (basic) | ✅ (public API) | ✅ | ✅ | Overheat avoidance |
| Thermal headroom (float) | ❌ | ✅ | ✅ | Granular throttling prediction |
| CPU core count | ✅ (public API) | ✅ | ✅ | Capability matching |
| CPU frequency (current) | ❌ | ✅ | ✅ | Performance estimation |
| CPU governor | ❌ | ✅ | ✅ | Performance mode detection |
| Per-core frequency | ❌ | ❌ | ✅ | Core-pinning decisions |
| Memory total | ✅ (public API) | ✅ | ✅ | Budget validation |
| Memory available | ✅ (public API) | ✅ | ✅ | Budget validation |
| Per-process memory | ❌ | ✅ | ✅ | Worker memory accounting |
| GPU utilisation | ❌ | ❌ | ✅ | GPU workload routing (future) |
| I/O scheduler stats | ❌ | ❌ | ✅ | I/O-bound job detection |
| Wake lock stats | ❌ | ❌ | ✅ | Battery impact estimation |

### 17.2 Capability-Driven Decisions

Scheduler behaviour changes based on available telemetry:

```
if shizuku_mode >= STANDARD:
    thermal_check = thermal_headroom < 0.3  # ADVANCED: float comparison
else:
    thermal_check = thermal_state >= Throttling  # Basic: enum comparison
```

With ADVANCED mode, the scheduler can make finer-grained decisions:
- Detect early thermal throttling before it becomes severe (headroom dropping from 0.8 → 0.5).
- Prioritise cores with higher available frequency.
- Avoid I/O-bound jobs when I/O scheduler is saturated.

Without Shizuku, the scheduler defaults to conservative estimates:
- Assume thermal throttling at 50°C (device-reported).
- Assume uniform core performance.
- No per-process memory accounting (rely on system-wide `meminfo`).

---

## 18. Shizuku Service Lifecycle

### 18.1 Lifecycle State Machine

```mermaid
stateDiagram-v2
    [*] --> NOT_INSTALLED
    NOT_INSTALLED --> INSTALLED: User installs Shizuku
    INSTALLED --> RUNNING: User starts Shizuku service
    RUNNING --> GRANTED: User grants TetraMesh access
    GRANTED --> ACTIVE: PermissionBridge initialised
    ACTIVE --> DEGRADED_INTERNAL: Service dies or permission revoked
    DEGRADED_INTERNAL --> ACTIVE: Service restored
    DEGRADED_INTERNAL --> NOT_GRANTED: Permission permanently revoked
    ACTIVE --> NOT_GRANTED: User revokes access
    RUNNING --> NOT_RUNNING: User stops service
```

### 18.2 Initialisation Sequence

```
1. App starts → check Shizuku availability.
2. If Shizuku installed + running + permission granted → STANDARD mode.
3. If also ADVANCED consent given + API ≥ 33 → ADVANCED mode.
4. If Shizuku unavailable → UNAVAILABLE; skip Shizuku init.
5. PermissionBridge::initialize() called once at app start.
6. Telemetry listeners registered.
7. Scheduler notified of available telemetry sources.
```

### 18.3 Shutdown Sequence

```
1. User stops TetraMesh app or disconnects session.
2. PermissionBridge::shutdown() called.
3. Telemetry listeners unregistered.
4. Shizuku Binder connections released.
5. Audit log flushed to disk.
```

### 18.4 Error Recovery

| Error | Recovery Strategy |
|-------|-------------------|
| Shizuku service dies | Auto-retry connection 3 times (1s, 5s, 15s backoff). After 3 failures, transition to DEGRADED. |
| Permission revoked at runtime | Immediate transition to DEGRADED. Notify scheduler. Show UI banner. |
| Individual API call fails | Return `BridgeResult::Unavailable`. Log to audit trail. Do NOT retry. |
| Binder transaction timeout | Retry once. If still fails, mark that API as temporarily unavailable (5-minute cooldown). |
| Shizuku version update | Full re-initialisation: shutdown() → detect new version → initialize(). |

---

## 19. Shizuku Security Boundary

### 19.1 Threat Model

```
Threat: A compromised TetraMesh app (or a malicious app impersonating TetraMesh)
        attempts to abuse Shizuku privileges.

Assets protected:
  - System-level telemetry (battery health, thermal, CPU frequency)
  - Process statistics (memory breakdown, CPU time)

Assets NOT at risk (PermissionBridge cannot access):
  - File system, network config, app install, screen, mic, camera, location, contacts
```

### 19.2 Mitigations

1. **Narrow interface:** PermissionBridge exposes exactly the APIs listed in Section 15.3. No generic shell execution. No file access.
2. **Read-only:** All exposed APIs are read-only telemetry queries. No system modification is possible.
3. **User consent:** Shizuku permission must be explicitly granted via the Shizuku manager app. ADVANCED mode requires a separate, clearly-warned opt-in.
4. **Shizuku's own security model:** Shizuku itself requires ADB or root to initialise. An attacker must already have ADB access to install a rogue Shizuku service.
5. **Audit logging:** Every Shizuku API call is logged locally with timestamp, caller, and result. Visible to the user in the PhaseLink Dashboard.
6. **No remote exposure:** Shizuku telemetry is consumed locally by the scheduler. It is never forwarded to remote devices. The remote peer never learns battery health or thermal details beyond what the scheduler uses for capability decisions.
7. **Process isolation:** The TetraMesh app runs in its own Android process. Even if compromised, it cannot escape the Android sandbox to access data from other apps.
8. **Kill-switch:** `TK_DISABLED()` style mechanism: if `SHIZUKU_DISABLE=1` environment variable is set (or equivalent Android property), the bridge refuses to initialise.

### 19.3 Security Boundary Diagram

```mermaid
graph TB
    subgraph "Untrusted Zone"
        REMOTE[Remote Device]
    end
    subgraph "Android App Sandbox"
        APP[TetraMesh App]
        PB2[PermissionBridge]
        AUDIT[Shizuku Audit Log]
    end
    subgraph "Shizuku Trust Zone"
        SHIZ[Shizuku Service]
    end
    subgraph "Kernel Trust Zone"
        SYS[System APIs]
    end
    REMOTE -->|TLS 1.3| APP
    APP --> PB2
    PB2 -->|Binder IPC| SHIZ
    PB2 --> AUDIT
    SHIZ --> SYS
    APP -.->|"Telemetry summary ONLY
(never raw Shizuku data)"| REMOTE

    style REMOTE fill:#ffcccc
    style APP fill:#ccffcc
    style PB2 fill:#ccffcc
    style SHIZ fill:#ccccff
    style SYS fill:#ccccff
```

### 19.4 What a Remote Device Can Learn

Even with Shizuku enabled, the remote device receives only:
- `remote_battery_pct` (integer 0-100, already available via public API)
- `remote_thermal_state` (enum: `Normal | Warming | Throttling | Critical`)
- `remote_memory_available` (bytes)
- The scheduler's binary decision: accept or reject job

The remote device NEVER receives:
- Battery health or charge cycle count
- Thermal headroom as float
- CPU governor or per-core frequency
- Process memory breakdown
- Any raw Shizuku telemetry

---
## 20. Android Permission Centre

### 20.1 Purpose

The Android Permission Centre is a settings screen within the TetraMesh Android app that provides the user with full visibility and control over every permission the app can request. It is not a replacement for Android's system permission manager; it is a TetraMesh-specific aggregation layer that explains *why* each permission is requested and allows granular revocation.

### 20.2 Permission Categories

```kotlin
enum class PermissionCategory {
    REQUIRED,       // App cannot function without
    RECOMMENDED,    // Significantly degraded without
    OPTIONAL,       // Feature-specific
    SHIZUKU,        // Requires Shizuku
    NEVER,          // We explicitly do not request this
}
```

### 20.3 Full Permission Matrix

| Permission | Category | Purpose | Can Revoke? |
|-----------|----------|---------|-------------|
| INTERNET | REQUIRED | Wi-Fi transport | No (required) |
| FOREGROUND_SERVICE | REQUIRED | Keep native worker alive | No (required) |
| WAKE_LOCK | RECOMMENDED | Prevent sleep during compute | Yes |
| ACCESS_NETWORK_STATE | RECOMMENDED | Detect Wi-Fi connectivity | Yes |
| ACCESS_WIFI_STATE | RECOMMENDED | Wi-Fi SSID for mDNS | Yes |
| CHANGE_WIFI_MULTICAST_STATE | OPTIONAL | mDNS discovery | Yes |
| BATTERY_STATS (Shizuku) | SHIZUKU | Battery health telemetry | Yes |
| THERMAL_STATS (Shizuku) | SHIZUKU | Thermal headroom | Yes |
| READ_PROC_STATS (Shizuku) | SHIZUKU | CPU frequency | Yes |
| READ_EXTERNAL_STORAGE | NEVER | — | N/A |
| CAMERA | NEVER | — | N/A |
| LOCATION | NEVER | — | N/A |
| CONTACTS | NEVER | — | N/A |

### 20.4 Permission Centre UI

The UI displays:
- **Granted permissions:** Green checkmark, revoke button (if optional).
- **Denied permissions:** Red cross, grant button (opens system dialog).
- **Shizuku permissions:** Purple badge, status indicator (available/degraded/unavailable).
- **NEVER category:** Greyed out, explanation text: "TetraMesh will never request this permission."

### 20.5 Runtime Permission Handling

```kotlin
class PermissionCentre(private val context: Context) {
    fun checkAll(): Map<String, PermissionStatus>
    fun request(permission: String): PermissionResult
    fun revoke(permission: String): PermissionResult  // Opens system settings
    fun explainWhyNeeded(permission: String): String
    fun onPermissionResult(requestCode: Int, permissions: Array<String>, grantResults: IntArray)
}
```

If a REQUIRED permission is denied at runtime:
1. The app shows a dialog explaining why the permission is needed.
2. The user can tap "Grant" to re-open the system dialog.
3. If the user permanently denies, the app displays a degraded-mode notice but does not crash.
4. The app writes a diagnostic log entry: `PERMISSION_DENIED: <permission>, user_declined_permanently=<bool>`.

### 20.6 Revision 2.18 Permission Additions (Explicitly Approved)

The user explicitly approved adding camera and Bluetooth permissions for the
TetraMesh APK's QR/auto-connect features (Revision 2.18):

| Permission | Category | Purpose | Notes |
|------------|----------|---------|-------|
| CAMERA | OPTIONAL | Scan TetraMesh pairing QR codes only | Never used for photos/video; requested at launch; can be revoked |
| BLUETOOTH_SCAN | OPTIONAL | Discover/advertise TetraMesh peers | Android 12+; declared with `neverForLocation` |
| BLUETOOTH_CONNECT | OPTIONAL | Bluetooth adapter state/setup | Android 12+ |
| BLUETOOTH_ADVERTISE | OPTIONAL | Advertise TetraMesh BLE service UUID | Android 12+ |
| BLUETOOTH / BLUETOOTH_ADMIN | OPTIONAL | Legacy Bluetooth APIs | `maxSdkVersion=30` only |

Location permission remains **NEVER**; BLE scanning on Android < 12 that would
require location is intentionally unavailable and degrades to Wi-Fi/USB pairing.
All other NEVER permissions (external storage, contacts, etc.) remain removed in
the manifest.

---

## 21. Android Application

### 21.1 Architecture

```mermaid
graph TB
    subgraph "Kotlin / Jetpack Compose UI Process"
        ACTIVITIES[Activities]
        VIEWMODELS[ViewModels]
        COMPOSE[Jetpack Compose UI]
        PERM_CTR[PermissionCentre]
        SHIZ_BRIDGE[ShizukuBridge]
    end
    subgraph "Native Worker Process"
        JNI_LIB[libtetramesh.so - Rust via NDK]
        RT[TetraMesh Runtime]
        TK_OPT[TetraKernel - Optional]
    end
    COMPOSE --> VIEWMODELS
    VIEWMODELS --> JNI_LIB
    PERM_CTR --> VIEWMODELS
    SHIZ_BRIDGE --> JNI_LIB
    JNI_LIB --> RT
    RT --> TK_OPT
```

### 21.2 Component Stack

| Layer | Technology | Justification |
|-------|-----------|---------------|
| UI | Jetpack Compose | Modern declarative UI; Kotlin-native |
| State management | ViewModel + StateFlow | Lifecycle-aware; survives config changes |
| Navigation | Navigation Compose | Type-safe navigation |
| Dependency injection | Hilt | Compile-time DI; Android-idiomatic |
| Background work | Foreground Service | Required for native worker lifetime |
| IPC to native | JNI (Rust `jni` crate) | Direct; no serialisation overhead |
| Native runtime | Rust `cdylib` via NDK | Cross-platform core; same code as desktop |

### 21.3 JNI Bridge

```rust
// lib.rs - Native library entry point
use jni::JNIEnv;
use jni::objects::{JClass, JString};
use jni::sys::jstring;

#[no_mangle]
pub extern "system" fn Java_com_romainlabs_tetramesh_TetraMeshBridge_initialize(
    mut env: JNIEnv,
    _class: JClass,
    config_json: JString,
) -> jstring {
    let config: String = env.get_string(&config_json).unwrap().into();
    let result = tetramesh_runtime::initialize(&config);
    let response = serde_json::to_string(&result).unwrap();
    env.new_string(response).unwrap().into_raw()
}

#[no_mangle]
pub extern "system" fn Java_com_romainlabs_tetramesh_TetraMeshBridge_submitJob(
    mut env: JNIEnv,
    _class: JClass,
    job_json: JString,
) -> jstring {
    let job: String = env.get_string(&job_json).unwrap().into();
    let result = tetramesh_runtime::submit_job(&job);
    let response = serde_json::to_string(&result).unwrap();
    env.new_string(response).unwrap().into_raw()
}
```

Kotlin side:

```kotlin
object TetraMeshBridge {
    init { System.loadLibrary("tetramesh") }

    external fun initialize(configJson: String): String
    external fun submitJob(jobJson: String): String
    external fun cancelJob(jobId: String): String
    external fun getStatus(): String
    external fun shutdown(): String
}
```

### 21.4 Foreground Service

```kotlin
@AndroidEntryPoint
class TetraMeshWorkerService : Service() {
    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val notification = buildNotification()
        startForeground(NOTIFICATION_ID, notification)

        // Initialise native runtime in background thread
        CoroutineScope(Dispatchers.IO).launch {
            TetraMeshBridge.initialize(configJson)
        }

        return START_STICKY
    }

    private fun buildNotification(): Notification {
        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setContentTitle("TetraMesh Worker")
            .setContentText("Ready to accept compute jobs")
            .setSmallIcon(R.drawable.ic_tetramesh)
            .setOngoing(true)
            .build()
    }
}
```

### 21.5 Android-Specific Constraints

- **Memory budget:** Native worker RSS < 128 MB idle. Foreground app + native worker combined RSS < 512 MB.
- **Battery impact:** < 5% battery drain per hour with active Wi-Fi compute (measured on Pixel 7, Android 15).
- **Thermal:** Suspend job acceptance when `thermal_state >= Throttling` (public API) or headroom < 0.3 (Shizuku).
- **Background execution:** Foreground service with ongoing notification ensures the process is not killed under memory pressure (Android priority: VISIBLE).
- **Doze mode:** High-priority FCM messages or foreground service exemption; TMP heartbeats maintain session.

---

## 22. Android Resource Protection

### 22.1 Purpose

Android devices have constrained resources (battery, thermals, memory) compared to desktop platforms. The Resource Protection system ensures TetraMesh never degrades the user's primary device experience.

### 22.2 Protection Guards

```rust
struct AndroidResourceGuards {
    battery_floor_pct: u8,              // Default: 15% — suspend below
    battery_saver_mode: bool,           // True when Android battery saver active
    thermal_suspend_threshold: f32,     // Default: 0.3 (headroom)
    thermal_critical_threshold: f32,    // Default: 0.1 — immediate abort
    memory_pressure_threshold: f32,     // Default: 0.85 (85% used)
    max_concurrent_local_jobs: usize,   // Default: 2
    max_network_connections: usize,     // Default: 4
}
```

### 22.3 Guard Behaviours

| Condition | Action |
|-----------|--------|
| Battery < 15% | Reject all incoming jobs. Cancel all queued jobs. Notify coordinator: `JOB_REJECT { reason: LOW_BATTERY }`. |
| Battery saver active | Deprioritise remote jobs. Continue local jobs. |
| Thermal headroom < 0.3 | Reject CPU-bound jobs. Accept lightweight jobs (checksum, compression). |
| Thermal headroom < 0.1 | Abort all running jobs. Transition to RECOVERY. Notify coordinator. |
| Memory > 85% | Reject jobs exceeding remaining budget. Evict least-recently-used cached results. |
| Memory > 95% | Abort all running jobs. GC native arena (TetraKernel). Transition to RECOVERY. |

### 22.4 Android Lifecycle Integration

```kotlin
class ResourceProtectionManager(private val context: Context) {
    private val batteryManager = context.getSystemService<BatteryManager>()!!
    private val powerManager = context.getSystemService<PowerManager>()!!
    private val activityManager = context.getSystemService<ActivityManager>()!!

    fun evaluate(): ResourceVerdict {
        val batteryPct = batteryManager.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY)
        val isSaverMode = powerManager.isPowerSaveMode
        val memInfo = ActivityManager.MemoryInfo().also { activityManager.getMemoryInfo(it) }
        val memUsedRatio = (memInfo.totalMem - memInfo.availMem).toFloat() / memInfo.totalMem

        return when {
            batteryPct < 15 -> ResourceVerdict::Suspend("Battery below 15%")
            memUsedRatio > 0.95 -> ResourceVerdict::Suspend("Memory critical")
            isSaverMode -> ResourceVerdict::Degraded("Battery saver active")
            else -> ResourceVerdict::Healthy
        }
    }
}
```

### 22.5 User Override

Advanced users can override battery and memory thresholds via the Permission Centre:

```
Settings → Resource Protection → Battery Floor: [ 15% ▼ ]
                              → Memory Ceiling:  [ 85% ▼ ]
                              → Thermal Limit:   [ Standard ▼ | Relaxed | Disabled ]
```

Overrides are logged in the audit trail with timestamps. The user must acknowledge a warning dialog before disabling any protection.

### 22.6 Resource Protection for Coordinator Mode

When the Android device acts as Coordinator (instead of Worker), resource protections are relaxed:
- Battery floor: 5% (still enforce; UI is visible, user can act).
- Thermal limits still apply (UI does not contribute significant CPU).
- Memory limits still apply (Coordinator state may grow with many workers).

---

## 23. TetraKernel Integration

### 23.1 Purpose

TetraKernel is an optional, compiled C library (`libtetrakernel.so` / `tetrakernel.dll`) that accelerates specific operations through:
- Phase-scoped memory arenas with arena-level deallocation
- Zero-copy ring buffers for inter-thread data transfer
- Deterministic memoisation caches (LRU, 256-entry hash)
- Write-behind coalescing for batch output
- AVX2-accelerated batch operations (vector arithmetic, matrix multiply)

TetraKernel is verified at 150 passing unit tests. The ABI is stable and versioned.

### 23.2 Loading Strategy

```rust
struct TetraKernelLoader {
    library: Option<libloading::Library>,
    capi: Option<TetraKernelCapi>,
    version: Option<SemVer>,
    features: FeatureFlags,
}

bitflags! {
    struct FeatureFlags: u8 {
        const ARENA       = 0x01;
        const RING_BUFFER = 0x02;
        const MEMO_CACHE  = 0x04;
        const BATCH_OPS   = 0x08;
        const AVX2        = 0x10;
    }
}
```

Loading sequence:
1. Look for `libtetrakernel.so` in: `/data/local/tmp/` (Android), `$HOME/.tetramesh/` (Linux), or `%APPDATA%\TetraMesh\` (Windows).
2. If found, dynamically load via `libloading`.
3. Verify version against expected `TETRAKERNEL_VERSION` constant.
4. Probe features: `tk_has_avx2()`, arena init, ring buffer test.
5. If all checks pass: `TetraKernelMode::Accelerated(features)`.
6. If not found or checks fail: `TetraKernelMode::Software` (pure Rust fallback).

### 23.3 C API Binding

```rust
// Rust FFI bindings (generated from tetrakernel.h)
extern "C" {
    fn tk_arena_create(capacity: u64) -> *mut TkArena;
    fn tk_arena_alloc(arena: *mut TkArena, size: u64) -> *mut c_void;
    fn tk_arena_reset(arena: *mut TkArena);
    fn tk_arena_destroy(arena: *mut TkArena);
    fn tk_arena_stats(arena: *const TkArena) -> TkArenaStats;

    fn tk_ring_create(name: *const c_char, capacity: u64) -> *mut TkRing;
    fn tk_ring_write(ring: *mut TkRing, data: *const u8, len: u64, timeout_ms: u32) -> i32;
    fn tk_ring_read(ring: *mut TkRing, buf: *mut u8, capacity: u64, timeout_ms: u32) -> i64;
    fn tk_ring_destroy(ring: *mut TkRing);

    fn tk_memo_create(entry_count: u32) -> *mut TkMemoCache;
    fn tk_memo_get(cache: *const TkMemoCache, key: u64) -> *const TkMemoEntry;
    fn tk_memo_put(cache: *mut TkMemoCache, key: u64, data: *const u8, len: u64);
    fn tk_memo_invalidate(cache: *mut TkMemoCache, key: u64);
    fn tk_memo_destroy(cache: *mut TkMemoCache);

    fn tk_batch_vec_add(a: *const f64, b: *const f64, out: *mut f64, count: u64) -> i32;
    fn tk_batch_vec_mul(a: *const f64, b: *const f64, out: *mut f64, count: u64) -> i32;
    fn tk_batch_mat_mul(a: *const f64, b: *const f64, out: *mut f64, m: u32, n: u32, k: u32) -> i32;
    fn tk_has_avx2() -> i32;

    fn tk_disabled() -> i32;
}
```

### 23.4 Safe Rust Wrapper

```rust
pub struct TetraKernel {
    arena: Option<TkArenaHandle>,
    ring: Option<TkRingHandle>,
    memo: Option<TkMemoHandle>,
    batch: Option<TkBatchHandle>,
}

impl TetraKernel {
    pub fn load() -> Result<Self, TkLoadError> { /* ... */ }

    pub fn arena_alloc(&self, size: u64) -> Option<TkAllocation> {
        self.arena.as_ref().map(|a| a.alloc(size))
    }

    pub fn ring_transfer(&self, data: &[u8], timeout_ms: u32) -> Result<(), TkRingError> {
        self.ring.as_ref().ok_or(TkRingError::NotLoaded)?
            .write(data, timeout_ms)
    }

    pub fn memo_lookup(&self, key: u64) -> Option<&[u8]> {
        self.memo.as_ref()?.get(key)
    }

    pub fn batch_vec_add(&self, a: &[f64], b: &[f64]) -> Result<Vec<f64>, TkBatchError> {
        if !self.has_avx2() {
            return Err(TkBatchError::Avx2NotAvailable);
        }
        self.batch.as_ref().ok_or(TkBatchError::NotLoaded)?
            .vec_add(a, b)
    }
}
```

### 23.5 Fallback Strategy

Every TetraKernel-accelerated operation has a pure Rust fallback:

```rust
fn matrix_multiply(a: &[f64], b: &[f64], m: u32, n: u32, k: u32) -> Vec<f64> {
    if let Ok(result) = TETRAKERNEL.batch_mat_mul(a, b, m, n, k) {
        metrics.increment("tetrakernel.matmul.accelerated");
        return result;
    }
    metrics.increment("tetrakernel.matmul.software");
    software_matrix_multiply(a, b, m, n, k)
}
```

The fallback path is always available. TetraKernel is a performance optimisation, not a dependency.

### 23.6 Kill-Switch

```rust
pub fn is_tetrakernel_disabled() -> bool {
    std::env::var("TK_DISABLE")
        .map(|v| v == "1")
        .unwrap_or(false)
}

pub fn load_tetrakernel() -> TetraKernelMode {
    if is_tetrakernel_disabled() {
        log::info!("TetraKernel disabled by TK_DISABLE=1");
        return TetraKernelMode::Software;
    }
    // ... proceed with load ...
}
```

### 23.7 Installed-Library Discovery and Dashboard Status (Revision 2.16)

TetraKernel's installed layout places `libtetrakernel.so` in
`~/.local/lib/libtetrakernel.so` and its daemon configuration in
`~/.local/etc/tetrakernel/env.conf` (including `TK_LIB_PATH`, `TK_ENABLE`,
`TK_DISABLE`, and subsystem toggles). TetraMesh's runtime discovery order was
extended to match that real deployment:

1. `TETRAMESH_TETRAKERNEL_PATH` (TetraMesh-specific override)
2. `TK_LIB_PATH` (TetraKernel `env.conf` library path)
3. `~/.tetramesh/libtetrakernel.so`
4. `~/.local/lib/libtetrakernel.so`
5. `~/.local/share/tetramesh/libtetrakernel.so`
6. `/data/local/tmp/libtetrakernel.so`
7. `libtetrakernel.so` (current working directory)

The loaded library path is retained by `TetraKernel::library_path()`. The
dashboard model exposes a `tetrakernel` status object
(`available`, `version`, `library_path`, `features`, `kill_switch_active`)
rendered by both the React dashboard types and the local launcher UI. The ABI
layout is verified against the read-only public header
(`tetrakernel.h`) by a runtime size/offset test (telemetry structs 40/40/40
bytes, snapshot 128 bytes, ring header 248 bytes).

---



## 24. Windows Desktop

### 24.1 Architecture

```mermaid
graph TB
    subgraph "Tauri Shell"
        WEBVIEW[WebView2 - PhaseLink Dashboard]
        TAURI_CORE[Tauri Core - Rust]
    end
    subgraph "TetraMesh Backend"
        TM_RT[TetraMesh Runtime - Rust]
        TK_WIN[TetraKernel - tetrakernel.dll]
    end
    subgraph "System"
        USB_W[ADB / USB]
        WIFI_W[Wi-Fi / Ethernet]
    end
    WEBVIEW --> TAURI_CORE
    TAURI_CORE --> TM_RT
    TM_RT --> TK_WIN
    TM_RT --> USB_W
    TM_RT --> WIFI_W
```

### 24.2 Technology Stack

| Component | Technology | Notes |
|-----------|-----------|-------|
| Shell | Tauri 2.x | Lightweight; Rust backend + web frontend |
| Frontend | React + TypeScript + D3.js | PhaseLink Dashboard rendering |
| Backend | Rust (same binary as TetraMesh runtime) | Co-located; no IPC overhead |
| WebView | WebView2 (Edge Chromium) | System component; always available on Win10+ |
| USB | ADB bundled | ADB binary shipped in app resources |
| Installer | WiX Toolset (MSI) | Standard Windows installer |

### 24.3 Tauri Command Interface

```rust
#[tauri::command]
fn initialize_tetramesh(config: String) -> Result<String, String> {
    let cfg: TetraMeshConfig = serde_json::from_str(&config)
        .map_err(|e| e.to_string())?;
    tetramesh_runtime::initialize(&cfg)
        .map(|r| serde_json::to_string(&r).unwrap())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn submit_job(job_json: String) -> Result<String, String> {
    tetramesh_runtime::submit_job(&job_json)
        .map(|r| serde_json::to_string(&r).unwrap())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_dashboard_state() -> Result<String, String> {
    let state = tetramesh_runtime::get_dashboard_state();
    serde_json::to_string(&state).map_err(|e| e.to_string())
}
```

### 24.4 Windows-Specific Considerations

- **ADB path:** Look for `adb.exe` in `%LOCALAPPDATA%\TetraMesh\platform-tools\`. Bundle with app or auto-download on first launch.
- **Firewall:** Add a Windows Firewall rule during installation for the TMP port (user-prompted).
- **USB driver:** ADB requires the standard Google USB driver for device detection. Windows may need driver installation for some Android devices.
- **WebView2:** Bundled with Windows 10 (version 1809+) and Windows 11. App installer checks for WebView2; auto-downloads evergreen bootstrapper if missing.
- **Build target:** `x86_64-pc-windows-msvc` for Rust code.
- **Installer:** MSI package signed with a code-signing certificate (required for distribution).

### 24.5 Directory Layout

```
C:\Users\<user>\AppData\Local\TetraMesh\
├── config.toml
├── certificates\
│   ├── device_<id>.pem
│   └── trusted_peers\
├── platform-tools\
│   └── adb.exe
├── tetrakernel.dll          (optional)
├── logs\
│   └── tetramesh_<date>.log
└── cache\
    └── capabilities_cache.json
```

---

## 25. Linux Desktop

### 25.1 Architecture

Same as Windows (Section 24.1) with platform-specific substitutions:
- WebView: `webkit2gtk` (system package)
- USB: ADB from system package or bundled
- Installer: AppImage / Flatpak / `.deb`

### 25.2 Technology Stack

| Component | Technology | Notes |
|-----------|-----------|-------|
| Shell | Tauri 2.x | Same as Windows |
| Frontend | React + TypeScript + D3.js | Same codebase as Windows |
| Backend | Rust | Same crate as Windows |
| WebView | webkit2gtk-4.1 | System dependency |
| USB | ADB | `android-tools-adb` package or bundled |
| Installer | AppImage (primary), Flatpak, .deb | Multi-format distribution |

### 25.3 Linux-Specific Considerations

- **webkit2gtk:** Must be installed as a system dependency. Tauri setup guide covers this. The `.deb` package declares the dependency.
- **ADB path:** Look for `adb` on `$PATH` first; fall back to `$HOME/.local/share/tetramesh/platform-tools/adb`.
- **Firewall:** No automatic firewall rule. User must allow the TMP port if using a firewall (documented in setup guide).
- **USB permissions:** User must have appropriate udev rules for Android device access (documented in setup guide; known issue with `adb devices` showing "no permissions").
- **Build target:** `x86_64-unknown-linux-gnu` for Rust code.
- **Runtime dependencies:** `libwebkit2gtk-4.1`, `libgtk-3`, `libayatana-appindicator3`, `librsvg`, `libssl3`, `libsoup-3.0`.

### 25.4 Directory Layout

```
$HOME/.local/share/tetramesh/
├── config.toml
├── certificates/
├── platform-tools/
│   └── adb
├── libtetrakernel.so          (optional)
├── logs/
└── cache/

$HOME/.config/tetramesh/
└── settings.json
```

### 25.5 Desktop Feature Parity

| Feature | Windows | Linux |
|---------|---------|-------|
| Full TetraMesh runtime | ✅ | ✅ |
| PhaseLink Dashboard | ✅ (WebView2) | ✅ (webkit2gtk) |
| USB transport | ✅ (ADB) | ✅ (ADB) |
| Wi-Fi transport | ✅ | ✅ |
| TetraKernel | ✅ (.dll) | ✅ (.so) |
| Tray icon | ✅ | ✅ |
| Auto-start | ✅ (registry) | ✅ (autostart .desktop) |
| Shizuku | N/A | N/A |
| Consumer USB | — (future) | — (future) |

### 25.6 Local Launcher and Desktop Integration (Revision 2.16)

When the Tauri/WebKit toolchain or npm dependencies are unavailable on a host,
TetraMesh still provides a working desktop entry point through the pure-Rust
`tetramesh-launcher` binary (`crates/tetramesh-desktop/src/launcher.rs`). It:

- binds **127.0.0.1 only** and requires a random per-launch token for every
  request (`?token=` or `X-Tetramesh-Token`, compared in constant time);
- serves an embedded PhaseLink dashboard (`launcher_ui.html`) covering session
  metrics, TetraKernel status, phase trail, resource monitor, workload
  submission/queue/history, pairing/connect/revoke, topology, adaptive
  transport, and recovery history;
- drives the same pure-Rust backend commands as the Tauri shell
  (`initialize_tetramesh`, `submit_job`, `get_dashboard_state`, pairing,
  connect, revoke, cancel);
- loads TetraKernel via the optional dynamic loader and reports availability,
  version, library path, features, and kill-switch state;
- supports `--print-kernel` for a terminal status view and `--no-browser`,
  `--port`, `--device-id`, and `--device-name` options.

**User-level installation (no root/sudo):** `scripts/install_desktop_integration.sh`
builds the release launcher, installs it under `~/.local/lib/tetramesh/`, writes
a wrapper at `~/.local/bin/tetramesh` that sources
`~/.local/etc/tetrakernel/env.conf` when present and exports
`TETRAMESH_TETRAKERNEL_PATH`, installs the TetraMesh × TetraKernel icon
(generated by `scripts/generate_tetramesh_icon.py`) under
`~/.local/share/icons/` and hicolor theme sizes, and writes desktop entries to
`~/Desktop/TetraMesh.desktop` and `~/.local/share/applications/tetramesh.desktop`.
The Tauri shell remains the primary packaging path when its toolchain is
available; the launcher is a safe, honest fallback with the same backend.

### 25.7 PyQt6 TetraKernel Dashboard Integration (Revision 2.17)

The installed TetraKernel PyQt6 tray/dashboard (`~/.local/bin/tkd`, user-level
autostart `~/.config/autostart/tkd.desktop`) is integrated with TetraMesh via
`scripts/integrate_tkd_tetramesh.py` (pre-patch backup:
`~/.local/bin/tkd.backup-pre-tetramesh`). The integration:

- adds a `TetraMeshClient` that manages the local launcher subprocess
  (`~/.local/bin/tetramesh --no-browser`), parses the token-gated loopback URL,
  and uses the same `/api/state`, `/api/health`, and `/api/submit` endpoints;
- adds a **TETRAMESH × TETRAKERNEL PHASELINK** panel to the PyQt6 dashboard
  showing live phase, worker, job completion/failure, measured average speedup,
  and TetraKernel version/features/kill-switch status, with operation selector,
  input payload, execution mode, **SUBMIT JOB**, and **OPEN PHASELINK**;
- adds a tray menu action **🧩 TetraMesh PhaseLink Dashboard**;
- overlays cyan connected mesh nodes on the TetraKernel claw-T tray/window icon;
- updates the dashboard/window title to `TetraKernel × TetraMesh Elite Dashboard`
  and terminates the owned launcher process on daemon quit.

The integration is user-level (no sudo required) and preserves the original
TetraKernel script as a backup; the TetraKernel source repository is not
modified.

### 25.8 TetraMesh Android APK, QR Pairing and Autopilot (Revision 2.18)

The TetraMesh Android app (application id `com.romainlabs.tetramesh`, label
`TetraMesh`, version 0.2.0) now bundles both native libraries:

- `libtetramesh.so` — Rust worker runtime, JNI bridge, mutual-TLS TMP listener.
- `libtetrakernel.so` — TetraKernel ARM64 library (copied read-only from the
  existing TetraKernel build output) plus `io.tetrakernel.NativeBridge`.

**Pairing and auto-connect (both desktop and Android):**
- On service start the Android worker automatically starts the TLS/TMP listener
  on `0.0.0.0:15555` (fallback ephemeral), detects the Wi-Fi IP, and builds the
  pairing payload (device id, certificate DER, fingerprint, endpoint).
- Android dashboard shows a **My Pairing QR** (ZXing core), endpoint, pairing
  key/fingerprint, USB prompt, and Wi-Fi/Bluetooth setup status; it can scan the
  desktop QR with the camera (`zxing-android-embedded`, CAMERA permission
  explicitly approved) or paste a pairing key/QR payload.
- Desktop launcher serves QR/pairing endpoints (`/api/pairing`, `/api/pair_connect`,
  `/api/usb_devices`, `/api/usb_connect`) and the embedded PhaseLink UI renders
  the desktop QR (vendored `qrcode.js`), scans QR via browser camera (vendored
  `jsQR.js`), and supports IP + key manual pairing.
- USB auto-connect uses ADB device detection and `adb forward tcp:15555
  tcp:15555`; accepting the Android USB prompt sets up Wi-Fi/Bluetooth and
  starts BLE advertising/scanning (BLE data transport remains a separate
  milestone; status is reported honestly).
- PyQt6 TetraKernel dashboard adds **Show My QR**, **Pair & Connect** (QR/key +
  optional IP), and **USB Auto-Connect** controls.

**TetraKernel autopilot / boost:**
- Worker service applies TetraKernel warmup automatically (arena/ring/memo
  probe) and reports kernel version/features/kill-switch.
- Dashboard exposes boost enable/autopilot switches, **Boost now**, and an
  advanced target-app selector (launchable apps via `<queries>` intent) that
  launches/boosts chosen app profiles.
- Honest boundary: cross-process code injection is not performed; autopilot
  applies TetraKernel warmup and allowlisted AI preprocessing/offload profiles
  (no arbitrary code execution, no model inference; Section 9.6 preserved).

**Verification:** debug APK built with Gradle 8.10.2/AGP 8.7.3/JDK 17/SDK 34/
NDK 26.1, signed v2, sideloaded to the connected Samsung device; worker service
running, listener on port 15555, permissions (CAMERA, POST_NOTIFICATIONS,
BLUETOOTH_SCAN/CONNECT/ADVERTISE, Shizuku API_V23) granted via ADB; desktop
launcher smoke test returned QR payload, kernel 0.1.0, and detected the USB ADB
serial.

### 25.9 USB Auto-Connect, Connected-Device Banner, QR Reliability, Laptop Boost and Benchmarks (Revision 2.20)

Revision 2.20 hardens the bidirectional pairing/boost experience while keeping
the allowlist, explicit-consent and loopback-token security boundaries:

- **Reliable QR rendering/scanning:** pairing QRs use error-correction level L
  with a full 4-module quiet zone and larger displays (desktop 420 px, PyQt
  360 px, Android 300 dp); Android uses ZXing core (`MARGIN=4`, size 1024) and
  `zxing-android-embedded` QR-only capture, while the desktop dashboard uses
  vendored `qrcode.js` (`margin=16` px = 4 modules at `cellSize=4`) and
  `jsQR.js` with 1280×720 camera capture. Both desktop and phone QRs were
  decoded by the ZXing core reader in verification.
- **Automatic USB pairing/connection:** the desktop launcher polls ADB devices
  every 2 s, starts the Android app if needed, creates `adb reverse
  tcp:15557 → launcher_port` plus `adb forward tcp:15555/15556`, fetches the
  phone pairing payload from `127.0.0.1:15556/pairing`, pins it, and connects
  the TMP worker over USB with a bounded timeout. The phone polls
  `127.0.0.1:15557/api/pairing_public` using a raw loopback HTTP/1.0 socket
  (avoids cleartext/OkHttp policy and keep-alive issues; a scoped
  `network_security_config` also permits loopback only), re-pins whenever the
  desktop certificate fingerprint changes, and marks the peer connected.
- **Connected device banner + rename:** both apps show a prominent
  **Connected to `<device name>`** banner with transport/device id and a
  rename control. Rename is local display state (`/api/rename_device` on
  desktop, persisted `tetramesh_peer` alias on Android) and never changes
  certificates or trust.
- **Mega boost UI:** the Android Boost card provides Select all applications
  (all launchable apps), Clear, Select all process/workload profiles, per-app
  Boost launch, Boost enabled, Autopilot (auto-boost, honoured by the periodic
  worker loop), and honest disclosure that cross-process injection requires
  root/Shizuku and is not performed. Process/workload profiles cover the
  worker process plus allowlisted AI/Ollama, terminal/VSCode and browser/media
  profiles; accessible running processes are shown for transparency.
- **Before/after benchmarks:** phone `BoostManager.runBenchmark` measures
  deterministic TetraKernel arena operations (8,192 ops, best of five, JNI
  warmup) before and after boost and displays before/after ms and speedup.
  Desktop `/api/boost` runs fixed TetraKernel warmup (arena phase 42 + ring)
  and a 1 MiB `batch_xor_transform` before/after benchmark; both desktop
  dashboard and PyQt panel expose a **Boost desktop + benchmark** action.
- **Phone boosts laptop:** desktop `/api/pairing_public` returns the public
  pairing QR plus a per-launch, scoped `control_token`. Over the ADB reverse
  tunnel the phone posts to `/api/peer_boost` with
  `X-Tetramesh-Peer-Token`; the endpoint accepts only that token and runs the
  fixed allowlisted TetraKernel warmup/benchmark (no arbitrary commands, no
  remote code execution). The phone UI shows **Boost Connected Laptop** when
  the USB control tunnel is ready and reports the laptop benchmark result.
- **Verification:** real device tests confirmed automatic USB pairing and
  `workers_connected=1` with USB transport, connected banner and rename on
  both sides, phone-initiated laptop boost, before/after benchmarks, Select all
  (143 apps) and profile selection, and remote `RemoteOnly` job execution with
  checksum verification; `cargo test --workspace` (all green) and clippy clean
  for TetraMesh crates; debug APK rebuilt. The phone later disconnected from
  USB during the session, so on-device verification of the final APK after the
  last UI reorder awaits reconnection.

### 25.10 Multi-Endpoint Ollama Request Routing (Revision 2.21)

The desktop coordinator includes an isolated, additive Ollama-compatible HTTP
router (`crates/tetramesh-desktop/src/ollama_router.rs`) for distributing
**complete** inference requests across multiple endpoints (for example local
Ollama plus Ollama/llama.cpp endpoints on other PCs). It does not shard a
model, split one inference computation, accelerate inference kernels, modify
the system Ollama service/model files, modify TetraKernel, or enable Android
inference; those remain outside the current protocol and approval boundary.

- **Endpoint registry:** `TETRAMESH_OLLAMA_ENDPOINTS` accepts comma-separated
  `name=url` or `url` entries (falling back to `TETRAMESH_OLLAMA_ENDPOINT` or
  `http://127.0.0.1:11434` as `local`); duplicate URLs are ignored.
- **Health/RTT:** `GET /api/tags` probes measure health and round-trip time,
  cached for `TETRAMESH_OLLAMA_PROBE_TTL_MS` (default 10 s). Routing strategies
  are `latency` (default), `round_robin`, and `ordered`.
- **Bounded queueing and failover:** each endpoint enforces
  `TETRAMESH_OLLAMA_MAX_CONCURRENCY` (default 1) with a bounded condvar queue
  (`TETRAMESH_OLLAMA_QUEUE_TIMEOUT_SECS`, default 30 s). Idle healthy endpoints
  are preferred; each endpoint is attempted at most once per request with a
  bounded connect/attempt timeout; failed endpoints are marked unhealthy and
  the next candidate is tried.
- **Honest accounting:** per-endpoint attempts/successes/failures, cumulative
  `eval_tokens` and `eval_duration_ms` come only from real attempts and Ollama
  response metadata; `measured_tokens_per_sec` stays `null` until positive
  measured samples exist.
- **Launcher API/UI:** token-gated `GET /api/ollama/endpoints`,
  `POST /api/ollama/probe`, and `POST /api/ollama/generate` (response augmented
  with `tetramesh_route` metadata); the embedded Advanced panel shows endpoint
  health/RTT/measured tok/s with a **Probe endpoints** action.
- **Verification:** 10 router unit tests plus 4 existing adapter tests pass;
  live loopback smoke test with two mock endpoints returned
  `ROUTER_SMOKE_OK`; full workspace tests pass (see Section 45.10).

### 25.11 Desktop Remote Resource Monitoring and Optional Tray (Revision 2.22)

The desktop coordinator automatically monitors trusted Android workers without
any privileged system changes (details in Section 29.6):

- **Automatic discovery/telemetry:** after the existing pairing/TLS/TMP
  handshake and capability exchange, connect sends `ResourceRequest` and stores
  the measured `ResourceResponse`; the launcher's 2-second background loop and
  the Tauri `telemetry_poll_loop` continue bounded updates (skipped for busy
  channels and paused sharing). No new pairing trust path is added.
- **Honest dashboard model:** `RemoteResourceSnapshot` now carries device name,
  transport, online/worker status, architecture, reported logical CPUs,
  aggregate/per-core CPU utilisation, total/available memory and utilisation,
  current/completed jobs, worker execution time, RTT, measured throughput,
  temperature (or `Unavailable`), battery/thermal state, and reliability.
  `ClusterSummary` separates local logical CPUs, remote logical CPUs, total
  reported cluster resources, connected devices, available worker capacity,
  and active distributed jobs. Offline workers stay visible as offline cards
  with active CPU graphs removed and historical counters preserved.
- **UI:** the embedded launcher Simple Mode and React dashboard add the
  **TETRAMESH REMOTE RESOURCES** panel with LOCAL RESOURCES / REMOTE RESOURCES /
  CLUSTER SUMMARY; Advanced Resource Monitor shows the same fields. Existing
  Simple Mode controls and panels remain.
- **Optional tray:** `TrayStatus`/`TrayMenu::from_status` models sharing
  enabled/paused, connected worker count, active remote jobs, connection status,
  and Open/Pause Sharing/Resume Sharing actions. It is a pure-Rust model with no
  new dependencies and does not create or interfere with other tray apps;
  front-ends without OS tray support (browser launcher) ignore it.
- **Verification:** see Section 45.11; physical SM-S901W on-device telemetry
  remains pending until the device is reconnected.

### 25.12 Distributed Execution Verification, Combined Benchmark and Dashboard Visibility (Revision 2.23)

Physical validation on the connected Samsung SM-S901W (`R3CT30DW0YE`,
Android 16, arm64-v8a) confirmed the complete coordinator → scheduler →
mutual-TLS/TMP transport → Android worker → result verification path:

- **Real execution, not simulation:** `matrix_mul` jobs dispatched over USB
  ADB-forwarded mutual TLS completed on the Android worker; the coordinator
  verified worker checksums and deterministic local equivalence. The worker's
  reported completed/execution counters and the coordinator history agreed.
- **Combined local+remote execution:** `crates/tetramesh-desktop/src/combined.rs`
  splits `matrix_mul` by output rows (top half local, bottom half remote,
  concurrently) and assembles the full output. The coordinator uses the
  existing scheduler to select/account the remote worker and the existing
  mutual-TLS `dispatch_remote_job` interface; both half checksums and the
  assembled result are verified bit-for-bit against a full local reference.
- **Benchmark API/UI:** `DesktopApp::run_benchmark(matrix_size, runs)` measures
  local, remote, and combined modes with fresh deterministic per-run seeds
  (avoiding content-addressed memo-cache hits), computes medians and speedups,
  separates worker execution from dispatch/transfer/verification overhead, and
  stores a `BenchmarkReport` in dashboard state. Launcher endpoints
  `POST /api/benchmark`, `GET /api/benchmark`, and `POST /api/submit_combined`
  expose it; Simple Mode and the React mirror show active/completed/failed
  jobs, local/remote/distributed execution medians, speedups, overheads,
  worker connection/resource state, checksum/match status, and timestamp.
  Unmeasured values render as `Not measured` / `Unknown`; no synthetic values.
- **Measured physical result (3-run median, 512×512, USB, final APK):** local
  44.97 ms, remote wall 342.00 ms (worker exec 44.00 ms, dispatch/transfer
  overhead 298.00 ms), combined 241.51 ms (local half 28.88 ms, remote half
  240.13 ms, worker exec 37.00 ms, verification 2.48 ms), speedup remote
  0.131×, combined 0.186×, remote checksum verified and combined output matched
  local bit-for-bit. These are honest measurements: USB/TMP transfer + remote
  execution overhead dominated, so no acceleration is claimed (Section 38.8).
  Host load varied between validation sessions; an earlier run measured
  178.32/781.00/461.17 ms, so absolute values are session-specific.
- **Failure/recovery verification:** host real-TLS/mock E2E tests plus physical
  force-stop/reconnect verified worker offline state, scheduler deregistration,
  active graph removal, cluster total update, historical counter preservation,
  explicit job failure, bounded telemetry timeout, thermal-capacity removal,
  and automatic reconnection. See Sections 29.7 and 45.12.

---

## 26. Premium PhaseLink Dashboard

### 26.1 Purpose

The PhaseLink Dashboard is the primary user interface for TetraMesh. It provides real-time visualisation of all system state: connected devices, phase lifecycle, job queue, resource utilisation, transport health, and Shizuku telemetry (when available).

### 26.2 Design Principles

1. **Never fabricate activity.** Every visual element is backed by measured data. "Unknown" or "waiting for data" states are explicitly displayed.
2. **Never present estimates as measurements.** Estimated job duration and measured duration are visually distinct (dashed border vs solid bar).
3. **All resources are visualised as hex-enumerated capacities.** Slots show as `0/0`, `2/4`, `8/16` — never as aggregate percentages that hide fragmentation.
4. **Phase trail is always visible.** The current phase and recent transitions are shown in a persistent header.
5. **PII is never displayed.** Device IDs are truncated (e.g., `a1b2...x9`). IP addresses shown only if the user enables "Show network details."

### 26.3 Layout

```
┌──────────────────────────────────────────────────────────┐
│  TetraMesh PhaseLink                           [Settings] │
│  Phase: REMOTE_EXECUTION  │ Session: active  │ Device: C  │
├──────────────────────────────────────────────────────────┤
│  ┌─────────────────────┐  ┌────────────────────────────┐ │
│  │ Phase Explorer      │  │ Resource Monitor           │ │
│  │ (26)                │  │ (28)                       │ │
│  └─────────────────────┘  └────────────────────────────┘ │
│  ┌─────────────────────┐  ┌────────────────────────────┐ │
│  │ Workload Control    │  │ Connection Control         │ │
│  │ (29)                │  │ (30)                       │ │
│  └─────────────────────┘  └────────────────────────────┘ │
│  ┌──────────────────────────────────────────────────────┐ │
│  │ Adaptive Transport Manager (31)                      │ │
│  └──────────────────────────────────────────────────────┘ │
│  ┌──────────────────────────────────────────────────────┐ │
│  │ Main Dashboard (26) — Job history, session stats     │ │
│  └──────────────────────────────────────────────────────┘ │
└──────────────────────────────────────────────────────────┘
```

### 26.4 Technology Implementation

**Desktop (Tauri):**
```typescript
// React component structure
<DashboardLayout>
  <PhaseTrail phases={currentPhase} history={phaseHistory} />
  <GridLayout>
    <PhaseExplorerPanel />
    <ResourceMonitorPanel />
    <WorkloadControlPanel />
    <ConnectionControlPanel />
  </GridLayout>
  <AdaptiveTransportPanel />
  <MainDashboardPanel />
</DashboardLayout>
```

Data flows from the Tauri backend via `invoke()` commands:
```typescript
const dashboardState = await invoke<DashboardState>('get_dashboard_state');
// Polled at 2Hz for resource monitor; 10Hz for phase transitions
```

**Android (Jetpack Compose):**
```kotlin
@Composable
fun PhaseLinkDashboard(viewModel: DashboardViewModel = hiltViewModel()) {
    val state by viewModel.dashboardState.collectAsState()
    Scaffold(
        topBar = { PhaseTrail(state.currentPhase, state.phaseHistory) }
    ) {
        LazyColumn {
            item { PhaseExplorerCard(state.phase) }
            item { ResourceMonitorCard(state.resources) }
            item { WorkloadControlCard(state.jobs) }
            item { ConnectionControlCard(state.connections) }
            item { AdaptiveTransportCard(state.transport) }
            item { MainDashboardCard(state.stats) }
        }
    }
}
```

---

## 27. Main Dashboard

### 27.1 Contents

The Main Dashboard aggregates summary information:

- **Session Overview:** Device role (Coordinator/Worker/Both), session duration, total jobs processed, total data transferred.
- **Job History Table:** Last 50 jobs with columns: Job ID (truncated), Operation, Status, Duration, Speedup, Worker.
- **Performance Graph:** Rolling 5-minute speedup chart (line graph).
- **Quick Actions:** "New Job," "Connect Device," "Disconnect All," "View Audit Log."

### 27.2 Session Stats

```rust
struct SessionStats {
    session_id: Uuid,
    session_duration: Duration,
    role: DeviceRole,
    total_jobs_submitted: u64,
    total_jobs_completed: u64,
    total_jobs_failed: u64,
    total_bytes_transferred: u64,
    total_cpu_time_local_ms: u64,
    total_cpu_time_remote_ms: u64,
    average_speedup: f64,
    peak_memory_usage_bytes: u64,
    worker_count: u32,
    workers_connected: u32,
}
```

### 27.3 Speedup Chart

```mermaid
%%{init: {'theme': 'base'}}%%
graph LR
    subgraph "Speedup over time"
        direction TB
        A[1.0x baseline] --> B[1.2x] --> C[1.5x] --> D[0.9x local faster] --> E[1.8x]
    end
```

The speedup chart is a real D3.js line graph updating every 5 seconds. Values > 1.0 are in green (remote beneficial); values < 1.0 are in amber (local faster). The 1.0 line is a dashed reference.

### 27.4 Job History Table

| Timestamp | Job ID | Operation | Status | Duration | Speedup | Worker |
|-----------|--------|-----------|--------|----------|---------|--------|
| 14:32:01 | a1b2... | matrix_mul | ✅ | 2.4s | 1.8x | pixel7 |
| 14:31:45 | c3d4... | sha256 | ✅ | 0.1s | 0.7x | local |
| 14:31:22 | e5f6... | zlib_compress | ❌ | — | — | pixel7 (timeout) |

Rows are clickable to show full job details: input size, output size, phase trail, retry history.

---

## 28. Phase Explorer

### 28.1 Purpose

The Phase Explorer visualises the current TetraMesh session's progress through the 10-phase lifecycle. It is a state machine diagram rendered live, with the active phase highlighted and transition history shown as a trail.

### 28.2 Visual Representation

```mermaid
stateDiagram-v2
    [*] --> IDLE: ●
    IDLE --> DISCOVERY: ▸ 14:30:01
    DISCOVERY --> AUTHENTICATION: ▸ 14:30:02
    AUTHENTICATION --> CAPABILITY_NEGOTIATION: ▸ 14:30:03
    CAPABILITY_NEGOTIATION --> WORKLOAD_PREPARATION: ▸ 14:30:04
    WORKLOAD_PREPARATION --> WORKLOAD_DISTRIBUTION: ▸ 14:30:05
    WORKLOAD_DISTRIBUTION --> REMOTE_EXECUTION: ▸ 14:30:06 ● ACTIVE
    REMOTE_EXECUTION --> RESULT_VERIFICATION
    RESULT_VERIFICATION --> COMPLETION
```

The live rendering uses D3.js force-directed graph on desktop; a Canvas-based custom composable on Android.

### 28.3 Phase Details Panel

Clicking on any phase in the explorer shows:
- **Phase ID and name**
- **Entry timestamp** (or "—" if not yet reached)
- **Duration** (time spent in this phase)
- **Transitions from this phase:** List of valid next phases
- **Phase-scoped data:** Count of fold handles active in this phase
- **Errors in this phase:** Any errors that occurred (with timestamps)

### 28.4 Transition Trail

```
IDLE → DISCOVERY (23ms) → AUTHENTICATION (1.2s) → CAPABILITY_NEGOTIATION (340ms)
→ WORKLOAD_PREPARATION (12ms) → WORKLOAD_DISTRIBUTION (45ms)
→ REMOTE_EXECUTION (active — 3.2s elapsed)
```

This trail is always visible in the dashboard header.

---

## 29. Resource Monitor

### 29.1 Purpose

The Resource Monitor displays live resource metrics for the local device and all connected remote devices. Every value is measured, not estimated.

### 29.2 Local Metrics

```rust
struct LocalResourceSnapshot {
    timestamp: Instant,
    cpu_usage_pct: f32,           // Process-level (local TetraMesh process)
    cpu_usage_system_pct: f32,    // System-wide
    memory_rss_bytes: u64,
    memory_available_bytes: u64,
    active_jobs: usize,
    queued_jobs: usize,
    network_rx_bytes_s: f64,
    network_tx_bytes_s: f64,
    uptime: Duration,
}
```

### 29.3 Remote Metrics

```rust
struct RemoteResourceSnapshot {
    device_id: DeviceId,
    timestamp: Instant,
    cpu_available_pct: f32,
    memory_available_bytes: u64,
    active_jobs: usize,
    battery_pct: u8,
    thermal_state: ThermalState,
    network_latency_ms: f64,
    network_throughput_bytes_s: f64,
    worker_reliability: f64,
}
```

### 29.4 Visualisation

- **CPU:** Horizontal bar (0-100%), segmented by: TetraMesh process (dark blue), other processes (light blue), idle (grey).
- **Memory:** Horizontal bar (used/total), with TetraMesh RSS shown as a distinct segment.
- **Jobs:** Numeric display: `Active: 2 / Queued: 5 / Completed: 142`.
- **Network:** Two line charts (5-minute window): TX rate (green), RX rate (blue).
- **Battery:** Battery icon + percentage + estimated runtime (only if battery-powered).
- **Thermal:** Coloured indicator: Green (normal), Yellow (warming), Orange (throttling), Red (critical).

### 29.5 Hex-Enumeration Rule

Resources are always displayed as slot grids, not aggregate percentages:

```
CPU Cores: [██][██][░░][░░]  2/4 cores available
Memory:    [████████░░░░░░░░]  4/8 GB available
Job Slots: [J1][J2][  ][  ]  2/4 slots used
```

This prevents the user from being misled about resource fragmentation.

### 29.6 Remote Resource Monitoring (Revision 2.22)

TetraMesh exposes honest, user-space remote resource monitoring when a trusted
Android worker connects. Remote Android logical CPUs are **not** local Linux
CPUs: the implementation does not modify the Linux kernel, `/proc/cpuinfo`, CPU
hotplug configuration, or attempt to make remote processors appear as local
scheduler-managed cores. Local CPU slots remain local-only; remote CPUs are
reported separately by the worker and clearly labelled as remote.

**Telemetry protocol (TMP Sections 14.3/14.4):** the existing
`ResourceRequest {}` / `ResourceResponse { metrics: ResourceMetrics }` exchange
is used over the mutually-authenticated TLS TMP channel. `ResourceMetrics`
carries optional fields, all with `#[serde(default)]` so older peers still
decode: `cpu_usage_pct`, `per_core_cpu_usage_pct`, `memory_total_bytes`,
`memory_available_bytes`, `memory_usage_pct`, `network_rx_bytes_s`,
`network_tx_bytes_s`, `battery_pct`, `thermal_state`, `temperature_c`,
`active_jobs`, `completed_jobs`, `failed_jobs`, and `execution_time_ms`.
Missing fields decode as `None`/empty and remain unknown; no telemetry value is
fabricated. The coordinator sanitises every response before display: non-finite
values are discarded, percentages are clamped to 0–100, per-core lists are
bounded to 256 entries, memory availability is reconciled against the reported
total (derived utilisation wins when both total and available are present),
rates must be finite and non-negative, battery is bounded to 0–100, and
temperatures must be finite within −40..150 °C.

**CPU utilisation calculation:** the Android worker samples `/proc/stat`
(no root, no Shizuku, no extra permission). Each CPU line sums the first eight
numeric fields (`user..steal`); idle is `idle + iowait`. Utilisation between two
samples is `(Δtotal − Δidle) / Δtotal × 100`, clamped to 0–100. The first sample
establishes a baseline and reports `None`; per-core utilisation is reported
only when per-core lines exist and the core count is unchanged between samples.
If `/proc/stat` is restricted, aggregate/per-core values stay `None`/empty and
the UI displays aggregate honestly (or `Unknown` when unavailable) rather than
inventing per-core readings. Memory comes from `/proc/meminfo` (`MemTotal`,
`MemAvailable`; utilisation = `(total − available) / total × 100`), network
rates from `/proc/net/dev` deltas, and temperature from a readable
`/sys/class/thermal/thermal_zone*/temp` sensor or the public Android
`ACTION_BATTERY_CHANGED` battery-temperature broadcast. Unavailable
temperature renders as `Unavailable`.

**Sampling interval and lifecycle:** after the capability exchange, connect
automatically requests an initial `ResourceResponse`. The desktop launcher and
Tauri shell then poll each connected worker on a bounded 2-second cadence
(`REMOTE_TELEMETRY_INTERVAL_MS = 2000`) with a 1.5-second per-request timeout.
Polling skips a worker whose TMP channel is busy with a job (avoiding racing the
job result) and skips all polling while sharing is paused to avoid unnecessary
radio/battery wakeups. On transport failure or explicit disconnect the worker
is marked `offline`, deregistered from the scheduler, active CPU graphs are
removed (`cpu_usage_pct`/`per_core_cpu_usage_pct` cleared), historical counters
and last memory/sample metadata are preserved, and cluster totals are
recomputed from online workers only. A trusted reconnect restores `online`
status and preserves historical completed-job/execution counters.

**UI integration:** the existing Simple Mode desktop interface (embedded
launcher UI and React mirror) adds a section named **TETRAMESH REMOTE
RESOURCES** with three clearly separated columns: **LOCAL RESOURCES** (local
logical CPUs, process/system CPU, local memory), **REMOTE RESOURCES** (per
device: connected name/id, transport, worker status, architecture, reported
logical CPU count, aggregate and per-core CPU utilisation, available/total
memory, memory utilisation, current remote jobs, completed jobs, worker
execution time, transport RTT, measured throughput, temperature when available,
battery/thermal state), and **CLUSTER SUMMARY** (local logical CPUs, connected
remote logical CPUs, total reported cluster resources, connected remote devices,
available worker capacity, active distributed jobs). Offline devices retain
their historical card without active utilisation graphs. Existing controls and
Simple Mode are preserved. The optional tray model (`tray.rs`) exposes sharing
enabled/paused, connected worker count, active remote jobs, connection status,
and Open/Pause/Resume quick actions without touching other tray applications.

**Security considerations:** telemetry is only requested over the existing
mutually-authenticated TLS 1.3 TMP session to a pinned trusted worker; no
pairing/trust check is bypassed and unknown/unpaired devices remain rejected.
Sampling uses unprivileged read-only sources, requests no new Android
permissions, and does not require root or Shizuku. Telemetry remains on the
local coordinator and is not forwarded to any cloud service; the launcher's
loopback-only bind and per-launch token are unchanged.

**Android limitations:** Android/SELinux may restrict `/proc/stat`,
`/proc/net/dev` or sysfs thermal zones on some devices/versions. The worker
reports missing values honestly (per-core unavailable, temperature
`Unavailable`, aggregate `Unknown` if unreadable) rather than fabricating data.
There is no per-app CPU breakdown or native Linux-style CPU hotplug visibility.

**Tests:** coordinator sanitisation/parsing/bounds tests in
`crates/tetramesh-desktop/src/remote_telemetry.rs`; Android procfs/memory/network/
temperature parser and sampler tests in
`crates/tetramesh-android/src/telemetry.rs`; real mutual-TLS end-to-end tests
cover trusted connection telemetry, unknown worker rejection, disconnection,
reconnection, missing/invalid bounds, multiple workers, sharing paused/resumed,
and worker disappearance during an active job. Host verification at Revision
2.22: `cargo test --workspace` — **271 passed, 0 failed**; Clippy clean for
TetraMesh crates; release workspace build passed; embedded UI DOM smoke passed.
Physical SM-S901W on-device telemetry verification remains pending because no
Android device was attached to ADB during this revision.

### 29.7 Android Restricted-Procfs Fallbacks and Physical Telemetry Validation (Revision 2.23)

Physical testing on Android 16 (SM-S901W, SDK 36) showed SELinux denies
`/proc/stat` and `/proc/net/dev` to untrusted apps (`cat: Permission denied`
under the app UID), while `/proc/meminfo`, `/sys/devices/system/cpu/online`,
`/sys/devices/system/cpu/cpu*/cpuidle/state*/time`, thermal sysfs, and the
public Android APIs remain readable. Honest permission-free fallbacks were
added without root/Shizuku/new permissions:

- **CPU aggregate/per-core:** when `/proc/stat` is unreadable, the worker reads
  cumulative per-CPU cpuidle idle microseconds from sysfs and computes
  `busy_pct = clamp(100 × (1 − Δidle_us / elapsed_us), 0, 100)` per core and
  the mean for aggregate. First sample is a baseline (`None`/empty); counter
  anomalies clamp to 0–100. This is an approximation of OS idle residency and
  can differ from `/proc/stat` sample timing; `/proc/stat` remains preferred
  whenever readable.
- **Network RX/TX:** when `/proc/net/dev` is unreadable, Kotlin supplies
  cumulative `TrafficStats.getTotalRxBytes()`/`getTotalTxBytes()` counters
  through `ResourceReading.network_rx_bytes_total`/`network_tx_bytes_total`
  (permission-free public API); native deltas produce measured rates. Values
  remain `None` until two samples exist.
- **Logical CPU count:** capabilities prefer the parsed
  `/sys/devices/system/cpu/online` count (8 on SM-S901W), falling back to
  `available_parallelism`. Cluster telemetry therefore reported 8 local + 8
  remote = 16 total reported CPUs.
- **Physical telemetry validation (measured, final APK):** worker reported 8 logical
  CPUs, aggregate CPU 20.17% with 8 per-core values (all within 0–100%),
  MemTotal 7,571,677,184 bytes (exactly matched Android `/proc/meminfo`),
  MemAvailable 2,260,930,560 bytes (Android 2,260,901,888), memory utilisation
  70.14%, battery 95% (matched `dumpsys battery` level 95), temperature
  31.128 °C (matched `/sys/class/thermal/thermal_zone0/temp` 31.128 °C),
  thermal state `Normal`, network RX/TX measured (~3.7/3.9 kB/s via
  TrafficStats; shell `/proc/net/dev` 0/0 B/s at a different sample instant),
  RTT ~50 ms. Aggregate cpuidle CPU differed from a shell `/proc/stat` 1 s
  sample (20.17% vs 5.75%) due to source/interval differences; both were bounded
  and reported side-by-side by `scripts/validate_physical_device.py`.
- **Physical disconnect/recovery:** force-stopping the Android app caused the
  coordinator to mark the worker offline within ~0.3 s (CPU/per-core cleared,
  cluster remote devices/capacity 0, historical completed_jobs preserved at
  6); the launcher's USB auto-connect restored online status/capacity within
  ~2.8 s.
- **Limitations:** cpuidle utilisation is a fallback approximation rather than
  a kernel scheduler counter; TrafficStats totals may differ from per-interface
  `/proc/net/dev`; physical results reflect USB/TMP overhead on the tested
  host/device and are not a controlled cross-device comparison.

---

## 30. Workload Control Centre

### 30.1 Purpose

The Workload Control Centre is where users submit, monitor, and manage jobs. It provides the job submission form, the live job queue, and job detail views.

### 30.2 Job Submission Form

```rust
struct JobSubmissionForm {
    operation: OperationId,         // Dropdown from workload registry
    execution_mode: ExecutionMode,  // Auto, LocalOnly, RemoteOnly, etc.
    priority: u8,                   // 0-255 slider
    input_source: InputSource,      // File upload, text input, or data URI
    custom_parameters: HashMap<String, Value>,
}
```

The form validates:
- Operation exists in the workload registry.
- Input matches the operation's `input_schema`.
- Resource budget is within available limits.

Invalid submissions are rejected before reaching the scheduler.

### 30.3 Job Queue View

```
┌─────────────────────────────────────────────────────────┐
│  Job Queue — 5 jobs                                     │
├─────────────────────────────────────────────────────────┤
│  #1 matrix_mul    [AUTO]    Queued          [Cancel]    │
│  #2 sha256        [LOCAL]   Executing 45%   [Cancel]    │
│  #3 zlib_compress [REMOTE]  Dispatched→p7   [Cancel]    │
│  #4 blake3        [AUTO]    Completed ✅    [Re-run]    │
│  #5 vector_dot    [AUTO]    Failed ❌       [Retry]     │
└─────────────────────────────────────────────────────────┘
```

Each row shows:
- Job ID (truncated)
- Operation name
- Execution mode (coloured badge)
- Status (with progress bar for executing jobs)
- Actions (Cancel, Re-run, Retry)

### 30.4 Job Detail View

Clicking a job row expands:
- Full Job ID
- Input size and checksum
- Assigned worker (or "pending")
- Phase transitions for this job
- Execution timeline (Gantt-style bar)
- Retry history
- Raw result (with "Copy" button)
- Result verification (checksum match ✅ / mismatch ❌)

---

## 31. Connection Control Centre

### 31.1 Purpose

The Connection Control Centre manages device pairing, connected peers, transport status, and connection history.

### 31.2 Device Pairing

Pairing is an out-of-band trust establishment:

1. Both devices generate self-signed certificates.
2. One device displays a pairing QR code containing: device ID, certificate fingerprint, IP (optional), port.
3. The other device scans the QR code.
4. Certificates are exchanged and pinned.
5. Pairing is confirmed on both devices.

### 31.3 Connected Peers

```
┌─────────────────────────────────────────────────────────┐
│  Connected Devices — 2 peers                            │
├─────────────────────────────────────────────────────────┤
│  pixel7 (Worker)     USB/ADB   RTT: 1.2ms   [Disconnect] │
│  thinkpad-t14 (Coord) Wi-Fi    RTT: 3.4ms   [Disconnect] │
│  oneplus-nord (Offline) —      —            [Remove]     │
└─────────────────────────────────────────────────────────┘
```

Each peer shows:
- Device name and ID (truncated)
- Role (Coordinator / Worker / Both)
- Active transport (USB or Wi-Fi)
- Round-trip time
- Disconnect / Remove button

### 31.4 Transport Status

Active transport shown with:
- Transport type icon (USB cable / Wi-Fi waves)
- Connection age ("Connected for 12m 34s")
- Health status (green dot = healthy, yellow = degraded, red = failed)
- Throughput graph (miniature line chart, last 60 seconds)
- Failover history ("Failed over from Wi-Fi → USB at 14:31:00")

### 31.5 Pairing History

Scrollable list of previously paired devices with:
- Device name and ID
- First paired timestamp
- Last connected timestamp
- Trust status: Trusted / Revoked
- Revoke button (with confirmation dialog)

---

## 32. Adaptive Transport Manager

### 32.1 Purpose

The Adaptive Transport Manager provides user-facing visibility into transport selection, health, and failover decisions.

### 32.2 Transport Status Panel

```
┌─────────────────────────────────────────────────────────┐
│  Transport Manager                                       │
├─────────────────────────────────────────────────────────┤
│  Active:   USB (ADB forward :5555)   ● Healthy          │
│  Standby:  Wi-Fi (192.168.1.42:49152) ● Ready           │
│  Policy:   Prefer USB → Fallback Wi-Fi                  │
│                                                         │
│  USB Metrics:       RTT: 1.2ms  Throughput: 28 MB/s     │
│  Wi-Fi Metrics:     RTT: 3.4ms  Throughput: 95 MB/s     │
│                                                         │
│  Failover History:                                      │
│  14:29:00  Wi-Fi → USB  (USB connected, lower latency)  │
│  14:25:30  USB → Wi-Fi  (USB disconnected)              │
│  14:25:10  USB active   (initial connection)             │
└─────────────────────────────────────────────────────────┘
```

### 32.3 Transport Preference Configuration

```
Transport Preferences:
  ○ Prefer USB (lowest latency)
  ○ Prefer Wi-Fi (highest throughput)
  ● Automatic (system decides based on cost model)
  ○ Manual (user selects transport)

  □ Enable automatic failover        [✓]
  □ Reconnect USB when available     [✓]
  □ Failover notification            [✓]
```

### 32.4 Health Threshold Configuration

```
Health Monitoring:
  Heartbeat interval:       [5s   ▼]
  Missed heartbeat limit:   [3    ▼]
  Connection timeout:       [15s  ▼]

  Advanced:
  □ Enable detailed health logging
  □ Show raw transport metrics
```

### 32.5 Transport Throughput Graph

A real-time line chart showing throughput for the active transport (TX and RX) over a 2-minute rolling window. Overlaid with horizontal reference lines:
- Expected USB 3.0 throughput
- Expected Wi-Fi 6 throughput
- Current measured average

---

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

## 35. Data Models

### 35.1 Core Data Types

All types are serialised with MessagePack. Versioned schemas are validated at the protocol layer (TMP Section 14).

### 35.2 Device Identity

```rust
struct DeviceId(String);   // UUID v4, e.g., "a1b2c3d4-e5f6-7890-abcd-ef1234567890"

struct DeviceInfo {
    device_id: DeviceId,
    device_name: String,            // User-assigned, e.g., "Pixel 7"
    device_model: String,           // Hardware model, e.g., "Pixel 7 (panther)"
    platform: Platform,
    platform_version: String,
    tetra_runtime_version: SemVer,
}
```

### 35.3 Session

```rust
struct Session {
    session_id: Uuid,
    coordinator_id: DeviceId,
    created_at: Timestamp,
    current_phase: u32,
    phase_history: Vec<PhaseTransition>,
    workers: Vec<WorkerId>,
    state: SessionState,            // Active, Closing, Closed, Failed
    config: SessionConfig,
}

struct SessionConfig {
    execution_mode: ExecutionMode,
    transport_preference: TransportType,
    max_workers: u8,
    session_timeout: Duration,      // Default: 30 minutes idle
    heartbeat_interval: Duration,
}
```

### 35.4 Job

```rust
struct Job {
    job_id: Uuid,
    session_id: Uuid,
    phase_id: u32,
    originating_device: DeviceId,
    assigned_worker: Option<WorkerId>,
    operation: OperationId,
    input_checksum: [u8; 32],
    expected_output_schema: OutputSchema,
    priority: u8,
    resource_budget: ResourceBudget,
    execution_deadline: Duration,
    retry_budget: u8,
    state: JobState,
    created_at: Timestamp,
    phase_trail: Vec<PhaseTransition>,
    metadata: JobMetadata,
}

struct JobMetadata {
    category: OperationCategory,
    tags: Vec<String>,
    user_label: Option<String>,
}
```

### 35.5 Resource Metrics

```rust
struct ResourceSnapshot {
    device_id: DeviceId,
    timestamp: Timestamp,
    cpu: CpuMetrics,
    memory: MemoryMetrics,
    jobs: JobMetrics,
    network: NetworkMetrics,
    battery: Option<BatteryMetrics>,    // None for desktop
    thermal: ThermalMetrics,
    worker_reliability: f64,
}

struct CpuMetrics {
    available_pct: f32,
    core_count: u8,
    frequency_mhz: Option<Vec<u32>>,
    governor: Option<String>,
}

struct MemoryMetrics {
    total_bytes: u64,
    available_bytes: u64,
    tetramesh_rss_bytes: u64,
}

struct JobMetrics {
    active: usize,
    queued: usize,
    completed_total: u64,
    failed_total: u64,
}

struct NetworkMetrics {
    rx_bytes_s: f64,
    tx_bytes_s: f64,
    latency_ms: f64,
}

struct BatteryMetrics {
    percentage: u8,
    health: Option<BatteryHealth>,
    charge_cycles: Option<u32>,
    is_charging: bool,
}

struct ThermalMetrics {
    state: ThermalState,            // Normal, Warming, Throttling, Critical
    headroom: Option<f32>,          // Shizuku only: 0.0-1.0
}
```

### 35.6 Configuration

```rust
struct TetraMeshConfig {
    device: DeviceConfig,
    transport: TransportConfig,
    security: SecurityConfig,
    scheduler: SchedulerConfig,
    resources: ResourceConfig,
    ui: UiConfig,
    shizuku: Option<ShizukuConfig>,
    tetrakernel: TetraKernelConfig,
    logging: LoggingConfig,
}

struct SecurityConfig {
    certificate_dir: PathBuf,
    trusted_peers_dir: PathBuf,
    session_key_rotation_interval: Duration,  // Default: 60 minutes
    require_mutual_auth: bool,                 // Always true
    minimum_tls_version: TlsVersion,           // Always TLS 1.3
}
```

### 35.7 Audit Trail

```rust
struct AuditEntry {
    entry_id: Uuid,
    timestamp: Timestamp,
    session_id: Option<Uuid>,
    category: AuditCategory,
    severity: AuditSeverity,
    actor: AuditActor,
    action: String,
    details: serde_json::Value,
    result: AuditResult,
}

enum AuditCategory {
    Session,
    JobSubmission,
    JobExecution,
    Transport,
    Security,
    Permission,
    Shizuku,
    Recovery,
    Configuration,
}
```

---

## 36. Security Architecture

### 36.1 Threat Model

```
Threat actors:
  T1: Passive network observer (sniffs Wi-Fi traffic)
  T2: Active network attacker (MITM on local network)
  T3: Malicious TetraMesh peer (compromised device trying to join mesh)
  T4: Compromised Android app (tries to exploit Shizuku bridge)
  T5: Physical attacker (USB cable plugged into malicious device)
  T6: Malicious job submitter (submits crafted input to exploit worker)

Assets:
  A1: Job input/output data (confidentiality, integrity)
  A2: Device identity (prevent impersonation)
  A3: Session keys (prevent session hijacking)
  A4: Worker resources (prevent DoS through job exhaustion)
  A5: User privacy (battery, thermal, CPU data should not leak to remote)
```

### 36.2 Security Controls Matrix

| Threat | Control | Layer |
|--------|---------|-------|
| T1: Passive sniffing | TLS 1.3 AES-256-GCM encryption | Layer C |
| T2: MITM | Mutual TLS with certificate pinning | Layer C |
| T3: Malicious peer | Certificate pinning at pairing; trusted peer store | Layer C |
| T4: Compromised app | Shizuku narrow interface; audit logging; read-only | Layer E |
| T5: Physical USB | TLS over ADB forward (USB is just TCP); same mutual auth as Wi-Fi | Layer C |
| T6: Malicious job | Input schema validation; resource budget enforcement; sandboxed execution | Layer D, E |

### 36.3 Key Management

```rust
struct KeyMaterial {
    // Per-device long-term identity key pair
    device_cert: rustls::Certificate,
    device_key: rustls::PrivateKey,

    // Per-session ephemeral keys (TLS 1.3 handles this)
    // No long-term session keys stored

    // Peer certificate store (pinned at pairing)
    trusted_peers: HashMap<DeviceId, Vec<rustls::Certificate>>,

    // Session ticket key (rotated every 60 minutes)
    session_ticket_key: [u8; 32],
    session_ticket_rotated_at: Instant,
}
```

Key properties:
- **Device identity keys** generated at first launch; stored on disk (permissions: 0600).
- **Session keys** ephemeral; ECDHE per TLS 1.3; never stored to disk.
- **Peer certificates** exchanged out-of-band (QR code); pinned in the trusted store.
- **No CA infrastructure.** This is a deliberate choice for simplicity and security (no CA to compromise).

### 36.4 Certificate Lifecycle

1. **Generation:** `Ed25519` key pair + self-signed X.509 certificate. Generated once per device.
2. **Distribution:** Public certificate exchanged via QR code scan or manual fingerprint entry.
3. **Pinning:** Certificate stored in `trusted_peers/` directory. Fingerprint displayed in UI.
4. **Validation:** On every connection, the presented certificate is compared against the pinned store. No CA chain validation.
5. **Revocation:** User can revoke a peer from the trust store. Revocation is immediate.
6. **Expiry:** Certificates have a 365-day validity. Auto-renewed 30 days before expiry with user notification.

### 36.5 Sandboxing

Job execution is sandboxed at the application level (not OS-level sandboxing):

- **Input validation:** Schema-validated before job dispatch. Malformed input rejected.
- **Resource limits:** Per-job memory, CPU time, and output size caps enforced by `ResourceBudgetManager`.
- **No file system access:** Jobs operate on provided input buffers only. No file read/write.
- **No network access:** Jobs cannot initiate network connections. No side effects.
- **Deterministic output:** Jobs produce deterministic output for given input. This enables checksum verification.

### 36.6 Security Event Response

| Event | Response |
|-------|----------|
| Certificate mismatch | Reject connection; log; notify user |
| Auth failure | Reject connection; increment failure counter; rate-limit after 5 failures/minute |
| Sequence gap | Request retransmission; if persistent, terminate session |
| Checksum mismatch | Re-execute on different worker; log mismatch for audit |
| Repeated failures from same worker | Downgrade trust score; auto-block after threshold |
| Shizuku API abuse pattern | Disable Shizuku bridge; notify user; log |

### 36.7 Security Hardening Checklist

- [ ] All TLS cipher suites restricted to TLS 1.3 forward-secret only
- [ ] Certificate private keys with permissions `0600` (Linux/macOS) or equivalent Windows ACL
- [ ] No debug logging in release builds that leaks key material
- [ ] Session ticket keys zeroed on rotation
- [ ] Memory containing plaintext job data zeroed after result verification
- [ ] Stack canaries, PIE, RELRO enabled in release builds (via Cargo.toml)
- [ ] Dependency audit (`cargo audit`) in CI pipeline
- [ ] No `unsafe` Rust blocks without explicit safety justification comment

---

## 37. Privacy

### 37.1 Data Minimisation Principle

TetraMesh collects the MINIMUM data required for distributed computing. Every piece of transmitted data should be justifiable by a specific scheduling or execution function.

### 37.2 What Is Transmitted

| Data | Purpose | Retention |
|------|---------|-----------|
| Device ID (UUID) | Session routing | Session lifetime |
| Device name | UI display | Until unpair |
| Device model + OS version | Capability negotiation | Session lifetime |
| Operation ID | Job routing | Session + audit log |
| Job input data | The actual computation | Until job completion + 60s |
| Job output data | Result delivery | Until delivered to caller |
| Job checksum | Integrity verification | Until verification |
| Resource snapshot (summary) | Scheduling decisions | 60s TTL |

### 37.3 What Is NOT Transmitted

- ❌ Device location or IP geolocation
- ❌ User identity (no account, no email, no phone number)
- ❌ Contacts, SMS, call logs
- ❌ Browsing history
- ❌ Installed applications list
- ❌ Camera, microphone, or sensor data
- ❌ File system contents (only explicitly submitted job input)
- ❌ Battery health or charge cycles (remote only sees `battery_pct` integer)
- ❌ Thermal headroom float (remote only sees `thermal_state` enum)
- ❌ CPU governor or per-core frequency
- ❌ Any Shizuku-derived telemetry
- ❌ Session keys or certificate private keys

### 37.4 Local-Only Data

The following data is stored locally and NEVER transmitted:

- Shizuku audit log
- Full resource snapshots (summary only is transmitted)
- Certificate private keys
- Session ticket keys
- Recovery audit log
- User configuration preferences
- Detailed job input/output (cached for re-run, TTL: 1 hour)
- TetraKernel telemetry snapshots

### 37.5 Data Retention Policy

| Data | Location | Retention | Deletion Trigger |
|------|----------|-----------|-----------------|
| Session logs | Local disk | 30 days | Rolling deletion |
| Job history | Local disk | Last 500 jobs | FIFO eviction |
| Peer certificates | Local disk | Until revoked | User revocation |
| Audit trail | Local disk | 90 days | Rolling deletion |
| Capability cache | Memory | 60 seconds | TTL expiry |
| Job result cache | Memory | 60 seconds after delivery | TTL expiry |
| Cached input data | Memory/disk | 1 hour | TTL expiry |

### 37.6 User Controls

```
Settings → Privacy:
  □ Store job history locally     [✓]  (required for re-run)
  □ Store session logs            [✓]  (required for audit)
  □ Transmit device model info    [✓]  (required for compatibility)
  □ Transmit device name          [✓]  (displayed to peers)
  □ Crash reporting               [ ]  (opt-in only)
  □ Usage analytics               [ ]  (opt-in only)

  [Clear All Local Data]    — Deletes logs, history, cache (irreversible)
  [Export Audit Log]        — JSON export of all audit entries
```

### 37.7 GDPR / Privacy Regulation Considerations

- **No personal data collection.** TetraMesh does not collect email, name, account, or location data.
- **No cloud services.** All data remains on the user's devices. No telemetry is sent to Roman AI Labs.
- **No third-party SDKs.** The Android app includes no advertising, analytics, or tracking SDKs.
- **Right to access:** The user can export all local data via the Privacy settings screen.
- **Right to deletion:** "Clear All Local Data" permanently deletes all TetraMesh data.
- **No cross-border data transfer.** There is no server to transfer data to.

### 37.8 Privacy Audit

Before each release, a privacy audit verifies:
1. No new transmitted data fields without explicit documentation.
2. No new permissions without justification in the Permission Centre.
3. All logged data can be exported and deleted by the user.
4. Network capture confirms only documented TMP message types are transmitted.

---

## 38. Performance Benchmarking

### 38.1 Benchmarking Philosophy

All performance claims MUST be backed by measured benchmarks. No synthetic estimates are presented as measurements. The benchmarking suite measures wall-clock time, CPU time, memory usage, and transfer throughput on real workloads.

### 38.2 Benchmark Categories

```rust
enum BenchmarkCategory {
    Microbenchmark,     // Single operation (matrix_mul, sha256, etc.)
    TransportBenchmark, // USB vs Wi-Fi throughput and latency
    E2EBenchmark,       // Full submit → execute → verify cycle
    ScalingBenchmark,   // 1, 2, 4, 8 workers
    StressBenchmark,    // Sustained load over 1+ hours
    RegressionBenchmark, // Comparison against previous version
}
```

### 38.3 Benchmark Definitions

| Benchmark | Measures | Min Sample | Target |
|-----------|----------|------------|--------|
| `bm_matrix_mul_1024` | 1024×1024 matrix multiply wall time | 50 iterations | — |
| `bm_sha256_1mb` | SHA-256 of 1 MB data | 100 iterations | — |
| `bm_zlib_compress_10mb` | zlib compress of 10 MB data | 30 iterations | — |
| `bm_usb_rtt` | USB ADB forward round-trip time | 1000 pings | < 2ms mean |
| `bm_wifi_rtt` | Wi-Fi direct round-trip time | 1000 pings | < 5ms mean |
| `bm_usb_throughput` | USB bulk transfer 100 MB | 5 runs | > 25 MB/s |
| `bm_wifi_throughput` | Wi-Fi bulk transfer 100 MB | 5 runs | > 80 MB/s |
| `bm_job_dispatch_null` | End-to-end null operation dispatch | 100 iterations | < 50ms |
| `bm_4_workers_parallel` | 4 workers, 40 parallel jobs | 5 runs | — |
| `bm_8_workers_parallel` | 8 workers, 80 parallel jobs | 5 runs | — |
| `bm_sustained_1hr` | Continuous job dispatch for 1 hour | 1 run | No memory leak |
| `bm_failover_usb_wifi` | USB disconnect → Wi-Fi failover time | 30 iterations | < 5s |
| `bm_failover_wifi_usb` | Wi-Fi disconnect → USB failover time | 30 iterations | < 5s |

### 38.4 Benchmark Harness

```rust
#[cfg(bench)]
mod benches {
    use criterion::{Criterion, BenchmarkId};
    use tetramesh_bench::*;

    fn bench_matrix_multiply(c: &mut Criterion) {
        let mut group = c.benchmark_group("matrix_mul");
        for size in [256, 512, 1024].iter() {
            group.bench_with_input(BenchmarkId::new("local", size), size, |b, &s| {
                let (a, b) = generate_matrices(s);
                b.iter(|| local_matrix_multiply(&a, &b));
            });
        }
        group.finish();
    }

    criterion_group!(benches, bench_matrix_multiply);
    criterion_main!(benches);
}
```

### 38.5 Benchmark Environment Requirements

- **Hardware documented:** CPU model, cores, frequency, RAM for both devices.
- **Software versions:** TetraMesh version, OS version, ADB version, rustc version.
- **Network conditions:** Wi-Fi RSSI, channel, and observed interference for Wi-Fi benchmarks.
- **Thermal state:** Both devices at normal temperature at start.
- **Reproducibility:** All benchmarks are scripted and runnable via `cargo bench` and a shell script for transport benchmarks.

### 38.6 Performance Regression Detection

CI pipeline includes:
- Run all microbenchmarks on each PR.
- Compare against `main` branch baseline.
- Flag regression if any benchmark degrades > 5%.
- Block merge if any benchmark degrades > 10%.

### 38.7 Speedup Validation

The speedup metric is validated by independent measurement, not self-reported:

```
assert_eq!(
    measured_speedup,
    local_wall_time / distributed_wall_time,
    "Speedup must be computed from independently measured timestamps"
);
```

### 38.8 Distributed Benchmark Methodology and Physical Results (Revision 2.23)

`DesktopApp::run_benchmark(matrix_size, runs)` provides a reproducible
local/remote/combined benchmark using the existing `matrix_mul` workload and
scheduler/transport interfaces:

- **Identical work and verification:** each run generates a deterministic
  seeded `matrix_mul` input (fresh seed per run to avoid content-addressed
  memo-cache hits). Local mode executes the full matrix locally; remote mode
  dispatches the full matrix to a scheduler-selected Android worker through
  mutual TLS/TMP; combined mode splits output rows evenly (local top half,
  remote bottom half, concurrently), verifies both half checksums and
  phase-bound handles, and compares the assembled output bit-for-bit with the
  local full result. Every sample records whether remote checksum and combined
  match succeeded.
- **Measurement separation:** local and combined local-half timings use the
  deterministic software `WorkloadExecutor` without memoisation. Remote mode
  reports remote wall-clock time (dispatch + worker execution + result
  transfer) separately from worker execution time (session delta) and local
  baseline time; remote dispatch/transfer overhead is `remote_wall −
  worker_exec`. Combined mode reports total wall, local-half execution,
  remote-half wall/worker execution, verification time, and orchestration
  overhead `max(0, total_wall − max(local_half, remote_half_wall))`. Medians
  are computed over repeated runs. No values are estimated or fabricated.
- **Physical measured results (SM-S901W over USB, 512×512, 3 runs, median,
  final APK):**

  | Metric | Measured |
  |--------|---------:|
  | Local execution | 44.97 ms |
  | Remote wall | 342.00 ms |
  | Remote worker execution | 44.00 ms |
  | Remote dispatch/transfer overhead | 298.00 ms |
  | Combined total wall | 241.51 ms |
  | Combined local half execution | 28.88 ms |
  | Combined remote half wall | 240.13 ms |
  | Combined remote worker execution | 37.00 ms |
  | Combined verification | 2.48 ms |
  | Combined orchestration overhead | 1.38 ms |
  | Remote speedup (local/remote) | 0.131× |
  | Combined speedup (local/combined) | 0.186× |
  | Remote checksum verified | true (all runs) |
  | Combined matches local | true (all runs) |

- **Interpretation:** for this workload/transport/device, USB/TMP serialization,
  transfer and remote execution overhead dominated; the platform demonstrated
  correct distributed computation and verification but **no acceleration** for
  512×512 `matrix_mul`. Combined execution was faster than remote-only because
  half the rows ran locally concurrently, but still slower than local-only.
  Host load/thermal variation affects absolute timings (an earlier validation
  run measured local/remote/combined 178.32/781.00/461.17 ms); do not compare
  these numbers as a controlled speedup claim.
- **Reproduction:** `scripts/validate_physical_device.py` verifies target
  identity/package/native APK, compares telemetry with Android diagnostics,
  runs the benchmark through the launcher, and writes a JSON report.

---

## 39. Testing Strategy

### 39.1 Testing Pyramid

```
         ┌──────┐
         │ E2E  │   ~20 tests — Real devices, USB + Wi-Fi
         ├──────┤
         │ Integ│   ~60 tests — Cross-module, mock transport
         ├──────┤
         │ Unit │   ~200 tests — Per-module, pure functions
         ├──────┤
         │ Lint │   clippy, rustfmt, cargo-audit, cargo-deny
         └──────┘
```

### 39.2 Unit Tests

```rust
// tests/unit/scheduler_cost_model.rs
#[test]
fn test_speedup_computation_remote_faster() {
    let local = SchedulingInput { estimated_local_execution_ms: 100.0, ..default() };
    let remote = SchedulingInput { estimated_remote_execution_ms: 20.0, network_latency_ms: 2.0, ..default() };
    let decision = schedule(&job, &local, &remote);
    assert_eq!(decision, SchedulingDecision::RemoteRecommended);
    assert!(compute_speedup(&local, &remote) > 1.2);
}

#[test]
fn test_speedup_computation_local_faster() {
    let local = SchedulingInput { estimated_local_execution_ms: 10.0, ..default() };
    let remote = SchedulingInput { estimated_remote_execution_ms: 100.0, network_latency_ms: 50.0, ..default() };
    let decision = schedule(&job, &local, &remote);
    assert_eq!(decision, SchedulingDecision::LocalOnly);
}
```

Areas requiring comprehensive unit tests:
- Phase transition validation (all valid/invalid transitions)
- Fold/unfold with correct/incorrect phase
- TMP message serialisation round-trip
- Capability negotiation parsing
- Job state machine transitions
- Cost model computation
- Resource budget enforcement
- Retry backoff calculation

### 39.3 Integration Tests

```rust
// tests/integration/transport_mock.rs
#[tokio::test]
async fn test_job_dispatch_over_mock_transport() {
    let transport = MockTransport::new();
    let coordinator = TestHarness::coordinator_with_transport(transport.clone());
    let worker = TestHarness::worker_with_transport(transport.clone());

    let job = JobBuilder::new().operation("matrix_mul").build();
    let result = coordinator.submit(job).await.unwrap();

    assert_eq!(result.status, JobStatus::Completed);
    assert!(result.speedup >= 0.0);
}
```

Integration test areas:
- Coordinator ↔ Worker job lifecycle (mock transport)
- Multi-worker round-robin distribution
- Transport failover (mock disconnection)
- Certificate pinning and verification
- Session establishment and teardown
- Phase lifecycle end-to-end
- Recovery on simulated worker crash
- Capability negotiation with mismatched versions

### 39.4 End-to-End Tests

E2E tests run on real hardware:
- Desktop (Linux or Windows) + Android device connected via USB
- Desktop + Android device connected via Wi-Fi
- Two desktops connected via Wi-Fi

E2E test scenarios:
1. Pair two devices → run matrix multiply → verify result.
2. USB disconnect during job → Wi-Fi failover → job completes.
3. Submit 10 parallel jobs → verify all complete with correct results.
4. Battery simulation (mock low battery) → verify jobs rejected.
5. Shizuku mode transitions on Android device.

E2E tests require a physical test bench and are NOT part of CI. They are run manually before each release.

### 39.5 Fuzz Testing

```rust
// fuzz/fuzz_targets/tmp_message_deserialize.rs
fuzz_target!(|data: &[u8]| {
    // Must never panic on arbitrary input
    let _ = TmpMessage::deserialize(data);
});
```

Fuzz targets:
- TMP message deserialisation
- Capability response parsing
- Job payload deserialisation
- Configuration file parsing

### 39.6 Test Infrastructure

```rust
struct TestHarness {
    runtime: TetraMeshRuntime,
    mock_transport: MockTransport,
    test_registry: WorkloadRegistry,
    clock: MockClock,
}

impl TestHarness {
    fn coordinator() -> Self { /* ... */ }
    fn worker() -> Self { /* ... */ }
    fn coordinator_with_transport(t: MockTransport) -> Self { /* ... */ }
    fn worker_with_transport(t: MockTransport) -> Self { /* ... */ }
}
```

---

## 40. Build System

### 40.1 Build Toolchain

| Component | Tool | Notes |
|-----------|------|-------|
| Rust compilation | `cargo` (Rust 1.76+) | Workspace with multiple crates |
| Android NDK | `cargo-ndk` + Android NDK r26+ | Cross-compile to ARM64 |
| Android app | Gradle 8.x + AGP 8.x | Kotlin 1.9+, Jetpack Compose |
| Desktop shell | Tauri CLI 2.x | Bundles frontend + Rust backend |
| Frontend | Vite + TypeScript | React 18, D3.js 7 |
| CI | GitHub Actions | Linux, Windows, Android build matrix |
| Code generation | Tetra compiler (`tetra_c`) | Builds Rust from `.tetra` sources |

### 40.2 Cargo Workspace Structure

```toml
[workspace]
members = [
    "crates/tetramesh-core",       # Phase engine, data models, types
    "crates/tetramesh-scheduler",   # PhaseLink scheduler, cost model
    "crates/tetramesh-transport",   # Transport manager, TMP protocol, TLS
    "crates/tetramesh-runtime",     # Native runtime, workload execution
    "crates/tetramesh-android",     # JNI bindings for Android
    "crates/tetramesh-desktop",     # Tauri integration
    "crates/tetramesh-bench",       # Benchmark harness
    "crates/tetramesh-fuzz",        # Fuzz targets
]
```

### 40.3 Build Targets

| Target | Triple | Output |
|--------|--------|--------|
| Linux x86_64 | `x86_64-unknown-linux-gnu` | ELF + `.deb` / AppImage |
| Windows x86_64 | `x86_64-pc-windows-msvc` | EXE + `.msi` |
| Android ARM64 | `aarch64-linux-android` | `libtetramesh.so` + APK/AAB |

### 40.4 Build Commands

```bash
# Desktop (Linux)
cargo build --release --bin tetramesh-desktop

# Desktop (Windows, cross-compiled)
cargo build --release --target x86_64-pc-windows-msvc --bin tetramesh-desktop

# Android
cargo ndk -t arm64-v8a -o android/app/src/main/jniLibs build --release
cd android && ./gradlew assembleRelease

# Tauri desktop app
cd desktop && cargo tauri build

# Run tests
cargo test --workspace

# Run benchmarks
cargo bench --workspace

# Run fuzz
cargo fuzz run tmp_message_deserialize
```

### 40.5 CI Pipeline

```yaml
# .github/workflows/ci.yml (conceptual)
jobs:
  lint:
    runs-on: ubuntu-latest
    steps:
      - run: cargo fmt --check
      - run: cargo clippy -- -D warnings
      - run: cargo audit
      - run: cargo deny check

  test-linux:
    runs-on: ubuntu-latest
    steps:
      - run: cargo test --workspace

  test-windows:
    runs-on: windows-latest
    steps:
      - run: cargo test --workspace

  benchmark:
    runs-on: ubuntu-latest
    steps:
      - run: cargo bench --workspace
      - run: compare_against_baseline.sh

  build-android:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/setup-ndk@v1
      - run: cargo ndk -t arm64-v8a build --release
      - run: cd android && ./gradlew assembleRelease

  build-desktop:
    strategy:
      matrix:
        os: [ubuntu-latest, windows-latest]
    steps:
      - run: cargo build --release
```

### 40.6 Dependency Management

- **Rust dependencies:** Locked via `Cargo.lock` (committed to VCS for reproducible builds).
- **Auditing:** `cargo audit` on every CI run; `cargo deny` for license compliance.
- **Policy:** Prefer pure-Rust dependencies. Avoid `-sys` crates except for well-audited system bindings (openssl → rustls, libz → flate2).
- **Supply chain:** All dependencies pinned to exact versions. No `*` version specifiers.

---

## 41. Repository Structure

### 41.1 Top-Level Layout

```
tetra_mesh/
├── Tetra_Mesh__Architecture.md    # THIS DOCUMENT (concatenated from parts/)
├── parts/                          # Architecture document part files
│   ├── 00_directive.md
│   ├── 00_header_toc.md
│   └── 01_*.md ... 15_*.md
│
├── crates/                         # Rust workspace crates
│   ├── tetramesh-core/
│   │   ├── src/
│   │   │   ├── phase/             # Phase engine (Layer A)
│   │   │   ├── models/            # Data models (Section 35)
│   │   │   ├── protocol/          # TMP types (Section 14)
│   │   │   └── lib.rs
│   │   └── Cargo.toml
│   │
│   ├── tetramesh-scheduler/
│   │   ├── src/
│   │   │   ├── scheduler.rs       # PhaseLink scheduler (Section 06)
│   │   │   ├── cost_model.rs
│   │   │   ├── capability.rs      # Capability broker (Section 07)
│   │   │   ├── workload.rs        # Workload registry (Section 08)
│   │   │   └── lib.rs
│   │   └── Cargo.toml
│   │
│   ├── tetramesh-transport/
│   │   ├── src/
│   │   │   ├── manager.rs         # Transport manager (Section 10)
│   │   │   ├── usb.rs             # USB transport (Section 11)
│   │   │   ├── wifi.rs            # Wi-Fi transport (Section 12)
│   │   │   ├── tmp/               # TMP protocol (Section 14)
│   │   │   │   ├── codec.rs       # Serialisation
│   │   │   │   ├── framing.rs     # Length-prefixed framing
│   │   │   │   └── messages.rs    # Message types
│   │   │   ├── tls.rs             # TLS 1.3 wrapper
│   │   │   └── lib.rs
│   │   └── Cargo.toml
│   │
│   ├── tetramesh-runtime/
│   │   ├── src/
│   │   │   ├── executor.rs        # Workload execution (Layer D)
│   │   │   ├── security.rs        # Security broker (Layer E)
│   │   │   ├── resources.rs       # Resource budget management
│   │   │   ├── recovery.rs        # Recovery manager (Section 33)
│   │   │   ├── audit.rs           # Audit trail
│   │   │   └── lib.rs
│   │   └── Cargo.toml
│   │
│   ├── tetramesh-android/
│   │   ├── src/
│   │   │   ├── jni_bridge.rs      # JNI entry points (Section 21)
│   │   │   ├── shizuku.rs         # Shizuku integration (Sections 15-19)
│   │   │   └── lib.rs
│   │   └── Cargo.toml
│   │
│   ├── tetramesh-desktop/
│   │   ├── src/
│   │   │   ├── tauri_commands.rs  # Tauri command handlers
│   │   │   ├── tray.rs            # System tray integration
│   │   │   └── main.rs
│   │   ├── src-tauri/             # Tauri configuration
│   │   └── Cargo.toml
│   │
│   ├── tetramesh-bench/
│   │   ├── benches/
│   │   └── Cargo.toml
│   │
│   └── tetramesh-fuzz/
│       ├── fuzz_targets/
│       └── Cargo.toml
│
├── android/                        # Android application
│   ├── app/
│   │   ├── src/main/
│   │   │   ├── java/com/romainlabs/tetramesh/
│   │   │   │   ├── MainActivity.kt
│   │   │   │   ├── TetraMeshBridge.kt       # JNI bridge class
│   │   │   │   ├── TetraMeshWorkerService.kt # Foreground service
│   │   │   │   ├── ui/
│   │   │   │   │   ├── dashboard/            # PhaseLink Dashboard (Sections 26-31)
│   │   │   │   │   ├── permissions/          # Permission Centre (Section 20)
│   │   │   │   │   ├── settings/
│   │   │   │   │   └── theme/
│   │   │   │   ├── shizuku/
│   │   │   │   │   ├── PermissionBridge.kt   # Shizuku bridge (Section 15)
│   │   │   │   │   └── ShizukuService.kt
│   │   │   │   └── resources/
│   │   │   │       └── ResourceProtectionManager.kt (Section 22)
│   │   │   ├── jniLibs/
│   │   │   │   └── arm64-v8a/
│   │   │   │       └── libtetramesh.so
│   │   │   └── AndroidManifest.xml
│   │   └── build.gradle.kts
│   ├── build.gradle.kts
│   └── settings.gradle.kts
│
├── desktop/                        # Tauri desktop application
│   ├── src/                        # React + TypeScript frontend
│   │   ├── components/
│   │   │   ├── PhaseExplorer.tsx
│   │   │   ├── ResourceMonitor.tsx
│   │   │   ├── WorkloadControl.tsx
│   │   │   ├── ConnectionControl.tsx
│   │   │   ├── AdaptiveTransport.tsx
│   │   │   └── MainDashboard.tsx
│   │   ├── hooks/
│   │   ├── lib/
│   │   ├── App.tsx
│   │   └── main.tsx
│   ├── src-tauri/
│   │   ├── Cargo.toml
│   │   ├── tauri.conf.json
│   │   └── icons/
│   ├── package.json
│   ├── tsconfig.json
│   └── vite.config.ts
│
├── resources/
│   ├── workload_registry.json       # Compiled workload definitions
│   ├── pairing_qr_template.svg
│   └── icons/
│
├── scripts/
│   ├── pair_devices.sh
│   ├── run_benchmarks.sh
│   ├── run_e2e_tests.sh
│   └── adb_forward_setup.sh
│
├── docs/
│   ├── adr/                         # Architecture Decision Records
│   │   ├── ADR-001_layer_separation.md
│   │   ├── ADR-002_tls_mutual_auth.md
│   │   └── ...
│   ├── api/
│   │   └── tmp_protocol_spec.md
│   └── setup/
│       ├── android_setup.md
│       ├── linux_setup.md
│       └── windows_setup.md
│
├── Cargo.toml                       # Workspace root
├── Cargo.lock
├── rust-toolchain.toml
├── .github/
│   └── workflows/
│       ├── ci.yml
│       └── release.yml
├── .cargo/
│   └── config.toml
├── .gitignore
├── LICENSE
└── README.md
```

### 41.3 Naming Conventions

- **Rust modules:** `snake_case` files, `snake_case` directories.
- **Kotlin classes:** `PascalCase`.
- **TypeScript components:** `PascalCase.tsx`.
- **Test files:** `*_test.rs` (unit), `tests/*.rs` (integration).
- **Benchmarks:** `benches/*.rs`.
- **Architecture parts:** `NN_descriptive_name.md` where NN is zero-padded section number.

### 41.4 Git Strategy

- **Main branch:** `main` — stable, release-ready.
- **Development:** `develop` — integration branch.
- **Feature branches:** `feature/NNN-description` where NNN is the GitHub issue number.
- **Commit convention:** Conventional Commits (`feat:`, `fix:`, `docs:`, `test:`, `bench:`, `refactor:`).
- **PR requirements:** CI passes, code review, no clippy warnings, test coverage maintained.

---

## 42. Development Milestones

### 42.1 Milestone Principles

Each milestone is defined by observable, testable exit criteria. A milestone is
not complete until the workspace builds cleanly, its tests pass, and any
environment-dependent verification gap is recorded explicitly rather than
claimed as complete. Hardware-only checks (physical Android device, USB ADB
forward, on-device Gradle/NDK build) are tracked separately from host-side
verification and are never fabricated.

### 42.2 Milestone Definitions

| Milestone | Scope | Exit Criteria |
|-----------|-------|---------------|
| **M1 — Core Foundation** | Workspace, core data models (Section 35), phase engine and transition validation (Section 04) | Core crate builds; phase transition tests pass; model types shared by all layers |
| **M2 — Native Runtime** | Layer D executor, compiled-in allowlist (Section 8.3), deterministic operations, resource budgets, security broker, recovery manager, audit trail (Sections 05, 33, 35, 36) | Deterministic outputs with BLAKE3 checksums; budget enforcement tests; recovery/audit tests pass |
| **M3 — TMP Codec & Framing** | TMP message types, MessagePack codec with optional zlib, 4-byte length-prefixed framing (Section 14), transport trait wiring | Codec/framing round-trip tests; malformed input rejected without panic |
| **M4 — PhaseLink Scheduler** | Worker registry, capability broker, cost model and thresholds, workload registry with integrity hash, bounded priority queue, retry policy (Sections 05–08) | Cost-model, capability, queue, retry and registry tests pass; clippy clean |
| **M5 — Wi-Fi Transport** | mDNS discovery (`_tetramesh._tcp.local.`), TCP + TLS 1.3 connection path, discovery timeout and manual-IP fallback (Section 12) | Discovery/transport unit tests; optional multicast integration test documents sandbox limitations |
| **M6 — Desktop App & PhaseLink Dashboard** | Tauri backend command surface, dashboard data model, React/TypeScript components, 10 Hz polling hook, tray model (Sections 24–31) | Backend tests pass; frontend types mirror Rust model; UI renders explicit Unknown for unmeasured values |
| **M7 — Android App & Shizuku** | Native worker backend, JNI bridge, Shizuku PermissionBridge modes/lifecycle/audit, Android resource guards, Kotlin Compose screens (Sections 15–22) | Host-side Rust tests pass; Kotlin sources mirror JNI contract; NDK/Gradle build deferred if toolchain absent |
| **M8 — End-to-End MVP** | Device identity and certificate pinning, QR pairing payload, mutual TLS + TMP session, desktop coordinator remote dispatch, Android TLS/TMP worker listener, USB ADB-forward path, measured speedup (Sections 10–11, 31, 36) | Real-TLS loopback E2E test: two-way QR pairing → capability negotiation → remote `matrix_mul` → checksum verification → measured speedup; unpinned peer rejected |
| **M9 — Security Hardening** | TMP replay/sequence binding, bounded codec/decompression, pairing structural validation and revocation, worker resource budgets, mutual-auth enforcement (Sections 14, 33, 36) | Replay/gap/version rejection tests; zip-bomb rejection; revocation E2E; budget enforcement tests |
| **M10 — Advanced Workloads** | `tensor_reshape`, `tensor_slice`, `normalize_minmax`, `normalize_zscore`, `tensor_normalize`, `image_resize`, `image_filter` with deterministic formats and registry entries (Sections 08–09) | Operation tests (valid/invalid/non-finite inputs); registry allowlist completeness; clippy clean |
| **M11 — TetraKernel Integration** | Optional dynamic loading of `libtetrakernel` via `dlopen`, version/ABI verification, kill-switch, safe wrappers for arena/ring/memo/coalesce/batch/telemetry, AVX2 detection, software fallback, deterministic memoisation (Section 23) | Real-library load tests when present; fallback equivalence tests; Android capability reporting |
| **M12 — Advanced PhaseLink Dashboard & Tetra-Lang Integration** | Real procfs telemetry, recovery history panel, connection revocation UI, workload input encoding, responsive CSS, live fold-handle counts, build-time compilation of `resources/tetramesh_tetra_phase.tetra` through the unmodified Tetra-Lang compiler with checked `TetraPhaseRuntime` wrappers (Sections 04.8, 26–31) | Parser/typechecker/codegen build integration; generated phase/fold/superpose tests; desktop and Android job paths use phase-bound handles; architecture Revision 2.10 recorded |
| **M13 — AI Preprocessing Workloads** | Deterministic `image_to_tensor` and `tokenize_text` operations (Section 9.2), resource profiles, registry entries, validation and tests | Outputs deterministic and checksum-stable; malformed inputs rejected; registry/allowlist updated; workspace tests/clippy clean |
| **M14 — Adaptive Scheduling, Transport & Augmentation** | `augment_image` and `batch_pad` workloads (Section 9.2); historical performance feedback and predictive placement in PhaseLink (Section 6.5); real transport selection/failover/health state and dashboard failover visibility (Sections 10, 32) | Measured-outcome feedback tests; adaptive placement improves/updates estimates deterministically; transport failover/health tests; new workloads tested |
| **M15 — Multi-Device Expansion** | Star topology with one coordinator and up to 8 workers (Section 34), multi-worker candidate scoring, distribution strategies (`BestWorker`, `RoundRobin`, `LeastLoaded`, `DataLocal`), multi-device dashboard state, multi-worker E2E test | Multiple real-TLS workers paired/connected simultaneously; distribution strategy tests; dashboard aggregates reflect all workers |
| **M16 — Release Hardening & Packaging** | Benchmark harness, fuzz/property regression targets, CI workflow definitions, build scripts, desktop bundle configuration, Android Gradle/NDK build path, dependency audit gate (Sections 38–41) | Host benchmark harness produces measured results; fuzz/property tests pass; CI config checked; packaging/audit gates either run or are recorded as environment blockers |
| **M18+ — Future Transport** | Consumer USB (non-ADB) transport, full BLE/GATT mesh cluster formation, additional advanced transports (Sections 11.5, 13) | Deferred; requires platform-specific validation on physical hardware |

### 42.3 Packaging and Distribution

- **Desktop:** Tauri 2.x shell bundling per `desktop/src-tauri/tauri.conf.json` — `.msi`/`.exe` on Windows, `.AppImage`/`.deb` on Linux (M16).
- **Android:** `cargo ndk` cross-compilation of `libtetramesh.so` (ARM64) plus Gradle `assembleRelease` APK/AAB (M16; requires Android SDK/NDK).
- **Rust workspace:** `cargo build --release --workspace` produces the shared runtime crates and backend binaries.

### 42.4 Verification Gates

1. `cargo build --workspace` clean.
2. `cargo test --workspace` all green (unit + integration/E2E where host-runnable).
3. `cargo clippy --workspace --all-targets` clean for TetraMesh crates.
4. Security/registry integrity tests pass.
5. Documentation validation (Section 45) passes.
6. Environment blockers recorded in the project blocker log with mitigation.

### 42.5 Milestone Dependency Graph

```
M1 Core Foundation
 ├── M2 Native Runtime ── M3 TMP Codec/Framing
 │        │
 │        ├── M4 PhaseLink Scheduler ── M10 Advanced Workloads ── M13 AI Preprocessing
 │        │                                  └── M14 Augmentation/Batching
 │        ├── M5 Wi-Fi Transport
 │        ├── M7 Android App & Shizuku
 │        └── M11 TetraKernel Integration ── M16 Benchmark/Fuzz/CI
 ├── M6 Desktop App & Dashboard ── M12 Advanced Dashboard & Tetra-Lang
 │        └── M15 Multi-Device Expansion
 └── M8 End-to-End MVP ── M9 Security Hardening ── M14 Adaptive Scheduler/Transport
                                                      └── M16 Release Hardening
```

Hardware-dependent verification (physical Android/ADB/NDK, target-hardware
transport benchmarks) is a manual gate layered on top of M8/M16 rather than a
separate implementation milestone.

### 42.6 Implementation Status Matrix (Revision 2.16)

| Milestone | Host-side implementation | Host-side verification | Environment-gated remainder |
|-----------|--------------------------|------------------------|-----------------------------|
| M1–M7 | Complete | Workspace tests pass | On-device Android build/UI run |
| M8–M9 | Complete | Real-TLS loopback E2E, revocation, replay/budget tests | Physical USB/Wi-Fi device run |
| M10–M11 | Complete | Workload tests; real TetraKernel load/ABI layout tests | Target-hardware kernel acceleration benchmarks |
| M12 | Complete | Procfs/dashboard tests; generated Tetra-Lang phase/fold/superpose tests | Desktop npm bundle build |
| M13–M14 | Complete | Workload, adaptive placement, transport failover tests | Target-hardware transport benchmarks |
| M15 | Complete | Candidate scoring, distribution strategies, two-worker real-TLS E2E | Physical multi-device Wi-Fi/USB matrix |
| M16 | Complete host-side | Benchmark harness (full host suite), fuzz corpus 10,000 iterations, CI/scripts | `cargo-audit`, Android Gradle/NDK, desktop bundle, target-hardware suite |
| Tetra-Lang P1–P6 | Applied after acceptance | Compiler/codegen tests + standalone `rustc` compile tests + TetraMesh generated transition tests | P7 optional diagnostics |
| Desktop integration | Complete | Launcher API/job/kernel smoke test; desktop entry validation; installed icon | None (user-level install completed) |

### 42.7 Definition of Done

A milestone or deliverable is **Done** only when:

1. Code and documentation are present in the repository (no placeholders that
   silently fake functionality).
2. `cargo build --workspace`, `cargo test --workspace`, and TetraMesh crate
   clippy are clean, or any pre-existing external failures are explicitly
   separated and documented.
3. Security-relevant behavior has tests (replay rejection, pinning, budgets,
   bounded decoding, token-gated localhost launcher).
4. Honesty constraints hold: measured values are labelled measured; unknown
   values remain `Unknown`/`None`; fold is opacity not encryption; no physical
   4D/quantum claims.
5. Architecture changes are additive with verified backups and a revision entry.
6. Environment blockers are recorded with mitigation rather than claimed done.

---

## 43. Future Research

1. **Multi-coordinator sessions:** multiple coordinators sharing a worker pool with conflict-free job ownership, distributed phase coordination, and quorum-based scheduling (explicitly outside the MVP star topology).
2. **Learned / predictive placement:** workload-specific cost models and adaptive placement learned from historical measured outcomes (M14 establishes the deterministic feedback substrate; ML models are future work).
3. **Consumer USB transport:** non-ADB USB bulk/interrupt transfers for environments without ADB authorization (M18+).
4. **Full Bluetooth mesh clustering:** multi-hop GATT mesh routing, cluster formation and broadcast optimisations beyond the current single-link model.
5. **Hardware-backed identity:** Android Keystore / platform secure enclave storage for device private keys and attestation of peer devices.
6. **Secure memory handling:** zeroisation of plaintext job buffers after verification and hardened key lifecycle management.
7. **Cross-platform CI matrix:** Windows and macOS runners in addition to Linux; reproducible Android NDK builds.
8. **Privacy-preserving telemetry research:** aggregate performance analytics without transmitting device-identifying or private data.
9. **Formal verification of scheduler invariants:** machine-checked starvation-freedom, bounded-queue and retry-budget properties.
10. **Phase-bound opaque handle protocols:** richer use of the Tetra-Lang phase subset as the compiler matures, while preserving the honest distinction between phase opacity and cryptography.

### 43.1 Evaluation Criteria for Research Tracks

Each future track should be evaluated against: (a) security impact and threat
model fit, (b) determinism/verifiability, (c) portability across desktop and
Android, (d) measurable benefit on target hardware, (e) maintenance cost in the
TetraMesh and Tetra-Lang/TetraKernel ecosystems, and (f) whether it preserves
the honest boundaries in Section 4.1 and Section 45.3.

### 43.2 Research Tracks and Entry Conditions

| Track | Entry condition | Prototype location |
|-------|-----------------|--------------------|
| Multi-coordinator | Session ownership protocol and conflict-free job IDs designed | Separate research branch |
| Learned placement | Sufficient measured history corpus from M14 model | `tetramesh-scheduler` feature-gated module |
| Consumer USB | OS-native USB APIs validated on desktop and Android | `tetramesh-transport` new backend |
| Bluetooth mesh clustering | Multi-hop routing/GATT experiments validated on hardware | `tetramesh-transport` research module |
| Hardware-backed identity | Platform keystore APIs available and audited | `tetramesh-transport` identity backend |
| Secure memory zeroisation | Portable zeroisation strategy for job buffers | `tetramesh-runtime` memory module |

---

## 44. Architecture Decision Records

The following records capture the decisions implemented in this repository. Implementation-level decisions are also maintained in `AGENT_DECISIONS.md`.

| ADR | Decision | Rationale |
|-----|----------|-----------|
| **ADR-001** | Strict six-layer separation (A–F) with typed interfaces | Isolates orchestration, scheduling, transport, runtime, security and UI; allows co-located desktop and split Android processes |
| **ADR-002** | TLS 1.3 mutual authentication on all network transports | Prevents passive sniffing and MITM; USB-over-ADB is treated as untrusted TCP |
| **ADR-003** | Mutual authentication is mandatory on both client and server sides | Server-only auth contradicts the peer-to-peer trust model; both sides present certificates |
| **ADR-004** | QR pairing payload carries the full self-signed certificate DER plus fingerprint | Enables self-contained, tamper-evident pinning without a CA |
| **ADR-005** | No CA hierarchy; exact SHA-256 certificate pinning | Self-signed end-entity certs make CA chain validation semantically wrong; pinning gives exact trust |
| **ADR-006** | TMP over TLS for remote dispatch; no new transport protocol | Reuses the defined TMP message vocabulary and framing |
| **ADR-007** | Worker role lives in Android crate; coordinator in desktop crate | Matches deployment split while sharing the runtime executor |
| **ADR-008** | Workload registry compiled into the binary as the allowlist | Prevents runtime tampering and arbitrary remote code execution |
| **ADR-013** | **Native Tetra-Lang Integration Strategy** — compile `resources/tetramesh_tetra_phase.tetra` at build time through the Tetra-Lang parser/typechecker/Rust codegen, wrap generated code in checked `TetraPhaseRuntime` interfaces, use generated lifecycle transitions, phase-bound fold/unfold handles, and labeled superpose, while keeping Rust as the security/scheduling/transport runtime and preserving Rust fallbacks | Genuine compiler-supported phase semantics provide lifecycle and orchestration value without rewriting the mature Rust foundation; fold opacity is not encryption and TLS 1.3 remains the security boundary; generated code stays separated from handwritten source and is reproducible from the `.tetra` source |
| **ADR-M8-01** | Deterministic little-endian binary formats for linear algebra, hashing and compression | Cross-platform determinism, checksum verification and schema validation |
| **ADR-M8-02** | QR payload includes certificate DER; fingerprint verified before pinning | Self-contained pairing with tamper evidence |
| **ADR-M8-03** | Reuse TMP message vocabulary over mutual-TLS framed stream | No protocol duplication; USB and Wi-Fi share one path |
| **ADR-M8-04** | Worker network role in `tetramesh-android`; coordinator in `tetramesh-desktop` | Matches layer ownership and E2E harness |
| **ADR-M8-05** | Measured speedup only (`local_wall_ms / distributed_wall_ms`) | Section 1.6/38.7 honesty requirement; no estimates recorded as measurements |
| **ADR-M8-06** | Execution mode carried in scheduler queue entry | Avoids core model/wire break while honouring form mode |
| **ADR-M8-07** | Physical-device E2E verified through real-TLS loopback harness | No Android hardware/SDK in environment; path fully implemented and host-tested |
| **ADR-M8-08** | Exact-pin rustls verifiers instead of CA chain validation | Accepts only pinned self-signed peers; TLS 1.3 handshake signatures remain verified |
| **ADR-M8-09** | `AuthenticateAck` signature carries certificate fingerprint bytes | Mutual TLS already authenticates; field retained for audit/correlation without wire change |
| **ADR-M8-10** | Unmeasured remote resource fields remain `Option` | Dashboard renders `Unknown`; never fabricates measurements |
| **ADR-M8-11** | Worker TLS config rebuilt per accepted connection | Newly paired peers take effect immediately without restarting listener |
| **ADR-M9-01** | TMP replay protection via monotonic sequence binding | Rejects replay/duplicate/gap; no retransmission window yet |
| **ADR-M9-02** | Bounded decompression and 64 MiB message size ceiling | Rejects zip bombs and oversized payloads without unbounded allocation |
| **ADR-M9-03** | Resource budget enforcement at worker boundary | Rejects oversized input/output and CPU overruns; desktop re-checks results |
| **ADR-M10-01** | Deterministic binary formats for tensor and image operations | Reproducible checksum-verified outputs with strict validation |
| **ADR-M11-01** | TetraKernel dynamic loading via libc `dlopen` matching actual C ABI | Optional acceleration with kill-switch, version/ABI checks and silent software fallback |
| **ADR-M12-01** | Procfs telemetry with honest non-Linux fallback | Real measured counters; unmeasured values stay zero/unknown rather than fabricated |
| **ADR-M12-02** | Recovery history derived from `RecoveryManager` audit entries | Bounded newest-first audit view in dashboard |
| **ADR-TETRA-01** | Build-time compilation of the Tetra-Lang phase kernel by the unmodified compiler | Genuine integration limited to compiler-supported self-contained subset; generated code wrapped with checked `TetraPhaseRuntime`; fold is opacity not encryption; TLS remains security boundary |
| **ADR-M13-01** | AI preprocessing binary formats (`image_to_tensor` CHW f64 scaling; `tokenize_text` whitespace/byte-pair deterministic output) | Deterministic checksum-verified outputs with explicit validation |
| **ADR-M14-01** | Augmentation/padding binary formats (`augment_image` fixed 32-byte header ops; `batch_pad` finite f64 sequences) | Reproducible deterministic preprocessing |
| **ADR-M14-02** | Adaptive placement uses measured outcomes only (EMA weight `samples/(samples+3)`, bounded 512 entries) | No fabricated estimates; static fallback when no samples |
| **ADR-M14-03** | Transport manager failover semantics (ordered selection, bounded attempts, missed-heartbeat threshold 3) | Matches Section 32.4 health/failover requirements |
| **ADR-M15-01** | Multi-worker candidate scoring and distribution strategies; default max 8 active workers | Implements Section 34.3–34.6 star topology and deterministic selection |
| **ADR-M16-01** | Host benchmark/fuzz harness without new external tools (`--quick` labelled smoke; deterministic xorshift corpus) | Works without package installation; results honest and reproducible |
| **ADR-TETRA-02** | Accepted Tetra-Lang compiler improvements P1–P6 (self-contained transition declarations, consistent phase codegen, per-generator sincos state, external runtime mode, phase clear/reset/has, standalone compile tests) | Removes broken external symbol emissions, fixes multi-compile UB, enables genuine TetraMesh lifecycle transitions and shared runtime |
| **ADR-TETRA-03** | TetraMesh lifecycle transitions execute generated Tetra-Lang `transition` declarations after Rust validation | Single validated state machine with genuine compiler-generated transition functions; debug source-phase assertion; fallback direct phase set only for future undeclared edges |
| **ADR-TETRAKERNEL-01** | TetraKernel discovery includes `TK_LIB_PATH` and `~/.local/lib/libtetrakernel.so`; dashboard reports kernel status/library path | Integrates with installed TetraKernel deployment and env.conf without modifying TetraKernel |
| **ADR-DESKTOP-01** | Local pure-Rust launcher fallback with loopback bind + per-launch token + embedded PhaseLink UI; Tauri remains primary when available | Provides a working desktop entry point without WebKit/npm; same backend commands; localhost token prevents unrelated local access |
| **ADR-OLLAMA-01** | Multi-endpoint complete-request Ollama routing with measured health/RTT, bounded per-endpoint queue, bounded timeout/failover, and measured tok/s accounting | Distributes complete inference requests without sharding or kernel changes; unmeasured values stay null; no TetraKernel/Ollama-service/Android modifications |
| **ADR-MONITOR-01** | Honest user-space remote telemetry over existing mutually-authenticated TMP `ResourceRequest`/`ResourceResponse`; optional fields, coordinator sanitisation/bounds, 2 s bounded polling, offline history preservation, local/remote/cluster separation | Remote Android cores are never presented as local Linux CPUs; no kernel/procfs/hotplug changes, no new Android permissions/root/Shizuku, no fabricated values; missing telemetry renders Unknown/Unavailable |
| **ADR-DIST-01** | Row-split combined `matrix_mul` execution uses existing scheduler/transport/executor; deterministic seeded benchmark with fresh input per run, measured medians/overheads, checksum + bit-identical verification; Android cpuidle sysfs and TrafficStats permission-free fallbacks when procfs is SELinux-restricted | Real physical execution verified with honest no-acceleration result; no synthetic performance values, no kernel/TetraKernel/Tetra-Lang changes; benchmark/combined APIs and dashboard visibility additive |

---

## 45. Document Validation

### 45.1 Completeness Checks

- Sections 01–46 are present in order and match the Table of Contents.
- Every TOC anchor corresponds to an existing heading.
- Revision history is append-only and preserves all prior entries.
- Modular `parts/` files concatenate exactly to `Tetra_Mesh__Architecture.md`.
- Appendix A (Native Tetra-Lang Integration) and ADR-013 are present and consistent with Sections 04.8–04.9 and the verified implementation.

### 45.2 Self-Consistency Checks

- Layer map (Section 03) agrees with the module responsibilities in Sections 04–41.
- Cross-references (e.g., Section 04.8, Section 32, Section 34, Section 42) resolve to existing sections.
- Milestone references in Sections 06, 09, 11 and 42 agree with the milestone table.
- Data model names match the wire types and Rust implementations.
- Phase IDs 0–9 are consistent between Section 04, `tetramesh-core`, desktop and Android.

### 45.3 Honesty Checks

- No physical 4D or quantum-computation claim is made for Tetra phases or superpose.
- Fold/unfold is documented as opaque phase-bound mixing, not encryption; TLS 1.3 is the confidentiality boundary.
- Distributed execution is not represented as physical resource pooling.
- Every performance number is labelled measured or target; unmeasured fields render `Unknown`.
- Physical-device, Android NDK/Gradle, frontend-build and `cargo-audit` gaps are explicitly recorded rather than claimed as passing.

### 45.4 Security and Privacy Checks

- Security controls matrix (Section 36.2) covers all listed threat actors.
- Transmitted vs local-only data lists (Section 37) match protocol messages.
- Resource limits, allowlist, mutual TLS and audit logging are documented for each execution path.
- Android permission matrix (Section 20.3) matches the manifest declarations.

### 45.5 Gap Checks

- Known environment blockers are listed in the project blocker log and referenced in Revision History.
- Sections reconstructed from in-document references are marked as such in the revision entry.
- Any unimplemented roadmap operation or future feature is explicitly marked as planned/future.

### 45.6 Validation Procedure

Run `python3 scripts/validate_architecture.py` from the repository root. The
script verifies:

1. Every `parts/*.md` file concatenates byte-for-byte to
   `Tetra_Mesh__Architecture.md`.
2. Section headings `## 01.` through `## 46.` exist exactly once and in order.
3. Every Table of Contents entry resolves to a matching heading anchor.
4. The Revision History contains the full ordered revision set and the
   pre-edit backup files are present with expected names.
5. Required subsections (including 4.8/4.9, 23.7, 25.6, 42–46) exist.
6. No corrupted heading markers (such as `3zemark8`) remain.

The procedure also runs the Rust verification gates:

```bash
cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets
cargo run -p tetramesh-fuzz -- 10000
cargo run --release -p tetramesh-bench -- --quick
```

and, when the desktop integration is installed:

```bash
~/.local/bin/tetramesh --print-kernel
desktop-file-validate ~/.local/share/applications/tetramesh.desktop
```

### 45.7 Validation Record (Revision 2.16)

- **Architecture structure:** Sections 01–46 present in order; all 46 TOC
  anchors resolve; `parts/` concatenation matches `Tetra_Mesh__Architecture.md`
  exactly; corrupted heading `3zemark8` repaired to `38`.
- **TetraMesh workspace:** `cargo build --workspace` clean;
  `cargo test --workspace` **219 passed, 0 failed** (core 5, transport 45,
  runtime 40, scheduler 46, android 40, desktop 33 + launcher 3 + E2E 4,
  fuzz 3, bench 0); TetraMesh workspace crates clippy-clean;
  `cargo build --workspace --release` clean.
- **Fuzz/property:** `cargo run -p tetramesh-fuzz -- 10000` completed 10,000
  deterministic corpus iterations without panic.
- **Benchmarks:** full Section 38.3 minimum-sample host suite measured and
  recorded in `docs/benchmarks.md`; smoke mode labelled separately.
- **Tetra-Lang compiler changes:** accepted P1–P6 applied; compiler/codegen
  tests (41 generator tests) pass, including standalone `rustc` compile tests
  for generated phase kernels and external shared runtime mode; generated
  TetraMesh lifecycle transitions (18 edges) and phase clear/reset/has tests
  pass. Pre-existing unrelated Tetra runtime/security/static-analysis test
  failures are recorded in `AGENT_BLOCKERS.md` and are not claimed as fixed.
- **Desktop integration:** `tetramesh-launcher` release build smoke-tested
  (health, state, job submission, pairing payload), loads installed
  TetraKernel 0.1.0 from `~/.local/lib/libtetrakernel.so`; desktop entry
  validates with `desktop-file-validate`; icon and launcher installed under
  `~/.local` and `~/Desktop/TetraMesh.desktop`.
- **Environment blockers unchanged:** physical Android device/ADB/NDK, Android
  Gradle build, desktop npm/Tauri bundle build, `cargo-audit`, target-hardware
  transport benchmarks.

### 45.8 Traceability Matrix

| Architecture requirement | Implementation | Verification |
|--------------------------|----------------|--------------|
| Phase lifecycle & Tetra-Lang phase subset (Section 04) | `tetramesh-core/src/phase.rs`, `tetra_lang.rs`, `resources/tetramesh_tetra_phase.tetra`, `build.rs` | Core tests (5), generator compile tests (41), E2E phase handle paths |
| Deterministic allowlist executor (Sections 08–09) | `tetramesh-runtime/src/executor.rs`, `resources/workload_registry.json` | Runtime tests (40), fuzz/property corpus |
| PhaseLink scheduling/adaptive placement (Sections 06, 34) | `tetramesh-scheduler/src/{scheduler,adaptive,cost_model,capability,worker,workload}.rs` | Scheduler tests (46) |
| TLS/TMP transport & pairing (Sections 10–14) | `tetramesh-transport/src/{tls,session,pairing,transport,tmp}` | Transport tests (45), E2E |
| Desktop backend & dashboard (Sections 24–32) | `tetramesh-desktop/src/{app,dashboard,telemetry,launcher,launcher_ui.html}` | Desktop tests (33) + E2E (4), launcher smoke test |
| Android worker backend (Sections 15–22) | `tetramesh-android/src/{app,network,shizuku,resources,jni_bridge}.rs` | Android tests (40), real-TLS E2E |
| TetraKernel optional integration (Section 23) | `tetramesh-runtime/src/tetrakernel.rs`, dashboard status, launcher status | Real-library load/ABI layout tests, `--print-kernel` |
| Release hardening (Sections 38–41) | `tetramesh-bench`, `tetramesh-fuzz`, `scripts/`, `.github/workflows/ci.yml`, docs | Full host benchmark suite, 10k fuzz corpus, desktop entry validation |
| Native Tetra-Lang integration appendix (Appendix A, ADR-013) | `resources/tetramesh_tetra_phase.tetra`, `crates/tetramesh-core/{build.rs,src/tetra_lang.rs}`, `scripts/verify_tetra_integration.sh` | `tetra_c` + `rustc` + assertion harness (`TETRA_VERIFY_OK`), core 5 tests, workspace 221 tests |

### 45.9 Validation Record (Revision 2.19)

- **Pre-edit backup:** `docs/architecture_backups/Tetra_Mesh__Architecture.backup_20261223_080513.md` (byte-identical copy, SHA-256 `5bbd88c4e9ed296857b5f829c1771793a14df17ba7a2affedec581c0e9521404`); all `parts/*.md` backed up under `docs/architecture_backups/parts_20261223_080513/`.
- **Additive changes:** Appendix A (`NATIVE TETRA-LANG INTEGRATION`, A.1–A.16), ADR-013 row, TOC entry, Revision 2.19 entry, Section 45.9 record, and revision metadata updates. All prior sections, ADRs, revision entries, Mermaid diagrams, tables, and code blocks remain present; validation compares the updated document against the pre-edit backup.
- **Tetra integration verification:** `./scripts/verify_tetra_integration.sh` compiled `resources/tetramesh_tetra_phase.tetra` through `tetra_c` (read-only sibling source, temporary `CARGO_TARGET_DIR`), compiled generated Rust with `rustc`, executed the assertion harness, and printed `TETRA_VERIFY_OK`.
- **Workspace verification:** `cargo test --workspace` **221 passed, 0 failed** (transport 47, runtime 40, scheduler 46, android 40, desktop 33 + launcher 3 + E2E 4, core 5, fuzz 3); `cargo clippy --workspace --all-targets` TetraMesh crates clean (sibling `tetra` emits pre-existing warnings); `python3 scripts/validate_architecture.py` passed.
- **Environment gates unchanged:** physical-device two-device E2E, clean Android Gradle rebuild, desktop npm/Tauri bundle, `cargo-audit`, and target-hardware transport benchmarks remain recorded blockers.

### 45.10 Validation Record (Revision 2.21)

- **Pre-edit backup:** `docs/architecture_backups/Tetra_Mesh__Architecture.backup_20261223_125855.md` and `docs/architecture_backups/parts_20261223_125855/` (byte-identical copies before edit; SHA-256 `46344887e1b4891a0c5da7ce090c9be2854345dc09ab017f7c69cc56d8f6a4ad`).
- **Additive changes:** Section 25.10, ADR-OLLAMA-01 row, Revision 2.21 entry, Section 45.10 record, and revision metadata updates only; all prior sections, ADRs, revision entries, tables, and Mermaid diagrams preserved.
- **Verification:** `cargo test --workspace` passed (271 tests: transport 51, runtime 41, scheduler 47, android 51, desktop 59 + launcher 3 + E2E 11, core 5, fuzz 3); TetraMesh crates clippy clean; `cargo run -p tetramesh-fuzz -- 10000` completed; `TK_DISABLE=1 cargo run --release -p tetramesh-desktop --example remote_bench` verified mutual-TLS loopback `matrix_mul_512` and `sha256_1mb` checksums; live launcher router smoke passed (`ROUTER_SMOKE_OK`); `python3 scripts/validate_architecture.py` passed.
- **Hardware gate:** physical SM-S901W (`R3CT30DW0YE`) was attached at session start with active ADB tunnels and installed TetraMesh 0.2.0, then physically disconnected before a fresh on-device benchmark/APK smoke; remaining environment gates unchanged.

### 45.11 Validation Record (Revision 2.22)

- **Pre-edit backup:** `docs/architecture_backups/Tetra_Mesh__Architecture.backup_20261223_132844.md` and `docs/architecture_backups/parts_20261223_132844/` (byte-identical copies before edit; SHA-256 `13264b09aa01a0e5c1324890b2e0eafcc9dad0ee2102c39f746b1e6d27a2c5be`).
- **Additive changes:** Section 29.6 (remote telemetry protocol, CPU utilisation calculation, sampling interval, Android limitations, UI integration, security, tests), Section 25.11 (desktop monitoring/tray), Section 14.3 telemetry note, ADR-MONITOR-01 row, Revision 2.22 entry, Section 45.11 record, and revision metadata updates only; all prior sections, ADRs, revision entries, tables, and Mermaid diagrams preserved.
- **Workspace verification:** `cargo test --workspace` — **271 passed, 0 failed** (transport 51, runtime 41, scheduler 47, android 51, desktop 59 + launcher 3 + E2E 11, core 5, fuzz 3); `cargo clippy --workspace --all-targets -- -D warnings` TetraMesh crates clean (sibling `tetra` emits pre-existing warnings); `cargo build --workspace --release` passed.
- **Remote telemetry tests added:** trusted worker connection telemetry and measured CPU/memory bounds; unknown/unpaired worker rejection; worker disconnection marking offline + cluster total update + graph removal; reconnection history preservation; multiple workers; sharing paused/resumed; worker disappearance during active jobs; Android `/proc/stat` delta/per-core parsing, memory/network/temperature parsing and bounds; coordinator missing/invalid telemetry sanitisation.
- **UI/Android verification:** embedded launcher DOM smoke (headless Chrome) rendered TETRAMESH REMOTE RESOURCES with LOCAL RESOURCES / REMOTE RESOURCES / CLUSTER SUMMARY; launcher `/api/state` exposed cluster summary; Kotlin compiled via Gradle; arm64 `libtetramesh.so` cross-built with NDK 26.1 and `app-debug.apk` rebuilt (new build copied to `TetraMesh-debug.apk`).
- **Hardware gate:** no physical Android device was attached to ADB during this revision (`adb devices` empty), so live SM-S901W telemetry/per-core/temperature verification and APK sideload remain pending reconnection. No Linux kernel, `/proc/cpuinfo`, CPU hotplug, TetraKernel internals, or Tetra-Lang compiler internals were modified.

### 45.12 Validation Record (Revision 2.23)

- **Pre-edit backup:** `docs/architecture_backups/Tetra_Mesh__Architecture.backup_20261223_165521.md` and `docs/architecture_backups/parts_20261223_165521/` (byte-identical copies before edit; SHA-256 `f72c7236b167394a9a6e9dbd3d1f54c526718533cb0f101ad904868d2dfd37d6`).
- **Additive changes:** Sections 25.12, 29.7, 38.8, ADR-DIST-01 row, Revision 2.23 entry, Section 45.12 record, and revision metadata updates only; all prior sections, ADRs, revision entries, tables, and Mermaid diagrams preserved.
- **Workspace verification:** `cargo test --workspace -j 4 --no-fail-fast` — **285 passed, 0 failed** (transport 51, runtime 41, scheduler 47, android 56, desktop 62 + launcher 3 + E2E 17, core 5, fuzz 3); `cargo clippy --workspace --all-targets -j 4 -- -D warnings` — TetraMesh crates clean (sibling `tetra` emits pre-existing warnings); `cargo build --workspace --release -j 4` — passed; `node --check` embedded UI script passed.
- **New automated coverage:** combined matrix_mul bit-identical verification, local/remote/combined benchmark correctness, thermal-constrained capacity removal + explicit failure + recovery, disconnect-before-dispatch failure, mock worker drop after JobAccept, telemetry timeout/stops-responding offline handling, cpuidle/TrafficStats/online-CPU fallback parsers, network snapshot fields, and dashboard benchmark state. Mock-server tests are explicitly simulation-based; real-TLS E2E tests use the Android worker backend.
- **Physical SM-S901W validation (executed on connected `R3CT30DW0YE`, Android 16, arm64-v8a, final APK):** target model/serial confirmed before install; rebuilt APK (SHA-256 `cb7cfba242f3e1811bbcc18b05aff12b5b4e8c9d6750c168022e8485535e58fe`) installed and matched installed package hash; worker service/pid/listener 15555 verified; telemetry matched Android memory total (7,571,677,184 B), battery level 95%, thermal zone temperature 31.128 °C, online CPU count 8, and reported bounded CPU/per-core (20.17% aggregate, 8 cores) + network RX/TX rates; distributed 512×512 benchmark (3-run median) measured local 44.97 ms, remote 342.00 ms (worker exec 44.00 ms, dispatch/transfer 298.00 ms), combined 241.51 ms (local half 28.88 ms, remote half 240.13 ms, worker exec 37.00 ms, verification 2.48 ms, orchestration 1.38 ms), speedups 0.131×/0.186×, all checksums verified and combined output bit-identical; physical force-stop/reconnect observed offline within ~0.26 s (graphs cleared, cluster totals updated, completed_jobs preserved at 6) and automatic recovery within ~2.80 s. Results: `/tmp/opencode/physical_validation_512.json`, `/tmp/opencode/physical_disconnect_recovery.json`, script `scripts/validate_physical_device.py`.
- **Android build validation:** `cargo build -p tetramesh-android --target aarch64-linux-android --release --features jni-bridge` passed; `./gradlew assembleDebug --no-daemon` passed. React/Tauri bundle not built because `desktop/node_modules` is absent (limitation reported, not claimed verified).
- **Limitations recorded:** Android 16 denies `/proc/stat` and `/proc/net/dev` to apps, so cpuidle-residency CPU (approximate; differs from shell `/proc/stat` sample timing) and TrafficStats network totals are used honestly; no acceleration claimed for tested workload/transport; no Linux kernel, `/proc/cpuinfo`, CPU hotplug, TetraKernel internals, or Tetra-Lang compiler internals modified.

---

## 46. Open Questions and Risk Register

### 46.1 Open Questions

| ID | Question | Current Position |
|----|----------|------------------|
| **Q1** | What is the minimum physical-device matrix for release E2E validation? | Linux desktop + one Android device over USB and one over Wi-Fi; documented as manual pre-release gate |
| **Q2** | Where should device private keys be persisted on desktop and Android? | Platform-specific secure storage is future work; current implementation keeps identity in memory and documents the gap |
| **Q3** | How should certificate auto-renewal interact with pinned peers? | 365-day validity; renewal requires re-pairing until an approved rotation protocol exists |
| **Q4** | What is the default mDNS discovery window? | 3 seconds (`DEFAULT_DISCOVERY_TIMEOUT`), configurable by caller; manual IP fallback documented |
| **Q5** | What is the MVP maximum worker count per coordinator? | 8 workers in star topology (Section 34.3), configurable |
| **Q6** | When should Shizuku degrade to STANDARD/DEGRADED? | After `MAX_RECONNECT_ATTEMPTS`; unavailable Shizuku never fails core functionality |
| **Q7** | Which desktop bundle formats are required for M16? | `.msi`/`.exe` on Windows and `.AppImage`/`.deb` on Linux via Tauri configuration |
| **Q8** | What dependency-audit policy applies when `cargo-audit` is unavailable? | Manual lockfile review recorded; `cargo-audit` gate deferred until tool installation is approved |
| **Q9** | How should desktop UI run when Tauri/WebKit/npm are unavailable? | Pure-Rust local launcher serves embedded PhaseLink UI on loopback with per-launch token; Tauri remains primary when toolchain is available |
| **Q10** | How should TetraKernel's installed layout be discovered? | Check `TETRAMESH_TETRAKERNEL_PATH`, `TK_LIB_PATH`, `~/.tetramesh`, `~/.local/lib`, `~/.local/share/tetramesh`, `/data/local/tmp`, and cwd; dashboard reports loaded path/features/kill-switch |

### 46.2 Risk Register

| ID | Risk | Likelihood | Impact | Mitigation / Status |
|----|------|------------|--------|---------------------|
| **R1** | Android SDK/NDK/Gradle unavailable in development environment | High | High | Host Rust builds/tests pass; Kotlin mirrors JNI; on-device build deferred and tracked |
| **R2** | Physical Android device/ADB absent; USB E2E not executed on hardware | High | High | Real-rustls loopback harness verifies protocol path; manual hardware run required pre-release |
| **R3** | `cargo-audit` unavailable and package installation not approved | Medium | Medium | Workspace build/test/clippy gates run; manual dependency review; audit gate deferred |
| **R4** | Desktop `node_modules` absent; frontend TypeScript/Vite build not run | Medium | Medium | Types/wrappers reviewed manually; build deferred until dependencies are available |
| **R5** | Device private keys not yet persisted in platform secure storage | Medium | High | Identity generated per session; secure keystore integration is planned future work; no credentials exposed |
| **R6** | Multi-transport failover complexity and state divergence | Medium | Medium | Shared TLS/TMP session path; transport manager health/failover state tracked and tested as it is wired |
| **R7** | mDNS multicast discovery unreliable in sandboxes/some networks | Medium | Medium | Manual IP:port resolution preferred before mDNS; multicast integration test skips honestly when unavailable |
| **R8** | TMP sequence-gap rejection without retransmission window may drop connections on lossy links | Medium | Medium | Connections close on gap; explicit retransmission/ack design deferred (ADR-M9-01) |
| **R9** | Compromised Android app or peer abusing Shizuku/privileged capabilities | Low | High | Narrow capability boundary, local-only audit, kill-switch, mutual TLS pinning, no arbitrary shell |
| **R10** | Crafted job input causing memory/CPU exhaustion or panic | Medium | High | Bounded codec/decompression, input/output/CPU budgets, arbitrary-byte decode tests, non-finite rejection |
| **R11** | Performance targets unverified on target hardware | Medium | Medium | Speedup computed from measured timestamps; benchmark harness and hardware runs tracked for M16 |
| **R12** | Misrepresentation of phase/fold/superpose or distributed execution claims | Low | High | Honest-distinction sections (4.1, 4.8, 45.3) and explicit non-goals; documentation validation gate |
| **R13** | Local launcher HTTP server exposed to other local processes/users | Low | Medium | Binds 127.0.0.1 only; random per-launch token required on every request and compared in constant time; request size/time bounds; no external assets/CORS |
| **R14** | Accepted Tetra-Lang compiler modifications drift from upstream/sibling changes | Medium | Medium | Minimal targeted codegen/runtime changes with backups, unit tests, standalone `rustc` compile tests, and documented decisions; re-verify when Tetra changes |
| **R15** | Pre-existing Tetra runtime/security/static-analysis test failures misread as regressions | Medium | Low | Clearly separated in blocker/progress records; compiler/codegen test suite and generated-code compile tests verified independently |

---

## Appendix A — NATIVE TETRA-LANG INTEGRATION

_Status: verified against the current Tetra-Lang compiler and the TetraMesh workspace (Revision 2.19)._

### A.1 Integration Overview

TetraMesh uses a **hybrid architecture**: Rust remains responsible for TLS 1.3
mutual authentication, transport, scheduling, workload execution, resource
budgets, Android JNI, desktop/UI integration, and security boundaries, while
genuine Tetra-Lang source is compiled at build time to provide the
phase-orchestration kernel used by the desktop coordinator and Android worker.

The integration is deliberately narrow and evidence-based:

- `resources/tetramesh_tetra_phase.tetra` is the hand-authored Tetra source.
- `crates/tetramesh-core/build.rs` runs the Tetra-Lang compiler
  (`Parser::parse_program` → `TypeChecker::check_program` →
  `CodeGenerator::generate`) from the sibling `tetra` crate and writes
  generated Rust to `OUT_DIR/tetramesh_tetra_phase.rs`.
- `crates/tetramesh-core/src/tetra_lang.rs` includes that generated file inside
  a module and exposes checked Rust wrappers through `TetraPhaseRuntime`.
- Desktop and Android job/lifecycle paths call those wrappers; the Rust phase
  engine and all existing runtime/security/transport code remain in place.

```
resources/tetramesh_tetra_phase.tetra
        │  (Parser → TypeChecker → CodeGenerator)
        ▼
OUT_DIR/tetramesh_tetra_phase.rs   (generated, never hand-edited)
        │  include! inside tetra_lang::generated
        ▼
TetraPhaseRuntime (checked Rust API)
        │
        ├── DesktopApp phase transitions / remote job handles
        └── Android worker JobSubmit phase-bound verification
```

### A.2 Verified Compiler Capabilities

The audit compiled real `.tetra` sources through the current `tetra_c` CLI,
compiled the generated Rust with `rustc`, and executed an assertion harness
(`scripts/verify_tetra_integration.sh`, `TETRA_VERIFY_OK`). Capability status:

| Capability | Status | Verified behaviour and limits |
|------------|--------|-------------------------------|
| `@Phase(n)` single-phase annotation | PARTIAL | Verified on `transition` declarations (18 declarations in the TetraMesh source) and with `current_phase()` returning `u32`. `struct@Phase(0)` parses/codegens but emits `use tetra_rt::phase::*` / `#[tetra_phase(...)]` and does not compile standalone without an external runtime. |
| `Phase(n..m)` range | PARTIAL | Accepted in labeled `superpose` (e.g. `Phase(0..2): expr`), but codegen transitions only to the range start and does not enforce the range end. Rejected by the current parser in function/transition signatures. |
| `transition` | VERIFIED | Generates a self-contained Rust function with a debug source-phase assertion and target-phase persistence; all 18 TetraMesh lifecycle edges compile and execute; wrong-phase calls fail the debug assertion. |
| `fold()` / `unfold()` (generic value form) | VERIFIED | Lowers to the phase-bound `MvFolded<T>` carrier; `tetra_c` output compiles standalone; harness verifies fold/unfold round-trip and phase-bound carrier behaviour. This form binds a value to a phase but does not provide scalar opacity. |
| `fold_scalar()` / `unfold_scalar()` / `folded_observe()` | VERIFIED | Generated scalar functions round-trip 64-bit payload bits through the phase/key mixing function; `folded_observe` returns a de-correlated projection, not the payload. Opacity, not encryption. |
| `superpose` (labeled) | VERIFIED | `superpose { Phase(5): a, Phase(6): b, Phase(7): c }` evaluates branches sequentially while switching phase contexts, restores the prior phase, and collapses with `+` (verified `10+20+30 = 60` and phase-id sum `18`). |
| `superpose` (unlabeled) | VERIFIED (compile-only) | Compiles and collapses expressions with `+`; not used by the TetraMesh kernel. |
| `assert_phase` | UNSUPPORTED (source syntax) | The parser has no `assert_phase` production; `tetra_c` reports `Undefined variable: assert_phase`. An AST/codegen path and the internal `mv_phase_assert` runtime helper exist (the latter is used by `continue@Phase` lowering), but TetraMesh does not depend on unsupported surface syntax. |
| `current_phase()` | VERIFIED | Generates `(mv_phase_get() as u32)`; compiles when the function return type is `u32`; harness verifies phase transitions. |
| `phase_transition`, `phase_get`, `phase_write`, `phase_read`, `phase_has`, `phase_clear`, `phase_reset` | VERIFIED | Used in the TetraMesh kernel; phase-local slots are isolated by phase; has/clear/reset semantics verified in the harness and core tests. |
| `jump@Phase(n)`, `continue@Phase(n)`, `break@Phase(n)` | VERIFIED (compile-level) | `jump@Phase(2)` compiles through `tetra_c` + `rustc`; parser/codegen unit tests cover continue/break phase forms; not used by TetraMesh runtime code. |
| `RuntimeMode::{Embedded,External}` + `phase_runtime_source()` | VERIFIED (compiler tests) | Tetra compiler tests cover embedded and external shared-runtime compilation; TetraMesh currently uses the default embedded mode. |

The capability audit did **not** modify the Tetra-Lang compiler or its source
tree. The compiler source already contained the reviewer-accepted P1–P6 changes
recorded in Section 4.9 and Revision 2.16; this revision used that source
read-only (building `tetra_c` in a temporary `CARGO_TARGET_DIR`).

### A.3 Actual Tetra Source Files

- **`resources/tetramesh_tetra_phase.tetra`** (149 lines) — the authoritative
  Tetra-Lang kernel. It declares:
  - phase helpers `tm_phase_enter`, `tm_phase_current`, `tm_phase_write`,
    `tm_phase_read`, `tm_phase_has`, `tm_phase_clear`, `tm_phase_reset`;
  - scalar fold helpers `tm_fold_scalar`, `tm_unfold_scalar`,
    `tm_folded_observe`;
  - all 18 validated lifecycle transitions
    (`tm_idle_to_discovery`, `tm_discovery_to_authentication`,
    `tm_authentication_to_capability`, `tm_capability_to_preparation`,
    `tm_preparation_to_distribution`, `tm_distribution_to_execution`,
    `tm_execution_to_verification`, `tm_verification_to_completion`,
    `tm_completion_to_idle`, the four cancel-to-idle edges, the three
    to-recovery edges, `tm_recovery_to_distribution`, and
    `tm_recovery_to_idle`);
  - labeled superposition helpers `tm_superpose_phase_sum` and
    `tm_superpose_phase_ids` over phases 5, 6, and 7.
- **`crates/tetramesh-core/build.rs`** — build-time compiler driver; writes the
  generated file and appends public Rust wrappers.
- **`crates/tetramesh-core/src/tetra_lang.rs`** — `PhaseBoundHandle`,
  `FoldError`, `TetraPhaseRuntime`, `job_phase_key`, and core integration
  tests.
- **`crates/tetramesh-desktop/src/app.rs`** — desktop lifecycle transitions and
  remote-job phase-bound handles.
- **`crates/tetramesh-android/src/network.rs`** — Android worker `JobSubmit`
  phase-bound verification and phase-local slot cleanup.
- **`scripts/verify_tetra_integration.sh`** — reproducible CLI compiler + rustc
  + execution harness verification.

### A.4 Compiler Invocation

The production build uses the compiler as a Cargo build dependency:

```toml
# crates/tetramesh-core/Cargo.toml
[build-dependencies]
tetra = { path = "../../.." }
```

`build.rs` performs the full compiler pipeline and emits the generated Rust into
`OUT_DIR`; `cargo:rerun-if-changed` is registered for the `.tetra` source. The
build fails closed if the Tetra source fails to parse or typecheck.

The standalone audit and regression script is:

```bash
# Builds tetra_c in a temporary target directory so the sibling Tetra repo
# remains read-only at the source level, then compiles and executes the
# generated Rust assertion harness.
./scripts/verify_tetra_integration.sh
```

Expected successful tail:

```text
Compiled .../resources/tetramesh_tetra_phase.tetra -> .../tetramesh_tetra_phase.rs
TETRA_VERIFY_OK
```

### A.5 Generated Rust Integration

The generated Rust is self-contained and thread-local: it defines
`MV_CURRENT_PHASE`, `MV_PHASE_STORE`, `mv_phase_*` helpers, `MvFolded<T>`,
`MvPhaseGuard`, `mv_fold_scalar` / `mv_unfold_scalar` / `mv_folded_observe`,
and the generated transition/superpose functions. `build.rs` strips crate-level
inner attributes (`#![...]`) so the file can be included inside a module, then
appends public wrappers such as `tetra_phase_enter`,
`tetra_lifecycle_transition`, `tetra_fold_scalar`, `tetra_unfold_scalar`, and
`tetra_superpose_phase_sum`.

`tetra_lang.rs` includes the generated file as:

```rust
mod generated {
    include!(concat!(env!("OUT_DIR"), "/tetramesh_tetra_phase.rs"));
}
```

Generated code is never edited by hand; it is regenerated by Cargo whenever the
`.tetra` source changes. The module carries scoped `allow` attributes for
generated-code warnings; handwritten TetraMesh crates remain clippy-clean.

### A.6 Phase Orchestration Integration

- The authoritative Rust phase model is `tetramesh_core::Phase` (IDs 0–9).
  `DesktopApp::advance_phase` validates an edge with
  `Phase::valid_transitions()` before changing session state.
- After validation, desktop calls
  `TetraPhaseRuntime::apply_lifecycle_transition(from, to)`. That wrapper syncs
  the generated source phase with `tetra_phase_enter(from)` and invokes the
  generated `tetra_lifecycle_transition(from, to)` dispatcher, which executes
  the matching Tetra-Lang `transition` declaration (including its debug
  source-phase assertion). If an edge is not declared, it falls back to
  `enter_phase(to)`; the Rust lifecycle validation remains authoritative.
- The desktop Phase Explorer records the transition trail and live
  `fold_handles_active` count.
- The Android worker uses generated phase-bound verification on incoming
  `JobSubmit` messages and clears its phase-5 local slot after verification.

### A.7 Fold/Unfold Integration

`TetraPhaseRuntime::fold_u64_bits(value, bound_phase, key)` transitions to the
bound phase, calls the generated `fold_scalar` (carrying the 64-bit payload
bit-exactly through an `f64`), obtains the `folded_observe` diagnostic
projection, restores the prior phase, and returns a `PhaseBoundHandle`.

`unfold_u64_bits(&handle, key)` checks the current generated phase against the
handle's bound phase before calling `unfold_scalar`; a mismatch returns
`FoldError::PhaseMismatch` without unfolding. The deterministic handle key
`job_phase_key(session_id, job_id)` XORs the first eight bytes of the session
and job IDs; it is an opacity/correlation handle key, not a transport secret.

Security boundary: this fold/unfold is **opaque phase-bound mixing, not
encryption, authentication, or key exchange**. TLS 1.3 mutual authentication and
certificate pinning remain the confidentiality/integrity boundary (Section 10.6
and Section 36). Phase-local memory is thread-local application state, not
hardware isolation.

### A.8 Superpose Integration

`tm_superpose_phase_sum` and `tm_superpose_phase_ids` in the Tetra source use
labeled `superpose { Phase(5): ..., Phase(6): ..., Phase(7): ... }`. The
generated code saves the prior phase, transitions into each labeled phase in
order, evaluates the branch, restores the prior phase, and collapses branch
values with `+`.

Tests assert `superpose_phase_sum(10, 20, 30) == 60`, the observed phase-id sum
`5 + 6 + 7 == 18`, and that the prior phase is restored. This is deterministic
sequential phase-context evaluation, **not quantum computation and not
automatic parallel/multi-core execution**. TetraMesh uses it as a compiler
semantics self-check and benchmark; job placement/concurrency remains in the
Rust scheduler and Tokio runtime.

### A.9 Runtime Interfaces

| Interface | Kind | Purpose |
|-----------|------|---------|
| `TetraPhaseRuntime::enter_phase(Phase) -> Option<Phase>` | wrapper | Set generated thread-local phase; return previous known phase |
| `TetraPhaseRuntime::current_phase() -> Option<Phase>` | wrapper | Read generated phase mapped to `Phase` |
| `TetraPhaseRuntime::apply_lifecycle_transition(Phase, Phase) -> bool` | wrapper | Execute generated transition declaration for a validated edge |
| `TetraPhaseRuntime::fold_u64_bits(u64, Phase, u64) -> PhaseBoundHandle` | wrapper | Create phase-bound opaque handle |
| `TetraPhaseRuntime::unfold_u64_bits(&PhaseBoundHandle, u64) -> Result<u64, FoldError>` | wrapper | Checked phase-bound unfold |
| `TetraPhaseRuntime::phase_local_write/read/has/clear/reset` | wrappers | Phase-local slot lifecycle |
| `TetraPhaseRuntime::superpose_phase_sum(u64, u64, u64) -> u64` | wrapper | Labeled superpose collapse |
| `TetraPhaseRuntime::superpose_phase_id_sum() -> u64` | wrapper | Generated superpose semantics self-check |
| `PhaseBoundHandle { bound_phase, bits, observation }` | type | Opaque handle plus diagnostic projection |
| `FoldError::{PhaseMismatch, InvalidPhase}` | error | Explicit phase-mismatch/invalid-phase diagnostics |
| `job_phase_key(&SessionId, &JobId) -> u64` | helper | Deterministic local handle key |

All generated state is thread-local; synchronous operations restore the prior
phase before returning. TetraMesh does not rely on thread-local phase state for
cross-thread session correctness.

### A.10 Compatibility Requirements

- **Compiler source:** sibling `tetra` crate at `../../..` relative to
  `crates/tetramesh-core`, exposed via `Parser`, `TypeChecker`, and
  `CodeGenerator` Rust APIs. The current source includes accepted P1–P6 changes
  (Revision 2.16); this revision made no Tetra-Lang or TetraKernel source
  changes.
- **Rust toolchain:** workspace edition 2021; build script uses `OUT_DIR` and
  fails closed on parse/typecheck errors.
- **Phase mapping:** TetraMesh uses phase IDs 0–9 matching `Phase`; generated
  `phase_get()` returns `u64`, while `current_phase()` codegen casts to `u32`.
- **Generated runtime:** embedded/self-contained thread-local mode is used by
  default; no external `tetra_rt` crate is required for the TetraMesh kernel.
  `RuntimeMode::External` and `phase_runtime_source()` exist in the compiler but
  are not yet used by TetraMesh.
- **Platforms:** the same `build.rs` runs for host desktop and Android
  cross-compilation; generated code has no platform-specific dependencies.
- **Reproducibility:** `./scripts/verify_tetra_integration.sh` builds `tetra_c`
  in a temporary target directory and verifies compilation and execution.

### A.11 Security Considerations

- Fold/unfold is **not encryption** and must never replace TLS 1.3 or be used
  for secret storage; the generated mixing is deterministic and keyed only for
  opacity/phase binding.
- Phase-local memory and generated phase state are thread-local software
  constructs, not a security sandbox or hardware isolation boundary.
- No arbitrary code execution is introduced: the only compiled Tetra source is
  the repository-controlled `.tetra` file; job execution remains restricted to
  the compiled-in workload allowlist with input/output/CPU budgets.
- The build-time compiler dependency is path-pinned in the workspace; compiler
  source changes require explicit review, backups, and tests (Risk R14).
- Generated code is kept separate from handwritten source and is never patched
  manually; `tetra_lang::generated` warning allowances are scoped to generated
  code only.
- Existing security checks (mutual TLS, certificate pinning, TMP sequence
  validation, bounded decoding, resource guards) remain unchanged and tested.

### A.12 Performance Measurements

Measured with `crates/tetramesh-bench` on Linux x86_64, 8 logical CPUs, release
build (2026-12-22), recorded in `docs/benchmarks.md`:

| Benchmark | Iterations | min_ms | mean_ms | max_ms |
|-----------|-----------:|-------:|--------:|-------:|
| `bm_matrix_mul_1024` | 50 | 580.8970 | 764.5341 | 2044.3441 |
| `bm_sha256_1mb` | 100 | 4.1188 | 4.4126 | 5.7101 |
| `bm_zlib_compress_10mb` | 30 | 19.3254 | 21.0209 | 23.9666 |
| `bm_tmp_roundtrip` | 1000 | 0.0011 | 0.0012 | 0.0241 |
| `bm_tetra_phase_fold_unfold` | 10000 | 0.0000 | 0.0000 | 0.0167 |

A separate 1-iteration `--quick` smoke run is recorded in the same file and is
labelled as smoke data, not the Section 38.3 minimum-sample suite. These are
host measurements, not target-hardware release measurements; no claim of
TetraKernel acceleration or Tetra-vs-Rust speedup is made without a dedicated
comparative benchmark. USB/Wi-Fi transport and physical-device benchmarks remain
hardware-gated.

### A.13 Rust Fallback Implementation

Rust remains the reliable foundation:

- `crates/tetramesh-core/src/phase.rs` defines the authoritative phase enum,
  transition validation, and state machine.
- `TetraPhaseRuntime::apply_lifecycle_transition` falls back to
  `enter_phase(to)` if a future validated edge is not yet declared in Tetra.
- Workload execution, scheduling, recovery, resource budgets, TLS/TMP
  transport, Android JNI, dashboard telemetry, and the local launcher are
  implemented in Rust and are not replaced by Tetra.
- Optional TetraKernel acceleration has an unconditional pure-Rust software
  fallback (Section 23.5); Tetra integration does not make the application less
  reliable, and all existing tests continue to pass.

### A.14 Integration Tests

- `cargo test -p tetramesh-core` — 5 tests pass, including generated phase
  transition/memory isolation, phase-bound fold/unfold and wrong-phase
  rejection, all 18 lifecycle transitions, phase-local has/clear/reset, and
  labeled superpose switching/restoration.
- `cargo test --workspace` — **221 passed, 0 failed** (core 5, transport 47,
  runtime 40, scheduler 46, android 40, desktop 33 + launcher 3 + E2E 4, fuzz 3,
  bench 0).
- `./scripts/verify_tetra_integration.sh` — compiles
  `resources/tetramesh_tetra_phase.tetra` through `tetra_c`, compiles the
  generated Rust with `rustc`, executes the assertion harness, and prints
  `TETRA_VERIFY_OK`.
- Real-TLS desktop ↔ Android worker E2E tests exercise the coordinator and
  worker phase-bound job path; the Android crate unit tests cover worker job
  budget/phase behaviour.
- `cargo run -p tetramesh-fuzz -- 10000` — 10,000 deterministic corpus
  iterations completed without panic (recorded in `docs/benchmarks.md`).
- `python3 scripts/validate_architecture.py` — verifies parts concatenation,
  sections, TOC anchors, appendix, ADR-013, revision history, and preserved
  document structure.

### A.15 Known Limitations

- The sibling Tetra-Lang compiler source already carries the accepted P1–P6
  changes recorded in Section 4.9/Revision 2.16; this revision did not modify
  Tetra-Lang or TetraKernel source. Compiler drift from upstream is tracked as
  Risk R14.
- `assert_phase` surface syntax is unsupported by the current parser; the
  internal `mv_phase_assert` helper is available only through lowered constructs
  such as `continue@Phase`.
- `Phase(n..m)` ranges are not enforced at runtime; codegen uses the range start
  in labeled superpose and rejects ranges in several signature positions.
- Phase-annotated structs/types do not compile standalone with the embedded
  runtime (they emit external `tetra_rt` references); TetraMesh does not use
  them.
- Generated phase state is thread-local; no cross-thread phase context
  propagation is implemented.
- Labeled superpose is sequential deterministic evaluation; it is not parallel
  execution or quantum computation.
- Fold/unfold is opacity/phase binding, not encryption.
- Generated-code warning allowances are scoped to the generated module; the
  sibling Tetra crate emits its own pre-existing build warnings.
- Physical-device two-device E2E, Android Gradle rebuild in a clean
  environment, desktop npm/Tauri bundle build, `cargo-audit`, and target-hardware
  transport benchmarks remain environment/approval gates (see
  `AGENT_BLOCKERS.md`).

### A.16 Remaining Research Questions

1. Should P7 diagnostics be implemented so unsupported phase constructs fail
   with clear compiler errors instead of generated-code errors?
2. Should TetraMesh adopt `RuntimeMode::External` with a single shared runtime
   module across generated Tetra sources, and what symbol-visibility boundaries
   would that require?
3. Should `assert_phase` gain a parser/typechecker surface syntax, and how
   should it interact with Rust-side lifecycle validation?
4. What runtime semantics should `Phase(n..m)` ranges have (allowed phases,
   transition bounds, diagnostics)?
5. Can phase-annotated structs/types be made self-contained and useful for
   phase-scoped job payloads without weakening the Rust security model?
6. How should thread-local generated phase state be propagated or isolated
   across Tokio worker threads and Android JNI calls?
7. What comparative benchmark would establish Tetra-generated transition/fold
   overhead versus a pure-Rust implementation on desktop and target Android
   hardware?
8. What is the policy for syncing accepted P1–P6 compiler changes with upstream
   Tetra-Lang and preventing silent drift?

---

## Revision History

### Revision 2.23 — Physical Android Validation, Combined Benchmark Execution and Recovery Verification

- [x] Validated physical Samsung SM-S901W (`R3CT30DW0YE`, Android 16, arm64-v8a): confirmed target identity before install, installed rebuilt APK (hash matched), verified worker service/native library operation and mutual-TLS USB connection, and confirmed real remote `matrix_mul` computation with verified results.
- [x] Added deterministic local/remote/combined `matrix_mul` execution (`combined.rs`, `submit_combined_job`) using existing scheduler/transport/executor; combined splits rows concurrently local/remote, verifies half checksums/phase handles, assembles output and compares bit-for-bit with local reference.
- [x] Added reproducible `run_benchmark` (fresh deterministic seed per run, medians, separated worker exec/dispatch-transfer/verification/orchestration overhead, honest speedups) plus `BenchmarkReport` dashboard state, launcher `/api/benchmark` + `/api/submit_combined`, Simple Mode/React benchmark panel, and `scripts/validate_physical_device.py`.
- [x] Added permission-free Android 16 fallbacks: cpuidle sysfs idle-delta per-core/aggregate CPU sampling when `/proc/stat` is SELinux-denied, TrafficStats cumulative network RX/TX fallback when `/proc/net/dev` is denied, and online CPU count from `/sys/devices/system/cpu/online`; live telemetry verified against Android memory/battery/thermal/online-CPU diagnostics.
- [x] Propagated live thermal/battery/memory telemetry into scheduler capability snapshots; added E2E/mock tests for thermal capacity removal/recovery, disconnect before dispatch, worker drop after JobAccept, telemetry timeout/stops-responding, and benchmark/combined verification. Physical force-stop/reconnect verified offline graph removal, cluster updates, history preservation, and automatic recovery.
- [x] Measured physical 512×512 benchmark (3-run median, final APK): local 44.97 ms, remote 342.00 ms (worker 44.00 ms), combined 241.51 ms (verification 2.48 ms); speedups 0.131×/0.186× with all checksums verified — no acceleration claimed. Verified 285 workspace tests pass, Clippy clean, release build, Android arm64/Gradle build; React/Tauri bundle unbuilt due missing node_modules.
- [x] Updated architecture Sections 25.12, 29.7, 38.8, ADR-DIST-01, Section 45.12, revision metadata; backup `docs/architecture_backups/Tetra_Mesh__Architecture.backup_20261223_165521.md`; validation passes.

### Revision 2.22 — Remote CPU/Resource Monitoring and Optional Tray Model

- [x] Extended TMP `ResourceMetrics` with optional backward-compatible telemetry (aggregate/per-core CPU, total/available/utilisation memory, network rates, battery/thermal, temperature, active/completed/failed jobs, execution time); coordinator sanitises and bounds all values and never fabricates missing data.
- [x] Added permission-free Android telemetry sampler (`crates/tetramesh-android/src/telemetry.rs`): `/proc/stat` aggregate/per-core delta utilisation, `/proc/meminfo`, `/proc/net/dev`, sysfs thermal zone + public battery-temperature broadcast fallback; no root/Shizuku/new permissions; honest `None`/empty on restricted devices.
- [x] Automatic connect telemetry request + bounded 2 s polling (1.5 s timeout, busy-channel and paused-sharing skip) in launcher and Tauri loop; disconnect/transport failure marks offline, removes active CPU graphs, preserves historical metrics/counters, updates cluster totals; reconnect restores online and preserves history; scheduler deregisters disappeared workers.
- [x] Desktop dashboard model/UI: **TETRAMESH REMOTE RESOURCES** panel with LOCAL RESOURCES / REMOTE RESOURCES / CLUSTER SUMMARY in embedded launcher Simple Mode and React mirror; per-device fields/graphs/offline state; Advanced Resource Monitor updated; optional pure-Rust tray model with sharing/workers/jobs/connection status and Open/Pause/Resume actions.
- [x] Expanded the real-TLS E2E suite to 11 tests (6 new: trusted telemetry, unknown worker rejection, disconnect, reconnect, sharing paused/resumed, disappearance during active job; multiple-worker test extended with per-device telemetry assertions), plus coordinator sanitisation/bounds tests, Android telemetry parser tests, and tray tests. Verified 271 workspace tests pass, Clippy clean, release build, headless UI smoke, Kotlin Gradle compile, arm64 native build/APK rebuild.
- [x] Updated architecture Sections 29.6, 25.11, 14.3 note, ADR-MONITOR-01, Section 45.11, and revision metadata; backup `docs/architecture_backups/Tetra_Mesh__Architecture.backup_20261223_132844.md`; physical SM-S901W telemetry remains pending reconnection.

### Revision 2.21 — Recovery Verification and Multi-Endpoint Ollama Request Routing

- [x] Recovered project state and verified host-side functionality: workspace tests (271 passed, 0 failed), TetraMesh crate clippy clean, 10,000-iteration fuzz corpus, and real mutual-TLS loopback remote benchmark (`matrix_mul_512`, `sha256_1mb`, checksums verified).
- [x] Verified physical-device status: SM-S901W (`R3CT30DW0YE`) was attached at session start with ADB forwards/reverse active and installed TetraMesh 0.2.0; the device physically disconnected mid-session, so fresh on-device baseline/APK reinstall remain pending reconnection.
- [x] Implemented `crates/tetramesh-desktop/src/ollama_router.rs`: env-configured endpoint registry, measured `/api/tags` health/RTT probing with TTL cache, latency/round-robin/ordered strategies, bounded per-endpoint concurrency queue, bounded timeout/failover, and measured per-endpoint tok/s accounting; wired launcher endpoints (`/api/ollama/endpoints`, `/api/ollama/probe`, routed `/api/ollama/generate`) and embedded dashboard panel.
- [x] Added 10 router tests with mock HTTP servers (including failover, timeout, queue serialization, no fabricated eval metadata) and verified via isolated module run (14 passed) and live launcher smoke (`ROUTER_SMOKE_OK`); no TetraKernel, Tetra-Lang, system Ollama, or Android runtime changes.
- [x] Updated architecture Section 25.10, ADR-OLLAMA-01, validation record 45.10, and revision metadata; backup `docs/architecture_backups/Tetra_Mesh__Architecture.backup_20261223_125855.md`; validation passes.

### Revision 2.20 — USB Auto-Connect, Rename, QR Reliability, Laptop Boost, Select-All and Benchmarks

- [x] Fixed QR scanning reliability: error-correction L, 4-module quiet zone, larger QR displays (desktop 420 px, PyQt 360 px, Android 300 dp), ZXing core decode verification; Android QR-only scan options.
- [x] Fixed automatic USB pairing/connect: desktop ADB reverse/forward auto-tick with timeout, raw-socket phone pairing poll with scoped loopback cleartext config, desktop fingerprint-change re-pinning; verified `workers_connected=1` with USB transport.
- [x] Added connected-device banner + rename on Android and desktop (`/api/rename_device`, persisted peer alias); verified rename on both sides.
- [x] Added mega boost UI: Select all applications, Clear, Select all process/workload profiles, Autopilot toggle, per-app Boost; phone-initiated **Boost Connected Laptop** via scoped `control_token` + `/api/peer_boost` fixed allowlisted warmup/benchmark.
- [x] Added before/after benchmark settings: Android TetraKernel arena benchmark and desktop 1 MiB transform benchmark with warmup metrics, exposed in Android UI, desktop dashboard and PyQt panel.
- [x] Updated architecture Sections 25.9 and revision metadata; backup `Tetra_Mesh__Architecture.md.backup-pre-m2.20`; validation passes.

### Revision 2.19 — Native Tetra-Lang Integration Appendix and Verification

- [x] Added **Appendix A — NATIVE TETRA-LANG INTEGRATION** to `parts/15_roadmap_risk.md` and regenerated `Tetra_Mesh__Architecture.md`, covering integration overview, verified compiler capabilities (VERIFIED/PARTIAL/UNSUPPORTED), actual Tetra source, compiler invocation, generated Rust integration, phase orchestration, fold/unfold, superpose, runtime interfaces, compatibility, security, measured performance, Rust fallback, integration tests, known limitations, and remaining research questions.
- [x] Added **ADR-013: Native Tetra-Lang Integration Strategy** to Section 44 (verified absent before insertion); preserved ADR-001–ADR-008 and all existing ADR-M/TETRA/TETRAKERNEL/DESKTOP/PYQT/ANDROID records.
- [x] Added `scripts/verify_tetra_integration.sh`: compiles `resources/tetramesh_tetra_phase.tetra` via `tetra_c` using a temporary `CARGO_TARGET_DIR` (Tetra source read-only), compiles generated Rust with `rustc`, executes an assertion harness covering phase transitions/memory, fold/unfold, phase-local lifecycle, all 18 lifecycle transitions, and labeled superpose; verified `TETRA_VERIFY_OK`.
- [x] Updated `scripts/validate_architecture.py` to validate Appendix A, ADR-013, Revision 2.19, and the new TOC anchor.
- [x] Verification this revision: `cargo test --workspace` **221 passed, 0 failed**; `cargo clippy --workspace --all-targets` TetraMesh crates clean (sibling Tetra emits pre-existing warnings); `scripts/verify_tetra_integration.sh` passed; `python3 scripts/validate_architecture.py` passed; backup preserved at `docs/architecture_backups/Tetra_Mesh__Architecture.backup_20261223_080513.md` (SHA-256 verified before edit).
- [x] No Tetra-Lang or TetraKernel source files were modified in this revision.

### Revision 2.18 — TetraMesh Android APK, QR/IP-Key/USB Pairing, Autopilot Boost

- [x] Android app branded **TetraMesh** (label, version 0.2.0) and integrated with TetraKernel (`libtetrakernel.so` + `io.tetrakernel.NativeBridge`) alongside `libtetramesh.so` (ARM64); fixed pre-existing Kotlin JNI overload collisions and downgraded kotlinx-serialization to 1.6.2 for Kotlin 1.9.25.
- [x] Added auto-listener (port 15555 fallback ephemeral), pairing payload/QR generation (ZXing), camera QR scanning (zxing-android-embedded; CAMERA explicitly approved), pairing key paste, USB prompt, and Wi-Fi/Bluetooth auto-setup (BLE advertise/scan; data transport remains separate milestone and is reported honestly).
- [x] Added `BoostManager` with automatic TetraKernel warmup, autopilot/boost toggles, advanced launchable-app selector and per-app Boost launch; no cross-process injection (honest allowlist boundary preserved).
- [x] Desktop launcher: added vendored `qrcode.js`/`jsQR.js` QR rendering and browser camera scanning, `/api/pair_connect`, `/api/usb_devices`, `/api/usb_connect`, IP+key manual pairing, and PyQt6 dashboard QR/pair/USB controls.
- [x] Built and verified `TetraMesh-debug.apk` (21 MiB, v2 signed, arm64-v8a, libtetramesh.so + libtetrakernel.so); sideloaded via ADB to connected Samsung device; worker service running, listener on 15555, all declared runtime permissions including Shizuku API_V23 granted via ADB.
- [x] Updated architecture Sections 20.6, 25.8 and backups (`Tetra_Mesh__Architecture.md.backup-pre-m2.18`); validation script passes with revisions 2.1–2.18.

### Revision 2.17 — PyQt6 TetraKernel Dashboard Integration

- [x] Patched the installed PyQt6 TetraKernel tray/dashboard (`~/.local/bin/tkd`) via `scripts/integrate_tkd_tetramesh.py` with a `TetraMeshClient`, a live TetraMesh × TetraKernel PhaseLink panel (status, operation/input/mode, submit job, open PhaseLink dashboard), tray action, mesh-overlay claw-T icon, and updated window/tray titles; backup preserved at `~/.local/bin/tkd.backup-pre-tetramesh`.
- [x] Restarted the TetraKernel daemon; verified new window `TetraKernel × TetraMesh Elite Dashboard` is live and the integrated client starts the loopback launcher, reads state, submits a `blake3` job, and verifies the checksum.
- [x] User-level install only (no sudo/privileged commands required); TetraKernel source repository unchanged.
- [x] Architecture updated additively with Section 25.7; backup `Tetra_Mesh__Architecture.md.backup-pre-m2.17`; validation script passes (46 sections, 46 TOC anchors, revisions 2.1–2.17).

### Revision 2.16 — Accepted Tetra-Lang Compiler Improvements, Desktop Integration, Architecture Completion

- [x] **Accepted Tetra-Lang proposals applied (P1–P6):** self-contained `transition` declarations (persist target phase, debug source assertion), consistent inline phase codegen (`phase_id_expr`, `fold`/`unfold` via `MvFolded<T>`, `jump`/`continue`/`assert_phase`/`current_phase`/`->@Phase`), per-generator `sincos_emitted` (removed `static mut` UB), `RuntimeMode::{Embedded,External}` + `phase_runtime_source()`, `phase_has`/`phase_clear`/`phase_reset` builtins, standalone `rustc` compile tests, and `for (item in collection)` parser fix. Backups of edited Tetra files retained under `/tmp/opencode/tetra_pre_apply_backup/`. Pre-existing unrelated Tetra runtime/security/static-analysis test failures documented, not claimed fixed.
- [x] **TetraMesh genuine integration extended:** `resources/tetramesh_tetra_phase.tetra` declares all 18 validated lifecycle transitions and phase-local clear/reset/has helpers; `DesktopApp::advance_phase` executes generated Tetra-Lang transition declarations after Rust validation; Android worker clears its phase-5 job context slot; core tests cover all lifecycle edges and phase-local memory lifecycle.
- [x] **TetraKernel integration:** library discovery includes `TK_LIB_PATH` and `~/.local/lib/libtetrakernel.so`; `TetraKernel::library_path()` exposed; dashboard `TetrakernelStatus` reports availability/version/path/features/kill-switch; ABI layout test against read-only `tetrakernel.h`.
- [x] **Desktop launcher & installation:** added pure-Rust `tetramesh-launcher` local dashboard server (127.0.0.1-only, per-launch token, embedded PhaseLink UI, full backend command coverage) and generated TetraMesh × TetraKernel icon; `scripts/install_desktop_integration.sh` installed launcher wrapper (`~/.local/bin/tetramesh`), icon (`~/.local/share/icons/tetramesh.png` + hicolor sizes), desktop entry (`~/Desktop/TetraMesh.desktop`), and application menu entry (`~/.local/share/applications/tetramesh.desktop`); `desktop-file-validate` passes; launcher loads installed TetraKernel 0.1.0 and executes a verified job.
- [x] **Architecture completion:** repaired corrupted heading `3zemark8` → `38`; added Sections 4.9, 23.7, 25.6, 42.5–42.7, 43.1–43.2, expanded ADR/validation/risk/open-question registers, and added `scripts/validate_architecture.py`; all 46 TOC anchors resolve and `parts/` concatenation matches the master document exactly. Pre-edit backups: `Tetra_Mesh__Architecture.md.backup-pre-m2.16` and `/tmp/opencode/parts_backup_pre_m2.16/`.
- [x] Verification: `cargo test --workspace` **219 passed, 0 failed** (core 5, transport 45, runtime 40, scheduler 46, android 40, desktop 33 + launcher 3 + E2E 4, fuzz 3, bench 0); TetraMesh crates clippy-clean; `cargo build --workspace --release` clean; fuzz 10,000 iterations; full host benchmark suite recorded in `docs/benchmarks.md`; launcher smoke test passed.
- [ ] Environment-blocked gates unchanged: physical Android device/ADB/NDK, Android Gradle build, desktop npm/Tauri bundle build, `cargo-audit`, target-hardware transport benchmarks.

### Revision 2.15 — TLS 1.3 Enforcement, TetraKernel ABI Layout Verification, Proposal Staging

- [x] Restricted rustls client/server configurations in `tetramesh-transport/src/tls.rs` to TLS 1.3 only (Sections 10.6, 36.7); existing mutual-TLS/TMP tests pass.
- [x] Verified `tetramesh-runtime/src/tetrakernel.rs` C ABI structs against the read-only TetraKernel public header (`tetra_kernel/android/app/src/main/jni/include/tetrakernel.h`): added layout/offset test for telemetry structs and ring header (sizes 40/40/40/128/248), header constants (`TK_MEMO_MAX_BYTES`, `TK_ERR_NOTFOUND`, ring flags), and used the named not-found constant.
- [x] Confirmed Tetra-Lang compiler source inspection (`/home/daniel/Desktop/Code/Tetra/src/compiler`) and staged reviewable Tetra-Lang modification proposals at `docs/proposals/tetra_lang_modifications.md` (mirror `/tmp/opencode/tetra_lang_modifications.md`); **no Tetra-Lang or TetraKernel files modified**.
- [x] Verification: workspace tests **214 passed, 0 failed**; TetraMesh workspace crates clippy-clean; `cargo build --workspace --release` clean.
- [ ] Environment-blocked gates unchanged: physical Android device/ADB, Android SDK/NDK/Gradle, desktop npm build, `cargo-audit`, target-hardware transport benchmarks.

### Revision 2.14 — Topology Map, Tetra-Lang Phase Sync, Full Host Benchmark Suite

- [x] Added `TopologyState` (coordinator node, worker nodes, transport edges, aggregate cluster stats) to the desktop dashboard model, populated from live connections, with TypeScript mirror types and a React `TopologyMap` SVG component (Section 34.7).
- [x] Extended genuine Tetra-Lang integration: desktop `advance_phase` synchronizes the generated phase state with the validated session lifecycle; Android worker `JobSubmit` verification exercises generated phase-local memory (`phase_write`/`phase_read`) in addition to phase-bound fold/unfold (Section 4.8).
- [x] Ran the full Section 38.3 minimum-sample benchmark suite on the development host (matrix 50 iterations, sha256 100, zlib 30, TMP 1000, Tetra phase 10000) and recorded the measured results in `docs/benchmarks.md`; smoke results retained separately. Target-hardware/transport benchmarks remain hardware-gated.
- [x] Verification: workspace tests **213 passed, 0 failed**; TetraMesh workspace crates clippy-clean; fuzz corpus 10,000 iterations passed without panic.
- [ ] Environment-blocked gates unchanged: physical Android device/ADB USB run, Android SDK/NDK/Gradle build, desktop `npm install`/bundle build, `cargo-audit`, target-hardware transport benchmarks.

### Revision 2.13 — M15 Multi-Device Expansion and M16 Release Hardening

Implementation work completed and verified:

- [x] **M15 Multi-Device Scheduling:** added `CandidateWorker`/`MultiWorkerSchedulingDecision`, weighted candidate scoring (`speedup*0.5 + capability*0.3 + trust*0.2`), and distribution strategies `BestWorker`, `RoundRobin`, `LeastLoaded`, `DataLocal`, and `Custom` callback in `tetramesh-scheduler`; scheduling decisions now expose candidate lists and reasons.
- [x] **M15 Topology Governance:** default max 8 active workers with `try_register_worker` enforcement (re-registration allowed, deregistered workers free slots); desktop connection path rejects workers beyond the limit before mutating state; `mark_job_dispatched` feeds active-job counts used by `LeastLoaded`.
- [x] **M15 Multi-Device Dashboard:** added per-worker `cpu_cores` to remote resource snapshots and aggregate cluster stats (`total_cluster_cores`, `total_cluster_memory_bytes`, `total_active_jobs`, `aggregate_throughput_bytes_s`) to `SessionStats`; TypeScript types and `MainDashboard`/`ResourceMonitor` updated to render them (Unknown when unmeasured).
- [x] **M15 E2E:** added real-TLS two-worker E2E test (`desktop_distributes_jobs_across_two_android_workers`) covering pairing, simultaneous connections, round-robin remote dispatch, per-worker completion, dashboard cluster stats, and transport failover history.
- [x] **M16 Benchmark Harness:** added `crates/tetramesh-bench` measured harness (`bm_matrix_mul_1024`, `bm_sha256_1mb`, `bm_zlib_compress_10mb`, `bm_tmp_roundtrip`, `bm_tetra_phase_fold_unfold`) with configurable iteration cap; ran release smoke (`--quick`, 1 iteration each) and recorded actual results in `docs/benchmarks.md`.
- [x] **M16 Fuzz/Property Harness:** added `crates/tetramesh-fuzz` deterministic corpus targets (TMP decode, capability response parse, job payload decode, frame length validation, registry JSON) with tests; ran 10,000 corpus iterations without panic.
- [x] **M16 Scripts/CI/Docs:** added `scripts/{run_benchmarks,run_e2e_tests,adb_forward_setup,pair_devices}.sh`, `.github/workflows/ci.yml`, `docs/benchmarks.md`, and updated README structure/roadmap.
- [x] Verification: workspace tests **213 passed, 0 failed** (transport 45, runtime 39, scheduler 46, android 40, desktop 33 + E2E 4, core 3, fuzz 3, bench 0); TetraMesh crates clippy-clean (`cargo clippy --workspace --all-targets`).
- [ ] **Environment-blocked M16 gates (recorded, not claimed):** physical Android device/ADB USB run; Android SDK/NDK + Gradle build; desktop `npm install`/frontend bundle build; `cargo-audit` (not installed, installation requires approval); full minimum-sample benchmark suite not yet run on target hardware (smoke results recorded).

### Revision 2.12 — M13 AI Preprocessing and M14 Adaptive Scheduling/Transport

Implementation work completed and verified:

- [x] **M13 AI Preprocessing Workloads:** added deterministic `image_to_tensor` (HWC bytes to CHW f64 tensor scaled to `[0,1]`) and `tokenize_text` (whitespace and deterministic byte-pair modes) to `tetramesh-runtime::executor`, with validation, resource profiles, registry entries (21→23 total after M14), and unit tests.
- [x] **M14 Augmentation/Batching Workloads:** added deterministic `augment_image` (horizontal/vertical flip, 180°/90° rotation, crop) and `batch_pad` (finite f64 sequence padding) with tests and registry entries.
- [x] **M14 Adaptive Scheduling:** added `tetramesh-scheduler/src/adaptive.rs` bounded measured-outcome model (EMA blending into local/remote execution estimates; failures update worker reliability without contaminating timing estimates); scheduler records local/remote outcomes, supports adaptive estimates/clear, and uses them for predictive placement; desktop coordinator records measured outcomes.
- [x] **M14 Adaptive Transport Manager:** implemented ordered selection, bounded failover with history, health checks and missed-heartbeat accounting in `tetramesh-transport/src/transport.rs` with mock-transport tests; desktop transport panel now reports preference-derived policy, standby when another transport kind is connected, and connection/failover history.
- [x] Fixed a pre-existing TetraKernel test race by serializing tests that touch the process-global kernel memo cache.
- [x] Verification: workspace tests **204 passed, 0 failed** (transport 45, runtime 39, scheduler 41, android 40, desktop 33 + E2E 3, core 3); TetraMesh workspace crates clippy-clean (`cargo clippy --workspace --all-targets`).
- [ ] **Remaining:** M15 multi-device expansion, M16 release hardening/packaging, and the environment-blocked physical-device/Android-NDK/frontend-build/`cargo-audit` gates.

### Revision 2.11 — Documentation Repair (Sections 42–46) and Remaining Milestones

- [x] Restored the five architecture sections referenced by the Table of Contents but previously absent from the file: Section 42 (Development Milestones), Section 43 (Future Research), Section 44 (Architecture Decision Records), Section 45 (Document Validation), and Section 46 (Open Questions and Risk Register). Content was reconstructed from the existing revision history, in-document cross-references, and the implementation decision log without altering any pre-existing section or revision entry. Pre-edit backups were verified by SHA-256 (`Tetra_Mesh__Architecture.md.backup-pre-sections-42-46`, `parts/15_roadmap_risk.md.backup-pre-sections-42-46`) and the edit was insertion-only.

### Revision 2.10 — Security Hardening, Advanced Workloads, TetraKernel, Dashboard, Genuine Tetra-Lang Integration

Implementation work completed and verified:

- [x] **M9 Security Hardening:** TMP replay/gap/session/recipient/version validation in `TmpChannel`; bounded MessagePack encode/decode and zip-bomb-safe decompression; arbitrary-byte decode and malformed TLS frame regression tests; pairing structural validation and immediate desktop revocation (`revoke_device`) with E2E test; worker per-job memory/output/CPU budget enforcement; desktop budget derivation and oversized-result rejection; `ResourceBudgetManager::check_cpu_time`; unpinned-peer rejection retained.
- [x] **M10 Advanced Workloads:** added deterministic `tensor_reshape`, `tensor_slice`, `normalize_minmax`, `normalize_zscore`, `tensor_normalize`, `image_resize`, `image_filter` operations to executor + compiled-in workload registry (19 operations total); input validation, non-finite rejection, deterministic tests.
- [x] **M11 TetraKernel Integration:** added `tetramesh-runtime/src/tetrakernel.rs` with optional dynamic loading (Unix `dlopen`), kill-switch (`TK_DISABLE`/`TK_ENABLE`), version/ABI verification, safe wrappers for arena/ring/memo/coalesce/batch/telemetry, AVX2 feature detection, software fallback, and executor deterministic memoisation; verified against the unmodified `tetra_kernel/build/libtetrakernel.so`; Android capabilities report TetraKernel availability/version/AVX2.
- [x] **M12 Advanced PhaseLink Dashboard:** real Linux procfs local telemetry (system/process CPU, RSS/available memory, network rates) with parsers/tests; RecoveryManager-backed recovery history in dashboard state + new React `RecoveryHistory` panel; connection revoke command + UI button; workload input encoding selector (text/data URI); responsive CSS; live fold-handle counts in Phase Explorer.
- [x] **Genuine Tetra-Lang integration (Objective A/B):** `resources/tetramesh_tetra_phase.tetra` compiled at build time by the unmodified Tetra-Lang compiler (`Parser`/`TypeChecker`/`CodeGenerator`) in `tetramesh-core/build.rs`; generated Rust wrapped by `TetraPhaseRuntime` (phase transitions, phase-local memory, phase-bound fold/unfold with explicit mismatch error, labeled superpose); used in desktop remote-job handle lifecycle and Android worker JobSubmit verification; documented in Section 4.8 without removing existing content.
- [x] Verification: workspace tests **188 passed, 0 failed** (transport 40, runtime 35, scheduler 34, android 40, desktop 33 + E2E 3, core 3 + bin 0); TetraMesh workspace crates clippy-clean (`cargo clippy --workspace --all-targets`; unmodified Tetra-Lang build dependency emits its own pre-existing warnings).
- [ ] **Blocked (environment):** physical Android device / ADB / NDK; `cargo-audit` not installed; desktop `node_modules` absent (frontend build not run); Android Gradle build not run (no SDK/gradle).

### Revision 2.9 — End-to-End MVP (M8 implemented; hardware/audit gates blocked)

Implementation work completed and verified (`cargo build --workspace`, `cargo test --workspace`, `cargo clippy --workspace --all-targets` all clean):

- [x] Completed the MVP workload allowlist in `tetramesh-runtime::executor`: added `matrix_mul`, `matrix_add`, `vector_dot`, `vector_norm`, `blake3`, `sha256_batch` with deterministic little-endian formats and validation.
- [x] Added QR pairing payloads (`tetramesh-transport/src/pairing.rs`): device id/name, certificate DER, SHA-256 fingerprint, optional endpoint; fingerprint is recomputed and verified before `TrustStore::pin`.
- [x] Implemented real mutual TLS + TMP session plumbing (`tls.rs`, `session.rs`): exact-pin rustls verifiers (no CA hierarchy), ALPN `tmp/1.0`, framed TMP `TmpChannel` with request/reply and sequence numbers; tests prove mutual auth and unpinned-peer rejection.
- [x] Wired desktop coordinator (`tetramesh-desktop`): identity/trust store, pairing methods, `connect_remote_worker` (Wi-Fi/TCP) and `connect_remote_worker_usb` (ADB forward), TMP Hello/capability negotiation, scheduler registration, remote job dispatch with BLAKE3 checksum + deterministic output verification, independently measured speedup, live connection/resource/transport dashboard state, Tauri pairing/connect commands.
- [x] Wired Android worker (`tetramesh-android`): identity/trust store, pairing methods, measured capabilities, shared `run_job` path, TLS/TMP listener (Hello, capabilities, JobSubmit→Accept→Result/Reject, heartbeat, resource telemetry), JNI + Kotlin bridge methods for listener/pairing.
- [x] Scheduler honours explicit `ExecutionMode` via `submit_job_with_mode`; USB transport uses configured ADB serial and real connection health.
- [x] Added real-TLS loopback E2E integration test (`crates/tetramesh-desktop/tests/e2e_remote.rs`): two-way QR pairing → capability negotiation → remote `matrix_mul` → checksum verification → measured speedup; plus unpinned-desktop rejection.
- [x] Verification: workspace tests **163 passed, 0 failed** (transport 34, runtime 27, scheduler 34, android 39, desktop 27 + E2E 2); `cargo clippy --workspace --all-targets` clean.
- [ ] **Blocked (environment):** physical Android device / ADB / NDK for the real two-device USB run and on-device Gradle build; `cargo-audit` tool not installed (package installation requires approval); desktop frontend build not run (`node_modules` absent).

### Revision 2.8 — TLS 1.3 Mutual Authentication & Device Identity (M8 groundwork, part 2)

Implementation work completed in this revision (`cargo build -p tetramesh-transport` and `cargo build --workspace` clean):

- [x] Added `crates/tetramesh-transport/src/identity.rs` — the single source of truth for device identity and certificate pinning (Sections 36.3-36.4):
  - [x] `DeviceIdentity::generate(device_id)` — generates a per-device `Ed25519` key pair and a self-signed X.509 certificate (DER) whose `CN` embeds the device id, with a 365-day validity window (Section 36.4 steps 1, 6).
  - [x] `CertFingerprint` — the SHA-256 certificate fingerprint used for pinning, the QR pairing payload, and the UI, rendered as colon-separated uppercase hex (Section 36.4 steps 2-3).
  - [x] `TrustStore` — the pinned-peer store keyed by fingerprint with immediate `pin`/`revoke` semantics (no CA hierarchy; exact-match trust, Section 36.3 `trusted_peers`, Section 36.4 step 5).
  - [x] Unit tests: distinct identities, stable fingerprint, pin/verify, immediate revocation, and unpinned-certificate rejection.
- [x] Rewrote `crates/tetramesh-transport/src/tls.rs` for **real** mutual authentication, replacing the previous `with_no_client_auth()` on both sides (which was server-auth-only and contradicted ADR-003):
  - [x] Server side now uses `with_client_cert_verifier(Arc::new(AllowAnyAuthenticatedClient::new(root_store)))` so a client certificate is **required and verified** against the pinned peers (the root store contains only pinned self-signed peers, so effectively only pinned peers pass).
  - [x] Client side now uses `with_client_auth_cert(cert_chain, key)` so this device also **presents** its certificate (mutual auth).
  - [x] `TlsConfig::new` now takes the local identity's certificate/key plus a `&TrustStore` (was a bare `Vec<Certificate>`), building both configs from the pinned set.
  - [x] ALPN is negotiated as `tmp/1.0` on both sides (`ALPN_TMP`).
  - [x] `verify_peer_certificate` now performs an exact SHA-256 fingerprint comparison against the pinned set rather than a raw `Vec` equality.
  - [x] Unit tests: mutual-auth config builds with the expected ALPN, accepts a pinned peer, and rejects an unpinned (attacker) certificate.
- [x] Wired the new module into `crates/tetramesh-transport/src/lib.rs` (`pub mod identity; pub use identity::*;`).
- [x] Added dependencies to `crates/tetramesh-transport/Cargo.toml`: `rcgen = "0.12"` (certificate generation; `rustls` 0.21-compatible), `sha2 = "0.10"` (fingerprints), and `time = { version = "0.3.6", default-features = false }` (certificate validity dates, matching rcgen's own pin).
- [x] Also restored the `[package]` section of `crates/tetramesh-transport/Cargo.toml` after an edit clobbered it (the manifest header had been accidentally removed).
- [x] Verification: `cargo build -p tetramesh-transport` clean; `cargo build --workspace` clean.
- [ ] **Still outstanding for M8 (End-to-End MVP):** the two-device USB QR-pairing flow that *calls* `DeviceIdentity::generate` + `TrustStore::pin` and exchanges the fingerprint via the QR payload; the desktop↔worker remote dispatch wiring (currently `DesktopApp::submit_job` executes locally only and `upsert_remote_resource` is a placeholder); the transport/call-site migration to the new `TlsConfig::new(cert, key, &trust_store)` signature; the remaining clippy warnings; and a clean `cargo audit`. M8 remains **Not started** until the full two-device matrix-multiply path is verified end-to-end.

### Revision 2.7 — MVP Hardening Pass (M8 groundwork)

Implementation work completed and verified in this revision (workspace builds clean; all workspace tests pass):

- [x] Fixed the `tetramesh-desktop` compile errors that blocked `cargo build --workspace`:
  - [x] Added `JobRow` to the `crate::dashboard` import set in `app.rs` (the struct fields and history/queue rows referenced the type without importing it).
  - [x] Resolved two `E0502` borrow conflicts (`record_phase_error` and the `submit_job` failure branch) by computing `phase_name(inner.phase)` / `short_id(...)` into locals before the mutable `phase_errors.push`, instead of calling them inside the `format!` while `inner` was mutably borrowed.
  - [x] Implemented `std::fmt::Display` (and `std::error::Error`) for `tetramesh_core::JobError`, so the desktop error path can format it with `{e}`.
- [x] Fixed a pre-existing failing test: `dashboard::tests::input_source_data_uri_decodes_base64` used the wrong base64 for `"TetraMesh"` (`VGV0cmFvZXNo`, which decodes to `"Tetraoesh"`); corrected to `VGV0cmFNZXNo`.
- [x] Fixed the workspace manifest: moved `resolver = "2"` from the (invalid) `[workspace.package]` table to the `[workspace]` table, removing two cargo warnings.
- [x] Reduced clippy noise across the workspace:
  - [x] `crates/tetramesh-transport/src/tmp/messages.rs` — documented and allowed `clippy::large_enum_variant` on `TmpBody` (boxing would change the MessagePack wire format).
  - [x] `crates/tetramesh-transport/src/transport.rs` — removed unused `DeviceInfo`/`SessionId` imports and added scoped `#[allow(dead_code)]` to `TransportManager`/`TransportSelector`/`FailoverHandler`/`HealthChecker` (their multi-transport failover state is modelled for Section 32 but only partially exercised in the MVP path).
  - [x] `crates/tetramesh-transport/src/tls.rs` — removed the unused `std::sync::Arc` import.
  - [x] `crates/tetramesh-transport/src/usb.rs` — changed `.args(&[...])` to `.args([...])` in the two ADB command invocations (needless borrow).
  - [x] `crates/tetramesh-runtime/src/audit.rs` — documented and allowed `clippy::too_many_arguments` on `AuditTrail::record`.
  - [x] `crates/tetramesh-android/src/app.rs` — the parsed `priority` field of the `submitJob` request is now recorded on the private `JobHistoryRow` (was dead), so it is consumed for on-device diagnostics while preserving the JSON contract.
- [x] Verification: `cargo build --workspace` clean; `cargo test --workspace` passes (core, transport, runtime, scheduler, desktop, android suites all green). Remaining clippy warnings (transport traits, android/scheduler nits) are catalogued for the M8 "no clippy warnings" acceptance gate.
- [ ] **M8 (End-to-End MVP) not yet complete:** the two-device USB QR-pairing → matrix-multiply → verified-speedup integration path, the desktop↔worker remote dispatch wiring, and the TLS 1.3 *mutual*-auth handshake (the current `tls.rs` uses `with_no_client_auth()` on both sides) still need to be implemented before M8 can be checked off.

### Revision 2.6 — Android App (M7, complete)

Implementation work completed in this revision:

**Native crate (`crates/tetramesh-android`, Layer D worker role)** — builds clean and its unit tests pass on the host:

- [x] Added the `tetramesh-android` crate to the workspace, matching the Section 41 repository layout:
  - [x] `app.rs` — `AndroidWorkerApp`, the native worker backend the JNI bridge operates on. Owns the session, the `WorkloadExecutor` (Layer D deterministic execution with BLAKE3 verification), the Section 22 resource guards, and the Shizuku `PermissionBridge`. `submit_job` validates the operation against the compiled-in allowlist (ADR-008), applies the resource admission check, executes, and returns a JSON `SubmitOutcome` (`completed`/`rejected`/`unknown_operation`/`error`). All string entry points exchange JSON so the Kotlin `TetraMeshBridge` has a single serialisation boundary (Section 21.3). The `update_resources` fallback no longer fabricates a `healthy` verdict: a serialisation failure yields an explicit `{"verdict":"error",...}` envelope, honouring Section 26.2 rule 1 (never render unknown as healthy).
  - [x] `shizuku.rs` — the optional Shizuku PermissionBridge contract (Sections 15-19): the `ShizukuMode` operating modes and lifecycle state machine (Sections 16.1, 18.1) with DEGRADED fallback after `MAX_RECONNECT_ATTEMPTS` (Section 18.4); the `BridgeResult<T>` result type and `TelemetryApi` gating that mirrors the Section 17.1 capability matrix; the `CapabilityBoundary` that exhaustively denies file-system, network-manipulation, app-install, screen-capture, input-injection, location, contacts, SMS, calls, camera, microphone, and arbitrary-shell access (Sections 15.4, 19.1); the bounded, local-only `ShizukuAuditTrail` (Section 15.5, never transmitted to a remote device per Section 19.2); and the `SHIZUKU_DISABLE` environment kill-switch (Section 19.2 rule 8).
  - [x] `resources.rs` — `AndroidResourceGuards` (Section 22.2): battery floor 15%, memory pressure 85% / critical 95%, thermal headroom 0.3 / 0.1, `max_concurrent_local_jobs` 2. `evaluate()` (Section 22.4) returns `Healthy`/`Degraded`/`Suspend`; `admit_job()` rejects CPU-bound jobs under thermal/memory pressure while still admitting lightweight ones (Section 22.3); `must_abort()` fires on memory > 95% or thermal headroom < critical. The thermal signal uses Shizuku headroom when STANDARD+ is available and the public `ThermalState` enum otherwise (Section 17.2).
  - [x] `jni_bridge.rs` — the Section 21.3 JNI entry points `Java_com_romainlabs_tetramesh_TetraMeshBridge_{initialize, submitJob, cancelJob, getStatus, shutdown, updateShizuku, updateResources}` delegating to a `NativeBridge` driver, plus the shared Tokio runtime. The `jni` crate is an optional dependency behind the `jni-bridge` feature; the pure-Rust driver is always compiled and host-tested.
  - [x] `Cargo.toml` — `crate-type = ["cdylib", "lib"]` so the Android target produces `libtetramesh.so` while host builds remain testable.
- [x] Added `PartialEq, Eq` to the transport-layer `ShizukuMode` (`crates/tetramesh-transport/src/tmp/messages.rs`), matching `ThermalState`, so the Android crate can compare wire modes without a parallel enum.
- [x] Verification: `cargo build -p tetramesh-android` clean; `cargo test -p tetramesh-android` — Shizuku (11), resource-guard (9), worker-backend (14 incl. the resource-verdict fallback), JNI-driver (5) tests pass (38 total).

**Kotlin application (`android/`, Section 41)** — written to mirror the native JSON boundary and the Section 20/22 policies:

- [x] `TetraMeshBridge.kt` (Section 21.3) — the JNI bridge object: `external fun` declarations matching the native `Java_com_romainlabs_tetramesh_TetraMeshBridge_*` symbols, a generic `Promise<T>` result (`Resolved`/`Rejected`), the `@Serializable` DTOs (`NativeConfig`, `ShizukuProbe`, `JobRequest`, `SubmitOutcome` subtypes, `WorkerStatus`, `ResourceReading`, `ResourceVerdict`), and the JSON encode/decode helpers. All native calls are dispatched onto `Dispatchers.IO`.
- [x] `MainActivity.kt` (Section 21.1) — the single Compose host: requests `POST_NOTIFICATIONS` (Android 13+) and starts the foreground worker service; hosts a `NavHost` with a bottom `NavigationBar` for the Dashboard, Permission Centre, and Settings destinations.
- [x] `TetraMeshWorkerService.kt` (Section 21.4) — the foreground service (type `dataSync`) that keeps the native worker alive at VISIBLE priority: builds the ongoing notification, probes Shizuku, initialises the native runtime with `NativeConfig`, and runs the Section 22.4 resource-guard refresh loop.
- [x] `TetraMeshApplication.kt` (Section 21.1) — `@HiltAndroidApp` entry point owning the locally-generated (never hardware-derived) device id and the user device name.
- [x] `resources/ResourceProtectionManager.kt` (Section 22.4) — reads battery %, charging state, battery-saver mode, thermal state (`PowerManager.getCurrentThermalStatus()`), memory usage, and Shizuku mode/headroom; forwards the reading to the native guards via `updateResources`.
- [x] `shizuku/PermissionBridge.kt` (Sections 15-18) — optional Shizuku probe (`pingBinder`, `checkSelfPermission`, `requestPermission`), binder-death and permission-result listeners, and STANDARD/ADVANCED mode resolution; degrades to `unavailable` when Shizuku is absent (never an error).
- [x] `ui/dashboard/` (Sections 21.2, 26-31) — `DashboardViewModel` (lifecycle-aware `StateFlow`, IO-dispatched native calls) and `DashboardScreen` rendering the worker status card, job-submission card, and last-result card. Every unmeasured field renders as "Unknown", never as zero or healthy (Section 26.2).
- [x] `ui/permissions/` (Section 20) — `PermissionCentre` (the full Section 20.3 matrix, `checkAll`, `explainWhyNeeded`) and `PermissionCentreScreen` with an explicit greyed-out NEVER section and revoke-via-settings actions.
- [x] `ui/settings/` (Section 22.5) — `SettingsScreen` for the device name and resource-protection overrides (battery floor, memory ceiling) with the required warning acknowledgement before weakening protection.
- [x] `ui/theme/Theme.kt` — Material 3 theme with the shared status colours (healthy/degraded/suspend/unknown), so the three screens agree on meaning (Section 27.2).
- [x] Gradle build files (`android/build.gradle.kts`, `android/app/build.gradle.kts`, `android/settings.gradle.kts`, `android/gradle.properties`) with Compose, Lifecycle, Navigation Compose, Hilt, kotlinx.serialization, Shizuku, and coroutines dependencies; and `AndroidManifest.xml` declaring exactly the Section 20.3 permission matrix (with `tools:node="remove"` for the NEVER category) plus the `TetraMeshApplication`, `MainActivity`, `TetraMeshWorkerService`, and `ShizukuProvider` components.
- [x] Android resources: `strings.xml`, `themes.xml` (`Theme.TetraMesh`), the `ic_tetramesh` notification vector, and the adaptive launcher icon (`mipmap-anydpi-v26/ic_launcher.xml` + foreground/background drawables).
- [ ] **Deferred (environment-dependent):** cross-compilation of `libtetramesh.so` via `cargo-ndk` and an on-device build require an Android SDK/NDK toolchain that is not present in this workspace; the Gradle/Kotlin sources are complete and ready to build once the SDK is installed.

### Revision 2.5 — Desktop App / PhaseLink Dashboard (M6)

Implementation work completed and verified in this revision (workspace builds clean; all unit tests pass):

- [x] Added the `tetramesh-desktop` crate (Layer F) matching the Section 41 repository layout:
  - [x] `dashboard.rs` — the full PhaseLink Dashboard data model (Sections 26-31): `DashboardState`, `SessionStats`, `PhaseExplorerState`, `ResourceMonitorState` (with hex-enumerated `cpu_core_slots`/`job_slots`, Section 29.5), `WorkloadControlState`, `ConnectionControlState`, `AdaptiveTransportState`, `JobSubmissionForm`, and the error type. Every genuinely-unknown field is `Option<T>` and serialises to `null` so the frontend can render an explicit "Unknown" state (Section 26.2).
  - [x] `app.rs` — `DesktopApp`, the dashboard backend. Owns the session, the phase engine trail (Section 28.4), the `WorkloadExecutor` (local "same binary" execution, Section 24.2), and the `PhaseLinkScheduler`. `submit_job` validates the operation against the compiled-in allowlist (ADR-008), enqueues through the bounded scheduler queue, executes deterministically, verifies the output checksum, and records a *measured* speedup — never an estimate (Section 26.2).
  - [x] `tauri_commands.rs` — the Section 24.3 command surface (`initialize_tetramesh`, `submit_job`, `get_dashboard_state`, `cancel_job`) as pure-Rust `*_impl` functions plus `#[tauri::command]` wrappers gated behind `tauri-app`.
  - [x] `tray.rs` — the system-tray menu model (Section 25.5).
  - [x] `main.rs` — the Tauri entrypoint, gated behind the `tauri-app` feature so the workspace builds on CI machines without the platform WebView libraries.
- [x] Added a React + TypeScript + D3 frontend under `desktop/src` (Sections 26.4, 41):
  - [x] Components `PhaseExplorer`, `ResourceMonitor`, `WorkloadControl`, `ConnectionControl`, `AdaptiveTransport`, `MainDashboard`, plus the `HexSlots` hexagonal-enumeration grid.
  - [x] `hooks/useDashboardState` polls `get_dashboard_state` at the Section 26.4 10Hz cadence and discards out-of-order snapshots via the monotonic `snapshot_seq`.
  - [x] `lib/tauri.ts` wraps the four `invoke` commands; `lib/types.ts` mirrors the Rust model; `lib/format.ts` renders the explicit "Unknown" state for `null` values.
- [x] Added the `desktop/src-tauri` Tauri configuration (`tauri.conf.json`, `Cargo.toml`, `build.rs`, `src/main.rs`) and the Vite/TypeScript build config (`package.json`, `tsconfig.json`, `vite.config.ts`).
- [x] Added `PhaseLinkScheduler::complete_job`/`reap_finished` (Section 6.6) so a long-lived desktop session removes terminal-state jobs from the bounded queue instead of eventually hitting capacity backpressure; wired into the desktop submit/cancel paths.
- [x] Verification: `cargo build --workspace` clean; `cargo test --workspace` passes (desktop backend tests included); `cargo clippy -p tetramesh-desktop` clean.

### Revision 2.4 — Wi-Fi Transport (M5)

Implementation work completed and verified in this revision (workspace builds clean; all unit tests pass):

- [x] Implemented real mDNS discovery in `tetramesh-transport` (`wifi.rs`, Section 12.2) using the [`mdns-sd`](https://crates.io/crates/mdns-sd) crate (`async` feature):
  - [x] `WiFiDiscovery::publish()` registers a `_tetramesh._tcp.local.` service with `addr_auto` enabled and a TXT record carrying `device_id`, `device_name`, `platform`, and `version`; `unpublish()`/`shutdown()` tear it down gracefully.
  - [x] `WiFiDiscovery::browse()` performs a bounded, one-shot browse of the service type, collecting `ServiceResolved` events and dropping `ServiceRemoved` instances; `resolve_device()` finds a specific peer by `DeviceId`.
  - [x] `service_from_resolved()` maps an `mdns_sd::ResolvedService` to a `DiscoveredService`, preferring non-loopback IPv4 addresses and tolerating a missing TXT `device_id`.
  - [x] `new_with_ports()` binds the daemon to a custom UDP port for test isolation.
- [x] Wired discovery into `WiFiTransport` (Sections 12.2-12.4):
  - [x] `start_listening()` binds a `TcpListener` (default random high port) and records the bound port used for advertisement; `publish_service()`/`unpublish_service()` drive mDNS.
  - [x] `browse_services()` exposes the discovery window to callers; `resolve_peer()` resolves a peer's socket address, preferring a manually configured IP:port (Section 12.4, Risk R7) before falling back to mDNS.
  - [x] `Transport::connect()` now resolves the target through `resolve_peer()` and then opens a TCP + TLS 1.3 mutual-auth connection (Section 12.3), replacing the previous placeholder that always failed.
  - [x] `is_healthy()` now reflects real connection-table membership.
- [x] Added mDNS TXT-key and service-type constants (`TETRAMESH_SERVICE_TYPE`, `TXT_DEVICE_ID`, `TXT_DEVICE_NAME`, `TXT_PLATFORM`, `TXT_VERSION`) and `DEFAULT_DISCOVERY_TIMEOUT` (Open Question Q4).
- [x] Added the `mdns-sd` dependency and an `mdns-integration` feature gating an end-to-end publish→browse loopback test (skips its assertions when the environment cannot deliver local multicast, documenting Risk R7 honestly).
- [x] Verification: `cargo test -p tetramesh-transport` — 18 tests pass; with `--features mdns-integration` — 19 tests pass; `cargo build --workspace` clean; full workspace tests pass (runtime 22, scheduler 33, transport 18).

### Revision 2.3 — Scheduler / PhaseLink (M4)

Implementation work completed and verified in this revision (workspace builds clean; all unit tests pass; `tetramesh-scheduler` is clippy-clean):

- [x] Implemented the PhaseLink scheduler (Sections 06, 5.2) with a full scheduling pipeline:
  - [x] `scheduler.rs` — `PhaseLinkScheduler` owns the `WorkerRegistry`, `CapabilityBroker`, `WorkloadRegistry`, and `JobQueue`, and produces `SchedulingDecision`s. Added `QueuePolicy` (`Priority`, `Fifo`, `FairShare`), bounded queue with capacity backpressure (Section 6.6), job cancellation, and dispatch-order scheduling.
  - [x] Priority aging (`AGING_INTERVAL`/`AGING_STEP`) for starvation freedom (Section 6.6); FIFO tie-breaking by monotonic sequence.
  - [x] `pick_target` selects the best admissible remote worker by cost-model speedup, honouring `LocalOnly`/`RemoteOnly` overrides, and falls back to local execution or a `Reject` with a reason.
  - [x] Per-job retry (`retry_job`) with a `RetryPolicy` (exponential backoff), bounded by `job.retry_budget` ∩ policy max (Section 5.7).
- [x] Completed the cost model (`cost_model.rs`, Sections 6.1-6.4):
  - [x] Full cost formula: `L_cost`, `transfer_overhead`, `queue_delay`, `R_cost`, `D_cost`, and speedup (Section 6.2).
  - [x] Reused the wire `Architecture`/`ThermalState`/`ExecutionMode` types (single source of truth) instead of parallel enums.
  - [x] Complete `should_reject_remote` rules (Section 6.4): battery `< 15%`, thermal `≥ Throttling`, insufficient memory (`remote_memory_available < job budget`), reliability `< 0.5`, and operation not in the remote allowlist.
  - [x] Decision thresholds (Section 6.3) with `LocalOnly`/`RemoteOnly` user overrides taking precedence.
- [x] Completed the capability broker (`capability.rs`, Sections 7.4-7.6):
  - [x] Weighted capability score (`cpu_match` 0.30, `memory_match` 0.25, `ops_support` 0.20, `trust_history` 0.15, `battery_safety` 0.10) with the ≥ 0.60 dispatch threshold.
  - [x] `negotiate()` performs TTL-based freshness checking (`max_age`) and verdicts; `can_execute_job()` applies the hard admissibility rules.
  - [x] Cache eviction at `max_entries`, `invalidate()`, and `record_capability_failure()` for historical downgrade (Section 7.4).
- [x] Added `worker.rs` — the `WorkerRegistry` (Section 5.2): register/deregister, heartbeat health-check with a stale timeout, `query_by_capability`, active-job tracking, and an exponential moving-average `reliability_score` feeding both the cost model and capability trust.
- [x] Completed the workload registry (`workload.rs`, Sections 8.1-8.6):
  - [x] Registry JSON (`resources/workload_registry.json`) is now **compiled into the binary** via `include_str!` (ADR-008) and loadable through `WorkloadRegistry::load_embedded()`.
  - [x] BLAKE3 `registry_integrity_hash` computed at load time and verifiable via `verify_integrity()` (Section 8.6).
  - [x] `validate_job()` enforces the operation's `max_input_size_bytes` and max estimated output (Section 8.4).
- [x] Added `blake3` and `thiserror` dependencies to `tetramesh-scheduler`.
- [x] Verification: `cargo test -p tetramesh-scheduler` — 33 tests pass; `cargo clippy -p tetramesh-scheduler` — no warnings; `cargo build --workspace` clean; `cargo test --workspace` passes (runtime 22, scheduler 33, transport 10).

### Revision 2.2 — Native Runtime (M2) & TMP Codec/Framing (M3)

Implementation work completed and verified in this revision (workspace builds clean; all unit tests pass):

- [x] Added `tetramesh-runtime` crate (Layer D) matching the Section 41 repository layout:
  - [x] `executor.rs` — `WorkloadExecutor`, `OperationRegistry`, and the compiled-in operation allowlist (ADR-008). Implements the MVP operations from Section 8.3: `sha256`, `checksum_verify`, `gzip_compress`/`gzip_decompress`, `zlib_compress`/`zlib_decompress`. Deterministic output with BLAKE3 checksums (Section 36.5).
  - [x] `resources.rs` — `ResourceBudgetManager` enforcing per-job memory/CPU/output caps (Section 36.5), battery floor and thermal-critical suspension (Section 33.4), and the `ResourceSnapshot` metrics model (Section 35.5).
  - [x] `security.rs` — `SecurityBroker` with trust scoring, automatic peer downgrade/block (Section 36.6), input-size validation, and checksum verification.
  - [x] `recovery.rs` — `RecoveryManager` implementing failure classification, the recovery state machine, per-job retry/backoff (`JobRecoveryState`), and the recovery audit (Section 33).
  - [x] `audit.rs` — `AuditTrail` implementing `AuditEntry`/`AuditCategory` etc. (Section 35.7) with FIFO capacity, retention pruning, and JSON export.
- [x] Restructured TMP into the architecturally-specified `tmp/` module directory (Section 41):
  - [x] `tmp/messages.rs` — the TMP message and body types (moved from `tmp.rs`).
  - [x] `tmp/codec.rs` — MessagePack serialisation (via `rmp-serde`) with optional zlib compression (Section 14.5).
  - [x] `tmp/framing.rs` — 4-byte big-endian length-prefixed framing (Section 14.8) with async `FrameReader`/`FrameWriter` and a defensive `MAX_FRAME_LEN` guard.
- [x] Wired the TMP codec + framing into `send`/`receive` of the USB (`usb.rs`), Wi-Fi (`wifi.rs`), and Bluetooth (`bluetooth.rs`) transports. Each transport now splits its TLS stream into read/write halves and serialises/frames real TMP messages instead of returning `NotAvailable("Not implemented")`.
- [x] Added `PartialEq, Eq` to `ThermalState` (transport) to support budget checks.
- [x] Added `crates/tetramesh-runtime` to the workspace `members` list.
- [x] Verification: `cargo build --workspace` clean; `cargo test --workspace` passes — runtime (22), transport (10), scheduler (8) tests.

### Revision 2.1 — Bluetooth Mesh & Numbering Reconciliation

Work completed and verified in this revision:

- [x] Added Section 13 "Bluetooth Mesh Communication" (BLE/GATT mechanism, mesh cluster formation, transport properties, security, disconnection handling, concurrent-transport benefits, transport toggle configuration).
- [x] Shifted "TetraMesh Protocol (TMP)" to Section 14 and added `transport_type` to `TmpHeader`, `MULTICAST` flag, mesh body variants (`MeshJoin`, `MeshLeave`, `MeshBroadcast`, `MeshRouteUpdate`), and error codes `MESH_ERROR` (0x0E) and `TRANSPORT_UNAVAILABLE` (0x0F).
- [x] Documented simultaneous use of USB, Wi-Fi, and Bluetooth via user toggles (any combination; full mesh cluster).
- [x] Renumbered Shizuku sections to 15–19 and all subsequent sections through 46.
- [x] Updated Table of Contents to reflect the new section ordering (01–46).
- [x] Corrected in-text cross-references after the +1 section shift:
  - [x] `03_system_architecture.md`: Layer C → Sections 10-14; Layer D → Sections 20-25; Layer E → Sections 15-19, 36; Layer F → Sections 26-31.
  - [x] `05_compute_fabric.md`: FailureRecoveryManager → Section 33.
  - [x] `10_tetrakernel_desktop.md`: Windows reference → Section 24.1.
  - [x] `12_advanced_features.md`: multi-coordinator research → Section 43.
  - [x] `13_data_security_privacy.md`: protocol-layer validation → TMP Section 14.
  - [x] `14_engineering.md`: repository layout comments (models → 35, protocol/tmp → 14, recovery → 33, JNI → 21, shizuku → 15-19, dashboard → 26-31, permissions → 20, PermissionBridge → 15, ResourceProtectionManager → 22).
  - [x] `15_roadmap_risk.md`: Section 45 self-consistency/honesty/gap checks updated to the new numbering; section count corrected to 46.
- [x] Regenerated `Tetra_Mesh__Architecture.md` from `parts/` so the master document matches the modular source.
- [x] Synchronised Rust implementation with the architecture: added `bluetooth.rs` transport, mesh routing, `Job`/`WorkerId`/`OutputSchema` core models, and reconciled `TransportType` across crates; workspace builds and all unit tests pass.

### Revision 2.0 — Initial Implementation-Ready Release

- [x] Authored Sections 01–45 (executive summary, repository audit, system architecture, phase computation, compute fabric, scheduler, capability broker, workload registry, AI extension, secure transport, USB, Wi-Fi, Shizuku, Android, TetraKernel/desktop, dashboard, advanced features, data models, security, privacy, engineering, milestones, ADRs, validation, risk register).

---

## END OF DOCUMENT

**Document:** Tetra_Mesh__Architecture.md  
**Revision:** 2.23
**Author:** Daniel Harding, Roman AI Labs  
**Status:** Architecture Design — Implementation-Ready  
**Sections:** 01–46 (Complete)  
**Pages:** This document spans 46 sections covering the complete architecture of TetraMesh.

---


