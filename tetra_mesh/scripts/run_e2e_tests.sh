#!/usr/bin/env bash
# Run the host-side real-TLS end-to-end tests (desktop coordinator <-> Android
# worker backend). Physical-device E2E is a manual pre-release gate; see
# AGENT_BLOCKERS.md.
set -euo pipefail
cd "$(dirname "$0")/.."
exec cargo test -p tetramesh-desktop --test e2e_remote -- --nocapture
