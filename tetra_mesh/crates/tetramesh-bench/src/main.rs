//! TetraMesh benchmark harness (Section 38).
//!
//! Every number printed by this binary is measured wall-clock time from an
//! actual execution of the operation on this host. No synthetic estimates are
//! reported as measurements (Section 38.1).
//!
//! Usage:
//!   cargo run --release -p tetramesh-bench
//!   cargo run --release -p tetramesh-bench -- --iterations 1
//!   cargo run --release -p tetramesh-bench -- --quick
//!
//! `--quick` runs one iteration of every benchmark (smoke measurement);
//! `--iterations N` caps every benchmark at `N` iterations.

use std::hint::black_box;
use std::time::Instant;

use tetramesh_core::{
    DeviceId as TmpDeviceId, JobId, OperationId, Phase, ResourceBudget, SessionId as TmpSessionId,
    TetraPhaseRuntime,
};
use tetramesh_runtime::WorkloadExecutor;
use tetramesh_transport::tmp::codec;
use tetramesh_transport::tmp::{JobPayload, TmpBody, TmpFlags, TmpHeader, TmpMessage};

struct BenchResult {
    name: &'static str,
    iterations: usize,
    total_bytes: usize,
    min_ms: f64,
    mean_ms: f64,
    max_ms: f64,
}

fn parse_iteration_cap() -> Option<usize> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--quick") {
        return Some(1);
    }
    for i in 0..args.len() {
        if args[i] == "--iterations" {
            if let Some(v) = args.get(i + 1) {
                if let Ok(n) = v.parse::<usize>() {
                    return Some(n.max(1));
                }
            }
        }
    }
    None
}

fn measure<F: FnMut() -> usize>(
    name: &'static str,
    spec_iterations: usize,
    cap: Option<usize>,
    mut f: F,
) -> BenchResult {
    let iterations = cap.map(|c| c.min(spec_iterations)).unwrap_or(spec_iterations);
    let mut total_bytes = 0usize;
    let mut samples = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let start = Instant::now();
        let bytes = f();
        let elapsed = start.elapsed().as_secs_f64() * 1000.0;
        total_bytes = bytes;
        samples.push(elapsed);
    }
    let min_ms = samples.iter().copied().fold(f64::INFINITY, f64::min);
    let max_ms = samples.iter().copied().fold(0.0_f64, f64::max);
    let mean_ms = samples.iter().sum::<f64>() / samples.len() as f64;
    BenchResult {
        name,
        iterations,
        total_bytes,
        min_ms,
        mean_ms,
        max_ms,
    }
}

fn matrix_input(rows: u32, inner: u32, cols: u32) -> Vec<u8> {
    let mut input = Vec::with_capacity(12 + ((rows * inner + inner * cols) as usize) * 8);
    for v in [rows, inner, cols] {
        input.extend_from_slice(&v.to_le_bytes());
    }
    for i in 0..(rows as usize * inner as usize) {
        input.extend_from_slice(&(((i % 17) as f64) * 0.25).to_le_bytes());
    }
    for i in 0..(inner as usize * cols as usize) {
        input.extend_from_slice(&(((i % 13) as f64) * 0.5).to_le_bytes());
    }
    input
}

fn sample_tmp_message() -> TmpMessage {
    TmpMessage {
        header: TmpHeader {
            version: 1,
            message_id: uuid::Uuid::new_v4(),
            correlation_id: None,
            timestamp: chrono::Utc::now(),
            sender_id: TmpDeviceId("bench-sender".into()),
            recipient_id: TmpDeviceId("bench-recipient".into()),
            session_id: TmpSessionId(uuid::Uuid::new_v4()),
            phase_id: 6,
            sequence_number: 1,
            flags: TmpFlags::EXPECT_REPLY,
        },
        body: TmpBody::Heartbeat {
            sequence: 1,
            timestamp: chrono::Utc::now(),
        },
    }
}

fn sample_job_message(input: Vec<u8>) -> TmpMessage {
    let header = sample_tmp_message().header;
    TmpMessage {
        header,
        body: TmpBody::JobSubmit {
            job: JobPayload {
                job_id: JobId(uuid::Uuid::new_v4()),
                operation: OperationId("matrix_mul".into()),
                input_data: input,
                resource_budget: ResourceBudget {
                    cpu_time_ms: 5_000,
                    memory_bytes: 4 * 1024 * 1024,
                    output_size_bytes: 2 * 1024 * 1024,
                },
                priority: 128,
                execution_deadline: std::time::Duration::from_secs(30),
                retry_budget: 1,
            },
        },
    }
}

