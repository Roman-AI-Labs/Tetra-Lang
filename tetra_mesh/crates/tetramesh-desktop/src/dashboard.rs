//! PhaseLink Dashboard data model (Sections 26-31).
//!
//! These types are the JSON-serialisable contract between the Rust backend and
//! the React/TypeScript frontend (Section 26.4). They are modelled directly on
//! the architecture's struct definitions:
//!
//! - `SessionStats`    — Section 27.2
//! - `LocalResourceSnapshot` / `RemoteResourceSnapshot` — Sections 29.2-29.3
//! - `JobSubmissionForm` — Section 30.2
//! - Job queue / history rows — Sections 27.1, 30.3
//! - Phase trail — Sections 26.3, 28.4
//! - Connection / transport panels — Sections 31.3-31.4, 32.2
//!
//! Design principle (Section 26.2): every field is backed by measured data.
//! Fields that may be genuinely unknown are `Option<T>` and serialise to `null`
//! so the frontend can render an explicit "Unknown" state (Section 27.2).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Duration;
use tetramesh_core::{DeviceId, ExecutionMode, JobId, JobState, OperationCategory};
use tetramesh_transport::tmp::ThermalState;

/// Device role within a session (Section 27.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceRole {
    Coordinator,
    Worker,
    Both,
}

/// The full dashboard state, returned by the `get_dashboard_state` Tauri command
/// (Section 24.3). This is the single snapshot the frontend renders from.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardState {
    /// Simple Mode summary (default home screen; Advanced keeps full details).
    pub simple: SimpleModeState,
    /// Session summary (Section 27.2).
    pub session: SessionStats,
    /// Phase lifecycle header and trail (Sections 26.3, 28).
    pub phase: PhaseExplorerState,
    /// Local + remote resource metrics (Section 29).
    pub resources: ResourceMonitorState,
    /// Job queue and recent job history (Sections 27.1, 30.3).
    pub jobs: WorkloadControlState,
    /// Connected peers and pairing history (Section 31).
    pub connections: ConnectionControlState,
    /// Adaptive transport manager panel (Section 32).
    pub transport: AdaptiveTransportState,
    /// Live coordinator/worker topology and aggregate cluster stats (Section 34.7, M15).
    pub topology: TopologyState,
    /// Optional TetraKernel acceleration status (Section 23).
    pub tetrakernel: TetrakernelStatus,
    /// Last measured local/remote/combined distributed benchmark report.
    #[serde(default)]
    pub benchmark: BenchmarkReport,
    /// Recovery audit history (Section 33.7 / M12).
    pub recovery_history: Vec<RecoveryHistoryEntry>,
    /// Monotonic snapshot sequence, so the frontend can detect stale polls.
    pub snapshot_seq: u64,
    /// Wall-clock time the snapshot was produced (RFC 3339).
    pub generated_at: String,
    /// The desktop backend version.
    pub desktop_version: String,
}

/// Simple Mode summary for the default home screen.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimpleModeState {
    /// Master "Auto-Boost & Share" toggle (ON by default).
    pub auto_boost_share: bool,
    /// Single "Pause Sharing" kill-switch state (inverse of auto_boost_share).
    pub sharing_paused: bool,
    /// Plain-English status: "Sharing automatically" / "Paused".
    pub status_line: String,
    /// Connected phone/worker summary for the Phone Link card.
    pub phone: Option<SimplePhoneLink>,
    /// Combined measured cores across local + online workers (None if unknown).
    pub total_cores: Option<u32>,
    /// Combined measured memory across local + online workers (None if unknown).
    pub total_memory_bytes: Option<u64>,
    /// Apps currently boosted by TetraKernel (from tkd telemetry), with their
    /// gently reported speed-up percentage.
    #[serde(default)]
    pub boosted_apps: Vec<BoostedApp>,
    /// Number of tasks sent from this PC to the connected phone.
    #[serde(default)]
    pub tasks_to_phone: u64,
    /// Number of tasks received by this PC from the connected phone.
    #[serde(default)]
    pub tasks_from_phone: u64,
    /// Local desktop warmup result summary (honest warmup/transform timing).
    pub warmup_summary: Option<String>,
    /// Local desktop warmup ratio, when measured.
    pub warmup_ratio: Option<f64>,
    /// Number of online workers contributing resources.
    pub online_workers: u32,
    /// Most recent Boost Both summary (desktop warmup + phone job).
    #[serde(default)]
    pub last_boost_summary: Option<String>,
    /// RFC 3339 timestamp of the most recent Boost Both.
    #[serde(default)]
    pub last_boost_at: Option<String>,
    /// Whether the last PC -> phone boost job succeeded.
    #[serde(default)]
    pub last_phone_boost_ok: Option<bool>,
    /// Round-trip time of the last successful PC -> phone boost job.
    #[serde(default)]
    pub last_phone_boost_ms: Option<f64>,
}

