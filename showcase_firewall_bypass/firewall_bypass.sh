#!/usr/bin/env bash
# firewall_bypass.sh — MASTER RUNNER for the Tetra "fold past a policy gate"
# showcase. This is the single entry point: run it and everything else
# (sandbox bootstrap/repair, REAL tetra_c attestation, both policy gates, the
# 6-case adversarial matrix, L3/L4/TLS lab, audit report + digest) happens
# automatically.
#
# FAIL-CLOSED BASELINE: there is no tolerant/fallback mode and no PARTIAL_PASS.
# If the real tetra_c pipeline, rustc check, openssl, the L3/L4/TLS lab, or any
# gate/lab check fails anywhere in the chain, this script exits nonzero and NO
# PASS is issued.
#
# Safety: local/isolated lab only (loopback gates + private 10.203.0.0/16
# multi-hop subnets in the netns backend; AF_UNIX fallback when unprivileged).
# Zero external targets, no external sockets, no firewall-bypass claim. This
# script never modifies Tetra sources, git history, or
# ./tetra_boundary_harness/; all artifacts land in ../tetra_fold_sandbox/.
#
# Usage:
#   ./firewall_bypass.sh    # full fail-closed run (no arguments accepted)
#
# Environment:
#   TETRA_NET_BACKEND=auto|netns|userspace   (default: auto)
#     auto      uses real netns+nftables+tcpdump when CAP_NET_ADMIN is present;
#               otherwise uses the explicit isolated AF_UNIX userspace fallback
#     netns     fail-closed (exit 4) unless real kernel enforcement is available
#     userspace force the unprivileged AF_UNIX 3-hop fallback
#
# The run includes, in order: sandbox verification -> real tetra_c precheck ->
# schema-gate matrix (a-f) -> L3/L4/TLS classroom lab (real loopback sockets
# + TLS via l3l4tls_lab.py) -> isolated 3-hop multi-hop policy testbed
# (netns/nftables/tcpdump or explicit userspace AF_UNIX fallback) -> unified
# audit digest over all artifacts.
#
# Exit codes: 0 = overall PASS (full chain attested), 1 = gate/lab FAIL,
#             2 = bad args / missing sandbox pieces, 4 = fail-closed violation
#             (tetra_c/rustc/openssl missing or compile/link failure).
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
REPO_DIR="$(cd "$SCRIPT_DIR/.." && pwd -P)"
if [[ -n "${SANDBOX_DIR:-}" ]]; then
    SANDBOX_DIR="$(cd "$SANDBOX_DIR" && pwd -P)"
elif [[ -f "$REPO_DIR/../tetra_fold_sandbox/gate_server.py" ]]; then
    SANDBOX_DIR="$(cd "$REPO_DIR/../tetra_fold_sandbox" && pwd -P)"
elif [[ -f "$REPO_DIR/tetra_fold_sandbox/gate_server.py" ]]; then
    SANDBOX_DIR="$(cd "$REPO_DIR/tetra_fold_sandbox" && pwd -P)"
elif [[ -d "$REPO_DIR/../tetra_fold_sandbox" ]]; then
    SANDBOX_DIR="$(cd "$REPO_DIR/../tetra_fold_sandbox" && pwd -P)"
elif [[ -d "$REPO_DIR/tetra_fold_sandbox" ]]; then
    SANDBOX_DIR="$(cd "$REPO_DIR/tetra_fold_sandbox" && pwd -P)"
else
    SANDBOX_DIR="$REPO_DIR/../tetra_fold_sandbox"
fi
TETRA_CLI="${TETRA_CLI:-$REPO_DIR/target/release/tetra_c}"
if [[ ! -x "$TETRA_CLI" ]]; then
    for cand in "${HOME:-}/tetra-build3/target/release/tetra_c" \
                "/root/tetra-build3/target/release/tetra_c" \
                "${HOME:-}/tetra-build2/target/release/tetra_c" \
                "/data/data/com.termux/files/home/tetra-build2/target/release/tetra_c"; do
        if [[ -n "$cand" && -x "$cand" ]]; then
            TETRA_CLI="$cand"
            break
        fi
    done
fi
export TETRA_CLI
TETRA_SRC="$SCRIPT_DIR/firewall_bypass.tetra"

EXTRA_ARGS=("$@")

