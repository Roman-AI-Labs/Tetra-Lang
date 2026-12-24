//! Multi-endpoint Ollama request routing (complete-request distribution).
//!
//! Scope and honesty boundaries:
//! - This routes **complete** inference requests to independent
//!   Ollama-compatible HTTP endpoints. It does not shard a model, split a single
//!   inference computation, or accelerate inference kernels.
//! - Endpoint health and RTT are measured with `GET /api/tags`; per-endpoint
//!   tokens/sec is computed only from Ollama's own `eval_count`/`eval_duration`
//!   response metadata. Unmeasured values remain `None` (serialized as `null`).
//! - No system Ollama service, model file, TetraKernel library, or Android
//!   runtime is modified.
//!
//! Configuration:
//! - `TETRAMESH_OLLAMA_ENDPOINTS`: comma-separated list of `name=url` or `url`
//!   entries (default: fallback to `TETRAMESH_OLLAMA_ENDPOINT` or local Ollama).
//! - `TETRAMESH_OLLAMA_ROUTING`: `latency` (default), `round_robin`, `ordered`.
//! - `TETRAMESH_OLLAMA_ATTEMPT_TIMEOUT_SECS`: per-endpoint generation timeout
//!   (default 300 s, clamped 1..3600).
//! - `TETRAMESH_OLLAMA_CONNECT_TIMEOUT_MS`: TCP connect timeout (default 500 ms,
//!   clamped 50..10000).
//! - `TETRAMESH_OLLAMA_PROBE_TTL_MS`: health/RTT cache lifetime (default
//!   10000 ms, clamped 100..300000).
//! - `TETRAMESH_OLLAMA_MAX_CONCURRENCY`: per-endpoint in-flight limit
//!   (default 1, clamped 1..64). Requests beyond the limit wait in a bounded
//!   FIFO/condvar queue for `TETRAMESH_OLLAMA_QUEUE_TIMEOUT_SECS` (default 30,
//!   clamped 1..3600) before that endpoint attempt is recorded as timed out.

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::ollama::{generate_model_with_timeouts, http_request, DEFAULT_OLLAMA_ENDPOINT};

pub const ENV_OLLAMA_ENDPOINTS: &str = "TETRAMESH_OLLAMA_ENDPOINTS";
pub const ENV_OLLAMA_ENDPOINT: &str = "TETRAMESH_OLLAMA_ENDPOINT";
pub const ENV_OLLAMA_ROUTING: &str = "TETRAMESH_OLLAMA_ROUTING";
pub const ENV_OLLAMA_ATTEMPT_TIMEOUT_SECS: &str = "TETRAMESH_OLLAMA_ATTEMPT_TIMEOUT_SECS";
pub const ENV_OLLAMA_CONNECT_TIMEOUT_MS: &str = "TETRAMESH_OLLAMA_CONNECT_TIMEOUT_MS";
pub const ENV_OLLAMA_PROBE_TTL_MS: &str = "TETRAMESH_OLLAMA_PROBE_TTL_MS";
pub const ENV_OLLAMA_MAX_CONCURRENCY: &str = "TETRAMESH_OLLAMA_MAX_CONCURRENCY";
pub const ENV_OLLAMA_QUEUE_TIMEOUT_SECS: &str = "TETRAMESH_OLLAMA_QUEUE_TIMEOUT_SECS";

/// Routing strategy for choosing the order of healthy endpoints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoutingStrategy {
    /// Sort healthy endpoints by measured probe RTT (lowest first).
    Latency,
    /// Rotate through healthy endpoints in configured order.
    RoundRobin,
    /// Keep configured order (healthy endpoints first).
    Ordered,
}

impl RoutingStrategy {
    pub fn as_str(self) -> &'static str {
        match self {
            RoutingStrategy::Latency => "latency",
            RoutingStrategy::RoundRobin => "round_robin",
            RoutingStrategy::Ordered => "ordered",
        }
    }
}

/// One configured Ollama-compatible endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OllamaEndpointConfig {
    pub name: String,
    pub endpoint: String,
}

/// Measured generation accounting for one endpoint.
///
/// Only successful responses contribute to `eval_tokens`/`eval_duration_ms`.
/// `measured_tokens_per_sec` is derived from those sums in
/// [`OllamaEndpointStatus`]; it is `None` until at least one measured sample
/// with positive eval duration exists.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EndpointStats {
    pub attempts: u64,
    pub successes: u64,
    pub failures: u64,
    pub eval_tokens: u64,
    pub eval_duration_ms: f64,
    pub total_wall_ms: f64,
    pub last_wall_ms: Option<f64>,
    pub last_error: Option<String>,
}

