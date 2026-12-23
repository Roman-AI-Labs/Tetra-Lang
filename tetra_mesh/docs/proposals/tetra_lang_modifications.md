# Proposed Tetra-Lang Modifications for TetraMesh

**Status:** P1–P6 accepted and applied in the sibling Tetra-Lang repository (Revision 2.16); P7 diagnostics deferred. No Tetra-Lang files were modified in Revision 2.19.
**Date:** 2026-12-22 (updated 2026-12-23)
**Scope:** `/home/daniel/Desktop/Code/Tetra` (Tetra-Lang compiler/runtime) and
`/home/daniel/Desktop/Code/Tetra/tetra_kernel` (read-only; no kernel changes
proposed here).
**Reviewer:** Daniel Harding — mark each item **Accept**, **Decline**, or
**Needs discussion** in the decision table at the end.

---

## 1. Why these changes

TetraMesh currently integrates the unmodified Tetra-Lang compiler at build time
(`crates/tetramesh-core/build.rs`: `Parser` → `TypeChecker` → `CodeGenerator`)
and compiles `resources/tetramesh_tetra_phase.tetra` using the self-contained
phase subset:

- `phase_transition`, `phase_get`, `phase_write`, `phase_read`
- `fold_scalar`, `unfold_scalar`, `folded_observe`
- labeled `superpose { Phase(n): expr, ... }`

That works and is tested (214 workspace tests passing). The proposals below
remove compiler/runtime inconsistencies that currently prevent using more of
the language (especially first-class `transition` declarations) and make the
generated runtime embeddable and safe for long-lived host applications.

Each proposal is independent; they can be accepted or declined individually.

---

## 2. Summary and priority

| ID | Proposal | Priority | Files (in Tetra repo) | TetraMesh benefit |
|----|----------|----------|-----------------------|-------------------|
| **P1** | Make `transition` declarations compile self-contained | P0 | `src/compiler/codegen/generator.rs` | Encode TetraMesh's 0–9 lifecycle transitions in genuine Tetra-Lang instead of only calling phase builtins |
| **P2** | Fix self-contained codegen for remaining phase constructs (`fold`/`unfold` statements, `jump`/`continue`/`assert`, `current_phase`, `->@Phase`, `phase_id_expr`) | P0 | `src/compiler/codegen/generator.rs`, `src/compiler/typechecker/checker.rs` | Eliminates generated code that references nonexistent/mismatched `tetra_rt` symbols; allows broader genuine Tetra-Lang phase orchestration |
| **P3** | Replace `static mut SINCOS_EMITTED` with per-`CodeGenerator` state | P0 | `src/compiler/codegen/generator.rs` | Fixes correctness/UB when compiling multiple `.tetra` files in one process (as TetraMesh build scripts do) |
| **P4** | Add embeddable runtime mode + runtime-source export | P1 | `src/compiler/codegen/generator.rs`, `src/runtime/tetra_rt.rs` (or new module) | Single shared thread-local phase runtime across generated modules; no duplicate inline symbols; host build scripts can include runtime once |
| **P5** | Add phase-local memory clear/reset (and presence check) | P1 | `src/compiler/codegen/generator.rs`, generated runtime | Long-lived sessions can release phase-local job context deterministically |
| **P6** | Compiler hygiene: clean warnings, add standalone generated-code compile tests | P1 | `src/compiler/**`, tests | Makes TetraMesh CI `-D warnings` friendly and prevents future codegen regressions |
| **P7** | Optional: compiler diagnostics for unsupported phase constructs instead of emitting broken Rust | P2 | `src/compiler/typechecker/checker.rs`, `codegen/generator.rs` | Clear errors at build time; never silently produce uncompilable Rust |

---

## 3. Detailed proposals

### P1 — Self-contained `transition` declarations (P0)

**Current behavior (verified in source):**

`src/compiler/codegen/generator.rs`:

- `generate_transition` (~line 1413) emits:
  ```rust
  #[tetra_transition(from = ..., to = ...)]
  pub fn name_phase_0_to_phase_1(...) -> ... {
      let _phase_ctx = tetra_rt::PhaseTransition::new(
          tetra_rt::PhaseId::Single(0),
          tetra_rt::PhaseId::Single(1),
      );
      let _guard = _phase_ctx.enter();
      ...
  }
  ```
