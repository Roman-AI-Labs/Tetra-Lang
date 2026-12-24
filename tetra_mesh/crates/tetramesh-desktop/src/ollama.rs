//! Isolated Ollama warm-up/keep-alive adapter.
//!
//! This does not modify the system Ollama service or model files. It uses the
//! public HTTP API on an explicit endpoint (default `127.0.0.1:11434`) to
//! pre-load a model with `keep_alive`, which reduces subsequent cold-prompt
//! latency (model load time). All reported timings come from Ollama's own
//! response metadata.

use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

pub const DEFAULT_OLLAMA_ENDPOINT: &str = "http://127.0.0.1:11434";
const DEFAULT_ENDPOINT: &str = DEFAULT_OLLAMA_ENDPOINT;
const DEFAULT_MODEL: &str = "gemma2:2b";
const DEFAULT_KEEP_ALIVE: &str = "30m";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OllamaWarmResult {
    pub endpoint: String,
    pub model: String,
    pub warmed: bool,
    pub load_ms: Option<f64>,
    pub total_ms: Option<f64>,
    pub eval_tokens: Option<u64>,
    pub tokens_per_sec: Option<f64>,
    pub summary: String,
}

fn parse_endpoint(endpoint: &str) -> (String, u16) {
    let s = endpoint
        .trim()
        .trim_start_matches("http://")
        .trim_end_matches('/');
    if let Some((host, port)) = s.rsplit_once(':') {
        if let Ok(port) = port.parse::<u16>() {
            return (host.to_string(), port);
        }
    }
    (s.to_string(), 11434)
}

pub(crate) fn http_request(
    endpoint: &str,
    method: &str,
    path: &str,
    body: Option<&str>,
    connect_timeout: Duration,
    io_timeout: Duration,
) -> Result<(u16, String), String> {
    let (host, port) = parse_endpoint(endpoint);
    let addr = format!("{host}:{port}")
        .to_socket_addrs()
        .map_err(|e| format!("resolve failed: {e}"))?
        .next()
        .ok_or_else(|| "no address resolved".to_string())?;
    let mut stream =
        TcpStream::connect_timeout(&addr, connect_timeout).map_err(|e| format!("connect failed: {e}"))?;
    let _ = stream.set_read_timeout(Some(io_timeout));
    let _ = stream.set_write_timeout(Some(io_timeout));
    let body_bytes = body.map(|b| b.as_bytes()).unwrap_or(&[]);
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host}:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body_bytes.len()
    );
    stream
        .write_all(request.as_bytes())
        .and_then(|_| stream.write_all(body_bytes))
        .and_then(|_| stream.flush())
        .map_err(|e| format!("write failed: {e}"))?;
    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .map_err(|e| format!("read failed: {e}"))?;
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (head, body) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| "malformed HTTP response".to_string())?;
    let status = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    let chunked = head
        .lines()
        .any(|l| l.to_ascii_lowercase().starts_with("transfer-encoding:") && l.to_ascii_lowercase().contains("chunked"));
    let decoded = if chunked {
        decode_chunked(body)
    } else {
        body.to_string()
    };
    Ok((status, decoded))
}

fn decode_chunked(input: &str) -> String {
    let mut out = String::new();
    let mut rest = input;
    while let Some((size_line, after)) = rest.split_once("\r\n") {
        let size = usize::from_str_radix(
            size_line.split(';').next().unwrap_or("").trim(),
            16,
        )
        .unwrap_or(0);
        if size == 0 {
            break;
        }
        if after.len() < size {
            out.push_str(after);
            break;
        }
        out.push_str(&after[..size]);
        rest = after[size..].strip_prefix("\r\n").unwrap_or(&after[size..]);
    }
    out
}

/// Probe whether an Ollama-compatible HTTP endpoint is reachable.
pub fn probe(endpoint: &str) -> bool {
    matches!(
        http_request(
            endpoint,
            "GET",
            "/api/tags",
            None,
            Duration::from_millis(300),
            Duration::from_millis(500),
        ),
        Ok((200, _))
    )
}

