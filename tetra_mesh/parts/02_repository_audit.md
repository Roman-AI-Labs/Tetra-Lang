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
