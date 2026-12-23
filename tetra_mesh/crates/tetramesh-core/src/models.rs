//! Core data models for TetraMesh
//!
//! These models correspond to Section 35 of the TetraMesh Architecture document.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Device identifier - UUID v4
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DeviceId(pub String);

/// Worker identifier - identifies a device acting as a worker in a session
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WorkerId(pub DeviceId);

/// Semantic version type (re-exported for scheduling/registry use)
pub type SemVer = String;

/// Device information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub device_id: DeviceId,
    pub device_name: String,
    pub device_model: String,
    pub platform: Platform,
    pub platform_version: String,
    pub tetra_runtime_version: SemVer,
}

/// Platform types
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Platform {
    Windows,
    Linux,
    Android,
}

/// Session identifier
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SessionId(pub Uuid);

/// Session state
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SessionState {
    Active,
    Closing,
    Closed,
    Failed,
}

/// Session configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionConfig {
    pub execution_mode: ExecutionMode,
    pub transport_preference: TransportType,
    pub max_workers: u8,
    pub session_timeout: std::time::Duration,
    pub heartbeat_interval: std::time::Duration,
}

/// Session
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub session_id: SessionId,
    pub coordinator_id: DeviceId,
    pub created_at: Timestamp,
    pub current_phase: u32,
    pub phase_history: Vec<PhaseTransition>,
    pub workers: Vec<WorkerId>,
    pub state: SessionState,
    pub config: SessionConfig,
}

/// Execution modes
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExecutionMode {
    LocalOnly,
    RemoteOnly,
    Auto,
    Balanced,
    Performance,
    BatterySaver,
    ThermalSafe,
    Custom(String),
}

/// Transport types
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TransportType {
    UsbAdb,
    UsbConsumer,
    WiFi,
    Bluetooth,
}

/// Job identifier
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct JobId(pub Uuid);

/// Job state
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum JobState {
    Queued,
    Dispatched { worker: String, dispatched_at: DateTime<Utc> },
    Executing { progress: Option<f32> },
    Completed { result: JobResult },
    Failed { error: JobError, retries: u8 },
    Cancelled,
}

/// Job result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobResult {
    pub data: Vec<u8>,
    pub checksum: [u8; 32],
    pub execution_time_ms: u64,
}

/// Job error
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum JobError {
    WorkerReject(String),
    NetworkTimeout,
    ChecksumMismatch,
    InvalidInput,
    ResourceExhaustion,
    Unknown(String),
}

impl std::fmt::Display for JobError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            JobError::WorkerReject(reason) => write!(f, "worker rejected job: {reason}"),
            JobError::NetworkTimeout => write!(f, "network timeout"),
            JobError::ChecksumMismatch => write!(f, "output checksum mismatch"),
            JobError::InvalidInput => write!(f, "invalid input"),
            JobError::ResourceExhaustion => write!(f, "resource exhausted"),
            JobError::Unknown(msg) => write!(f, "unknown error: {msg}"),
        }
    }
}

impl std::error::Error for JobError {}

/// Expected output schema for a job (versioned, validated at the protocol layer)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutputSchema {
    pub schema_id: String,
    pub version: SemVer,
    pub schema: serde_json::Value,
}

/// Job metadata
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobMetadata {
    pub category: OperationCategory,
    pub tags: Vec<String>,
    pub user_label: Option<String>,
}

/// Operation categories
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum OperationCategory {
    LinearAlgebra,
    Cryptography,
    Compression,
    ImageProcessing,
    DataTransform,
    Scientific,
    AIMLPreprocessing,
    Custom,
}

/// Resource budget
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceBudget {
    pub cpu_time_ms: u64,
    pub memory_bytes: u64,
    pub output_size_bytes: u64,
}

/// Phase transition record
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhaseTransition {
    pub from_phase: u32,
    pub to_phase: u32,
    pub timestamp: DateTime<Utc>,
    pub reason: String,
}

/// Timestamp type
pub type Timestamp = DateTime<Utc>;

/// Operation identifier
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct OperationId(pub String);

/// A unit of distributable work submitted to the fabric (Section 35.4).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    pub job_id: JobId,
    pub session_id: SessionId,
    pub phase_id: u32,
    pub originating_device: DeviceId,
    pub assigned_worker: Option<WorkerId>,
    pub operation: OperationId,
    pub input_checksum: [u8; 32],
    pub expected_output_schema: OutputSchema,
    pub priority: u8,
    pub resource_budget: ResourceBudget,
    pub execution_deadline: std::time::Duration,
    pub retry_budget: u8,
    pub state: JobState,
    pub created_at: Timestamp,
    pub phase_trail: Vec<PhaseTransition>,
    pub metadata: JobMetadata,
}
