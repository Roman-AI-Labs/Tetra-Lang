# Tetra PhaseBridge 4D

Native end-to-end demonstration of Tetra’s fourth computational dimension:
**phase-bound folding**, **phase transition**, **wrong-phase rejection**, and
**language-level superpose**.

## Programme

Source: `examples/phasebridge_4d.tetra`

| Step | Behaviour |
|------|-----------|
| 1 | Create payload `84` in **phase A (7)** |
| 2 | `fold_scalar(payload, key)` binds bits to `(key, current_phase)` |
| 3 | `phase_transition(3)` enters **phase B** |
| 4 | Phase B cannot read phase-A local memory (`phase_read` → 0); `unfold_scalar` in B yields garbage |
| 5 | Transition back to phase A |
| 6 | Correct-phase `unfold_scalar` recovers `84` exactly |
| 7 | `superpose { Phase(7): …, Phase(3): …, Phase(1): … }` runs each branch in its phase |
| 8 | Status tag `13` is `1` only if all checks pass |

## Phase semantics

- **Distinguishable phases** are small integer ids (`phase_get` / `phase_transition`).
- **Fold** mixes payload bits with `mix64(key ^ mix64(phase))`. The folded `u64` is opaque to 3D observers (`folded_observe` is a decorrelated view, not the payload).
- **Unfold** uses the same mix. **Wrong phase ⇒ wrong mix ⇒ garbage** (not a silent success). Correct phase + key restores exact bits (XOR is involutive).
- **Phase-local memory** (`phase_write` / `phase_read`) is keyed by `(phase, slot)`. Other phases read `0`.
- These restrictions are **not weakened** for the demo.

Failure mode for incorrect unfold is **runtime value failure** (garbage / non-match), verified by the programme. It is not a type-system hard error for scalar builtins; the demo asserts the semantic reject explicitly (`wrong_rejected == 1`).

## Superpose semantics

```text
superpose { Phase(n): expr, ... }
```

Codegen lowers this to the **inline phase runtime** (no external `tetra_rt` crate):

1. Save current phase.
2. For each branch: `phase_transition(n)`, evaluate `expr`.
3. Restore prior phase.
4. Collapse branch results with deterministic `+`.

Unlabeled `superpose { a, b, c }` evaluates branches sequentially and collapses with `+` (no phase switches).

This is **genuine language-level superpose** with sequential/batched execution. It is **not** hardware quantum execution and **not** automatic multicore parallelism.

## Build & run

```bash
cargo build --release --bin tetra_c
./target/release/tetra_c examples/phasebridge_4d.tetra /tmp/phasebridge_4d.rs
rustc -O -o /tmp/phasebridge_4d /tmp/phasebridge_4d.rs
/tmp/phasebridge_4d
```

Or the automated harness:

```bash
./tests/phasebridge_4d.sh
```

## Output protocol

Each stdout line is `tag * 1_000_000 + value` (via `emit_u64`):

| Tag | Meaning |
|-----|---------|
| 1 | Current phase id |
| 2 | Original payload |
| 3 | Folded handle sample |
| 4 | 3D projection sample |
| 5 | Phase-A local read (visible) |
| 6 | Phase-B local read (0 = invisible) |
| 7 | Wrong-phase unfold sample |
| 8 | Recovered payload |
| 9 | Scalar verify (`1` = exact) |
| 10 | Wrong-phase reject (`1` = did not match payload) |
| 11 | Superpose collapse (`11` = 7+3+1) |
| 12 | Superpose verify |
| 13 | Final bridge status |
| 99999999 | Sentinel |

## What this is not

- Not a network/L3/L4/TLS firewall bypass
- Not a claim of production cryptography
- Not hardware quantum computing
- Not a Python reference model or hand-substituted Rust demo

Everything compiles from `.tetra` through `tetra_c` and the typechecker.
