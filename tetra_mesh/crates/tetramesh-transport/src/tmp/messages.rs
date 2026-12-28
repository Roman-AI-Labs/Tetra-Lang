//! TetraMesh Protocol (TMP) implementation
//!
//! Implements the binary, message-oriented protocol serialised with MessagePack
//! as described in Section 13 of the TetraMesh Architecture document.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tetramesh_core::{DeviceId, JobId, ResourceBudget, SessionId};
use uuid::Uuid;

// Re-export core identifier/category/transport types that appear on the TMP wire.
pub use tetramesh_core::{OperationCategory, OperationId, TransportType};

/// Current TMP protocol version (Section 14.7).
pub const TMP_PROTOCOL_VERSION: u8 = 1;

/// TMP message structure
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TmpMessage {
    pub header: TmpHeader,
    pub body: TmpBody,
}

/// TMP message header
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TmpHeader {
    pub version: u8,
    pub message_id: Uuid,
    pub correlation_id: Option<Uuid>,
    pub timestamp: chrono::DateTime<chrono::Utc>,
    pub sender_id: DeviceId,
    pub recipient_id: DeviceId,
    pub session_id: SessionId,
    pub phase_id: u32,
    pub sequence_number: u64,
    pub flags: TmpFlags,
}

bitflags::bitflags! {
    /// TMP message flags
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct TmpFlags: u8 {
        const NONE = 0x00;
        const COMPRESSED = 0x01;
        const PRIORITY = 0x02;
        const EXPECT_REPLY = 0x04;
        const IS_REPLY = 0x08;
        const IS_RETRY = 0x10;
        const LAST_IN_BATCH = 0x20;
        const MULTICAST = 0x40;
    }
}

impl Serialize for TmpFlags {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_u8(self.bits())
    }
}

impl<'de> Deserialize<'de> for TmpFlags {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let bits = u8::deserialize(deserializer)?;
        TmpFlags::from_bits(bits).ok_or_else(|| serde::de::Error::custom("invalid TmpFlags"))
    }
}

/// TMP message body variants
///
/// The variant sizes differ (e.g. `Hello` carries a full `DeviceInfo` while
/// `Heartbeat` carries two scalars). Boxing the large payloads would change the
/// MessagePack wire representation, so the enum is kept flat and the size lint
/// is allowed deliberately (Section 14).
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum TmpBody {
    // Connection lifecycle
    Hello { device_info: DeviceInfo },
    HelloAck { device_id: DeviceId, session_id: SessionId },
    Goodbye { reason: DisconnectReason },

    // Authentication
    Authenticate { device_id: DeviceId, nonce: [u8; 32] },
    AuthenticateAck { signature: Vec<u8> },

    // Capability exchange
    CapabilitiesRequest { nonce: [u8; 32] },
    CapabilitiesResponse { capabilities: DeviceCapabilities, signature: Vec<u8> },

    // Job management
    JobSubmit { job: JobPayload },
    JobAccept { job_id: JobId, estimated_completion_ms: u64 },
    JobReject { job_id: JobId, reason: RejectionReason },
    JobProgress { job_id: JobId, progress_pct: f32 },
    JobResult { job_id: JobId, result: JobResultPayload },
    JobCancel { job_id: JobId, reason: String },

    // Health monitoring
    Heartbeat { sequence: u64, timestamp: chrono::DateTime<chrono::Utc> },
    HeartbeatAck { sequence: u64, timestamp: chrono::DateTime<chrono::Utc> },

    // Resource telemetry
    ResourceUpdate { metrics: ResourceMetrics },
    ResourceRequest {},
    ResourceResponse { metrics: ResourceMetrics },

    // Mesh network management
    MeshJoin { network_id: uuid::Uuid, node_id: DeviceId },
    MeshLeave { node_id: DeviceId, reason: String },
    MeshBroadcast { message: Vec<u8>, ttl: u8 },
    MeshRouteUpdate { routes: HashMap<DeviceId, Vec<DeviceId>> },

    // Error reporting
    Error { error_code: ErrorCode, message: String, details: Option<Vec<u8>> },
}

/// Device capabilities structure
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceCapabilities {
    pub device_id: DeviceId,
    pub arch: Architecture,
    pub cpu_cores: u8,
    pub cpu_frequency_mhz: u32,
    pub memory_total_bytes: u64,
    pub memory_available_bytes: u64,
    pub gpu_vendor: Option<String>,
    pub gpu_model: Option<String>,
    pub supported_operations: std::collections::HashSet<OperationId>,
    pub tetra_runtime_version: String,
    pub tetrakernel_available: bool,
    pub tetrakernel_version: Option<String>,
    pub avx2_support: bool,
    pub neon_support: bool,
    pub shizuku_available: bool,
    pub shizuku_mode: Option<ShizukuMode>,
    pub transport_preferences: Vec<TransportType>,
    pub network_interfaces: Vec<NetworkInterface>,
    pub battery_pct: Option<u8>,
    pub thermal_state: ThermalState,
    pub platform: Platform,
    pub platform_version: String,
    pub session_capabilities: HashMap<String, serde_json::Value>,
}

/// Architecture types
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Architecture {
    X86_64,
    ARM64,
    ARM32,
}

/// Shizuku mode
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShizukuMode {
    Standard,
    Advanced,
    Degraded,
}

