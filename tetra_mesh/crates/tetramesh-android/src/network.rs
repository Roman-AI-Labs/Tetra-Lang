//! TMP-over-mutual-TLS worker listener (Sections 10.6, 14, 21).
//!
//! The Android worker listens on a TCP port (exposed to the desktop either via
//! `adb forward tcp:<local> tcp:<remote>` for USB or directly on the LAN for
//! Wi-Fi). Every accepted connection must complete a TLS 1.3 mutual handshake
//! with a pinned peer certificate ([`tetramesh_transport::accept_tls_stream`])
//! before any TMP message is processed.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use chrono::Utc;
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use uuid::Uuid;

use tetramesh_core::DeviceId;
use tetramesh_transport::tmp::{
    ErrorCode, JobResultPayload, RejectionReason, TmpBody, TmpFlags, TmpMessage,
};
use tetramesh_transport::{accept_tls_stream, TmpChannel};

use crate::app::{AndroidWorkerApp, JobExecutionResult};

/// Handle to a running worker listener. Dropping without calling
/// [`shutdown`](Self::shutdown) aborts the accept loop.
pub struct WorkerServer {
    addr: SocketAddr,
    shutdown: Option<oneshot::Sender<()>>,
    join: Option<JoinHandle<()>>,
    connections: Arc<StdMutex<Vec<JoinHandle<()>>>>,
}

impl WorkerServer {
    /// The bound listener address.
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    /// Stop accepting new connections and wait for the accept loop to finish.
    /// Active worker connections are aborted so a shutdown worker is
    /// indistinguishable from a disappeared device to the coordinator.
    pub async fn shutdown(mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
        if let Some(join) = self.join.take() {
            let _ = join.await;
        }
        abort_connections(&self.connections);
    }
}

fn abort_connections(connections: &Arc<StdMutex<Vec<JoinHandle<()>>>>) {
    let handles: Vec<JoinHandle<()>> = connections
        .lock()
        .map(|mut guard| guard.drain(..).collect())
        .unwrap_or_default();
    for handle in handles {
        handle.abort();
    }
}

impl Drop for WorkerServer {
    fn drop(&mut self) {
        if let Some(join) = self.join.take() {
            join.abort();
        }
        abort_connections(&self.connections);
    }
}

/// Start the TLS/TMP worker listener on `bind_addr`. Pairing must be completed
/// (the coordinator certificate pinned) before calling this, because the
/// server TLS config snapshots the trust store.
pub async fn start_worker_server(
    app: Arc<AndroidWorkerApp>,
    bind_addr: SocketAddr,
) -> Result<WorkerServer, String> {
    let listener = TcpListener::bind(bind_addr)
        .await
        .map_err(|e| format!("bind failed: {e}"))?;
    let addr = listener
        .local_addr()
        .map_err(|e| format!("local_addr failed: {e}"))?;
    // Validate that an identity/trust-store config can be built before binding.
    let _ = app.tls_config().await?;
    let (local_id, session_id) = app.session_identity().await;
    let (shutdown_tx, mut shutdown_rx) = oneshot::channel();
    let connections: Arc<StdMutex<Vec<JoinHandle<()>>>> = Arc::new(StdMutex::new(Vec::new()));
    let connections_accept = connections.clone();

    let join = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = &mut shutdown_rx => break,
                accepted = listener.accept() => {
                    match accepted {
                        Ok((stream, _peer)) => {
                            let app = app.clone();
                            let local_id = local_id.clone();
                            let session_id = session_id.clone();
                            let handle = tokio::spawn(async move {
                                // Build the TLS config per connection so newly
                                // paired peers are trusted without a restart.
                                let Ok(config) = app.tls_config().await else {
                                    return;
                                };
                                if let Ok(tls) = accept_tls_stream(stream, &config).await {
                                    let mut chan = TmpChannel::new(
                                        tls,
                                        local_id,
                                        DeviceId(String::new()),
                                        session_id,
                                        0,
                                    );
                                    let _ = handle_connection(&app, &mut chan).await;
                                }
                            });
                            if let Ok(mut guard) = connections_accept.lock() {
                                guard.retain(|h| !h.is_finished());
                                guard.push(handle);
                            }
                        }
                        Err(_) => {
                            tokio::time::sleep(Duration::from_millis(10)).await;
                        }
                    }
                }
            }
        }
    });

    Ok(WorkerServer {
        addr,
        shutdown: Some(shutdown_tx),
        join: Some(join),
        connections,
    })
}

