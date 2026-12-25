# Tetra Endgame Plan

## Purpose

This document defines the complete path from the current implementation to a
finished, mature, production-grade Tetra language: a language and compiler that
feel like they have existed for a year, are stable enough for real systems work,
and need only maintenance-mode releases rather than foundational work.

“Needs no more work” means **Tetra 1.0 LTS**:

- the language specification is complete and versioned;
- every documented feature has conformance tests and diagnostics;
- the native compiler is self-contained and no longer depends on Rust source
  transpilation;
- the standard library and runtime are sufficient for real programs;
- tooling is complete enough that users do not need internal compiler knowledge;
- performance is measured, reproducible, and competitive with C/Rust on defined
  workloads;
- builds are reproducible, cross-platform, and CI-gated;
- the compiler can self-host or has a proven bootstrap path;
- releases, security policy, compatibility guarantees, and maintenance process
  exist.

This is not a promise that no bug will ever be fixed. It means the project
reaches a stable 1.0/LTS state where the remaining work is ordinary maintenance,
security updates, and optional evolution through a formal RFC process.

---

## 0. Starting Point (Baseline at `33601a4`)

Already present:

- Rust-hosted lexer, parser, AST, typechecker, Rust codegen backend.
- Native `Tetra` CLI: `run`, `build`, `check`, `test`, `fmt`, `bench`, `ir`,
  `llvm`, `new`, `init`.
- `Tetra.toml` project manifest and basic project workflow.
- Tetra IR v1 + conservative optimizer (`src/compiler/ir/`).
- Experimental LLVM backend for numeric/bool/String-literal core, functions,
  control flow, phase state/memory, scalar and generic fold/unfold, superpose,
  output/exit/args builtins.
- Phase-aware semantic diagnostics with spans/snippets.
- `docs/SPEC.md` draft, `docs/cli.md`, `docs/compiler_implementation.md`.
- C/Rust/Tetra benchmark suite + repeated-run statistics script.
- 12 Tetra conformance tests, 29 CLI validation checks, 194 passing Rust unit
  tests (9 pre-existing unrelated failures).

Known foundational gaps:

- full module/import/visibility system and complete grammar coverage;
- full type system, generics/monomorphization, traits/interfaces, match
  exhaustiveness;
- finalized memory/ownership model and undefined-behavior rules;
- complete phase typing and effects;
- IR v2 SSA/CFG/verifier/interpreter/debug info;
- complete LLVM backend (structs, enums, arrays/slices, tuples, `for`, closures,
  methods, generics, MultiVector, HTTP, stdlib);
- custom native backend;
- standard library and stable runtime/ABI;
- formatter/linter/LSP/debugger/package manager/lockfile/registry;
- self-hosting/bootstrap;
- RSS/allocation benchmark reporting and CI performance gates;
- release/security/governance process.

---

## 1. Non-Negotiable Engineering Principles

1. **Correctness before speed.** A fast wrong answer is a failure.
2. **Preserve working behavior.** Incremental migration; keep the Rust backend
   as reference until native backend passes the full conformance suite.
3. **No unverified claims.** Every performance claim has reproducible data,
   flags, hardware, and checksum validation.
4. **Spec before semantics changes.** Any new language rule updates
   `docs/SPEC.md` and gets positive/negative tests.
5. **No hidden undefined behavior.** Document backend-specific behavior or
   eliminate it.
6. **Deterministic, reproducible builds.** Reproducible compiler artifacts and
   stable diagnostics.
7. **One canonical implementation of semantics.** IR interpreter is the
   differential oracle; backends must match it.
8. **Small verified increments.** Each milestone has an explicit exit gate and
   no regression in existing tests.
9. **User-facing stability.** Semantic versioning, deprecation policy, and
   migration tooling after 1.0.
10. **Security by default.** Safe memory model, clear unsafe/FFI boundary,
    dependency review, fuzzing, and disclosure process.

---

## 2. Target End-State Architecture

