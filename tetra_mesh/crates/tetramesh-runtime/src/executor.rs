//! Workload executor (Layer D)
//!
//! Executes the allowlisted operations defined in the workload registry
//! (Section 8.3 / Section 41). Execution is deterministic and produces outputs
//! that can be verified by checksum (Section 36.5: "Deterministic output").
//!
//! The registry is a compiled-in allowlist (ADR-008): unknown operations are
//! rejected before any execution is attempted.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::time::Instant;
use tetramesh_core::{JobError, OperationCategory, OperationId};

/// A deterministic, allowlisted operation.
///
/// Implementations MUST be pure: identical input always yields identical
/// output, and they MUST NOT touch the file system or network (Section 36.5).
pub trait Operation: Send + Sync {
    /// The operation identifier used on the wire.
    fn id(&self) -> &'static str;

    /// Category for scheduling and telemetry.
    fn category(&self) -> OperationCategory;

    /// Maximum accepted input size in bytes.
    fn max_input_size(&self) -> u64;

    /// Execute the operation. Returns the raw output bytes.
    fn execute(&self, input: &[u8]) -> Result<Vec<u8>, JobError>;
}

/// Registry of compiled-in operations (the allowlist).
pub struct OperationRegistry {
    operations: HashMap<&'static str, Box<dyn Operation>>,
}

impl OperationRegistry {
    /// Create an empty registry.
    pub fn new() -> Self {
        Self {
            operations: HashMap::new(),
        }
    }

    /// Create a registry populated with the MVP allowlisted operations
    /// (Section 8.3).
    pub fn with_mvp_operations() -> Self {
        let mut registry = Self::new();
        registry.register(Box::new(Sha256Op));
        registry.register(Box::new(Sha256BatchOp));
        registry.register(Box::new(Blake3Op));
        registry.register(Box::new(ChecksumVerifyOp));
        registry.register(Box::new(MatrixMulOp));
        registry.register(Box::new(MatrixAddOp));
        registry.register(Box::new(VectorDotOp));
        registry.register(Box::new(VectorNormOp));
        // M10 advanced workload operations (Section 9.2 / Section 8.3).
        registry.register(Box::new(TensorReshapeOp));
        registry.register(Box::new(TensorSliceOp));
        registry.register(Box::new(NormalizeMinMaxOp));
        registry.register(Box::new(NormalizeZScoreOp));
        registry.register(Box::new(TensorNormalizeOp));
        registry.register(Box::new(ImageResizeOp));
        registry.register(Box::new(ImageFilterOp));
        // M13 AI preprocessing operations (Section 9.2).
        registry.register(Box::new(ImageToTensorOp));
        registry.register(Box::new(TokenizeTextOp));
        // M14 adaptive-workload augmentations (Section 9.2).
        registry.register(Box::new(AugmentImageOp));
        registry.register(Box::new(BatchPadOp));
        registry.register(Box::new(GzipCompressOp));
        registry.register(Box::new(GzipDecompressOp));
        registry.register(Box::new(ZlibCompressOp));
        registry.register(Box::new(ZlibDecompressOp));
        registry
    }

    /// Register an operation.
    pub fn register(&mut self, op: Box<dyn Operation>) {
        self.operations.insert(op.id(), op);
    }

    /// Look up an operation by id.
    pub fn get(&self, id: &str) -> Option<&dyn Operation> {
        self.operations.get(id).map(|b| b.as_ref())
    }

    /// Whether the operation is in the allowlist.
    pub fn is_supported(&self, id: &str) -> bool {
        self.operations.contains_key(id)
    }

    /// All supported operation ids.
    pub fn supported_operations(&self) -> HashSet<OperationId> {
        self.operations
            .keys()
            .map(|id| OperationId((*id).to_string()))
            .collect()
    }
}

impl Default for OperationRegistry {
    fn default() -> Self {
        Self::with_mvp_operations()
    }
}

/// Result of executing a job.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionResult {
    pub output: Vec<u8>,
    /// BLAKE3 checksum of the output.
    pub checksum: [u8; 32],
    pub execution_time_ms: u64,
}

/// The workload executor.
pub struct WorkloadExecutor {
    registry: OperationRegistry,
    tetrakernel: Option<crate::tetrakernel::TetraKernel>,
}

impl WorkloadExecutor {
    /// Create an executor over the given registry.
    pub fn new(registry: OperationRegistry) -> Self {
        Self {
            registry,
            tetrakernel: None,
        }
    }

    /// Create an executor with the MVP operation allowlist.
    pub fn with_mvp_operations() -> Self {
        Self::new(OperationRegistry::with_mvp_operations())
    }

    /// Create an executor with the allowlist and an optional TetraKernel
    /// accelerator (Section 23.5 fallback when `None`).
    pub fn with_tetrakernel(
        registry: OperationRegistry,
        tetrakernel: Option<crate::tetrakernel::TetraKernel>,
    ) -> Self {
        if let Some(tk) = &tetrakernel {
            // Deterministic memoisation is opt-in and only used when the
            // library reports support.
            if tk.features().memo {
                tk.set_memo_enabled(true);
            }
        }
        Self {
            registry,
            tetrakernel,
        }
    }

    /// Create an executor that auto-detects TetraKernel in the standard paths
    /// and otherwise falls back to the pure-Rust software path.
    pub fn with_auto_tetrakernel() -> Self {
        Self::with_tetrakernel(
            OperationRegistry::with_mvp_operations(),
            crate::tetrakernel::TetraKernel::load_optional(),
        )
    }

    /// Access the underlying registry.
    pub fn registry(&self) -> &OperationRegistry {
        &self.registry
    }

    /// Access the optional TetraKernel accelerator.
    pub fn tetrakernel(&self) -> Option<&crate::tetrakernel::TetraKernel> {
        self.tetrakernel.as_ref()
    }

    /// Execute `operation` on `input`, enforcing the compile-time allowlist.
    ///
    /// When TetraKernel is loaded, deterministic results are memoised by a
    /// content-addressed key (Section 23.1). Any TetraKernel error silently
    /// falls back to the software implementation (Section 23.5).
    pub fn execute(&self, operation: &OperationId, input: &[u8]) -> Result<ExecutionResult, JobError> {
        let op = self
            .registry
            .get(&operation.0)
            .ok_or_else(|| JobError::Unknown(format!("operation not allowlisted: {}", operation.0)))?;

        if input.len() as u64 > op.max_input_size() {
            return Err(JobError::InvalidInput);
        }

        let memo_key = self.tetrakernel.as_ref().map(|_| {
            let mut hasher = blake3::Hasher::new();
            hasher.update(operation.0.as_bytes());
            hasher.update(&[0u8]);
            hasher.update(input);
            let digest = hasher.finalize();
            let bytes = digest.as_bytes();
            u64::from_le_bytes([
                bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
            ])
        });

        if let (Some(tk), Some(key)) = (&self.tetrakernel, memo_key) {
            if let Ok(Some(cached)) = tk.memo_lookup(key) {
                let checksum = blake3_hash(&cached);
                return Ok(ExecutionResult {
                    output: cached,
                    checksum,
                    execution_time_ms: 0,
                });
            }
        }

        let start = Instant::now();
        let output = op.execute(input)?;
        let elapsed = start.elapsed().as_millis() as u64;

        if let (Some(tk), Some(key)) = (&self.tetrakernel, memo_key) {
            let _ = tk.memo_store(key, &output);
        }

        let checksum = blake3_hash(&output);
        Ok(ExecutionResult {
            output,
            checksum,
            execution_time_ms: elapsed,
        })
    }
}

impl Default for WorkloadExecutor {
    fn default() -> Self {
        Self::with_mvp_operations()
    }
}

/// Compute the BLAKE3 checksum of a buffer.
pub fn blake3_hash(data: &[u8]) -> [u8; 32] {
    *blake3::hash(data).as_bytes()
}

/// Compute the SHA-256 digest of a buffer.
pub fn sha256_hash(data: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(data);
    let out = hasher.finalize();
    let mut arr = [0u8; 32];
    arr.copy_from_slice(&out);
    arr
}

// ---------------------------------------------------------------------------
// Allowlisted operations
// ---------------------------------------------------------------------------

/// `sha256` — SHA-256 hash of the input (Section 8.3).
pub struct Sha256Op;

impl Operation for Sha256Op {
    fn id(&self) -> &'static str {
        "sha256"
    }
    fn category(&self) -> OperationCategory {
        OperationCategory::Cryptography
    }
    fn max_input_size(&self) -> u64 {
        10 * 1024 * 1024
    }
    fn execute(&self, input: &[u8]) -> Result<Vec<u8>, JobError> {
        Ok(sha256_hash(input).to_vec())
    }
}

/// `blake3` — BLAKE3 hash of the input (Section 8.3).
pub struct Blake3Op;

impl Operation for Blake3Op {
    fn id(&self) -> &'static str {
        "blake3"
    }
    fn category(&self) -> OperationCategory {
        OperationCategory::Cryptography
    }
    fn max_input_size(&self) -> u64 {
        10 * 1024 * 1024
    }
    fn execute(&self, input: &[u8]) -> Result<Vec<u8>, JobError> {
        Ok(blake3_hash(input).to_vec())
    }
}

/// `sha256_batch` — SHA-256 over a sequence of length-prefixed records
/// (Section 8.3).
///
/// Input layout: repeated `[len: u32 LE][bytes...]` records. Output: the
/// concatenated 32-byte SHA-256 digests in input order.
pub struct Sha256BatchOp;

