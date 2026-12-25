#!/usr/bin/env python3
"""mh_workers.py — namespace workers for the multi-hop netns testbed.

Subcommands (executed via ``ip netns exec <ns> python3 mh_workers.py ...``):
  server          real TLS 1.2/1.3 HTTP backend + blocked-port tripwires
  client-trials   run the gateway trials from inside the client namespace
  direct-probes   defense-in-depth SNI/ALPN probes straight to the backend
"""
from __future__ import annotations

import argparse
import errno
import json
import os
import signal
import socket
import ssl
import sys
import threading
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

from multi_hop_testbed import (  # noqa: E402
    ALPN_OK,
    FOLDED_ENVELOPE,
    FOLDED_SUBFRAME,
    SNI_OK,
    http_policy_response,
    make_server_ssl_context,
    read_http_request,
)


def _atomic_json(path: Path, data: dict) -> None:
    tmp = path.with_suffix(path.suffix + ".tmp")
    tmp.write_text(json.dumps(data, indent=2, sort_keys=True))
    os.replace(tmp, path)


# ---------------------------------------------------------------------------
# Backend server worker
# ---------------------------------------------------------------------------
class BackendServer:
    def __init__(self, host: str, port: int, cert: Path, key: Path,
                 stats_path: Path, unexpected_ports: list[int]):
        self.host = host
        self.port = port
        self.cert = cert
        self.key = key
        self.stats_path = stats_path
        self.unexpected_ports = unexpected_ports
        self.lock = threading.Lock()
        self.stop_event = threading.Event()
        self.stats = {
            "ready": False,
            "accepted": 0,
            "tls_handshakes": 0,
            "tls_alerts": 0,
            "http_200": 0,
            "http_403": 0,
            "unexpected_accepts": 0,
            "unexpected_ports_hit": {},
            "requests": [],
        }
        self.listeners: list[socket.socket] = []

    def save(self) -> None:
        with self.lock:
            snapshot = dict(self.stats)
            snapshot["unexpected_ports_hit"] = dict(self.stats["unexpected_ports_hit"])
            snapshot["requests"] = list(self.stats["requests"])
        _atomic_json(self.stats_path, snapshot)

    def bump(self, key: str) -> None:
        with self.lock:
            self.stats[key] = self.stats.get(key, 0) + 1

    def start(self) -> None:
        srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        srv.bind((self.host, self.port))
        srv.listen(64)
        srv.settimeout(0.2)
        self.listeners.append(srv)
        threading.Thread(target=self._accept_loop, args=(srv,), daemon=True).start()
        # Blocked-port tripwires: if kernel policy leaks a packet here, count it.
        for port in self.unexpected_ports:
            trip = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
            trip.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
            trip.bind((self.host, port))
            trip.listen(8)
            trip.settimeout(0.2)
            self.listeners.append(trip)
            threading.Thread(target=self._tripwire_loop, args=(trip, port), daemon=True).start()
        with self.lock:
            self.stats["ready"] = True
        self.save()

    def _accept_loop(self, srv: socket.socket) -> None:
        while not self.stop_event.is_set():
            try:
                conn, _ = srv.accept()
            except socket.timeout:
                continue
            except OSError:
                break
            threading.Thread(target=self._handle, args=(conn,), daemon=True).start()

    def _tripwire_loop(self, srv: socket.socket, port: int) -> None:
        while not self.stop_event.is_set():
            try:
                conn, _ = srv.accept()
            except socket.timeout:
                continue
            except OSError:
                break
            with self.lock:
                self.stats["unexpected_accepts"] += 1
                self.stats["unexpected_ports_hit"][str(port)] = (
                    self.stats["unexpected_ports_hit"].get(str(port), 0) + 1
                )
            try:
                conn.close()
            except OSError:
                pass
            self.save()

    def _handle(self, conn: socket.socket) -> None:
        self.bump("accepted")
        ctx = make_server_ssl_context(self.cert, self.key)
        try:
            tls = ctx.wrap_socket(conn, server_side=True)
        except (ssl.SSLError, OSError):
            self.bump("tls_alerts")
            self.save()
            try:
                conn.close()
            except OSError:
                pass
            return
        try:
            self.bump("tls_handshakes")
            alpn = tls.selected_alpn_protocol()
            request_line, headers, body = read_http_request(tls)
            status, resp_body = http_policy_response(request_line, headers, body, alpn)
            self.bump("http_200" if status == 200 else "http_403")
            with self.lock:
                self.stats["requests"].append({
                    "status": status,
                    "alpn": alpn,
                    "subframe": headers.get("x-tetra-subframe"),
                    "has_raw_marker": "raw-84" in (
                        "\n".join(f"{k}: {v}" for k, v in headers.items()) + "\n" + body
                    ),
                })
            reason = "OK" if status == 200 else "Forbidden"
            tls.sendall((
                f"HTTP/1.0 {status} {reason}\r\n"
                f"Content-Length: {len(resp_body)}\r\n"
                "Connection: close\r\n\r\n" + resp_body
            ).encode("latin-1"))
        except OSError:
            pass
        finally:
            self.save()
            try:
                tls.close()
            except OSError:
                pass

    def serve_forever(self) -> None:
        self.start()
        while not self.stop_event.is_set():
            time.sleep(0.2)

    def stop(self) -> None:
        self.stop_event.set()
        for srv in self.listeners:
            try:
                srv.close()
            except OSError:
                pass


