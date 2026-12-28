//! Outbound coordinator client for the Android app.
//!
//! The normal topology has the desktop coordinator connect to the Android
//! worker. For symmetric "shared resources" the phone also needs to send work
//! to the PC. This module opens a mutual-TLS TMP connection from the phone to
//! the PC peer worker, negotiates capabilities/telemetry, and submits an
//! allowlisted job.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Serialize;
use tetramesh_core::{JobId, OperationId as CoreOperationId, ResourceBudget};
use tetramesh_transport::tmp::{
    Architecture, DeviceInfo, JobPayload, Platform, TmpBody,
};
use tetramesh_transport::{TlsConfig, TmpChannel};

use crate::app::{base64_encode, AndroidWorkerApp};

#[derive(Debug, Clone, Serialize)]
pub struct PeerJobResult {
    pub status: String,
    pub summary: String,
    pub peer_device_id: String,
    pub peer_device_name: String,
    pub peer_platform: String,
    pub peer_arch: String,
    pub peer_cpu_cores: u8,
    pub peer_memory_total_bytes: u64,
    pub peer_memory_available_bytes: u64,
    pub peer_platform_version: String,
    pub operation: String,
    pub execution_time_ms: u64,
    pub wall_ms: f64,
    pub verified: bool,
    pub checksum_hex: String,
    pub output_base64: String,
    pub output_size_bytes: u64,
}

fn platform_label(platform: &Platform) -> &'static str {
    match platform {
        Platform::Linux => "linux",
        Platform::Windows => "windows",
        Platform::Android => "android",
    }
}

fn arch_label(arch: &Architecture) -> &'static str {
    match arch {
        Architecture::X86_64 => "x86_64",
        Architecture::ARM64 => "arm64",
        Architecture::ARM32 => "arm32",
    }
}