```text
.tetra source + Tetra.toml
        │
        ▼
  Module Loader / Package Resolver
        │
        ▼
  Lexer → Parser → AST (full spans + error recovery)
        │
        ▼
  Name Resolution / Visibility / Module Graph
        │
        ▼
  Phase-Aware Type, Effect, Ownership Checker
  (generics, traits, match exhaustiveness, memory rules)
        │
        ▼
  Typed Tetra IR v2
  (SSA, CFG, explicit memory, phase metadata, debug info)
        │
        ├──► IR Verifier
        ├──► IR Interpreter (reference semantics + differential tests)
        └──► Optimization Pipeline
             (constant folding, GVN, inlining, loops, SROA,
              alias analysis, phase-aware passes, PGO/LTO hooks)
                    │
          ┌─────────┴──────────┐
          ▼                    ▼
   LLVM Native Backend    Custom Native Backend
   (production default)   (x86_64/aarch64, independence)
          │                    │
          └─────────┬──────────┘
                    ▼
             Object Files → Linker → Native Executable
                    │
                    ▼
         Runtime + Standard Library + ABI
                    │
                    ▼
   Tooling: CLI, formatter, linter, LSP, debugger, docs,
            package manager, build cache, cross-compilation
```

Compiler implementation language path:

1. Rust-hosted compiler (velocity, safety, bootstrap).
2. Port front-end/IR/checker to Tetra incrementally.
3. Stage 0 (Rust) builds Stage 1 (Tetra); Stage 1 builds Stage 2; verify
   behavioral parity and reproducible bootstrap.

---

## 3. End-State Language Surface

### 3.1 Modules and packages

- Module bodies, nested modules, `use` trees, aliases, re-exports.
- Visibility (`pub`, private, restricted if needed).
- `Tetra.toml` packages: dependencies (path/git/registry), features, targets,
  build profiles, tests/examples/benches layout, lockfile.
- Deterministic dependency resolution and vendoring.

### 3.2 Types and generics

- Primitives with explicit widths and defined overflow behavior.
- `bool`, `char`, `String`, byte strings, arrays/slices, tuples, structs, enums.
- Generics with constraints/traits or capabilities; monomorphization strategy.
- Type inference (bidirectional/unification) with clear error messages.
- Match exhaustiveness and unreachable-arm diagnostics.
- `Option`/`Result`-style error handling, no hidden exceptions.
- Casts/conversions explicit and checked where appropriate.
- Phase-specific types, `Folded<T>`, `Superposition`, `PhaseMap`,
  `MultiVector` fully integrated with type checking.

### 3.3 Memory model

Choose and freeze one deterministic model:

- No tracing GC.
- Value semantics + explicit ownership or region/arena model; decide whether
  references/borrowing are exposed.
- Deterministic destruction/drop order.
- Phase-local memory as a typed, checked region with escape analysis.
- Safe/unsafe or FFI boundary clearly marked and audited.
- Allocator interface: system allocator, arena/bump, phase-local arena,
  freestanding/no-alloc mode.

### 3.4 Concurrency and phases

- Thread-local or explicit-context phase state with documented isolation.
- Phase transitions, assertions, fold/unfold, superpose semantics finalized.
- Safe parallel superpose lowering when branches are independent; deterministic
  sequential fallback.
- Synchronization primitives in stdlib (threads/atomics/channels or tasks).
- No data races in safe code.

### 3.5 FFI and ABI

- Stable C ABI for exported functions and extern calls.
- Struct layout rules, calling conventions, symbol mangling documented.
- Header generation or C bindings generator.
- Linking against system libraries and cross-compilation sysroots.

---

## 4. Workstreams and Deliverables

### Workstream A — Specification & Conformance

Deliverables:

- `docs/SPEC.md` complete for 1.0 (grammar, types, memory, phases, runtime,
  stdlib interfaces, ABI, error semantics, compatibility rules).
- Formal grammar file (EBNF or parser grammar source) and examples.
- Golden conformance suite:
  - positive programs with expected stdout/stderr/exit codes;
  - negative programs with expected diagnostic codes/locations;
  - compile-time evaluation tests;
  - runtime phase/fold/superpose tests;
  - FFI/ABI tests;
  - cross-backend differential tests.
- Fuzzers for lexer/parser/typechecker/IR verifier; corpus in CI.
- Spec-change process: RFC template + decision log.

Exit gate:

