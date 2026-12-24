## 26. Premium PhaseLink Dashboard

### 26.1 Purpose

The PhaseLink Dashboard is the primary user interface for TetraMesh. It provides real-time visualisation of all system state: connected devices, phase lifecycle, job queue, resource utilisation, transport health, and Shizuku telemetry (when available).

### 26.2 Design Principles

1. **Never fabricate activity.** Every visual element is backed by measured data. "Unknown" or "waiting for data" states are explicitly displayed.
2. **Never present estimates as measurements.** Estimated job duration and measured duration are visually distinct (dashed border vs solid bar).
3. **All resources are visualised as hex-enumerated capacities.** Slots show as `0/0`, `2/4`, `8/16` — never as aggregate percentages that hide fragmentation.
4. **Phase trail is always visible.** The current phase and recent transitions are shown in a persistent header.
5. **PII is never displayed.** Device IDs are truncated (e.g., `a1b2...x9`). IP addresses shown only if the user enables "Show network details."

### 26.3 Layout

```
┌──────────────────────────────────────────────────────────┐
│  TetraMesh PhaseLink                           [Settings] │
│  Phase: REMOTE_EXECUTION  │ Session: active  │ Device: C  │
├──────────────────────────────────────────────────────────┤
│  ┌─────────────────────┐  ┌────────────────────────────┐ │
│  │ Phase Explorer      │  │ Resource Monitor           │ │
│  │ (26)                │  │ (28)                       │ │
│  └─────────────────────┘  └────────────────────────────┘ │
│  ┌─────────────────────┐  ┌────────────────────────────┐ │
│  │ Workload Control    │  │ Connection Control         │ │
│  │ (29)                │  │ (30)                       │ │
│  └─────────────────────┘  └────────────────────────────┘ │
│  ┌──────────────────────────────────────────────────────┐ │
│  │ Adaptive Transport Manager (31)                      │ │
│  └──────────────────────────────────────────────────────┘ │
│  ┌──────────────────────────────────────────────────────┐ │
│  │ Main Dashboard (26) — Job history, session stats     │ │
│  └──────────────────────────────────────────────────────┘ │
└──────────────────────────────────────────────────────────┘
```

### 26.4 Technology Implementation

**Desktop (Tauri):**
```typescript
// React component structure
<DashboardLayout>
  <PhaseTrail phases={currentPhase} history={phaseHistory} />
  <GridLayout>
    <PhaseExplorerPanel />
    <ResourceMonitorPanel />
    <WorkloadControlPanel />
    <ConnectionControlPanel />
  </GridLayout>
  <AdaptiveTransportPanel />
  <MainDashboardPanel />
</DashboardLayout>
```

Data flows from the Tauri backend via `invoke()` commands:
```typescript
const dashboardState = await invoke<DashboardState>('get_dashboard_state');
// Polled at 2Hz for resource monitor; 10Hz for phase transitions
```

**Android (Jetpack Compose):**
```kotlin
@Composable
fun PhaseLinkDashboard(viewModel: DashboardViewModel = hiltViewModel()) {
    val state by viewModel.dashboardState.collectAsState()
    Scaffold(
        topBar = { PhaseTrail(state.currentPhase, state.phaseHistory) }
    ) {
        LazyColumn {
            item { PhaseExplorerCard(state.phase) }
            item { ResourceMonitorCard(state.resources) }
            item { WorkloadControlCard(state.jobs) }
            item { ConnectionControlCard(state.connections) }
            item { AdaptiveTransportCard(state.transport) }
            item { MainDashboardCard(state.stats) }
        }
    }
}
```

---

## 27. Main Dashboard

### 27.1 Contents

The Main Dashboard aggregates summary information:

- **Session Overview:** Device role (Coordinator/Worker/Both), session duration, total jobs processed, total data transferred.
- **Job History Table:** Last 50 jobs with columns: Job ID (truncated), Operation, Status, Duration, Speedup, Worker.
- **Performance Graph:** Rolling 5-minute speedup chart (line graph).
- **Quick Actions:** "New Job," "Connect Device," "Disconnect All," "View Audit Log."

### 27.2 Session Stats

