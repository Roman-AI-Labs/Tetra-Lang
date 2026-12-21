#!/usr/bin/env bash
set -euo pipefail

TK_SO="/home/daniel/Desktop/Code/Tetra/tetra_kernel/build/libtetrakernel.so"
BASE_HOST="127.0.0.1:11434"
TK_HOST="127.0.0.1:11435"
MODELS=("gemma2:2b" "${1:-gemma3:12b}")
PROMPT="Write a 150-word summary of how memory arenas work."
OUT_DIR="/tmp/tk_ollama_bench"
TK_LOG="$OUT_DIR/ollama_tk.log"
TK_PID=""

mkdir -p "$OUT_DIR"

cleanup() {
  if [[ -n "$TK_PID" ]] && kill -0 "$TK_PID" 2>/dev/null; then
    echo "[cleanup] Stopping preloaded Ollama (PID $TK_PID)..."
    kill "$TK_PID" 2>/dev/null || true
    wait "$TK_PID" 2>/dev/null || true
  fi
}
trap cleanup EXIT

need_cmd() {
  command -v "$1" >/dev/null 2>&1 || { echo "Missing required command: $1" >&2; exit 1; }
}
need_cmd curl
need_cmd jq
need_cmd python3
need_cmd ollama

# 1. Safety invariants
if [[ -e /etc/ld.so.preload && -s /etc/ld.so.preload ]]; then
  echo "ABORT: /etc/ld.so.preload is non-empty." >&2
  exit 1
fi
if [[ -n "${LD_PRELOAD:-}" ]]; then
  echo "ABORT: LD_PRELOAD is already set in this shell ($LD_PRELOAD)." >&2
  exit 1
fi
if [[ ! -f "$TK_SO" ]]; then
  echo "ABORT: libtetrakernel.so not found at $TK_SO" >&2
  exit 1
fi

# 2. Verify baseline 11434
if ! curl -sf "http://$BASE_HOST/api/tags" >/dev/null; then
  echo "ABORT: Baseline Ollama is not reachable on http://$BASE_HOST" >&2
  exit 1
fi

INSTALLED_TAGS="$(curl -sf "http://$BASE_HOST/api/tags" | jq -r '.models[].name')"

run_bench() {
  local host="$1"
  local model="$2"
  local out_file="$3"

  curl -sf "http://$host/api/generate" \
    -H "Content-Type: application/json" \
    -d "$(jq -n --arg m "$model" --arg p "$PROMPT" '{
      model: $m,
      prompt: $p,
      stream: false,
      options: {seed: 42, num_predict: 200}
    }')" > "$out_file"
}

echo "=== Phase 1: Baseline (127.0.0.1:11434) ==="
for m in "${MODELS[@]}"; do
  if ! grep -qx "$m" <<<"$INSTALLED_TAGS"; then
    echo "[skip] $m not found in /api/tags on $BASE_HOST"
    continue
  fi
  echo "[base] Running $m..."
  run_bench "$BASE_HOST" "$m" "$OUT_DIR/base_${m//[:\/]/_}.json"
done

# 3. Start preloaded Ollama on 11435
echo "=== Phase 2: Starting TetraKernel Ollama ($TK_HOST) ==="
: > "$TK_LOG"
setsid env \
  OLLAMA_HOST="$TK_HOST" \
  TK_ENABLE=1 \
  LD_PRELOAD="$TK_SO" \
  ollama serve >"$TK_LOG" 2>&1 < /dev/null &
TK_PID=$!

READY=0
for _ in $(seq 1 30); do
  if curl -sf "http://$TK_HOST/api/tags" >/dev/null 2>&1; then
    READY=1
    break
  fi
  if ! kill -0 "$TK_PID" 2>/dev/null; then
    break
  fi
  sleep 0.5
done

MAPPED_COUNT=0
if kill -0 "$TK_PID" 2>/dev/null; then
  PIDS=("$TK_PID")
  while IFS= read -r child; do
    [[ -n "$child" ]] && PIDS+=("$child")
  done < <(pgrep -P "$TK_PID" 2>/dev/null || true)

  for pid in "${PIDS[@]}"; do
    if grep -qi "tetrakernel" "/proc/$pid/maps" 2>/dev/null; then
      echo "[maps] libtetrakernel.so mapped in PID $pid"
      MAPPED_COUNT=$((MAPPED_COUNT + 1))
    fi
  done
fi

if [[ "$READY" -ne 1 ]]; then
  echo "[warn] Preloaded Ollama failed to come up on $TK_HOST. Log tail:"
  tail -n 40 "$TK_LOG" || true
  echo "[info] Baseline results are still saved in $OUT_DIR"
  exit 1
fi

echo "[info] Mapped PIDs with tetrakernel: $MAPPED_COUNT (0 means Go/child exec did not retain LD_PRELOAD)"

echo "=== Phase 3: Preloaded (127.0.0.1:11435) ==="
for m in "${MODELS[@]}"; do
  if ! grep -qx "$m" <<<"$INSTALLED_TAGS"; then
    continue
  fi
  echo "[tk]   Running $m..."
  run_bench "$TK_HOST" "$m" "$OUT_DIR/tk_${m//[:\/]/_}.json"
done

echo "=== Phase 4: Comparison ==="
python3 - "$OUT_DIR" "${MODELS[@]}" <<'PY'
import json, os, sys

out_dir = sys.argv[1]
models = sys.argv[2:]

print(f"{'MODEL':<16} {'BASE t/s':>10} {'TK t/s':>10} {'SPEEDUP':>10} {'DELTA':>10}")
print("-" * 60)
for m in models:
    safe = m.replace(":", "_").replace("/", "_")
    b_path = os.path.join(out_dir, f"base_{safe}.json")
    t_path = os.path.join(out_dir, f"tk_{safe}.json")
    if not (os.path.exists(b_path) and os.path.exists(t_path)):
        print(f"{m:<16} {'SKIP':>10} {'SKIP':>10} {'-':>10} {'-':>10}")
        continue
    b = json.load(open(b_path))
    t = json.load(open(t_path))
    b_tps = b["eval_count"] / (b["eval_duration"] / 1e9)
    t_tps = t["eval_count"] / (t["eval_duration"] / 1e9)
    ratio = t_tps / b_tps if b_tps else 0.0
    delta = (t_tps - b_tps) / b_tps * 100.0 if b_tps else 0.0
    print(f"{m:<16} {b_tps:>10.3f} {t_tps:>10.3f} {ratio:>9.3f}x {delta:>+9.2f}%")
PY
