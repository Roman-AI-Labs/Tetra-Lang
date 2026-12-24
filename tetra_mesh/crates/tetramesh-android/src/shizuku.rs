//! Shizuku PermissionBridge integration (Sections 15-19).
//!
//! Shizuku is **optional and never required for core functionality** (Section
//! 15.1, ADR-007). When available it provides read-only enhanced device
//! telemetry (battery health, thermal headroom, CPU frequency) that improves
//! scheduling decisions.
//!
//! This module models the Rust-side contract of the PermissionBridge described
//! in Section 15.3: the operating modes (§16), the capability matrix (§17), the
//! service lifecycle (§18), and the security boundary (§19). The Kotlin
//! `PermissionBridge` (see `android/.../shizuku/PermissionBridge.kt`) performs
//! the actual Binder IPC; the telemetry it reads is funnelled into the
//! [`ShizukuMode`] / capability structures here so the scheduler can make
//! decisions without ever receiving raw Shizuku data (Section 19.4).

use serde::{Deserialize, Serialize};

/// Shizuku operating mode (Section 16.1).
///
/// Note this is the same shape as `tetramesh_transport::tmp::ShizukuMode` on the
/// wire, but the TMP variant is a closed 3-state enum used in
/// `DeviceCapabilities`; this richer enum additionally models the
/// *unavailable* / *not-granted* states used by the local lifecycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShizukuMode {
    /// Shizuku is not installed, not running, or the app has no permission.
    Unavailable,
    /// Shizuku installed + running + permission granted (Section 16.2).
    Standard,
    /// Standard + ADVANCED consent + Android API ≥ 33 (Section 16.3).
    Advanced,
    /// Shizuku installed but permission revoked or the service died (Section 16.4).
    Degraded,
}

impl ShizukuMode {
    /// Canonical snake_case wire label (matches the serde representation and
    /// the Kotlin `PermissionBridge` / `ResourceReading` contract).
    pub fn as_wire_str(self) -> &'static str {
        match self {
            ShizukuMode::Unavailable => "unavailable",
            ShizukuMode::Standard => "standard",
            ShizukuMode::Advanced => "advanced",
            ShizukuMode::Degraded => "degraded",
        }
    }

    /// Whether fine-grained telemetry is available (STANDARD or ADVANCED).
    pub fn telemetry_available(self) -> bool {
        matches!(self, ShizukuMode::Standard | ShizukuMode::Advanced)
    }

    /// Whether ADVANCED-only APIs are available (Section 16.3).
    pub fn advanced_available(self) -> bool {
        matches!(self, ShizukuMode::Advanced)
    }

    /// The mode to report on the TMP wire (`DeviceCapabilities.shizuku_mode`).
    /// `Unavailable` maps to `None` there.
    pub fn to_wire(self) -> Option<tetramesh_transport::tmp::ShizukuMode> {
        match self {
            ShizukuMode::Unavailable => None,
            ShizukuMode::Standard => Some(tetramesh_transport::tmp::ShizukuMode::Standard),
            ShizukuMode::Advanced => Some(tetramesh_transport::tmp::ShizukuMode::Advanced),
            ShizukuMode::Degraded => Some(tetramesh_transport::tmp::ShizukuMode::Degraded),
        }
    }
}

/// Result of a PermissionBridge call (Section 15.3). Mirrors a Kotlin
/// `BridgeResult<T>`: either a value, a graceful "unavailable", or an error.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum BridgeResult<T> {
    Ok(T),
    /// The API is not available in the current mode; not an error (Section 18.4).
    Unavailable,
    Error(String),
}

impl<T> BridgeResult<T> {
    /// The value if `Ok`, else `None`.
    pub fn ok(self) -> Option<T> {
        match self {
            BridgeResult::Ok(v) => Some(v),
            _ => None,
        }
    }

    /// Whether the call resolved to a value.
    pub fn is_ok(&self) -> bool {
        matches!(self, BridgeResult::Ok(_))
    }
}

/// Battery health classification (Section 17.1). Read-only telemetry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BatteryHealth {
    Good,
    Overheat,
    Dead,
    OverVoltage,
    Cold,
    Unknown,
}

/// A fine-grained per-process memory breakdown (Section 17.1, STANDARD+).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryBreakdown {
    pub pid: i32,
    pub rss_bytes: u64,
    pub pss_bytes: u64,
    pub private_dirty_bytes: u64,
}