- Problems:
  1. `tetra_rt::PhaseTransition` does not exist in `src/runtime/tetra_rt.rs`.
  2. `#[tetra_transition]` attribute macro is not defined anywhere in the repo.
  3. `tetra_rt::PhaseId` is a tuple struct `PhaseId(pub u32)`; `PhaseId::Single(...)` does not exist.
  4. `self.use_runtime_feature("phase_transition")` causes `write_header` to emit `use tetra_rt::*;` imports, even when the self-contained inline phase runtime would suffice.

**Proposed change:**

1. Add a self-contained RAII phase guard to `write_phase_runtime_support()`:
   ```rust
   /// Restores the previous phase when dropped, so a transition function
   /// cannot leak its working phase into its caller.
   pub struct MvPhaseGuard {
       prev: u64,
   }

   impl MvPhaseGuard {
       pub fn enter(to: u64) -> Self {
           Self { prev: mv_phase_transition(to) }
       }
   }

   impl Drop for MvPhaseGuard {
       fn drop(&mut self) {
           let _ = mv_phase_transition(self.prev);
       }
   }
   ```
2. In `generate_transition`:
   - Set `self.uses_phase_rt = true;` instead of `self.use_runtime_feature("phase_transition")`.
   - Remove the `#[tetra_transition(...)]` emission (or gate it behind an opt-in `CodegenConfig` flag for external tooling).
   - Compute `target = phase_id_u64(&transition_decl.to_phase)` and emit:
     ```rust
     let _phase_guard = MvPhaseGuard::enter(<target>);
     ```
   - Optionally emit a debug-only source-phase check:
     ```rust
     debug_assert_eq!(mv_phase_get(), <from>, "transition <name> called from wrong phase");
     ```
     (The authoritative transition validation remains in TetraMesh's `Phase` engine.)
3. Keep the generated function name and signature unchanged.

**Example after change:**

Tetra source:
```tetra
transition distribute @Phase(4) -> Phase(5)(payload: u64) -> u64 {
    return phase_write(0, payload);
}
```
Generated Rust (self-contained, no external crate):
```rust
pub fn distribute_phase_4_to_phase_5(payload: u64) -> u64 {
    let _phase_guard = MvPhaseGuard::enter(5);
    return mv_phase_write(0u64, payload as u64);
}
```

**Acceptance tests (in Tetra repo):**
- New codegen unit test: generated output for a `transition` declaration contains
  `MvPhaseGuard::enter`, does not contain `tetra_rt::PhaseTransition`,
  `#[tetra_transition]`, or `PhaseId::Single`.
- New standalone compile test: parse → typecheck → generate → write generated
  Rust to a temp file → `rustc --edition 2021 --crate-type lib` succeeds.
- Existing `tetra` test suite passes unchanged.

**TetraMesh follow-up after acceptance:**
- Add TetraMesh lifecycle transition functions to
  `resources/tetramesh_tetra_phase.tetra` (IDLE→DISCOVERY→AUTH→NEGOTIATE→…)
  and call them from `DesktopApp::advance_phase` after validation, replacing
  the direct `enter_phase` call with genuine transition declarations.

**Risk:** Low. Only changes codegen for `transition` declarations, which are
currently uncompilable standalone. Rollback is a single commit revert.

---

### P2 — Fix self-contained codegen for remaining phase constructs (P0)

**Current mismatches (verified in source):**

| Construct | Codegen emits | Problem |
|-----------|---------------|---------|
| `phase_id_expr` (`generator.rs` ~197) | `tetra_rt::PhaseId::Single(n)` / `PhaseRange::new(start, end)` | `PhaseId` is tuple struct `PhaseId(u32)`; `PhaseRange::new` takes `PhaseId`, not `u32` |
| `fold_phase` / `unfold_phase` statements (~1960/1970) | `tetra_rt::fold(...)`, `tetra_rt::unfold(...)` | Neither function exists in `tetra_rt.rs` |
| `fold(...)` / `unfold(...)` expressions (~2963/2971) | `tetra_rt::fold(...)`, `tetra_rt::unfold(...)` | Same |
| `jump@Phase(n)` statement (~1987) | `tetra_rt::jump_phase(tetra_rt::PhaseId::Single(n))` | Wrong `PhaseId` shape; runtime `jump_phase` is a no-op |
| `continue@Phase(n)` statement (~2002) | `tetra_rt::continue_phase(target)` | Runtime `continue_phase()` takes no arguments |
| `assert_phase` statement (~2011) | `tetra_rt::assert_phase(condition, expected)` | Runtime `assert_phase(expected)` takes one argument; runtime `current_phase()` always returns `PhaseId(0)` |
| `expr ->@Phase(n)` (~2979) | `tetra_rt::phase_transition(expr, phase)` | No such function in `tetra_rt.rs` |
| `current_phase()` expression (~2340) | `tetra_rt::current_phase()` | Returns constant `PhaseId(0)`, not the inline phase state |

**Proposed change:**

Route all phase constructs through the self-contained inline runtime
(`mv_phase_*`) so generated programs do not depend on broken external symbols.
Concretely:

1. Add `phase_id_u64(&PhaseId) -> u64` helper in codegen (`Single(n) => n`,
   `Range(start, _) => start`).
2. Fix `phase_id_expr` to `tetra_rt::PhaseId(n as u32)` and
   `tetra_rt::PhaseRange::new(tetra_rt::PhaseId(start), tetra_rt::PhaseId(end))`
   for any remaining external-runtime paths.
3. Lower scalar `fold_phase`/`unfold_phase` and `fold(...)`/`unfold(...)` to the
   existing self-contained `mv_fold_scalar`/`mv_unfold_scalar` when the operand
   type is scalar (`f64`/`u64`/integer convertible through f64 carrier), with a
   typechecker diagnostic for non-scalar operands in self-contained mode
   (instead of emitting broken `tetra_rt::fold`). Document that scalar fold is
   phase/key-bound opacity, not encryption.
4. Lower:
   - `jump@Phase(n)` → `{ let _ = mv_phase_transition(n as u64); }`
   - `continue@Phase(n)` → `assert_eq!(mv_phase_get(), n as u64);` or explicit
     `if mv_phase_get() != n { /* diagnostic */ }` depending on desired semantics
   - `assert_phase` → `assert_eq!(mv_phase_get(), expected as u64, "...");`
   - `current_phase()` → `mv_phase_get()` cast to the declared phase/u64 type
   - `expr ->@Phase(n)` → evaluate `expr` after `mv_phase_transition(n)`,
     restoring the previous phase via guard, matching labeled superpose semantics.
5. Add inline runtime helpers:
   ```rust
   pub fn mv_phase_assert(expected: u64) -> bool {
       let ok = mv_phase_get() == expected;
       assert!(ok, "expected phase {}, currently {}", expected, mv_phase_get());
       ok
   }
   ```
6. Ensure all self-contained paths set `self.uses_phase_rt = true` and do not
   set `use_runtime_feature("phase_transition")` (which pulls broken `use tetra_rt::*`).

**Acceptance tests (in Tetra repo):**
- Codegen unit tests for every construct in the table above, asserting generated
  Rust references only `mv_phase_*`/`mv_fold_scalar` and never missing
  `tetra_rt` symbols.
- Compile each generated snippet standalone with `rustc --crate-type lib`.
- Typechecker test that non-scalar `fold`/`unfold` in self-contained mode returns
  a clear diagnostic.
- All existing compiler tests still pass.

**Risk:** Medium (touches multiple codegen paths), but each path is currently
broken standalone; changes are covered by new compile tests. Rollback: single
commit revert. If preferred, split into P2a (`phase_id_expr`, jump/continue/
assert/current_phase/transition expr) and P2b (fold/unfold scalar lowering).

---

### P3 — Replace `static mut SINCOS_EMITTED` with per-generator state (P0)

**Current behavior (`generator.rs` ~1493):**

```rust
fn emit_sincos_taylor_helper(&mut self) {
    static mut SINCOS_EMITTED: bool = false;
    if unsafe { SINCOS_EMITTED } {
        return;
    }
    unsafe { SINCOS_EMITTED = true };
    ...
}
```

**Problems:**
- Unsafe mutation of a global static from `&mut self` methods is a data race if
  two compilations run concurrently (e.g., build scripts compiling multiple
  `.tetra` files in parallel).
- State leaks across `CodeGenerator` instances and across `generate()` calls:
  a second generated program that uses `sin_taylor`/`cos_taylor` can emit a call
  to `sincos_taylor` without emitting its definition, producing uncompilable
  Rust. `reset()` does not reset this state.

**Proposed change:**

Add a `sincos_emitted: bool` field to `CodeGenerator`, initialize to `false` in
`new`, `with_config`, and `reset()`, and use:

```rust
fn emit_sincos_taylor_helper(&mut self) {
    if self.sincos_emitted {
        return;
    }
    self.sincos_emitted = true;
    ...
}
```

**Acceptance tests:**
- Unit test: generate two programs in sequence using `sin`/`cos`; both outputs
  contain exactly one `fn sincos_taylor` definition and compile standalone.
- Run codegen concurrently from two threads on programs using `sin`/`cos`;
  both outputs compile and contain the helper.
- All existing tests pass.

**Risk:** Very low. Removes UB and fixes a real multi-compile correctness bug.

---

### P4 — Embeddable runtime mode + runtime-source export (P1)

**Current behavior:**

- `write_header` (`generator.rs` ~300-320) inlines the entire phase runtime
  (`thread_local!` phase state and phase-local memory, `mv_phase_*`,
  `mv_fold_scalar`, `mv_unfold_scalar`, `mv_folded_observe`) into every
  generated file that uses phase builtins.
- If a host embeds multiple generated `.tetra` modules into one crate:
  - Each module gets its own separate `thread_local!` phase state, so phases
    are not shared between generated modules.
  - Including two generated outputs in the same module causes duplicate symbol
    errors.
- `emit_u64` writes directly to stdout; there is no host callback for
  structured values (TetraMesh does not currently use `emit_u64`).

**Proposed change:**

1. Extend `CodegenConfig`:
   ```rust
   #[derive(Debug, Clone, Copy, PartialEq, Eq)]
   pub enum RuntimeMode {
       /// Current behavior: inline the phase runtime into generated output.
       Embedded,
       /// Omit inline runtime; generated code calls `runtime_path::*`.
       External,
   }

   pub struct CodegenConfig {
       // existing fields ...
       pub runtime_mode: RuntimeMode,
       /// Module path used when runtime_mode == External (default "tetra_rt").
       pub runtime_path: String,
   }
   ```
   Default remains `Embedded` for full backwards compatibility.
2. Add a public API in `src/compiler/codegen/mod.rs`:
   ```rust
   /// Source of the self-contained phase runtime, for hosts that want to
   /// include it once (e.g., in a build script) and compile generated modules
   /// with `RuntimeMode::External`.
   pub fn phase_runtime_source() -> &'static str;
   ```
3. In `write_header`:
   - `Embedded`: unchanged.
   - `External`: do not call `write_phase_runtime_support()`; emit
     `use <runtime_path>::*;` (plus the existing `use tetra_rt::*;` only when
     external tetra_rt types are actually needed).
4. Optional (separate acceptance): add `emit_u64` host hook:
   ```rust
   // In embedded/external runtime:
   pub fn mv_set_emit_hook(hook: fn(u64));
   pub fn mv_emit_u64(v: u64) { /* call hook if set, else stdout */ }
   ```
   This lets hosts receive structured values without stdout.

**TetraMesh follow-up after acceptance:**
- `crates/tetramesh-core/build.rs` writes `phase_runtime_source()` once to
  `OUT_DIR/tetramesh_tetra_runtime.rs`, includes it as
  `tetra_lang::runtime`, and compiles `.tetra` with
  `RuntimeMode::External, runtime_path = "crate::tetra_lang::runtime"`.
- Multiple `.tetra` modules share one phase runtime and phase-local memory.

**Acceptance tests:**
- Codegen unit test for `RuntimeMode::External` output: no `thread_local!`
  definitions in generated file, contains `use <runtime_path>::*;`.
- Compile test: generate two modules with `External` + one shared runtime module;
  both compile in a single Rust crate and observe the same phase state.
- Embedded mode output unchanged (snapshot test).

**Risk:** Medium-low; default behavior unchanged. Adds API surface in Tetra.

---

### P5 — Phase-local memory clear/reset/presence (P1)

**Current behavior (`write_phase_runtime_support`, generator.rs ~830):**

- `MV_PHASE_STORE: RefCell<Vec<(u64, u64, u64)>>` stores `(phase, slot, value)`.
- `mv_phase_write` overwrites an existing `(phase, slot)` entry, otherwise pushes.
- There is no way to clear a slot or reset a phase's memory; entries persist for
  the lifetime of the thread. The experimental HTTP runtime clears the whole
  store per request, but ordinary generated code cannot.
- `mv_phase_read` returns `0` for both "missing" and "stored value 0".

**Proposed change:**

Add to the generated/external runtime:

```rust
/// Remove one slot from the current phase; returns 1 if removed, 0 if absent.
pub fn mv_phase_clear(slot: u64) -> u64 { ... }

/// Remove all phase-local slots for the current phase; returns count removed.
pub fn mv_phase_reset() -> u64 { ... }

/// Whether the current phase has a stored value for `slot`.
pub fn mv_phase_has(slot: u64) -> u64 { ... }
```

Add compiler builtins in `codegen/generator.rs`:
- `phase_clear(slot)`
- `phase_reset()`
- `phase_has(slot)`

Add Rust wrappers in `TetraPhaseRuntime` after acceptance:
- `phase_local_clear(slot: u64) -> bool`
- `phase_local_reset() -> u64`
- `phase_local_has(slot: u64) -> bool`

**TetraMesh follow-up after acceptance:**
- Clear the phase-5 job context slot after job completion/failure in desktop
  and Android worker paths; verify with tests.

**Acceptance tests:**
- Generated runtime tests: write/read/clear/reset/has behavior; slot isolation
  between phases; clear of missing slot returns 0; reset returns removed count.
- Codegen test for new builtins; standalone compile test.

**Risk:** Low; additive runtime helpers and builtins.

---

### P6 — Compiler hygiene: clean warnings + standalone compile tests (P1)

**Current behavior:**

- Building `tetramesh-core` (which depends on the unmodified `tetra` crate as a
  build dependency) emits ~31 pre-existing compiler warnings from `src/`.
  TetraMesh workspace crates are clippy-clean, but `cargo clippy --workspace
  --all-targets -- -D warnings` in CI could be affected by dependency warnings
  depending on toolchain behavior, and the warnings reduce trust.
- Codegen tests mostly assert substrings; several emitted constructs do not
  compile (see P1/P2), which the existing tests do not catch.

**Proposed change:**

1. Fix the pre-existing warnings in `src/` (unused imports/variables/mut,
   dead code, etc.) without behavior changes; keep `cargo test` in Tetra green.
2. Add a test helper in `src/compiler/codegen/generator.rs` tests (or a new
   integration test) that compiles representative generated programs with
   `rustc --edition 2021 --crate-type lib` in a temp directory:
   - scalar phase builtins (`phase_transition`, `phase_get`, `phase_write`,
     `phase_read`, `fold_scalar`, `unfold_scalar`, `folded_observe`)
   - labeled superpose
   - transition declaration (after P1)
   - each repaired construct from P2
   - sin/cos helper (P3 regression)
3. Add snapshot/assert tests that self-contained output contains no unresolved
   `tetra_rt::` references.

**Acceptance criteria:** `cargo test` in Tetra passes; `cargo clippy --all-targets`
reports no warnings in `src/`; generated compile tests pass using only `rustc`
(no new crates).

**Risk:** Low (warning cleanup could touch many lines; review diff carefully).
Can be split: P6a warnings, P6b compile-test harness.

---

### P7 — Optional diagnostics for unsupported phase constructs (P2)

**Current behavior:** Parser/typechecker accept constructs whose codegen
currently emits uncompilable external-runtime references (see P1/P2). Errors
surface only later as Rust compiler errors in generated code.

**Proposed change:** After P1/P2, add typechecker diagnostics for any remaining
construct not supported in the selected runtime mode (e.g., non-scalar
`fold`/`unfold` in embedded scalar mode), with source spans pointing at the
construct. Keep parser behavior unchanged.

**Acceptance tests:** Negative typechecker tests assert specific diagnostics for
unsupported constructs; supported constructs still compile.

**Risk:** Low, but depends on P1/P2/P4 decisions.

---

## 4. Suggested minimal acceptance set for TetraMesh

If you want the smallest change set that unlocks the most value for TetraMesh:

1. **P3** (per-generator `sincos_emitted`) — fixes real correctness bug.
2. **P1** (self-contained transition declarations) — lets TetraMesh express its
   lifecycle state machine in genuine Tetra-Lang.
3. **P2** (fix remaining self-contained phase codegen) — makes all phase
   constructs usable and honest.
4. **P4** (External runtime mode) — shared runtime across generated modules.
5. **P5** (phase-local clear/reset) — clean long-lived job context lifecycle.
6. **P6** (compile tests/warnings) — prevents regressions.

P7 is optional polish.

---

## 5. Verification plan after any accepted change

Because Tetra-Lang is read-only until you approve:

1. Apply accepted changes in a separate branch/worktree of the Tetra repo.
2. Run in `/home/daniel/Desktop/Code/Tetra`:
   - `cargo test`
   - `cargo build --release`
   - new standalone generated-code compile tests
3. Re-run in `/home/daniel/Desktop/Code/Tetra/tetra_mesh`:
   - `cargo build --workspace`
   - `cargo test --workspace`
   - `cargo clippy --workspace --all-targets`
   - `cargo run -p tetramesh-fuzz -- 10000`
   - `cargo run --release -p tetramesh-bench -- --quick`
4. Confirm generated `OUT_DIR/tetramesh_tetra_phase.rs` contains no unintended
   `tetra_rt::` references and that all phase/fold/superpose/transition tests pass.
5. Update `AGENT_DECISIONS.md`, `AGENT_PROGRESS.md`, and architecture Revision
   history (additive only, with verified backup).

---

## 6. Review decision table

Mark one per row. Default is **Pending** (no changes applied).

| ID | Proposal | Decision | Reviewer notes |
|----|----------|----------|----------------|
| P1 | Self-contained `transition` declarations | Accepted — Applied | Implemented in `generator.rs`; target phase persists; debug source-phase assertion |
| P2 | Fix self-contained phase construct codegen | Accepted — Applied | Inline `mv_phase_*` lowering, `MvFolded<T>`, `phase_id_expr` fixed |
| P3 | Per-generator `sincos_emitted` (remove `static mut`) | Accepted — Applied | Field added/reset; two-generation compile test added |
| P4 | Embeddable runtime mode + runtime source export | Accepted — Applied | `RuntimeMode::{Embedded,External}`, `phase_runtime_source()` |
| P5 | Phase-local memory clear/reset/has | Accepted — Applied | Builtins + runtime helpers + TetraMesh wrappers/tests |
| P6 | Warning cleanup + generated-code compile tests | Accepted — Applied (compiler scope) | 41 generator tests incl. standalone `rustc` compile tests; pre-existing unrelated runtime/security/static-analysis failures documented |
| P7 | Diagnostics for unsupported phase constructs | Accepted — Deferred (optional) | Tracked for future; not required for TetraMesh |

---

## 7. Non-goals / constraints honored

- Changes were applied only after explicit reviewer acceptance ("Accept"); edited
  Tetra files were backed up under `/tmp/opencode/tetra_pre_apply_backup/`.
  The TetraKernel source repository remains unmodified.
- No packages installed, no privileged commands, no remote pushes.
- No claims of physical 4D computation; fold/unfold remains opaque phase-bound
  mixing, not encryption; TLS 1.3 remains the security boundary.
- Applied changes are targeted, tested, and individually reversible.
