## 07. Capability Broker

### 7.1 Purpose

The Capability Broker negotiates, caches, and validates device capabilities between peers. Every device declares its available capabilities during CAPABILITY_NEGOTIATION (Phase 3). The broker compares the requesting job's requirements against the remote device's declared capabilities and returns a boolean compatibility verdict plus a suitability score.

No capability claim is trusted without validation. The broker cross-references declared capabilities against observed performance and can downgrade or revoke claims.

### 7.2 Capability Declaration

```rust
struct DeviceCapabilities {
    device_id: DeviceId,
    arch: Architecture,            // x86_64, ARM64, ARM32
    cpu_cores: u8,
    cpu_frequency_mhz: u32,
    memory_total_bytes: u64,
    memory_available_bytes: u64,   // Sampled, not static
    gpu_vendor: Option<String>,
    gpu_model: Option<String>,
    supported_operations: HashSet<OperationId>,
    tetra_runtime_version: SemVer,
    tetrakernel_available: bool,
    tetrakernel_version: Option<SemVer>,
    avx2_support: bool,
    neon_support: bool,
    shizuku_available: bool,
    shizuku_mode: Option<ShizukuMode>,
    transport_preferences: Vec<TransportType>,
    network_interfaces: Vec<NetworkInterface>,
    battery_pct: u8,               // Android only; None for desktop
    thermal_state: ThermalState,
    platform: Platform,            // Windows, Linux, Android
    platform_version: String,
    session_capabilities: HashMap<String, serde_json::Value>,
}
```

### 7.3 Capability Negotiation Flow

```mermaid
sequenceDiagram
    participant C as Coordinator
    participant CB as CapabilityBroker
    participant W as Worker
    C->>CB: negotiate(worker_id)
    CB->>W: TMP::CAPABILITIES_REQUEST { nonce }
    W-->>CB: TMP::CAPABILITIES_RESPONSE { capabilities, signature }
    CB->>CB: verify_signature(capabilities, nonce)
    CB->>CB: cross_check_against_history(worker_id, capabilities)
    alt capabilities valid & compatible
        CB->>CB: cache(worker_id, capabilities)
        CB-->>C: NegotiationResult::Compatible { score }
    else capabilities invalid
        CB-->>C: NegotiationResult::Incompatible { reason }
    end
```

### 7.4 Capability Validation

- **Signature verification:** Capabilities payload is signed with the remote device's session key, preventing tampering.
- **Historical cross-check:** If a device previously claimed 8 cores but only delivered performance consistent with 4 cores, the broker downgrades the capability score.
- **Schema validation:** Capabilities must conform to the versioned schema; unknown fields are rejected.
- **Freshness:** Capabilities expire after the session or after a configurable TTL (default: 60 seconds for dynamic fields like `memory_available_bytes`).

### 7.5 Capability Cache

```rust
struct CapabilityCache {
    entries: HashMap<DeviceId, CacheEntry>,
    max_age: Duration,              // Default: 60s
    max_entries: usize,             // Default: 32
}

struct CacheEntry {
    capabilities: DeviceCapabilities,
    captured_at: Instant,
    validation_count: u32,
    last_validated: Instant,
    trust_score: f64,               // 0.0 = untrustworthy, 1.0 = fully trusted
}
```

The cache is invalidated when:
- TTL expires
- Transport disconnects
- Worker fails a job with a capability-related error
- Manual invalidation via UI

### 7.6 Capability Score Calculation

```
capability_score = weighted_sum(
    cpu_match       = 0.30,  // Architecture + core count
    memory_match    = 0.25,  // Available memory vs job budget
    ops_support     = 0.20,  // Operation in allowlist
    trust_history   = 0.15,  // Historical reliability
    battery_safety  = 0.10,  // Battery above threshold
)
```

Capability score threshold for dispatch: ≥ 0.60. Below this, the worker is not considered.

---

## 08. Workload Registry

### 8.1 Purpose

The Workload Registry is the authoritative catalogue of all operations that TetraMesh may execute. Every operation is versioned, categorised, and associated with explicit resource requirements. The registry is the **allowlist** — an operation not in the registry cannot be dispatched to any worker.

The registry is compiled into the TetraMesh binary at build time. It cannot be modified at runtime. This is a deliberate security decision (ADR-008).

### 8.2 Operation Definition

```rust
struct OperationDefinition {
    id: OperationId,                // e.g., "matrix_mul", "sha256_batch"
    version: SemVer,                // Semantic version
    category: OperationCategory,
    display_name: String,
    description: String,
    input_schema: JsonSchema,
    output_schema: JsonSchema,
    resource_profile: ResourceProfile,
    required_capabilities: Vec<CapabilityRequirement>,
    requires_tetrakernel: bool,
    requires_shizuku: bool,
    estimated_cost_model: CostModelFn,
    validation_fn: ValidationFn,
    execution_fn: ExecutionFn,
}

enum OperationCategory {
    LinearAlgebra,      // Matrix/vector operations
    Cryptography,       // Hashing, key derivation
    Compression,        // zlib, gzip, brotli
    ImageProcessing,    // Resize, filter, encode/decode
    DataTransform,      // Encode, decode, serialise/deserialise
    Scientific,         // FFT, numerical integration
    AIMLPreprocessing,  // Tensor reshape, normalisation
    Custom,             // User-defined with explicit review
}
```