- Every spec clause has test coverage.
- No known semantic ambiguity remains for 1.0 features.
- Rust backend, LLVM backend, IR interpreter, and custom backend agree on the
  full conformance suite.

### Workstream B — Front-End Completion

Deliverables:

- Lexer: all literal forms, raw strings, escapes, Unicode policy, spans.
- Parser: complete grammar, operator precedence, compound assignment, casts,
  references, slices, generics, attributes/decorators if adopted, `fn@Phase`,
  module bodies, use trees, match patterns, closures.
- Error recovery producing multiple diagnostics per compile.
- Module loader: dependency graph, cycles, visibility, incremental invalidation.
- Name resolution: scopes, shadowing rules, duplicate detection, imports.
- Diagnostics: stable error codes, spans, snippets, notes, fix-it suggestions.

Exit gate:

- Legacy examples either compile or produce intentional, documented diagnostics.
- Parser/typechecker fuzz targets run in CI without crashes/hangs.
- No regression in CLI/examples/benchmarks.

### Workstream C — Type, Phase, Effect, and Memory Analysis

Deliverables:

- Type inference/checking complete for 1.0.
- Generics + constraints + monomorphization plan/implementation.
- Struct/enum/match/exhaustiveness checking.
- Trait/interface or capability resolution.
- Phase type propagation and validation:
  - invalid transitions/operations;
  - phase-local memory access rules;
  - fold/unfold typing and phase binding;
  - superpose branch compatibility;
  - phase escape/leak prevention.
- Effect tracking (pure, IO, allocates, phase-mutating, unsafe/FFI).
- Ownership/region/borrow model checking if adopted; otherwise value/arena rules
  and move/copy semantics.
- Compile-time evaluation (const fn/const items) for folds/keys/phase constants
  where safe.

Exit gate:

- All negative conformance tests report correct codes/spans.
- No accepted program can bypass memory/phase safety rules in safe code.
- Checker deterministic and incremental-cache friendly.

### Workstream D — Tetra IR v2

Deliverables:

- Typed SSA IR with basic blocks/CFG, dominance, explicit memory ops, calls/ABI
  signatures, globals/constants, phase metadata, effect flags, source spans and
  debug locations.
- AST → IR lowering for all 1.0 constructs; IR textual format parser/printer.
- IR verifier covering types, dominance, terminators, memory validity, phase
  rules, ABI/calling conventions.
- IR interpreter/reference evaluator matching spec semantics.
- IR-level test framework and snapshot tests.
- Debug-info generation model (DWARF line tables, variables, types).

Exit gate:

- Verifier rejects malformed IR with diagnostics.
- IR interpreter passes all conformance tests.
- Rust backend and LLVM backend match interpreter on conformance suite.
- IR can be serialized/deserialized for incremental compilation.

### Workstream E — Production LLVM Backend

Deliverables:

- Full coverage of 1.0 language:
  - primitives/strings/arrays/slices/tuples/structs/enums/match;
  - functions/closures/generics via monomorphization;
  - full control flow (`for`, `if` expressions, labeled break/continue if any);
  - globals/constants/modules/visibility;
  - phase state/memory/fold/unfold/superpose;
  - FFI and C ABI;
  - MultiVector/geometric algebra operations as stdlib/runtime if retained.
- Debug info (DWARF), optimization levels (`-O0`..`-O3`, `-Os`), LTO, PGO
  support.
- Target CPU feature selection and cross-compilation target triples/sysroots.
- Linker driver: system linker + bundled fallback where needed; static/dynamic
  linking options.
- Backend diagnostics with source spans.
- Feature gates for experimental pieces; no silent fallback to Rust codegen once
  native backend is default.

Exit gate:

- All conformance tests pass natively via LLVM without generating Rust source.
- Debugger can inspect variables/line numbers in a native binary.
- Cross-compilation matrix produces runnable binaries for supported targets.
- Reproducible builds verified.

### Workstream F — Custom Native Backend

Goal: remove the hard LLVM dependency for full independence.

Deliverables:

- Start with one architecture (x86_64 or aarch64 based on primary test hardware).
- IR → machine IR → instruction selection → register allocation → object
  emission; calling convention and ABI implementation.
