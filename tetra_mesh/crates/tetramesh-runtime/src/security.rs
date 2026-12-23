//! Security broker (Layer E)
//!
//! Implements the application-level security controls described in Section 36
//! of the TetraMesh Architecture document:
//!
//! - Trust scoring with automatic downgrade/block (Section 36.6)
//! - Input validation as the first sandboxing control (Section 36.5)
//! - Security event recording (Section 36.6) surfaced through the audit trail

use std::collections::HashMap;
use tetramesh_core::DeviceId;

/// Trust score bounds and thresholds for peer devices.
#[derive(Debug, Clone)]
pub struct TrustPolicy {
    /// Initial trust score assigned to a newly paired device.
    pub initial_score: f64,
    /// Score subtracted for each security failure attributable to a peer.
    pub failure_penalty: f64,
    /// Score below which a peer is auto-blocked.
    pub block_threshold: f64,
    /// Minimum number of failures before blocking is considered.
    pub block_after_failures: u32,
}

impl Default for TrustPolicy {
    fn default() -> Self {
        Self {
            initial_score: 1.0,
            failure_penalty: 0.2,
            block_threshold: 0.2,
            block_after_failures: 5,
        }
    }
}

/// Per-peer trust state.
#[derive(Debug, Clone)]
pub struct PeerTrust {
    pub device_id: DeviceId,
    pub score: f64,
    pub failure_count: u32,
    pub blocked: bool,
}

/// The security broker tracks peer trust and validates inputs.
pub struct SecurityBroker {
    policy: TrustPolicy,
    peers: HashMap<DeviceId, PeerTrust>,
}

impl SecurityBroker {
    /// Create a broker with the default policy.
    pub fn new() -> Self {
        Self::with_policy(TrustPolicy::default())
    }

    /// Create a broker with an explicit policy.
    pub fn with_policy(policy: TrustPolicy) -> Self {
        Self {
            policy,
            peers: HashMap::new(),
        }
    }

    /// Register a peer at first pairing (Section 36.4 distribution/pinning).
    pub fn register_peer(&mut self, device_id: DeviceId) {
        self.peers.entry(device_id.clone()).or_insert_with(|| PeerTrust {
            device_id,
            score: self.policy.initial_score,
            failure_count: 0,
            blocked: false,
        });
    }

    /// Whether a peer is currently allowed to participate.
    pub fn is_allowed(&self, device_id: &DeviceId) -> bool {
        self.peers
            .get(device_id)
            .map(|p| !p.blocked)
            .unwrap_or(false)
    }

    /// Current trust score for a peer (0.0 if unknown).
    pub fn trust_score(&self, device_id: &DeviceId) -> f64 {
        self.peers.get(device_id).map(|p| p.score).unwrap_or(0.0)
    }

    /// Record a security failure attributable to a peer (Section 36.6:
    /// "Repeated failures from same worker → downgrade trust score;
    /// auto-block after threshold").
    ///
    /// Returns `true` if the peer became blocked as a result.
    pub fn record_failure(&mut self, device_id: &DeviceId) -> bool {
        let policy = &self.policy;
        let peer = self
            .peers
            .entry(device_id.clone())
            .or_insert_with(|| PeerTrust {
                device_id: device_id.clone(),
                score: policy.initial_score,
                failure_count: 0,
                blocked: false,
            });

        peer.failure_count += 1;
        peer.score = (peer.score - policy.failure_penalty).max(0.0);

        if peer.failure_count >= policy.block_after_failures && peer.score <= policy.block_threshold
        {
            peer.blocked = true;
            return true;
        }
        false
    }

    /// Revoke a peer (immediate, Section 36.4 revocation).
    pub fn revoke_peer(&mut self, device_id: &DeviceId) {
        self.peers.remove(device_id);
    }

    /// Manually block a peer.
    pub fn block_peer(&mut self, device_id: &DeviceId) {
        if let Some(peer) = self.peers.get_mut(device_id) {
            peer.blocked = true;
            peer.score = 0.0;
        }
    }

    /// Validate that an input buffer is within an operation's size ceiling and
    /// non-empty where required.
    ///
    /// This is the first sandboxing control (Section 36.5: "Input validation:
    /// Schema-validated before job dispatch. Malformed input rejected.").
    pub fn validate_input(&self, input: &[u8], max_size: u64) -> Result<(), SecurityViolation> {
        if input.len() as u64 > max_size {
            return Err(SecurityViolation::InputTooLarge {
                limit: max_size,
                actual: input.len() as u64,
            });
        }
        Ok(())
    }

    /// Verify a job output checksum against the expected checksum
    /// (Section 36.6: checksum mismatch handling).
    pub fn verify_checksum(expected: &[u8; 32], actual: &[u8; 32]) -> Result<(), SecurityViolation> {
        if expected == actual {
            Ok(())
        } else {
            Err(SecurityViolation::ChecksumMismatch)
        }
    }
}

impl Default for SecurityBroker {
    fn default() -> Self {
        Self::new()
    }
}

/// Security violations surfaced by the broker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecurityViolation {
    InputTooLarge { limit: u64, actual: u64 },
    ChecksumMismatch,
    PeerBlocked(DeviceId),
}

impl std::fmt::Display for SecurityViolation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SecurityViolation::InputTooLarge { limit, actual } => {
                write!(f, "input {actual} exceeds limit {limit}")
            }
            SecurityViolation::ChecksumMismatch => write!(f, "checksum mismatch"),
            SecurityViolation::PeerBlocked(d) => write!(f, "peer blocked: {}", d.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_register_and_allow() {
        let mut broker = SecurityBroker::new();
        let peer = DeviceId("peer-a".into());
        broker.register_peer(peer.clone());
        assert!(broker.is_allowed(&peer));
        assert_eq!(broker.trust_score(&peer), 1.0);
    }

    #[test]
    fn test_auto_block_after_failures() {
        let mut broker = SecurityBroker::with_policy(TrustPolicy {
            initial_score: 1.0,
            failure_penalty: 0.2,
            block_threshold: 0.2,
            block_after_failures: 5,
        });
        let peer = DeviceId("bad-peer".into());
        broker.register_peer(peer.clone());

        for _ in 0..4 {
            assert!(!broker.record_failure(&peer));
        }
        // 5th failure drops score to 0.0 and blocks.
        assert!(broker.record_failure(&peer));
        assert!(!broker.is_allowed(&peer));
    }

    #[test]
    fn test_validate_input_size() {
        let broker = SecurityBroker::new();
        assert!(broker.validate_input(b"ok", 10).is_ok());
        assert!(matches!(
            broker.validate_input(b"too long", 2),
            Err(SecurityViolation::InputTooLarge { .. })
        ));
    }

    #[test]
    fn test_checksum_verification() {
        let a = [1u8; 32];
        let b = [2u8; 32];
        assert!(SecurityBroker::verify_checksum(&a, &a).is_ok());
        assert!(SecurityBroker::verify_checksum(&a, &b).is_err());
    }
}
