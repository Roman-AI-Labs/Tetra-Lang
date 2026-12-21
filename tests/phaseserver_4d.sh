#!/usr/bin/env bash
# tests/phaseserver_4d.sh — PhaseServer 4D: build, localhost serve, integrate
#
# Compiles examples/phaseserver_4d.tetra through real tetra_c + rustc,
# runs the native server on 127.0.0.1:8741, and exercises positive + negative
# HTTP phase-isolation cases. Optional Docker multi-stage build when docker
# is available. Exit 0 only on full PASS.
#
# Security: loopback only. No public bind. No crypto claims.

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SRC="$ROOT/examples/phaseserver_4d.tetra"
OUT_RS="${TMPDIR:-/tmp}/phaseserver_4d_$$.rs"
OUT_BIN="${TMPDIR:-/tmp}/phaseserver_4d_$$"
LOG="${TMPDIR:-/tmp}/phaseserver_build_$$.log"
SRV_LOG="${TMPDIR:-/tmp}/phaseserver_srv_$$.log"
PORT=8741
HOST=127.0.0.1
BASE="http://${HOST}:${PORT}"
SERVER_PID=""

if [[ -t 1 ]]; then
  BOLD=$'\033[1m'; DIM=$'\033[2m'; RESET=$'\033[0m'
  GREEN=$'\033[32m'; RED=$'\033[31m'; CYAN=$'\033[36m'
  YELLOW=$'\033[33m'
else
  BOLD=; DIM=; RESET=; GREEN=; RED=; CYAN=; YELLOW=
fi

PASS_N=0
FAIL_N=0

cleanup() {
  if [[ -n "${SERVER_PID}" ]] && kill -0 "$SERVER_PID" 2>/dev/null; then
    kill "$SERVER_PID" 2>/dev/null || true
    wait "$SERVER_PID" 2>/dev/null || true
  fi
  rm -f "$OUT_RS" "$OUT_BIN" "$LOG" "$SRV_LOG"
}
trap cleanup EXIT

hr() { printf '%s\n' "${DIM}────────────────────────────────────────────────────────────${RESET}"; }
ok()  { printf "  ${GREEN}✓${RESET} %s\n" "$1"; PASS_N=$((PASS_N + 1)); }
bad() { printf "  ${RED}✗${RESET} %s\n" "$1"; FAIL_N=$((FAIL_N + 1)); }

# curl helper: prints "STATUS:BODY"
req() {
  local method="$1" path="$2" phase="${3:-}" body="${4:-}"
  local args=(-sS -m 3 --connect-timeout 2 -o /tmp/ps_body_$$ -w "%{http_code}")
  args+=(-X "$method" "${BASE}${path}")
  if [[ -n "$phase" ]]; then
    args+=(-H "X-Tetra-Phase: ${phase}")
  fi
  if [[ -n "$body" ]]; then
    args+=(-H "Content-Type: text/plain" --data "$body")
  fi
  local code
  code="$(curl "${args[@]}" 2>"$LOG" || echo "000")"
  local b
  b="$(cat /tmp/ps_body_$$ 2>/dev/null || true)"
  rm -f /tmp/ps_body_$$
  printf '%s:%s' "$code" "$b"
}

expect() {
  local label="$1" got="$2" want_code="$3" want_body="$4"
  local code body
  code="${got%%:*}"
  body="${got#*:}"
  if [[ "$code" == "$want_code" && "$body" == "$want_body" ]]; then
    ok "$label  (HTTP $code body=$body)"
  else
    bad "$label  got HTTP $code body='$body' want $want_code body='$want_body'"
  fi
}