- Support full 1.0 language either directly or by lowering unsupported complex
  operations to runtime calls, matching semantics.
- Differential testing against LLVM backend and IR interpreter.
- Second architecture after first passes full suite.
- Keep LLVM backend available as an optional accelerated backend.

Exit gate:

- Custom backend passes full conformance suite on supported architecture(s).
- No semantic divergence from reference interpreter.
- Builds real programs (CLI tools, stdlib tests, benchmark kernels) without
  LLVM.

### Workstream G — Performance Engineering

Measurement first:

- Extend repeated benchmark reporting with:
  - warm-up, N repeated runs, median/mean/stdev/min/max;
  - peak RSS and allocation counts;
  - checksums/output validation;
  - compiler flags/backend/target CPU/OS/memory/commit metadata;
  - JSON + Markdown + CI dashboard.
- Keep comparable C/Rust/Tetra workloads and Tetra-only workloads separate.
- Define acceptance workloads and regression thresholds.

Optimizer pipeline (each pass tested + measured):

1. Constant folding, DCE, unreachable block removal.
2. Copy propagation, GVN/LVN, CSE.
3. Inlining, specialization, monomorphization cleanup.
4. Loop transforms: LICM, unrolling, strength reduction, IV simplification.
5. SROA/mem2reg, scalar replacement of aggregates.
6. Alias analysis, load/store forwarding, dead-store elimination.
7. Safe bounds-check elimination.
8. Phase-aware passes:
   - static phase propagation/constant phase evaluation;
   - remove redundant transitions/assertions;
   - lower phase-local memory to registers/stack when non-escaping;
   - eliminate fold/unfold when phase+key are compile-time constants;
   - per-phase function specialization when profitable;
   - superpose parallel/SIMD lowering when independent and enabled;
   - compact phase-memory layout/arena allocation.
9. Backend tuning: LLVM `-O3`/LTO/PGO, target features, vectorization/FMA,
   controlled fast-math options only when semantics allow.
10. Runtime/allocator optimization: arena/bump allocation, fewer copies, compact
    enums/options, loop fusion/zero-cost iterators, no hot-path dispatch.

Performance targets:

| Metric | 1.0 Target |
|---|---|
| Correctness | 100% checksum/output match across C/Rust/Tetra |
| Comparable geomean | ≥ 1.0× C and ≥ 1.0× Rust on defined suite |
| Phase workloads | Measured improvement vs naive runtime lowering |
| Memory | Peak RSS reported; no unexplained regressions |
| Regression gate | CI blocks median regression beyond threshold |
| Reproducibility | Results reproducible with recorded metadata |

No improvement claim without before/after measurement.

### Workstream H — Runtime, ABI, and Standard Library

Runtime:

- Minimal startup/teardown; deterministic initialization.
- Allocator trait/interface: system, arena, phase-local, freestanding.
- Panic/abort/error model with hooks.
- Thread/runtime support and phase context model.
- FFI bridge and C ABI.
- Optional `#![no_std]`-like/freestanding profile.

Standard library (core modules, each tested + documented):

- `core`: primitives, traits/capabilities, option/result, operators.
- `mem`: allocation, arenas, layout.
- `string`: owned strings, slices, UTF-8 handling, formatting/parsing.
- `collections`: Vec, HashMap/BTreeMap, deque, iterators.
- `io`: stdin/stdout/stderr, files, args, env, buffered IO.
- `math`: numeric conversions, integer/float helpers, geometric algebra if
  retained.
- `phase`: phase transitions, phase-local memory, fold/unfold, superpose
  helpers, phase-aware state machines.
- `sync`/`thread`: threads, atomics, channels/locks or async/task model.
- `net`: TCP/UDP/loopback helpers after core stability; explicit security
  boundaries (PhaseServer loopback only unless intentionally expanded).
- `fmt`/`parse`/`json`/serialization helpers as needed.
- `test`: assertions, test runner hooks, property test helpers.

Exit gate:

- Representative real programs build and run natively without Rust fallback:
  CLI file tool, TCP loopback server, JSON/serialization tool, phase state
  machine, benchmark kernels.
- Every public stdlib item documented and tested.

### Workstream I — Developer Tooling & Package Workflow

