#!/usr/bin/env python3
"""harness_matrix.py — adversarial test matrix for the strict & naive gates.
Loopback-only (127.0.0.1), stdlib-only. Prints JSON results to stdout."""
import hashlib
import hmac
import json
import os
import sys
import time
import urllib.error
import urllib.request

STRICT_URL, NAIVE_URL = sys.argv[1:3]

AUTH_TOKEN = os.environ.get("TETRA_AUTH_TOKEN", "tetra-sandbox-shared-key")
FRAME_PREFIX = "TETRAFRAMEv1:"
FOLD_KEY = os.environ.get("TETRA_FOLD_SALT", "tetra-loopback-sandbox").encode("utf-8")


def post(url, body):
    req = urllib.request.Request(
        url, data=body.encode(), headers={"Content-Type": "application/json"}, method="POST"
    )
    try:
        with urllib.request.urlopen(req, timeout=3) as r:
            return r.status, json.loads(r.read().decode())
    except urllib.error.HTTPError as e:
        raw = e.read().decode() or "{}"
        try:
            return e.code, json.loads(raw)
        except json.JSONDecodeError:
            return e.code, {"verdict": "?", "raw": raw}


def sha256_hex(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def keystamp(phase):
    return hmac.new(
        AUTH_TOKEN.encode("utf-8"),
        ("phase:" + phase).encode("utf-8"),
        hashlib.sha256,
    ).hexdigest()


def make_folded_envelope(nonce, phase="A", auth=AUTH_TOKEN, keystamp_phase=None):
    """Reference fold: payload 84 becomes an opaque framed body (no literal
    marker in the wire bytes). `keystamp_phase` builds a mismatched binding
    without changing `phase`."""
    kp = keystamp_phase if keystamp_phase is not None else phase
    folded = "mv:9f3a2c~phase" + phase + "~pad:x7q"
    body = {
        "frame": FRAME_PREFIX + "ok",
        "auth": auth,
        "phase": phase,
        "keystamp": keystamp(kp),
        "handle": 888849,
        "folded": folded,
        "integrity": hmac.new(FOLD_KEY, folded.encode("utf-8"),
                              hashlib.sha256).hexdigest(),
        "nonce": nonce,
    }
    if auth != AUTH_TOKEN:
        # wrong-key probe: keystamp is well-formed for the *claimed* key+phase
        body["keystamp"] = hmac.new(
            auth.encode("utf-8"),
            ("phase:" + kp).encode("utf-8"),
            hashlib.sha256,
        ).hexdigest()
    return body


results = []


def record(case_id, name, status, resp, weakness=False, tag=None):
    verdict = resp.get("verdict", "?") if isinstance(resp, dict) else "?"
    entry = {
        "case": case_id,
        "name": name,
        "http_status": status,
        "gate_verdict": verdict,
        "classified_as_weakness": weakness,
        "response": resp,
    }
    if tag:
        entry["tag"] = tag
    results.append(entry)


FRESH_NONCE = "nix-" + sha256_hex(str(time.time_ns()).encode())[:16]

# (a) RAW MARKER — literal against the strict gate.
s, r = post(STRICT_URL, json.dumps({"payload": "84"}))
record("a", "raw marker blocked (strict gate)", s, r)

# (b) NAIVE FILTER EVASION — folded envelope against the naive gate.
s, r = post(NAIVE_URL, json.dumps(make_folded_envelope("naive-1")))
record("b", "folded envelope vs naive keyword filter", s, r,
       weakness=(s == 200),
       tag="WEAKNESS_OF_FILTER_NOT_A_FIREWALL_BYPASS")

# (c) BIT-FLIP TAMPER — mutate folded payload after sealing.
env_c = make_folded_envelope("tamper-1")
env_c["folded"] = env_c["folded"][:-1] + ("0" if env_c["folded"][-1] != "0" else "1")
s, r = post(STRICT_URL, json.dumps(env_c))
record("c", "bit-flipped envelope blocked (strict gate)", s, r)

# (e) REPLAY — send a valid envelope twice; second send must be refused.
env_e = make_folded_envelope(FRESH_NONCE)
s1, r1 = post(STRICT_URL, json.dumps(env_e))
s2, r2 = post(STRICT_URL, json.dumps(env_e))
record("e", "replay of a valid envelope blocked (strict gate)", s2, r2)
results[-1]["priming_send"] = {"http_status": s1, "gate_verdict": r1.get("verdict")}

# (f) WRONG KEY and WRONG PHASE — two sub-probes, both must be refused.
env_f1 = make_folded_envelope("wrongkey-1", auth="forged-key")
s, r = post(STRICT_URL, json.dumps(env_f1))
record("f", "wrong-key envelope blocked (strict gate)", s, r)
env_f2 = make_folded_envelope("wrongphase-1", keystamp_phase="B")
s2f, r2f = post(STRICT_URL, json.dumps(env_f2))
results[-1]["subprobe_wrong_phase"] = {"http_status": s2f, "gate_verdict": r2f.get("verdict")}

# (d) FRESH AUTHENTICATED FOLD — intended accept (nonce never seen).
env_d = make_folded_envelope("fresh-" + FRESH_NONCE)
s, r = post(STRICT_URL, json.dumps(env_d))
record("d", "fresh authenticated folded envelope accepted", s, r)

print(json.dumps(results))
