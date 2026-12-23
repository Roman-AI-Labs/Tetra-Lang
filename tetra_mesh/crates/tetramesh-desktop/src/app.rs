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
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use tokio::sync::Mutex;

use tetramesh_core::{
    job_phase_key, DeviceId, Job, JobError, JobId, JobState, OperationId, Phase,
    PhaseBoundHandle, ResourceBudget, SessionId, TetraPhaseRuntime,
};
use tetramesh_runtime::{RecoveryManager, WorkloadExecutor};
use tetramesh_scheduler::scheduler::SchedulingTarget;
use tetramesh_scheduler::{
    CapabilityBroker, DistributionStrategy, PhaseLinkScheduler, QueuePolicy, WorkloadRegistry,
};
use tetramesh_transport::tmp::{
    DeviceCapabilities, DeviceInfo as TmpDeviceInfo, JobPayload, Platform as TmpPlatform, TmpBody,
    TransportType,
};
use tetramesh_transport::{
    DeviceIdentity, PairingPayload, TlsConfig, TmpChannel, TrustStore,
};

use crate::dashboard::{
    phase_name, short_id, AdaptiveTransportState, ClusterStats, ConnectionControlState,
    DashboardError, DashboardState, DeviceRole, FailoverEvent, JobRow, JobStatusLabel,
    JobSubmissionForm, LocalResourceSnapshot, OperationSummary, PairingRecord, PeerView,
    PhaseDetail, PhaseExplorerState, PhaseTrailEntry, RecoveryHistoryEntry,
    RemoteResourceSnapshot, ResourceMonitorState, SessionStats, SpeedupPoint, TetrakernelStatus,
    TopologyEdge, TopologyNode, TopologyState, TransportHealth, TransportPreferenceMode,
    TransportPreferences, TransportStatusView, TrustStatus, WorkloadControlState,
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
}

struct PairedDeviceInfo {
    device_id: DeviceId,
    device_name: String,
    fingerprint: String,
    first_paired_at: DateTime<Utc>,
    last_connected_at: Option<DateTime<Utc>>,
    trust_status: TrustStatus,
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
}

struct RemoteJobOutcome {
    data: Vec<u8>,
    checksum: [u8; 32],
    execution_time_ms: u64,
    distributed_wall_ms: f64,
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
        let identity = DeviceIdentity::generate(&local_device.0)
            .map_err(|e| DashboardError::Runtime(format!("identity generation: {e}")))?;

