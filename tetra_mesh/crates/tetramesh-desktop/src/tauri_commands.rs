//! Tauri command handlers (Section 24.3).
//!
//! The commands mirror the interface specified in the architecture document:
//!
//! - `initialize_tetramesh(config)` — parse a `TetraMeshConfig` JSON and stand up
//!   the desktop backend.
//! - `submit_job(job_json)` — submit a job from the dashboard submission form.
//! - `get_dashboard_state()` — return the full dashboard snapshot as JSON.
//!
//! The pure-Rust core of each command lives in a `*_impl` function so the
//! handlers are testable without a running Tauri runtime. The `#[tauri::command]`
//! wrappers are only compiled when the `tauri-app` feature is enabled.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::app::DesktopApp;
use crate::dashboard::{DashboardError, DashboardState, JobSubmissionForm};
use crate::ollama_router::OllamaRouter;

/// Desktop configuration consumed by `initialize_tetramesh` (Section 24.3).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TetraMeshConfig {
    /// Stable device id for this desktop (Section 35).
    pub device_id: String,
    /// Advertised device name (shown to peers).
    #[serde(default)]
    pub device_name: Option<String>,
    /// Optional path for persisted trusted-peer pairing history.
    #[serde(default)]
    pub state_path: Option<String>,
}

impl Default for TetraMeshConfig {
    fn default() -> Self {
        Self {
            device_id: uuid::Uuid::new_v4().to_string(),
            device_name: None,
            state_path: None,
        }
    }
}

/// Response from `initialize_tetramesh`: a JSON summary of the started backend.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InitializeResponse {
    pub session_id: String,
    pub device_id: String,
    pub phase: u32,
    pub desktop_version: String,
}

/// Shared desktop state managed by Tauri and consumed by the command handlers.
#[derive(Clone)]
pub struct DesktopState {
    app: Arc<tokio::sync::Mutex<Option<Arc<DesktopApp>>>>,
    ollama_router: Arc<OllamaRouter>,
}

impl Default for DesktopState {
    fn default() -> Self {
        Self::new()
    }
}

impl DesktopState {
    /// Create an uninitialised state container.
    pub fn new() -> Self {
        Self {
            app: Arc::new(tokio::sync::Mutex::new(None)),
            ollama_router: Arc::new(OllamaRouter::from_env()),
        }
    }

    /// Shared multi-endpoint Ollama router (endpoint registry + measured stats).
    pub fn ollama_router(&self) -> Arc<OllamaRouter> {
        self.ollama_router.clone()
    }

    /// Access the running backend, or an error if not yet initialised.
    pub async fn app(&self) -> Result<Arc<DesktopApp>, DashboardError> {
        self.app
            .lock()
            .await
            .clone()
            .ok_or(DashboardError::NotInitialised)
    }

    /// Install a backend (used by `initialize_tetramesh_impl`).
    pub async fn set_app(&self, app: Arc<DesktopApp>) {
        *self.app.lock().await = Some(app);
    }
}

/// Pure-Rust implementation of `initialize_tetramesh` (Section 24.3).
pub async fn initialize_tetramesh_impl(
    state: &DesktopState,
    config_json: &str,
) -> Result<String, String> {
    let cfg: TetraMeshConfig =
        serde_json::from_str(config_json).map_err(|e| format!("invalid config: {e}"))?;
    let device_name = cfg
        .device_name
        .clone()
        .unwrap_or_else(|| cfg.device_id.clone());
    let app = DesktopApp::initialize_with_storage(
        tetramesh_core::DeviceId(cfg.device_id.clone()),
        device_name,
        cfg.state_path.map(std::path::PathBuf::from),
    )
    .map_err(|e| e.to_string())?;
    // Simple Mode: Auto-Boost & Share is ON by default, so warm TetraKernel
    // once at startup. This is a local warmup/transform timing only.
    let _ = app.run_desktop_warmup().await;
    state.set_app(app).await;
    let response = InitializeResponse {
        session_id: uuid::Uuid::new_v4().to_string(),
        device_id: cfg.device_id,
        phase: 0,
        desktop_version: crate::DESKTOP_VERSION.to_string(),
    };
    serde_json::to_string(&response).map_err(|e| e.to_string())
}

/// Pure-Rust implementation of `submit_job` (Section 24.3).
pub async fn submit_job_impl(
    state: &DesktopState,
    job_json: &str,
) -> Result<String, String> {
    let form: JobSubmissionForm =
        serde_json::from_str(job_json).map_err(|e| format!("invalid job form: {e}"))?;
    let app = state.app().await.map_err(|e| e.to_string())?;
    app.submit_job(form).await.map_err(|e| e.to_string())
}

