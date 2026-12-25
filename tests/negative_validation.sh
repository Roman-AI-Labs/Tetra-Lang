#!/usr/bin/env bash
# Negative compile-time diagnostic validation for Tetra.
# Each tests/compile_fail/<name>.tetra must fail `Tetra check` and its
# <name>.expect sidecar must list required diagnostic substrings (one per line).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PASS=0
FAIL=0

ok() { PASS=$((PASS + 1)); printf 'PASS  %s\n' "$1"; }
bad() { FAIL=$((FAIL + 1)); printf 'FAIL  %s\n' "$1"; }

probe_exec() {
    local dir="$1" probe="$1/.tetra-negative-probe.$$"
    printf '#!/bin/sh\nexit 0\n' > "$probe" 2>/dev/null || return 1
    chmod +x "$probe" 2>/dev/null || true
    if "$probe" >/dev/null 2>&1; then rm -f "$probe"; return 0; fi
    rm -f "$probe"; return 1
}

if [[ -n "${TETRA_BIN:-}" ]]; then
    TETRA="$TETRA_BIN"
else
    if probe_exec "$ROOT"; then
        TARGET_DIR="$ROOT/target"
    else
        TARGET_DIR="${TMPDIR:-/tmp}/tetra-negative-build/target"
    fi
    cargo build --release --bin Tetra --manifest-path "$ROOT/Cargo.toml" --target-dir "$TARGET_DIR" >/dev/null 2>&1
    TETRA="$TARGET_DIR/release/Tetra"
fi

if [[ ! -x "$TETRA" ]]; then
    echo "error: Tetra binary not executable at $TETRA" >&2
    exit 1
fi

DIR="$ROOT/tests/compile_fail"
if [[ ! -d "$DIR" ]]; then
    echo "error: missing $DIR" >&2
    exit 1
fi

shopt -s nullglob
cases=("$DIR"/*.tetra)
if [[ ${#cases[@]} -eq 0 ]]; then
    echo "error: no compile_fail cases found" >&2
    exit 1
fi

for f in "${cases[@]}"; do
    name="$(basename "$f")"
    expect="${f%.tetra}.expect"
    if [[ ! -f "$expect" ]]; then
        bad "$name (missing .expect sidecar)"
        continue
    fi
    set +e
    out="$("$TETRA" check "$f" 2>&1)"
    rc=$?
    set -e
    if [[ $rc -eq 0 ]]; then
        bad "$name (expected nonzero exit, got 0)"
        continue
    fi
    if printf '%s\n' "$out" | grep -qE 'panicked at|RUST_BACKTRACE'; then
        bad "$name (compiler panicked)"
        printf '%s\n' "$out" | head -20
        continue
    fi
    missing=0
    while IFS= read -r needle; do
        [[ -z "$needle" || "$needle" == \#* ]] && continue
        if ! printf '%s\n' "$out" | grep -Fq -- "$needle"; then
            missing=1
            printf '  missing expected diagnostic: %s\n' "$needle"
        fi
    done < "$expect"
    if [[ $missing -eq 0 ]]; then
        ok "$name"
    else
        bad "$name"
        printf '%s\n' "$out" | head -20
    fi
done

printf '\n%d passed, %d failed\n' "$PASS" "$FAIL"
[[ $FAIL -eq 0 ]]