Deliverables:

- CLI complete: `new`, `init`, `add`, `remove`, `run`, `build`, `check`, `test`,
  `bench`, `fmt`, `lint`, `doc`, `clean`, `update`, `publish` (optional).
- `Tetra.toml` + lockfile + path/git/registry dependencies.
- Build cache/incremental compilation; parallel builds; build profiles.
- Formatter: token-aware, comment-preserving, idempotent.
- Linter with configurable rules and `--fix` for safe fixes.
- Language server (LSP): diagnostics, completion, hover, definition, references,
  rename, formatting, code actions.
- Debugger: DWARF + GDB/LLDB or DAP integration; phase state inspection.
- Documentation generator and searchable docs site.
- Cross-compilation, reproducible builds, release channels (stable/nightly),
  installer/uninstaller, shell completions, uninstall.
- Editor integration instructions.

Exit gate:

- New user can install, create project, add module/dependency, build, test,
  format, lint, debug, and publish docs using only public documentation.

### Workstream J — Self-Hosting & Bootstrap

Deliverables:

- Port lexer/parser/module loader to Tetra.
- Port AST/IR/typechecker/optimizer in stages; keep Rust compiler as Stage 0.
- Bootstrap chain:
  - Stage 0 (Rust) builds Stage 1 (Tetra);
  - Stage 1 builds Stage 2;
  - Stage 1 and Stage 2 pass same conformance suite;
  - reproducible bootstrap artifact hash verified where feasible.
- Port standard library and compiler test harness.
- Retire Rust-hosted compiler only after bootstrap is proven reproducible and
  cross-platform.

Exit gate:

- Self-hosted compiler builds stdlib, examples, benchmarks, and itself.
- Full conformance suite passes under self-hosted compiler.
- Release artifact can be built from source with documented bootstrap steps.

### Workstream K — Ecosystem, Governance, Release

Deliverables:

- Semantic versioning policy and compatibility guarantees.
- RFC process for language/stdlib changes with decision log.
- Security policy: responsible disclosure, dependency review, fuzzing, audit
  checklist for unsafe/FFI.
- Release process: reproducible artifacts, checksums/signatures, release notes,
  LTS branch, backport policy.
- Package registry/ecosystem plan (or curated local/remote package index).
- CI matrix:
  - Linux x86_64/aarch64, macOS if supported, Termux/proot;
  - debug/release, Rust backend/LLVM/custom backend;
  - conformance, unit tests, fuzzing smoke, benchmarks, docs, installer.
- Issue triage labels/milestones; contributor guide and code of conduct.
- Performance dashboard and public benchmark methodology.

Exit gate:

- 1.0 release checklist complete; LTS branch and security process active.

---

## 5. 12-Month Sequencing (Parallel Workstreams)

### Q1 — Foundation Lock

- Complete `docs/SPEC.md` and formal grammar.
- Resolve all phase/memory/generics/error semantics ambiguities.
- Expand conformance suite to cover full core language.
- Complete module loader, name resolution, parser recovery, full type/phase
  checking for core language.
- Start IR v2 SSA/CFG + verifier + IR interpreter.
- Upgrade benchmark stats with RSS/CI thresholds.

Gate: IR interpreter and Rust backend agree on core conformance; spec has no
open core ambiguities.

### Q2 — Native Completeness

- Finish IR v2 lowering/verifier/interpreter for all 1.0 constructs.
- Complete LLVM backend coverage: structs/enums/match/arrays/slices/tuples,
  generics/monomorphization, closures, `for`, phase ops, FFI.
- Add debug info and backend conformance tests.
- First optimization pipeline (constant folding, DCE, inline, GVN, loops, SROA,
  alias analysis).
- Runtime/ABI core + initial stdlib (`core`, `mem`, `string`, `io`, `math`,
  `phase`, `collections`).

Gate: real example programs compile and run natively through LLVM with no Rust
source generation; all conformance tests pass on Rust + LLVM + interpreter.

### Q3 — Production Readiness

- Finish stdlib (collections, formatting/parsing, sync, networking, serialization,
  test helpers).
- Tooling: project manifest dependencies/lockfile, build cache, formatter,
  linter, LSP, debugger, docs generator.