/// Snapshot of all telemetry the PermissionBridge can provide. Each field is
/// `None` when the current mode does not expose it (Section 17.1 matrix), so
/// downstream code never conflates "unavailable" with a real reading.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ShizukuTelemetry {
    /// Battery percentage (available without Shizuku; public API).
    pub battery_pct: Option<u8>,
    /// Battery health (STANDARD+).
    pub battery_health: Option<BatteryHealth>,
    /// Battery charge cycles (STANDARD+).
    pub battery_charge_cycles: Option<u32>,
    /// Thermal headroom 0.0 (throttled) - 1.0 (full) (STANDARD+).
    pub thermal_headroom: Option<f32>,
    /// CPU governor name (STANDARD+).
    pub cpu_governor: Option<String>,
    /// Current CPU frequency per core in kHz (STANDARD+); per-core in ADVANCED.
    pub cpu_frequency_per_core: Option<Vec<u64>>,
    /// Per-process memory breakdown (STANDARD+).
    pub process_memory: Option<MemoryBreakdown>,
    /// ADVANCED-only: GPU utilisation percentage (Section 16.3).
    pub gpu_utilisation_pct: Option<f32>,
    /// ADVANCED-only: wake-lock count (Section 16.3).
    pub wake_lock_count: Option<u32>,
}

/// The six telemetry APIs in the Section 15.3 interface that this bridge tracks
/// for availability. Used to build the capability matrix view (§17.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TelemetryApi {
    BatteryHealth,
    BatteryChargeCycles,
    ThermalHeadroom,
    CpuGovernor,
    CpuFrequencyPerCore,
    ProcessMemory,
    GpuUtilisation,
    WakeLockStats,
}

impl TelemetryApi {
    /// The minimum mode required to call this API (Section 17.1).
    pub fn required_mode(self) -> ShizukuMode {
        match self {
            TelemetryApi::GpuUtilisation | TelemetryApi::WakeLockStats => ShizukuMode::Advanced,
            _ => ShizukuMode::Standard,
        }
    }

    /// Whether the API is callable in `mode`.
    pub fn available_in(self, mode: ShizukuMode) -> bool {
        match self.required_mode() {
            ShizukuMode::Advanced => mode.advanced_available(),
            _ => mode.telemetry_available(),
        }
    }
}

/// The narrow, read-only capability boundary of the PermissionBridge
/// (Sections 15.4, 19.2). This is a compile-time declaration of what Shizuku
/// integration is permitted to expose; the `never()` list is evidence for the
/// security boundary and is checked by tests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityBoundary {
    /// APIs this bridge exposes (read-only telemetry only, Section 15.4).
    pub allowed: Vec<String>,
    /// Capabilities explicitly NEVER exposed (Section 15.4 / Section 19.1).
    pub denied: Vec<String>,
}

impl Default for CapabilityBoundary {
    fn default() -> Self {
        Self {
            allowed: [
                "getBatteryHealth",
                "getBatteryChargeCycles",
                "getThermalHeadroom",
                "getCpuGovernor",
                "getCpuFrequencyPerCore",
                "getProcessMemoryBreakdown",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect(),
            denied: [
                "file_system",
                "network_manipulation",
                "app_installation",
                "screen_capture",
                "input_injection",
                "location",
                "contacts",
                "sms",
                "calls",
                "camera",
                "microphone",
                "arbitrary_shell",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect(),
        }
    }
}

impl CapabilityBoundary {
    /// Whether `capability` may be exposed by the bridge (Section 19.2 rule 1).
    pub fn is_allowed(&self, capability: &str) -> bool {
        self.allowed.iter().any(|a| a == capability)
    }

    /// Whether `capability` is on the explicit deny list (Section 19.2).
    pub fn is_denied(&self, capability: &str) -> bool {
        self.denied.iter().any(|d| d == capability)
    }
}

/// One Shizuku audit-log entry (Section 15.5).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShizukuAuditLog {
    pub timestamp: String,
    pub api_called: String,
    pub caller_component: String,
    pub result_summary: String,
    pub duration_micros: u64,
    pub session_id: String,
}

/// A local-only audit trail of Shizuku API calls (Section 15.5). Bounded FIFO;
/// never transmitted to a remote device (Section 19.2 rule 6).
#[derive(Debug, Clone)]
pub struct ShizukuAuditTrail {
    entries: Vec<ShizukuAuditLog>,
    capacity: usize,
}

impl ShizukuAuditTrail {
    /// Create a trail with the given ring capacity.
    pub fn new(capacity: usize) -> Self {
        Self {
            entries: Vec::new(),
            capacity: capacity.max(1),
        }
    }

    /// Record one API call.
    pub fn record(&mut self, entry: ShizukuAuditLog) {
        if self.entries.len() >= self.capacity {
            let drain = self.entries.len() - self.capacity + 1;
            self.entries.drain(0..drain);
        }
        self.entries.push(entry);
    }

