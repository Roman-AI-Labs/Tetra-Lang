//! End-to-end M8 test: desktop coordinator ↔ Android worker over real mutual
//! TLS on localhost, with two-way QR pairing, capability negotiation, remote
//! matrix multiplication, checksum verification, and measured speedup.

use std::net::SocketAddr;
use std::time::Duration;

use tetramesh::{start_worker_server, AndroidConfig, AndroidWorkerApp};
use tetramesh_core::{DeviceId, ExecutionMode};
use tetramesh_desktop::{
    DashboardState, DesktopApp, InputSource, JobStatusLabel, JobSubmissionForm, TrustStatus,
};

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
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

fn matrix_mul_input(rows: u32, inner: u32, cols: u32) -> Vec<u8> {
    let mut input = Vec::new();
    input.extend_from_slice(&rows.to_le_bytes());
    input.extend_from_slice(&inner.to_le_bytes());
    input.extend_from_slice(&cols.to_le_bytes());
    for i in 0..(rows * inner) {
        input.extend_from_slice(&((i as f64) + 1.0).to_le_bytes());
    }
    for i in 0..(inner * cols) {
        input.extend_from_slice(&((i as f64) + 1.0).to_le_bytes());
    }
    input
}

async fn setup() -> (
    std::sync::Arc<DesktopApp>,
    std::sync::Arc<AndroidWorkerApp>,
    tetramesh::WorkerServer,
    DeviceId,
    SocketAddr,
    String,
) {
    let worker = AndroidWorkerApp::new();
    worker
        .initialize(AndroidConfig {
            device_id: "android-worker-1".into(),
            device_name: Some("Pixel Test".into()),
            shizuku_advanced_consent: false,
            api_level: 34,
        })
        .await
        .unwrap();
    let desktop = DesktopApp::initialize_with_name(
        DeviceId("desktop-1".into()),
        "Linux Test".into(),
    )
    .unwrap();

    // Out-of-band QR pairing: the worker pins the desktop certificate first,
    // then the worker listener starts and produces its own QR payload.
    let desktop_qr = desktop.pairing_payload(None).await.to_qr_string().unwrap();
    let pinned_desktop = worker.pair_peer_qr(&desktop_qr).await.unwrap();
    assert_eq!(pinned_desktop.0, "desktop-1");

    let server = start_worker_server(worker.clone(), "127.0.0.1:0".parse().unwrap())
        .await
        .unwrap();
    let addr = server.local_addr();
    let worker_qr = worker
        .pairing_payload(Some(addr))
        .await
        .to_qr_string()
        .unwrap();
    let worker_id = DeviceId("android-worker-1".into());

    (desktop, worker, server, worker_id, addr, worker_qr)
}

