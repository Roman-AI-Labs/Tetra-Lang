//! Device identity and certificate management (Section 36.3-36.4).
//!
//! TetraMesh uses **no CA infrastructure** (a deliberate choice, Section 36.3).
//! Each device holds a long-term `Ed25519` identity key pair and a self-signed
//! X.509 certificate. The public certificate is exchanged out-of-band during
//! pairing (QR code scan, Section 36.4 step 2) and pinned in the local
//! `trusted_peers` store. On every connection the peer's presented certificate
//! is compared by fingerprint against the pinned set — there is no CA chain
//! validation.
//!
//! This module is the single place where:
//!
//! - a device identity (key + cert) is **generated** ([`DeviceIdentity::generate`]),
//! - a certificate is **pinned** / **revoked** ([`TrustStore`]),
//! - a certificate's stable **fingerprint** is computed for the QR payload and
//!   the UI ([`certificate_fingerprint`]).
//!
//! The TLS layer ([`crate::tls`]) consumes these to build rustls configs that
//! actually require mutual authentication.

use rcgen::{CertificateParams, DistinguishedName, DnType, KeyPair};
use rustls::{Certificate, PrivateKey};
use sha2::{Digest, Sha256};
use std::collections::HashSet;

/// Signed X.509 certificate validity period, in days (rcgen uses days).
/// 365 days per Section 36.4 step 6.
const CERT_VALIDITY_DAYS: i64 = 365;

/// A device's long-term identity: an `Ed25519` key pair and its self-signed
/// certificate (Section 36.3 `KeyMaterial`).
#[derive(Clone)]
pub struct DeviceIdentity {
    /// The self-signed X.509 certificate (DER).
    pub certificate: Certificate,
    /// The matching private key (PKCS#8 DER).
    pub private_key: PrivateKey,
}

impl DeviceIdentity {
    /// Generate a fresh `Ed25519` identity for a device (Section 36.4 step 1).
    ///
    /// `device_id` is embedded in the certificate `CN` so a fingerprint also
    /// binds the identity to the device id.
    pub fn generate(device_id: &str) -> Result<Self, IdentityError> {
        let key_pair = KeyPair::generate(&rcgen::PKCS_ED25519)
            .map_err(|e| IdentityError::Generation(e.to_string()))?;

        let mut params = CertificateParams::new(vec!["tetramesh".to_string()]);
        let mut dn = DistinguishedName::new();
        dn.push(DnType::CommonName, format!("TetraMesh Device {device_id}"));
        dn.push(DnType::OrganizationName, "TetraMesh".to_string());
        params.distinguished_name = dn;
        params.alg = &rcgen::PKCS_ED25519;

        let now = time::OffsetDateTime::now_utc();
        params.not_before = now - time::Duration::days(1);
        params.not_after = now + time::Duration::days(CERT_VALIDITY_DAYS);
        params.key_pair = Some(key_pair);

        let cert = rcgen::Certificate::from_params(params)
            .map_err(|e| IdentityError::Generation(e.to_string()))?;

        let certificate = Certificate(
            cert.serialize_der()
                .map_err(|e| IdentityError::Generation(e.to_string()))?,
        );
        let private_key = PrivateKey(cert.serialize_private_key_der());

        Ok(Self {
            certificate,
            private_key,
        })
    }

    /// The stable fingerprint used for pinning, the QR payload, and the UI
    /// (Section 36.4 steps 2-3).
    pub fn fingerprint(&self) -> CertFingerprint {
        certificate_fingerprint(&self.certificate)
    }

    /// Serialise this identity (certificate + private key, hex encoded) so it
    /// can be persisted across process restarts. Keeping the same identity is
    /// what lets a paired phone and PC reconnect over Wi-Fi without re-pairing.
    pub fn to_persisted_json(&self) -> Result<String, IdentityError> {
        Ok(serde_json::json!({
            "version": 1,
            "certificate_hex": hex_encode(&self.certificate.0),
            "private_key_hex": hex_encode(&self.private_key.0),
        })
        .to_string())
    }

