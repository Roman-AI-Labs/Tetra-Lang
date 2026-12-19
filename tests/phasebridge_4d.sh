#!/usr/bin/env bash
# tests/phasebridge_4d.sh — positive + negative verification for PhaseBridge 4D
#
# Requires: cargo, rustc, bash
# Exit 0 only if the native binary emits a full PASS protocol.

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SRC="$ROOT/examples/phasebridge_4d.tetra"
OUT_RS="${TMPDIR:-/tmp}/phasebridge_4d_$$.rs"
OUT_BIN="${TMPDIR:-/tmp}/phasebridge_4d_$$"
NEG_RS="${TMPDIR:-/tmp}/phasebridge_neg_$$.rs"
NEG_BIN="${TMPDIR:-/tmp}/phasebridge_neg_$$"
NEG_SRC="${TMPDIR:-/tmp}/phasebridge_neg_$$.tetra"

cleanup() {
  rm -f "$OUT_RS" "$OUT_BIN" "$NEG_RS" "$NEG_BIN" "$NEG_SRC"
}
trap cleanup EXIT

echo "== PhaseBridge 4D verification =="
echo "ROOT=$ROOT"

# ---------------------------------------------------------------------------
# Build compiler
# ---------------------------------------------------------------------------
echo "-- building tetra_c --"
cargo build --release --bin tetra_c --manifest-path "$ROOT/Cargo.toml"

TETRA_C="$ROOT/target/release/tetra_c"
if [[ ! -x "$TETRA_C" ]]; then
  echo "FAIL: tetra_c binary missing"
  exit 1
fi

# ---------------------------------------------------------------------------
# Positive path: full PhaseBridge programme
# ---------------------------------------------------------------------------
echo "-- compile examples/phasebridge_4d.tetra --"
"$TETRA_C" "$SRC" "$OUT_RS"

echo "-- rustc native --"
rustc -O -o "$OUT_BIN" "$OUT_RS"

echo "-- execute --"
OUTPUT="$("$OUT_BIN")"
echo "$OUTPUT"

# Decode tags
has_sentinel=0
tag9=0
tag10=0
tag12=0
tag13=0
got_phase_a=0
got_phase_b=0
got_payload=0
got_recovered=0
got_sp=0
invisible_ok=0

while IFS= read -r line; do
  [[ -z "$line" ]] && continue
  if [[ "$line" == "99999999" ]]; then
    has_sentinel=1
    continue
  fi
  tag=$((line / 1000000))
  val=$((line % 1000000))
  case "$tag" in
    1)
      if [[ "$val" -eq 7 ]]; then got_phase_a=1; fi
      if [[ "$val" -eq 3 ]]; then got_phase_b=1; fi
      ;;
    2) if [[ "$val" -eq 84 ]]; then got_payload=1; fi ;;
    6) if [[ "$val" -eq 0 ]]; then invisible_ok=1; fi ;;
    8) if [[ "$val" -eq 84 ]]; then got_recovered=1; fi ;;
    9) tag9=$val ;;
    10) tag10=$val ;;
    11) if [[ "$val" -eq 11 ]]; then got_sp=1; fi ;;
    12) tag12=$val ;;
    13) tag13=$val ;;
  esac
done <<< "$OUTPUT"

echo "-- positive checks --"
pass=1
check() {
  local name="$1" cond="$2"
  if [[ "$cond" -eq 1 ]]; then
    echo "  PASS: $name"
  else
    echo "  FAIL: $name"
    pass=0
  fi
}

check "Value creation in phase A (payload 84)" "$got_payload"
check "Native folding emitted opaque handle (ran to completion)" "$has_sentinel"
check "Transition to phase B observed" "$got_phase_b"
check "Incorrect-phase access rejection (phase-local invisible)" "$invisible_ok"
check "Wrong-phase unfold rejected (tag10=1)" "$tag10"
check "Transition back / presence of phase A" "$got_phase_a"
check "Correct-phase unfolding recovered 84" "$got_recovered"
check "Original value recovered (tag9=1)" "$tag9"
check "Native superpose collapse == 11" "$got_sp"
check "Superpose verify (tag12=1)" "$tag12"
check "Final bridge status (tag13=1)" "$tag13"
check "Sentinel present" "$has_sentinel"