/// Serialisable status snapshot for one endpoint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OllamaEndpointStatus {
    pub name: String,
    pub endpoint: String,
    /// `None` until probed; `Some(true/false)` reflects the last probe/attempt.
    pub healthy: Option<bool>,
    /// Measured `GET /api/tags` round-trip time, if a response was received.
    pub rtt_ms: Option<f64>,
    pub in_flight: u32,
    /// Requests waiting for an endpoint concurrency slot.
    pub waiting: u32,
    pub stats: EndpointStats,
    /// Measured tokens/sec from Ollama `eval_count`/`eval_duration` metadata.
    pub measured_tokens_per_sec: Option<f64>,
}

/// One endpoint attempt inside a routed request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteAttempt {
    pub name: String,
    pub endpoint: String,
    pub ok: bool,
    pub wall_ms: f64,
    pub error: Option<String>,
}

/// Request payload for [`OllamaRouter::route_generate`].
#[derive(Debug, Clone)]
pub struct GenerateRequest {
    pub model: String,
    pub prompt: String,
    pub keep_alive: String,
    pub options: serde_json::Value,
}

/// Successful routed generation with measured routing metadata.
#[derive(Debug, Clone)]
pub struct RoutedGenerateResult {
    pub response: serde_json::Value,
    pub endpoint: String,
    pub endpoint_name: String,
    pub attempts: Vec<RouteAttempt>,
    pub total_wall_ms: f64,
    pub eval_tokens: Option<u64>,
    pub eval_duration_ms: Option<f64>,
    pub measured_tokens_per_sec: Option<f64>,
}

impl RoutedGenerateResult {
    /// Merge the Ollama response with a `tetramesh_route` metadata object.
    pub fn into_api_value(self) -> serde_json::Value {
        let route = serde_json::json!({
            "endpoint": self.endpoint,
            "endpoint_name": self.endpoint_name,
            "attempts": self.attempts,
            "total_wall_ms": self.total_wall_ms,
            "eval_tokens": self.eval_tokens,
            "eval_duration_ms": self.eval_duration_ms,
            "measured_tokens_per_sec": self.measured_tokens_per_sec,
            "note": "Complete-request HTTP routing only; Ollama timing fields come from the endpoint response."
        });
        let mut response = self.response;
        if let Some(obj) = response.as_object_mut() {
            obj.insert("tetramesh_route".to_string(), route);
            response
        } else {
            serde_json::json!({ "response": response, "tetramesh_route": route })
        }
    }
}

#[derive(Debug, Default)]
struct EndpointRuntime {
    healthy: Option<bool>,
    rtt_ms: Option<f64>,
    probed_at: Option<Instant>,
    stats: EndpointStats,
    in_flight: u32,
    waiting: u32,
}

struct EndpointGate {
    runtime: Mutex<EndpointRuntime>,
    available: Condvar,
}

impl Default for EndpointGate {
    fn default() -> Self {
        Self {
            runtime: Mutex::new(EndpointRuntime::default()),
            available: Condvar::new(),
        }
    }
}

/// Multi-endpoint router with measured health/RTT, bounded queueing and
/// bounded failover.
pub struct OllamaRouter {
    endpoints: Vec<OllamaEndpointConfig>,
    strategy: RoutingStrategy,
    attempt_timeout: Duration,
    connect_timeout: Duration,
    probe_timeout: Duration,
    probe_ttl: Duration,
    max_concurrency: usize,
    queue_timeout: Duration,
    states: Vec<EndpointGate>,
    round_robin: AtomicUsize,
    probe_lock: Mutex<()>,
}

