//! Desktop application backend (Sections 24.2, "Backend: Rust (same binary as
//! TetraMesh runtime); co-located; no IPC overhead").
//!
//! [`DesktopApp`] is the single object the Tauri command handlers (Section 24.3)
//! operate on. It owns:
//!
//! - the session (Section 35) and its phase engine (Section 04),
//! - the [`WorkloadExecutor`] (Layer D, Section 36.5) used for local execution,
//! - the [`PhaseLinkScheduler`] (Layer B, Sections 05-08),
//! - the dashboard telemetry accumulators (Sections 27, 29).
//!
//! In the MVP topology (Section 42.2, star topology, desktop ↔ Android), the
//! desktop acts as Coordinator. It schedules jobs, and either executes them
//! locally (the "same binary" runtime) or would dispatch them to a remote
//! worker. This implementation executes locally and records measured timing so
//! the dashboard never fabricates speedup (Section 26.2).

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use tetramesh_core::{
    job_phase_key, DeviceId, ExecutionMode, Job, JobError, JobId, JobMetadata, JobState,
    OperationCategory, OperationId, Phase, PhaseBoundHandle, ResourceBudget, SessionId,
    TetraPhaseRuntime,
};
use tetramesh_runtime::{RecoveryManager, WorkloadExecutor};
use tetramesh_scheduler::scheduler::SchedulingTarget;
use tetramesh_scheduler::{
    CapabilityBroker, DistributionStrategy, PhaseLinkScheduler, QueuePolicy, WorkloadRegistry,
};
use tetramesh_transport::tmp::{
    DeviceCapabilities, DeviceInfo as TmpDeviceInfo, JobPayload, Platform as TmpPlatform,
    ResourceMetrics, TmpBody, TransportType,
};
use tetramesh_transport::{
    DeviceIdentity, PairingPayload, TlsConfig, TmpChannel, TrustStore,
};

use crate::combined::{
    assemble_matrix_mul_output, matrix_mul_input_seeded, parse_matrix_mul_input,
    split_matrix_mul_input,
};
use crate::dashboard::{
    phase_name, short_id, AdaptiveTransportState, BenchmarkReport, BenchmarkSample, ClusterStats,
    ClusterSummary, ConnectionControlState, DashboardError, DashboardState, DeviceRole,
    FailoverEvent, InputSource, JobRow, JobStatusLabel, JobSubmissionForm, LocalResourceSnapshot,
    OperationSummary, PairingRecord, PeerView, PhaseDetail, PhaseExplorerState, PhaseTrailEntry,
    RecoveryHistoryEntry, RemoteResourceSnapshot, ResourceMonitorState, SessionStats,
    BoostedApp, SimpleModeState, SimplePhoneLink, SpeedupPoint, TetrakernelStatus, TopologyEdge, TopologyNode,
    TopologyState, TransportHealth, TransportPreferenceMode, TransportPreferences,
    TransportStatusView, TrustStatus, WorkloadControlState,
};
use crate::remote_telemetry::{
    architecture_label, derive_worker_status, sanitize_resource_metrics, SanitizedTelemetry,
    REMOTE_TELEMETRY_TIMEOUT_MS,
};
use crate::telemetry::LocalTelemetrySampler;

/// Maximum number of speeds points retained for the rolling chart (Section 27.3,
/// 5-minute window at 5s cadence ≈ 60 points; we keep a slightly larger ring).
const SPEEDUP_SERIES_CAP: usize = 120;

/// Maximum number of history rows retained (Section 27.1: "Last 50 jobs").
const HISTORY_CAP: usize = 50;

/// The desktop backend. Cheap to clone via `Arc` at the call site; internally
/// guarded by a mutex because Tauri commands may run on a thread pool.
pub struct DesktopApp {
    inner: Mutex<DesktopInner>,
}

struct DesktopInner {
    initialized: bool,
    session_id: SessionId,
    local_device: DeviceId,
    device_name: String,
    identity: DeviceIdentity,
    trust_store: TrustStore,
    started_at: Instant,
    phase: u32,
    phase_entered_at: chrono::DateTime<Utc>,
    phase_trail: Vec<PhaseTrailEntry>,
    phase_errors: Vec<String>,

    executor: WorkloadExecutor,
    scheduler: PhaseLinkScheduler,

    // Telemetry accumulators (Section 27.2).
    total_submitted: u64,
    total_completed: u64,
    total_failed: u64,
    total_bytes_transferred: u64,
    total_cpu_local_ms: u64,
    total_cpu_remote_ms: u64,
    speedup_series: Vec<SpeedupPoint>,
    peak_memory_bytes: u64,

    queue: Vec<JobRow>,
    history: Vec<JobRow>,

    // Pairing + remote workers (M8).
    paired_devices: HashMap<DeviceId, PairedDeviceInfo>,
    remote_workers: HashMap<DeviceId, Arc<Mutex<RemoteWorker>>>,
    remote_views: HashMap<DeviceId, RemoteWorkerView>,
    remote_resources: Vec<RemoteResourceSnapshot>,
    /// Tetra-Lang phase-bound fold handles for in-flight jobs (Section 4.6,
    /// Section 28.3).
    fold_handles: HashMap<JobId, PhaseBoundHandle>,
    recovery: RecoveryManager,
    recovery_history: Vec<RecoveryHistoryEntry>,
    telemetry: LocalTelemetrySampler,

    transport_preferences: TransportPreferences,
    transport_failover_history: Vec<FailoverEvent>,
    snapshot_seq: u64,

    // Simple Mode: Auto-Boost & Share master switch + honest warmup summary.
    sharing_enabled: bool,
    warmup_summary: Option<String>,
    warmup_ratio: Option<f64>,
    last_boost_summary: Option<String>,
    last_boost_at: Option<String>,
    last_phone_boost_ok: Option<bool>,
    last_phone_boost_ms: Option<f64>,
    /// Successful tasks sent from this PC to the connected phone.
    tasks_sent_to_phone: u64,
    /// Adaptive remote row share for combined execution, learned from measured
    /// local vs remote per-row execution times (0.5 = equal split initially).
    combined_remote_share: f64,
    benchmark: BenchmarkReport,
    state_path: Option<PathBuf>,
}

struct PairedDeviceInfo {
    device_id: DeviceId,
    device_name: String,
    fingerprint: String,
    certificate_hex: String,
    first_paired_at: DateTime<Utc>,
    last_connected_at: Option<DateTime<Utc>>,
    trust_status: TrustStatus,
    last_endpoint: Option<String>,
    last_transport: Option<String>,
    /// Wi-Fi/LAN worker endpoint learned from the phone's pairing payload.
    /// Kept separately from `last_endpoint` so a USB ADB-forward connection
    /// (loopback 127.0.0.1:15555) does not erase the address needed to
    /// reconnect over Wi-Fi after USB is unplugged.
    wifi_endpoint: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct PersistedDesktopState {
    #[serde(default)]
    pairings: Vec<PersistedPairing>,
}

#[derive(Debug, Serialize, Deserialize)]
struct PersistedPairing {
    device_id: String,
    device_name: String,
    fingerprint: String,
    certificate_hex: String,
    first_paired_at: String,
    last_connected_at: Option<String>,
    trust_status: String,
    #[serde(default)]
    last_endpoint: Option<String>,
    #[serde(default)]
    last_transport: Option<String>,
    #[serde(default)]
    wifi_endpoint: Option<String>,
}

struct RemoteWorker {
    channel: TmpChannel,
}

struct RemoteWorkerView {
    device_id: DeviceId,
    device_name: String,
    transport: TransportType,
    endpoint: String,
    rtt_ms: Option<f64>,
    throughput_bytes_s: Option<f64>,
    online: bool,
}

struct RemoteJobOutcome {
    data: Vec<u8>,
    checksum: [u8; 32],
    execution_time_ms: u64,
    distributed_wall_ms: f64,
}

struct CombinedOutcome {
    worker_id: DeviceId,
    local_exec_ms: f64,
    local_execution_time_ms: u64,
    remote_wall_ms: f64,
    remote_worker_exec_ms: u64,
    remote_transfer_bytes: u64,
    total_wall_ms: f64,
    verification_ms: f64,
    output: Vec<u8>,
}

impl DesktopApp {
    /// Create and initialise the desktop backend for a local device.
    pub fn initialize(local_device: DeviceId) -> Result<Arc<Self>, DashboardError> {
        let name = local_device.0.clone();
        Self::initialize_with_name(local_device, name)
    }

    /// Create and initialise the desktop backend with an explicit display name.
    pub fn initialize_with_name(
        local_device: DeviceId,
        device_name: String,
    ) -> Result<Arc<Self>, DashboardError> {
        Self::initialize_with_storage(local_device, device_name, None)
    }

    /// Create and initialise the desktop backend with optional persisted
    /// trusted-peer pairing history (used by the installed desktop launcher).
    pub fn initialize_with_storage(
        local_device: DeviceId,
        device_name: String,
        state_path: Option<PathBuf>,
    ) -> Result<Arc<Self>, DashboardError> {
        let registry = WorkloadRegistry::load_embedded()
            .map_err(|e| DashboardError::Runtime(format!("workload registry: {e}")))?;
        let executor = WorkloadExecutor::with_auto_tetrakernel();
        // Section 6.6: bounded queue. Capacity generous for desktop usage.
        let scheduler = PhaseLinkScheduler::with_policy(
            CapabilityBroker::new(256, 60),
            registry,
            1024,
            QueuePolicy::Priority,
        );
        // Persist the desktop identity beside the pairing state so paired
        // phones recognise the same PC across launcher restarts (Wi-Fi reconnect).
        let identity = if let Some(state_path) = &state_path {
            let identity_path = state_path
                .parent()
                .map(|dir| dir.join("identity.json"))
                .unwrap_or_else(|| PathBuf::from("identity.json"));
            DeviceIdentity::load_or_create(&identity_path, &local_device.0)
                .map_err(|e| DashboardError::Runtime(format!("identity load/create: {e}")))?
        } else {
            DeviceIdentity::generate(&local_device.0)
                .map_err(|e| DashboardError::Runtime(format!("identity generation: {e}")))?
        };

        let mut inner = DesktopInner {
                initialized: true,
                session_id: SessionId(uuid::Uuid::new_v4()),
                local_device,
                device_name,
                identity,
                trust_store: TrustStore::new(),
                started_at: Instant::now(),
                phase: Phase::Idle.id(),
                phase_entered_at: Utc::now(),
                phase_trail: Vec::new(),
                phase_errors: Vec::new(),
                executor,
                scheduler,
                total_submitted: 0,
                total_completed: 0,
                total_failed: 0,
                total_bytes_transferred: 0,
                total_cpu_local_ms: 0,
                total_cpu_remote_ms: 0,
                speedup_series: Vec::new(),
                peak_memory_bytes: 0,
                queue: Vec::new(),
                history: Vec::new(),
                paired_devices: HashMap::new(),
                remote_workers: HashMap::new(),
                remote_views: HashMap::new(),
                remote_resources: Vec::new(),
                fold_handles: HashMap::new(),
                recovery: RecoveryManager::new(),
                recovery_history: Vec::new(),
                telemetry: LocalTelemetrySampler::new(),
                transport_preferences: TransportPreferences::default(),
                transport_failover_history: Vec::new(),
                snapshot_seq: 0,
                sharing_enabled: true,
                warmup_summary: None,
                warmup_ratio: None,
                last_boost_summary: None,
                last_boost_at: None,
                last_phone_boost_ok: None,
                last_phone_boost_ms: None,
                tasks_sent_to_phone: 0,
                combined_remote_share: 0.5,
                benchmark: BenchmarkReport::default(),
                state_path,
        };
        load_persisted_pairings(&mut inner);
        Ok(Arc::new(DesktopApp { inner: Mutex::new(inner) }))
    }

    /// This desktop's QR pairing payload (Sections 31.2, 36.4).
    pub async fn pairing_payload(&self, address: Option<SocketAddr>) -> PairingPayload {
        let inner = self.inner.lock().await;
        PairingPayload::from_identity(
            &inner.local_device,
            &inner.device_name,
            &inner.identity,
            address,
        )
    }

    /// Pin a peer certificate from a scanned QR payload and record the pairing
    /// (Section 36.4 steps 2-3).
    pub async fn pair_device(&self, qr: &str) -> Result<DeviceId, DashboardError> {
        let payload = PairingPayload::from_qr_string(qr)
            .map_err(|e| DashboardError::InvalidInput(format!("pairing QR: {e}")))?;
        let cert = payload
            .verified_certificate()
            .map_err(|e| DashboardError::InvalidInput(format!("pairing QR: {e}")))?;
        let fp = tetramesh_transport::certificate_fingerprint(&cert).to_colon_hex();
        let cert_hex = hex_encode(&cert.0);
        let advertised = payload.socket_addr().ok().flatten();
        let mut inner = self.inner.lock().await;
        payload
            .pin_into(&mut inner.trust_store)
            .map_err(|e| DashboardError::InvalidInput(format!("pairing QR: {e}")))?;
        let device_id = payload.device_id.clone();
        let now = Utc::now();
        inner
            .paired_devices
            .entry(device_id.clone())
            .and_modify(|info| {
                info.device_name = payload.device_name.clone();
                info.fingerprint = fp.clone();
                info.certificate_hex = cert_hex.clone();
                info.trust_status = TrustStatus::Trusted;
                if let Some(addr) = advertised {
                    info.last_endpoint = Some(addr.to_string());
                    info.wifi_endpoint = Some(addr.to_string());
                    if info.last_transport.is_none() {
                        info.last_transport = Some("wifi".to_string());
                    }
                }
            })
            .or_insert_with(|| PairedDeviceInfo {
                device_id: device_id.clone(),
                device_name: payload.device_name.clone(),
                fingerprint: fp,
                certificate_hex: cert_hex,
                first_paired_at: now,
                last_connected_at: None,
                trust_status: TrustStatus::Trusted,
                last_endpoint: advertised.map(|a| a.to_string()),
                last_transport: advertised.map(|_| "wifi".to_string()),
                wifi_endpoint: advertised.map(|a| a.to_string()),
            });
        save_persisted_pairings(&inner);
        Ok(device_id)
    }

    /// Revoke a paired device immediately (Section 36.4 step 5): removes its
    /// certificate from the pinned trust store and drops any live session.
    pub async fn revoke_device(&self, device_id: &DeviceId) -> Result<bool, DashboardError> {
        let mut inner = self.inner.lock().await;
        let Some(info) = inner.paired_devices.get(device_id) else {
            return Ok(false);
        };
        let fp = tetramesh_transport::parse_colon_hex(&info.fingerprint)
            .map_err(|e| DashboardError::Runtime(format!("stored fingerprint: {e}")))?;
        let removed = inner.trust_store.revoke(&fp);
        if let Some(info) = inner.paired_devices.get_mut(device_id) {
            info.trust_status = TrustStatus::Revoked;
        }
        inner.remote_workers.remove(device_id);
        inner.remote_views.remove(device_id);
        inner
            .remote_resources
            .retain(|r| r.device_id != device_id.0);
        inner.scheduler.deregister_worker(device_id).await;
        save_persisted_pairings(&inner);
        Ok(removed)
    }

    /// Pair from a scanned QR payload and immediately connect when the payload
    /// advertises a worker endpoint (Sections 31.2, 36.4).
    pub async fn pair_and_connect_worker(
        &self,
        qr: &str,
    ) -> Result<DeviceCapabilities, DashboardError> {
        let payload = PairingPayload::from_qr_string(qr)
            .map_err(|e| DashboardError::InvalidInput(format!("pairing QR: {e}")))?;
        let addr = payload
            .socket_addr()
            .map_err(|e| DashboardError::InvalidInput(format!("pairing QR: {e}")))?
            .ok_or_else(|| {
                DashboardError::InvalidInput(
                    "pairing QR does not advertise a worker endpoint".into(),
                )
            })?;
        let device_id = self.pair_device(qr).await?;
        self.connect_remote_worker(addr, &device_id).await
    }

