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
use tetramesh_transport::tmp::TmpBody;
use tetramesh_transport::{accept_tls_stream, TmpChannel};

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
                    ..Default::default()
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
    let remote = &state.resources.remotes[0];
    assert_eq!(remote.device_id, "android-worker-1");
    assert_eq!(remote.device_name, "Pixel Test");
    assert!(remote.online);
    assert_eq!(remote.transport.as_deref(), Some("wifi"));
    assert_eq!(remote.worker_status, "ready");
    assert!(remote.arch.is_some());
    assert!(remote.cpu_cores.is_some());
    assert_eq!(remote.completed_jobs, 1);
    assert!(remote.worker_execution_time_ms < 60_000);
    assert!(remote.network_latency_ms > 0.0);
    assert!(remote.network_throughput_bytes_s.unwrap() > 0.0);
    assert_eq!(remote.active_jobs, 0);
    assert!(state.resources.cluster.connected_remote_devices == 1);
    assert_eq!(
        state.resources.cluster.total_reported_cluster_cpus,
        Some(
            state.resources.cluster.local_logical_cpus
                + remote.cpu_cores.unwrap()
        )
    );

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
async fn desktop_dispatches_large_512_matrix_mul_to_android_worker() {
    let (desktop, _worker, server, _worker_id, _addr, worker_qr) = setup().await;
    desktop.pair_and_connect_worker(&worker_qr).await.unwrap();

    // Regression: previously reported timeout for remote 512x512 matrix_mul.
    // 512*512*8*2 + 12-byte header = 4,194,316 bytes (~4 MiB) on the wire.
    let input = matrix_mul_input(512, 512, 512);
    assert_eq!(input.len(), 4_194_316);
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
    let result = tokio::time::timeout(Duration::from_secs(45), desktop.submit_job(form))
        .await
        .expect("large remote job should not hang");
    let job_id = result.unwrap();
    assert!(!job_id.is_empty());

    let state = desktop.dashboard_state().await;
    assert_eq!(state.session.total_jobs_completed, 1);
    assert_eq!(state.session.total_jobs_failed, 0);
    let row = &state.jobs.history[0];
    assert_eq!(row.operation, "matrix_mul");
    assert_eq!(row.status, JobStatusLabel::Completed);
    assert_eq!(row.checksum_verified, Some(true));
    assert_eq!(row.output_size_bytes, Some(512 * 512 * 8));
    assert_ne!(row.worker.as_deref(), Some("local"));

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
                        ..Default::default()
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

    // Both workers' telemetry and per-device job counters are isolated.
    for r in &state.resources.remotes {
        assert!(r.online);
        assert_eq!(r.completed_jobs, 1);
        assert_eq!(r.active_jobs, 0);
        assert!(r.memory_total_bytes.is_some());
        assert!(r.memory_available_bytes.is_some());
        assert!(r.memory_usage_pct.is_some());
        if let Some(cpu) = r.cpu_usage_pct {
            assert!((0.0..=100.0).contains(&cpu));
        }
        if let Some(mem) = r.memory_usage_pct {
            assert!((0.0..=100.0).contains(&mem));
        }
    }
    assert_eq!(state.resources.cluster.remote_logical_cpus, Some(
        state.resources.remotes.iter().filter_map(|r| r.cpu_cores).sum::<u32>()
    ));
    assert_eq!(state.resources.cluster.available_worker_capacity, 2);
    assert_eq!(state.resources.cluster.active_distributed_jobs, 0);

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
async fn trusted_worker_telemetry_reports_resources_and_updates() {
    let (desktop, worker, server, worker_id, _addr, worker_qr) = setup().await;
    let caps = desktop.pair_and_connect_worker(&worker_qr).await.unwrap();
    assert_eq!(caps.device_id, worker_id);

    // Initial telemetry was requested automatically during connect.
    let state = desktop.dashboard_state().await;
    assert_eq!(state.resources.remotes.len(), 1);
    let initial = state.resources.remotes[0].clone();
    assert!(initial.online);
    assert_eq!(initial.worker_status, "ready");
    assert_eq!(initial.device_name, "Pixel Test");
    assert_eq!(initial.transport.as_deref(), Some("wifi"));
    assert!(initial.arch.as_deref().is_some_and(|a| !a.is_empty()));
    assert_eq!(initial.cpu_cores, Some(caps.cpu_cores as u32));
    assert!(initial.memory_total_bytes.unwrap() >= initial.memory_available_bytes.unwrap());
    let mem_pct = initial.memory_usage_pct.expect("measured memory utilisation");
    assert!((0.0..=100.0).contains(&mem_pct));
    assert_eq!(initial.active_jobs, 0);
    assert_eq!(initial.completed_jobs, 0);
    assert!(initial.network_latency_ms > 0.0);

    // Bounded telemetry refresh computes a real CPU delta.
    tokio::time::sleep(Duration::from_millis(80)).await;
    let updated = desktop.poll_remote_telemetry().await;
    assert_eq!(updated, 1);
    let state = desktop.dashboard_state().await;
    let remote = &state.resources.remotes[0];
    let cpu = remote.cpu_usage_pct.expect("measured aggregate CPU utilisation");
    assert!((0.0..=100.0).contains(&cpu));
    assert!(remote.per_core_cpu_usage_pct.iter().all(|v| (0.0..=100.0).contains(v)));
    assert!(remote.cpu_available_pct.unwrap() >= 0.0);
    assert!(remote.memory_usage_pct.unwrap() >= 0.0);
    if let Some(temp) = remote.temperature_c {
        assert!((-40.0..=150.0).contains(&temp));
    }

    // Cluster summary clearly separates local, remote, and total reported CPUs.
    assert!(state.resources.cluster.local_logical_cpus >= 1);
    assert_eq!(state.resources.cluster.remote_logical_cpus, Some(caps.cpu_cores as u32));
    assert_eq!(
        state.resources.cluster.total_reported_cluster_cpus,
        Some(state.resources.cluster.local_logical_cpus + caps.cpu_cores as u32)
    );
    assert_eq!(state.resources.cluster.connected_remote_devices, 1);
    assert_eq!(state.resources.cluster.available_worker_capacity, 1);
    assert_eq!(state.resources.cluster.active_distributed_jobs, 0);
    // Remote cores never appear in local CPU slot enumeration.
    assert_eq!(
        state.resources.cpu_core_slots.len(),
        state.resources.cluster.local_logical_cpus.min(16) as usize
    );

    // Remote job updates per-device completed/execution/throughput fields.
    let form = JobSubmissionForm {
        operation: "sha256".into(),
        execution_mode: ExecutionMode::RemoteOnly,
        priority: 128,
        input_source: InputSource::Text { value: "telemetry job".into() },
        custom_parameters: Default::default(),
    };
    desktop.submit_job(form).await.unwrap();
    let state = desktop.dashboard_state().await;
    let remote = &state.resources.remotes[0];
    assert_eq!(remote.completed_jobs, 1);
    assert_eq!(remote.active_jobs, 0);
    assert!(remote.worker_execution_time_ms < 60_000);
    assert!(remote.network_throughput_bytes_s.unwrap() > 0.0);
    assert_eq!(state.session.total_jobs_completed, 1);

    // Worker-side counters are also visible through its own status.
    let status = worker.status().await;
    assert_eq!(status.jobs_completed, 1);
    server.shutdown().await;
}

#[tokio::test]
async fn worker_disconnection_marks_offline_and_updates_cluster() {
    let (desktop, _worker, server, worker_id, _addr, worker_qr) = setup().await;
    desktop.pair_and_connect_worker(&worker_qr).await.unwrap();
    let form = JobSubmissionForm {
        operation: "sha256".into(),
        execution_mode: ExecutionMode::RemoteOnly,
        priority: 128,
        input_source: InputSource::Text { value: "before disconnect".into() },
        custom_parameters: Default::default(),
    };
    desktop.submit_job(form).await.unwrap();

    let before = desktop.dashboard_state().await;
    let before_remote = before.resources.remotes[0].clone();
    assert_eq!(before_remote.completed_jobs, 1);
    assert!(before_remote.memory_available_bytes.is_some());
    let local_cpus = before.resources.cluster.local_logical_cpus;

    assert!(desktop.disconnect_remote_worker(&worker_id).await);
    let state = desktop.dashboard_state().await;
    let remote = &state.resources.remotes[0];
    assert!(!remote.online);
    assert_eq!(remote.worker_status, "offline");
    assert!(remote.cpu_usage_pct.is_none());
    assert!(remote.cpu_available_pct.is_none());
    assert!(remote.per_core_cpu_usage_pct.is_empty());
    assert_eq!(remote.active_jobs, 0);
    // Historical counters/memory survive while active graphs are removed.
    assert_eq!(remote.completed_jobs, 1);
    assert_eq!(remote.memory_available_bytes, before_remote.memory_available_bytes);
    assert_eq!(state.resources.cluster.connected_remote_devices, 0);
    assert_eq!(state.resources.cluster.remote_logical_cpus, Some(0));
    assert_eq!(state.resources.cluster.total_reported_cluster_cpus, Some(local_cpus));
    assert_eq!(state.resources.cluster.available_worker_capacity, 0);
    assert_eq!(state.resources.cluster.active_distributed_jobs, 0);
    assert_eq!(state.resources.cluster.remote_memory_available_bytes, Some(0));
    assert_eq!(state.session.workers_connected, 0);
    assert_eq!(state.session.total_cluster_cores, Some(local_cpus));
    assert_eq!(state.connections.peers.len(), 1);
    assert!(!state.connections.peers[0].online);
    assert!(state.transport.active.is_none());
    assert!(state.topology.workers.is_empty());
    // No polling occurs while offline.
    assert_eq!(desktop.poll_remote_telemetry().await, 0);
    server.shutdown().await;
}

#[tokio::test]
async fn worker_reconnection_preserves_history_and_restores_online() {
    let (desktop, _worker, server, worker_id, addr, worker_qr) = setup().await;
    desktop.pair_and_connect_worker(&worker_qr).await.unwrap();
    let form = JobSubmissionForm {
        operation: "sha256".into(),
        execution_mode: ExecutionMode::RemoteOnly,
        priority: 128,
        input_source: InputSource::Text { value: "reconnect job".into() },
        custom_parameters: Default::default(),
    };
    desktop.submit_job(form).await.unwrap();
    assert!(desktop.disconnect_remote_worker(&worker_id).await);

    let offline = desktop.dashboard_state().await;
    assert!(!offline.resources.remotes[0].online);
    assert_eq!(offline.resources.remotes[0].completed_jobs, 1);

    desktop.connect_remote_worker(addr, &worker_id).await.unwrap();
    let state = desktop.dashboard_state().await;
    let remote = &state.resources.remotes[0];
    assert!(remote.online);
    assert_eq!(remote.worker_status, "ready");
    assert_eq!(remote.completed_jobs, 1);
    assert!(remote.cpu_cores.is_some());
    assert_eq!(state.resources.cluster.connected_remote_devices, 1);
    assert_eq!(state.session.workers_connected, 1);
    assert!(state.transport.active.is_some());
    assert_eq!(state.topology.workers.len(), 1);
    server.shutdown().await;
}

#[tokio::test]
async fn worker_disappearance_during_active_jobs_marks_offline() {
    let (desktop, _worker, server, worker_id, _addr, worker_qr) = setup().await;
    desktop.pair_and_connect_worker(&worker_qr).await.unwrap();

    let input = matrix_mul_input(512, 512, 512);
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
    let submit = tokio::spawn({
        let desktop = desktop.clone();
        async move { desktop.submit_job(form).await }
    });
    tokio::time::sleep(Duration::from_millis(20)).await;
    // Abort the worker's active connection while the job is being prepared.
    server.shutdown().await;
    let result = tokio::time::timeout(Duration::from_secs(20), submit)
        .await
        .expect("job should finish after worker disappearance")
        .unwrap();
    assert!(result.is_ok());

    let state = desktop.dashboard_state().await;
    assert_eq!(state.session.total_jobs_failed, 1);
    assert_eq!(state.session.total_jobs_completed, 0);
    let remote = &state.resources.remotes[0];
    assert!(!remote.online);
    assert_eq!(remote.worker_status, "offline");
    assert_eq!(remote.active_jobs, 0);
    assert!(remote.per_core_cpu_usage_pct.is_empty());
    assert_eq!(state.resources.cluster.connected_remote_devices, 0);
    assert_eq!(state.resources.cluster.active_distributed_jobs, 0);
    assert!(!desktop.is_worker_connected(&worker_id).await);
}

#[tokio::test]
async fn sharing_paused_runs_jobs_locally_and_resume_restores_remote() {
    let (desktop, _worker, server, _worker_id, _addr, worker_qr) = setup().await;
    desktop.pair_and_connect_worker(&worker_qr).await.unwrap();

    desktop.set_sharing_enabled(false).await;
    let paused = desktop.dashboard_state().await;
    assert!(paused.simple.sharing_paused);
    assert!(!paused.simple.auto_boost_share);
    assert_eq!(desktop.poll_remote_telemetry().await, 0);
    let form = JobSubmissionForm {
        operation: "sha256".into(),
        execution_mode: ExecutionMode::RemoteOnly,
        priority: 128,
        input_source: InputSource::Text { value: "paused job".into() },
        custom_parameters: Default::default(),
    };
    desktop.submit_job(form).await.unwrap();
    let state = desktop.dashboard_state().await;
    assert_eq!(state.jobs.history[0].worker.as_deref(), Some("local"));
    assert_eq!(state.resources.remotes[0].completed_jobs, 0);
    assert_eq!(state.session.total_jobs_completed, 1);

    desktop.set_sharing_enabled(true).await;
    let resumed = desktop.dashboard_state().await;
    assert!(!resumed.simple.sharing_paused);
    assert!(resumed.simple.auto_boost_share);
    let form = JobSubmissionForm {
        operation: "sha256".into(),
        execution_mode: ExecutionMode::RemoteOnly,
        priority: 128,
        input_source: InputSource::Text { value: "resumed job".into() },
        custom_parameters: Default::default(),
    };
    desktop.submit_job(form).await.unwrap();
    let state = desktop.dashboard_state().await;
    assert_ne!(state.jobs.history[0].worker.as_deref(), Some("local"));
    assert_eq!(state.resources.remotes[0].completed_jobs, 1);
    assert_eq!(state.session.total_jobs_completed, 2);
    server.shutdown().await;
}

#[tokio::test]
async fn unpaired_desktop_cannot_connect_to_worker() {
    let (_desktop, _worker, server, _worker_id, addr, _worker_qr) = setup().await;
    let unpaired = DesktopApp::initialize(DeviceId("unpaired-desktop".into())).unwrap();
    let result = tokio::time::timeout(
        Duration::from_secs(5),
        unpaired.connect_remote_worker(addr, &DeviceId("android-worker-1".into())),
    )
    .await
    .expect("connect attempt should not hang");
    assert!(result.is_err());
    let state = unpaired.dashboard_state().await;
    assert_eq!(state.resources.remotes.len(), 0);
    assert_eq!(state.session.workers_connected, 0);
    assert!(state.connections.peers.is_empty());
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

#[tokio::test]
async fn combined_matrix_mul_matches_local_and_records_job() {
    let (desktop, _worker, server, worker_id, _addr, worker_qr) = setup().await;
    desktop.pair_and_connect_worker(&worker_qr).await.unwrap();

    let input = matrix_mul_input(8, 8, 8);
    let form = JobSubmissionForm {
        operation: "matrix_mul".into(),
        execution_mode: ExecutionMode::Balanced,
        priority: 128,
        input_source: InputSource::DataUri {
            value: format!(
                "data:application/octet-stream;base64,{}",
                base64_encode(&input)
            ),
        },
        custom_parameters: Default::default(),
    };
    let job_id = desktop.submit_combined_job(form).await.unwrap();
    let state = desktop.dashboard_state().await;
    assert_eq!(state.session.total_jobs_completed, 1);
    assert_eq!(state.session.total_jobs_failed, 0);
    let row = state
        .jobs
        .history
        .iter()
        .find(|r| r.job_id == job_id)
        .expect("combined job row");
    assert_eq!(row.status, JobStatusLabel::Completed);
    assert_eq!(row.checksum_verified, Some(true));
    assert_eq!(row.output_size_bytes, Some(8 * 8 * 8));
    assert!(row.worker.as_deref().unwrap().starts_with("local+"));
    let speedup = row.speedup.expect("measured combined speedup");
    assert!(speedup.is_finite() && speedup > 0.0);
    let remote = &state.resources.remotes[0];
    assert_eq!(remote.device_id, worker_id.0);
    assert_eq!(remote.completed_jobs, 1);
    assert!(remote.worker_execution_time_ms < 60_000);
    assert!(remote.network_throughput_bytes_s.is_some());
    server.shutdown().await;
}

#[tokio::test]
async fn distributed_benchmark_measures_local_remote_combined() {
    let (desktop, _worker, server, worker_id, _addr, worker_qr) = setup().await;
    desktop.pair_and_connect_worker(&worker_qr).await.unwrap();

    let report = desktop.run_benchmark(8, 2).await.unwrap();
    assert_eq!(report.workload.as_deref(), Some("matrix_mul 8x8"));
    assert_eq!(report.matrix_size, Some(8));
    assert_eq!(report.runs, Some(2));
    assert_eq!(report.samples.len(), 2);
    assert!(report.local_median_ms.unwrap() > 0.0);
    assert!(report.remote_median_ms.unwrap() > 0.0);
    assert!(report.combined_median_ms.unwrap() > 0.0);
    assert!(report.speedup_remote.unwrap() > 0.0);
    assert!(report.speedup_combined.unwrap() > 0.0);
    assert_eq!(report.remote_checksum_verified, Some(true));
    assert_eq!(report.combined_matches_local, Some(true));
    assert_eq!(report.worker_device_id.as_deref(), Some(worker_id.0.as_str()));
    assert!(report.worker_device_name.as_deref() == Some("Pixel Test"));
    assert!(report.transport.as_deref() == Some("wifi"));
    assert!(report.timestamp.is_some());
    assert!(!report.notes.is_empty());
    assert!(report.samples.iter().all(|s| s.remote_checksum_verified));
    assert!(report.samples.iter().all(|s| s.combined_matches_local));

    let state = desktop.dashboard_state().await;
    assert_eq!(state.benchmark.matrix_size, Some(8));
    assert_eq!(state.benchmark.runs, Some(2));
    assert_eq!(state.benchmark.combined_matches_local, Some(true));
    server.shutdown().await;
}

#[tokio::test]
async fn thermal_constrained_worker_leaves_capacity_and_fails_job_explicitly() {
    use tetramesh::{ResourceReading, ShizukuMode};
    use tetramesh_transport::tmp::ThermalState;

    let (desktop, worker, server, _worker_id, _addr, worker_qr) = setup().await;
    desktop.pair_and_connect_worker(&worker_qr).await.unwrap();

    worker
        .update_resources(ResourceReading {
            battery_pct: 80,
            is_charging: false,
            battery_saver_mode: false,
            thermal_state: ThermalState::Throttling,
            thermal_headroom: None,
            memory_used_ratio: 0.4,
            shizuku_mode: ShizukuMode::Unavailable,
            temperature_c: None,
            network_rx_bytes_total: None,
            network_tx_bytes_total: None,
        })
        .await;
    tokio::time::sleep(Duration::from_millis(30)).await;
    assert_eq!(desktop.poll_remote_telemetry().await, 1);
    let state = desktop.dashboard_state().await;
    let remote = &state.resources.remotes[0];
    assert!(remote.online);
    assert_eq!(remote.worker_status, "throttled");
    assert_eq!(remote.thermal_state, ThermalState::Throttling);
    assert_eq!(state.resources.cluster.available_worker_capacity, 0);

    let input = matrix_mul_input(4, 4, 4);
    let form = JobSubmissionForm {
        operation: "matrix_mul".into(),
        execution_mode: ExecutionMode::RemoteOnly,
        priority: 128,
        input_source: InputSource::DataUri {
            value: format!(
                "data:application/octet-stream;base64,{}",
                base64_encode(&input)
            ),
        },
        custom_parameters: Default::default(),
    };
    desktop.submit_job(form).await.unwrap();
    let state = desktop.dashboard_state().await;
    assert_eq!(state.session.total_jobs_completed, 0);
    assert_eq!(state.session.total_jobs_failed, 1);
    assert!(!state.recovery_history.is_empty());

    // Restoring healthy telemetry restores capacity and remote execution.
    worker
        .update_resources(ResourceReading {
            battery_pct: 80,
            is_charging: false,
            battery_saver_mode: false,
            thermal_state: ThermalState::Normal,
            thermal_headroom: None,
            memory_used_ratio: 0.4,
            shizuku_mode: ShizukuMode::Unavailable,
            temperature_c: None,
            network_rx_bytes_total: None,
            network_tx_bytes_total: None,
        })
        .await;
    tokio::time::sleep(Duration::from_millis(30)).await;
    assert_eq!(desktop.poll_remote_telemetry().await, 1);
    let state = desktop.dashboard_state().await;
    assert_eq!(state.resources.remotes[0].worker_status, "ready");
    assert_eq!(state.resources.cluster.available_worker_capacity, 1);
    let form = JobSubmissionForm {
        operation: "sha256".into(),
        execution_mode: ExecutionMode::RemoteOnly,
        priority: 128,
        input_source: InputSource::Text {
            value: "healthy again".into(),
        },
        custom_parameters: Default::default(),
    };
    desktop.submit_job(form).await.unwrap();
    let state = desktop.dashboard_state().await;
    assert_eq!(state.session.total_jobs_completed, 1);
    server.shutdown().await;
}

#[derive(Clone, Copy)]
enum MockMode {
    DropAfterJobAccept,
    StallAfterFirstResource,
}

async fn spawn_mock_worker(
    desktop: &DesktopApp,
    mode: MockMode,
) -> (DeviceId, String, tokio::task::JoinHandle<()>) {
    let worker = AndroidWorkerApp::new();
    worker
        .initialize(AndroidConfig {
            device_id: "mock-worker-1".into(),
            device_name: Some("Mock Worker".into()),
            shizuku_advanced_consent: false,
            api_level: 34,
                    ..Default::default()
        })
        .await
        .unwrap();
    let desktop_qr = desktop.pairing_payload(None).await.to_qr_string().unwrap();
    worker.pair_peer_qr(&desktop_qr).await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let worker_qr = worker
        .pairing_payload(Some(addr))
        .await
        .to_qr_string()
        .unwrap();
    let handle = tokio::spawn(async move {
        let Ok((stream, _)) = listener.accept().await else {
            return;
        };
        let Ok(config) = worker.tls_config().await else {
            return;
        };
        let Ok(tls) = accept_tls_stream(stream, &config).await else {
            return;
        };
        let (local_id, session_id) = worker.session_identity().await;
        let mut chan = TmpChannel::new(tls, local_id.clone(), DeviceId(String::new()), session_id, 0);
        let mut resource_requests = 0usize;
        loop {
            let Ok(msg) = chan.receive().await else {
                break;
            };
            let correlation = Some(msg.header.message_id);
            let session = msg.header.session_id.clone();
            match msg.body {
                TmpBody::Hello { device_info } => {
                    chan.set_remote_id(device_info.device_id);
                    chan.set_session_id(session.clone());
                    if chan
                        .reply(
                            correlation,
                            TmpBody::HelloAck {
                                device_id: local_id.clone(),
                                session_id: session,
                            },
                        )
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
                TmpBody::CapabilitiesRequest { .. } => {
                    let capabilities = worker.capabilities().await;
                    let fp = worker.identity_fingerprint().await;
                    if chan
                        .reply(
                            correlation,
                            TmpBody::CapabilitiesResponse {
                                capabilities,
                                signature: fp.to_vec(),
                            },
                        )
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
                TmpBody::ResourceRequest {} => {
                    resource_requests += 1;
                    if matches!(mode, MockMode::StallAfterFirstResource) && resource_requests > 1 {
                        // Simulated unresponsive worker: hold the connection open
                        // without replying so the coordinator's bounded timeout fires.
                        tokio::time::sleep(Duration::from_secs(30)).await;
                        break;
                    }
                    let metrics = worker.resource_metrics().await;
                    if chan
                        .reply(correlation, TmpBody::ResourceResponse { metrics })
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
                TmpBody::JobSubmit { job } => {
                    let _ = chan
                        .reply(
                            correlation,
                            TmpBody::JobAccept {
                                job_id: job.job_id.clone(),
                                estimated_completion_ms: 0,
                            },
                        )
                        .await;
                    if matches!(mode, MockMode::DropAfterJobAccept) {
                        // Simulated worker disappearance after accepting the job
                        // and before returning any result.
                        break;
                    }
                }
                _ => break,
            }
        }
    });
    (DeviceId("mock-worker-1".into()), worker_qr, handle)
}

#[tokio::test]
async fn mock_worker_drop_after_accept_fails_job_and_marks_offline() {
    let desktop = DesktopApp::initialize_with_name(
        DeviceId("desktop-mock-drop".into()),
        "Mock Coordinator".into(),
    )
    .unwrap();
    let (worker_id, worker_qr, server) =
        spawn_mock_worker(&desktop, MockMode::DropAfterJobAccept).await;
    desktop.pair_and_connect_worker(&worker_qr).await.unwrap();
    assert!(desktop.is_worker_connected(&worker_id).await);

    let form = JobSubmissionForm {
        operation: "sha256".into(),
        execution_mode: ExecutionMode::RemoteOnly,
        priority: 128,
        input_source: InputSource::Text {
            value: "worker drops before result".into(),
        },
        custom_parameters: Default::default(),
    };
    let submit = tokio::time::timeout(Duration::from_secs(10), desktop.submit_job(form))
        .await
        .expect("submit should return after worker drops");
    assert!(submit.is_ok());
    let state = desktop.dashboard_state().await;
    assert_eq!(state.session.total_jobs_completed, 0);
    assert_eq!(state.session.total_jobs_failed, 1);
    assert!(!desktop.is_worker_connected(&worker_id).await);
    let remote = &state.resources.remotes[0];
    assert!(!remote.online);
    assert_eq!(remote.worker_status, "offline");
    assert_eq!(remote.active_jobs, 0);
    assert!(remote.cpu_usage_pct.is_none());
    assert_eq!(state.resources.cluster.available_worker_capacity, 0);
    assert_eq!(state.resources.cluster.active_distributed_jobs, 0);
    assert!(!state.recovery_history.is_empty());
    server.abort();
}

#[tokio::test]
async fn worker_stops_responding_to_telemetry_marked_offline() {
    let desktop = DesktopApp::initialize_with_name(
        DeviceId("desktop-mock-stall".into()),
        "Mock Coordinator".into(),
    )
    .unwrap();
    let (_worker_id, worker_qr, server) =
        spawn_mock_worker(&desktop, MockMode::StallAfterFirstResource).await;
    desktop.pair_and_connect_worker(&worker_qr).await.unwrap();
    let before = desktop.dashboard_state().await;
    assert!(before.resources.remotes[0].online);
    assert!(before.resources.remotes[0].memory_available_bytes.is_some());

    // The mock answers the initial connect telemetry then stops responding;
    // the bounded 1.5s poll timeout must mark it offline and clear graphs.
    let updated = desktop.poll_remote_telemetry().await;
    assert_eq!(updated, 0);
    let state = desktop.dashboard_state().await;
    let remote = &state.resources.remotes[0];
    assert!(!remote.online);
    assert_eq!(remote.worker_status, "offline");
    assert!(remote.cpu_usage_pct.is_none());
    assert!(remote.per_core_cpu_usage_pct.is_empty());
    assert_eq!(remote.active_jobs, 0);
    assert_eq!(state.resources.cluster.connected_remote_devices, 0);
    assert_eq!(state.resources.cluster.available_worker_capacity, 0);
    assert_eq!(state.session.workers_connected, 0);
    server.abort();
}

#[tokio::test]
async fn disconnect_before_dispatch_fails_job_explicitly() {
    let (desktop, _worker, server, worker_id, _addr, worker_qr) = setup().await;
    desktop.pair_and_connect_worker(&worker_qr).await.unwrap();
    assert!(desktop.disconnect_remote_worker(&worker_id).await);

    let form = JobSubmissionForm {
        operation: "sha256".into(),
        execution_mode: ExecutionMode::RemoteOnly,
        priority: 128,
        input_source: InputSource::Text {
            value: "no worker".into(),
        },
        custom_parameters: Default::default(),
    };
    desktop.submit_job(form).await.unwrap();
    let state = desktop.dashboard_state().await;
    assert_eq!(state.session.total_jobs_completed, 0);
    assert_eq!(state.session.total_jobs_failed, 1);
    assert_eq!(state.session.workers_connected, 0);
    assert_eq!(state.resources.cluster.available_worker_capacity, 0);
    assert_eq!(state.resources.remotes[0].active_jobs, 0);
    assert!(!state.recovery_history.is_empty());
    server.shutdown().await;
}
