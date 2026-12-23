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