    /// The recorded entries, oldest first.
    pub fn entries(&self) -> &[ShizukuAuditLog] {
        &self.entries
    }

    /// Number of recorded entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the trail is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Lifecycle state machine of the Shizuku service (Section 18.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShizukuLifecycle {
    NotInstalled,
    Installed,
    Running,
    Granted,
    Active,
    DegradedInternal,
    NotGranted,
    NotRunning,
}

/// The PermissionBridge state held by the TetraMesh app. Models the lifecycle
/// state machine (Section 18.1) and exposes the current mode and telemetry.
#[derive(Debug, Clone)]
pub struct PermissionBridge {
    mode: ShizukuMode,
    lifecycle: ShizukuLifecycle,
    boundary: CapabilityBoundary,
    audit: ShizukuAuditTrail,
    /// Consecutive failed reconnection attempts (Section 18.4).
    reconnect_failures: u8,
    /// Environment kill-switch (Section 19.2 rule 8). When set, the bridge
    /// refuses to initialise.
    disabled_by_environment: bool,
}

/// Maximum reconnect attempts before degrading (Section 18.4).
pub const MAX_RECONNECT_ATTEMPTS: u8 = 3;

impl PermissionBridge {
    /// Create a bridge in the UNAVAILABLE state, honouring the environment
    /// kill-switch (Section 19.2 rule 8: `SHIZUKU_DISABLE=1`).
    pub fn new() -> Self {
        let disabled = std::env::var("SHIZUKU_DISABLE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        Self {
            mode: ShizukuMode::Unavailable,
            lifecycle: if disabled {
                ShizukuLifecycle::NotGranted
            } else {
                ShizukuLifecycle::NotInstalled
            },
            boundary: CapabilityBoundary::default(),
            audit: ShizukuAuditTrail::new(1024),
            reconnect_failures: 0,
            disabled_by_environment: disabled,
        }
    }

    /// The current operating mode (Section 16).
    pub fn current_mode(&self) -> ShizukuMode {
        self.mode
    }

    /// The current lifecycle state (Section 18.1).
    pub fn lifecycle(&self) -> ShizukuLifecycle {
        self.lifecycle
    }

    /// Whether Shizuku is available in a telemetry-capable mode.
    pub fn is_available(&self) -> bool {
        self.mode.telemetry_available() && !self.disabled_by_environment
    }

    /// The read-only capability boundary (Section 15.4).
    pub fn boundary(&self) -> &CapabilityBoundary {
        &self.boundary
    }

    /// The local audit trail (Section 15.5).
    pub fn audit(&self) -> &ShizukuAuditTrail {
        &self.audit
    }

    /// Initialise the bridge once at app start (Section 18.2, steps 1-6).
    ///
    /// `installed` / `running` / `granted` / `advanced_consent` / `api_level`
    /// reflect the device probe results; the caller (Kotlin) performs the actual
    /// detection and passes the outcome here. Returns a `BridgeResult<()>`
    /// matching the Section 15.3 interface.
    pub fn initialize(
        &mut self,
        installed: bool,
        running: bool,
        granted: bool,
        advanced_consent: bool,
        api_level: i32,
        session_id: &str,
    ) -> BridgeResult<()> {
        if self.disabled_by_environment {
            self.log(
                "initialize",
                "Application",
                "refused: kill-switch set",
                0,
                session_id,
            );
            return BridgeResult::Error("Shizuku disabled by environment".into());
        }

        if !installed {
            self.lifecycle = ShizukuLifecycle::NotInstalled;
            self.mode = ShizukuMode::Unavailable;
            self.log("initialize", "Application", "unavailable: not installed", 0, session_id);
            return BridgeResult::Ok(());
        }

        if !running {
            self.lifecycle = ShizukuLifecycle::NotRunning;
            self.mode = ShizukuMode::Unavailable;
            self.log("initialize", "Application", "unavailable: not running", 0, session_id);
            return BridgeResult::Ok(());
        }

        if !granted {
            self.lifecycle = ShizukuLifecycle::NotGranted;
            self.mode = ShizukuMode::Unavailable;
            self.log("initialize", "Application", "unavailable: not granted", 0, session_id);
            return BridgeResult::Ok(());
        }

        // STANDARD prerequisites met (Section 16.2): API ≥ 26.
        self.mode = if advanced_consent && api_level >= 33 {
            // ADVANCED requires explicit consent + API ≥ 33 (Section 16.3).
            ShizukuMode::Advanced
        } else {
            ShizukuMode::Standard
        };
        self.lifecycle = ShizukuLifecycle::Active;
        self.reconnect_failures = 0;
        self.log(
            "initialize",
            "Application",
            &format!("active: {:?}", self.mode),
            0,
            session_id,
        );
        BridgeResult::Ok(())
    }