/// Submit an allowlisted job to a paired PC worker at `address` and verify the
/// returned result/checksum. Returns JSON-serialisable [`PeerJobResult`].
pub async fn submit_peer_job(
    worker: &Arc<AndroidWorkerApp>,
    address: &str,
    peer_device_id: &str,
    operation: &str,
    input: &[u8],
) -> Result<PeerJobResult, String> {
    let addr: SocketAddr = address
        .trim()
        .parse()
        .map_err(|e| format!("invalid peer address '{address}': {e}"))?;
    let (local_id, local_name, identity, trust_store, session_id) =
        worker.coordinator_context().await;
    let tls_config = TlsConfig::new(
        vec![identity.certificate.clone()],
        identity.private_key.clone(),
        &trust_store,
    )
    .map_err(|e| format!("TLS config: {e}"))?;

    let start = Instant::now();
    let peer_id = tetramesh_core::DeviceId(peer_device_id.trim().to_string());
    let mut channel = tokio::time::timeout(
        Duration::from_secs(6),
        TmpChannel::connect(
            addr,
            "tetramesh",
            &tls_config,
            local_id.clone(),
            peer_id.clone(),
            session_id,
        ),
    )
    .await
    .map_err(|_| "PC worker connect timed out".to_string())?
    .map_err(|e| format!("PC worker connect failed: {e}"))?;

    let hello = tokio::time::timeout(
        Duration::from_secs(6),
        channel.request(TmpBody::Hello {
            device_info: DeviceInfo {
                device_id: local_id.clone(),
                device_name: local_name,
                platform: Platform::Android,
                platform_version: format!("Android API {}", android_api_level()),
            },
        }),
    )
    .await
    .map_err(|_| "PC worker hello timed out".to_string())?
    .map_err(|e| format!("PC worker hello failed: {e}"))?;
    match hello.body {
        TmpBody::HelloAck { device_id, .. } => {
            if device_id != peer_id {
                return Err(format!(
                    "PC identity mismatch: expected {}, got {}",
                    peer_id.0, device_id.0
                ));
            }
        }
        TmpBody::Error { message, .. } => return Err(format!("PC worker error: {message}")),
        other => return Err(format!("unexpected hello reply: {other:?}")),
    }

    let caps_reply = tokio::time::timeout(
        Duration::from_secs(6),
        channel.request(TmpBody::CapabilitiesRequest { nonce: [0u8; 32] }),
    )
    .await
    .map_err(|_| "PC capabilities request timed out".to_string())?
    .map_err(|e| format!("PC capabilities request failed: {e}"))?;
    let capabilities = match caps_reply.body {
        TmpBody::CapabilitiesResponse { capabilities, .. } => capabilities,
        TmpBody::Error { message, .. } => return Err(format!("PC worker error: {message}")),
        other => return Err(format!("unexpected capabilities reply: {other:?}")),
    };

    // Best-effort telemetry request; an older peer may reject it without
    // preventing job submission.
    let _ = tokio::time::timeout(
        Duration::from_secs(4),
        channel.request(TmpBody::ResourceRequest {}),
    )
    .await;

    let job_id = JobId(uuid::Uuid::new_v4());
    let output_bound = (input.len() as u64).saturating_mul(8).max(64 * 1024 * 1024);
    let payload = JobPayload {
        job_id: job_id.clone(),
        operation: CoreOperationId(operation.to_string()),
        input_data: input.to_vec(),
        resource_budget: ResourceBudget {
            cpu_time_ms: 10_000,
            memory_bytes: (input.len() as u64).saturating_mul(4).max(64 * 1024 * 1024),
            output_size_bytes: output_bound,
        },
        priority: 128,
        execution_deadline: Duration::from_secs(15),
        retry_budget: 1,
    };
    let accept = tokio::time::timeout(
        Duration::from_secs(6),
        channel.request(TmpBody::JobSubmit { job: payload }),
    )
    .await
    .map_err(|_| "PC job submit timed out".to_string())?
    .map_err(|e| format!("PC job submit failed: {e}"))?;
    match accept.body {
        TmpBody::JobAccept { .. } => {}
        TmpBody::JobReject { reason, .. } => return Err(format!("PC rejected job: {reason:?}")),
        TmpBody::Error { message, .. } => return Err(format!("PC worker error: {message}")),
        other => return Err(format!("unexpected job reply: {other:?}")),
    }

    let result_msg = tokio::time::timeout(Duration::from_secs(20), channel.receive())
        .await
        .map_err(|_| "PC job result timed out".to_string())?
        .map_err(|e| format!("PC job result failed: {e}"))?;
    let (data, checksum, execution_time_ms) = match result_msg.body {
        TmpBody::JobResult { job_id: rid, result } => {
            if rid != job_id {
                return Err("PC returned a result for a different job".into());
            }
            (result.data, result.checksum, result.execution_time_ms)
        }
        TmpBody::JobReject { reason, .. } => return Err(format!("PC rejected job: {reason:?}")),
        TmpBody::Error { message, .. } => return Err(format!("PC worker error: {message}")),
        other => return Err(format!("unexpected job result: {other:?}")),
    };
    let _ = channel.send(TmpBody::Goodbye { reason: tetramesh_transport::tmp::DisconnectReason::UserInitiated }, tetramesh_transport::tmp::TmpFlags::NONE).await;

    let wall_ms = start.elapsed().as_secs_f64() * 1000.0;
    let computed = tetramesh_runtime::blake3_hash(&data);
    let verified = computed == checksum;
    if !verified {
        return Err("PC result checksum verification failed".into());
    }
    let output_size_bytes = data.len() as u64;
    let peer_name = if capabilities.device_id == peer_id {
        format!("{} ({})", capabilities.device_id.0, platform_label(&capabilities.platform))
    } else {
        peer_id.0.clone()
    };
    let summary = format!(
        "PC executed {} in {} ms · {:.1} ms round-trip · checksum verified",
        operation, execution_time_ms, wall_ms
    );
    Ok(PeerJobResult {
        status: "completed".to_string(),
        summary,
        peer_device_id: capabilities.device_id.0,
        peer_device_name: peer_name,
        peer_platform: platform_label(&capabilities.platform).to_string(),
        peer_arch: arch_label(&capabilities.arch).to_string(),
        peer_cpu_cores: capabilities.cpu_cores,
        peer_memory_total_bytes: capabilities.memory_total_bytes,
        peer_memory_available_bytes: capabilities.memory_available_bytes,
        peer_platform_version: capabilities.platform_version,
        operation: operation.to_string(),
        execution_time_ms,
        wall_ms,
        verified,
        checksum_hex: crate::app::encode_hex(&checksum),
        output_base64: base64_encode(&data),
        output_size_bytes,
    })
}