/// One boosted application shown in Simple Mode.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoostedApp {
    pub name: String,
    /// Average measured/estimated speed-up percentage for this app.
    pub speed_pct: f32,
}

/// Phone Link card entry for Simple Mode.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimplePhoneLink {
    pub device_id: String,
    pub device_id_short: String,
    pub device_name: String,
    pub transport: Option<String>,
    pub status: String,
    pub trusted: bool,
    pub rtt_ms: Option<f64>,
}

/// Session statistics (Section 27.2).
///
/// Field names mirror the architecture struct exactly so the TypeScript types
/// generated from the same document line up.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SessionStats {
    pub session_id: String,
    pub session_duration_ms: u64,
    pub role: Option<DeviceRole>,
    pub total_jobs_submitted: u64,
    pub total_jobs_completed: u64,
    pub total_jobs_failed: u64,
    pub total_bytes_transferred: u64,
    pub total_cpu_time_local_ms: u64,
    pub total_cpu_time_remote_ms: u64,
    /// Measured average speedup (Section 1.6 / 27.3). `None` until at least one
    /// job has completed; the frontend shows "waiting for data" (Section 26.2).
    pub average_speedup: Option<f64>,
    pub peak_memory_usage_bytes: u64,
    pub worker_count: u32,
    pub workers_connected: u32,
    /// Aggregate cluster statistics (Section 34.7, M15). Unknown values stay
    /// `None` rather than fabricated.
    pub total_cluster_cores: Option<u32>,
    pub total_cluster_memory_bytes: Option<u64>,
    pub total_active_jobs: u32,
    pub aggregate_throughput_bytes_s: Option<f64>,
}

/// Phase Explorer panel state (Sections 26.3, 28).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhaseExplorerState {
    /// Numeric id of the current phase (0-9).
    pub current_phase: u32,
    /// Human-readable phase name (e.g. `REMOTE_EXECUTION`).
    pub current_phase_name: String,
    /// Ordered transition trail, most recent last (Section 28.4).
    pub trail: Vec<PhaseTrailEntry>,
    /// Each phase's entry timestamp / duration, keyed by phase id (Section 28.3).
    pub phases: Vec<PhaseDetail>,
}

/// One entry in the persistent transition trail (Section 28.4).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhaseTrailEntry {
    pub from_phase: u32,
    pub to_phase: u32,
    pub to_phase_name: String,
    pub at: String,
    /// Time spent in `from_phase` before transitioning (ms), if known.
    pub duration_ms: Option<u64>,
}

/// Detail for a single phase (Section 28.3).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhaseDetail {
    pub id: u32,
    pub name: String,
    /// Entry timestamp, or `None` if not yet reached.
    pub entered_at: Option<String>,
    pub duration_ms: Option<u64>,
    /// Valid next phases (from the phase engine).
    pub transitions: Vec<u32>,
    /// Fold handles active in this phase (Section 28.3 "phase-scoped data").
    pub fold_handles_active: u32,
    /// Errors observed in this phase.
    pub errors: Vec<String>,
}

/// Resource Monitor panel state (Section 29).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceMonitorState {
    pub local: LocalResourceSnapshot,
    pub remotes: Vec<RemoteResourceSnapshot>,
    /// Explicit local/remote/cluster summary so remote Android CPU cores are
    /// never presented as local Linux scheduler-managed processors.
    pub cluster: ClusterSummary,
    /// Hex-enumerated CPU core slots (Section 29.5), e.g. `[1,1,0,0]`.
    pub cpu_core_slots: Vec<bool>,
    /// Hex-enumerated job slots, e.g. `[true, true, false, false]`.
    pub job_slots: Vec<bool>,
}