    /// Restore an identity previously produced by [`to_persisted_json`].
    pub fn from_persisted_json(json: &str) -> Result<Self, IdentityError> {
        let value: serde_json::Value = serde_json::from_str(json)
            .map_err(|e| IdentityError::Generation(format!("invalid identity file: {e}")))?;
        let cert_hex = value
            .get("certificate_hex")
            .and_then(|v| v.as_str())
            .ok_or_else(|| IdentityError::Generation("identity file missing certificate_hex".into()))?;
        let key_hex = value
            .get("private_key_hex")
            .and_then(|v| v.as_str())
            .ok_or_else(|| IdentityError::Generation("identity file missing private_key_hex".into()))?;
        let certificate = Certificate(
            hex_decode(cert_hex)
                .ok_or_else(|| IdentityError::Generation("invalid certificate_hex".into()))?,
        );
        let private_key = PrivateKey(
            hex_decode(key_hex)
                .ok_or_else(|| IdentityError::Generation("invalid private_key_hex".into()))?,
        );
        Ok(Self {
            certificate,
            private_key,
        })
    }

    /// Load a persisted identity from `path`, or generate and atomically save a
    /// new one bound to `device_id` when the file does not exist yet.
    pub fn load_or_create(path: &std::path::Path, device_id: &str) -> Result<Self, IdentityError> {
        if let Ok(json) = std::fs::read_to_string(path) {
            if let Ok(identity) = Self::from_persisted_json(&json) {
                return Ok(identity);
            }
        }
        let identity = Self::generate(device_id)?;
        identity.save(path)?;
        Ok(identity)
    }

    /// Persist this identity to `path` using a temp file + rename so a crash
    /// cannot leave a half-written key.
    pub fn save(&self, path: &std::path::Path) -> Result<(), IdentityError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| IdentityError::Generation(format!("create identity dir: {e}")))?;
        }
        let json = self.to_persisted_json()?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json)
            .map_err(|e| IdentityError::Generation(format!("write identity temp: {e}")))?;
        std::fs::rename(&tmp, path)
            .map_err(|e| IdentityError::Generation(format!("replace identity file: {e}")))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn hex_decode(input: &str) -> Option<Vec<u8>> {
    let cleaned: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    if cleaned.len() % 2 != 0 {
        return None;
    }
    let bytes = cleaned.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        let hi = (pair[0] as char).to_digit(16)?;
        let lo = (pair[1] as char).to_digit(16)?;
        out.push(((hi << 4) | lo) as u8);
    }
    Some(out)
}

/// A SHA-256 fingerprint of a DER-encoded certificate.
///
/// Displayed as colon-separated uppercase hex (the conventional certificate
/// fingerprint format) and compared by equality when pinning.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CertFingerprint(pub [u8; 32]);

impl CertFingerprint {
    /// Colon-separated uppercase hex, e.g. `AB:CD:...`.
    pub fn to_colon_hex(&self) -> String {
        let mut s = String::with_capacity(32 * 3 - 1);
        for (i, b) in self.0.iter().enumerate() {
            if i > 0 {
                s.push(':');
            }
            s.push_str(&format!("{b:02X}"));
        }
        s
    }
}

impl std::fmt::Display for CertFingerprint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.to_colon_hex())
    }
}

/// Compute the SHA-256 fingerprint of a DER certificate.
pub fn certificate_fingerprint(cert: &Certificate) -> CertFingerprint {
    let mut hasher = Sha256::new();
    hasher.update(&cert.0);
    let mut out = [0u8; 32];
    out.copy_from_slice(&hasher.finalize());
    CertFingerprint(out)
}

/// The pinned peer certificate store (Section 36.3 `trusted_peers`).
///
/// Keyed by [`CertFingerprint`]; revocation is immediate (Section 36.4 step 5).
#[derive(Default, Clone)]
pub struct TrustStore {
    pinned: HashSet<CertFingerprint>,
    certs: Vec<Certificate>,
}