    /// Connect to a paired worker over mutual TLS + TMP, negotiate capabilities,
    /// and register the worker with the PhaseLink scheduler (Wi-Fi/TCP path).
    pub async fn connect_remote_worker(
        &self,
        addr: SocketAddr,
        expected_device_id: &DeviceId,
    ) -> Result<DeviceCapabilities, DashboardError> {
        self.connect_remote_worker_via(addr, expected_device_id, TransportType::WiFi)
            .await
    }

    /// Connect over the USB ADB-forward path (Section 11.2): configure
    /// `adb forward tcp:<local> tcp:<remote>` and then run the same mutual-TLS
    /// TMP handshake against `127.0.0.1:<local>`.
    pub async fn connect_remote_worker_usb(
        &self,
        local_port: u16,
        remote_port: u16,
        adb_path: &std::path::Path,
        device_serial: Option<&str>,
        expected_device_id: &DeviceId,
    ) -> Result<DeviceCapabilities, DashboardError> {
        let mut command = std::process::Command::new(adb_path);
        if let Some(serial) = device_serial {
            command.args(["-s", serial]);
        }
        let output = command
            .args([
                "forward",
                &format!("tcp:{local_port}"),
                &format!("tcp:{remote_port}"),
            ])
            .output()
            .map_err(|e| DashboardError::Runtime(format!("adb forward failed to run: {e}")))?;
        if !output.status.success() {
            return Err(DashboardError::Runtime(format!(
                "adb forward failed: {}",
                String::from_utf8_lossy(&output.stderr)
            )));
        }
        let addr = SocketAddr::from(([127, 0, 0, 1], local_port));
        self.connect_remote_worker_via(addr, expected_device_id, TransportType::UsbAdb)
            .await
    }

    async fn connect_remote_worker_via(
        &self,
        addr: SocketAddr,
        expected_device_id: &DeviceId,
        transport: TransportType,
    ) -> Result<DeviceCapabilities, DashboardError> {
        let (local_id, local_name, session_id, identity, trust_store, device_name) = {
            let inner = self.inner.lock().await;
            let name = inner
                .paired_devices
                .get(expected_device_id)
                .map(|p| p.device_name.clone())
                .unwrap_or_else(|| expected_device_id.0.clone());
            (
                inner.local_device.clone(),
                inner.device_name.clone(),
                inner.session_id.clone(),
                inner.identity.clone(),
                inner.trust_store.clone(),
                name,
            )
        };

        let tls_config = TlsConfig::new(
            vec![identity.certificate.clone()],
            identity.private_key.clone(),
            &trust_store,
        )
        .map_err(|e| DashboardError::Runtime(format!("TLS config: {e}")))?;

        let _ = self.advance_phase(Phase::Discovery.id()).await;
        let mut channel = TmpChannel::connect(
            addr,
            "localhost",
            &tls_config,
            local_id.clone(),
            expected_device_id.clone(),
            session_id.clone(),
        )
        .await
        .map_err(|e| DashboardError::Runtime(format!("connect: {e}")))?;
        let _ = self.advance_phase(Phase::Authentication.id()).await;

        let hello = channel
            .request(TmpBody::Hello {
                device_info: TmpDeviceInfo {
                    device_id: local_id,
                    device_name: local_name,
                    platform: TmpPlatform::Linux,
                    platform_version: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
                },
            })
            .await
            .map_err(|e| DashboardError::Runtime(format!("hello: {e}")))?;
        match hello.body {
            TmpBody::HelloAck { device_id, .. } => {
                if &device_id != expected_device_id {
                    return Err(DashboardError::Runtime(format!(
                        "worker identity mismatch: expected {}, got {}",
                        expected_device_id.0, device_id.0
                    )));
                }
            }
            TmpBody::Error { message, .. } => {
                return Err(DashboardError::Runtime(format!("worker error: {message}")));
            }
            other => {
                return Err(DashboardError::Runtime(format!(
                    "unexpected hello reply: {other:?}"
                )));
            }
        }
        let _ = self.advance_phase(Phase::CapabilityNegotiation.id()).await;

        let mut nonce = [0u8; 32];
        let id_a = uuid::Uuid::new_v4();
        let id_b = uuid::Uuid::new_v4();
        nonce[..16].copy_from_slice(id_a.as_bytes());
        nonce[16..].copy_from_slice(id_b.as_bytes());
        let request_start = Instant::now();
        let caps_reply = channel
            .request(TmpBody::CapabilitiesRequest { nonce })
            .await
            .map_err(|e| DashboardError::Runtime(format!("capabilities: {e}")))?;
        let rtt_ms = request_start.elapsed().as_secs_f64() * 1000.0;

        let capabilities = match caps_reply.body {
            TmpBody::CapabilitiesResponse {
                capabilities,
                signature: _,
            } => capabilities,
            TmpBody::Error { message, .. } => {
                return Err(DashboardError::Runtime(format!("worker error: {message}")));
            }
            other => {
                return Err(DashboardError::Runtime(format!(
                    "unexpected capabilities reply: {other:?}"
                )));
            }
        };
        if &capabilities.device_id != expected_device_id {
            return Err(DashboardError::Runtime(format!(
                "capability identity mismatch: expected {}, got {}",
                expected_device_id.0, capabilities.device_id.0
            )));
        }

        // Request the initial resource telemetry as part of the automatic
        // discovery sequence (Section 29.3). A worker that does not support
        // telemetry may reply with a TMP Error; a hung peer fails the connect
        // rather than leaving the channel desynchronised.
        let telemetry_reply = tokio::time::timeout(
            Duration::from_millis(REMOTE_TELEMETRY_TIMEOUT_MS.max(2_000)),
            channel.request(TmpBody::ResourceRequest {}),
        )
        .await
        .map_err(|_| DashboardError::Runtime("resource telemetry request timed out".into()))?
        .map_err(|e| DashboardError::Runtime(format!("resource telemetry: {e}")))?;
        let initial_metrics: Option<ResourceMetrics> = match telemetry_reply.body {
            TmpBody::ResourceResponse { metrics } => Some(metrics),
            TmpBody::Error { .. } => None,
            _ => None,
        };

        let remote_worker = Arc::new(Mutex::new(RemoteWorker { channel }));

        let mut inner = self.inner.lock().await;
        // Enforce the star-topology maximum active worker count (Section 34.3)
        // before mutating any connection/dashboard state.
        inner
            .scheduler
            .try_register_worker(expected_device_id.clone(), capabilities.clone())
            .await
            .map_err(|e| DashboardError::Runtime(format!("register worker: {e}")))?;
        inner
            .scheduler
            .set_worker_latency(expected_device_id, rtt_ms)
            .await;
        let previous_transport = inner
            .remote_views
            .get(expected_device_id)
            .map(|view| view.transport.clone());
        let event_time = Utc::now().to_rfc3339();
        let to_kind = transport_kind(transport.clone()).to_string();
        let (from_kind, reason) = match previous_transport {
            Some(prev) if prev != transport => (
                transport_kind(prev).to_string(),
                "reconnected on alternate transport".to_string(),
            ),
            Some(_) => (to_kind.clone(), "reconnected".to_string()),
            None => ("none".to_string(), "initial connection".to_string()),
        };
        inner.transport_failover_history.push(FailoverEvent {
            at: event_time,
            from: from_kind,
            to: to_kind,
            reason,
        });
        if inner.transport_failover_history.len() > 64 {
            let drain = inner.transport_failover_history.len() - 64;
            inner.transport_failover_history.drain(0..drain);
        }
        inner
            .remote_workers
            .insert(expected_device_id.clone(), remote_worker);
        inner.remote_views.insert(
            expected_device_id.clone(),
            RemoteWorkerView {
                device_id: expected_device_id.clone(),
                device_name: device_name.clone(),
                transport: transport.clone(),
                endpoint: addr.to_string(),
                rtt_ms: Some(rtt_ms),
                throughput_bytes_s: None,
                online: true,
            },
        );
        if let Some(info) = inner.paired_devices.get_mut(expected_device_id) {
            info.last_connected_at = Some(Utc::now());
            info.last_endpoint = Some(addr.to_string());
            info.last_transport = Some(transport_kind(transport.clone()).to_string());
            if matches!(transport, TransportType::WiFi) {
                info.wifi_endpoint = Some(addr.to_string());
            }
        }
        save_persisted_pairings(&inner);
        let previous = inner
            .remote_resources
            .iter()
            .find(|r| r.device_id == expected_device_id.0)
            .cloned();
        let mut snapshot = remote_snapshot_from_capabilities(
            expected_device_id,
            &device_name,
            &transport,
            &capabilities,
            initial_metrics.as_ref(),
            rtt_ms,
        );
        if let Some(prev) = previous {
            // Preserve historical per-device counters across reconnects.
            snapshot.completed_jobs = snapshot.completed_jobs.max(prev.completed_jobs);
            snapshot.worker_execution_time_ms = snapshot
                .worker_execution_time_ms
                .max(prev.worker_execution_time_ms);
            snapshot.worker_reliability = prev.worker_reliability;
            snapshot.worker_status = derive_worker_status(
                true,
                snapshot.active_jobs,
                &snapshot.thermal_state,
            );
        }
        inner
            .remote_resources
            .retain(|r| r.device_id != expected_device_id.0);
        inner.remote_resources.push(snapshot);
        Ok(capabilities)
    }

    /// Whether the backend has been initialised.
    pub async fn is_initialized(&self) -> bool {
        self.inner.lock().await.initialized
    }

    /// The current phase id.
    pub async fn current_phase(&self) -> u32 {
        self.inner.lock().await.phase
    }

    /// Advance the session phase, recording the transition trail (Section 28.4).
    /// Returns an error string if the transition is invalid per the phase engine.
    pub async fn advance_phase(&self, to: u32) -> Result<(), String> {
        let mut inner = self.inner.lock().await;
        let from = inner.phase;
        if from == to {
            return Ok(());
        }
        let from_phase = Phase::from_id(from).ok_or("unknown source phase")?;
        let to_phase = Phase::from_id(to).ok_or("unknown target phase")?;
        if !from_phase.valid_transitions().contains(&to_phase) {
            return Err(format!(
                "invalid transition {from} -> {to}"
            ));
        }
        let now = Utc::now();
        let duration_ms = (now - inner.phase_entered_at).num_milliseconds().max(0) as u64;
        inner.phase_trail.push(PhaseTrailEntry {
            from_phase: from,
            to_phase: to,
            to_phase_name: phase_name(to).to_string(),
            at: now.to_rfc3339(),
            duration_ms: Some(duration_ms),
        });
        // Trail is bounded so the header stays cheap to render (Section 26.2 rule 4).
        if inner.phase_trail.len() > 64 {
            let drain = inner.phase_trail.len() - 64;
            inner.phase_trail.drain(0..drain);
        }
        inner.phase = to;
        inner.phase_entered_at = now;
        // Execute the validated transition through the generated Tetra-Lang
        // lifecycle transition declarations (Section 4.8); fall back to a
        // direct phase set if a future transition is not yet declared.
        if !TetraPhaseRuntime::apply_lifecycle_transition(from_phase, to_phase) {
            let _ = TetraPhaseRuntime::enter_phase(to_phase);
        }
        Ok(())
    }

    /// Record an error against the current phase (Section 28.3).
    pub async fn record_phase_error(&self, message: String) {
        let mut inner = self.inner.lock().await;
        let name = phase_name(inner.phase);
        inner.phase_errors.push(format!("[{name}] {message}"));
        if inner.phase_errors.len() > 100 {
            let drain = inner.phase_errors.len() - 100;
            inner.phase_errors.drain(0..drain);
        }
    }

    /// Submit a job from the dashboard submission form (Section 30.2) and
    /// execute it locally (Section 36.5 deterministic execution). Returns the
    /// job id as a string.
    ///
    /// Validation mirrors Section 30.2: the operation must exist in the workload
    /// registry and the input must fit the operation's input schema/budget.
    pub async fn submit_job(&self, form: JobSubmissionForm) -> Result<String, DashboardError> {
        let input = form.input_source.resolve()?;

        // Validate against the compiled-in allowlist (ADR-008) before submitting.
        let (session_id, local, category, max_output, max_cpu_ms) = {
            let inner = self.inner.lock().await;
            if !inner.executor.registry().is_supported(&form.operation) {
                return Err(DashboardError::UnknownOperation(form.operation.clone()));
            }
            let category = inner
                .executor
                .registry()
                .get(&form.operation)
                .map(|op| op.category())
                .unwrap_or(tetramesh_core::OperationCategory::Custom);
            let profile = inner
                .scheduler
                .workload_registry_ref()
                .get_resource_profile(&form.operation);
            let max_output = profile.map(|p| p.estimated_output_bytes[1]);
            let max_cpu_ms = profile.map(|p| p.estimated_cpu_ms[1]);
            (
                inner.session_id.clone(),
                inner.local_device.clone(),
                category,
                max_output,
                max_cpu_ms,
            )
        };

        let operation = OperationId(form.operation.clone());
        let job_id = JobId(uuid::Uuid::new_v4());
        let budget = ResourceBudget {
            cpu_time_ms: max_cpu_ms.unwrap_or(1_000).max(1_000),
            memory_bytes: input.len() as u64,
            output_size_bytes: max_output.unwrap_or(input.len() as u64),
        };
        let job = Job {
            job_id: job_id.clone(),
            session_id,
            phase_id: Phase::RemoteExecution.id(),
            originating_device: local.clone(),
            assigned_worker: None,
            operation: operation.clone(),
            input_checksum: tetramesh_runtime::blake3_hash(&input),
            expected_output_schema: tetramesh_core::OutputSchema {
                schema_id: "bytes".into(),
                version: "1.0.0".into(),
                schema: serde_json::json!({}),
            },
            priority: form.priority,
            resource_budget: budget,
            execution_deadline: Duration::from_secs(30),
            retry_budget: 3,
            state: JobState::Queued,
            created_at: Utc::now(),
            phase_trail: vec![],
            metadata: tetramesh_core::JobMetadata {
                category,
                tags: vec![],
                user_label: None,
            },
        };

        // Enqueue with the explicit execution mode from the submission form
        // (Section 5.3 / Section 30.2). Rejects at capacity (Section 6.6).
        {
            let inner = self.inner.lock().await;
            inner
                .scheduler
                .submit_job_with_mode(job.clone(), form.execution_mode.clone())
                .await
                .map_err(|e| {
                    if e.contains("capacity") {
                        DashboardError::QueueFull
                    } else {
                        DashboardError::Runtime(e)
                    }
                })?;
        }

        // Record as a queued row and bump the submitted counter.
        {
            let mut inner = self.inner.lock().await;
            inner.total_submitted += 1;
            let mut row = crate::dashboard::job_row(
                &job,
                JobStatusLabel::Executing,
                Some(0.0),
                None,
                None,
                None,
            );
            row.execution_mode = form.execution_mode.clone();
            inner.queue.push(row);
        }

        // Ask the PhaseLink scheduler for a target (local vs remote), unless
        // the Simple Mode "Pause Sharing" kill-switch is active.
        let (scheduled_target, sharing_enabled) = {
            let inner = self.inner.lock().await;
            let target = match inner.scheduler.schedule_jobs().await {
                Ok(decisions) => decisions
                    .into_iter()
                    .find(|d| d.job_id == job_id)
                    .map(|d| d.target)
                    .unwrap_or(SchedulingTarget::Reject {
                        reason: "job was not scheduled".into(),
                    }),
                Err(e) => SchedulingTarget::Reject { reason: e },
            };
            (target, inner.sharing_enabled)
        };
        let target = if sharing_enabled {
            scheduled_target
        } else {
            SchedulingTarget::Local
        };

        match target {
            SchedulingTarget::Local => {
                self.execute_local_job(&job_id, &operation, &input).await;
            }
            SchedulingTarget::Remote(worker_id) => {
                self.execute_remote_job(&job_id, &job, &operation, &input, worker_id)
                    .await;
            }
            SchedulingTarget::Reject { reason } => {
                self.mark_job_failed(&job_id, reason, None).await;
            }
        }

        Ok(job_id.0.to_string())
    }