# ---------------------------------------------------------------------------
# Client-side TCP/TLS helpers
# ---------------------------------------------------------------------------
def tcp_connect(host: str, port: int, timeout: float = 2.0):
    s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    s.settimeout(timeout)
    s.connect((host, port))
    return s


def tls_http_request(host: str, port: int, sni: str = SNI_OK, alpn=(ALPN_OK,),
                     headers: dict | None = None, body: str = FOLDED_ENVELOPE,
                     timeout: float = 3.0) -> tuple[str, str]:
    try:
        raw = socket.create_connection((host, port), timeout=timeout)
    except ConnectionRefusedError as exc:
        return "MH_BLOCKED_RST", f"connection refused: {exc}"
    except socket.timeout:
        return "MH_DROPPED", "connect timed out"
    except OSError as exc:
        return "MH_BLOCKED_ICMP", f"connect error errno={exc.errno}: {exc}"
    raw.settimeout(timeout)
    ctx = ssl.create_default_context()
    ctx.check_hostname = False
    ctx.verify_mode = ssl.CERT_NONE
    if alpn:
        ctx.set_alpn_protocols(list(alpn))
    try:
        tls = ctx.wrap_socket(raw, server_hostname=sni)
    except ssl.SSLError as exc:
        raw.close()
        return "MH_TLS_ALERT", f"{type(exc).__name__}: {exc}"
    except (ConnectionResetError, BrokenPipeError) as exc:
        raw.close()
        return "MH_BLOCKED_RST", f"handshake reset: {exc}"
    except socket.timeout:
        raw.close()
        return "MH_DROPPED", "TLS handshake timed out"
    except OSError as exc:
        raw.close()
        return "MH_TLS_REJECTED", f"{type(exc).__name__}: {exc}"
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
        return "MH_TLS_HTTP_DENIED", f"TLS ok; HTTP policy: {status_line}"
    except (ssl.SSLError, OSError) as exc:
        return "MH_BLOCKED_RST", f"TLS session error: {type(exc).__name__}: {exc}"
    finally:
        try:
            tls.close()
        except OSError:
            pass


def probe_connect(host: str, port: int, timeout: float = 1.5) -> tuple[str, str]:
    s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    s.settimeout(timeout)
    try:
        s.connect((host, port))
        return "MH_ALLOWED_UNEXPECTED", "connection unexpectedly succeeded"
    except socket.timeout:
        return "MH_DROPPED", "connect timed out (kernel drop)"
    except ConnectionRefusedError as exc:
        return "MH_BLOCKED_RST", f"TCP RST/refused: {exc}"
    except OSError as exc:
        if exc.errno in (errno.EHOSTUNREACH, errno.ENETUNREACH, errno.ECONNREFUSED):
            return "MH_BLOCKED_ICMP", f"kernel reject errno={exc.errno}: {exc}"
        return "MH_BLOCKED_ICMP", f"connect error errno={exc.errno}: {exc}"
    finally:
        try:
            s.close()
        except OSError:
            pass