#[tokio::test]
async fn desktop_dispatches_matrix_mul_to_android_worker() {
    let (desktop, worker, server, worker_id, _addr, worker_qr) = setup().await;

    // Scan the worker QR payload: pins the certificate and connects to the
    // advertised endpoint (Sections 31.2, 36.4).
    let caps = desktop.pair_and_connect_worker(&worker_qr).await.unwrap();
    assert_eq!(caps.device_id, worker_id);
    assert!(caps
        .supported_operations
        .iter()
        .any(|op| op.0 == "matrix_mul"));
    assert_eq!(desktop.current_phase().await, 3); // CAPABILITY_NEGOTIATION

    let input = matrix_mul_input(4, 4, 4);
    let form = JobSubmissionForm {
        operation: "matrix_mul".into(),
        execution_mode: ExecutionMode::RemoteOnly,
        priority: 200,
        input_source: InputSource::DataUri {
            value: format!(
                "data:application/octet-stream;base64,{}",
                base64_encode(&input)
            ),
        },
        custom_parameters: Default::default(),
    };
    let job_id = desktop.submit_job(form).await.unwrap();
    assert!(!job_id.is_empty());

    let state: DashboardState = desktop.dashboard_state().await;
    assert_eq!(state.session.total_jobs_submitted, 1);
    assert_eq!(state.session.total_jobs_completed, 1);
    assert_eq!(state.session.total_jobs_failed, 0);
    assert_eq!(state.session.worker_count, 1);
    assert_eq!(state.session.workers_connected, 1);

    assert_eq!(state.jobs.history.len(), 1);
    let row = &state.jobs.history[0];
    assert_eq!(row.operation, "matrix_mul");
    assert_eq!(row.status, JobStatusLabel::Completed);
    assert_eq!(row.checksum_verified, Some(true));
    assert_eq!(row.output_size_bytes, Some(4 * 4 * 8));
    assert_ne!(row.worker.as_deref(), Some("local"));
    let speedup = row.speedup.expect("measured speedup recorded");
    assert!(speedup.is_finite() && speedup > 0.0, "speedup={speedup}");
    assert!(state.session.average_speedup.unwrap() > 0.0);
    assert!(state.session.total_cpu_time_remote_ms < u64::MAX);

    // Connection/resource/transport panels reflect the live peer.
    assert_eq!(state.connections.peers.len(), 1);
    assert_eq!(state.connections.peers[0].device_name, "Pixel Test");
    assert_eq!(state.connections.peers[0].transport.as_deref(), Some("wifi"));
    assert_eq!(state.connections.pairing_history.len(), 1);
    assert!(state.transport.active.is_some());
    assert_eq!(state.resources.remotes.len(), 1);
    assert_eq!(state.resources.remotes[0].device_id, "android-worker-1");

    // Phase lifecycle returned to IDLE after completion.
    assert_eq!(state.phase.current_phase, 0);

    // The worker executed and recorded the job.
    let status = worker.status().await;
    assert_eq!(status.jobs_completed, 1);
    assert_eq!(status.jobs_failed, 0);

    // Heartbeat/health path stays responsive on the same channel.
    server.shutdown().await;
}

