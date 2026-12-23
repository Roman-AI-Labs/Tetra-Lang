//! Out-of-band QR pairing (Sections 31.2, 36.4).
//!
//! Pairing is the only moment certificates are exchanged: each device has a
//! self-signed certificate ([`crate::identity::DeviceIdentity`]) and no CA
//! hierarchy. The QR payload carries:
//!
//! - protocol version,
//! - device id and display name,
//! - the certificate fingerprint (Section 31.2),
//! - the certificate DER (base64) so the scanner can pin it without a second
//!   exchange (Section 36.4 step 2),
//! - an optional IP:port endpoint (used by Wi-Fi / ADB-forward TCP).
//!
//! On scan the fingerprint is recomputed from the DER and must equal the
//! advertised fingerprint before the certificate is pinned into the
//! [`TrustStore`](crate::identity::TrustStore).
//!
//! The same self-contained payload can be copied as a compact pairing key
//! (`tm1:<base64>`) for the IP + pairing-key flow when a camera/QR scan is not
//! available. The key is still verified against its advertised fingerprint
//! before pinning; no trust decision is made without that check.

use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use tetramesh_core::DeviceId;

use crate::identity::{certificate_fingerprint, CertFingerprint, DeviceIdentity, TrustStore};

/// Current pairing payload schema version.
pub const PAIRING_VERSION: u8 = 1;

/// Prefix for compact copy/paste pairing keys (base64-encoded QR payload JSON).
pub const PAIRING_KEY_PREFIX: &str = "tm1:";

/// Errors from pairing payload construction or verification.
#[derive(Debug, thiserror::Error)]
pub enum PairingError {
    #[error("pairing payload serialisation failed: {0}")]
    Serialize(String),
    #[error("invalid pairing payload: {0}")]
    Parse(String),
    #[error("unsupported pairing version {0}")]
    UnsupportedVersion(u8),
    #[error("invalid base64 certificate: {0}")]
    Base64(String),
    #[error("certificate fingerprint mismatch: advertised {advertised}, computed {computed}")]
    FingerprintMismatch { advertised: String, computed: String },
    #[error("invalid fingerprint encoding: {0}")]
    InvalidFingerprint(String),
    #[error("invalid endpoint address: {0}")]
    InvalidAddress(String),
}

/// QR pairing payload (Sections 31.2, 36.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingPayload {
    pub version: u8,
    pub device_id: DeviceId,
    pub device_name: String,
    /// SHA-256 certificate fingerprint, colon-separated uppercase hex.
    pub fingerprint: String,
    /// Self-signed certificate DER, standard base64.
    pub certificate_der_base64: String,
    /// Optional `ip:port` endpoint for the worker listener.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
}

impl PairingPayload {
    /// Build the QR payload for this device's identity.
    pub fn from_identity(
        device_id: &DeviceId,
        device_name: &str,
        identity: &DeviceIdentity,
        address: Option<SocketAddr>,
    ) -> Self {
        Self {
            version: PAIRING_VERSION,
            device_id: device_id.clone(),
            device_name: device_name.to_string(),
            fingerprint: identity.fingerprint().to_colon_hex(),
            certificate_der_base64: base64_encode(&identity.certificate.0),
            address: address.map(|a| a.to_string()),
        }
    }

    /// Serialise to the string encoded in the QR code.
    pub fn to_qr_string(&self) -> Result<String, PairingError> {
        serde_json::to_string(self).map_err(|e| PairingError::Serialize(e.to_string()))
    }

    /// Serialise to a compact copy/paste pairing key (`tm1:<base64>`).
    /// Used for IP + pairing-key connection when scanning a QR is inconvenient.
    pub fn to_pairing_key(&self) -> Result<String, PairingError> {
        let json = self.to_qr_string()?;
        Ok(format!("{PAIRING_KEY_PREFIX}{}", base64_encode(json.as_bytes())))
    }

    /// Parse a scanned QR string (JSON) or a compact pairing key and validate
    /// its structural fields.
    pub fn from_qr_string(qr: &str) -> Result<Self, PairingError> {
        let trimmed = qr.trim();
        let json = if trimmed.starts_with('{') {
            trimmed.to_string()
        } else {
            let encoded = trimmed
                .strip_prefix(PAIRING_KEY_PREFIX)
                .or_else(|| {
                    trimmed
                        .get(..PAIRING_KEY_PREFIX.len())
                        .filter(|prefix| prefix.eq_ignore_ascii_case(PAIRING_KEY_PREFIX))
                        .map(|_| &trimmed[PAIRING_KEY_PREFIX.len()..])
                })
                .unwrap_or(trimmed)
                .trim();
            let bytes = base64_decode(encoded).map_err(PairingError::Base64)?;
            String::from_utf8(bytes)
                .map_err(|_| PairingError::Parse("pairing key is not UTF-8 JSON".into()))?
        };
        let payload: Self =
            serde_json::from_str(json.trim()).map_err(|e| PairingError::Parse(e.to_string()))?;
        payload.validate()?;
        Ok(payload)
    }

