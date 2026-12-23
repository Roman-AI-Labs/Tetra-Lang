//! Tetra Code Generation Module
//!
//! Translates the Tetra AST into Rust source code. This module handles:
//! - Top-level item generation (functions, structs, enums, impls, etc.)
//! - Phase annotation translation into Rust types and attributes
//! - 4D-specific construct lowering (superpose, fold, unfold, jump, transition)
//! - Expression and statement code generation
//! - Phase-aware runtime integration

pub mod generator;

pub use generator::{phase_runtime_source, CodeGenerator, CodegenConfig, RuntimeMode};