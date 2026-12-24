## 23. TetraKernel Integration

### 23.1 Purpose

TetraKernel is an optional, compiled C library (`libtetrakernel.so` / `tetrakernel.dll`) that accelerates specific operations through:
- Phase-scoped memory arenas with arena-level deallocation
- Zero-copy ring buffers for inter-thread data transfer
- Deterministic memoisation caches (LRU, 256-entry hash)
- Write-behind coalescing for batch output
- AVX2-accelerated batch operations (vector arithmetic, matrix multiply)

TetraKernel is verified at 150 passing unit tests. The ABI is stable and versioned.

### 23.2 Loading Strategy

```rust
struct TetraKernelLoader {
    library: Option<libloading::Library>,
    capi: Option<TetraKernelCapi>,
    version: Option<SemVer>,
    features: FeatureFlags,
}

bitflags! {
    struct FeatureFlags: u8 {
        const ARENA       = 0x01;
        const RING_BUFFER = 0x02;
        const MEMO_CACHE  = 0x04;
        const BATCH_OPS   = 0x08;
        const AVX2        = 0x10;
    }
}
```

Loading sequence:
1. Look for `libtetrakernel.so` in: `/data/local/tmp/` (Android), `$HOME/.tetramesh/` (Linux), or `%APPDATA%\TetraMesh\` (Windows).
2. If found, dynamically load via `libloading`.
3. Verify version against expected `TETRAKERNEL_VERSION` constant.
4. Probe features: `tk_has_avx2()`, arena init, ring buffer test.
5. If all checks pass: `TetraKernelMode::Accelerated(features)`.
6. If not found or checks fail: `TetraKernelMode::Software` (pure Rust fallback).

### 23.3 C API Binding

```rust
// Rust FFI bindings (generated from tetrakernel.h)
extern "C" {
    fn tk_arena_create(capacity: u64) -> *mut TkArena;
    fn tk_arena_alloc(arena: *mut TkArena, size: u64) -> *mut c_void;
    fn tk_arena_reset(arena: *mut TkArena);
    fn tk_arena_destroy(arena: *mut TkArena);
    fn tk_arena_stats(arena: *const TkArena) -> TkArenaStats;

    fn tk_ring_create(name: *const c_char, capacity: u64) -> *mut TkRing;
    fn tk_ring_write(ring: *mut TkRing, data: *const u8, len: u64, timeout_ms: u32) -> i32;
    fn tk_ring_read(ring: *mut TkRing, buf: *mut u8, capacity: u64, timeout_ms: u32) -> i64;
    fn tk_ring_destroy(ring: *mut TkRing);

    fn tk_memo_create(entry_count: u32) -> *mut TkMemoCache;
    fn tk_memo_get(cache: *const TkMemoCache, key: u64) -> *const TkMemoEntry;
    fn tk_memo_put(cache: *mut TkMemoCache, key: u64, data: *const u8, len: u64);
    fn tk_memo_invalidate(cache: *mut TkMemoCache, key: u64);
    fn tk_memo_destroy(cache: *mut TkMemoCache);

    fn tk_batch_vec_add(a: *const f64, b: *const f64, out: *mut f64, count: u64) -> i32;
    fn tk_batch_vec_mul(a: *const f64, b: *const f64, out: *mut f64, count: u64) -> i32;
    fn tk_batch_mat_mul(a: *const f64, b: *const f64, out: *mut f64, m: u32, n: u32, k: u32) -> i32;
    fn tk_has_avx2() -> i32;

    fn tk_disabled() -> i32;
}
```

### 23.4 Safe Rust Wrapper

```rust
pub struct TetraKernel {
    arena: Option<TkArenaHandle>,
    ring: Option<TkRingHandle>,
    memo: Option<TkMemoHandle>,
    batch: Option<TkBatchHandle>,
}

impl TetraKernel {
    pub fn load() -> Result<Self, TkLoadError> { /* ... */ }

    pub fn arena_alloc(&self, size: u64) -> Option<TkAllocation> {
        self.arena.as_ref().map(|a| a.alloc(size))
    }

    pub fn ring_transfer(&self, data: &[u8], timeout_ms: u32) -> Result<(), TkRingError> {
        self.ring.as_ref().ok_or(TkRingError::NotLoaded)?
            .write(data, timeout_ms)
    }

