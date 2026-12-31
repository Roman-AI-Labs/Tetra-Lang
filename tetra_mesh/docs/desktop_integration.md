# TetraMesh × TetraKernel Desktop Integration

This document describes the user-level desktop integration installed by
`scripts/install_desktop_integration.sh`.

## What gets installed (no sudo / no system changes)

| Item | Path |
|------|------|
| Launcher binary | `~/.local/lib/tetramesh/tetramesh-launcher` |
| Wrapper script | `~/.local/bin/tetramesh` |
| Application icon | `~/.local/share/icons/tetramesh.png` + hicolor sizes |
| Desktop entry | `~/Desktop/TetraMesh.desktop` |
| Application menu entry | `~/.local/share/applications/tetramesh.desktop` |

The wrapper sources `~/.local/etc/tetrakernel/env.conf` when present (so
`TK_LIB_PATH`, `TK_ENABLE`, and `TK_DISABLE` are honored) and exports
`TETRAMESH_TETRAKERNEL_PATH` so TetraMesh discovers the installed
`~/.local/lib/libtetrakernel.so`.

## Launching

Double-click **TetraMesh** on the desktop or open it from the application menu.
The launcher:

1. initializes the pure-Rust TetraMesh coordinator backend;
2. loads TetraKernel through the optional dynamic loader (or falls back to pure
   Rust when unavailable/disabled);
3. binds a local dashboard server on **127.0.0.1** only (default port 38421,
   falling back to an ephemeral port if busy);
4. opens the browser at a URL containing a random per-launch token.

Every API request requires that token (`?token=` or `X-Tetramesh-Token`) and the
comparison is constant-time. The embedded PhaseLink dashboard polls `/api/state`
and supports job submission/cancellation, pairing payload display, pairing from
QR, worker connection/revocation, topology, resource monitoring, adaptive
transport, recovery history, and TetraKernel status.

## CLI options

```bash
~/.local/bin/tetramesh                    # launch dashboard + open browser
~/.local/bin/tetramesh --no-browser       # print URL without opening browser
~/.local/bin/tetramesh --port 40000       # explicit loopback port
~/.local/bin/tetramesh --print-kernel     # print TetraKernel status and exit
```

## Verification performed

```bash
~/.local/bin/tetramesh --print-kernel
desktop-file-validate ~/.local/share/applications/tetramesh.desktop
```

- TetraKernel 0.1.0 loaded from `/home/daniel/.local/lib/libtetrakernel.so`
  (features: arena, ring, memo, batch_ops).
- Launcher smoke test: `/api/health`, `/api/state`, job submission (`blake3`),
  checksum verification, and `/api/pairing` succeeded over the token-gated
  loopback API.
- Desktop entry passes `desktop-file-validate`.

## PyQt6 TetraKernel dashboard integration

The installed TetraKernel PyQt6 tray/dashboard (`~/.local/bin/tkd`) is patched
by `scripts/integrate_tkd_tetramesh.py` (backup:
`~/.local/bin/tkd.backup-pre-tetramesh`). The integration adds:

- A **TETRAMESH × TETRAKERNEL PHASELINK** panel in the dashboard with live
  TetraMesh phase/worker/job/speedup/TetraKernel status, operation selector,
  input field, execution mode selector, **SUBMIT JOB**, and **OPEN PHASELINK**.
- A tray menu entry **🧩 TetraMesh PhaseLink Dashboard** that opens the dashboard
  and the browser PhaseLink UI.
- A cyan mesh-node overlay on the TetraKernel claw-T tray/window icon.
- Automatic lifecycle of the local launcher process owned by the PyQt app
  (terminated when the daemon quits).

Restart the daemon after applying/updating the integration:

```bash
~/.local/bin/tkd --stop
nohup ~/.local/bin/tkd >/dev/null 2>&1 &
```

## QR, IP+key, USB pairing and Android APK (Revision 2.18)

- Desktop launcher serves the vendored QR renderer (`/qrcode.js`), browser QR
  scanner (`/jsQR.js`), `/api/pair_connect`, `/api/usb_devices`, and
  `/api/usb_connect`. The local dashboard shows **My Pairing QR**, supports
  scanning a phone QR with the browser camera, pairing by IP + key, and
  detecting/connecting ADB USB devices (`adb forward tcp:15555 tcp:15555`).