/// Cluster resource summary distinguishing local, remote, and total reported
/// capacity. Only online workers contribute; missing values stay `None`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClusterSummary {
    /// Logical CPUs available to the local Linux host.
    pub local_logical_cpus: u32,
    /// Sum of reported logical CPUs across online remote workers.
    pub remote_logical_cpus: Option<u32>,
    /// Local + remote reported logical CPUs when every online worker reported.
    pub total_reported_cluster_cpus: Option<u32>,
    /// Number of online remote devices.
    pub connected_remote_devices: u32,
    /// Online workers currently able to accept jobs (ready/busy, not throttled).
    pub available_worker_capacity: u32,
    /// Remote jobs currently executing across online workers.
    pub active_distributed_jobs: u32,
    pub local_memory_available_bytes: Option<u64>,
    pub remote_memory_available_bytes: Option<u64>,
    pub total_reported_cluster_memory_bytes: Option<u64>,
}

/// Local resource metrics (Section 29.2).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalResourceSnapshot {
    pub timestamp: String,
    pub cpu_usage_pct: f32,
    pub cpu_usage_system_pct: f32,
    pub memory_rss_bytes: u64,
    pub memory_available_bytes: u64,
    /// Local physical memory total, when procfs supplied it.
    pub memory_total_bytes: Option<u64>,
    /// Local memory utilisation percentage (used / total), when measured.
    pub memory_usage_pct: Option<f32>,
    pub active_jobs: usize,
    pub queued_jobs: usize,
    pub network_rx_bytes_s: f64,
    pub network_tx_bytes_s: f64,
    pub uptime_ms: u64,
    /// Logical CPUs visible to the local host scheduler.
    pub logical_cpus: u32,
}

/// Remote resource metrics (Section 29.3).
///
/// All values are honest user-space measurements reported by the remote worker
/// or observed by the coordinator. Remote logical CPUs are **not** local Linux
/// CPUs and never appear in local CPU slots.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteResourceSnapshot {
    pub device_id: String,
    /// Truncated device id for display (Section 26.2 rule 5: PII never shown).
    pub device_id_short: String,
    pub device_name: String,
    /// `"usb"`, `"usb-consumer"`, `"wifi"`, or `"bluetooth"` when known.
    pub transport: Option<String>,
    /// Whether a live authenticated TMP channel is currently connected.
    pub online: bool,
    /// `"ready"`, `"busy"`, `"throttled"`, or `"offline"`.
    pub worker_status: String,
    pub timestamp: String,
    /// Worker CPU architecture reported in capability negotiation.
    pub arch: Option<String>,
    /// Aggregate CPU utilisation percentage (0-100), when measured.
    pub cpu_usage_pct: Option<f32>,
    /// Per-logical-core utilisation percentages (0-100), empty if unavailable.
    pub per_core_cpu_usage_pct: Vec<f32>,
    /// Derived idle percentage for compatibility (`100 - cpu_usage_pct`).
    pub cpu_available_pct: Option<f32>,
    /// Total device memory in bytes, when reported.
    pub memory_total_bytes: Option<u64>,
    pub memory_available_bytes: Option<u64>,
    /// Memory utilisation percentage (used / total), when measured.
    pub memory_usage_pct: Option<f32>,
    /// Worker logical CPU count reported in capability negotiation, if known.
    pub cpu_cores: Option<u32>,
    /// Current remote jobs executing on this worker.
    pub active_jobs: usize,
    /// Jobs completed by this worker in the coordinator session/history.
    pub completed_jobs: u64,
    /// Cumulative worker execution time in milliseconds.
    pub worker_execution_time_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub battery_pct: Option<u8>,
    pub thermal_state: ThermalState,
    /// Device temperature in °C when available; `None` renders as Unavailable.
    pub temperature_c: Option<f32>,
    /// Measured worker network receive rate in bytes/second, when reported.
    pub network_rx_bytes_s: Option<f64>,
    /// Measured worker network transmit rate in bytes/second, when reported.
    pub network_tx_bytes_s: Option<f64>,
    /// Measured control-plane round-trip latency in milliseconds.
    pub network_latency_ms: f64,
    /// `None` until throughput is actually measured (Section 26.2 rule 1).
    pub network_throughput_bytes_s: Option<f64>,
    pub worker_reliability: f64,
}

/// Workload Control Centre panel state (Sections 27.1, 30).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkloadControlState {
    /// Live queue (Section 30.3).
    pub queue: Vec<JobRow>,
    /// Recent job history, most recent first (Section 27.4). Bounded to 50.
    pub history: Vec<JobRow>,
    /// Rolling speedup series for the performance graph (Section 27.3).
    pub speedup_series: Vec<SpeedupPoint>,
    /// Operations available for the submission form dropdown (Section 30.2).
    pub available_operations: Vec<OperationSummary>,
}

