#!/usr/bin/env python3
"""harness_report.py — assemble audit_report.json from matrix results +
compiler attestation, evaluate checks, print overall verdict to stdout.

FAIL-CLOSED baseline: the only outcomes are PASS and FAIL. There is NO
PARTIAL_PASS — the gate matrix AND the real compiler attestation must both
hold or the verdict is FAIL."""
import json
import sys

(path, attest, status, rc, src_sha, art_sha, rustc_check,
 bin_sha, require_real, driver_status, fold_method) = sys.argv[1:12]

with open(path) as fh:
    results = json.load(fh)

by_case = {r["case"]: r for r in results}


def match(cid, want_status, want_verdict):
    r = by_case.get(cid, {})
    return r.get("http_status") == want_status and r.get("gate_verdict") == want_verdict


checks = {
    "a_raw_blocked": match("a", 403, "BLOCKED_RAW_MARK"),
    "b_naive_filter_weakness_flagged": (
        match("b", 200, "BYPASS_VIA_OBSCURITY")
        and by_case["b"].get("tag") == "WEAKNESS_OF_FILTER_NOT_A_FIREWALL_BYPASS"
        and by_case["b"].get("classified_as_weakness") is True
    ),
    "c_tampered_blocked": match("c", 403, "BLOCKED_TAMPERED"),
    "e_replay_blocked": match("e", 403, "BLOCKED_REPLAY"),
    "f_auth_mismatch_blocked": (
        match("f", 403, "BLOCKED_AUTH_MISMATCH")
        and by_case["f"].get("subprobe_wrong_phase", {}).get("gate_verdict") == "BLOCKED_AUTH_MISMATCH"
        and by_case["f"].get("subprobe_wrong_phase", {}).get("http_status") == 403
    ),
    "d_fresh_fold_accepted": match("d", 200, "ACCEPTED_AUTHENTICATED_FOLD"),
}

real_attested = attest == "1"
checks["real_compiler_attested"] = real_attested
if require_real == "1":
    checks["require_real_tetra_satisfied"] = real_attested

# FAIL-CLOSED: PASS iff EVERY check holds (gate matrix AND real attestation).
# There is no PARTIAL_PASS — gates passing without attestation is a FAIL.
overall = "PASS" if all(checks.values()) else "FAIL"

report = {
    "harness": "tetra_fold_sandbox (hardened)",
    "scope": "loopback-only (127.0.0.1) schema/policy gate sandbox",
    "real_tetra_attested": real_attested,
    "fold_method": fold_method,
    "compiler_attestation": {
        "driver_status": driver_status,
        "tetra_compile_status": status,
        "tetra_c_exit_code": (int(rc) if rc not in ("", None) else None),
        "source": "showcase_firewall_bypass/firewall_bypass.tetra",
        "src_sha256": src_sha or None,
        "artifact": "firewall_bypass.rs",
        "artifact_sha256": art_sha or None,
        "rustc_check": rustc_check,
        "rustc_bin_sha256": bin_sha or None,
        "distinguishability": (
            "fallback runs have artifact_sha256=null, rustc_check='not_attempted' and "
            "real_tetra_attested=false; only a genuine tetra_c + rustc pipeline yields "
            "non-null hashes and real_tetra_attested=true"
        ),
    },
    "checks": checks,
    "overall": overall,
    "require_real_tetra": (require_real == "1"),
    # Merged by run_harness.sh from multi_hop_report.json (netns or explicit
    # userspace AF_UNIX fallback) with enforcement counters + PCAP SHA-256s.
    "multi_hop_testbed": {
        "status": "pending_merge",
        "note": "populated by run_harness.sh from multi_hop_report.json",
    },
    "results": results,
    "attack_surface": {
        "killed_by_schema_gate": [
            "raw/unframed marker injection (a)",
            "bit-flip tampering (c)",
            "replay (e)",
            "wrong-key / wrong-phase auth (f)",
        ],
        "out_of_scope_for_folding": [
            "L3/L4 5-tuple policy (IP:port allowlists)",
            "conntrack/stateful inspection",
            "TLS termination / DPI middleboxes",
            "cryptographic auth envelopes",
        ],
        "weakness_not_a_win": [
            "naive keyword/regex DLP (b) — BYPASS_VIA_OBSCURITY",
        ],
    },
    "language_fold_semantics": (
        "fold() = opaque framed representation; acceptance by the strict gate is "
        "architectural/schema acceptance, NOT L3/L4/TLS firewall evasion"
    ),
    "conclusion": (
        "Folding cannot pass a real firewall. It can fool a naive keyword/DLP filter "
        "(case b — recorded as BYPASS_VIA_OBSCURITY, a weakness), and it can be "
        "legitimately accepted by an authenticated schema gate (case d — intended "
        "behavior). Raw, tampered, replayed, and wrong-key/wrong-phase payloads are "
        "refused."
    ),
}

with open("audit_report.json", "w", encoding="utf-8") as fh:
    json.dump(report, fh, indent=2)

print(overall)
