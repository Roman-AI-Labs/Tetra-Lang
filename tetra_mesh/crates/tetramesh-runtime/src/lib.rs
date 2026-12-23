//! Cross-platform native runtime for TetraMesh (Layer D)
//!
//! Implements the native runtime that executes allowlisted workloads, enforces
//! resource budgets, mediates security, performs per-job recovery, and records
//! an audit trail. This corresponds to:
//!
//! - Section 36.5 "Sandboxing" (application-level sandboxing)
//! - Section 33    "Distributed Recovery"
//! - Section 35.7  "Audit Trail"
//! - Section 41    Repository layout (`crates/tetramesh-runtime`)

pub mod audit;
pub mod executor;
pub mod recovery;
pub mod resources;
pub mod security;
pub mod tetrakernel;

pub use audit::*;
pub use executor::*;
pub use recovery::*;
pub use resources::*;
pub use security::*;
pub use tetrakernel::*;