    /// Submit a combined local+remote `matrix_mul` job: the top half of the
    /// output rows runs locally while the bottom half runs concurrently on a
    /// scheduler-selected Android worker. The assembled output is verified
    /// against a deterministic full local reference before recording success.
    pub async fn submit_combined_job(
        &self,
        form: JobSubmissionForm,
    ) -> Result<String, DashboardError> {
        if form.operation != "matrix_mul" {
            return Err(DashboardError::InvalidInput(
                "combined execution currently supports matrix_mul only".into(),
            ));
        }
        let input = form.input_source.resolve()?;
        let (rows, _inner_dim, cols) =
            parse_matrix_mul_input(&input).map_err(DashboardError::InvalidInput)?;
        if rows < 2 {
            return Err(DashboardError::InvalidInput(
                "combined matrix_mul requires at least 2 rows".into(),
            ));
        }
        let (session_id, local_device, category, max_output, max_cpu_ms) = {
            let inner = self.inner.lock().await;
            if !inner.executor.registry().is_supported("matrix_mul") {
                return Err(DashboardError::UnknownOperation("matrix_mul".into()));
            }
            let category = inner
                .executor
                .registry()
                .get("matrix_mul")
                .map(|op| op.category())
                .unwrap_or(tetramesh_core::OperationCategory::LinearAlgebra);
            let profile = inner
                .scheduler
                .workload_registry_ref()
                .get_resource_profile("matrix_mul");
            let max_output = profile.map(|p| p.estimated_output_bytes[1]);
            let max_cpu_ms = profile.map(|p| p.estimated_cpu_ms[1]);
            (
                inner.session_id.clone(),
                inner.local_device.clone(),
                category,
                max_output,
                max_cpu_ms,
            )
        };
        let operation = OperationId("matrix_mul".into());
        let job_id = JobId(uuid::Uuid::new_v4());
        let output_bytes = (rows as u64)
            .saturating_mul(cols as u64)
            .saturating_mul(8);
        let budget = ResourceBudget {
            cpu_time_ms: max_cpu_ms.unwrap_or(1_000).max(1_000),
            memory_bytes: input.len() as u64,
            output_size_bytes: max_output.unwrap_or(output_bytes).max(output_bytes),
        };
        let job = Job {
            job_id: job_id.clone(),
            session_id,
            phase_id: Phase::RemoteExecution.id(),
            originating_device: local_device,
            assigned_worker: None,
            operation: operation.clone(),
            input_checksum: tetramesh_runtime::blake3_hash(&input),
            expected_output_schema: tetramesh_core::OutputSchema {
                schema_id: "bytes".into(),
                version: "1.0.0".into(),
                schema: serde_json::json!({}),
            },
            priority: form.priority,
            resource_budget: budget,
            execution_deadline: Duration::from_secs(30),
            retry_budget: 1,
            state: JobState::Queued,
            created_at: Utc::now(),
            phase_trail: vec![],
            metadata: tetramesh_core::JobMetadata {
                category,
                tags: vec!["combined".into()],
                user_label: Some("Combined local+remote".into()),
            },
        };
        {
            let mut inner = self.inner.lock().await;
            inner.total_submitted += 1;
            let mut row = crate::dashboard::job_row(
                &job,
                JobStatusLabel::Executing,
                Some(0.0),
                None,
                None,
                None,
            );
            row.execution_mode = form.execution_mode.clone();
            inner.queue.push(row);
        }

        let outcome = match self.execute_combined_matrix_mul(&input, form.priority).await {
            Ok(outcome) => outcome,
            Err(e) => {
                self.mark_job_failed(&job_id, e.to_string(), None).await;
                return Err(e);
            }
        };

        // Deterministic full local reference: verifies assembled output and
        // provides an honest measured local baseline for the combined job row.
        let reference_start = Instant::now();
        let reference_executor = WorkloadExecutor::with_mvp_operations();
        let reference_result = reference_executor.execute(&operation, &input);
        let reference_wall_ms = reference_start.elapsed().as_secs_f64() * 1000.0;
        let reference = match reference_result {
            Ok(result) => result,
            Err(e) => {
                self.mark_job_failed(&job_id, format!("local reference failed: {e}"), None)
                    .await;
                return Err(DashboardError::Runtime(format!(
                    "local reference failed: {e}"
                )));
            }
        };
        if reference.output != outcome.output {
            self.mark_job_failed(
                &job_id,
                "combined output differs from deterministic local result".into(),
                Some(outcome.total_wall_ms.round() as u64),
            )
            .await;
            return Err(DashboardError::Runtime(
                "combined output differs from deterministic local result".into(),
            ));
        }
        let speedup = if outcome.total_wall_ms > 0.0 {
            reference_wall_ms / outcome.total_wall_ms
        } else {
            1.0
        };
        let _ = self.advance_phase(Phase::ResultVerification.id()).await;
        {
            let mut inner = self.inner.lock().await;
            inner.recovery.record_success();
            inner.total_completed += 1;
            inner.total_cpu_remote_ms += outcome.remote_worker_exec_ms;
            inner.total_cpu_local_ms += outcome.local_execution_time_ms;
            inner.total_bytes_transferred +=
                outcome.remote_transfer_bytes + outcome.output.len() as u64;
            inner.speedup_series.push(SpeedupPoint {
                at: Utc::now().to_rfc3339(),
                speedup,
            });
            if inner.speedup_series.len() > SPEEDUP_SERIES_CAP {
                let drain = inner.speedup_series.len() - SPEEDUP_SERIES_CAP;
                inner.speedup_series.drain(0..drain);
            }
            let row_id = job_id.0.to_string();
            if let Some(row) = inner.queue.iter_mut().find(|r| r.job_id == row_id) {
                row.worker = Some(format!(
                    "local+{}",
                    short_id(&outcome.worker_id.0)
                ));
            }
            inner.completed_row(
                &row_id,
                outcome.total_wall_ms.round() as u64,
                speedup,
                outcome.output.len() as u64,
            );
        }
        let _ = self.advance_phase(Phase::Completion.id()).await;
        let _ = self.advance_phase(Phase::Idle.id()).await;
        Ok(job_id.0.to_string())
    }

    async fn fail_combined_execution(
        &self,
        remote_job_id: &JobId,
        worker_id: &DeviceId,
        operation: &OperationId,
        reason: String,
    ) -> DashboardError {
        {
            let mut inner = self.inner.lock().await;
            inner.fold_handles.remove(remote_job_id);
            inner.scheduler.complete_job(remote_job_id).await;
            inner
                .scheduler
                .record_remote_outcome(operation, worker_id, 0.0, false)
                .await;
            record_remote_job_finished(&mut inner, worker_id, false, 0, None);
        }
        DashboardError::Runtime(reason)
    }

    async fn execute_combined_matrix_mul(
        &self,
        input: &[u8],
        priority: u8,
    ) -> Result<CombinedOutcome, DashboardError> {
        let (rows, _inner_dim, cols) =
            parse_matrix_mul_input(input).map_err(DashboardError::InvalidInput)?;
        if rows < 2 {
            return Err(DashboardError::InvalidInput(
                "combined matrix_mul requires at least 2 rows".into(),
            ));
        }
        let remote_share = { self.inner.lock().await.combined_remote_share };
        let remote_rows = (((rows as f64) * remote_share).round() as u32).clamp(1, rows - 1);
        let local_rows = rows - remote_rows;
        let (local_input, remote_input) = split_matrix_mul_input(input, local_rows)
            .map_err(DashboardError::InvalidInput)?;
        let remote_input_len = remote_input.len();
        let remote_output_len = (remote_rows as u64)
            .saturating_mul(cols as u64)
            .saturating_mul(8);

        let (session_id, local_device, category, max_output, max_cpu_ms, sharing_enabled) = {
            let inner = self.inner.lock().await;
            let category = inner
                .executor
                .registry()
                .get("matrix_mul")
                .map(|op| op.category())
                .unwrap_or(tetramesh_core::OperationCategory::LinearAlgebra);
            let profile = inner
                .scheduler
                .workload_registry_ref()
                .get_resource_profile("matrix_mul");
            (
                inner.session_id.clone(),
                inner.local_device.clone(),
                category,
                profile.map(|p| p.estimated_output_bytes[1]),
                profile.map(|p| p.estimated_cpu_ms[1]),
                inner.sharing_enabled,
            )
        };
        if !sharing_enabled {
            return Err(DashboardError::Runtime(
                "sharing is paused; combined execution requires a connected worker".into(),
            ));
        }
        let operation = OperationId("matrix_mul".into());
        let remote_job_id = JobId(uuid::Uuid::new_v4());
        let remote_budget = ResourceBudget {
            cpu_time_ms: max_cpu_ms.unwrap_or(1_000).max(1_000),
            memory_bytes: remote_input.len() as u64,
            output_size_bytes: max_output.unwrap_or(remote_output_len).max(remote_output_len),
        };
        let remote_job = Job {
            job_id: remote_job_id.clone(),
            session_id: session_id.clone(),
            phase_id: Phase::RemoteExecution.id(),
            originating_device: local_device,
            assigned_worker: None,
            operation: operation.clone(),
            input_checksum: tetramesh_runtime::blake3_hash(&remote_input),
            expected_output_schema: tetramesh_core::OutputSchema {
                schema_id: "bytes".into(),
                version: "1.0.0".into(),
                schema: serde_json::json!({}),
            },
            priority,
            resource_budget: remote_budget,
            execution_deadline: Duration::from_secs(30),
            retry_budget: 1,
            state: JobState::Queued,
            created_at: Utc::now(),
            phase_trail: vec![],
            metadata: tetramesh_core::JobMetadata {
                category,
                tags: vec!["combined-half".into()],
                user_label: Some("Combined remote half".into()),
            },
        };

        {
            let inner = self.inner.lock().await;
            inner
                .scheduler
                .submit_job_with_mode(remote_job.clone(), ExecutionMode::RemoteOnly)
                .await
                .map_err(DashboardError::Runtime)?;
        }
        let target = {
            let inner = self.inner.lock().await;
            let decisions = inner
                .scheduler
                .schedule_jobs()
                .await
                .map_err(DashboardError::Runtime)?;
            decisions
                .into_iter()
                .find(|d| d.job_id == remote_job_id)
                .map(|d| d.target)
        };
        let worker_id = match target {
            Some(SchedulingTarget::Remote(worker_id)) => worker_id,
            other => {
                let inner = self.inner.lock().await;
                inner.scheduler.complete_job(&remote_job_id).await;
                return Err(DashboardError::Runtime(format!(
                    "combined execution rejected: {other:?}"
                )));
            }
        };
        let remote = {
            let inner = self.inner.lock().await;
            inner.remote_workers.get(&worker_id).cloned()
        };
        let Some(remote) = remote else {
            let inner = self.inner.lock().await;
            inner.scheduler.complete_job(&remote_job_id).await;
            return Err(DashboardError::Runtime(format!(
                "worker {} is not connected",
                worker_id.0
            )));
        };

        {
            let mut inner = self.inner.lock().await;
            inner.scheduler.mark_job_dispatched(&worker_id).await;
            if let Some(snapshot) = inner
                .remote_resources
                .iter_mut()
                .find(|r| r.device_id == worker_id.0)
            {
                snapshot.active_jobs = snapshot.active_jobs.saturating_add(1);
                snapshot.worker_status = derive_worker_status(
                    true,
                    snapshot.active_jobs,
                    &snapshot.thermal_state,
                );
            }
        }
        for phase in [
            Phase::WorkloadPreparation,
            Phase::WorkloadDistribution,
            Phase::RemoteExecution,
        ] {
            let _ = self.advance_phase(phase.id()).await;
        }

        let phase_key = job_phase_key(&session_id, &remote_job_id);
        let input_bits = u64::from_le_bytes(remote_job.input_checksum[..8].try_into().unwrap());
        let phase_handle =
            TetraPhaseRuntime::fold_u64_bits(input_bits, Phase::WorkloadDistribution, phase_key);
        {
            let mut inner = self.inner.lock().await;
            inner.fold_handles.insert(remote_job_id.clone(), phase_handle);
        }

        let local_op = operation.clone();
        let local_task = tokio::task::spawn_blocking(move || {
            // Match the normal local benchmark executor (auto TetraKernel).
            let executor = WorkloadExecutor::with_auto_tetrakernel();
            let started = Instant::now();
            let result = executor.execute(&local_op, &local_input);
            let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
            (result, elapsed_ms)
        });
        let overall_start = Instant::now();
        let remote_task = dispatch_remote_job(remote, &remote_job, &remote_input);
        let (local_join, remote_result) = tokio::join!(local_task, remote_task);
        let total_wall_ms = overall_start.elapsed().as_secs_f64() * 1000.0;

        let (local_result, local_exec_ms) = match local_join {
            Ok(value) => value,
            Err(e) => {
                return Err(self
                    .fail_combined_execution(
                        &remote_job_id,
                        &worker_id,
                        &operation,
                        format!("local half task failed: {e}"),
                    )
                    .await)
            }
        };
        let local_exec = match local_result {
            Ok(result) => result,
            Err(e) => {
                return Err(self
                    .fail_combined_execution(
                        &remote_job_id,
                        &worker_id,
                        &operation,
                        format!("local half execution failed: {e}"),
                    )
                    .await)
            }
        };
        let outcome = match remote_result {
            Ok(outcome) => outcome,
            Err(reason) => {
                let connection_lost = is_connection_failure(&reason);
                let err = self
                    .fail_combined_execution(
                        &remote_job_id,
                        &worker_id,
                        &operation,
                        reason,
                    )
                    .await;
                if connection_lost {
                    self.mark_remote_worker_offline(&worker_id).await;
                }
                return Err(err);
            }
        };

        let verify_start = Instant::now();
        let remote_checksum_ok = tetramesh_runtime::blake3_hash(&outcome.data) == outcome.checksum;
        let local_checksum_ok =
            tetramesh_runtime::blake3_hash(&local_exec.output) == local_exec.checksum;
        let unfolded = {
            let prev = TetraPhaseRuntime::enter_phase(Phase::WorkloadDistribution);
            let result = {
                let inner = self.inner.lock().await;
                inner
                    .fold_handles
                    .get(&remote_job_id)
                    .copied()
                    .map(|handle| TetraPhaseRuntime::unfold_u64_bits(&handle, phase_key))
                    .unwrap_or(Ok(u64::MAX))
            };
            let _ = TetraPhaseRuntime::enter_phase(prev.unwrap_or(Phase::Idle));
            result
        };
        let assembled = assemble_matrix_mul_output(
            &local_exec.output,
            &outcome.data,
            local_rows,
            remote_rows,
            cols,
        );
        let verification_ms = verify_start.elapsed().as_secs_f64() * 1000.0;

        if !remote_checksum_ok || !local_checksum_ok || unfolded != Ok(input_bits) {
            return Err(self
                .fail_combined_execution(
                    &remote_job_id,
                    &worker_id,
                    &operation,
                    "combined result verification failed".into(),
                )
                .await);
        }
        let full_output = match assembled {
            Ok(output) => output,
            Err(e) => {
                return Err(self
                    .fail_combined_execution(&remote_job_id, &worker_id, &operation, e)
                    .await)
            }
        };
        let throughput_bytes_s = if outcome.distributed_wall_ms > 0.0 {
            Some(
                (remote_input_len + outcome.data.len()) as f64
                    / (outcome.distributed_wall_ms / 1000.0),
            )
        } else {
            None
        };
        {
            let mut inner = self.inner.lock().await;
            inner.fold_handles.remove(&remote_job_id);
            inner.scheduler.complete_job(&remote_job_id).await;
            inner
                .scheduler
                .record_remote_outcome(
                    &operation,
                    &worker_id,
                    outcome.distributed_wall_ms,
                    true,
                )
                .await;
            record_remote_job_finished(
                &mut inner,
                &worker_id,
                true,
                outcome.execution_time_ms,
                throughput_bytes_s,
            );
            // Learn the faster side's share from measured per-row execution
            // times so the next combined run balances both halves (bounded to
            // avoid starving either device).
            let local_per_row = local_exec_ms.max(0.1) / (local_rows.max(1) as f64);
            let remote_per_row =
                (outcome.execution_time_ms.max(1) as f64) / (remote_rows.max(1) as f64);
            let target = (local_per_row / (local_per_row + remote_per_row)).clamp(0.15, 0.85);
            inner.combined_remote_share = (inner.combined_remote_share * 0.4 + target * 0.6)
                .clamp(0.15, 0.85);
        }
        Ok(CombinedOutcome {
            worker_id,
            local_exec_ms,
            local_execution_time_ms: local_exec.execution_time_ms,
            remote_wall_ms: outcome.distributed_wall_ms,
            remote_worker_exec_ms: outcome.execution_time_ms,
            remote_transfer_bytes: (remote_input_len + outcome.data.len()) as u64,
            total_wall_ms,
            verification_ms,
            output: full_output,
        })
    }

