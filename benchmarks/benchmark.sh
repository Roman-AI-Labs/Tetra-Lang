#!/usr/bin/env bash
set -euo pipefail

# Tetra Benchmark Suite - Unified Visual Terminal Runner
# =======================================================
# Builds and runs C, Rust, and Tetra benchmarks with live side-by-side comparison.
# Outputs colorized terminal dashboard with performance metrics and bar charts.
#
# Usage: ./benchmarks/benchmark.sh [--quick] [--no-color] [--out-dir DIR]
# Options:
#   --quick     Run fewer iterations (forwarded to binaries)
#   --no-color  Disable ANSI colors (respects NO_COLOR env var)
#   --out-dir   Output directory (default: benchmarks/results_live)

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

# Default configuration
QUICK=false
COLOR=true
OUT_DIR="$SCRIPT_DIR/results_live"

# Parse command line arguments
while [[ $# -gt 0 ]]; do
    case "$1" in
        --quick) QUICK=true; shift ;;
        --no-color) COLOR=false; shift ;;
        --out-dir) OUT_DIR="$2"; shift 2 ;;
        *) echo "Unknown option: $1"; exit 1 ;;
    esac
done

# Respect NO_COLOR environment variable
if [[ -n "${NO_COLOR:-}" ]]; then
    COLOR=false
fi

# ANSI color codes (if colors enabled)
if [[ "$COLOR" == "true" ]]; then
    RED='\033[0;31m'
    GREEN='\033[0;32m'
    YELLOW='\033[1;33m'
    BLUE='\033[0;34m'
    MAGENTA='\033[0;35m'
    CYAN='\033[0;36m'
    BOLD='\033[1m'
    RESET='\033[0m'
    DIM='\033[2m'
else
    RED=''; GREEN=''; YELLOW=''; BLUE=''; MAGENTA=''; CYAN=''; BOLD=''; RESET=''; DIM=''
fi

# Terminal box drawing characters
BOX_HORIZ='─'
BOX_VERT='│'
BOX_CORNER_TL='┌'
BOX_CORNER_TR='┐'
BOX_CORNER_BL='└'
BOX_CORNER_BR='┘'
BOX_TEE_LEFT='├'
BOX_TEE_RIGHT='┤'
BOX_TEE_TOP='┬'
BOX_TEE_BOTTOM='┴'
BOX_CROSS='┼'

# Unicode bar characters
BAR_FULL='█'
BAR_MID='▓'
BAR_LOW='▒'
BAR_EMPTY='░'

mkdir -p "$OUT_DIR"
LOG_DIR="$OUT_DIR/logs"
mkdir -p "$LOG_DIR" 2>/dev/null || true
FAIL_DETAILS=()

# The generated Tetra timing harness is written by a small Python 3 helper.
# Prefer python3/python when available; fixup_tetra_gen_shell is the fallback.
PYTHON_BIN=""
if [[ "${TETRA_BENCH_DISABLE_PYTHON:-0}" == "1" ]]; then
    PYTHON_BIN=""
elif command -v python3 >/dev/null 2>&1 && python3 -c 'import sys; sys.exit(0 if sys.version_info[0] >= 3 else 1)' >/dev/null 2>&1; then
    PYTHON_BIN="python3"
elif command -v python >/dev/null 2>&1 && python -c 'import sys; sys.exit(0 if sys.version_info[0] >= 3 else 1)' >/dev/null 2>&1; then
    PYTHON_BIN="python"
fi

# Default to native tuning for the generated Tetra benchmark crate, with an
# automatic portable (empty RUSTFLAGS) retry if the build or binary fails.
# Override with TETRA_BENCH_RUSTFLAGS=... (set it to empty to force portable).
TETRA_BENCH_RUSTFLAGS_DEFAULT="${TETRA_BENCH_RUSTFLAGS--C target-cpu=native}"
RUSTFLAG_CANDIDATES=()
if [[ -n "$TETRA_BENCH_RUSTFLAGS_DEFAULT" ]]; then
    RUSTFLAG_CANDIDATES+=("$TETRA_BENCH_RUSTFLAGS_DEFAULT")
fi
RUSTFLAG_CANDIDATES+=("")

# Filesystems such as Android's /sdcard are mounted noexec: binaries can be
# written there but not run. Detect that and stage build artifacts on an
# executable filesystem instead.
can_execute_in() {
    local dir="$1"
    local probe="$dir/.exec_probe.$$"
    printf '#!/bin/sh\nexit 0\n' > "$probe" 2>/dev/null || return 1
    chmod +x "$probe" 2>/dev/null || true
    if "$probe" >/dev/null 2>&1; then
        rm -f "$probe"
        return 0
    fi
    rm -f "$probe"
    return 1
}