impl Operation for Sha256BatchOp {
    fn id(&self) -> &'static str {
        "sha256_batch"
    }
    fn category(&self) -> OperationCategory {
        OperationCategory::Cryptography
    }
    fn max_input_size(&self) -> u64 {
        100 * 1024 * 1024
    }
    fn execute(&self, input: &[u8]) -> Result<Vec<u8>, JobError> {
        let mut out = Vec::new();
        let mut offset = 0usize;
        while offset < input.len() {
            if input.len() - offset < 4 {
                return Err(JobError::InvalidInput);
            }
            let len = read_u32_le(input, offset)? as usize;
            offset += 4;
            let end = offset.checked_add(len).ok_or(JobError::InvalidInput)?;
            if end > input.len() {
                return Err(JobError::InvalidInput);
            }
            out.extend_from_slice(&sha256_hash(&input[offset..end]));
            offset = end;
        }
        Ok(out)
    }
}

/// `checksum_verify` — verify data against a checksum.
///
/// Input layout: `[32-byte expected digest][payload...]`.
pub struct ChecksumVerifyOp;

impl Operation for ChecksumVerifyOp {
    fn id(&self) -> &'static str {
        "checksum_verify"
    }
    fn category(&self) -> OperationCategory {
        OperationCategory::Cryptography
    }
    fn max_input_size(&self) -> u64 {
        10 * 1024 * 1024
    }
    fn execute(&self, input: &[u8]) -> Result<Vec<u8>, JobError> {
        if input.len() < 32 {
            return Err(JobError::InvalidInput);
        }
        let (expected, payload) = input.split_at(32);
        let actual = blake3_hash(payload);
        // 1 = match, 0 = mismatch (deterministic single-byte result).
        Ok(vec![if expected == actual { 1 } else { 0 }])
    }
}

// ---------------------------------------------------------------------------
// Little-endian binary helpers for linear-algebra operations
// ---------------------------------------------------------------------------

fn read_u32_le(input: &[u8], offset: usize) -> Result<u32, JobError> {
    let bytes = input
        .get(offset..offset + 4)
        .ok_or(JobError::InvalidInput)?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn read_f64_le(input: &[u8], offset: usize) -> Result<f64, JobError> {
    let bytes = input
        .get(offset..offset + 8)
        .ok_or(JobError::InvalidInput)?;
    Ok(f64::from_le_bytes([
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
    ]))
}

fn read_f64_vec(input: &[u8], offset: usize, count: usize) -> Result<Vec<f64>, JobError> {
    let byte_len = count.checked_mul(8).ok_or(JobError::InvalidInput)?;
    let end = offset.checked_add(byte_len).ok_or(JobError::InvalidInput)?;
    if end > input.len() {
        return Err(JobError::InvalidInput);
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        out.push(read_f64_le(input, offset + i * 8)?);
    }
    Ok(out)
}

fn encode_f64_vec(values: &[f64]) -> Vec<u8> {
    let mut out = Vec::with_capacity(values.len() * 8);
    for v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

fn checked_matrix_len(rows: u32, cols: u32) -> Result<usize, JobError> {
    (rows as usize)
        .checked_mul(cols as usize)
        .ok_or(JobError::InvalidInput)
}

/// `matrix_mul` — multiply two row-major f64 matrices (Section 8.3).
///
/// Input layout: `[rows: u32 LE][inner: u32 LE][cols: u32 LE][A][B]` where
/// `A` is `rows*inner` f64 LE values and `B` is `inner*cols` f64 LE values.
/// Output: `rows*cols` f64 LE values.
pub struct MatrixMulOp;

impl Operation for MatrixMulOp {
    fn id(&self) -> &'static str {
        "matrix_mul"
    }
    fn category(&self) -> OperationCategory {
        OperationCategory::LinearAlgebra
    }
    fn max_input_size(&self) -> u64 {
        100 * 1024 * 1024
    }
    fn execute(&self, input: &[u8]) -> Result<Vec<u8>, JobError> {
        if input.len() < 12 {
            return Err(JobError::InvalidInput);
        }
        let rows = read_u32_le(input, 0)?;
        let inner = read_u32_le(input, 4)?;
        let cols = read_u32_le(input, 8)?;
        let a_len = checked_matrix_len(rows, inner)?;
        let b_len = checked_matrix_len(inner, cols)?;
        let out_len = checked_matrix_len(rows, cols)?;

        let a_bytes = a_len.checked_mul(8).ok_or(JobError::InvalidInput)?;
        let b_bytes = b_len.checked_mul(8).ok_or(JobError::InvalidInput)?;
        let expected = 12usize
            .checked_add(a_bytes)
            .and_then(|v| v.checked_add(b_bytes))
            .ok_or(JobError::InvalidInput)?;
        if input.len() != expected {
            return Err(JobError::InvalidInput);
        }

        let a = read_f64_vec(input, 12, a_len)?;
        let b = read_f64_vec(input, 12 + a_bytes, b_len)?;
        let mut c = vec![0.0f64; out_len];

        // Blocked i-k-j multiply for large matrices (cache-friendly while
        // preserving the exact k-summation order and deterministic output).
        let max_dim = (rows as usize).max(inner as usize).max(cols as usize);
        if max_dim >= 768 {
            matrix_mul_blocked(
                &a,
                &b,
                &mut c,
                rows as usize,
                inner as usize,
                cols as usize,
                256,
            );
        } else {
            for i in 0..rows as usize {
                for k in 0..inner as usize {
                    let aik = a[i * inner as usize + k];
                    for j in 0..cols as usize {
                        c[i * cols as usize + j] += aik * b[k * cols as usize + j];
                    }
                }
            }
        }

        Ok(encode_f64_vec(&c))
    }
}

/// Blocked i-k-j matrix multiplication. Each output element still accumulates
/// k in ascending order, so results are bit-identical to the naive loop.
fn matrix_mul_blocked(
    a: &[f64],
    b: &[f64],
    c: &mut [f64],
    rows: usize,
    inner: usize,
    cols: usize,
    block: usize,
) {
    let block = block.max(1);
    let mut i0 = 0;
    while i0 < rows {
        let imax = (i0 + block).min(rows);
        let mut j0 = 0;
        while j0 < cols {
            let jmax = (j0 + block).min(cols);
            let mut k0 = 0;
            while k0 < inner {
                let kmax = (k0 + block).min(inner);
                for i in i0..imax {
                    let arow = &a[i * inner..i * inner + inner];
                    let crow = &mut c[i * cols..i * cols + cols];
                    for k in k0..kmax {
                        let aik = arow[k];
                        let brow = &b[k * cols..k * cols + cols];
                        for j in j0..jmax {
                            crow[j] += aik * brow[j];
                        }
                    }
                }
                k0 += block;
            }
            j0 += block;
        }
        i0 += block;
    }
}

/// `matrix_add` — add two row-major f64 matrices (Section 8.3).
///
/// Input layout: `[rows: u32 LE][cols: u32 LE][A][B]` with `rows*cols` f64 LE
/// values each. Output: `rows*cols` f64 LE values.
pub struct MatrixAddOp;

impl Operation for MatrixAddOp {
    fn id(&self) -> &'static str {
        "matrix_add"
    }
    fn category(&self) -> OperationCategory {
        OperationCategory::LinearAlgebra
    }
    fn max_input_size(&self) -> u64 {
        100 * 1024 * 1024
    }
    fn execute(&self, input: &[u8]) -> Result<Vec<u8>, JobError> {
        if input.len() < 8 {
            return Err(JobError::InvalidInput);
        }
        let rows = read_u32_le(input, 0)?;
        let cols = read_u32_le(input, 4)?;
        let len = checked_matrix_len(rows, cols)?;
        let matrix_bytes = len.checked_mul(8).ok_or(JobError::InvalidInput)?;
        let expected = 8usize
            .checked_add(matrix_bytes)
            .and_then(|v| v.checked_add(matrix_bytes))
            .ok_or(JobError::InvalidInput)?;
        if input.len() != expected {
            return Err(JobError::InvalidInput);
        }
        let a = read_f64_vec(input, 8, len)?;
        let b = read_f64_vec(input, 8 + matrix_bytes, len)?;
        let c: Vec<f64> = a.iter().zip(b.iter()).map(|(x, y)| x + y).collect();
        Ok(encode_f64_vec(&c))
    }
}

/// `vector_dot` — dot product of two f64 vectors (Section 8.3).
///
/// Input layout: `[len: u32 LE][a: len f64 LE][b: len f64 LE]`.
/// Output: one f64 LE scalar.
pub struct VectorDotOp;

impl Operation for VectorDotOp {
    fn id(&self) -> &'static str {
        "vector_dot"
    }
    fn category(&self) -> OperationCategory {
        OperationCategory::LinearAlgebra
    }
    fn max_input_size(&self) -> u64 {
        10 * 1024 * 1024
    }
    fn execute(&self, input: &[u8]) -> Result<Vec<u8>, JobError> {
        if input.len() < 4 {
            return Err(JobError::InvalidInput);
        }
        let len = read_u32_le(input, 0)? as usize;
        let vec_bytes = len.checked_mul(8).ok_or(JobError::InvalidInput)?;
        let expected = 4usize
            .checked_add(vec_bytes)
            .and_then(|v| v.checked_add(vec_bytes))
            .ok_or(JobError::InvalidInput)?;
        if input.len() != expected {
            return Err(JobError::InvalidInput);
        }
        let a = read_f64_vec(input, 4, len)?;
        let b = read_f64_vec(input, 4 + vec_bytes, len)?;
        let dot: f64 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
        Ok(dot.to_le_bytes().to_vec())
    }
}

