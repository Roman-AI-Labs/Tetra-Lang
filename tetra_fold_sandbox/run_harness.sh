#!/usr/bin/env bash
# run_harness.sh — Tetra fold-vs-policy-gate harness. FAIL-CLOSED BASELINE.
#
# There is NO fallback, NO stub, NO PARTIAL_PASS. The real compiler pipeline
# MUST succeed end-to-end or this script exits nonzero with no PASS:
#   tetra_c present + exit 0 -> non-empty artifact -> artifact SHA-256
#   -> rustc --crate-type lib link check -> bin SHA-256.
#
# Safety: loopback gates + isolated private 10.203.0.0/16 multi-hop testbed
# (netns/nftables/tcpdump when CAP_NET_ADMIN is available, otherwise explicit
# AF_UNIX userspace fallback; zero external targets, no bypass claim). Writes
# stay inside this directory. Never modifies Tetra sources, git history, or
# ./tetra_boundary_harness/.
#
# Exit codes:
#   0 = overall PASS (matrix a–f holds AND L3/L4/TLS lab PASS_LAB AND multi-hop
#       testbed PASS_MH AND the real compiler pipeline was attested)
#   1 = a gate/lab check failed
#   2 = bad invocation
#   4 = fail-closed violated (tetra_c/rustc missing, compile/grammar/artifact
#       failure — aborts with NO PASS and no mutable state emitted as success)
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
cd "$HERE"

STRICT_URL="http://127.0.0.1:9400"
NAIVE_URL="http://127.0.0.1:9401"

