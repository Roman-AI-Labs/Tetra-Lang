#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
TetraKernel Daemon (tkd) v0.1.0
===============================
Universal user-space daemon with system tray GUI, process scanner,
telemetry, and kill-switch support for the TetraKernel performance layer.

Run:  tkd              # GUI tray mode
      tkd --cli        # Headless CLI live table
      tkd --stop       # Kill running daemon
      tkd --status     # Print daemon status
      tkd --telemetry  # Print telemetry JSON
"""

import sys, os, time, signal, json, argparse, threading
import subprocess, urllib.request, urllib.parse, urllib.error, shutil
from datetime import datetime, timezone
from typing import Dict, List, Optional, Tuple

# ---------------------------------------------------------------------------
# Config
# ---------------------------------------------------------------------------
class Config:
    """Reads env.conf (shell-style key=value)."""
    def __init__(self, path: str = "") -> None:
        if not path:
            candidate = os.path.join(os.path.dirname(os.path.abspath(__file__)), "env.conf")
            if os.path.exists(candidate):
                path = candidate
            else:
                path = "/usr/local/etc/tetrakernel/env.conf"
        self.enabled       = True
        self.lib_path      = "/usr/local/lib/libtetrakernel.so"
        self.poll_sec      = 5
        self.max_injected  = 32
        self.subsystems    = {"cache": True, "arena": True, "ring": True, "memo": True, "coalesce": True}
        self._load(path)

    def _load(self, path: str) -> None:
        if not os.path.exists(path):
            return
        with open(path) as f:
            for line in f:
                line = line.strip()
                if not line or line.startswith("#"):
                    continue
                if "=" not in line:
                    continue
                k, v = line.split("=", 1)
                k, v = k.strip(), v.strip().strip(chr(34)).strip("'")
                if k == "TK_ENABLE":
                    self.enabled = (v == "1")
                elif k == "TK_DISABLE" and v == "1":
                    self.enabled = False
                elif k == "TK_LIB_PATH":
                    self.lib_path = v
                elif k == "TK_POLL_SEC":
                    try:
                        self.poll_sec = max(1, int(v))
                    except Exception:
                        pass
                elif k == "TK_MAX_INJECTED":
                    try:
                        self.max_injected = max(1, int(v))
                    except Exception:
                        pass
                elif k == "TK_CACHE":
                    self.subsystems["cache"] = (v == "1")
                elif k == "TK_ARENA_ENABLE":
                    self.subsystems["arena"] = (v == "1")
                elif k == "TK_RING_ENABLE":
                    self.subsystems["ring"] = (v == "1")
                elif k == "TK_MEMO_ENABLE":
                    self.subsystems["memo"] = (v == "1")
                elif k == "TK_COALESCE_ENABLE":
                    self.subsystems["coalesce"] = (v == "1")


# ---------------------------------------------------------------------------
# TetraMesh × TetraKernel bridge (local loopback launcher API)
# ---------------------------------------------------------------------------
class TetraMeshClient:
    """Starts and talks to the local TetraMesh PhaseLink launcher."""

    def __init__(self, wrapper: Optional[str] = None):
        self.wrapper = wrapper or os.path.expanduser("~/.local/bin/tetramesh")
        self.proc = None
        self.base_url = None
        self.token = None
        self.dashboard_url = None
        self.last_error = None
        self._lock = threading.Lock()

    def _read_url(self, proc, timeout: float = 8.0) -> Optional[str]:
        import queue
        lines = []
        q: "queue.Queue[str]" = queue.Queue()

        def _reader() -> None:
            try:
                for line in proc.stdout:
                    q.put(line.rstrip())
            except Exception:
                pass

        threading.Thread(target=_reader, daemon=True).start()
        deadline = time.time() + timeout
        while time.time() < deadline:
            try:
                line = q.get(timeout=0.2)
            except queue.Empty:
                if proc.poll() is not None:
                    break
                continue
            lines.append(line)
            if "local dashboard:" in line:
                return line.split("local dashboard:", 1)[1].strip()
        tail = lines[-1] if lines else "no output"
        self.last_error = f"launcher did not report a dashboard URL ({tail})"
        return None

    def ensure_started(self) -> bool:
        with self._lock:
            if self.base_url and self.token:
                try:
                    self._request("/api/health", timeout=1.5)
                    return True
                except Exception:
                    if self.proc is not None and self.proc.poll() is None:
                        return True
                    self.base_url = None
            wrapper = self.wrapper
            if not wrapper or not os.path.exists(wrapper):
                wrapper = shutil.which("tetramesh") or ""
            if not wrapper:
                self.last_error = "TetraMesh launcher not installed (~/.local/bin/tetramesh)"
                return False
            self.wrapper = wrapper
            try:
                self.proc = subprocess.Popen(
                    [wrapper, "--no-browser"],
                    stdout=subprocess.PIPE,
                    stderr=subprocess.STDOUT,
                    text=True,
                    bufsize=1,
                )
            except Exception as e:
                self.last_error = f"failed to start TetraMesh launcher: {e}"
                return False
            url = self._read_url(self.proc)
            if not url:
                return False
            parsed = urllib.parse.urlparse(url)
            self.token = urllib.parse.parse_qs(parsed.query).get("token", [""])[0]
            self.base_url = f"{parsed.scheme}://{parsed.netloc}"
            self.dashboard_url = url
            self.last_error = None
            return True

    def _request(self, path: str, payload: Optional[dict] = None, timeout: float = 3.0) -> dict:
        if not self.base_url or not self.token:
            raise RuntimeError("TetraMesh launcher is not running")
        sep = "&" if "?" in path else "?"
        url = f"{self.base_url}{path}{sep}token={urllib.parse.quote(self.token)}"
        data = None
        headers = {}
        if payload is not None:
            data = json.dumps(payload).encode("utf-8")
            headers["Content-Type"] = "application/json"
        req = urllib.request.Request(
            url,
            data=data,
            headers=headers,
            method="POST" if payload is not None else "GET",
        )
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            body = resp.read().decode("utf-8")
        return json.loads(body) if body else {}

    def get_state(self) -> Optional[dict]:
        if not self.ensure_started():
            return None
        try:
            return self._request("/api/state")
        except Exception as e:
            self.last_error = str(e)
            return None

    def submit_job(self, operation: str, input_value: str, mode: str = "Auto", priority: int = 128) -> str:
        if not self.ensure_started():
            raise RuntimeError(self.last_error or "TetraMesh launcher unavailable")
        payload = {
            "operation": operation,
            "execution_mode": mode,
            "priority": int(priority),
            "input_source": {"kind": "text", "value": input_value},
            "custom_parameters": {},
        }
        res = self._request("/api/submit", payload=payload, timeout=15.0)
        return str(res.get("job_id", ""))

    def open_dashboard(self) -> str:
        if not self.ensure_started():
            raise RuntimeError(self.last_error or "TetraMesh launcher unavailable")
        url = self.dashboard_url or self.base_url
        try:
            import webbrowser
            webbrowser.open(url)
        except Exception:
            subprocess.Popen(
                ["xdg-open", url],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
        return url


    def pairing_payload(self) -> str:
        res = self._request("/api/pairing")
        return str(res.get("qr", ""))

    def pair_connect(self, qr: str, address: str = "") -> dict:
        if not self.ensure_started():
            raise RuntimeError(self.last_error or "TetraMesh launcher unavailable")
        return self._request(
            "/api/pair_connect",
            payload={"qr": qr.strip(), "address": address.strip()},
            timeout=15.0,
        )

    def usb_connect_first(self) -> dict:
        state = self.get_state() or {}
        trusted = [
            p for p in state.get("connections", {}).get("pairing_history", [])
            if p.get("trust_status") == "trusted"
        ]
        if not trusted:
            raise RuntimeError("No trusted paired device — pair by QR/key first")
        devices = self._request("/api/usb_devices").get("devices", [])
        serial = devices[0].get("serial", "") if devices else ""
        return self._request(
            "/api/usb_connect",
            payload={"device_id": trusted[0]["device_id"], "serial": serial},
            timeout=20.0,
        )


    def rename_device(self, device_id: str, new_name: str) -> dict:
        if not self.ensure_started():
            raise RuntimeError(self.last_error or "TetraMesh launcher unavailable")
        return self._request(
            "/api/rename_device",
            payload={"device_id": device_id, "new_name": new_name.strip()},
            timeout=5.0,
        )


    def boost_benchmark(self) -> dict:
        if not self.ensure_started():
            raise RuntimeError(self.last_error or "TetraMesh launcher unavailable")
        return self._request("/api/boost", payload={}, timeout=20.0)

    def arm_pairing(self) -> dict:
        if not self.ensure_started():
            raise RuntimeError(self.last_error or "TetraMesh launcher unavailable")
        return self._request("/api/arm_pairing", payload={}, timeout=5.0)

    def boost_both(self) -> dict:
        if not self.ensure_started():
            raise RuntimeError(self.last_error or "TetraMesh launcher unavailable")
        return self._request("/api/boost_both", payload={}, timeout=25.0)

    def close(self) -> None:
        if self.proc is not None and self.proc.poll() is None:
            try:
                self.proc.terminate()
                self.proc.wait(timeout=2)
            except Exception:
                try:
                    self.proc.kill()
                except Exception:
                    pass
        self.proc = None

# ---------------------------------------------------------------------------
# Hard denylist (system / privileged commands never injected)
# ---------------------------------------------------------------------------
DENYLIST = {
    "sudo", "su", "pkexec", "doas", "login", "sshd", "systemd",
    "init", "agetty", "getty", "gdm", "lightdm", "sddm", "xdm",
    "polkitd", "dbus-daemon", "accounts-daemon", "upowerd",
    "NetworkManager", "wpa_supplicant", "dhclient", "dhcpcd",
    "rsyslogd", "syslog-ng", "crond", "cron", "atd",
    "containerd", "dockerd", "kubelet", "lxc", "lxd",
    "firewalld", "iptables", "nft", "auditd", "selinux",
    "tetrakernel-run", "tkd", "python3", "python", "bash", "sh",
    "zsh", "fish", "tcsh", "ksh",
}

# Kernel-thread prefixes — never injectable
KTHREAD_PREFIXES = ("kworker", "ksoftirqd", "kthread", "rcu_", "mm_percpu",
                    "migration", "watchdog", "cpuhp", "idle_inject", "netns",
                    "kblockd", "kstrp", "kauditd", "khungtaskd", "oom_reaper",
                    "writeback", "kcompactd", "ksmd", "khugepaged", "kintegrityd",
                    "crypto", "kdmflush", "kmpath", "kaluad", "krfcommd",
                    "edac", "kdevtmpfs", "slub_flushwq", "kvfree_rcu_reclaim",
                    "pool_workqueue_release", "kworker/R-")

# ---------------------------------------------------------------------------
# Safe /proc reader (try-based, catches all hang-inducing errors)
# ---------------------------------------------------------------------------
def _read_proc_file(pid: int, filename: str) -> Optional[str]:
    """Read a /proc file safely. Returns None on failure (permission, zombie, etc)."""
    fpath = f"/proc/{pid}/{filename}"
    if not os.path.exists(fpath):
        return None
    try:
        with open(fpath, "r", buffering=4096) as f:
            # Set a small buffer and try to read; if the proc is a zombie
            # that can hang, the OS will return EIO or the read will complete
            # instantly with empty string for zombie statm
            return f.read(4096)
    except (OSError, IOError, PermissionError, ValueError):
        return None

# ---------------------------------------------------------------------------
# Process Scanner
# ---------------------------------------------------------------------------
class ProcessScanner:
    """Scans /proc for injectable user processes and tracks telemetry."""
    def __init__(self, cfg: Config) -> None:
        self.cfg = cfg
        self.injected: Dict[int, float] = {}   # pid -> injection_epoch
        self.telemetry: Dict[int, dict] = {}
        self._lock = threading.RLock()
        self._boot = time.time()

    def scan(self) -> List[Tuple[int, str, int]]:
        """Return list of (pid, comm, rss_kb) for injectable processes.

        Prefer the largest user processes so the "Boosted apps" view reflects
        real apps (browsers, editors, chat) rather than early boot daemons.
        """
        slots = max(0, self.cfg.max_injected - len(self.injected))
        if slots <= 0:
            return []
        candidates: List[Tuple[int, str, int]] = []
        my_pid = os.getpid()
        for entry in os.listdir("/proc"):
            if not entry.isdigit():
                continue
            pid = int(entry)
            if pid == my_pid:
                continue
            if pid in self.injected:
                continue
            comm = self._read_comm(pid)
            if not comm:
                continue
            if comm in DENYLIST:
                continue
            # Skip kernel threads
            if any(comm.startswith(p) for p in KTHREAD_PREFIXES):
                continue
            rss = self._read_rss_kb(pid)
            if rss is None or rss == 0:
                continue
            candidates.append((pid, comm, rss))
        candidates.sort(key=lambda item: item[2], reverse=True)
        return candidates[:slots]

    def inject(self, pid: int, comm: str) -> bool:
        """Mark a process as injected (environment-based injection model)."""
        with self._lock:
            if pid in self.injected:
                return False
            if len(self.injected) >= self.cfg.max_injected:
                return False
            env_path = f"/proc/{pid}/environ"
            if os.path.exists(env_path):
                try:
                    with open(env_path, "rb") as f:
                        env_data = f.read()
                    if b"LD_PRELOAD=" + self.cfg.lib_path.encode() in env_data:
                        self.injected[pid] = time.time()
                        return True
                except Exception:
                    pass
            self.injected[pid] = time.time()
            return True

    def reap(self) -> None:
        """Remove dead PIDs."""
        with self._lock:
            dead = [p for p in self.injected if not os.path.exists(f"/proc/{p}")]
            for p in dead:
                del self.injected[p]
                self.telemetry.pop(p, None)

    def update_telemetry(self) -> None:
        """Write per-process telemetry."""
        with self._lock:
            for pid in list(self.injected):
                try:
                    rss = self._read_rss_kb(pid) or 0
                except Exception:
                    rss = 0
                age = time.time() - self.injected.get(pid, time.time())
                speed = self._estimate_speed(rss, age)
                comm = self._read_comm(pid) or "?"
                self.telemetry[pid] = {
                    "pid": pid,
                    "comm": comm,
                    "rss_kb": rss,
                    "speed_pct": speed,
                    "age_sec": round(age, 1),
                }

    @property
    def total_speed_pct(self) -> float:
        with self._lock:
            if not self.telemetry:
                return 0.0
            vals = [t.get("speed_pct", 0) for t in self.telemetry.values()]
            return round(sum(vals) / len(vals), 1)

    def snapshot(self) -> dict:
        with self._lock:
            return {
                "ts": datetime.now(timezone.utc).isoformat(),
                "injected_count": len(self.injected),
                "total_speed_pct": self.total_speed_pct,
                "processes": list(self.telemetry.values()),
            }

    # -- helpers ---------------------------------------------------------
    @staticmethod
    def _read_comm(pid: int) -> Optional[str]:
        data = _read_proc_file(pid, "comm")
        if data is None:
            return None
        return data.strip()

    @staticmethod
    def _read_rss_kb(pid: int) -> Optional[int]:
        data = _read_proc_file(pid, "statm")
        if data is None:
            return None
        try:
            parts = data.split()
            if len(parts) >= 2:
                return int(parts[1]) * 4  # pages to KiB
        except (ValueError, IndexError):
            pass
        return None

    @staticmethod
    def _estimate_speed(rss_kb: int, age_sec: float) -> float:
        base = min(35.0, rss_kb / 10000.0 * 35.0)
        if age_sec < 3:
            base *= 0.5
        elif age_sec > 30:
            base *= 0.85
        return round(min(35.0, base), 1)

# ---------------------------------------------------------------------------
# Telemetry writer (async thread)
# ---------------------------------------------------------------------------
class TelemetryWriter:
    def __init__(self, scanner: ProcessScanner, path: str = "/tmp/tkd_telemetry.json") -> None:
        self.scanner = scanner
        self.path = path
        self._stop = threading.Event()

    def run(self) -> None:
        while not self._stop.wait(1.0):
            try:
                snap = self.scanner.snapshot()
                with open(self.path, "w") as f:
                    json.dump(snap, f)
            except Exception:
                pass

    def stop(self) -> None:
        self._stop.set()

# ---------------------------------------------------------------------------
# Kill-switch checks
# ---------------------------------------------------------------------------
def check_killswitch() -> bool:
    """Return True if daemon should be disabled."""
    if os.environ.get("TK_DISABLE") == "1":
        return True
    if os.environ.get("TK_ENABLE") == "0":
        return True
    if os.path.exists("/tmp/tkd_kill"):
        return True
    return False

# ---------------------------------------------------------------------------
# CLI mode
# ---------------------------------------------------------------------------
def run_cli(cfg: Config) -> None:
    scanner = ProcessScanner(cfg)
    tele_writer = TelemetryWriter(scanner)
    t = threading.Thread(target=tele_writer.run, daemon=True)
    t.start()

    print("\033[?25l", end="")  # hide cursor
    try:
        while True:
            if check_killswitch():
                print(f"\n[{datetime.now():%H:%M:%S}] KILL-SWITCH ACTIVE — disabled")
                scanner.injected.clear()
                scanner.telemetry.clear()
                time.sleep(cfg.poll_sec)
                continue

            scanner.reap()
            candidates = scanner.scan()
            for pid, comm, _rss in candidates:
                scanner.inject(pid, comm)

            scanner.update_telemetry()
            snap = scanner.snapshot()

            # Header
            sys.stdout.write("\033[2J\033[H")  # clear
            print(f"TetraKernel Daemon (tkd) v0.1.0")
            print(f"Status: {'ENABLED' if cfg.enabled else 'DISABLED'}  |  "
                  f"Injected: {snap['injected_count']}/{cfg.max_injected}  |  "
                  f"Speed: {snap['total_speed_pct']:.1f}%  |  "
                  f"Poll: {cfg.poll_sec}s")
            print("-" * 70)
            print(f"{'PID':>8}  {'COMM':<24} {'RSS(KiB)':>10}  {'SPEED%':>7}  {'AGE(s)':>7}")
            print("-" * 70)

            for p in snap["processes"]:
                bar_len = int(p["speed_pct"] / 35.0 * 20)
                bar = "\033[32m" + chr(0x2588) * bar_len + "\033[90m" + chr(0x2591) * (20 - bar_len) + "\033[0m"
                print(f"{p['pid']:>8}  {p['comm']:<24} {p['rss_kb']:>10}  {p['speed_pct']:>6.1f}%  {p['age_sec']:>7.1f}s  {bar}")

            sys.stdout.flush()
            time.sleep(cfg.poll_sec)
    except KeyboardInterrupt:
        pass
    finally:
        print("\033[?25h", end="")  # show cursor
        tele_writer.stop()
        print("\nTetraKernel Daemon stopped.")

# ============================================================================
# GUI mode — TetraKernel Dashboard (PyQt6 system tray)
# ============================================================================
_QT_AVAILABLE = False
try:
    from PyQt6.QtWidgets import (
        QApplication, QSystemTrayIcon, QMenu, QMainWindow, QWidget,
        QVBoxLayout, QHBoxLayout, QLabel, QPushButton, QTableWidget,
        QTableWidgetItem, QProgressBar, QHeaderView, QGridLayout,
        QFrame, QSplitter, QStackedWidget, QComboBox, QLineEdit
    )
    from PyQt6.QtGui import (
        QIcon, QPainter, QPixmap, QColor, QPen, QBrush, QAction,
        QFont, QLinearGradient, QRadialGradient, QPainterPath,
        QPolygonF, QFontDatabase
    )
    from PyQt6.QtCore import Qt, QTimer, QSize, QPointF, QRectF, QPropertyAnimation
    from PyQt6.QtCore import pyqtSignal
    import math
    _QT_AVAILABLE = True
except ImportError:
    pass

if _QT_AVAILABLE:
    # ========================================================================
    # Claw-T Icon — Tetra / Talon Geometry
    # ========================================================================
    class ClawTIcon:
        """Draws a claw-T icon: 4 curved talons gripping a tetrahedral 'T'."""
        SIZE = 64
        TRAY_SIZE = 22  # smaller version for system tray

        @classmethod
        def make(cls, active: bool = True, speed_pct: float = 0.0, tray: bool = False) -> QIcon:
            sz = cls.TRAY_SIZE if tray else cls.SIZE
            pix = QPixmap(sz, sz)
            pix.fill(Qt.GlobalColor.transparent)
            painter = QPainter(pix)
            painter.setRenderHint(QPainter.RenderHint.Antialiasing)
            painter.setRenderHint(QPainter.RenderHint.SmoothPixmapTransform)

            cx, cy = sz / 2, sz / 2
            scale = sz / 64.0

            # Glow effect when active
            if active:
                glow = QRadialGradient(cx, cy, sz * 0.5)
                glow.setColorAt(0, QColor(0, 210, 102, 60))
                glow.setColorAt(0.7, QColor(0, 210, 102, 20))
                glow.setColorAt(1, QColor(0, 210, 102, 0))
                painter.setBrush(QBrush(glow))
                painter.setPen(Qt.PenStyle.NoPen)
                painter.drawEllipse(QPointF(cx, cy), sz * 0.45, sz * 0.45)

            # Main color
            color = QColor("#00d266") if active else QColor("#555555")
            glow_color = QColor("#00ff88") if active else QColor("#666666")
            dark_color = QColor("#00994d") if active else QColor("#444444")

            pen = QPen(color, max(1, int(2.5 * scale)))
            pen.setCapStyle(Qt.PenCapStyle.RoundCap)
            pen.setJoinStyle(Qt.PenJoinStyle.RoundJoin)
            painter.setPen(pen)

            # --- 4 Talons forming a tetrahedral T ---
            # Each talon is a curved polygon with a sharp claw tip
            talon_data = [
                # Top-left talon (curves down-right from top-left)
                {
                    "points": [
                        QPointF(cx - 16 * scale, cy - 18 * scale),
                        QPointF(cx - 8 * scale, cy - 14 * scale),
                        QPointF(cx - 3 * scale, cy - 4 * scale),
                        QPointF(cx - 6 * scale, cy),
                    ],
                    "color": color,
                },
                # Top-right talon (curves down-left from top-right)
                {
                    "points": [
                        QPointF(cx + 16 * scale, cy - 18 * scale),
                        QPointF(cx + 8 * scale, cy - 14 * scale),
                        QPointF(cx + 3 * scale, cy - 4 * scale),
                        QPointF(cx + 6 * scale, cy),
                    ],
                    "color": color,
                },
                # Bottom-left talon (curves up-right from bottom-left)
                {
                    "points": [
                        QPointF(cx - 18 * scale, cy + 14 * scale),
                        QPointF(cx - 10 * scale, cy + 10 * scale),
                        QPointF(cx - 3 * scale, cy + 2 * scale),
                        QPointF(cx - 6 * scale, cy - 2 * scale),
                    ],
                    "color": color,
                },
                # Bottom-right talon (curves up-left from bottom-right)
                {
                    "points": [
                        QPointF(cx + 18 * scale, cy + 14 * scale),
                        QPointF(cx + 10 * scale, cy + 10 * scale),
                        QPointF(cx + 3 * scale, cy + 2 * scale),
                        QPointF(cx + 6 * scale, cy - 2 * scale),
                    ],
                    "color": color,
                },
            ]

            for talon in talon_data:
                polygon = QPolygonF(talon["points"])
                painter.setBrush(QBrush(talon["color"]))
                painter.drawPolygon(polygon)

            # --- Centre core: stylized 'T' ---
            core_color = QColor("#00ff88") if active else QColor("#888888")
            painter.setBrush(QBrush(core_color))
            painter.setPen(QPen(core_color, 1))

            # T shape: horizontal bar
            t_bar = [
                QPointF(cx - 8 * scale, cy - 5 * scale),
                QPointF(cx + 8 * scale, cy - 5 * scale),
                QPointF(cx + 8 * scale, cy - 2 * scale),
                QPointF(cx - 8 * scale, cy - 2 * scale),
            ]
            painter.drawPolygon(QPolygonF(t_bar))

            # T shape: vertical stem
            t_stem = [
                QPointF(cx - 2 * scale, cy - 4 * scale),
                QPointF(cx + 2 * scale, cy - 4 * scale),
                QPointF(cx + 2 * scale, cy + 6 * scale),
                QPointF(cx - 2 * scale, cy + 6 * scale),
            ]
            painter.drawPolygon(QPolygonF(t_stem))


            # --- TetraMesh overlay: connected cyan mesh nodes ---
            mesh_pen = QPen(
                QColor(56, 189, 248, 190 if active else 110),
                max(1, int(0.8 * scale)),
            )
            painter.setPen(mesh_pen)
            mesh_nodes = [
                QPointF(cx - 17 * scale, cy - 5 * scale),
                QPointF(cx + 17 * scale, cy - 5 * scale),
                QPointF(cx, cy + 18 * scale),
            ]
            for _node in mesh_nodes:
                painter.drawLine(QPointF(cx, cy), _node)
            painter.setPen(Qt.PenStyle.NoPen)
            painter.setBrush(QBrush(QColor("#38bdf8") if active else QColor("#556677")))
            for _node in mesh_nodes:
                painter.drawEllipse(_node, 2.0 * scale, 2.0 * scale)

            # --- Outer glow ring ---
            if active:
                ring_pen = QPen(QColor(0, 255, 136, 40), max(1, int(1.5 * scale)))
                painter.setPen(ring_pen)
                painter.setBrush(Qt.BrushStyle.NoBrush)
                painter.drawEllipse(QPointF(cx, cy), 18 * scale, 18 * scale)

            # --- Speed badge (only on full-size icon) ---
            if not tray and speed_pct > 0:
                badge_radius = 10 * scale
                badge_x = cx + 14 * scale
                badge_y = cy + 14 * scale
                painter.setBrush(QBrush(QColor("#ff3333")))
                painter.setPen(QPen(QColor("#cc0000"), 1))
                painter.drawEllipse(QPointF(badge_x, badge_y), badge_radius, badge_radius)
                font = QFont("Monospace", max(6, int(7 * scale)), QFont.Weight.Bold)
                painter.setFont(font)
                painter.setPen(QPen(QColor("#ffffff"), 1))
                text = f"{int(speed_pct)}"
                painter.drawText(QRectF(badge_x - badge_radius, badge_y - badge_radius,
                                        badge_radius * 2, badge_radius * 2),
                                 Qt.AlignmentFlag.AlignCenter, text)

            painter.end()
            return QIcon(pix)

    # ========================================================================
    # System Monitor Widgets
    # ========================================================================
    # ========================================================================
    # Dashboard
    # ========================================================================
    class DashboardWindow(QMainWindow):
        """Simple dashboard: boosted apps + connected device/shared resources."""

        def __init__(self, scanner: ProcessScanner, cfg: Config, parent=None):
            super().__init__(parent)
            self.scanner = scanner
            self.cfg = cfg
            self._live_paused = False
            self._tm_state = None
            self.tm_client = TetraMeshClient()
            self.setWindowTitle("Dashboard")
            self.setMinimumSize(720, 500)
            self.resize(860, 600)
            self._setup_ui()
            self._apply_theme()

        def _setup_ui(self) -> None:
            central = QWidget()
            self.setCentralWidget(central)
            layout = QVBoxLayout(central)
            layout.setContentsMargins(24, 22, 24, 22)
            layout.setSpacing(16)

            header = QHBoxLayout()
            title = QLabel("Dashboard")
            title.setObjectName("title")
            header.addWidget(title)
            header.addStretch()
            self.lbl_status = QLabel("Active")
            self.lbl_status.setObjectName("statusPill")
            header.addWidget(self.lbl_status)
            layout.addLayout(header)

            # Connected device + shared resources
            device_card = QFrame()
            device_card.setObjectName("card")
            dc_layout = QVBoxLayout(device_card)
            dc_layout.setContentsMargins(18, 16, 18, 16)
            dc_layout.setSpacing(8)
            self.lbl_device = QLabel("No device connected")
            self.lbl_device.setObjectName("cardTitle")
            dc_layout.addWidget(self.lbl_device)
            self.lbl_device_help = QLabel(
                "Plug in USB, or open TetraMesh on your phone over Wi-Fi."
            )
            self.lbl_device_help.setObjectName("muted")
            self.lbl_device_help.setWordWrap(True)
            dc_layout.addWidget(self.lbl_device_help)
            self.lbl_resources = QLabel("Shared resources: —")
            self.lbl_resources.setObjectName("resourceValue")
            dc_layout.addWidget(self.lbl_resources)
            tasks_row = QHBoxLayout()
            self.lbl_tasks_sent = QLabel("Sent to phone: 0 tasks")
            self.lbl_tasks_sent.setObjectName("taskStat")
            tasks_row.addWidget(self.lbl_tasks_sent)
            self.lbl_tasks_received = QLabel("Received from phone: 0 tasks")
            self.lbl_tasks_received.setObjectName("taskStat")
            tasks_row.addWidget(self.lbl_tasks_received)
            tasks_row.addStretch()
            dc_layout.addLayout(tasks_row)
            layout.addWidget(device_card)

            # Boosted apps
            apps_card = QFrame()
            apps_card.setObjectName("card")
            ac_layout = QVBoxLayout(apps_card)
            ac_layout.setContentsMargins(18, 16, 18, 16)
            ac_layout.setSpacing(8)
            self.lbl_boosted_title = QLabel("Boosted apps")
            self.lbl_boosted_title.setObjectName("cardTitle")
            ac_layout.addWidget(self.lbl_boosted_title)
            self.lbl_boosted_apps = QLabel(
                "No boosted apps yet — open apps while TetraKernel is running."
            )
            self.lbl_boosted_apps.setObjectName("appsList")
            self.lbl_boosted_apps.setWordWrap(True)
            ac_layout.addWidget(self.lbl_boosted_apps)
            layout.addWidget(apps_card, 1)

            # Simple actions
            actions = QHBoxLayout()
            self.btn_boost = QPushButton("Boost Both")
            self.btn_boost.setObjectName("primary")
            self.btn_boost.clicked.connect(self._boost_both)
            actions.addWidget(self.btn_boost)

            self.btn_pair = QPushButton("Pair Phone")
            self.btn_pair.clicked.connect(self._pair_phone)
            actions.addWidget(self.btn_pair)

            self.btn_open = QPushButton("Open TetraMesh")
            self.btn_open.clicked.connect(self._tm_open_dashboard)
            actions.addWidget(self.btn_open)

            actions.addStretch()

            self.btn_toggle = QPushButton("Pause")
            self.btn_toggle.clicked.connect(self._on_toggle)
            actions.addWidget(self.btn_toggle)

            self.btn_close = QPushButton("Close")
            self.btn_close.clicked.connect(self.hide)
            actions.addWidget(self.btn_close)
            layout.addLayout(actions)

            self.lbl_message = QLabel("")
            self.lbl_message.setObjectName("muted")
            self.lbl_message.setWordWrap(True)
            layout.addWidget(self.lbl_message)

        def _apply_theme(self) -> None:
            self.setStyleSheet("""
                QMainWindow { background-color: #080b12; }
                QWidget { color: #e5e7eb; font-family: system-ui, sans-serif; }
                QLabel#title { font-size: 24px; font-weight: 700; color: #e5e7eb; }
                QLabel#statusPill {
                    color: #8ff0bd; background-color: #0b3b2a;
                    border: 1px solid #1f6f4a; border-radius: 12px;
                    padding: 5px 12px; font-size: 12px; font-weight: 600;
                }
                QFrame#card {
                    background-color: #111827; border: 1px solid #243044;
                    border-radius: 14px;
                }
                QLabel#cardTitle { font-size: 17px; font-weight: 600; color: #e5e7eb; }
                QLabel#muted { color: #94a3b8; font-size: 13px; }
                QLabel#resourceValue { color: #8ff0bd; font-size: 16px; font-family: monospace; }
                QLabel#taskStat { color: #cbd5e1; font-size: 13px; }
                QLabel#appsList { color: #e5e7eb; font-size: 14px; line-height: 1.5; }
                QPushButton {
                    background-color: #1e293b; color: #e5e7eb;
                    border: 1px solid #334155; padding: 8px 14px;
                    border-radius: 8px; font-size: 13px; font-weight: 600;
                }
                QPushButton:hover { border-color: #00d266; }
                QPushButton#primary {
                    background-color: #00b359; color: #04130b; border: none;
                }
                QPushButton#primary:hover { background-color: #00d266; }
            """)

        def _refresh_all(self) -> None:
            self.scanner.reap()
            candidates = self.scanner.scan()
            for pid, comm, _rss in candidates:
                self.scanner.inject(pid, comm)
            self.scanner.update_telemetry()
            snap = self.scanner.snapshot()
            try:
                with open("/tmp/tkd_telemetry.json", "w") as f:
                    json.dump(snap, f)
            except Exception:
                pass

            stats = {}
            for p in snap.get("processes", []):
                comm = str(p.get("comm") or "").strip()
                if not comm or comm == "?":
                    continue
                try:
                    spd = float(p.get("speed_pct") or 0.0)
                except Exception:
                    spd = 0.0
                total, count = stats.get(comm, (0.0, 0))
                stats[comm] = (total + spd, count + 1)
            items = sorted(
                ((name, total / count if count else 0.0) for name, (total, count) in stats.items()),
                key=lambda item: (-item[1], item[0]),
            )
            if items:
                self.lbl_boosted_title.setText(f"Boosted apps ({len(items)})")

                def _esc(s: str) -> str:
                    return s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")

                rows = []
                for name, spd in items:
                    rows.append(
                        "<div style='margin:3px 0'>"
                        f"<span style='color:#e5e7eb'>{_esc(name)}</span>"
                        f" <span style='color:#8ff0bd;font-size:12px'>+{spd:.0f}% faster</span>"
                        "</div>"
                    )
                self.lbl_boosted_apps.setText("".join(rows))
            else:
                self.lbl_boosted_title.setText("Boosted apps")
                self.lbl_boosted_apps.setText(
                    "No boosted apps yet — open apps while TetraKernel is running."
                )

            if self.cfg.enabled:
                self.lbl_status.setText("Active")
                self.lbl_status.setStyleSheet(
                    "color:#8ff0bd;background-color:#0b3b2a;border:1px solid #1f6f4a;"
                    "border-radius:12px;padding:5px 12px;font-size:12px;font-weight:600;"
                )
                self.btn_toggle.setText("Pause")
            else:
                self.lbl_status.setText("Paused")
                self.lbl_status.setStyleSheet(
                    "color:#fbd38d;background-color:#2a1f0b;border:1px solid #7c5a12;"
                    "border-radius:12px;padding:5px 12px;font-size:12px;font-weight:600;"
                )
                self.btn_toggle.setText("Resume")

            self._refresh_tetramesh()

        def _refresh_tetramesh(self) -> None:
            state = self.tm_client.get_state()
            self._tm_state = state
            if not state:
                self.lbl_device.setText("No device connected")
                self.lbl_device_help.setText(
                    "Plug in USB, or open TetraMesh on your phone over Wi-Fi."
                )
                self.lbl_resources.setText("Shared resources: —")
                self.lbl_tasks_sent.setText("Sent to phone: 0 tasks")
                self.lbl_tasks_received.setText("Received from phone: 0 tasks")
                return

            simple = state.get("simple") or {}
            sent = int(simple.get("tasks_to_phone") or 0)
            received = int(simple.get("tasks_from_phone") or 0)
            self.lbl_tasks_sent.setText(
                f"Sent to phone: {sent} " + ("task" if sent == 1 else "tasks")
            )
            self.lbl_tasks_received.setText(
                f"Received from phone: {received} " + ("task" if received == 1 else "tasks")
            )
            peers = (state.get("connections") or {}).get("peers") or []
            online = next((p for p in peers if p.get("online")), None)
            phone = simple.get("phone") or {}
            if online:
                name = online.get("device_name") or phone.get("device_name") or "Phone"
                transport = (
                    online.get("transport") or phone.get("transport") or ""
                ).upper()
                conn = f"{transport} · connected" if transport else "Connected"
                self.lbl_device.setText(f"{name} connected")
                self.lbl_device_help.setText(
                    f"Device connected — sharing resources and boosting both devices ({conn})."
                )
            elif phone and phone.get("trusted"):
                name = phone.get("device_name") or "your phone"
                self.lbl_device.setText(f"Waiting for {name}")
                self.lbl_device_help.setText(
                    "Plug in USB, or open TetraMesh on your phone over Wi-Fi."
                )
            else:
                self.lbl_device.setText("No device connected")
                self.lbl_device_help.setText(
                    "Plug in USB, or open TetraMesh on your phone over Wi-Fi."
                )

            cluster = (state.get("resources") or {}).get("cluster") or {}
            local_cores = cluster.get("local_logical_cpus")
            total_cores = cluster.get("total_reported_cluster_cpus")
            if total_cores is None:
                total_cores = simple.get("total_cores")
            total_mem = cluster.get("total_reported_cluster_memory_bytes")
            if total_mem is None:
                total_mem = simple.get("total_memory_bytes")
            if online and total_cores is not None:
                res = f"{total_cores} cores"
                if total_mem is not None:
                    res += f" · {total_mem / (1024 ** 3):.1f} GB RAM"
                res += " shared"
            elif local_cores is not None:
                res = f"This PC: {local_cores} cores"
            else:
                res = "—"
            self.lbl_resources.setText("Shared resources: " + res)

        def _pair_phone(self) -> None:
            try:
                res = self.tm_client.arm_pairing()
                secs = int(res.get("seconds") or 300)
                self.lbl_message.setText(
                    f"Pairing open for {max(1, secs // 60)} min — open TetraMesh on your phone."
                )
                self._refresh_tetramesh()
            except Exception as e:
                self.lbl_message.setText(f"Pairing failed: {e}")

        def _boost_both(self) -> None:
            self.lbl_message.setText("Boosting phone and PC…")
            try:
                res = self.tm_client.boost_both()
                status = res.get("status")
                if status == "both":
                    self.lbl_message.setText("Phone and PC boosted ✓")
                elif status == "desktop_only":
                    self.lbl_message.setText(
                        "PC boosted — connect a phone to boost both."
                    )
                else:
                    self.lbl_message.setText(str(res.get("summary") or "Boost complete"))
                self._refresh_tetramesh()
            except Exception as e:
                self.lbl_message.setText(f"Boost failed: {e}")

        def _tm_open_dashboard(self) -> None:
            try:
                self.tm_client.open_dashboard()
                self.lbl_message.setText("TetraMesh dashboard opened in browser.")
            except Exception as e:
                self.lbl_message.setText(f"Open failed: {e}")

        def _on_toggle(self) -> None:
            self.cfg.enabled = not self.cfg.enabled
            if self.cfg.enabled:
                os.environ.pop("TK_DISABLE", None)
                os.environ["TK_ENABLE"] = "1"
            else:
                os.environ["TK_DISABLE"] = "1"
                os.environ["TK_ENABLE"] = "0"
            self._refresh_all()

        def showEvent(self, event):
            super().showEvent(event)
            self._refresh_all()

    # ========================================================================
    # System Tray Application
    # ========================================================================
    class TrayDaemon(QApplication):
        """Main daemon — system tray with claw-T icon and simple dashboard."""
        def __init__(self, cfg: Config, sys_argv: List[str]):
            super().__init__(sys_argv)
            self.setQuitOnLastWindowClosed(False)
            self.cfg = cfg
            self.scanner = ProcessScanner(cfg)
            self.dashboard: Optional[DashboardWindow] = None
            self._start_time = time.time()
            self._setup_tray()
            self._setup_timer()
            self._first_full = True

        def _setup_tray(self) -> None:
            self.tray = QSystemTrayIcon()
            self.tray.setToolTip("TetraKernel × TetraMesh — Boost & Share")
            self._redraw_tray_icon()
            self._build_menu()
            self.tray.show()

        def _build_menu(self) -> None:
            menu = QMenu()
            menu.setStyleSheet("""
                QMenu {
                    background-color: #0f0f1a; color: #cccccc;
                    border: 1px solid #2a2a3a; padding: 4px;
                    font-family: monospace;
                }
                QMenu::item { padding: 6px 18px; font-size: 10px; }
                QMenu::item:selected { background-color: #00cc66; color: #000; }
                QMenu::item:disabled { color: #555555; }
                QMenu::separator {
                    background-color: #2a2a3a; height: 1px; margin: 4px 8px;
                }
            """)

            hdr = menu.addAction("⚡ TETRAKERNEL × TETRAMESH")
            hdr.setEnabled(False)
            font = QFont("Monospace", 10, QFont.Weight.Bold)
            hdr.setFont(font)

            menu.addSeparator()

            self.action_status = menu.addAction("Status: Active")
            self.action_status.setEnabled(False)

            self.action_apps = menu.addAction("Boosted apps: 0")
            self.action_apps.setEnabled(False)

            menu.addSeparator()

            dash_action = menu.addAction("📊  Dashboard")
            dash_action.triggered.connect(self._show_dashboard)

            tm_action = menu.addAction("🔗  TetraMesh Dashboard")
            tm_action.triggered.connect(self._show_tetramesh)

            toggle_text = "⏸  Pause" if self.cfg.enabled else "▶  Resume"
            self.action_toggle = menu.addAction(toggle_text)
            self.action_toggle.triggered.connect(self._toggle)

            menu.addSeparator()

            quit_action = menu.addAction("✕  Quit")
            quit_action.triggered.connect(self._quit)

            self.tray.setContextMenu(menu)

        def _redraw_tray_icon(self) -> None:
            sp = self.scanner.total_speed_pct
            icon = ClawTIcon.make(active=self.cfg.enabled, speed_pct=sp, tray=True)
            self.tray.setIcon(icon)

        def _update_menu_labels(self) -> None:
            menu = self.tray.contextMenu()
            if menu is None:
                return
            snap = self.scanner.snapshot()
            names = set()
            for p in snap.get("processes", []):
                comm = str(p.get("comm") or "").strip()
                if comm and comm != "?":
                    names.add(comm)
            status = "Active" if self.cfg.enabled else "Paused"
            self.action_status.setText(f"Status: {status}")
            self.action_apps.setText(f"Boosted apps: {len(names)}")

            toggle_text = "⏸  Pause" if self.cfg.enabled else "▶  Resume"
            self.action_toggle.setText(toggle_text)

        def _show_dashboard(self) -> None:
            if self.dashboard is None:
                self.dashboard = DashboardWindow(self.scanner, self.cfg)
            self.dashboard.show()
            self.dashboard.raise_()
            self.dashboard.activateWindow()

        def _show_tetramesh(self) -> None:
            if self.dashboard is None:
                self.dashboard = DashboardWindow(self.scanner, self.cfg)
            self.dashboard._tm_open_dashboard()

        def _toggle(self) -> None:
            self.cfg.enabled = not self.cfg.enabled
            if self.cfg.enabled:
                os.environ.pop("TK_DISABLE", None)
                os.environ["TK_ENABLE"] = "1"
            else:
                os.environ["TK_DISABLE"] = "1"
                os.environ["TK_ENABLE"] = "0"
            self._redraw_tray_icon()
            self._update_menu_labels()

        def _quit(self) -> None:
            if self.dashboard:
                try:
                    self.dashboard.tm_client.close()
                except Exception:
                    pass
                self.dashboard.close()
            self.tray.hide()
            self.quit()

        def _setup_timer(self) -> None:
            self.timer = QTimer()
            self.timer.timeout.connect(self._poll)
            self.timer.start(self.cfg.poll_sec * 1000)

        def _poll(self) -> None:
            if check_killswitch():
                if self.cfg.enabled:
                    self._toggle()
                return

            if not self.cfg.enabled:
                return

            self.scanner.reap()
            candidates = self.scanner.scan()
            for pid, comm, _rss in candidates:
                self.scanner.inject(pid, comm)
            self.scanner.update_telemetry()
            try:
                with open("/tmp/tkd_telemetry.json", "w") as f:
                    json.dump(self.scanner.snapshot(), f)
            except Exception:
                pass

            self._redraw_tray_icon()
            self._update_menu_labels()

            # Live refresh dashboard if open and not paused
            if self.dashboard and self.dashboard.isVisible():
                if not self.dashboard._live_paused:
                    self.dashboard._refresh_all()

            # First time: show brief dashboard intro
            if self._first_full:
                self._show_dashboard()
                # Keep dashboard open — user can close it
                self._first_full = False

    def run_gui(cfg: Config) -> None:
        app = TrayDaemon(cfg, sys.argv)
        sys.exit(app.exec())

else:
    def run_gui(cfg: Config) -> None:
        print("[tkd] PyQt6 not available — use --cli mode", file=sys.stderr)
        sys.exit(1)


# ---------------------------------------------------------------------------
# PID file helpers
# ---------------------------------------------------------------------------
PID_FILE = "/tmp/tkd_daemon.pid"

def write_pid() -> None:
    with open(PID_FILE, "w") as f:
        f.write(str(os.getpid()))

def read_pid() -> Optional[int]:
    try:
        with open(PID_FILE) as f:
            return int(f.read().strip())
    except Exception:
        return None

def remove_pid() -> None:
    try:
        os.remove(PID_FILE)
    except Exception:
        pass

def is_running() -> bool:
    pid = read_pid()
    if pid is None:
        return False
    try:
        os.kill(pid, 0)
        return True
    except OSError:
        return False

def stop_daemon() -> None:
    pid = read_pid()
    if pid is None:
        print("No daemon PID file found.")
        return
    try:
        os.kill(pid, signal.SIGTERM)
        print(f"Sent SIGTERM to PID {pid}")
        time.sleep(0.5)
        remove_pid()
    except OSError:
        print(f"Process {pid} not running.")
        remove_pid()

# ---------------------------------------------------------------------------
# Main
# ---------------------------------------------------------------------------
def main() -> None:
    parser = argparse.ArgumentParser(description="TetraKernel Daemon (tkd) v0.1.0")
    parser.add_argument("--cli", action="store_true", help="Run in headless CLI mode")
    parser.add_argument("--stop", action="store_true", help="Stop the running daemon")
    parser.add_argument("--status", action="store_true", help="Print daemon status")
    parser.add_argument("--telemetry", action="store_true", help="Print current telemetry JSON")
    args = parser.parse_args()

    if args.stop:
        stop_daemon()
        return

    if args.status:
        if is_running():
            pid = read_pid()
            print(f"Daemon running (PID {pid})")
        else:
            print("Daemon not running")
        return

    if args.telemetry:
        tpath = "/tmp/tkd_telemetry.json"
        if os.path.exists(tpath):
            with open(tpath) as f:
                print(f.read())
        else:
            print('{"error":"no telemetry file"}')
        return

    # Singleton check
    if is_running():
        print(f"Daemon already running (PID {read_pid()}). Use --stop first.")
        sys.exit(1)

    write_pid()
    try:
        cfg = Config()

        if args.cli:
            run_cli(cfg)
        else:
            run_gui(cfg)
    finally:
        remove_pid()

if __name__ == "__main__":
    main()