BUILD_ROOT="$SCRIPT_DIR"
STAGE_BUILD=false
if ! can_execute_in "$SCRIPT_DIR"; then
    STAGE_BUILD=true
    BUILD_ROOT="${TMPDIR:-/tmp}/tetra-benchmark-build"
    mkdir -p "$BUILD_ROOT"
fi

echo -e "${BOLD}=== Tetra Benchmark Suite (Visual Terminal Runner) ===${RESET}"
echo -e "Output directory: ${CYAN}$OUT_DIR${RESET}"
echo -e "Quick mode: ${GREEN}$QUICK${RESET}"
echo -e "Colors: ${GREEN}$COLOR${RESET}"
if [[ "$STAGE_BUILD" == "true" ]]; then
    echo -e "Build staging: ${CYAN}$BUILD_ROOT${RESET} ${DIM}(source filesystem is noexec)${RESET}"
fi
if [[ -z "$PYTHON_BIN" ]]; then
    echo -e "${YELLOW}Note: python3 not found; using the built-in shell harness generator.${RESET}"
fi
echo ""

# ============================================================================
# Phase 1: Automated Build Phase ([1/3])
# ============================================================================

echo -e "${BOLD}[1/3]${RESET} Building benchmarks..."
echo -e "${BOX_CORNER_TL}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_TEE_TOP}"

BUILD_STATUS=()

# Stage build inputs when the source filesystem is noexec
C_BUILD_DIR="$SCRIPT_DIR/c"
RUST_BUILD_DIR="$SCRIPT_DIR/rust"
if [[ "$STAGE_BUILD" == "true" ]]; then
    C_BUILD_DIR="$BUILD_ROOT/c"
    RUST_BUILD_DIR="$BUILD_ROOT/rust"
    mkdir -p "$C_BUILD_DIR" "$RUST_BUILD_DIR"
    cp "$SCRIPT_DIR/c/"*.c "$SCRIPT_DIR/c/Makefile" "$C_BUILD_DIR/"
    cp "$SCRIPT_DIR/rust/"*.rs "$SCRIPT_DIR/rust/Cargo.toml" "$SCRIPT_DIR/rust/Cargo.lock" "$RUST_BUILD_DIR/"
fi
RUST_TARGET_DIR="$RUST_BUILD_DIR/target"

# Build C benchmarks
echo -ne "${BOX_VERT} C Benchmarks: "
if make -C "$C_BUILD_DIR" all >/dev/null 2>&1; then
    echo -e "${GREEN}[OK]${RESET}     ${BOX_VERT}"
    BUILD_STATUS+=("C:OK")
else
    echo -e "${RED}[FAIL]${RESET}   ${BOX_VERT}"
    BUILD_STATUS+=("C:FAIL")
fi

# Build Rust benchmarks  
echo -ne "${BOX_VERT} Rust Benchmarks: "
if cargo build --release --manifest-path "$RUST_BUILD_DIR/Cargo.toml" --target-dir "$RUST_TARGET_DIR" >/dev/null 2>&1; then
    echo -e "${GREEN}[OK]${RESET}     ${BOX_VERT}"
    BUILD_STATUS+=("Rust:OK")
else
    echo -e "${RED}[FAIL]${RESET}   ${BOX_VERT}"
    BUILD_STATUS+=("Rust:FAIL")
fi

# Build tetra-c compiler (always)
echo -ne "${BOX_VERT} Tetra Compiler: "
TETRA_TARGET_DIR="$PROJECT_DIR/target"
if [[ "$STAGE_BUILD" == "true" ]]; then
    TETRA_TARGET_DIR="$BUILD_ROOT/tetra_target"
fi
TETRA_CLI="$TETRA_TARGET_DIR/release/tetra_c"
echo -ne "${YELLOW}[BUILDING]${RESET} ${BOX_VERT}"
if cargo build --release --bin tetra_c --manifest-path "$PROJECT_DIR/Cargo.toml" --target-dir "$TETRA_TARGET_DIR" >/dev/null 2>&1 && [[ -x "$TETRA_CLI" ]]; then
    echo -e "\r${BOX_VERT} Tetra Compiler: ${GREEN}[OK]${RESET}       ${BOX_VERT}"
    BUILD_STATUS+=("tetra-c:OK")
else
    echo -e "\r${BOX_VERT} Tetra Compiler: ${RED}[FAIL]${RESET}     ${BOX_VERT}"
    BUILD_STATUS+=("tetra-c:FAIL")
fi

echo -e "${BOX_TEE_LEFT}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_TEE_BOTTOM}"

# ============================================================================
# Phase 2: Synchronized Execution Phase ([2/3])
# ============================================================================

echo ""
echo -e "${BOLD}[2/3]${RESET} Running benchmarks..."
echo -e "${BOX_CORNER_TL}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_TEE_TOP}"

# Benchmarks to run (in order)
BENCHMARKS=(
    "4d_math:bench_4d_math"
    "compute:bench_compute" 
    "serialization:bench_serialization"
    "relay:bench_relay"
    "phase:bench_phase"
    "native:native_benchmark"
)