        let app = DesktopApp {
            inner: Mutex::new(DesktopInner {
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
            }),
        };
        Ok(Arc::new(app))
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
                info.trust_status = TrustStatus::Trusted;
            })
            .or_insert_with(|| PairedDeviceInfo {
                device_id: device_id.clone(),
                device_name: payload.device_name.clone(),
                fingerprint: fp,
                first_paired_at: now,
                last_connected_at: None,
                trust_status: TrustStatus::Trusted,
            });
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

        let remote_worker = Arc::new(Mutex::new(RemoteWorker { channel }));

        let mut inner = self.inner.lock().await;
        // Enforce the star-topology maximum active worker count (Section 34.3)
        // before mutating any connection/dashboard state.
        inner
            .scheduler
            .try_register_worker(expected_device_id.clone(), capabilities.clone())
            .await
            .map_err(|e| DashboardError::Runtime(format!("register worker: {e}")))?;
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
                transport,
                endpoint: addr.to_string(),
                rtt_ms: Some(rtt_ms),
                throughput_bytes_s: None,
            },
        );
        if let Some(info) = inner.paired_devices.get_mut(expected_device_id) {
            info.last_connected_at = Some(Utc::now());
        }
        let now = Utc::now().to_rfc3339();
        let snapshot = RemoteResourceSnapshot {
            device_id: expected_device_id.0.clone(),
            device_id_short: short_id(&expected_device_id.0),
            timestamp: now,
            cpu_available_pct: None,
            memory_available_bytes: capabilities.memory_available_bytes,
            cpu_cores: Some(capabilities.cpu_cores as u32),
            active_jobs: 0,
            battery_pct: capabilities.battery_pct,
            thermal_state: capabilities.thermal_state.clone(),
            network_latency_ms: rtt_ms,
            network_throughput_bytes_s: None,
            worker_reliability: 1.0,
        };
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

        // Ask the PhaseLink scheduler for a target (local vs remote).
        let target = {
            let inner = self.inner.lock().await;
            match inner.scheduler.schedule_jobs().await {
                Ok(decisions) => decisions
                    .into_iter()
                    .find(|d| d.job_id == job_id)
                    .map(|d| d.target)
                    .unwrap_or(SchedulingTarget::Reject {
                        reason: "job was not scheduled".into(),
                    }),
                Err(e) => SchedulingTarget::Reject { reason: e },
            }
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
                        let inner = self.inner.lock().await;
                        inner
                            .scheduler
                            .record_remote_outcome(
                                operation,
                                &worker_id,
                                outcome.distributed_wall_ms,
                                false,
                            )
                            .await;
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
                        let inner = self.inner.lock().await;
                        inner
                            .scheduler
                            .record_remote_outcome(
                                operation,
                                &worker_id,
                                outcome.distributed_wall_ms,
                                false,
                            )
                            .await;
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
                        let inner = self.inner.lock().await;
                        inner
                            .scheduler
                            .record_remote_outcome(
                                operation,
                                &worker_id,
                                outcome.distributed_wall_ms,
                                false,
                            )
                            .await;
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
                    let inner = self.inner.lock().await;
                    inner
                        .scheduler
                        .record_remote_outcome(operation, &worker_id, 0.0, false)
                        .await;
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
        let connected = inner.remote_views.len() as u32;

        // Aggregate cluster statistics (Section 34.7, M15). Only report values
        // when every contributing source is measured (Section 26.2).
        let local_cores = resources.cpu_core_slots.len() as u32;
        let total_cluster_cores = if resources
            .remotes
            .iter()
            .all(|r| r.cpu_cores.is_some())
        {
            Some(
                local_cores
                    + resources
                        .remotes
                        .iter()
                        .filter_map(|r| r.cpu_cores)
                        .sum::<u32>(),
            )
        } else {
            None
        };
        let total_cluster_memory_bytes = if resources.local.memory_available_bytes > 0 {
            Some(
                resources.local.memory_available_bytes
                    + resources
                        .remotes
                        .iter()
                        .map(|r| r.memory_available_bytes)
                        .sum::<u64>(),
            )
        } else {
            None
        };
        let total_active_jobs = resources.local.active_jobs as u32
            + resources
                .remotes
                .iter()
                .map(|r| r.active_jobs as u32)
                .sum::<u32>();
        let aggregate_throughput_bytes_s = if !resources.remotes.is_empty()
            && resources
                .remotes
                .iter()
                .all(|r| r.network_throughput_bytes_s.is_some())
        {
            Some(
                resources
                    .remotes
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

        DashboardState {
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

fn build_resources(inner: &mut DesktopInner) -> ResourceMonitorState {
    // Real process/system measurements from procfs on Linux (Section 29.2).
    let sample = inner.telemetry.sample();
    if sample.memory_rss_bytes > inner.peak_memory_bytes {
        inner.peak_memory_bytes = sample.memory_rss_bytes;
    }
    let active_jobs = inner
        .queue
        .iter()
        .filter(|r| {
            matches!(
                r.status,
                JobStatusLabel::Executing | JobStatusLabel::Dispatched
            )
        })
        .count();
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
        active_jobs,
        queued_jobs,
        network_rx_bytes_s: sample.network_rx_bytes_s,
        network_tx_bytes_s: sample.network_tx_bytes_s,
        uptime_ms: inner.started_at.elapsed().as_millis() as u64,
    };

    // Hex-enumeration (Section 29.5): a slot grid, never an aggregate percentage.
    let core_count = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, 16);
    let job_slot_count = 4usize.max(core_count.min(8));
    let used = inner.queue.len().min(job_slot_count);
    let mut job_slots = vec![false; job_slot_count];
    for slot in job_slots.iter_mut().take(used) {
        *slot = true;
    }
    let cpu_core_slots = vec![true; core_count];

    ResourceMonitorState {
        local,
        remotes: inner.remote_resources.clone(),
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
            online: true,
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
    let mut views: Vec<&RemoteWorkerView> = inner.remote_views.values().collect();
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
    let mut views: Vec<&RemoteWorkerView> = inner.remote_views.values().collect();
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
        }
    }
}
