//! Mutual-TLS TMP session channel (Sections 10.6, 14).
//!
//! Provides the small amount of plumbing shared by the desktop coordinator and
//! the Android worker:
//!
//! - [`connect_tls`] opens a TCP connection and performs a TLS 1.3 handshake
//!   presenting this device's certificate and verifying the server against the
//!   pinned [`TrustStore`](crate::identity::TrustStore).
//! - [`accept_tls`] performs the server side of the same handshake (client
//!   certificate required) and enforces the exact pinned fingerprint.
//! - [`TmpChannel`] wraps the TLS stream with the TMP length-prefixed framing
//!   and MessagePack codec, assigning monotonically increasing sequence
//!   numbers per session (Section 14.6).

use std::net::SocketAddr;
use std::sync::Arc;

use chrono::Utc;
use tetramesh_core::{DeviceId, SessionId};
use tokio::io::{ReadHalf, WriteHalf};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::{TlsAcceptor, TlsConnector, TlsStream};
use uuid::Uuid;

use crate::tls::TlsConfig;
use crate::tmp::codec;
use crate::tmp::framing::{FrameReader, FrameWriter};
use crate::tmp::{TmpBody, TmpFlags, TmpHeader, TmpMessage, TMP_PROTOCOL_VERSION};
use crate::transport::TransportError;

/// Open a TCP connection to `addr`, perform a mutual-TLS handshake, and verify
/// the peer's presented certificate is exactly pinned in `config`.
pub async fn connect_tls(
    addr: SocketAddr,
    server_name: &str,
    config: &TlsConfig,
) -> Result<TlsStream<TcpStream>, TransportError> {
    let stream = TcpStream::connect(addr)
        .await
        .map_err(|e| TransportError::ConnectionFailed(format!("TCP connect failed: {e}")))?;
    let connector = TlsConnector::from(Arc::new(config.client_config.clone()));
    let domain = rustls::ServerName::try_from(server_name)
        .map_err(|e| TransportError::ConnectionFailed(format!("invalid server name: {e}")))?;
    let tls_stream = connector
        .connect(domain, stream)
        .await
        .map_err(|e| TransportError::ConnectionFailed(format!("TLS handshake failed: {e}")))?;

    verify_pinned_peer(tls_stream.get_ref().1.peer_certificates(), config)?;
    Ok(TlsStream::Client(tls_stream))
}

/// Accept one TCP connection and perform the server side of the mutual-TLS
/// handshake. The client certificate is required by the server config and is
/// additionally checked by exact fingerprint against the pinned trust store.
pub async fn accept_tls(
    listener: &TcpListener,
    config: &TlsConfig,
) -> Result<(TlsStream<TcpStream>, SocketAddr), TransportError> {
    let (stream, peer_addr) = listener
        .accept()
        .await
        .map_err(|e| TransportError::ConnectionFailed(format!("TCP accept failed: {e}")))?;
    let tls_stream = accept_tls_stream(stream, config).await?;
    Ok((tls_stream, peer_addr))
}

/// Perform the server side of the mutual-TLS handshake on an already-accepted
/// TCP stream (used by select loops that also watch a shutdown signal).
pub async fn accept_tls_stream(
    stream: TcpStream,
    config: &TlsConfig,
) -> Result<TlsStream<TcpStream>, TransportError> {
    let acceptor = TlsAcceptor::from(Arc::new(config.server_config.clone()));
    let tls_stream = acceptor
        .accept(stream)
        .await
        .map_err(|e| TransportError::AuthenticationFailed(format!("TLS accept failed: {e}")))?;
    verify_pinned_peer(tls_stream.get_ref().1.peer_certificates(), config)?;
    Ok(TlsStream::Server(tls_stream))
}

fn verify_pinned_peer(
    certs: Option<&[rustls::Certificate]>,
    config: &TlsConfig,
) -> Result<(), TransportError> {
    let Some(certs) = certs else {
        return Err(TransportError::AuthenticationFailed(
            "peer presented no certificate".into(),
        ));
    };
    let Some(leaf) = certs.first() else {
        return Err(TransportError::AuthenticationFailed(
            "peer certificate chain is empty".into(),
        ));
    };
    if config.require_mutual_auth && !config.verify_peer_certificate(leaf) {
        return Err(TransportError::AuthenticationFailed(
            "peer certificate is not pinned in the trust store".into(),
        ));
    }
    Ok(())
}

