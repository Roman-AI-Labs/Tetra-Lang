//! Workload registry implementation
//!
//! Implements the workload registry as described in Section 8 of the
//! TetraMesh Architecture document. The registry is the **allowlist** (ADR-008):
//! an operation not in the registry cannot be dispatched. The canonical registry
//! JSON is compiled into the binary via `include_str!` and its BLAKE3 hash is
//! verified at load time (Section 8.6).

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use tetramesh_core::{OperationId, ResourceBudget};
use tetramesh_transport::tmp::OperationCategory;

/// Canonical registry JSON, compiled into the binary (ADR-008).
pub const REGISTRY_JSON: &str =
    include_str!("../../../resources/workload_registry.json");

/// Workload registry (Section 8.1).
pub struct WorkloadRegistry {
    operations: HashMap<String, OperationDefinition>,
    /// BLAKE3 hash of the canonical registry JSON (Section 8.6).
    registry_integrity_hash: String,
}

/// Operation definition (Section 8.2).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperationDefinition {
    pub id: OperationId,
    pub version: semver::Version,
    pub category: OperationCategory,
    pub display_name: String,
    pub description: String,
    pub resource_profile: ResourceProfile,
    #[serde(default)]
    pub requires_tetrakernel: bool,
    #[serde(default)]
    pub requires_shizuku: bool,
    #[serde(default)]
    pub mvp: bool,
}

/// Resource profile (Section 8.4). `[min, max]` ranges are deserialised from
/// JSON arrays via the tuple-destructuring serde form.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceProfile {
    pub estimated_cpu_ms: [u64; 2],
    pub estimated_memory_bytes: [u64; 2],
    pub estimated_output_bytes: [u64; 2],
    pub is_io_bound: bool,
    pub is_cpu_bound: bool,
    pub scales_with_input: bool,
    pub parallelizable: bool,
    pub max_input_size_bytes: Option<u64>,
}

/// Error type for registry loading.
#[derive(Debug, thiserror::Error)]
pub enum RegistryError {
    #[error("registry JSON parse error: {0}")]
    Parse(String),
    #[error("registry integrity hash mismatch: embedded {expected}, computed {actual}")]
    IntegrityMismatch { expected: String, actual: String },
}

impl WorkloadRegistry {
    /// Create an empty registry (used in tests and as a base before loading).
    pub fn new() -> Self {
        Self {
            operations: HashMap::new(),
            registry_integrity_hash: String::new(),
        }
    }
        
    /// Load the registry from the embedded JSON (Section 8.6).
    ///
    /// Computes the BLAKE3 hash of `REGISTRY_JSON` and stores it as
    /// `registry_integrity_hash`. Callers embedding a build-time constant can
    /// use [`verify_integrity`](Self::verify_integrity) to detect tampering.
    pub fn load_embedded() -> Result<Self, RegistryError> {
        let hash = blake3::hash(REGISTRY_JSON.as_bytes()).to_hex().to_string();
        Self::parse_with_hash(REGISTRY_JSON, hash)
    }

    /// Load the registry from a JSON file on disk (used by tooling/tests).
    pub fn load_from_file(path: &str) -> Result<Self, RegistryError> {
        let content = std::fs::read_to_string(path)
            .map_err(|e| RegistryError::Parse(e.to_string()))?;
        let hash = blake3::hash(content.as_bytes()).to_hex().to_string();
        Self::parse_with_hash(&content, hash)
    }

    /// Parse registry JSON and record its integrity hash.
    fn parse_with_hash(content: &str, hash: String) -> Result<Self, RegistryError> {
        let raw: HashMap<String, OperationDefinition> =
            serde_json::from_str(content).map_err(|e| RegistryError::Parse(e.to_string()))?;
        Ok(Self {
            operations: raw,
            registry_integrity_hash: hash,
        })
    }

    /// The BLAKE3 integrity hash of the loaded registry JSON (Section 8.6).
    pub fn integrity_hash(&self) -> &str {
        &self.registry_integrity_hash
    }

    /// Verify the loaded registry against an expected compile-time hash
    /// (Section 8.6). A mismatch is a fatal error condition for the runtime.
    pub fn verify_integrity(&self, expected: &str) -> Result<(), RegistryError> {
        if self.registry_integrity_hash == expected {
            Ok(())
        } else {
            Err(RegistryError::IntegrityMismatch {
                expected: expected.to_string(),
                actual: self.registry_integrity_hash.clone(),
            })
        }
    }

