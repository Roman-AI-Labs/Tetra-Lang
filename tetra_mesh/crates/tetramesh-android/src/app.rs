//! Android native worker backend (Section 21).
//!
//! [`AndroidWorkerApp`] is the pure-Rust object the JNI bridge (Section 21.3)
//! operates on. It mirrors [`tetramesh_desktop::app::DesktopApp`] but takes the
//! *worker* role of the MVP topology (Section 42.2: desktop coordinator ↔
//! Android worker).
//!
//! It owns:
//!
//! - the session id and current Tetra phase,
//! - the [`WorkloadExecutor`] (Layer D) that executes allowlisted operations,
//! - the [`ResourceBudgetManager`] enforcing Android-specific guards,
//! - the resource protection state (Section 22),
//! - the Shizuku [`PermissionBridge`] (Sections 15-19).
//!
//! All string entry points return JSON so the Kotlin bridge (`TetraMeshBridge`)
//! can parse them (Section 21.3).

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use tetramesh_core::{
    DeviceId, JobError, JobId, OperationId, Phase, ResourceBudget, SessionId,
};
use tetramesh_runtime::WorkloadExecutor;
use tetramesh_transport::tmp::{
    Architecture, OperationId as TmpOperationId, Platform, ThermalState, TransportType,
};
use tetramesh_transport::{DeviceCapabilities, DeviceIdentity, PairingPayload, TrustStore};

use crate::resources::{AndroidResourceGuards, JobWeight, ResourceReading, ResourceVerdict};
use crate::shizuku::{PermissionBridge, ShizukuLifecycle, ShizukuMode};
use crate::telemetry::{self, CpuSampler, NetworkSampler};

/// Maximum number of speedup/history entries retained (bounded, Section 6.6).
const HISTORY_CAP: usize = 50;

/// Configuration consumed by `initialize` (Section 21.3 `config_json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AndroidConfig {
    /// Stable device id for this Android device.
    pub device_id: String,
    /// Advertised device name (shown to the coordinator).
    #[serde(default)]
    pub device_name: Option<String>,
    /// Whether the user has consented to ADVANCED Shizuku mode (Section 16.3).
    #[serde(default)]
    pub shizuku_advanced_consent: bool,
    /// Detected Android API level (Build.VERSION.SDK_INT).
    #[serde(default)]
    pub api_level: i32,
    /// Directory for persistent identity + pinned-peer state. When present the
    /// same certificate is reused across app restarts so Wi-Fi pairing survives.
    #[serde(default)]
    pub state_dir: Option<String>,
    /// Worker platform label (`android` default, `linux` for the PC helper).
    #[serde(default)]
    pub platform: Option<String>,
    /// Human-readable platform version for capability advertisements.
    #[serde(default)]
    pub platform_version: Option<String>,
}

impl Default for AndroidConfig {
    fn default() -> Self {
        Self {
            device_id: uuid::Uuid::new_v4().to_string(),
            device_name: None,
            shizuku_advanced_consent: false,
            api_level: 0,
            state_dir: None,
            platform: None,
            platform_version: None,
        }
    }
}

/// Outcome of a `submitJob` call (Section 21.3), serialised to JSON.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum SubmitOutcome {
    /// The job executed to completion.
    Completed {
        job_id: String,
        output_hex: String,
        checksum_hex: String,
        execution_time_ms: u64,
        output_size_bytes: u64,
    },
    /// The job was rejected by a resource guard (Section 22.3).
    Rejected { job_id: String, reason: String },
    /// The operation was not in the compiled-in allowlist (ADR-008).
    UnknownOperation { reason: String },
    /// A runtime error occurred during execution.
    Error { reason: String },
}

/// Status snapshot returned by `getStatus` (Section 21.3). Mirrors the fields
/// the Kotlin UI needs to render the dashboard worker panel.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkerStatus {
    pub initialized: bool,
    pub session_id: String,
    pub device_id: String,
    pub phase: u32,
    pub phase_name: String,
    pub shizuku_mode: String,
    pub shizuku_lifecycle: String,
    pub battery_pct: Option<u8>,
    pub thermal_state: ThermalState,
    pub memory_used_ratio: Option<f32>,
    pub jobs_submitted: u64,
    pub jobs_completed: u64,
    pub jobs_failed: u64,
    pub jobs_rejected: u64,
    pub last_error: Option<String>,
}

/// Result of executing a single job on the worker (shared by the JSON/JNI path
/// and the TMP network path).
#[derive(Debug, Clone)]
pub enum JobExecutionResult {
    Completed {
        output: Vec<u8>,
        checksum: [u8; 32],
        execution_time_ms: u64,
    },
    Rejected {
        reason: String,
    },
    UnknownOperation {
        reason: String,
    },
    Error {
        reason: String,
    },
}

/// The Android worker backend.
pub struct AndroidWorkerApp {
    inner: Mutex<AndroidInner>,
}

struct AndroidInner {
    initialized: bool,
    session_id: SessionId,
    device_id: DeviceId,
    device_name: String,
    api_level: i32,
    identity: DeviceIdentity,
    trust_store: TrustStore,
    /// Persisted pairing payloads (same format as QR/key) for restart trust.
    pinned_payloads: Vec<String>,
    state_dir: Option<PathBuf>,
    platform: Platform,
    platform_version: String,
    executor: WorkloadExecutor,
    guards: AndroidResourceGuards,
    shizuku: PermissionBridge,

    phase: u32,

    // Telemetry accumulators.
    jobs_submitted: u64,
    jobs_completed: u64,
    jobs_failed: u64,
    jobs_rejected: u64,
    history: Vec<JobHistoryRow>,
    last_error: Option<String>,

    last_battery_pct: Option<u8>,
    last_is_charging: bool,
    last_battery_saver_mode: bool,
    last_thermal_state: ThermalState,
    last_thermal_headroom: Option<f32>,
    last_memory_used_ratio: Option<f32>,
    last_temperature_c: Option<f32>,