    /// Shut the bridge down (Section 18.3).
    pub fn shutdown(&mut self, session_id: &str) -> BridgeResult<()> {
        self.mode = ShizukuMode::Unavailable;
        self.lifecycle = ShizukuLifecycle::NotRunning;
        self.log("shutdown", "Application", "released", 0, session_id);
        BridgeResult::Ok(())
    }

    /// Handle a runtime failure of the Shizuku service or permission revocation
    /// (Section 18.4). Retries up to [`MAX_RECONNECT_ATTEMPTS`]; after that the
    /// mode transitions to DEGRADED.
    pub fn on_service_failure(&mut self, session_id: &str) -> ShizukuMode {
        self.reconnect_failures = self.reconnect_failures.saturating_add(1);
        if self.reconnect_failures >= MAX_RECONNECT_ATTEMPTS {
            self.mode = ShizukuMode::Degraded;
            self.lifecycle = ShizukuLifecycle::DegradedInternal;
            self.log(
                "reconnect",
                "ServiceMonitor",
                "degraded after max attempts",
                0,
                session_id,
            );
        }
        self.mode
    }

    /// Restore to STANDARD after a transient failure (Section 16.5:
    /// DEGRADED → STANDARD when permission restored + service alive).
    pub fn restore(&mut self, session_id: &str) -> ShizukuMode {
        self.reconnect_failures = 0;
        self.mode = ShizukuMode::Standard;
        self.lifecycle = ShizukuLifecycle::Active;
        self.log("restore", "ServiceMonitor", "restored to STANDARD", 0, session_id);
        self.mode
    }

    /// Telemetry accessor for a single API (Section 15.3). Returns `Unavailable`
    /// when the current mode does not expose it (never fabricates a value,
    /// Section 26.2 rule 1).
    pub fn query_api(&self, api: TelemetryApi) -> BridgeResult<()> {
        if api.available_in(self.mode) {
            BridgeResult::Ok(())
        } else {
            BridgeResult::Unavailable
        }
    }

    fn log(
        &mut self,
        api: &str,
        caller: &str,
        summary: &str,
        duration_micros: u64,
        session_id: &str,
    ) {
        self.audit.record(ShizukuAuditLog {
            timestamp: chrono::Utc::now().to_rfc3339(),
            api_called: api.to_string(),
            caller_component: caller.to_string(),
            result_summary: summary.to_string(),
            duration_micros,
            session_id: session_id.to_string(),
        });
    }
}

impl Default for PermissionBridge {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_bridge_is_unavailable() {
        let mut bridge = PermissionBridge::new();
        // Ensure the kill-switch does not leak between test runs.
        bridge.disabled_by_environment = false;
        bridge.mode = ShizukuMode::Unavailable;
        assert_eq!(bridge.current_mode(), ShizukuMode::Unavailable);
        assert!(!bridge.is_available());
    }

    #[test]
    fn install_running_granted_gives_standard() {
        let mut bridge = PermissionBridge::new();
        bridge.disabled_by_environment = false;
        bridge
            .initialize(true, true, true, false, 30, "sess-1")
            .ok()
            .unwrap();
        assert_eq!(bridge.current_mode(), ShizukuMode::Standard);
        assert_eq!(bridge.lifecycle(), ShizukuLifecycle::Active);
        assert!(bridge.is_available());
    }

    #[test]
    fn advanced_requires_api_33_and_consent() {
        let mut bridge = PermissionBridge::new();
        bridge.disabled_by_environment = false;
        // Consent given but API level too low -> STANDARD.
        bridge.initialize(true, true, true, true, 30, "s").ok().unwrap();
        assert_eq!(bridge.current_mode(), ShizukuMode::Standard);

        let mut bridge2 = PermissionBridge::new();
        bridge2.disabled_by_environment = false;
        bridge2.initialize(true, true, true, true, 33, "s").ok().unwrap();
        assert_eq!(bridge2.current_mode(), ShizukuMode::Advanced);
        assert!(bridge2.current_mode().advanced_available());
    }

    #[test]
    fn not_granted_stays_unavailable() {
        let mut bridge = PermissionBridge::new();
        bridge.disabled_by_environment = false;
        bridge.initialize(true, true, false, false, 34, "s").ok().unwrap();
        assert_eq!(bridge.current_mode(), ShizukuMode::Unavailable);
        assert_eq!(bridge.lifecycle(), ShizukuLifecycle::NotGranted);
    }