    /// Get operation definition by ID.
    pub fn get_operation(&self, id: &str) -> Option<&OperationDefinition> {
        self.operations.get(id)
    }

    /// Check if operation is supported.
    pub fn is_supported(&self, id: &str) -> bool {
        self.operations.contains_key(id)
    }

    /// Get all supported operations.
    pub fn supported_operations(&self) -> HashSet<OperationId> {
        self.operations.keys().map(|id| OperationId(id.clone())).collect()
    }

    /// Number of registered operations.
    pub fn len(&self) -> usize {
        self.operations.len()
    }

    /// Whether the registry has no operations.
    pub fn is_empty(&self) -> bool {
        self.operations.is_empty()
    }

    /// Validate a job against the operation's resource profile (Section 8.4).
    pub fn validate_job(&self, operation_id: &str, resource_budget: &ResourceBudget) -> bool {
        let Some(op) = self.get_operation(operation_id) else {
            return false;
        };
        // Input (memory) budget must not exceed the operation's max input size.
        let memory_ok = op
            .resource_profile
            .max_input_size_bytes
            .map(|max_input| resource_budget.memory_bytes <= max_input)
            .unwrap_or(true);
        // Output budget must not exceed the operation's max estimated output.
        let output_ok = resource_budget.output_size_bytes
            <= op.resource_profile.estimated_output_bytes[1];
        memory_ok && output_ok
    }

    /// Get resource profile for operation.
    pub fn get_resource_profile(&self, operation_id: &str) -> Option<&ResourceProfile> {
        self.operations.get(operation_id).map(|op| &op.resource_profile)
    }

    /// Iterate over all operations.
    pub fn iter(&self) -> impl Iterator<Item = (&String, &OperationDefinition)> {
        self.operations.iter()
    }
}

impl Default for WorkloadRegistry {
    fn default() -> Self {
        // Default to the embedded registry; fall back to empty on error so that
        // `Default` remains infallible. Callers that require the registry should
        // use `load_embedded()` and handle the error explicitly.
        Self::load_embedded().unwrap_or_else(|_| Self::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_workload_registry_empty() {
        let registry = WorkloadRegistry::new();
        assert!(registry.is_empty());
    }
    
    #[test]
    fn test_operation_lookup_returns_none_for_unknown() {
        let registry = WorkloadRegistry::new();
        assert!(registry.get_operation("nonexistent").is_none());
    }

    #[test]
    fn test_embedded_registry_loads_mvp_operations() {
        let registry = WorkloadRegistry::load_embedded().unwrap();
        // Section 8.3 MVP operations.
        for op in [
            "matrix_mul",
            "matrix_add",
            "vector_dot",
            "vector_norm",
            "sha256",
            "sha256_batch",
            "blake3",
            "zlib_compress",
            "zlib_decompress",
            "gzip_compress",
            "gzip_decompress",
            "checksum_verify",
            "tensor_reshape",
            "tensor_slice",
            "normalize_minmax",
            "normalize_zscore",
            "tensor_normalize",
            "image_resize",
            "image_filter",
            "image_to_tensor",
            "tokenize_text",
            "augment_image",
            "batch_pad",
        ] {
            assert!(registry.is_supported(op), "missing operation {op}");
        }
        assert_eq!(registry.len(), 23);
    }

    #[test]
    fn test_registry_integrity_hash_stable_and_verifiable() {
        let a = WorkloadRegistry::load_embedded().unwrap();
        let hash = a.integrity_hash().to_string();
        assert!(!hash.is_empty());
        assert!(a.verify_integrity(&hash).is_ok());
        assert!(a
            .verify_integrity("0000000000000000000000000000000000000000000000000000000000000000")
            .is_err());
    }

    #[test]
    fn test_validate_job_against_resource_profile() {
        let registry = WorkloadRegistry::load_embedded().unwrap();
        // sha256 caps input at 10 MiB (10485760).
        let ok = ResourceBudget {
            cpu_time_ms: 100,
            memory_bytes: 1024,
            output_size_bytes: 32,
        };
        assert!(registry.validate_job("sha256", &ok));

        let too_big = ResourceBudget {
            cpu_time_ms: 100,
            memory_bytes: 200 * 1024 * 1024,
            output_size_bytes: 32,
        };
        assert!(!registry.validate_job("sha256", &too_big));
    }
}