impl OllamaRouter {
    /// Build a router from environment configuration.
    pub fn from_env() -> Self {
        let spec = std::env::var(ENV_OLLAMA_ENDPOINTS).unwrap_or_default();
        let fallback = std::env::var(ENV_OLLAMA_ENDPOINT)
            .unwrap_or_else(|_| DEFAULT_OLLAMA_ENDPOINT.to_string());
        let endpoints = parse_endpoint_registry(&spec, &fallback);
        let strategy = match std::env::var(ENV_OLLAMA_ROUTING)
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "round_robin" | "roundrobin" => RoutingStrategy::RoundRobin,
            "ordered" => RoutingStrategy::Ordered,
            _ => RoutingStrategy::Latency,
        };
        let attempt_secs = env_u64(ENV_OLLAMA_ATTEMPT_TIMEOUT_SECS, 300).clamp(1, 3600);
        let connect_ms = env_u64(ENV_OLLAMA_CONNECT_TIMEOUT_MS, 500).clamp(50, 10_000);
        let probe_ttl_ms = env_u64(ENV_OLLAMA_PROBE_TTL_MS, 10_000).clamp(100, 300_000);
        let max_concurrency = env_u64(ENV_OLLAMA_MAX_CONCURRENCY, 1).clamp(1, 64) as usize;
        let queue_secs = env_u64(ENV_OLLAMA_QUEUE_TIMEOUT_SECS, 30).clamp(1, 3600);
        Self::new(endpoints, strategy)
            .with_timeouts(
                Duration::from_secs(attempt_secs),
                Duration::from_millis(connect_ms),
                Duration::from_millis(probe_ttl_ms),
            )
            .with_max_concurrency(max_concurrency)
            .with_queue_timeout(Duration::from_secs(queue_secs))
    }

    /// Build a router with explicit endpoints and strategy.
    pub fn new(endpoints: Vec<OllamaEndpointConfig>, strategy: RoutingStrategy) -> Self {
        let count = endpoints.len();
        let states = (0..count).map(|_| EndpointGate::default()).collect();
        Self {
            endpoints,
            strategy,
            attempt_timeout: Duration::from_secs(300),
            connect_timeout: Duration::from_millis(500),
            probe_timeout: Duration::from_secs(2),
            probe_ttl: Duration::from_secs(10),
            max_concurrency: 1,
            queue_timeout: Duration::from_secs(30),
            states,
            round_robin: AtomicUsize::new(0),
            probe_lock: Mutex::new(()),
        }
    }

    /// Set the per-endpoint concurrency limit (clamped to 1..64).
    pub fn with_max_concurrency(mut self, max_concurrency: usize) -> Self {
        self.max_concurrency = max_concurrency.clamp(1, 64);
        self
    }

    /// Set the bounded wait for a busy endpoint's concurrency slot.
    pub fn with_queue_timeout(mut self, queue_timeout: Duration) -> Self {
        self.queue_timeout = queue_timeout;
        self
    }

    /// Override attempt, connect, and probe-cache timings (used by tests and
    /// by environment configuration).
    pub fn with_timeouts(
        mut self,
        attempt_timeout: Duration,
        connect_timeout: Duration,
        probe_ttl: Duration,
    ) -> Self {
        self.attempt_timeout = attempt_timeout;
        self.connect_timeout = connect_timeout;
        self.probe_ttl = probe_ttl;
        self
    }

    pub fn endpoints(&self) -> &[OllamaEndpointConfig] {
        &self.endpoints
    }

    pub fn strategy(&self) -> RoutingStrategy {
        self.strategy
    }

    fn runtime(&self, idx: usize) -> MutexGuard<'_, EndpointRuntime> {
        self.states[idx]
            .runtime
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn snapshot_one(&self, idx: usize) -> OllamaEndpointStatus {
        let cfg = &self.endpoints[idx];
        let rt = self.runtime(idx);
        let measured_tokens_per_sec = if rt.stats.eval_tokens > 0 && rt.stats.eval_duration_ms > 0.0
        {
            Some(rt.stats.eval_tokens as f64 / (rt.stats.eval_duration_ms / 1000.0))
        } else {
            None
        };
        OllamaEndpointStatus {
            name: cfg.name.clone(),
            endpoint: cfg.endpoint.clone(),
            healthy: rt.healthy,
            rtt_ms: rt.rtt_ms,
            in_flight: rt.in_flight,
            waiting: rt.waiting,
            stats: rt.stats.clone(),
            measured_tokens_per_sec,
        }
    }

    /// Return the current cached status for every endpoint without probing.
    pub fn status(&self) -> Vec<OllamaEndpointStatus> {
        (0..self.endpoints.len())
            .map(|idx| self.snapshot_one(idx))
            .collect()
    }

    /// Probe every endpoint with `GET /api/tags`, measuring RTT, and return
    /// the refreshed status snapshot.
    pub fn probe_all(&self) -> Vec<OllamaEndpointStatus> {
        let _guard = self
            .probe_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.probe_all_inner();
        self.status()
    }

    fn probe_all_inner(&self) {
        for idx in 0..self.endpoints.len() {
            let endpoint = self.endpoints[idx].endpoint.clone();
            let start = Instant::now();
            let outcome = http_request(
                &endpoint,
                "GET",
                "/api/tags",
                None,
                self.connect_timeout,
                self.probe_timeout,
            );
            let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
            let (healthy, rtt_ms, error) = match outcome {
                Ok((200, body)) => match serde_json::from_str::<serde_json::Value>(&body) {
                    Ok(_) => (true, Some(elapsed_ms), None),
                    Err(e) => (
                        false,
                        Some(elapsed_ms),
                        Some(format!("invalid /api/tags JSON: {e}")),
                    ),
                },
                Ok((status, body)) => (
                    false,
                    Some(elapsed_ms),
                    Some(format!(
                        "HTTP {status}: {}",
                        body.chars().take(160).collect::<String>()
                    )),
                ),
                Err(e) => (false, None, Some(e)),
            };
            let mut rt = self.runtime(idx);
            rt.healthy = Some(healthy);
            rt.rtt_ms = rtt_ms;
            rt.probed_at = Some(Instant::now());
            rt.stats.last_error = error;
        }
    }

    fn needs_probe(&self) -> bool {
        (0..self.endpoints.len()).any(|idx| {
            let rt = self.runtime(idx);
            match rt.probed_at {
                None => true,
                Some(at) => at.elapsed() > self.probe_ttl,
            }
        })
    }

    fn ensure_probed(&self) {
        if !self.needs_probe() {
            return;
        }
        let _guard = self
            .probe_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if self.needs_probe() {
            self.probe_all_inner();
        }
    }

    fn ordered_candidates(&self) -> Vec<usize> {
        let snapshots: Vec<(Option<bool>, Option<f64>, u32)> = (0..self.endpoints.len())
            .map(|idx| {
                let rt = self.runtime(idx);
                (rt.healthy, rt.rtt_ms, rt.in_flight)
            })
            .collect();
        let limit = self.max_concurrency as u32;
        let is_healthy = |idx: usize| snapshots[idx].0 == Some(true);
        let is_available = |idx: usize| is_healthy(idx) && snapshots[idx].2 < limit;
        let mut available: Vec<usize> = (0..self.endpoints.len())
            .filter(|&idx| is_available(idx))
            .collect();
        let mut busy: Vec<usize> = (0..self.endpoints.len())
            .filter(|&idx| is_healthy(idx) && !is_available(idx))
            .collect();
        let unhealthy: Vec<usize> = (0..self.endpoints.len())
            .filter(|&idx| !is_healthy(idx))
            .collect();
        match self.strategy {
            RoutingStrategy::Latency => {
                let sort = |list: &mut Vec<usize>| {
                    list.sort_by(|&a, &b| {
                        let ra = snapshots[a].1.unwrap_or(f64::INFINITY);
                        let rb = snapshots[b].1.unwrap_or(f64::INFINITY);
                        ra.partial_cmp(&rb)
                            .unwrap_or(Ordering::Equal)
                            .then_with(|| snapshots[a].2.cmp(&snapshots[b].2))
                            .then_with(|| a.cmp(&b))
                    });
                };
                sort(&mut available);
                sort(&mut busy);
            }
            RoutingStrategy::RoundRobin => {
                if !available.is_empty() {
                    let offset =
                        self.round_robin.fetch_add(1, AtomicOrdering::Relaxed) % available.len();
                    available.rotate_left(offset);
                }
            }
            RoutingStrategy::Ordered => {}
        }
        available.extend(busy);
        available.extend(unhealthy);
        available
    }

    /// Route one complete generation request across configured endpoints.
    ///
    /// Each endpoint is attempted at most once per call, bounded by the
    /// per-attempt timeout. Failed endpoints are marked unhealthy and the next
    /// candidate is tried. Accounting is updated from measured values only.
    pub fn route_generate(
        &self,
        request: &GenerateRequest,
    ) -> Result<RoutedGenerateResult, String> {
        if self.endpoints.is_empty() {
            return Err("no Ollama endpoints configured".to_string());
        }
        self.ensure_probed();
        let route_start = Instant::now();
        let candidates = self.ordered_candidates();
        let mut attempts: Vec<RouteAttempt> = Vec::new();
        for idx in candidates {
            let cfg = self.endpoints[idx].clone();
            let wait_start = Instant::now();
            let Some(_in_flight) =
                InFlightGuard::acquire(&self.states[idx], self.max_concurrency, self.queue_timeout)
            else {
                let wall_ms = wait_start.elapsed().as_secs_f64() * 1000.0;
                let error = format!(
                    "queue wait timed out after {:.1} ms (max_concurrency={})",
                    wall_ms, self.max_concurrency
                );
                {
                    let mut rt = self.runtime(idx);
                    rt.stats.attempts += 1;
                    rt.stats.failures += 1;
                    rt.stats.total_wall_ms += wall_ms;
                    rt.stats.last_error = Some(error.clone());
                }
                attempts.push(RouteAttempt {
                    name: cfg.name.clone(),
                    endpoint: cfg.endpoint.clone(),
                    ok: false,
                    wall_ms,
                    error: Some(error),
                });
                continue;
            };
            let start = Instant::now();
            let result = generate_model_with_timeouts(
                &cfg.endpoint,
                &request.model,
                &request.prompt,
                &request.keep_alive,
                request.options.clone(),
                self.connect_timeout,
                self.attempt_timeout,
            );
            let wall_ms = start.elapsed().as_secs_f64() * 1000.0;
            match result {
                Ok(response) => {
                    let eval_tokens = response.get("eval_count").and_then(|v| v.as_u64());
                    let eval_duration_ms = response
                        .get("eval_duration")
                        .and_then(|v| v.as_f64())
                        .map(|ns| ns / 1e6);
                    let measured_tokens_per_sec = match (eval_tokens, eval_duration_ms) {
                        (Some(tokens), Some(ms)) if tokens > 0 && ms > 0.0 => {
                            Some(tokens as f64 / (ms / 1000.0))
                        }
                        _ => None,
                    };
                    {
                        let mut rt = self.runtime(idx);
                        rt.healthy = Some(true);
                        rt.stats.attempts += 1;
                        rt.stats.successes += 1;
                        rt.stats.total_wall_ms += wall_ms;
                        rt.stats.last_wall_ms = Some(wall_ms);
                        rt.stats.last_error = None;
                        if let Some(tokens) = eval_tokens {
                            rt.stats.eval_tokens += tokens;
                        }
                        if let Some(ms) = eval_duration_ms {
                            rt.stats.eval_duration_ms += ms;
                        }
                    }
                    attempts.push(RouteAttempt {
                        name: cfg.name.clone(),
                        endpoint: cfg.endpoint.clone(),
                        ok: true,
                        wall_ms,
                        error: None,
                    });
                    return Ok(RoutedGenerateResult {
                        response,
                        endpoint: cfg.endpoint,
                        endpoint_name: cfg.name,
                        attempts,
                        total_wall_ms: route_start.elapsed().as_secs_f64() * 1000.0,
                        eval_tokens,
                        eval_duration_ms,
                        measured_tokens_per_sec,
                    });
                }
                Err(error) => {
                    {
                        let mut rt = self.runtime(idx);
                        rt.healthy = Some(false);
                        rt.stats.attempts += 1;
                        rt.stats.failures += 1;
                        rt.stats.total_wall_ms += wall_ms;
                        rt.stats.last_error = Some(error.clone());
                    }
                    attempts.push(RouteAttempt {
                        name: cfg.name.clone(),
                        endpoint: cfg.endpoint.clone(),
                        ok: false,
                        wall_ms,
                        error: Some(error),
                    });
                }
            }
        }
        let details = attempts
            .iter()
            .map(|a| {
                format!(
                    "{} ({}): {}",
                    a.name,
                    a.endpoint,
                    a.error.as_deref().unwrap_or("failed")
                )
            })
            .collect::<Vec<_>>()
            .join("; ");
        Err(format!("all Ollama endpoints failed: {details}"))
    }
}

