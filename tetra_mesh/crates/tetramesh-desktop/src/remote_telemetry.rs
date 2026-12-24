//! Coordinator-side remote telemetry validation and bounds.
//!
//! TMP `ResourceMetrics` arrives from a trusted, mutually-authenticated worker,
//! but the coordinator still treats every value defensively: non-finite
//! numbers are discarded, percentages are clamped to 0-100, temperatures are
//! range-checked, per-core lists are bounded, and memory totals/availability
//! are reconciled so the dashboard can never display impossible values.
//!
//! Missing fields stay `None` / empty; no value is ever fabricated.

use tetramesh_transport::tmp::{Architecture, ResourceMetrics, ThermalState};

/// Bounded cadence for automatic remote telemetry requests (2 seconds). The
/// desktop launcher polls on this cadence; job dispatch temporarily holds the
/// per-worker channel and telemetry polls skip busy workers.
pub const REMOTE_TELEMETRY_INTERVAL_MS: u64 = 2_000;

/// Per-request timeout for a TMP `ResourceRequest` round trip.
pub const REMOTE_TELEMETRY_TIMEOUT_MS: u64 = 1_500;

/// Maximum number of per-core samples accepted from a worker.
pub const MAX_REPORTED_CORES: usize = 256;

/// Sanitised remote telemetry ready to merge into a dashboard snapshot.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SanitizedTelemetry {
    pub cpu_usage_pct: Option<f32>,
    pub per_core_cpu_usage_pct: Vec<f32>,
    pub memory_total_bytes: Option<u64>,
    pub memory_available_bytes: Option<u64>,
    pub memory_usage_pct: Option<f32>,
    pub network_rx_bytes_s: Option<f64>,
    pub network_tx_bytes_s: Option<f64>,
    pub battery_pct: Option<u8>,
    pub thermal_state: Option<ThermalState>,
    pub temperature_c: Option<f32>,
    pub active_jobs: u32,
    pub completed_jobs: u64,
    pub failed_jobs: u64,
    pub execution_time_ms: u64,
}

/// Validate and clamp a percentage. Non-finite values are rejected; finite
/// values are clamped into the closed range 0-100.
pub fn sanitize_percent(value: f32) -> Option<f32> {
    if !value.is_finite() {
        return None;
    }
    Some(value.clamp(0.0, 100.0))
}

/// Validate a byte/second rate: must be finite and non-negative.
pub fn sanitize_rate(value: f64) -> Option<f64> {
    if !value.is_finite() || value < 0.0 {
        return None;
    }
    Some(value)
}

/// Validate a temperature in degrees Celsius; reject implausible readings.
pub fn sanitize_temperature_c(value: f32) -> Option<f32> {
    if !value.is_finite() || !(-40.0..=150.0).contains(&value) {
        return None;
    }
    Some(value)
}

/// Human-readable architecture label for capabilities/dashboard display.
pub fn architecture_label(arch: &Architecture) -> &'static str {
    match arch {
        Architecture::X86_64 => "x86_64",
        Architecture::ARM64 => "arm64",
        Architecture::ARM32 => "arm32",
    }
}

/// Sanitise a TMP `ResourceMetrics` payload into bounded display values.
pub fn sanitize_resource_metrics(metrics: &ResourceMetrics) -> SanitizedTelemetry {
    let mut per_core: Vec<f32> = metrics
        .per_core_cpu_usage_pct
        .iter()
        .take(MAX_REPORTED_CORES)
        .filter_map(|v| sanitize_percent(*v))
        .collect();
    let mut cpu = metrics.cpu_usage_pct.and_then(sanitize_percent);
    if cpu.is_none() && !per_core.is_empty() {
        let mean = per_core.iter().sum::<f32>() / per_core.len() as f32;
        cpu = sanitize_percent(mean);
    }
    if per_core.is_empty() {
        per_core = Vec::new();
    }

    let total = metrics.memory_total_bytes.filter(|t| *t > 0);
    let available = match (total, metrics.memory_available_bytes) {
        (Some(t), Some(a)) => Some(a.min(t)),
        (_, a) => a,
    };
    let derived_usage = match (total, available) {
        (Some(t), Some(a)) if t > 0 => {
            let used = t.saturating_sub(a);
            Some((used as f64 / t as f64 * 100.0) as f32)
        }
        _ => None,
    };
    let memory_usage_pct = derived_usage
        .and_then(sanitize_percent)
        .or_else(|| metrics.memory_usage_pct.and_then(sanitize_percent));

    SanitizedTelemetry {
        cpu_usage_pct: cpu,
        per_core_cpu_usage_pct: per_core,
        memory_total_bytes: total,
        memory_available_bytes: available,
        memory_usage_pct,
        network_rx_bytes_s: metrics.network_rx_bytes_s.and_then(sanitize_rate),
        network_tx_bytes_s: metrics.network_tx_bytes_s.and_then(sanitize_rate),
        battery_pct: metrics.battery_pct.filter(|b| *b <= 100),
        thermal_state: metrics.thermal_state.clone(),
        temperature_c: metrics.temperature_c.and_then(sanitize_temperature_c),
        active_jobs: metrics.active_jobs,
        completed_jobs: metrics.completed_jobs,
        failed_jobs: metrics.failed_jobs,
        execution_time_ms: metrics.execution_time_ms,
    }
}