/// Pure-Rust implementation of `get_dashboard_state` (Section 24.3).
pub async fn get_dashboard_state_impl(state: &DesktopState) -> Result<String, String> {
    let app = state.app().await.map_err(|e| e.to_string())?;
    let snapshot: DashboardState = app.dashboard_state().await;
    serde_json::to_string(&snapshot).map_err(|e| e.to_string())
}

/// Return this desktop's QR pairing payload string (Sections 31.2, 36.4).
pub async fn get_pairing_payload_impl(
    state: &DesktopState,
    address: Option<String>,
) -> Result<String, String> {
    let app = state.app().await.map_err(|e| e.to_string())?;
    let addr = match address {
        Some(a) if !a.trim().is_empty() => Some(
            a.trim()
                .parse()
                .map_err(|e| format!("invalid address: {e}"))?,
        ),
        _ => None,
    };
    let payload = app.pairing_payload(addr).await;
    payload.to_qr_string().map_err(|e| e.to_string())
}

/// Return this desktop's pairing payload as a JSON bundle containing both the
/// QR string and the compact `tm1:` copy/paste key.
pub async fn get_pairing_bundle_impl(
    state: &DesktopState,
    address: Option<String>,
) -> Result<serde_json::Value, String> {
    let app = state.app().await.map_err(|e| e.to_string())?;
    let addr = match address {
        Some(a) if !a.trim().is_empty() => Some(
            a.trim()
                .parse()
                .map_err(|e| format!("invalid address: {e}"))?,
        ),
        _ => None,
    };
    let payload = app.pairing_payload(addr).await;
    let qr = payload.to_qr_string().map_err(|e| e.to_string())?;
    let key = payload.to_pairing_key().map_err(|e| e.to_string())?;
    Ok(serde_json::json!({
        "qr": qr,
        "key": key,
        "device_id": payload.device_id.0,
        "fingerprint": payload.fingerprint,
    }))
}

/// Pin a worker certificate from a scanned QR payload or `tm1:` pairing key.
pub async fn pair_device_impl(state: &DesktopState, qr: &str) -> Result<String, String> {
    let app = state.app().await.map_err(|e| e.to_string())?;
    let id = app.pair_device(qr).await.map_err(|e| e.to_string())?;
    Ok(id.0)
}

/// Revoke a paired device (Section 36.4 step 5 / M12 connection management).
pub async fn revoke_device_impl(state: &DesktopState, device_id: &str) -> Result<bool, String> {
    let app = state.app().await.map_err(|e| e.to_string())?;
    app.revoke_device(&tetramesh_core::DeviceId(device_id.to_string()))
        .await
        .map_err(|e| e.to_string())
}

/// Master Simple Mode "Auto-Boost & Share" / "Pause Sharing" kill-switch.
pub async fn set_sharing_enabled_impl(
    state: &DesktopState,
    enabled: bool,
) -> Result<String, String> {
    let app = state.app().await.map_err(|e| e.to_string())?;
    app.set_sharing_enabled(enabled).await;
    Ok(serde_json::json!({
        "enabled": enabled,
        "status_line": if enabled { "Sharing automatically" } else { "Paused" }
    })
    .to_string())
}

/// Run desktop warmup + connected phone warmup ("Boost Both").
pub async fn boost_both_impl(state: &DesktopState) -> Result<String, String> {
    let app = state.app().await.map_err(|e| e.to_string())?;
    let result = app.boost_both().await;
    Ok(result.to_string())
}

/// Bounded background telemetry loop for desktop shells (Tauri). Polls each
/// connected worker on the documented 2s cadence; the backend skips paused
/// sharing and busy channels.
pub async fn telemetry_poll_loop(state: DesktopState) {
    let interval = std::time::Duration::from_millis(
        crate::remote_telemetry::REMOTE_TELEMETRY_INTERVAL_MS,
    );
    loop {
        tokio::time::sleep(interval).await;
        if let Ok(app) = state.app().await {
            let _ = app.poll_remote_telemetry().await;
        }
    }
}

/// Reconnect trusted paired peers with known endpoints (no manual QR/key).
pub async fn reconnect_trusted_impl(state: &DesktopState) -> Result<String, String> {
    let app = state.app().await.map_err(|e| e.to_string())?;
    let count = app.reconnect_trusted_peers().await;
    Ok(serde_json::json!({ "reconnected": count }).to_string())
}