if [[ "$pass" -ne 1 ]]; then
  echo "POSITIVE SUITE FAILED"
  exit 1
fi
echo "POSITIVE SUITE OK"

# ---------------------------------------------------------------------------
# Negative path: wrong-phase unfold must not equal payload
# ---------------------------------------------------------------------------
echo "-- negative: wrong-phase unfold isolation --"
cat > "$NEG_SRC" <<'EOF'
fn u64_to_f64(x: u64) -> f64 {
    let mut m = x;
    let mut out = 0.0;
    let mut bit = 9007199254740992.0;
    let mut ib: u64 = 9007199254740992;
    while (ib >= 1) {
        if (m >= ib) { out = out + bit; m = m - ib; }
        bit = bit / 2.0;
        ib = ib / 2;
    }
    return out;
}

fn f2u(x: f64) -> u64 {
    let mut topf = 1.0;
    let mut top: u64 = 0;
    while (topf * 2.0 <= x) { topf = topf * 2.0; top = top + 1; }
    let mut pku: u64 = 1;
    let mut i: u64 = 0;
    while (i < top) { pku = pku * 2; i = i + 1; }
    let mut out: u64 = 0;
    let mut rem = x;
    let mut pk = topf;
    let mut steps: u64 = top + 1;
    while (steps > 0) {
        if (rem >= pk) { out = out + pku; rem = rem - pk; }
        pk = pk / 2.0;
        pku = pku / 2;
        steps = steps - 1;
    }
    return out;
}

fn iabs(v: f64) -> f64 {
    if (v < 0.0) { return 0.0 - v; }
    return v;
}

// Fold in phase 7, attempt unfold in phase 3 — must NOT recover 42.
fn main_fn() -> u64 {
    let key: u64 = 99;
    let payload: u64 = 42;
    phase_transition(7);
    let folded = fold_scalar(u64_to_f64(payload), key);
    phase_transition(3);
    let wrong = unfold_scalar(folded, key);
    let mut leaked: u64 = 0;
    if (f2u(iabs(wrong)) == payload) { leaked = 1; }
    emit_u64(leaked);
    // Also confirm correct phase still works.
    phase_transition(7);
    let good = unfold_scalar(folded, key);
    let mut ok: u64 = 0;
    if (good == u64_to_f64(payload)) { ok = 1; }
    emit_u64(ok);
    return leaked;
}
EOF

"$TETRA_C" "$NEG_SRC" "$NEG_RS"
rustc -O -o "$NEG_BIN" "$NEG_RS"
NEG_OUT="$("$NEG_BIN")"
echo "$NEG_OUT"

NEG_LINES=()
while IFS= read -r line; do
  [[ -n "$line" ]] && NEG_LINES+=("$line")
done <<< "$NEG_OUT"

if [[ "${#NEG_LINES[@]}" -lt 2 ]]; then
  echo "FAIL: negative test produced insufficient output"
  exit 1
fi

if [[ "${NEG_LINES[0]}" != "0" ]]; then
  echo "FAIL: wrong-phase unfold leaked payload (got ${NEG_LINES[0]})"
  exit 1
fi
echo "  PASS: Wrong-phase unfolding failed (no leak)"

if [[ "${NEG_LINES[1]}" != "1" ]]; then
  echo "FAIL: correct-phase unfold did not recover payload"
  exit 1
fi
echo "  PASS: Correct-phase unfolding still works after negative attempt"

# ---------------------------------------------------------------------------
# Codegen unit tests (superpose + existing suite subset)
# ---------------------------------------------------------------------------
echo "-- cargo test codegen superpose --"
cargo test --manifest-path "$ROOT/Cargo.toml" --lib \
  superpose -- --nocapture

echo ""
echo "ALL PHASEBRIDGE CHECKS PASSED"
exit 0