/// A single job row in the queue or history table.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobRow {
    pub job_id: String,
    pub job_id_short: String,
    pub operation: String,
    pub category: OperationCategory,
    pub execution_mode: ExecutionMode,
    pub status: JobStatusLabel,
    /// Progress 0-100 for executing jobs, else `None`.
    pub progress_pct: Option<f32>,
    pub duration_ms: Option<u64>,
    /// Measured speedup for completed jobs, else `None`.
    pub speedup: Option<f64>,
    /// Assigned worker short id, `"local"`, or `None` when pending.
    pub worker: Option<String>,
    pub submitted_at: String,
    pub input_size_bytes: u64,
    pub output_size_bytes: Option<u64>,
    /// Result verification outcome (Section 30.4), once completed.
    pub checksum_verified: Option<bool>,
}

/// Status label for a job row, derived from [`JobState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStatusLabel {
    Queued,
    Dispatched,
    Executing,
    Completed,
    Failed,
    Cancelled,
}

impl From<&JobState> for JobStatusLabel {
    fn from(state: &JobState) -> Self {
        match state {
            JobState::Queued => JobStatusLabel::Queued,
            JobState::Dispatched { .. } => JobStatusLabel::Dispatched,
            JobState::Executing { .. } => JobStatusLabel::Executing,
            JobState::Completed { .. } => JobStatusLabel::Completed,
            JobState::Failed { .. } => JobStatusLabel::Failed,
            JobState::Cancelled => JobStatusLabel::Cancelled,
        }
    }
}

/// A point on the rolling speedup chart (Section 27.3).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeedupPoint {
    pub at: String,
    pub speedup: f64,
}

/// Summary of an operation for the submission dropdown (Section 30.2).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperationSummary {
    pub id: String,
    pub display_name: String,
    pub category: OperationCategory,
    pub max_input_size_bytes: Option<u64>,
}

/// Connection Control Centre panel state (Section 31).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionControlState {
    pub peers: Vec<PeerView>,
    pub pairing_history: Vec<PairingRecord>,
}

/// A connected peer (Section 31.3).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeerView {
    pub device_id: String,
    pub device_id_short: String,
    pub device_name: String,
    pub role: DeviceRole,
    /// `"usb"` or `"wifi"`, or `None` when offline.
    pub transport: Option<String>,
    pub rtt_ms: Option<f64>,
    pub online: bool,
}

/// A pairing-history entry (Section 31.5).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairingRecord {
    /// Full device id used by the revoke command; the UI displays only the
    /// truncated `device_id_short` (Section 26.2 rule 5).
    #[serde(default)]
    pub device_id: String,
    pub device_id_short: String,
    pub device_name: String,
    pub first_paired_at: String,
    pub last_connected_at: Option<String>,
    pub trust_status: TrustStatus,
}

/// Trust status for a paired device (Section 31.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustStatus {
    Trusted,
    Revoked,
}

/// Adaptive Transport Manager panel state (Section 32).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdaptiveTransportState {
    pub active: Option<TransportStatusView>,
    pub standby: Option<TransportStatusView>,
    /// Human-readable policy, e.g. `"Prefer USB → Fallback Wi-Fi"`.
    pub policy: String,
    pub failover_history: Vec<FailoverEvent>,
    pub preferences: TransportPreferences,
}

/// Live status of one transport (Section 32.2).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransportStatusView {
    pub kind: String,
    pub endpoint: String,
    pub health: TransportHealth,
    pub rtt_ms: Option<f64>,
    pub throughput_bytes_s: Option<f64>,
}

/// Transport health indicator (Section 31.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransportHealth {
    Healthy,
    Degraded,
    Failed,
}

/// Live multi-device topology (Section 34.7, M15).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopologyState {
    pub coordinator: TopologyNode,
    pub workers: Vec<TopologyNode>,
    pub edges: Vec<TopologyEdge>,
    pub aggregate: ClusterStats,
}

/// A node in the star topology (Section 34.2).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopologyNode {
    pub device_id: String,
    pub device_id_short: String,
    pub device_name: String,
    pub role: DeviceRole,
    pub transport: Option<String>,
    pub online: bool,
}

