#!/usr/bin/env bash
set -euo pipefail

# Tetra vs Rust vs C Benchmark Suite
# ------------------------------------
# Usage: ./run_benchmarks.sh [--quick] [--json-only] [--target-dir DIR]
#
# Flags:
#   --quick       Run fewer iterations
#   --json-only   Print JSON results only (no console table)
#   --target-dir  Output directory for results (default: ./results)

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

QUICK=false
JSON_ONLY=false
TARGET_DIR="$SCRIPT_DIR/results"

while [[ $# -gt 0 ]]; do
    case "$1" in
        --quick) QUICK=true; shift ;;
        --json-only) JSON_ONLY=true; shift ;;
        --target-dir) TARGET_DIR="$2"; shift 2 ;;
        *) echo "Unknown option: $1"; exit 1 ;;
    esac
done

mkdir -p "$TARGET_DIR"

# Detect available tools
CC=${CC:-gcc}
CARGO=${CARGO:-cargo}
HAS_C=$("$CC" --version >/dev/null 2>&1 && echo "yes" || echo "no")
HAS_RUST=$("$CARGO" --version >/dev/null 2>&1 && echo "yes" || echo "no")

echo "=== Tetra Benchmark Suite ==="
echo "C compiler:   $CC ($HAS_C)"
echo "Rust/Cargo:   $($CARGO --version 2>/dev/null || echo 'N/A')"
echo "Quick mode:   $QUICK"
echo "Output dir:   $TARGET_DIR"
echo ""

ALL_JSON="[]"