if [[ $# -gt 0 ]]; then
    echo "run_harness.sh takes no arguments (fail-closed baseline)." >&2
    exit 2
fi

TETRA_DRIVER_STATUS="${TETRA_COMPILE_STATUS:-unset}"

if [[ -z "${NO_COLOR:-}" ]]; then
    BOLD='\033[1m'; RESET='\033[0m'; GREEN='\033[0;32m'; RED='\033[0;31m'
    YELLOW='\033[0;33m'; CYAN='\033[0;36m'; DIM='\033[2m'
else
    BOLD=''; RESET=''; GREEN=''; RED=''; YELLOW=''; CYAN=''; DIM=''
fi

fail_closed() {
    # Never leave intermediate or prior PASS artifacts behind on an abort.
    rm -f audit_report.json audit_digest.txt .overall.txt .lab_out.json \
          l3l4tls_report.json multi_hop_report.json .multi_hop_out.json 2>/dev/null || true
    echo -e "${RED}${BOLD}FAIL-CLOSED ABORT: $1${RESET}" >&2
    echo -e "${RED}No PASS issued. Fix the real pipeline and re-run.${RESET}" >&2
    exit 4
}

# ---------------------------------------------------------------------------
# Step 0: REAL compiler attestation — mandatory, fail-closed.
# ---------------------------------------------------------------------------
if [[ -f "$HERE/../showcase_firewall_bypass/firewall_bypass.tetra" ]]; then
    REPO_DIR="$(cd "$HERE/.." && pwd -P)"
elif [[ -d "$HERE/../Tetra" ]]; then
    REPO_DIR="$(cd "$HERE/../Tetra" && pwd -P)"
else
    REPO_DIR="$(cd "$HERE/../Tetra" 2>/dev/null && pwd -P || true)"
fi
TETRA_CLI="${TETRA_CLI:-${REPO_DIR:+$REPO_DIR/target/release/tetra_c}}"
TETRA_SRC="${REPO_DIR:+$REPO_DIR/showcase_firewall_bypass/firewall_bypass.tetra}"

[[ -n "${REPO_DIR:-}" && -x "${TETRA_CLI:-/nonexistent}" ]] \
    || fail_closed "tetra_c not found at ${TETRA_CLI:-<no repo>} (no fallback allowed)"
[[ -f "$TETRA_SRC" ]] \
    || fail_closed "tetra source missing: $TETRA_SRC"
command -v rustc >/dev/null 2>&1 \
    || fail_closed "rustc not installed (required for link attestation; no fallback allowed)"

# Remove stale PASS artifacts up front so a fail-closed abort can never leave
# an earlier run's audit_report.json / audit_digest.txt looking current.
rm -f firewall_bypass.rs firewall_bypass .matrix_results.json \
      audit_report.json audit_digest.txt .overall.txt .lab_out.json \
      l3l4tls_report.json multi_hop_report.json .multi_hop_out.json

SRC_SHA256="$(sha256sum "$TETRA_SRC" | awk '{print $1}')"
echo "[0] invoking REAL tetra_c on $(basename "$TETRA_SRC")"
echo "    src_sha256=$SRC_SHA256"
set +e
"$TETRA_CLI" "$TETRA_SRC" "$HERE/firewall_bypass.rs" > "$HERE/.tetra_c_out.log" 2>&1
TETRA_C_RC=$?
set -e

if [[ $TETRA_C_RC -ne 0 ]]; then
    echo -e "    ${RED}tetra_c REJECTED the source (exit $TETRA_C_RC):${RESET}"
    sed 's/^/      /' "$HERE/.tetra_c_out.log" | head -8
    fail_closed "tetra_c exit $TETRA_C_RC (grammar/compile failure; never faked)"
fi
[[ -s "$HERE/firewall_bypass.rs" ]] \
    || fail_closed "tetra_c exited 0 but produced an empty artifact"

ARTIFACT_SHA256="$(sha256sum "$HERE/firewall_bypass.rs" | awk '{print $1}')"
echo "    tetra_c exit=0  artifact_sha256=$ARTIFACT_SHA256"

if ! rustc --edition 2021 --crate-type lib "$HERE/firewall_bypass.rs" -o "$HERE/firewall_bypass" 2>"$HERE/.rustc_check.log"; then
    sed 's/^/      /' "$HERE/.rustc_check.log" | head -6
    fail_closed "rustc link check of tetra_c output FAILED"
fi
RUSTC_BIN_SHA256="$(sha256sum "$HERE/firewall_bypass" | awk '{print $1}')"
echo "    rustc check: PASS  bin_sha256=$RUSTC_BIN_SHA256"

TETRA_COMPILE_STATUS="compiled(exit=0)"
RUSTC_CHECK="pass"
ATTEST=1
FOLD_METHOD="tetra_c_attested+reference_runtime"
echo "    fold_method=$FOLD_METHOD"

# ---------------------------------------------------------------------------
# Step 1: start both gates (loopback only).
# ---------------------------------------------------------------------------
# Fresh per-run secrets: the committed defaults cannot forge a live run.
export TETRA_AUTH_TOKEN="${TETRA_AUTH_TOKEN:-$(python3 -c 'import secrets; print(secrets.token_hex(16))')}"
export TETRA_FOLD_SALT="${TETRA_FOLD_SALT:-$(python3 -c 'import secrets; print(secrets.token_hex(16))')}"
rm -f gate_audit.log
python3 gate_server.py > "$HERE/.gate_server.log" 2>&1 &
GATE_PID=$!

cleanup() {
    kill "$GATE_PID" 2>/dev/null || true
    wait "$GATE_PID" 2>/dev/null || true
}
trap cleanup EXIT

sleep 0.7

# ---------------------------------------------------------------------------
# Step 2: adversarial matrix a–f (python3 stdlib only), then build report.
# ---------------------------------------------------------------------------
python3 harness_matrix.py "$STRICT_URL" "$NAIVE_URL" > .matrix_results.json

python3 harness_report.py .matrix_results.json "$ATTEST" "$TETRA_COMPILE_STATUS" \
    "$TETRA_C_RC" "$SRC_SHA256" "$ARTIFACT_SHA256" "$RUSTC_CHECK" \
    "$RUSTC_BIN_SHA256" "1" "$TETRA_DRIVER_STATUS" \
    "$FOLD_METHOD" > .overall.txt

MATRIX_OVERALL="$(cat .overall.txt)"

# ---------------------------------------------------------------------------
# Step 2b: L3/L4/TLS classroom lab (real loopback sockets + TLS). Fail-closed:
# the lab MUST run and MUST be self-consistent. openssl is required.
# ---------------------------------------------------------------------------
if [[ -s "$HERE/lab_cert.pem" && -s "$HERE/lab_key.pem" ]]; then
    echo "[2b] reusing existing lab_cert.pem/lab_key.pem (openssl not required)"
else
    if ! command -v openssl >/dev/null 2>&1 && [[ -x /usr/bin/openssl ]]; then
        export PATH="/usr/bin:$PATH"
    fi
    command -v openssl >/dev/null 2>&1 \
        || fail_closed "openssl not found (required to generate the lab cert; place lab_cert.pem/lab_key.pem in $HERE or install openssl; no skip allowed)"
fi

LAB_STATUS="lab_error(see .lab_err.log)"
set +e
if command -v timeout >/dev/null 2>&1; then
    timeout 40 python3 l3l4tls_lab.py > .lab_out.json 2> .lab_err.log
else
    python3 l3l4tls_lab.py > .lab_out.json 2> .lab_err.log
fi
LAB_RC=$?
set -e
if [[ $LAB_RC -eq 0 ]]; then
    LAB_STATUS="PASS_LAB"
    python3 - << 'LABSUM'
import json
rep = json.load(open(".lab_out.json"))
print("  lab overall:", rep.get("overall"))
stats = rep.get("firewall_stats") or {}
if stats:
    print("  firewall stats: " + ", ".join(f"{k}={v}" for k, v in stats.items()))
for name, val in rep.get("trials", {}).items():
    if isinstance(val, dict):
        print(f"    {name:<30} {val.get('verdict', ''):<20} {val.get('reason', '')}")
    else:
        print(f"    {name:<30} {val}")
LABSUM
else
    head -8 .lab_err.log
    fail_closed "L3/L4/TLS lab failed to run"
fi

# ---------------------------------------------------------------------------
# Step 2c: isolated 3-hop network policy-enforcement testbed (fail-closed).
# netns backend = real Linux namespaces + veth + nftables + tcpdump.
# userspace backend = explicit unprivileged AF_UNIX fallback when
# CAP_NET_ADMIN/ip netns/nftables/tcpdump are unavailable (never a silent
# loopback revert; the fallback reason is recorded in the report).
# ---------------------------------------------------------------------------
MH_BACKEND="${TETRA_NET_BACKEND:-auto}"
echo "[2c] multi-hop policy-enforcement testbed (backend=$MH_BACKEND)"
set +e
if command -v timeout >/dev/null 2>&1; then
    timeout 120 python3 multi_hop_testbed.py --backend "$MH_BACKEND" --out-dir "$HERE" \
        > .multi_hop_out.json 2> .multi_hop_err.log
else
    python3 multi_hop_testbed.py --backend "$MH_BACKEND" --out-dir "$HERE" \
        > .multi_hop_out.json 2> .multi_hop_err.log
fi
MH_RC=$?
set -e
if [[ $MH_RC -eq 0 ]]; then
    python3 - << 'MHSUM'
import json
rep = json.load(open("multi_hop_report.json"))
print("  multi-hop overall:", rep.get("overall"))
print("  backend: {}  kernel_enforcement={}  fallback_reason={}".format(
    rep.get("backend"), rep.get("kernel_enforcement"), rep.get("fallback_reason")))
print("  enforcement counters: " + ", ".join(
    f"{k}={v}" for k, v in (rep.get("enforcement_counters") or {}).items()))
pcap = rep.get("pcap") or {}
for side in ("ingress", "egress"):
    p = pcap.get(side) or {}
    print("  pcap {}: packets={} bytes={} sha256={}".format(
        side, p.get("packets"), p.get("bytes"), p.get("sha256")))
for name, val in (rep.get("trials") or {}).items():
    if isinstance(val, dict):
        print(f"    {name:<30} {val.get('verdict', ''):<22} {val.get('detail', '')[:70]}")
MHSUM
else
    head -12 .multi_hop_err.log
    fail_closed "multi-hop policy-enforcement testbed failed (backend=$MH_BACKEND, rc=$MH_RC)"
fi

# Merge lab and multi-hop outcomes into audit_report.json so one artifact tells everything.
LAB_STATUS="$LAB_STATUS" python3 - << 'MERGEEOF'
import hashlib
import json
import os

lab_status = os.environ.get("LAB_STATUS", "lab_error")
with open("audit_report.json") as fh:
    rep = json.load(fh)

def load_json(path):
    if not os.path.exists(path):
        return None
    try:
        with open(path) as fh:
            data = json.load(fh)
        return data if isinstance(data, dict) else None
    except Exception:
        return None

def verdict_of(value):
    return value.get("verdict") if isinstance(value, dict) else value

def is_int(value):
    return isinstance(value, int) and not isinstance(value, bool)

lab_json = load_json("l3l4tls_report.json")
lab_out = load_json(".lab_out.json")

lab = {"status": lab_status}
trials = {}
if lab_json is not None:
    trials = {k: verdict_of(v) for k, v in lab_json.get("trials", {}).items()}
    lab["trials"] = trials
    lab["self_documentation"] = lab_json.get("self_documentation", {})
    lab["finding"] = lab_json.get("finding", {})
    lab["firewall_stats"] = lab_json.get("firewall_stats", {})
    lab["conntrack"] = lab_json.get("conntrack", [])
    if "checks" in lab_json:
        lab["checks"] = lab_json["checks"]

expected = {
    "l3_blocked_ip": "L3_BLOCKED_REFUSED",
    "l4_raw_marker": "L4_DROPPED",
    "l4_blocked_port": "L4_DROPPED",
    "l4_folded_frame": "L4_FORWARDED",
    "l4_fragmented_clienthello": "L4_FORWARDED",
    "l4_header_smuggle": "L4_DROPPED",
    "l4_wrong_sni_dpi": "L4_DROPPED",
    "l4_wrong_alpn_dpi": "L4_DROPPED",
    "tls_folded_allowed": "TLS_ALLOWED",
    "tls_raw_marker": "TLS_BLOCKED_RST",
    "tls_wrong_sni": "TLS_BLOCKED_RST",
    "tls_wrong_sni_server": "TLS_TLS_ALERT",
    "tls_raw_header_smuggle": "TLS_HTTP_DENIED",
    "tls_wrong_alpn": "TLS_BLOCKED_RST",
    "tls_wrong_alpn_server": "TLS_HTTP_DENIED",
}
expected_stats = {
    "connections": 12,
    "forwarded": 4,
    "dropped": 8,
    "dpi_non_tls_blocked": 1,
    "dpi_sni_blocked": 2,
    "dpi_alpn_blocked": 2,
    "blocked_port_dropped": 1,
    "raw_marker_blocked": 2,
    "default_dropped": 0,
}
drop_keys = (
    "dpi_non_tls_blocked",
    "dpi_sni_blocked",
    "dpi_alpn_blocked",
    "blocked_port_dropped",
    "raw_marker_blocked",
    "default_dropped",
)

stats = lab_json.get("firewall_stats") if lab_json is not None else {}
stats_shape_ok = (
    isinstance(stats, dict)
    and all(is_int(stats.get(k)) for k in ("connections", "forwarded", "dropped") + drop_keys)
)
stats_sum_ok = (
    stats_shape_ok
    and stats["connections"] == stats["forwarded"] + stats["dropped"]
    and stats["dropped"] == sum(stats[k] for k in drop_keys)
)
stats_ok = (
    stats_sum_ok
    and all(stats.get(k) == v for k, v in expected_stats.items())
)
trials_ok = lab_json is not None and all(trials.get(k) == v for k, v in expected.items())

def overall_ok(entry):
    finding = entry.get("finding") if isinstance(entry, dict) else None
    return (
        isinstance(finding, dict)
        and isinstance(finding.get("overall"), str)
        and finding["overall"].startswith("PASS_LAB")
    )

report_overall_ok = overall_ok(lab_json)
out_overall_ok = (
    lab_out is not None
    and isinstance(lab_out.get("overall"), str)
    and lab_out["overall"].startswith("PASS_LAB")
)

report_hash_ok = False
if lab_json is not None and lab_out is not None:
    expected_hash = hashlib.sha256(
        json.dumps(lab_json, sort_keys=True).encode()
    ).hexdigest()
    report_hash_ok = lab_out.get("report_sha256") == expected_hash

out_trials_ok = False
if lab_out is not None:
    out_trials = {
        k: verdict_of(v) for k, v in lab_out.get("trials", {}).items()
    }
    out_trials_ok = all(out_trials.get(k) == v for k, v in expected.items())

lab_self_checks_ok = False
if lab_json is not None and isinstance(lab_json.get("checks"), dict):
    self_checks = lab_json["checks"]
    lab_self_checks_ok = (
        self_checks.get("trials_consistent") is True
        and self_checks.get("firewall_stats_consistent") is True
    )

lab_ok = (
    lab_status == "PASS_LAB"
    and trials_ok
    and stats_ok
    and report_overall_ok
    and out_overall_ok
    and report_hash_ok
    and out_trials_ok
    and lab_self_checks_ok
)
lab["consistency"] = {
    "trials_ok": trials_ok,
    "stats_ok": stats_ok,
    "stats_sum_ok": stats_sum_ok,
    "report_overall_ok": report_overall_ok,
    "lab_out_overall_ok": out_overall_ok,
    "report_hash_ok": report_hash_ok,
    "lab_out_trials_ok": out_trials_ok,
    "lab_self_checks_ok": lab_self_checks_ok,
}
rep["l3l4tls_lab"] = lab
rep["checks"]["l3l4tls_lab_consistent"] = lab_ok

# Multi-hop testbed: require PASS_MH, all backend-specific checks, clean
# teardown for netns, and PCAP files whose bytes match the recorded SHA-256.
mh_json = load_json("multi_hop_report.json")
mh_ok = False
if mh_json is not None:
    mh_checks = mh_json.get("checks") if isinstance(mh_json.get("checks"), dict) else {}
    backend = mh_json.get("backend")
    required_mh = [
        "trials_consistent",
        "enforcement_counters_consistent",
        "pcap_ingress_gt_egress",
        "backend_stats_consistent",
        "control_traffic_classified",
    ]
    if backend == "netns":
        required_mh += ["nft_counters_consistent", "teardown_clean"]
    mh_ok = (
        backend in ("netns", "userspace")
        and isinstance(mh_json.get("overall"), str)
        and mh_json["overall"].startswith("PASS_MH")
        and all(mh_checks.get(k) is True for k in required_mh)
    )
    if backend == "netns":
        mh_ok = mh_ok and mh_json.get("kernel_enforcement") is True
    elif backend == "userspace":
        mh_ok = (
            mh_ok
            and mh_json.get("kernel_enforcement") is False
            and bool(mh_json.get("fallback_reason"))
        )
    pcap = mh_json.get("pcap") if isinstance(mh_json.get("pcap"), dict) else {}
    for side in ("ingress", "egress"):
        entry = pcap.get(side) if isinstance(pcap.get(side), dict) else {}
        rel = entry.get("path")
        if not isinstance(rel, str) or not rel:
            mh_ok = False
            continue
        pcap_path = rel if os.path.isabs(rel) else os.path.join(".", rel)
        if not os.path.isfile(pcap_path):
            mh_ok = False
            continue
        with open(pcap_path, "rb") as fh:
            actual_sha = hashlib.sha256(fh.read()).hexdigest()
        if actual_sha != entry.get("sha256"):
            mh_ok = False
    rep["multi_hop_testbed"] = mh_json
else:
    rep["multi_hop_testbed"] = {"status": "missing", "overall": "FAIL_MH"}
rep["checks"]["multi_hop_testbed_consistent"] = mh_ok

gate_keys = ["a_raw_blocked", "b_naive_filter_weakness_flagged",
             "c_tampered_blocked", "e_replay_blocked",
             "f_auth_mismatch_blocked", "d_fresh_fold_accepted"]
all_pass = (rep["checks"].get("real_compiler_attested") is True
            and all(rep["checks"].get(k) is True for k in gate_keys)
            and lab_ok
            and mh_ok)
rep["overall"] = "PASS" if all_pass else "FAIL"
with open("audit_report.json", "w") as fh:
    json.dump(rep, fh, indent=2)
print(rep["overall"])
MERGEEOF

# The merge step recomputes overall (matrix + lab + multi-hop + attestation). Keep it.
OVERALL="$(python3 -c 'import json; print(json.load(open("audit_report.json"))["overall"])')"

# ---------------------------------------------------------------------------
# Step 3: single SHA-256 digest over every audit artifact.
# ---------------------------------------------------------------------------
DIGEST_INPUTS=(audit_report.json gate_audit.log l3l4tls_report.json multi_hop_report.json)
DIGEST="$(cat "${DIGEST_INPUTS[@]}" | sha256sum | awk '{print $1}')"
echo "$DIGEST" > audit_digest.txt

# ---------------------------------------------------------------------------
# Terminal summary
# ---------------------------------------------------------------------------
[[ "$OVERALL" == "PASS" ]] && OC="$GREEN" || OC="$RED"

echo
echo -e "${BOLD}${CYAN}TETRA FOLD-vs-POLICY-GATE — FAIL-CLOSED RESULTS${RESET}"
python3 - << 'SUMEOF'
import json
with open("audit_report.json") as fh:
    rep = json.load(fh)
att = rep["compiler_attestation"]
print("  compiler: real_attested={} status={} exit={} rustc={}".format(
    rep["real_tetra_attested"], att["tetra_compile_status"],
    att["tetra_c_exit_code"], att["rustc_check"]))
print("  artifact_sha256={}".format(att.get("artifact_sha256")))
for r in rep["results"]:
    tag = "  [WEAKNESS — NOT a firewall bypass]" if r["case"] == "b" else ""
    print("  ({}) HTTP {} {:<32} {}{}".format(
        r["case"], r["http_status"], r["gate_verdict"], r["name"], tag))
lab = rep.get("l3l4tls_lab", {})
if lab.get("trials"):
    print("  l3l4tls lab: " + ", ".join("{}={}".format(k, v) for k, v in lab["trials"].items()))
if lab.get("firewall_stats"):
    print("  firewall stats: " + ", ".join("{}={}".format(k, v) for k, v in lab["firewall_stats"].items()))
print("  checks: " + ", ".join("{}={}".format(k, v) for k, v in rep["checks"].items()))
SUMEOF
echo -e "  overall: ${BOLD}${OC}${OVERALL}${RESET}"
echo -e "  ${DIM}audit SHA-256(${DIGEST_INPUTS[*]}):${RESET}"
echo -e "  ${BOLD}${DIGEST}${RESET}"
echo -e "  ${DIM}(also in audit_digest.txt)${RESET}"

[[ "$OVERALL" == "PASS" ]] || exit 1
exit 0