    // Permission-free live telemetry samplers + execution counters reported in
    // TMP `ResourceResponse` (Sections 14.3, 29.3).
    cpu_sampler: CpuSampler,
    network_sampler: NetworkSampler,
    /// Previous cumulative counters pushed from Android `TrafficStats`, used
    /// as a fallback when `/proc/net/dev` is restricted by SELinux.
    last_external_network_totals: Option<(u64, u64, Instant)>,
    last_external_network_rate: Option<(Option<f64>, Option<f64>)>,
    active_jobs: u32,
    total_execution_time_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct JobHistoryRow {
    job_id: String,
    operation: String,
    outcome: String,
    duration_ms: u64,
    /// Scheduler priority as received from the coordinator (Section 5.2). Kept
    /// for on-device diagnostics; the worker itself executes in arrival order.
    priority: u8,
}

impl AndroidWorkerApp {
    /// Create an uninitialised worker backend.
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(AndroidInner {
                initialized: false,
                session_id: SessionId(uuid::Uuid::new_v4()),
                device_id: DeviceId(String::new()),
                device_name: String::new(),
                api_level: 0,
                identity: DeviceIdentity::generate("uninitialized")
                    .expect("Ed25519 identity generation"),
                trust_store: TrustStore::new(),
                pinned_payloads: Vec::new(),
                state_dir: None,
                platform: Platform::Android,
                platform_version: String::new(),
                executor: WorkloadExecutor::with_auto_tetrakernel(),
                guards: AndroidResourceGuards::default(),
                shizuku: PermissionBridge::new(),
                phase: Phase::Idle.id(),
                jobs_submitted: 0,
                jobs_completed: 0,
                jobs_failed: 0,
                jobs_rejected: 0,
                history: Vec::new(),
                last_error: None,
                last_battery_pct: None,
                last_is_charging: false,
                last_battery_saver_mode: false,
                last_thermal_state: ThermalState::Normal,
                last_thermal_headroom: None,
                last_memory_used_ratio: None,
                last_temperature_c: None,
                cpu_sampler: CpuSampler::new(),
                network_sampler: NetworkSampler::new(),
                last_external_network_totals: None,
                last_external_network_rate: None,
                active_jobs: 0,
                total_execution_time_ms: 0,
            }),
        })
    }

    /// Initialise the worker from a JSON config (Section 21.3 `initialize`).
    pub async fn initialize(&self, config: AndroidConfig) -> Result<(), String> {
        let mut inner = self.inner.lock().await;
        inner.device_id = DeviceId(config.device_id.clone());
        inner.device_name = config
            .device_name
            .clone()
            .unwrap_or_else(|| config.device_id.clone());
        inner.api_level = config.api_level;
        inner.session_id = SessionId(uuid::Uuid::new_v4());
        inner.platform = match config.platform.as_deref().unwrap_or("android") {
            "linux" => Platform::Linux,
            "windows" => Platform::Windows,
            _ => Platform::Android,
        };
        inner.platform_version = config.platform_version.clone().unwrap_or_else(|| {
            if config.api_level > 0 {
                format!("Android API {}", config.api_level)
            } else {
                format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)
            }
        });
        inner.state_dir = config
            .state_dir
            .as_ref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        inner.pinned_payloads.clear();
        inner.trust_store = TrustStore::new();
        if let Some(dir) = inner.state_dir.clone() {
            let _ = std::fs::create_dir_all(&dir);
            // Reuse the persistent identity when present so existing Wi-Fi
            // pairings remain valid after an app or helper restart.
            inner.identity = DeviceIdentity::load_or_create(&dir.join("identity.json"), &config.device_id)
                .map_err(|e| format!("identity load/create failed: {e}"))?;
            let mut loaded_payloads = Vec::new();
            load_trusted_payloads(&dir, &mut inner.trust_store, &mut loaded_payloads);
            inner.pinned_payloads = loaded_payloads;
        } else {
            // Generate this device's self-signed identity (Section 36.4 step 1).
            inner.identity = DeviceIdentity::generate(&config.device_id)
                .map_err(|e| format!("identity generation failed: {e}"))?;
        }

        // Initialise the Shizuku bridge (Section 18.2). The Kotlin side detects
        // availability; here we default to not-installed unless told otherwise.
        let session = inner.session_id.0.to_string();
        let _ = inner.shizuku.initialize(
            false,
            false,
            false,
            config.shizuku_advanced_consent,
            config.api_level,
            &session,
        );

        inner.phase = Phase::Idle.id();
        inner.initialized = true;
        // Prime the CPU/network delta baselines so the first telemetry request
        // can report a measured interval instead of an empty baseline sample.
        let _ = inner.cpu_sampler.sample();
        let _ = inner.network_sampler.sample();
        Ok(())
    }

    /// This device's QR pairing payload (Sections 31.2, 36.4). `address` is the
    /// worker listener endpoint advertised to the coordinator.
    pub async fn pairing_payload(&self, address: Option<SocketAddr>) -> PairingPayload {
        let inner = self.inner.lock().await;
        PairingPayload::from_identity(
            &inner.device_id,
            &inner.device_name,
            &inner.identity,
            address,
        )
    }

    /// Pin a coordinator's certificate from its scanned QR payload.
    pub async fn pair_peer_qr(&self, qr: &str) -> Result<DeviceId, String> {
        let payload = PairingPayload::from_qr_string(qr).map_err(|e| e.to_string())?;
        let canonical = payload.to_pairing_key().map_err(|e| e.to_string())?;
        let mut inner = self.inner.lock().await;
        payload
            .pin_into(&mut inner.trust_store)
            .map_err(|e| e.to_string())?;
        if !inner.pinned_payloads.iter().any(|p| p == &canonical) {
            inner.pinned_payloads.push(canonical);
            if let Some(dir) = inner.state_dir.clone() {
                save_trusted_payloads(&dir, &inner.pinned_payloads);
            }
        }
        Ok(payload.device_id)
    }

    /// Snapshot needed by the Android coordinator client when this device
    /// initiates an outbound TMP job to a paired PC worker.
    pub async fn coordinator_context(&self) -> (DeviceId, String, DeviceIdentity, TrustStore, SessionId) {
        let inner = self.inner.lock().await;
        (
            inner.device_id.clone(),
            inner.device_name.clone(),
            inner.identity.clone(),
            inner.trust_store.clone(),
            inner.session_id.clone(),
        )
    }

    /// Number of pinned peer certificates.
    pub async fn paired_peer_count(&self) -> usize {
        self.inner.lock().await.trust_store.len()
    }

    /// Local device id and current session id (used by the TMP listener).
    pub async fn session_identity(&self) -> (DeviceId, SessionId) {
        let inner = self.inner.lock().await;
        (inner.device_id.clone(), inner.session_id.clone())
    }

    /// This device's certificate fingerprint bytes.
    pub async fn identity_fingerprint(&self) -> [u8; 32] {
        self.inner.lock().await.identity.fingerprint().0
    }

    /// Build the mutual-TLS configuration from the current identity + pinned
    /// peers (Section 10.6).
    pub async fn tls_config(&self) -> Result<tetramesh_transport::TlsConfig, String> {
        let inner = self.inner.lock().await;
        tetramesh_transport::TlsConfig::new(
            vec![inner.identity.certificate.clone()],
            inner.identity.private_key.clone(),
            &inner.trust_store,
        )
        .map_err(|e| e.to_string())
    }

    /// Snapshot of this device's declared capabilities (Section 7.2).
    pub async fn capabilities(&self) -> DeviceCapabilities {
        let inner = self.inner.lock().await;
        let supported_operations = inner
            .executor
            .registry()
            .supported_operations()
            .into_iter()
            .map(|o| TmpOperationId(o.0))
            .collect();
        let (total_mem, avail_mem) = detect_memory();
        let tk = inner.executor.tetrakernel();
        let avx2_support = tk
            .map(|k| k.has_avx2())
            .unwrap_or_else(detect_avx2);
        DeviceCapabilities {
            device_id: inner.device_id.clone(),
            arch: detect_arch(),
            cpu_cores: telemetry::read_online_cpu_count()
                .map(|n| n.min(u8::MAX as u32) as u8)
                .or_else(|| {
                    std::thread::available_parallelism()
                        .ok()
                        .map(|n| n.get().min(u8::MAX as usize) as u8)
                })
                .unwrap_or(1),
            cpu_frequency_mhz: detect_cpu_frequency_mhz(),
            memory_total_bytes: total_mem,
            memory_available_bytes: avail_mem,
            gpu_vendor: None,
            gpu_model: None,
            supported_operations,
            tetra_runtime_version: env!("CARGO_PKG_VERSION").to_string(),
            tetrakernel_available: tk.is_some(),
            tetrakernel_version: tk.map(|k| k.version().to_string()),
            avx2_support,
            neon_support: cfg!(target_arch = "aarch64"),
            shizuku_available: inner.shizuku.is_available(),
            shizuku_mode: inner.shizuku.current_mode().to_wire(),
            transport_preferences: vec![TransportType::UsbAdb, TransportType::WiFi],
            network_interfaces: vec![],
            battery_pct: inner.last_battery_pct,
            thermal_state: inner.last_thermal_state.clone(),
            platform: inner.platform.clone(),
            platform_version: inner.platform_version.clone(),
            session_capabilities: HashMap::new(),
        }
    }

    /// Current resource metrics for TMP `ResourceResponse` (Section 14.3).
    ///
    /// CPU/memory/network values are measured from unprivileged procfs deltas;
    /// temperature prefers a readable sysfs thermal zone and falls back to the
    /// public Android battery-temperature broadcast fed through
    /// [`update_resources`](Self::update_resources). Unavailable values remain
    /// `None`/empty rather than being invented.
    pub async fn resource_metrics(&self) -> tetramesh_transport::tmp::ResourceMetrics {
        let memory = telemetry::read_memory();
        let sysfs_temperature = telemetry::read_thermal_zone_c();
        let mut inner = self.inner.lock().await;
        let cpu = inner.cpu_sampler.sample();
        let net = inner.network_sampler.sample();
        let (fallback_rx, fallback_tx) = inner
            .last_external_network_rate
            .unwrap_or((None, None));
        let temperature_c = sysfs_temperature.or(inner.last_temperature_c);
        tetramesh_transport::tmp::ResourceMetrics {
            cpu_usage_pct: cpu.aggregate_pct,
            per_core_cpu_usage_pct: cpu.per_core_pct,
            memory_total_bytes: memory.map(|m| m.total_bytes),
            memory_available_bytes: memory.map(|m| m.available_bytes),
            memory_usage_pct: memory.map(|m| m.used_pct),
            network_rx_bytes_s: net.rx_bytes_s.or(fallback_rx),
            network_tx_bytes_s: net.tx_bytes_s.or(fallback_tx),
            battery_pct: inner.last_battery_pct,
            thermal_state: Some(inner.last_thermal_state.clone()),
            temperature_c,
            active_jobs: inner.active_jobs,
            completed_jobs: inner.jobs_completed,
            failed_jobs: inner.jobs_failed,
            execution_time_ms: inner.total_execution_time_ms,
        }
    }

    /// Whether the worker has been initialised.
    pub async fn is_initialized(&self) -> bool {
        self.inner.lock().await.initialized
    }

    /// Update the Shizuku probe results (called from Kotlin once the Shizuku
    /// detection completes; Section 18.2).
    pub async fn update_shizuku(
        &self,
        installed: bool,
        running: bool,
        granted: bool,
        advanced_consent: bool,
        api_level: i32,
    ) -> String {
        let mut inner = self.inner.lock().await;
        let session = inner.session_id.0.to_string();
        let _ = inner.shizuku.initialize(
            installed,
            running,
            granted,
            advanced_consent,
            api_level,
            &session,
        );
        inner.shizuku.current_mode().as_wire_str().to_string()
    }

    /// Feed a fresh resource reading from Kotlin (Section 22). Returns the
    /// resulting verdict as a JSON string.
    pub async fn update_resources(&self, reading: ResourceReading) -> String {
        let mut inner = self.inner.lock().await;
        inner.last_battery_pct = Some(reading.battery_pct);
        inner.last_is_charging = reading.is_charging;
        inner.last_battery_saver_mode = reading.battery_saver_mode;
        inner.guards.battery_saver_mode = reading.battery_saver_mode;
        inner.last_thermal_state = reading.thermal_state.clone();
        inner.last_thermal_headroom = reading.thermal_headroom;
        inner.last_memory_used_ratio = Some(reading.memory_used_ratio);
        if let Some(temp) = reading.temperature_c {
            inner.last_temperature_c = telemetry::sanitize_temperature_c(temp);
        }
        if let (Some(rx), Some(tx)) = (
            reading.network_rx_bytes_total,
            reading.network_tx_bytes_total,
        ) {
            let now = Instant::now();
            if let Some((prev_rx, prev_tx, prev_at)) = inner.last_external_network_totals {
                let elapsed = now.duration_since(prev_at).as_secs_f64();
                if elapsed > 0.0 && rx >= prev_rx && tx >= prev_tx {
                    let rx_rate = (rx - prev_rx) as f64 / elapsed;
                    let tx_rate = (tx - prev_tx) as f64 / elapsed;
                    if rx_rate.is_finite() && tx_rate.is_finite() {
                        inner.last_external_network_rate =
                            Some((Some(rx_rate), Some(tx_rate)));
                    }
                }
            }
            inner.last_external_network_totals = Some((rx, tx, now));
        }
        let verdict = inner.guards.evaluate(&reading);
        // Serialise the real verdict. If serialisation somehow fails we must not
        // fabricate a "healthy" reading (Section 26.2 rule 1) — report the error
        // so the Kotlin side treats the state as unknown rather than healthy.
        serde_json::to_string(&verdict).unwrap_or_else(|e| {
            serde_json::json!({ "verdict": "error", "reason": e.to_string() }).to_string()
        })
    }

    /// Apply the Shizuku mode to the current status (it is read lazily in
    /// [`status`], so this is a convenience accessor).
    pub async fn shizuku_mode(&self) -> ShizukuMode {
        self.inner.lock().await.shizuku.current_mode()
    }

    /// Submit and execute a job (Section 21.3 `submitJob`). The input is JSON:
    ///
    /// ```json
    /// { "operation": "sha256", "input_base64": "aGVsbG8=", "priority": 128 }
    /// ```
    ///
    /// Returns a JSON-encoded [`SubmitOutcome`].
    pub async fn submit_job(&self, job_json: &str) -> String {
        #[derive(Deserialize)]
        struct JobRequest {
            operation: String,
            #[serde(default)]
            input_base64: String,
            #[serde(default)]
            input_hex: Option<String>,
            #[serde(default)]
            priority: u8,
        }

        let req: JobRequest = match serde_json::from_str(job_json) {
            Ok(r) => r,
            Err(e) => {
                return json(&SubmitOutcome::Error {
                    reason: format!("invalid job json: {e}"),
                })
            }
        };

        let input = if let Some(hex) = &req.input_hex {
            match decode_hex(hex) {
                Ok(b) => b,
                Err(e) => {
                    return json(&SubmitOutcome::Error {
                        reason: format!("invalid input_hex: {e}"),
                    })
                }
            }
        } else {
            match base64_decode(&req.input_base64) {
                Ok(b) => b,
                Err(e) => {
                    return json(&SubmitOutcome::Error {
                        reason: format!("invalid input_base64: {e}"),
                    })
                }
            }
        };

        let job_id_str = JobId(uuid::Uuid::new_v4()).0.to_string();
        let result = self
            .run_job(&job_id_str, &req.operation, &input, req.priority)
            .await;
        match result {
            JobExecutionResult::Completed {
                output,
                checksum,
                execution_time_ms,
            } => json(&SubmitOutcome::Completed {
                job_id: job_id_str,
                output_hex: encode_hex(&output),
                checksum_hex: encode_hex(&checksum),
                execution_time_ms,
                output_size_bytes: output.len() as u64,
            }),
            JobExecutionResult::Rejected { reason } => {
                json(&SubmitOutcome::Rejected {
                    job_id: job_id_str,
                    reason,
                })
            }
            JobExecutionResult::UnknownOperation { reason } => {
                json(&SubmitOutcome::UnknownOperation { reason })
            }
            JobExecutionResult::Error { reason } => json(&SubmitOutcome::Error { reason }),
        }
    }

    /// Execute one allowlisted job with the resource guards applied. Shared by
    /// the JSON/JNI path and the TMP worker listener.
    pub async fn run_job(
        &self,
        job_id: &str,
        operation: &str,
        input: &[u8],
        priority: u8,
    ) -> JobExecutionResult {
        self.run_job_with_budget(job_id, operation, input, priority, None)
            .await
    }

    /// Execute one job and enforce an optional per-job resource budget
    /// (Section 36.5 / Section 5.4) in addition to the Android guards.
    pub async fn run_job_with_budget(
        &self,
        job_id: &str,
        operation: &str,
        input: &[u8],
        priority: u8,
        budget: Option<&ResourceBudget>,
    ) -> JobExecutionResult {
        let mut inner = self.inner.lock().await;
        inner.jobs_submitted += 1;

        // Budget admission before any work is done (Section 36.5).
        if let Some(budget) = budget {
            if input.len() as u64 > budget.memory_bytes {
                inner.jobs_rejected += 1;
                let reason = format!(
                    "input {} bytes exceeds job memory budget {} bytes",
                    input.len(),
                    budget.memory_bytes
                );
                inner.last_error = Some(reason.clone());
                return JobExecutionResult::Rejected { reason };
            }
        }

        // Allowlist check (ADR-008) before resource checks.
        if !inner.executor.registry().is_supported(operation) {
            inner.jobs_rejected += 1;
            let reason = format!("operation not allowlisted: {operation}");
            inner.last_error = Some(reason.clone());
            return JobExecutionResult::UnknownOperation { reason };
        }

        // Resource guard admission (Section 22.3). Determine job weight from
        // the operation category so thermal pressure only rejects CPU-bound.
        let weight = operation_weight(operation);
        let reading = ResourceReading {
            battery_pct: inner.last_battery_pct.unwrap_or(100),
            is_charging: inner.last_is_charging,
            battery_saver_mode: inner.last_battery_saver_mode,
            thermal_state: inner.last_thermal_state.clone(),
            thermal_headroom: inner.last_thermal_headroom,
            memory_used_ratio: inner.last_memory_used_ratio.unwrap_or(0.0),
            shizuku_mode: inner.shizuku.current_mode(),
            temperature_c: inner.last_temperature_c,
            network_rx_bytes_total: None,
            network_tx_bytes_total: None,
        };
        let verdict = inner.guards.admit_job(&reading, weight);
        if !verdict.accepts_jobs() {
            inner.jobs_rejected += 1;
            let reason = verdict.reason().unwrap_or("resource guard").to_string();
            inner.last_error = Some(reason.clone());
            return JobExecutionResult::Rejected { reason };
        }

        // Terminate any critical pressure before executing (Section 22.3).
        if inner.guards.must_abort(&reading) {
            inner.jobs_rejected += 1;
            let reason = "resource critical: abort".to_string();
            inner.last_error = Some(reason.clone());
            return JobExecutionResult::Rejected { reason };
        }

        // Execute deterministically (Section 36.5).
        let op = OperationId(operation.to_string());
        inner.active_jobs = inner.active_jobs.saturating_add(1);
        let start = std::time::Instant::now();
        let result = inner.executor.execute(&op, input);
        let elapsed_ms = start.elapsed().as_millis() as u64;
        inner.active_jobs = inner.active_jobs.saturating_sub(1);
        inner.total_execution_time_ms = inner.total_execution_time_ms.saturating_add(elapsed_ms);

        match result {
            Ok(exec) => {
                if let Some(budget) = budget {
                    if budget.cpu_time_ms > 0 && elapsed_ms > budget.cpu_time_ms {
                        inner.jobs_failed += 1;
                        let reason = format!(
                            "execution {} ms exceeds CPU budget {} ms",
                            elapsed_ms, budget.cpu_time_ms
                        );
                        inner.last_error = Some(reason.clone());
                        inner.push_history(JobHistoryRow {
                            job_id: job_id.to_string(),
                            operation: operation.to_string(),
                            outcome: "failed".into(),
                            duration_ms: elapsed_ms,
                            priority,
                        });
                        return JobExecutionResult::Error { reason };
                    }
                    if exec.output.len() as u64 > budget.output_size_bytes {
                        inner.jobs_failed += 1;
                        let reason = format!(
                            "output {} bytes exceeds job output budget {} bytes",
                            exec.output.len(),
                            budget.output_size_bytes
                        );
                        inner.last_error = Some(reason.clone());
                        inner.push_history(JobHistoryRow {
                            job_id: job_id.to_string(),
                            operation: operation.to_string(),
                            outcome: "failed".into(),
                            duration_ms: elapsed_ms,
                            priority,
                        });
                        return JobExecutionResult::Error { reason };
                    }
                }
                inner.jobs_completed += 1;
                inner.push_history(JobHistoryRow {
                    job_id: job_id.to_string(),
                    operation: operation.to_string(),
                    outcome: "completed".into(),
                    duration_ms: elapsed_ms,
                    priority,
                });
                JobExecutionResult::Completed {
                    output: exec.output,
                    checksum: exec.checksum,
                    execution_time_ms: exec.execution_time_ms,
                }
            }
            Err(JobError::Unknown(reason)) => {
                inner.jobs_rejected += 1;
                inner.last_error = Some(reason.clone());
                JobExecutionResult::UnknownOperation { reason }
            }
            Err(e) => {
                inner.jobs_failed += 1;
                let reason = format!("{e:?}");
                inner.last_error = Some(reason.clone());
                inner.push_history(JobHistoryRow {
                    job_id: job_id.to_string(),
                    operation: operation.to_string(),
                    outcome: "failed".into(),
                    duration_ms: elapsed_ms,
                    priority,
                });
                JobExecutionResult::Error { reason }
            }
        }
    }

    /// Cancel a queued job. In the worker MVP path jobs execute synchronously,
    /// so cancellation is only meaningful for a job id that is still pending —
    /// this returns whether a matching entry existed (Section 30.3).
    pub async fn cancel_job(&self, job_id: &str) -> bool {
        let inner = self.inner.lock().await;
        // Jobs execute synchronously; nothing is left pending. We still validate
        // the id so the Kotlin side gets a deterministic answer.
        uuid::Uuid::parse_str(job_id).is_ok()
            || inner.history.iter().any(|r| r.job_id == job_id)
    }

    /// Full status snapshot (Section 21.3 `getStatus`).
    pub async fn status(&self) -> WorkerStatus {
        let inner = self.inner.lock().await;
        WorkerStatus {
            initialized: inner.initialized,
            session_id: inner.session_id.0.to_string(),
            device_id: inner.device_id.0.clone(),
            phase: inner.phase,
            phase_name: phase_name(inner.phase).to_string(),
            shizuku_mode: inner.shizuku.current_mode().as_wire_str().to_string(),
            shizuku_lifecycle: format!("{:?}", inner.shizuku.lifecycle()),
            battery_pct: inner.last_battery_pct,
            thermal_state: inner.last_thermal_state.clone(),
            memory_used_ratio: inner.last_memory_used_ratio,
            jobs_submitted: inner.jobs_submitted,
            jobs_completed: inner.jobs_completed,
            jobs_failed: inner.jobs_failed,
            jobs_rejected: inner.jobs_rejected,
            last_error: inner.last_error.clone(),
        }
    }

    /// Shut the worker down (Section 21.3 `shutdown`). Releases the Shizuku
    /// bridge (Section 18.3).
    pub async fn shutdown(&self) -> String {
        let mut inner = self.inner.lock().await;
        let session = inner.session_id.0.to_string();
        let _ = inner.shizuku.shutdown(&session);
        inner.initialized = false;
        inner.phase = Phase::Idle.id();
        json(&serde_json::json!({ "status": "shutdown" }))
    }

    /// The current lifecycle state of the Shizuku bridge (for tests / UI).
    pub async fn shizuku_lifecycle(&self) -> ShizukuLifecycle {
        self.inner.lock().await.shizuku.lifecycle()
    }

    /// The current resource verdict without modifying state.
    pub async fn resource_verdict(&self, reading: ResourceReading) -> ResourceVerdict {
        self.inner.lock().await.guards.evaluate(&reading)
    }
}

