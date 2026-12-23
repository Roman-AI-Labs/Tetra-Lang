## 20. Android Permission Centre

### 20.1 Purpose

The Android Permission Centre is a settings screen within the TetraMesh Android app that provides the user with full visibility and control over every permission the app can request. It is not a replacement for Android's system permission manager; it is a TetraMesh-specific aggregation layer that explains *why* each permission is requested and allows granular revocation.

### 20.2 Permission Categories

```kotlin
enum class PermissionCategory {
    REQUIRED,       // App cannot function without
    RECOMMENDED,    // Significantly degraded without
    OPTIONAL,       // Feature-specific
    SHIZUKU,        // Requires Shizuku
    NEVER,          // We explicitly do not request this
}
```

### 20.3 Full Permission Matrix

| Permission | Category | Purpose | Can Revoke? |
|-----------|----------|---------|-------------|
| INTERNET | REQUIRED | Wi-Fi transport | No (required) |
| FOREGROUND_SERVICE | REQUIRED | Keep native worker alive | No (required) |
| WAKE_LOCK | RECOMMENDED | Prevent sleep during compute | Yes |
| ACCESS_NETWORK_STATE | RECOMMENDED | Detect Wi-Fi connectivity | Yes |
| ACCESS_WIFI_STATE | RECOMMENDED | Wi-Fi SSID for mDNS | Yes |
| CHANGE_WIFI_MULTICAST_STATE | OPTIONAL | mDNS discovery | Yes |
| BATTERY_STATS (Shizuku) | SHIZUKU | Battery health telemetry | Yes |
| THERMAL_STATS (Shizuku) | SHIZUKU | Thermal headroom | Yes |
| READ_PROC_STATS (Shizuku) | SHIZUKU | CPU frequency | Yes |
| READ_EXTERNAL_STORAGE | NEVER | — | N/A |
| CAMERA | NEVER | — | N/A |
| LOCATION | NEVER | — | N/A |
| CONTACTS | NEVER | — | N/A |

### 20.4 Permission Centre UI

The UI displays:
- **Granted permissions:** Green checkmark, revoke button (if optional).
- **Denied permissions:** Red cross, grant button (opens system dialog).
- **Shizuku permissions:** Purple badge, status indicator (available/degraded/unavailable).
- **NEVER category:** Greyed out, explanation text: "TetraMesh will never request this permission."

### 20.5 Runtime Permission Handling

```kotlin
class PermissionCentre(private val context: Context) {
    fun checkAll(): Map<String, PermissionStatus>
    fun request(permission: String): PermissionResult
    fun revoke(permission: String): PermissionResult  // Opens system settings
    fun explainWhyNeeded(permission: String): String
    fun onPermissionResult(requestCode: Int, permissions: Array<String>, grantResults: IntArray)
}
```

If a REQUIRED permission is denied at runtime:
1. The app shows a dialog explaining why the permission is needed.
2. The user can tap "Grant" to re-open the system dialog.
3. If the user permanently denies, the app displays a degraded-mode notice but does not crash.
4. The app writes a diagnostic log entry: `PERMISSION_DENIED: <permission>, user_declined_permanently=<bool>`.

### 20.6 Revision 2.18 Permission Additions (Explicitly Approved)

The user explicitly approved adding camera and Bluetooth permissions for the
TetraMesh APK's QR/auto-connect features (Revision 2.18):

| Permission | Category | Purpose | Notes |
|------------|----------|---------|-------|
| CAMERA | OPTIONAL | Scan TetraMesh pairing QR codes only | Never used for photos/video; requested at launch; can be revoked |
| BLUETOOTH_SCAN | OPTIONAL | Discover/advertise TetraMesh peers | Android 12+; declared with `neverForLocation` |
| BLUETOOTH_CONNECT | OPTIONAL | Bluetooth adapter state/setup | Android 12+ |
| BLUETOOTH_ADVERTISE | OPTIONAL | Advertise TetraMesh BLE service UUID | Android 12+ |
| BLUETOOTH / BLUETOOTH_ADMIN | OPTIONAL | Legacy Bluetooth APIs | `maxSdkVersion=30` only |

