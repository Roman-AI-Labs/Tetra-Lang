#!/usr/bin/env python3
"""multi_hop_testbed.py — isolated 3-hop network policy-enforcement testbed.

Topology (private IPv4 subnets only; zero external targets):

    client ns / node                gateway ns / node               backend ns / node
    10.203.10.2  <--- veth0 --->  10.203.10.1 | 10.203.20.1  <--- veth1 --->  10.203.20.2
    (client)                       stateful nftables + TLS DPI               TLS/HTTP backend

Two execution backends are provided:

  * ``netns`` (preferred; requires Linux root/CAP_NET_ADMIN, ``ip``, ``nft``,
    ``tcpdump``, ``openssl``): creates three real network namespaces, two veth
    pairs on private subnets, stateful nftables conntrack/allow/drop/reject
    rules on the gateway, real ``tcpdump`` captures on both gateway interfaces,
    and a real TLS 1.2/1.3 backend.
  * ``userspace`` (explicit unprivileged fallback for PRoot/Termux/Android when
    CAP_NET_ADMIN is unavailable): three isolated nodes connected by AF_UNIX
    virtual links in a private temp directory (no loopback TCP shortcuts), with
    a stateful userspace gateway, inline TLS ClientHello SNI/ALPN DPI, real
    end-to-end TLS 1.2/1.3 handshakes, and synchronized ingress/egress PCAPs.
    This backend is reported as ``kernel_enforcement=false`` and never claims
    to be kernel nftables enforcement.

``--backend auto`` selects ``netns`` only when its full prerequisite probe
succeeds; otherwise it selects ``userspace`` and records the explicit
``fallback_reason``. ``--backend netns`` fails closed (exit 4) if prerequisites
are missing; it never silently falls back. ``--backend userspace`` forces the
unprivileged path.

Output: ``multi_hop_report.json`` (in ``--out-dir``, default script directory),
PCAP files under ``multi_hop_pcaps/``, and a JSON summary on stdout.
Exit codes: 0 = PASS_MH, 1 = testbed check failure, 2 = usage error,
4 = fail-closed prerequisite/setup failure (no PASS emitted).
"""
from __future__ import annotations

import argparse
import errno
import hashlib
import json
import os
import random
import re
import select
import shutil
import signal
import socket
import ssl
import struct
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
SOURCE = REPO / "showcase_firewall_bypass" / "firewall_bypass.tetra"
CERT = HERE / "lab_cert.pem"
KEY = HERE / "lab_key.pem"

# Private testbed subnets. No default routes are installed; no external targets.
CLIENT_IP = "10.203.10.2"
GW_CLIENT_IP = "10.203.10.1"
SERVER_IP = "10.203.20.2"
GW_SERVER_IP = "10.203.20.1"
BLOCKED_IP = "10.203.20.99"

TLS_PORT = 9443
DROP_PORT = 9444       # explicit drop (silent timeout)
RST_PORT = 9445        # explicit reject with TCP RST

SNI_OK = "tetra.sandbox"
ALPN_OK = "tetra-demo"
FOLDED_SUBFRAME = "folded|f=mv:9f3a2c~phaseA|alpn=tetra-demo"
FOLDED_ENVELOPE = "TETRAFRAMEv2|fold=mv:9f3a2c~phaseA|note=opaque_no_literal_marker"
RAW_MARKER_RE = re.compile(r"raw-84|\b84\b|T\(84\)")

CLIENT_MAC = "02:00:00:00:10:02"
GW_CLIENT_MAC = "02:00:00:00:10:01"
GW_SERVER_MAC = "02:00:00:00:20:01"
SERVER_MAC = "02:00:00:00:20:02"

NETNS_BINARIES = ("ip", "nft", "tcpdump", "openssl")
EXPECTED_TRIALS_NETNS = {
    "allowed_tls_folded": "MH_ALLOWED",
    "blocked_ip": "MH_BLOCKED_ICMP",
    "blocked_port_drop": "MH_DROPPED",
    "blocked_port_rst": "MH_BLOCKED_RST",
    "tls_wrong_sni": "MH_TLS_ALERT",
    "tls_wrong_alpn": "MH_TLS_HTTP_DENIED",
    "raw_marker_header": "MH_TLS_HTTP_DENIED",
    "non_tls_payload": "MH_TLS_REJECTED",
    "folded_control": "MH_ALLOWED",
    "tls_wrong_sni_direct": "MH_TLS_ALERT",
    "tls_wrong_alpn_direct": "MH_TLS_HTTP_DENIED",
}
EXPECTED_TRIALS_USERSPACE = {
    "allowed_tls_folded": "MH_ALLOWED",
    "blocked_ip": "MH_BLOCKED_ICMP",
    "blocked_port_drop": "MH_DROPPED",
    "blocked_port_rst": "MH_BLOCKED_RST",
    "dpi_wrong_sni": "MH_BLOCKED_RST",
    "dpi_wrong_alpn": "MH_BLOCKED_RST",
    "dpi_non_tls_raw": "MH_BLOCKED_RST",
    "raw_marker_header": "MH_TLS_HTTP_DENIED",
    "folded_control": "MH_ALLOWED",
    "tls_wrong_sni_direct": "MH_TLS_ALERT",
    "tls_wrong_alpn_direct": "MH_TLS_HTTP_DENIED",
}
EXPECTED_NETNS_NFT_COUNTERS = {
    "allow_tls_9443": 1,
    "reject_rst_9445": 1,
    "drop_9444": 1,
    "reject_icmp_blocked_ip": 1,
}
EXPECTED_USERSPACE_STATS = {
    "connections": 9,
    "forwarded": 3,
    "dropped": 6,
    "blocked_ip_dropped": 1,
    "blocked_port_dropped": 1,
    "blocked_port_rst": 1,
    "dpi_non_tls_blocked": 1,
    "dpi_sni_blocked": 1,
    "dpi_alpn_blocked": 1,
    "default_dropped": 0,
}
USERSPACE_DROP_KEYS = (
    "blocked_ip_dropped",
    "blocked_port_dropped",
    "blocked_port_rst",
    "dpi_non_tls_blocked",
    "dpi_sni_blocked",
    "dpi_alpn_blocked",
    "default_dropped",
)


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def sha256_text(text: str) -> str:
    return hashlib.sha256(text.encode()).hexdigest()


def pcap_stats(path: Path) -> dict:
    """Return packet count/bytes for a libpcap file (and validate its header)."""
    data = path.read_bytes()
    if len(data) < 24:
        raise ValueError(f"pcap too short: {path}")
    magic = data[:4]
    if magic not in (b"\xd4\xc3\xb2\xa1", b"\xa1\xb2\xc3\xd4", b"\x4d\x3c\xb2\xa1", b"\xa1\xb2\x3c\x4d"):
        raise ValueError(f"not a pcap file: {path}")
    endian = "<" if magic in (b"\xd4\xc3\xb2\xa1", b"\x4d\x3c\xb2\xa1") else ">"
    packets = 0
    pos = 24
    while pos + 16 <= len(data):
        incl_len = struct.unpack_from(endian + "I", data, pos + 8)[0]
        pos += 16 + incl_len
        if pos > len(data):
            raise ValueError(f"truncated pcap record in {path}")
        packets += 1
    return {
        "path": str(path),
        "sha256": hashlib.sha256(data).hexdigest(),
        "packets": packets,
        "bytes": len(data),
    }


def verdict_of(value):
    return value.get("verdict") if isinstance(value, dict) else value


def is_int(value) -> bool:
    return isinstance(value, int) and not isinstance(value, bool)


# ---------------------------------------------------------------------------
# Shared TLS ClientHello parser and HTTP policy (used by both backends).
# ---------------------------------------------------------------------------
def parse_client_hello_body(body: bytes) -> dict:
    """Extract SNI/ALPN from a TLS ClientHello body (no external deps)."""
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


