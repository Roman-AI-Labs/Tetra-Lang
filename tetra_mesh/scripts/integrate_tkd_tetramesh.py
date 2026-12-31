#!/usr/bin/env python3
"""Integrate TetraMesh into the installed PyQt6 TetraKernel dashboard (tkd).

Usage:
    python3 scripts/integrate_tkd_tetramesh.py [path-to-tkd]

Default target: ~/.local/bin/tkd. The script is idempotent and creates a
timestamped backup on first modification. It adds:
  - TetraMeshClient (starts ~/.local/bin/tetramesh --no-browser, token API)
  - TetraMesh × TetraKernel panel in the PyQt6 dashboard (status, job submit,
    open PhaseLink dashboard)
  - Tray menu action "TetraMesh PhaseLink Dashboard"
  - Cyan mesh-node overlay on the claw-T tray/window icon
  - Updated titles/tooltips
"""
from __future__ import annotations

import os
import shutil
import sys
from pathlib import Path


def replace_once(text: str, old: str, new: str, label: str) -> str:
    if new in text:
        return text  # already applied
    if old not in text:
        raise SystemExit(f"patch target not found ({label})")
    if text.count(old) != 1:
        raise SystemExit(f"patch target ambiguous ({label})")
    return text.replace(old, new, 1)


CLIENT_CLASS = r'''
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

'''


PANEL_BUILD = r'''
            # ---- TetraMesh × TetraKernel Integration Panel ----
            tm_frame = QFrame()
            tm_frame.setStyleSheet(
                "QFrame { background: #0f0f1a; border: 1px solid #1f6f4a; border-radius: 6px; }"
            )
            tm_layout = QVBoxLayout(tm_frame)
            tm_layout.setContentsMargins(8, 8, 8, 8)
            tm_layout.setSpacing(4)

            tm_hdr = QHBoxLayout()
            tm_title = QLabel("TETRAMESH × TETRAKERNEL  PHASELINK")
            tm_title.setStyleSheet(
                "color:#00d266;font-weight:bold;font-size:11px;letter-spacing:1px;"
            )
            tm_hdr.addWidget(tm_title)
            tm_hdr.addStretch()
            self.lbl_tm_status = QLabel("Connecting…")
            self.lbl_tm_status.setStyleSheet(
                "color:#888888;font-size:9px;font-family:monospace;"
            )
            tm_hdr.addWidget(self.lbl_tm_status)
            tm_layout.addLayout(tm_hdr)

            self.lbl_tm_summary = QLabel("TetraMesh backend starting…")
            self.lbl_tm_summary.setStyleSheet(
                "color:#cccccc;font-size:9px;font-family:monospace;"
            )
            self.lbl_tm_summary.setWordWrap(True)
            tm_layout.addWidget(self.lbl_tm_summary)

            tm_controls = QHBoxLayout()
            tm_controls.setSpacing(6)
            tm_controls.addWidget(QLabel("Op:"))
            self.tm_op = QComboBox()
            self.tm_op.setMinimumWidth(140)
            for _op in ["blake3", "sha256", "matrix_mul", "vector_norm", "zlib_compress"]:
                self.tm_op.addItem(_op)
            tm_controls.addWidget(self.tm_op)
            self.tm_input = QLineEdit()
            self.tm_input.setPlaceholderText("TetraMesh job input payload…")
            self.tm_input.setText("TetraMesh × TetraKernel")
            tm_controls.addWidget(self.tm_input, 1)
            tm_controls.addWidget(QLabel("Mode:"))
            self.tm_mode = QComboBox()
            for _mode in ["Auto", "LocalOnly", "RemoteOnly"]:
                self.tm_mode.addItem(_mode)
            tm_controls.addWidget(self.tm_mode)
            self.btn_tm_submit = QPushButton("SUBMIT JOB")
            self.btn_tm_submit.setFixedHeight(26)
            self.btn_tm_submit.clicked.connect(self._tm_submit_job)
            tm_controls.addWidget(self.btn_tm_submit)
            self.btn_tm_open = QPushButton("OPEN PHASELINK")
            self.btn_tm_open.setFixedHeight(26)
            self.btn_tm_open.clicked.connect(self._tm_open_dashboard)
            tm_controls.addWidget(self.btn_tm_open)
            tm_layout.addLayout(tm_controls)

            self.lbl_tm_job = QLabel("")
            self.lbl_tm_job.setStyleSheet(
                "color:#38bdf8;font-size:9px;font-family:monospace;"
            )
            tm_layout.addWidget(self.lbl_tm_job)

            main_layout.addWidget(tm_frame)
'''

