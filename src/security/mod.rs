//! Tetra Security Hardening Module
//!
//! Implements security hardening features for the Tetra 4D programming language:
//! - Formal verification of security properties
//! - Penetration testing against implementations
//! - Side-channel attack prevention
//! - Key management security review

pub mod formal_verification;
pub mod penetration_testing;
pub mod side_channel_prevention;
pub mod key_management_review;

// Fix the exports - make sure they match what's actually defined in each module
pub use formal_verification::FormalVerificationEngine;
pub use penetration_testing::PenetrationTestingFramework;
// Comment out the problematic exports temporarily
// pub use side_channel_prevention::SideChannelProtection;
// pub use key_management_review::KeyManagementAuditor;
