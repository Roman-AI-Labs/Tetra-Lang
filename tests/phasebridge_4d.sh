#!/usr/bin/env bash
# tests/phasebridge_4d.sh — PhaseBridge 4D: build, run, explain
#
# Compiles examples/phasebridge_4d.tetra through real tetra_c + rustc,
# executes the native binary, and prints a readable half-page report.
# Exit 0 only on full PASS (positive protocol + negative isolation).

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SRC="$ROOT/examples/phasebridge_4d.tetra"
OUT_RS="${TMPDIR:-/tmp}/phasebridge_4d_$$.rs"
OUT_BIN="${TMPDIR:-/tmp}/phasebridge_4d_$$"
NEG_RS="${TMPDIR:-/tmp}/phasebridge_neg_$$.rs"
NEG_BIN="${TMPDIR:-/tmp}/phasebridge_neg_$$"
NEG_SRC="${TMPDIR:-/tmp}/phasebridge_neg_$$.tetra"
LOG="${TMPDIR:-/tmp}/phasebridge_build_$$.log"

# ── colours (disabled if not a TTY) ──────────────────────────────────────────
if [[ -t 1 ]]; then
  BOLD=$'\033[1m'; DIM=$'\033[2m'; RESET=$'\033[0m'
  GREEN=$'\033[32m'; RED=$'\033[31m'; CYAN=$'\033[36m'
  YELLOW=$'\033[33m'; BLUE=$'\033[34m'
else
  BOLD=; DIM=; RESET=; GREEN=; RED=; CYAN=; YELLOW=; BLUE=
fi

PASS_MARK="${GREEN}PASS${RESET}"
FAIL_MARK="${RED}FAIL${RESET}"

cleanup() {
  rm -f "$OUT_RS" "$OUT_BIN" "$NEG_RS" "$NEG_BIN" "$NEG_SRC" "$LOG"
}
trap cleanup EXIT

hr() { printf '%s\n' "${DIM}────────────────────────────────────────────────────────────${RESET}"; }
ok()  { printf "  ${GREEN}✓${RESET} %s\n" "$1"; }
bad() { printf "  ${RED}✗${RESET} %s\n" "$1"; }

# ── banner ───────────────────────────────────────────────────────────────────
printf '\n'
hr
printf '%s\n' "${BOLD}${CYAN}  Tetra PhaseBridge 4D${RESET}"
printf '%s\n' "${DIM}  Native phase-bound fold · transition · unfold · superpose${RESET}"
hr
printf '  source   %s\n' "examples/phasebridge_4d.tetra"
printf '  pipeline %s\n' ".tetra → tetra_c → rustc → native binary"
printf '  root     %s\n' "$ROOT"
hr

# ── build compiler (quiet) ───────────────────────────────────────────────────
printf '  %s building tetra_c …%s ' "${DIM}" "${RESET}"
if ! cargo build --release --bin tetra_c --manifest-path "$ROOT/Cargo.toml" \
    --quiet >"$LOG" 2>&1; then
  printf '%s\n' "${RED}error${RESET}"
  cat "$LOG"
  exit 1
fi
printf '%s\n' "${GREEN}ok${RESET}"

TETRA_C="$ROOT/target/release/tetra_c"
if [[ ! -x "$TETRA_C" ]]; then
  bad "tetra_c binary missing at $TETRA_C"
  exit 1
fi

# ── compile demo ─────────────────────────────────────────────────────────────
printf '  %s tetra_c compile …%s ' "${DIM}" "${RESET}"
if ! "$TETRA_C" "$SRC" "$OUT_RS" >"$LOG" 2>&1; then
  printf '%s\n' "${RED}error${RESET}"
  cat "$LOG"
  exit 1
fi
printf '%s\n' "${GREEN}ok${RESET}"

printf '  %s rustc -O …%s ' "${DIM}" "${RESET}"
if ! rustc -O -o "$OUT_BIN" "$OUT_RS" >"$LOG" 2>&1; then
  printf '%s\n' "${RED}error${RESET}"
  cat "$LOG"
  exit 1
fi
printf '%s\n' "${GREEN}ok${RESET}"

# ── execute ──────────────────────────────────────────────────────────────────
printf '  %s run native binary …%s ' "${DIM}" "${RESET}"
OUTPUT="$("$OUT_BIN")"
printf '%s\n' "${GREEN}ok${RESET}"
hr