struct InFlightGuard<'a> {
    gate: &'a EndpointGate,
}

impl<'a> InFlightGuard<'a> {
    fn acquire(
        gate: &'a EndpointGate,
        max_concurrency: usize,
        wait_timeout: Duration,
    ) -> Option<Self> {
        let deadline = Instant::now() + wait_timeout;
        let mut rt = gate
            .runtime
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        while rt.in_flight >= max_concurrency as u32 {
            let now = Instant::now();
            if now >= deadline {
                return None;
            }
            rt.waiting = rt.waiting.saturating_add(1);
            let (guard, _) = gate
                .available
                .wait_timeout(rt, deadline - now)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            rt = guard;
            rt.waiting = rt.waiting.saturating_sub(1);
        }
        rt.in_flight = rt.in_flight.saturating_add(1);
        Some(Self { gate })
    }
}

impl Drop for InFlightGuard<'_> {
    fn drop(&mut self) {
        {
            let mut rt = self
                .gate
                .runtime
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            rt.in_flight = rt.in_flight.saturating_sub(1);
        }
        self.gate.available.notify_one();
    }
}

/// Parse a comma-separated endpoint specification.
///
/// Each entry is `name=url` or just `url` (auto-named `endpoint-N`). Duplicate
/// URLs are ignored (first wins). If the specification is empty, the fallback
/// endpoint (or the local default) is registered as `local`.
pub fn parse_endpoint_registry(spec: &str, fallback_endpoint: &str) -> Vec<OllamaEndpointConfig> {
    let mut out: Vec<OllamaEndpointConfig> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for raw in spec.split(',') {
        let entry = raw.trim();
        if entry.is_empty() {
            continue;
        }
        let (name, url) = match entry.split_once('=') {
            Some((name, url)) => (name.trim(), url.trim()),
            None => ("", entry),
        };
        if url.is_empty() {
            continue;
        }
        let normalized = url.trim_end_matches('/').to_string();
        if normalized.is_empty() || seen.iter().any(|s| s == &normalized) {
            continue;
        }
        let name = if name.is_empty() {
            format!("endpoint-{}", out.len() + 1)
        } else {
            name.to_string()
        };
        seen.push(normalized.clone());
        out.push(OllamaEndpointConfig {
            name,
            endpoint: normalized,
        });
    }
    if out.is_empty() {
        let fallback = if fallback_endpoint.trim().is_empty() {
            DEFAULT_OLLAMA_ENDPOINT
        } else {
            fallback_endpoint.trim()
        };
        out.push(OllamaEndpointConfig {
            name: "local".to_string(),
            endpoint: fallback.trim_end_matches('/').to_string(),
        });
    }
    out
}