Location permission remains **NEVER**; BLE scanning on Android < 12 that would
require location is intentionally unavailable and degrades to Wi-Fi/USB pairing.
All other NEVER permissions (external storage, contacts, etc.) remain removed in
the manifest.

---

## 21. Android Application

### 21.1 Architecture

```mermaid
graph TB
    subgraph "Kotlin / Jetpack Compose UI Process"
        ACTIVITIES[Activities]
        VIEWMODELS[ViewModels]
        COMPOSE[Jetpack Compose UI]
        PERM_CTR[PermissionCentre]
        SHIZ_BRIDGE[ShizukuBridge]
    end
    subgraph "Native Worker Process"
        JNI_LIB[libtetramesh.so - Rust via NDK]
        RT[TetraMesh Runtime]
        TK_OPT[TetraKernel - Optional]
    end
    COMPOSE --> VIEWMODELS
    VIEWMODELS --> JNI_LIB
    PERM_CTR --> VIEWMODELS
    SHIZ_BRIDGE --> JNI_LIB
    JNI_LIB --> RT
    RT --> TK_OPT
```

### 21.2 Component Stack

| Layer | Technology | Justification |
|-------|-----------|---------------|
| UI | Jetpack Compose | Modern declarative UI; Kotlin-native |
| State management | ViewModel + StateFlow | Lifecycle-aware; survives config changes |
| Navigation | Navigation Compose | Type-safe navigation |
| Dependency injection | Hilt | Compile-time DI; Android-idiomatic |
| Background work | Foreground Service | Required for native worker lifetime |
| IPC to native | JNI (Rust `jni` crate) | Direct; no serialisation overhead |
| Native runtime | Rust `cdylib` via NDK | Cross-platform core; same code as desktop |

### 21.3 JNI Bridge

```rust
// lib.rs - Native library entry point
use jni::JNIEnv;
use jni::objects::{JClass, JString};
use jni::sys::jstring;

#[no_mangle]
pub extern "system" fn Java_com_romainlabs_tetramesh_TetraMeshBridge_initialize(
    mut env: JNIEnv,
    _class: JClass,
    config_json: JString,
) -> jstring {
    let config: String = env.get_string(&config_json).unwrap().into();
    let result = tetramesh_runtime::initialize(&config);
    let response = serde_json::to_string(&result).unwrap();
    env.new_string(response).unwrap().into_raw()
}

#[no_mangle]
pub extern "system" fn Java_com_romainlabs_tetramesh_TetraMeshBridge_submitJob(
    mut env: JNIEnv,
    _class: JClass,
    job_json: JString,
) -> jstring {
    let job: String = env.get_string(&job_json).unwrap().into();
    let result = tetramesh_runtime::submit_job(&job);
    let response = serde_json::to_string(&result).unwrap();
    env.new_string(response).unwrap().into_raw()
}
```

Kotlin side:

```kotlin
object TetraMeshBridge {
    init { System.loadLibrary("tetramesh") }

    external fun initialize(configJson: String): String
    external fun submitJob(jobJson: String): String
    external fun cancelJob(jobId: String): String
    external fun getStatus(): String
    external fun shutdown(): String
}
```

### 21.4 Foreground Service

```kotlin
@AndroidEntryPoint
class TetraMeshWorkerService : Service() {
    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val notification = buildNotification()
        startForeground(NOTIFICATION_ID, notification)

        // Initialise native runtime in background thread
        CoroutineScope(Dispatchers.IO).launch {
            TetraMeshBridge.initialize(configJson)
        }

        return START_STICKY
    }

    private fun buildNotification(): Notification {
        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setContentTitle("TetraMesh Worker")
            .setContentText("Ready to accept compute jobs")
            .setSmallIcon(R.drawable.ic_tetramesh)
            .setOngoing(true)
            .build()
    }
}
```

### 21.5 Android-Specific Constraints