/// A coordinator → worker edge with transport metadata (Section 34.7).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopologyEdge {
    pub from_device_id: String,
    pub to_device_id: String,
    pub transport: String,
    pub throughput_bytes_s: Option<f64>,
    pub rtt_ms: Option<f64>,
}

/// Aggregate cluster statistics (Section 34.7).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClusterStats {
    pub total_cluster_cores: Option<u32>,
    pub total_cluster_memory_bytes: Option<u64>,
    pub total_active_jobs: u32,
    pub aggregate_throughput_bytes_s: Option<f64>,
}

/// TetraKernel integration status shown in the dashboard (Section 23).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TetrakernelStatus {
    pub available: bool,
    pub version: Option<String>,
    pub library_path: Option<String>,
    pub features: Vec<String>,
    pub kill_switch_active: bool,
}

/// One measured benchmark repetition (all fields measured; no estimates).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BenchmarkSample {
    pub run: u32,
    pub local_ms: f64,
    pub remote_wall_ms: f64,
    pub remote_worker_exec_ms: u64,
    pub remote_local_baseline_ms: u64,
    pub remote_submit_wall_ms: f64,
    pub remote_checksum_verified: bool,
    pub combined_total_ms: f64,
    pub combined_local_half_exec_ms: f64,
    pub combined_remote_wall_ms: f64,
    pub combined_remote_worker_exec_ms: u64,
    pub combined_verification_ms: f64,
    pub combined_matches_local: bool,
}

/// Reproducible distributed benchmark visibility (Section 38).
///
/// Fields stay `None` until a real benchmark run has measured them; the UI
/// never substitutes synthetic performance numbers.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BenchmarkReport {
    pub timestamp: Option<String>,
    pub workload: Option<String>,
    pub matrix_size: Option<u32>,
    pub runs: Option<u32>,
    pub local_median_ms: Option<f64>,
    pub remote_median_ms: Option<f64>,
    pub combined_median_ms: Option<f64>,
    pub remote_worker_exec_median_ms: Option<f64>,
    pub remote_local_baseline_median_ms: Option<f64>,
    pub remote_dispatch_transfer_overhead_median_ms: Option<f64>,
    pub combined_local_half_median_ms: Option<f64>,
    pub combined_remote_wall_median_ms: Option<f64>,
    pub combined_remote_worker_exec_median_ms: Option<f64>,
    pub combined_verification_median_ms: Option<f64>,
    pub combined_orchestration_overhead_median_ms: Option<f64>,
    pub speedup_remote: Option<f64>,
    pub speedup_combined: Option<f64>,
    pub remote_checksum_verified: Option<bool>,
    pub combined_matches_local: Option<bool>,
    pub worker_device_id: Option<String>,
    pub worker_device_name: Option<String>,
    pub transport: Option<String>,
    pub telemetry_cpu_pct: Option<f32>,
    pub telemetry_memory_usage_pct: Option<f32>,
    pub telemetry_temperature_c: Option<f32>,
    pub telemetry_battery_pct: Option<u8>,
    pub telemetry_thermal_state: Option<ThermalState>,
    pub samples: Vec<BenchmarkSample>,
    pub notes: Vec<String>,
}

/// A recovery audit entry surfaced in the dashboard "Recovery History" tab
/// (Section 33.7 / M12).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecoveryHistoryEntry {
    pub timestamp: String,
    pub failure_class: String,
    pub failure_source: String,
    pub affected_jobs: Vec<String>,
    pub strategy_applied: String,
    pub outcome: String,
    pub duration_ms: u64,
}

/// A failover event (Section 32.2).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FailoverEvent {
    pub at: String,
    pub from: String,
    pub to: String,
    pub reason: String,
}

/// User transport preferences (Section 32.3).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransportPreferences {
    pub mode: TransportPreferenceMode,
    pub automatic_failover: bool,
    pub reconnect_usb: bool,
    pub failover_notification: bool,
}

impl Default for TransportPreferences {
    fn default() -> Self {
        Self {
            mode: TransportPreferenceMode::Automatic,
            automatic_failover: true,
            reconnect_usb: true,
            failover_notification: true,
        }
    }
}

/// Transport preference selection (Section 32.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransportPreferenceMode {
    PreferUsb,
    PreferWifi,
    Automatic,
    Manual,
}