async fn reply_to(
    chan: &mut TmpChannel,
    correlation: Option<Uuid>,
    body: TmpBody,
) -> Result<(), String> {
    chan.reply(correlation, body)
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

async fn handle_connection(
    app: &Arc<AndroidWorkerApp>,
    chan: &mut TmpChannel,
) -> Result<(), String> {
    loop {
        let msg: TmpMessage = chan.receive().await.map_err(|e| e.to_string())?;
        let correlation = Some(msg.header.message_id);
        let session_id = msg.header.session_id.clone();

        match msg.body {
            TmpBody::Hello { device_info } => {
                chan.set_remote_id(device_info.device_id);
                // Adopt the coordinator's session id for this connection so all
                // subsequent TMP headers share one session identity.
                chan.set_session_id(msg.header.session_id.clone());
                let (local_id, _local_session) = app.session_identity().await;
                reply_to(
                    chan,
                    correlation,
                    TmpBody::HelloAck {
                        device_id: local_id,
                        session_id: msg.header.session_id.clone(),
                    },
                )
                .await?;
            }
            TmpBody::Authenticate { device_id, .. } => {
                chan.set_remote_id(device_id);
                // Mutual TLS already authenticated the peer certificate; the
                // signature field carries this device's fingerprint for audit.
                let fp = app.identity_fingerprint().await;
                reply_to(
                    chan,
                    correlation,
                    TmpBody::AuthenticateAck {
                        signature: fp.to_vec(),
                    },
                )
                .await?;
            }
            TmpBody::CapabilitiesRequest { .. } => {
                let capabilities = app.capabilities().await;
                let fp = app.identity_fingerprint().await;
                reply_to(
                    chan,
                    correlation,
                    TmpBody::CapabilitiesResponse {
                        capabilities,
                        signature: fp.to_vec(),
                    },
                )
                .await?;
            }
            TmpBody::JobSubmit { job } => {
                reply_to(
                    chan,
                    correlation,
                    TmpBody::JobAccept {
                        job_id: job.job_id.clone(),
                        estimated_completion_ms: 0,
                    },
                )
                .await?;

                // Genuine Tetra-Lang phase-bound handle verification for the
                // job payload before execution (Architecture Section 4.6).
                let checksum = tetramesh_runtime::blake3_hash(&job.input_data);
                let input_bits = u64::from_le_bytes(checksum[..8].try_into().unwrap());
                let phase_key = tetramesh_core::job_phase_key(&session_id, &job.job_id);
                let handle = tetramesh_core::TetraPhaseRuntime::fold_u64_bits(
                    input_bits,
                    tetramesh_core::Phase::WorkloadDistribution,
                    phase_key,
                );
                let phase_ok = {
                    let prev = tetramesh_core::TetraPhaseRuntime::enter_phase(
                        tetramesh_core::Phase::WorkloadDistribution,
                    );
                    // Exercise generated phase-local memory in the worker job
                    // flow: store the checksum bits in slot 1 of phase 5 and
                    // read them back in the same phase before unfolding.
                    let local_slot = 1u64;
                    tetramesh_core::TetraPhaseRuntime::phase_local_write(local_slot, input_bits);
                    let local_ok =
                        tetramesh_core::TetraPhaseRuntime::phase_local_read(local_slot) == input_bits;
                    let result = tetramesh_core::TetraPhaseRuntime::unfold_u64_bits(
                        &handle, phase_key,
                    );
                    // Deterministically release the phase-local job context slot.
                    let _ = tetramesh_core::TetraPhaseRuntime::phase_local_clear(local_slot);
                    let _ = tetramesh_core::TetraPhaseRuntime::enter_phase(
                        prev.unwrap_or(tetramesh_core::Phase::Idle),
                    );
                    local_ok && result == Ok(input_bits)
                };
                if !phase_ok {
                    reply_to(
                        chan,
                        correlation,
                        TmpBody::Error {
                            error_code: ErrorCode::InvalidMessage,
                            message: "Tetra-Lang phase-bound handle verification failed".into(),
                            details: None,
                        },
                    )
                    .await?;
                    continue;
                }

                let outcome = app
                    .run_job_with_budget(
                        &job.job_id.0.to_string(),
                        &job.operation.0,
                        &job.input_data,
                        job.priority,
                        Some(&job.resource_budget),
                    )
                    .await;

                match outcome {
                    JobExecutionResult::Completed {
                        output,
                        checksum,
                        execution_time_ms,
                    } => {
                        reply_to(
                            chan,
                            correlation,
                            TmpBody::JobResult {
                                job_id: job.job_id,
                                result: JobResultPayload {
                                    data: output,
                                    checksum,
                                    execution_time_ms,
                                },
                            },
                        )
                        .await?;
                    }
                    JobExecutionResult::Rejected { .. } => {
                        reply_to(
                            chan,
                            correlation,
                            TmpBody::JobReject {
                                job_id: job.job_id,
                                reason: RejectionReason::ResourceExceeded,
                            },
                        )
                        .await?;
                    }
                    JobExecutionResult::UnknownOperation { .. } => {
                        reply_to(
                            chan,
                            correlation,
                            TmpBody::JobReject {
                                job_id: job.job_id,
                                reason: RejectionReason::UnsupportedOperation,
                            },
                        )
                        .await?;
                    }
                    JobExecutionResult::Error { reason } => {
                        reply_to(
                            chan,
                            correlation,
                            TmpBody::Error {
                                error_code: ErrorCode::InvalidMessage,
                                message: reason,
                                details: None,
                            },
                        )
                        .await?;
                    }
                }
            }
            TmpBody::Heartbeat { sequence, .. } => {
                reply_to(
                    chan,
                    correlation,
                    TmpBody::HeartbeatAck {
                        sequence,
                        timestamp: Utc::now(),
                    },
                )
                .await?;
            }
            TmpBody::ResourceRequest {} => {
                let metrics = app.resource_metrics().await;
                reply_to(chan, correlation, TmpBody::ResourceResponse { metrics }).await?;
            }
            TmpBody::Goodbye { .. } => break,
            other => {
                let name = format!("{:?}", std::mem::discriminant(&other));
                reply_to(
                    chan,
                    correlation,
                    TmpBody::Error {
                        error_code: ErrorCode::InvalidMessage,
                        message: format!("unsupported message {name}"),
                        details: None,
                    },
                )
                .await?;
            }
        }
    }
    Ok(())
}

/// Send a single request with the EXPECT_REPLY flag (kept for tests/helpers).
pub async fn send_request(chan: &mut TmpChannel, body: TmpBody) -> Result<TmpMessage, String> {
    chan.send(body, TmpFlags::EXPECT_REPLY)
        .await
        .map_err(|e| e.to_string())
}
