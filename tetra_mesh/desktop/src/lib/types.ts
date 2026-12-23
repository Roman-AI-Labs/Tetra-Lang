// TypeScript mirror of the Rust dashboard model
// (crates/tetramesh-desktop/src/dashboard.rs, Sections 26-32).
//
// Every field that the backend may leave genuinely unknown is typed as
// `... | null` so the UI can render an explicit "Unknown" state
// (Section 26.2 rule 1, Section 27.2). The UI must never fabricate a value.

export type DeviceRole = "coordinator" | "worker" | "both";

export type JobStatusLabel =
  | "queued"
  | "dispatched"
  | "executing"
  | "completed"
  | "failed"
  | "cancelled";

export type OperationCategory =
  | "LinearAlgebra"
  | "Cryptography"
  | "Compression"
  | "ImageProcessing"
  | "DataTransform"
  | "Scientific"
  | "AIMLPreprocessing"
  | "Custom";

export type ExecutionMode =
  | "LocalOnly"
  | "RemoteOnly"
  | "Auto"
  | "Balanced"
  | "Performance"
  | "BatterySaver"
  | "ThermalSafe"
  | { Custom: string };

export type ThermalState = "Normal" | "Warming" | "Throttling" | "Critical";

export type TrustStatus = "trusted" | "revoked";

export type TransportHealth = "healthy" | "degraded" | "failed";

export type TransportPreferenceMode =
  | "prefer_usb"
  | "prefer_wifi"
  | "automatic"
  | "manual";

export interface SessionStats {
  session_id: string;
  session_duration_ms: number;
  role: DeviceRole | null;
  total_jobs_submitted: number;
  total_jobs_completed: number;
  total_jobs_failed: number;
  total_bytes_transferred: number;
  total_cpu_time_local_ms: number;
  total_cpu_time_remote_ms: number;
  /** Measured average speedup; null until at least one job completes. */
  average_speedup: number | null;
  peak_memory_usage_bytes: number;
  worker_count: number;
  workers_connected: number;
  /** Aggregate cluster stats (Section 34.7); null when not measured. */
  total_cluster_cores: number | null;
  total_cluster_memory_bytes: number | null;
  total_active_jobs: number;
  aggregate_throughput_bytes_s: number | null;
}

export interface PhaseTrailEntry {
  from_phase: number;
  to_phase: number;
  to_phase_name: string;
  at: string;
  duration_ms: number | null;
}

export interface PhaseDetail {
  id: number;
  name: string;
  entered_at: string | null;
  duration_ms: number | null;
  transitions: number[];
  fold_handles_active: number;
  errors: string[];
}

export interface PhaseExplorerState {
  current_phase: number;
  current_phase_name: string;
  trail: PhaseTrailEntry[];
  phases: PhaseDetail[];
}

export interface LocalResourceSnapshot {
  timestamp: string;
  cpu_usage_pct: number;
  cpu_usage_system_pct: number;
  memory_rss_bytes: number;
  memory_available_bytes: number;
  active_jobs: number;
  queued_jobs: number;
  network_rx_bytes_s: number;
  network_tx_bytes_s: number;
  uptime_ms: number;
}

export interface RemoteResourceSnapshot {
  device_id: string;
  device_id_short: string;
  timestamp: string;
  cpu_available_pct: number | null;
  memory_available_bytes: number;
  cpu_cores: number | null;
  active_jobs: number;
  battery_pct?: number;
  thermal_state: ThermalState;
  network_latency_ms: number;
  network_throughput_bytes_s: number | null;
  worker_reliability: number;
}

export interface ResourceMonitorState {
  local: LocalResourceSnapshot;
  remotes: RemoteResourceSnapshot[];
  /** Hex-enumerated CPU core slots (Section 29.5). */
  cpu_core_slots: boolean[];
  job_slots: boolean[];
}