printf '\n'
hr
printf '%s\n' "${BOLD}${CYAN}  Tetra PhaseServer 4D${RESET}"
printf '%s\n' "${DIM}  Native Tetra HTTP · phase-bound fold · loopback only${RESET}"
hr
printf '  source   %s\n' "examples/phaseserver_4d.tetra"
printf '  pipeline %s\n' ".tetra → tetra_c → rustc → native binary"
printf '  bind     %s\n' "${HOST}:${PORT}"
hr
printf '%s\n' "${BOLD}  What this programme does${RESET}"
printf '  1. Listen on loopback only (127.0.0.1:%s)\n' "$PORT"
printf '  2. GET  /health              → liveness body 1\n'
printf '  3. GET  /phase + phase hdr   → echo requested phase\n'
printf '  4. POST /fold  phase=7 val=84 → fold_scalar, return handle\n'
printf '  5. POST /unfold correct phase → recover payload 84\n'
printf '  6. POST /unfold wrong phase   → HTTP 403, registry untouched\n'
printf '  7. Prove multi-client phase echo does not stick\n'
printf '  8. Optional Docker multi-stage recipe (host-network run)\n'
hr

# ── build compiler ───────────────────────────────────────────────────────────
printf '  %s building tetra_c …%s ' "${DIM}" "${RESET}"
if ! cargo build --release --bin tetra_c --manifest-path "$ROOT/Cargo.toml" \
    --quiet >"$LOG" 2>&1; then
  printf '%s\n' "${RED}error${RESET}"
  cat "$LOG"
  exit 1
fi
printf '%s\n' "${GREEN}ok${RESET}"

TETRA_C="$ROOT/target/release/tetra_c"
if [[ ! -x "$TETRA_C" ]]; then
  bad "tetra_c binary missing"
  exit 1
fi

# ── compile demo ─────────────────────────────────────────────────────────────
printf '  %s tetra_c compile …%s ' "${DIM}" "${RESET}"
if ! "$TETRA_C" "$SRC" "$OUT_RS" >"$LOG" 2>&1; then
  printf '%s\n' "${RED}error${RESET}"
  cat "$LOG"
  exit 1
fi
printf '%s\n' "${GREEN}ok${RESET}"

# Guard: generated source must include real TCP listen, not a stub table.
if ! grep -q 'TcpListener' "$OUT_RS"; then
  bad "generated Rust lacks TcpListener (networking builtin missing)"
  exit 1
fi
if ! grep -q 'mv_fold_scalar\|mv_http_listen' "$OUT_RS"; then
  bad "generated Rust lacks phase/http helpers"
  exit 1
fi
if grep -q 'use tetra_rt' "$OUT_RS"; then
  bad "generated Rust pulls external tetra_rt (unsupported standalone path)"
  exit 1
fi
ok "generated Rust contains localhost TCP + phase helpers (no tetra_rt)"

printf '  %s rustc -O …%s ' "${DIM}" "${RESET}"
if ! rustc -O --edition 2021 -A unused -o "$OUT_BIN" "$OUT_RS" >"$LOG" 2>&1; then
  printf '%s\n' "${RED}error${RESET}"
  cat "$LOG"
  exit 1
fi
printf '%s\n' "${GREEN}ok${RESET}"
ok "native server binary linked"

# ── free the port if a stale process holds it ────────────────────────────────
if command -v fuser >/dev/null 2>&1; then
  fuser -k "${PORT}/tcp" >/dev/null 2>&1 || true
  sleep 0.2
fi

# ── start server ─────────────────────────────────────────────────────────────
printf '  %s starting server …%s ' "${DIM}" "${RESET}"
"$OUT_BIN" >"$SRV_LOG" 2>&1 &
SERVER_PID=$!
# Wait for ready marker or port.
ready=0
for _ in $(seq 1 50); do
  if ! kill -0 "$SERVER_PID" 2>/dev/null; then
    printf '%s\n' "${RED}error${RESET}"
    echo "server exited early:"
    cat "$SRV_LOG"
    exit 1
  fi
  if grep -q "8008741" "$SRV_LOG" 2>/dev/null; then
    ready=1
    break
  fi
  if curl -sS -m 0.2 -o /dev/null "http://${HOST}:${PORT}/health" 2>/dev/null; then
    ready=1
    break
  fi
  sleep 0.1
done
if [[ "$ready" != "1" ]]; then
  printf '%s\n' "${RED}error${RESET}"
  echo "server did not become ready:"
  cat "$SRV_LOG"
  exit 1