ALL_JSON="[]"
RUN_STATUS=()

# Helper: extract JSON from benchmark output (works with/without jq)
extract_json_from_output() {
    local output="$1"
    local json
    json=$(echo "$output" | awk '/---JSON-START---/{flag=1; next} /---JSON-END---/{flag=0} flag')
    echo "$json"
}

# Helper: append JSON array to ALL_JSON aggregate
append_json() {
    local new_json="$1"
    if [[ -n "$new_json" ]] && [[ "$new_json" != "[]" ]]; then
        if command -v jq &>/dev/null; then
            ALL_JSON=$(echo "$ALL_JSON" | jq --argjson new "$new_json" '. + $new' 2>/dev/null || echo "$ALL_JSON")
        else
            # Pure bash: strip outer brackets and concatenate
            local clean_old="${ALL_JSON#[}" ; clean_old="${clean_old%]}"
            local clean_new="${new_json#[}" ; clean_new="${clean_new%]}"
            if [[ -n "$clean_old" ]] && [[ -n "$clean_new" ]]; then
                ALL_JSON="[${clean_old},${clean_new}]"
            elif [[ -n "$clean_new" ]]; then
                ALL_JSON="[${clean_new}]"
            fi
        fi
    fi
}

# Pure-shell fallback for fixup_tetra_gen.py, used when Python 3 is absent.
# Produces the same Rust timing/JSON harness around the generated benchmark.
fixup_tetra_gen_shell() {
    local src="$1"
    local bench_name="$2"
    local tmp="${src}.shelltmp"
    local warmup=5
    local iters=20
    case "$bench_name" in
        4d_math) warmup=10; iters=50 ;;
        compute) warmup=5; iters=50 ;;
        serialization|relay|phase|native|native_benchmark) warmup=10; iters=50 ;;
    esac

    awk '
        /^#!\[allow\(/ { sub(/^#!/, "#"); print; next }
        /^\/\/ Tetra Benchmark Timing Harness/ { exit }
        /^\/\/ Tetra entry point/ { exit }
        { print }
    ' "$src" > "$tmp" || return 1

    local variants
    variants=$(grep -oE 'fn[[:space:]]+bench_[A-Za-z0-9_]+[[:space:]]*\(' "$tmp" \
        | sed -E 's/^fn[[:space:]]+//; s/[[:space:]]*\($//' \
        | awk '!seen[$0]++') || return 1
    if [[ -z "$variants" ]]; then
        echo "ERROR: No benchmark variants found" >&2
        rm -f "$tmp"
        return 1
    fi

    {
        printf '\n// Tetra Benchmark Timing Harness\n'
        printf '#[allow(non_snake_case)]\n#[allow(unused_imports)]\n#[allow(unused_variables)]\n#[allow(dead_code)]\n#[allow(unused_mut)]\n#[allow(unused_assignments)]\n'
        printf 'use std::time::Instant;\nuse std::hint::black_box;\n\n'
        printf 'fn main() {\n'
        printf '    let warmup: u64 = if std::env::var("QUICK").is_ok() { 3 } else { %d };\n' "$warmup"
        printf '    let iters: u64 = if std::env::var("QUICK").is_ok() { 20 } else { %d };\n' "$iters"
        printf '    let mut results: Vec<(String, f64)> = Vec::new();\n\n'
        local v vname
        while IFS= read -r v; do
            [[ -z "$v" ]] && continue
            vname="${v#bench_}"
            printf '    let mut _acc = 0.0f64;\n'
            printf '    for _s in 0..warmup { _acc += %s(_s as f64); }\n' "$v"
            printf '    black_box(_acc);\n'
            printf '    let start_%s = Instant::now();\n' "$v"
            printf '    _acc = 0.0;\n'
            printf '    for _s in 0..iters { _acc += black_box(%s(_s as f64)); }\n' "$v"
            printf '    black_box(_acc);\n'
            printf '    let elapsed_%s = start_%s.elapsed().as_secs_f64();\n' "$v" "$v"
            printf '    results.push(("%s".to_string(), elapsed_%s));\n\n' "$vname" "$v"
        done <<< "$variants"
        printf '    println!("---JSON-START---");\n'
        printf '    print!("[");\n'
        printf '    let mut first = true;\n'
        printf '    for (name, elapsed) in &results {\n'
        printf '        if !first { print!(","); }\n'
        printf '        first = false;\n'
        printf '        let throughput = if *elapsed > 0.0 { iters as f64 / *elapsed } else { 0.0 };\n'
        printf '        println!("{{\\"benchmark\\":\\"%s\\",\\"variant\\":\\"{}\\",\\"language\\":\\"Tetra\\",\\"elapsed_sec\\":{:.6},\\"iterations\\":{},\\"throughput_ops_per_sec\\":{:.0}}}", name, elapsed, iters, throughput);\n' "$bench_name"
        printf '    }\n'
        printf '    println!("]");\n'
        printf '    println!("---JSON-END---");\n'
        printf '}\n'
    } >> "$tmp" || { rm -f "$tmp"; return 1; }

    mv "$tmp" "$src" || return 1
    echo "shell harness written ($bench_name)" >&2
}

