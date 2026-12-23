## 15. Shizuku PermissionBridge

### 15.1 What Is Shizuku

[Shizuku](https://github.com/RikkaApps/Shizuku) is an open-source Android framework that allows normal applications to use system APIs directly with ADB-level or root-level privileges. It operates by running a privileged process that normal apps communicate with via a local IPC mechanism.

TetraMesh's Shizuku integration is **optional and never required for core functionality.** When available, it provides enhanced device telemetry that would otherwise require ADB shell commands or elevated permissions.

### 15.2 PermissionBridge Architecture

```mermaid
graph TB
    subgraph "Android App Process (unprivileged)"
        TM_APP[TetraMesh App - Kotlin]
        PB[PermissionBridge - Kotlin]
    end
    subgraph "Shizuku Process (privileged)"
        SHIZ_SVC[ShizukuService]
    end
    subgraph "Android System APIs"
        BATTERY[ BatteryManager - Hidden APIs]
        THERMAL[ThermalManager - Hidden APIs]
        CPU[CpuInfo - /proc/stat]
        PROC[Process Stats - /proc]
    end
    TM_APP --> PB
    PB -->|Shizuku Binder IPC| SHIZ_SVC
    SHIZ_SVC --> BATTERY
    SHIZ_SVC --> THERMAL
    SHIZ_SVC --> CPU
    SHIZ_SVC --> PROC
```

### 15.3 PermissionBridge Interface

```kotlin
interface PermissionBridge {
    // Lifecycle
    fun initialize(): BridgeResult<Unit>
    fun shutdown(): BridgeResult<Unit>
    fun isAvailable(): Boolean
    fun currentMode(): ShizukuMode

    // Telemetry
    fun getBatteryHealth(): BridgeResult<BatteryHealth>
    fun getBatteryChargeCycles(): BridgeResult<Int>
    fun getThermalHeadroom(): BridgeResult<Float>     // 0.0 (throttled) to 1.0 (full)
    fun getCpuGovernor(): BridgeResult<String>
    fun getCpuFrequencyPerCore(): BridgeResult<List<Long>>
    fun getProcessMemoryBreakdown(pid: Int): BridgeResult<MemoryBreakdown>

    // Capability
    fun listAvailableSystemApis(): List<String>
    fun checkApiPermission(api: String): Boolean

    // Monitoring
    fun registerTelemetryListener(listener: TelemetryListener): BridgeResult<Unit>
    fun unregisterTelemetryListener(listener: TelemetryListener): BridgeResult<Unit>
}
```

### 15.4 Capability Boundary

The PermissionBridge does NOT expose:
- ❌ File system access
- ❌ Network manipulation
- ❌ Application installation/uninstallation
- ❌ Screen capture or input injection
- ❌ Location data
- ❌ Contact, SMS, or call data
- ❌ Any camera or microphone access
- ❌ Arbitrary shell command execution

It ONLY exposes a narrow set of **read-only telemetry APIs** that are relevant to compute scheduling decisions.

### 15.5 Audit Trail

All Shizuku API calls are logged:

```rust
struct ShizukuAuditLog {
    timestamp: Timestamp,
    api_called: String,
    caller_component: String,
    result_summary: String,
    duration_micros: u64,
    session_id: Uuid,
}
```

The audit log is stored locally and is visible in the PhaseLink Dashboard under the Shizuku audit tab. It is never transmitted to a remote device.

---

## 16. Shizuku Operating Modes

### 16.1 Mode Definitions

```rust
enum ShizukuMode {
    Standard,       // Shizuku available; user has granted permissions
    Advanced,       // Standard + additional system APIs available (Android 13+)
    Degraded,       // Shizuku installed but permissions revoked or service died
}
```

### 16.2 STANDARD Mode

**Requirements:**
- Shizuku app installed and running
- User has granted TetraMesh access via Shizuku manager
- Android API level ≥ 26 (Android 8.0)

**Available capabilities:**
- Battery health and charge cycle count
- Thermal headroom reading
- CPU governor and frequency per core
- Fine-grained process memory statistics

**Behaviour:**
- Enhanced telemetry feeds into PhaseLink scheduler for better scheduling decisions.
- If Shizuku becomes unavailable, mode transitions to DEGRADED with no impact on active jobs.

### 16.3 ADVANCED Mode

**Requirements:**
- STANDARD prerequisites
- Android API level ≥ 33 (Android 13)
- User has explicitly enabled ADVANCED mode in TetraMesh settings

**Additional capabilities (beyond STANDARD):**
- Per-app CPU time tracking
- System-wide I/O scheduler statistics
- Detailed GPU utilisation metrics (on supported devices)
- Wake lock statistics

**Behaviour:**
- ADVANCED mode is opt-in with a clear warning dialog.
- The user may revoke ADVANCED mode at any time without affecting STANDARD mode.

### 16.4 DEGRADED Mode

**Triggers:**
- Shizuku service dies
- User revokes TetraMesh's Shizuku permission
- Shizuku app is uninstalled
- Shizuku update changes API behaviour

**Behaviour:**
- All Shizuku-dependent telemetry reports `UNAVAILABLE`.
- Scheduler downgrades to basic telemetry (public Android APIs only: `BatteryManager`, `ActivityManager` basic info).
- No running jobs are affected.
- The UI displays a non-intrusive banner: "Enhanced telemetry unavailable — Shizuku disconnected."

### 16.5 Mode Transitions

```mermaid
stateDiagram-v2
    [*] --> UNAVAILABLE: No Shizuku
    UNAVAILABLE --> STANDARD: Shizuku available + user grants
    STANDARD --> ADVANCED: User enables ADVANCED + API ≥ 33
    ADVANCED --> STANDARD: User disables ADVANCED
    STANDARD --> DEGRADED: Permission revoked or service died
    ADVANCED --> DEGRADED: Permission revoked or service died
    DEGRADED --> STANDARD: Permission restored + service alive
    DEGRADED --> UNAVAILABLE: Shizuku uninstalled
    STANDARD --> UNAVAILABLE: Shizuku uninstalled
```

---

## 17. Shizuku Capability Matrix

### 17.1 Full Capability Table

| Capability | No Shizuku | STANDARD | ADVANCED | Scheduling Impact |
|-----------|------------|----------|----------|-------------------|
| Battery percentage | ✅ (public API) | ✅ | ✅ | Remote eligibility |
| Battery health | ❌ | ✅ | ✅ | Long-term reliability scoring |
| Battery charge cycles | ❌ | ✅ | ✅ | Device wear estimation |
| Thermal state (basic) | ✅ (public API) | ✅ | ✅ | Overheat avoidance |
| Thermal headroom (float) | ❌ | ✅ | ✅ | Granular throttling prediction |
| CPU core count | ✅ (public API) | ✅ | ✅ | Capability matching |
| CPU frequency (current) | ❌ | ✅ | ✅ | Performance estimation |
| CPU governor | ❌ | ✅ | ✅ | Performance mode detection |
| Per-core frequency | ❌ | ❌ | ✅ | Core-pinning decisions |
| Memory total | ✅ (public API) | ✅ | ✅ | Budget validation |
| Memory available | ✅ (public API) | ✅ | ✅ | Budget validation |
| Per-process memory | ❌ | ✅ | ✅ | Worker memory accounting |
| GPU utilisation | ❌ | ❌ | ✅ | GPU workload routing (future) |
| I/O scheduler stats | ❌ | ❌ | ✅ | I/O-bound job detection |
| Wake lock stats | ❌ | ❌ | ✅ | Battery impact estimation |

### 17.2 Capability-Driven Decisions

Scheduler behaviour changes based on available telemetry:

```
if shizuku_mode >= STANDARD:
    thermal_check = thermal_headroom < 0.3  # ADVANCED: float comparison
else:
    thermal_check = thermal_state >= Throttling  # Basic: enum comparison
```

With ADVANCED mode, the scheduler can make finer-grained decisions:
- Detect early thermal throttling before it becomes severe (headroom dropping from 0.8 → 0.5).
- Prioritise cores with higher available frequency.
- Avoid I/O-bound jobs when I/O scheduler is saturated.

Without Shizuku, the scheduler defaults to conservative estimates:
- Assume thermal throttling at 50°C (device-reported).
- Assume uniform core performance.
- No per-process memory accounting (rely on system-wide `meminfo`).

---

## 18. Shizuku Service Lifecycle

### 18.1 Lifecycle State Machine

```mermaid
stateDiagram-v2
    [*] --> NOT_INSTALLED
    NOT_INSTALLED --> INSTALLED: User installs Shizuku
    INSTALLED --> RUNNING: User starts Shizuku service
    RUNNING --> GRANTED: User grants TetraMesh access
    GRANTED --> ACTIVE: PermissionBridge initialised
    ACTIVE --> DEGRADED_INTERNAL: Service dies or permission revoked
    DEGRADED_INTERNAL --> ACTIVE: Service restored
    DEGRADED_INTERNAL --> NOT_GRANTED: Permission permanently revoked
    ACTIVE --> NOT_GRANTED: User revokes access
    RUNNING --> NOT_RUNNING: User stops service
```

### 18.2 Initialisation Sequence

```
1. App starts → check Shizuku availability.
2. If Shizuku installed + running + permission granted → STANDARD mode.
3. If also ADVANCED consent given + API ≥ 33 → ADVANCED mode.
4. If Shizuku unavailable → UNAVAILABLE; skip Shizuku init.
5. PermissionBridge::initialize() called once at app start.
6. Telemetry listeners registered.
7. Scheduler notified of available telemetry sources.
```

### 18.3 Shutdown Sequence

```
1. User stops TetraMesh app or disconnects session.
2. PermissionBridge::shutdown() called.
3. Telemetry listeners unregistered.
4. Shizuku Binder connections released.
5. Audit log flushed to disk.
```

### 18.4 Error Recovery

| Error | Recovery Strategy |
|-------|-------------------|
| Shizuku service dies | Auto-retry connection 3 times (1s, 5s, 15s backoff). After 3 failures, transition to DEGRADED. |
| Permission revoked at runtime | Immediate transition to DEGRADED. Notify scheduler. Show UI banner. |
| Individual API call fails | Return `BridgeResult::Unavailable`. Log to audit trail. Do NOT retry. |
| Binder transaction timeout | Retry once. If still fails, mark that API as temporarily unavailable (5-minute cooldown). |
| Shizuku version update | Full re-initialisation: shutdown() → detect new version → initialize(). |

---

## 19. Shizuku Security Boundary

### 19.1 Threat Model

```
Threat: A compromised TetraMesh app (or a malicious app impersonating TetraMesh)
        attempts to abuse Shizuku privileges.

Assets protected:
  - System-level telemetry (battery health, thermal, CPU frequency)
  - Process statistics (memory breakdown, CPU time)

Assets NOT at risk (PermissionBridge cannot access):
  - File system, network config, app install, screen, mic, camera, location, contacts
```

### 19.2 Mitigations

1. **Narrow interface:** PermissionBridge exposes exactly the APIs listed in Section 15.3. No generic shell execution. No file access.
2. **Read-only:** All exposed APIs are read-only telemetry queries. No system modification is possible.
3. **User consent:** Shizuku permission must be explicitly granted via the Shizuku manager app. ADVANCED mode requires a separate, clearly-warned opt-in.
4. **Shizuku's own security model:** Shizuku itself requires ADB or root to initialise. An attacker must already have ADB access to install a rogue Shizuku service.
5. **Audit logging:** Every Shizuku API call is logged locally with timestamp, caller, and result. Visible to the user in the PhaseLink Dashboard.
6. **No remote exposure:** Shizuku telemetry is consumed locally by the scheduler. It is never forwarded to remote devices. The remote peer never learns battery health or thermal details beyond what the scheduler uses for capability decisions.
7. **Process isolation:** The TetraMesh app runs in its own Android process. Even if compromised, it cannot escape the Android sandbox to access data from other apps.
8. **Kill-switch:** `TK_DISABLED()` style mechanism: if `SHIZUKU_DISABLE=1` environment variable is set (or equivalent Android property), the bridge refuses to initialise.

### 19.3 Security Boundary Diagram

```mermaid
graph TB
    subgraph "Untrusted Zone"
        REMOTE[Remote Device]
    end
    subgraph "Android App Sandbox"
        APP[TetraMesh App]
        PB2[PermissionBridge]
        AUDIT[Shizuku Audit Log]
    end
    subgraph "Shizuku Trust Zone"
        SHIZ[Shizuku Service]
    end
    subgraph "Kernel Trust Zone"
        SYS[System APIs]
    end
    REMOTE -->|TLS 1.3| APP
    APP --> PB2
    PB2 -->|Binder IPC| SHIZ
    PB2 --> AUDIT
    SHIZ --> SYS
    APP -.->|"Telemetry summary ONLY
(never raw Shizuku data)"| REMOTE

    style REMOTE fill:#ffcccc
    style APP fill:#ccffcc
    style PB2 fill:#ccffcc
    style SHIZ fill:#ccccff
    style SYS fill:#ccccff
```

### 19.4 What a Remote Device Can Learn

Even with Shizuku enabled, the remote device receives only:
- `remote_battery_pct` (integer 0-100, already available via public API)
- `remote_thermal_state` (enum: `Normal | Warming | Throttling | Critical`)
- `remote_memory_available` (bytes)
- The scheduler's binary decision: accept or reject job

The remote device NEVER receives:
- Battery health or charge cycle count
- Thermal headroom as float
- CPU governor or per-core frequency
- Process memory breakdown
- Any raw Shizuku telemetry

---
