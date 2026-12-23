#!/usr/bin/env bash
# Run the TetraMesh measured benchmark harness (Section 38).
# Any arguments are forwarded to the harness (e.g. --quick or --iterations N).
set -euo pipefail
cd "$(dirname "$0")/.."
exec cargo run --release -p tetramesh-bench -- "$@"
