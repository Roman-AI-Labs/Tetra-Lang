# Tetra Architecture & Performance Plan

## 0. Ground Rules & Success Definition

Tetra must evolve incrementally from the existing compiler and preserve all
currently working functionality. It must not regress the existing CLI, examples,
benchmarks, or Rust backend while moving toward a native compiler.

“Faster than Rust and C” is not a universal property — it depends on workload,
compiler flags, hardware, and runtime. The engineering target is:

> **On a defined, reproducible benchmark suite, Tetra must match or beat
> equivalent Rust and C implementations on geometric-mean performance, with
> transparent per-workload results and no benchmark cheating.**

Success requires:

- A real native compiler pipeline: **Tetra source → Tetra IR → native machine
  code**, not Rust source transpilation as the primary path.
- Correctness and language semantics locked by a conformance suite.
- Production tooling: CLI, formatter, project manifest/package workflow,
  diagnostics, debug info, tests, CI, docs, installer.
- Measured performance with medians, variance, memory, compiler flags, hardware,
  and backend recorded.
- Honest reporting: no “faster than C/Rust” claim without reproducible
  measurements.

## 1. Current Baseline

Existing assets to build on:

- Lexer, parser, AST, typechecker, Rust backend (`src/compiler/`).
- `Tetra` CLI with `run`, `build`, `check`, `test`, `fmt`, `bench`, `ir`, `llvm`.
- Tetra IR v1 and conservative optimizer (`src/compiler/ir/`).
- Experimental LLVM backend covering core functions, control flow, phase
  state/memory, scalar fold/unfold, superpose, and output builtins
  (`src/compiler/llvm/`).
- C/Rust/Tetra benchmark suite and `results_live` reporting.
- 8 runnable examples, 9 Tetra tests, 20-check CLI validation.
- Known gaps: legacy grammar, full type system, ownership/memory model, stdlib,
  LLVM subset completeness, benchmark statistics, self-hosting.

## 2. Target Compiler Architecture

```text
.tetra source
   │
   ▼
Lexer ──► Parser ──► AST
                      │
                      ▼
             Name Resolution / Module Loader
                      │
                      ▼
          Phase-Aware Type & Effect Checker
          (types, phases, memory, purity, errors)
                      │
                      ▼
               Typed Tetra IR v2
          (SSA, CFG, explicit memory, phase metadata)
                      │
          ┌───────────┼────────────┐
          ▼           ▼            ▼
     IR Verifier   Optimizer    Debug/Info
          │           │
          └───────────┴────────────┘
                      │
          ┌───────────┴────────────┐
          ▼                        ▼
     Native Backend           Future Custom Backend
   (LLVM first, optional)    (x86_64/aarch64)
          │
          ▼
     Object Files → Linker → Native Executable
```

**Compiler implementation language:** keep the compiler in Rust initially for
velocity and safety; later self-host the front-end and IR in Tetra once the
language is mature enough. “Own compiler” means Tetra owns the full pipeline and
does not depend on generating Rust source.

## 3. Workstreams and Phases

### Phase 1 — Language Specification & Conformance Suite

**Goal:** Freeze what Tetra means before optimizing it.

Deliverables:

- `docs/SPEC.md` covering lexical grammar, modules/imports/visibility, type
  system/generics/ownership, phase semantics, evaluation order, overflow rules,
  error handling, FFI/ABI, runtime guarantees, and undefined behavior.
- Resolve documented ambiguities:
  - `Phase(a..b)` endpoint semantics;
  - valid transition graph vs unrestricted transitions;
  - duplicate labeled superpose branches;
  - wrong-phase unfold behavior.
- Golden conformance tests: source + expected stdout/stderr/exit code/diagnostics.
- Negative tests for every semantic rule.

Exit gate:

- Every documented rule has at least one positive and one negative test.
- Existing examples/benchmarks either pass or are explicitly marked legacy-unsupported.

### Phase 2 — Front-End Hardening

**Goal:** Make parsing and semantic analysis complete enough for real programs.

Tasks:

- Improve lexer/parser: module bodies, `use` trees, paths, `fn@Phase`, phase
  annotations on functions/types, operator precedence, compound assignment,
  casts, references/slices/generics, error recovery, spans on every AST node.
- Name resolution: module graph, imports, visibility, duplicate definitions,
  cyclic imports.
- Type system: inference, generics + monomorphization plan, structs/enums/match/
  exhaustiveness, integer widths/float rules, traits/interfaces or capability
  model.