/// Warm `model` on `endpoint` using a minimal deterministic request and
/// `keep_alive`, returning measured load/total timing from the API response.
pub fn warm_model(
    endpoint: &str,
    model: &str,
    keep_alive: &str,
) -> Result<OllamaWarmResult, String> {
    let payload = serde_json::json!({
        "model": model,
        "prompt": "Reply with exactly one word: OK",
        "stream": false,
        "keep_alive": keep_alive,
        "options": {"temperature": 0, "seed": 42, "num_predict": 4}
    });
    let body = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
    let (status, response_body) = http_request(
        endpoint,
        "POST",
        "/api/generate",
        Some(&body),
        Duration::from_millis(500),
        Duration::from_secs(120),
    )?;
    if status != 200 {
        return Err(format!("Ollama HTTP {status}: {}", response_body.chars().take(200).collect::<String>()));
    }
    let response: serde_json::Value =
        serde_json::from_str(&response_body).map_err(|e| format!("invalid Ollama JSON: {e}"))?;
    let load_ms = response.get("load_duration").and_then(|v| v.as_f64()).map(|ns| ns / 1e6);
    let total_ms = response.get("total_duration").and_then(|v| v.as_f64()).map(|ns| ns / 1e6);
    let eval_count = response.get("eval_count").and_then(|v| v.as_u64());
    let eval_ms = response.get("eval_duration").and_then(|v| v.as_f64()).map(|ns| ns / 1e6);
    let tokens_per_sec = match (eval_count, eval_ms) {
        (Some(count), Some(ms)) if ms > 0.0 => Some(count as f64 / (ms / 1000.0)),
        _ => None,
    };
    let summary = format!(
        "Ollama {model} warmed (keep_alive={keep_alive}) · load {} ms · total {} ms · {} tok/s",
        load_ms.map(|v| format!("{v:.1}")).unwrap_or_else(|| "unknown".into()),
        total_ms.map(|v| format!("{v:.1}")).unwrap_or_else(|| "unknown".into()),
        tokens_per_sec.map(|v| format!("{v:.1}")).unwrap_or_else(|| "unknown".into()),
    );
    Ok(OllamaWarmResult {
        endpoint: endpoint.to_string(),
        model: model.to_string(),
        warmed: true,
        load_ms,
        total_ms,
        eval_tokens: eval_count,
        tokens_per_sec,
        summary,
    })
}

/// Send a deterministic `/api/generate` request through the TetraMesh adapter
/// and return Ollama's measured response JSON (duration fields, eval counts).
/// This is an HTTP passthrough; it does not inject into the Ollama process.
pub fn generate_model(
    endpoint: &str,
    model: &str,
    prompt: &str,
    keep_alive: &str,
    options: serde_json::Value,
) -> Result<serde_json::Value, String> {
    generate_model_with_timeouts(
        endpoint,
        model,
        prompt,
        keep_alive,
        options,
        Duration::from_millis(500),
        Duration::from_secs(300),
    )
}

/// Same as [`generate_model`] with explicit connect and per-attempt I/O
/// timeouts. Used by the multi-endpoint router to bound failover attempts.
pub(crate) fn generate_model_with_timeouts(
    endpoint: &str,
    model: &str,
    prompt: &str,
    keep_alive: &str,
    options: serde_json::Value,
    connect_timeout: Duration,
    io_timeout: Duration,
) -> Result<serde_json::Value, String> {
    let payload = serde_json::json!({
        "model": model,
        "prompt": prompt,
        "stream": false,
        "keep_alive": keep_alive,
        "options": options,
    });
    let body = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
    let (status, response_body) = http_request(
        endpoint,
        "POST",
        "/api/generate",
        Some(&body),
        connect_timeout,
        io_timeout,
    )?;
    if status != 200 {
        return Err(format!(
            "Ollama HTTP {status}: {}",
            response_body.chars().take(200).collect::<String>()
        ));
    }
    serde_json::from_str(&response_body).map_err(|e| format!("invalid Ollama JSON: {e}"))
}