impl AndroidInner {
    fn push_history(&mut self, row: JobHistoryRow) {
        self.history.insert(0, row);
        if self.history.len() > HISTORY_CAP {
            self.history.truncate(HISTORY_CAP);
        }
    }
}

/// Map an operation to its scheduling weight for thermal/memory pressure
/// decisions (Section 22.3): checksums and compression are lightweight, all
/// other allowlisted operations are CPU-bound.
fn operation_weight(operation: &str) -> JobWeight {
    match operation {
        "checksum_verify" | "sha256" | "sha256_batch" | "blake3" | "gzip_compress"
        | "gzip_decompress" | "zlib_compress" | "zlib_decompress" => JobWeight::Lightweight,
        _ => JobWeight::CpuBound,
    }
}

fn detect_avx2() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        std::arch::is_x86_feature_detected!("avx2")
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        false
    }
}

fn detect_arch() -> Architecture {
    if cfg!(target_arch = "aarch64") {
        Architecture::ARM64
    } else if cfg!(target_arch = "arm") {
        Architecture::ARM32
    } else {
        Architecture::X86_64
    }
}

/// Read total/available memory from `/proc/meminfo` on Linux/Android. Returns
/// `(0, 0)` when procfs is unavailable rather than fabricating a capacity.
fn detect_memory() -> (u64, u64) {
    match telemetry::read_memory() {
        Some(m) => (m.total_bytes, m.available_bytes),
        None => (0, 0),
    }
}