- Memory model: deterministic no-GC model (ownership or arena/region), typed
  phase-local memory, decision on references/borrowing.
- Complete phase-aware semantic analysis: phase propagation, illegal operations,
  fold/unfold typing, superpose branch compatibility, phase-memory access,
  effects (pure / IO / phase-mutating / allocates).
- Diagnostics: filename, line, column, span, snippet, notes, suggested fixes.

Exit gate:

- All conformance tests pass.
- Legacy examples either compile or fail with intentional, documented diagnostics.
- No regression in existing CLI/examples/benchmarks.

### Phase 3 — Tetra IR v2 (SSA + Verification + Debug Info)

**Goal:** Make IR the single source of truth for optimization and native backends.

Tasks:

- Typed SSA values, basic blocks/CFG, explicit memory ops, ABI call signatures,
  phase metadata, effect annotations, source spans/debug locations.
- AST → IR lowering for all supported constructs.
- IR verifier (types, dominance, terminators, phase rules, memory validity).
- Textual IR printer/parser and IR interpreter/reference evaluator.
- Migrate Rust backend to consume IR first, then retain as bootstrap/reference.

Exit gate:

- Verifier rejects malformed IR with clear diagnostics.
- Every conformance test lowers to IR and verifies.
- IR interpreter matches Rust backend on all supported tests.

### Phase 4 — Native Compiler Backend

**Goal:** Compile Tetra directly to native executables.

Strategy: **LLVM first for correctness and speed-to-market; custom backend later
for independence.**

#### 4A. Production LLVM backend

- Complete language coverage: primitives, strings, arrays/slices, tuples,
  structs/enums/match, functions, generics via monomorphization, closures, full
  control flow, globals/constants/modules/FFI.
- Full phase runtime lowering: transitions, phase-local memory, fold/unfold
  (generic + scalar), labeled/unlabeled superpose.
- Debug info (DWARF), ABI/calling convention, linking driver.
- Backend selection: LLVM native default once complete; Rust backend retained
  during transition.
- Cross-compilation support (target triple, sysroot).

#### 4B. Custom native backend (later)

- Start with one architecture (x86_64 or aarch64).
- Register allocation, instruction selection, calling convention, object
  emission.
- Use LLVM as differential oracle until full conformance passes.
- Only switch default after conformance + benchmark validation.

Exit gate:

- All conformance tests compile and run natively through LLVM.
- Native output matches IR interpreter/Rust reference.
- No dependency on `rustc` for normal user compilation.

### Phase 5 — Performance Engineering Program

**Goal:** Make Tetra genuinely competitive with C and Rust on measured workloads.

#### 5A. Measurement infrastructure first

- Warm-up + repeated runs; median/min/max/stddev; peak RSS/allocation counts
  where feasible; compiler version/flags/backend/CPU/OS/memory recorded;
  machine-readable JSON + Markdown report; CI regression thresholds.
- Directly comparable C/Rust/Tetra kernels; Tetra-only phase workloads clearly
  separated; correctness checksums; equivalent algorithms/flags.

#### 5B. Optimizer pipeline

1. Constant folding, DCE, unreachable block removal.
2. Copy propagation, GVN/LVN, CSE.
3. Inlining, specialization, monomorphization.
4. Loop optimizations: LICM, unrolling, strength reduction, IV simplification.
5. Scalar replacement of aggregates, SROA, mem2reg.
6. Alias analysis + load/store optimization.
7. Dead store elimination, safe redundant bounds-check elimination.
8. Phase-aware optimizations: static phase propagation/constant evaluation;
   redundant transition/assert removal; phase-local memory to registers/stack
   under escape analysis; compile-time fold/unfold elimination when phase+key
   are constant; per-phase specialization; superpose parallel/SIMD lowering
   where safe; phase memory layout/arena packing.
9. Backend: LLVM `-O2/-O3`, LTO, PGO, target CPU features, vectorization/FMA,
   correct fast-math options.
10. Runtime/allocator: arena/bump allocation, fewer string/collection copies,
    loop fusion/zero-cost iterators, compact enums/options, no hot-path runtime
    dispatch.

Every optimization requires correctness tests before/after, differential tests
against reference, measured effect, and documented semantics preservation.

Exit gate:

- Defined benchmark suite shows Tetra at parity or better than C/Rust on target
  workloads.
- No optimization changes observable behavior.
- Performance report reproducible from a clean checkout.

### Phase 6 — Runtime, ABI, and Standard Library

- Minimal startup/shutdown, allocator interface (system/arena/phase-local),
  panic/error model, concurrency/runtime model, FFI/C ABI, optional freestanding.