# ===== Helper: compile and run a C benchmark =====
run_c_bench() {
    local name="$1"
    local src="$SCRIPT_DIR/c/${name}.c"
    local bin="$TARGET_DIR/c_${name}"

    if [ "$HAS_C" != "yes" ]; then
        echo "  [SKIP] C benchmark: $name (no C compiler)"
        return
    fi

    echo "  Compiling C/$name..."
    $CC -O2 -Wall -Wextra -std=c11 -lm -o "$bin" "$src" 2>/dev/null

    echo "  Running C/$name..."
    local output
    output=$("$bin" 2>&1)

    # Extract JSON
    if echo "$output" | grep -q "---JSON-START---"; then
        local json
        json=$(echo "$output" | sed -n '/---JSON-START---/,/---JSON-END---/p' | grep -v "---JSON-")
        ALL_JSON=$(echo "$ALL_JSON" | python3 -c "
import json, sys
combined = json.load(sys.stdin)
new = json.loads('$json')
combined.extend(new)
print(json.dumps(combined))
" 2>/dev/null || echo "$ALL_JSON")
    fi

    # Print console output unless --json-only
    if [ "$JSON_ONLY" != "true" ]; then
        echo "$output" | grep -v "^---JSON"
    fi
    echo ""
}

# ===== Helper: compile and run a Rust benchmark =====
run_rust_bench() {
    local name="$1"
    local src="$SCRIPT_DIR/rust/${name}.rs"

    if [ "$HAS_RUST" != "yes" ]; then
        echo "  [SKIP] Rust benchmark: $name (no Rust toolchain)"
        return
    fi

    echo "  Compiling Rust/$name (release)..."
    (cd "$SCRIPT_DIR/rust" && $CARGO build --release --bin "$name" 2>/dev/null)

    local bin="$SCRIPT_DIR/rust/target/release/${name}"
    if [ ! -f "$bin" ]; then
        echo "  [ERROR] Rust binary not found: $bin"
        return
    fi

    echo "  Running Rust/$name..."
    local output
    output=$("$bin" 2>&1)

    if echo "$output" | grep -q "---JSON-START---"; then
        local json
        json=$(echo "$output" | sed -n '/---JSON-START---/,/---JSON-END---/p' | grep -v "---JSON-")
        ALL_JSON=$(echo "$ALL_JSON" | python3 -c "
import json, sys
combined = json.load(sys.stdin)
new = json.loads('$json')
combined.extend(new)
print(json.dumps(combined))
" 2>/dev/null || echo "$ALL_JSON")
    fi

    if [ "$JSON_ONLY" != "true" ]; then
        echo "$output" | grep -v "^---JSON"
    fi
    echo ""
}

# ===== Helper: compile and run a Tetra benchmark =====
run_tetra_bench() {
    local name="$1"
    local src="$SCRIPT_DIR/tetra/${name}.tetra"

    echo "  [INFO] Tetra/$name: Tetra compiles to Rust via tetra-c."
    echo "  Checking if tetra-c CLI exists..."

    local tetra_cli="$PROJECT_DIR/target/release/tetra-c"
    if [ ! -f "$tetra_cli" ]; then
        # Try to build it
        echo "  Building tetra-c..."
        (cd "$PROJECT_DIR" && $CARGO build --release --bin tetra_c 2>/dev/null || true)
        tetra_cli="$PROJECT_DIR/target/release/tetra_c"
    fi

    if [ ! -f "$tetra_cli" ]; then
        echo "  [SKIP] Tetra benchmark: $name (tetra-c not built)"
        echo "  Run: cd $PROJECT_DIR && cargo build --release --bin tetra_c"
        return
    fi

    echo "  Compiling Tetra/$name (tetra-c)..."
    local out_rs="$TARGET_DIR/tetra_${name}_generated.rs"
    "$tetra_cli" "$src" "$out_rs" 2>&1 || {
        echo "  [SKIP] Tetra/$name: compilation failed (may use runtime features not supported yet)"
        return
    }

    echo "  Compiling generated Rust for Tetra/$name (release)..."
    # Create a small Cargo project for the generated code
    local tmp_dir="$TARGET_DIR/tetra_${name}_crate"
    mkdir -p "$tmp_dir/src"
    cat > "$tmp_dir/Cargo.toml" <<TOML
[package]
name = "tetra_bench_${name}"
version = "0.1.0"
edition = "2021"

[dependencies]
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
bincode = "1.3"
rand = "0.8"
sha2 = "0.10"

[workspace]
TOML

    # Copy generated code as main.rs
    cp "$out_rs" "$tmp_dir/src/main.rs"

    if (cd "$tmp_dir" && $CARGO build --release 2>/dev/null); then
        echo "  Running Tetra/$name..."
        local bin="$tmp_dir/target/release/tetra_bench_${name}"
        local output
        output=$("$bin" 2>&1 || echo "  [WARN] Tetra/$name: runtime error")

        if echo "$output" | grep -q "---JSON-START---"; then
            local json
            json=$(echo "$output" | sed -n '/---JSON-START---/,/---JSON-END---/p' | grep -v "---JSON-")
            ALL_JSON=$(echo "$ALL_JSON" | python3 -c "
import json, sys
combined = json.load(sys.stdin)
new = json.loads('$json')
combined.extend(new)
print(json.dumps(combined))
" 2>/dev/null || echo "$ALL_JSON")
        fi

        if [ "$JSON_ONLY" != "true" ]; then
            echo "$output" | grep -v "^---JSON"
        fi
    else
        echo "  [SKIP] Tetra/$name: generated Rust code failed to compile"
        echo "  (Some Tetra features may not yet have full codegen support)"
    fi
    echo ""
}

# ===== Run all benchmarks =====
echo "========================================"
echo " 1. 4D Vector & Geometric / Phase Math"
echo "========================================"
run_c_bench "bench_4d_math"
run_rust_bench "bench_4d_math"
run_tetra_bench "bench_4d_math"

echo "========================================"
echo " 2. Compute & Parallel Execution"
echo "========================================"
run_c_bench "bench_compute"
run_rust_bench "bench_compute"
run_tetra_bench "bench_compute"

echo "========================================"
echo " 3. Serialization & Payload Encoding"
echo "========================================"
run_c_bench "bench_serialization"
run_rust_bench "bench_serialization"
run_tetra_bench "bench_serialization"

echo "========================================"
echo " 4. End-to-End Pipeline / Relay Workload"
echo "========================================"
run_c_bench "bench_relay"
run_rust_bench "bench_relay"
run_tetra_bench "bench_relay"

# ===== Write combined JSON results =====
echo "$ALL_JSON" > "$TARGET_DIR/results.json"
echo "Combined results written to: $TARGET_DIR/results.json"

# ===== Print Summary Table =====
if [ "$JSON_ONLY" != "true" ]; then
    echo ""
    echo "========================================"
    echo "         SUMMARY TABLE"
    echo "========================================"
    echo ""

    python3 -c "
import json, sys

with open('$TARGET_DIR/results.json') as f:
    data = json.load(f)

# Group by benchmark category
categories = {}
for item in data:
    cat = item.get('benchmark', 'unknown')
    if cat not in categories:
        categories[cat] = []
    categories[cat].append(item)

for cat, items in categories.items():
    print(f'  Category: {cat}')
    print(f'  {\"-\"*70}')
    print(f'  {\"Language\":<10} {\"Variant\":<30} {\"Throughput\":>12} {\"Elapsed\":>10}')
    print(f'  {\"-\"*70}')
    for item in items:
        lang = item.get('language', '?')
        variant = item.get('variant', '?')
        thr = item.get('throughput_ops_per_sec', 0)
        elap = item.get('elapsed_sec', 0)
        print(f'  {lang:<10} {variant:<30} {thr:>12.0f} ops/s {elap:>8.3f}s')
    print()
" 2>/dev/null || echo "  (Python 3 needed for summary table)"
fi

echo "Done."