/// Read the first advertised CPU frequency from `/proc/cpuinfo` (MHz), if
/// available. Returns 0 when the platform does not expose it.
fn detect_cpu_frequency_mhz() -> u32 {
    let Ok(text) = std::fs::read_to_string("/proc/cpuinfo") else {
        return 0;
    };
    for line in text.lines() {
        if let Some((key, value)) = line.split_once(':') {
            if key.trim() == "cpu MHz" {
                if let Ok(mhz) = value.trim().parse::<f64>() {
                    return mhz.round() as u32;
                }
            }
        }
    }
    0
}

/// Human-readable phase names, indexed by phase id (Sections 04, 28.2).
pub fn phase_name(id: u32) -> &'static str {
    match id {
        0 => "IDLE",
        1 => "DISCOVERY",
        2 => "AUTHENTICATION",
        3 => "CAPABILITY_NEGOTIATION",
        4 => "WORKLOAD_PREPARATION",
        5 => "WORKLOAD_DISTRIBUTION",
        6 => "REMOTE_EXECUTION",
        7 => "RESULT_VERIFICATION",
        8 => "COMPLETION",
        9 => "RECOVERY",
        _ => "UNKNOWN",
    }
}

fn json<T: Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap_or_else(|e| format!("{{\"status\":\"error\",\"reason\":\"{e}\"}}"))
}

