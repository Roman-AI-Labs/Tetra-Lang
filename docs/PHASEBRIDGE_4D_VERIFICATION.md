# PhaseBridge 4D — Final Verification Report

**Programme:** Tetra PhaseBridge 4D  
**Date:** verification run on local workspace  
**Path:** `.tetra` → `tetra_c` → `rustc` → native binary  

## Feasibility & cost (pre-work)

- **Feasible under $10:** yes. Core phase/fold/unfold builtins and inline
  runtime already existed (`fold_scalar`, `phase_transition`, `phase_*`).
- **Gap closed in this work:** self-contained language-level `superpose`
  (codegen + typechecker collapse type) so demos need no external `tetra_rt`.
- **Billing:** no meter/API was available in this environment. Cost is
  therefore **not guaranteed**; work was kept to a minimal vertical slice
  (no autonomous investigation loops). Do not treat any figure as billed fact.

## Deliverables

| Item | Path |
|------|------|
| Demo programme | `examples/phasebridge_4d.tetra` |
| Compiler integration | `src/compiler/codegen/generator.rs` (self-contained superpose) |
| Typechecker alignment | `src/compiler/typechecker/checker.rs` (collapse type = branch type) |
| Runtime | existing inline `mv_phase_*` / `mv_fold_scalar` (no new crate) |
| Automated tests | `tests/phasebridge_4d.sh` |
| Documentation | `docs/phasebridge_4d.md`, README pointer |

## Build commands (exact)

```bash
cargo build --release --bin tetra_c
./target/release/tetra_c examples/phasebridge_4d.tetra /tmp/phasebridge_4d.rs
rustc -O -o /tmp/phasebridge_4d /tmp/phasebridge_4d.rs
/tmp/phasebridge_4d
./tests/phasebridge_4d.sh
```

## Observed native output (positive demo)

```
1000007          # phase A = 7
2000084          # payload 84
3888849          # folded sample
4141007          # 3D projection sample
5888849          # phase-local visible in A
1000003          # phase B = 3
6000000          # phase-local invisible in B (0)
7000000          # wrong-phase unfold sample
10000001         # wrong-phase rejected
1000007          # back in A
8000084          # recovered 84
9000001          # scalar verify OK
11000011         # superpose 7+3+1 = 11
12000001         # superpose verify OK
13000001         # final bridge status PASS
99999999         # sentinel
```

## Test results

### Positive (required)

| Check | Result |
|-------|--------|
| Value creation in phase A | PASS |
| Native folding | PASS |
| Transition to phase B | PASS |
| Incorrect-phase access rejection | PASS |
| Transition back to phase A | PASS |
| Correct-phase unfolding | PASS |
| Original value recovered | PASS |
| Native superpose execution | PASS |

### Negative (required)

| Check | Result |
|-------|--------|
| Wrong-phase unfolding fails (no leak) | PASS |
| Correct-phase still works after wrong attempt | PASS |

### Unit tests

- `test_generate_superpose_expr` — PASS  
- `test_generate_labeled_superpose` — PASS  
- `test_phase_labeled_superpose` (parser) — PASS  

## Semantics summary

- **Fold binding:** `fold_scalar(v, key)` mixes with `current_phase`; wrong phase cannot recover payload.
- **Phase-local firewall:** `phase_read` returns 0 outside the writer phase.
- **Superpose:** labeled branches `phase_transition` into each phase, evaluate, restore prior phase, collapse with `+`. Sequential/batched — not hardware quantum, not automatic multicore.
- **Typechecker:** still required; programme typechecks before codegen.

## Limitations (honest)

1. Scalar fold wrong-phase failure is **value garbage**, not a hard trap/panic or full dependent type reject.
2. Language-level `fold(expr, Phase(n))` still lowers toward external `tetra_rt` in some paths; the **verified** demo uses builtins (`fold_scalar` / `phase_transition`) that emit the self-contained runtime.
3. Superpose collapse is numeric `+` only (sufficient for the demo; richer collectors not implemented).
4. No network I/O in this demo (by design).
5. Billing visibility unavailable — spend compliance cannot be attested from meters.

## Success definition

**MET:** A real `.tetra` programme compiles via `tetra_c` + typechecker into a native executable and demonstrates phase-bound folding, transitions, wrong-phase rejection, authorised unfold, and language-level superpose.


## Harness presentation

`tests/phasebridge_4d.sh` prints a colour half-page report (story, observed
trace, verification ticks). Cargo/`rustc` noise is quieted; generated Rust
allows `unused_parens` so the demo path is warning-clean.