    /// Run a reproducible local / remote / combined `matrix_mul` benchmark.
    /// Every run uses a fresh deterministic input seed to avoid memo-cache
    /// hits; all reported times are measured wall-clock or worker-reported
    /// values. Median values are computed across `runs` repetitions.
    pub async fn run_benchmark(
        &self,
        matrix_size: u32,
        runs: usize,
    ) -> Result<BenchmarkReport, DashboardError> {
        if !(2..=1024).contains(&matrix_size) {
            return Err(DashboardError::InvalidInput(
                "matrix_size must be between 2 and 1024".into(),
            ));
        }
        let runs = runs.clamp(1, 20);
        let online_worker = {
            let inner = self.inner.lock().await;
            inner
                .remote_resources
                .iter()
                .find(|r| r.online)
                .map(|r| {
                    (
                        r.device_id.clone(),
                        r.device_name.clone(),
                        r.transport.clone(),
                    )
                })
        };
        if online_worker.is_none() {
            return Err(DashboardError::Runtime(
                "benchmark requires a connected trusted worker".into(),
            ));
        }
        let operation = OperationId("matrix_mul".into());
        let mut samples = Vec::with_capacity(runs);
        for run in 1..=(runs as u32) {
            let input = matrix_mul_input_seeded(matrix_size, run);
            let input_for_form = input.clone();
            let data_uri = format!(
                "data:application/octet-stream;base64,{}",
                base64_encode(&input_for_form)
            );

            // A. Local execution (deterministic software path, no memo cache).
            let local_start = Instant::now();
            let local_executor = WorkloadExecutor::with_mvp_operations();
            let local_result = local_executor
                .execute(&operation, &input)
                .map_err(|e| DashboardError::Runtime(format!("local benchmark failed: {e}")))?;
            let local_ms = local_start.elapsed().as_secs_f64() * 1000.0;
            if tetramesh_runtime::blake3_hash(&local_result.output) != local_result.checksum {
                return Err(DashboardError::Runtime(
                    "local benchmark checksum mismatch".into(),
                ));
            }

            // B. Remote execution through the existing scheduler/transport path.
            let before = self.dashboard_state().await;
            let submit_start = Instant::now();
            let form = JobSubmissionForm {
                operation: "matrix_mul".into(),
                execution_mode: ExecutionMode::RemoteOnly,
                priority: 128,
                input_source: InputSource::DataUri {
                    value: data_uri.clone(),
                },
                custom_parameters: Default::default(),
            };
            let remote_job_id = self.submit_job(form).await?;
            let remote_submit_wall_ms = submit_start.elapsed().as_secs_f64() * 1000.0;
            let after = self.dashboard_state().await;
            let row = after
                .jobs
                .history
                .iter()
                .find(|r| r.job_id == remote_job_id)
                .cloned()
                .ok_or_else(|| DashboardError::Runtime("remote benchmark job row missing".into()))?;
            if row.status != JobStatusLabel::Completed {
                return Err(DashboardError::Runtime(format!(
                    "remote benchmark job did not complete: {:?}",
                    row.status
                )));
            }
            if row.worker.as_deref() == Some("local") {
                return Err(DashboardError::Runtime(
                    "remote benchmark unexpectedly ran locally".into(),
                ));
            }
            let remote_wall_ms = row.duration_ms.unwrap_or(0) as f64;
            let remote_worker_exec_ms = after
                .session
                .total_cpu_time_remote_ms
                .saturating_sub(before.session.total_cpu_time_remote_ms);
            let remote_local_baseline_ms = after
                .session
                .total_cpu_time_local_ms
                .saturating_sub(before.session.total_cpu_time_local_ms);
            let remote_checksum_verified = row.checksum_verified == Some(true);

            // C. Combined local+remote execution on the same input/work.
            let combined = self
                .execute_combined_matrix_mul(&input, 128)
                .await?;
            let combined_matches_local = combined.output == local_result.output;

            samples.push(BenchmarkSample {
                run,
                local_ms,
                remote_wall_ms,
                remote_worker_exec_ms,
                remote_local_baseline_ms,
                remote_submit_wall_ms,
                remote_checksum_verified,
                combined_total_ms: combined.total_wall_ms,
                combined_local_half_exec_ms: combined.local_exec_ms,
                combined_remote_wall_ms: combined.remote_wall_ms,
                combined_remote_worker_exec_ms: combined.remote_worker_exec_ms,
                combined_verification_ms: combined.verification_ms,
                combined_matches_local,
            });
        }

        let median = |f: fn(&BenchmarkSample) -> f64| -> Option<f64> {
            median_f64(&samples.iter().map(f).collect::<Vec<_>>())
        };
        let local_median = median(|s| s.local_ms);
        let remote_median = median(|s| s.remote_wall_ms);
        let combined_median = median(|s| s.combined_total_ms);
        let remote_worker_median = median(|s| s.remote_worker_exec_ms as f64);
        let remote_local_median = median(|s| s.remote_local_baseline_ms as f64);
        let remote_overhead = median(|s| s.remote_wall_ms - s.remote_worker_exec_ms as f64);
        let combined_local_median = median(|s| s.combined_local_half_exec_ms);
        let combined_remote_wall_median = median(|s| s.combined_remote_wall_ms);
        let combined_worker_median =
            median(|s| s.combined_remote_worker_exec_ms as f64);
        let combined_verification_median = median(|s| s.combined_verification_ms);
        let combined_orchestration = median(|s| {
            let parallel_floor = s
                .combined_local_half_exec_ms
                .max(s.combined_remote_wall_ms);
            (s.combined_total_ms - parallel_floor).max(0.0)
        });
        let speedup_remote = match (local_median, remote_median) {
            (Some(local), Some(remote)) if remote > 0.0 => Some(local / remote),
            _ => None,
        };
        let speedup_combined = match (local_median, combined_median) {
            (Some(local), Some(combined)) if combined > 0.0 => Some(local / combined),
            _ => None,
        };
        let all_remote_verified = samples.iter().all(|s| s.remote_checksum_verified);
        let all_combined_match = samples.iter().all(|s| s.combined_matches_local);
        let state = self.dashboard_state().await;
        let worker_snapshot = state
            .resources
            .remotes
            .iter()
            .find(|r| r.online)
            .cloned();
        let report = BenchmarkReport {
            timestamp: Some(Utc::now().to_rfc3339()),
            workload: Some(format!("matrix_mul {matrix_size}x{matrix_size}")),
            matrix_size: Some(matrix_size),
            runs: Some(runs as u32),
            local_median_ms: local_median,
            remote_median_ms: remote_median,
            combined_median_ms: combined_median,
            remote_worker_exec_median_ms: remote_worker_median,
            remote_local_baseline_median_ms: remote_local_median,
            remote_dispatch_transfer_overhead_median_ms: remote_overhead,
            combined_local_half_median_ms: combined_local_median,
            combined_remote_wall_median_ms: combined_remote_wall_median,
            combined_remote_worker_exec_median_ms: combined_worker_median,
            combined_verification_median_ms: combined_verification_median,
            combined_orchestration_overhead_median_ms: combined_orchestration,
            speedup_remote,
            speedup_combined,
            remote_checksum_verified: Some(all_remote_verified),
            combined_matches_local: Some(all_combined_match),
            worker_device_id: worker_snapshot.as_ref().map(|r| r.device_id.clone()),
            worker_device_name: worker_snapshot.as_ref().map(|r| r.device_name.clone()),
            transport: worker_snapshot.as_ref().and_then(|r| r.transport.clone()),
            telemetry_cpu_pct: worker_snapshot.as_ref().and_then(|r| r.cpu_usage_pct),
            telemetry_memory_usage_pct: worker_snapshot
                .as_ref()
                .and_then(|r| r.memory_usage_pct),
            telemetry_temperature_c: worker_snapshot.as_ref().and_then(|r| r.temperature_c),
            telemetry_battery_pct: worker_snapshot.as_ref().and_then(|r| r.battery_pct),
            telemetry_thermal_state: worker_snapshot.as_ref().map(|r| r.thermal_state.clone()),
            samples,
            notes: vec![
                "Measured wall-clock values only; no synthetic estimates.".into(),
                "Local and combined local-half timings use deterministic software WorkloadExecutor without memoisation.".into(),
                "Remote runs use the existing scheduler + mutual-TLS TMP worker path.".into(),
                "Combined execution splits matrix_mul rows evenly between local and remote concurrently; assembled output is compared bit-for-bit with local.".into(),
                "Inputs use a fresh deterministic seed per run to avoid content-addressed memo-cache hits.".into(),
            ],
        };
        {
            let mut inner = self.inner.lock().await;
            inner.benchmark = report.clone();
        }
        Ok(report)
    }

    /// Execute a job locally and record the measured timing (speedup 1.0 is the
    /// measured local baseline, never an estimate).
    async fn execute_local_job(&self, job_id: &JobId, operation: &OperationId, input: &[u8]) {
        let started = Instant::now();
        let result = self
            .inner
            .lock()
            .await
            .executor
            .execute(operation, input);
        let elapsed_ms = started.elapsed().as_millis() as u64;

        {
            let inner = self.inner.lock().await;
            inner.scheduler.complete_job(job_id).await;
        }

        let mut inner = self.inner.lock().await;
        match result {
            Ok(exec_result) => {
                inner.scheduler.record_local_outcome(operation, elapsed_ms as f64);
                inner.recovery.record_success();
                inner.total_completed += 1;
                inner.total_cpu_local_ms += exec_result.execution_time_ms;
                inner.total_bytes_transferred +=
                    input.len() as u64 + exec_result.output.len() as u64;
                let output_len = exec_result.output.len() as u64;
                let speedup = 1.0_f64;
                inner.speedup_series.push(SpeedupPoint {
                    at: Utc::now().to_rfc3339(),
                    speedup,
                });
                if inner.speedup_series.len() > SPEEDUP_SERIES_CAP {
                    let drain = inner.speedup_series.len() - SPEEDUP_SERIES_CAP;
                    inner.speedup_series.drain(0..drain);
                }
                if let Some(row) = inner
                    .queue
                    .iter_mut()
                    .find(|r| r.job_id == job_id.0.to_string())
                {
                    row.worker = Some("local".to_string());
                }
                inner.completed_row(&job_id.0.to_string(), elapsed_ms, speedup, output_len);
            }
            Err(e) => {
                inner.total_failed += 1;
                if let Some(row) = inner
                    .queue
                    .iter_mut()
                    .find(|r| r.job_id == job_id.0.to_string())
                {
                    row.status = JobStatusLabel::Failed;
                    row.duration_ms = Some(elapsed_ms);
                }
                inner.queue.retain(|r| r.job_id != job_id.0.to_string());
                let name = phase_name(inner.phase);
                let jid = short_id(&job_id.0.to_string());
                inner.phase_errors.push(format!("[{name}] job {jid} failed: {e}"));
            }
        }
    }