PANEL_METHODS = r'''
        def _refresh_tetramesh(self) -> None:
            state = self.tm_client.get_state()
            if not state:
                self.lbl_tm_status.setText("TetraMesh: offline")
                self.lbl_tm_summary.setText(
                    self.tm_client.last_error or "TetraMesh launcher unavailable"
                )
                return
            s = state.get("session", {})
            tk = state.get("tetrakernel", {})
            phase = state.get("phase", {})
            jobs = state.get("jobs", {})
            hist = jobs.get("history") or []
            last = hist[0] if hist else None
            speed = s.get("average_speedup")
            speed_txt = f"{speed:.2f}×" if isinstance(speed, (int, float)) else "Unknown"
            if tk.get("available"):
                feats = ",".join(tk.get("features", []))
                tk_txt = f"TetraKernel {tk.get('version')} [{feats}]"
            elif tk.get("kill_switch_active"):
                tk_txt = "TetraKernel disabled (kill-switch)"
            else:
                tk_txt = "TetraKernel software fallback"
            self.lbl_tm_status.setText(
                f"Online · Phase {phase.get('current_phase_name', '?')}"
            )
            self.lbl_tm_summary.setText(
                f"TetraMesh {s.get('workers_connected', 0)}/{s.get('worker_count', 0)} workers · "
                f"jobs {s.get('total_jobs_completed', 0)}/{s.get('total_jobs_submitted', 0)} done · "
                f"avg speedup {speed_txt} · {tk_txt}"
            )
            ops = [o.get("id") for o in jobs.get("available_operations", []) if o.get("id")]
            if ops:
                current = self.tm_op.currentText()
                existing = [self.tm_op.itemText(i) for i in range(self.tm_op.count())]
                if existing != ops:
                    self.tm_op.blockSignals(True)
                    self.tm_op.clear()
                    self.tm_op.addItems(ops)
                    idx = self.tm_op.findText(current)
                    if idx >= 0:
                        self.tm_op.setCurrentIndex(idx)
                    self.tm_op.blockSignals(False)
            if last:
                sp = last.get("speedup")
                sp_txt = f"{sp:.2f}×" if isinstance(sp, (int, float)) else "—"
                cv = last.get("checksum_verified")
                verified = "✓" if cv else ("✗" if cv is False else "—")
                self.lbl_tm_job.setText(
                    f"Last job: {last.get('operation')} [{last.get('status')}] "
                    f"worker={last.get('worker') or '—'} speedup={sp_txt} checksum={verified}"
                )

        def _tm_open_dashboard(self) -> None:
            try:
                self.tm_client.open_dashboard()
                self.lbl_tm_status.setText("PhaseLink opened in browser")
            except Exception as e:
                self.lbl_tm_status.setText(f"Open failed: {e}")

        def _tm_submit_job(self) -> None:
            op = self.tm_op.currentText().strip()
            value = self.tm_input.text()
            mode = self.tm_mode.currentText()
            try:
                job_id = self.tm_client.submit_job(op, value, mode)
                self.lbl_tm_job.setText(f"Submitted {op} job: {job_id}")
                self._refresh_tetramesh()
            except Exception as e:
                self.lbl_tm_job.setText(f"Submit failed: {e}")

'''