    /// Parse an explicit pairing key (`tm1:<base64>`), raw base64 payload, or
    /// QR JSON payload.
    pub fn from_pairing_key(key: &str) -> Result<Self, PairingError> {
        Self::from_qr_string(key)
    }

    /// Validate structural fields shared by QR and pairing-key parsing.
    fn validate(&self) -> Result<(), PairingError> {
        if self.version != PAIRING_VERSION {
            return Err(PairingError::UnsupportedVersion(self.version));
        }
        if self.device_id.0.trim().is_empty() {
            return Err(PairingError::Parse("empty device id".into()));
        }
        if self.certificate_der_base64.trim().is_empty() {
            return Err(PairingError::Parse("empty certificate".into()));
        }
        if let Some(addr) = &self.address {
            let parsed = addr
                .parse::<SocketAddr>()
                .map_err(|_| PairingError::InvalidAddress(addr.clone()))?;
            if parsed.port() == 0 {
                return Err(PairingError::InvalidAddress(format!(
                    "{addr} has port 0"
                )));
            }
        }
        Ok(())
    }

    /// Decode the advertised fingerprint string.
    pub fn claimed_fingerprint(&self) -> Result<CertFingerprint, PairingError> {
        parse_colon_hex(&self.fingerprint)
    }

    /// Decode the certificate DER bytes.
    pub fn certificate_der(&self) -> Result<Vec<u8>, PairingError> {
        base64_decode(&self.certificate_der_base64).map_err(PairingError::Base64)
    }

    /// Decode the certificate and verify that its recomputed SHA-256
    /// fingerprint matches the advertised one (Section 36.4 steps 2-3).
    pub fn verified_certificate(&self) -> Result<rustls::Certificate, PairingError> {
        let der = self.certificate_der()?;
        let cert = rustls::Certificate(der);
        let computed = certificate_fingerprint(&cert);
        let advertised = self.claimed_fingerprint()?;
        if computed != advertised {
            return Err(PairingError::FingerprintMismatch {
                advertised: advertised.to_colon_hex(),
                computed: computed.to_colon_hex(),
            });
        }
        Ok(cert)
    }

    /// Pin the verified peer certificate into `store` (Section 36.4 step 3).
    pub fn pin_into(&self, store: &mut TrustStore) -> Result<CertFingerprint, PairingError> {
        let cert = self.verified_certificate()?;
        Ok(store.pin(cert))
    }

    /// The advertised endpoint, if present.
    pub fn socket_addr(&self) -> Result<Option<SocketAddr>, PairingError> {
        match &self.address {
            None => Ok(None),
            Some(addr) => {
                let parsed = addr
                    .parse::<SocketAddr>()
                    .map_err(|_| PairingError::InvalidAddress(addr.clone()))?;
                if parsed.port() == 0 {
                    return Err(PairingError::InvalidAddress(format!(
                        "{addr} has port 0"
                    )));
                }
                Ok(Some(parsed))
            }
        }
    }
}