/// Derive worker status from online state, active jobs, and thermal state.
pub fn derive_worker_status(
    online: bool,
    active_jobs: usize,
    thermal_state: &ThermalState,
) -> String {
    if !online {
        return "offline".to_string();
    }
    if matches!(thermal_state, ThermalState::Critical | ThermalState::Throttling) {
        return "throttled".to_string();
    }
    if active_jobs > 0 {
        return "busy".to_string();
    }
    "ready".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_metrics_remain_unavailable() {
        let t = sanitize_resource_metrics(&ResourceMetrics::default());
        assert!(t.cpu_usage_pct.is_none());
        assert!(t.per_core_cpu_usage_pct.is_empty());
        assert!(t.memory_total_bytes.is_none());
        assert!(t.memory_available_bytes.is_none());
        assert!(t.memory_usage_pct.is_none());
        assert!(t.temperature_c.is_none());
        assert!(t.battery_pct.is_none());
        assert!(t.thermal_state.is_none());
        assert!(t.network_rx_bytes_s.is_none());
        assert_eq!(t.completed_jobs, 0);
    }

    #[test]
    fn cpu_utilisation_is_clamped_and_invalid_values_discarded() {
        assert_eq!(sanitize_percent(42.5), Some(42.5));
        assert_eq!(sanitize_percent(-5.0), Some(0.0));
        assert_eq!(sanitize_percent(150.0), Some(100.0));
        assert_eq!(sanitize_percent(f32::NAN), None);
        assert_eq!(sanitize_percent(f32::INFINITY), None);

        let mut metrics = ResourceMetrics {
            cpu_usage_pct: Some(250.0),
            per_core_cpu_usage_pct: vec![-10.0, 50.0, f32::NAN, 200.0],
            ..Default::default()
        };
        let t = sanitize_resource_metrics(&metrics);
        assert_eq!(t.cpu_usage_pct, Some(100.0));
        assert_eq!(t.per_core_cpu_usage_pct, vec![0.0, 50.0, 100.0]);

        metrics.cpu_usage_pct = Some(f32::NAN);
        metrics.per_core_cpu_usage_pct = vec![20.0, 40.0];
        let t = sanitize_resource_metrics(&metrics);
        assert_eq!(t.cpu_usage_pct, Some(30.0));
    }

    #[test]
    fn per_core_list_is_bounded() {
        let metrics = ResourceMetrics {
            per_core_cpu_usage_pct: vec![10.0; MAX_REPORTED_CORES + 50],
            ..Default::default()
        };
        let t = sanitize_resource_metrics(&metrics);
        assert_eq!(t.per_core_cpu_usage_pct.len(), MAX_REPORTED_CORES);
    }

    #[test]
    fn memory_utilisation_is_derived_and_bounded() {
        let metrics = ResourceMetrics {
            memory_total_bytes: Some(1_000),
            memory_available_bytes: Some(250),
            memory_usage_pct: Some(999.0),
            ..Default::default()
        };
        let t = sanitize_resource_metrics(&metrics);
        assert_eq!(t.memory_total_bytes, Some(1_000));
        assert_eq!(t.memory_available_bytes, Some(250));
        assert_eq!(t.memory_usage_pct, Some(75.0));

        // available > total is invalid and clamped to total (0% used).
        let metrics = ResourceMetrics {
            memory_total_bytes: Some(1_000),
            memory_available_bytes: Some(5_000),
            ..Default::default()
        };
        let t = sanitize_resource_metrics(&metrics);
        assert_eq!(t.memory_available_bytes, Some(1_000));
        assert_eq!(t.memory_usage_pct, Some(0.0));

        // No total -> provided percentage is clamped; invalid total ignored.
        let metrics = ResourceMetrics {
            memory_total_bytes: Some(0),
            memory_usage_pct: Some(120.0),
            ..Default::default()
        };
        let t = sanitize_resource_metrics(&metrics);
        assert!(t.memory_total_bytes.is_none());
        assert_eq!(t.memory_usage_pct, Some(100.0));
    }

    #[test]
    fn invalid_temperature_rates_and_battery_are_rejected() {
        let metrics = ResourceMetrics {
            temperature_c: Some(500.0),
            network_rx_bytes_s: Some(-1.0),
            network_tx_bytes_s: Some(f64::NAN),
            battery_pct: Some(255),
            ..Default::default()
        };
        let t = sanitize_resource_metrics(&metrics);
        assert!(t.temperature_c.is_none());
        assert!(t.network_rx_bytes_s.is_none());
        assert!(t.network_tx_bytes_s.is_none());
        assert!(t.battery_pct.is_none());

        let metrics = ResourceMetrics {
            temperature_c: Some(31.5),
            network_rx_bytes_s: Some(1024.0),
            network_tx_bytes_s: Some(2048.0),
            battery_pct: Some(88),
            ..Default::default()
        };
        let t = sanitize_resource_metrics(&metrics);
        assert_eq!(t.temperature_c, Some(31.5));
        assert_eq!(t.network_rx_bytes_s, Some(1024.0));
        assert_eq!(t.battery_pct, Some(88));
    }

    #[test]
    fn worker_status_reflects_online_activity_and_thermal_state() {
        assert_eq!(derive_worker_status(false, 0, &ThermalState::Normal), "offline");
        assert_eq!(derive_worker_status(true, 0, &ThermalState::Normal), "ready");
        assert_eq!(derive_worker_status(true, 2, &ThermalState::Normal), "busy");
        assert_eq!(derive_worker_status(true, 0, &ThermalState::Throttling), "throttled");
    }

    #[test]
    fn architecture_labels_match_wire_enum() {
        assert_eq!(architecture_label(&Architecture::ARM64), "arm64");
        assert_eq!(architecture_label(&Architecture::X86_64), "x86_64");
        assert_eq!(architecture_label(&Architecture::ARM32), "arm32");
    }
}