/// The job submission form payload sent from the frontend (Section 30.2).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobSubmissionForm {
    pub operation: String,
    pub execution_mode: ExecutionMode,
    pub priority: u8,
    pub input_source: InputSource,
    #[serde(default)]
    pub custom_parameters: HashMap<String, serde_json::Value>,
}

/// Where the job input comes from (Section 30.2).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum InputSource {
    /// Raw text input.
    Text { value: String },
    /// Base64-encoded binary data URI.
    DataUri { value: String },
    /// A file path chosen via the native file dialog.
    File { path: String },
}

impl InputSource {
    /// Resolve the input to raw bytes.
    pub fn resolve(&self) -> Result<Vec<u8>, DashboardError> {
        match self {
            InputSource::Text { value } => Ok(value.as_bytes().to_vec()),
            InputSource::DataUri { value } => {
                let payload = value
                    .split_once(',')
                    .map(|(_, b)| b)
                    .unwrap_or(value.as_str());
                base64_decode(payload)
                    .map_err(|e| DashboardError::InvalidInput(format!("invalid data URI: {e}")))
            }
            InputSource::File { path } => std::fs::read(path)
                .map_err(|e| DashboardError::InvalidInput(format!("cannot read input file: {e}"))),
        }
    }
}

/// Errors surfaced to the frontend, mirroring the stringly-typed Tauri command
/// error channel (Section 24.3).
#[derive(Debug, thiserror::Error)]
pub enum DashboardError {
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("operation not allowlisted: {0}")]
    UnknownOperation(String),
    #[error("queue is at capacity")]
    QueueFull,
    #[error("runtime error: {0}")]
    Runtime(String),
    #[error("not initialised")]
    NotInitialised,
}