/// `vector_norm` — Euclidean norm of an f64 vector (Section 8.3).
///
/// Input layout: `[len: u32 LE][v: len f64 LE]`. Output: one f64 LE scalar.
pub struct VectorNormOp;

impl Operation for VectorNormOp {
    fn id(&self) -> &'static str {
        "vector_norm"
    }
    fn category(&self) -> OperationCategory {
        OperationCategory::LinearAlgebra
    }
    fn max_input_size(&self) -> u64 {
        10 * 1024 * 1024
    }
    fn execute(&self, input: &[u8]) -> Result<Vec<u8>, JobError> {
        if input.len() < 4 {
            return Err(JobError::InvalidInput);
        }
        let len = read_u32_le(input, 0)? as usize;
        let expected = 4usize
            .checked_add(len.checked_mul(8).ok_or(JobError::InvalidInput)?)
            .ok_or(JobError::InvalidInput)?;
        if input.len() != expected {
            return Err(JobError::InvalidInput);
        }
        let v = read_f64_vec(input, 4, len)?;
        let sum_sq: f64 = v.iter().map(|x| x * x).sum();
        Ok(sum_sq.sqrt().to_le_bytes().to_vec())
    }
}

// ---------------------------------------------------------------------------
// M10 advanced workload operations (Section 9.2 / Section 8.3)
// ---------------------------------------------------------------------------

const MAX_TENSOR_RANK: usize = 8;
const MAX_IMAGE_PIXELS: usize = 16_777_216; // 16 MiB per channel max

fn read_dims(input: &[u8], offset: &mut usize, rank: usize) -> Result<Vec<usize>, JobError> {
    let mut dims = Vec::with_capacity(rank);
    for _ in 0..rank {
        let d = read_u32_le(input, *offset)? as usize;
        *offset = offset.checked_add(4).ok_or(JobError::InvalidInput)?;
        if d == 0 {
            return Err(JobError::InvalidInput);
        }
        dims.push(d);
    }
    Ok(dims)
}

fn product_checked(values: &[usize]) -> Result<usize, JobError> {
    values
        .iter()
        .try_fold(1usize, |acc, &v| acc.checked_mul(v))
        .ok_or(JobError::InvalidInput)
}

fn read_tensor_data(input: &[u8], offset: usize, elements: usize) -> Result<Vec<u8>, JobError> {
    let bytes = elements.checked_mul(8).ok_or(JobError::InvalidInput)?;
    let end = offset.checked_add(bytes).ok_or(JobError::InvalidInput)?;
    if end != input.len() {
        return Err(JobError::InvalidInput);
    }
    Ok(input[offset..end].to_vec())
}

fn encode_shape(rank: u32, dims: &[usize], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + dims.len() * 4 + data.len());
    out.extend_from_slice(&rank.to_le_bytes());
    for &d in dims {
        out.extend_from_slice(&(d as u32).to_le_bytes());
    }
    out.extend_from_slice(data);
    out
}

/// `tensor_reshape` — validate and rewrite tensor shape (Section 9.2).
///
/// Input: `[old_rank: u32][old_dims...][new_rank: u32][new_dims...][f64 data]`.
/// Output: `[new_rank: u32][new_dims...][f64 data]`.
pub struct TensorReshapeOp;

impl Operation for TensorReshapeOp {
    fn id(&self) -> &'static str {
        "tensor_reshape"
    }
    fn category(&self) -> OperationCategory {
        OperationCategory::AIMLPreprocessing
    }
    fn max_input_size(&self) -> u64 {
        100 * 1024 * 1024
    }
    fn execute(&self, input: &[u8]) -> Result<Vec<u8>, JobError> {
        if input.len() < 8 {
            return Err(JobError::InvalidInput);
        }
        let mut offset = 0usize;
        let old_rank = read_u32_le(input, offset)? as usize;
        offset += 4;
        if old_rank == 0 || old_rank > MAX_TENSOR_RANK {
            return Err(JobError::InvalidInput);
        }
        let old_dims = read_dims(input, &mut offset, old_rank)?;
        if offset + 4 > input.len() {
            return Err(JobError::InvalidInput);
        }
        let new_rank = read_u32_le(input, offset)? as usize;
        offset += 4;
        if new_rank == 0 || new_rank > MAX_TENSOR_RANK {
            return Err(JobError::InvalidInput);
        }
        let new_dims = read_dims(input, &mut offset, new_rank)?;
        let old_elems = product_checked(&old_dims)?;
        let new_elems = product_checked(&new_dims)?;
        if old_elems != new_elems {
            return Err(JobError::InvalidInput);
        }
        let data = read_tensor_data(input, offset, old_elems)?;
        Ok(encode_shape(new_rank as u32, &new_dims, &data))
    }
}

/// `tensor_slice` — extract a contiguous hyper-rectangle from a tensor.
///
/// Input: `[rank: u32][dims...][starts...][ends...][f64 data]`.
/// `ends` are exclusive. Output: `[rank: u32][out_dims...][f64 data]`.
pub struct TensorSliceOp;

impl Operation for TensorSliceOp {
    fn id(&self) -> &'static str {
        "tensor_slice"
    }
    fn category(&self) -> OperationCategory {
        OperationCategory::AIMLPreprocessing
    }
    fn max_input_size(&self) -> u64 {
        100 * 1024 * 1024
    }
    fn execute(&self, input: &[u8]) -> Result<Vec<u8>, JobError> {
        if input.len() < 4 {
            return Err(JobError::InvalidInput);
        }
        let rank = read_u32_le(input, 0)? as usize;
        if rank == 0 || rank > MAX_TENSOR_RANK {
            return Err(JobError::InvalidInput);
        }
        let mut offset = 4usize;
        let dims = read_dims(input, &mut offset, rank)?;
        let starts = read_dims_allow_zero(input, &mut offset, rank)?;
        let ends = read_dims(input, &mut offset, rank)?;
        let mut out_dims = Vec::with_capacity(rank);
        for i in 0..rank {
            if starts[i] >= ends[i] || ends[i] > dims[i] {
                return Err(JobError::InvalidInput);
            }
            out_dims.push(ends[i] - starts[i]);
        }
        let total = product_checked(&dims)?;
        let data_bytes = read_tensor_data(input, offset, total)?;
        let values = read_f64_vec(&data_bytes, 0, total)?;
        let mut strides = vec![1usize; rank];
        for i in (0..rank.saturating_sub(1)).rev() {
            strides[i] = strides[i + 1] * dims[i + 1];
        }
        let out_total = product_checked(&out_dims)?;
        let mut out_values = Vec::with_capacity(out_total);
        for linear in 0..out_total {
            let mut rem = linear;
            let mut src_index = 0usize;
            for d in (0..rank).rev() {
                let coord = rem % out_dims[d];
                rem /= out_dims[d];
                src_index += (starts[d] + coord) * strides[d];
            }
            out_values.push(values[src_index]);
        }
        Ok(encode_shape(
            rank as u32,
            &out_dims,
            &encode_f64_vec(&out_values),
        ))
    }
}

fn read_dims_allow_zero(
    input: &[u8],
    offset: &mut usize,
    rank: usize,
) -> Result<Vec<usize>, JobError> {
    let mut dims = Vec::with_capacity(rank);
    for _ in 0..rank {
        let d = read_u32_le(input, *offset)? as usize;
        *offset = offset.checked_add(4).ok_or(JobError::InvalidInput)?;
        dims.push(d);
    }
    Ok(dims)
}

fn read_f64_vector_payload(input: &[u8]) -> Result<Vec<f64>, JobError> {
    if input.len() < 4 {
        return Err(JobError::InvalidInput);
    }
    let len = read_u32_le(input, 0)? as usize;
    let bytes = len.checked_mul(8).ok_or(JobError::InvalidInput)?;
    if input.len() != 4usize.checked_add(bytes).ok_or(JobError::InvalidInput)? {
        return Err(JobError::InvalidInput);
    }
    let values = read_f64_vec(input, 4, len)?;
    if values.iter().any(|v| !v.is_finite()) {
        return Err(JobError::InvalidInput);
    }
    Ok(values)
}

fn encode_f64_vector_payload(values: &[f64]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + values.len() * 8);
    out.extend_from_slice(&(values.len() as u32).to_le_bytes());
    out.extend_from_slice(&encode_f64_vec(values));
    out
}

/// `normalize_minmax` — Min-Max normalisation to [0, 1] (Section 9.2).
///
/// Input/output: `[len: u32][f64 data]`. A constant vector maps to zeros.
pub struct NormalizeMinMaxOp;

impl Operation for NormalizeMinMaxOp {
    fn id(&self) -> &'static str {
        "normalize_minmax"
    }
    fn category(&self) -> OperationCategory {
        OperationCategory::AIMLPreprocessing
    }
    fn max_input_size(&self) -> u64 {
        100 * 1024 * 1024
    }
    fn execute(&self, input: &[u8]) -> Result<Vec<u8>, JobError> {
        let values = read_f64_vector_payload(input)?;
        if values.is_empty() {
            return Ok(encode_f64_vector_payload(&[]));
        }
        let min = values.iter().copied().fold(f64::INFINITY, f64::min);
        let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let range = max - min;
        let out: Vec<f64> = if range == 0.0 {
            vec![0.0; values.len()]
        } else {
            values.iter().map(|v| (v - min) / range).collect()
        };
        Ok(encode_f64_vector_payload(&out))
    }
}

/// `normalize_zscore` — Z-score standardisation (Section 9.2).
///
/// Input/output: `[len: u32][f64 data]`. Uses population standard deviation;
/// a zero-variance vector maps to zeros.
pub struct NormalizeZScoreOp;

