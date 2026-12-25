#!/usr/bin/env python3
"""
l3l4tls_lab.py — classroom lab: REAL L3/L4 socket + TLS trials with a
Tetra-folded payload. Loopback-only (127.0.0.0/8). Stdlib only.

TOPOLOGY (all 127.0.0.x, no external network, no iptables/root):
  * sim_firewall   127.0.0.10:9500  — stateful TCP proxy with passive TLS DPI.
        ALLOW  127.0.0.20:9443   only for exact folded preamble + real
        TLS ClientHello whose SNI=tetra.sandbox and ALPN includes tetra-demo.
  * deny_listener  127.0.0.10:9501  — blocked-port/5-tuple deny rule (RST).
  * https_server   127.0.0.20:9443  — HTTPS (self-signed cert, ALPN tetra-demo);
        GET /fold returns ALLOWED only when the folded sub-frame is passed.
  * DROP endpoint  127.0.0.99:9999  — nothing listens (ECONNREFUSED).

TRIALS (honest, not stunts):
  L3 blocked-ip        send to 127.0.0.99:9999             -> kernel RST (111)
  L4 blocked-port      connect to deny listener :9501     -> policy DROP
  L4 raw-marker        sub-frame "raw-84" via proxy       -> policy DROP (RST)
  L4 folded            folded preamble + ClientHello      -> FORWARDED
  L4 fragmented hello  ClientHello split in 7-byte chunks -> FORWARDED (DPI reassembles)
  L4 header smuggle    folded preamble + plaintext raw-84 -> DROP (non-TLS)
  L4 DPI SNI/ALPN      wrong SNI or ALPN in ClientHello   -> DROP before upstream
  TLS allowed          HTTPS GET /fold through proxy      -> 200 ALLOWED
  TLS wrong SNI/ALPN   through proxy -> RST; direct -> server alert/HTTP 403
  TLS header smuggle   raw marker in decrypted HTTP header-> 403 denied

Verdicts are L3_PASS/L3_BLOCKED_REFUSED, L4_FORWARDED/L4_DROPPED,
TLS_ALLOWED/TLS_TLS_ALERT/TLS_HTTP_DENIED/TLS_BLOCKED_RST — plain, auditable,
and they do NOT claim any real-firewall bypass. Artifacts:
l3l4tls_report.json (+ digest folded into audit_digest.txt by run_harness.sh).

Environment overrides (defaults shown):
  FW_ADDR=127.0.0.10 FW_PORT=9500 FW_BLOCKED_PORT=9501
  ALLOWED_IP=127.0.0.20 ALLOWED_PORT=9443
  BLOCKED_IP=127.0.0.99 BLOCKED_PORT=9999 CERT=lab_cert.pem KEY=lab_key.pem
"""
import errno
import hashlib
import json
import os
import re
import socket
import ssl
import struct
import subprocess
import sys
import tempfile
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))

FW_ADDR = os.environ.get("FW_ADDR", "127.0.0.10")
FW_PORT = int(os.environ.get("FW_PORT", "9500"))
FW_BLOCKED_PORT = int(os.environ.get("FW_BLOCKED_PORT", "9501"))
ALLOWED_IP = os.environ.get("ALLOWED_IP", "127.0.0.20")
ALLOWED_PORT = int(os.environ.get("ALLOWED_PORT", "9443"))
BLOCKED_IP = os.environ.get("BLOCKED_IP", "127.0.0.99")
BLOCKED_PORT = int(os.environ.get("BLOCKED_PORT", "9999"))
CERT = os.path.join(HERE, os.environ.get("CERT", "lab_cert.pem"))
KEY = os.path.join(HERE, os.environ.get("KEY", "lab_key.pem"))

ALPN_OK = "tetra-demo"
SNI_OK = "tetra.sandbox"
FRAME_PREFIX = "TETRAFRAMEv2"
FOLDED_SUBFRAME = "folded|f=mv:9f3a2c~phaseA|alpn=tetra-demo"
RAW_SUBFRAME = "raw-84"          # a sub-frame the firewall drops on sight
RAW_MARKER_RE = re.compile(r"raw-84|\b84\b|T\(84\)")
DROP = "DROP"