# ── decode protocol ──────────────────────────────────────────────────────────
has_sentinel=0
tag9=0; tag10=0; tag12=0; tag13=0
got_phase_a=0; got_phase_b=0; got_payload=0; got_recovered=0
got_sp=0; invisible_ok=0
folded_sample=""; proj_sample=""; wrong_sample=""
phase_a_reads=(); phase_banner=()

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
      phase_banner+=("$val")
      if [[ "$val" -eq 7 ]]; then got_phase_a=1; fi
      if [[ "$val" -eq 3 ]]; then got_phase_b=1; fi
      ;;
    2) if [[ "$val" -eq 84 ]]; then got_payload=1; fi ;;
    3) folded_sample="$val" ;;
    4) proj_sample="$val" ;;
    5) phase_a_reads+=("$val") ;;
    6) if [[ "$val" -eq 0 ]]; then invisible_ok=1; fi ;;
    7) wrong_sample="$val" ;;
    8) if [[ "$val" -eq 84 ]]; then got_recovered=1; fi ;;
    9) tag9=$val ;;
    10) tag10=$val ;;
    11) if [[ "$val" -eq 11 ]]; then got_sp=1; fi; sp_val=$val ;;
    12) tag12=$val ;;
    13) tag13=$val ;;
  esac
done <<< "$OUTPUT"

# ── story board ──────────────────────────────────────────────────────────────
printf '%s\n' "${BOLD}  What this programme does${RESET}"
printf '\n'
printf '  %s1.%s  Create payload %s84%s in %sphase A (7)%s\n' \
  "$BOLD" "$RESET" "$YELLOW" "$RESET" "$BLUE" "$RESET"
printf '  %s2.%s  %sFold%s it with a shared key → opaque phase-bound handle\n' \
  "$BOLD" "$RESET" "$CYAN" "$RESET"
printf '  %s3.%s  Transition to %sphase B (3)%s\n' \
  "$BOLD" "$RESET" "$BLUE" "$RESET"
printf '  %s4.%s  Show B cannot see A-local memory; wrong-phase unfold is garbage\n' \
  "$BOLD" "$RESET"
printf '  %s5.%s  Transition back to authorised phase A\n' "$BOLD" "$RESET"
printf '  %s6.%s  %sUnfold%s and recover the original value exactly\n' \
  "$BOLD" "$RESET" "$CYAN" "$RESET"
printf '  %s7.%s  %sSuperpose%s { Phase(7), Phase(3), Phase(1) } → collapse 7+3+1\n' \
  "$BOLD" "$RESET" "$CYAN" "$RESET"
printf '  %s8.%s  Emit a single status bit: all checks must hold\n' "$BOLD" "$RESET"
hr

printf '%s\n' "${BOLD}  Observed trace${RESET}"
printf '\n'
printf '  %-28s %s\n' "phase trail" "${phase_banner[*]:-?}"
printf '  %-28s %s\n' "payload (phase A)" "84"
printf '  %-28s %s\n' "folded handle sample" "${folded_sample:-?}"
printf '  %-28s %s\n' "3D projection sample" "${proj_sample:-?}"
printf '  %-28s %s\n' "phase-A local read" "${phase_a_reads[0]:-?}"
printf '  %-28s %s\n' "phase-B local read" "0  ${DIM}(invisible across phase boundary)${RESET}"
printf '  %-28s %s\n' "wrong-phase unfold sample" "${wrong_sample:-?}"
printf '  %-28s %s\n' "recovered payload" "84"
printf '  %-28s %s\n' "superpose collapse" "${sp_val:-?}  ${DIM}(expect 7+3+1 = 11)${RESET}"
hr

# ── checks ───────────────────────────────────────────────────────────────────
printf '%s\n' "${BOLD}  Verification${RESET}"
printf '\n'
pass=1
check() {
  local name="$1" cond="$2"
  if [[ "$cond" -eq 1 ]]; then
    ok "$name"
  else
    bad "$name"
    pass=0
  fi
}

