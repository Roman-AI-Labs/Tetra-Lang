#!/usr/bin/env bash
# Install the native `Tetra` CLI.
#
# Usage:
#   bash install.sh                 # install to ~/.local/bin
#   bash install.sh --prefix DIR    # install to DIR/bin
#   bash install.sh --bin-dir DIR   # install directly into DIR
#   bash install.sh --system        # install to /usr/local/bin (may need root)
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PREFIX="${PREFIX:-$HOME/.local}"
BIN_DIR=""
SYSTEM=false

while [[ $# -gt 0 ]]; do
    case "$1" in
        --prefix)
            [[ $# -ge 2 ]] || { echo "error: --prefix requires a directory" >&2; exit 2; }
            PREFIX="$2"; shift 2 ;;
        --bin-dir)
            [[ $# -ge 2 ]] || { echo "error: --bin-dir requires a directory" >&2; exit 2; }
            BIN_DIR="$2"; shift 2 ;;
        --system)
            SYSTEM=true; PREFIX="/usr/local"; shift ;;
        -h|--help)
            sed -n '2,9p' "$0" | sed 's/^# \{0,1\}//'
            exit 0 ;;
        *)
            echo "error: unknown option '$1'" >&2
            exit 2 ;;
    esac
done

if [[ -z "$BIN_DIR" ]]; then
    BIN_DIR="$PREFIX/bin"
fi

if ! command -v cargo >/dev/null 2>&1; then
    echo "error: cargo is required to build Tetra (install Rust from https://rustup.rs)" >&2
    exit 1
fi

# /sdcard and similar Android mounts are noexec. Stage the Cargo target
# directory on an executable filesystem when necessary.
probe_exec() {
    local dir="$1"
    local probe="$dir/.tetra-install-probe.$$"
    printf '#!/bin/sh\nexit 0\n' > "$probe" 2>/dev/null || return 1
    chmod +x "$probe" 2>/dev/null || true
    if "$probe" >/dev/null 2>&1; then
        rm -f "$probe"
        return 0
    fi
    rm -f "$probe"
    return 1
}

if probe_exec "$SCRIPT_DIR"; then
    TARGET_DIR="$SCRIPT_DIR/target"
else
    TARGET_DIR="${TMPDIR:-/tmp}/tetra-install-build/target"
fi

echo "Building Tetra (release)…"
cargo build --release --bin Tetra --manifest-path "$SCRIPT_DIR/Cargo.toml" --target-dir "$TARGET_DIR"
BUILT_BIN="$TARGET_DIR/release/Tetra"
if [[ ! -x "$BUILT_BIN" ]]; then
    echo "error: build completed but $BUILT_BIN is missing or not executable" >&2
    exit 1
fi

if [[ "$SYSTEM" == "true" && "$(id -u)" -ne 0 ]]; then
    echo "error: --system installs to /usr/local and requires root (omit --system for a user-local install)" >&2
    exit 1
fi

mkdir -p "$BIN_DIR"
DEST="$BIN_DIR/Tetra"
TMP_DEST="$BIN_DIR/.Tetra.install.$$"
cp "$BUILT_BIN" "$TMP_DEST"
chmod 0755 "$TMP_DEST"
mv -f "$TMP_DEST" "$DEST"
# Convenience lowercase alias (the canonical user-facing command is `Tetra`).
ln -sfn "Tetra" "$BIN_DIR/tetra"

echo "Installed: $DEST (alias: $BIN_DIR/tetra)"
"$DEST" --version

case ":$PATH:" in
    *":$BIN_DIR:"*)
        ;;
    *)
        echo
        echo "NOTE: $BIN_DIR is not on your PATH."
        echo "Add this to your shell profile (e.g. ~/.bashrc or ~/.profile):"
        echo "    export PATH=\"$BIN_DIR:\$PATH\""
        ;;
esac