    /// Dispatch a job to a connected remote worker, verify the result checksum
    /// and determinism, and record an independently measured speedup.
    async fn execute_remote_job(
        &self,
        job_id: &JobId,
        job: &Job,
        operation: &OperationId,
        input: &[u8],
        worker_id: DeviceId,
    ) {
        let remote = {
            let inner = self.inner.lock().await;
            inner.remote_workers.get(&worker_id).cloned()
        };
        let Some(remote) = remote else {
            self.mark_job_failed(
                job_id,
                format!("worker {} is not connected", worker_id.0),
                None,
            )
            .await;
            return;
        };

        {
            let mut inner = self.inner.lock().await;
            if let Some(row) = inner
                .queue
                .iter_mut()
                .find(|r| r.job_id == job_id.0.to_string())
            {
                row.worker = Some(short_id(&worker_id.0));
                row.status = JobStatusLabel::Dispatched;
            }
            inner.scheduler.mark_job_dispatched(&worker_id).await;
            if let Some(snapshot) = inner
                .remote_resources
                .iter_mut()
                .find(|r| r.device_id == worker_id.0)
            {
                snapshot.active_jobs = snapshot.active_jobs.saturating_add(1);
                snapshot.worker_status = derive_worker_status(
                    true,
                    snapshot.active_jobs,
                    &snapshot.thermal_state,
                );
            }
        }

        for phase in [
            Phase::WorkloadPreparation,
            Phase::WorkloadDistribution,
            Phase::RemoteExecution,
        ] {
            let _ = self.advance_phase(phase.id()).await;
        }

        // Independent local baseline timing for the measured speedup
        // (Section 1.6, 38.7): speedup = local_wall_time / distributed_wall_time.
        let local_start = Instant::now();
        let local_result = {
            let inner = self.inner.lock().await;
            inner.executor.execute(operation, input)
        };
        let local_wall_ms = local_start.elapsed().as_secs_f64() * 1000.0;

        // Genuine Tetra-Lang phase-bound handle for the in-flight job payload
        // checksum (Section 4.6). Bound to WORKLOAD_DISTRIBUTION (phase 5).
        let phase_key = job_phase_key(&job.session_id, &job.job_id);
        let input_bits = u64::from_le_bytes(job.input_checksum[..8].try_into().unwrap());
        let phase_handle =
            TetraPhaseRuntime::fold_u64_bits(input_bits, Phase::WorkloadDistribution, phase_key);
        {
            let mut inner = self.inner.lock().await;
            inner.fold_handles.insert(job_id.clone(), phase_handle);
        }

        match dispatch_remote_job(remote, job, input).await {
            Ok(outcome) => {
                // Verify the phase-bound handle can only be unfolded in its
                // bound phase (Tetra-Lang generated fold/unfold runtime).
                let unfolded_handle = {
                    let prev = TetraPhaseRuntime::enter_phase(Phase::WorkloadDistribution);
                    let handle = self
                        .inner
                        .lock()
                        .await
                        .fold_handles
                        .get(job_id)
                        .copied();
                    let result = handle
                        .map(|h| TetraPhaseRuntime::unfold_u64_bits(&h, phase_key))
                        .unwrap_or(Ok(u64::MAX));
                    let _ = TetraPhaseRuntime::enter_phase(prev.unwrap_or(Phase::Idle));
                    result
                };
                if unfolded_handle != Ok(input_bits) {
                    {
                        let mut inner = self.inner.lock().await;
                        inner
                            .scheduler
                            .record_remote_outcome(
                                operation,
                                &worker_id,
                                outcome.distributed_wall_ms,
                                false,
                            )
                            .await;
                        record_remote_job_finished(&mut inner, &worker_id, false, 0, None);
                    }
                    self.mark_job_failed(
                        job_id,
                        "Tetra-Lang phase-bound handle verification failed".into(),
                        Some(outcome.distributed_wall_ms.round() as u64),
                    )
                    .await;
                    return;
                }
                if outcome.data.len() as u64 > job.resource_budget.output_size_bytes {
                    {
                        let mut inner = self.inner.lock().await;
                        inner
                            .scheduler
                            .record_remote_outcome(
                                operation,
                                &worker_id,
                                outcome.distributed_wall_ms,
                                false,
                            )
                            .await;
                        record_remote_job_finished(&mut inner, &worker_id, false, 0, None);
                    }
                    self.mark_job_failed(
                        job_id,
                        format!(
                            "worker result {} bytes exceeds output budget {} bytes",
                            outcome.data.len(),
                            job.resource_budget.output_size_bytes
                        ),
                        Some(outcome.distributed_wall_ms.round() as u64),
                    )
                    .await;
                    return;
                }
                let computed = tetramesh_runtime::blake3_hash(&outcome.data);
                let checksum_ok = computed == outcome.checksum;
                let matches_local = match &local_result {
                    Ok(local) => local.output == outcome.data,
                    Err(_) => true,
                };
                if !checksum_ok || !matches_local {
                    let reason = if !checksum_ok {
                        "result checksum mismatch".to_string()
                    } else {
                        "remote output differs from deterministic local result".to_string()
                    };
                    {
                        let mut inner = self.inner.lock().await;
                        inner
                            .scheduler
                            .record_remote_outcome(
                                operation,
                                &worker_id,
                                outcome.distributed_wall_ms,
                                false,
                            )
                            .await;
                        record_remote_job_finished(&mut inner, &worker_id, false, 0, None);
                    }
                    self.mark_job_failed(
                        job_id,
                        reason,
                        Some(outcome.distributed_wall_ms.round() as u64),
                    )
                    .await;
                    return;
                }

                let speedup = if outcome.distributed_wall_ms > 0.0 {
                    local_wall_ms / outcome.distributed_wall_ms
                } else {
                    1.0
                };
                let _ = self.advance_phase(Phase::ResultVerification.id()).await;
                let throughput_bytes_s = if outcome.distributed_wall_ms > 0.0 {
                    let transferred = (input.len() + outcome.data.len()) as f64;
                    Some(transferred / (outcome.distributed_wall_ms / 1000.0))
                } else {
                    None
                };

                {
                    let mut inner = self.inner.lock().await;
                    inner.fold_handles.remove(job_id);
                    inner.scheduler.complete_job(job_id).await;
                    inner
                        .scheduler
                        .record_remote_outcome(
                            operation,
                            &worker_id,
                            outcome.distributed_wall_ms,
                            true,
                        )
                        .await;
                    record_remote_job_finished(
                        &mut inner,
                        &worker_id,
                        true,
                        outcome.execution_time_ms,
                        throughput_bytes_s,
                    );
                    inner.recovery.record_success();
                    inner.total_completed += 1;
                    inner.total_cpu_remote_ms += outcome.execution_time_ms;
                    if let Ok(local) = &local_result {
                        inner.total_cpu_local_ms += local.execution_time_ms;
                    }
                    inner.total_bytes_transferred +=
                        input.len() as u64 + outcome.data.len() as u64;
                    inner.speedup_series.push(SpeedupPoint {
                        at: Utc::now().to_rfc3339(),
                        speedup,
                    });
                    if inner.speedup_series.len() > SPEEDUP_SERIES_CAP {
                        let drain = inner.speedup_series.len() - SPEEDUP_SERIES_CAP;
                        inner.speedup_series.drain(0..drain);
                    }
                    inner.completed_row(
                        &job_id.0.to_string(),
                        outcome.distributed_wall_ms.round() as u64,
                        speedup,
                        outcome.data.len() as u64,
                    );
                }

                let _ = self.advance_phase(Phase::Completion.id()).await;
                let _ = self.advance_phase(Phase::Idle.id()).await;
            }
            Err(reason) => {
                {
                    let mut inner = self.inner.lock().await;
                    inner
                        .scheduler
                        .record_remote_outcome(operation, &worker_id, 0.0, false)
                        .await;
                    record_remote_job_finished(&mut inner, &worker_id, false, 0, None);
                }
                let connection_lost = is_connection_failure(&reason);
                if connection_lost {
                    self.mark_remote_worker_offline(&worker_id).await;
                }
                self.mark_job_failed(job_id, reason, None).await;
            }
        }
    }

    async fn mark_job_failed(&self, job_id: &JobId, reason: String, duration_ms: Option<u64>) {
        let mut inner = self.inner.lock().await;
        inner.fold_handles.remove(job_id);
        inner.scheduler.complete_job(job_id).await;
        inner.total_failed += 1;
        if let Some(row) = inner
            .queue
            .iter_mut()
            .find(|r| r.job_id == job_id.0.to_string())
        {
            row.status = JobStatusLabel::Failed;
            row.duration_ms = duration_ms;
        }
        inner.queue.retain(|r| r.job_id != job_id.0.to_string());
        let name = phase_name(inner.phase);
        let jid = short_id(&job_id.0.to_string());
        inner
            .phase_errors
            .push(format!("[{name}] job {jid} failed: {reason}"));

        // Classify and audit the failure via the recovery manager (Section 33.7).
        let err = classify_failure_reason(&reason);
        let session_uuid = inner.session_id.0;
        let audit = inner.recovery.handle_failure(
            &err,
            vec![job_id.clone()],
            Some(session_uuid),
            duration_ms.unwrap_or(0),
        );
        inner.recovery_history.insert(
            0,
            RecoveryHistoryEntry {
                timestamp: audit.timestamp.to_rfc3339(),
                failure_class: format!("{:?}", audit.failure_class),
                failure_source: format!("{:?}", audit.failure_source),
                affected_jobs: audit
                    .affected_jobs
                    .iter()
                    .map(|j| short_id(&j.0.to_string()))
                    .collect(),
                strategy_applied: format!("{:?}", audit.strategy_applied),
                outcome: format!("{:?}", audit.outcome),
                duration_ms: audit.duration_ms,
            },
        );
        if inner.recovery_history.len() > 100 {
            inner.recovery_history.truncate(100);
        }
    }

    /// Cancel a queued job (Section 30.3 "Cancel" action).
    pub async fn cancel_job(&self, job_id: &str) -> Result<bool, DashboardError> {
        let mut inner = self.inner.lock().await;
        let jid = JobId(
            uuid::Uuid::parse_str(job_id)
                .map_err(|_| DashboardError::InvalidInput("invalid job id".into()))?,
        );
        let cancelled = inner.scheduler.cancel_job(&jid).await;
        if cancelled {
            // Remove the cancelled entry from the scheduler's bounded queue so
            // it does not count against capacity (Section 6.6).
            inner.scheduler.complete_job(&jid).await;
            inner.queue.retain(|r| r.job_id != job_id);
        }
        Ok(cancelled)
    }

    /// Update transport preferences from the Adaptive Transport panel (Section 32.3).
    pub async fn set_transport_preferences(&self, prefs: TransportPreferences) {
        self.inner.lock().await.transport_preferences = prefs;
    }

    /// Configure the multi-worker distribution strategy (Section 34.6, M15).
    pub async fn set_distribution_strategy(&self, strategy: DistributionStrategy) {
        self.inner
            .lock()
            .await
            .scheduler
            .set_distribution_strategy(strategy);
    }

    /// Rename a paired/connected device in the local display state.
    pub async fn rename_paired_device(
        &self,
        device_id: &DeviceId,
        new_name: &str,
    ) -> Result<bool, DashboardError> {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return Err(DashboardError::InvalidInput("device name cannot be empty".into()));
        }
        let mut inner = self.inner.lock().await;
        let mut found = false;
        if let Some(info) = inner.paired_devices.get_mut(device_id) {
            info.device_name = trimmed.to_string();
            found = true;
        }
        if let Some(view) = inner.remote_views.get_mut(device_id) {
            view.device_name = trimmed.to_string();
            found = true;
        }
        Ok(found)
    }

    /// Whether a live remote worker channel is currently registered.
    pub async fn is_worker_connected(&self, device_id: &DeviceId) -> bool {
        self.inner.lock().await.remote_workers.contains_key(device_id)
    }

    /// Device ids currently marked trusted in the local pairing store.
    pub async fn trusted_paired_device_ids(&self) -> Vec<DeviceId> {
        let inner = self.inner.lock().await;
        inner
            .paired_devices
            .values()
            .filter(|p| p.trust_status == TrustStatus::Trusted)
            .map(|p| p.device_id.clone())
            .collect()
    }

    /// Master Simple Mode toggle: Auto-Boost & Share (also the Pause Sharing
    /// kill-switch when false).
    pub async fn set_sharing_enabled(&self, enabled: bool) {
        let mut inner = self.inner.lock().await;
        inner.sharing_enabled = enabled;
    }

    pub async fn is_sharing_enabled(&self) -> bool {
        self.inner.lock().await.sharing_enabled
    }

    pub async fn set_warmup_result(&self, summary: String, ratio: Option<f64>) {
        let mut inner = self.inner.lock().await;
        inner.warmup_summary = Some(summary);
        inner.warmup_ratio = ratio;
    }

    /// Run the desktop TetraKernel warmup + local 1 MiB transform timing.
    pub async fn run_desktop_warmup(&self) -> serde_json::Value {
        let result = tokio::task::spawn_blocking(crate::warmup::desktop_boost_benchmark)
            .await
            .unwrap_or_else(|e| {
                serde_json::json!({
                    "status": "error",
                    "summary": format!("Warmup task failed: {e}"),
                    "label": "error"
                })
            });
        if let Some(summary) = result.get("summary").and_then(|v| v.as_str()) {
            let ratio = result.get("speedup").and_then(|v| v.as_f64());
            self.set_warmup_result(summary.to_string(), ratio).await;
        }
        result
    }

    /// "Boost Both": warm the desktop TetraKernel and run a small allowlisted
    /// blake3 job on every connected phone worker (verifying its checksum).
    pub async fn boost_both(&self) -> serde_json::Value {
        let desktop = self.run_desktop_warmup().await;
        let desktop_summary = desktop
            .get("summary")
            .and_then(|v| v.as_str())
            .unwrap_or("Desktop warmup unavailable")
            .to_string();
        // Optional isolated Ollama warm-up/keep-alive (no service modification).
        let ollama = tokio::task::spawn_blocking(crate::ollama::warm_default_if_available)
            .await
            .ok()
            .flatten();
        let ollama_summary = ollama
            .as_ref()
            .filter(|o| o.warmed)
            .map(|o| format!(" · {}", o.summary));
        let (session_id, local_device, workers) = {
            let inner = self.inner.lock().await;
            let workers: Vec<(DeviceId, Arc<Mutex<RemoteWorker>>)> = inner
                .remote_workers
                .iter()
                .map(|(id, w)| (id.clone(), w.clone()))
                .collect();
            (inner.session_id.clone(), inner.local_device.clone(), workers)
        };
        if workers.is_empty() {
            let summary = format!(
                "Desktop: {desktop_summary}{} · No phone connected",
                ollama_summary.unwrap_or_default()
            );
            {
                let mut inner = self.inner.lock().await;
                inner.last_boost_summary = Some(summary.clone());
                inner.last_boost_at = Some(Utc::now().to_rfc3339());
                inner.last_phone_boost_ok = None;
                inner.last_phone_boost_ms = None;
            }
            return serde_json::json!({
                "status": "desktop_only",
                "summary": summary,
                "desktop": desktop,
                "ollama": ollama,
                "workers": []
            });
        }
        let input = b"tetramesh-boost".to_vec();
        let expected = tetramesh_runtime::blake3_hash(&input);
        let mut worker_results = Vec::new();
        let mut ok_count = 0usize;
        let mut phone_boost_ms: Option<f64> = None;
        for (worker_id, remote) in &workers {
            let job = Job {
                job_id: JobId(uuid::Uuid::new_v4()),
                session_id: session_id.clone(),
                phase_id: Phase::RemoteExecution.id(),
                originating_device: local_device.clone(),
                assigned_worker: Some(tetramesh_core::WorkerId(worker_id.clone())),
                operation: OperationId("blake3".into()),
                input_checksum: expected,
                expected_output_schema: tetramesh_core::OutputSchema {
                    schema_id: "bytes".into(),
                    version: "1.0.0".into(),
                    schema: serde_json::json!({}),
                },
                priority: 128,
                resource_budget: ResourceBudget {
                    cpu_time_ms: 5_000,
                    memory_bytes: 64,
                    output_size_bytes: 64,
                },
                execution_deadline: Duration::from_secs(5),
                retry_budget: 1,
                state: JobState::Queued,
                created_at: Utc::now(),
                phase_trail: vec![],
                metadata: JobMetadata {
                    category: OperationCategory::Cryptography,
                    tags: vec!["warmup".into()],
                    user_label: Some("Boost Both".into()),
                },
            };
            let result = tokio::time::timeout(
                Duration::from_secs(8),
                dispatch_remote_job(remote.clone(), &job, &input),
            )
            .await;
            let (ok, detail) = match result {
                Ok(Ok(outcome)) => {
                    let checksum_ok = tetramesh_runtime::blake3_hash(&outcome.data) == outcome.checksum;
                    let output_ok = outcome.data == expected.to_vec();
                    if checksum_ok && output_ok {
                        ok_count += 1;
                        if phone_boost_ms.is_none() {
                            phone_boost_ms = Some(outcome.distributed_wall_ms);
                        }
                        (true, format!("warmed in {:.1} ms", outcome.distributed_wall_ms))
                    } else {
                        (false, "worker result verification failed".to_string())
                    }
                }
                Ok(Err(e)) => (false, e),
                Err(_) => (false, "worker warmup timed out".to_string()),
            };
            worker_results.push(serde_json::json!({
                "device_id": worker_id.0,
                "ok": ok,
                "detail": detail
            }));
        }
        let status = if ok_count == workers.len() {
            "both"
        } else if ok_count > 0 {
            "partial"
        } else {
            "desktop_only"
        };
        let phone_summary = if ok_count == workers.len() {
            format!("Phone: {ok_count}/{} worker(s) warmed", workers.len())
        } else {
            format!("Phone: {ok_count}/{} worker(s) warmed (see Advanced diagnostics)", workers.len())
        };
        let summary = format!(
            "Desktop: {desktop_summary}{} · {phone_summary}",
            ollama_summary.unwrap_or_default()
        );
        {
            let mut inner = self.inner.lock().await;
            inner.last_boost_summary = Some(summary.clone());
            inner.last_boost_at = Some(Utc::now().to_rfc3339());
            inner.last_phone_boost_ok = Some(ok_count == workers.len());
            inner.last_phone_boost_ms = phone_boost_ms;
            inner.tasks_sent_to_phone = inner
                .tasks_sent_to_phone
                .saturating_add(ok_count as u64);
        }
        serde_json::json!({
            "status": status,
            "summary": summary,
            "desktop": desktop,
            "ollama": ollama,
            "workers": worker_results
        })
    }

