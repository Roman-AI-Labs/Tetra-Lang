//! TLS 1.3 configuration and connection management (Section 10.6).
//!
//! All transport channels (USB and Wi-Fi) use **TLS 1.3 with mutual
//! authentication** via `rustls`. Peers present self-signed certificates that
//! were pinned out-of-band at pairing ([`crate::identity`]); there is no CA
//! infrastructure (Section 36.3). ALPN negotiates the `tmp/1.0` protocol.
//!
//! Because pinned peers are self-signed end-entity certificates (not a CA
//! hierarchy), chain building against a `RootCertStore` is the wrong check. We
//! use custom rustls verifiers that implement the architecture's actual rule
//! (Section 36.4 step 4): the peer's end-entity certificate must match one of
//! the pinned SHA-256 fingerprints exactly. Handshake signature verification
//! still uses rustls' default TLS 1.3 signature check against the presented
//! certificate's public key.

use std::sync::Arc;

use rustls::client::{ServerCertVerified, ServerCertVerifier};
use rustls::server::{ClientCertVerified, ClientCertVerifier};
use rustls::{Certificate, ClientConfig, DistinguishedName, PrivateKey, ServerConfig, ServerName};

use crate::identity::{certificate_fingerprint, CertFingerprint, TrustStore};

/// TLS configuration for a node (Sections 10.6, 36.3 `TlsConfig`).
#[derive(Clone)]
pub struct TlsConfig {
    pub server_config: ServerConfig,
    pub client_config: ClientConfig,
    pub certificate_chain: Vec<Certificate>,
    pub private_key: PrivateKey,
    pub trusted_peers: Vec<Certificate>,
    pub require_mutual_auth: bool,
    pub alpn_protocols: Vec<Vec<u8>>,
}

/// TLS connection
pub struct TlsConnection {
    pub stream: tokio_rustls::TlsStream<tokio::net::TcpStream>,
    pub peer_certificate: Option<Certificate>,
}

/// ALPN protocol identifier negotiated for TMP (Section 10.6).
pub const ALPN_TMP: &[u8] = b"tmp/1.0";

/// Exact-pin server certificate verifier (client side).
struct PinnedServerVerifier {
    fingerprints: Vec<CertFingerprint>,
}

impl ServerCertVerifier for PinnedServerVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &Certificate,
        _intermediates: &[Certificate],
        _server_name: &ServerName,
        _scts: &mut dyn Iterator<Item = &[u8]>,
        _ocsp_response: &[u8],
        _now: std::time::SystemTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let fp = certificate_fingerprint(end_entity);
        if self.fingerprints.iter().any(|p| p == &fp) {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::InvalidCertificate(
                rustls::CertificateError::UnknownIssuer,
            ))
        }
    }
}

/// Exact-pin client certificate verifier (server side). Requires a client
/// certificate and accepts only pinned peer certificates.
struct PinnedClientVerifier {
    fingerprints: Vec<CertFingerprint>,
    empty_subjects: Vec<DistinguishedName>,
}

impl ClientCertVerifier for PinnedClientVerifier {
    fn offer_client_auth(&self) -> bool {
        true
    }

    fn client_auth_mandatory(&self) -> bool {
        true
    }

    fn client_auth_root_subjects(&self) -> &[DistinguishedName] {
        &self.empty_subjects
    }

    fn verify_client_cert(
        &self,
        end_entity: &Certificate,
        _intermediates: &[Certificate],
        _now: std::time::SystemTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        let fp = certificate_fingerprint(end_entity);
        if self.fingerprints.iter().any(|p| p == &fp) {
            Ok(ClientCertVerified::assertion())
        } else {
            Err(rustls::Error::InvalidCertificate(
                rustls::CertificateError::UnknownIssuer,
            ))
        }
    }
}