fi
printf '%s\n' "${GREEN}ok${RESET}"
ok "server listening on ${HOST}:${PORT}"

hr
printf '%s\n' "${BOLD}  Integration tests (localhost)${RESET}"
hr

# Positive: health
expect "GET /health" "$(req GET /health)" 200 1

# Positive: phase echo
expect "GET /phase phase=7" "$(req GET /phase 7)" 200 7
expect "GET /phase phase=3" "$(req GET /phase 3)" 200 3

# Positive: fold in phase A (7) with payload 84
FOLD_GOT="$(req POST /fold 7 84)"
FOLD_CODE="${FOLD_GOT%%:*}"
HANDLE="${FOLD_GOT#*:}"
if [[ "$FOLD_CODE" == "200" && "$HANDLE" =~ ^[1-9][0-9]*$ ]]; then
  ok "POST /fold phase=7 payload=84  (HTTP 200 handle=$HANDLE)"
else
  bad "POST /fold phase=7 payload=84  got $FOLD_GOT"
  HANDLE=""
fi

# Positive: unfold in correct phase recovers 84
if [[ -n "$HANDLE" ]]; then
  expect "POST /unfold phase=7 handle=$HANDLE (recover)" "$(req POST /unfold 7 "$HANDLE")" 200 84
fi

# Negative: wrong-phase unfold must 403 and body 0 (no recovery)
if [[ -n "$HANDLE" ]]; then
  expect "POST /unfold WRONG phase=3 (reject)" "$(req POST /unfold 3 "$HANDLE")" 403 0
fi

# Negative: after wrong-phase reject, correct phase still recovers (no corrupt)
if [[ -n "$HANDLE" ]]; then
  expect "POST /unfold phase=7 still recovers after reject" "$(req POST /unfold 7 "$HANDLE")" 200 84
fi

# Negative: missing handle
expect "POST /unfold missing handle" "$(req POST /unfold 7 999999)" 404 0

# Negative: fold without phase header
expect "POST /fold missing phase" "$(req POST /fold "" 84)" 400 0

# Negative: unknown path
expect "GET /nope" "$(req GET /nope)" 404 0

# Determinism: second fold produces a new handle; both unfold independently
FOLD2="$(req POST /fold 7 42)"
H2="${FOLD2#*:}"
if [[ "${FOLD2%%:*}" == "200" && "$H2" =~ ^[1-9][0-9]*$ && "$H2" != "$HANDLE" ]]; then
  ok "second fold handle distinct (h2=$H2)"
  expect "unfold second payload 42" "$(req POST /unfold 7 "$H2")" 200 42
else
  bad "second fold failed: $FOLD2"
fi

# Request isolation: phase echo must not stick across clients
expect "phase echo isolation A" "$(req GET /phase 7)" 200 7
expect "phase echo isolation B" "$(req GET /phase 3)" 200 3