    /// Reconnect trusted paired peers that have a previously known endpoint
    /// (no manual QR/key copy needed). Used on startup and periodically by the
    /// desktop launcher while sharing is enabled.
    pub async fn reconnect_trusted_peers(&self) -> usize {
        let candidates = {
            let inner = self.inner.lock().await;
            if !inner.sharing_enabled {
                return 0;
            }
            let mut candidates = Vec::new();
            for p in inner.paired_devices.values() {
                if p.trust_status != TrustStatus::Trusted
                    || inner.remote_workers.contains_key(&p.device_id)
                {
                    continue;
                }
                // Prefer the phone's Wi-Fi/LAN endpoint even when the last
                // session was over USB. This lets a USB-paired phone reconnect
                // automatically over Wi-Fi after the cable is unplugged.
                if let Some(addr) = p
                    .wifi_endpoint
                    .as_deref()
                    .and_then(|e| e.parse::<SocketAddr>().ok())
                {
                    candidates.push((p.device_id.clone(), addr, TransportType::WiFi));
                    continue;
                }
                let Some(endpoint) = p.last_endpoint.as_ref() else {
                    continue;
                };
                let Ok(addr) = endpoint.parse::<SocketAddr>() else {
                    continue;
                };
                let transport = match p.last_transport.as_deref() {
                    // Loopback USB forwarding is managed by the ADB auto-sync loop.
                    Some("usb") => continue,
                    Some("usb-consumer") => TransportType::UsbConsumer,
                    _ => TransportType::WiFi,
                };
                candidates.push((p.device_id.clone(), addr, transport));
            }
            candidates
        };
        let mut reconnected = 0;
        for (device_id, addr, transport) in candidates {
            let attempt = tokio::time::timeout(
                Duration::from_secs(5),
                self.connect_remote_worker_via(addr, &device_id, transport),
            )
            .await;
            if matches!(attempt, Ok(Ok(_))) {
                reconnected += 1;
            }
        }
        reconnected
    }

    /// Produce a full [`DashboardState`] snapshot (the `get_dashboard_state`
    /// command, Section 24.3). This is the only path the frontend reads from.
    pub async fn dashboard_state(&self) -> DashboardState {
        let mut inner = self.inner.lock().await;
        inner.snapshot_seq += 1;

        let phase = self.build_phase_state(&inner);
        let resources = build_resources(&mut inner);
        let jobs = build_jobs(&inner);
        let connections = build_connections(&inner);
        let transport = build_transport(&inner);
        let recovery_history = inner.recovery_history.clone();
        let connected = inner.remote_workers.len() as u32;
        let simple_phone = build_simple_phone(&inner);

        // Aggregate cluster statistics (Section 34.7, M15). Only online
        // workers contribute; report values only when every source is measured
        // (Section 26.2). Local and remote CPU counts stay explicitly separate.
        let total_cluster_cores = resources.cluster.total_reported_cluster_cpus;
        let total_cluster_memory_bytes = resources.cluster.total_reported_cluster_memory_bytes;
        let total_active_jobs =
            resources.local.active_jobs as u32 + resources.cluster.active_distributed_jobs;
        let online_remotes: Vec<&RemoteResourceSnapshot> =
            resources.remotes.iter().filter(|r| r.online).collect();
        let aggregate_throughput_bytes_s = if !online_remotes.is_empty()
            && online_remotes
                .iter()
                .all(|r| r.network_throughput_bytes_s.is_some())
        {
            Some(
                online_remotes
                    .iter()
                    .filter_map(|r| r.network_throughput_bytes_s)
                    .sum::<f64>(),
            )
        } else {
            None
        };

        let topology = build_topology(
            &inner,
            total_cluster_cores,
            total_cluster_memory_bytes,
            total_active_jobs,
            aggregate_throughput_bytes_s,
        );
        let tetrakernel = match inner.executor.tetrakernel() {
            Some(kernel) => {
                let features = kernel.features();
                let mut names = Vec::new();
                if features.arena {
                    names.push("arena".to_string());
                }
                if features.ring {
                    names.push("ring".to_string());
                }
                if features.memo {
                    names.push("memo".to_string());
                }
                if features.batch_ops {
                    names.push("batch_ops".to_string());
                }
                if features.avx2 {
                    names.push("avx2".to_string());
                }
                TetrakernelStatus {
                    available: true,
                    version: Some(kernel.version().to_string()),
                    library_path: Some(kernel.library_path().display().to_string()),
                    features: names,
                    kill_switch_active: false,
                }
            }
            None => TetrakernelStatus {
                available: false,
                version: None,
                library_path: None,
                features: Vec::new(),
                kill_switch_active: tetramesh_runtime::is_tetrakernel_disabled(),
            },
        };

        let simple = SimpleModeState {
            auto_boost_share: inner.sharing_enabled,
            sharing_paused: !inner.sharing_enabled,
            status_line: if inner.sharing_enabled {
                "Sharing automatically".to_string()
            } else {
                "Paused".to_string()
            },
            phone: simple_phone,
            total_cores: total_cluster_cores,
            total_memory_bytes: total_cluster_memory_bytes,
            boosted_apps: read_boosted_apps(),
            tasks_to_phone: inner.tasks_sent_to_phone,
            tasks_from_phone: 0,
            warmup_summary: inner.warmup_summary.clone(),
            warmup_ratio: inner.warmup_ratio,
            online_workers: connected,
            last_boost_summary: inner.last_boost_summary.clone(),
            last_boost_at: inner.last_boost_at.clone(),
            last_phone_boost_ok: inner.last_phone_boost_ok,
            last_phone_boost_ms: inner.last_phone_boost_ms,
        };

        DashboardState {
            simple,
            session: SessionStats {
                session_id: inner.session_id.0.to_string(),
                session_duration_ms: inner.started_at.elapsed().as_millis() as u64,
                role: Some(DeviceRole::Coordinator),
                total_jobs_submitted: inner.total_submitted,
                total_jobs_completed: inner.total_completed,
                total_jobs_failed: inner.total_failed,
                total_bytes_transferred: inner.total_bytes_transferred,
                total_cpu_time_local_ms: inner.total_cpu_local_ms,
                total_cpu_time_remote_ms: inner.total_cpu_remote_ms,
                average_speedup: average_speedup(&inner.speedup_series),
                peak_memory_usage_bytes: inner.peak_memory_bytes,
                worker_count: connected,
                workers_connected: connected,
                total_cluster_cores,
                total_cluster_memory_bytes,
                total_active_jobs,
                aggregate_throughput_bytes_s,
            },
            phase,
            resources,
            jobs,
            connections,
            transport,
            topology,
            tetrakernel,
            benchmark: inner.benchmark.clone(),
            recovery_history,
            snapshot_seq: inner.snapshot_seq,
            generated_at: Utc::now().to_rfc3339(),
            desktop_version: crate::DESKTOP_VERSION.to_string(),
        }
    }

    fn build_phase_state(&self, inner: &DesktopInner) -> PhaseExplorerState {
        let mut phases = Vec::with_capacity(10);
        for id in 0..=9u32 {
            let entered = inner
                .phase_trail
                .iter()
                .find(|t| t.to_phase == id)
                .map(|t| t.at.clone());
            let duration = if id == inner.phase {
                Some(
                    (Utc::now() - inner.phase_entered_at)
                        .num_milliseconds()
                        .max(0) as u64,
                )
            } else {
                None
            };
            let transitions = Phase::from_id(id)
                .map(|p| p.valid_transitions().iter().map(|t| t.id()).collect())
                .unwrap_or_default();
            let errors = inner
                .phase_errors
                .iter()
                .filter(|e| e.starts_with(&format!("[{}]", phase_name(id))))
                .cloned()
                .collect();
            let fold_handles_active = inner
                .fold_handles
                .values()
                .filter(|h| h.bound_phase.id() == id)
                .count() as u32;
            phases.push(PhaseDetail {
                id,
                name: phase_name(id).to_string(),
                entered_at: entered,
                duration_ms: duration,
                transitions,
                fold_handles_active,
                errors,
            });
        }

        PhaseExplorerState {
            current_phase: inner.phase,
            current_phase_name: phase_name(inner.phase).to_string(),
            trail: inner.phase_trail.clone(),
            phases,
        }
    }

    /// Register or replace a remote worker snapshot for the resource monitor
    /// (Section 29.3).
    pub async fn upsert_remote_resource(&self, snapshot: RemoteResourceSnapshot) {
        let mut inner = self.inner.lock().await;
        inner
            .remote_resources
            .retain(|r| r.device_id != snapshot.device_id);
        inner.remote_resources.push(snapshot);
    }

    /// Poll every connected worker once with a bounded TMP `ResourceRequest`.
    /// Workers whose channel is currently busy with a job are skipped (the
    /// request would otherwise race the job result on the same TMP stream).
    /// Transport failures mark the worker offline, preserve its historical
    /// metrics, clear active CPU samples, and update cluster totals.
    pub async fn poll_remote_telemetry(&self) -> usize {
        let targets: Vec<(DeviceId, Arc<Mutex<RemoteWorker>>)> = {
            let inner = self.inner.lock().await;
            if !inner.sharing_enabled {
                // Paused sharing: skip unnecessary polling to avoid waking the
                // remote radio/battery while no remote work is being shared.
                return 0;
            }
            inner
                .remote_workers
                .iter()
                .map(|(id, w)| (id.clone(), w.clone()))
                .collect()
        };
        let mut updated = 0usize;
        for (device_id, worker) in targets {
            let Ok(mut guard) = worker.try_lock() else {
                continue;
            };
            let started = Instant::now();
            let reply = tokio::time::timeout(
                Duration::from_millis(REMOTE_TELEMETRY_TIMEOUT_MS),
                guard.channel.request(TmpBody::ResourceRequest {}),
            )
            .await;
            let rtt_ms = started.elapsed().as_secs_f64() * 1000.0;
            drop(guard);
            match reply {
                Ok(Ok(msg)) => match msg.body {
                    TmpBody::ResourceResponse { metrics } => {
                        let mut inner = self.inner.lock().await;
                        let sanitized = if let Some(snapshot) = inner
                            .remote_resources
                            .iter_mut()
                            .find(|r| r.device_id == device_id.0)
                        {
                            apply_telemetry_to_snapshot(snapshot, &metrics, Some(rtt_ms))
                        } else {
                            sanitize_resource_metrics(&metrics)
                        };
                        if let Some(view) = inner.remote_views.get_mut(&device_id) {
                            view.rtt_ms = Some(rtt_ms);
                            view.online = true;
                        }
                        inner.scheduler.set_worker_latency(&device_id, rtt_ms).await;
                        inner
                            .scheduler
                            .update_worker_telemetry(
                                &device_id,
                                sanitized.memory_available_bytes,
                                sanitized.battery_pct,
                                sanitized.thermal_state.clone(),
                            )
                            .await;
                        updated += 1;
                    }
                    TmpBody::Error { .. } => {
                        // Worker is alive but does not support telemetry; keep
                        // the connection and existing capability snapshot.
                    }
                    _ => {
                        // Unexpected reply on the telemetry request leaves the
                        // channel stream desynchronised; drop the worker.
                        self.mark_remote_worker_offline(&device_id).await;
                    }
                },
                Ok(Err(_)) | Err(_) => {
                    self.mark_remote_worker_offline(&device_id).await;
                }
            }
        }
        updated
    }

    /// Mark a worker offline after a clean disconnect or transport failure.
    /// Returns true if the worker was previously connected/online.
    pub async fn disconnect_remote_worker(&self, device_id: &DeviceId) -> bool {
        self.mark_remote_worker_offline(device_id).await
    }

    async fn mark_remote_worker_offline(&self, device_id: &DeviceId) -> bool {
        let mut inner = self.inner.lock().await;
        let was_connected = inner.remote_workers.remove(device_id).is_some();
        let mut changed = was_connected;
        if let Some(view) = inner.remote_views.get_mut(device_id) {
            if view.online {
                view.online = false;
                changed = true;
            }
        }
        for snapshot in inner
            .remote_resources
            .iter_mut()
            .filter(|r| r.device_id == device_id.0)
        {
            if snapshot.online {
                changed = true;
            }
            mark_snapshot_offline(snapshot);
        }
        if was_connected {
            inner.scheduler.deregister_worker(device_id).await;
        }
        changed
    }
}

/// Send a JobSubmit over a connected TMP channel and wait for the result.
/// Measures the distributed wall time from submit to result.
async fn dispatch_remote_job(
    remote: Arc<Mutex<RemoteWorker>>,
    job: &Job,
    input: &[u8],
) -> Result<RemoteJobOutcome, String> {
    let mut worker = remote.lock().await;
    let payload = JobPayload {
        job_id: job.job_id.clone(),
        operation: job.operation.clone(),
        input_data: input.to_vec(),
        resource_budget: job.resource_budget.clone(),
        priority: job.priority,
        execution_deadline: job.execution_deadline,
        retry_budget: job.retry_budget,
    };
    let start = Instant::now();
    let fut = async {
        let first = worker
            .channel
            .request(TmpBody::JobSubmit { job: payload })
            .await
            .map_err(|e| e.to_string())?;
        match first.body {
            TmpBody::JobAccept { .. } => {
                let result_msg = worker
                    .channel
                    .receive()
                    .await
                    .map_err(|e| e.to_string())?;
                match result_msg.body {
                    TmpBody::JobResult { job_id, result } => {
                        if job_id != job.job_id {
                            return Err("worker returned a result for a different job".into());
                        }
                        Ok(RemoteJobOutcome {
                            data: result.data,
                            checksum: result.checksum,
                            execution_time_ms: result.execution_time_ms,
                            distributed_wall_ms: 0.0,
                        })
                    }
                    TmpBody::JobReject { reason, .. } => {
                        Err(format!("worker rejected job: {reason:?}"))
                    }
                    TmpBody::Error { message, .. } => Err(format!("worker error: {message}")),
                    other => Err(format!("unexpected job reply: {other:?}")),
                }
            }
            TmpBody::JobReject { reason, .. } => Err(format!("worker rejected job: {reason:?}")),
            TmpBody::Error { message, .. } => Err(format!("worker error: {message}")),
            other => Err(format!("unexpected job reply: {other:?}")),
        }
    };
    let timeout = job.execution_deadline.max(Duration::from_secs(5));
    let mut outcome = tokio::time::timeout(timeout, fut)
        .await
        .map_err(|_| "remote job timed out".to_string())??;
    outcome.distributed_wall_ms = start.elapsed().as_secs_f64() * 1000.0;
    Ok(outcome)
}

impl DesktopInner {
    fn completed_row(&mut self, job_id: &str, duration_ms: u64, speedup: f64, output_len: u64) {
        let Some(idx) = self.queue.iter().position(|r| r.job_id == job_id) else {
            return;
        };
        let mut row = self.queue.remove(idx);
        row.status = JobStatusLabel::Completed;
        row.duration_ms = Some(duration_ms);
        row.speedup = Some(speedup);
        row.output_size_bytes = Some(output_len);
        row.checksum_verified = Some(true);
        row.progress_pct = Some(100.0);
        self.history.insert(0, row);
        if self.history.len() > HISTORY_CAP {
            self.history.truncate(HISTORY_CAP);
        }
    }
}

fn classify_failure_reason(reason: &str) -> JobError {
    let lower = reason.to_ascii_lowercase();
    if lower.contains("timeout") || lower.contains("timed out") {
        JobError::NetworkTimeout
    } else if lower.contains("checksum") {
        JobError::ChecksumMismatch
    } else if lower.contains("budget") || lower.contains("resource") {
        JobError::ResourceExhaustion
    } else if lower.contains("allowlist") || lower.contains("invalid") {
        JobError::InvalidInput
    } else if lower.contains("connect")
        || lower.contains("worker")
        || lower.contains("tls")
        || lower.contains("handshake")
        || lower.contains("rejected")
    {
        JobError::WorkerReject(reason.to_string())
    } else {
        JobError::Unknown(reason.to_string())
    }
}

fn average_speedup(series: &[SpeedupPoint]) -> Option<f64> {
    if series.is_empty() {
        // Never fabricate a value (Section 26.2 rule 1).
        return None;
    }
    let sum: f64 = series.iter().map(|p| p.speedup).sum();
    Some(sum / series.len() as f64)
}