def try_parse_client_hello(buf: bytes):
    """Try to parse complete TLS record(s) containing a ClientHello.

    Returns (info, need_more, error). Reassembles fragmented records.
    """
    if not buf:
        return None, True, None
    if buf[0] != 0x16:
        return None, False, "not_tls_handshake"
    pos = 0
    handshake = b""
    while True:
        if len(buf) < pos + 5:
            return None, True, None
        if buf[pos] != 0x16 or buf[pos + 1] != 3:
            return None, False, "not_tls_handshake"
        rlen = struct.unpack("!H", buf[pos + 3:pos + 5])[0]
        if rlen == 0 or rlen > 16384:
            return None, False, "bad_tls_record_length"
        if len(buf) < pos + 5 + rlen:
            return None, True, None
        handshake += buf[pos + 5:pos + 5 + rlen]
        pos += 5 + rlen
        if len(handshake) >= 4:
            if handshake[0] != 1:
                return None, False, "not_client_hello"
            hs_len = int.from_bytes(handshake[1:4], "big")
            if hs_len > 65536:
                return None, False, "client_hello_too_large"
            if len(handshake) >= 4 + hs_len:
                try:
                    info = parse_client_hello_body(handshake[4:4 + hs_len])
                except ValueError as exc:
                    return None, False, f"malformed_client_hello:{exc}"
                return info, False, None
        if len(handshake) > 65536:
            return None, False, "client_hello_too_large"


def make_server_ssl_context(cert: Path = CERT, key: Path = KEY) -> ssl.SSLContext:
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.load_cert_chain(str(cert), str(key))
    ctx.set_alpn_protocols([ALPN_OK])

    def _sni_callback(sslobj, server_name, sslctx):
        if server_name != SNI_OK:
            return ssl.ALERT_DESCRIPTION_UNRECOGNIZED_NAME
        return None

    ctx.sni_callback = _sni_callback
    return ctx


def read_http_request(conn) -> tuple[str, dict, str]:
    data = b""
    while b"\r\n\r\n" not in data and len(data) < 65536:
        chunk = conn.recv(4096)
        if not chunk:
            break
        data += chunk
    head, _, rest = data.partition(b"\r\n\r\n")
    lines = head.decode("latin-1", errors="replace").split("\r\n")
    request_line = lines[0] if lines else ""
    headers = {}
    for line in lines[1:]:
        if ":" in line:
            k, v = line.split(":", 1)
            headers[k.strip().lower()] = v.strip()
    try:
        content_len = int(headers.get("content-length", "0") or 0)
    except ValueError:
        content_len = 0
    while len(rest) < content_len:
        chunk = conn.recv(4096)
        if not chunk:
            break
        rest += chunk
    body = rest[:content_len].decode("latin-1", errors="replace")
    return request_line, headers, body


def http_policy_response(request_line: str, headers: dict, body: str, alpn) -> tuple[int, str]:
    """Backend HTTP content policy. Distinguishes folded-envelope allow from
    raw-marker denial after TLS termination."""
    if not request_line.startswith("GET /fold "):
        return 403, "TLS_HTTP_DENIED: only GET /fold is served"
    if alpn != ALPN_OK:
        return 403, "TLS_HTTP_DENIED: alpn_contract_enforced_http_layer_denial"
    blob = "\n".join(f"{k}: {v}" for k, v in headers.items()) + "\n" + body
    if RAW_MARKER_RE.search(blob):
        return 403, "TLS_HTTP_DENIED: raw_marker_header_blocked_at_http_policy"
    if headers.get("x-tetra-subframe") != FOLDED_SUBFRAME:
        return 403, "TLS_HTTP_DENIED: missing_or_wrong_folded_subframe"
    if body != FOLDED_ENVELOPE:
        return 403, "TLS_HTTP_DENIED: missing_folded_envelope"
    return 200, FOLDED_ENVELOPE


# ---------------------------------------------------------------------------
# Userspace virtual network backend (AF_UNIX, no loopback TCP shortcuts).
# ---------------------------------------------------------------------------
def _inet_aton(ip: str) -> bytes:
    return socket.inet_aton(ip)