/// Fixed warmup/boost job used by the Simple Mode switch.
pub async fn boost_peer(
    worker: &Arc<AndroidWorkerApp>,
    address: &str,
    peer_device_id: &str,
) -> Result<PeerJobResult, String> {
    let input = b"tetramesh-boost".to_vec();
    let mut result = submit_peer_job(worker, address, peer_device_id, "blake3", &input).await?;
    let expected = tetramesh_runtime::blake3_hash(&input);
    let output = crate::app::base64_decode(&result.output_base64)?;
    if output != expected {
        return Err("PC boost warmup checksum mismatch".into());
    }
    result.summary = format!("PC boosted · {}", result.summary);
    Ok(result)
}

fn android_api_level() -> i32 {
    // Best-effort; the TMP hello value is informational only.
    std::env::var("ANDROID_API_LEVEL")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

/// Parse an `address:port` string for callers that only have a host and port.
pub fn parse_peer_addr(host: &str, port: u16) -> Result<SocketAddr, String> {
    let candidate = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    candidate
        .parse()
        .map_err(|e| format!("invalid peer address '{candidate}': {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::AndroidConfig;
    use crate::network::start_worker_server;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "tetramesh-peer-{tag}-{}",
            uuid::Uuid::new_v4()
        ));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    #[tokio::test]
    async fn phone_to_pc_boost_and_job_verify_over_tls() {
        let pc_dir = temp_dir("pc");
        let phone_dir = temp_dir("phone");
        let pc = AndroidWorkerApp::new();
        pc.initialize(AndroidConfig {
            device_id: "pc-peer-test".into(),
            device_name: Some("PC Peer Test".into()),
            state_dir: Some(pc_dir.to_string_lossy().to_string()),
            platform: Some("linux".into()),
            platform_version: Some("linux test".into()),
            ..Default::default()
        })
        .await
        .unwrap();
        let server = start_worker_server(pc.clone(), "127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        let addr = server.local_addr();

        let phone = AndroidWorkerApp::new();
        phone
            .initialize(AndroidConfig {
                device_id: "phone-peer-test".into(),
                device_name: Some("Phone Peer Test".into()),
                state_dir: Some(phone_dir.to_string_lossy().to_string()),
                platform: Some("android".into()),
                platform_version: Some("Android test".into()),
                ..Default::default()
            })
            .await
            .unwrap();

        let pc_payload = pc.pairing_payload(Some(addr)).await;
        let phone_payload = phone.pairing_payload(None).await;
        phone
            .pair_peer_qr(&pc_payload.to_pairing_key().unwrap())
            .await
            .unwrap();
        pc.pair_peer_qr(&phone_payload.to_pairing_key().unwrap())
            .await
            .unwrap();

        let boost = boost_peer(&phone, &addr.to_string(), "pc-peer-test")
            .await
            .expect("phone -> PC boost");
        assert!(boost.verified);
        assert_eq!(boost.peer_platform, "linux");
        assert_eq!(boost.operation, "blake3");

        let input = b"bidirectional-wifi-resource-sharing".to_vec();
        let result = submit_peer_job(
            &phone,
            &addr.to_string(),
            "pc-peer-test",
            "blake3",
            &input,
        )
        .await
        .expect("phone -> PC job");
        let output = crate::app::base64_decode(&result.output_base64).unwrap();
        assert_eq!(output, tetramesh_runtime::blake3_hash(&input));

        // Restarting the PC worker with the same state dir must keep its
        // identity and pinned phone cert so existing pairing still works.
        server.shutdown().await;
        let pc2 = AndroidWorkerApp::new();
        pc2.initialize(AndroidConfig {
            device_id: "pc-peer-test".into(),
            device_name: Some("PC Peer Test".into()),
            state_dir: Some(pc_dir.to_string_lossy().to_string()),
            platform: Some("linux".into()),
            platform_version: Some("linux test".into()),
            ..Default::default()
        })
        .await
        .unwrap();
        let pc2_payload = pc2.pairing_payload(Some(addr)).await;
        assert_eq!(pc2_payload.fingerprint, pc_payload.fingerprint);
        let server2 = start_worker_server(pc2.clone(), "127.0.0.1:0".parse().unwrap())
            .await
            .unwrap();
        let addr2 = server2.local_addr();
        let boost2 = boost_peer(&phone, &addr2.to_string(), "pc-peer-test")
            .await
            .expect("phone -> restarted PC boost");
        assert!(boost2.verified);
        server2.shutdown().await;

        let _ = std::fs::remove_dir_all(&pc_dir);
        let _ = std::fs::remove_dir_all(&phone_dir);
    }
}