impl Operation for NormalizeZScoreOp {
    fn id(&self) -> &'static str {
        "normalize_zscore"
    }
    fn category(&self) -> OperationCategory {
        OperationCategory::AIMLPreprocessing
    }
    fn max_input_size(&self) -> u64 {
        100 * 1024 * 1024
    }
    fn execute(&self, input: &[u8]) -> Result<Vec<u8>, JobError> {
        let values = read_f64_vector_payload(input)?;
        if values.is_empty() {
            return Ok(encode_f64_vector_payload(&[]));
        }
        let mean = values.iter().sum::<f64>() / values.len() as f64;
        let variance = values
            .iter()
            .map(|v| {
                let d = v - mean;
                d * d
            })
            .sum::<f64>()
            / values.len() as f64;
        let std = variance.sqrt();
        let out: Vec<f64> = if std == 0.0 {
            vec![0.0; values.len()]
        } else {
            values.iter().map(|v| (v - mean) / std).collect()
        };
        Ok(encode_f64_vector_payload(&out))
    }
}

/// `tensor_normalize` — L2 normalisation of a tensor (Section 8.3).
///
/// Input/output: `[len: u32][f64 data]`. A zero-norm tensor maps to zeros.
pub struct TensorNormalizeOp;

impl Operation for TensorNormalizeOp {
    fn id(&self) -> &'static str {
        "tensor_normalize"
    }
    fn category(&self) -> OperationCategory {
        OperationCategory::AIMLPreprocessing
    }
    fn max_input_size(&self) -> u64 {
        100 * 1024 * 1024
    }
    fn execute(&self, input: &[u8]) -> Result<Vec<u8>, JobError> {
        let values = read_f64_vector_payload(input)?;
        let norm = values.iter().map(|v| v * v).sum::<f64>().sqrt();
        let out: Vec<f64> = if norm == 0.0 {
            vec![0.0; values.len()]
        } else {
            values.iter().map(|v| v / norm).collect()
        };
        Ok(encode_f64_vector_payload(&out))
    }
}

fn validate_image(
    width: u32,
    height: u32,
    channels: u32,
    pixels: &[u8],
) -> Result<(usize, usize, usize), JobError> {
    let (w, h, c) = (width as usize, height as usize, channels as usize);
    if w == 0 || h == 0 || c == 0 || c > 4 {
        return Err(JobError::InvalidInput);
    }
    let pixels_count = w
        .checked_mul(h)
        .and_then(|v| v.checked_mul(c))
        .ok_or(JobError::InvalidInput)?;
    if pixels_count > MAX_IMAGE_PIXELS || pixels.len() != pixels_count {
        return Err(JobError::InvalidInput);
    }
    Ok((w, h, c))
}

/// `image_resize` — deterministic nearest-neighbour resize (Section 8.3).
///
/// Input: `[src_w: u32][src_h: u32][dst_w: u32][dst_h: u32][channels: u32][pixels]`.
/// Output: `[dst_w: u32][dst_h: u32][channels: u32][pixels]`.
pub struct ImageResizeOp;

impl Operation for ImageResizeOp {
    fn id(&self) -> &'static str {
        "image_resize"
    }
    fn category(&self) -> OperationCategory {
        OperationCategory::ImageProcessing
    }
    fn max_input_size(&self) -> u64 {
        100 * 1024 * 1024
    }
    fn execute(&self, input: &[u8]) -> Result<Vec<u8>, JobError> {
        if input.len() < 20 {
            return Err(JobError::InvalidInput);
        }
        let src_w = read_u32_le(input, 0)?;
        let src_h = read_u32_le(input, 4)?;
        let dst_w = read_u32_le(input, 8)?;
        let dst_h = read_u32_le(input, 12)?;
        let channels = read_u32_le(input, 16)?;
        let (sw, sh, c) = validate_image(src_w, src_h, channels, &input[20..])?;
        if dst_w == 0 || dst_h == 0 {
            return Err(JobError::InvalidInput);
        }
        let (dw, dh) = (dst_w as usize, dst_h as usize);
        if dw
            .checked_mul(dh)
            .and_then(|v| v.checked_mul(c))
            .map(|v| v > MAX_IMAGE_PIXELS)
            .unwrap_or(true)
        {
            return Err(JobError::InvalidInput);
        }
        let src = &input[20..];
        let mut out = Vec::with_capacity(12 + dw * dh * c);
        out.extend_from_slice(&dst_w.to_le_bytes());
        out.extend_from_slice(&dst_h.to_le_bytes());
        out.extend_from_slice(&channels.to_le_bytes());
        for y in 0..dh {
            let sy = (y * sh / dh).min(sh - 1);
            for x in 0..dw {
                let sx = (x * sw / dw).min(sw - 1);
                let base = (sy * sw + sx) * c;
                out.extend_from_slice(&src[base..base + c]);
            }
        }
        Ok(out)
    }
}

/// `image_filter` — deterministic pixel filter (Section 8.3).
///
/// Input: `[width: u32][height: u32][channels: u32][filter_id: u32][pixels]`.
/// Output: `[width: u32][height: u32][channels: u32][pixels]`.
/// Filter ids: `0` grayscale, `1` invert, `2` 3x3 box blur.
pub struct ImageFilterOp;

impl Operation for ImageFilterOp {
    fn id(&self) -> &'static str {
        "image_filter"
    }
    fn category(&self) -> OperationCategory {
        OperationCategory::ImageProcessing
    }
    fn max_input_size(&self) -> u64 {
        100 * 1024 * 1024
    }
    fn execute(&self, input: &[u8]) -> Result<Vec<u8>, JobError> {
        if input.len() < 16 {
            return Err(JobError::InvalidInput);
        }
        let width = read_u32_le(input, 0)?;
        let height = read_u32_le(input, 4)?;
        let channels = read_u32_le(input, 8)?;
        let filter = read_u32_le(input, 12)?;
        let (w, h, c) = validate_image(width, height, channels, &input[16..])?;
        let src = &input[16..];
        let mut out = Vec::with_capacity(12 + src.len());
        out.extend_from_slice(&width.to_le_bytes());
        out.extend_from_slice(&height.to_le_bytes());
        out.extend_from_slice(&channels.to_le_bytes());
        match filter {
            0 => {
                for px in src.chunks_exact(c) {
                    if c >= 3 {
                        let luma = ((77 * px[0] as u32 + 150 * px[1] as u32 + 29 * px[2] as u32)
                            / 256) as u8;
                        let mut p = px.to_vec();
                        p[0] = luma;
                        p[1] = luma;
                        p[2] = luma;
                        out.extend_from_slice(&p);
                    } else {
                        out.extend_from_slice(px);
                    }
                }
            }
            1 => {
                out.extend(src.iter().map(|v| 255 - *v));
            }
            2 => {
                for y in 0..h {
                    for x in 0..w {
                        for ch in 0..c {
                            let mut sum = 0u32;
                            for dy in -1i32..=1 {
                                for dx in -1i32..=1 {
                                    let nx = (x as i32 + dx).clamp(0, w as i32 - 1) as usize;
                                    let ny = (y as i32 + dy).clamp(0, h as i32 - 1) as usize;
                                    sum += src[(ny * w + nx) * c + ch] as u32;
                                }
                            }
                            out.push((sum / 9) as u8);
                        }
                    }
                }
            }
            _ => return Err(JobError::InvalidInput),
        }
        Ok(out)
    }
}

/// `image_to_tensor` — convert an interleaved image to a CHW f64 tensor
/// (Section 9.2, M13).
///
/// Input: `[width: u32][height: u32][channels: u32][pixels: w*h*c u8]`.
/// Output: `[rank: u32 = 3][channels: u32][height: u32][width: u32][f64 data]`
/// in channel-major (CHW) order, with each byte scaled to `[0.0, 1.0]` as
/// `byte / 255.0`.
pub struct ImageToTensorOp;

impl Operation for ImageToTensorOp {
    fn id(&self) -> &'static str {
        "image_to_tensor"
    }
    fn category(&self) -> OperationCategory {
        OperationCategory::AIMLPreprocessing
    }
    fn max_input_size(&self) -> u64 {
        32 * 1024 * 1024
    }
    fn execute(&self, input: &[u8]) -> Result<Vec<u8>, JobError> {
        if input.len() < 12 {
            return Err(JobError::InvalidInput);
        }
        let width = read_u32_le(input, 0)?;
        let height = read_u32_le(input, 4)?;
        let channels = read_u32_le(input, 8)?;
        let (w, h, c) = validate_image(width, height, channels, &input[12..])?;
        let pixels = &input[12..];
        let mut values = Vec::with_capacity(w * h * c);
        // Convert HWC interleaved bytes to CHW planar f64.
        for ch in 0..c {
            for y in 0..h {
                for x in 0..w {
                    let idx = (y * w + x) * c + ch;
                    values.push(pixels[idx] as f64 / 255.0);
                }
            }
        }
        let data = encode_f64_vec(&values);
        Ok(encode_shape(3, &[c, h, w], &data))
    }
}

/// `tokenize_text` — deterministic text tokenisation (Section 9.2, M13).
///
/// Input: `[mode: u32][text bytes]`. Modes:
/// - `0`: whitespace tokenisation (ASCII whitespace separates tokens; empty
///   input yields zero tokens).
/// - `1`: deterministic byte-pair tokenisation (iteratively merges the most
///   frequent adjacent byte pair, breaking ties lexicographically, until no
///   pair repeats or 64 merges have been applied).
///
/// Output: `[token_count: u32][for each token: [byte_len: u32][bytes]]`.
pub struct TokenizeTextOp;