- **Memory budget:** Native worker RSS < 128 MB idle. Foreground app + native worker combined RSS < 512 MB.
- **Battery impact:** < 5% battery drain per hour with active Wi-Fi compute (measured on Pixel 7, Android 15).
- **Thermal:** Suspend job acceptance when `thermal_state >= Throttling` (public API) or headroom < 0.3 (Shizuku).
- **Background execution:** Foreground service with ongoing notification ensures the process is not killed under memory pressure (Android priority: VISIBLE).
- **Doze mode:** High-priority FCM messages or foreground service exemption; TMP heartbeats maintain session.

---

## 22. Android Resource Protection

### 22.1 Purpose

Android devices have constrained resources (battery, thermals, memory) compared to desktop platforms. The Resource Protection system ensures TetraMesh never degrades the user's primary device experience.

### 22.2 Protection Guards

```rust
struct AndroidResourceGuards {
    battery_floor_pct: u8,              // Default: 15% — suspend below
    battery_saver_mode: bool,           // True when Android battery saver active
    thermal_suspend_threshold: f32,     // Default: 0.3 (headroom)
    thermal_critical_threshold: f32,    // Default: 0.1 — immediate abort
    memory_pressure_threshold: f32,     // Default: 0.85 (85% used)
    max_concurrent_local_jobs: usize,   // Default: 2
    max_network_connections: usize,     // Default: 4
}
```

### 22.3 Guard Behaviours

| Condition | Action |
|-----------|--------|
| Battery < 15% | Reject all incoming jobs. Cancel all queued jobs. Notify coordinator: `JOB_REJECT { reason: LOW_BATTERY }`. |
| Battery saver active | Deprioritise remote jobs. Continue local jobs. |
| Thermal headroom < 0.3 | Reject CPU-bound jobs. Accept lightweight jobs (checksum, compression). |
| Thermal headroom < 0.1 | Abort all running jobs. Transition to RECOVERY. Notify coordinator. |
| Memory > 85% | Reject jobs exceeding remaining budget. Evict least-recently-used cached results. |
| Memory > 95% | Abort all running jobs. GC native arena (TetraKernel). Transition to RECOVERY. |

### 22.4 Android Lifecycle Integration

```kotlin
class ResourceProtectionManager(private val context: Context) {
    private val batteryManager = context.getSystemService<BatteryManager>()!!
    private val powerManager = context.getSystemService<PowerManager>()!!
    private val activityManager = context.getSystemService<ActivityManager>()!!

    fun evaluate(): ResourceVerdict {
        val batteryPct = batteryManager.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY)
        val isSaverMode = powerManager.isPowerSaveMode
        val memInfo = ActivityManager.MemoryInfo().also { activityManager.getMemoryInfo(it) }
        val memUsedRatio = (memInfo.totalMem - memInfo.availMem).toFloat() / memInfo.totalMem

        return when {
            batteryPct < 15 -> ResourceVerdict::Suspend("Battery below 15%")
            memUsedRatio > 0.95 -> ResourceVerdict::Suspend("Memory critical")
            isSaverMode -> ResourceVerdict::Degraded("Battery saver active")
            else -> ResourceVerdict::Healthy
        }
    }
}
```

### 22.5 User Override

Advanced users can override battery and memory thresholds via the Permission Centre:

```
Settings → Resource Protection → Battery Floor: [ 15% ▼ ]
                              → Memory Ceiling:  [ 85% ▼ ]
                              → Thermal Limit:   [ Standard ▼ | Relaxed | Disabled ]
```

Overrides are logged in the audit trail with timestamps. The user must acknowledge a warning dialog before disabling any protection.

### 22.6 Resource Protection for Coordinator Mode

When the Android device acts as Coordinator (instead of Worker), resource protections are relaxed:
- Battery floor: 5% (still enforce; UI is visible, user can act).
- Thermal limits still apply (UI does not contribute significant CPU).
- Memory limits still apply (Coordinator state may grow with many workers).

---

