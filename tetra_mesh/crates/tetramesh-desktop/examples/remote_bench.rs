//! Repeatable host-side remote-workload benchmark: real desktop coordinator ↔
//! real Android worker backend over mutual TLS on localhost.
//!
//! Run: cargo run --release -p tetramesh-desktop --example remote_bench
//!
//! Measures local execution, TMP JobSubmit encode/decode, worker execution,
//! dispatch/transport/verification overhead, checksum verification, and the
//! coordinator's independently measured speedup. All numbers are measured.

use std::hint::black_box;
use std::time::Instant;

use tetramesh::{start_worker_server, AndroidConfig, AndroidWorkerApp};
use tetramesh_core::{DeviceId, ExecutionMode, JobId, OperationId, ResourceBudget, SessionId};
use tetramesh_desktop::{DesktopApp, InputSource, JobStatusLabel, JobSubmissionForm};
use tetramesh_runtime::{blake3_hash, WorkloadExecutor};
use tetramesh_transport::tmp::codec;
use tetramesh_transport::tmp::{JobPayload, TmpBody, TmpFlags, TmpHeader, TmpMessage};

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn matrix_mul_input(n: u32) -> Vec<u8> {
    let mut input = Vec::with_capacity(12 + (n * n * 2) as usize * 8);
    input.extend_from_slice(&n.to_le_bytes());
    input.extend_from_slice(&n.to_le_bytes());
    input.extend_from_slice(&n.to_le_bytes());
    for i in 0..(n * n) {
        input.extend_from_slice(&(((i % 17) as f64) * 0.25).to_le_bytes());
    }
    for i in 0..(n * n) {
        input.extend_from_slice(&(((i % 13) as f64) * 0.5).to_le_bytes());
    }
    input
}

fn median_ms<F: FnMut()>(mut f: F, runs: usize) -> f64 {
    let mut samples = Vec::with_capacity(runs);
    for _ in 0..runs {
        let start = Instant::now();
        f();
        samples.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
    samples[samples.len() / 2]
}

fn job_message(input: Vec<u8>) -> TmpMessage {
    TmpMessage {
        header: TmpHeader {
            version: 1,
            message_id: uuid::Uuid::new_v4(),
            correlation_id: None,
            timestamp: chrono::Utc::now(),
            sender_id: DeviceId("bench-desktop".into()),
            recipient_id: DeviceId("bench-worker".into()),
            session_id: SessionId(uuid::Uuid::new_v4()),
            phase_id: 6,
            sequence_number: 1,
            flags: TmpFlags::EXPECT_REPLY,
        },
        body: TmpBody::JobSubmit {
            job: JobPayload {
                job_id: JobId(uuid::Uuid::new_v4()),
                operation: OperationId("benchmark".into()),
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

async fn bench_case(
    desktop: &DesktopApp,
    executor: &WorkloadExecutor,
    label: &str,
    operation: &str,
    input: Vec<u8>,
) {
    let op_id = OperationId(operation.to_string());
    let local_out = executor.execute(&op_id, &input).expect("local execute");
    let local_ms = median_ms(
        || {
            let out = executor.execute(&op_id, black_box(&input)).expect("local execute");
            let _ = black_box(out.output.len());
        },
        3,
    );
    let message = job_message(input.clone());
    let encoded = codec::encode(&message, false).expect("encode job");
    let encode_ms = median_ms(
        || {
            let out = codec::encode(black_box(&message), false).expect("encode job");
            let _ = black_box(out.len());
        },
        3,
    );
    let decode_ms = median_ms(
        || {
            let out = codec::decode(black_box(&encoded)).expect("decode job");
            let _ = black_box(std::mem::size_of_val(&out));
        },
        3,
    );
    let verify_ms = median_ms(
        || {
            let hash = blake3_hash(black_box(&local_out.output));
            let _ = black_box(hash[0] as usize);
        },
        5,
    );

    let before = desktop.dashboard_state().await;
    let t0 = Instant::now();
    let form = JobSubmissionForm {
        operation: operation.to_string(),
        execution_mode: ExecutionMode::RemoteOnly,
        priority: 128,
        input_source: InputSource::DataUri {
            value: format!("data:application/octet-stream;base64,{}", base64_encode(&input)),
        },
        custom_parameters: Default::default(),
    };
    let job_id = desktop.submit_job(form).await.expect("submit remote job");
    let submit_wall_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let after = desktop.dashboard_state().await;
    let row = after
        .jobs
        .history
        .iter()
        .find(|r| r.job_id == job_id)
        .expect("history row");
    let worker_exec_ms = after.session.total_cpu_time_remote_ms
        - before.session.total_cpu_time_remote_ms;
    let local_baseline_ms = after.session.total_cpu_time_local_ms
        - before.session.total_cpu_time_local_ms;
    let remote_wall_ms = row.duration_ms.unwrap_or(0) as f64;
    let overhead_ms = remote_wall_ms - worker_exec_ms as f64;
    println!(
        "{label}: input_bytes={} output_bytes={} local_median_ms={local_ms:.3} \
         tmp_encode_ms={encode_ms:.3} tmp_decode_ms={decode_ms:.3} \
         verify_blake3_ms={verify_ms:.4} remote_submit_wall_ms={submit_wall_ms:.3} \
         worker_exec_ms={worker_exec_ms} local_baseline_ms={local_baseline_ms} \
         remote_wall_ms={remote_wall_ms:.3} transport_and_dispatch_overhead_ms={overhead_ms:.3} \
         speedup={:.3} verified={:?} status={:?}",
        input.len(),
        local_out.output.len(),
        row.speedup.unwrap_or(0.0),
        row.checksum_verified,
        row.status,
    );
    assert_eq!(row.status, JobStatusLabel::Completed);
    assert_eq!(row.checksum_verified, Some(true));
}

#[tokio::main]
async fn main() {
    let worker = AndroidWorkerApp::new();
    worker
        .initialize(AndroidConfig {
            device_id: "loopback-worker".into(),
            device_name: Some("Loopback Android Worker".into()),
            shizuku_advanced_consent: false,
            api_level: 34,
            ..Default::default()
        })
        .await
        .unwrap();
    let desktop = DesktopApp::initialize_with_name(
        DeviceId("loopback-desktop".into()),
        "Loopback Desktop".into(),
    )
    .unwrap();
    let desktop_qr = desktop.pairing_payload(None).await.to_qr_string().unwrap();
    worker.pair_peer_qr(&desktop_qr).await.unwrap();
    let server = start_worker_server(worker.clone(), "127.0.0.1:0".parse().unwrap())
        .await
        .unwrap();
    let addr = server.local_addr();
    let worker_qr = worker.pairing_payload(Some(addr)).await.to_qr_string().unwrap();
    desktop.pair_and_connect_worker(&worker_qr).await.unwrap();
    let executor = WorkloadExecutor::with_mvp_operations();

    println!("TetraMesh remote loopback benchmark (real mutual TLS, measured wall clock)");
    bench_case(
        &desktop,
        &executor,
        "matrix_mul_512",
        "matrix_mul",
        matrix_mul_input(512),
    )
    .await;
    bench_case(
        &desktop,
        &executor,
        "sha256_1mb",
        "sha256",
        vec![0x5Au8; 1024 * 1024],
    )
    .await;
    server.shutdown().await;
}