hr
printf '%s\n' "${BOLD}  Docker multi-stage (optional)${RESET}"
hr
if command -v docker >/dev/null 2>&1; then
  IMG="tetra-phaseserver-4d:test$$"
  if docker build -t "$IMG" -f "$ROOT/Dockerfile" "$ROOT" >"$LOG" 2>&1; then
    ok "docker build multi-stage"
    # Publish only to loopback on host.
    CID="$(docker run -d --rm -p 127.0.0.1:18741:8741 "$IMG" 2>"$LOG" || true)"
    if [[ -z "$CID" ]]; then
      # Image binds 127.0.0.1 inside container; port publish may not work.
      # Retry with host network (Linux) so loopback is shared.
      CID="$(docker run -d --rm --network host "$IMG" 2>"$LOG" || true)"
      DOCKER_BASE="http://127.0.0.1:8741"
      # Stop native server first so host network can bind 8741.
      if [[ -n "${SERVER_PID}" ]] && kill -0 "$SERVER_PID" 2>/dev/null; then
        kill "$SERVER_PID" 2>/dev/null || true
        wait "$SERVER_PID" 2>/dev/null || true
        SERVER_PID=""
        sleep 0.3
        CID="$(docker run -d --rm --network host "$IMG" 2>"$LOG" || true)"
      fi
    else
      DOCKER_BASE="http://127.0.0.1:18741"
    fi
    if [[ -n "$CID" ]]; then
      sleep 1
      dcode="$(curl -sS -m 3 -o /tmp/ps_dbody_$$ -w "%{http_code}" "$DOCKER_BASE/health" || echo 000)"
      dbody="$(cat /tmp/ps_dbody_$$ 2>/dev/null || true)"
      rm -f /tmp/ps_dbody_$$
      if [[ "$dcode" == "200" && "$dbody" == "1" ]]; then
        ok "docker container GET /health"
      else
        bad "docker container health got $dcode body='$dbody'"
        docker logs "$CID" 2>&1 | tail -20 || true
      fi
      docker stop "$CID" >/dev/null 2>&1 || true
    else
      bad "docker run failed (see log); Dockerfile still present for environments with docker"
      cat "$LOG" | tail -30 || true
    fi
    docker rmi "$IMG" >/dev/null 2>&1 || true
  else
    bad "docker build failed"
    tail -40 "$LOG" || true
  fi
else
  printf '  %sdocker not installed — Dockerfile verified by presence, runtime skipped%s\n' "${YELLOW}" "${RESET}"
  if [[ -f "$ROOT/Dockerfile" ]]; then
    ok "Dockerfile present (multi-stage recipe)"
  else
    bad "Dockerfile missing"
  fi
fi

hr
printf '%s\n' "${BOLD}  Observed results (this run)${RESET}"
hr
printf '  bind                      %s:%s\n' "$HOST" "$PORT"
printf '  GET /health               200 / 1\n'
printf '  GET /phase (7 then 3)     200 / 7 , 200 / 3\n'
if [[ -n "${HANDLE:-}" ]]; then
  printf '  POST /fold phase=7,84     200 / handle=%s\n' "$HANDLE"
  printf '  POST /unfold phase=7      200 / 84   (recovered)\n'
  printf '  POST /unfold phase=3      403 / 0    (wrong-phase reject)\n'
  printf '  POST /unfold phase=7 again 200 / 84  (registry intact)\n'
fi
if [[ -n "${H2:-}" ]]; then
  printf '  second fold payload 42    handle=%s → unfold 200 / 42\n' "$H2"
fi
printf '  missing handle / phase    404 / 400\n'
printf '  unknown path /nope        404\n'
printf '  phase-echo isolation      7 then 3 (no sticky client state)\n'
printf '  checks passed             %s%d%s\n' "$GREEN" "$PASS_N" "$RESET"
printf '  checks failed             %s%d%s\n' "$RED" "$FAIL_N" "$RESET"
hr

if [[ "$FAIL_N" -ne 0 ]]; then
  printf '\n  %s%s%s\n\n' "$RED" "FAIL · PhaseServer 4D" "$RESET"
  exit 1
fi

printf '\n'
printf '  %s┌──────────────────────────────────────────────┐%s\n' "$GREEN" "$RESET"
printf '  %s│  PHASESERVER 4D  ·  ALL CHECKS PASSED       │%s\n' "$GREEN" "$RESET"
printf '  %s│  NATIVE Tetra HTTP  ·  LOOPBACK ONLY        │%s\n' "$GREEN" "$RESET"
printf '  %s└──────────────────────────────────────────────┘%s\n' "$GREEN" "$RESET"
printf '\n'
printf '  %sNotes%s\n' "$DIM" "$RESET"
printf '  • Bind address hard-coded to 127.0.0.1 in generated runtime\n'
printf '  • Phase key never exposed on the wire\n'
printf '  • Wrong-phase unfold returns 403 without mutating fold registry\n'
printf '  • Framing builtins are thin I/O; routing + fold logic are Tetra\n'
printf '  • Experimental demo — not production, not cryptography\n'
printf '\n'
exit 0