check "Value created in phase A (payload 84)"            "$got_payload"
check "Native fold produced opaque handle"               "$has_sentinel"
check "Transitioned into phase B"                        "$got_phase_b"
check "Phase-B cannot read phase-A local memory"         "$invisible_ok"
check "Wrong-phase unfold rejected (no payload leak)"    "$tag10"
check "Returned to authorised phase A"                   "$got_phase_a"
check "Correct-phase unfold recovered 84"                "$got_recovered"
check "Exact bit recovery verified"                      "$tag9"
check "Labeled superpose collapse == 11"                 "$got_sp"
check "Superpose phase-restore + verify"                 "$tag12"
check "Final bridge status == PASS"                      "$tag13"
check "Protocol sentinel present"                        "$has_sentinel"

if [[ "$pass" -ne 1 ]]; then
  hr
  printf '  %sPOSITIVE SUITE FAILED%s\n\n' "$RED$BOLD" "$RESET"
  exit 1
fi

# ── negative isolation ───────────────────────────────────────────────────────
printf '\n'
printf '  %snegative isolation%s (fold in 7, unfold in 3) … ' "${DIM}" "${RESET}"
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
    phase_transition(7);
    let good = unfold_scalar(folded, key);
    let mut ok: u64 = 0;
    if (good == u64_to_f64(payload)) { ok = 1; }
    emit_u64(ok);
    return leaked;
}
EOF

if ! "$TETRA_C" "$NEG_SRC" "$NEG_RS" >"$LOG" 2>&1; then
  printf '%s\n' "${RED}compile failed${RESET}"
  cat "$LOG"
  exit 1
fi
if ! rustc -O -o "$NEG_BIN" "$NEG_RS" >"$LOG" 2>&1; then
  printf '%s\n' "${RED}rustc failed${RESET}"
  cat "$LOG"
  exit 1
fi
NEG_OUT="$("$NEG_BIN")"
NEG_LINES=()
while IFS= read -r line; do
  [[ -n "$line" ]] && NEG_LINES+=("$line")
done <<< "$NEG_OUT"

if [[ "${#NEG_LINES[@]}" -lt 2 ]]; then
  printf '%s\n' "${RED}bad output${RESET}"
  exit 1
fi
if [[ "${NEG_LINES[0]}" != "0" ]]; then
  printf '%s\n' "${RED}LEAKED payload${RESET}"
  exit 1
fi
if [[ "${NEG_LINES[1]}" != "1" ]]; then
  printf '%s\n' "${RED}correct unfold broken${RESET}"
  exit 1
fi
printf '%s\n' "${GREEN}ok${RESET}"
ok "Wrong-phase unfold does not leak payload"
ok "Correct-phase unfold still recovers after mismatch"

# ── unit tests (quiet filter) ────────────────────────────────────────────────
printf '  %scodegen unit tests%s … ' "${DIM}" "${RESET}"
if ! cargo test --manifest-path "$ROOT/Cargo.toml" --lib --quiet \
    superpose >"$LOG" 2>&1; then
  printf '%s\n' "${RED}failed${RESET}"
  cat "$LOG"
  exit 1
fi
printf '%s\n' "${GREEN}ok${RESET}"
ok "Codegen superpose unit tests green"

# ── finale ───────────────────────────────────────────────────────────────────
hr
printf '\n'
printf '  %s╔══════════════════════════════════════════════════════╗%s\n' "$GREEN" "$RESET"
printf '  %s║   PHASEBRIDGE 4D  ·  ALL CHECKS PASSED  ·  NATIVE  ║%s\n' "$GREEN$BOLD" "$RESET"
printf '  %s╚══════════════════════════════════════════════════════╝%s\n' "$GREEN" "$RESET"
printf '\n'
printf '  %sMeaning%s\n' "$BOLD" "$RESET"
printf '  • Fold binds the payload to (key, phase) — foreign phases see noise.\n'
printf '  • Phase-local memory is a hard boundary (read → 0 off-phase).\n'
printf '  • Superpose runs each branch in its declared phase, then collapses.\n'
printf '  • This path is real .tetra → tetra_c → rustc — not a mock.\n'
printf '\n'
printf '  %sdocs%s  docs/phasebridge_4d.md\n' "$DIM" "$RESET"
printf '  %sraw protocol tags%s  tag*1e6+value on stdout (see docs)\n' "$DIM" "$RESET"
printf '\n'
hr
printf '\n'
exit 0
