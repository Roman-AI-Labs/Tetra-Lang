#!/usr/bin/env bash
# Uninstall the Tetra CLI (and lowercase alias).
set -euo pipefail
PREFIX="${PREFIX:-$HOME/.local}"
BIN_DIR=""
while [[ $# -gt 0 ]]; do
    case "$1" in
        --prefix) PREFIX="$2"; shift 2 ;;
        --bin-dir) BIN_DIR="$2"; shift 2 ;;
        -h|--help) sed -n '2,4p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) echo "error: unknown option '$1'" >&2; exit 2 ;;
    esac
done
if [[ -z "$BIN_DIR" ]]; then BIN_DIR="$PREFIX/bin"; fi
removed=0
for name in Tetra tetra; do
    if [[ -e "$BIN_DIR/$name" || -L "$BIN_DIR/$name" ]]; then
        rm -f "$BIN_DIR/$name"
        removed=$((removed + 1))
        echo "Removed $BIN_DIR/$name"
    fi
done
if [[ $removed -eq 0 ]]; then
    echo "Nothing to remove in $BIN_DIR"
fi
