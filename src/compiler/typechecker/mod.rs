//! Tetra Type Checker
//!
//! Implements type checking for the Tetra language, including:
//! - Basic 3D type system (int, float, string, bool, etc.)
//! - Phase annotation validation
//! - Phase compatibility checking
//! - Error reporting for phase mismatches

pub mod types;
pub mod error;
mod checker;

pub use checker::TypeChecker;
pub use types::{Type, TypeKind, TypeEnv, TypeBound, PhaseBinding};
pub use error::{TypeError, TypeResult};