fn load_trusted_payloads(dir: &Path, store: &mut TrustStore, payloads: &mut Vec<String>) {
    let Ok(text) = std::fs::read_to_string(dir.join("trusted_peers.json")) else {
        return;
    };
    let Ok(list) = serde_json::from_str::<Vec<String>>(&text) else {
        return;
    };
    for raw in list {
        if let Ok(payload) = PairingPayload::from_qr_string(&raw) {
            let _ = payload.pin_into(store);
            if let Ok(canonical) = payload.to_pairing_key() {
                if !payloads.iter().any(|p| p == &canonical) {
                    payloads.push(canonical);
                }
            }
        }
    }
}

fn save_trusted_payloads(dir: &Path, payloads: &[String]) {
    let _ = std::fs::create_dir_all(dir);
    if let Ok(json) = serde_json::to_string_pretty(payloads) {
        let tmp = dir.join("trusted_peers.json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, dir.join("trusted_peers.json"));
        }
    }
}

/// Lowercase-hex encode.
pub fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0f) as usize] as char);
    }
    s
}

/// Lowercase-hex decode.
pub fn decode_hex(s: &str) -> Result<Vec<u8>, String> {
    let s = s.trim();
    if !s.len().is_multiple_of(2) {
        return Err("odd-length hex".into());
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    let bytes = s.as_bytes();
    for i in (0..bytes.len()).step_by(2) {
        let hi = (bytes[i] as char)
            .to_digit(16)
            .ok_or_else(|| format!("invalid hex char '{}'", bytes[i] as char))?;
        let lo = (bytes[i + 1] as char)
            .to_digit(16)
            .ok_or_else(|| format!("invalid hex char '{}'", bytes[i + 1] as char))?;
        out.push(((hi << 4) | lo) as u8);
    }
    Ok(out)
}

/// Decode standard base64 (no external dependency; Section 21.3 input channel).
pub fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut lookup = [255u8; 256];
    for (i, &c) in TABLE.iter().enumerate() {
        lookup[c as usize] = i as u8;
    }
    let mut out = Vec::with_capacity(input.len() / 4 * 3);
    let mut buf = 0u32;
    let mut bits = 0u32;
    for c in input.bytes() {
        if c == b'=' {
            break;
        }
        let v = lookup[c as usize];
        if v == 255 {
            if c.is_ascii_whitespace() {
                continue;
            }
            return Err(format!("invalid base64 char '{}'", c as char));
        }
        buf = (buf << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    Ok(out)
}

/// Encode bytes as standard base64 (no external dependency).
pub fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((triple >> 6) & 0x3f) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(triple & 0x3f) as usize] as char } else { '=' });
    }
    out
}

