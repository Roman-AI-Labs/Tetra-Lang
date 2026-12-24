//! TetraMesh Protocol (TMP) — Section 14 of the TetraMesh Architecture document.
//!
//! TMP is a binary, message-oriented protocol serialised with MessagePack
//! (Section 14.2/14.8). It operates over TLS 1.3 and defines the complete
//! message vocabulary for device pairing, capability exchange, job management,
//! health monitoring, and mesh network management.
//!
//! Module layout follows the repository structure in Section 41:
//!
//! - [`messages`] — the TMP message and body types
//! - [`codec`]    — MessagePack serialisation and optional zlib compression
//! - [`framing`]  — 4-byte big-endian length-prefixed framing

pub mod codec;
pub mod framing;
pub mod messages;

pub use codec::*;
pub use framing::*;
pub use messages::*;