/// Framed TMP message channel over an established TLS stream.
pub struct TmpChannel {
    reader: FrameReader<ReadHalf<TlsStream<TcpStream>>>,
    writer: FrameWriter<WriteHalf<TlsStream<TcpStream>>>,
    local_id: DeviceId,
    remote_id: DeviceId,
    session_id: SessionId,
    phase_id: u32,
    next_sequence: u64,
    expected_remote_sequence: u64,
}

impl TmpChannel {
    /// Wrap an established TLS stream (client or server side).
    pub fn new(
        stream: TlsStream<TcpStream>,
        local_id: DeviceId,
        remote_id: DeviceId,
        session_id: SessionId,
        phase_id: u32,
    ) -> Self {
        let (rh, wh) = tokio::io::split(stream);
        Self {
            reader: FrameReader::new(rh),
            writer: FrameWriter::new(wh),
            local_id,
            remote_id,
            session_id,
            phase_id,
            next_sequence: 0,
            expected_remote_sequence: 0,
        }
    }

    /// Open a client channel to a worker listener.
    pub async fn connect(
        addr: SocketAddr,
        server_name: &str,
        config: &TlsConfig,
        local_id: DeviceId,
        remote_id: DeviceId,
        session_id: SessionId,
    ) -> Result<Self, TransportError> {
        let stream = connect_tls(addr, server_name, config).await?;
        Ok(Self::new(stream, local_id, remote_id, session_id, 0))
    }

    /// Accept a server-side channel.
    pub async fn accept(
        listener: &TcpListener,
        config: &TlsConfig,
        local_id: DeviceId,
        session_id: SessionId,
    ) -> Result<(Self, SocketAddr), TransportError> {
        let (stream, peer_addr) = accept_tls(listener, config).await?;
        Ok((
            Self::new(
                stream,
                local_id,
                DeviceId(String::new()),
                session_id,
                0,
            ),
            peer_addr,
        ))
    }

    pub fn local_id(&self) -> &DeviceId {
        &self.local_id
    }

    pub fn remote_id(&self) -> &DeviceId {
        &self.remote_id
    }

    pub fn set_remote_id(&mut self, remote_id: DeviceId) {
        self.remote_id = remote_id;
    }

    pub fn session_id(&self) -> &SessionId {
        &self.session_id
    }

    /// Adopt the coordinator's session id after the initial Hello (the worker
    /// listener starts with its own local session id before any peer connects).
    pub fn set_session_id(&mut self, session_id: SessionId) {
        self.session_id = session_id;
    }

    pub fn set_phase(&mut self, phase_id: u32) {
        self.phase_id = phase_id;
    }

    pub fn next_sequence(&self) -> u64 {
        self.next_sequence
    }

    /// Number of remote messages accepted so far.
    pub fn expected_remote_sequence(&self) -> u64 {
        self.expected_remote_sequence
    }

    /// Send a TMP body, returning the message (including its assigned id).
    pub async fn send(&mut self, body: TmpBody, flags: TmpFlags) -> Result<TmpMessage, TransportError> {
        self.send_with_correlation(body, flags, None).await
    }

    /// Send a TMP body with an optional correlation id (request/response).
    pub async fn send_with_correlation(
        &mut self,
        body: TmpBody,
        flags: TmpFlags,
        correlation_id: Option<Uuid>,
    ) -> Result<TmpMessage, TransportError> {
        let message_id = Uuid::new_v4();
        let header = TmpHeader {
            version: TMP_PROTOCOL_VERSION,
            message_id,
            correlation_id,
            timestamp: Utc::now(),
            sender_id: self.local_id.clone(),
            recipient_id: self.remote_id.clone(),
            session_id: self.session_id.clone(),
            phase_id: self.phase_id,
            sequence_number: self.next_sequence,
            flags,
        };
        self.next_sequence += 1;
        let message = TmpMessage { header, body };
        let payload = codec::encode(&message, false)
            .map_err(|e| TransportError::SendFailed(e.to_string()))?;
        self.writer
            .write_frame(&payload)
            .await
            .map_err(|e| TransportError::SendFailed(e.to_string()))?;
        Ok(message)
    }

    /// Send a request (EXPECT_REPLY flag) and wait for the next TMP message.
    pub async fn request(&mut self, body: TmpBody) -> Result<TmpMessage, TransportError> {
        self.send(body, TmpFlags::EXPECT_REPLY).await?;
        self.receive().await
    }