### 8.3 MVP Workload Registry

| Operation ID | Category | Requires TK? | Requires Shizuku? | MVP |
|-------------|----------|-------------|-------------------|-----|
| `matrix_mul` | LinearAlgebra | No | No | ✅ |
| `matrix_add` | LinearAlgebra | No | No | ✅ |
| `vector_dot` | LinearAlgebra | No | No | ✅ |
| `vector_norm` | LinearAlgebra | No | No | ✅ |
| `sha256` | Cryptography | No | No | ✅ |
| `sha256_batch` | Cryptography | No (TK optional) | No | ✅ |
| `blake3` | Cryptography | No | No | ✅ |
| `zlib_compress` | Compression | No | No | ✅ |
| `zlib_decompress` | Compression | No | No | ✅ |
| `gzip_compress` | Compression | No | No | ✅ |
| `gzip_decompress` | Compression | No | No | ✅ |
| `checksum_verify` | Cryptography | No | No | ✅ |
| `image_resize` | ImageProcessing | No | No | — |
| `image_filter` | ImageProcessing | No | No | — |
| `tensor_normalize` | AIMLPreprocessing | No | No | — |
| `tk_batch_matmul` | LinearAlgebra | Yes | No | — |
| `shizuku_device_info` | DataTransform | No | Yes | — |

### 8.4 Resource Profile

```rust
struct ResourceProfile {
    estimated_cpu_ms: Range<u64>,       // Best/worst case
    estimated_memory_bytes: Range<u64>,
    estimated_output_bytes: Range<u64>,
    is_io_bound: bool,
    is_cpu_bound: bool,
    scales_with_input: bool,
    parallelizable: bool,
    max_input_size_bytes: Option<u64>,
}
```

### 8.5 Versioning Policy

- **Major version bump:** Breaking change to input or output schema.
- **Minor version bump:** New optional fields, performance improvement with identical output.
- **Patch bump:** Bug fix, no schema change.

Coordinator and worker MUST negotiate the maximum shared version. If version mismatch prevents execution, the job is rejected with `VersionMismatch { local, remote }`.

### 8.6 Registry Integrity

- The registry is serialised and hashed at build time.
- The hash (`REGISTRY_INTEGRITY_HASH`) is embedded in the binary.
- At startup, the runtime verifies the registry hash matches the embedded constant.
- Any tampering triggers a fatal error and refuses to start.

---

## 09. AI Compute Extension

### 9.1 Scope

The AI Compute Extension is **NOT a general-purpose ML inference engine.** It is a preprocessing pipeline accelerator for AI/ML workloads. TetraMesh prepares data for model consumption; it does not run models.

### 9.2 Supported Operations (Roadmap)

| Operation | Description | Phase |
|-----------|-------------|-------|
| `tensor_reshape` | Reshape tensor dimensions | M10 |
| `tensor_slice` | Extract tensor slices | M10 |
| `normalize_minmax` | Min-Max normalisation | M10 |
| `normalize_zscore` | Z-score standardisation | M10 |
| `image_to_tensor` | Convert image to tensor representation | M12 |
| `tokenize_text` | Basic NLP tokenisation (whitespace, BPE) | M12 |
| `augment_image` | Flip, rotate, crop augmentation | M14 |
| `batch_pad` | Pad variable-length sequences to batch | M14 |

### 9.3 Design Constraints

- **No model weights on device.** The extension never loads neural network weights.
- **No inference.** Data transformation only; the output is always a tensor or preprocessed batch.
- **Deterministic output.** Same input + same parameters = same output, verified by checksum.
- **Memory bounded.** Maximum tensor size capped by `ResourceBudgetManager` per job.

### 9.4 AI Preprocessing Pipeline

```mermaid
graph LR
    RAW[Raw Data] --> VALIDATE[Schema Validation]
    VALIDATE --> TRANSFORM[Transform Operation]
    TRANSFORM --> VERIFY[Output Verification]
    VERIFY --> PACKED[Packed Tensor]
    PACKED --> DELIVER[Deliver to Consumer]
```

### 9.5 Integration Points

- **Tetra phase context:** AI preprocessing jobs are tagged with `JobMetadata { category: AIMLPreprocessing }` and execute within the normal phase lifecycle.
- **Scheduler:** AI jobs use the same cost model but receive a preprocessing-specific adjustment: `transfer_overhead` is usually low (small outputs), but `estimated_remote_execution_ms` may be high for CPU-bound normalisation.
- **TetraKernel:** Optional acceleration. `tk_batch_*` functions can accelerate tensor operations on AVX2-capable hardware. Zero-copy ring buffers (`tk_ring_*`) reduce memory overhead for large tensor transfers.

### 9.6 Explicit Non-Goals

- ❌ Running ONNX, TensorFlow Lite, or PyTorch models
- ❌ Gradient computation or backpropagation
- ❌ Model training or fine-tuning
- ❌ Inference serving
- ❌ Weight storage or distribution

---

