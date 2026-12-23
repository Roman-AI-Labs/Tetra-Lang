//! Generate the workload registry from the architecture specification
//!
//! This binary generates the workload registry JSON file based on Section 8.3 of 
//! the TetraMesh Architecture document.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::File;
use std::io::Write;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OperationDefinition {
    id: String,
    version: String,
    category: String,
    display_name: String,
    description: String,
    resource_profile: ResourceProfile,
    requires_tetrakernel: bool,
    requires_shizuku: bool,
    mvp: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ResourceProfile {
    estimated_cpu_ms: [u64; 2], // min, max
    estimated_memory_bytes: [u64; 2],
    estimated_output_bytes: [u64; 2],
    is_io_bound: bool,
    is_cpu_bound: bool,
    scales_with_input: bool,
    parallelizable: bool,
    max_input_size_bytes: Option<u64>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut registry = HashMap::new();
    
    // MVP operations (Section 8.3)
    registry.insert("matrix_mul".to_string(), OperationDefinition {
        id: "matrix_mul".to_string(),
        version: "1.0.0".to_string(),
        category: "LinearAlgebra".to_string(),
        display_name: "Matrix Multiplication".to_string(),
        description: "Multiply two matrices".to_string(),
        resource_profile: ResourceProfile {
            estimated_cpu_ms: [10, 1000],
            estimated_memory_bytes: [1024, 104857600], // 1KB to 100MB
            estimated_output_bytes: [1024, 104857600],
            is_io_bound: false,
            is_cpu_bound: true,
            scales_with_input: true,
            parallelizable: true,
            max_input_size_bytes: Some(104857600), // 100MB
        },
        requires_tetrakernel: false,
        requires_shizuku: false,
        mvp: true,
    });
    
    registry.insert("matrix_add".to_string(), OperationDefinition {
        id: "matrix_add".to_string(),
        version: "1.0.0".to_string(),
        category: "LinearAlgebra".to_string(),
        display_name: "Matrix Addition".to_string(),
        description: "Add two matrices".to_string(),
        resource_profile: ResourceProfile {
            estimated_cpu_ms: [5, 500],
            estimated_memory_bytes: [1024, 104857600],
            estimated_output_bytes: [1024, 104857600],
            is_io_bound: false,
            is_cpu_bound: true,
            scales_with_input: true,
            parallelizable: true,
            max_input_size_bytes: Some(104857600),
        },
        requires_tetrakernel: false,
        requires_shizuku: false,
        mvp: true,
    });
    
    registry.insert("vector_dot".to_string(), OperationDefinition {
        id: "vector_dot".to_string(),
        version: "1.0.0".to_string(),
        category: "LinearAlgebra".to_string(),
        display_name: "Vector Dot Product".to_string(),
        description: "Calculate dot product of two vectors".to_string(),
        resource_profile: ResourceProfile {
            estimated_cpu_ms: [1, 100],
            estimated_memory_bytes: [1024, 10485760], // 1KB to 10MB
            estimated_output_bytes: [8, 8], // Fixed 8 bytes for f64 result
            is_io_bound: false,
            is_cpu_bound: true,
            scales_with_input: true,
            parallelizable: true,
            max_input_size_bytes: Some(10485760),
        },
        requires_tetrakernel: false,
        requires_shizuku: false,
        mvp: true,
    });
    
    registry.insert("vector_norm".to_string(), OperationDefinition {
        id: "vector_norm".to_string(),
        version: "1.0.0".to_string(),
        category: "LinearAlgebra".to_string(),
        display_name: "Vector Norm".to_string(),
        description: "Calculate norm of a vector".to_string(),
        resource_profile: ResourceProfile {
            estimated_cpu_ms: [1, 50],
            estimated_memory_bytes: [1024, 10485760],
            estimated_output_bytes: [8, 8],
            is_io_bound: false,
            is_cpu_bound: true,
            scales_with_input: true,
            parallelizable: false,
            max_input_size_bytes: Some(10485760),
        },
        requires_tetrakernel: false,
        requires_shizuku: false,
        mvp: true,
    });
    
    registry.insert("sha256".to_string(), OperationDefinition {
        id: "sha256".to_string(),
        version: "1.0.0".to_string(),
        category: "Cryptography".to_string(),
        display_name: "SHA-256 Hash".to_string(),
        description: "Calculate SHA-256 hash of input data".to_string(),
        resource_profile: ResourceProfile {
            estimated_cpu_ms: [1, 200],
            estimated_memory_bytes: [1024, 10485760],
            estimated_output_bytes: [32, 32], // Fixed 32 bytes for SHA-256
            is_io_bound: false,
            is_cpu_bound: true,
            scales_with_input: true,
            parallelizable: true,
            max_input_size_bytes: Some(10485760),
        },
        requires_tetrakernel: false,
        requires_shizuku: false,
        mvp: true,
    });
    
    registry.insert("sha256_batch".to_string(), OperationDefinition {
        id: "sha256_batch".to_string(),
        version: "1.0.0".to_string(),
        category: "Cryptography".to_string(),
        display_name: "Batch SHA-256 Hash".to_string(),
        description: "Calculate SHA-256 hashes for multiple inputs".to_string(),
        resource_profile: ResourceProfile {
            estimated_cpu_ms: [5, 1000],
            estimated_memory_bytes: [1024, 104857600],
            estimated_output_bytes: [32, 3200], // Variable depending on batch size
            is_io_bound: false,
            is_cpu_bound: true,
            scales_with_input: true,
            parallelizable: true,
            max_input_size_bytes: Some(104857600),
        },
        requires_tetrakernel: true, // Optional TK acceleration
        requires_shizuku: false,
        mvp: true,
    });
    
    registry.insert("blake3".to_string(), OperationDefinition {
        id: "blake3".to_string(),
        version: "1.0.0".to_string(),
        category: "Cryptography".to_string(),
        display_name: "BLAKE3 Hash".to_string(),
        description: "Calculate BLAKE3 hash of input data".to_string(),
        resource_profile: ResourceProfile {
            estimated_cpu_ms: [1, 150],
            estimated_memory_bytes: [1024, 10485760],
            estimated_output_bytes: [32, 32],
            is_io_bound: false,
            is_cpu_bound: true,
            scales_with_input: true,
            parallelizable: true,
            max_input_size_bytes: Some(10485760),
        },
        requires_tetrakernel: false,
        requires_shizuku: false,
        mvp: true,
    });
    
    registry.insert("zlib_compress".to_string(), OperationDefinition {
        id: "zlib_compress".to_string(),
        version: "1.0.0".to_string(),
        category: "Compression".to_string(),
        display_name: "ZLIB Compression".to_string(),
        description: "Compress data using ZLIB algorithm".to_string(),
        resource_profile: ResourceProfile {
            estimated_cpu_ms: [5, 500],
            estimated_memory_bytes: [1024, 104857600],
            estimated_output_bytes: [1024, 104857600], // Variable output size
            is_io_bound: false,
            is_cpu_bound: true,
            scales_with_input: true,
            parallelizable: true,
            max_input_size_bytes: Some(104857600),
        },
        requires_tetrakernel: false,
        requires_shizuku: false,
        mvp: true,
    });
    
    registry.insert("zlib_decompress".to_string(), OperationDefinition {
        id: "zlib_decompress".to_string(),
        version: "1.0.0".to_string(),
        category: "Compression".to_string(),
        display_name: "ZLIB Decompression".to_string(),
        description: "Decompress data using ZLIB algorithm".to_string(),
        resource_profile: ResourceProfile {
            estimated_cpu_ms: [5, 500],
            estimated_memory_bytes: [1024, 104857600],
            estimated_output_bytes: [1024, 104857600],
            is_io_bound: false,
            is_cpu_bound: true,
            scales_with_input: true,
            parallelizable: true,
            max_input_size_bytes: Some(104857600),
        },
        requires_tetrakernel: false,
        requires_shizuku: false,
        mvp: true,
    });
    
    registry.insert("gzip_compress".to_string(), OperationDefinition {
        id: "gzip_compress".to_string(),
        version: "1.0.0".to_string(),
        category: "Compression".to_string(),
        display_name: "GZIP Compression".to_string(),
        description: "Compress data using GZIP algorithm".to_string(),
        resource_profile: ResourceProfile {
            estimated_cpu_ms: [5, 500],
            estimated_memory_bytes: [1024, 104857600],
            estimated_output_bytes: [1024, 104857600],
            is_io_bound: false,
            is_cpu_bound: true,
            scales_with_input: true,
            parallelizable: true,
            max_input_size_bytes: Some(104857600),
        },
        requires_tetrakernel: false,
        requires_shizuku: false,
        mvp: true,
    });
    
    registry.insert("gzip_decompress".to_string(), OperationDefinition {
        id: "gzip_decompress".to_string(),
        version: "1.0.0".to_string(),
        category: "Compression".to_string(),
        display_name: "GZIP Decompression".to_string(),
        description: "Decompress data using GZIP algorithm".to_string(),
        resource_profile: ResourceProfile {
            estimated_cpu_ms: [5, 500],
            estimated_memory_bytes: [1024, 104857600],
            estimated_output_bytes: [1024, 104857600],
            is_io_bound: false,
            is_cpu_bound: true,
            scales_with_input: true,
            parallelizable: true,
            max_input_size_bytes: Some(104857600),
        },
        requires_tetrakernel: false,
        requires_shizuku: false,
        mvp: true,
    });
    
    registry.insert("checksum_verify".to_string(), OperationDefinition {
        id: "checksum_verify".to_string(),
        version: "1.0.0".to_string(),
        category: "Cryptography".to_string(),
        display_name: "Checksum Verification".to_string(),
        description: "Verify data integrity using checksum".to_string(),
        resource_profile: ResourceProfile {
            estimated_cpu_ms: [1, 50],
            estimated_memory_bytes: [1024, 10485760],
            estimated_output_bytes: [1, 1], // Boolean result
            is_io_bound: false,
            is_cpu_bound: true,
            scales_with_input: true,
            parallelizable: true,
            max_input_size_bytes: Some(10485760),
        },
        requires_tetrakernel: false,
        requires_shizuku: false,
        mvp: true,
    });
    
    // Write to file
    let json = serde_json::to_string_pretty(&registry)?;
    let mut file = File::create("resources/workload_registry.json")?;
    file.write_all(json.as_bytes())?;
    
    println!("Generated workload registry with {} operations", registry.len());
    Ok(())
}