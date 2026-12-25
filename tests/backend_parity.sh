#!/usr/bin/env bash
# Run all tests/tetra programs across Rust, LLVM, and interpreter backends and
# compare stdout + exit code.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TETRA="${TETRA_BIN:-Tetra}"
PASS=0
FAIL=0

for f in "$ROOT"/tests/tetra/*.tetra; do
    name="$(basename "$f")"
    set +e
    r_out="$("$TETRA" "$f" 2>&1)"; r_rc=$?
    l_out="$("$TETRA" run --backend llvm "$f" 2>&1)"; l_rc=$?
    i_out="$("$TETRA" run --backend interp "$f" 2>&1)"; i_rc=$?
    set -e
    if [[ "$r_rc" == "$l_rc" && "$r_rc" == "$i_rc" && "$r_out" == "$l_out" && "$r_out" == "$i_out" ]]; then
        PASS=$((PASS + 1))
        echo "PASS  $name"
    else
        FAIL=$((FAIL + 1))
        echo "FAIL  $name (rc rust=$r_rc llvm=$l_rc interp=$i_rc)"
        diff <(printf '%s\n' "$r_out") <(printf '%s\n' "$l_out") | head -10 || true
        diff <(printf '%s\n' "$r_out") <(printf '%s\n' "$i_out") | head -10 || true
    fi
done
echo
echo "$PASS passed, $FAIL failed"
[[ $FAIL -eq 0 ]]