fn env_u64(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(default)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::thread;

    struct MockReply {
        status: u16,
        body: String,
        delay: Duration,
    }

    impl MockReply {
        fn ok(body: &str) -> Self {
            Self {
                status: 200,
                body: body.to_string(),
                delay: Duration::ZERO,
            }
        }

        fn status(status: u16, body: &str) -> Self {
            Self {
                status,
                body: body.to_string(),
                delay: Duration::ZERO,
            }
        }

        fn delayed(mut self, delay: Duration) -> Self {
            self.delay = delay;
            self
        }
    }

    struct MockServer {
        endpoint: String,
        stop: Arc<std::sync::atomic::AtomicBool>,
        handle: Option<thread::JoinHandle<()>>,
    }

    impl MockServer {
        fn start<F>(handler: F) -> Self
        where
            F: Fn(&str) -> MockReply + Send + Sync + 'static,
        {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let addr = listener.local_addr().unwrap();
            let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let stop_thread = stop.clone();
            let handler = Arc::new(handler);
            let handle = thread::spawn(move || {
                while !stop_thread.load(AtomicOrdering::Relaxed) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let handler = handler.clone();
                            thread::spawn(move || {
                                let _ = stream.set_nonblocking(false);
                                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                                let mut request = Vec::new();
                                let mut buf = [0u8; 4096];
                                loop {
                                    let n = stream.read(&mut buf).unwrap_or(0);
                                    if n == 0 {
                                        break;
                                    }
                                    request.extend_from_slice(&buf[..n]);
                                    if let Some(pos) =
                                        request.windows(4).position(|w| w == b"\r\n\r\n")
                                    {
                                        let head = String::from_utf8_lossy(&request[..pos]);
                                        let content_len = head
                                            .lines()
                                            .find_map(|line| {
                                                let lower = line.to_ascii_lowercase();
                                                lower
                                                    .strip_prefix("content-length:")
                                                    .and_then(|v| v.trim().parse::<usize>().ok())
                                            })
                                            .unwrap_or(0);
                                        if request.len() >= pos + 4 + content_len {
                                            break;
                                        }
                                    }
                                }
                                let path = request
                                    .split(|&b| b == b' ')
                                    .nth(1)
                                    .and_then(|p| std::str::from_utf8(p).ok())
                                    .unwrap_or("/")
                                    .to_string();
                                let reply = handler(&path);
                                if !reply.delay.is_zero() {
                                    thread::sleep(reply.delay);
                                }
                                let reason = match reply.status {
                                    200 => "OK",
                                    404 => "Not Found",
                                    500 => "Internal Server Error",
                                    _ => "Error",
                                };
                                let response = format!(
                                    "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                    reply.status,
                                    reason,
                                    reply.body.len(),
                                    reply.body
                                );
                                let _ = stream.write_all(response.as_bytes());
                                let _ = stream.flush();
                            });
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(5));
                        }
                        Err(_) => break,
                    }
                }
            });
            Self {
                endpoint: format!("http://{addr}"),
                stop,
                handle: Some(handle),
            }
        }
    }

    impl Drop for MockServer {
        fn drop(&mut self) {
            self.stop.store(true, AtomicOrdering::Relaxed);
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    fn tags_reply() -> MockReply {
        MockReply::ok(r#"{"models":[]}"#)
    }

    fn generate_reply(eval_count: u64, eval_duration_ns: u64) -> MockReply {
        MockReply::ok(&format!(
            r#"{{"response":"ok","total_duration":{},"load_duration":1000,"eval_count":{},"eval_duration":{}}}"#,
            eval_duration_ns + 1_000_000,
            eval_count,
            eval_duration_ns
        ))
    }

    fn config(name: &str, endpoint: &str) -> OllamaEndpointConfig {
        OllamaEndpointConfig {
            name: name.to_string(),
            endpoint: endpoint.to_string(),
        }
    }

    fn request() -> GenerateRequest {
        GenerateRequest {
            model: "gemma2:2b".to_string(),
            prompt: "test".to_string(),
            keep_alive: "10m".to_string(),
            options: serde_json::json!({"num_predict": 48}),
        }
    }

    #[test]
    fn parses_endpoint_registry_with_names_and_dedupe() {
        let parsed = parse_endpoint_registry(
            "local=http://127.0.0.1:11434, http://127.0.0.1:11435, bad=, dup=http://127.0.0.1:11434/",
            "",
        );
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].name, "local");
        assert_eq!(parsed[0].endpoint, "http://127.0.0.1:11434");
        assert_eq!(parsed[1].name, "endpoint-2");
        assert_eq!(parsed[1].endpoint, "http://127.0.0.1:11435");
    }

    #[test]
    fn empty_registry_falls_back_to_local_endpoint() {
        let parsed = parse_endpoint_registry("  ", "http://127.0.0.1:9999/");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].name, "local");
        assert_eq!(parsed[0].endpoint, "http://127.0.0.1:9999");
        let defaulted = parse_endpoint_registry("", "");
        assert_eq!(defaulted[0].endpoint, DEFAULT_OLLAMA_ENDPOINT);
    }

    #[test]
    fn probe_measures_rtt_and_marks_unreachable_unhealthy() {
        let server = MockServer::start(|path| {
            if path == "/api/tags" {
                tags_reply()
            } else {
                MockReply::status(404, "{}")
            }
        });
        let dead_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let dead_addr = dead_listener.local_addr().unwrap();
        drop(dead_listener);
        let dead_endpoint = format!("http://{dead_addr}");
        let router = OllamaRouter::new(
            vec![
                config("live", &server.endpoint),
                config("dead", &dead_endpoint),
            ],
            RoutingStrategy::Ordered,
        )
        .with_timeouts(
            Duration::from_secs(5),
            Duration::from_millis(200),
            Duration::from_secs(10),
        );
        let statuses = router.probe_all();
        assert_eq!(statuses[0].healthy, Some(true));
        assert!(statuses[0].rtt_ms.is_some());
        assert_eq!(statuses[1].healthy, Some(false));
        assert!(statuses[1].rtt_ms.is_none());
        assert!(statuses[1].stats.last_error.is_some());
    }

    #[test]
    fn routes_to_fastest_healthy_endpoint_and_records_measured_tok_s() {
        let slow = MockServer::start(|path| match path {
            "/api/tags" => tags_reply().delayed(Duration::from_millis(80)),
            "/api/generate" => generate_reply(48, 4_000_000_000),
            _ => MockReply::status(404, "{}"),
        });
        let fast = MockServer::start(|path| match path {
            "/api/tags" => tags_reply(),
            "/api/generate" => generate_reply(24, 2_000_000_000),
            _ => MockReply::status(404, "{}"),
        });
        let router = OllamaRouter::new(
            vec![
                config("slow", &slow.endpoint),
                config("fast", &fast.endpoint),
            ],
            RoutingStrategy::Latency,
        );
        let statuses = router.probe_all();
        assert!(statuses[0].rtt_ms.unwrap() > statuses[1].rtt_ms.unwrap());

        let routed = router.route_generate(&request()).unwrap();
        assert_eq!(routed.endpoint_name, "fast");
        assert_eq!(routed.endpoint, fast.endpoint);
        assert_eq!(routed.attempts.len(), 1);
        assert_eq!(routed.eval_tokens, Some(24));
        assert!((routed.measured_tokens_per_sec.unwrap() - 12.0).abs() < 0.01);

        let after = router.status();
        assert_eq!(after[0].stats.attempts, 0);
        assert_eq!(after[1].stats.attempts, 1);
        assert_eq!(after[1].stats.successes, 1);
        assert_eq!(after[1].stats.eval_tokens, 24);
        assert!((after[1].measured_tokens_per_sec.unwrap() - 12.0).abs() < 0.01);
        assert!(routed.total_wall_ms >= 0.0);
    }

    #[test]
    fn fails_over_when_primary_errors() {
        let primary = MockServer::start(|path| match path {
            "/api/tags" => tags_reply(),
            "/api/generate" => MockReply::status(500, r#"{"error":"boom"}"#),
            _ => MockReply::status(404, "{}"),
        });
        let backup = MockServer::start(|path| match path {
            "/api/tags" => tags_reply(),
            "/api/generate" => generate_reply(48, 4_000_000_000),
            _ => MockReply::status(404, "{}"),
        });
        let router = OllamaRouter::new(
            vec![
                config("primary", &primary.endpoint),
                config("backup", &backup.endpoint),
            ],
            RoutingStrategy::Ordered,
        );
        let routed = router.route_generate(&request()).unwrap();
        assert_eq!(routed.endpoint_name, "backup");
        assert_eq!(routed.attempts.len(), 2);
        assert!(!routed.attempts[0].ok);
        assert!(routed.attempts[0].error.is_some());
        assert!(routed.attempts[1].ok);

        let statuses = router.status();
        assert_eq!(statuses[0].healthy, Some(false));
        assert_eq!(statuses[0].stats.failures, 1);
        assert_eq!(statuses[0].stats.successes, 0);
        assert_eq!(statuses[1].healthy, Some(true));
        assert_eq!(statuses[1].stats.successes, 1);
    }

    #[test]
    fn times_out_and_fails_over() {
        let stalled = MockServer::start(|path| match path {
            "/api/tags" => tags_reply(),
            "/api/generate" => {
                generate_reply(48, 4_000_000_000).delayed(Duration::from_millis(250))
            }
            _ => MockReply::status(404, "{}"),
        });
        let backup = MockServer::start(|path| match path {
            "/api/tags" => tags_reply(),
            "/api/generate" => generate_reply(48, 4_000_000_000),
            _ => MockReply::status(404, "{}"),
        });
        let router = OllamaRouter::new(
            vec![
                config("stalled", &stalled.endpoint),
                config("backup", &backup.endpoint),
            ],
            RoutingStrategy::Ordered,
        )
        .with_timeouts(
            Duration::from_millis(60),
            Duration::from_millis(200),
            Duration::from_secs(10),
        );
        let routed = router.route_generate(&request()).unwrap();
        assert_eq!(routed.endpoint_name, "backup");
        assert_eq!(routed.attempts.len(), 2);
        assert!(!routed.attempts[0].ok);
        assert!(routed.attempts[0].wall_ms < 200.0);
    }

    #[test]
    fn all_endpoints_failing_returns_error_and_records_failures() {
        let broken = MockServer::start(|path| match path {
            "/api/tags" => tags_reply(),
            "/api/generate" => MockReply::status(503, r#"{"error":"unavailable"}"#),
            _ => MockReply::status(404, "{}"),
        });
        let router = OllamaRouter::new(
            vec![config("broken", &broken.endpoint)],
            RoutingStrategy::Latency,
        );
        let err = router.route_generate(&request()).unwrap_err();
        assert!(err.contains("all Ollama endpoints failed"));
        assert!(err.contains("broken"));
        let statuses = router.status();
        assert_eq!(statuses[0].stats.attempts, 1);
        assert_eq!(statuses[0].stats.failures, 1);
        assert_eq!(statuses[0].stats.successes, 0);
        assert!(statuses[0].measured_tokens_per_sec.is_none());
    }

    #[test]
    fn round_robin_rotates_healthy_endpoints() {
        let a = MockServer::start(|path| match path {
            "/api/tags" => tags_reply(),
            "/api/generate" => generate_reply(10, 1_000_000_000),
            _ => MockReply::status(404, "{}"),
        });
        let b = MockServer::start(|path| match path {
            "/api/tags" => tags_reply(),
            "/api/generate" => generate_reply(20, 2_000_000_000),
            _ => MockReply::status(404, "{}"),
        });
        let router = OllamaRouter::new(
            vec![config("a", &a.endpoint), config("b", &b.endpoint)],
            RoutingStrategy::RoundRobin,
        );
        let first = router.route_generate(&request()).unwrap();
        let second = router.route_generate(&request()).unwrap();
        assert_eq!(first.endpoint_name, "a");
        assert_eq!(second.endpoint_name, "b");
        let statuses = router.status();
        assert_eq!(statuses[0].stats.successes, 1);
        assert_eq!(statuses[1].stats.successes, 1);
    }

    #[test]
    fn per_endpoint_queue_serializes_concurrent_requests() {
        let server = MockServer::start(|path| match path {
            "/api/tags" => tags_reply(),
            "/api/generate" => {
                generate_reply(48, 4_000_000_000).delayed(Duration::from_millis(120))
            }
            _ => MockReply::status(404, "{}"),
        });
        let router = Arc::new(
            OllamaRouter::new(
                vec![config("only", &server.endpoint)],
                RoutingStrategy::Ordered,
            )
            .with_max_concurrency(1),
        );
        let started = Instant::now();
        let handles: Vec<_> = (0..2)
            .map(|_| {
                let router = router.clone();
                thread::spawn(move || router.route_generate(&request()))
            })
            .collect();
        let results: Vec<_> = handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect();
        let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
        for result in results {
            assert!(result.is_ok());
        }
        assert!(
            elapsed_ms >= 200.0,
            "expected queued serial execution, elapsed {elapsed_ms:.1} ms"
        );
        let statuses = router.status();
        assert_eq!(statuses[0].stats.attempts, 2);
        assert_eq!(statuses[0].stats.successes, 2);
        assert_eq!(statuses[0].in_flight, 0);
        assert_eq!(statuses[0].waiting, 0);
    }

    #[test]
    fn missing_eval_metadata_is_not_fabricated() {
        let server = MockServer::start(|path| match path {
            "/api/tags" => tags_reply(),
            "/api/generate" => MockReply::ok(r#"{"response":"ok"}"#),
            _ => MockReply::status(404, "{}"),
        });
        let router = OllamaRouter::new(
            vec![config("bare", &server.endpoint)],
            RoutingStrategy::Ordered,
        );
        let routed = router.route_generate(&request()).unwrap();
        assert!(routed.eval_tokens.is_none());
        assert!(routed.measured_tokens_per_sec.is_none());
        let statuses = router.status();
        assert_eq!(statuses[0].stats.successes, 1);
        assert!(statuses[0].measured_tokens_per_sec.is_none());
        let api = routed.into_api_value();
        assert!(api.get("tetramesh_route").is_some());
        assert!(api["tetramesh_route"]["measured_tokens_per_sec"].is_null());
    }
}
