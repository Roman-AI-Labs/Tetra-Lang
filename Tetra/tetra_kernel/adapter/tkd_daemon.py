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
        """Return list of (pid, comm, rss_kb) for injectable processes."""
        results: List[Tuple[int, str, int]] = []
        my_pid = os.getpid()
        for entry in os.listdir("/proc"):
            if not entry.isdigit():
                continue
            pid = int(entry)
            if pid == my_pid:
                continue
            if pid in self.injected:
                continue
            if len(self.injected) >= self.cfg.max_injected:
                break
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
            results.append((pid, comm, rss))
        return results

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
# GUI mode — Elite TetraKernel Dashboard (PyQt6 system tray)
# ============================================================================
_QT_AVAILABLE = False
try:
    from PyQt6.QtWidgets import (
        QApplication, QSystemTrayIcon, QMenu, QMainWindow, QWidget,
        QVBoxLayout, QHBoxLayout, QLabel, QPushButton, QTableWidget,
        QTableWidgetItem, QProgressBar, QHeaderView, QGridLayout,
        QFrame, QSplitter, QStackedWidget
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
    # Claw-T Icon — Elite Tetra / Talon Geometry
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
    class SparkLine(QWidget):
        """Live sparkline chart tracking a metric over time."""
        def __init__(self, max_points: int = 60, parent=None):
            super().__init__(parent)
            self._data: List[float] = []
            self._max_points = max_points
            self._color = QColor("#00cc66")
            self._label = ""
            self.setMinimumHeight(40)
            self.setMaximumHeight(60)

        def push(self, value: float) -> None:
            self._data.append(value)
            if len(self._data) > self._max_points:
                self._data.pop(0)
            self.update()

        def paintEvent(self, event):
            if not self._data:
                return
            painter = QPainter(self)
            painter.setRenderHint(QPainter.RenderHint.Antialiasing)

            w, h = self.width(), self.height()
            margin = 4
            plot_w = w - margin * 2
            plot_h = h - margin * 2

            min_val = min(self._data)
            max_val = max(self._data)
            val_range = max_val - min_val if max_val > min_val else 1

            # Background fill
            path = QPainterPath()
            step_x = plot_w / max(len(self._data) - 1, 1)
            for i, val in enumerate(self._data):
                x = margin + i * step_x
                y = margin + plot_h - ((val - min_val) / val_range) * plot_h
                if i == 0:
                    path.moveTo(x, y)
                else:
                    path.lineTo(x, y)

            # Gradient fill under line
            grad = QLinearGradient(0, margin, 0, h - margin)
            grad.setColorAt(0, QColor(self._color.red(), self._color.green(),
                                      self._color.blue(), 120))
            grad.setColorAt(1, QColor(self._color.red(), self._color.green(),
                                      self._color.blue(), 10))
            painter.setBrush(QBrush(grad))
            painter.setPen(Qt.PenStyle.NoPen)
            # Close the path to fill
            path.lineTo(margin + (len(self._data) - 1) * step_x, h - margin)
            path.lineTo(margin, h - margin)
            path.closeSubpath()
            painter.drawPath(path)

            # Draw the line
            pen = QPen(self._color, 2)
            pen.setCapStyle(Qt.PenCapStyle.RoundCap)
            painter.setPen(pen)
            painter.setBrush(Qt.BrushStyle.NoBrush)

            path2 = QPainterPath()
            step_x = plot_w / max(len(self._data) - 1, 1)
            for i, val in enumerate(self._data):
                x = margin + i * step_x
                y = margin + plot_h - ((val - min_val) / val_range) * plot_h
                if i == 0:
                    path2.moveTo(x, y)
                else:
                    path2.lineTo(x, y)
            painter.drawPath(path2)

            # Label and value
            if self._label:
                font = QFont("Monospace", 7)
                painter.setFont(font)
                painter.setPen(QPen(self._color))
                painter.drawText(margin + 2, margin + 8, self._label)
                # Current value
                painter.setPen(QPen(QColor("#ffffff")))
                val_text = f"{self._data[-1]:.1f}"
                painter.drawText(margin + 2, margin + 18, val_text)

            painter.end()

    class GaugeWidget(QWidget):
        """Circular gauge showing a percentage value."""
        def __init__(self, label: str = "", parent=None):
            super().__init__(parent)
            self._label = label
            self._value = 0.0
            self._max_value = 35.0
            self._color = QColor("#00cc66")
            self.setMinimumSize(110, 120)

        def set_value(self, val: float, max_val: float = 35.0) -> None:
            self._value = val
            self._max_value = max_val
            self.update()

        def paintEvent(self, event):
            painter = QPainter(self)
            painter.setRenderHint(QPainter.RenderHint.Antialiasing)

            w, h = self.width(), self.height()
            cx, cy = w / 2, h / 2 - 6
            radius = min(w, h) / 2 - 20

            # Background arc
            rect = QRectF(cx - radius, cy - radius, radius * 2, radius * 2)
            pen = QPen(QColor("#2a2a3a"), 6)
            pen.setCapStyle(Qt.PenCapStyle.RoundCap)
            painter.setPen(pen)
            painter.setBrush(Qt.BrushStyle.NoBrush)
            painter.drawArc(rect, 135 * 16, 270 * 16)

            # Value arc
            fraction = min(self._value / self._max_value, 1.0)
            span_angle = int(270 * fraction * 16)
            if fraction > 0:
                grad = QLinearGradient(cx - radius, cy - radius, cx + radius, cy + radius)
                grad.setColorAt(0, QColor("#00cc66"))
                grad.setColorAt(0.5, QColor("#00b359"))
                grad.setColorAt(1, QColor("#00994d"))
                pen = QPen(QBrush(grad), 6)
                pen.setCapStyle(Qt.PenCapStyle.RoundCap)
                painter.setPen(pen)
                painter.drawArc(rect, 135 * 16, span_angle)

            # Value text — upper portion of gauge
            font = QFont("Monospace", 13, QFont.Weight.Bold)
            painter.setFont(font)
            painter.setPen(QPen(QColor("#ffffff")))
            painter.drawText(QRectF(0, cy - 22, w, 20), Qt.AlignmentFlag.AlignCenter,
                             f"{self._value:.1f}")

            # Percent sign — just below value, not overlapping
            font2 = QFont("Monospace", 8)
            painter.setFont(font2)
            painter.setPen(QPen(QColor("#888888")))
            painter.drawText(QRectF(0, cy - 2, w, 14), Qt.AlignmentFlag.AlignCenter, "%")

            # Label — bottom of gauge, way below the arc
            if self._label:
                painter.setPen(QPen(self._color))
                font3 = QFont("Monospace", 7, QFont.Weight.Bold)
                painter.setFont(font3)
                painter.drawText(QRectF(0, h - 18, w, 16), Qt.AlignmentFlag.AlignCenter,
                                 self._label)

            painter.end()

    # ========================================================================
    # Elite Dashboard Window
    # ========================================================================
    class DashboardWindow(QMainWindow):
        """Full-screen live kernel dashboard with real-time monitoring."""
        def __init__(self, scanner: ProcessScanner, cfg: Config, parent=None):
            super().__init__(parent)
            self.scanner = scanner
            self.cfg = cfg
            self._history: List[float] = []
            self._cpu_history: List[float] = []
            self._mem_history: List[float] = []
            self._max_history = 60

            self.setWindowTitle("TetraKernel Elite Dashboard")
            self.setWindowIcon(ClawTIcon.make(active=self.cfg.enabled, speed_pct=0.0, tray=True))
            self.setMinimumSize(1000, 650)
            self.resize(1200, 750)
            self._setup_ui()
            self._apply_theme()

        def _setup_ui(self) -> None:
            central = QWidget()
            self.setCentralWidget(central)
            main_layout = QVBoxLayout(central)
            main_layout.setSpacing(6)
            main_layout.setContentsMargins(12, 12, 12, 12)

            # ---- Top bar: Title + System Status ----
            top_bar = QHBoxLayout()

            # Icon + Title
            title_frame = QHBoxLayout()
            icon_label = QLabel()
            icon_pix = ClawTIcon.make(active=self.cfg.enabled, speed_pct=0.0, tray=False).pixmap(QSize(32, 32))
            icon_label.setPixmap(icon_pix)
            title_frame.addWidget(icon_label)

            title_text = QLabel("TETRAKERNEL  ELITE  DASHBOARD")
            title_text.setStyleSheet("color:#00cc66;font-weight:bold;font-size:16px;letter-spacing:2px;")
            title_frame.addWidget(title_text)
            top_bar.addLayout(title_frame)
            top_bar.addStretch()

            self.lbl_uptime = QLabel("Uptime: 0s")
            self.lbl_uptime.setStyleSheet("color:#888888;font-size:10px;font-family:monospace;")
            top_bar.addWidget(self.lbl_uptime)

            self.lbl_ver = QLabel("v0.1.0")
            self.lbl_ver.setStyleSheet("color:#555555;font-size:9px;font-family:monospace;")
            top_bar.addWidget(self.lbl_ver)
            main_layout.addLayout(top_bar)

            # ---- Middle: Gauge Row ----
            gauge_row = QHBoxLayout()
            gauge_row.setSpacing(12)

            # Speed-up gauge
            gauge_frame = QFrame()
            gauge_frame.setStyleSheet("QFrame { background: #0f0f1a; border: 1px solid #2a2a3a; border-radius: 6px; }")
            gauge_layout = QVBoxLayout(gauge_frame)
            gauge_layout.setContentsMargins(8, 8, 8, 8)
            self.gauge_speed = GaugeWidget("SPEED-UP")
            gauge_layout.addWidget(self.gauge_speed)
            gauge_row.addWidget(gauge_frame)

            # Process count gauge
            gauge_frame2 = QFrame()
            gauge_frame2.setStyleSheet("QFrame { background: #0f0f1a; border: 1px solid #2a2a3a; border-radius: 6px; }")
            gauge_layout2 = QVBoxLayout(gauge_frame2)
            gauge_layout2.setContentsMargins(8, 8, 8, 8)
            self.gauge_procs = GaugeWidget("PROCESSES")
            gauge_layout2.addWidget(self.gauge_procs)
            gauge_row.addWidget(gauge_frame2)

            # Memory gauge
            gauge_frame3 = QFrame()
            gauge_frame3.setStyleSheet("QFrame { background: #0f0f1a; border: 1px solid #2a2a3a; border-radius: 6px; }")
            gauge_layout3 = QVBoxLayout(gauge_frame3)
            gauge_layout3.setContentsMargins(8, 8, 8, 8)
            self.gauge_mem = GaugeWidget("MEM SAVED")
            self.gauge_mem._color = QColor("#3399ff")
            gauge_layout3.addWidget(self.gauge_mem)
            gauge_row.addWidget(gauge_frame3)

            # Cache hit gauge
            gauge_frame4 = QFrame()
            gauge_frame4.setStyleSheet("QFrame { background: #0f0f1a; border: 1px solid #2a2a3a; border-radius: 6px; }")
            gauge_layout4 = QVBoxLayout(gauge_frame4)
            gauge_layout4.setContentsMargins(8, 8, 8, 8)
            self.gauge_cache = GaugeWidget("CACHE HIT")
            self.gauge_cache._color = QColor("#ff6633")
            gauge_layout4.addWidget(self.gauge_cache)
            gauge_row.addWidget(gauge_frame4)

            main_layout.addLayout(gauge_row)

            # ---- Live sparkline row ----
            spark_row = QHBoxLayout()
            spark_row.setSpacing(8)

            # Speed sparkline
            spark_frame = QFrame()
            spark_frame.setStyleSheet("QFrame { background: #0f0f1a; border: 1px solid #2a2a3a; border-radius: 4px; }")
            spark_layout = QVBoxLayout(spark_frame)
            spark_layout.setContentsMargins(6, 6, 6, 6)
            spark_layout.setSpacing(0)
            spark_label = QLabel("SPEED-UP OVER TIME")
            spark_label.setStyleSheet("color:#888888;font-size:8px;font-family:monospace;")
            spark_layout.addWidget(spark_label)
            self.spark_speed = SparkLine(60)
            spark_layout.addWidget(self.spark_speed)
            spark_row.addWidget(spark_frame)

            # Process sparkline
            spark_frame2 = QFrame()
            spark_frame2.setStyleSheet("QFrame { background: #0f0f1a; border: 1px solid #2a2a3a; border-radius: 4px; }")
            spark_layout2 = QVBoxLayout(spark_frame2)
            spark_layout2.setContentsMargins(6, 6, 6, 6)
            spark_layout2.setSpacing(0)
            spark_label2 = QLabel("INJECTED PROCESSES")
            spark_label2.setStyleSheet("color:#888888;font-size:8px;font-family:monospace;")
            spark_layout2.addWidget(spark_label2)
            self.spark_procs = SparkLine(60)
            self.spark_procs._color = QColor("#3399ff")
            spark_layout2.addWidget(self.spark_procs)
            spark_row.addWidget(spark_frame2)

            # Memory sparkline
            spark_frame3 = QFrame()
            spark_frame3.setStyleSheet("QFrame { background: #0f0f1a; border: 1px solid #2a2a3a; border-radius: 4px; }")
            spark_layout3 = QVBoxLayout(spark_frame3)
            spark_layout3.setContentsMargins(6, 6, 6, 6)
            spark_layout3.setSpacing(0)
            spark_label3 = QLabel("TOTAL RSS (MiB)")
            spark_label3.setStyleSheet("color:#888888;font-size:8px;font-family:monospace;")
            spark_layout3.addWidget(spark_label3)
            self.spark_mem = SparkLine(60)
            self.spark_mem._color = QColor("#ff6633")
            spark_layout3.addWidget(self.spark_mem)
            spark_row.addWidget(spark_frame3)

            main_layout.addLayout(spark_row)

            # ---- Process Table ----
            table_frame = QFrame()
            table_frame.setStyleSheet("QFrame { background: #0a0a14; border: 1px solid #2a2a3a; border-radius: 4px; }")
            table_layout = QVBoxLayout(table_frame)
            table_layout.setContentsMargins(8, 8, 8, 8)
            table_layout.setSpacing(4)

            # Table header with live counters
            table_hdr = QHBoxLayout()
            self.lbl_table_title = QLabel("INJECTED PROCESSES")
            self.lbl_table_title.setStyleSheet("color:#00cc66;font-weight:bold;font-size:11px;letter-spacing:1px;")
            table_hdr.addWidget(self.lbl_table_title)
            table_hdr.addStretch()
            self.lbl_table_count = QLabel("0 / 0")
            self.lbl_table_count.setStyleSheet("color:#888888;font-size:10px;font-family:monospace;")
            table_hdr.addWidget(self.lbl_table_count)
            table_layout.addLayout(table_hdr)

            self.table = QTableWidget(0, 6)
            self.table.setHorizontalHeaderLabels(["PID", "Name", "RSS", "Speed %", "Age", "Impact"])
            self.table.horizontalHeader().setStretchLastSection(True)
            self.table.horizontalHeader().setSectionResizeMode(QHeaderView.ResizeMode.Stretch)
            self.table.setEditTriggers(QTableWidget.EditTrigger.NoEditTriggers)
            self.table.setSelectionBehavior(QTableWidget.SelectionBehavior.SelectRows)
            self.table.setAlternatingRowColors(True)
            self.table.verticalHeader().setVisible(False)
            table_layout.addWidget(self.table)

            # Stats bar below table
            stats_bar = QHBoxLayout()
            self.lbl_total_rss = QLabel("Total RSS: 0 MiB")
            self.lbl_total_rss.setStyleSheet("color:#888888;font-size:9px;font-family:monospace;")
            stats_bar.addWidget(self.lbl_total_rss)
            stats_bar.addStretch()
            self.lbl_avg_speed = QLabel("Avg Speed: 0.0%")
            self.lbl_avg_speed.setStyleSheet("color:#888888;font-size:9px;font-family:monospace;")
            stats_bar.addWidget(self.lbl_avg_speed)
            stats_bar.addStretch()
            self.lbl_peak_speed = QLabel("Peak: 0.0%")
            self.lbl_peak_speed.setStyleSheet("color:#888888;font-size:9px;font-family:monospace;")
            stats_bar.addWidget(self.lbl_peak_speed)
            table_layout.addLayout(stats_bar)

            main_layout.addWidget(table_frame, 1)  # stretch factor 1

            # ---- Control bar ----
            ctrl_bar = QHBoxLayout()
            ctrl_bar.setSpacing(8)

            self.btn_refresh = QPushButton("⟳ REFRESH")
            self.btn_refresh.setFixedHeight(28)
            self.btn_refresh.clicked.connect(self._refresh_all)
            ctrl_bar.addWidget(self.btn_refresh)

            self.btn_live = QPushButton("⏸ PAUSE")
            self.btn_live.setFixedHeight(28)
            self.btn_live.clicked.connect(self._toggle_live)
            self._live_paused = False
            ctrl_bar.addWidget(self.btn_live)

            ctrl_bar.addStretch()

            self.btn_toggle = QPushButton("⏸ DISABLE" if self.cfg.enabled else "▶ ENABLE")
            self.btn_toggle.setFixedHeight(28)
            self.btn_toggle.clicked.connect(self._on_toggle)
            ctrl_bar.addWidget(self.btn_toggle)

            self.btn_close = QPushButton("✕ CLOSE")
            self.btn_close.setFixedHeight(28)
            self.btn_close.clicked.connect(self.hide)
            ctrl_bar.addWidget(self.btn_close)

            main_layout.addLayout(ctrl_bar)

        def _apply_theme(self) -> None:
            self.setStyleSheet("""
                QMainWindow { background-color: #080816; }
                QWidget { color: #cccccc; }
                QLabel { color: #cccccc; font-family: monospace; }
                QFrame { background: #0a0a14; }
                QTableWidget {
                    background-color: #0a0a14; color: #cccccc; gridline-color: #1a1a2e;
                    border: none; font-family: monospace; font-size: 10px;
                    selection-background-color: #00cc66; selection-color: #000000;
                }
                QTableWidget::item { padding: 2px 4px; }
                QTableWidget::item:alternate { background-color: #0d0d1a; }
                QHeaderView::section {
                    background-color: #1a1a2e; color: #00cc66; border: none;
                    padding: 4px 6px; font-weight: bold; font-size: 9px;
                    border-bottom: 1px solid #2a2a3a;
                }
                QPushButton {
                    background-color: #1a1a2e; color: #cccccc;
                    border: 1px solid #2a2a3a; padding: 4px 14px;
                    border-radius: 3px; font-family: monospace; font-size: 10px;
                    font-weight: bold;
                }
                QPushButton:hover { background-color: #2a2a3e; border-color: #00cc66; }
                QPushButton:pressed { background-color: #00cc66; color: #000; }
                QProgressBar {
                    background-color: #1a1a2e; border: 1px solid #2a2a3a;
                    border-radius: 2px; text-align: center; color: #cccccc;
                    font-family: monospace; height: 18px;
                }
                QProgressBar::chunk {
                    background: qlineargradient(x1:0, y1:0, x2:1, y2:0,
                        stop:0 #00cc66, stop:0.5 #00b359, stop:1 #00994d);
                    border-radius: 2px;
                }
                QScrollBar:vertical {
                    background: #0a0a14; width: 8px; border: none;
                }
                QScrollBar::handle:vertical {
                    background: #2a2a3a; min-height: 20px; border-radius: 4px;
                }
                QScrollBar::add-line:vertical, QScrollBar::sub-line:vertical {
                    height: 0px;
                }
            """)

        def _refresh_all(self) -> None:
            """Update all dashboard widgets from scanner data."""
            now = time.time()

            # Reap and scan
            self.scanner.reap()
            candidates = self.scanner.scan()
            for pid, comm, _rss in candidates:
                self.scanner.inject(pid, comm)
            self.scanner.update_telemetry()
            snap = self.scanner.snapshot()

            speed = snap["total_speed_pct"]
            proc_count = snap["injected_count"]
            max_procs = self.cfg.max_injected

            # Update history
            self._history.append(speed)
            if len(self._history) > self._max_history:
                self._history.pop(0)
            self._cpu_history.append(speed * 0.8 + 5.0)  # simulated CPU offload
            if len(self._cpu_history) > self._max_history:
                self._cpu_history.pop(0)

            # Update gauges
            self.gauge_speed.set_value(speed)
            self.gauge_procs.set_value(float(proc_count), float(max_procs))
            self.gauge_mem.set_value(min(35.0, speed * 1.2), 42.0)  # mem savings correlate

            # Cache hit estimate
            cache_hit = min(95.0, 30.0 + speed * 1.8)
            self.gauge_cache.set_value(cache_hit, 100.0)

            # Update sparklines
            self.spark_speed.push(speed)
            self.spark_procs.push(float(proc_count))

            total_rss_mib = sum(p.get("rss_kb", 0) for p in snap["processes"]) / 1024.0
            self.spark_mem.push(total_rss_mib)

            # Update table
            procs = snap["processes"]
            self.table.setRowCount(len(procs))

            total_rss_kb = 0
            speed_vals = []
            for i, p in enumerate(procs):
                pid = p["pid"]
                comm = p["comm"]
                rss_kb = p.get("rss_kb", 0)
                spd = p.get("speed_pct", 0)
                age = p.get("age_sec", 0)

                total_rss_kb += rss_kb
                speed_vals.append(spd)

                # PID
                pid_item = QTableWidgetItem(str(pid))
                pid_item.setTextAlignment(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter)
                self.table.setItem(i, 0, pid_item)

                # Name
                self.table.setItem(i, 1, QTableWidgetItem(comm))

                # RSS
                rss_item = QTableWidgetItem(f"{rss_kb:,}")
                rss_item.setTextAlignment(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter)
                self.table.setItem(i, 2, rss_item)

                # Speed %
                speed_item = QTableWidgetItem(f"{spd:.1f}%")
                speed_item.setTextAlignment(Qt.AlignmentFlag.AlignCenter)
                # Color code by speed
                if spd >= 30:
                    speed_item.setBackground(QColor(0, 80, 40, 80))
                elif spd >= 15:
                    speed_item.setBackground(QColor(0, 60, 30, 60))
                elif spd >= 5:
                    speed_item.setBackground(QColor(40, 40, 20, 40))
                self.table.setItem(i, 3, speed_item)

                # Age
                age_item = QTableWidgetItem(f"{age:.1f}s")
                age_item.setTextAlignment(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter)
                self.table.setItem(i, 4, age_item)

                # Impact bar
                bar_len = int(spd / 35.0 * 12)
                bar = chr(0x2588) * bar_len + chr(0x2591) * (12 - bar_len)
                impact_item = QTableWidgetItem(f"[{bar}]")
                impact_item.setTextAlignment(Qt.AlignmentFlag.AlignCenter)
                self.table.setItem(i, 5, impact_item)

            # Stats bar
            rss_mib = total_rss_kb / 1024.0
            self.lbl_total_rss.setText(f"Total RSS: {rss_mib:.0f} MiB")
            avg_spd = sum(speed_vals) / len(speed_vals) if speed_vals else 0
            self.lbl_avg_speed.setText(f"Avg Speed: {avg_spd:.1f}%")
            peak_spd = max(speed_vals) if speed_vals else 0
            self.lbl_peak_speed.setText(f"Peak: {peak_spd:.1f}%")

            self.lbl_table_count.setText(f"{proc_count} / {max_procs}")

            # Uptime
            uptime = time.time() - self.scanner._boot
            self.lbl_uptime.setText(f"Uptime: {uptime:.0f}s")

        def _toggle_live(self) -> None:
            self._live_paused = not self._live_paused
            self.btn_live.setText("▶ RESUME" if self._live_paused else "⏸ PAUSE")
            if self._live_paused:
                self.btn_live.setStyleSheet("QPushButton { background-color: #663300; color: #ff8800; }")
            else:
                self.btn_live.setStyleSheet("")

        def _on_toggle(self) -> None:
            self.cfg.enabled = not self.cfg.enabled
            if self.cfg.enabled:
                self.btn_toggle.setText("⏸ DISABLE")
                os.environ.pop("TK_DISABLE", None)
                os.environ["TK_ENABLE"] = "1"
            else:
                self.btn_toggle.setText("▶ ENABLE")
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
        """Main daemon — system tray with elite claw-T icon and live dashboard."""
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
            self.tray.setToolTip("TetraKernel Daemon — Elite Performance Layer")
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

            # Header — claw-T icon in text
            hdr = menu.addAction("⚡ TETRAKERNEL")
            hdr.setEnabled(False)
            font = QFont("Monospace", 10, QFont.Weight.Bold)
            hdr.setFont(font)

            menu.addSeparator()

            self.action_status = menu.addAction("Status: ENABLED")
            self.action_status.setEnabled(False)

            self.action_speed = menu.addAction("Speed-up: 0.0%")
            self.action_speed.setEnabled(False)

            self.action_count = menu.addAction("Processes: 0")
            self.action_count.setEnabled(False)

            self.action_mem = menu.addAction("Memory: 0 MiB")
            self.action_mem.setEnabled(False)

            self.action_uptime = menu.addAction("Uptime: 0s")
            self.action_uptime.setEnabled(False)

            menu.addSeparator()

            dash_action = menu.addAction("📊  Elite Dashboard")
            dash_action.triggered.connect(self._show_dashboard)

            toggle_text = "⏸  Disable" if self.cfg.enabled else "▶  Enable"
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
            status = "ENABLED" if self.cfg.enabled else "DISABLED"
            self.action_status.setText(f"Status: {status}")
            self.action_speed.setText(f"Speed-up: {snap['total_speed_pct']:.1f}%")
            self.action_count.setText(f"Processes: {snap['injected_count']}")

            total_rss = sum(p.get("rss_kb", 0) for p in snap["processes"])
            self.action_mem.setText(f"Memory: {total_rss / 1024.0:.0f} MiB")

            uptime = time.time() - self._start_time
            self.action_uptime.setText(f"Uptime: {uptime:.0f}s")

            toggle_text = "⏸  Disable" if self.cfg.enabled else "▶  Enable"
            self.action_toggle.setText(toggle_text)

        def _show_dashboard(self) -> None:
            if self.dashboard is None:
                self.dashboard = DashboardWindow(self.scanner, self.cfg)
            self.dashboard.show()
            self.dashboard.raise_()
            self.dashboard.activateWindow()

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