for bench_pair in "${BENCHMARKS[@]}"; do
    IFS=':' read -r category binary <<< "$bench_pair"
    
    echo -e "${BOX_VERT} ${BOLD}$category${RESET}"
    echo -e "${BOX_VERT} ${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ} ${BOX_VERT}"
    
    # ── Run C benchmark ──
    echo -ne "${BOX_VERT}   C: "
    C_BIN="$C_BUILD_DIR/$binary"
    if [[ -f "$C_BIN" ]]; then
        QUICK_FLAG=""
        [[ "$QUICK" == "true" ]] && QUICK_FLAG="--quick"
        if output=$("$C_BIN" $QUICK_FLAG 2>&1); then
            echo -ne "${GREEN}[RUN]${RESET}"
            json=$(extract_json_from_output "$output")
            append_json "$json"
            RUN_STATUS+=("$category-C:RUN")
        else
            rc=$?
            printf '%s\n' "$output" > "$LOG_DIR/${category}_c.log" 2>/dev/null || true
            echo -ne "${RED}[FAIL]${RESET}"
            RUN_STATUS+=("$category-C:FAIL")
            FAIL_DETAILS+=("$category-C exited $rc (log: $LOG_DIR/${category}_c.log)")
        fi
    else
        echo -ne "${YELLOW}[N/A]${RESET}"
        RUN_STATUS+=("$category-C:N/A")
    fi
    echo -e "        ${BOX_VERT}"
    
    # ── Run Rust benchmark ──
    echo -ne "${BOX_VERT}   Rust: "
    RUST_BIN="$RUST_TARGET_DIR/release/$binary"
    if [[ -f "$RUST_BIN" ]]; then
        QUICK_FLAG=""
        [[ "$QUICK" == "true" ]] && QUICK_FLAG="--quick"
        if output=$("$RUST_BIN" $QUICK_FLAG 2>&1); then
            echo -ne "${GREEN}[RUN]${RESET}"
            json=$(extract_json_from_output "$output")
            append_json "$json"
            RUN_STATUS+=("$category-Rust:RUN")
        else
            rc=$?
            printf '%s\n' "$output" > "$LOG_DIR/${category}_rust.log" 2>/dev/null || true
            echo -ne "${RED}[FAIL]${RESET}"
            RUN_STATUS+=("$category-Rust:FAIL")
            FAIL_DETAILS+=("$category-Rust exited $rc (log: $LOG_DIR/${category}_rust.log)")
        fi
    else
        echo -ne "${YELLOW}[N/A]${RESET}"
        RUN_STATUS+=("$category-Rust:N/A")
    fi
    echo -e "      ${BOX_VERT}"
    
    # ── Run Tetra benchmark ──
    echo -ne "${BOX_VERT}   Tetra: "
    TETRA_SRC="$SCRIPT_DIR/tetra/$binary.tetra"
    if [[ ! -f "$TETRA_SRC" && -f "$SCRIPT_DIR/$binary.tetra" ]]; then
        TETRA_SRC="$SCRIPT_DIR/$binary.tetra"
    fi
    TETRA_GEN="$OUT_DIR/${binary}_generated.rs"

    if [[ ! -f "$TETRA_CLI" || ! -f "$TETRA_SRC" ]]; then
        echo -ne "${YELLOW}[N/A]${RESET}"
        RUN_STATUS+=("${category}-Tetra:N/A")
    else
        GEN_LOG="$LOG_DIR/${binary}_tetra_codegen.log"
        rm -f "$TETRA_GEN" 2>/dev/null || true
        if ! "$TETRA_CLI" "$TETRA_SRC" "$TETRA_GEN" >"$GEN_LOG" 2>&1 || [[ ! -s "$TETRA_GEN" ]]; then
            echo -ne "${YELLOW}[NO-COMPILE]${RESET}"
            RUN_STATUS+=("${category}-Tetra:NO-COMPILE")
            FAIL_DETAILS+=("$category-Tetra codegen failed (log: $GEN_LOG)")
        else
            TMP_CRATE="$BUILD_ROOT/tetra_${binary}_crate"
            SETUP_OK=true
            mkdir -p "$TMP_CRATE/src" 2>/dev/null || SETUP_OK=false
            if [[ "$SETUP_OK" == "true" ]]; then
                cp "$TETRA_GEN" "$TMP_CRATE/src/main.rs" 2>/dev/null || SETUP_OK=false
            fi
            if [[ "$SETUP_OK" == "true" ]]; then
                cat > "$TMP_CRATE/Cargo.toml" <<TOML || SETUP_OK=false
