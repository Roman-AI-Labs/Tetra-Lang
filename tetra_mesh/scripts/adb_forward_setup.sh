#!/usr/bin/env bash
# Configure the USB ADB forward used by the USB transport (Section 11.2).
# Usage: scripts/adb_forward_setup.sh [serial] [local_port] [remote_port]
# This script only invokes `adb forward`; it performs no privileged operation.
set -euo pipefail

SERIAL="${1:-}"
LOCAL_PORT="${2:-15555}"
REMOTE_PORT="${3:-15555}"

if ! command -v adb >/dev/null 2>&1; then
  echo "adb not found in PATH; USB ADB transport unavailable on this host." >&2
  exit 127
fi

if [[ -n "$SERIAL" ]]; then
  exec adb -s "$SERIAL" forward "tcp:${LOCAL_PORT}" "tcp:${REMOTE_PORT}"
else
  exec adb forward "tcp:${LOCAL_PORT}" "tcp:${REMOTE_PORT}"
fi