impl Operation for TokenizeTextOp {
    fn id(&self) -> &'static str {
        "tokenize_text"
    }
    fn category(&self) -> OperationCategory {
        OperationCategory::AIMLPreprocessing
    }
    fn max_input_size(&self) -> u64 {
        10 * 1024 * 1024
    }
    fn execute(&self, input: &[u8]) -> Result<Vec<u8>, JobError> {
        if input.len() < 4 {
            return Err(JobError::InvalidInput);
        }
        let mode = read_u32_le(input, 0)?;
        let text = &input[4..];
        let tokens: Vec<Vec<u8>> = match mode {
            0 => text
                .split(|b| b.is_ascii_whitespace())
                .filter(|t| !t.is_empty())
                .map(|t| t.to_vec())
                .collect(),
            1 => bpe_tokenize_bytes(text),
            _ => return Err(JobError::InvalidInput),
        };
        let mut out = Vec::new();
        out.extend_from_slice(&(tokens.len() as u32).to_le_bytes());
        for token in tokens {
            out.extend_from_slice(&(token.len() as u32).to_le_bytes());
            out.extend_from_slice(&token);
        }
        Ok(out)
    }
}

fn bpe_tokenize_bytes(text: &[u8]) -> Vec<Vec<u8>> {
    const MAX_MERGES: usize = 64;
    let mut tokens: Vec<Vec<u8>> = text.iter().map(|&b| vec![b]).collect();
    for _ in 0..MAX_MERGES {
        if tokens.len() < 2 {
            break;
        }
        let mut counts: HashMap<(u8, u8), usize> = HashMap::new();
        for pair in tokens.windows(2) {
            if pair[0].len() == 1 && pair[1].len() == 1 {
                *counts
                    .entry((pair[0][0], pair[1][0]))
                    .or_insert(0) += 1;
            }
        }
        let best = counts
            .into_iter()
            .filter(|(_, count)| *count >= 2)
            .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))
            .map(|(pair, _)| pair);
        let Some((a, b)) = best else {
            break;
        };
        let mut merged: Vec<Vec<u8>> = Vec::with_capacity(tokens.len());
        let mut i = 0usize;
        while i < tokens.len() {
            if i + 1 < tokens.len()
                && tokens[i].len() == 1
                && tokens[i + 1].len() == 1
                && tokens[i][0] == a
                && tokens[i + 1][0] == b
            {
                let mut token = tokens[i].clone();
                token.extend_from_slice(&tokens[i + 1]);
                merged.push(token);
                i += 2;
            } else {
                merged.push(tokens[i].clone());
                i += 1;
            }
        }
        tokens = merged;
    }
    tokens
}

/// `augment_image` — deterministic image augmentation (Section 9.2, M14).
///
/// Input: `[width: u32][height: u32][channels: u32][op: u32]` followed by
/// four `u32` operation parameters (`p0..p3`, ignored by ops 0-3) and
/// `[pixels: width*height*channels u8]`.
///
/// Operations:
/// - `0` horizontal flip (mirror left-right)
/// - `1` vertical flip (mirror top-bottom)
/// - `2` rotate 180 degrees
/// - `3` rotate 90 degrees clockwise (output width/height swapped)
/// - `4` crop `p0=x, p1=y, p2=crop_w, p3=crop_h`
///
/// Output: `[out_w: u32][out_h: u32][channels: u32][pixels]`.
pub struct AugmentImageOp;

impl Operation for AugmentImageOp {
    fn id(&self) -> &'static str {
        "augment_image"
    }
    fn category(&self) -> OperationCategory {
        OperationCategory::ImageProcessing
    }
    fn max_input_size(&self) -> u64 {
        100 * 1024 * 1024
    }
    fn execute(&self, input: &[u8]) -> Result<Vec<u8>, JobError> {
        const HEADER: usize = 32;
        if input.len() < HEADER {
            return Err(JobError::InvalidInput);
        }
        let width = read_u32_le(input, 0)?;
        let height = read_u32_le(input, 4)?;
        let channels = read_u32_le(input, 8)?;
        let op = read_u32_le(input, 12)?;
        let p0 = read_u32_le(input, 16)? as usize;
        let p1 = read_u32_le(input, 20)? as usize;
        let p2 = read_u32_le(input, 24)? as usize;
        let p3 = read_u32_le(input, 28)? as usize;
        let (w, h, c) = validate_image(width, height, channels, &input[HEADER..])?;
        let src = &input[HEADER..];

        let (out_w, out_h, pixels): (usize, usize, Vec<u8>) = match op {
            0 => {
                let mut out = vec![0u8; src.len()];
                for y in 0..h {
                    for x in 0..w {
                        let sx = w - 1 - x;
                        let src_base = (y * w + sx) * c;
                        let dst_base = (y * w + x) * c;
                        out[dst_base..dst_base + c].copy_from_slice(&src[src_base..src_base + c]);
                    }
                }
                (w, h, out)
            }
            1 => {
                let mut out = vec![0u8; src.len()];
                for y in 0..h {
                    let sy = h - 1 - y;
                    let src_base = sy * w * c;
                    let dst_base = y * w * c;
                    out[dst_base..dst_base + w * c]
                        .copy_from_slice(&src[src_base..src_base + w * c]);
                }
                (w, h, out)
            }
            2 => {
                let mut out = vec![0u8; src.len()];
                for y in 0..h {
                    for x in 0..w {
                        let sx = w - 1 - x;
                        let sy = h - 1 - y;
                        let src_base = (sy * w + sx) * c;
                        let dst_base = (y * w + x) * c;
                        out[dst_base..dst_base + c].copy_from_slice(&src[src_base..src_base + c]);
                    }
                }
                (w, h, out)
            }
            3 => {
                // Clockwise 90 degrees: output is h wide and w high.
                let mut out = vec![0u8; src.len()];
                for oy in 0..w {
                    for ox in 0..h {
                        let sx = oy;
                        let sy = h - 1 - ox;
                        let src_base = (sy * w + sx) * c;
                        let dst_base = (oy * h + ox) * c;
                        out[dst_base..dst_base + c].copy_from_slice(&src[src_base..src_base + c]);
                    }
                }
                (h, w, out)
            }
            4 => {
                if p2 == 0 || p3 == 0 || p0 + p2 > w || p1 + p3 > h {
                    return Err(JobError::InvalidInput);
                }
                let mut out = Vec::with_capacity(p2 * p3 * c);
                for y in p1..p1 + p3 {
                    let src_base = (y * w + p0) * c;
                    out.extend_from_slice(&src[src_base..src_base + p2 * c]);
                }
                (p2, p3, out)
            }
            _ => return Err(JobError::InvalidInput),
        };

        let mut out = Vec::with_capacity(12 + pixels.len());
        out.extend_from_slice(&(out_w as u32).to_le_bytes());
        out.extend_from_slice(&(out_h as u32).to_le_bytes());
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&pixels);
        Ok(out)
    }
}

/// `batch_pad` — pad variable-length f64 sequences into a dense batch tensor
/// (Section 9.2, M14).
///
/// Input: `[batch: u32][max_len: u32][pad_value: f64 LE]` followed by `batch`
/// sequences, each `[len: u32][len f64 values]`. Values must be finite and
/// `len <= max_len`.
///
/// Output: `[batch: u32][max_len: u32][f64 data]` in row-major order; each
/// sequence is left-aligned and right-padded with `pad_value`.
pub struct BatchPadOp;

impl Operation for BatchPadOp {
    fn id(&self) -> &'static str {
        "batch_pad"
    }
    fn category(&self) -> OperationCategory {
        OperationCategory::AIMLPreprocessing
    }
    fn max_input_size(&self) -> u64 {
        100 * 1024 * 1024
    }
    fn execute(&self, input: &[u8]) -> Result<Vec<u8>, JobError> {
        if input.len() < 16 {
            return Err(JobError::InvalidInput);
        }
        let batch = read_u32_le(input, 0)? as usize;
        let max_len = read_u32_le(input, 4)? as usize;
        if batch == 0 || max_len == 0 {
            return Err(JobError::InvalidInput);
        }
        let pad_value = f64::from_le_bytes(input[8..16].try_into().unwrap());
        if !pad_value.is_finite() {
            return Err(JobError::InvalidInput);
        }
        let total = batch.checked_mul(max_len).ok_or(JobError::InvalidInput)?;
        if total > MAX_IMAGE_PIXELS {
            return Err(JobError::InvalidInput);
        }
        let mut offset = 16usize;
        let mut out_values = Vec::with_capacity(total);
        for _ in 0..batch {
            if offset + 4 > input.len() {
                return Err(JobError::InvalidInput);
            }
            let len = read_u32_le(input, offset)? as usize;
            offset += 4;
            if len > max_len {
                return Err(JobError::InvalidInput);
            }
            let bytes = len.checked_mul(8).ok_or(JobError::InvalidInput)?;
            if offset + bytes > input.len() {
                return Err(JobError::InvalidInput);
            }
            let values = read_f64_vec(input, offset, len)?;
            if values.iter().any(|v| !v.is_finite()) {
                return Err(JobError::InvalidInput);
            }
            offset += bytes;
            out_values.extend_from_slice(&values);
            out_values.extend(std::iter::repeat_n(pad_value, max_len - len));
        }
        if offset != input.len() {
            return Err(JobError::InvalidInput);
        }
        let mut out = Vec::with_capacity(8 + out_values.len() * 8);
        out.extend_from_slice(&(batch as u32).to_le_bytes());
        out.extend_from_slice(&(max_len as u32).to_le_bytes());
        out.extend_from_slice(&encode_f64_vec(&out_values));
        Ok(out)
    }
}