export interface JobRow {
  job_id: string;
  job_id_short: string;
  operation: string;
  category: OperationCategory;
  execution_mode: ExecutionMode;
  status: JobStatusLabel;
  progress_pct: number | null;
  duration_ms: number | null;
  speedup: number | null;
  worker: string | null;
  submitted_at: string;
  input_size_bytes: number;
  output_size_bytes: number | null;
  checksum_verified: boolean | null;
}

export interface SpeedupPoint {
  at: string;
  speedup: number;
}

export interface OperationSummary {
  id: string;
  display_name: string;
  category: OperationCategory;
  max_input_size_bytes: number | null;
}

export interface WorkloadControlState {
  queue: JobRow[];
  history: JobRow[];
  speedup_series: SpeedupPoint[];
  available_operations: OperationSummary[];
}

export interface PeerView {
  device_id: string;
  device_id_short: string;
  device_name: string;
  role: DeviceRole;
  transport: string | null;
  rtt_ms: number | null;
  online: boolean;
}

export interface PairingRecord {
  device_id: string;
  device_id_short: string;
  device_name: string;
  first_paired_at: string;
  last_connected_at: string | null;
  trust_status: TrustStatus;
}

export interface RecoveryHistoryEntry {
  timestamp: string;
  failure_class: string;
  failure_source: string;
  affected_jobs: string[];
  strategy_applied: string;
  outcome: string;
  duration_ms: number;
}

export interface ConnectionControlState {
  peers: PeerView[];
  pairing_history: PairingRecord[];
}

export interface TransportStatusView {
  kind: string;
  endpoint: string;
  health: TransportHealth;
  rtt_ms: number | null;
  throughput_bytes_s: number | null;
}

export interface FailoverEvent {
  at: string;
  from: string;
  to: string;
  reason: string;
}

export interface TransportPreferences {
  mode: TransportPreferenceMode;
  automatic_failover: boolean;
  reconnect_usb: boolean;
  failover_notification: boolean;
}

export interface AdaptiveTransportState {
  active: TransportStatusView | null;
  standby: TransportStatusView | null;
  policy: string;
  failover_history: FailoverEvent[];
  preferences: TransportPreferences;
}

export interface TopologyNode {
  device_id: string;
  device_id_short: string;
  device_name: string;
  role: DeviceRole;
  transport: string | null;
  online: boolean;
}

export interface TopologyEdge {
  from_device_id: string;
  to_device_id: string;
  transport: string;
  throughput_bytes_s: number | null;
  rtt_ms: number | null;
}

export interface ClusterStats {
  total_cluster_cores: number | null;
  total_cluster_memory_bytes: number | null;
  total_active_jobs: number;
  aggregate_throughput_bytes_s: number | null;
}

export interface TopologyState {
  coordinator: TopologyNode;
  workers: TopologyNode[];
  edges: TopologyEdge[];
  aggregate: ClusterStats;
}

export interface TetrakernelStatus {
  available: boolean;
  version: string | null;
  library_path: string | null;
  features: string[];
  kill_switch_active: boolean;
}

export interface DashboardState {
  session: SessionStats;
  phase: PhaseExplorerState;
  resources: ResourceMonitorState;
  jobs: WorkloadControlState;
  connections: ConnectionControlState;
  transport: AdaptiveTransportState;
  topology: TopologyState;
  tetrakernel: TetrakernelStatus;
  recovery_history: RecoveryHistoryEntry[];
  snapshot_seq: number;
  generated_at: string;
  desktop_version: string;
}

export interface InputSource {
  kind: "text" | "data_uri" | "file";
  value?: string;
  path?: string;
}

export interface JobSubmissionForm {
  operation: string;
  execution_mode: ExecutionMode;
  priority: number;
  input_source: InputSource;
  custom_parameters: Record<string, unknown>;
}

export interface TetraMeshConfig {
  device_id: string;
  device_name?: string | null;
}

export interface InitializeResponse {
  session_id: string;
  device_id: string;
  phase: number;
  desktop_version: string;
}