- PyQt6 dashboard adds **Show My QR**, **Pair & Connect**, and **USB
  Auto-Connect** controls.
- Android APK: `android/app/build/outputs/apk/debug/TetraMesh-debug.apk`
  (TetraMesh 0.2.0, arm64-v8a, bundles `libtetramesh.so` + `libtetrakernel.so`).
  It auto-starts the TLS/TMP listener on port 15555, shows a pairing QR/key/IP,
  scans desktop QR codes (CAMERA approved), accepts a USB prompt to set up
  Wi-Fi + Bluetooth (BLE advertising/scanning; BLE data transport pending), and
  provides TetraKernel autopilot boost + advanced target-app selection.

## Revision 2.20 — auto USB, connected banner, laptop boost, select-all and benchmarks

- Desktop launcher auto-connects authorized ADB devices every 2 s (starts the
  Android app if needed, creates `adb reverse tcp:15557 → launcher_port` and
  `adb forward tcp:15555/15556`, pins the phone QR, connects over USB TMP with
  an 8 s timeout). Phone `UsbAutoConnector` polls the desktop public pairing
  envelope over raw loopback HTTP and re-pins on fingerprint change.
- Connected-device banner on desktop/PyQt/Android shows **Connected to
  `<device>`** with transport/id and a rename control (`/api/rename_device`
  on desktop; persisted peer alias on Android).
- QR rendering uses ECC L with a 4-module quiet zone and larger displays
  (desktop 420 px, PyQt 360 px, Android 300 dp); verified with ZXing core.
- Desktop launcher endpoints: `POST /api/boost` (token-gated TetraKernel warmup
  + 1 MiB transform before/after benchmark), `GET /api/pairing_public`
  (public pairing QR + per-launch scoped `control_token`), and
  `POST /api/peer_boost` (requires `X-Tetramesh-Peer-Token`; runs the same
  fixed allowlisted warmup/benchmark for the phone's **Boost Connected
  Laptop** button).
- Android Boost card: Select all applications (143 launchable apps), Clear,
  Select all profiles, accessible running processes, four workload profiles,
  Autopilot toggle (honoured by autoTick), per-app Boost, and **Benchmark
  before/after** (TetraKernel arena ops, best of five). PyQt panel adds
  **BOOST DESKTOP + BENCHMARK**; desktop dashboard adds **Boost desktop +
  benchmark**.
- Honest limits: cross-process app injection still requires root/Shizuku and
  is not performed; laptop boost works only while the USB ADB reverse tunnel
  is present; benchmark numbers are measured deterministic workloads (arena
  ops on phone, 1 MiB transform on laptop), not third-party app FPS.

## Simple Mode QR pairing and automatic USB sync

- The pure-Rust launcher dashboard (`launcher_ui.html`) and the `tkd` Simple
  Mode window both render the desktop's pairing QR code directly, with an
  **Open Pairing (5 min)** / **Pair Phone** control to arm the pairing window.
- The Android app includes **Scan PC QR code (pair without USB)**: scanning the
  desktop QR pins the PC certificate, posts the phone pairing key to the PC
  helper over LAN HTTP, and runs the two-way Wi-Fi boost without a USB cable.
- `POST /api/pair_phone` now returns immediately after pinning and connects
  back to the phone worker asynchronously, avoiding the old 3-second phone
  HTTP timeout.
- USB auto-sync still launches/bridges/pairs/connects the phone automatically.
  Both sides retain Wi-Fi endpoints learned during USB pairing: the phone
  immediately kicks a Wi-Fi auto-boost tick, and the desktop preserves the
  phone's Wi-Fi endpoint so it reconnects over Wi-Fi after USB is unplugged.

## Notes and limits

- The Tauri shell remains the primary packaging path when WebKit/npm are
  available; this launcher is the working fallback for hosts without them.
- The icon is generated by `scripts/generate_tetramesh_icon.py` (Pillow).
- Uninstall by removing the five paths in the table above and the optional
  compatibility symlink `~/.local/share/tetramesh/libtetrakernel.so`.
- No TetraKernel files were modified; the integration uses its public C ABI,
  installed library, and `env.conf`.