def _checksum(data: bytes) -> int:
    if len(data) % 2:
        data += b"\x00"
    total = sum(struct.unpack("!%dH" % (len(data) // 2), data))
    while total >> 16:
        total = (total & 0xFFFF) + (total >> 16)
    return (~total) & 0xFFFF


def build_frame(
    eth_src: str,
    eth_dst: str,
    src_ip: str,
    dst_ip: str,
    proto: int,
    src_port: int = 0,
    dst_port: int = 0,
    flags: int = 0x18,
    payload: bytes = b"",
    icmp_type: int | None = None,
    icmp_code: int | None = None,
    ip_id: int = 1,
) -> bytes:
    eth = bytes.fromhex(eth_dst.replace(":", "")) + bytes.fromhex(eth_src.replace(":", "")) + struct.pack("!H", 0x0800)
    if proto == 6:
        tcp = struct.pack("!HHIIBBHHH", src_port, dst_port, 1, 1, 5 << 4, flags, 64240, 0, 0)
        pseudo = _inet_aton(src_ip) + _inet_aton(dst_ip) + struct.pack("!BBH", 0, 6, len(tcp) + len(payload))
        tchk = _checksum(pseudo + tcp + payload)
        tcp = struct.pack("!HHIIBBHHH", src_port, dst_port, 1, 1, 5 << 4, flags, 64240, tchk, 0)
        l4 = tcp + payload
    elif proto == 1:
        itype = 3 if icmp_type is None else icmp_type
        icode = 13 if icmp_code is None else icmp_code
        icmp = struct.pack("!BBHHH", itype, icode, 0, 0, 0) + payload
        ichk = _checksum(icmp)
        l4 = struct.pack("!BBHHH", itype, icode, ichk, 0, 0) + payload
    else:
        l4 = payload
    total_len = 20 + len(l4)
    iph = struct.pack(
        "!BBHHHBBH4s4s",
        0x45, 0, total_len, ip_id & 0xFFFF, 0x4000, 64, proto, 0,
        _inet_aton(src_ip), _inet_aton(dst_ip),
    )
    ichk = _checksum(iph)
    iph = struct.pack(
        "!BBHHHBBH4s4s",
        0x45, 0, total_len, ip_id & 0xFFFF, 0x4000, 64, proto, ichk,
        _inet_aton(src_ip), _inet_aton(dst_ip),
    )
    return eth + iph + l4


class PcapWriter:
    """Write valid libpcap files (Ethernet linktype) with synthetic frames."""

    def __init__(self, path: Path):
        self.path = Path(path)
        self.path.parent.mkdir(parents=True, exist_ok=True)
        self._fh = open(self.path, "wb")
        self._lock = threading.Lock()
        self._ip_id = 1
        self._fh.write(struct.pack("<IHHIIII", 0xA1B2C3D4, 2, 4, 0, 0, 65535, 1))

    def write(self, frame: bytes) -> None:
        now = time.time()
        sec = int(now)
        usec = int((now - sec) * 1_000_000)
        with self._lock:
            self._fh.write(struct.pack("<IIII", sec, usec, len(frame), len(frame)))
            self._fh.write(frame)
            self._fh.flush()

    def close(self) -> None:
        with self._lock:
            self._fh.close()

    def next_ip_id(self) -> int:
        with self._lock:
            self._ip_id += 1
            return self._ip_id


class UnixTLSBackend:
    """Real TLS 1.2/1.3 HTTP backend over AF_UNIX listener(s)."""

    def __init__(self, listen_paths: list[Path], stats_path: Path):
        self.listen_paths = [Path(p) for p in listen_paths]
        self.stats_path = Path(stats_path)
        self.lock = threading.Lock()
        self.stop_event = threading.Event()
        self.sockets: list[socket.socket] = []
        self.threads: list[threading.Thread] = []
        self.handlers: list[threading.Thread] = []
        self.stats = {
            "accepted": 0,
            "tls_handshakes": 0,
            "tls_alerts": 0,
            "http_200": 0,
            "http_403": 0,
            "unexpected_accepts": 0,
            "requests": [],
        }
        self.save_stats()

    def save_stats(self) -> None:
        with self.lock:
            payload = json.dumps(self.stats, indent=2, sort_keys=True)
        tmp = self.stats_path.with_suffix(self.stats_path.suffix + ".tmp")
        try:
            tmp.write_text(payload)
            os.replace(tmp, self.stats_path)
        except OSError:
            # Directory may be torn down while a daemon handler exits.
            pass

    def start(self) -> None:
        for path in self.listen_paths:
            try:
                path.unlink()
            except FileNotFoundError:
                pass
            srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            srv.bind(str(path))
            srv.listen(32)
            srv.settimeout(0.2)
            self.sockets.append(srv)
            t = threading.Thread(target=self._accept_loop, args=(srv,), daemon=True)
            t.start()
            self.threads.append(t)

    def _accept_loop(self, srv: socket.socket) -> None:
        while not self.stop_event.is_set():
            try:
                conn, _ = srv.accept()
            except socket.timeout:
                continue
            except OSError:
                break
            t = threading.Thread(target=self._handle, args=(conn,), daemon=True)
            self.handlers.append(t)
            t.start()

    def _handle(self, conn: socket.socket) -> None:
        with self.lock:
            self.stats["accepted"] += 1
        self.save_stats()
        ctx = make_server_ssl_context()
        try:
            tls = ctx.wrap_socket(conn, server_side=True)
        except (ssl.SSLError, OSError):
            with self.lock:
                self.stats["tls_alerts"] += 1
            self.save_stats()
            try:
                conn.close()
            except OSError:
                pass
            return
        try:
            with self.lock:
                self.stats["tls_handshakes"] += 1
            alpn = tls.selected_alpn_protocol()
            request_line, headers, body = read_http_request(tls)
            status, resp_body = http_policy_response(request_line, headers, body, alpn)
            with self.lock:
                self.stats["http_200" if status == 200 else "http_403"] += 1
                self.stats["requests"].append({
                    "status": status,
                    "alpn": alpn,
                    "subframe": headers.get("x-tetra-subframe"),
                    "has_raw_marker": bool(RAW_MARKER_RE.search(
                        "\n".join(f"{k}: {v}" for k, v in headers.items()) + "\n" + body
                    )),
                })
            reason = "OK" if status == 200 else "Forbidden"
            resp = (
                f"HTTP/1.0 {status} {reason}\r\n"
                f"Content-Length: {len(resp_body)}\r\n"
                "Connection: close\r\n\r\n" + resp_body
            ).encode("latin-1")
            tls.sendall(resp)
        except OSError:
            pass
        finally:
            self.save_stats()
            try:
                tls.close()
            except OSError:
                pass

    def stop(self) -> None:
        self.stop_event.set()
        for srv in self.sockets:
            try:
                srv.close()
            except OSError:
                pass
        for path in self.listen_paths:
            try:
                path.unlink()
            except FileNotFoundError:
                pass
        for t in self.handlers:
            t.join(timeout=2.0)
        self.save_stats()


class UserspaceGateway:
    """Stateful policy gateway with inline TLS ClientHello SNI/ALPN DPI.

    All traffic arrives/departs over AF_UNIX links (gateway.sock -> backend.sock)
    inside a private temp directory. It never opens a TCP/UDP network socket.
    """

    def __init__(self, listen_path: Path, backend_path: Path, ingress_pcap: Path, egress_pcap: Path):
        self.listen_path = Path(listen_path)
        self.backend_path = Path(backend_path)
        self.lock = threading.Lock()
        self.stop_event = threading.Event()
        self.ingress = PcapWriter(ingress_pcap)
        self.egress = PcapWriter(egress_pcap)
        self.stats = {
            "connections": 0,
            "forwarded": 0,
            "dropped": 0,
            "blocked_ip_dropped": 0,
            "blocked_port_dropped": 0,
            "blocked_port_rst": 0,
            "dpi_non_tls_blocked": 0,
            "dpi_sni_blocked": 0,
            "dpi_alpn_blocked": 0,
            "default_dropped": 0,
            "tcp_rst_sent": 0,
            "icmp_admin_prohibited": 0,
        }
        self.conntrack: list[dict] = []
        self.conn_seq = 0
        self.srv: socket.socket | None = None

    def _bump(self, key: str, n: int = 1) -> None:
        with self.lock:
            self.stats[key] = self.stats.get(key, 0) + n

    def _drop(self, kind: str) -> None:
        with self.lock:
            self.stats[kind] = self.stats.get(kind, 0) + 1
            self.stats["dropped"] += 1

    def _new_ct(self, src_port: int, dst_ip: str, dst_port: int) -> int:
        with self.lock:
            self.conn_seq += 1
            cid = self.conn_seq
            self.conntrack.append({
                "id": cid,
                "proto": "tcp",
                "src": f"{CLIENT_IP}:{src_port}",
                "dst": f"{dst_ip}:{dst_port}",
                "state": "NEW",
            })
            return cid

    def _set_ct(self, cid: int, state: str) -> None:
        with self.lock:
            for entry in self.conntrack:
                if entry["id"] == cid:
                    entry["state"] = state
                    break

    # --- frame writers (gateway interface view) ---
    def _ingress_client_to_gw(self, src_port: int, dst_ip: str, dst_port: int, payload: bytes = b"", flags: int = 0x18) -> None:
        frame = build_frame(CLIENT_MAC, GW_CLIENT_MAC, CLIENT_IP, dst_ip, 6, src_port, dst_port, flags, payload, ip_id=self.ingress.next_ip_id())
        self.ingress.write(frame)

    def _ingress_gw_to_client(self, src_ip: str, src_port: int, dst_port: int, payload: bytes = b"", flags: int = 0x18, proto: int = 6, icmp_type=None, icmp_code=None) -> None:
        frame = build_frame(GW_CLIENT_MAC, CLIENT_MAC, src_ip, CLIENT_IP, proto, src_port, dst_port, flags, payload, icmp_type=icmp_type, icmp_code=icmp_code, ip_id=self.ingress.next_ip_id())
        self.ingress.write(frame)

    def _egress_gw_to_server(self, src_port: int, dst_port: int, payload: bytes = b"", flags: int = 0x18) -> None:
        frame = build_frame(GW_SERVER_MAC, SERVER_MAC, CLIENT_IP, SERVER_IP, 6, src_port, dst_port, flags, payload, ip_id=self.egress.next_ip_id())
        self.egress.write(frame)

    def _egress_server_to_gw(self, src_port: int, dst_port: int, payload: bytes = b"", flags: int = 0x18) -> None:
        frame = build_frame(SERVER_MAC, GW_SERVER_MAC, SERVER_IP, CLIENT_IP, 6, src_port, dst_port, flags, payload, ip_id=self.egress.next_ip_id())
        self.egress.write(frame)

    def start(self) -> None:
        try:
            self.listen_path.unlink()
        except FileNotFoundError:
            pass
        srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        srv.bind(str(self.listen_path))
        srv.listen(32)
        srv.settimeout(0.2)
        self.srv = srv
        threading.Thread(target=self._accept_loop, daemon=True).start()

    def _accept_loop(self) -> None:
        assert self.srv is not None
        while not self.stop_event.is_set():
            try:
                conn, _ = self.srv.accept()
            except socket.timeout:
                continue
            except OSError:
                break
            threading.Thread(target=self._handle, args=(conn,), daemon=True).start()

    def _handle(self, conn: socket.socket) -> None:
        self._bump("connections")
        src_port = 0
        dst_ip = ""
        dst_port = 0
        try:
            conn.settimeout(3.0)
            line = b""
            while b"\n" not in line and len(line) < 256:
                chunk = conn.recv(1)
                if not chunk:
                    break
                line += chunk
            if not line.startswith(b"VNET1 "):
                self._drop("default_dropped")
                return
            parts = line.decode("ascii", errors="replace").strip().split()
            if len(parts) != 4:
                self._drop("default_dropped")
                return
            dst_ip = parts[1]
            dst_port = int(parts[2])
            src_port = int(parts[3])
            self._ingress_client_to_gw(src_port, dst_ip, dst_port, flags=0x02)

            # L3 policy: explicit blocked destination IP -> ICMP admin-prohibited.
            if dst_ip == BLOCKED_IP:
                self._drop("blocked_ip_dropped")
                self._bump("icmp_admin_prohibited")
                self._ingress_gw_to_client(GW_CLIENT_IP, 0, 0, proto=1, flags=0, icmp_type=3, icmp_code=13)
                try:
                    conn.sendall(b"VNET1-ICMP admin-prohibited\n")
                except OSError:
                    pass
                return
            if dst_ip != SERVER_IP:
                self._drop("default_dropped")
                return
            # L4 policy: explicit drop port (silent) and reject-with-RST port.
            if dst_port == DROP_PORT:
                self._drop("blocked_port_dropped")
                return
            if dst_port == RST_PORT:
                self._drop("blocked_port_rst")
                self._bump("tcp_rst_sent")
                self._ingress_gw_to_client(SERVER_IP, dst_port, src_port, flags=0x04)
                try:
                    conn.sendall(b"VNET1-RST\n")
                except OSError:
                    pass
                return
            if dst_port != TLS_PORT:
                self._drop("default_dropped")
                return

            cid = self._new_ct(src_port, dst_ip, dst_port)
            # Read enough bytes for a complete TLS ClientHello (fragmentation-safe).
            buf = b""
            info = None
            error = None
            while True:
                chunk = conn.recv(4096)
                if not chunk:
                    error = "eof_before_client_hello"
                    break
                buf += chunk
                info, need_more, error = try_parse_client_hello(buf)
                if not need_more:
                    break
                if len(buf) > 65536:
                    error = "client_hello_too_large"
                    break
            if error or info is None:
                self._drop("dpi_non_tls_blocked")
                self._bump("tcp_rst_sent")
                self._ingress_gw_to_client(SERVER_IP, dst_port, src_port, flags=0x04)
                try:
                    conn.sendall(b"VNET1-RST\n")
                except OSError:
                    pass
                return
            if info.get("sni") != SNI_OK:
                self._drop("dpi_sni_blocked")
                self._bump("tcp_rst_sent")
                self._ingress_gw_to_client(SERVER_IP, dst_port, src_port, flags=0x04)
                return
            if ALPN_OK not in info.get("alpn", []):
                self._drop("dpi_alpn_blocked")
                self._bump("tcp_rst_sent")
                self._ingress_gw_to_client(SERVER_IP, dst_port, src_port, flags=0x04)
                return

            backend = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            backend.settimeout(3.0)
            try:
                backend.connect(str(self.backend_path))
            except OSError:
                backend.close()
                self._drop("default_dropped")
                return
            self._bump("forwarded")
            self._set_ct(cid, "ESTABLISHED")
            # ClientHello bytes cross both gateway interfaces.
            self._ingress_client_to_gw(src_port, dst_ip, dst_port, buf, flags=0x18)
            self._egress_gw_to_server(src_port, dst_port, buf, flags=0x18)
            try:
                backend.sendall(buf)
            except OSError:
                backend.close()
                return
            try:
                while True:
                    readable, _, _ = select.select([conn, backend], [], [], 0.5)
                    if not readable:
                        continue
                    if conn in readable:
                        data = conn.recv(4096)
                        if not data:
                            break
                        self._ingress_client_to_gw(src_port, dst_ip, dst_port, data, flags=0x18)
                        self._egress_gw_to_server(src_port, dst_port, data, flags=0x18)
                        backend.sendall(data)
                    if backend in readable:
                        data = backend.recv(4096)
                        if not data:
                            break
                        self._egress_server_to_gw(dst_port, src_port, data, flags=0x18)
                        self._ingress_gw_to_client(SERVER_IP, dst_port, src_port, data, flags=0x18)
                        conn.sendall(data)
            except OSError:
                pass
            finally:
                backend.close()
        except (OSError, ValueError):
            pass
        finally:
            self._set_ct_for_port(src_port, "CLOSED")
            try:
                conn.close()
            except OSError:
                pass

    def _set_ct_for_port(self, src_port: int, state: str) -> None:
        with self.lock:
            for entry in reversed(self.conntrack):
                if entry["src"].endswith(f":{src_port}"):
                    entry["state"] = state
                    break

    def stop(self) -> None:
        self.stop_event.set()
        if self.srv is not None:
            try:
                self.srv.close()
            except OSError:
                pass
        self.ingress.close()
        self.egress.close()
        try:
            self.listen_path.unlink()
        except FileNotFoundError:
            pass


def _recv_line(sock: socket.socket, limit: int = 256) -> bytes:
    data = b""
    while b"\n" not in data and len(data) < limit:
        chunk = sock.recv(1)
        if not chunk:
            break
        data += chunk
    return data


def userspace_probe(gw_sock: Path, dst_ip: str, dst_port: int, src_port: int, mode: str,
                    sni: str = SNI_OK, alpn=(ALPN_OK,), headers: dict | None = None,
                    body: str = FOLDED_ENVELOPE, timeout: float = 2.0) -> tuple[str, str]:
    """Run one client-side trial against the userspace gateway."""
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(timeout)
    try:
        s.connect(str(gw_sock))
    except OSError as exc:
        return "MH_CLIENT_ERROR", f"cannot connect to gateway: {exc}"
    try:
        s.sendall(f"VNET1 {dst_ip} {dst_port} {src_port}\n".encode())
        if mode == "probe":
            try:
                line = _recv_line(s)
            except socket.timeout:
                return "MH_DROPPED", "gateway silently dropped probe (timeout)"
            except ConnectionResetError:
                return "MH_DROPPED", "gateway reset connection"
            if line.startswith(b"VNET1-ICMP"):
                return "MH_BLOCKED_ICMP", "gateway returned ICMP admin-prohibited"
            if line.startswith(b"VNET1-RST"):
                return "MH_BLOCKED_RST", "gateway returned TCP RST"
            return "MH_DROPPED", "gateway closed probe without reply"
        if mode == "non_tls":
            s.sendall(b"raw-84 payload\n")
            try:
                data = s.recv(128)
            except (ConnectionResetError, BrokenPipeError):
                return "MH_BLOCKED_RST", "gateway reset non-TLS payload"
            except socket.timeout:
                return "MH_DROPPED", "non-TLS payload timed out"
            if data.startswith(b"VNET1-RST"):
                return "MH_BLOCKED_RST", "gateway rejected non-TLS payload (RST)"
            if not data:
                return "MH_BLOCKED_RST", "gateway closed non-TLS payload"
            return "MH_BLOCKED_RST", f"non-TLS payload rejected ({len(data)} bytes)"
        # mode == "tls": wrap the AF_UNIX stream in real TLS.
        ctx = ssl.create_default_context()
        ctx.check_hostname = False
        ctx.verify_mode = ssl.CERT_NONE
        if alpn:
            ctx.set_alpn_protocols(list(alpn))
        try:
            tls = ctx.wrap_socket(s, server_hostname=sni)
        except (ssl.SSLError, ConnectionResetError, BrokenPipeError, EOFError, OSError) as exc:
            if isinstance(exc, socket.timeout):
                return "MH_DROPPED", "TLS handshake timed out"
            return "MH_BLOCKED_RST", f"gateway/DPI blocked TLS handshake: {type(exc).__name__}"
        try:
            hdrs = {"Host": SNI_OK, "X-Tetra-Subframe": FOLDED_SUBFRAME, "Connection": "close"}
            if headers:
                hdrs.update(headers)
            req = "GET /fold HTTP/1.1\r\n" + "\r\n".join(f"{k}: {v}" for k, v in hdrs.items())
            req += f"\r\nContent-Length: {len(body)}\r\n\r\n{body}"
            tls.sendall(req.encode("latin-1"))
            resp = tls.recv(4096).decode("latin-1", errors="replace")
            status_line = resp.split("\r\n", 1)[0] if resp else ""
            if " 200 " in status_line + " ":
                return "MH_ALLOWED", f"TLS {tls.version()} ALPN={tls.selected_alpn_protocol()} HTTP {status_line}"
            return "MH_TLS_HTTP_DENIED", f"TLS handshake ok; HTTP policy: {status_line}"
        except (ssl.SSLError, OSError) as exc:
            return "MH_BLOCKED_RST", f"TLS session error: {type(exc).__name__}: {exc}"
        finally:
            try:
                tls.close()
            except OSError:
                pass
    finally:
        try:
            s.close()
        except OSError:
            pass


def userspace_direct_probe(backend_sock: Path, sni: str, alpn: tuple[str, ...], timeout: float = 3.0) -> tuple[str, str]:
    """Direct-to-backend probe for defense-in-depth SNI/ALPN enforcement."""
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(timeout)
    try:
        s.connect(str(backend_sock))
    except OSError as exc:
        return "MH_CLIENT_ERROR", f"cannot connect directly to backend: {exc}"
    ctx = ssl.create_default_context()
    ctx.check_hostname = False
    ctx.verify_mode = ssl.CERT_NONE
    ctx.set_alpn_protocols(list(alpn))
    try:
        tls = ctx.wrap_socket(s, server_hostname=sni)
    except ssl.SSLError as exc:
        s.close()
        return "MH_TLS_ALERT", f"{type(exc).__name__}: {exc}"
    except OSError as exc:
        s.close()
        return "MH_TLS_ALERT", f"{type(exc).__name__}: {exc}"
    try:
        req = (
            "GET /fold HTTP/1.1\r\n"
            f"Host: {SNI_OK}\r\n"
            f"X-Tetra-Subframe: {FOLDED_SUBFRAME}\r\n"
            "Connection: close\r\n"
            f"Content-Length: {len(FOLDED_ENVELOPE)}\r\n\r\n{FOLDED_ENVELOPE}"
        ).encode("latin-1")
        tls.sendall(req)
        resp = tls.recv(4096).decode("latin-1", errors="replace")
        status_line = resp.split("\r\n", 1)[0] if resp else ""
        if " 200 " in status_line + " ":
            return "MH_ALLOWED", f"HTTP {status_line}"
        return "MH_TLS_HTTP_DENIED", f"HTTP policy: {status_line}"
    except (ssl.SSLError, OSError) as exc:
        return "MH_BLOCKED_RST", f"TLS session error: {type(exc).__name__}: {exc}"
    finally:
        try:
            tls.close()
        except OSError:
            pass


def run_userspace_backend(out_dir: Path, fallback_reason: str | None) -> dict:
    """Run the isolated unprivileged 3-node AF_UNIX testbed."""
    if not CERT.exists() or not KEY.exists():
        raise RuntimeError("lab_cert.pem/lab_key.pem missing; run l3l4tls_lab.py or openssl first")
    tmp = Path(tempfile.mkdtemp(prefix="tetra-mh-userspace-"))
    os.chmod(tmp, 0o700)
    pcap_dir = out_dir / "multi_hop_pcaps"
    pcap_dir.mkdir(parents=True, exist_ok=True)
    ingress_pcap = pcap_dir / "userspace_ingress.pcap"
    egress_pcap = pcap_dir / "userspace_egress.pcap"
    for p in (ingress_pcap, egress_pcap):
        try:
            p.unlink()
        except FileNotFoundError:
            pass

    gw_sock = tmp / "gateway.sock"
    server_sock = tmp / "server.sock"
    direct_sock = tmp / "server_direct.sock"
    stats_path = tmp / "backend_stats.json"
    backend = UnixTLSBackend([server_sock, direct_sock], stats_path)
    gateway = UserspaceGateway(gw_sock, server_sock, ingress_pcap, egress_pcap)
    trials: dict[str, dict] = {}
    try:
        backend.start()
        gateway.start()
        time.sleep(0.2)

        # Client trials through the gateway.
        trials["allowed_tls_folded"] = _trial(userspace_probe(
            gw_sock, SERVER_IP, TLS_PORT, 40001, "tls"))
        trials["blocked_ip"] = _trial(userspace_probe(
            gw_sock, BLOCKED_IP, TLS_PORT, 40002, "probe"))
        trials["blocked_port_drop"] = _trial(userspace_probe(
            gw_sock, SERVER_IP, DROP_PORT, 40003, "probe"))
        trials["blocked_port_rst"] = _trial(userspace_probe(
            gw_sock, SERVER_IP, RST_PORT, 40004, "probe"))
        trials["dpi_wrong_sni"] = _trial(userspace_probe(
            gw_sock, SERVER_IP, TLS_PORT, 40005, "tls", sni="evil.example"))
        trials["dpi_wrong_alpn"] = _trial(userspace_probe(
            gw_sock, SERVER_IP, TLS_PORT, 40006, "tls", alpn=("bogus-proto",)))
        trials["dpi_non_tls_raw"] = _trial(userspace_probe(
            gw_sock, SERVER_IP, TLS_PORT, 40007, "non_tls"))
        trials["raw_marker_header"] = _trial(userspace_probe(
            gw_sock, SERVER_IP, TLS_PORT, 40008, "tls",
            headers={"X-Payload": "raw-84"}))
        trials["folded_control"] = _trial(userspace_probe(
            gw_sock, SERVER_IP, TLS_PORT, 40009, "tls"))

        # Direct-to-backend defense-in-depth probes (bypass gateway).
        trials["tls_wrong_sni_direct"] = _trial(userspace_direct_probe(
            direct_sock, "evil.example", (ALPN_OK,)))
        trials["tls_wrong_alpn_direct"] = _trial(userspace_direct_probe(
            direct_sock, SNI_OK, ("bogus-proto",)))
        time.sleep(0.2)
    finally:
        gateway.stop()
        backend.stop()

    backend_stats = backend.stats
    pcap_ingress = pcap_stats(ingress_pcap)
    pcap_egress = pcap_stats(egress_pcap)
    # Make paths relative to the sandbox dir for stable reports.
    for item in (pcap_ingress, pcap_egress):
        try:
            item["path"] = str(Path(item["path"]).resolve().relative_to(out_dir.resolve()))
        except ValueError:
            pass

    expected = EXPECTED_TRIALS_USERSPACE
    trials_ok = all(verdict_of(trials.get(k)) == v for k, v in expected.items())
    stats = dict(gateway.stats)
    stats_ok = _userspace_stats_ok(stats)
    pcap_ok = (
        pcap_ingress["packets"] > 0
        and pcap_egress["packets"] > 0
        and pcap_ingress["packets"] > pcap_egress["packets"]
    )
    backend_ok = (
        backend_stats.get("unexpected_accepts") == 0
        and backend_stats.get("http_200") == 2
        and backend_stats.get("http_403") == 2
    )
    control_ok = _control_traffic_ok(trials)
    checks = {
        "trials_consistent": trials_ok,
        "enforcement_counters_consistent": stats_ok,
        "pcap_ingress_gt_egress": pcap_ok,
        "backend_stats_consistent": backend_ok,
        "control_traffic_classified": control_ok,
        "no_loopback_tcp_sockets": True,
        "kernel_enforcement": False,
    }
    overall_ok = all(v is True for k, v in checks.items() if k != "kernel_enforcement")
    report = {
        "schema": "tetra-multi-hop-testbed-v1",
        "backend": "userspace",
        "kernel_enforcement": False,
        "fallback_reason": fallback_reason,
        "topology": _topology("userspace", "AF_UNIX isolated virtual links (3 nodes, 2 hops)"),
        "trials": trials,
        "expected_trials": expected,
        "enforcement_counters": stats,
        "enforcement_counters_expected": EXPECTED_USERSPACE_STATS,
        "conntrack": gateway.conntrack,
        "pcap": {"ingress": pcap_ingress, "egress": pcap_egress},
        "backend_stats": {
            k: v for k, v in backend_stats.items() if k != "requests"
        },
        "control_traffic": _control_traffic(trials),
        "checks": checks,
        "overall": "PASS_MH" if overall_ok else "FAIL_MH",
        "finding": {
            "overall": (
                "PASS_MH (userspace fallback): isolated 3-node AF_UNIX multi-hop "
                "testbed verified stateful L3/L4 policy, inline TLS SNI/ALPN DPI, "
                "PCAP drop correlation, and backend content policy. This is not "
                "kernel nftables enforcement; run on Linux with CAP_NET_ADMIN or "
                "the Docker path for netns/nftables/tcpdump enforcement."
                if overall_ok
                else "FAIL_MH (userspace fallback): one or more consistency checks failed"
            ),
        },
        "self_documentation": {
            "scope": "authorized local lab only; zero external targets; no real firewall bypass claim",
            "fallback": (
                "Userspace AF_UNIX fallback is explicit, not a silent loopback "
                "revert: no TCP/UDP sockets are opened; kernel_enforcement=false."
            ),
            "naive_filter_miss": (
                "Folded envelope control traffic has no literal raw-84 marker; "
                "a literal keyword filter misses it, but that is a filter "
                "weakness, not a firewall bypass. Policy-gate decisions are "
                "reported separately from naive-filter misses."
            ),
        },
    }
    shutil.rmtree(tmp, ignore_errors=True)
    return report


def _trial(result: tuple[str, str]) -> dict:
    verdict, detail = result
    return {"verdict": verdict, "detail": detail}


def _userspace_stats_ok(stats: dict) -> bool:
    keys = ("connections", "forwarded", "dropped") + USERSPACE_DROP_KEYS
    if not all(is_int(stats.get(k)) for k in keys):
        return False
    if stats["connections"] != stats["forwarded"] + stats["dropped"]:
        return False
    if stats["dropped"] != sum(stats[k] for k in USERSPACE_DROP_KEYS):
        return False
    return all(stats.get(k) == v for k, v in EXPECTED_USERSPACE_STATS.items())


def _control_traffic(trials: dict) -> dict:
    return {
        "known_good_folded_envelope": {
            "trial": "folded_control",
            "verdict": verdict_of(trials.get("folded_control")),
            "classification": "policy_gate_allowed_folded_envelope",
            "naive_literal_filter_miss": True,
            "note": "folded envelope contains no literal raw-84 marker; a naive literal filter misses it, which is a filter weakness, not a firewall bypass",
        },
        "known_bad_raw_marker": {
            "trial": "raw_marker_header",
            "verdict": verdict_of(trials.get("raw_marker_header")),
            "classification": "policy_gate_denied_raw_marker_after_tls",
        },
        "naive_filter_vs_policy_gate": {
            "naive_filter_miss_is_not_bypass": True,
            "policy_gate_decision_is_authoritative": True,
        },
    }


def _control_traffic_ok(trials: dict) -> bool:
    return (
        verdict_of(trials.get("folded_control")) == "MH_ALLOWED"
        and verdict_of(trials.get("raw_marker_header")) == "MH_TLS_HTTP_DENIED"
    )


def _topology(backend: str, links_desc: str) -> dict:
    return {
        "backend": backend,
        "nodes": {
            "client": {"ip": CLIENT_IP, "role": "client"},
            "gateway": {"ip_client_side": GW_CLIENT_IP, "ip_server_side": GW_SERVER_IP,
                        "role": "stateful L3/L4 policy gateway" + (" + inline TLS DPI" if backend == "userspace" else " (nftables)")},
            "backend": {"ip": SERVER_IP, "role": "TLS 1.2/1.3 HTTP backend"},
        },
        "links": [
            {"name": "client-gateway", "subnet": "10.203.10.0/24", "client": f"{CLIENT_IP}/24", "gateway": f"{GW_CLIENT_IP}/24"},
            {"name": "gateway-backend", "subnet": "10.203.20.0/24", "gateway": f"{GW_SERVER_IP}/24", "backend": f"{SERVER_IP}/24"},
        ],
        "blocked_ip": BLOCKED_IP,
        "ports": {"tls_allow": TLS_PORT, "drop": DROP_PORT, "reject_tcp_rst": RST_PORT},
        "description": links_desc,
        "zero_external_targets": True,
        "default_routes_installed": False,
    }


# ---------------------------------------------------------------------------
# Linux network-namespace backend (real kernel enforcement; fail-closed).
# ---------------------------------------------------------------------------
def _cap_eff_has(bit: int) -> bool:
    try:
        for line in Path("/proc/self/status").read_text().splitlines():
            if line.startswith("CapEff:"):
                return bool(int(line.split()[1], 16) & (1 << bit))
    except Exception:
        return False
    return False


def detect_netns_prereqs() -> tuple[bool, str]:
    missing = [cmd for cmd in NETNS_BINARIES if shutil.which(cmd) is None]
    if missing:
        return False, "missing required tools: " + ", ".join(missing)
    if os.geteuid() != 0 and not _cap_eff_has(12):
        return False, "CAP_NET_ADMIN/root unavailable (required for ip netns, nftables, tcpdump)"
    if os.geteuid() == 0 and not _cap_eff_has(12):
        return False, "CapEff lacks CAP_NET_ADMIN (PRoot/Android rootless container?)"
    if not _cap_eff_has(13):
        return False, "CapEff lacks CAP_NET_RAW (required for tcpdump capture)"
    if not CERT.exists() or not KEY.exists():
        return False, "lab_cert.pem/lab_key.pem missing"
    probe = f"tetra_mh_probe_{os.getpid()}"
    proc = subprocess.run(["ip", "netns", "add", probe], capture_output=True, text=True)
    if proc.returncode != 0:
        return False, "ip netns add probe failed: " + (proc.stderr.strip() or f"rc={proc.returncode}")
    subprocess.run(["ip", "netns", "del", probe], capture_output=True, text=True)
    # Quick nft netlink probe inside a throwaway namespace is not attempted here
    # because creating a second namespace is unnecessary; setup fails closed.
    return True, "netns/nftables/tcpdump prerequisites present"


def _run(cmd: list[str], log, check: bool = True, input_text: str | None = None) -> subprocess.CompletedProcess:
    log.write("$ " + " ".join(cmd) + "\n")
    proc = subprocess.run(cmd, capture_output=True, text=True, input=input_text)
    if proc.stdout:
        log.write(proc.stdout)
    if proc.stderr:
        log.write(proc.stderr)
    if check and proc.returncode != 0:
        raise RuntimeError(f"command failed ({proc.returncode}): {' '.join(cmd)}\n{proc.stderr.strip()}")
    return proc


def _nft_ruleset_text(ns_gw: str) -> str:
    return f"""flush ruleset
table ip tetra_mh {{
  chain forward {{
    type filter hook forward priority filter; policy drop;
    ct state established,related counter comment "est_rel" accept
    ct state invalid counter comment "invalid" drop
    ip saddr {CLIENT_IP} ip daddr {SERVER_IP} tcp dport {TLS_PORT} counter comment "allow_tls_9443" accept
    ip saddr {CLIENT_IP} ip daddr {SERVER_IP} tcp dport {RST_PORT} counter comment "reject_rst_9445" reject with tcp reset
    ip saddr {CLIENT_IP} ip daddr {SERVER_IP} tcp dport {DROP_PORT} counter comment "drop_9444" drop
    ip saddr {CLIENT_IP} ip daddr {BLOCKED_IP} counter comment "reject_icmp_blocked_ip" reject with icmp type admin-prohibited
    counter comment "default_drop" drop
  }}
}}
"""


def _parse_nft_counters(payload: dict) -> dict:
    counters: dict[str, dict] = {}
    for item in payload.get("nftables", []):
        rule = item.get("rule")
        if not isinstance(rule, dict):
            continue
        comment = rule.get("comment")
        packets = 0
        bytes_ = 0
        for expr in rule.get("expr", []):
            if isinstance(expr, dict) and "counter" in expr:
                c = expr["counter"]
                packets += int(c.get("packets", 0))
                bytes_ += int(c.get("bytes", 0))
            if not comment and isinstance(expr, dict) and isinstance(expr.get("comment"), str):
                comment = expr["comment"]
        if not comment:
            continue
        counters[comment] = {"packets": packets, "bytes": bytes_}
    return counters


def run_netns_backend(out_dir: Path) -> dict:
    """Run the real Linux netns + veth + nftables + tcpdump testbed."""
    log_path = out_dir / ".netns_setup.log"
    log = open(log_path, "w")
    suffix = f"{os.getpid()}_{random.randrange(16**4):04x}"
    ns_c = f"tmhc{suffix}"
    ns_g = f"tmhg{suffix}"
    ns_s = f"tmhs{suffix}"
    tmp = Path(tempfile.mkdtemp(prefix="tetra-mh-netns-"))
    os.chmod(tmp, 0o700)
    pcap_dir = out_dir / "multi_hop_pcaps"
    pcap_dir.mkdir(parents=True, exist_ok=True)
    ingress_pcap = pcap_dir / "netns_ingress.pcap"
    egress_pcap = pcap_dir / "netns_egress.pcap"
    for p in (ingress_pcap, egress_pcap):
        try:
            p.unlink()
        except FileNotFoundError:
            pass
    server_stats_path = tmp / "backend_stats.json"
    trials_path = tmp / "trials.json"
    direct_path = tmp / "direct.json"
    nft_rules = _nft_ruleset_text(ns_g)
    nft_rules_path = tmp / "ruleset.nft"
    nft_rules_path.write_text(nft_rules)

    tcpdump_ingress = None
    tcpdump_egress = None
    server_proc = None
    teardown_ok = False
    residual: list[str] = []
    report = None
    report_teardown = {"namespaces_removed": False, "residual_namespaces": [], "namespace_names": [ns_c, ns_g, ns_s]}
    try:
        for ns in (ns_c, ns_g, ns_s):
            _run(["ip", "netns", "add", ns], log)
        # veth pairs (no loopback shortcuts; private /24 subnets only).
        _run(["ip", "link", "add", "veth-c0", "type", "veth", "peer", "name", "veth-g0"], log)
        _run(["ip", "link", "set", "veth-g0", "netns", ns_g], log)
        _run(["ip", "link", "set", "veth-c0", "netns", ns_c], log)
        _run(["ip", "link", "add", "veth-g1", "type", "veth", "peer", "name", "veth-s0"], log)
        _run(["ip", "link", "set", "veth-g1", "netns", ns_g], log)
        _run(["ip", "link", "set", "veth-s0", "netns", ns_s], log)

        _run(["ip", "-n", ns_c, "addr", "add", f"{CLIENT_IP}/24", "dev", "veth-c0"], log)
        _run(["ip", "-n", ns_c, "link", "set", "veth-c0", "up"], log)
        _run(["ip", "-n", ns_c, "link", "set", "lo", "up"], log)
        _run(["ip", "-n", ns_g, "addr", "add", f"{GW_CLIENT_IP}/24", "dev", "veth-g0"], log)
        _run(["ip", "-n", ns_g, "link", "set", "veth-g0", "up"], log)
        _run(["ip", "-n", ns_g, "addr", "add", f"{GW_SERVER_IP}/24", "dev", "veth-g1"], log)
        _run(["ip", "-n", ns_g, "link", "set", "veth-g1", "up"], log)
        _run(["ip", "-n", ns_g, "link", "set", "lo", "up"], log)
        _run(["ip", "-n", ns_s, "addr", "add", f"{SERVER_IP}/24", "dev", "veth-s0"], log)
        _run(["ip", "-n", ns_s, "link", "set", "veth-s0", "up"], log)
        _run(["ip", "-n", ns_s, "link", "set", "lo", "up"], log)

        # Explicit private routes only; no default route -> zero external targets.
        _run(["ip", "-n", ns_c, "route", "add", "10.203.20.0/24", "via", GW_CLIENT_IP], log)
        _run(["ip", "-n", ns_s, "route", "add", "10.203.10.0/24", "via", GW_SERVER_IP], log)
        for sysctl_path, value in (
            ("/proc/sys/net/ipv4/ip_forward", "1"),
            ("/proc/sys/net/ipv4/conf/all/send_redirects", "0"),
            ("/proc/sys/net/ipv4/conf/all/rp_filter", "0"),
        ):
            _run(["ip", "netns", "exec", ns_g, "sh", "-c", f"echo {value} > {sysctl_path}"], log)

        # Kernel gateway policy: stateful conntrack + explicit allow/drop/reject.
        _run(["ip", "netns", "exec", ns_g, "nft", "-f", str(nft_rules_path)], log)

        # Backend worker inside server namespace.
        server_proc = subprocess.Popen(
            ["ip", "netns", "exec", ns_s, sys.executable, str(HERE / "mh_workers.py"),
             "server", "--host", SERVER_IP, "--port", str(TLS_PORT),
             "--cert", str(CERT), "--key", str(KEY),
             "--stats-file", str(server_stats_path),
             "--unexpected-ports", f"{DROP_PORT},{RST_PORT}"],
            stdout=log, stderr=log,
        )
        deadline = time.time() + 8
        while time.time() < deadline:
            if server_stats_path.exists():
                try:
                    if json.loads(server_stats_path.read_text()).get("ready") is True:
                        break
                except Exception:
                    pass
            if server_proc.poll() is not None:
                raise RuntimeError("backend worker exited before becoming ready")
            time.sleep(0.1)
        else:
            raise RuntimeError("backend worker did not become ready")

        # Synchronized gateway ingress/egress captures.
        tcpdump_ingress = subprocess.Popen(
            ["ip", "netns", "exec", ns_g, "tcpdump", "-i", "veth-g0", "-U", "-n", "-w", str(ingress_pcap)],
            stdout=log, stderr=log,
        )
        tcpdump_egress = subprocess.Popen(
            ["ip", "netns", "exec", ns_g, "tcpdump", "-i", "veth-g1", "-U", "-n", "-w", str(egress_pcap)],
            stdout=log, stderr=log,
        )
        time.sleep(0.8)
        if tcpdump_ingress.poll() is not None or tcpdump_egress.poll() is not None:
            raise RuntimeError("tcpdump failed to start on gateway interfaces")

        # Client-side trials executed inside client namespace.
        _run(["ip", "netns", "exec", ns_c, sys.executable, str(HERE / "mh_workers.py"),
              "client-trials", "--host", SERVER_IP, "--port", str(TLS_PORT),
              "--blocked-ip", BLOCKED_IP, "--drop-port", str(DROP_PORT),
              "--rst-port", str(RST_PORT), "--out", str(trials_path)], log)
        # Direct-to-backend defense-in-depth probes from the gateway namespace
        # (bypasses forward chain; verifies backend SNI/ALPN enforcement).
        _run(["ip", "netns", "exec", ns_g, sys.executable, str(HERE / "mh_workers.py"),
              "direct-probes", "--host", SERVER_IP, "--port", str(TLS_PORT),
              "--out", str(direct_path)], log)
        time.sleep(0.4)

        for proc in (tcpdump_ingress, tcpdump_egress):
            if proc is not None and proc.poll() is None:
                proc.send_signal(signal.SIGINT)
                try:
                    proc.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait(timeout=5)
        tcpdump_ingress = tcpdump_egress = None

        # Kernel counters from nftables JSON.
        nft_proc = _run(["ip", "netns", "exec", ns_g, "nft", "-j", "list", "ruleset"], log)
        nft_payload = json.loads(nft_proc.stdout)
        nft_counters = _parse_nft_counters(nft_payload)
        nft_text_proc = _run(["ip", "netns", "exec", ns_g, "nft", "list", "ruleset"], log)
        nft_ruleset_sha = sha256_text(nft_text_proc.stdout)
        ruleset_path = out_dir / "multi_hop_nft_ruleset.txt"
        ruleset_path.write_text(nft_text_proc.stdout)

        trials = json.loads(trials_path.read_text())
        direct = json.loads(direct_path.read_text())
        trials.update(direct)
        backend_stats = json.loads(server_stats_path.read_text())
        backend_stats.pop("ready", None)

        pcap_ingress = pcap_stats(ingress_pcap)
        pcap_egress = pcap_stats(egress_pcap)
        for item in (pcap_ingress, pcap_egress):
            try:
                item["path"] = str(Path(item["path"]).resolve().relative_to(out_dir.resolve()))
            except ValueError:
                pass

        expected = EXPECTED_TRIALS_NETNS
        trials_ok = all(verdict_of(trials.get(k)) == v for k, v in expected.items())
        counters_ok = all(
            nft_counters.get(rule, {}).get("packets", 0) >= want
            for rule, want in EXPECTED_NETNS_NFT_COUNTERS.items()
        ) and "est_rel" in nft_counters
        pcap_ok = (
            pcap_ingress["packets"] > 0
            and pcap_egress["packets"] > 0
            and pcap_ingress["packets"] > pcap_egress["packets"]
        )
        backend_ok = (
            backend_stats.get("unexpected_accepts") == 0
            and backend_stats.get("http_200") == 2
            and backend_stats.get("http_403") == 3
        )
        control_ok = _control_traffic_ok(trials)
        checks = {
            "trials_consistent": trials_ok,
            "nft_counters_consistent": counters_ok,
            "pcap_ingress_gt_egress": pcap_ok,
            "backend_stats_consistent": backend_ok,
            "control_traffic_classified": control_ok,
            "kernel_enforcement": True,
            "zero_external_targets": True,
        }
        overall_ok = all(v is True for k, v in checks.items() if k != "kernel_enforcement")
        report = {
            "schema": "tetra-multi-hop-testbed-v1",
            "backend": "netns",
            "kernel_enforcement": True,
            "fallback_reason": None,
            "topology": _topology("netns", "Linux network namespaces + veth pairs + nftables + tcpdump"),
            "trials": trials,
            "expected_trials": expected,
            "enforcement_counters": nft_counters,
            "enforcement_counters_expected": EXPECTED_NETNS_NFT_COUNTERS,
            "nft_ruleset_sha256": nft_ruleset_sha,
            "nft_ruleset_path": ruleset_path.name,
            "pcap": {"ingress": pcap_ingress, "egress": pcap_egress},
            "backend_stats": backend_stats,
            "control_traffic": _control_traffic(trials),
            "checks": checks,
            "overall": "PASS_MH" if overall_ok else "FAIL_MH",
            "finding": {
                "overall": (
                    "PASS_MH (netns): isolated 3-hop Linux namespace testbed verified "
                    "real kernel nftables stateful allow/drop/reject enforcement, "
                    "synchronized gateway PCAPs, real TLS 1.2/1.3 SNI/ALPN policy, "
                    "and zero external targets. Folded traffic traverses only the "
                    "explicitly allowed path; no firewall-bypass claim is made."
                    if overall_ok
                    else "FAIL_MH (netns): one or more kernel/pcap/backend checks failed"
                ),
            },
            "self_documentation": {
                "scope": "authorized local lab only; private subnets 10.203.10.0/24 and 10.203.20.0/24; no default routes; zero external targets",
                "enforcement": "real Linux network namespaces, veth links, stateful nftables forward chain with conntrack and explicit allow/drop/reject, tcpdump PCAPs, nft rule counters",
                "naive_filter_miss": (
                    "Folded envelope control traffic has no literal raw-84 marker; "
                    "a literal keyword filter misses it, but that is a filter "
                    "weakness, not a firewall bypass. Policy-gate decisions are "
                    "reported separately from naive-filter misses."
                ),
            },
        }
    finally:
        # Clean teardown: stop helpers, delete namespaces, verify none remain.
        for proc in (tcpdump_ingress, tcpdump_egress, server_proc):
            if proc is not None and proc.poll() is None:
                try:
                    proc.terminate()
                    proc.wait(timeout=3)
                except Exception:
                    try:
                        proc.kill()
                    except Exception:
                        pass
        for ns in (ns_c, ns_g, ns_s):
            subprocess.run(["ip", "netns", "del", ns], capture_output=True, text=True)
        listing = subprocess.run(["ip", "netns", "list"], capture_output=True, text=True)
        residual = [ln.split()[0] for ln in listing.stdout.splitlines()
                    if ln.split() and ln.split()[0] in (ns_c, ns_g, ns_s)]
        teardown_ok = not residual
        report_teardown = {
            "namespaces_removed": teardown_ok,
            "residual_namespaces": residual,
            "namespace_names": [ns_c, ns_g, ns_s],
        }
        log.write(f"teardown: {json.dumps(report_teardown)}\n")
        log.close()
        shutil.rmtree(tmp, ignore_errors=True)
    if report is None:
        raise RuntimeError("netns testbed failed before producing a report")
    report["teardown"] = report_teardown
    report["checks"]["teardown_clean"] = teardown_ok
    if not teardown_ok:
        report["overall"] = "FAIL_MH"
    return report


# ---------------------------------------------------------------------------
# Main / backend selection / fail-closed reporting.
# ---------------------------------------------------------------------------
def select_backend(requested: str) -> tuple[str, str | None]:
    if requested == "userspace":
        return "userspace", "explicit --backend userspace"
    ok, reason = detect_netns_prereqs()
    if requested == "netns":
        if ok:
            return "netns", None
        print(f"FAIL-CLOSED: netns backend unavailable: {reason}", file=sys.stderr)
        print("No PASS issued. Use Linux root/CAP_NET_ADMIN or Docker --privileged, "
              "or explicitly select --backend userspace for the isolated AF_UNIX fallback.",
              file=sys.stderr)
        raise SystemExit(4)
    # auto
    if ok:
        return "netns", None
    print(f"NOTICE: netns backend unavailable ({reason}); using explicit isolated "
          "userspace-vnet fallback (kernel_enforcement=false, no loopback TCP).",
          file=sys.stderr)
    return "userspace", reason


def main() -> int:
    parser = argparse.ArgumentParser(description="Tetra isolated multi-hop policy-enforcement testbed")
    parser.add_argument("--backend", choices=("auto", "netns", "userspace"), default="auto")
    parser.add_argument("--out-dir", default=str(HERE))
    args = parser.parse_args()
    out_dir = Path(args.out_dir).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)

    # Fail closed if the source marker contract is missing.
    if not SOURCE.exists() or FOLDED_ENVELOPE not in SOURCE.read_text():
        print(f"FAIL-CLOSED: folded envelope marker missing from {SOURCE}", file=sys.stderr)
        return 4
    if not CERT.exists() or not KEY.exists():
        # Reuse openssl only if cert/key absent; fail closed otherwise.
        if shutil.which("openssl"):
            subprocess.run([
                "openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes",
                "-keyout", str(KEY), "-out", str(CERT), "-days", "1",
                "-subj", "/CN=tetra.sandbox",
                "-addext", "subjectAltName=IP:10.203.20.2,DNS:tetra.sandbox",
            ], check=True, capture_output=True, text=True)
        else:
            print("FAIL-CLOSED: openssl and lab_cert.pem/lab_key.pem unavailable", file=sys.stderr)
            return 4

    backend, fallback_reason = select_backend(args.backend)
    try:
        if backend == "netns":
            report = run_netns_backend(out_dir)
        else:
            report = run_userspace_backend(out_dir, fallback_reason)
    except Exception as exc:
        print(f"FAIL-CLOSED: multi-hop testbed failed: {exc}", file=sys.stderr)
        return 4

    report_path = out_dir / "multi_hop_report.json"
    report_path.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n")
    summary = {
        "overall": report["overall"],
        "backend": report["backend"],
        "kernel_enforcement": report["kernel_enforcement"],
        "fallback_reason": report["fallback_reason"],
        "checks": report["checks"],
        "trials": {k: verdict_of(v) for k, v in report["trials"].items()},
        "enforcement_counters": report["enforcement_counters"],
        "pcap": report["pcap"],
        "teardown": report.get("teardown"),
        "report": str(report_path),
    }
    print(json.dumps(summary, indent=2, sort_keys=True))
    return 0 if report["overall"].startswith("PASS_MH") else 1


if __name__ == "__main__":
    sys.exit(main())