/// Connect to a paired worker over mutual TLS + TMP and register it with the
/// PhaseLink scheduler (M8).
pub async fn connect_worker_impl(
    state: &DesktopState,
    address: &str,
    device_id: &str,
) -> Result<String, String> {
    let app = state.app().await.map_err(|e| e.to_string())?;
    let addr = address
        .parse()
        .map_err(|e| format!("invalid worker address: {e}"))?;
    let caps = app
        .connect_remote_worker(addr, &tetramesh_core::DeviceId(device_id.to_string()))
        .await
        .map_err(|e| e.to_string())?;
    serde_json::to_string(&caps).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// Tauri command wrappers (compiled only with the `tauri-app` feature)
// ---------------------------------------------------------------------------

#[cfg(feature = "tauri-app")]
pub mod commands {
    use super::*;
    use tauri::State;

    #[tauri::command]
    pub async fn initialize_tetramesh(
        state: State<'_, DesktopState>,
        config: String,
    ) -> Result<String, String> {
        initialize_tetramesh_impl(state.inner(), &config).await
    }

    #[tauri::command]
    pub async fn submit_job(
        state: State<'_, DesktopState>,
        job_json: String,
    ) -> Result<String, String> {
        submit_job_impl(state.inner(), &job_json).await
    }

    #[tauri::command]
    pub async fn get_dashboard_state(state: State<'_, DesktopState>) -> Result<String, String> {
        get_dashboard_state_impl(state.inner()).await
    }

    #[tauri::command]
    pub async fn cancel_job(
        state: State<'_, DesktopState>,
        job_id: String,
    ) -> Result<bool, String> {
        let app = state.inner().app().await.map_err(|e| e.to_string())?;
        app.cancel_job(&job_id).await.map_err(|e| e.to_string())
    }

    #[tauri::command]
    pub async fn get_pairing_payload(
        state: State<'_, DesktopState>,
        address: Option<String>,
    ) -> Result<String, String> {
        get_pairing_payload_impl(state.inner(), address).await
    }

    #[tauri::command]
    pub async fn pair_device(
        state: State<'_, DesktopState>,
        qr: String,
    ) -> Result<String, String> {
        pair_device_impl(state.inner(), &qr).await
    }

    #[tauri::command]
    pub async fn connect_worker(
        state: State<'_, DesktopState>,
        address: String,
        device_id: String,
    ) -> Result<String, String> {
        connect_worker_impl(state.inner(), &address, &device_id).await
    }

    #[tauri::command]
    pub async fn revoke_device(
        state: State<'_, DesktopState>,
        device_id: String,
    ) -> Result<bool, String> {
        revoke_device_impl(state.inner(), &device_id).await
    }

    #[tauri::command]
    pub async fn set_sharing_enabled(
        state: State<'_, DesktopState>,
        enabled: bool,
    ) -> Result<String, String> {
        set_sharing_enabled_impl(state.inner(), enabled).await
    }

    #[tauri::command]
    pub async fn boost_both(state: State<'_, DesktopState>) -> Result<String, String> {
        boost_both_impl(state.inner()).await
    }

    #[tauri::command]
    pub async fn reconnect_trusted(state: State<'_, DesktopState>) -> Result<String, String> {
        reconnect_trusted_impl(state.inner()).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dashboard::InputSource;

    fn job_json(op: &str) -> String {
        serde_json::json!({
            "operation": op,
            "execution_mode": "Auto",
            "priority": 128,
            "input_source": { "kind": "text", "value": "hello" },
            "custom_parameters": {}
        })
        .to_string()
    }

    #[tokio::test]
    async fn full_command_flow() {
        let state = DesktopState::new();

        // Not initialised yet -> error.
        assert!(get_dashboard_state_impl(&state).await.is_err());

        let cfg = serde_json::json!({ "device_id": "desktop-1" }).to_string();
        let resp = initialize_tetramesh_impl(&state, &cfg).await.unwrap();
        let parsed: InitializeResponse = serde_json::from_str(&resp).unwrap();
        assert_eq!(parsed.device_id, "desktop-1");

        let job_id = submit_job_impl(&state, &job_json("sha256")).await.unwrap();
        assert!(!job_id.is_empty());

        let state_json = get_dashboard_state_impl(&state).await.unwrap();
        let dashboard: DashboardState = serde_json::from_str(&state_json).unwrap();
        assert_eq!(dashboard.session.total_jobs_completed, 1);
    }

    #[tokio::test]
    async fn invalid_config_error() {
        let state = DesktopState::new();
        assert!(initialize_tetramesh_impl(&state, "not json").await.is_err());
    }

    #[tokio::test]
    async fn submit_without_init_errors() {
        let state = DesktopState::new();
        let err = submit_job_impl(&state, &job_json("sha256")).await.unwrap_err();
        assert!(err.contains("not initialised"));
    }

    #[tokio::test]
    async fn input_source_file_missing_errors() {
        let state = DesktopState::new();
        let cfg = serde_json::json!({ "device_id": "d" }).to_string();
        initialize_tetramesh_impl(&state, &cfg).await.unwrap();
        let form = JobSubmissionForm {
            operation: "sha256".into(),
            execution_mode: tetramesh_core::ExecutionMode::Auto,
            priority: 1,
            input_source: InputSource::File {
                path: "/nonexistent/file".into(),
            },
            custom_parameters: Default::default(),
        };
        let json = serde_json::to_string(&form).unwrap();
        assert!(submit_job_impl(&state, &json).await.is_err());
    }
}