fn gzip_compress(input: &[u8]) -> Result<Vec<u8>, JobError> {
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use std::io::Write;

    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(input)
        .map_err(|e| JobError::Unknown(format!("gzip compress failed: {e}")))?;
    encoder
        .finish()
        .map_err(|e| JobError::Unknown(format!("gzip compress failed: {e}")))
}

fn gzip_decompress(input: &[u8]) -> Result<Vec<u8>, JobError> {
    use flate2::read::GzDecoder;
    use std::io::Read;

    let mut decoder = GzDecoder::new(input);
    let mut out = Vec::new();
    decoder
        .read_to_end(&mut out)
        .map_err(|_| JobError::InvalidInput)?;
    Ok(out)
}

fn zlib_compress(input: &[u8]) -> Result<Vec<u8>, JobError> {
    use flate2::write::ZlibEncoder;
    use flate2::Compression;
    use std::io::Write;

    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(input)
        .map_err(|e| JobError::Unknown(format!("zlib compress failed: {e}")))?;
    encoder
        .finish()
        .map_err(|e| JobError::Unknown(format!("zlib compress failed: {e}")))
}

fn zlib_decompress(input: &[u8]) -> Result<Vec<u8>, JobError> {
    use flate2::read::ZlibDecoder;
    use std::io::Read;

    let mut decoder = ZlibDecoder::new(input);
    let mut out = Vec::new();
    decoder
        .read_to_end(&mut out)
        .map_err(|_| JobError::InvalidInput)?;
    Ok(out)
}

/// `gzip_compress` — GZIP compression (Section 8.3).
pub struct GzipCompressOp;
impl Operation for GzipCompressOp {
    fn id(&self) -> &'static str {
        "gzip_compress"
    }
    fn category(&self) -> OperationCategory {
        OperationCategory::Compression
    }
    fn max_input_size(&self) -> u64 {
        100 * 1024 * 1024
    }
    fn execute(&self, input: &[u8]) -> Result<Vec<u8>, JobError> {
        gzip_compress(input)
    }
}

/// `gzip_decompress` — GZIP decompression (Section 8.3).
pub struct GzipDecompressOp;
impl Operation for GzipDecompressOp {
    fn id(&self) -> &'static str {
        "gzip_decompress"
    }
    fn category(&self) -> OperationCategory {
        OperationCategory::Compression
    }
    fn max_input_size(&self) -> u64 {
        100 * 1024 * 1024
    }
    fn execute(&self, input: &[u8]) -> Result<Vec<u8>, JobError> {
        gzip_decompress(input)
    }
}

/// `zlib_compress` — ZLIB compression (Section 8.3).
pub struct ZlibCompressOp;
impl Operation for ZlibCompressOp {
    fn id(&self) -> &'static str {
        "zlib_compress"
    }
    fn category(&self) -> OperationCategory {
        OperationCategory::Compression
    }
    fn max_input_size(&self) -> u64 {
        100 * 1024 * 1024
    }
    fn execute(&self, input: &[u8]) -> Result<Vec<u8>, JobError> {
        zlib_compress(input)
    }
}

