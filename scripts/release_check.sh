#!/usr/bin/env bash
# Local release validation for Tetra.
# Usage: bash scripts/release_check.sh [--quick]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
QUICK=false
for arg in "$@"; do
    case "$arg" in
        --quick) QUICK=true ;;
        *) echo "error: unknown option '$arg'" >&2; exit 2 ;;
    esac
done

probe_exec() {
    local dir="$1" probe="$1/.tetra-release-probe.$$"
    printf '#!/bin/sh\nexit 0\n' > "$probe" 2>/dev/null || return 1
    chmod +x "$probe" 2>/dev/null || true
    if "$probe" >/dev/null 2>&1; then rm -f "$probe"; return 0; fi
    rm -f "$probe"; return 1
}

if probe_exec "$ROOT"; then
    TARGET_DIR="$ROOT/target"
else
    TARGET_DIR="${TMPDIR:-/tmp}/tetra-release-build/target"
fi
TETRA="$TARGET_DIR/release/Tetra"

echo "== Build =="
cargo build --release --bin Tetra --manifest-path "$ROOT/Cargo.toml" --target-dir "$TARGET_DIR"
cargo build --release --bin tetra_c --manifest-path "$ROOT/Cargo.toml" --target-dir "$TARGET_DIR"

echo "== Rust test suite =="
cargo test --release --manifest-path "$ROOT/Cargo.toml" --target-dir "$TARGET_DIR"

echo "== Tetra conformance suite =="
TETRA_BIN="$TETRA" bash "$ROOT/tests/backend_parity.sh"

echo "== CLI validation =="
TETRA_BIN="$TETRA" bash "$ROOT/tests/cli_validation.sh"

echo "== Negative diagnostic validation =="
TETRA_BIN="$TETRA" bash "$ROOT/tests/negative_validation.sh"

echo "== Benchmarks =="
if [[ "$QUICK" == "true" ]]; then
    TETRA_BIN="$TETRA" bash "$ROOT/benchmarks/benchmark.sh" --quick --out-dir "$ROOT/benchmarks/results_live"
else
    TETRA_BIN="$TETRA" bash "$ROOT/benchmarks/benchmark.sh" --out-dir "$ROOT/benchmarks/results_live"
fi

echo "== Release check passed =="