/// Parse a colon-separated hex fingerprint into a [`CertFingerprint`].
pub fn parse_colon_hex(s: &str) -> Result<CertFingerprint, PairingError> {
    let cleaned: String = s.chars().filter(|c| *c != ':' && !c.is_whitespace()).collect();
    if cleaned.len() != 64 {
        return Err(PairingError::InvalidFingerprint(format!(
            "expected 64 hex chars, got {}",
            cleaned.len()
        )));
    }
    let mut out = [0u8; 32];
    let bytes = cleaned.as_bytes();
    for i in 0..32 {
        let hi = hex_nibble(bytes[i * 2])
            .ok_or_else(|| PairingError::InvalidFingerprint("non-hex character".into()))?;
        let lo = hex_nibble(bytes[i * 2 + 1])
            .ok_or_else(|| PairingError::InvalidFingerprint("non-hex character".into()))?;
        out[i] = (hi << 4) | lo;
    }
    Ok(CertFingerprint(out))
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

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
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut lookup = [255u8; 256];
    for (i, &c) in TABLE.iter().enumerate() {
        lookup[c as usize] = i as u8;
    }
    let mut out = Vec::with_capacity(input.len() / 4 * 3);
    let mut buf = 0u32;
    let mut bits = 0u32;
    for c in input.bytes() {
        if c == b'=' {
            break;
        }
        let v = lookup[c as usize];
        if v == 255 {
            if c.is_ascii_whitespace() {
                continue;
            }
            return Err(format!("invalid base64 char '{}'", c as char));
        }
        buf = (buf << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    if bits >= 6 {
        return Err("truncated base64 input".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_payload() -> (DeviceIdentity, PairingPayload) {
        let identity = DeviceIdentity::generate("worker-1").unwrap();
        let payload = PairingPayload::from_identity(
            &DeviceId("worker-1".into()),
            "Pixel 7",
            &identity,
            Some("192.168.1.42:49152".parse().unwrap()),
        );
        (identity, payload)
    }

    #[test]
    fn qr_roundtrip_preserves_fields() {
        let (identity, payload) = sample_payload();
        let qr = payload.to_qr_string().unwrap();
        let parsed = PairingPayload::from_qr_string(&qr).unwrap();
        assert_eq!(parsed, payload);
        assert_eq!(parsed.device_id.0, "worker-1");
        assert_eq!(parsed.device_name, "Pixel 7");
        assert_eq!(parsed.fingerprint, identity.fingerprint().to_colon_hex());
        assert_eq!(
            parsed.socket_addr().unwrap().unwrap().to_string(),
            "192.168.1.42:49152"
        );
    }

    #[test]
    fn pin_into_trust_store_verifies_fingerprint() {
        let (identity, payload) = sample_payload();
        let mut store = TrustStore::new();
        let fp = payload.pin_into(&mut store).unwrap();
        assert_eq!(fp, identity.fingerprint());
        assert!(store.is_trusted(&identity.certificate));
    }

    #[test]
    fn tampered_fingerprint_rejected() {
        let (_, mut payload) = sample_payload();
        payload.fingerprint = "00:".repeat(31) + "00";
        let mut store = TrustStore::new();
        assert!(matches!(
            payload.pin_into(&mut store),
            Err(PairingError::FingerprintMismatch { .. })
        ));
        assert!(store.is_empty());
    }

    #[test]
    fn tampered_certificate_rejected() {
        let (_, mut payload) = sample_payload();
        let mut der = payload.certificate_der().unwrap();
        der[0] ^= 0xff;
        payload.certificate_der_base64 = base64_encode(&der);
        let mut store = TrustStore::new();
        assert!(matches!(
            payload.pin_into(&mut store),
            Err(PairingError::FingerprintMismatch { .. })
        ));
    }

    #[test]
    fn pairing_key_roundtrip_and_variants() {
        let (_, payload) = sample_payload();
        let key = payload.to_pairing_key().unwrap();
        assert!(key.starts_with(PAIRING_KEY_PREFIX));
        assert_eq!(PairingPayload::from_pairing_key(&key).unwrap(), payload);
        assert_eq!(PairingPayload::from_qr_string(&key).unwrap(), payload);

        // Uppercase prefix and raw base64 (without prefix) are accepted for
        // copy/paste tolerance; the embedded fingerprint still verifies.
        let raw = key.strip_prefix(PAIRING_KEY_PREFIX).unwrap();
        let upper = format!("TM1:{raw}");
        assert_eq!(PairingPayload::from_pairing_key(&upper).unwrap(), payload);
        assert_eq!(PairingPayload::from_pairing_key(raw).unwrap(), payload);
    }

    #[test]
    fn pairing_key_rejects_tampered_payload_and_bad_encoding() {
        let (_, mut payload) = sample_payload();
        payload.fingerprint = "00:".repeat(32);
        let key = payload.to_pairing_key().unwrap();
        let parsed = PairingPayload::from_pairing_key(&key).unwrap();
        let mut store = TrustStore::new();
        assert!(matches!(
            parsed.pin_into(&mut store),
            Err(PairingError::FingerprintMismatch { .. })
        ));
        assert!(store.is_empty());

        assert!(PairingPayload::from_pairing_key("tm1:!!!not-base64!!!").is_err());
        assert!(PairingPayload::from_pairing_key("tm1:aGVsbG8=").is_err());
    }

    #[test]
    fn invalid_version_and_json_rejected() {
        assert!(PairingPayload::from_qr_string("not json").is_err());
        let (_, mut payload) = sample_payload();
        payload.version = 99;
        let qr = serde_json::to_string(&payload).unwrap();
        assert!(matches!(
            PairingPayload::from_qr_string(&qr),
            Err(PairingError::UnsupportedVersion(99))
        ));
    }

    #[test]
    fn base64_roundtrip_with_padding() {
        for sample in [&b""[..], &b"a"[..], &b"ab"[..], &b"abc"[..], &b"hello world"[..]] {
            let enc = base64_encode(sample);
            let dec = base64_decode(&enc).unwrap();
            assert_eq!(dec, sample);
        }
    }

    #[test]
    fn invalid_base64_rejected() {
        let (_, mut payload) = sample_payload();
        payload.certificate_der_base64 = "!!!not-base64!!!".into();
        assert!(matches!(
            payload.certificate_der(),
            Err(PairingError::Base64(_))
        ));
    }

    #[test]
    fn structural_validation_rejects_empty_fields_and_zero_port() {
        let (_, mut payload) = sample_payload();
        payload.device_id = DeviceId(String::new());
        let qr = serde_json::to_string(&payload).unwrap();
        assert!(matches!(
            PairingPayload::from_qr_string(&qr),
            Err(PairingError::Parse(_))
        ));

        let (_, mut payload) = sample_payload();
        payload.address = Some("127.0.0.1:0".into());
        let qr = serde_json::to_string(&payload).unwrap();
        assert!(matches!(
            PairingPayload::from_qr_string(&qr),
            Err(PairingError::InvalidAddress(_))
        ));

        let (_, mut payload) = sample_payload();
        payload.certificate_der_base64 = "   ".into();
        let qr = serde_json::to_string(&payload).unwrap();
        assert!(matches!(
            PairingPayload::from_qr_string(&qr),
            Err(PairingError::Parse(_))
        ));
    }
}