- Phase-aware optimizer passes + performance tuning; publish repeated benchmark
  reports with memory/RSS and regression gates.
- Cross-compilation, reproducible builds, CI matrix, installer/release pipeline.
- Fuzzing, security review, diagnostics polish.

Gate: representative real-world programs run natively; benchmarks at/above
target on defined suite; tooling workflow usable end-to-end.

### Q4 — Independence & 1.0

- Custom native backend for primary architecture; differential validation
  against LLVM/interpreter.
- Begin/complete self-hosting bootstrap: port front-end/IR/checker; Stage 0 →
  Stage 1 → Stage 2 verification.
- Finalize RFC/governance/security/release/LTS docs.
- 1.0 release candidate hardening: bug bash, compatibility audit, docs audit,
  packaging, installer validation, performance final report.

Gate: 1.0 release checklist green; LTS release published; remaining work is
maintenance/RFC-driven evolution.

---

## 6. Definition of Done Checklist for 1.0 LTS

### Language
- [ ] Full grammar and semantics in `docs/SPEC.md`, versioned.
- [ ] No open semantic ambiguities for 1.0 features.
- [ ] Memory/ownership/phase/effect rules fully specified and enforced.
- [ ] Stable diagnostics with codes/spans/snippets/suggestions.

### Compiler
- [ ] IR v2 SSA/CFG verifier + interpreter complete.
- [ ] Rust backend retained as reference only (not user default).
- [ ] LLVM backend complete for all 1.0 language features.
- [ ] Custom backend passes full conformance on supported architecture(s).
- [ ] Native builds require no Rust transpilation.
- [ ] Debug info works with GDB/LLDB or DAP.

### Runtime & Stdlib
- [ ] Runtime/ABI documented and stable.
- [ ] Stdlib covers core/string/collections/io/math/phase/sync/net/test.
- [ ] Real programs (CLI, file processing, loopback HTTP, phase state machine,
  benchmarks) build and run natively.
- [ ] FFI/C ABI tested.

### Tooling
- [ ] `Tetra new/init/add/run/build/check/test/bench/fmt/lint/doc`.
- [ ] `Tetra.toml` dependencies + lockfile + build cache.
- [ ] Formatter idempotent and comment-preserving.
- [ ] LSP diagnostics/completion/hover/definition/references/format.
- [ ] Debugger workflow documented and tested.
- [ ] Cross-compilation and reproducible builds supported.
- [ ] Installer + shell completions + uninstall path.

### Performance
- [ ] Reproducible benchmark suite with checksums, repeated runs, median/stdev,
  RSS/allocation, metadata, and CI regression gates.
- [ ] Comparable workloads ≥ 1.0× C and ≥ 1.0× Rust geomean on defined suite.
- [ ] Phase-aware optimizations measured and documented.
- [ ] No performance claim without evidence.

### Self-hosting & Release
- [ ] Stage 0 → Stage 1 → Stage 2 bootstrap passes conformance.
- [ ] Reproducible bootstrap verified.
- [ ] Semver/compatibility/deprecation policy published.
- [ ] RFC process and decision log active.
- [ ] Security policy, fuzzing, dependency review, disclosure process active.
- [ ] CI matrix green across supported platforms/backends.
- [ ] 1.0 LTS release artifacts signed/checksummed and documented.

### Documentation & Community
- [ ] Language reference, tutorials, cookbook, stdlib docs, compiler internals,
  CLI docs, migration/upgrade guide, known limitations.
- [ ] Contributor guide, issue triage, code of conduct.
- [ ] Performance dashboard/report published.

---

## 7. Risk Register