[package]
name = "tetra_bench_${binary}"
version = "0.1.0"
edition = "2021"

[profile.release]
opt-level = 3
lto = "fat"
codegen-units = 1
panic = "abort"
overflow-checks = false
debug-assertions = false
TOML
            fi
            FIX_LOG="$LOG_DIR/${binary}_tetra_harness.log"
            if [[ "$SETUP_OK" == "true" ]]; then
                if [[ -n "$PYTHON_BIN" ]]; then
                    "$PYTHON_BIN" "$SCRIPT_DIR/fixup_tetra_gen.py" "$TMP_CRATE/src/main.rs" "$category" >"$FIX_LOG" 2>&1 || SETUP_OK=false
                else
                    fixup_tetra_gen_shell "$TMP_CRATE/src/main.rs" "$category" >"$FIX_LOG" 2>&1 || SETUP_OK=false
                fi
            fi
            if [[ "$SETUP_OK" != "true" ]]; then
                echo -ne "${YELLOW}[NO-COMPILE]${RESET}"
                RUN_STATUS+=("${category}-Tetra:NO-COMPILE")
                FAIL_DETAILS+=("$category-Tetra harness setup failed (logs: $LOG_DIR/${binary}_tetra_*.log)")
            else
                TETRA_OK=false
                TETRA_BUILT=false
                TETRA_LAST_RC=0
                output=""
                attempt=0
                for rustflags in "${RUSTFLAG_CANDIDATES[@]}"; do
                    attempt=$((attempt + 1))
                    BUILD_LOG="$LOG_DIR/${binary}_tetra_build_${attempt}.log"
                    RUN_LOG="$LOG_DIR/${binary}_tetra_run_${attempt}.log"
                    if ! (cd "$TMP_CRATE" && RUSTFLAGS="$rustflags" cargo build --release >"$BUILD_LOG" 2>&1); then
                        continue
                    fi
                    TETRA_BUILT=true
                    TETRA_BIN="$TMP_CRATE/target/release/tetra_bench_${binary}"
                    if [[ ! -x "$TETRA_BIN" ]]; then
                        continue
                    fi
                    if [[ "$QUICK" == "true" ]]; then
                        if output=$(QUICK=1 "$TETRA_BIN" 2>&1); then rc=0; else rc=$?; fi
                    else
                        if output=$("$TETRA_BIN" 2>&1); then rc=0; else rc=$?; fi
                    fi
                    printf '%s\n' "$output" > "$RUN_LOG" 2>/dev/null || true
                    if [[ $rc -eq 0 ]]; then
                        TETRA_OK=true
                        TETRA_LAST_RC=0
                        break
                    else
                        TETRA_LAST_RC=$rc
                    fi
                done
                if [[ "$TETRA_OK" == "true" ]]; then
                    echo -ne "${GREEN}[RUN]${RESET}"
                    json=$(extract_json_from_output "$output")
                    append_json "$json"
                    RUN_STATUS+=("${category}-Tetra:RUN")
                elif [[ "$TETRA_BUILT" == "true" ]]; then
                    echo -ne "${YELLOW}[NO-EXEC]${RESET}"
                    RUN_STATUS+=("${category}-Tetra:NO-EXEC")
                    FAIL_DETAILS+=("$category-Tetra exited $TETRA_LAST_RC after build (logs: $LOG_DIR/${binary}_tetra_run_*.log)")
                else
                    echo -ne "${YELLOW}[NO-COMPILE]${RESET}"
                    RUN_STATUS+=("${category}-Tetra:NO-COMPILE")
                    FAIL_DETAILS+=("$category-Tetra crate build failed (logs: $LOG_DIR/${binary}_tetra_build_*.log)")
                fi
            fi
        fi
    fi
    echo -e "    ${BOX_VERT}"
    
    echo -e "${BOX_VERT}                                                           ${BOX_VERT}"
done

echo -e "${BOX_TEE_LEFT}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_TEE_BOTTOM}"

# Save combined JSON results
echo "$ALL_JSON" > "$OUT_DIR/summary.json"

# ============================================================================
# Phase 3: Visual Side-by-Side Comparison Display ([3/3])
# ============================================================================

echo ""
echo -e "${BOLD}[3/3]${RESET} Visual comparison..."
echo ""

# Check if jq is available for JSON parsing
if command -v jq >/dev/null 2>&1; then
    USE_JQ=true
else
    USE_JQ=false
    echo -e "${YELLOW}Note: jq not found, using simpler display${RESET}"
fi

