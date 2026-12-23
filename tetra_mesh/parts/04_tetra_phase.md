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