/// Warm the configured local Ollama model if an endpoint is reachable.
/// Controlled by `TETRAMESH_OLLAMA_ENDPOINT`, `TETRAMESH_OLLAMA_MODEL`, and
/// `TETRAMESH_OLLAMA_KEEP_ALIVE`; no system service or model files are touched.
pub fn warm_default_if_available() -> Option<OllamaWarmResult> {
    let endpoint = std::env::var("TETRAMESH_OLLAMA_ENDPOINT")
        .unwrap_or_else(|_| DEFAULT_ENDPOINT.to_string());
    let model = std::env::var("TETRAMESH_OLLAMA_MODEL").unwrap_or_else(|_| DEFAULT_MODEL.to_string());
    let keep_alive = std::env::var("TETRAMESH_OLLAMA_KEEP_ALIVE")
        .unwrap_or_else(|_| DEFAULT_KEEP_ALIVE.to_string());
    if !probe(&endpoint) {
        return None;
    }
    match warm_model(&endpoint, &model, &keep_alive) {
        Ok(result) => Some(result),
        Err(e) => Some(OllamaWarmResult {
            endpoint,
            model,
            warmed: false,
            load_ms: None,
            total_ms: None,
            eval_tokens: None,
            tokens_per_sec: None,
            summary: format!("Ollama warm skipped: {e}"),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn parses_endpoint_variants() {
        assert_eq!(parse_endpoint("http://127.0.0.1:11434/"), ("127.0.0.1".into(), 11434));
        assert_eq!(parse_endpoint("127.0.0.1:11435"), ("127.0.0.1".into(), 11435));
        assert_eq!(parse_endpoint("http://localhost"), ("localhost".into(), 11434));
    }

    #[test]
    fn warm_model_parses_measured_ollama_response() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buf = [0u8; 4096];
            loop {
                let n = stream.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    break;
                }
                request.extend_from_slice(&buf[..n]);
                if let Some(pos) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&request[..pos]);
                    let content_len = head
                        .lines()
                        .find_map(|l| {
                            l.strip_prefix("Content-Length:")
                                .and_then(|v| v.trim().parse::<usize>().ok())
                        })
                        .unwrap_or(0);
                    if request.len() >= pos + 4 + content_len {
                        break;
                    }
                }
            }
            let body = r#"{"response":"OK","load_duration":3300000000,"total_duration":4041700000,"eval_count":4,"eval_duration":248600000}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        });
        let endpoint = format!("http://{addr}");
        let result = warm_model(&endpoint, "gemma2:2b", "30m").unwrap();
        assert!(result.warmed);
        assert!((result.load_ms.unwrap() - 3300.0).abs() < 0.1);
        assert!((result.tokens_per_sec.unwrap() - 16.09).abs() < 0.1);
        assert!(result.summary.contains("gemma2:2b"));
        server.join().unwrap();
    }

    #[test]
    fn generate_model_returns_measured_response() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buf = [0u8; 4096];
            loop {
                let n = stream.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    break;
                }
                request.extend_from_slice(&buf[..n]);
                if let Some(pos) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&request[..pos]);
                    let content_len = head
                        .lines()
                        .find_map(|l| {
                            l.strip_prefix("Content-Length:")
                                .and_then(|v| v.trim().parse::<usize>().ok())
                        })
                        .unwrap_or(0);
                    if request.len() >= pos + 4 + content_len {
                        break;
                    }
                }
            }
            let body = r#"{"response":"1 2 3","total_duration":5000000,"load_duration":1000,"prompt_eval_count":5,"prompt_eval_duration":1000000,"eval_count":48,"eval_duration":4000000}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(resp.as_bytes());
        });
        let result = generate_model(
            &format!("http://{addr}"),
            "gemma2:2b",
            "test",
            "10m",
            serde_json::json!({"num_thread": 4, "num_predict": 48}),
        )
        .unwrap();
        assert_eq!(result.get("eval_count").and_then(|v| v.as_u64()), Some(48));
        assert!(result.get("eval_duration").is_some());
        server.join().unwrap();
    }

    #[test]
    fn chunked_decoder_handles_basic_chunks() {
        assert_eq!(decode_chunked("4\r\nWiki\r\n5\r\npedia\r\n0\r\n\r\n"), "Wikipedia");
    }
}