# Function to format numbers with K/M/G suffixes
format_number() {
    local num=$1
    if command -v bc &>/dev/null; then
        if [[ "$(echo "$num >= 1000000000" | bc -l)" == "1" ]]; then
            printf "%.2f G/s" "$(echo "$num / 1000000000" | bc -l)"
        elif [[ "$(echo "$num >= 1000000" | bc -l)" == "1" ]]; then
            printf "%.2f M/s" "$(echo "$num / 1000000" | bc -l)"
        elif [[ "$(echo "$num >= 1000" | bc -l)" == "1" ]]; then
            printf "%.2f K/s" "$(echo "$num / 1000" | bc -l)"
        else
            printf "%.0f /s" "$num"
        fi
    else
        # No bc: raw integer display
        if [[ "$num" -ge 1000000000 ]]; then
            printf "%d G/s" $(( num / 1000000000 ))
        elif [[ "$num" -ge 1000000 ]]; then
            printf "%d M/s" $(( num / 1000000 ))
        elif [[ "$num" -ge 1000 ]]; then
            printf "%d K/s" $(( num / 1000 ))
        else
            printf "%d /s" "$num"
        fi
    fi
}

# Function to create bar chart
create_bar() {
    local value=$1
    local max=$2
    local width=${3:-10}
    
    if [[ "$max" == "0" ]] || [[ "$max" == "0.0" ]] || [[ -z "$max" ]]; then
        printf "%${width}s" ""
        return
    fi
    
    local filled=0
    if command -v bc &>/dev/null; then
        filled=$(echo "scale=0; $value * $width / $max" | bc)
        filled=${filled%.*}
    else
        # Integer approximate
        filled=$(( value * width / max ))
    fi
    
    # Clamp
    [[ "$filled" -lt 0 ]] && filled=0
    [[ "$filled" -gt "$width" ]] && filled=$width
    
    local empty=$((width - filled))
    
    # Draw bar
    for ((i=0; i<filled; i++)); do
        printf "%s" "$BAR_FULL"
    done
    for ((i=0; i<empty; i++)); do
        printf "%s" "$BAR_EMPTY"
    done
}

# ============================================================================
# Helper: grep-extract a numeric JSON field from a line
# Usage: get_json_num "$line" "throughput_ops_per_sec"
# ============================================================================
get_json_num() {
    local line="$1"
    local field="$2"
    echo "$line" | sed -n "s|.*\"$field\": *\\([0-9.]*\\).*|\\1|p"
}

# Helper: grep-extract a string JSON field (returns value without quotes)  
get_json_str() {
    local line="$1"
    local field="$2"
    echo "$line" | sed -n "s|.*\"$field\": *\"\\([^\"]*\\)\".*|\\1|p"
}

# Build workload list with real variant names found in bench_*.c/rs
WORKLOADS=(
    # 4d_math
    "4d_math:normalize"
    "4d_math:dot_product"
    "4d_math:rotate_xy"
    "4d_math:cross_product_4d"
    "4d_math:multivector_product"
    "4d_math:combined_4d_ops"
    # compute
    "compute:matmul_64x64_naive"
    "compute:matmul_64x64_tiled"
    "compute:prime_sieve_1M"
    "compute:state_evolve_ca_rule110"
    # serialization
    "serialization:binary_roundtrip"
    "serialization:xor_payload_encode"
    "serialization:adler32_checksum"
    "serialization:combined_encode_checksum_serialize"
    # relay
    "relay:single_relay_pipeline"
    "relay:batched_relay_pipeline"
    "relay:full_lifecycle_relay"
    "relay:entropy_tracking"
    # phase (Tetra-only 4D operations; C/Rust columns show N/A)
    "phase:phase_transition"
    "phase:scalar_fold_unfold"
    "phase:mv_fold_unfold"
    "phase:phase_mem_write_read"
    # native (Tetra-only native-backend benchmark suite; C/Rust show N/A)
    "native:integer_kernel"
    "native:branch_kernel"
    "native:if_expression_kernel"
    "native:phase_transition_chain"
    "native:fold_unfold_roundtrip"
    "native:superpose_collapse"
    "native:phase_memory_kernel"
)

# ── Build associative maps: key = "benchmark:variant", value = throughput ──
declare -A c_vals
declare -A rust_vals
declare -A tetra_vals

SUMMARY_FILE="$OUT_DIR/summary.json"