/// Network interface
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkInterface {
    pub name: String,
    pub ip_addresses: Vec<String>,
}

/// Thermal state
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThermalState {
    Normal,
    Warming,
    Throttling,
    Critical,
}

/// Platform types
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Platform {
    Windows,
    Linux,
    Android,
}

/// Serde adapter for large byte buffers: MessagePack `bin` instead of an
/// array of integers (much smaller and faster for matrix/job payloads).
mod bytes_vec {
    use serde::de::{self, Visitor};
    use serde::{Deserializer, Serializer};
    use std::fmt;

    pub fn serialize<S: Serializer>(bytes: &Vec<u8>, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bytes(bytes)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
        struct BytesVisitor;
        impl<'de> Visitor<'de> for BytesVisitor {
            type Value = Vec<u8>;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a byte string")
            }
            fn visit_bytes<E: de::Error>(self, v: &[u8]) -> Result<Vec<u8>, E> {
                Ok(v.to_vec())
            }
            fn visit_byte_buf<E: de::Error>(self, v: Vec<u8>) -> Result<Vec<u8>, E> {
                Ok(v)
            }
            fn visit_seq<A: de::SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<u8>, A::Error> {
                let mut out = Vec::with_capacity(seq.size_hint().unwrap_or(0));
                while let Some(b) = seq.next_element::<u8>()? {
                    out.push(b);
                }
                Ok(out)
            }
        }
        deserializer.deserialize_byte_buf(BytesVisitor)
    }
}

/// Job payload
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobPayload {
    pub job_id: JobId,
    pub operation: OperationId,
    #[serde(with = "bytes_vec")]
    pub input_data: Vec<u8>,
    pub resource_budget: ResourceBudget,
    pub priority: u8,
    pub execution_deadline: std::time::Duration,
    pub retry_budget: u8,
}

/// Job result payload
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobResultPayload {
    #[serde(with = "bytes_vec")]
    pub data: Vec<u8>,
    pub checksum: [u8; 32],
    pub execution_time_ms: u64,
}

/// Resource metrics reported by a worker in TMP `ResourceResponse` /
/// `ResourceUpdate` messages.
///
/// Every measurement is optional: a worker that cannot read a metric on its
/// platform (for example restricted Android procfs or unavailable thermal
/// sensors) reports `None` / an empty vector instead of inventing a value
/// (Section 26.2 rule 1). New fields carry `#[serde(default)]` so older peers
/// that omit them still decode cleanly. Values are sanitised and bounded on the
/// coordinator side before display.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ResourceMetrics {
    /// Aggregate CPU utilisation in percent (0-100), measured from two
    /// `/proc/stat` samples; `None` when unavailable or not yet sampled.
    #[serde(default)]
    pub cpu_usage_pct: Option<f32>,
    /// Per-logical-core CPU utilisation in percent (0-100), in core order.
    /// Empty when per-core sampling is unavailable.
    #[serde(default)]
    pub per_core_cpu_usage_pct: Vec<f32>,
    /// Total device memory in bytes, when readable.
    #[serde(default)]
    pub memory_total_bytes: Option<u64>,
    /// Available device memory in bytes, when readable.
    #[serde(default)]
    pub memory_available_bytes: Option<u64>,
    /// Memory utilisation in percent (used / total), when readable.
    #[serde(default)]
    pub memory_usage_pct: Option<f32>,
    /// Measured network receive rate in bytes/second, when available.
    #[serde(default)]
    pub network_rx_bytes_s: Option<f64>,
    /// Measured network transmit rate in bytes/second, when available.
    #[serde(default)]
    pub network_tx_bytes_s: Option<f64>,
    /// Battery percentage 0-100, when available.
    #[serde(default)]
    pub battery_pct: Option<u8>,
    /// Android public-API thermal state, when available.
    #[serde(default)]
    pub thermal_state: Option<ThermalState>,
    /// Device temperature in degrees Celsius when a readable sensor or the
    /// public battery-temperature broadcast supplies it; `None` otherwise.
    #[serde(default)]
    pub temperature_c: Option<f32>,
    /// Jobs currently executing on the worker.
    #[serde(default)]
    pub active_jobs: u32,
    /// Jobs completed by the worker since it started.
    #[serde(default)]
    pub completed_jobs: u64,
    /// Jobs failed on the worker since it started.
    #[serde(default)]
    pub failed_jobs: u64,
    /// Cumulative worker execution time in milliseconds.
    #[serde(default)]
    pub execution_time_ms: u64,
}

/// Disconnect reason
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DisconnectReason {
    UserInitiated,
    Timeout,
    ProtocolError,
    SecurityViolation,
    ResourceExhaustion,
}

/// Rejection reason
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RejectionReason {
    Overloaded,
    UnsupportedOperation,
    ResourceExceeded,
    InvalidInput,
    PermissionDenied,
}

/// Error codes
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ErrorCode {
    VersionMismatch,
    AuthFailed,
    SequenceGap,
    InvalidMessage,
    OperationUnknown,
    ResourceExceeded,
    WorkerOverloaded,
    Timeout,
    ChecksumMismatch,
    SessionExpired,
    TransportError,
    ShizukuUnavailable,
    PermissionDenied,
    MeshError,
    TransportUnavailable,
}

/// Device information for transport
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub device_id: DeviceId,
    pub device_name: String,
    pub platform: Platform,
    pub platform_version: String,
}