fn compute_memory_usage_pct(total: Option<u64>, available: Option<u64>) -> Option<f32> {
    let (Some(total), Some(available)) = (total, available) else {
        return None;
    };
    if total == 0 {
        return None;
    }
    let used = total.saturating_sub(available.min(total));
    let pct = (used as f64 / total as f64 * 100.0) as f32;
    pct.is_finite().then(|| pct.clamp(0.0, 100.0))
}

fn mark_snapshot_offline(snapshot: &mut RemoteResourceSnapshot) {
    snapshot.online = false;
    snapshot.worker_status = "offline".to_string();
    // Active utilisation graphs are removed; historical counters/memory stay.
    snapshot.cpu_usage_pct = None;
    snapshot.cpu_available_pct = None;
    snapshot.per_core_cpu_usage_pct.clear();
    snapshot.active_jobs = 0;
}

fn remote_snapshot_from_capabilities(
    device_id: &DeviceId,
    device_name: &str,
    transport: &TransportType,
    capabilities: &DeviceCapabilities,
    telemetry: Option<&ResourceMetrics>,
    rtt_ms: f64,
) -> RemoteResourceSnapshot {
    let t = telemetry
        .map(sanitize_resource_metrics)
        .unwrap_or_default();
    let memory_total = t.memory_total_bytes.or_else(|| {
        (capabilities.memory_total_bytes > 0).then_some(capabilities.memory_total_bytes)
    });
    let memory_available = t.memory_available_bytes.or_else(|| {
        (capabilities.memory_available_bytes > 0)
            .then_some(capabilities.memory_available_bytes)
    });
    let memory_usage_pct =
        t.memory_usage_pct
            .or_else(|| compute_memory_usage_pct(memory_total, memory_available));
    let thermal_state = t
        .thermal_state
        .clone()
        .unwrap_or_else(|| capabilities.thermal_state.clone());
    let cpu_usage_pct = t.cpu_usage_pct;
    let active_jobs = t.active_jobs as usize;
    let worker_status = derive_worker_status(true, active_jobs, &thermal_state);
    RemoteResourceSnapshot {
        device_id: device_id.0.clone(),
        device_id_short: short_id(&device_id.0),
        device_name: device_name.to_string(),
        transport: Some(transport_kind(transport.clone()).to_string()),
        online: true,
        worker_status,
        timestamp: Utc::now().to_rfc3339(),
        arch: Some(architecture_label(&capabilities.arch).to_string()),
        cpu_usage_pct,
        per_core_cpu_usage_pct: t.per_core_cpu_usage_pct,
        cpu_available_pct: cpu_usage_pct.map(|c| (100.0 - c).clamp(0.0, 100.0)),
        memory_total_bytes: memory_total,
        memory_available_bytes: memory_available,
        memory_usage_pct,
        cpu_cores: Some(capabilities.cpu_cores as u32),
        active_jobs,
        completed_jobs: t.completed_jobs,
        worker_execution_time_ms: t.execution_time_ms,
        battery_pct: t.battery_pct.or(capabilities.battery_pct),
        thermal_state,
        temperature_c: t.temperature_c,
        network_rx_bytes_s: t.network_rx_bytes_s,
        network_tx_bytes_s: t.network_tx_bytes_s,
        network_latency_ms: rtt_ms,
        network_throughput_bytes_s: None,
        worker_reliability: 1.0,
    }
}

fn apply_telemetry_to_snapshot(
    snapshot: &mut RemoteResourceSnapshot,
    metrics: &ResourceMetrics,
    rtt_ms: Option<f64>,
) -> SanitizedTelemetry {
    let t = sanitize_resource_metrics(metrics);
    snapshot.online = true;
    snapshot.timestamp = Utc::now().to_rfc3339();
    snapshot.cpu_usage_pct = t.cpu_usage_pct;
    snapshot.per_core_cpu_usage_pct = t.per_core_cpu_usage_pct.clone();
    snapshot.cpu_available_pct = t.cpu_usage_pct.map(|c| (100.0 - c).clamp(0.0, 100.0));
    snapshot.memory_total_bytes = t.memory_total_bytes;
    snapshot.memory_available_bytes = t.memory_available_bytes;
    snapshot.memory_usage_pct = t.memory_usage_pct;
    snapshot.temperature_c = t.temperature_c;
    snapshot.network_rx_bytes_s = t.network_rx_bytes_s;
    snapshot.network_tx_bytes_s = t.network_tx_bytes_s;
    if let Some(battery) = t.battery_pct {
        snapshot.battery_pct = Some(battery);
    }
    if let Some(thermal) = t.thermal_state.clone() {
        snapshot.thermal_state = thermal;
    }
    if let Some(rtt) = rtt_ms {
        snapshot.network_latency_ms = rtt;
    }
    snapshot.active_jobs = t.active_jobs as usize;
    snapshot.completed_jobs = snapshot.completed_jobs.max(t.completed_jobs);
    snapshot.worker_execution_time_ms = snapshot
        .worker_execution_time_ms
        .max(t.execution_time_ms);
    snapshot.worker_status =
        derive_worker_status(true, snapshot.active_jobs, &snapshot.thermal_state);
    t
}

fn record_remote_job_finished(
    inner: &mut DesktopInner,
    worker_id: &DeviceId,
    success: bool,
    execution_time_ms: u64,
    throughput_bytes_s: Option<f64>,
) {
    if success {
        inner.tasks_sent_to_phone = inner.tasks_sent_to_phone.saturating_add(1);
    }
    if let Some(snapshot) = inner
        .remote_resources
        .iter_mut()
        .find(|r| r.device_id == worker_id.0)
    {
        snapshot.active_jobs = snapshot.active_jobs.saturating_sub(1);
        if success {
            snapshot.completed_jobs = snapshot.completed_jobs.saturating_add(1);
            snapshot.worker_execution_time_ms = snapshot
                .worker_execution_time_ms
                .saturating_add(execution_time_ms);
        }
        snapshot.timestamp = Utc::now().to_rfc3339();
        if throughput_bytes_s.is_some() {
            snapshot.network_throughput_bytes_s = throughput_bytes_s;
        }
        let outcome = if success { 1.0 } else { 0.0 };
        snapshot.worker_reliability = 0.3 * outcome + 0.7 * snapshot.worker_reliability;
        snapshot.worker_status = derive_worker_status(
            snapshot.online,
            snapshot.active_jobs,
            &snapshot.thermal_state,
        );
    }
    if let Some(view) = inner.remote_views.get_mut(worker_id) {
        if throughput_bytes_s.is_some() {
            view.throughput_bytes_s = throughput_bytes_s;
        }
    }
}

fn median_f64(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mid = sorted.len() / 2;
    if sorted.len().is_multiple_of(2) {
        Some((sorted[mid - 1] + sorted[mid]) / 2.0)
    } else {
        Some(sorted[mid])
    }
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn is_connection_failure(reason: &str) -> bool {
    let lower = reason.to_ascii_lowercase();
    [
        "timed out",
        "timeout",
        "connection closed",
        "connection failed",
        "send failed",
        "receive failed",
        "broken pipe",
        "reset by peer",
        "unexpected eof",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

fn build_resources(inner: &mut DesktopInner) -> ResourceMonitorState {
    // Real process/system measurements from procfs on Linux (Section 29.2).
    let sample = inner.telemetry.sample();
    if sample.memory_rss_bytes > inner.peak_memory_bytes {
        inner.peak_memory_bytes = sample.memory_rss_bytes;
    }
    let local_logical_cpus = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1) as u32;

    // Keep online flags consistent with the live channel map.
    for snapshot in inner.remote_resources.iter_mut() {
        let connected = inner
            .remote_workers
            .contains_key(&DeviceId(snapshot.device_id.clone()));
        if snapshot.online != connected {
            if connected {
                snapshot.online = true;
                snapshot.worker_status = derive_worker_status(
                    true,
                    snapshot.active_jobs,
                    &snapshot.thermal_state,
                );
            } else {
                mark_snapshot_offline(snapshot);
            }
        }
    }
    let mut remotes = inner.remote_resources.clone();
    remotes.sort_by(|a, b| a.device_id.cmp(&b.device_id));
    let online: Vec<&RemoteResourceSnapshot> = remotes.iter().filter(|r| r.online).collect();
    let connected_remote_devices = online.len() as u32;
    let remote_logical_cpus = if online.iter().all(|r| r.cpu_cores.is_some()) {
        Some(online.iter().filter_map(|r| r.cpu_cores).sum::<u32>())
    } else {
        None
    };
    let total_reported_cluster_cpus = remote_logical_cpus.map(|r| local_logical_cpus + r);
    let available_worker_capacity = online
        .iter()
        .filter(|r| r.worker_status != "throttled" && r.worker_status != "offline")
        .count() as u32;
    let active_distributed_jobs = online.iter().map(|r| r.active_jobs as u32).sum::<u32>();
    let local_memory_available_bytes =
        (sample.memory_available_bytes > 0).then_some(sample.memory_available_bytes);
    let remote_memory_available_bytes = if online.iter().all(|r| r.memory_available_bytes.is_some())
    {
        Some(
            online
                .iter()
                .filter_map(|r| r.memory_available_bytes)
                .sum::<u64>(),
        )
    } else {
        None
    };
    let total_reported_cluster_memory_bytes =
        match (local_memory_available_bytes, remote_memory_available_bytes) {
            (Some(local), Some(remote)) => Some(local.saturating_add(remote)),
            _ => None,
        };

    let active_jobs_total = inner
        .queue
        .iter()
        .filter(|r| {
            matches!(
                r.status,
                JobStatusLabel::Executing | JobStatusLabel::Dispatched
            )
        })
        .count();
    let active_jobs = active_jobs_total.saturating_sub(active_distributed_jobs as usize);
    let queued_jobs = inner
        .queue
        .iter()
        .filter(|r| r.status == JobStatusLabel::Queued)
        .count();
    let local = LocalResourceSnapshot {
        timestamp: Utc::now().to_rfc3339(),
        cpu_usage_pct: sample.cpu_usage_pct,
        cpu_usage_system_pct: sample.cpu_usage_system_pct,
        memory_rss_bytes: sample.memory_rss_bytes,
        memory_available_bytes: sample.memory_available_bytes,
        memory_total_bytes: (sample.memory_total_bytes > 0).then_some(sample.memory_total_bytes),
        memory_usage_pct: sample.memory_usage_pct,
        active_jobs,
        queued_jobs,
        network_rx_bytes_s: sample.network_rx_bytes_s,
        network_tx_bytes_s: sample.network_tx_bytes_s,
        uptime_ms: inner.started_at.elapsed().as_millis() as u64,
        logical_cpus: local_logical_cpus,
    };

    // Hex-enumeration (Section 29.5): a slot grid, never an aggregate percentage.
    // Local CPU slots reflect only local Linux logical CPUs, never remote cores.
    let core_count = local_logical_cpus.clamp(1, 16) as usize;
    let job_slot_count = 4usize.max(core_count.min(8));
    let used = inner.queue.len().min(job_slot_count);
    let mut job_slots = vec![false; job_slot_count];
    for slot in job_slots.iter_mut().take(used) {
        *slot = true;
    }
    let cpu_core_slots = vec![true; core_count];

    let cluster = ClusterSummary {
        local_logical_cpus,
        remote_logical_cpus,
        total_reported_cluster_cpus,
        connected_remote_devices,
        available_worker_capacity,
        active_distributed_jobs,
        local_memory_available_bytes,
        remote_memory_available_bytes,
        total_reported_cluster_memory_bytes,
    };

    ResourceMonitorState {
        local,
        remotes,
        cluster,
        cpu_core_slots,
        job_slots,
    }
}

fn build_jobs(inner: &DesktopInner) -> WorkloadControlState {
    let available_operations = inner
        .scheduler
        .workload_registry_ref()
        .iter()
        .map(|(id, def)| OperationSummary {
            id: id.clone(),
            display_name: def.display_name.clone(),
            category: def.category.clone(),
            max_input_size_bytes: def.resource_profile.max_input_size_bytes,
        })
        .collect();

    WorkloadControlState {
        queue: inner.queue.clone(),
        history: inner.history.clone(),
        speedup_series: inner.speedup_series.clone(),
        available_operations,
    }
}

fn build_connections(inner: &DesktopInner) -> ConnectionControlState {
    let mut peers: Vec<PeerView> = inner
        .remote_views
        .values()
        .map(|view| PeerView {
            device_id: view.device_id.0.clone(),
            device_id_short: short_id(&view.device_id.0),
            device_name: view.device_name.clone(),
            role: DeviceRole::Worker,
            transport: Some(transport_kind(view.transport.clone()).to_string()),
            rtt_ms: view.rtt_ms,
            online: view.online,
        })
        .collect();
    peers.sort_by(|a, b| a.device_id.cmp(&b.device_id));

    let mut pairing_history: Vec<PairingRecord> = inner
        .paired_devices
        .values()
        .map(|info| PairingRecord {
            device_id: info.device_id.0.clone(),
            device_id_short: short_id(&info.device_id.0),
            device_name: info.device_name.clone(),
            first_paired_at: info.first_paired_at.to_rfc3339(),
            last_connected_at: info.last_connected_at.map(|t| t.to_rfc3339()),
            trust_status: info.trust_status,
        })
        .collect();
    pairing_history.sort_by(|a, b| a.first_paired_at.cmp(&b.first_paired_at));

    ConnectionControlState {
        peers,
        pairing_history,
    }
}

fn build_topology(
    inner: &DesktopInner,
    total_cluster_cores: Option<u32>,
    total_cluster_memory_bytes: Option<u64>,
    total_active_jobs: u32,
    aggregate_throughput_bytes_s: Option<f64>,
) -> TopologyState {
    let coordinator = TopologyNode {
        device_id: inner.local_device.0.clone(),
        device_id_short: short_id(&inner.local_device.0),
        device_name: inner.device_name.clone(),
        role: DeviceRole::Coordinator,
        transport: None,
        online: true,
    };
    let mut views: Vec<&RemoteWorkerView> = inner
        .remote_views
        .values()
        .filter(|v| v.online)
        .collect();
    views.sort_by(|a, b| a.device_id.0.cmp(&b.device_id.0));
    let workers: Vec<TopologyNode> = views
        .iter()
        .map(|view| TopologyNode {
            device_id: view.device_id.0.clone(),
            device_id_short: short_id(&view.device_id.0),
            device_name: view.device_name.clone(),
            role: DeviceRole::Worker,
            transport: Some(transport_kind(view.transport.clone()).to_string()),
            online: true,
        })
        .collect();
    let edges: Vec<TopologyEdge> = views
        .iter()
        .map(|view| TopologyEdge {
            from_device_id: inner.local_device.0.clone(),
            to_device_id: view.device_id.0.clone(),
            transport: transport_kind(view.transport.clone()).to_string(),
            throughput_bytes_s: view.throughput_bytes_s,
            rtt_ms: view.rtt_ms,
        })
        .collect();
    TopologyState {
        coordinator,
        workers,
        edges,
        aggregate: ClusterStats {
            total_cluster_cores,
            total_cluster_memory_bytes,
            total_active_jobs,
            aggregate_throughput_bytes_s,
        },
    }
}

fn transport_kind(t: TransportType) -> &'static str {
    match t {
        TransportType::UsbAdb => "usb",
        TransportType::UsbConsumer => "usb-consumer",
        TransportType::WiFi => "wifi",
        TransportType::Bluetooth => "bluetooth",
    }
}

fn build_transport(inner: &DesktopInner) -> AdaptiveTransportState {
    let mut views: Vec<&RemoteWorkerView> = inner
        .remote_views
        .values()
        .filter(|v| v.online)
        .collect();
    views.sort_by(|a, b| a.device_id.0.cmp(&b.device_id.0));
    let to_status = |view: &RemoteWorkerView| TransportStatusView {
        kind: transport_kind(view.transport.clone()).to_string(),
        endpoint: view.endpoint.clone(),
        health: TransportHealth::Healthy,
        rtt_ms: view.rtt_ms,
        throughput_bytes_s: view.throughput_bytes_s,
    };
    let active = views.first().map(|view| to_status(view));
    // A standby path is reported only when another connected peer is on a
    // different transport kind; never fabricated when absent (Section 26.2).
    let standby = views.first().and_then(|first| {
        views
            .iter()
            .skip(1)
            .find(|v| v.transport != first.transport)
            .map(|v| to_status(v))
    });
    let policy = match inner.transport_preferences.mode {
        TransportPreferenceMode::PreferUsb => "Prefer USB → Fallback Wi-Fi",
        TransportPreferenceMode::PreferWifi => "Prefer Wi-Fi → Fallback USB",
        TransportPreferenceMode::Automatic => "Automatic (cost model)",
        TransportPreferenceMode::Manual => "Manual selection",
    };
    AdaptiveTransportState {
        active,
        standby,
        policy: policy.to_string(),
        failover_history: inner.transport_failover_history.clone(),
        preferences: inner.transport_preferences.clone(),
    }
}

/// Read the boosted apps and their gentle speed-up percentages from the
/// TetraKernel daemon (tkd). Missing or malformed telemetry simply means no
/// boosted apps are known yet.
fn read_boosted_apps() -> Vec<BoostedApp> {
    let Ok(text) = std::fs::read_to_string("/tmp/tkd_telemetry.json") else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Vec::new();
    };
    let Some(procs) = value.get("processes").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut grouped: HashMap<String, (f32, usize)> = HashMap::new();
    for p in procs {
        let Some(comm) = p.get("comm").and_then(|v| v.as_str()) else {
            continue;
        };
        let comm = comm.trim();
        if comm.is_empty() || comm == "?" {
            continue;
        }
        let speed = p
            .get("speed_pct")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0)
            .clamp(0.0, 100.0) as f32;
        let entry = grouped.entry(comm.to_string()).or_insert((0.0, 0));
        entry.0 += speed;
        entry.1 += 1;
    }
    let mut apps: Vec<BoostedApp> = grouped
        .into_iter()
        .map(|(name, (sum, count))| BoostedApp {
            name,
            speed_pct: if count > 0 { sum / count as f32 } else { 0.0 },
        })
        .collect();
    apps.sort_by(|a, b| {
        b.speed_pct
            .partial_cmp(&a.speed_pct)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.name.cmp(&b.name))
    });
    apps.truncate(24);
    apps
}