if [[ -f "$SUMMARY_FILE" ]]; then
    if [[ "$USE_JQ" == "true" ]]; then
        # ── jq path: one jq invocation, TSV rows (avoids 4 jq calls per record) ──
        while IFS=$'\t' read -r benchmark variant language throughput; do
            if [[ -n "$benchmark" ]] && [[ -n "$variant" ]] && [[ -n "$language" ]]; then
                key="${benchmark}:${variant}"
                case "$language" in
                    "C")     c_vals["$key"]="$throughput" ;;
                    "Rust")  rust_vals["$key"]="$throughput" ;;
                    "Tetra") tetra_vals["$key"]="$throughput" ;;
                esac
            fi
        done < <(jq -r '.[] | [(.benchmark // ""), (.variant // ""), (.language // ""), (.throughput_ops_per_sec // 0)] | @tsv' "$SUMMARY_FILE" 2>/dev/null)
    else
        # ── Pure sed fallback: walk individual JSON objects ──
        # Split on "},{" to get individual objects, then extract fields
        RAW_JSON=$(cat "$SUMMARY_FILE")
        # Remove outer [ ]
        RAW_JSON="${RAW_JSON#[}" ; RAW_JSON="${RAW_JSON%]}"
        # Split on "},{" and process each object
        IFS=$'\n'
        for obj in $(echo "$RAW_JSON" | sed 's/},{/}\n{/g'); do
            benchmark=$(get_json_str "$obj" "benchmark")
            variant=$(get_json_str "$obj" "variant")
            language=$(get_json_str "$obj" "language")
            throughput=$(get_json_num "$obj" "throughput_ops_per_sec")
            
            if [[ -n "$benchmark" ]] && [[ -n "$variant" ]] && [[ -n "$language" ]]; then
                key="${benchmark}:${variant}"
                case "$language" in
                    "C")     c_vals["$key"]="$throughput" ;;
                    "Rust")  rust_vals["$key"]="$throughput" ;;
                    "Tetra") tetra_vals["$key"]="$throughput" ;;
                esac
            fi
        done
    fi
fi

# ── Render the table ──
echo -e "${BOX_CORNER_TL}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_TEE_TOP}"
echo -e "${BOX_VERT} ${BOLD}Workload (iter/s)${RESET}         ${BOLD}C${RESET}            ${BOLD}Rust${RESET}          ${BOLD}Tetra${RESET}         ${BOLD}Leader / Speedup${RESET}     ${BOX_VERT}"
echo -e "${BOX_TEE_LEFT}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_TEE_RIGHT}"

# Track totals
total_rendered=0
c_wins=0; rust_wins=0; tetra_wins=0