    pub fn memo_lookup(&self, key: u64) -> Option<&[u8]> {
        self.memo.as_ref()?.get(key)
    }

    pub fn batch_vec_add(&self, a: &[f64], b: &[f64]) -> Result<Vec<f64>, TkBatchError> {
        if !self.has_avx2() {
            return Err(TkBatchError::Avx2NotAvailable);
        }
        self.batch.as_ref().ok_or(TkBatchError::NotLoaded)?
            .vec_add(a, b)
    }
}
```

### 23.5 Fallback Strategy

Every TetraKernel-accelerated operation has a pure Rust fallback:

```rust
fn matrix_multiply(a: &[f64], b: &[f64], m: u32, n: u32, k: u32) -> Vec<f64> {
    if let Ok(result) = TETRAKERNEL.batch_mat_mul(a, b, m, n, k) {
        metrics.increment("tetrakernel.matmul.accelerated");
        return result;
    }
    metrics.increment("tetrakernel.matmul.software");
    software_matrix_multiply(a, b, m, n, k)
}
```

The fallback path is always available. TetraKernel is a performance optimisation, not a dependency.

### 23.6 Kill-Switch

```rust
pub fn is_tetrakernel_disabled() -> bool {
    std::env::var("TK_DISABLE")
        .map(|v| v == "1")
        .unwrap_or(false)
}

pub fn load_tetrakernel() -> TetraKernelMode {
    if is_tetrakernel_disabled() {
        log::info!("TetraKernel disabled by TK_DISABLE=1");
        return TetraKernelMode::Software;
    }
    // ... proceed with load ...
}
```

### 23.7 Installed-Library Discovery and Dashboard Status (Revision 2.16)

TetraKernel's installed layout places `libtetrakernel.so` in
`~/.local/lib/libtetrakernel.so` and its daemon configuration in
`~/.local/etc/tetrakernel/env.conf` (including `TK_LIB_PATH`, `TK_ENABLE`,
`TK_DISABLE`, and subsystem toggles). TetraMesh's runtime discovery order was
extended to match that real deployment:

1. `TETRAMESH_TETRAKERNEL_PATH` (TetraMesh-specific override)
2. `TK_LIB_PATH` (TetraKernel `env.conf` library path)
3. `~/.tetramesh/libtetrakernel.so`
4. `~/.local/lib/libtetrakernel.so`
5. `~/.local/share/tetramesh/libtetrakernel.so`
6. `/data/local/tmp/libtetrakernel.so`
7. `libtetrakernel.so` (current working directory)

The loaded library path is retained by `TetraKernel::library_path()`. The
dashboard model exposes a `tetrakernel` status object
(`available`, `version`, `library_path`, `features`, `kill_switch_active`)
rendered by both the React dashboard types and the local launcher UI. The ABI
layout is verified against the read-only public header
(`tetrakernel.h`) by a runtime size/offset test (telemetry structs 40/40/40
bytes, snapshot 128 bytes, ring header 248 bytes).

---



## 24. Windows Desktop

### 24.1 Architecture

```mermaid
graph TB
    subgraph "Tauri Shell"
        WEBVIEW[WebView2 - PhaseLink Dashboard]
        TAURI_CORE[Tauri Core - Rust]
    end
    subgraph "TetraMesh Backend"
        TM_RT[TetraMesh Runtime - Rust]
        TK_WIN[TetraKernel - tetrakernel.dll]
    end
    subgraph "System"
        USB_W[ADB / USB]
        WIFI_W[Wi-Fi / Ethernet]
    end
    WEBVIEW --> TAURI_CORE
    TAURI_CORE --> TM_RT
    TM_RT --> TK_WIN
    TM_RT --> USB_W
    TM_RT --> WIFI_W