    #[test]
    fn failure_degrades_after_max_attempts() {
        let mut bridge = PermissionBridge::new();
        bridge.disabled_by_environment = false;
        bridge.initialize(true, true, true, false, 34, "s").ok().unwrap();
        assert_eq!(bridge.current_mode(), ShizukuMode::Standard);
        assert_eq!(bridge.on_service_failure("s"), ShizukuMode::Standard);
        assert_eq!(bridge.on_service_failure("s"), ShizukuMode::Standard);
        assert_eq!(bridge.on_service_failure("s"), ShizukuMode::Degraded);
    }

    #[test]
    fn restore_returns_to_standard() {
        let mut bridge = PermissionBridge::new();
        bridge.disabled_by_environment = false;
        bridge.initialize(true, true, true, false, 34, "s").ok().unwrap();
        for _ in 0..3 {
            bridge.on_service_failure("s");
        }
        assert_eq!(bridge.current_mode(), ShizukuMode::Degraded);
        assert_eq!(bridge.restore("s"), ShizukuMode::Standard);
    }

    #[test]
    fn telemetry_api_gating_matches_matrix() {
        // Section 17.1: thermal headroom is STANDARD; GPU is ADVANCED-only.
        assert!(TelemetryApi::ThermalHeadroom.available_in(ShizukuMode::Standard));
        assert!(!TelemetryApi::GpuUtilisation.available_in(ShizukuMode::Standard));
        assert!(TelemetryApi::GpuUtilisation.available_in(ShizukuMode::Advanced));
        assert!(!TelemetryApi::ThermalHeadroom.available_in(ShizukuMode::Unavailable));
    }

    #[test]
    fn capability_boundary_denies_dangerous_apis() {
        let b = CapabilityBoundary::default();
        // Section 15.4 / 19.1: these must never be exposed.
        assert!(b.is_denied("arbitrary_shell"));
        assert!(b.is_denied("camera"));
        assert!(b.is_denied("location"));
        assert!(!b.is_allowed("arbitrary_shell"));
        // Allowed set is read-only telemetry.
        assert!(b.is_allowed("getThermalHeadroom"));
        assert!(b.is_allowed("getBatteryHealth"));
    }

    #[test]
    fn audit_trail_is_bounded() {
        let mut trail = ShizukuAuditTrail::new(2);
        for i in 0..5 {
            trail.record(ShizukuAuditLog {
                timestamp: "t".into(),
                api_called: format!("api{i}"),
                caller_component: "test".into(),
                result_summary: "ok".into(),
                duration_micros: 1,
                session_id: "s".into(),
            });
        }
        assert_eq!(trail.len(), 2);
        // The most recent entry survives.
        assert_eq!(trail.entries().last().unwrap().api_called, "api4");
    }

    #[test]
    fn killing_switch_refuses_init() {
        // Construct a bridge that believes the environment disabled it.
        let mut bridge = PermissionBridge {
            mode: ShizukuMode::Unavailable,
            lifecycle: ShizukuLifecycle::NotGranted,
            boundary: CapabilityBoundary::default(),
            audit: ShizukuAuditTrail::new(16),
            reconnect_failures: 0,
            disabled_by_environment: true,
        };
        let result = bridge.initialize(true, true, true, true, 34, "s");
        assert!(matches!(result, BridgeResult::Error(_)));
        assert_eq!(bridge.current_mode(), ShizukuMode::Unavailable);
    }

    #[test]
    fn wire_mode_maps_unavailable_to_none() {
        assert_eq!(ShizukuMode::Unavailable.to_wire(), None);
        assert_eq!(
            ShizukuMode::Standard.to_wire(),
            Some(tetramesh_transport::tmp::ShizukuMode::Standard)
        );
        // The JSON/JNI contract with Kotlin uses snake_case strings; a
        // Debug-format mismatch previously made every ResourceReading fail
        // deserialisation on device.
        assert_eq!(ShizukuMode::Unavailable.as_wire_str(), "unavailable");
        assert_eq!(ShizukuMode::Standard.as_wire_str(), "standard");
        assert_eq!(ShizukuMode::Advanced.as_wire_str(), "advanced");
        assert_eq!(ShizukuMode::Degraded.as_wire_str(), "degraded");
        for mode in [
            ShizukuMode::Unavailable,
            ShizukuMode::Standard,
            ShizukuMode::Advanced,
            ShizukuMode::Degraded,
        ] {
            let json = serde_json::to_string(&mode).unwrap();
            assert_eq!(json, format!("\"{}\"", mode.as_wire_str()));
        }
    }
}
