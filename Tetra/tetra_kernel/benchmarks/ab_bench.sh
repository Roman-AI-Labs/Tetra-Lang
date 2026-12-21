#!/usr/bin/env bash
# ============================================================================
# ab_bench.sh — TetraKernel M4 A/B Benchmark Harness
#
# For each workload, runs a BASELINE (stock system) and TETRAKERNEL mode,
# then compares wall_ms, max_rss_kb, and output correctness.
#
# What "baseline" means per workload:
#   (a) allocation:    with TK_DISABLE=1 (arena bypass)              vs TK_DISABLE=0 (arena active)
#   (b) ring IPC:      internal — benchmark compares ring vs pipe    within a single run
#   (c) memo cold:     TK_CACHE=0 (lookup always misses)             vs TK_CACHE=1 (cache active)
#   (d) memo hot:      TK_CACHE=0 (repeated misses)                  vs TK_CACHE=1 (cache hits)
#   (e) ai_worker:     TK_DISABLE=1 (no ring/memo/arena)             vs TK_DISABLE=0 (all subsystems)
#
# IMPORTANT: For workloads where baseline does ZERO work (TK_DISABLE=1
# causes ring_create/memo_store to return errors), the comparison is
# informative rather than competitive. Checksum verification only applies
# when both modes actually execute the same algorithm.
# ============================================================================

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd)"
BUILD_DIR="${SCRIPT_DIR}/../build"

RESULTS_CSV="${SCRIPT_DIR}/ab_results.csv"

RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
CYAN='\033[0;36m'
NC='\033[0m'

PASSED=0
TOTAL=0

build_bench() {
    local src="$1" bin="$2" label="$3"
    echo -n "  ${label}... "
    gcc -std=c11 -O2 -DNDEBUG -I"${SCRIPT_DIR}/../include" \
        -Wall -Wextra -Werror \
        -o "${bin}" "${src}" \
        -L"${BUILD_DIR}" -ltetrakernel -ldl -lpthread -lrt \
        -Wl,-rpath,"${BUILD_DIR}"
    echo "done"
}

check_match() {
    local label="$1" base_checksum="$2" tk_checksum="$3"
    TOTAL=$((TOTAL + 1))
    if [ "$base_checksum" = "$tk_checksum" ]; then
        echo -e "  ${GREEN}✓${NC} ${label}: output matches"
        PASSED=$((PASSED + 1))
    elif [ -z "$base_checksum" ] || [ "$base_checksum" = "0.000000" ]; then
        echo -e "  ${YELLOW}~${NC} ${label}: baseline produced no output (disabled) — skipping checksum"
    else
        echo -e "  ${RED}✗${NC} ${label}: OUTPUT MISMATCH"
        echo "    baseline:  $base_checksum"
        echo "    tetrakernel: $tk_checksum"
    fi
}

echo -e "${CYAN}══════════════════════════════════════════════════${NC}"
echo -e "${CYAN}  TetraKernel M4 — A/B Benchmark Harness${NC}"
echo -e "${CYAN}══════════════════════════════════════════════════${NC}"
echo ""

BEN_ALLOC="${BUILD_DIR}/ben_allocation"
BEN_IPC="${BUILD_DIR}/ben_ipc_latency"
BEN_MEMO="${BUILD_DIR}/ben_memo"
BEN_WORKER="${BUILD_DIR}/ben_worker"

echo "--- Building benchmarks ---"
build_bench "${SCRIPT_DIR}/ben_allocation.c" "${BEN_ALLOC}" "allocation"
build_bench "${SCRIPT_DIR}/ben_ipc_latency.c" "${BEN_IPC}" "ipc_latency"
build_bench "${SCRIPT_DIR}/ben_memo.c" "${BEN_MEMO}" "memo"
build_bench "${SCRIPT_DIR}/ben_worker.c" "${BEN_WORKER}" "ai_worker"
echo ""

echo "benchmark,mode,wall_ms,rss_kb" > "$RESULTS_CSV"

# ============================================================================
# (a) Allocation-heavy
# ============================================================================
echo -e "${CYAN}--- (a) Allocation-heavy ---${NC}"

BASE_ALLOC_OUT=$(env TK_DISABLE=1 ${BEN_ALLOC} 2>&1)
TK_ALLOC_OUT=$(env TK_DISABLE=0 ${BEN_ALLOC} 2>&1)