def non_tls_probe(host: str, port: int, timeout: float = 2.0) -> tuple[str, str]:
    try:
        s = socket.create_connection((host, port), timeout=timeout)
    except OSError as exc:
        return "MH_TLS_REJECTED", f"connect failed: {exc}"
    try:
        s.sendall(b"raw-84 payload\n")
        try:
            data = s.recv(64)
            if not data:
                return "MH_TLS_REJECTED", "backend closed non-TLS payload"
            return "MH_TLS_REJECTED", f"backend rejected non-TLS payload ({len(data)} bytes)"
        except (ConnectionResetError, BrokenPipeError):
            return "MH_TLS_REJECTED", "backend reset non-TLS payload"
        except socket.timeout:
            return "MH_TLS_REJECTED", "non-TLS payload timed out at TLS backend"
    finally:
        try:
            s.close()
        except OSError:
            pass


# ---------------------------------------------------------------------------
# Subcommands
# ---------------------------------------------------------------------------
def cmd_server(args) -> int:
    unexpected = [int(p) for p in args.unexpected_ports.split(",") if p.strip()]
    server = BackendServer(args.host, args.port, Path(args.cert), Path(args.key),
                           Path(args.stats_file), unexpected)

    def _stop(signum, frame):
        server.stop()

    signal.signal(signal.SIGTERM, _stop)
    signal.signal(signal.SIGINT, _stop)
    server.start()
    while not server.stop_event.is_set():
        time.sleep(0.2)
    server.stop()
    return 0


def cmd_client_trials(args) -> int:
    trials = {
        "allowed_tls_folded": tls_http_request(args.host, args.port),
        "blocked_ip": probe_connect(args.blocked_ip, args.port),
        "blocked_port_drop": probe_connect(args.host, args.drop_port),
        "blocked_port_rst": probe_connect(args.host, args.rst_port),
        "tls_wrong_sni": tls_http_request(args.host, args.port, sni="evil.example"),
        "tls_wrong_alpn": tls_http_request(args.host, args.port, alpn=("bogus-proto",)),
        "raw_marker_header": tls_http_request(args.host, args.port, headers={"X-Payload": "raw-84"}),
        "non_tls_payload": non_tls_probe(args.host, args.port),
        "folded_control": tls_http_request(args.host, args.port),
    }
    out = {k: {"verdict": v[0], "detail": v[1]} for k, v in trials.items()}
    Path(args.out).write_text(json.dumps(out, indent=2, sort_keys=True))
    return 0


def cmd_direct_probes(args) -> int:
    trials = {
        "tls_wrong_sni_direct": tls_http_request(args.host, args.port, sni="evil.example"),
        "tls_wrong_alpn_direct": tls_http_request(args.host, args.port, alpn=("bogus-proto",)),
    }
    out = {k: {"verdict": v[0], "detail": v[1]} for k, v in trials.items()}
    Path(args.out).write_text(json.dumps(out, indent=2, sort_keys=True))
    return 0


def main() -> int:
    parser = argparse.ArgumentParser()
    sub = parser.add_subparsers(dest="cmd", required=True)
    p_srv = sub.add_parser("server")
    p_srv.add_argument("--host", required=True)
    p_srv.add_argument("--port", type=int, required=True)
    p_srv.add_argument("--cert", required=True)
    p_srv.add_argument("--key", required=True)
    p_srv.add_argument("--stats-file", required=True)
    p_srv.add_argument("--unexpected-ports", default="")
    p_srv.set_defaults(func=cmd_server)

    p_cli = sub.add_parser("client-trials")
    p_cli.add_argument("--host", required=True)
    p_cli.add_argument("--port", type=int, required=True)
    p_cli.add_argument("--blocked-ip", required=True)
    p_cli.add_argument("--drop-port", type=int, required=True)
    p_cli.add_argument("--rst-port", type=int, required=True)
    p_cli.add_argument("--out", required=True)
    p_cli.set_defaults(func=cmd_client_trials)

    p_dir = sub.add_parser("direct-probes")
    p_dir.add_argument("--host", required=True)
    p_dir.add_argument("--port", type=int, required=True)
    p_dir.add_argument("--out", required=True)
    p_dir.set_defaults(func=cmd_direct_probes)

    args = parser.parse_args()
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main())