- Stdlib: core primitives/strings/slices/arrays/options/results; collections;
  I/O; formatting/parsing; math/numeric conversions; concurrency; phase runtime;
  networking after core stability; tests and docs for public APIs.

Exit gate:

- Real programs (CLI tools, file processing, loopback HTTP, benchmark kernels)
  build with the native backend and no Rust fallback.

### Phase 7 — Tooling & Developer Experience

- `Tetra new/init/add/run/build/test/bench/check/fmt/doc`.
- Project manifest (`Tetra.toml`) + lockfile.
- Package manager/registry (local path deps first, remote later).
- Token-aware idempotent comment-preserving formatter.
- Configurable linter.
- LSP: diagnostics, go-to-definition, references, hover, formatting, completion.
- Debugger: DWARF + DAP or GDB/LLDB integration.
- Documentation generator, reproducible builds, cross-compilation, release
  channels, installer/uninstaller/shell completions.
- CI matrix: Linux x86_64/aarch64, Termux/proot, debug/release, Rust + LLVM
  backends, conformance + benchmarks + docs.

Exit gate:

- New user can install, create a project, add a module, build, test, format,
  and debug from docs alone.

### Phase 8 — Self-Hosting and Ecosystem

- Port lexer/parser/IR/typechecker incrementally to Tetra.
- Bootstrap chain: Stage 0 (Rust-hosted) builds Stage 1 Tetra compiler; Stage 1
  builds Stage 2; behaviorally matching artifacts.
- Port stdlib/compiler tests; publish language reference/tutorials/migration
  guides; package registry after tooling stable.

Exit gate:

- Stage 1 self-hosted compiler passes full conformance and builds stdlib/examples.

## 4. Recommended Execution Order

1. Spec + conformance suite.
2. Front-end/type/phase analysis hardening.
3. IR v2 + verifier + interpreter.
4. Complete LLVM backend.
5. Benchmark methodology upgrade.
6. Optimizer pipeline + phase-aware performance work.
7. Runtime/stdlib/ABI.
8. Tooling: manifest, formatter, LSP, debugger, docs.
9. Custom backend / self-hosting.
10. Ecosystem and release process.

## 5. Performance Targets & Acceptance Criteria

| Metric | Target |
|---|---|
| Correctness | 100% checksum/output match across C/Rust/Tetra |
| Native backend | All conformance tests pass without Rust source generation |
| Geomean throughput | ≥ 1.0× C and ≥ 1.0× Rust on defined comparable workloads |
| Phase workloads | Measured improvement over naive runtime lowering |
| Memory | No unexplained regressions; report peak RSS |
| Reproducibility | Results reproducible with recorded flags/hardware/compiler version |
| Regression gate | CI fails if median performance drops beyond threshold |
| Claim discipline | No “faster than X” claim without published reproducible report |

## 6. Risks & Mitigations

- **“Faster than C/Rust” overclaiming** → define workloads, measure median/
  statistics, report parity and wins honestly.
- **Scope explosion** → milestone gates; keep Rust backend working until native
  backend passes conformance.
- **LLVM dependency** → optional backend; custom backend later.
- **Phase semantics ambiguity** → resolve in spec before optimizer relies on it.
- **Memory model complexity** → simple deterministic model first; advanced
  features after core stability.
- **Benchmark noise** → repeated runs, warm-up, pinned environment, checksums,
  metadata.
- **Case-insensitive Android filesystem** → distinct filenames for binaries/
  modules; CI on case-sensitive Linux too.
- **Noexec `/sdcard`** → stage builds on executable filesystems; test both.
- **Self-hosting too early** → only after language and IR stabilize.

## 7. Immediate Next Steps

1. Write `docs/SPEC.md` and resolve the four phase ambiguities.
2. Expand `tests/tetra` into a conformance suite with expected diagnostics/exit
   codes.
3. Extend LLVM backend to complete control flow, generics/monomorphization,
   structs/enums, arrays/slices, strings, and generic fold/unfold.
4. Add IR interpreter and differential test runner against Rust and LLVM.
5. Upgrade benchmark reporting to repeated runs + median/stddev/RSS/metadata.
6. Add optimizer tests and phase-aware passes with before/after measurements.
7. Add `Tetra.toml` project manifest and `Tetra new/build/test` workflow.
8. Define memory model and stdlib core API.
9. Build CI matrix and release/install pipeline.
10. Begin custom backend/self-hosting only after native LLVM path passes full
    conformance.