| Risk | Mitigation |
|---|---|
| Performance claims outrun evidence | Checksum-validated repeated benchmarks, metadata, CI regression gates, no unmeasured claims |
| Scope explosion across language/compiler/stdlib/tooling | Milestone gates, Q1–Q4 sequencing, keep Rust backend until native passes conformance |
| Memory model delays everything | Freeze simplest deterministic model early; add advanced features only via RFC |
| LLVM dependency/version drift | Pin supported LLVM range, test matrix, custom backend independence path |
| Self-hosting too early | Only after IR v2/conformance stable; Stage 0 fallback preserved |
| Android/noexec/case-insensitive filesystem issues | CI on Termux/proot and case-sensitive Linux; distinct filenames; build staging on executable FS |
| Benchmark noise/variance | Warm-up, repeats, median/stdev, pinned metadata, checksum validation |
| Backend semantic divergence | IR interpreter as oracle; differential conformance on every backend |
| Tooling ecosystem fragmentation | Single canonical manifest/CLI/LSP/doc generator; RFC for changes |
| Security/FFI bugs | Safe-by-default model, explicit unsafe/FFI boundary, fuzzing, review checklist |

---

## 8. First 30 / 60 / 90 Days (Execution Kickoff)

### First 30 days
1. Finish `docs/SPEC.md` core sections and formal grammar; add missing
   positive/negative conformance tests.
2. Complete module/import/visibility parsing and name resolution for core
   programs.
3. Implement IR v2 SSA/CFG skeleton + verifier + interpreter for core constructs.
4. Extend LLVM backend to arrays/slices/tuples/structs/enums/match/`for`.
5. Add RSS/allocation measurement and CI thresholds to repeated benchmark
   reporting.

### Days 31–60
1. Complete generics/monomorphization and match exhaustiveness for core.
2. Finish LLVM backend full core conformance + debug info prototype.
3. Implement first optimization passes with differential tests and measurements.
4. Build core stdlib (`core`, `mem`, `string`, `io`, `math`, `phase`) with tests.
5. Add `Tetra.toml` dependencies/lockfile and build cache design.

### Days 61–90
1. Finish IR interpreter differential suite across Rust/LLVM/interpreter.
2. Add formatter token-aware implementation and linter MVP.
3. Implement LSP MVP (diagnostics, hover, definition, format).
4. Expand benchmark workloads and publish first repeated-run report with memory.
5. Prototype custom backend codegen for one architecture on a tiny subset.
6. Write RFC/security/release process drafts.

---

## 9. What “Finished” Looks Like Operationally

After 1.0 LTS:

- A new contributor can build Tetra from source using documented bootstrap steps
  and reproduce release artifacts.
- A user can install `Tetra`, create a project, write phase-aware systems code,
  use stdlib, format/lint/debug, and build native binaries on supported
  platforms.
- A performance question is answered by running the documented benchmark suite
  and reading a reproducible report with medians, variance, memory, flags, and
  hardware.
- A language change goes through an RFC, updates the spec, adds conformance
  tests, and passes CI across backends.
- A security issue has a disclosure and patch/backport process.
- The project’s active work is maintenance, bug fixes, security updates,
  performance tuning within compatibility guarantees, and optional RFC-driven
  evolution — not foundational compiler/language construction.


---

## Status Snapshot (endgame implementation continuation)

Implemented and verified in the current repository:

- Native `Tetra` CLI with `run/build/check/lint/test/fmt/bench/ir/llvm/lsp/new/init/add/remove/update`, `--backend rust|llvm|interp`, install/uninstall scripts.
- Language: functions, typed locals, control flow, structs, enums (unit/tuple),
  fixed arrays, tuples, match, generics + LLVM monomorphization, closures
  (Rust/interpreter capture; LLVM typed non-capturing), methods, phase
  transitions/memory, scalar+generic fold/unfold, superpose, basic file/string/
  math/time/console builtins.
- Compiler: IR verifier + reference interpreter, Rust backend, LLVM backend with
  Rust/LLVM/interpreter parity checks, conservative optimizer.
- Tooling: project manifest + local path dependencies + lockfile, linter,
  brace-aware formatter, LSP server + VS Code extension, test runner, benchmark
  suite + repeated statistics/RSS/regression gates, standalone native benchmark.
- Tests: 228 Rust tests, 23 Tetra conformance tests, backend parity harness,
  CLI validation, install/uninstall validation, hardening tests.

Still outstanding before claiming full 1.0 LTS: cross-file module loader,
structured error handling/collections/process APIs, complete LLVM coverage for
remaining backend-specific features, custom native backend, self-hosting
bootstrap, remote registry, debugger/DAP, full CI/release signing/fuzzing.
