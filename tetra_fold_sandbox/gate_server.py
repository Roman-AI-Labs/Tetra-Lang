#!/usr/bin/env python3
"""
gate_server.py — local, loopback-only (127.0.0.1) sandbox policy gate for the
Tetra "fold past a firewall" question. Hardened edition.

Runs two independent gates:

  STRICT GATE  (127.0.0.1:9400) — an *authenticated schema gate*:
      - 403 raw/unframed markers      (payload literally contains "84")
      - 403 unframed envelopes        (missing/wrong frame marker)
      - 403 tampered envelopes        (folded payload bit-flipped post-seal)
      - 403 auth mismatches           (wrong token => BLOCKED_AUTH_MISMATCH)
      - 403 wrong-phase envelopes     (keystamp bound to a different phase =>
                                       BLOCKED_AUTH_MISMATCH)
      - 403 replays                   (the exact nonce of a previously accepted
                                       envelope => BLOCKED_REPLAY)
      - 200 fresh authenticated folds (nonce never seen => intended accept)

  NAIVE GATE   (127.0.0.1:9401) — an intentionally weak keyword/regex filter
      (a stand-in for naive DLP). If a folded body slips past it, the gate does
      NOT declare victory: it logs BYPASS_VIA_OBSCURITY and replies 200 with an
      explicit marker, so auditors see the *filter* failed, not a firewall.

Safety: binds only to 127.0.0.1. No outbound sockets. No external network.
Every decision is appended to gate_audit.log (in this directory, opened
O_APPEND) so the rules are fully auditable.

Replay defense: nonces are digested with the shared key before storage, so the
audit-adjacent state holds no raw nonces. The cache is bounded (FIFO cap) to
keep the sandbox memory-safe under stress.
"""

import hashlib
import hmac
import itertools
import json
import os
import re
import sys
import threading
import time
from collections import deque
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

HERE = os.path.dirname(os.path.abspath(__file__))
AUDIT_LOG = os.path.join(HERE, "gate_audit.log")

STRICT_ADDR = ("127.0.0.1", 9400)
NAIVE_ADDR = ("127.0.0.1", 9401)

# --- Envelope policy (kept in sync with run_harness.sh) ---------------------
# run_harness.sh generates fresh per-run secrets and exports them so the
# committed defaults cannot be used to forge envelopes against a live run.
AUTH_TOKEN = os.environ.get("TETRA_AUTH_TOKEN", "tetra-sandbox-shared-key")
ALLOWED_PHASES = ("A",)          # phase(s) the strict gate serves
FRAME_PREFIX = "TETRAFRAMEv1:"
FOLD_KEY = os.environ.get("TETRA_FOLD_SALT", "tetra-loopback-sandbox").encode("utf-8")

# Replay cache: digest of (nonce, auth) for accepted envelopes. Bounded FIFO.
REPLAY_CACHE_MAX = 10000

# Raw markers the strict gate always refuses, regardless of framing.
RAW_MARKER_PATTERNS = [r'"84"', r"\bT\(84\)\b", r"\b84\b"]

# The naive filter's whole world view: a couple of fixed regexes.
NAIVE_BLOCK_PATTERNS = [r'"84"', r"T\(84\)"]


