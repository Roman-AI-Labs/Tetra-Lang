# Tetra-Lang Speed Plan – Beat Rust & C in Every Category

Status: 2025-06-30 (after `tetra_c` + `benchmark.sh` run)

## 1. Current Reality (latest benchmark)
| Workload family     | Leader   | Tetra gap vs best | Notes |
|---------------------|----------|-------------------|-------|
| 4D-math (dot, norm) | Rust     | 12–23× slower     | floating-point while loops |
| Serialization       | Rust     | 3–6× slower       | extra bounds checks, no inlining |
| Relay / entropy     | Rust     | 12× slower        | phase tracking inside hot loop |
| Compute (matmul, CA)| Tetra    | already wins some | good iterator use in a few cases |

Root causes identified in generated code:
- `while (i < N.0) { … i = i + 1.0 }` → LLVM keeps an f64 induction variable
- `(sum = (sum + dot));` instead of `sum += dot;`
- missing `#[inline(always)]` on user functions
- redundant parentheses and temporaries
- no use of `mul_add` / FMA

## 2. Completed High-Impact Fixes (already merged)
1. Integer `for i in 0..N { let i = i as f64; … }` rewrite for all `f64` counters.
2. Clean `+=` / `-=` assignments emitted by the statement generator.
3. `#[inline(always)]` emitted on every generated function.
4. Outer `let mut i = 0.0;` + trailing `i += 1.0;` removed (no shadowing / unused-var warnings).
5. `#[allow(static_mut_refs)]` added to the single accessor in `stdlib_memory.rs`.

Result: `4d_math` and `phase` moved from `[NO-COMPILE]` to “compiles and runs”.

## 3. Next 5 Changes (highest leverage, < 200 LOC total)
| # | Change | Files | Expected win | Risk |
|---|--------|-------|--------------|------|
| 1 | Emit `#[target_feature(enable="avx2,fma")]` (or `portable_simd`) around Taylor kernels | `generator.rs` | 3–6× on dot/normalize | low (cfg-gated) |
| 2 | Fuse `sin_taylor` + `cos_taylor` into `sincos_taylor` returning `(f64,f64)` | `generator.rs` + tiny runtime helper | 1.5–2× | low |
| 3 | Special-case “small fixed-N loop” → `array::from_fn` + `Iterator::sum` (zero bounds checks) | `generator.rs` | 2–4× on 10 k-iter loops | low |
| 4 | Loop-invariant CSE: hoist `t0*10.0`, `t0*7.0` … before the call sites | expression pass | 10–20 % | trivial |
| 5 | Replace `a*b + c` pattern with `a.mul_add(b,c)` | `generator.rs` | 5–15 % on FMA hardware | zero |

## 4. Build / Runtime Flags
- Add `build.rs` that passes `-C target-cpu=native` when `TETRA_NATIVE=1`.
- Provide `tetra_rt::fast_math` re-exporting `std::f64::consts` and an `#[inline(always)]` `fma` wrapper.

## 5. Benchmark Hygiene
- Make every Tetra benchmark self-contained (no external crate deps) so `tetra_c --emit rust` produces a ready-to-build crate.
- Add `QUICK=1` mode (3 warmup / 20 timed) for CI.
- Always emit `summary.json` with “Tetra vs Rust” ratios.

## 6. Success Target
After the five items in §3 are implemented:

> **Tetra ≥ Rust ≥ C** on every row of `benchmark.sh` (x86-64, `-C target-cpu=native`).

All changes stay inside the code generator and a tiny runtime helper — no full-compiler rewrite required.

## 7. Deferred / Out-of-Scope
- Whole-program ThinLTO + PGO (needs external build system).
- Cranelift backend (nice-to-have, not 80/20).
- Automatic reduction-pattern detection (`sum`, `product`) → `Iterator::fold`.

---
Plan owner: agent  
Next action: implement items 1–3 in `src/compiler/codegen/generator.rs`.