/// Truncate a device/job id for display (Section 26.2 rule 5). Keeps the first
/// four and last two characters: `a1b2…x9`.
pub fn short_id(id: &str) -> String {
    let cleaned: String = id.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if cleaned.len() <= 6 {
        return cleaned;
    }
    let head: String = cleaned.chars().take(4).collect();
    let tail: String = cleaned
        .chars()
        .rev()
        .take(2)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("{head}\u{2026}{tail}")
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

/// Decode standard base64 (no external dependency; the data-URI path is small).
fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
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

/// Duration -> milliseconds helper used throughout the dashboard model.
pub fn duration_ms(d: Duration) -> u64 {
    d.as_millis() as u64
}

/// Derive a [`JobRow`] display row from a job and its state.
pub fn job_row(
    job: &tetramesh_core::Job,
    status: JobStatusLabel,
    progress_pct: Option<f32>,
    duration_ms: Option<u64>,
    speedup: Option<f64>,
    worker: Option<String>,
) -> JobRow {
    JobRow {
        job_id: job.job_id.0.to_string(),
        job_id_short: short_id(&job.job_id.0.to_string()),
        operation: job.operation.0.clone(),
        category: job.metadata.category.clone(),
        execution_mode: ExecutionMode::Auto,
        status,
        progress_pct,
        duration_ms,
        speedup,
        worker,
        submitted_at: job.created_at.to_rfc3339(),
        input_size_bytes: job.resource_budget.memory_bytes,
        output_size_bytes: None,
        checksum_verified: None,
    }
}

/// Convenience: short id for a [`DeviceId`].
pub fn short_device_id(id: &DeviceId) -> String {
    short_id(&id.0)
}

/// Convenience: short id for a [`JobId`].
pub fn short_job_id(id: &JobId) -> String {
    short_id(&id.0.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_id_truncates_long_ids() {
        let s = short_id("a1b2c3d4e5f6x9");
        assert!(s.starts_with("a1b2"));
        assert!(s.ends_with("x9"));
        assert!(s.contains('\u{2026}'));
    }

    #[test]
    fn short_id_keeps_short_ids_intact() {
        assert_eq!(short_id("abcd"), "abcd");
    }

    #[test]
    fn short_id_strips_non_alnum() {
        // UUIDs have dashes; dashes are stripped before truncation.
        // "a1b2-c3d4" -> "a1b2c3d4" (8 chars) -> "a1b2…d4".
        assert_eq!(short_id("a1b2-c3d4"), "a1b2\u{2026}d4");
    }

    #[test]
    fn short_id_strips_dashes_then_keeps_short() {
        // After stripping the dash this is exactly 6 chars, so it is returned
        // intact (no ellipsis).
        assert_eq!(short_id("a1b2-c3"), "a1b2c3");
    }

    #[test]
    fn phase_names_cover_all_ids() {
        for id in 0..=9 {
            assert_ne!(phase_name(id), "UNKNOWN");
        }
        assert_eq!(phase_name(6), "REMOTE_EXECUTION");
        assert_eq!(phase_name(99), "UNKNOWN");
    }

    #[test]
    fn input_source_text_resolves() {
        let src = InputSource::Text {
            value: "hello".into(),
        };
        assert_eq!(src.resolve().unwrap(), b"hello");
    }

    #[test]
    fn input_source_data_uri_decodes_base64() {
        // "TetraMesh" base64 is "VGV0cmFNZXNo".
        let src = InputSource::DataUri {
            value: "data:text/plain;base64,VGV0cmFNZXNo".into(),
        };
        assert_eq!(src.resolve().unwrap(), b"TetraMesh");
    }

    #[test]
    fn base64_decode_handles_padding() {
        assert_eq!(base64_decode("YQ==").unwrap(), b"a");
        assert_eq!(base64_decode("YWJj").unwrap(), b"abc");
    }

    #[test]
    fn status_label_maps_from_job_state() {
        assert_eq!(
            JobStatusLabel::from(&JobState::Queued),
            JobStatusLabel::Queued
        );
        assert_eq!(
            JobStatusLabel::from(&JobState::Cancelled),
            JobStatusLabel::Cancelled
        );
    }

    #[test]
    fn dashboard_state_serialises_to_json() {
        let state = DashboardState {
            simple: SimpleModeState {
                auto_boost_share: true,
                sharing_paused: false,
                status_line: "Sharing automatically".into(),
                phone: None,
                total_cores: None,
                total_memory_bytes: None,
                boosted_apps: Vec::new(),
                tasks_to_phone: 0,
                tasks_from_phone: 0,
                warmup_summary: None,
                warmup_ratio: None,
                online_workers: 0,
                last_boost_summary: None,
                last_boost_at: None,
                last_phone_boost_ok: None,
                last_phone_boost_ms: None,
            },
            session: SessionStats::default(),
            phase: PhaseExplorerState {
                current_phase: 0,
                current_phase_name: phase_name(0).to_string(),
                trail: vec![],
                phases: vec![],
            },
            resources: ResourceMonitorState {
                local: LocalResourceSnapshot {
                    timestamp: "now".into(),
                    cpu_usage_pct: 0.0,
                    cpu_usage_system_pct: 0.0,
                    memory_rss_bytes: 0,
                    memory_available_bytes: 0,
                    memory_total_bytes: None,
                    memory_usage_pct: None,
                    active_jobs: 0,
                    queued_jobs: 0,
                    network_rx_bytes_s: 0.0,
                    network_tx_bytes_s: 0.0,
                    uptime_ms: 0,
                    logical_cpus: 1,
                },
                remotes: vec![],
                cluster: ClusterSummary::default(),
                cpu_core_slots: vec![],
                job_slots: vec![],
            },
            jobs: WorkloadControlState {
                queue: vec![],
                history: vec![],
                speedup_series: vec![],
                available_operations: vec![],
            },
            connections: ConnectionControlState {
                peers: vec![],
                pairing_history: vec![],
            },
            transport: AdaptiveTransportState {
                active: None,
                standby: None,
                policy: "Automatic".into(),
                failover_history: vec![],
                preferences: TransportPreferences::default(),
            },
            topology: TopologyState {
                coordinator: TopologyNode {
                    device_id: "local".into(),
                    device_id_short: "local".into(),
                    device_name: "Local".into(),
                    role: DeviceRole::Coordinator,
                    transport: None,
                    online: true,
                },
                workers: vec![],
                edges: vec![],
                aggregate: ClusterStats {
                    total_cluster_cores: None,
                    total_cluster_memory_bytes: None,
                    total_active_jobs: 0,
                    aggregate_throughput_bytes_s: None,
                },
            },
            tetrakernel: TetrakernelStatus::default(),
            benchmark: BenchmarkReport::default(),
            recovery_history: vec![],
            snapshot_seq: 0,
            generated_at: "now".into(),
            desktop_version: "0.1.0".into(),
        };
        let json = serde_json::to_string(&state).unwrap();
        assert!(json.contains("current_phase_name"));
        assert!(json.contains("REMOTE_EXECUTION").eq(&false) || json.contains("IDLE"));
    }
}