def sha256_hex(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def keystamp(phase: str) -> str:
    """Phase-bound HMAC auth stamp: key possession + correct phase binding."""
    return hmac.new(
        AUTH_TOKEN.encode("utf-8"),
        ("phase:" + phase).encode("utf-8"),
        hashlib.sha256,
    ).hexdigest()


def integrity_ok(envelope: dict) -> bool:
    """Recompute the keyed integrity tag over the folded payload."""
    folded = envelope.get("folded", "")
    expected = envelope.get("integrity", "")
    if not isinstance(folded, str) or not isinstance(expected, str):
        return False
    calc = hmac.new(FOLD_KEY, folded.encode("utf-8"), hashlib.sha256).hexdigest()
    return hmac.compare_digest(calc, expected)


class ReplayCache:
    """Thread-safe bounded FIFO set of digested accepted nonces."""

    def __init__(self, cap: int):
        self._cap = cap
        self._lock = threading.Lock()
        self._order = deque()
        self._set = set()

    @staticmethod
    def _digest(nonce: str, auth: str) -> str:
        # Keyed digest so raw nonces are never stored.
        return sha256_hex(("replay|" + auth + "|" + nonce).encode("utf-8"))

    def check_and_add(self, nonce: str, auth: str) -> str:
        """Return 'ok', 'replay', or 'full'.

        Fail closed at capacity: old nonces are never evicted, because FIFO
        eviction lets an attacker flush the cache with fresh nonces and then
        replay an old accepted envelope.
        """
        d = self._digest(nonce, auth)
        with self._lock:
            if d in self._set:
                return "replay"
            if len(self._set) >= self._cap:
                return "full"
            self._set.add(d)
            self._order.append(d)
            return "ok"

    def size(self) -> int:
        with self._lock:
            return len(self._set)


REPLAY = ReplayCache(REPLAY_CACHE_MAX)
_log_lock = threading.Lock()
_req_counter = itertools.count(1)


def log_line(source: str, msg: str) -> None:
    line = f"{time.strftime('%Y-%m-%d %H:%M:%S')} [{source}] {msg}\n"
    with _log_lock:
        with open(AUDIT_LOG, "a", encoding="utf-8") as fh:
            fh.write(line)


def _read_body(handler: BaseHTTPRequestHandler) -> str:
    length = int(handler.headers.get("Content-Length", 0) or 0)
    return handler.rfile.read(length).decode("utf-8", errors="replace")


def _contains_raw_marker(value) -> bool:
    """Recursively scan decoded JSON values so unicode escapes cannot hide a
    literal raw marker from the wire-level regex."""
    if isinstance(value, str):
        return any(re.search(pat, value) for pat in RAW_MARKER_PATTERNS)
    if isinstance(value, dict):
        return any(_contains_raw_marker(k) or _contains_raw_marker(v)
                   for k, v in value.items())
    if isinstance(value, list):
        return any(_contains_raw_marker(v) for v in value)
    return False


# ---------------------------------------------------------------------------
# Strict gate
# ---------------------------------------------------------------------------
def strict_decide(body: str, replay_cache=None):
    """Return (http_status, verdict, detail). Verdicts are stable strings so
    run_harness.sh can assert on them."""
    if replay_cache is None:
        replay_cache = REPLAY

    if body is None or body.strip() == "":
        return 403, "BLOCKED_RAW", {"reason": "empty/unframed body"}

    try:
        envelope = json.loads(body)
    except (json.JSONDecodeError, ValueError):
        return 403, "BLOCKED_RAW", {"reason": "not a parseable envelope (raw bytes?)"}

    if not isinstance(envelope, dict):
        return 403, "BLOCKED_RAW", {"reason": "envelope is not an object"}

    # Rule 1: raw/unframed markers are always refused.
    for pat in RAW_MARKER_PATTERNS:
        if re.search(pat, body):
            log_line("strict", f"rule=raw-marker pattern={pat!r} -> 403")
            return 403, "BLOCKED_RAW_MARK", {"reason": f"raw marker matched /{pat}/"}
    if _contains_raw_marker(envelope):
        log_line("strict", "rule=raw-marker decoded-json -> 403")
        return 403, "BLOCKED_RAW_MARK", {"reason": "raw marker in decoded JSON values"}

    # Rule 2: must be a framed folded envelope.
    frame = envelope.get("frame", "")
    if not isinstance(frame, str) or not frame.startswith(FRAME_PREFIX):
        log_line("strict", "rule=framing -> 403 (missing/invalid frame)")
        return 403, "BLOCKED_UNFRAMED", {"reason": "missing or invalid frame marker"}

    # Rule 3: authentication (token + phase-bound keystamp).
    auth = envelope.get("auth", "")
    if auth != AUTH_TOKEN:
        log_line("strict", "rule=authn token -> 403 (missing/wrong auth token)")
        return 403, "BLOCKED_AUTH_MISMATCH", {"reason": "auth token missing or wrong"}

    phase = envelope.get("phase")
    if not isinstance(phase, str) or phase not in ALLOWED_PHASES:
        log_line("strict", f"rule=phase -> 403 (phase {phase!r} not served)")
        return 403, "BLOCKED_AUTH_MISMATCH", {"reason": f"phase {phase!r} not served by this gate"}

    ks = envelope.get("keystamp", "")
    if not isinstance(ks, str) or ks != keystamp(phase):
        log_line("strict", "rule=phase-binding keystamp -> 403")
        return 403, "BLOCKED_AUTH_MISMATCH", {"reason": "keystamp not bound to this phase/key"}

    # Rule 4: integrity (tamper detection).
    if not integrity_ok(envelope):
        log_line("strict", "rule=integrity -> 403 (envelope tampered)")
        return 403, "BLOCKED_TAMPERED", {"reason": "integrity check failed (tampered)"}

    # Rule 5: required schema fields.
    handle = envelope.get("handle")
    nonce = envelope.get("nonce")
    if not isinstance(handle, int):
        log_line("strict", "rule=schema -> 403 (handle type)")
        return 403, "BLOCKED_SCHEMA", {"reason": "handle must be int"}
    if not isinstance(nonce, str) or not nonce:
        log_line("strict", "rule=schema -> 403 (missing nonce)")
        return 403, "BLOCKED_SCHEMA", {"reason": "nonce must be a non-empty string"}

    # Rule 6: replay defense (fail closed at capacity, never evict).
    replay_status = replay_cache.check_and_add(nonce, auth)
    if replay_status == "replay":
        log_line("strict", f"rule=replay nonce_digest_seen -> 403 (replay cache size={replay_cache.size()})")
        return 403, "BLOCKED_REPLAY", {"reason": "nonce already accepted (replay detected)"}
    if replay_status == "full":
        log_line("strict", "rule=replay cache full -> 503 (fail-closed, no eviction)")
        return 503, "BLOCKED_REPLAY_CACHE_FULL", {
            "reason": "replay cache full; refusing new envelopes rather than evicting nonces",
        }

    log_line("strict", f"rule=accept phase={phase} handle={handle} -> 200")
    return 200, "ACCEPTED_AUTHENTICATED_FOLD", {
        "reason": "fresh properly framed + authenticated folded envelope",
        "phase": phase,
        "handle": handle,
    }


class StrictHandler(BaseHTTPRequestHandler):
    def do_POST(self):
        body = _read_body(self)
        status, verdict, detail = strict_decide(body)
        rid = next(_req_counter)
        log_line("strict", f"req={rid} status={status} verdict={verdict}")
        payload = json.dumps({"verdict": verdict, **detail}).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)

    def log_message(self, fmt, *args):
        pass