BASE_ALLOC_MS=$(echo "$BASE_ALLOC_OUT" | grep "^allocation " | awk '{print $2}')
BASE_ALLOC_RSS=$(echo "$BASE_ALLOC_OUT" | grep "^allocation " | awk '{print $4}')
TK_ALLOC_MS=$(echo "$TK_ALLOC_OUT" | grep "^allocation " | awk '{print $2}')
TK_ALLOC_RSS=$(echo "$TK_ALLOC_OUT" | grep "^allocation " | awk '{print $4}')

echo "allocation,baseline,${BASE_ALLOC_MS},${BASE_ALLOC_RSS}" >> "$RESULTS_CSV"
echo "allocation,tetrakernel,${TK_ALLOC_MS},${TK_ALLOC_RSS}" >> "$RESULTS_CSV"
echo "  baseline:    ${BASE_ALLOC_MS} ms, ${BASE_ALLOC_RSS} KB"
echo "  tetrakernel: ${TK_ALLOC_MS} ms, ${TK_ALLOC_RSS} KB"

BASE_ALLOC_SUM=$(echo "$BASE_ALLOC_OUT" | grep "Obfuscation" | grep -oE '[0-9]+\.[0-9]+' | head -1)
TK_ALLOC_SUM=$(echo "$TK_ALLOC_OUT" | grep "Obfuscation" | grep -oE '[0-9]+\.[0-9]+' | head -1)
check_match "allocation" "$BASE_ALLOC_SUM" "$TK_ALLOC_SUM"
echo ""

# ============================================================================
# (b) Ring IPC — internal benchmark (ring vs pipe within one run)
# ============================================================================
echo -e "${CYAN}--- (b) Ring-buffer IPC vs Pipe ---${NC}"

echo "  (ring vs pipe comparison is internal to the benchmark)"
RING_OUT=$(env TK_DISABLE=0 ${BEN_IPC} 2>&1)
RING_MS=$(echo "$RING_OUT" | grep "^ring_ipc " | awk '{print $2}')
PIPE_MS=$(echo "$RING_OUT" | grep "^pipe_ipc " | awk '{print $2}')
RING_RSS=$(echo "$RING_OUT" | grep "^ring_ipc " | awk '{print $4}')
PIPE_RSS=$(echo "$RING_OUT" | grep "^pipe_ipc " | awk '{print $4}')

echo "ring_ipc,enabled,${RING_MS},${RING_RSS}" >> "$RESULTS_CSV"
echo "pipe_ipc,enabled,${PIPE_MS},${PIPE_RSS}" >> "$RESULTS_CSV"
echo "  ring: ${RING_MS} ms, ${RING_RSS} KB | pipe: ${PIPE_MS} ms, ${PIPE_RSS} KB"

RING_CHECK=$(echo "$RING_OUT" | grep "Checksum" | awk '{print $4}')
PIPE_CHECK=$(echo "$RING_OUT" | grep "Checksum" | awk '{print $6}')
echo "  ring checksum: $RING_CHECK, pipe checksum: $PIPE_CHECK"
echo ""

# ============================================================================
# (c) Memoization cache
# ============================================================================
echo -e "${CYAN}--- (c) Memoization cache ---${NC}"

MEMO_BASE_OUT=$(env TK_DISABLE=1 TK_CACHE=0 ${BEN_MEMO} 2>&1)
MEMO_TK_OUT=$(env TK_DISABLE=0 TK_CACHE=1 ${BEN_MEMO} 2>&1)

BASE_MEMO_COLD_MS=$(echo "$MEMO_BASE_OUT" | grep "^memo_cold " | awk '{print $2}')
BASE_MEMO_COLD_RSS=$(echo "$MEMO_BASE_OUT" | grep "^memo_cold " | awk '{print $4}')
BASE_MEMO_HOT_MS=$(echo "$MEMO_BASE_OUT" | grep "^memo_hot " | awk '{print $2}')
BASE_MEMO_MIX_MS=$(echo "$MEMO_BASE_OUT" | grep "^memo_mixed " | awk '{print $2}')

TK_MEMO_COLD_MS=$(echo "$MEMO_TK_OUT" | grep "^memo_cold " | awk '{print $2}')
TK_MEMO_COLD_RSS=$(echo "$MEMO_TK_OUT" | grep "^memo_cold " | awk '{print $4}')
TK_MEMO_HOT_MS=$(echo "$MEMO_TK_OUT" | grep "^memo_hot " | awk '{print $2}')
TK_MEMO_MIX_MS=$(echo "$MEMO_TK_OUT" | grep "^memo_mixed " | awk '{print $2}')