```rust
struct SessionStats {
    session_id: Uuid,
    session_duration: Duration,
    role: DeviceRole,
    total_jobs_submitted: u64,
    total_jobs_completed: u64,
    total_jobs_failed: u64,
    total_bytes_transferred: u64,
    total_cpu_time_local_ms: u64,
    total_cpu_time_remote_ms: u64,
    average_speedup: f64,
    peak_memory_usage_bytes: u64,
    worker_count: u32,
    workers_connected: u32,
}
```

### 27.3 Speedup Chart

```mermaid
%%{init: {'theme': 'base'}}%%
graph LR
    subgraph "Speedup over time"
        direction TB
        A[1.0x baseline] --> B[1.2x] --> C[1.5x] --> D[0.9x local faster] --> E[1.8x]
    end
```

The speedup chart is a real D3.js line graph updating every 5 seconds. Values > 1.0 are in green (remote beneficial); values < 1.0 are in amber (local faster). The 1.0 line is a dashed reference.

### 27.4 Job History Table

| Timestamp | Job ID | Operation | Status | Duration | Speedup | Worker |
|-----------|--------|-----------|--------|----------|---------|--------|
| 14:32:01 | a1b2... | matrix_mul | ✅ | 2.4s | 1.8x | pixel7 |
| 14:31:45 | c3d4... | sha256 | ✅ | 0.1s | 0.7x | local |
| 14:31:22 | e5f6... | zlib_compress | ❌ | — | — | pixel7 (timeout) |

Rows are clickable to show full job details: input size, output size, phase trail, retry history.

---

## 28. Phase Explorer

### 28.1 Purpose

The Phase Explorer visualises the current TetraMesh session's progress through the 10-phase lifecycle. It is a state machine diagram rendered live, with the active phase highlighted and transition history shown as a trail.

### 28.2 Visual Representation

```mermaid
stateDiagram-v2
    [*] --> IDLE: ●
    IDLE --> DISCOVERY: ▸ 14:30:01
    DISCOVERY --> AUTHENTICATION: ▸ 14:30:02
    AUTHENTICATION --> CAPABILITY_NEGOTIATION: ▸ 14:30:03
    CAPABILITY_NEGOTIATION --> WORKLOAD_PREPARATION: ▸ 14:30:04
    WORKLOAD_PREPARATION --> WORKLOAD_DISTRIBUTION: ▸ 14:30:05
    WORKLOAD_DISTRIBUTION --> REMOTE_EXECUTION: ▸ 14:30:06 ● ACTIVE
    REMOTE_EXECUTION --> RESULT_VERIFICATION
    RESULT_VERIFICATION --> COMPLETION
```

The live rendering uses D3.js force-directed graph on desktop; a Canvas-based custom composable on Android.

### 28.3 Phase Details Panel

Clicking on any phase in the explorer shows:
- **Phase ID and name**
- **Entry timestamp** (or "—" if not yet reached)
- **Duration** (time spent in this phase)
- **Transitions from this phase:** List of valid next phases
- **Phase-scoped data:** Count of fold handles active in this phase
- **Errors in this phase:** Any errors that occurred (with timestamps)

### 28.4 Transition Trail

```
IDLE → DISCOVERY (23ms) → AUTHENTICATION (1.2s) → CAPABILITY_NEGOTIATION (340ms)
→ WORKLOAD_PREPARATION (12ms) → WORKLOAD_DISTRIBUTION (45ms)
→ REMOTE_EXECUTION (active — 3.2s elapsed)
```

This trail is always visible in the dashboard header.

---

## 29. Resource Monitor

### 29.1 Purpose

The Resource Monitor displays live resource metrics for the local device and all connected remote devices. Every value is measured, not estimated.

### 29.2 Local Metrics

```rust
struct LocalResourceSnapshot {
    timestamp: Instant,
    cpu_usage_pct: f32,           // Process-level (local TetraMesh process)
    cpu_usage_system_pct: f32,    // System-wide
    memory_rss_bytes: u64,
    memory_available_bytes: u64,
    active_jobs: usize,
    queued_jobs: usize,
    network_rx_bytes_s: f64,
    network_tx_bytes_s: f64,
    uptime: Duration,
}
```