    /// Receive the next TMP message, enforcing protocol version, session
    /// binding, recipient binding, and monotonic sequence numbers (replay
    /// protection, Sections 14.6-14.7).
    pub async fn receive(&mut self) -> Result<TmpMessage, TransportError> {
        let payload = self
            .reader
            .read_frame()
            .await
            .map_err(|e| TransportError::ReceiveFailed(e.to_string()))?
            .ok_or_else(|| TransportError::ReceiveFailed("connection closed".into()))?;
        let message =
            codec::decode(&payload).map_err(|e| TransportError::ReceiveFailed(e.to_string()))?;
        // A fresh server-side channel learns the coordinator's session id from
        // the initial Hello before validating session-bound headers.
        if self.expected_remote_sequence == 0 && matches!(message.body, TmpBody::Hello { .. }) {
            self.session_id = message.header.session_id.clone();
        }
        let next = validate_incoming_header(
            &message.header,
            self.expected_remote_sequence,
            &self.local_id,
            &self.session_id,
        )?;
        self.expected_remote_sequence = next;
        Ok(message)
    }

    /// Send a reply correlated to a request.
    pub async fn reply(
        &mut self,
        correlation_id: Option<Uuid>,
        body: TmpBody,
    ) -> Result<TmpMessage, TransportError> {
        self.send_with_correlation(body, TmpFlags::IS_REPLY, correlation_id)
            .await
    }
}