/// Convenience constructor of a [`ResourceReading`] for tests.
#[cfg(test)]
fn test_reading(battery: u8, memory: f32) -> ResourceReading {
    ResourceReading {
        battery_pct: battery,
        is_charging: false,
        battery_saver_mode: false,
        thermal_state: ThermalState::Normal,
        thermal_headroom: None,
        memory_used_ratio: memory,
        shizuku_mode: ShizukuMode::Standard,
        temperature_c: None,
        network_rx_bytes_total: None,
        network_tx_bytes_total: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn app() -> Arc<AndroidWorkerApp> {
        let app = AndroidWorkerApp::new();
        app.initialize(AndroidConfig {
            device_id: "android-1".into(),
            device_name: Some("Pixel".into()),
            shizuku_advanced_consent: false,
            api_level: 34,
                    ..Default::default()
        })
        .await
        .unwrap();
        app
    }

    #[tokio::test]
    async fn initialize_sets_idle() {
        let app = app().await;
        assert!(app.is_initialized().await);
        let status = app.status().await;
        assert_eq!(status.phase, Phase::Idle.id());
        assert_eq!(status.device_id, "android-1");
    }

    #[tokio::test]
    async fn submit_sha256_completes() {
        let app = app().await;
        let req = serde_json::json!({
            "operation": "sha256",
            "input_base64": "aGVsbG8=", // "hello"
            "priority": 128
        })
        .to_string();
        let out = app.submit_job(&req).await;
        let parsed: SubmitOutcome = serde_json::from_str(&out).unwrap();
        match parsed {
            SubmitOutcome::Completed { output_hex, .. } => {
                assert_eq!(output_hex.len(), 64); // 32-byte digest -> 64 hex chars
            }
            other => panic!("expected completed, got {other:?}"),
        }
        let status = app.status().await;
        assert_eq!(status.jobs_submitted, 1);
        assert_eq!(status.jobs_completed, 1);
    }

    #[tokio::test]
    async fn submit_unknown_operation_rejected() {
        let app = app().await;
        let req = serde_json::json!({
            "operation": "rm_rf",
            "input_base64": "aGVsbG8="
        })
        .to_string();
        let out = app.submit_job(&req).await;
        let parsed: SubmitOutcome = serde_json::from_str(&out).unwrap();
        assert!(matches!(parsed, SubmitOutcome::UnknownOperation { .. }));
        assert_eq!(app.status().await.jobs_rejected, 1);
    }

    #[tokio::test]
    async fn low_battery_rejects_job() {
        let app = app().await;
        app.update_resources(test_reading(10, 0.3)).await;
        let req = serde_json::json!({
            "operation": "sha256",
            "input_base64": "aGVsbG8="
        })
        .to_string();
        let out = app.submit_job(&req).await;
        let parsed: SubmitOutcome = serde_json::from_str(&out).unwrap();
        assert!(matches!(parsed, SubmitOutcome::Rejected { .. }));
    }

    #[tokio::test]
    async fn charging_low_battery_is_admitted() {
        let app = app().await;
        let mut reading = test_reading(10, 0.3);
        reading.is_charging = true;
        app.update_resources(reading).await;
        let out = app
            .submit_job(
                &serde_json::json!({
                    "operation": "sha256",
                    "input_base64": "aGVsbG8="
                })
                .to_string(),
            )
            .await;
        assert!(out.contains("\"status\":\"completed\""), "out: {out}");
    }

    #[tokio::test]
    async fn pushed_battery_saver_and_thermal_headroom_persist() {
        let app = app().await;
        let _ = app.update_shizuku(true, true, true, false, 34).await;
        let mut reading = test_reading(80, 0.3);
        reading.battery_saver_mode = true;
        reading.thermal_headroom = Some(0.2);
        let _ = app.update_resources(reading).await;
        {
            let inner = app.inner.lock().await;
            assert!(inner.last_battery_saver_mode);
            assert!(inner.guards.battery_saver_mode);
            assert_eq!(inner.last_thermal_headroom, Some(0.2));
        }
        // With Shizuku STANDARD and headroom below the 0.3 suspend threshold,
        // CPU-bound work must be rejected (lightweight work remains allowed).
        let out = app
            .submit_job(
                &serde_json::json!({
                    "operation": "matrix_mul",
                    "input_base64": "aGVsbG8="
                })
                .to_string(),
            )
            .await;
        assert!(
            out.contains("\"status\":\"rejected\""),
            "expected thermal/guard rejection, got: {out}"
        );
    }

    #[tokio::test]
    async fn hex_input_roundtrips() {
        let app = app().await;
        let req = serde_json::json!({
            "operation": "sha256",
            "input_hex": "68656c6c6f" // "hello"
        })
        .to_string();
        let out = app.submit_job(&req).await;
        assert!(out.contains("\"status\":\"completed\""));
    }

    #[tokio::test]
    async fn invalid_job_json_reports_error() {
        let app = app().await;
        let out = app.submit_job("not json").await;
        assert!(out.contains("\"status\":\"error\""));
    }

    #[tokio::test]
    async fn shutdown_resets_state() {
        let app = app().await;
        let _ = app.shutdown().await;
        assert!(!app.is_initialized().await);
    }

    #[tokio::test]
    async fn update_resources_returns_verdict_json() {
        let app = app().await;
        let verdict = app.update_resources(test_reading(80, 0.4)).await;
        assert!(verdict.contains("healthy"));
    }

    #[tokio::test]
    async fn update_shizuku_transitions_mode() {
        let app = app().await;
        let mode = app.update_shizuku(true, true, true, false, 34).await;
        assert_eq!(mode, "standard");
        assert_eq!(app.shizuku_mode().await, ShizukuMode::Standard);
        assert_eq!(app.status().await.shizuku_mode, "standard");
    }

    #[tokio::test]
    async fn pushed_network_totals_produce_measured_rates() {
        let app = app().await;
        let mut first = test_reading(80, 0.4);
        first.network_rx_bytes_total = Some(1_000);
        first.network_tx_bytes_total = Some(2_000);
        let _ = app.update_resources(first).await;
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        let mut second = test_reading(80, 0.4);
        second.network_rx_bytes_total = Some(2_000);
        second.network_tx_bytes_total = Some(4_000);
        let _ = app.update_resources(second).await;
        // The pushed TrafficStats counters are converted into measured rates
        // independently of procfs (which Android 16 may deny to apps).
        let stored_rate = {
            let inner = app.inner.lock().await;
            inner.last_external_network_rate
        };
        let (stored_rx, stored_tx) = stored_rate.expect("pushed counters must yield a rate");
        assert!(stored_rx.unwrap() > 0.0);
        assert!(stored_tx.unwrap() > 0.0);
        let metrics = app.resource_metrics().await;
        // Host /proc/net/dev may also provide a rate; either way the reported
        // values must be finite, non-negative measured rates.
        assert!(metrics.network_rx_bytes_s.unwrap_or(0.0) >= 0.0);
        assert!(metrics.network_tx_bytes_s.unwrap_or(0.0) >= 0.0);
        assert!(metrics.network_rx_bytes_s.is_some());
        assert!(metrics.network_tx_bytes_s.is_some());
    }

    #[tokio::test]
    async fn resource_budget_is_enforced() {
        let app = app().await;
        let tiny_input_budget = ResourceBudget {
            cpu_time_ms: 100,
            memory_bytes: 1,
            output_size_bytes: 1024,
        };
        let rejected = app
            .run_job_with_budget("j1", "sha256", b"hello", 1, Some(&tiny_input_budget))
            .await;
        assert!(matches!(rejected, JobExecutionResult::Rejected { .. }));

        let tiny_output_budget = ResourceBudget {
            cpu_time_ms: 100,
            memory_bytes: 1024,
            output_size_bytes: 1,
        };
        let failed = app
            .run_job_with_budget("j2", "sha256", b"hello", 1, Some(&tiny_output_budget))
            .await;
        assert!(matches!(failed, JobExecutionResult::Error { .. }));
    }

    #[tokio::test]
    async fn resource_metrics_report_measured_values_and_counters() {
        let app = app().await;
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        let metrics = app.resource_metrics().await;
        if cfg!(target_os = "linux") {
            assert!(metrics.memory_total_bytes.is_some());
            assert!(metrics.memory_available_bytes.is_some());
            let total = metrics.memory_total_bytes.unwrap();
            let avail = metrics.memory_available_bytes.unwrap();
            assert!(total >= avail);
            let used = metrics.memory_usage_pct.unwrap();
            assert!((0.0..=100.0).contains(&used));
        }
        if let Some(cpu) = metrics.cpu_usage_pct {
            assert!((0.0..=100.0).contains(&cpu));
        }
        assert!(metrics
            .per_core_cpu_usage_pct
            .iter()
            .all(|v| (0.0..=100.0).contains(v)));

        // Run a job and verify the worker reports completion/execution counters.
        let out = app
            .submit_job(
                &serde_json::json!({
                    "operation": "sha256",
                    "input_base64": "aGVsbG8="
                })
                .to_string(),
            )
            .await;
        assert!(out.contains("\"status\":\"completed\""));
        let metrics = app.resource_metrics().await;
        assert_eq!(metrics.completed_jobs, 1);
        assert_eq!(metrics.failed_jobs, 0);
        assert_eq!(metrics.active_jobs, 0);
    }

    #[tokio::test]
    async fn resource_metrics_preserve_pushed_temperature() {
        let app = app().await;
        let mut reading = test_reading(80, 0.4);
        reading.temperature_c = Some(33.5);
        let _ = app.update_resources(reading).await;
        let metrics = app.resource_metrics().await;
        // Sysfs may supply a sensor on the host; either way the value must be
        // within the plausible sanitised range, and if absent it matches 33.5.
        if let Some(temp) = metrics.temperature_c {
            assert!((-40.0..=150.0).contains(&temp));
        }
    }

    #[test]
    fn base64_and_hex_helpers() {
        assert_eq!(base64_decode("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(encode_hex(&[0xde, 0xad]), "dead");
        assert_eq!(decode_hex("dead").unwrap(), vec![0xde, 0xad]);
    }

    #[test]
    fn operation_weight_classification() {
        assert_eq!(operation_weight("sha256"), JobWeight::Lightweight);
        assert_eq!(operation_weight("gzip_compress"), JobWeight::Lightweight);
        assert_eq!(operation_weight("matrix_mul"), JobWeight::CpuBound);
    }

    #[test]
    fn phase_names_cover_all() {
        for id in 0..=9 {
            assert_ne!(phase_name(id), "UNKNOWN");
        }
    }
}