### 29.3 Remote Metrics

```rust
struct RemoteResourceSnapshot {
    device_id: DeviceId,
    timestamp: Instant,
    cpu_available_pct: f32,
    memory_available_bytes: u64,
    active_jobs: usize,
    battery_pct: u8,
    thermal_state: ThermalState,
    network_latency_ms: f64,
    network_throughput_bytes_s: f64,
    worker_reliability: f64,
}
```

### 29.4 Visualisation

- **CPU:** Horizontal bar (0-100%), segmented by: TetraMesh process (dark blue), other processes (light blue), idle (grey).
- **Memory:** Horizontal bar (used/total), with TetraMesh RSS shown as a distinct segment.
- **Jobs:** Numeric display: `Active: 2 / Queued: 5 / Completed: 142`.
- **Network:** Two line charts (5-minute window): TX rate (green), RX rate (blue).
- **Battery:** Battery icon + percentage + estimated runtime (only if battery-powered).
- **Thermal:** Coloured indicator: Green (normal), Yellow (warming), Orange (throttling), Red (critical).

### 29.5 Hex-Enumeration Rule

Resources are always displayed as slot grids, not aggregate percentages:

```
CPU Cores: [██][██][░░][░░]  2/4 cores available
Memory:    [████████░░░░░░░░]  4/8 GB available
Job Slots: [J1][J2][  ][  ]  2/4 slots used
```

This prevents the user from being misled about resource fragmentation.

### 29.6 Remote Resource Monitoring (Revision 2.22)

TetraMesh exposes honest, user-space remote resource monitoring when a trusted
Android worker connects. Remote Android logical CPUs are **not** local Linux
CPUs: the implementation does not modify the Linux kernel, `/proc/cpuinfo`, CPU
hotplug configuration, or attempt to make remote processors appear as local
scheduler-managed cores. Local CPU slots remain local-only; remote CPUs are
reported separately by the worker and clearly labelled as remote.

**Telemetry protocol (TMP Sections 14.3/14.4):** the existing
`ResourceRequest {}` / `ResourceResponse { metrics: ResourceMetrics }` exchange
is used over the mutually-authenticated TLS TMP channel. `ResourceMetrics`
carries optional fields, all with `#[serde(default)]` so older peers still
decode: `cpu_usage_pct`, `per_core_cpu_usage_pct`, `memory_total_bytes`,
`memory_available_bytes`, `memory_usage_pct`, `network_rx_bytes_s`,
`network_tx_bytes_s`, `battery_pct`, `thermal_state`, `temperature_c`,
`active_jobs`, `completed_jobs`, `failed_jobs`, and `execution_time_ms`.
Missing fields decode as `None`/empty and remain unknown; no telemetry value is
fabricated. The coordinator sanitises every response before display: non-finite
values are discarded, percentages are clamped to 0–100, per-core lists are
bounded to 256 entries, memory availability is reconciled against the reported
total (derived utilisation wins when both total and available are present),
rates must be finite and non-negative, battery is bounded to 0–100, and
temperatures must be finite within −40..150 °C.

**CPU utilisation calculation:** the Android worker samples `/proc/stat`
(no root, no Shizuku, no extra permission). Each CPU line sums the first eight
numeric fields (`user..steal`); idle is `idle + iowait`. Utilisation between two
samples is `(Δtotal − Δidle) / Δtotal × 100`, clamped to 0–100. The first sample
establishes a baseline and reports `None`; per-core utilisation is reported
only when per-core lines exist and the core count is unchanged between samples.
If `/proc/stat` is restricted, aggregate/per-core values stay `None`/empty and
the UI displays aggregate honestly (or `Unknown` when unavailable) rather than
inventing per-core readings. Memory comes from `/proc/meminfo` (`MemTotal`,
`MemAvailable`; utilisation = `(total − available) / total × 100`), network
rates from `/proc/net/dev` deltas, and temperature from a readable
`/sys/class/thermal/thermal_zone*/temp` sensor or the public Android
`ACTION_BATTERY_CHANGED` battery-temperature broadcast. Unavailable
temperature renders as `Unavailable`.