/// Validate an incoming TMP header against the expected session state.
///
/// Returns the next expected sequence number on success. Rejects:
/// - unsupported protocol versions (Section 14.7),
/// - messages addressed to a different recipient,
/// - messages from a different session,
/// - replayed or out-of-order sequence numbers (Section 14.6).
fn validate_incoming_header(
    header: &TmpHeader,
    expected_sequence: u64,
    local_id: &DeviceId,
    session_id: &SessionId,
) -> Result<u64, TransportError> {
    if header.version != TMP_PROTOCOL_VERSION {
        return Err(TransportError::ProtocolError(format!(
            "unsupported TMP version {} (expected {})",
            header.version, TMP_PROTOCOL_VERSION
        )));
    }
    if header.recipient_id != *local_id {
        return Err(TransportError::ProtocolError(format!(
            "recipient mismatch: expected {}, got {}",
            local_id.0, header.recipient_id.0
        )));
    }
    if header.session_id != *session_id {
        return Err(TransportError::ProtocolError(
            "session id mismatch".to_string(),
        ));
    }
    if header.sequence_number < expected_sequence {
        return Err(TransportError::ProtocolError(format!(
            "replayed or duplicate sequence {} (expected {})",
            header.sequence_number, expected_sequence
        )));
    }
    if header.sequence_number > expected_sequence {
        return Err(TransportError::ProtocolError(format!(
            "sequence gap: expected {}, got {}",
            expected_sequence, header.sequence_number
        )));
    }
    Ok(expected_sequence + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::{DeviceIdentity, TrustStore};
    use crate::tmp::TmpBody;
    use std::net::SocketAddr;
    use std::time::Duration;
    use tetramesh_core::SessionId;
    use uuid::Uuid;

    fn cfg_pair() -> (
        DeviceIdentity,
        DeviceIdentity,
        TlsConfig,
        TlsConfig,
        TrustStore,
        TrustStore,
    ) {
        let a = DeviceIdentity::generate("a").unwrap();
        let b = DeviceIdentity::generate("b").unwrap();
        let mut store_a = TrustStore::new();
        store_a.pin(b.certificate.clone());
        let mut store_b = TrustStore::new();
        store_b.pin(a.certificate.clone());
        let cfg_a =
            TlsConfig::new(vec![a.certificate.clone()], a.private_key.clone(), &store_a).unwrap();
        let cfg_b =
            TlsConfig::new(vec![b.certificate.clone()], b.private_key.clone(), &store_b).unwrap();
        (a, b, cfg_a, cfg_b, store_a, store_b)
    }

    fn header(
        version: u8,
        sender: &str,
        recipient: &str,
        session: &SessionId,
        seq: u64,
    ) -> TmpHeader {
        TmpHeader {
            version,
            message_id: Uuid::new_v4(),
            correlation_id: None,
            timestamp: Utc::now(),
            sender_id: DeviceId(sender.into()),
            recipient_id: DeviceId(recipient.into()),
            session_id: session.clone(),
            phase_id: 6,
            sequence_number: seq,
            flags: TmpFlags::NONE,
        }
    }

    #[test]
    fn header_validation_rejects_replay_gap_and_binding_errors() {
        let local = DeviceId("local".into());
        let session = SessionId(Uuid::new_v4());

        let ok = header(1, "remote", "local", &session, 0);
        assert_eq!(
            validate_incoming_header(&ok, 0, &local, &session).unwrap(),
            1
        );

        // Replay / duplicate.
        assert!(validate_incoming_header(&ok, 1, &local, &session).is_err());
        // Sequence gap.
        let gap = header(1, "remote", "local", &session, 2);
        assert!(validate_incoming_header(&gap, 0, &local, &session).is_err());
        // Wrong recipient.
        let wrong_to = header(1, "remote", "other", &session, 0);
        assert!(validate_incoming_header(&wrong_to, 0, &local, &session).is_err());
        // Wrong session.
        let other_session = SessionId(Uuid::new_v4());
        let wrong_session = header(1, "remote", "local", &other_session, 0);
        assert!(validate_incoming_header(&wrong_session, 0, &local, &session).is_err());
        // Unsupported version.
        let bad_version = header(2, "remote", "local", &session, 0);
        assert!(validate_incoming_header(&bad_version, 0, &local, &session).is_err());
    }

    #[tokio::test]
    async fn mutual_tls_channel_exchanges_tmp_messages() {
        let (a, b, cfg_a, cfg_b, _sa, _sb) = cfg_pair();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr: SocketAddr = listener.local_addr().unwrap();
        let session = SessionId(Uuid::new_v4());
        let session_for_server = session.clone();
        let b_id = DeviceId("b".into());

        let server = tokio::spawn(async move {
            let (mut chan, _peer) = TmpChannel::accept(&listener, &cfg_b, b_id, session_for_server)
                .await
                .unwrap();
            let req = chan.receive().await.unwrap();
            assert_eq!(req.header.sender_id.0, "a");
            chan.set_remote_id(req.header.sender_id.clone());
            chan.reply(
                Some(req.header.message_id),
                TmpBody::HeartbeatAck {
                    sequence: 1,
                    timestamp: Utc::now(),
                },
            )
            .await
            .unwrap();
        });

        let mut client = TmpChannel::connect(
            addr,
            "localhost",
            &cfg_a,
            DeviceId("a".into()),
            DeviceId("b".into()),
            session,
        )
        .await
        .unwrap();
        let reply = tokio::time::timeout(
            Duration::from_secs(5),
            client.request(TmpBody::Heartbeat {
                sequence: 1,
                timestamp: Utc::now(),
            }),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(matches!(reply.body, TmpBody::HeartbeatAck { sequence: 1, .. }));
        assert_eq!(reply.header.sequence_number, 0);
        server.await.unwrap();
        let _ = a;
        let _ = b;
    }

    #[tokio::test]
    async fn malformed_network_frame_is_rejected_without_panic() {
        let (_a, _b, cfg_a, cfg_b, _sa, _sb) = cfg_pair();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let session = SessionId(Uuid::new_v4());

        let server = tokio::spawn(async move {
            let (mut chan, _peer) =
                TmpChannel::accept(&listener, &cfg_b, DeviceId("b".into()), session)
                    .await
                    .unwrap();
            let result = chan.receive().await;
            assert!(result.is_err());
        });

        let tls = connect_tls(addr, "localhost", &cfg_a).await.unwrap();
        let mut writer = FrameWriter::new(tls);
        writer.write_frame(b"not-a-valid-messagepack-frame").await.unwrap();
        drop(writer);

        tokio::time::timeout(Duration::from_secs(5), server)
            .await
            .expect("server did not finish")
            .unwrap();
    }

    #[tokio::test]
    async fn unpinned_client_is_rejected() {
        let (a, _b, _cfg_a, cfg_b, _sa, _sb) = cfg_pair();
        let rogue = DeviceIdentity::generate("rogue").unwrap();
        let mut rogue_store = TrustStore::new();
        rogue_store.pin(_b.certificate.clone());
        let rogue_cfg = TlsConfig::new(
            vec![rogue.certificate.clone()],
            rogue.private_key.clone(),
            &rogue_store,
        )
        .unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let result = accept_tls(&listener, &cfg_b).await;
            assert!(result.is_err());
        });
        let client = connect_tls(addr, "localhost", &rogue_cfg).await;
        // The server must reject the unpinned client certificate; the client
        // handshake may also fail when the server aborts it.
        tokio::time::timeout(Duration::from_secs(5), server)
            .await
            .expect("server did not finish")
            .unwrap();
        let _ = client;
        let _ = a;
    }
}
