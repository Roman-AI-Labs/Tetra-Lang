#!/usr/bin/env bash
# tetra_showcase.sh — Tetra-first isolated demo runner
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DEMO_ROOT="$SCRIPT_DIR"
TETRA_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
TETRA_BIN="$TETRA_ROOT/target/release/tetra"

echo "=== Tetra Showcase Demo ==="
echo "Demo root: $DEMO_ROOT"
echo "Tetra root (READ-ONLY): $TETRA_ROOT"

# Verify Tetra repo untouched
if [ -d "$TETRA_ROOT/.git" ]; then
  (cd "$TETRA_ROOT" && git status --porcelain | head -5 || true)
fi
echo "Tetra binary: $TETRA_BIN"
[ -x "$TETRA_BIN" ] || { echo "ERROR: tetra binary not found"; exit 1; }

mkdir -p "$DEMO_ROOT/artifacts"

# 1. Tetra execution layer — real invocation
echo ">>> Executing real Tetra binary (read-only)..."
START=$(date +%s%N)
set +e
"$TETRA_BIN" > "$DEMO_ROOT/artifacts/tetra_stdout.txt" 2> "$DEMO_ROOT/artifacts/tetra_stderr.txt"
EXIT_CODE=$?
set -e
END=$(date +%s%N)
DURATION=$(( (END - START) / 1000000 ))

cat > "$DEMO_ROOT/artifacts/tetra_telemetry.json" <<EOF
{
  "binary": "$TETRA_BIN",
  "exit_code": $EXIT_CODE,
  "duration_ms": $DURATION,
  "stdout_lines": $(wc -l < "$DEMO_ROOT/artifacts/tetra_stdout.txt"),
  "stderr_lines": $(wc -l < "$DEMO_ROOT/artifacts/tetra_stderr.txt"),
  "timestamp": "$(date -Iseconds)",
  "note": "Real Tetra binary output captured. No source mutation performed."
}
EOF

echo "Telemetry written. Exit=$EXIT_CODE, ${DURATION}ms"

# 2. Launch viewer
echo ">>> Viewer ready at $DEMO_ROOT/viewer/index.html"
echo "Open file://$DEMO_ROOT/viewer/index.html in a browser."
echo "Artifacts: $DEMO_ROOT/artifacts/"
echo "=== Demo complete ==="