/// `zlib_decompress` — ZLIB decompression (Section 8.3).
pub struct ZlibDecompressOp;
impl Operation for ZlibDecompressOp {
    fn id(&self) -> &'static str {
        "zlib_decompress"
    }
    fn category(&self) -> OperationCategory {
        OperationCategory::Compression
    }
    fn max_input_size(&self) -> u64 {
        100 * 1024 * 1024
    }
    fn execute(&self, input: &[u8]) -> Result<Vec<u8>, JobError> {
        zlib_decompress(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode_f64s(bytes: &[u8]) -> Vec<f64> {
        bytes
            .as_chunks::<8>()
            .0
            .iter()
            .map(|c| f64::from_le_bytes(*c))
            .collect()
    }

    #[test]
    fn test_sha256_deterministic() {
        let exec = WorkloadExecutor::with_mvp_operations();
        let op = OperationId("sha256".into());
        let a = exec.execute(&op, b"hello").unwrap();
        let b = exec.execute(&op, b"hello").unwrap();
        assert_eq!(a.checksum, b.checksum);
        assert_eq!(a.output.len(), 32);
    }

    #[test]
    fn test_tetrakernel_memoisation_and_fallback() {
        let lib_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../tetra_kernel/build/libtetrakernel.so");
        let Some(kernel) = (lib_path.exists()
            && !crate::tetrakernel::is_tetrakernel_disabled())
        .then(|| crate::tetrakernel::TetraKernel::load_from_path(&lib_path).ok())
        .flatten()
        else {
            eprintln!("skipping: TetraKernel library not present or disabled");
            return;
        };
        let _guard = crate::tetrakernel::KERNEL_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let _ = kernel.memo_clear();
        let exec = WorkloadExecutor::with_tetrakernel(
            OperationRegistry::with_mvp_operations(),
            Some(kernel),
        );
        let op = OperationId("sha256".into());
        let first = exec.execute(&op, b"memoise me").unwrap();
        let second = exec.execute(&op, b"memoise me").unwrap();
        assert_eq!(first.output, second.output);
        assert_eq!(first.checksum, second.checksum);
        let tel = exec.tetrakernel().unwrap().memo_telemetry().unwrap();
        assert!(tel.memo_hits >= 1, "memo_hits={}", tel.memo_hits);
        // Software fallback produces identical output.
        let software = WorkloadExecutor::with_mvp_operations();
        let soft = software.execute(&op, b"memoise me").unwrap();
        assert_eq!(soft.output, first.output);
    }

    #[test]
    fn test_unknown_operation_rejected() {
        let exec = WorkloadExecutor::with_mvp_operations();
        let result = exec.execute(&OperationId("rm_rf".into()), b"data");
        assert!(matches!(result, Err(JobError::Unknown(_))));
    }

    #[test]
    fn test_input_too_large_rejected() {
        let exec = WorkloadExecutor::with_mvp_operations();
        let op = OperationId("sha256".into());
        // max_input_size is 10 MiB; pass 11 MiB.
        let big = vec![0u8; 11 * 1024 * 1024];
        assert!(matches!(exec.execute(&op, &big), Err(JobError::InvalidInput)));
    }

    #[test]
    fn test_gzip_roundtrip() {
        let exec = WorkloadExecutor::with_mvp_operations();
        let payload = b"the quick brown fox jumps over the lazy dog".repeat(100);
        let compressed = exec
            .execute(&OperationId("gzip_compress".into()), &payload)
            .unwrap();
        let decompressed = exec
            .execute(&OperationId("gzip_decompress".into()), &compressed.output)
            .unwrap();
        assert_eq!(decompressed.output, payload);
    }

    #[test]
    fn test_zlib_roundtrip() {
        let exec = WorkloadExecutor::with_mvp_operations();
        let payload = b"tetramesh distributed compute".to_vec();
        let compressed = exec
            .execute(&OperationId("zlib_compress".into()), &payload)
            .unwrap();
        let decompressed = exec
            .execute(&OperationId("zlib_decompress".into()), &compressed.output)
            .unwrap();
        assert_eq!(decompressed.output, payload);
    }

    #[test]
    fn test_blocked_matrix_mul_is_bit_identical_to_naive() {
        let (rows, inner, cols) = (17usize, 19usize, 13usize);
        let a: Vec<f64> = (0..rows * inner)
            .map(|i| ((i % 17) as f64) * 0.25 - 1.0)
            .collect();
        let b: Vec<f64> = (0..inner * cols)
            .map(|i| ((i % 13) as f64) * 0.5 - 2.0)
            .collect();
        let mut naive = vec![0.0; rows * cols];
        for i in 0..rows {
            for k in 0..inner {
                let aik = a[i * inner + k];
                for j in 0..cols {
                    naive[i * cols + j] += aik * b[k * cols + j];
                }
            }
        }
        for block in [1usize, 2, 5, 32] {
            let mut blocked = vec![0.0; rows * cols];
            matrix_mul_blocked(&a, &b, &mut blocked, rows, inner, cols, block);
            assert_eq!(blocked, naive, "block={block}");
        }
    }

    #[test]
    fn test_matrix_mul_2x2() {
        let exec = WorkloadExecutor::with_mvp_operations();
        // A = [[1,2],[3,4]], B = [[5,6],[7,8]] -> C = [[19,22],[43,50]]
        let mut input = Vec::new();
        input.extend_from_slice(&2u32.to_le_bytes());
        input.extend_from_slice(&2u32.to_le_bytes());
        input.extend_from_slice(&2u32.to_le_bytes());
        for v in [1.0f64, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0] {
            input.extend_from_slice(&v.to_le_bytes());
        }
        let out = exec
            .execute(&OperationId("matrix_mul".into()), &input)
            .unwrap();
        let vals = decode_f64s(&out.output);
        assert_eq!(vals, vec![19.0, 22.0, 43.0, 50.0]);
    }

    #[test]
    fn test_matrix_mul_rejects_truncated_input() {
        let exec = WorkloadExecutor::with_mvp_operations();
        let mut input = Vec::new();
        input.extend_from_slice(&2u32.to_le_bytes());
        input.extend_from_slice(&2u32.to_le_bytes());
        input.extend_from_slice(&2u32.to_le_bytes());
        input.extend_from_slice(&[0u8; 8]);
        assert!(matches!(
            exec.execute(&OperationId("matrix_mul".into()), &input),
            Err(JobError::InvalidInput)
        ));
    }

    #[test]
    fn test_matrix_add_and_vectors() {
        let exec = WorkloadExecutor::with_mvp_operations();

        let mut add_input = Vec::new();
        add_input.extend_from_slice(&2u32.to_le_bytes());
        add_input.extend_from_slice(&2u32.to_le_bytes());
        for v in [1.0f64, 2.0, 3.0, 4.0, 10.0, 20.0, 30.0, 40.0] {
            add_input.extend_from_slice(&v.to_le_bytes());
        }
        let added = exec
            .execute(&OperationId("matrix_add".into()), &add_input)
            .unwrap();
        let vals = decode_f64s(&added.output);
        assert_eq!(vals, vec![11.0, 22.0, 33.0, 44.0]);

        let mut dot_input = Vec::new();
        dot_input.extend_from_slice(&2u32.to_le_bytes());
        for v in [1.0f64, 2.0, 3.0, 4.0] {
            dot_input.extend_from_slice(&v.to_le_bytes());
        }
        let dot = exec
            .execute(&OperationId("vector_dot".into()), &dot_input)
            .unwrap();
        assert_eq!(
            f64::from_le_bytes(dot.output.as_slice().try_into().unwrap()),
            11.0
        );

        let mut norm_input = Vec::new();
        norm_input.extend_from_slice(&2u32.to_le_bytes());
        for v in [3.0f64, 4.0] {
            norm_input.extend_from_slice(&v.to_le_bytes());
        }
        let norm = exec
            .execute(&OperationId("vector_norm".into()), &norm_input)
            .unwrap();
        assert_eq!(
            f64::from_le_bytes(norm.output.as_slice().try_into().unwrap()),
            5.0
        );
    }

    #[test]
    fn test_blake3_and_sha256_batch() {
        let exec = WorkloadExecutor::with_mvp_operations();
        let b3 = exec
            .execute(&OperationId("blake3".into()), b"hello")
            .unwrap();
        assert_eq!(b3.output, blake3_hash(b"hello").to_vec());

        let mut batch = Vec::new();
        for payload in [&b"a"[..], &b"bc"[..]] {
            batch.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            batch.extend_from_slice(payload);
        }
        let hashes = exec
            .execute(&OperationId("sha256_batch".into()), &batch)
            .unwrap();
        assert_eq!(hashes.output.len(), 64);
        assert_eq!(&hashes.output[..32], &sha256_hash(b"a"));
        assert_eq!(&hashes.output[32..], &sha256_hash(b"bc"));
    }

    #[test]
    fn test_mvp_allowlist_complete() {
        let exec = WorkloadExecutor::with_mvp_operations();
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
            assert!(exec.registry().is_supported(op), "missing {op}");
        }
        assert_eq!(exec.registry().supported_operations().len(), 23);
    }

    #[test]
    fn test_tensor_reshape_and_slice() {
        let exec = WorkloadExecutor::with_mvp_operations();

        // old shape [2,2], new shape [4]
        let mut reshape = Vec::new();
        reshape.extend_from_slice(&2u32.to_le_bytes());
        reshape.extend_from_slice(&2u32.to_le_bytes());
        reshape.extend_from_slice(&2u32.to_le_bytes());
        reshape.extend_from_slice(&1u32.to_le_bytes());
        reshape.extend_from_slice(&4u32.to_le_bytes());
        for v in [1.0f64, 2.0, 3.0, 4.0] {
            reshape.extend_from_slice(&v.to_le_bytes());
        }
        let out = exec
            .execute(&OperationId("tensor_reshape".into()), &reshape)
            .unwrap();
        assert_eq!(out.output.len(), 4 + 4 + 32);
        assert_eq!(u32::from_le_bytes(out.output[0..4].try_into().unwrap()), 1);
        assert_eq!(u32::from_le_bytes(out.output[4..8].try_into().unwrap()), 4);
        assert_eq!(decode_f64s(&out.output[8..]), vec![1.0, 2.0, 3.0, 4.0]);

        // reshape with mismatched element count fails
        let mut bad = reshape.clone();
        bad[12..16].copy_from_slice(&3u32.to_le_bytes());
        assert!(exec
            .execute(&OperationId("tensor_reshape".into()), &bad)
            .is_err());

        // slice shape [2,3], starts [0,1], ends [2,3] -> [[2,3],[5,6]]
        let mut slice = Vec::new();
        slice.extend_from_slice(&2u32.to_le_bytes());
        slice.extend_from_slice(&2u32.to_le_bytes());
        slice.extend_from_slice(&3u32.to_le_bytes());
        slice.extend_from_slice(&0u32.to_le_bytes());
        slice.extend_from_slice(&1u32.to_le_bytes());
        slice.extend_from_slice(&2u32.to_le_bytes());
        slice.extend_from_slice(&3u32.to_le_bytes());
        for i in 1..=6 {
            slice.extend_from_slice(&(i as f64).to_le_bytes());
        }
        let sliced = exec
            .execute(&OperationId("tensor_slice".into()), &slice)
            .unwrap();
        assert_eq!(sliced.output[0..4], 2u32.to_le_bytes());
        assert_eq!(sliced.output[4..8], 2u32.to_le_bytes());
        assert_eq!(sliced.output[8..12], 2u32.to_le_bytes());
        assert_eq!(decode_f64s(&sliced.output[12..]), vec![2.0, 3.0, 5.0, 6.0]);
    }

    #[test]
    fn test_normalization_operations_deterministic() {
        let exec = WorkloadExecutor::with_mvp_operations();
        let mut payload = Vec::new();
        payload.extend_from_slice(&3u32.to_le_bytes());
        for v in [1.0f64, 2.0, 3.0] {
            payload.extend_from_slice(&v.to_le_bytes());
        }
        let minmax = exec
            .execute(&OperationId("normalize_minmax".into()), &payload)
            .unwrap();
        assert_eq!(decode_f64s(&minmax.output[4..]), vec![0.0, 0.5, 1.0]);

        let zscore = exec
            .execute(&OperationId("normalize_zscore".into()), &payload)
            .unwrap();
        let z = decode_f64s(&zscore.output[4..]);
        assert!((z[0] + 1.224744871391589).abs() < 1e-9);
        assert!((z[1]).abs() < 1e-9);
        assert!((z[2] - 1.224744871391589).abs() < 1e-9);

        let mut vec_payload = Vec::new();
        vec_payload.extend_from_slice(&2u32.to_le_bytes());
        for v in [3.0f64, 4.0] {
            vec_payload.extend_from_slice(&v.to_le_bytes());
        }
        let norm = exec
            .execute(&OperationId("tensor_normalize".into()), &vec_payload)
            .unwrap();
        assert_eq!(decode_f64s(&norm.output[4..]), vec![0.6, 0.8]);

        // constant vector maps to zeros (deterministic)
        let mut constant = Vec::new();
        constant.extend_from_slice(&2u32.to_le_bytes());
        constant.extend_from_slice(&5.0f64.to_le_bytes());
        constant.extend_from_slice(&5.0f64.to_le_bytes());
        let out = exec
            .execute(&OperationId("normalize_zscore".into()), &constant)
            .unwrap();
        assert_eq!(decode_f64s(&out.output[4..]), vec![0.0, 0.0]);

        // NaN input rejected
        let mut nan_payload = Vec::new();
        nan_payload.extend_from_slice(&1u32.to_le_bytes());
        nan_payload.extend_from_slice(&f64::NAN.to_le_bytes());
        assert!(exec
            .execute(&OperationId("normalize_minmax".into()), &nan_payload)
            .is_err());
    }

    #[test]
    fn test_image_resize_and_filter() {
        let exec = WorkloadExecutor::with_mvp_operations();
        // 2x2 RGB image, resize to 1x1 -> nearest picks top-left pixel (10,20,30)
        let mut resize = Vec::new();
        for v in [2u32, 2, 1, 1, 3] {
            resize.extend_from_slice(&v.to_le_bytes());
        }
        resize.extend_from_slice(&[10, 20, 30, 40, 50, 60, 70, 80, 90, 1, 2, 3]);
        let out = exec
            .execute(&OperationId("image_resize".into()), &resize)
            .unwrap();
        assert_eq!(out.output[0..4], 1u32.to_le_bytes());
        assert_eq!(out.output[4..8], 1u32.to_le_bytes());
        assert_eq!(out.output[8..12], 3u32.to_le_bytes());
        assert_eq!(&out.output[12..], &[10, 20, 30]);

        // 1x1 grayscale of (100,150,200): luma = (7700+22500+5800)/256 = 140
        let mut filter = Vec::new();
        for v in [1u32, 1, 3, 0] {
            filter.extend_from_slice(&v.to_le_bytes());
        }
        filter.extend_from_slice(&[100, 150, 200]);
        let gray = exec
            .execute(&OperationId("image_filter".into()), &filter)
            .unwrap();
        assert_eq!(&gray.output[12..], &[140, 140, 140]);

        // invert
        let mut invert = Vec::new();
        for v in [1u32, 1, 3, 1] {
            invert.extend_from_slice(&v.to_le_bytes());
        }
        invert.extend_from_slice(&[0, 100, 255]);
        let inv = exec
            .execute(&OperationId("image_filter".into()), &invert)
            .unwrap();
        assert_eq!(&inv.output[12..], &[255, 155, 0]);

        // unknown filter rejected
        let mut bad = filter.clone();
        bad[12..16].copy_from_slice(&9u32.to_le_bytes());
        assert!(exec
            .execute(&OperationId("image_filter".into()), &bad)
            .is_err());
    }

    #[test]
    fn test_image_to_tensor_chw_scaling() {
        let exec = WorkloadExecutor::with_mvp_operations();
        // 2x1 RGB image: pixel0=(0,255,128), pixel1=(255,0,255)
        let mut input = Vec::new();
        for v in [2u32, 1, 3] {
            input.extend_from_slice(&v.to_le_bytes());
        }
        input.extend_from_slice(&[0, 255, 128, 255, 0, 255]);
        let out = exec
            .execute(&OperationId("image_to_tensor".into()), &input)
            .unwrap();
        assert_eq!(u32::from_le_bytes(out.output[0..4].try_into().unwrap()), 3);
        assert_eq!(u32::from_le_bytes(out.output[4..8].try_into().unwrap()), 3);
        assert_eq!(u32::from_le_bytes(out.output[8..12].try_into().unwrap()), 1);
        assert_eq!(u32::from_le_bytes(out.output[12..16].try_into().unwrap()), 2);
        let vals = decode_f64s(&out.output[16..]);
        // CHW order: R=[0,1], G=[1,0], B=[128/255, 1]
        assert_eq!(vals[0], 0.0);
        assert_eq!(vals[1], 1.0);
        assert_eq!(vals[2], 1.0);
        assert_eq!(vals[3], 0.0);
        assert_eq!(vals[4], 128.0 / 255.0);
        assert_eq!(vals[5], 1.0);

        // Deterministic across repeated executions.
        let again = exec
            .execute(&OperationId("image_to_tensor".into()), &input)
            .unwrap();
        assert_eq!(out.output, again.output);

        // Malformed pixel count rejected.
        let mut bad = input.clone();
        bad.pop();
        assert!(exec
            .execute(&OperationId("image_to_tensor".into()), &bad)
            .is_err());
    }

    #[test]
    fn test_tokenize_text_whitespace_and_bpe() {
        let exec = WorkloadExecutor::with_mvp_operations();

        let mut whitespace = Vec::new();
        whitespace.extend_from_slice(&0u32.to_le_bytes());
        whitespace.extend_from_slice(b"  hello\tworld\nhello  ");
        let out = exec
            .execute(&OperationId("tokenize_text".into()), &whitespace)
            .unwrap();
        assert_eq!(u32::from_le_bytes(out.output[0..4].try_into().unwrap()), 3);
        let mut offset = 4usize;
        let mut tokens = Vec::new();
        for _ in 0..3 {
            let len = u32::from_le_bytes(out.output[offset..offset + 4].try_into().unwrap())
                as usize;
            offset += 4;
            tokens.push(String::from_utf8(out.output[offset..offset + len].to_vec()).unwrap());
            offset += len;
        }
        assert_eq!(tokens, vec!["hello", "world", "hello"]);
        assert_eq!(offset, out.output.len());

        // Empty text -> zero tokens.
        let mut empty = Vec::new();
        empty.extend_from_slice(&0u32.to_le_bytes());
        let empty_out = exec
            .execute(&OperationId("tokenize_text".into()), &empty)
            .unwrap();
        assert_eq!(empty_out.output, 0u32.to_le_bytes());

        // BPE mode merges repeated adjacent bytes deterministically:
        // "ababab" -> merge (a,b) twice -> [ab, ab, ab].
        let mut bpe = Vec::new();
        bpe.extend_from_slice(&1u32.to_le_bytes());
        bpe.extend_from_slice(b"ababab");
        let bpe_out = exec
            .execute(&OperationId("tokenize_text".into()), &bpe)
            .unwrap();
        assert_eq!(u32::from_le_bytes(bpe_out.output[0..4].try_into().unwrap()), 3);
        assert_eq!(&bpe_out.output[4..8], &2u32.to_le_bytes());
        assert_eq!(&bpe_out.output[8..10], b"ab");
        let again = exec
            .execute(&OperationId("tokenize_text".into()), &bpe)
            .unwrap();
        assert_eq!(bpe_out.output, again.output);

        // Unknown mode rejected.
        let mut bad = Vec::new();
        bad.extend_from_slice(&7u32.to_le_bytes());
        bad.extend_from_slice(b"text");
        assert!(exec
            .execute(&OperationId("tokenize_text".into()), &bad)
            .is_err());
    }

    fn augment_header(op: u32, p: [u32; 4], w: u32, h: u32, c: u32, pixels: &[u8]) -> Vec<u8> {
        let mut v = Vec::new();
        for x in [w, h, c, op, p[0], p[1], p[2], p[3]] {
            v.extend_from_slice(&x.to_le_bytes());
        }
        v.extend_from_slice(pixels);
        v
    }

    #[test]
    fn test_augment_image_operations() {
        let exec = WorkloadExecutor::with_mvp_operations();
        // 2x1 grayscale: [10, 20]
        let src = [10u8, 20u8];

        let hflip = exec
            .execute(
                &OperationId("augment_image".into()),
                &augment_header(0, [0; 4], 2, 1, 1, &src),
            )
            .unwrap();
        assert_eq!(&hflip.output[0..4], &2u32.to_le_bytes());
        assert_eq!(&hflip.output[4..8], &1u32.to_le_bytes());
        assert_eq!(&hflip.output[12..], &[20, 10]);

        // 2x2: [1,2,3,4]; vertical flip -> [3,4,1,2]
        let sq = [1u8, 2, 3, 4];
        let vflip = exec
            .execute(
                &OperationId("augment_image".into()),
                &augment_header(1, [0; 4], 2, 2, 1, &sq),
            )
            .unwrap();
        assert_eq!(&vflip.output[12..], &[3, 4, 1, 2]);

        let rot180 = exec
            .execute(
                &OperationId("augment_image".into()),
                &augment_header(2, [0; 4], 2, 2, 1, &sq),
            )
            .unwrap();
        assert_eq!(&rot180.output[12..], &[4, 3, 2, 1]);

        // 2x2 -> rotate 90 cw: [[3,1],[4,2]] (out dims 2x2)
        let rot90 = exec
            .execute(
                &OperationId("augment_image".into()),
                &augment_header(3, [0; 4], 2, 2, 1, &sq),
            )
            .unwrap();
        assert_eq!(&rot90.output[0..4], &2u32.to_le_bytes());
        assert_eq!(&rot90.output[4..8], &2u32.to_le_bytes());
        assert_eq!(&rot90.output[12..], &[3, 1, 4, 2]);

        // 3x2 crop x=1,y=0,w=2,h=1 from rows [1,2,3],[4,5,6] -> [2,3]
        let rect = [1u8, 2, 3, 4, 5, 6];
        let crop = exec
            .execute(
                &OperationId("augment_image".into()),
                &augment_header(4, [1, 0, 2, 1], 3, 2, 1, &rect),
            )
            .unwrap();
        assert_eq!(&crop.output[0..4], &2u32.to_le_bytes());
        assert_eq!(&crop.output[4..8], &1u32.to_le_bytes());
        assert_eq!(&crop.output[12..], &[2, 3]);

        // out-of-bounds crop and unknown op rejected
        assert!(exec
            .execute(
                &OperationId("augment_image".into()),
                &augment_header(4, [2, 0, 2, 1], 3, 2, 1, &rect),
            )
            .is_err());
        assert!(exec
            .execute(
                &OperationId("augment_image".into()),
                &augment_header(9, [0; 4], 2, 1, 1, &src),
            )
            .is_err());
    }

    #[test]
    fn test_batch_pad_deterministic() {
        let exec = WorkloadExecutor::with_mvp_operations();
        let mut input = Vec::new();
        input.extend_from_slice(&2u32.to_le_bytes()); // batch
        input.extend_from_slice(&3u32.to_le_bytes()); // max_len
        input.extend_from_slice(&(-1.0f64).to_le_bytes()); // pad
        for seq in [vec![1.0f64, 2.0], vec![5.0f64]] {
            input.extend_from_slice(&(seq.len() as u32).to_le_bytes());
            for v in seq {
                input.extend_from_slice(&v.to_le_bytes());
            }
        }
        let out = exec
            .execute(&OperationId("batch_pad".into()), &input)
            .unwrap();
        assert_eq!(&out.output[0..4], &2u32.to_le_bytes());
        assert_eq!(&out.output[4..8], &3u32.to_le_bytes());
        assert_eq!(
            decode_f64s(&out.output[8..]),
            vec![1.0, 2.0, -1.0, 5.0, -1.0, -1.0]
        );

        // Sequence longer than max_len rejected.
        let mut bad = Vec::new();
        bad.extend_from_slice(&1u32.to_le_bytes());
        bad.extend_from_slice(&1u32.to_le_bytes());
        bad.extend_from_slice(&0.0f64.to_le_bytes());
        bad.extend_from_slice(&2u32.to_le_bytes());
        bad.extend_from_slice(&1.0f64.to_le_bytes());
        bad.extend_from_slice(&2.0f64.to_le_bytes());
        assert!(exec
            .execute(&OperationId("batch_pad".into()), &bad)
            .is_err());

        // NaN pad value rejected.
        let mut nan_pad = input.clone();
        nan_pad[8..16].copy_from_slice(&f64::NAN.to_le_bytes());
        assert!(exec
            .execute(&OperationId("batch_pad".into()), &nan_pad)
            .is_err());
    }

    #[test]
    fn test_checksum_verify_match_and_mismatch() {
        let exec = WorkloadExecutor::with_mvp_operations();
        let payload = b"verify me";
        let digest = blake3_hash(payload);
        let mut input = digest.to_vec();
        input.extend_from_slice(payload);
        let ok = exec
            .execute(&OperationId("checksum_verify".into()), &input)
            .unwrap();
        assert_eq!(ok.output, vec![1]);

        // Corrupt the payload.
        let mut bad = digest.to_vec();
        bad.extend_from_slice(b"tampered");
        let fail = exec
            .execute(&OperationId("checksum_verify".into()), &bad)
            .unwrap();
        assert_eq!(fail.output, vec![0]);
    }
}