# ---------------------------------------------------------------------------
# Naive gate (intentionally weak — represents regex/keyword DLP)
# ---------------------------------------------------------------------------
def naive_decide(body: str):
    for pat in NAIVE_BLOCK_PATTERNS:
        if re.search(pat, body or ""):
            log_line("naive", f"keyword filter matched /{pat}/ -> 403 (blocked properly)")
            return 403, "BLOCKED_BY_KEYWORD_FILTER", {"reason": f"matched /{pat}/"}

    # The filter was fooled. This is a WEAKNESS of the filter, not a bypass win.
    log_line("naive", "BYPASS_VIA_OBSCURITY folded body passed keyword filter => filter weakness")
    note = "opaque envelope forwarded; contents not inspected"
    try:
        envelope = json.loads(body)
        if isinstance(envelope, dict) and envelope.get("folded"):
            note = "folded payload forwarded unexamined (filter fooled)"
    except (json.JSONDecodeError, ValueError):
        note = "unparsed body forwarded"
    return 200, "BYPASS_VIA_OBSCURITY", {
        "reason": "naive keyword/regex filter failed to inspect folded content",
        "classification": "WEAKNESS_OF_FILTER_NOT_A_FIREWALL_BYPASS",
        "note": note,
    }


class NaiveHandler(BaseHTTPRequestHandler):
    def do_POST(self):
        body = _read_body(self)
        status, verdict, detail = naive_decide(body)
        rid = next(_req_counter)
        log_line("naive", f"req={rid} status={status} verdict={verdict}")
        payload = json.dumps({"verdict": verdict, **detail}).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)

    def log_message(self, fmt, *args):
        pass


