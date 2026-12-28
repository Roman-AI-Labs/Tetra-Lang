//! Android integration crate for TetraMesh (Sections 15-22, 41).
//!
//! This crate is the native side of the TetraMesh Android app (Layer D, worker
//! role). It compiles to:
//!
//! - a `cdylib` named `libtetramesh.so` for the Android ARM64 target, exposing
//!   the JNI entry points the Kotlin `TetraMeshBridge` calls (Section 21.3);
//! - a normal Rust `lib` for host builds and unit tests (the pure-Rust backend
//!   is always compilable and testable without the NDK, mirroring the desktop
//!   crate's CI strategy).
//!
//! Modules:
//!
//! - [`app`]       — [`AndroidWorkerApp`](app::AndroidWorkerApp), the worker
//!   backend the JNI bridge operates on.
//! - [`jni_bridge`] — the `#[no_mangle]` JNI entry points (Section 21.3),
//!   gated behind the `jni-bridge` feature for Android builds.
//! - [`shizuku`]   — the optional Shizuku PermissionBridge integration
//!   (Sections 15-19).
//! - [`resources`] — Android resource protection guards (Section 22).
//! - [`telemetry`] — permission-free CPU/memory/network/temperature sampling.

pub mod app;
pub mod jni_bridge;
pub mod network;
pub mod peer;
pub mod resources;
pub mod shizuku;
pub mod telemetry;

pub use app::{
    AndroidConfig, AndroidWorkerApp, JobExecutionResult, SubmitOutcome, WorkerStatus,
};
pub use jni_bridge::NativeBridge;
pub use peer::{boost_peer, submit_peer_job, PeerJobResult};
pub use network::{start_worker_server, WorkerServer};
pub use resources::{AndroidResourceGuards, JobWeight, ResourceReading, ResourceVerdict};
pub use shizuku::{
    BatteryHealth, BridgeResult, CapabilityBoundary, PermissionBridge, ShizukuAuditLog,
    ShizukuLifecycle, ShizukuMode, ShizukuTelemetry, TelemetryApi,
};

/// The Android crate version, surfaced to the Kotlin UI.
pub const ANDROID_VERSION: &str = env!("CARGO_PKG_VERSION");