```

### 24.2 Technology Stack

| Component | Technology | Notes |
|-----------|-----------|-------|
| Shell | Tauri 2.x | Lightweight; Rust backend + web frontend |
| Frontend | React + TypeScript + D3.js | PhaseLink Dashboard rendering |
| Backend | Rust (same binary as TetraMesh runtime) | Co-located; no IPC overhead |
| WebView | WebView2 (Edge Chromium) | System component; always available on Win10+ |
| USB | ADB bundled | ADB binary shipped in app resources |
| Installer | WiX Toolset (MSI) | Standard Windows installer |

### 24.3 Tauri Command Interface

```rust
#[tauri::command]
fn initialize_tetramesh(config: String) -> Result<String, String> {
    let cfg: TetraMeshConfig = serde_json::from_str(&config)
        .map_err(|e| e.to_string())?;
    tetramesh_runtime::initialize(&cfg)
        .map(|r| serde_json::to_string(&r).unwrap())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn submit_job(job_json: String) -> Result<String, String> {
    tetramesh_runtime::submit_job(&job_json)
        .map(|r| serde_json::to_string(&r).unwrap())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_dashboard_state() -> Result<String, String> {
    let state = tetramesh_runtime::get_dashboard_state();
    serde_json::to_string(&state).map_err(|e| e.to_string())
}
```

### 24.4 Windows-Specific Considerations

- **ADB path:** Look for `adb.exe` in `%LOCALAPPDATA%\TetraMesh\platform-tools\`. Bundle with app or auto-download on first launch.
- **Firewall:** Add a Windows Firewall rule during installation for the TMP port (user-prompted).
- **USB driver:** ADB requires the standard Google USB driver for device detection. Windows may need driver installation for some Android devices.
- **WebView2:** Bundled with Windows 10 (version 1809+) and Windows 11. App installer checks for WebView2; auto-downloads evergreen bootstrapper if missing.
- **Build target:** `x86_64-pc-windows-msvc` for Rust code.
- **Installer:** MSI package signed with a code-signing certificate (required for distribution).

### 24.5 Directory Layout

```
C:\Users\<user>\AppData\Local\TetraMesh\
├── config.toml
├── certificates\
│   ├── device_<id>.pem
│   └── trusted_peers\
├── platform-tools\
│   └── adb.exe
├── tetrakernel.dll          (optional)
├── logs\
│   └── tetramesh_<date>.log
└── cache\
    └── capabilities_cache.json
```

---

## 25. Linux Desktop

### 25.1 Architecture

Same as Windows (Section 24.1) with platform-specific substitutions:
- WebView: `webkit2gtk` (system package)
- USB: ADB from system package or bundled
- Installer: AppImage / Flatpak / `.deb`

### 25.2 Technology Stack

| Component | Technology | Notes |
|-----------|-----------|-------|
| Shell | Tauri 2.x | Same as Windows |
| Frontend | React + TypeScript + D3.js | Same codebase as Windows |
| Backend | Rust | Same crate as Windows |
| WebView | webkit2gtk-4.1 | System dependency |
| USB | ADB | `android-tools-adb` package or bundled |
| Installer | AppImage (primary), Flatpak, .deb | Multi-format distribution |

### 25.3 Linux-Specific Considerations

- **webkit2gtk:** Must be installed as a system dependency. Tauri setup guide covers this. The `.deb` package declares the dependency.
- **ADB path:** Look for `adb` on `$PATH` first; fall back to `$HOME/.local/share/tetramesh/platform-tools/adb`.
- **Firewall:** No automatic firewall rule. User must allow the TMP port if using a firewall (documented in setup guide).
- **USB permissions:** User must have appropriate udev rules for Android device access (documented in setup guide; known issue with `adb devices` showing "no permissions").
- **Build target:** `x86_64-unknown-linux-gnu` for Rust code.
- **Runtime dependencies:** `libwebkit2gtk-4.1`, `libgtk-3`, `libayatana-appindicator3`, `librsvg`, `libssl3`, `libsoup-3.0`.

### 25.4 Directory Layout

```
$HOME/.local/share/tetramesh/
├── config.toml
├── certificates/
├── platform-tools/
│   └── adb
├── libtetrakernel.so          (optional)
├── logs/
└── cache/

$HOME/.config/tetramesh/
└── settings.json
```

### 25.5 Desktop Feature Parity

| Feature | Windows | Linux |
|---------|---------|-------|
| Full TetraMesh runtime | ✅ | ✅ |
| PhaseLink Dashboard | ✅ (WebView2) | ✅ (webkit2gtk) |
| USB transport | ✅ (ADB) | ✅ (ADB) |
| Wi-Fi transport | ✅ | ✅ |
| TetraKernel | ✅ (.dll) | ✅ (.so) |
| Tray icon | ✅ | ✅ |
| Auto-start | ✅ (registry) | ✅ (autostart .desktop) |
| Shizuku | N/A | N/A |
| Consumer USB | — (future) | — (future) |

### 25.6 Local Launcher and Desktop Integration (Revision 2.16)

When the Tauri/WebKit toolchain or npm dependencies are unavailable on a host,
TetraMesh still provides a working desktop entry point through the pure-Rust
`tetramesh-launcher` binary (`crates/tetramesh-desktop/src/launcher.rs`). It:

- binds **127.0.0.1 only** and requires a random per-launch token for every
  request (`?token=` or `X-Tetramesh-Token`, compared in constant time);
- serves an embedded PhaseLink dashboard (`launcher_ui.html`) covering session
  metrics, TetraKernel status, phase trail, resource monitor, workload
  submission/queue/history, pairing/connect/revoke, topology, adaptive
  transport, and recovery history;
- drives the same pure-Rust backend commands as the Tauri shell
  (`initialize_tetramesh`, `submit_job`, `get_dashboard_state`, pairing,
  connect, revoke, cancel);
- loads TetraKernel via the optional dynamic loader and reports availability,
  version, library path, features, and kill-switch state;
- supports `--print-kernel` for a terminal status view and `--no-browser`,
  `--port`, `--device-id`, and `--device-name` options.

**User-level installation (no root/sudo):** `scripts/install_desktop_integration.sh`
builds the release launcher, installs it under `~/.local/lib/tetramesh/`, writes
a wrapper at `~/.local/bin/tetramesh` that sources
`~/.local/etc/tetrakernel/env.conf` when present and exports
`TETRAMESH_TETRAKERNEL_PATH`, installs the TetraMesh × TetraKernel icon
(generated by `scripts/generate_tetramesh_icon.py`) under
`~/.local/share/icons/` and hicolor theme sizes, and writes desktop entries to
`~/Desktop/TetraMesh.desktop` and `~/.local/share/applications/tetramesh.desktop`.
The Tauri shell remains the primary packaging path when its toolchain is
available; the launcher is a safe, honest fallback with the same backend.

### 25.7 PyQt6 TetraKernel Dashboard Integration (Revision 2.17)

The installed TetraKernel PyQt6 tray/dashboard (`~/.local/bin/tkd`, user-level
autostart `~/.config/autostart/tkd.desktop`) is integrated with TetraMesh via
`scripts/integrate_tkd_tetramesh.py` (pre-patch backup:
`~/.local/bin/tkd.backup-pre-tetramesh`). The integration:

- adds a `TetraMeshClient` that manages the local launcher subprocess
  (`~/.local/bin/tetramesh --no-browser`), parses the token-gated loopback URL,
  and uses the same `/api/state`, `/api/health`, and `/api/submit` endpoints;
- adds a **TETRAMESH × TETRAKERNEL PHASELINK** panel to the PyQt6 dashboard
  showing live phase, worker, job completion/failure, measured average speedup,
  and TetraKernel version/features/kill-switch status, with operation selector,
  input payload, execution mode, **SUBMIT JOB**, and **OPEN PHASELINK**;
- adds a tray menu action **🧩 TetraMesh PhaseLink Dashboard**;
- overlays cyan connected mesh nodes on the TetraKernel claw-T tray/window icon;
- updates the dashboard/window title to `TetraKernel × TetraMesh Elite Dashboard`
  and terminates the owned launcher process on daemon quit.

The integration is user-level (no sudo required) and preserves the original
TetraKernel script as a backup; the TetraKernel source repository is not
modified.

### 25.8 TetraMesh Android APK, QR Pairing and Autopilot (Revision 2.18)

The TetraMesh Android app (application id `com.romainlabs.tetramesh`, label
`TetraMesh`, version 0.2.0) now bundles both native libraries:

- `libtetramesh.so` — Rust worker runtime, JNI bridge, mutual-TLS TMP listener.
- `libtetrakernel.so` — TetraKernel ARM64 library (copied read-only from the
  existing TetraKernel build output) plus `io.tetrakernel.NativeBridge`.

**Pairing and auto-connect (both desktop and Android):**
- On service start the Android worker automatically starts the TLS/TMP listener
  on `0.0.0.0:15555` (fallback ephemeral), detects the Wi-Fi IP, and builds the
  pairing payload (device id, certificate DER, fingerprint, endpoint).
- Android dashboard shows a **My Pairing QR** (ZXing core), endpoint, pairing
  key/fingerprint, USB prompt, and Wi-Fi/Bluetooth setup status; it can scan the
  desktop QR with the camera (`zxing-android-embedded`, CAMERA permission
  explicitly approved) or paste a pairing key/QR payload.
- Desktop launcher serves QR/pairing endpoints (`/api/pairing`, `/api/pair_connect`,
  `/api/usb_devices`, `/api/usb_connect`) and the embedded PhaseLink UI renders
  the desktop QR (vendored `qrcode.js`), scans QR via browser camera (vendored
  `jsQR.js`), and supports IP + key manual pairing.
- USB auto-connect uses ADB device detection and `adb forward tcp:15555
  tcp:15555`; accepting the Android USB prompt sets up Wi-Fi/Bluetooth and
  starts BLE advertising/scanning (BLE data transport remains a separate
  milestone; status is reported honestly).
- PyQt6 TetraKernel dashboard adds **Show My QR**, **Pair & Connect** (QR/key +
  optional IP), and **USB Auto-Connect** controls.

**TetraKernel autopilot / boost:**
- Worker service applies TetraKernel warmup automatically (arena/ring/memo
  probe) and reports kernel version/features/kill-switch.
- Dashboard exposes boost enable/autopilot switches, **Boost now**, and an
  advanced target-app selector (launchable apps via `<queries>` intent) that
  launches/boosts chosen app profiles.
- Honest boundary: cross-process code injection is not performed; autopilot
  applies TetraKernel warmup and allowlisted AI preprocessing/offload profiles
  (no arbitrary code execution, no model inference; Section 9.6 preserved).

**Verification:** debug APK built with Gradle 8.10.2/AGP 8.7.3/JDK 17/SDK 34/
NDK 26.1, signed v2, sideloaded to the connected Samsung device; worker service
running, listener on port 15555, permissions (CAMERA, POST_NOTIFICATIONS,
BLUETOOTH_SCAN/CONNECT/ADVERTISE, Shizuku API_V23) granted via ADB; desktop
launcher smoke test returned QR payload, kernel 0.1.0, and detected the USB ADB
serial.

### 25.9 USB Auto-Connect, Connected-Device Banner, QR Reliability, Laptop Boost and Benchmarks (Revision 2.20)

Revision 2.20 hardens the bidirectional pairing/boost experience while keeping
the allowlist, explicit-consent and loopback-token security boundaries:

- **Reliable QR rendering/scanning:** pairing QRs use error-correction level L
  with a full 4-module quiet zone and larger displays (desktop 420 px, PyQt
  360 px, Android 300 dp); Android uses ZXing core (`MARGIN=4`, size 1024) and
  `zxing-android-embedded` QR-only capture, while the desktop dashboard uses
  vendored `qrcode.js` (`margin=16` px = 4 modules at `cellSize=4`) and
  `jsQR.js` with 1280×720 camera capture. Both desktop and phone QRs were
  decoded by the ZXing core reader in verification.
- **Automatic USB pairing/connection:** the desktop launcher polls ADB devices
  every 2 s, starts the Android app if needed, creates `adb reverse
  tcp:15557 → launcher_port` plus `adb forward tcp:15555/15556`, fetches the
  phone pairing payload from `127.0.0.1:15556/pairing`, pins it, and connects
  the TMP worker over USB with a bounded timeout. The phone polls
  `127.0.0.1:15557/api/pairing_public` using a raw loopback HTTP/1.0 socket
  (avoids cleartext/OkHttp policy and keep-alive issues; a scoped
  `network_security_config` also permits loopback only), re-pins whenever the
  desktop certificate fingerprint changes, and marks the peer connected.
- **Connected device banner + rename:** both apps show a prominent
  **Connected to `<device name>`** banner with transport/device id and a
  rename control. Rename is local display state (`/api/rename_device` on
  desktop, persisted `tetramesh_peer` alias on Android) and never changes
  certificates or trust.
- **Mega boost UI:** the Android Boost card provides Select all applications
  (all launchable apps), Clear, Select all process/workload profiles, per-app
  Boost launch, Boost enabled, Autopilot (auto-boost, honoured by the periodic
  worker loop), and honest disclosure that cross-process injection requires
  root/Shizuku and is not performed. Process/workload profiles cover the
  worker process plus allowlisted AI/Ollama, terminal/VSCode and browser/media
  profiles; accessible running processes are shown for transparency.
- **Before/after benchmarks:** phone `BoostManager.runBenchmark` measures
  deterministic TetraKernel arena operations (8,192 ops, best of five, JNI
  warmup) before and after boost and displays before/after ms and speedup.
  Desktop `/api/boost` runs fixed TetraKernel warmup (arena phase 42 + ring)
  and a 1 MiB `batch_xor_transform` before/after benchmark; both desktop
  dashboard and PyQt panel expose a **Boost desktop + benchmark** action.
- **Phone boosts laptop:** desktop `/api/pairing_public` returns the public
  pairing QR plus a per-launch, scoped `control_token`. Over the ADB reverse
  tunnel the phone posts to `/api/peer_boost` with
  `X-Tetramesh-Peer-Token`; the endpoint accepts only that token and runs the
  fixed allowlisted TetraKernel warmup/benchmark (no arbitrary commands, no
  remote code execution). The phone UI shows **Boost Connected Laptop** when
  the USB control tunnel is ready and reports the laptop benchmark result.
- **Verification:** real device tests confirmed automatic USB pairing and
  `workers_connected=1` with USB transport, connected banner and rename on
  both sides, phone-initiated laptop boost, before/after benchmarks, Select all
  (143 apps) and profile selection, and remote `RemoteOnly` job execution with
  checksum verification; `cargo test --workspace` (all green) and clippy clean
  for TetraMesh crates; debug APK rebuilt. The phone later disconnected from
  USB during the session, so on-device verification of the final APK after the
  last UI reorder awaits reconnection.

### 25.10 Multi-Endpoint Ollama Request Routing (Revision 2.21)

The desktop coordinator includes an isolated, additive Ollama-compatible HTTP
router (`crates/tetramesh-desktop/src/ollama_router.rs`) for distributing
**complete** inference requests across multiple endpoints (for example local
Ollama plus Ollama/llama.cpp endpoints on other PCs). It does not shard a
model, split one inference computation, accelerate inference kernels, modify
the system Ollama service/model files, modify TetraKernel, or enable Android
inference; those remain outside the current protocol and approval boundary.

- **Endpoint registry:** `TETRAMESH_OLLAMA_ENDPOINTS` accepts comma-separated
  `name=url` or `url` entries (falling back to `TETRAMESH_OLLAMA_ENDPOINT` or
  `http://127.0.0.1:11434` as `local`); duplicate URLs are ignored.
- **Health/RTT:** `GET /api/tags` probes measure health and round-trip time,
  cached for `TETRAMESH_OLLAMA_PROBE_TTL_MS` (default 10 s). Routing strategies
  are `latency` (default), `round_robin`, and `ordered`.
- **Bounded queueing and failover:** each endpoint enforces
  `TETRAMESH_OLLAMA_MAX_CONCURRENCY` (default 1) with a bounded condvar queue
  (`TETRAMESH_OLLAMA_QUEUE_TIMEOUT_SECS`, default 30 s). Idle healthy endpoints
  are preferred; each endpoint is attempted at most once per request with a
  bounded connect/attempt timeout; failed endpoints are marked unhealthy and
  the next candidate is tried.
- **Honest accounting:** per-endpoint attempts/successes/failures, cumulative
  `eval_tokens` and `eval_duration_ms` come only from real attempts and Ollama
  response metadata; `measured_tokens_per_sec` stays `null` until positive
  measured samples exist.
- **Launcher API/UI:** token-gated `GET /api/ollama/endpoints`,
  `POST /api/ollama/probe`, and `POST /api/ollama/generate` (response augmented
  with `tetramesh_route` metadata); the embedded Advanced panel shows endpoint
  health/RTT/measured tok/s with a **Probe endpoints** action.
- **Verification:** 10 router unit tests plus 4 existing adapter tests pass;
  live loopback smoke test with two mock endpoints returned
  `ROUTER_SMOKE_OK`; full workspace tests pass (see Section 45.10).

### 25.11 Desktop Remote Resource Monitoring and Optional Tray (Revision 2.22)

The desktop coordinator automatically monitors trusted Android workers without
any privileged system changes (details in Section 29.6):

- **Automatic discovery/telemetry:** after the existing pairing/TLS/TMP
  handshake and capability exchange, connect sends `ResourceRequest` and stores
  the measured `ResourceResponse`; the launcher's 2-second background loop and
  the Tauri `telemetry_poll_loop` continue bounded updates (skipped for busy
  channels and paused sharing). No new pairing trust path is added.
- **Honest dashboard model:** `RemoteResourceSnapshot` now carries device name,
  transport, online/worker status, architecture, reported logical CPUs,
  aggregate/per-core CPU utilisation, total/available memory and utilisation,
  current/completed jobs, worker execution time, RTT, measured throughput,
  temperature (or `Unavailable`), battery/thermal state, and reliability.
  `ClusterSummary` separates local logical CPUs, remote logical CPUs, total
  reported cluster resources, connected devices, available worker capacity,
  and active distributed jobs. Offline workers stay visible as offline cards
  with active CPU graphs removed and historical counters preserved.
- **UI:** the embedded launcher Simple Mode and React dashboard add the
  **TETRAMESH REMOTE RESOURCES** panel with LOCAL RESOURCES / REMOTE RESOURCES /
  CLUSTER SUMMARY; Advanced Resource Monitor shows the same fields. Existing
  Simple Mode controls and panels remain.
- **Optional tray:** `TrayStatus`/`TrayMenu::from_status` models sharing
  enabled/paused, connected worker count, active remote jobs, connection status,
  and Open/Pause Sharing/Resume Sharing actions. It is a pure-Rust model with no
  new dependencies and does not create or interfere with other tray apps;
  front-ends without OS tray support (browser launcher) ignore it.
- **Verification:** see Section 45.11; physical SM-S901W on-device telemetry
  remains pending until the device is reconnected.

### 25.12 Distributed Execution Verification, Combined Benchmark and Dashboard Visibility (Revision 2.23)

Physical validation on the connected Samsung SM-S901W (`R3CT30DW0YE`,
Android 16, arm64-v8a) confirmed the complete coordinator → scheduler →
mutual-TLS/TMP transport → Android worker → result verification path:

- **Real execution, not simulation:** `matrix_mul` jobs dispatched over USB
  ADB-forwarded mutual TLS completed on the Android worker; the coordinator
  verified worker checksums and deterministic local equivalence. The worker's
  reported completed/execution counters and the coordinator history agreed.
- **Combined local+remote execution:** `crates/tetramesh-desktop/src/combined.rs`
  splits `matrix_mul` by output rows (top half local, bottom half remote,
  concurrently) and assembles the full output. The coordinator uses the
  existing scheduler to select/account the remote worker and the existing
  mutual-TLS `dispatch_remote_job` interface; both half checksums and the
  assembled result are verified bit-for-bit against a full local reference.
- **Benchmark API/UI:** `DesktopApp::run_benchmark(matrix_size, runs)` measures
  local, remote, and combined modes with fresh deterministic per-run seeds
  (avoiding content-addressed memo-cache hits), computes medians and speedups,
  separates worker execution from dispatch/transfer/verification overhead, and
  stores a `BenchmarkReport` in dashboard state. Launcher endpoints
  `POST /api/benchmark`, `GET /api/benchmark`, and `POST /api/submit_combined`
  expose it; Simple Mode and the React mirror show active/completed/failed
  jobs, local/remote/distributed execution medians, speedups, overheads,
  worker connection/resource state, checksum/match status, and timestamp.
  Unmeasured values render as `Not measured` / `Unknown`; no synthetic values.
- **Measured physical result (3-run median, 512×512, USB, final APK):** local
  44.97 ms, remote wall 342.00 ms (worker exec 44.00 ms, dispatch/transfer
  overhead 298.00 ms), combined 241.51 ms (local half 28.88 ms, remote half
  240.13 ms, worker exec 37.00 ms, verification 2.48 ms), speedup remote
  0.131×, combined 0.186×, remote checksum verified and combined output matched
  local bit-for-bit. These are honest measurements: USB/TMP transfer + remote
  execution overhead dominated, so no acceleration is claimed (Section 38.8).
  Host load varied between validation sessions; an earlier run measured
  178.32/781.00/461.17 ms, so absolute values are session-specific.
- **Failure/recovery verification:** host real-TLS/mock E2E tests plus physical
  force-stop/reconnect verified worker offline state, scheduler deregistration,
  active graph removal, cluster total update, historical counter preservation,
  explicit job failure, bounded telemetry timeout, thermal-capacity removal,
  and automatic reconnection. See Sections 29.7 and 45.12.

---

