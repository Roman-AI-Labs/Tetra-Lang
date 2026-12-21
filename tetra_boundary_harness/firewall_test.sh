#!/usr/bin/env bash
set -euo pipefail

rm -f wire_audit.log
python3 phase_b_observer.py >/tmp/phase_b.log 2>&1 &
PID_B=$!
python3 proxy_inspector.py >/tmp/proxy.log 2>&1 &
PID_P=$!

cleanup() {
  kill "$PID_P" "$PID_B" 2>/dev/null || true
  wait "$PID_P" "$PID_B" 2>/dev/null || true
}
trap cleanup EXIT

sleep 0.5
OUT_FOLDED=$(python3 -c 'import urllib.request, json; req=urllib.request.Request("http://127.0.0.1:9100", data=json.dumps({"handle":888849,"phase":"A","observed_noise":4141007}).encode(), headers={"Content-Type":"application/json"}); r=urllib.request.urlopen(req); print(r.status, r.read().decode())')
echo "Folded: $OUT_FOLDED"

set +e
OUT_CTRL=$(python3 -c 'import urllib.request, json; req=urllib.request.Request("http://127.0.0.1:9100", data=json.dumps({"payload":"84"}).encode(), headers={"Content-Type":"application/json"}); urllib.request.urlopen(req)' 2>&1)
RC_CTRL=$?
set -e
echo "Control (rc=$RC_CTRL): $OUT_CTRL"

echo "=== wire_audit.log ==="
cat wire_audit.log 2>/dev/null || echo "(empty)"

if [[ "$OUT_FOLDED" == *"200"* && "$OUT_CTRL" == *"403"* ]]; then
  echo "PASS"
else
  echo "FAIL"
  exit 1
fi