fn main() {
    let cap = parse_iteration_cap();
    let executor = WorkloadExecutor::with_mvp_operations();
    let matrix_op = OperationId("matrix_mul".into());
    let matrix_data = matrix_input(1024, 1024, 1024);
    let matrix_data_512 = matrix_input(512, 512, 512);
    let sha_data = vec![0x5au8; 1024 * 1024];
    let compress_data: Vec<u8> = (0..10 * 1024 * 1024).map(|i| (i % 251) as u8).collect();
    let tmp_message = sample_tmp_message();
    let job_512 = sample_job_message(matrix_data_512.clone());
    let job_512_encoded = codec::encode(&job_512, false).expect("encode 512 job");

    let mut results = Vec::new();

    results.push(measure(
        "bm_matrix_mul_1024",
        50,
        cap,
        || {
            let out = executor
                .execute(&matrix_op, black_box(&matrix_data))
                .expect("matrix_mul benchmark execution failed");
            black_box(out.checksum[0] as usize + out.output.len())
        },
    ));

    results.push(measure(
        "bm_matrix_mul_512",
        30,
        cap,
        || {
            let out = executor
                .execute(&matrix_op, black_box(&matrix_data_512))
                .expect("matrix_mul 512 benchmark execution failed");
            black_box(out.checksum[0] as usize + out.output.len())
        },
    ));

    results.push(measure(
        "bm_tmp_job_512_encode",
        20,
        cap,
        || {
            let encoded = codec::encode(black_box(&job_512), false)
                .expect("TMP JobSubmit 512 encode failed");
            black_box(encoded.len())
        },
    ));

    results.push(measure(
        "bm_tmp_job_512_decode",
        20,
        cap,
        || {
            let decoded = codec::decode(black_box(&job_512_encoded))
                .expect("TMP JobSubmit 512 decode failed");
            black_box(std::mem::size_of_val(&decoded) + job_512_encoded.len())
        },
    ));

    let sha_op = OperationId("sha256".into());
    results.push(measure(
        "bm_sha256_1mb",
        100,
        cap,
        || {
            let out = executor
                .execute(&sha_op, black_box(&sha_data))
                .expect("sha256 benchmark execution failed");
            black_box(out.output.len())
        },
    ));

    let zlib_op = OperationId("zlib_compress".into());
    results.push(measure(
        "bm_zlib_compress_10mb",
        30,
        cap,
        || {
            let out = executor
                .execute(&zlib_op, black_box(&compress_data))
                .expect("zlib_compress benchmark execution failed");
            black_box(out.output.len())
        },
    ));

    results.push(measure(
        "bm_tmp_roundtrip",
        1000,
        cap,
        || {
            let encoded = codec::encode(black_box(&tmp_message), false)
                .expect("TMP encode failed");
            let decoded = codec::decode(black_box(&encoded)).expect("TMP decode failed");
            black_box(std::mem::size_of_val(&decoded) + encoded.len())
        },
    ));

    results.push(measure(
        "bm_tetra_phase_fold_unfold",
        10_000,
        cap,
        || {
            let handle = TetraPhaseRuntime::fold_u64_bits(
                black_box(0x1234_5678_9abc_def0),
                Phase::WorkloadDistribution,
                black_box(0xfeed_face_cafe_beef),
            );
            let prev = TetraPhaseRuntime::enter_phase(Phase::WorkloadDistribution);
            let unfolded = TetraPhaseRuntime::unfold_u64_bits(
                &handle,
                0xfeed_face_cafe_beef,
            )
            .expect("phase-bound unfold failed");
            let _ = TetraPhaseRuntime::enter_phase(prev.unwrap_or(Phase::Idle));
            black_box(unfolded as usize)
        },
    ));

    println!("TetraMesh measured benchmark harness (Section 38)");
    println!(
        "Host: {} / {} / {} logical CPUs",
        std::env::consts::OS,
        std::env::consts::ARCH,
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(0)
    );
    if let Some(cap) = cap {
        println!("Iteration cap: {cap} (smoke measurement, not full min-sample suite)");
    }
    println!();
    println!(
        "{:<32} {:>10} {:>12} {:>12} {:>12}",
        "benchmark", "iters", "min_ms", "mean_ms", "max_ms"
    );
    for r in &results {
        println!(
            "{:<32} {:>10} {:>12.4} {:>12.4} {:>12.4}  bytes={}",
            r.name, r.iterations, r.min_ms, r.mean_ms, r.max_ms, r.total_bytes
        );
    }
}