impl TlsConfig {
    /// Build a TLS configuration from this device's identity and the pinned
    /// peer trust store (Section 10.6).
    ///
    /// `certificate_chain` / `private_key` are the local device's certificate
    /// and key ([`crate::identity::DeviceIdentity`]). The `trust_store` holds
    /// the peer certificates pinned at pairing; its fingerprints are the only
    /// certificates accepted on either side of the mutual handshake.
    pub fn new(
        certificate_chain: Vec<Certificate>,
        private_key: PrivateKey,
        trust_store: &TrustStore,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let trusted_peers: Vec<Certificate> = trust_store.certificates().to_vec();
        let fingerprints: Vec<CertFingerprint> = trusted_peers
            .iter()
            .map(certificate_fingerprint)
            .collect();

        let client_verifier = Arc::new(PinnedClientVerifier {
            fingerprints: fingerprints.clone(),
            empty_subjects: Vec::new(),
        });
        // Restrict both sides to TLS 1.3 only (Sections 10.6, 36.7).
        let mut server_config = ServerConfig::builder()
            .with_safe_default_cipher_suites()
            .with_safe_default_kx_groups()
            .with_protocol_versions(&[&rustls::version::TLS13])?
            .with_client_cert_verifier(client_verifier)
            .with_single_cert(certificate_chain.clone(), private_key.clone())?;
        server_config.alpn_protocols = vec![ALPN_TMP.to_vec()];

        let server_verifier = Arc::new(PinnedServerVerifier { fingerprints });
        let mut client_config = ClientConfig::builder()
            .with_safe_default_cipher_suites()
            .with_safe_default_kx_groups()
            .with_protocol_versions(&[&rustls::version::TLS13])?
            .with_custom_certificate_verifier(server_verifier)
            .with_client_auth_cert(certificate_chain.clone(), private_key.clone())?;
        client_config.alpn_protocols = vec![ALPN_TMP.to_vec()];

        Ok(Self {
            server_config,
            client_config,
            certificate_chain,
            private_key,
            trusted_peers,
            require_mutual_auth: true,
            alpn_protocols: vec![ALPN_TMP.to_vec()],
        })
    }

    /// Verify a peer certificate against the pinned peers (Section 36.4 step 4).
    ///
    /// This is an *exact* fingerprint comparison, not CA chain validation: the
    /// peer's end-entity certificate must be one of the pinned certificates.
    pub fn verify_peer_certificate(&self, peer_cert: &Certificate) -> bool {
        let fp = certificate_fingerprint(peer_cert);
        self.trusted_peers
            .iter()
            .any(|cert| certificate_fingerprint(cert) == fp)
    }

    /// The fingerprint of a peer certificate (for logging / UI, Section 36.4).
    pub fn peer_fingerprint(peer_cert: &Certificate) -> CertFingerprint {
        certificate_fingerprint(peer_cert)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::DeviceIdentity;

    #[test]
    fn builds_mutual_auth_config() {
        let local = DeviceIdentity::generate("local").unwrap();
        let peer = DeviceIdentity::generate("peer").unwrap();
        let mut store = TrustStore::new();
        store.pin(peer.certificate.clone());

        let cfg = TlsConfig::new(
            vec![local.certificate.clone()],
            local.private_key.clone(),
            &store,
        )
        .expect("build tls config");
        assert!(cfg.require_mutual_auth);
        assert_eq!(cfg.alpn_protocols, vec![ALPN_TMP.to_vec()]);
        assert!(cfg.verify_peer_certificate(&peer.certificate));
    }

    #[test]
    fn rejects_unpinned_peer_certificate() {
        let local = DeviceIdentity::generate("local").unwrap();
        let peer = DeviceIdentity::generate("peer").unwrap();
        let attacker = DeviceIdentity::generate("attacker").unwrap();
        let mut store = TrustStore::new();
        store.pin(peer.certificate.clone());

        let cfg = TlsConfig::new(
            vec![local.certificate.clone()],
            local.private_key.clone(),
            &store,
        )
        .unwrap();
        assert!(cfg.verify_peer_certificate(&peer.certificate));
        assert!(!cfg.verify_peer_certificate(&attacker.certificate));
    }
}