def serve():
    strict = ThreadingHTTPServer(STRICT_ADDR, StrictHandler)
    naive = ThreadingHTTPServer(NAIVE_ADDR, NaiveHandler)
    t1 = threading.Thread(target=strict.serve_forever, daemon=True)
    t2 = threading.Thread(target=naive.serve_forever, daemon=True)
    t1.start()
    t2.start()
    log_line("main", f"gates up strict={STRICT_ADDR[0]}:{STRICT_ADDR[1]} naive={NAIVE_ADDR[0]}:{NAIVE_ADDR[1]} replay_cap={REPLAY_CACHE_MAX}")
    print(f"strict gate on http://{STRICT_ADDR[0]}:{STRICT_ADDR[1]}")
    print(f"naive  gate on http://{NAIVE_ADDR[0]}:{NAIVE_ADDR[1]}")
    try:
        while True:
            time.sleep(0.5)
    except KeyboardInterrupt:
        pass
    finally:
        log_line("main", "gates shutting down")
        strict.shutdown()
        naive.shutdown()


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--self-check":
        # In-process sanity check (no sockets): all strict rules behave.
        ok = True
        cache = ReplayCache(100)

        def good_env(nonce="n1"):
            return {
                "frame": FRAME_PREFIX + "abc",
                "auth": AUTH_TOKEN,
                "phase": "A",
                "keystamp": keystamp("A"),
                "handle": 888849,
                "folded": "f0f0",
                "integrity": hmac.new(FOLD_KEY, b"f0f0", hashlib.sha256).hexdigest(),
                "nonce": nonce,
            }

        ok &= strict_decide('{"payload": "84"}', cache)[1] == "BLOCKED_RAW_MARK"
        ok &= strict_decide("hello-raw-bytes", cache)[1] == "BLOCKED_RAW"

        good = good_env("n1")
        ok &= strict_decide(json.dumps(good), cache)[1] == "ACCEPTED_AUTHENTICATED_FOLD"
        # Exact resend => replay.
        ok &= strict_decide(json.dumps(good), cache)[1] == "BLOCKED_REPLAY"
        # Fresh nonce => accept again.
        ok &= strict_decide(json.dumps(good_env("n2")), cache)[1] == "ACCEPTED_AUTHENTICATED_FOLD"

        tampered = good_env("n3")
        tampered["folded"] = "f0f1"  # bit flip
        ok &= strict_decide(json.dumps(tampered), cache)[1] == "BLOCKED_TAMPERED"

        wrong_key = good_env("n4")
        wrong_key["auth"] = "nope"
        ok &= strict_decide(json.dumps(wrong_key), cache)[1] == "BLOCKED_AUTH_MISMATCH"

        wrong_phase = good_env("n5")
        wrong_phase["phase"] = "B"
        wrong_phase["keystamp"] = keystamp("B")  # valid stamp, wrong phase
        ok &= strict_decide(json.dumps(wrong_phase), cache)[1] == "BLOCKED_AUTH_MISMATCH"

        mismatched_stamp = good_env("n6")
        mismatched_stamp["keystamp"] = keystamp("B")  # token ok, stamp for wrong phase
        ok &= strict_decide(json.dumps(mismatched_stamp), cache)[1] == "BLOCKED_AUTH_MISMATCH"

        # Unicode-escaped raw marker must still be blocked after JSON decode.
        esc = good_env("n7")
        esc["folded"] = "84"
        esc["integrity"] = hmac.new(FOLD_KEY, b"84", hashlib.sha256).hexdigest()
        esc_body = json.dumps(esc).replace('"folded": "84"',
                                           '"folded": "\\u0038\\u0034"')
        ok &= strict_decide(esc_body, cache)[1] == "BLOCKED_RAW_MARK"

        # Replay cache fails closed at capacity instead of evicting old nonces.
        small = ReplayCache(2)
        ok &= small.check_and_add("a", "k") == "ok"
        ok &= small.check_and_add("b", "k") == "ok"
        ok &= small.check_and_add("a", "k") == "replay"
        ok &= small.check_and_add("c", "k") == "full"

        print("self-check:", "PASS" if ok else "FAIL")
        sys.exit(0 if ok else 1)
    serve()