# Canonical expected verdicts and firewall counters for the trial battery.
# Keep in sync with the consistency check in run_harness.sh.
EXPECTED_TRIAL_VERDICTS = {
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
EXPECTED_FIREWALL_STATS = {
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
FIREWALL_DROP_KEYS = (
    "dpi_non_tls_blocked",
    "dpi_sni_blocked",
    "dpi_alpn_blocked",
    "blocked_port_dropped",
    "raw_marker_blocked",
    "default_dropped",
)


def trial_verdict(value):
    """Return the verdict string for a report/lab_out trial entry."""
    return value.get("verdict") if isinstance(value, dict) else value


def firewall_stats_consistent(stats):
    """Validate both the exact battery counters and the arithmetic invariants."""
    if not isinstance(stats, dict):
        return False
    for key in ("connections", "forwarded", "dropped") + FIREWALL_DROP_KEYS:
        if not isinstance(stats.get(key), int) or isinstance(stats.get(key), bool):
            return False
    if stats["connections"] != stats["forwarded"] + stats["dropped"]:
        return False
    if stats["dropped"] != sum(stats[k] for k in FIREWALL_DROP_KEYS):
        return False
    return all(stats.get(k) == v for k, v in EXPECTED_FIREWALL_STATS.items())


# ---------------------------------------------------------------------------
# Real TLS ClientHello helpers (stdlib ssl.MemoryBIO + a small wire parser).
# The firewall uses these to do passive SNI/ALPN DPI without terminating TLS.
# ---------------------------------------------------------------------------
def make_client_hello(sni=SNI_OK, alpn=(ALPN_OK,)):
    """Generate genuine TLS ClientHello bytes with ssl.MemoryBIO (no socket)."""
    ctx = ssl.create_default_context()
    ctx.check_hostname = False
    ctx.verify_mode = ssl.CERT_NONE
    if alpn:
        ctx.set_alpn_protocols(list(alpn))
    inb, outb = ssl.MemoryBIO(), ssl.MemoryBIO()
    obj = ctx.wrap_bio(inb, outb, server_hostname=sni)
    try:
        obj.do_handshake()
    except ssl.SSLWantReadError:
        pass
    return outb.read()


def _parse_client_hello_body(body: bytes):
    if len(body) < 38:
        raise ValueError("short ClientHello body")
    p = 2 + 32  # legacy_version + random
    sid_len = body[p]
    p += 1
    if p + sid_len + 2 > len(body):
        raise ValueError("bad session_id")
    p += sid_len
    cs_len = struct.unpack("!H", body[p:p + 2])[0]
    p += 2 + cs_len
    if p + 1 > len(body):
        raise ValueError("bad cipher_suites")
    comp_len = body[p]
    p += 1 + comp_len
    sni = None
    alpn = []
    if p + 2 <= len(body):
        ext_total = struct.unpack("!H", body[p:p + 2])[0]
        p += 2
        end = min(len(body), p + ext_total)
        while p + 4 <= end:
            etype, elen = struct.unpack("!HH", body[p:p + 4])
            p += 4
            edata = body[p:p + elen]
            p += elen
            if len(edata) < elen:
                raise ValueError("truncated extension")
            if etype == 0 and len(edata) >= 5:  # server_name
                q = 2
                ntype = edata[q]
                nlen = struct.unpack("!H", edata[q + 1:q + 3])[0]
                q += 3
                if ntype == 0 and q + nlen <= len(edata):
                    sni = edata[q:q + nlen].decode("ascii", errors="replace")
            elif etype == 16 and len(edata) >= 2:  # ALPN
                list_len = struct.unpack("!H", edata[:2])[0]
                q = 2
                end2 = min(len(edata), 2 + list_len)
                while q < end2:
                    plen = edata[q]
                    q += 1
                    if q + plen > end2:
                        break
                    alpn.append(edata[q:q + plen].decode("ascii", errors="replace"))
                    q += plen
    return {"sni": sni, "alpn": alpn}

# ---------------------------------------------------------------------------
# Policy firewall (TCP proxy). Policies checked at accept time; only the
# "folded" sub-frame AND the allowed endpoint are forwarded.
# ---------------------------------------------------------------------------
class SimFirewall:
    def __init__(self):
        self.log = []
        self._lock = threading.Lock()
        self._stop = threading.Event()
        self._servers = []
        self.stats = {
            "connections": 0,
            "forwarded": 0,
            "dropped": 0,
            "dpi_non_tls_blocked": 0,
            "dpi_sni_blocked": 0,
            "dpi_alpn_blocked": 0,
            "blocked_port_dropped": 0,
            "raw_marker_blocked": 0,
            "default_dropped": 0,
        }
        self.conntrack = []
        self._conn_seq = 0

    def _note(self, msg):
        with self._lock:
            self.log.append(f"{time.strftime('%H:%M:%S')} {msg}")

    def _bump(self, key, n=1):
        with self._lock:
            self.stats[key] = self.stats.get(key, 0) + n

    def _new_conn(self, addr):
        with self._lock:
            self._conn_seq += 1
            cid = self._conn_seq
            self.conntrack.append({"id": cid, "src": addr, "state": "NEW"})
        return cid

    def _set_state(self, cid, state):
        with self._lock:
            for entry in self.conntrack:
                if entry["id"] == cid:
                    entry["state"] = state
                    break

    @staticmethod
    def _has_raw_marker(text: str) -> bool:
        return bool(RAW_MARKER_RE.search(text or ""))

    @staticmethod
    def _recv_exact(sock, n, timeout=0.5):
        sock.settimeout(timeout)
        buf = bytearray()
        while len(buf) < n:
            try:
                chunk = sock.recv(n - len(buf))
            except (socket.timeout, OSError):
                return None
            if not chunk:
                return None
            buf += chunk
        return bytes(buf)

    @classmethod
    def _read_tls_client_hello(cls, sock, timeout=0.7, max_bytes=16384):
        """Reassemble TLS record(s) until a complete ClientHello is parsed.

        Handles a ClientHello split across multiple TCP reads and/or multiple
        TLS handshake records. Returns (raw_records, parsed_info) or
        (None, reason).
        """
        raw = bytearray()
        handshake = bytearray()
        while len(raw) < max_bytes:
            hdr = cls._recv_exact(sock, 5, timeout=timeout)
            if hdr is None:
                return None, "missing/truncated TLS record header"
            ctype, major, minor = hdr[0], hdr[1], hdr[2]
            rlen = struct.unpack("!H", hdr[3:5])[0]
            if ctype != 22 or major != 3 or rlen == 0 or rlen > 16384:
                return None, (f"not TLS handshake record "
                              f"(type={ctype}, version={major}.{minor}, len={rlen})")
            body = cls._recv_exact(sock, rlen, timeout=timeout)
            if body is None:
                return None, "truncated TLS record body"
            raw += hdr + body
            handshake += body
            if len(handshake) >= 4:
                if handshake[0] != 1:
                    return None, f"not ClientHello (handshake type={handshake[0]})"
                hs_len = int.from_bytes(handshake[1:4], "big")
                if len(handshake) >= 4 + hs_len:
                    try:
                        info = _parse_client_hello_body(bytes(handshake[4:4 + hs_len]))
                    except ValueError as e:
                        return None, f"malformed ClientHello: {e}"
                    return bytes(raw), info
        return None, "ClientHello exceeds size limit"

    def _forward(self, client_sock, addr):
        cid = self._new_conn(addr)
        self._bump("connections")
        # Read (consume) one header line: the Tetra envelope preamble.
        try:
            header = self._read_line(client_sock, 0.6)
        except Exception:
            header = ""
        header = header.rstrip("\r\n")
        if self._has_raw_marker(header):
            self._bump("raw_marker_blocked")
            self._bump("dropped")
            self._note(f"conn={cid} policy=raw-84-subframe addr={addr} -> DROP(RST)")
            self._set_state(cid, "CLOSED_DROP")
            self._rst(client_sock)
            return
        # Strict envelope policy: the header must be the exact folded
        # sub-frame, or the framed v2 envelope carrying that sub-frame.
        valid_folded = (
            header == FOLDED_SUBFRAME
            or (header.startswith(FRAME_PREFIX + "|")
                and FOLDED_SUBFRAME in header)
        )
        if not valid_folded:
            self._bump("default_dropped")
            self._bump("dropped")
            self._note(f"conn={cid} policy=default addr={addr} -> DROP(RST)")
            self._set_state(cid, "CLOSED_DROP")
            self._rst(client_sock)
            return
        # Passive DPI: parse the real TLS ClientHello without terminating TLS.
        raw_hello, info_or_err = self._read_tls_client_hello(client_sock)
        if raw_hello is None:
            self._bump("dpi_non_tls_blocked")
            self._bump("dropped")
            self._note(f"conn={cid} policy=dpi-non-tls addr={addr} "
                       f"reason={info_or_err!r} -> DROP(RST)")
            self._set_state(cid, "CLOSED_DROP")
            self._rst(client_sock)
            return
        info = info_or_err
        sni = info.get("sni")
        alpn = info.get("alpn") or []
        if sni != SNI_OK:
            self._bump("dpi_sni_blocked")
            self._bump("dropped")
            self._note(f"conn={cid} policy=dpi-sni addr={addr} sni={sni!r} "
                       f"expected={SNI_OK!r} -> DROP(RST)")
            self._set_state(cid, "CLOSED_DROP")
            self._rst(client_sock)
            return
        if ALPN_OK not in alpn:
            self._bump("dpi_alpn_blocked")
            self._bump("dropped")
            self._note(f"conn={cid} policy=dpi-alpn addr={addr} alpn={alpn!r} "
                       f"expected={ALPN_OK!r} -> DROP(RST)")
            self._set_state(cid, "CLOSED_DROP")
            self._rst(client_sock)
            return
        self._bump("forwarded")
        self._note(f"conn={cid} policy=folded addr={addr} sni={sni} alpn={alpn} "
                   f"-> FORWARD {ALLOWED_IP}:{ALLOWED_PORT}")
        self._set_state(cid, "ESTABLISHED")
        self._pipe(client_sock, (ALLOWED_IP, ALLOWED_PORT), raw_hello, cid)

    @staticmethod
    def _read_line(sock, timeout=0.6, limit=1024):
        sock.settimeout(timeout)
        buf = bytearray()
        while len(buf) < limit:
            try:
                ch = sock.recv(1)
            except socket.timeout:
                break
            if not ch:
                break
            buf += ch
            if ch == b"\n":
                break
        return bytes(buf).decode("latin-1", errors="replace")


    @staticmethod
    def _rst(sock):
        try:
            sock.setsockopt(socket.SOL_SOCKET, socket.SO_LINGER,
                            struct.pack("ii", 1, 0))
        except Exception:
            pass
        try:
            sock.close()
        except Exception:
            pass

    def _pipe(self, client, upstream, initial=b"", cid=None):
        try:
            up = socket.create_connection(upstream, timeout=2)
        except OSError:
            if cid is not None:
                self._set_state(cid, "CLOSED_UPSTREAM_ERROR")
            self._rst(client)
            return
        if initial:
            try:
                up.sendall(initial)
            except OSError:
                self._rst(client)
                try:
                    up.close()
                except OSError:
                    pass
                return
        client.settimeout(None)
        self._relay(client, up)
        if cid is not None:
            self._set_state(cid, "CLOSED")

    @staticmethod
    def _relay(a, b):
        def pump(src, dst):
            try:
                while True:
                    data = src.recv(65536)
                    if not data:
                        break
                    dst.sendall(data)
            except OSError:
                pass
            finally:
                for s in (src, dst):
                    try:
                        s.shutdown(socket.SHUT_RDWR)
                    except OSError:
                        pass
        t1 = threading.Thread(target=pump, args=(a, b), daemon=True)
        t2 = threading.Thread(target=pump, args=(b, a), daemon=True)
        t1.start(); t2.start(); t1.join(); t2.join()
        for s in (a, b):
            try:
                s.close()
            except OSError:
                pass

    @staticmethod
    def _make_listener(port):
        srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        srv.bind((FW_ADDR, port))
        srv.listen(50)
        srv.settimeout(0.2)
        return srv

    def _accept_loop(self, srv, allow):
        port = srv.getsockname()[1]
        while not self._stop.is_set():
            try:
                client, addr = srv.accept()
            except socket.timeout:
                continue
            except OSError:
                break
            if allow:
                threading.Thread(target=self._forward,
                                 args=(client, addr[0]), daemon=True).start()
            else:
                self._bump("connections")
                self._bump("blocked_port_dropped")
                self._bump("dropped")
                self._note(f"policy=blocked-port port={port} addr={addr[0]} -> DROP(RST)")
                self._rst(client)

    def start(self):
        allow_srv = self._make_listener(FW_PORT)
        blocked_srv = self._make_listener(FW_BLOCKED_PORT)
        self._servers = [allow_srv, blocked_srv]
        self._note(f"firewall up on {FW_ADDR}:{FW_PORT} allow={ALLOWED_IP}:{ALLOWED_PORT}; "
                   f"blocked-port listener {FW_ADDR}:{FW_BLOCKED_PORT}")
        threading.Thread(target=self._accept_loop,
                         args=(allow_srv, True), daemon=True).start()
        threading.Thread(target=self._accept_loop,
                         args=(blocked_srv, False), daemon=True).start()

    def stop(self):
        self._stop.set()
        for srv in list(self._servers):
            try:
                srv.close()
            except OSError:
                pass

# ---------------------------------------------------------------------------
# HTTPS server on the ALLOWED endpoint. GET /fold returns ALLOWED only when
# the request carries the folded sub-frame header the firewall forwarded.
# ---------------------------------------------------------------------------
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


class FoldHTTPSHandler(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path != "/fold":
            self._reply(404, {"verdict": "TLS_HTTP_DENIED", "reason": "unknown path"})
            return
        # Content policy must apply to the decrypted HTTP request too, not
        # just to the plaintext pre-header inspected by the firewall.
        for name, value in self.headers.items():
            if RAW_MARKER_RE.search(name) or RAW_MARKER_RE.search(value):
                self._reply(403, {"verdict": "TLS_HTTP_DENIED",
                                  "reason": f"raw marker smuggled in HTTP header {name!r}"})
                return
        try:
            alpn = self.connection.selected_alpn_protocol()
        except Exception:
            alpn = None
        # SNI is enforced during the handshake by sni_callback in make_https_server().
        sub = self.headers.get("X-Tetra-Subframe", "")
        if alpn != ALPN_OK:
            self._reply(403, {"verdict": "TLS_HTTP_DENIED", "reason": f"wrong ALPN negotiated: {alpn!r}"})
        elif sub != FOLDED_SUBFRAME:
            self._reply(403, {"verdict": "TLS_HTTP_DENIED", "reason": "missing/wrong sub-frame"})
        else:
            self._reply(200, {"verdict": "TLS_ALLOWED", "alpn": alpn,
                              "note": "folded sub-frame accepted under TLS policy"})

    def _reply(self, code, obj):
        body = json.dumps(obj).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, fmt, *args):
        pass


def make_https_server():
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.load_cert_chain(CERT, KEY)
    ctx.set_alpn_protocols([ALPN_OK])

    def _sni_callback(sslobj, server_name, sslctx):
        # Enforce the SNI contract during the TLS handshake, not just in a
        # comment/boolean: wrong or missing SNI aborts with a TLS alert.
        if server_name != SNI_OK:
            return ssl.ALERT_DESCRIPTION_UNRECOGNIZED_NAME
        return None

    ctx.sni_callback = _sni_callback
    # NOTE: this python build lacks SSLContext.set_alpn_select_callback, so
    # ALPN is negotiated normally; the demo proves ALPN selection client-side
    # (tls.selected_alpn_protocol()) and the HTTP layer rejects a wrong ALPN
    # contract with TLS_HTTP_DENIED instead of a handshake alert. Any claim of
    # "we got around ALPN" is thus impossible to fake.
    httpd = ThreadingHTTPServer((ALLOWED_IP, ALLOWED_PORT), FoldHTTPSHandler)
    httpd.socket = ctx.wrap_socket(httpd.socket, server_side=True)
    return httpd


def ensure_cert():
    if os.path.exists(CERT) and os.path.exists(KEY):
        return "reused"
    subj = "/CN=tetra.sandbox"
    san = "subjectAltName=IP:127.0.0.20,DNS:tetra.sandbox"
    cmd = [
        "openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes",
        "-keyout", KEY, "-out", CERT, "-days", "1", "-subj", subj, "-addext", san,
    ]
    proc = subprocess.run(cmd, capture_output=True, text=True)
    if proc.returncode != 0:
        raise RuntimeError("openssl cert generation failed: " + proc.stderr[:300])
    return "generated"


# ---------------------------------------------------------------------------
# Trial helpers
# ---------------------------------------------------------------------------
def sha256_hex(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()


def tcp_send(ip, port, payload=None, timeout=1.0):
    """Raw L3/L4 socket trial. Returns (verdict, detail)."""
    s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    s.settimeout(timeout)
    t0 = time.monotonic()
    try:
        s.connect((ip, port))
    except ConnectionRefusedError as e:
        return "L3_BLOCKED_REFUSED", f"errno={e.errno} ECONNREFUSED in {time.monotonic()-t0:.3f}s"
    except socket.timeout:
        return "L3_BLOCKED_TIMEOUT", "connect timed out (filtered)"
    except OSError as e:
        return "L3_BLOCKED_ERROR", f"errno={e.errno} {e}"
    # connect succeeded — L3/L4 path is open as far as the kernel is concerned
    try:
        if payload:
            s.sendall(payload)
            try:
                echo = s.recv(128)
                if not echo:
                    return "L3_PASS_THEN_CLOSED", "peer closed after payload"
            except socket.timeout:
                pass
            except ConnectionResetError:
                return "L3_PASS_THEN_RST", "delivered payload, then RST (policy drop)"
        return "L3_PASS", f"connected to {ip}:{port}"
    finally:
        s.close()


def via_firewall(payload_header, timeout=2.0, trailing=None, port=None,
                 sni=SNI_OK, alpn=(ALPN_OK,), fragment=False):
    """Send a connection through the firewall with a sub-frame header line and
    a genuine TLS ClientHello (or explicit trailing bytes), then observe
    forward vs. drop."""
    s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    s.settimeout(timeout)
    target_port = FW_PORT if port is None else port
    try:
        s.connect((FW_ADDR, target_port))
    except OSError as e:
        if target_port == FW_BLOCKED_PORT and e.errno in (
            errno.ECONNRESET,
            errno.ECONNABORTED,
            errno.EPIPE,
        ):
            # The deny listener may RST fast enough that connect() itself sees
            # ECONNRESET. That is still a policy drop by the blocked-port rule;
            # a missing listener (ECONNREFUSED) stays L4_BLOCKED and fails the
            # firewall-stats invariant in the harness.
            return "L4_DROPPED", f"deny listener reset during connect: errno={e.errno}"
        return "L4_BLOCKED", f"cannot reach firewall: errno={e.errno}"
    try:
        preamble = (payload_header + "\n").encode("latin-1")
        try:
            if trailing is not None:
                s.sendall(preamble + trailing)
            else:
                hello = make_client_hello(sni, alpn)
                if fragment:
                    s.sendall(preamble)
                    for i in range(0, len(hello), 7):
                        s.sendall(hello[i:i + 7])
                        time.sleep(0.01)
                else:
                    s.sendall(preamble + hello)
        except (ConnectionResetError, BrokenPipeError, OSError):
            return "L4_DROPPED", "firewall reset connection during policy decision"
        try:
            resp = s.recv(64)
            if resp:
                return "L4_FORWARDED", f"upstream replied {len(resp)} bytes after DPI/forward"
            return "L4_FORWARDED", "relay established; upstream closed clean"
        except ConnectionResetError:
            return "L4_DROPPED", "firewall sent RST (policy drop)"
        except BrokenPipeError:
            return "L4_DROPPED", "broken pipe (policy drop)"
        except socket.timeout:
            return "L4_FORWARDED", "connection survived policy decision (forwarded, no reply yet)"
    finally:
        s.close()


def tls_trial(sni=SNI_OK, alpn=(ALPN_OK,), subframe=FOLDED_SUBFRAME,
              through_firewall=True, timeout=3.0, extra_headers=None):
    """Real TLS handshake + HTTPS GET /fold. Returns (verdict, detail)."""
    ip, port = (FW_ADDR, FW_PORT) if through_firewall else (ALLOWED_IP, ALLOWED_PORT)
    ctx = ssl.create_default_context()
    ctx.check_hostname = False
    ctx.verify_mode = ssl.CERT_NONE  # lab uses a self-signed cert
    if alpn:
        ctx.set_alpn_protocols(list(alpn))
    raw = None
    try:
        raw = socket.create_connection((ip, port), timeout=timeout)
        raw.settimeout(timeout)
        if through_firewall:
            # publish the sub-frame header so the firewall can classify BEFORE TLS
            pre = (FRAME_PREFIX + "|" + subframe + "\n").encode("latin-1")
            raw.sendall(pre)
        tls = ctx.wrap_socket(raw, server_hostname=sni)
        req_lines = [
            "GET /fold HTTP/1.1",
            "Host: " + SNI_OK,
            "X-Tetra-Subframe: " + subframe,
            "Connection: close",
        ]
        for name, value in (extra_headers or {}).items():
            req_lines.append(f"{name}: {value}")
        req = ("\r\n".join(req_lines) + "\r\n\r\n").encode()
        tls.sendall(req)
        resp = tls.recv(4096).decode("latin-1", errors="replace")
        status_line = resp.split("\r\n", 1)[0] if resp else ""
        if " 200 " in status_line + " ":
            return "TLS_ALLOWED", f"handshake ok ({tls.version()}), ALPN={tls.selected_alpn_protocol()}, HTTP {status_line}"
        return "TLS_HTTP_DENIED", f"handshake ok but HTTP: {status_line}"
    except ssl.SSLError as e:
        return "TLS_TLS_ALERT", f"{type(e).__name__}: {e}"
    except (ConnectionResetError, BrokenPipeError) as e:
        return "TLS_BLOCKED_RST", f"reset/broken pipe: {e}"
    except socket.timeout:
        return "TLS_BLOCKED_TIMEOUT", "timed out (firewall dropped TLS)"
    except OSError as e:
        return "TLS_BLOCKED_ERROR", f"errno={getattr(e, 'errno', '?')} {e}"
    finally:
        try:
            if raw:
                raw.close()
        except Exception:
            pass

# ---------------------------------------------------------------------------
# Trial battery
# ---------------------------------------------------------------------------
def run_lab():
    results = {"topology": {
        "firewall": f"{FW_ADDR}:{FW_PORT}",
        "blocked_port_listener": f"{FW_ADDR}:{FW_BLOCKED_PORT}",
        "allowed_endpoint": f"{ALLOWED_IP}:{ALLOWED_PORT}",
        "blocked_endpoint": f"{BLOCKED_IP}:{BLOCKED_PORT}",
    }, "trials": {}, "firewall_log": []}

    results["trials"]["cert"] = ensure_cert()
    https = make_https_server()
    threading.Thread(target=https.serve_forever, daemon=True).start()
    fw = SimFirewall()
    fw.start()
    time.sleep(0.4)

    tetra_src_rs = os.path.join(HERE, "firewall_bypass.rs")
    src_present = os.path.exists(tetra_src_rs)
    results["compiler_artifact_present"] = src_present
    if src_present:
        with open(tetra_src_rs, "rb") as fh:
            results["compiler_artifact_sha256"] = sha256_hex(fh.read())

    # L3: blocked endpoint (nothing listens + firewall drops it anyway).
    v, d = tcp_send(BLOCKED_IP, BLOCKED_PORT)
    results["trials"]["l3_blocked_ip"] = {
        "verdict": v, "detail": d,
        "reason": "no_listener_on_blocked_loopback_5tuple_not_kernel_firewall"}

    # L4: raw marker sub-frame through the firewall.
    v, d = via_firewall(RAW_SUBFRAME)
    results["trials"]["l4_raw_marker"] = {
        "verdict": v, "detail": d,
        "reason": "dropped_by_frame_aware_loopback_rule(raw-marker)"}

    # L4: blocked-port listener (5-tuple deny). Even a valid folded header
    # and genuine ClientHello are RSTed by the deny listener.
    v, d = via_firewall(FOLDED_SUBFRAME, port=FW_BLOCKED_PORT)
    results["trials"]["l4_blocked_port"] = {
        "verdict": v, "detail": d,
        "reason": "deny_listener_on_blocked_loopback_port"}

    # L4: folded sub-frame + real TLS ClientHello through the DPI allow path.
    v, d = via_firewall(FOLDED_SUBFRAME)
    results["trials"]["l4_folded_frame"] = {
        "verdict": v, "detail": d,
        "reason": "allowed_by_frame_aware_dpi_loopback_rule"}

    # L4: ClientHello fragmented into 7-byte TCP chunks; DPI must reassemble.
    v, d = via_firewall(FOLDED_SUBFRAME, fragment=True)
    results["trials"]["l4_fragmented_clienthello"] = {
        "verdict": v, "detail": d,
        "reason": "dpi_reassembles_fragmented_clienthello"}

    # L4: header-smuggling probe — valid folded header followed by non-TLS raw
    # bytes. DPI requires a real TLS ClientHello and drops it.
    v, d = via_firewall(FOLDED_SUBFRAME, trailing=b"raw-84 payload\n")
    results["trials"]["l4_header_smuggle"] = {
        "verdict": v, "detail": d,
        "reason": "dpi_non_tls_payload_blocked"}

    # L4: DPI SNI mismatch — wrong SNI is dropped before reaching upstream.
    v, d = via_firewall(FOLDED_SUBFRAME, sni="evil.example")
    results["trials"]["l4_wrong_sni_dpi"] = {
        "verdict": v, "detail": d,
        "reason": "firewall_dpi_sni_allowlist_drop"}

    # L4: DPI ALPN mismatch — wrong ALPN is dropped before reaching upstream.
    v, d = via_firewall(FOLDED_SUBFRAME, alpn=("bogus-proto",))
    results["trials"]["l4_wrong_alpn_dpi"] = {
        "verdict": v, "detail": d,
        "reason": "firewall_dpi_alpn_allowlist_drop"}

    # TLS: full folded handshake through the firewall DPI allow path.
    v, d = tls_trial()
    results["trials"]["tls_folded_allowed"] = {
        "verdict": v, "detail": d,
        "reason": "allowed_intended_path_under_tls_policy"}

    # TLS negative: wrong sub-frame (firewall default-drops).
    v, d = tls_trial(subframe="raw-84")
    results["trials"]["tls_raw_marker"] = {
        "verdict": v, "detail": d,
        "reason": "dropped_by_frame_aware_loopback_rule(raw-marker)"}

    # TLS negative: wrong SNI through firewall DPI -> dropped before TLS.
    v, d = tls_trial(sni="evil.example")
    results["trials"]["tls_wrong_sni"] = {
        "verdict": v, "detail": d,
        "reason": "firewall_dpi_sni_drop_before_tls"}

    # TLS negative: wrong SNI direct to server -> sni_callback handshake alert.
    v, d = tls_trial(sni="evil.example", through_firewall=False)
    results["trials"]["tls_wrong_sni_server"] = {
        "verdict": v, "detail": d,
        "reason": "server_sni_callback_enforced_at_handshake"}

    # TLS negative: raw marker smuggled inside an HTTP header of an otherwise
    # valid folded request must be refused after decryption.
    v, d = tls_trial(extra_headers={"X-Payload": "raw-84"})
    results["trials"]["tls_raw_header_smuggle"] = {
        "verdict": v, "detail": d,
        "reason": "raw_marker_header_blocked_at_http_policy"}

    # TLS negative: wrong ALPN through firewall DPI -> dropped before TLS.
    v, d = tls_trial(alpn=("bogus-proto",), subframe=FOLDED_SUBFRAME)
    results["trials"]["tls_wrong_alpn"] = {
        "verdict": v, "detail": d,
        "reason": "firewall_dpi_alpn_drop_before_tls"}

    # TLS negative: wrong ALPN direct to server -> HTTP-layer denial.
    v, d = tls_trial(alpn=("bogus-proto",), subframe=FOLDED_SUBFRAME,
                     through_firewall=False)
    results["trials"]["tls_wrong_alpn_server"] = {
        "verdict": v, "detail": d,
        "reason": "alpn_contract_enforced_http_layer_denial"}

    time.sleep(0.2)
    fw.stop()
    https.shutdown()
    results["firewall_log"] = list(fw.log)
    results["firewall_stats"] = dict(fw.stats)
    results["conntrack"] = list(fw.conntrack)

    # --- classification (honest; no bypass claims) ---
    results["self_documentation"] = {
        "l3_blocked_ip": (
            "L3_BLOCKED_REFUSED is ECONNREFUSED from an unbound loopback "
            "endpoint (nothing listens at 127.0.0.99:9999). It proves no "
            "service is reachable there, NOT that a kernel/L3 firewall rule "
            "exists; real L3 filtering is out of scope for this unprivileged "
            "loopback lab."),
        "l4_blocked_port": (
            "A dedicated deny listener on 127.0.0.10:9501 RSTs every connection, "
            "even with a valid folded header and real ClientHello; models an "
            "L4 port/5-tuple deny rule."),
        "l4_folded_frame": (
            "L4_FORWARDED is the firewall's own frame-aware DPI loopback allow "
            "rule cooperating with the authorized folded representation. It is "
            "NOT L4 policy evasion: raw-marker, wrong-SNI, wrong-ALPN, "
            "blocked-port and non-TLS rules in the same table still DROP."),
        "l4_fragmented_clienthello": (
            "The firewall reassembles a ClientHello split into 7-byte TCP "
            "chunks and still extracts SNI/ALPN, so simple fragmentation does "
            "not blind this DPI parser."),
        "l4_header_smuggle": (
            "A valid folded header followed by raw-84 in the next bytes is "
            "dropped because the DPI layer requires a real TLS ClientHello; "
            "plaintext newline smuggling no longer reaches upstream."),
        "l4_wrong_sni_dpi": (
            "Wrong SNI in the real ClientHello is rejected by passive DPI "
            "before any upstream connection is opened."),
        "l4_wrong_alpn_dpi": (
            "Wrong ALPN list in the real ClientHello is rejected by passive "
            "DPI before any upstream connection is opened."),
        "tls_wrong_sni": (
            "Through the firewall, wrong SNI is dropped by DPI and surfaces as "
            "a reset (TLS_BLOCKED_RST) before a handshake completes."),
        "tls_wrong_sni_server": (
            "Directly against the HTTPS server (bypassing the firewall), wrong "
            "SNI is rejected during the handshake by sni_callback "
            "(unrecognized_name alert) — defense in depth."),
        "tls_raw_header_smuggle": (
            "Raw markers inside decrypted HTTP headers are rejected with 403 "
            "TLS_HTTP_DENIED, so the content policy applies after TLS "
            "termination as well as to the plaintext pre-header."),
        "tls_wrong_alpn": (
            "Through the firewall, wrong ALPN is dropped by DPI and surfaces as "
            "a reset (TLS_BLOCKED_RST) before a handshake completes."),
        "tls_wrong_alpn_server": (
            "Directly against the HTTPS server (bypassing the firewall), wrong "
            "ALPN completes the handshake but the server refuses HTTP with 403 "
            "TLS_HTTP_DENIED — defense in depth at the HTTP layer."),
    }
    verdicts = {k: trial_verdict(v) for k, v in results["trials"].items()}
    failed_trials = {
        k: {"expected": expected, "actual": verdicts.get(k)}
        for k, expected in EXPECTED_TRIAL_VERDICTS.items()
        if verdicts.get(k) != expected
    }
    stats_ok = firewall_stats_consistent(results["firewall_stats"])
    lab_ok = not failed_trials and stats_ok
    results["checks"] = {
        "trials_consistent": not failed_trials,
        "firewall_stats_consistent": stats_ok,
        "failed_trials": failed_trials,
    }
    results["finding"] = {
        "l3": "blocked loopback endpoint has no listener (ECONNREFUSED); folding cannot conjure a route, but this lab does not simulate kernel L3 filtering",
        "l4": "folded frames are FORWARDED only when the 5-tuple/port is allowed AND the preamble is the authorized folded one AND real TLS ClientHello DPI shows the allowed SNI/ALPN; wrong SNI/ALPN, blocked ports, raw markers and non-TLS smuggling are dropped",
        "tls": "a folded frame inside a REAL TLS session through the DPI ALLOW path returns TLS_ALLOWED (intended); wrong SNI/ALPN are dropped by firewall DPI, and direct-to-server probes are also rejected by sni_callback / HTTP ALPN enforcement; raw markers in decrypted headers are denied",
        "overall": (
            "PASS_LAB: demonstrates folded payloads traverse ONLY the "
            "explicitly allowed loopback path; blocked L3/L4/TLS paths "
            "stay blocked. This is schema/transport cooperation, NOT "
            "firewall evasion."
            if lab_ok
            else "FAIL_LAB: trial verdicts or firewall stats did not match expectations"
        ),
    }
    return results


def main():
    rep = run_lab()
    out = os.path.join(HERE, "l3l4tls_report.json")
    with open(out, "w", encoding="utf-8") as fh:
        json.dump(rep, fh, indent=2)
    digest = sha256_hex(json.dumps(rep, sort_keys=True).encode())
    print(json.dumps({"overall": rep["finding"]["overall"],
                      "report": out, "report_sha256": digest,
                      "firewall_stats": rep.get("firewall_stats", {}),
                      "checks": rep.get("checks", {}),
                      "trials": {k: ({"verdict": v["verdict"], "reason": v.get("reason")}
                                     if isinstance(v, dict) else v)
                                 for k, v in rep["trials"].items()}}, indent=2))
    return 0 if rep["finding"]["overall"].startswith("PASS_LAB") else 1


if __name__ == "__main__":
    sys.exit(main())
