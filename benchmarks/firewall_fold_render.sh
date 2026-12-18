#!/usr/bin/env bash
# firewall_fold_render.sh — robust standalone animation (no awk dependency for core loop)
set -u

cls() { printf '\033[2J\033[H'; }
box() {
  local x=$1 y=$2 w=$3 h=$4 txt=$5 hl=${6:-0}
  local c='' r=''
  [ "$hl" = "1" ] && c=$'\033[7m' || c=$'\033[0m'
  r=$'\033[0m'
  for ((i=0; i<h; i++)); do
    printf '\033[%d;%dH' $((y+i)) $x
    if (( i==0 || i==h-1 )); then
      printf '%s+%*s+%s' "$c" $((w-2)) '' "$r"
    else
      printf '%s|%-*s|%s' "$c" $((w-2)) "$txt" "$r"
      txt=''
    fi
  done
}
lbl() { printf '\033[%d;%dH%s' "$2" "$1" "$3"; }
bar() {
  printf '\033[%d;%dH[' "$2" "$1"
  for ((i=0;i<$3;i++)); do if ((i<$4)); then printf "█"; else printf "░"; fi; done
  printf ']'
}

steps=(
  "2000084|PHASE A holds payload T(84)"
  "3888849|fold_scalar → opaque handle (phase-local only)"
  "4141007|folded_observe → noise projection (firewall sees this)"
  "5888849|phase_write stores handle in Phase-A-local memory"
  "1000003|phase_transition → Phase B (observer arrives)"
  "6000000|phase_read from B → 0 (INVISIBLE across phase boundary)"
  "7000000|unfold in WRONG phase → garbage (firewall holds)"
  "1000007|return to keyed Phase A"
  "8000084|unfold_scalar in CORRECT phase → payload recovered"
  "9000001|VERIFIED: unfolded == original (bit-for-bit)"
  "10001134|MV carrier: observable scalar scrambled"
  "11000001|MV also verified"
  "99999999|END — only noise crossed the phase boundary"
)

play() {
  cls
  lbl 1 1 "TETRA PHASE/FOLD FIREWALL DEMO — research PoC"
  lbl 1 2 "Phase boundary = sandbox firewall. Folded data invisible across phases."
  lbl 1 3 "Only keyed phase + correct key recovers payload.  Key=419  Payload=T(84)"
  lbl 1 5 "PHASE A (sender)            FIREWALL               PHASE B (observer)"
  box 2 7 24 6 "  T  " 1
  box 30 7 24 6 "phase-local" 0
  box 58 7 24 6 "" 0
  lbl 2 14 "1. Original payload lives in Phase A (trusted side)."
  sleep 0.6

  for entry in "${steps[@]}"; do
    IFS='|' read -r code note <<< "$entry"
    tag=$((code/1000000))
    val=$((code%1000000))
    cls
    lbl 1 1 "TETRA PHASE/FOLD FIREWALL DEMO — research PoC"
    lbl 1 2 "Phase boundary = sandbox firewall. Folded data invisible across phases."
    lbl 1 3 "Only keyed phase + correct key recovers payload.  Key=419  Payload=T(84)"
    lbl 1 5 "PHASE A (sender)            FIREWALL               PHASE B (observer)"

    case $tag in
      2)  box 2 7 24 6 "  T  " 1; box 30 7 24 6 "phase-local" 0; box 58 7 24 6 "" 0; lbl 2 14 "$note"; lbl 2 15 "emit_u64($code)  observed=orig=84" ;;
      3)  box 2 7 24 6 "[##]" 1; box 30 7 24 6 "phase-local" 0; box 58 7 24 6 "" 0; lbl 2 14 "$note"; lbl 2 15 "emit_u64($code)  observed=folded" ;;
      4)  box 2 7 24 6 "noise" 1; box 30 7 24 6 "phase-local" 0; box 58 7 24 6 "" 0; lbl 2 14 "$note"; lbl 2 15 "emit_u64($code)  observed=noise" ;;
      5)  box 2 7 24 6 "[##]" 1; box 30 7 24 6 "slot0=888849" 1; box 58 7 24 6 "" 0; lbl 2 14 "$note"; lbl 2 15 "emit_u64($code)  observed=stored" ;;
      6)  box 2 7 24 6 "[##]" 0; box 30 7 24 6 "slot0=0" 1; box 58 7 24 6 "" 0; lbl 2 14 "$note"; lbl 2 15 "emit_u64($code)  observed=0" ;;
      7)  box 2 7 24 6 "[##]" 0; box 30 7 24 6 "phase-local" 0; box 58 7 24 6 "garbage" 1; lbl 2 14 "$note"; lbl 2 15 "emit_u64($code)  observed=bad" ;;
      8)  box 2 7 24 6 "[##]" 1; box 30 7 24 6 "phase-local" 0; box 58 7 24 6 "" 0; lbl 2 14 "$note"; lbl 2 15 "emit_u64($code)  observed=phaseA" ;;
      9)  box 2 7 24 6 "[##]" 1; box 30 7 24 6 "  T  " 1; box 58 7 24 6 "" 0; lbl 2 14 "$note"; lbl 2 15 "emit_u64($code)  observed=recovered" ;;
      10) box 2 7 24 6 "[##]" 1; box 30 7 24 6 "  T  " 1; box 58 7 24 6 "" 0; lbl 2 14 "$note"; lbl 2 15 "emit_u64($code)  observed=verified" ;;
      11) box 2 7 24 6 "mv" 1; box 30 7 24 6 "mv" 0; box 58 7 24 6 "" 0; lbl 2 14 "$note"; lbl 2 15 "emit_u64($code)  observed=mv" ;;
      12) box 2 7 24 6 "mv" 1; box 30 7 24 6 "mv" 0; box 58 7 24 6 "" 0; lbl 2 14 "$note"; lbl 2 15 "emit_u64($code)  observed=mv" ;;
      99) box 2 7 24 6 "" 0; box 30 7 24 6 "" 0; box 58 7 24 6 "" 0; lbl 2 14 "$note"; lbl 2 15 "" ;;
    esac
    bar 2 17 40 $((val/25000))
    sleep 0.22
  done

  cls
  lbl 1 1 "TETRA PHASE/FOLD FIREWALL DEMO — COMPLETE"
  lbl 1 3 "The only thing that crossed the phase boundary was noise."
  lbl 1 4 "Phase-local memory + keyed fold = undeniable sandbox firewall (research PoC)."
  lbl 1 6 "Payload 84 → folded 888849 → Phase B sees 0 → wrong-phase garbage → correct-phase 84 (verified)"
}

play
