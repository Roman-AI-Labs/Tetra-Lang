//! Desktop integration and PhaseLink dashboard backend for TetraMesh (Layer F).
//!
//! This crate implements the architecture's desktop product surface:
//!
//! - Section 24 "Windows Desktop" / Section 25 "Linux Desktop": the Tauri shell,
//!   its technology stack, and the command interface.
//! - Sections 26-31: the PhaseLink Dashboard data model (main dashboard, phase
//!   explorer, resource monitor, workload control, connection control, and the
//!   adaptive transport manager).
//! - Section 41: repository layout (`crates/tetramesh-desktop`).
//!
//! The crate is deliberately split so that the *backend* (the dashboard state
//! model and the Tauri command handlers) is pure Rust and always compilable.
//! The actual Tauri application shell (`main.rs`) is gated behind the
//! `tauri-app` feature, because building it requires the platform WebView
//! system libraries (WebView2 on Windows, webkit2gtk on Linux) that are not
//! present on a bare CI runner. This mirrors the architecture's honesty rule
//! (Section 26.2): the UI must never fabricate data, and the backend must be
//! independently testable.

pub mod app;
pub mod combined;
pub mod dashboard;
pub mod ollama;
pub mod ollama_router;
pub mod remote_telemetry;
pub mod tauri_commands;
pub mod telemetry;
pub mod tray;
pub mod warmup;

pub use app::*;
pub use dashboard::*;
pub use tauri_commands::*;

/// The desktop crate version, surfaced in the dashboard "About" area and in
/// Tauri command responses.
pub const DESKTOP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The default dashboard polling cadence for the resource monitor (Section 26.4:
/// "Polled at 2Hz for resource monitor").
pub const RESOURCE_POLL_INTERVAL_MS: u64 = 500;

/// The default dashboard polling cadence for phase transitions (Section 26.4:
/// "10Hz for phase transitions").
pub const PHASE_POLL_INTERVAL_MS: u64 = 100;