# Fail-closed baseline: no arguments are accepted or forwarded.
if [[ ${#EXTRA_ARGS[@]} -gt 0 ]]; then
    echo "firewall_bypass.sh takes no arguments (got: ${EXTRA_ARGS[*]})." >&2
    echo "This baseline is fail-closed — there is no fallback/tolerant mode." >&2
    exit 2
fi

if [[ -z "${NO_COLOR:-}" ]]; then
    BOLD='\033[1m'; RESET='\033[0m'; CYAN='\033[0;36m'; GREEN='\033[0;32m'
    YELLOW='\033[0;33m'; RED='\033[0;31m'; DIM='\033[2m'
else
    BOLD=''; RESET=''; CYAN=''; GREEN=''; YELLOW=''; RED=''; DIM=''
fi

echo -e "${BOLD}${CYAN}══════════════════════════════════════════════════════════════════${RESET}"
echo -e "${BOLD}${CYAN}  TETRA FOLD-vs-POLICY-GATE — MASTER RUNNER (loopback + isolated multi-hop sandbox)${RESET}"
echo -e "${BOLD}${CYAN}══════════════════════════════════════════════════════════════════${RESET}"
echo -e "${DIM}Source:  $TETRA_SRC${RESET}"
echo -e "${DIM}Sandbox: $SANDBOX_DIR${RESET}"
echo -e "${DIM}Mode:    FAIL-CLOSED (no fallback, no PARTIAL_PASS; attestation is mandatory)${RESET}"
echo

# ---------------------------------------------------------------------------
# Step 1: bootstrap / verify the sandbox. The master runner is a single entry
# point; if harness pieces are missing it names them instead of dying oddly.
# Nothing is stubbed or faked here — missing pieces are a hard stop (exit 2).
# ---------------------------------------------------------------------------
mkdir -p "$SANDBOX_DIR"
REQUIRED=(gate_server.py harness_matrix.py harness_report.py run_harness.sh multi_hop_testbed.py mh_workers.py)
MISSING=()
for f in "${REQUIRED[@]}"; do
    [[ -f "$SANDBOX_DIR/$f" ]] || MISSING+=("$f")
done
if [[ ${#MISSING[@]} -gt 0 ]]; then
    echo -e "${RED}${BOLD}Sandbox is missing: ${MISSING[*]}${RESET}"
    echo -e "${RED}Restore them into $SANDBOX_DIR (they are deliverables of the${RESET}"
    echo -e "${RED}tetra_fold_sandbox harness). Nothing was stubbed or faked.${RESET}"
    exit 2
fi
echo "[1] sandbox pieces present: ${REQUIRED[*]}"

# ---------------------------------------------------------------------------
# Step 2: master-level REAL-compiler precheck (FAIL-CLOSED). This is an early,
# visible signal; the harness re-attests independently with SHA-256 evidence.
# There is NO fallback: a missing/failing tetra_c aborts the whole run here
# with no PASS (exit 4).
# ---------------------------------------------------------------------------
[[ -x "$TETRA_CLI" ]] || {
    echo -e "[2] tetra_c precheck: ${RED}${BOLD}binary missing${RESET} at $TETRA_CLI"
    echo -e "${RED}${BOLD}FAIL-CLOSED: no fallback allowed. Build tetra_c and re-run. No PASS issued.${RESET}"
    exit 4
}
if "$TETRA_CLI" "$TETRA_SRC" "$SANDBOX_DIR/firewall_bypass.rs" >/dev/null 2>&1 \
   && [[ -s "$SANDBOX_DIR/firewall_bypass.rs" ]]; then
    TETRA_STATUS="compiled(master_precheck)"
    echo -e "[2] tetra_c precheck: ${GREEN}compiled${RESET} (harness will hash-attest)"
else
    echo -e "[2] tetra_c precheck: ${RED}${BOLD}rejected source${RESET} (grammar unsupported)"
    echo -e "${RED}${BOLD}FAIL-CLOSED: real tetra_c could not compile; no fallback. No PASS issued.${RESET}"
    exit 4
fi

# ---------------------------------------------------------------------------
# Step 3: run the sandbox harness (gates + matrix + lab + report + digest).
# The harness is fail-closed and takes no arguments.
# ---------------------------------------------------------------------------
echo
echo "[3] sandbox harness (strict :9400 / naive :9401, matrix a-f, L3/L4/TLS lab, multi-hop testbed)"
echo "----------------------------------------------------------------------"
set +e
TETRA_COMPILE_STATUS="$TETRA_STATUS" bash "$SANDBOX_DIR/run_harness.sh"
RC=$?
set -e

# ---------------------------------------------------------------------------
# Step 4: master summary. The harness already printed the per-case table, the
# lab trials, and the unified artifact digest; surface the bottom line here.
# ---------------------------------------------------------------------------
echo "----------------------------------------------------------------------"
case $RC in
    0) echo -e "${BOLD}${GREEN}MASTER RESULT: PASS — full chain attested; audit digest in $SANDBOX_DIR/audit_digest.txt${RESET}" ;;
    1) echo -e "${BOLD}${RED}MASTER RESULT: FAIL — one or more gate/lab checks failed (see audit_report.json)${RESET}" ;;
    4) echo -e "${BOLD}${RED}MASTER RESULT: FAIL-CLOSED — real pipeline/lab/openssl requirement not satisfied; NO PASS${RESET}" ;;
    *) echo -e "${BOLD}${RED}MASTER RESULT: harness exited with unexpected code $RC${RESET}" ;;
esac
exit $RC