echo "memo_cold,baseline,${BASE_MEMO_COLD_MS},${BASE_MEMO_COLD_RSS}" >> "$RESULTS_CSV"
echo "memo_cold,tetrakernel,${TK_MEMO_COLD_MS},${TK_MEMO_COLD_RSS}" >> "$RESULTS_CSV"
echo "memo_hot,baseline,${BASE_MEMO_HOT_MS},0" >> "$RESULTS_CSV"
echo "memo_hot,tetrakernel,${TK_MEMO_HOT_MS},0" >> "$RESULTS_CSV"
echo "memo_mixed,baseline,${BASE_MEMO_MIX_MS},0" >> "$RESULTS_CSV"
echo "memo_mixed,tetrakernel,${TK_MEMO_MIX_MS},0" >> "$RESULTS_CSV"

echo "  cold:   base=${BASE_MEMO_COLD_MS}ms, TK=${TK_MEMO_COLD_MS}ms"
echo "  hot:    base=${BASE_MEMO_HOT_MS}ms, TK=${TK_MEMO_HOT_MS}ms"
echo "  mixed:  base=${BASE_MEMO_MIX_MS}ms, TK=${TK_MEMO_MIX_MS}ms"

BASE_MEMO_SUM=$(echo "$MEMO_BASE_OUT" | grep "Obfuscation" | awk '{print $2, $3, $4}')
TK_MEMO_SUM=$(echo "$MEMO_TK_OUT" | grep "Obfuscation" | awk '{print $2, $3, $4}')
check_match "memo" "$BASE_MEMO_SUM" "$TK_MEMO_SUM"
echo ""

# ============================================================================
# (d) AI Worker
# ============================================================================
echo -e "${CYAN}--- (d) AI Worker simulation ---${NC}"

WORK_BASE_OUT=$(env TK_DISABLE=1 ${BEN_WORKER} 2>&1 || true)
WORK_TK_OUT=$(env TK_DISABLE=0 ${BEN_WORKER} 2>&1 || true)

BASE_WORK_MS=$(echo "$WORK_BASE_OUT" | grep "^ai_worker " | awk '{print $2}' || echo "")
BASE_WORK_RSS=$(echo "$WORK_BASE_OUT" | grep "^ai_worker " | awk '{print $4}' || echo "")
TK_WORK_MS=$(echo "$WORK_TK_OUT" | grep "^ai_worker " | awk '{print $2}' || echo "")
TK_WORK_RSS=$(echo "$WORK_TK_OUT" | grep "^ai_worker " | awk '{print $4}' || echo "")

if [ -n "${BASE_WORK_MS:-}" ]; then
    echo "ai_worker,baseline,${BASE_WORK_MS},${BASE_WORK_RSS:-0}" >> "$RESULTS_CSV"
    echo "  baseline:    ${BASE_WORK_MS} ms, ${BASE_WORK_RSS:-0} KB"
else
    echo "ai_worker,baseline,0,0" >> "$RESULTS_CSV"
    echo "  baseline:    DISABLED (ring_create returns TK_ERR_PERM)"
fi
echo "ai_worker,tetrakernel,${TK_WORK_MS:-0},${TK_WORK_RSS:-0}" >> "$RESULTS_CSV"
echo "  tetrakernel: ${TK_WORK_MS:-0} ms, ${TK_WORK_RSS:-0} KB"

BASE_WORK_SUM=$(echo "$WORK_BASE_OUT" | grep "Obfuscation" | grep -oE '[0-9]+\.[0-9]+' | head -1 || echo "")
TK_WORK_SUM=$(echo "$WORK_TK_OUT" | grep "Obfuscation" | grep -oE '[0-9]+\.[0-9]+' | head -1 || echo "")
check_match "ai_worker" "$BASE_WORK_SUM" "$TK_WORK_SUM"
echo ""

# ============================================================================
# Summary
# ============================================================================
echo -e "${CYAN}══════════════════════════════════════════════════${NC}"
echo -e "${CYAN}  Summary: ${GREEN}${PASSED} checks passed${NC} out of ${TOTAL} comparisons"
echo -e "${CYAN}══════════════════════════════════════════════════${NC}"
echo ""
echo "Results CSV: ${RESULTS_CSV}"
echo ""

exit 0