**Sampling interval and lifecycle:** after the capability exchange, connect
automatically requests an initial `ResourceResponse`. The desktop launcher and
Tauri shell then poll each connected worker on a bounded 2-second cadence
(`REMOTE_TELEMETRY_INTERVAL_MS = 2000`) with a 1.5-second per-request timeout.
Polling skips a worker whose TMP channel is busy with a job (avoiding racing the
job result) and skips all polling while sharing is paused to avoid unnecessary
radio/battery wakeups. On transport failure or explicit disconnect the worker
is marked `offline`, deregistered from the scheduler, active CPU graphs are
removed (`cpu_usage_pct`/`per_core_cpu_usage_pct` cleared), historical counters
and last memory/sample metadata are preserved, and cluster totals are
recomputed from online workers only. A trusted reconnect restores `online`
status and preserves historical completed-job/execution counters.

**UI integration:** the existing Simple Mode desktop interface (embedded
launcher UI and React mirror) adds a section named **TETRAMESH REMOTE
RESOURCES** with three clearly separated columns: **LOCAL RESOURCES** (local
logical CPUs, process/system CPU, local memory), **REMOTE RESOURCES** (per
device: connected name/id, transport, worker status, architecture, reported
logical CPU count, aggregate and per-core CPU utilisation, available/total
memory, memory utilisation, current remote jobs, completed jobs, worker
execution time, transport RTT, measured throughput, temperature when available,
battery/thermal state), and **CLUSTER SUMMARY** (local logical CPUs, connected
remote logical CPUs, total reported cluster resources, connected remote devices,
available worker capacity, active distributed jobs). Offline devices retain
their historical card without active utilisation graphs. Existing controls and
Simple Mode are preserved. The optional tray model (`tray.rs`) exposes sharing
enabled/paused, connected worker count, active remote jobs, connection status,
and Open/Pause/Resume quick actions without touching other tray applications.

**Security considerations:** telemetry is only requested over the existing
mutually-authenticated TLS 1.3 TMP session to a pinned trusted worker; no
pairing/trust check is bypassed and unknown/unpaired devices remain rejected.
Sampling uses unprivileged read-only sources, requests no new Android
permissions, and does not require root or Shizuku. Telemetry remains on the
local coordinator and is not forwarded to any cloud service; the launcher's
loopback-only bind and per-launch token are unchanged.

**Android limitations:** Android/SELinux may restrict `/proc/stat`,
`/proc/net/dev` or sysfs thermal zones on some devices/versions. The worker
reports missing values honestly (per-core unavailable, temperature
`Unavailable`, aggregate `Unknown` if unreadable) rather than fabricating data.
There is no per-app CPU breakdown or native Linux-style CPU hotplug visibility.

**Tests:** coordinator sanitisation/parsing/bounds tests in
`crates/tetramesh-desktop/src/remote_telemetry.rs`; Android procfs/memory/network/
temperature parser and sampler tests in
`crates/tetramesh-android/src/telemetry.rs`; real mutual-TLS end-to-end tests
cover trusted connection telemetry, unknown worker rejection, disconnection,
reconnection, missing/invalid bounds, multiple workers, sharing paused/resumed,
and worker disappearance during an active job. Host verification at Revision
2.22: `cargo test --workspace` — **271 passed, 0 failed**; Clippy clean for
TetraMesh crates; release workspace build passed; embedded UI DOM smoke passed.
Physical SM-S901W on-device telemetry verification remains pending because no
Android device was attached to ADB during this revision.

### 29.7 Android Restricted-Procfs Fallbacks and Physical Telemetry Validation (Revision 2.23)

Physical testing on Android 16 (SM-S901W, SDK 36) showed SELinux denies
`/proc/stat` and `/proc/net/dev` to untrusted apps (`cat: Permission denied`
under the app UID), while `/proc/meminfo`, `/sys/devices/system/cpu/online`,
`/sys/devices/system/cpu/cpu*/cpuidle/state*/time`, thermal sysfs, and the
public Android APIs remain readable. Honest permission-free fallbacks were
added without root/Shizuku/new permissions:

- **CPU aggregate/per-core:** when `/proc/stat` is unreadable, the worker reads
  cumulative per-CPU cpuidle idle microseconds from sysfs and computes
  `busy_pct = clamp(100 × (1 − Δidle_us / elapsed_us), 0, 100)` per core and
  the mean for aggregate. First sample is a baseline (`None`/empty); counter
  anomalies clamp to 0–100. This is an approximation of OS idle residency and
  can differ from `/proc/stat` sample timing; `/proc/stat` remains preferred
  whenever readable.
- **Network RX/TX:** when `/proc/net/dev` is unreadable, Kotlin supplies
  cumulative `TrafficStats.getTotalRxBytes()`/`getTotalTxBytes()` counters
  through `ResourceReading.network_rx_bytes_total`/`network_tx_bytes_total`
  (permission-free public API); native deltas produce measured rates. Values
  remain `None` until two samples exist.
- **Logical CPU count:** capabilities prefer the parsed
  `/sys/devices/system/cpu/online` count (8 on SM-S901W), falling back to
  `available_parallelism`. Cluster telemetry therefore reported 8 local + 8
  remote = 16 total reported CPUs.
- **Physical telemetry validation (measured, final APK):** worker reported 8 logical
  CPUs, aggregate CPU 20.17% with 8 per-core values (all within 0–100%),
  MemTotal 7,571,677,184 bytes (exactly matched Android `/proc/meminfo`),
  MemAvailable 2,260,930,560 bytes (Android 2,260,901,888), memory utilisation
  70.14%, battery 95% (matched `dumpsys battery` level 95), temperature
  31.128 °C (matched `/sys/class/thermal/thermal_zone0/temp` 31.128 °C),
  thermal state `Normal`, network RX/TX measured (~3.7/3.9 kB/s via
  TrafficStats; shell `/proc/net/dev` 0/0 B/s at a different sample instant),
  RTT ~50 ms. Aggregate cpuidle CPU differed from a shell `/proc/stat` 1 s
  sample (20.17% vs 5.75%) due to source/interval differences; both were bounded
  and reported side-by-side by `scripts/validate_physical_device.py`.
- **Physical disconnect/recovery:** force-stopping the Android app caused the
  coordinator to mark the worker offline within ~0.3 s (CPU/per-core cleared,
  cluster remote devices/capacity 0, historical completed_jobs preserved at
  6); the launcher's USB auto-connect restored online status/capacity within
  ~2.8 s.
- **Limitations:** cpuidle utilisation is a fallback approximation rather than
  a kernel scheduler counter; TrafficStats totals may differ from per-interface
  `/proc/net/dev`; physical results reflect USB/TMP overhead on the tested
  host/device and are not a controlled cross-device comparison.

---

## 30. Workload Control Centre

### 30.1 Purpose

The Workload Control Centre is where users submit, monitor, and manage jobs. It provides the job submission form, the live job queue, and job detail views.

### 30.2 Job Submission Form

```rust
struct JobSubmissionForm {
    operation: OperationId,         // Dropdown from workload registry
    execution_mode: ExecutionMode,  // Auto, LocalOnly, RemoteOnly, etc.
    priority: u8,                   // 0-255 slider
    input_source: InputSource,      // File upload, text input, or data URI
    custom_parameters: HashMap<String, Value>,
}
```

The form validates:
- Operation exists in the workload registry.
- Input matches the operation's `input_schema`.
- Resource budget is within available limits.

Invalid submissions are rejected before reaching the scheduler.

### 30.3 Job Queue View

```
┌─────────────────────────────────────────────────────────┐
│  Job Queue — 5 jobs                                     │
├─────────────────────────────────────────────────────────┤
│  #1 matrix_mul    [AUTO]    Queued          [Cancel]    │
│  #2 sha256        [LOCAL]   Executing 45%   [Cancel]    │
│  #3 zlib_compress [REMOTE]  Dispatched→p7   [Cancel]    │
│  #4 blake3        [AUTO]    Completed ✅    [Re-run]    │
│  #5 vector_dot    [AUTO]    Failed ❌       [Retry]     │
└─────────────────────────────────────────────────────────┘
```

Each row shows:
- Job ID (truncated)
- Operation name
- Execution mode (coloured badge)
- Status (with progress bar for executing jobs)
- Actions (Cancel, Re-run, Retry)