impl TrustStore {
    /// An empty trust store (no peers paired yet).
    pub fn new() -> Self {
        Self::default()
    }

    /// Pin a peer certificate (Section 36.4 step 3). Returns its fingerprint.
    pub fn pin(&mut self, cert: Certificate) -> CertFingerprint {
        let fp = certificate_fingerprint(&cert);
        if self.pinned.insert(fp.clone()) {
            self.certs.push(cert);
        }
        fp
    }

    /// Revoke a previously pinned certificate (Section 36.4 step 5).
    pub fn revoke(&mut self, fp: &CertFingerprint) -> bool {
        let removed = self.pinned.remove(fp);
        if removed {
            self.certs.retain(|c| &certificate_fingerprint(c) != fp);
        }
        removed
    }

    /// Whether a presented certificate is trusted (pinned).
    pub fn is_trusted(&self, cert: &Certificate) -> bool {
        self.pinned.contains(&certificate_fingerprint(cert))
    }

    /// All pinned certificates (for building a rustls root store).
    pub fn certificates(&self) -> &[Certificate] {
        &self.certs
    }

    /// Number of pinned peers.
    pub fn len(&self) -> usize {
        self.pinned.len()
    }

    /// Whether the store is empty.
    pub fn is_empty(&self) -> bool {
        self.pinned.is_empty()
    }
}

/// Errors from identity generation.
#[derive(Debug, thiserror::Error)]
pub enum IdentityError {
    #[error("certificate generation failed: {0}")]
    Generation(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_distinct_identities() {
        let a = DeviceIdentity::generate("device-a").unwrap();
        let b = DeviceIdentity::generate("device-b").unwrap();
        assert_ne!(a.fingerprint(), b.fingerprint());
        assert!(a.certificate.0.len() > 100);
        assert!(!a.private_key.0.is_empty());
    }

    #[test]
    fn fingerprint_is_stable() {
        let id = DeviceIdentity::generate("device-a").unwrap();
        assert_eq!(id.fingerprint(), id.fingerprint());
        assert_eq!(id.fingerprint().to_colon_hex().len(), 32 * 3 - 1);
    }

    #[test]
    fn trust_store_pin_and_verify() {
        let peer = DeviceIdentity::generate("peer").unwrap();
        let mut store = TrustStore::new();
        assert!(!store.is_trusted(&peer.certificate));
        let fp = store.pin(peer.certificate.clone());
        assert!(store.is_trusted(&peer.certificate));
        assert_eq!(store.len(), 1);
        assert_eq!(fp, peer.fingerprint());
    }

    #[test]
    fn trust_store_revocation_is_immediate() {
        let peer = DeviceIdentity::generate("peer").unwrap();
        let mut store = TrustStore::new();
        let fp = store.pin(peer.certificate.clone());
        assert!(store.revoke(&fp));
        assert!(!store.is_trusted(&peer.certificate));
        assert!(store.is_empty());
    }

    #[test]
    fn untrusted_certificate_rejected() {
        let pinned = DeviceIdentity::generate("pinned").unwrap();
        let attacker = DeviceIdentity::generate("attacker").unwrap();
        let mut store = TrustStore::new();
        store.pin(pinned.certificate.clone());
        assert!(!store.is_trusted(&attacker.certificate));
    }

    #[test]
    fn persisted_identity_survives_restart() {
        let dir = std::env::temp_dir().join(format!("tetramesh-id-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("identity.json");
        let first = DeviceIdentity::load_or_create(&path, "device-persist").unwrap();
        let second = DeviceIdentity::load_or_create(&path, "device-persist").unwrap();
        assert_eq!(first.fingerprint(), second.fingerprint());
        assert_eq!(first.certificate.0, second.certificate.0);
        let json = first.to_persisted_json().unwrap();
        let restored = DeviceIdentity::from_persisted_json(&json).unwrap();
        assert_eq!(first.fingerprint(), restored.fingerprint());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