for workload in "${WORKLOADS[@]}"; do
    IFS=':' read -r benchmark variant <<< "$workload"
    key="$benchmark:$variant"
    
    c_val=${c_vals["$key"]:-0}
    rust_val=${rust_vals["$key"]:-0}
    tetra_val=${tetra_vals["$key"]:-0}

    # Skip only if NO language has a value (variant doesn't exist anywhere).
    # Tetra-only workloads (e.g. 4D phase ops) still render with C/Rust as N/A.
    if [[ "$c_val" == "0" ]] && [[ "$rust_val" == "0" ]] && [[ "$tetra_val" == "0" ]]; then
        continue
    fi
    
    total_rendered=$((total_rendered + 1))
    
    # Find max for bar scaling
    max_val=$(printf "%s\n%s\n%s\n" "$c_val" "$rust_val" "$tetra_val" | sort -rn | head -1)
    
    # Determine leader
    leader=""
    multiplier_info=""
    
    HAS_BC=true
    if ! command -v bc &>/dev/null; then
        HAS_BC=false
    fi

    if [[ "$HAS_BC" == "true" ]]; then
        if [[ "$(echo "$max_val > 0" | bc -l)" == "1" ]]; then
            if [[ "$(echo "$c_val == $max_val" | bc -l)" == "1" ]]; then
                leader="${GREEN}C${RESET}"
                c_wins=$((c_wins + 1))
                if [[ "$(echo "$rust_val > 0" | bc -l)" == "1" ]]; then
                    mult=$(echo "scale=2; $c_val / $rust_val" | bc)
                    multiplier_info="C ${mult}× Rust"
                fi
                if [[ "$(echo "$tetra_val > 0" | bc -l)" == "1" ]]; then
                    mult2=$(echo "scale=2; $c_val / $tetra_val" | bc)
                    multiplier_info="$multiplier_info, ${mult2}× Tetra"
                fi
            elif [[ "$(echo "$rust_val == $max_val" | bc -l)" == "1" ]]; then
                leader="${YELLOW}Rust${RESET}"
                rust_wins=$((rust_wins + 1))
                if [[ "$(echo "$c_val > 0" | bc -l)" == "1" ]]; then
                    mult=$(echo "scale=2; $rust_val / $c_val" | bc)
                    multiplier_info="Rust ${mult}× C"
                fi
                if [[ "$(echo "$tetra_val > 0" | bc -l)" == "1" ]]; then
                    mult2=$(echo "scale=2; $rust_val / $tetra_val" | bc)
                    multiplier_info="$multiplier_info, ${mult2}× Tetra"
                fi
            elif [[ "$(echo "$tetra_val == $max_val" | bc -l)" == "1" ]]; then
                leader="${CYAN}Tetra${RESET}"
                tetra_wins=$((tetra_wins + 1))
                if [[ "$(echo "$c_val > 0" | bc -l)" == "1" ]]; then
                    mult=$(echo "scale=2; $tetra_val / $c_val" | bc)
                    multiplier_info="Tetra ${mult}× C"
                fi
            fi
        fi
    else
        # Simple integer comparison fallback (no bc)
        if [[ "$c_val" -ge "$rust_val" ]] && [[ "$c_val" -ge "$tetra_val" ]] && [[ "$c_val" -gt 0 ]]; then
            leader="${GREEN}C${RESET}"
            c_wins=$((c_wins + 1))
        elif [[ "$rust_val" -ge "$c_val" ]] && [[ "$rust_val" -ge "$tetra_val" ]] && [[ "$rust_val" -gt 0 ]]; then
            leader="${YELLOW}Rust${RESET}"
            rust_wins=$((rust_wins + 1))
        elif [[ "$tetra_val" -gt 0 ]]; then
            leader="${CYAN}Tetra${RESET}"
            tetra_wins=$((tetra_wins + 1))
        fi
    fi
    
    # Truncate variant name for display
    display_name="$variant"
    if [[ ${#display_name} -gt 34 ]]; then
        display_name="${display_name:0:31}..."
    fi
    printf -v display_name "%-34s" "$display_name"
    
    # Format throughput values (handle 0 gracefully)
    if [[ "$c_val" == "0" ]] || [[ "$c_val" == "0.0" ]]; then
        c_display="   N/A    "
    else
        c_display=$(format_number "$c_val")
    fi
    if [[ "$rust_val" == "0" ]] || [[ "$rust_val" == "0.0" ]]; then
        rust_display="   N/A    "
    else
        rust_display=$(format_number "$rust_val")
    fi
    
    # Tetra color & display
    tetra_display="    N/A    "
    tetra_color="$DIM"
    if command -v bc &>/dev/null; then
        if [[ "$(echo "$tetra_val > 0" | bc -l)" == "1" ]]; then
            tetra_color="$CYAN"
            tetra_display=$(format_number "$tetra_val")
        fi
    else
        if [[ "$tetra_val" -gt 0 ]]; then
            tetra_color="$CYAN"
            tetra_display=$(format_number "$tetra_val")
        fi
    fi
    
    # Build the row
    printf -v bar_c "%-10s" "$(create_bar $c_val $max_val 10)"
    printf -v bar_rust "%-10s" "$(create_bar $rust_val $max_val 10)"
    printf -v bar_tetra "%-10s" "$(create_bar $tetra_val $max_val 10)"
    
    echo -e "${BOX_VERT} ${display_name} ${GREEN}${c_display:0:9}${RESET}${bar_c} ${YELLOW}${rust_display:0:9}${RESET}${bar_rust} ${tetra_color}${tetra_display:0:9}${RESET}${bar_tetra} ${leader} ${multiplier_info} ${BOX_VERT}"
done

echo -e "${BOX_CORNER_BL}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_HORIZ}${BOX_CORNER_BR}"

echo ""
echo -e "  ${BOLD}Rendered${RESET}: $total_rendered workloads across C/Rust${DIM}/Tetra${RESET}"
echo -e "  ${BOLD}Leaders${RESET}: ${GREEN}C Wins: $c_wins${RESET}  ${YELLOW}Rust Wins: $rust_wins${RESET}  ${CYAN}Tetra Wins: $tetra_wins${RESET}"

if [[ ${#FAIL_DETAILS[@]} -gt 0 ]]; then
    echo ""
    echo -e "${YELLOW}Issues:${RESET}"
    for detail in "${FAIL_DETAILS[@]}"; do
        echo -e "  - $detail"
    done
fi

# ============================================================================
# Summary Footer
# ============================================================================

echo ""
echo -e "${BOLD}Summary:${RESET}"

# Count successful runs
c_count=0; rust_count=0; tetra_count=0
for status in "${RUN_STATUS[@]}"; do
    case "$status" in
        *-C:RUN)    c_count=$((c_count + 1)) ;;
        *-Rust:RUN) rust_count=$((rust_count + 1)) ;;
        *-Tetra:RUN) tetra_count=$((tetra_count + 1)) ;;
    esac || true
done

echo -e "  • C benchmarks:     ${GREEN}$c_count/4 completed${RESET}"
echo -e "  • Rust benchmarks:  ${GREEN}$rust_count/4 completed${RESET}"
echo -e "  • Tetra benchmarks: ${YELLOW}$tetra_count/6 completed${RESET}"
echo ""
echo -e "  Aggregate JSON saved to: ${CYAN}$OUT_DIR/summary.json${RESET}"
if ! command -v jq >/dev/null 2>&1 || ! command -v bc >/dev/null 2>&1; then
    echo -e "  ${DIM}Install jq + bc for richer output:${RESET}"
    echo -e "    Ubuntu/Debian: ${DIM}sudo apt-get install jq bc${RESET}"
    echo -e "    macOS:         ${DIM}brew install jq bc${RESET}"
fi
echo ""
echo -e "${GREEN}Benchmark suite completed!${RESET}"