### 30.4 Job Detail View

Clicking a job row expands:
- Full Job ID
- Input size and checksum
- Assigned worker (or "pending")
- Phase transitions for this job
- Execution timeline (Gantt-style bar)
- Retry history
- Raw result (with "Copy" button)
- Result verification (checksum match ✅ / mismatch ❌)

---

## 31. Connection Control Centre

### 31.1 Purpose

The Connection Control Centre manages device pairing, connected peers, transport status, and connection history.

### 31.2 Device Pairing

Pairing is an out-of-band trust establishment:

1. Both devices generate self-signed certificates.
2. One device displays a pairing QR code containing: device ID, certificate fingerprint, IP (optional), port.
3. The other device scans the QR code.
4. Certificates are exchanged and pinned.
5. Pairing is confirmed on both devices.

### 31.3 Connected Peers

```
┌─────────────────────────────────────────────────────────┐
│  Connected Devices — 2 peers                            │
├─────────────────────────────────────────────────────────┤
│  pixel7 (Worker)     USB/ADB   RTT: 1.2ms   [Disconnect] │
│  thinkpad-t14 (Coord) Wi-Fi    RTT: 3.4ms   [Disconnect] │
│  oneplus-nord (Offline) —      —            [Remove]     │
└─────────────────────────────────────────────────────────┘
```

Each peer shows:
- Device name and ID (truncated)
- Role (Coordinator / Worker / Both)
- Active transport (USB or Wi-Fi)
- Round-trip time
- Disconnect / Remove button

### 31.4 Transport Status

Active transport shown with:
- Transport type icon (USB cable / Wi-Fi waves)
- Connection age ("Connected for 12m 34s")
- Health status (green dot = healthy, yellow = degraded, red = failed)
- Throughput graph (miniature line chart, last 60 seconds)
- Failover history ("Failed over from Wi-Fi → USB at 14:31:00")

### 31.5 Pairing History

Scrollable list of previously paired devices with:
- Device name and ID
- First paired timestamp
- Last connected timestamp
- Trust status: Trusted / Revoked
- Revoke button (with confirmation dialog)

---

## 32. Adaptive Transport Manager

### 32.1 Purpose

The Adaptive Transport Manager provides user-facing visibility into transport selection, health, and failover decisions.

### 32.2 Transport Status Panel

```
┌─────────────────────────────────────────────────────────┐
│  Transport Manager                                       │
├─────────────────────────────────────────────────────────┤
│  Active:   USB (ADB forward :5555)   ● Healthy          │
│  Standby:  Wi-Fi (192.168.1.42:49152) ● Ready           │
│  Policy:   Prefer USB → Fallback Wi-Fi                  │
│                                                         │
│  USB Metrics:       RTT: 1.2ms  Throughput: 28 MB/s     │
│  Wi-Fi Metrics:     RTT: 3.4ms  Throughput: 95 MB/s     │
│                                                         │
│  Failover History:                                      │
│  14:29:00  Wi-Fi → USB  (USB connected, lower latency)  │
│  14:25:30  USB → Wi-Fi  (USB disconnected)              │
│  14:25:10  USB active   (initial connection)             │
└─────────────────────────────────────────────────────────┘
```

### 32.3 Transport Preference Configuration

```
Transport Preferences:
  ○ Prefer USB (lowest latency)
  ○ Prefer Wi-Fi (highest throughput)
  ● Automatic (system decides based on cost model)
  ○ Manual (user selects transport)

  □ Enable automatic failover        [✓]
  □ Reconnect USB when available     [✓]
  □ Failover notification            [✓]
```

### 32.4 Health Threshold Configuration

```
Health Monitoring:
  Heartbeat interval:       [5s   ▼]
  Missed heartbeat limit:   [3    ▼]
  Connection timeout:       [15s  ▼]

  Advanced:
  □ Enable detailed health logging
  □ Show raw transport metrics
```

### 32.5 Transport Throughput Graph

A real-time line chart showing throughput for the active transport (TX and RX) over a 2-minute rolling window. Overlaid with horizontal reference lines:
- Expected USB 3.0 throughput
- Expected Wi-Fi 6 throughput
- Current measured average

---