#[tokio::test]
async fn desktop_distributes_jobs_across_two_android_workers() {
    let desktop = DesktopApp::initialize_with_name(
        DeviceId("desktop-multi".into()),
        "Linux Coordinator".into(),
    )
    .unwrap();
    let desktop_qr = desktop.pairing_payload(None).await.to_qr_string().unwrap();

    // Two independent Android worker backends, each pinning the coordinator's
    // certificate and listening on its own localhost port.
    let mut workers = Vec::new();
    let mut servers = Vec::new();
    let mut worker_qrs = Vec::new();
    for (id, name) in [("worker-a", "Worker A"), ("worker-b", "Worker B")] {
        let worker = AndroidWorkerApp::new();
        worker
            .initialize(AndroidConfig {
                device_id: id.into(),
                device_name: Some(name.into()),
                shizuku_advanced_consent: false,
                api_level: 34,
            })
            .await
            .unwrap();
        let pinned = worker.pair_peer_qr(&desktop_qr).await.unwrap();
        assert_eq!(pinned.0, "desktop-multi");
        let server = start_worker_server(worker.clone(), "127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        let addr = server.local_addr();
        let qr = worker.pairing_payload(Some(addr)).await.to_qr_string().unwrap();
        workers.push(worker);
        servers.push(server);
        worker_qrs.push(qr);
    }

    for qr in &worker_qrs {
        desktop.pair_and_connect_worker(qr).await.unwrap();
    }
    let state = desktop.dashboard_state().await;
    assert_eq!(state.session.worker_count, 2);
    assert_eq!(state.session.workers_connected, 2);
    assert_eq!(state.connections.peers.len(), 2);
    assert_eq!(state.resources.remotes.len(), 2);
    assert!(state.resources.remotes.iter().all(|r| r.cpu_cores.is_some()));
    assert!(state.session.total_cluster_cores.unwrap() >= 2);
    assert!(state.session.total_cluster_memory_bytes.unwrap() > 0);
    assert_eq!(state.session.total_active_jobs, 0);
    assert_eq!(state.transport.failover_history.len(), 2);
    assert_eq!(state.topology.coordinator.role, tetramesh_desktop::DeviceRole::Coordinator);
    assert_eq!(state.topology.workers.len(), 2);
    assert_eq!(state.topology.edges.len(), 2);
    assert!(state.topology.edges.iter().all(|e| e.transport == "wifi"));
    assert_eq!(state.topology.aggregate.total_active_jobs, 0);
    assert!(state.topology.aggregate.total_cluster_cores.unwrap() >= 2);

    // Round-robin distribution sends one job to each worker over real TLS.
    desktop
        .set_distribution_strategy(tetramesh_scheduler::DistributionStrategy::RoundRobin)
        .await;
    let input = matrix_mul_input(2, 2, 2);
    for _ in 0..2 {
        let form = JobSubmissionForm {
            operation: "matrix_mul".into(),
            execution_mode: ExecutionMode::RemoteOnly,
            priority: 100,
            input_source: InputSource::DataUri {
                value: format!(
                    "data:application/octet-stream;base64,{}",
                    base64_encode(&input)
                ),
            },
            custom_parameters: Default::default(),
        };
        desktop.submit_job(form).await.unwrap();
    }

    let state = desktop.dashboard_state().await;
    assert_eq!(state.session.total_jobs_completed, 2);
    assert_eq!(state.session.total_jobs_failed, 0);
    assert_eq!(state.jobs.history.len(), 2);
    assert!(state.jobs.history.iter().all(|r| r.status == JobStatusLabel::Completed));
    let mut assigned: Vec<String> = state
        .jobs
        .history
        .iter()
        .filter_map(|r| r.worker.clone())
        .collect();
    assigned.sort();
    assigned.dedup();
    assert_eq!(assigned.len(), 2, "both workers should receive one job");
    assert_eq!(state.session.total_active_jobs, 0);

    for (worker, server) in workers.into_iter().zip(servers.into_iter()) {
        let status = worker.status().await;
        assert_eq!(status.jobs_completed, 1);
        assert_eq!(status.jobs_failed, 0);
        server.shutdown().await;
    }
}

#[tokio::test]
async fn revoked_worker_cannot_be_connected() {
    let (desktop, _worker, server, worker_id, addr, worker_qr) = setup().await;
    let paired_id = desktop.pair_device(&worker_qr).await.unwrap();
    assert_eq!(paired_id, worker_id);
    assert!(desktop.revoke_device(&paired_id).await.unwrap());

    let state = desktop.dashboard_state().await;
    assert_eq!(state.connections.pairing_history.len(), 1);
    assert_eq!(
        state.connections.pairing_history[0].trust_status,
        TrustStatus::Revoked
    );

    let result = tokio::time::timeout(
        Duration::from_secs(5),
        desktop.connect_remote_worker(addr, &worker_id),
    )
    .await
    .expect("connect attempt should not hang");
    assert!(result.is_err());

    server.shutdown().await;
}

#[tokio::test]
async fn unpinned_desktop_is_rejected_by_worker_tls() {
    let (_desktop, worker, server, _worker_id, addr, _worker_qr) = setup().await;

    // A second desktop pairs with the worker's QR (so it trusts the worker),
    // but the worker never pinned this desktop's certificate.
    let rogue = DesktopApp::initialize(DeviceId("rogue-desktop".into())).unwrap();
    let worker_qr = worker
        .pairing_payload(Some(addr))
        .await
        .to_qr_string()
        .unwrap();
    let worker_id = rogue.pair_device(&worker_qr).await.unwrap();
    let result = tokio::time::timeout(
        Duration::from_secs(5),
        rogue.connect_remote_worker(addr, &worker_id),
    )
    .await
    .expect("connect attempt should not hang");
    assert!(result.is_err());

    server.shutdown().await;
}
