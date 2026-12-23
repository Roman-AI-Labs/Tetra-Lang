#!/usr/bin/env bash
# Reproducible verification of TetraMesh's genuine Tetra-Lang integration.
#
# Pipeline:
#   resources/tetramesh_tetra_phase.tetra
#       -> tetra_c (Tetra-Lang parser -> typechecker -> Rust codegen)
#       -> generated Rust
#       -> rustc standalone compile
#       -> generated Rust + assertion harness execution
#
# The Tetra-Lang source tree is treated as READ-ONLY: its cargo build uses a
# temporary CARGO_TARGET_DIR, and no source files are written there.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TETRA_ROOT="${TETRA_ROOT:-$(cd "$ROOT/.." && pwd)}"
TETRA_SRC="$ROOT/resources/tetramesh_tetra_phase.tetra"

if [ ! -f "$TETRA_ROOT/Cargo.toml" ]; then
    echo "error: Tetra-Lang workspace not found at $TETRA_ROOT (set TETRA_ROOT)" >&2
    exit 2
fi

WORK="$(mktemp -d "${TMPDIR:-/tmp}/tetramesh-tetra-verify.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT

TARGET_DIR="${TETRA_C_TARGET_DIR:-$WORK/tetra_target}"
mkdir -p "$TARGET_DIR"

echo "[1/4] Compiling $TETRA_SRC through tetra_c (temp target: $TARGET_DIR)"
if ! CARGO_TARGET_DIR="$TARGET_DIR" cargo run --quiet \
    --manifest-path "$TETRA_ROOT/Cargo.toml" \
    --bin tetra_c -- "$TETRA_SRC" "$WORK/tetramesh_tetra_phase.rs" \
    > "$WORK/tetra_c.log" 2>&1; then
    cat "$WORK/tetra_c.log" >&2
    exit 1
fi
tail -n 1 "$WORK/tetra_c.log"

# Sanity-check that the compiler actually produced the expected phase kernel.
grep -q "pub fn mv_phase_transition" "$WORK/tetramesh_tetra_phase.rs"
grep -q "pub fn mv_fold_scalar" "$WORK/tetramesh_tetra_phase.rs"
grep -q "pub fn tm_idle_to_discovery_phase_0_to_phase_1" "$WORK/tetramesh_tetra_phase.rs"
grep -q "fn tm_superpose_phase_sum" "$WORK/tetramesh_tetra_phase.rs"

echo "[2/4] Compiling generated Rust as a standalone library with rustc"
rustc --edition 2021 -A warnings --crate-type lib \
    "$WORK/tetramesh_tetra_phase.rs" \
    -o "$WORK/libtetramesh_tetra_phase.rlib"

echo "[3/4] Building generated-code assertion harness"
cp "$WORK/tetramesh_tetra_phase.rs" "$WORK/verify_run.rs"
cat >> "$WORK/verify_run.rs" <<'RS'

// Appended by scripts/verify_tetra_integration.sh (not part of generated code).
fn main() {
    // Phase transition and phase-local memory isolation.
    assert_eq!(mv_phase_get(), 0);
    assert_eq!(mv_phase_transition(5), 0);
    assert_eq!(mv_phase_get(), 5);
    assert_eq!(mv_phase_has(1), 0);
    mv_phase_write(1, 0xdead_beef);
    assert_eq!(mv_phase_has(1), 1);
    assert_eq!(mv_phase_read(1), 0xdead_beef);
    mv_phase_transition(6);
    assert_eq!(mv_phase_read(1), 0);
    assert_eq!(mv_phase_has(1), 0);

    // Phase-bound scalar fold/unfold (opacity handle, not encryption).
    mv_phase_transition(5);
    let payload: u64 = 0x1234_5678_9abc_def0;
    let key: u64 = 0xfeed_face_cafe_beef;
    let folded = mv_fold_scalar(f64::from_bits(payload), key);
    assert_ne!(folded, payload);
    let observed = mv_folded_observe(folded);
    assert_ne!(observed.to_bits(), payload);
    let unfolded = mv_unfold_scalar(folded, key).to_bits();
    assert_eq!(unfolded, payload);

    // Phase assertion and phase-local clear/reset.
    assert_eq!(mv_phase_assert(5), 5);
    assert_eq!(mv_phase_clear(1), 1);
    mv_phase_write(2, 7);
    assert_eq!(mv_phase_reset(), 1);

    // Generic phase-bound carrier.
    let carrier = mv_fold_value(42u64, 5);
    assert_eq!(mv_unfold_value(carrier), 42);

    // All 18 generated lifecycle transition declarations.
    let _ = mv_phase_transition(0);
    assert_eq!(tm_idle_to_discovery_phase_0_to_phase_1(), 1);
    assert_eq!(tm_discovery_to_authentication_phase_1_to_phase_2(), 2);
    assert_eq!(tm_authentication_to_capability_phase_2_to_phase_3(), 3);
    assert_eq!(tm_capability_to_preparation_phase_3_to_phase_4(), 4);
    assert_eq!(tm_preparation_to_distribution_phase_4_to_phase_5(), 5);
    assert_eq!(tm_distribution_to_execution_phase_5_to_phase_6(), 6);
    assert_eq!(tm_execution_to_verification_phase_6_to_phase_7(), 7);
    assert_eq!(tm_verification_to_completion_phase_7_to_phase_8(), 8);
    assert_eq!(tm_completion_to_idle_phase_8_to_phase_0(), 0);
    let _ = mv_phase_transition(1);
    assert_eq!(tm_discovery_to_idle_phase_1_to_phase_0(), 0);
    let _ = mv_phase_transition(2);
    assert_eq!(tm_authentication_to_idle_phase_2_to_phase_0(), 0);
    let _ = mv_phase_transition(3);
    assert_eq!(tm_capability_to_idle_phase_3_to_phase_0(), 0);
    let _ = mv_phase_transition(4);
    assert_eq!(tm_preparation_to_idle_phase_4_to_phase_0(), 0);
    let _ = mv_phase_transition(5);
    assert_eq!(tm_distribution_to_recovery_phase_5_to_phase_9(), 9);
    let _ = mv_phase_transition(6);
    assert_eq!(tm_execution_to_recovery_phase_6_to_phase_9(), 9);
    let _ = mv_phase_transition(7);
    assert_eq!(tm_verification_to_recovery_phase_7_to_phase_9(), 9);
    let _ = mv_phase_transition(9);
    assert_eq!(tm_recovery_to_distribution_phase_9_to_phase_5(), 5);
    let _ = mv_phase_transition(9);
    assert_eq!(tm_recovery_to_idle_phase_9_to_phase_0(), 0);

    // Labeled superposition: deterministic sequential phase contexts + restore.
    let _ = mv_phase_transition(0);
    assert_eq!(tm_superpose_phase_sum(10, 20, 30), 60);
    assert_eq!(tm_superpose_phase_ids(), 18);
    assert_eq!(mv_phase_get(), 0);

    println!("TETRA_VERIFY_OK");
}
RS

rustc --edition 2021 -A warnings "$WORK/verify_run.rs" -o "$WORK/verify_run"

echo "[4/4] Executing generated-code assertion harness"
"$WORK/verify_run"