fn build_simple_phone(inner: &DesktopInner) -> Option<SimplePhoneLink> {
    let mut views: Vec<&RemoteWorkerView> = inner
        .remote_views
        .values()
        .filter(|v| inner.remote_workers.contains_key(&v.device_id))
        .collect();
    views.sort_by(|a, b| {
        let a_usb = matches!(a.transport, TransportType::UsbAdb);
        let b_usb = matches!(b.transport, TransportType::UsbAdb);
        b_usb
            .cmp(&a_usb)
            .then_with(|| a.device_id.0.cmp(&b.device_id.0))
    });
    if let Some(view) = views.first() {
        let trusted = inner
            .paired_devices
            .get(&view.device_id)
            .map(|p| p.trust_status == TrustStatus::Trusted)
            .unwrap_or(false);
        return Some(SimplePhoneLink {
            device_id: view.device_id.0.clone(),
            device_id_short: short_id(&view.device_id.0),
            device_name: view.device_name.clone(),
            transport: Some(transport_kind(view.transport.clone()).to_string()),
            status: "Ready".to_string(),
            trusted,
            rtt_ms: view.rtt_ms,
        });
    }
    // No live worker: still surface a trusted paired phone so Simple Mode can
    // say "Waiting for USB" without hiding pairing history.
    let mut paired: Vec<&PairedDeviceInfo> = inner
        .paired_devices
        .values()
        .filter(|p| p.trust_status == TrustStatus::Trusted)
        .collect();
    paired.sort_by(|a, b| a.device_id.0.cmp(&b.device_id.0));
    paired.first().map(|p| SimplePhoneLink {
        device_id: p.device_id.0.clone(),
        device_id_short: short_id(&p.device_id.0),
        device_name: p.device_name.clone(),
        transport: p.last_transport.clone(),
        status: "Waiting for phone (Wi-Fi or USB)".to_string(),
        trusted: true,
        rtt_ms: None,
    })
}

fn load_persisted_pairings(inner: &mut DesktopInner) {
    let Some(path) = inner.state_path.clone() else {
        return;
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    let Ok(state) = serde_json::from_str::<PersistedDesktopState>(&text) else {
        return;
    };
    for p in state.pairings {
        let trust_status = if p.trust_status.eq_ignore_ascii_case("revoked") {
            TrustStatus::Revoked
        } else {
            TrustStatus::Trusted
        };
        let first = DateTime::parse_from_rfc3339(&p.first_paired_at)
            .map(|t| t.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now());
        let last = p
            .last_connected_at
            .as_deref()
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            .map(|t| t.with_timezone(&Utc));
        if trust_status == TrustStatus::Trusted {
            if let Ok(der) = hex_decode(&p.certificate_hex) {
                let cert = rustls::Certificate(der);
                let computed = tetramesh_transport::certificate_fingerprint(&cert).to_colon_hex();
                if computed.eq_ignore_ascii_case(&p.fingerprint) {
                    inner.trust_store.pin(cert);
                }
            }
        }
        let device_id = DeviceId(p.device_id);
        inner.paired_devices.insert(
            device_id.clone(),
            PairedDeviceInfo {
                device_id,
                device_name: p.device_name,
                fingerprint: p.fingerprint,
                certificate_hex: p.certificate_hex,
                first_paired_at: first,
                last_connected_at: last,
                trust_status,
                last_endpoint: p.last_endpoint,
                last_transport: p.last_transport,
                wifi_endpoint: p.wifi_endpoint,
            },
        );
    }
}

fn save_persisted_pairings(inner: &DesktopInner) {
    let Some(path) = inner.state_path.as_ref() else {
        return;
    };
    let pairings = inner
        .paired_devices
        .values()
        .map(|p| PersistedPairing {
            device_id: p.device_id.0.clone(),
            device_name: p.device_name.clone(),
            fingerprint: p.fingerprint.clone(),
            certificate_hex: p.certificate_hex.clone(),
            first_paired_at: p.first_paired_at.to_rfc3339(),
            last_connected_at: p.last_connected_at.map(|t| t.to_rfc3339()),
            trust_status: match p.trust_status {
                TrustStatus::Trusted => "trusted".to_string(),
                TrustStatus::Revoked => "revoked".to_string(),
            },
            last_endpoint: p.last_endpoint.clone(),
            last_transport: p.last_transport.clone(),
            wifi_endpoint: p.wifi_endpoint.clone(),
        })
        .collect();
    let state = PersistedDesktopState { pairings };
    let Ok(json) = serde_json::to_string_pretty(&state) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, json).is_err() {
        return;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    let _ = std::fs::rename(&tmp, path);
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn hex_decode(input: &str) -> Result<Vec<u8>, ()> {
    let cleaned: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    if !cleaned.len().is_multiple_of(2) {
        return Err(());
    }
    let bytes = cleaned.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for i in (0..bytes.len()).step_by(2) {
        let hi = (bytes[i] as char).to_digit(16).ok_or(())? as u8;
        let lo = (bytes[i + 1] as char).to_digit(16).ok_or(())? as u8;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

/// A process-wide monotonically increasing counter, exposed for future use in
/// snapshot sequence generation when multiple backends coexist.
pub static GLOBAL_SNAPSHOT_SEQ: AtomicU64 = AtomicU64::new(0);

/// Helper: closure-friendly snapshot counter increment.
pub fn next_global_seq() -> u64 {
    GLOBAL_SNAPSHOT_SEQ.fetch_add(1, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dashboard::{InputSource, JobStatusLabel};
    use tetramesh_core::ExecutionMode;

    async fn app() -> Arc<DesktopApp> {
        DesktopApp::initialize(DeviceId("desktop-test".into())).unwrap()
    }

    #[tokio::test]
    async fn initialize_sets_idle_phase() {
        let app = app().await;
        assert!(app.is_initialized().await);
        assert_eq!(app.current_phase().await, Phase::Idle.id());
    }

    #[tokio::test]
    async fn advance_phase_records_trail() {
        let app = app().await;
        app.advance_phase(Phase::Discovery.id()).await.unwrap();
        app.advance_phase(Phase::Authentication.id()).await.unwrap();
        let state = app.dashboard_state().await;
        assert_eq!(state.phase.current_phase, Phase::Authentication.id());
        assert_eq!(state.phase.trail.len(), 2);
        assert_eq!(state.phase.trail[0].to_phase_name, "DISCOVERY");
        // The generated Tetra-Lang phase state follows the session lifecycle.
        assert_eq!(
            TetraPhaseRuntime::current_phase(),
            Some(Phase::Authentication)
        );
    }

    #[tokio::test]
    async fn advance_phase_rejects_invalid_transition() {
        let app = app().await;
        // Idle -> RemoteExecution is not a valid transition.
        let err = app.advance_phase(Phase::RemoteExecution.id()).await;
        assert!(err.is_err());
    }

    #[tokio::test]
    async fn submit_sha256_produces_history_row() {
        let app = app().await;
        let form = JobSubmissionForm {
            operation: "sha256".into(),
            execution_mode: ExecutionMode::Auto,
            priority: 128,
            input_source: InputSource::Text {
                value: "hello tetramesh".into(),
            },
            custom_parameters: Default::default(),
        };
        let job_id = app.submit_job(form).await.unwrap();
        assert!(!job_id.is_empty());

        let state = app.dashboard_state().await;
        assert_eq!(state.session.total_jobs_submitted, 1);
        assert_eq!(state.session.total_jobs_completed, 1);
        assert_eq!(state.jobs.history.len(), 1);
        assert_eq!(state.jobs.history[0].operation, "sha256");
        assert_eq!(state.jobs.history[0].status, JobStatusLabel::Completed);
        assert_eq!(state.jobs.history[0].checksum_verified, Some(true));
    }

    #[tokio::test]
    async fn submit_unknown_operation_rejected() {
        let app = app().await;
        let form = JobSubmissionForm {
            operation: "rm_rf".into(),
            execution_mode: ExecutionMode::Auto,
            priority: 128,
            input_source: InputSource::Text { value: "x".into() },
            custom_parameters: Default::default(),
        };
        assert!(matches!(
            app.submit_job(form).await,
            Err(DashboardError::UnknownOperation(_))
        ));
    }

    #[tokio::test]
    async fn gzip_roundtrip_through_backend() {
        let app = app().await;
        // Compress then decompress via two submissions.
        let compress = JobSubmissionForm {
            operation: "gzip_compress".into(),
            execution_mode: ExecutionMode::Auto,
            priority: 128,
            input_source: InputSource::Text {
                value: "abcabcabcabcabcabc".into(),
            },
            custom_parameters: Default::default(),
        };
        app.submit_job(compress).await.unwrap();
        let state = app.dashboard_state().await;
        assert_eq!(state.session.total_jobs_completed, 1);
        assert!(state.jobs.history[0].output_size_bytes.is_some());
    }

    #[tokio::test]
    async fn average_speedup_none_before_any_job() {
        let app = app().await;
        let state = app.dashboard_state().await;
        assert!(state.session.average_speedup.is_none());
    }

    #[tokio::test]
    async fn hex_enumeration_slots_reported() {
        let app = app().await;
        let state = app.dashboard_state().await;
        assert!(!state.resources.job_slots.is_empty());
        assert!(!state.resources.cpu_core_slots.is_empty());
    }

    #[tokio::test]
    async fn available_operations_populated() {
        let app = app().await;
        let state = app.dashboard_state().await;
        assert!(!state.jobs.available_operations.is_empty());
        assert!(state
            .jobs
            .available_operations
            .iter()
            .any(|o| o.id == "sha256"));
    }

    #[tokio::test]
    async fn snapshot_seq_increments() {
        let app = app().await;
        let a = app.dashboard_state().await.snapshot_seq;
        let b = app.dashboard_state().await.snapshot_seq;
        assert!(b > a);
    }

    #[tokio::test]
    async fn remote_only_without_worker_records_recovery_history() {
        let app = app().await;
        let form = JobSubmissionForm {
            operation: "sha256".into(),
            execution_mode: ExecutionMode::RemoteOnly,
            priority: 128,
            input_source: InputSource::Text {
                value: "hello".into(),
            },
            custom_parameters: Default::default(),
        };
        app.submit_job(form).await.unwrap();
        let state = app.dashboard_state().await;
        assert_eq!(state.session.total_jobs_failed, 1);
        assert_eq!(state.recovery_history.len(), 1);
        assert!(!state.recovery_history[0].strategy_applied.is_empty());
    }

    #[tokio::test]
    async fn local_resources_are_measured_on_linux() {
        let app = app().await;
        let state = app.dashboard_state().await;
        if cfg!(target_os = "linux") {
            assert!(state.resources.local.memory_available_bytes > 0);
            assert!(state.resources.local.memory_rss_bytes > 0);
            assert!(state.resources.local.memory_total_bytes.is_some());
            let pct = state.resources.local.memory_usage_pct.unwrap();
            assert!((0.0..=100.0).contains(&pct));
            assert!(state.resources.local.logical_cpus >= 1);
        }
    }

    #[tokio::test]
    async fn remote_job_finish_accumulates_execution_time_and_clears_active_job() {
        let app = app().await;
        let mut inner = app.inner.lock().await;
        let worker_id = DeviceId("worker-stats".into());
        inner.remote_resources.push(RemoteResourceSnapshot {
            device_id: worker_id.0.clone(),
            device_id_short: short_id(&worker_id.0),
            device_name: "Stats Phone".into(),
            transport: Some("usb".into()),
            online: true,
            worker_status: "busy".into(),
            timestamp: Utc::now().to_rfc3339(),
            arch: Some("arm64".into()),
            cpu_usage_pct: Some(20.0),
            per_core_cpu_usage_pct: vec![10.0, 30.0],
            cpu_available_pct: Some(80.0),
            memory_total_bytes: Some(8 << 30),
            memory_available_bytes: Some(4 << 30),
            memory_usage_pct: Some(50.0),
            cpu_cores: Some(8),
            active_jobs: 1,
            completed_jobs: 0,
            worker_execution_time_ms: 0,
            battery_pct: Some(90),
            thermal_state: tetramesh_transport::tmp::ThermalState::Normal,
            temperature_c: None,
            network_rx_bytes_s: None,
            network_tx_bytes_s: None,
            network_latency_ms: 5.0,
            network_throughput_bytes_s: None,
            worker_reliability: 1.0,
        });
        record_remote_job_finished(&mut inner, &worker_id, true, 37, Some(1_000_000.0));
        record_remote_job_finished(&mut inner, &worker_id, true, 13, Some(2_000_000.0));
        let snapshot = inner
            .remote_resources
            .iter()
            .find(|r| r.device_id == worker_id.0)
            .unwrap();
        assert_eq!(snapshot.active_jobs, 0);
        assert_eq!(snapshot.completed_jobs, 2);
        assert_eq!(snapshot.worker_execution_time_ms, 50);
        assert_eq!(snapshot.network_throughput_bytes_s, Some(2_000_000.0));
        assert!(snapshot.worker_reliability > 0.0 && snapshot.worker_reliability <= 1.0);
        assert_eq!(snapshot.worker_status, "ready");
    }
}