def main() -> int:
    target = Path(sys.argv[1]) if len(sys.argv) > 1 else Path.home() / ".local/bin/tkd"
    if not target.exists():
        raise SystemExit(f"tkd not found: {target}")
    original = target.read_text()
    text = original

    # Imports (needed by TetraMeshClient)
    if "import subprocess, urllib.request" not in text:
        text = replace_once(
            text,
            "import sys, os, time, signal, json, argparse, threading\n",
            "import sys, os, time, signal, json, argparse, threading\n"
            "import subprocess, urllib.request, urllib.parse, urllib.error, shutil\n",
            "top imports",
        )

    # Insert TetraMeshClient before the hard denylist.
    if "class TetraMeshClient:" not in text:
        text = replace_once(
            text,
            "# ---------------------------------------------------------------------------\n"
            "# Hard denylist (system / privileged commands never injected)\n",
            CLIENT_CLASS
            + "# ---------------------------------------------------------------------------\n"
            "# Hard denylist (system / privileged commands never injected)\n",
            "TetraMeshClient insertion",
        )

    # Extra Qt widgets for the integration panel.
    if "QComboBox, QLineEdit" not in text:
        text = replace_once(
            text,
            "        QFrame, QSplitter, QStackedWidget\n",
            "        QFrame, QSplitter, QStackedWidget, QComboBox, QLineEdit\n",
            "QtWidgets imports",
        )

    # Mesh overlay on the claw-T icon.
    mesh_overlay = r'''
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

'''
    if "TetraMesh overlay: connected cyan mesh nodes" not in text:
        text = replace_once(
            text,
            "            # --- Outer glow ring ---\n",
            mesh_overlay + "            # --- Outer glow ring ---\n",
            "ClawTIcon mesh overlay",
        )

    # Dashboard title + TetraMesh client.
    if "TetraKernel × TetraMesh Elite Dashboard" not in text:
        text = replace_once(
            text,
            '            self.setWindowTitle("TetraKernel Elite Dashboard")\n',
            '            self.setWindowTitle("TetraKernel × TetraMesh Elite Dashboard")\n',
            "dashboard window title",
        )
    if "self.tm_client = TetraMeshClient()" not in text:
        text = replace_once(
            text,
            "            self._max_history = 60\n\n"
            '            self.setWindowTitle("TetraKernel × TetraMesh Elite Dashboard")\n',
            "            self._max_history = 60\n"
            "            self.tm_client = TetraMeshClient()\n\n"
            '            self.setWindowTitle("TetraKernel × TetraMesh Elite Dashboard")\n',
            "dashboard tm_client init",
        )

    if "TETRAKERNEL × TETRAMESH  ELITE DASHBOARD" not in text:
        text = replace_once(
            text,
            '            title_text = QLabel("TETRAKERNEL  ELITE  DASHBOARD")\n',
            '            title_text = QLabel("TETRAKERNEL × TETRAMESH  ELITE DASHBOARD")\n',
            "dashboard header title",
        )

    # Insert TetraMesh panel after the sparkline row.
    if "TETRAMESH × TETRAKERNEL  PHASELINK" not in text:
        text = replace_once(
            text,
            "            main_layout.addLayout(spark_row)\n\n"
            "            # ---- Process Table ----\n",
            "            main_layout.addLayout(spark_row)\n"
            + PANEL_BUILD
            + "\n            # ---- Process Table ----\n",
            "TetraMesh panel insertion",
        )

    # Add TetraMesh methods before showEvent.
    if "def _refresh_tetramesh" not in text:
        text = replace_once(
            text,
            "        def showEvent(self, event):\n"
            "            super().showEvent(event)\n"
            "            self._refresh_all()\n",
            PANEL_METHODS
            + "        def showEvent(self, event):\n"
            "            super().showEvent(event)\n"
            "            self._refresh_all()\n",
            "TetraMesh panel methods",
        )

    # Refresh TetraMesh panel during each dashboard refresh.
    if "self._refresh_tetramesh()\n" not in text.split("def _refresh_tetramesh", 1)[0]:
        text = replace_once(
            text,
            "            # Uptime\n"
            "            uptime = time.time() - self.scanner._boot\n"
            '            self.lbl_uptime.setText(f"Uptime: {uptime:.0f}s")\n',
            "            # Uptime\n"
            "            uptime = time.time() - self.scanner._boot\n"
            '            self.lbl_uptime.setText(f"Uptime: {uptime:.0f}s")\n'
            "            self._refresh_tetramesh()\n",
            "dashboard refresh hook",
        )

    # Theme styling for combo/line edit controls.
    if "QComboBox, QLineEdit {" not in text:
        text = replace_once(
            text,
            "                QScrollBar:vertical {\n",
            "                QComboBox, QLineEdit {\n"
            "                    background-color: #0a0a14; color: #cccccc;\n"
            "                    border: 1px solid #2a2a3a; border-radius: 3px;\n"
            "                    padding: 3px 6px; font-family: monospace; font-size: 10px;\n"
            "                }\n"
            "                QComboBox QAbstractItemView {\n"
            "                    background: #0f0f1a; color: #cccccc;\n"
            "                    selection-background-color: #00cc66; selection-color: #000;\n"
            "                }\n"
            "                QScrollBar:vertical {\n",
            "theme styles",
        )

    # Tray tooltip + menu action + handler + quit cleanup.
    if "TetraKernel × TetraMesh — Elite Performance & Compute Fabric" not in text:
        text = replace_once(
            text,
            '            self.tray.setToolTip("TetraKernel Daemon — Elite Performance Layer")\n',
            '            self.tray.setToolTip("TetraKernel × TetraMesh — Elite Performance & Compute Fabric")\n',
            "tray tooltip",
        )
    if "TetraMesh PhaseLink Dashboard" not in text:
        text = replace_once(
            text,
            '            dash_action = menu.addAction("📊  Elite Dashboard")\n'
            "            dash_action.triggered.connect(self._show_dashboard)\n",
            '            dash_action = menu.addAction("📊  Elite Dashboard")\n'
            "            dash_action.triggered.connect(self._show_dashboard)\n\n"
            '            tm_action = menu.addAction("🧩  TetraMesh PhaseLink Dashboard")\n'
            "            tm_action.triggered.connect(self._show_tetramesh)\n",
            "tray menu action",
        )
    if "def _show_tetramesh" not in text:
        text = replace_once(
            text,
            "        def _toggle(self) -> None:\n",
            "        def _show_tetramesh(self) -> None:\n"
            "            self._show_dashboard()\n"
            "            if self.dashboard is not None:\n"
            "                self.dashboard._tm_open_dashboard()\n\n"
            "        def _toggle(self) -> None:\n",
            "tray _show_tetramesh",
        )
    if "self.dashboard.tm_client.close()" not in text:
        text = replace_once(
            text,
            "        def _quit(self) -> None:\n"
            "            if self.dashboard:\n"
            "                self.dashboard.close()\n",
            "        def _quit(self) -> None:\n"
            "            if self.dashboard:\n"
            "                try:\n"
            "                    self.dashboard.tm_client.close()\n"
            "                except Exception:\n"
            "                    pass\n"
            "                self.dashboard.close()\n",
            "quit cleanup",
        )

    # --- Revision 2.18 additions: QR display, pair/connect, USB auto-connect ---
    if "def pairing_payload(self)" not in text:
        extra_client = r'''
    def pairing_payload(self) -> str:
        res = self._request("/api/peer_worker")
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

'''
        text = replace_once(
            text,
            "    def close(self) -> None:\n",
            extra_client + "    def close(self) -> None:\n",
            "TetraMeshClient QR/USB methods",
        )

    if "self.lbl_tm_qr = QLabel" not in text:
        qr_widgets = r'''
            self.tm_key_input = QLineEdit()
            self.tm_key_input.setPlaceholderText("Paste phone QR payload / pairing key")
            tm_layout.addWidget(self.tm_key_input)
            self.tm_addr_input = QLineEdit()
            self.tm_addr_input.setPlaceholderText("Phone IP:port (optional if QR has endpoint)")
            tm_layout.addWidget(self.tm_addr_input)
            tm_qr_row = QHBoxLayout()
            self.btn_tm_qr = QPushButton("SHOW MY QR")
            self.btn_tm_qr.clicked.connect(self._tm_show_qr)
            tm_qr_row.addWidget(self.btn_tm_qr)
            self.btn_tm_pair = QPushButton("PAIR & CONNECT")
            self.btn_tm_pair.clicked.connect(self._tm_pair_connect)
            tm_qr_row.addWidget(self.btn_tm_pair)
            self.btn_tm_usb = QPushButton("USB AUTO-CONNECT")
            self.btn_tm_usb.clicked.connect(self._tm_usb_connect)
            tm_qr_row.addWidget(self.btn_tm_usb)
            tm_layout.addLayout(tm_qr_row)
            self.lbl_tm_qr = QLabel("")
            self.lbl_tm_qr.setAlignment(Qt.AlignmentFlag.AlignCenter)
            tm_layout.addWidget(self.lbl_tm_qr)

'''
        text = replace_once(
            text,
            '            self.lbl_tm_job = QLabel("")\n',
            qr_widgets + '            self.lbl_tm_job = QLabel("")\n',
            "PyQt TetraMesh QR widgets",
        )

    if "def _tm_show_qr" not in text:
        qr_methods = r'''
        def _tm_show_qr(self) -> None:
            try:
                payload = self.tm_client.pairing_payload()
                try:
                    import qrcode, io
                    img = qrcode.make(payload)
                    buf = io.BytesIO()
                    img.save(buf, format="PNG")
                    pix = QPixmap()
                    pix.loadFromData(buf.getvalue())
                    self.lbl_tm_qr.setPixmap(
                        pix.scaled(
                            180, 180,
                            Qt.AspectRatioMode.KeepAspectRatio,
                            Qt.TransformationMode.SmoothTransformation,
                        )
                    )
                except Exception:
                    self.lbl_tm_qr.setText(payload[:180])
                self.tm_key_input.setText(payload)
                self.lbl_tm_status.setText("Pairing QR ready — scan from TetraMesh phone")
            except Exception as e:
                self.lbl_tm_status.setText(f"QR failed: {e}")

        def _tm_pair_connect(self) -> None:
            try:
                res = self.tm_client.pair_connect(
                    self.tm_key_input.text(),
                    self.tm_addr_input.text(),
                )
                self.lbl_tm_status.setText("Connected: " + str(res.get("device_id", "ok")))
                self._refresh_tetramesh()
            except Exception as e:
                self.lbl_tm_status.setText(f"Pair failed: {e}")

        def _tm_usb_connect(self) -> None:
            try:
                res = self.tm_client.usb_connect_first()
                self.lbl_tm_status.setText("USB connected: " + str(res.get("status", "ok")))
                self._refresh_tetramesh()
            except Exception as e:
                self.lbl_tm_status.setText(f"USB failed: {e}")

'''
        text = replace_once(
            text,
            "        def _tm_submit_job(self) -> None:\n",
            qr_methods + "        def _tm_submit_job(self) -> None:\n",
            "PyQt TetraMesh QR/USB methods",
        )

    # --- Revision 2.19 additions: connected-device banner, rename, larger QR ---
    if "def rename_device(self" not in text:
        text = replace_once(
            text,
            "    def close(self) -> None:\n",
            r'''
    def rename_device(self, device_id: str, new_name: str) -> dict:
        if not self.ensure_started():
            raise RuntimeError(self.last_error or "TetraMesh launcher unavailable")
        return self._request(
            "/api/rename_device",
            payload={"device_id": device_id, "new_name": new_name.strip()},
            timeout=5.0,
        )

'''
            + "    def close(self) -> None:\n",
            "TetraMeshClient rename method",
        )

    if "self.lbl_tm_connected = QLabel" not in text:
        text = replace_once(
            text,
            '            self.tm_key_input = QLineEdit()\n',
            r'''            self.lbl_tm_connected = QLabel("Not connected")
            self.lbl_tm_connected.setStyleSheet(
                "color:#888888;font-size:9px;font-family:monospace;"
            )
            tm_layout.addWidget(self.lbl_tm_connected)
            tm_rename_row = QHBoxLayout()
            self.tm_rename_input = QLineEdit()
            self.tm_rename_input.setPlaceholderText("Rename connected device")
            tm_rename_row.addWidget(self.tm_rename_input, 1)
            self.btn_tm_rename = QPushButton("RENAME")
            self.btn_tm_rename.clicked.connect(self._tm_rename_device)
            tm_rename_row.addWidget(self.btn_tm_rename)
            tm_layout.addLayout(tm_rename_row)

'''
            + '            self.tm_key_input = QLineEdit()\n',
            "PyQt connected-device widgets",
        )

    if "def _tm_rename_device" not in text:
        text = replace_once(
            text,
            "        def _tm_submit_job(self) -> None:\n",
            r'''        def _tm_rename_device(self) -> None:
            device_id = self.tm_rename_input.property("device_id") or ""
            new_name = self.tm_rename_input.text().strip()
            if not device_id or not new_name:
                self.lbl_tm_status.setText("No connected device / empty name")
                return
            try:
                self.tm_client.rename_device(device_id, new_name)
                self.lbl_tm_status.setText(f"Renamed device to {new_name}")
                self._refresh_tetramesh()
            except Exception as e:
                self.lbl_tm_status.setText(f"Rename failed: {e}")

'''
            + "        def _tm_submit_job(self) -> None:\n",
            "PyQt rename method",
        )

    if "self.lbl_tm_connected.setText" not in text:
        text = replace_once(
            text,
            '            ops = [o.get("id") for o in jobs.get("available_operations", []) if o.get("id")]\n',
            r'''            peers = [
                p for p in state.get("connections", {}).get("peers", [])
                if p.get("online")
            ]
            if peers:
                peer = peers[0]
                self.lbl_tm_connected.setText(
                    f"Connected to {peer.get('device_name')} "
                    f"({peer.get('transport') or 'unknown'})"
                )
                self.lbl_tm_connected.setStyleSheet(
                    "color:#00d266;font-weight:bold;font-size:11px;font-family:monospace;"
                )
                self.tm_rename_input.setProperty("device_id", peer.get("device_id"))
                if not self.tm_rename_input.hasFocus():
                    self.tm_rename_input.setText(str(peer.get("device_name") or ""))
            else:
                self.lbl_tm_connected.setText("Not connected — pair by QR/key or USB")
                self.lbl_tm_connected.setStyleSheet(
                    "color:#888888;font-size:9px;font-family:monospace;"
                )
                self.tm_rename_input.setProperty("device_id", "")
            ops = [o.get("id") for o in jobs.get("available_operations", []) if o.get("id")]
''',
            "PyQt connected-device refresh",
        )

    if "qrcode.QRCode(" not in text:
        text = replace_once(
            text,
            "                    img = qrcode.make(payload)\n",
            "                    qr = qrcode.QRCode(\n"
            "                        error_correction=qrcode.constants.ERROR_CORRECT_L,\n"
            "                        box_size=8, border=4,\n"
            "                    )\n"
            "                    qr.add_data(payload)\n"
            "                    qr.make(fit=True)\n"
            '                    img = qr.make_image(fill_color="black", back_color="white")\n',
            "PyQt QR low-density generation",
        )
    if "360, 360" not in text:
        if "300, 300" not in text:
            text = replace_once(
                text,
                "                            180, 180,\n",
                "                            300, 300,\n",
                "PyQt QR larger display",
            )
        text = replace_once(
            text,
            "                            300, 300,\n",
            "                            360, 360,\n",
            "PyQt QR largest display",
        )

    # --- Revision 2.20 additions: desktop boost + benchmark control ---
    if "def boost_benchmark(self" not in text:
        text = replace_once(
            text,
            "    def close(self) -> None:\n",
            r'''
    def boost_benchmark(self) -> dict:
        if not self.ensure_started():
            raise RuntimeError(self.last_error or "TetraMesh launcher unavailable")
        return self._request("/api/boost", payload={}, timeout=20.0)

'''
            + "    def close(self) -> None:\n",
            "TetraMeshClient boost benchmark method",
        )

    if "self.btn_tm_boost" not in text:
        text = replace_once(
            text,
            "            tm_layout.addLayout(tm_rename_row)\n",
            r'''            tm_layout.addLayout(tm_rename_row)
            tm_boost_row = QHBoxLayout()
            self.btn_tm_boost = QPushButton("BOOST DESKTOP + BENCHMARK")
            self.btn_tm_boost.clicked.connect(self._tm_boost_benchmark)
            tm_boost_row.addWidget(self.btn_tm_boost)
            self.lbl_tm_boost = QLabel("Idle")
            self.lbl_tm_boost.setStyleSheet(
                "color:#888888;font-size:9px;font-family:monospace;"
            )
            self.lbl_tm_boost.setWordWrap(True)
            tm_boost_row.addWidget(self.lbl_tm_boost, 1)
            tm_layout.addLayout(tm_boost_row)
''',
            "PyQt boost benchmark widgets",
        )

    if "def _tm_boost_benchmark" not in text:
        text = replace_once(
            text,
            "        def _tm_submit_job(self) -> None:\n",
            r'''        def _tm_boost_benchmark(self) -> None:
            self.lbl_tm_boost.setText("Warming TetraKernel + running 1 MiB benchmark…")
            try:
                res = self.tm_client.boost_benchmark()
                self.lbl_tm_boost.setText(str(res.get("summary", res)))
                self.lbl_tm_boost.setStyleSheet(
                    "color:#00d266;font-size:9px;font-family:monospace;"
                )
                self._refresh_tetramesh()
            except Exception as e:
                self.lbl_tm_boost.setText(f"Boost failed: {e}")
                self.lbl_tm_boost.setStyleSheet(
                    "color:#ef4444;font-size:9px;font-family:monospace;"
                )

'''
            + "        def _tm_submit_job(self) -> None:\n",
            "PyQt boost benchmark method",
        )

    # --- Revision 2.21: honest telemetry labels + simple-mode wording ---
    if "MONITORED / TELEMETRY PROCESSES" not in text:
        text = text.replace("INJECTED PROCESSES", "MONITORED / TELEMETRY PROCESSES")
    if "Telemetry / monitored processes only" not in text:
        text = replace_once(
            text,
            "            table_layout.addLayout(table_hdr)\n",
            "            table_layout.addLayout(table_hdr)\n"
            "            self.lbl_table_note = QLabel(\n"
            "                \"Telemetry / monitored processes only — not kernel acceleration of system daemons.\"\n"
            "            )\n"
            "            self.lbl_table_note.setStyleSheet(\n"
            "                \"color:#888888;font-size:8px;font-family:monospace;\"\n"
            "            )\n"
            "            self.lbl_table_note.setWordWrap(True)\n"
            "            table_layout.addWidget(self.lbl_table_note)\n",
            "PyQt telemetry table note",
        )
    if "WARMUP TIMING TEST" not in text:
        text = text.replace("BOOST DESKTOP + BENCHMARK", "WARMUP TIMING TEST")
        text = text.replace(
            "Warming TetraKernel + running 1 MiB benchmark…",
            "Running local warmup timing test…",
        )

    if text == original:
        print("tkd already integrated (no changes)")
        return 0

    backup = target.with_name(target.name + ".backup-pre-tetramesh")
    if not backup.exists():
        shutil.copy2(target, backup)
    tmp = target.with_suffix(".tmp-tetramesh")
    tmp.write_text(text)
    tmp.chmod(target.stat().st_mode | 0o111)
    tmp.replace(target)
    print(f"patched {target} (backup: {backup})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
