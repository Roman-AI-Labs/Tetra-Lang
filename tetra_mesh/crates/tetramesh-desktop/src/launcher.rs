//! TetraMesh local desktop launcher and PhaseLink dashboard server.
//!
//! This binary provides a working desktop entry point on hosts where the
//! optional Tauri/WebKit toolchain is unavailable. It binds **127.0.0.1 only**,
//! serves an embedded PhaseLink dashboard, and exposes the same pure-Rust
//! backend commands as the Tauri shell (`initialize_tetramesh`, `submit_job`,
//! `get_dashboard_state`, pairing, connect, revoke, cancel).
//!
//! Security posture:
//! - loopback bind only (`127.0.0.1`), never `0.0.0.0`
//! - every request must present a random per-launch token (`?token=` or
//!   `X-Tetramesh-Token`), compared in constant time
//! - request size is bounded; no external network resources are loaded by the
//!   embedded UI
//! - TetraKernel is loaded through the existing optional dynamic loader and
//!   honours `TK_DISABLE` / `TK_ENABLE` from the environment (the launcher
//!   wrapper sources `~/.local/etc/tetrakernel/env.conf` when present).

use std::collections::HashMap;
use std::io::Write as _;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use tetramesh::{start_worker_server, AndroidConfig, AndroidWorkerApp, WorkerServer};
use tetramesh_transport::PairingPayload;

use tetramesh_desktop::tauri_commands::{
    boost_both_impl, connect_worker_impl, get_dashboard_state_impl, get_pairing_bundle_impl,
    initialize_tetramesh_impl, pair_device_impl, revoke_device_impl, set_sharing_enabled_impl,
    submit_job_impl, DesktopState, TetraMeshConfig,
};

const DEFAULT_PORT: u16 = 38421;
const LAN_HTTP_PORT: u16 = 15557;
const LAN_WORKER_PORT: u16 = 15558;
const LAN_DISCOVERY_PORT: u16 = 15560;
const MAX_HEADER_BYTES: usize = 64 * 1024;
const MAX_BODY_BYTES: usize = 64 * 1024 * 1024;

struct LanPeer {
    worker_app: Arc<AndroidWorkerApp>,
    worker_port: u16,
    worker_addr: SocketAddr,
    http_port: u16,
    lan_ip: Option<IpAddr>,
    /// Every global IPv4 address on this PC (LAN + Tailscale/VPN), advertised
    /// so a phone that cannot reach one interface can try another.
    alt_ips: Vec<IpAddr>,
    pairing_window_until: AtomicU64,
    /// Count of phone-initiated warmup tasks received over the USB tunnel.
    peer_boost_count: AtomicU64,
}

impl LanPeer {
    fn arm_pairing(&self, seconds: u64) {
        let until = now_unix() + seconds;
        self.pairing_window_until.store(until, Ordering::SeqCst);
    }

    fn pairing_armed(&self) -> bool {
        self.pairing_window_until.load(Ordering::SeqCst) > now_unix()
    }

    fn pairing_armed_secs(&self) -> u64 {
        self.pairing_window_until
            .load(Ordering::SeqCst)
            .saturating_sub(now_unix())
    }

    async fn public_payload(&self) -> Result<serde_json::Value, String> {
        self.public_payload_for(self.lan_ip).await
    }

    /// Build the pairing payload advertising the local address the client
    /// actually reached us on (LAN or Tailscale), so the phone connects back to
    /// the reachable interface on multi-homed PCs.
    async fn public_payload_for(&self, advertised_ip: Option<IpAddr>) -> Result<serde_json::Value, String> {
        let ip = advertised_ip.unwrap_or(self.worker_addr.ip());
        let worker_addr = SocketAddr::new(ip, self.worker_port);
        let payload = self
            .worker_app
            .pairing_payload(Some(worker_addr))
            .await;
        let key = payload.to_pairing_key().map_err(|e| e.to_string())?;
        let qr = payload.to_qr_string().map_err(|e| e.to_string())?;
        Ok(serde_json::json!({
            "status": "ok",
            "service": "tetramesh",
            "device_id": payload.device_id.0,
            "device_name": payload.device_name,
            "fingerprint": payload.fingerprint,
            "key": key,
            "qr": qr,
            "worker_address": worker_addr.to_string(),
            "worker_port": self.worker_port,
            "http_port": self.http_port,
            "lan_ip": ip.to_string(),
            "alt_ips": self.alt_ips.iter().map(|a| a.to_string()).collect::<Vec<_>>(),
            "pairing_armed": self.pairing_armed(),
            "pairing_armed_seconds": self.pairing_armed_secs(),
        }))
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn detect_lan_ip() -> Option<IpAddr> {
    // Connecting a UDP socket sends no packets; it only asks the kernel which
    // local interface would route toward the LAN/default route.
    for target in ["192.168.1.1:80", "10.0.0.1:80", "8.8.8.8:80"] {
        if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
            if sock.connect(target).is_ok() {
                if let Ok(local) = sock.local_addr() {
                    let ip = local.ip();
                    if !ip.is_loopback() && !ip.is_unspecified() {
                        return Some(ip);
                    }
                }
            }
        }
    }
    None
}

fn detect_all_ipv4() -> Vec<IpAddr> {
    let mut out = Vec::new();
    if let Ok(output) = Command::new("ip")
        .args(["-4", "-o", "addr", "show", "scope", "global"])
        .output()
    {
        if output.status.success() {
            for line in String::from_utf8_lossy(&output.stdout).lines() {
                let mut parts = line.split_whitespace();
                while let Some(part) = parts.next() {
                    if part == "inet" {
                        if let Some(cidr) = parts.next() {
                            if let Ok(ip) = cidr.split('/').next().unwrap_or("").parse::<IpAddr>() {
                                if !ip.is_loopback() && !out.contains(&ip) {
                                    out.push(ip);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    if let Some(lan) = detect_lan_ip() {
        if !out.contains(&lan) {
            out.insert(0, lan);
        }
    }
    out
}

#[derive(Debug, Clone)]
struct Cli {
    port: u16,
    port_explicit: bool,
    no_browser: bool,
    print_kernel: bool,
    device_id: Option<String>,
    device_name: Option<String>,
}

fn parse_args() -> Cli {
    let mut cli = Cli {
        port: DEFAULT_PORT,
        port_explicit: false,
        no_browser: false,
        print_kernel: false,
        device_id: None,
        device_name: None,
    };
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--port" => {
                if let Some(v) = args.get(i + 1).and_then(|s| s.parse::<u16>().ok()) {
                    cli.port = v;
                    cli.port_explicit = true;
                    i += 1;
                }
            }
            "--no-browser" => cli.no_browser = true,
            "--print-kernel" | "--kernel-status" => cli.print_kernel = true,
            "--device-id" => {
                cli.device_id = args.get(i + 1).cloned();
                i += 1;
            }
            "--device-name" => {
                cli.device_name = args.get(i + 1).cloned();
                i += 1;
            }
            "--help" | "-h" => {
                println!(
                    "TetraMesh launcher\n\n\
                     Usage: tetramesh-launcher [OPTIONS]\n\n\
                     Options:\n  \
                       --port <PORT>         Bind localhost port (default {DEFAULT_PORT}, falls back to ephemeral)\n  \
                       --no-browser          Do not open the system browser\n  \
                       --print-kernel        Print TetraKernel integration status and exit\n  \
                       --device-id <ID>      Stable desktop device id\n  \
                       --device-name <NAME>  Display name advertised to peers\n  \
                       -h, --help            Show this help"
                );
                std::process::exit(0);
            }
            _ => {}
        }
        i += 1;
    }
    cli
}

fn default_state_path() -> String {
    if let Ok(p) = std::env::var("TETRAMESH_STATE_PATH") {
        if !p.trim().is_empty() {
            return p.trim().to_string();
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.trim().is_empty() {
            return format!("{home}/.local/share/tetramesh/desktop_pairings.json");
        }
    }
    "tetramesh_desktop_pairings.json".to_string()
}

fn default_device_id() -> String {
    if let Ok(id) = std::env::var("TETRAMESH_DEVICE_ID") {
        if !id.trim().is_empty() {
            return id.trim().to_string();
        }
    }
    if let Ok(host) = std::fs::read_to_string("/etc/hostname") {
        let host = host.trim();
        if !host.is_empty() {
            return format!("desktop-{host}");
        }
    }
    if let Ok(host) = std::env::var("HOSTNAME") {
        if !host.trim().is_empty() {
            return format!("desktop-{}", host.trim());
        }
    }
    format!("desktop-{}", uuid::Uuid::new_v4().simple())
}

fn print_kernel_status() {
    println!("TetraMesh × TetraKernel integration status");
    println!(
        "  kill-switch active: {}",
        tetramesh_runtime::is_tetrakernel_disabled()
    );
    println!("  search paths:");
    for path in tetramesh_runtime::default_library_paths() {
        println!("    - {}", path.display());
    }
    match tetramesh_runtime::TetraKernel::load_optional() {
        Some(kernel) => {
            let f = kernel.features();
            println!(
                "  loaded: TetraKernel {} from {}",
                kernel.version(),
                kernel.library_path().display()
            );
            println!(
                "  features: arena={} ring={} memo={} batch_ops={} avx2={}",
                f.arena, f.ring, f.memo, f.batch_ops, f.avx2
            );
        }
        None => {
            println!("  loaded: no (software fallback active)");
        }
    }
}

fn open_browser(url: &str) {
    for (program, args) in [
        ("xdg-open", vec![url]),
        ("gio", vec!["open", url]),
    ] {
        if let Ok(status) = Command::new(program)
            .args(args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            let _ = status;
            return;
        }
    }
    println!("Open this URL in your browser:\n{url}");
}

#[derive(Debug)]
struct HttpRequest {
    method: String,
    path: String,
    query: HashMap<String, String>,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

fn parse_query(query: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(percent_decode(k), percent_decode(v));
    }
    map
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
            if let Some(v) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        if bytes[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_request_head(head: &[u8]) -> Result<(String, String, HashMap<String, String>), String> {
    let text = std::str::from_utf8(head).map_err(|_| "request headers are not UTF-8".to_string())?;
    let mut lines = text.split("\r\n");
    let request_line = lines.next().ok_or_else(|| "empty request".to_string())?;
    let mut parts = request_line.split_whitespace();
    let method = parts
        .next()
        .ok_or_else(|| "missing method".to_string())?
        .to_string();
    let target = parts
        .next()
        .ok_or_else(|| "missing request target".to_string())?
        .to_string();
    if !target.starts_with('/') {
        return Err("request target must be absolute path".into());
    }
    let mut headers = HashMap::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    Ok((method, target, headers))
}

async fn read_request(stream: &mut TcpStream) -> Result<HttpRequest, String> {
    let mut buffer = Vec::with_capacity(4096);
    let mut temp = [0u8; 4096];
    let header_end = loop {
        if let Some(pos) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if buffer.len() > MAX_HEADER_BYTES {
            return Err("request headers too large".into());
        }
        let n = tokio::time::timeout(Duration::from_secs(10), stream.read(&mut temp))
            .await
            .map_err(|_| "request read timed out".to_string())?
            .map_err(|e| format!("request read failed: {e}"))?;
        if n == 0 {
            return Err("connection closed before request headers".into());
        }
        buffer.extend_from_slice(&temp[..n]);
    };

    let head = buffer[..header_end].to_vec();
    let (method, target, headers) = parse_request_head(&head)?;
    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p.to_string(), parse_query(q)),
        None => (target, HashMap::new()),
    };
    let content_length = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);
    if content_length > MAX_BODY_BYTES {
        return Err(format!(
            "request body too large ({content_length} > {MAX_BODY_BYTES} bytes)"
        ));
    }
    let mut body = buffer[header_end + 4..].to_vec();
    while body.len() < content_length {
        let n = tokio::time::timeout(Duration::from_secs(20), stream.read(&mut temp))
            .await
            .map_err(|_| "request body read timed out".to_string())?
            .map_err(|e| format!("request body read failed: {e}"))?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&temp[..n]);
        if body.len() > MAX_BODY_BYTES {
            return Err("request body too large".into());
        }
    }
    body.truncate(content_length);
    Ok(HttpRequest {
        method,
        path,
        query,
        headers,
        body,
    })
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn authorized(req: &HttpRequest, expected_token: &str) -> bool {
    let supplied = req
        .query
        .get("token")
        .map(String::as_str)
        .or_else(|| req.headers.get("x-tetramesh-token").map(String::as_str));
    supplied
        .map(|token| constant_time_eq(token.as_bytes(), expected_token.as_bytes()))
        .unwrap_or(false)
}

fn status_reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        500 => "Internal Server Error",
        _ => "OK",
    }
}

async fn write_response(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
) {
    let head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n\
         Referrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
        status,
        status_reason(status),
        content_type,
        body.len()
    );
    let _ = stream.write_all(head.as_bytes()).await;
    let _ = stream.write_all(body).await;
    let _ = stream.flush().await;
}

async fn json_response(stream: &mut TcpStream, status: u16, value: serde_json::Value) {
    let body = serde_json::to_vec(&value).unwrap_or_else(|_| b"{\"error\":\"serialization\"}".to_vec());
    write_response(stream, status, "application/json; charset=utf-8", &body).await;
}

fn json_error(message: impl Into<String>) -> serde_json::Value {
    serde_json::json!({ "error": message.into() })
}

fn desktop_boost_benchmark() -> serde_json::Value {
    tetramesh_desktop::warmup::desktop_boost_benchmark()
}

async fn handle_client(
    mut stream: TcpStream,
    state: DesktopState,
    token: String,
    peer_token: String,
    lan_peer: Option<Arc<LanPeer>>,
) -> Result<(), String> {
    let req = match read_request(&mut stream).await {
        Ok(req) => req,
        Err(e) => {
            write_response(&mut stream, 400, "text/plain; charset=utf-8", e.as_bytes()).await;
            return Ok(());
        }
    };
    // Static vendored helper scripts (no secrets; safe without the launch token).
    if req.method == "GET" && req.path == "/qrcode.js" {
        write_response(
            &mut stream,
            200,
            "application/javascript; charset=utf-8",
            include_str!("qrcode.js").as_bytes(),
        )
        .await;
        return Ok(());
    }
    if req.method == "GET" && req.path == "/jsQR.js" {
        write_response(
            &mut stream,
            200,
            "application/javascript; charset=utf-8",
            include_str!("jsQR.js").as_bytes(),
        )
        .await;
        return Ok(());
    }
    // Public pairing certificate payload (no private key) for ADB reverse
    // pairing over an authorized USB connection.
    if req.method == "GET" && req.path == "/api/pairing_public" {
        match get_pairing_bundle_impl(&state, None).await {
            Ok(mut bundle) => {
                if let Some(obj) = bundle.as_object_mut() {
                    obj.insert(
                        "control_token".to_string(),
                        serde_json::Value::String(peer_token.clone()),
                    );
                    // Advertise the PC helper's reachable LAN/VPN addresses so
                    // the phone can reuse them for Wi-Fi boost after USB pairing.
                    if let Some(lan) = &lan_peer {
                        obj.insert(
                            "peer_ips".to_string(),
                            serde_json::json!(lan
                                .alt_ips
                                .iter()
                                .map(|ip| ip.to_string())
                                .collect::<Vec<_>>()),
                        );
                        obj.insert(
                            "peer_http_port".to_string(),
                            serde_json::json!(lan.http_port),
                        );
                    }
                }
                json_response(&mut stream, 200, bundle).await
            }
            Err(e) => json_response(&mut stream, 500, json_error(e)).await,
        }
        return Ok(());
    }
    // Phone-initiated laptop boost over the ADB reverse tunnel. The control
    // token is scoped to this fixed allowlisted warmup/benchmark action only.
    if req.method == "POST" && req.path == "/api/peer_boost" {
        let supplied = req
            .headers
            .get("x-tetramesh-peer-token")
            .map(String::as_str)
            .unwrap_or("");
        if !constant_time_eq(supplied.as_bytes(), peer_token.as_bytes()) {
            write_response(
                &mut stream,
                403,
                "text/plain; charset=utf-8",
                b"TetraMesh launcher: invalid peer control token.\n",
            )
            .await;
            return Ok(());
        }
        let result = match state.app().await {
            Ok(app) => app.run_desktop_warmup().await,
            Err(_) => tokio::task::spawn_blocking(desktop_boost_benchmark)
                .await
                .unwrap_or_else(|e| serde_json::json!({ "status": "error", "summary": e.to_string() })),
        };
        if result.get("status").and_then(|v| v.as_str()) != Some("error") {
            if let Some(lan) = &lan_peer {
                lan.peer_boost_count.fetch_add(1, Ordering::SeqCst);
            }
        }
        json_response(&mut stream, 200, result).await;
        return Ok(());
    }
    if !authorized(&req, &token) {
        write_response(
            &mut stream,
            403,
            "text/plain; charset=utf-8",
            b"TetraMesh launcher: missing or invalid launch token.\n",
        )
        .await;
        return Ok(());
    }

    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/") => {
            let html = include_str!("launcher_ui.html").as_bytes();
            write_response(&mut stream, 200, "text/html; charset=utf-8", html).await;
        }
        ("GET", "/api/health") => {
            json_response(&mut stream, 200, serde_json::json!({ "ok": true })).await;
        }
        ("GET", "/api/peer_worker") => {
            if let Some(lan) = &lan_peer {
                match lan.public_payload().await {
                    Ok(mut value) => {
                        if let Some(obj) = value.as_object_mut() {
                            obj.insert(
                                "worker_listening".to_string(),
                                serde_json::Value::Bool(true),
                            );
                        }
                        json_response(&mut stream, 200, value).await;
                    }
                    Err(e) => json_response(&mut stream, 500, json_error(e)).await,
                }
            } else {
                json_response(&mut stream, 503, json_error("peer worker unavailable")).await;
            }
        }
        ("POST", "/api/arm_pairing") => {
            if let Some(lan) = &lan_peer {
                lan.arm_pairing(300);
                json_response(
                    &mut stream,
                    200,
                    serde_json::json!({ "armed": true, "seconds": lan.pairing_armed_secs() }),
                )
                .await;
            } else {
                json_response(&mut stream, 503, json_error("peer worker unavailable")).await;
            }
        }
        ("GET", "/api/state") => match get_dashboard_state_impl(&state).await {
            Ok(json) => {
                let mut value: serde_json::Value =
                    serde_json::from_str(&json).unwrap_or_else(|_| serde_json::json!({}));
                if let Some(lan) = &lan_peer {
                    let worker_status = lan.worker_app.status().await;
                    let received = worker_status
                        .jobs_completed
                        .saturating_add(lan.peer_boost_count.load(Ordering::SeqCst));
                    if let Some(simple) = value
                        .get_mut("simple")
                        .and_then(|v| v.as_object_mut())
                    {
                        simple.insert(
                            "tasks_from_phone".to_string(),
                            serde_json::json!(received),
                        );
                    }
                }
                let body = serde_json::to_string(&value)
                    .unwrap_or(json)
                    .into_bytes();
                write_response(&mut stream, 200, "application/json; charset=utf-8", &body).await;
            }
            Err(e) => json_response(&mut stream, 500, json_error(e)).await,
        },
        ("GET", "/api/pairing") => {
            // Prefer the LAN peer payload because it carries the worker
            // endpoint the phone needs to connect back after scanning the QR.
            if let Some(lan) = &lan_peer {
                match lan.public_payload().await {
                    Ok(payload) => json_response(&mut stream, 200, payload).await,
                    Err(e) => json_response(&mut stream, 500, json_error(e)).await,
                }
            } else {
                match get_pairing_bundle_impl(&state, None).await {
                    Ok(bundle) => json_response(&mut stream, 200, bundle).await,
                    Err(e) => json_response(&mut stream, 500, json_error(e)).await,
                }
            }
        }
        ("POST", "/api/boost") => {
            let result = match state.app().await {
                Ok(app) => app.run_desktop_warmup().await,
                Err(_) => tokio::task::spawn_blocking(desktop_boost_benchmark)
                    .await
                    .unwrap_or_else(|e| {
                        serde_json::json!({ "status": "error", "summary": e.to_string() })
                    }),
            };
            json_response(&mut stream, 200, result).await;
        }
        ("POST", "/api/sharing") => {
            let value: serde_json::Value = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => {
                    json_response(&mut stream, 400, json_error(format!("invalid JSON: {e}")))
                        .await;
                    return Ok(());
                }
            };
            let enabled = value.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
            match set_sharing_enabled_impl(&state, enabled).await {
                Ok(body) => {
                    let parsed: serde_json::Value =
                        serde_json::from_str(&body).unwrap_or_else(|_| json_error(body));
                    json_response(&mut stream, 200, parsed).await;
                }
                Err(e) => json_response(&mut stream, 500, json_error(e)).await,
            }
        }
        ("GET", "/api/ollama/endpoints") => {
            let router = state.ollama_router();
            let payload = serde_json::json!({
                "routing": router.strategy().as_str(),
                "endpoints": router.status(),
            });
            json_response(&mut stream, 200, payload).await;
        }
        ("POST", "/api/ollama/probe") => {
            let router = state.ollama_router();
            let routing = router.strategy().as_str();
            let statuses = tokio::task::spawn_blocking(move || router.probe_all())
                .await
                .unwrap_or_default();
            json_response(
                &mut stream,
                200,
                serde_json::json!({ "routing": routing, "endpoints": statuses }),
            )
            .await;
        }
        ("POST", "/api/ollama/generate") => {
            let value: serde_json::Value = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => {
                    json_response(&mut stream, 400, json_error(format!("invalid JSON: {e}")))
                        .await;
                    return Ok(());
                }
            };
            let prompt = value
                .get("prompt")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let model = value
                .get("model")
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .or_else(|| std::env::var("TETRAMESH_OLLAMA_MODEL").ok())
                .unwrap_or_else(|| "gemma2:2b".to_string());
            let keep_alive = value
                .get("keep_alive")
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .or_else(|| std::env::var("TETRAMESH_OLLAMA_KEEP_ALIVE").ok())
                .unwrap_or_else(|| "30m".to_string());
            let options = value
                .get("options")
                .cloned()
                .unwrap_or_else(|| serde_json::json!({}));
            let router = state.ollama_router();
            let request = tetramesh_desktop::ollama_router::GenerateRequest {
                model,
                prompt,
                keep_alive,
                options,
            };
            let result = tokio::task::spawn_blocking(move || router.route_generate(&request))
                .await
                .unwrap_or_else(|e| Err(format!("generate task failed: {e}")));
            match result {
                Ok(routed) => json_response(&mut stream, 200, routed.into_api_value()).await,
                Err(e) => json_response(&mut stream, 502, json_error(e)).await,
            }
        }
        ("POST", "/api/boost_both") => match boost_both_impl(&state).await {
            Ok(body) => {
                let parsed: serde_json::Value =
                    serde_json::from_str(&body).unwrap_or_else(|_| json_error(body));
                json_response(&mut stream, 200, parsed).await;
            }
            Err(e) => json_response(&mut stream, 500, json_error(e)).await,
        },
        ("POST", "/api/reconnect") => match state.app().await {
            Ok(app) => {
                let count = app.reconnect_trusted_peers().await;
                json_response(
                    &mut stream,
                    200,
                    serde_json::json!({ "reconnected": count }),
                )
                .await
            }
            Err(e) => json_response(&mut stream, 500, json_error(e.to_string())).await,
        },
        ("POST", "/api/pair_connect") => {
            let value: serde_json::Value = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => {
                    json_response(&mut stream, 400, json_error(format!("invalid JSON: {e}")))
                        .await;
                    return Ok(());
                }
            };
            let qr = value
                .get("qr")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if qr.is_empty() {
                json_response(&mut stream, 400, json_error("missing qr/key")).await;
                return Ok(());
            }
            let address = value
                .get("address")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let app = match state.app().await {
                Ok(a) => a,
                Err(e) => {
                    json_response(&mut stream, 500, json_error(e.to_string())).await;
                    return Ok(());
                }
            };
            let paired = match app.pair_device(&qr).await {
                Ok(id) => id,
                Err(e) => {
                    json_response(&mut stream, 400, json_error(e.to_string())).await;
                    return Ok(());
                }
            };
            if let Some(lan) = &lan_peer {
                let _ = lan.worker_app.pair_peer_qr(&qr).await;
            }
            let caps_result = if address.is_empty() {
                app.pair_and_connect_worker(&qr).await
            } else {
                match address.parse::<SocketAddr>() {
                    Ok(addr) => app.connect_remote_worker(addr, &paired).await,
                    Err(e) => {
                        json_response(
                            &mut stream,
                            400,
                            json_error(format!("invalid address: {e}")),
                        )
                        .await;
                        return Ok(());
                    }
                }
            };
            match caps_result {
                Ok(caps) => {
                    json_response(
                        &mut stream,
                        200,
                        serde_json::json!({
                            "status": "connected",
                            "device_id": paired.0,
                            "capabilities": serde_json::to_value(&caps).unwrap_or(serde_json::Value::Null),
                        }),
                    )
                    .await
                }
                Err(e) => json_response(&mut stream, 400, json_error(e.to_string())).await,
            }
        }
        ("GET", "/api/usb_devices") => {
            let mut devices = Vec::new();
            if let Ok(output) = std::process::Command::new("adb").arg("devices").output() {
                if output.status.success() {
                    for line in String::from_utf8_lossy(&output.stdout).lines().skip(1) {
                        let line = line.trim();
                        if line.is_empty() || line.starts_with('*') {
                            continue;
                        }
                        let mut parts = line.split_whitespace();
                        if let (Some(serial), Some(state)) = (parts.next(), parts.next()) {
                            devices.push(serde_json::json!({
                                "serial": serial,
                                "state": state,
                            }));
                        }
                    }
                }
            }
            json_response(&mut stream, 200, serde_json::json!({ "devices": devices })).await;
        }
        ("POST", "/api/usb_connect") => {
            let value: serde_json::Value = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => {
                    json_response(&mut stream, 400, json_error(format!("invalid JSON: {e}")))
                        .await;
                    return Ok(());
                }
            };
            let Some(device_id) = value.get("device_id").and_then(|v| v.as_str()) else {
                json_response(&mut stream, 400, json_error("missing device_id")).await;
                return Ok(());
            };
            let serial = value
                .get("serial")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let local_port = value
                .get("local_port")
                .and_then(|v| v.as_u64())
                .unwrap_or(15555) as u16;
            let remote_port = value
                .get("remote_port")
                .and_then(|v| v.as_u64())
                .unwrap_or(15555) as u16;
            let app = match state.app().await {
                Ok(a) => a,
                Err(e) => {
                    json_response(&mut stream, 500, json_error(e.to_string())).await;
                    return Ok(());
                }
            };
            match app
                .connect_remote_worker_usb(
                    local_port,
                    remote_port,
                    std::path::Path::new("adb"),
                    serial.as_deref(),
                    &tetramesh_core::DeviceId(device_id.to_string()),
                )
                .await
            {
                Ok(caps) => {
                    json_response(
                        &mut stream,
                        200,
                        serde_json::json!({
                            "status": "connected",
                            "capabilities": serde_json::to_value(&caps).unwrap_or(serde_json::Value::Null),
                        }),
                    )
                    .await
                }
                Err(e) => json_response(&mut stream, 400, json_error(e.to_string())).await,
            }
        }
        ("POST", "/api/submit") => {
            let body = String::from_utf8_lossy(&req.body).to_string();
            match submit_job_impl(&state, &body).await {
                Ok(job_id) => {
                    json_response(&mut stream, 200, serde_json::json!({ "job_id": job_id })).await
                }
                Err(e) => json_response(&mut stream, 400, json_error(e)).await,
            }
        }
        ("POST", "/api/submit_combined") => {
            let body = String::from_utf8_lossy(&req.body).to_string();
            let form: tetramesh_desktop::JobSubmissionForm =
                match serde_json::from_str(&body) {
                    Ok(form) => form,
                    Err(e) => {
                        json_response(&mut stream, 400, json_error(format!("invalid job form: {e}")))
                            .await;
                        return Ok(());
                    }
                };
            match state.app().await {
                Ok(app) => match app.submit_combined_job(form).await {
                    Ok(job_id) => json_response(
                        &mut stream,
                        200,
                        serde_json::json!({ "job_id": job_id }),
                    )
                    .await,
                    Err(e) => json_response(&mut stream, 400, json_error(e.to_string())).await,
                },
                Err(e) => json_response(&mut stream, 500, json_error(e.to_string())).await,
            }
        }
        ("GET", "/api/benchmark") => match state.app().await {
            Ok(app) => {
                let report = app.dashboard_state().await.benchmark;
                json_response(
                    &mut stream,
                    200,
                    serde_json::to_value(report).unwrap_or(serde_json::Value::Null),
                )
                .await
            }
            Err(e) => json_response(&mut stream, 500, json_error(e.to_string())).await,
        },
        ("POST", "/api/benchmark") => {
            let value: serde_json::Value = if req.body.is_empty() {
                serde_json::json!({})
            } else {
                match serde_json::from_slice(&req.body) {
                    Ok(v) => v,
                    Err(e) => {
                        json_response(&mut stream, 400, json_error(format!("invalid JSON: {e}")))
                            .await;
                        return Ok(());
                    }
                }
            };
            let matrix_size = value
                .get("matrix_size")
                .and_then(|v| v.as_u64())
                .unwrap_or(512)
                .clamp(2, 1024) as u32;
            let runs = value
                .get("runs")
                .and_then(|v| v.as_u64())
                .unwrap_or(3)
                .clamp(1, 20) as usize;
            match state.app().await {
                Ok(app) => match app.run_benchmark(matrix_size, runs).await {
                    Ok(report) => json_response(
                        &mut stream,
                        200,
                        serde_json::to_value(report).unwrap_or(serde_json::Value::Null),
                    )
                    .await,
                    Err(e) => json_response(&mut stream, 400, json_error(e.to_string())).await,
                },
                Err(e) => json_response(&mut stream, 500, json_error(e.to_string())).await,
            }
        }
        ("POST", "/api/cancel") => {
            let value: serde_json::Value = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => {
                    json_response(&mut stream, 400, json_error(format!("invalid JSON: {e}")))
                        .await;
                    return Ok(());
                }
            };
            let Some(job_id) = value.get("job_id").and_then(|v| v.as_str()) else {
                json_response(&mut stream, 400, json_error("missing job_id")).await;
                return Ok(());
            };
            match state.app().await {
                Ok(app) => match app.cancel_job(job_id).await {
                    Ok(cancelled) => json_response(
                        &mut stream,
                        200,
                        serde_json::json!({ "cancelled": cancelled }),
                    )
                    .await,
                    Err(e) => json_response(&mut stream, 500, json_error(e.to_string())).await,
                },
                Err(e) => json_response(&mut stream, 500, json_error(e.to_string())).await,
            }
        }
        ("POST", "/api/pair") => {
            let value: serde_json::Value = serde_json::from_slice(&req.body).unwrap_or_else(|_| {
                serde_json::json!({ "qr": String::from_utf8_lossy(&req.body).to_string() })
            });
            let Some(qr) = value.get("qr").and_then(|v| v.as_str()) else {
                json_response(&mut stream, 400, json_error("missing qr")).await;
                return Ok(());
            };
            match pair_device_impl(&state, qr).await {
                Ok(device_id) => json_response(
                    &mut stream,
                    200,
                    serde_json::json!({ "device_id": device_id }),
                )
                .await,
                Err(e) => json_response(&mut stream, 400, json_error(e)).await,
            }
        }
        ("POST", "/api/connect") => {
            let value: serde_json::Value = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => {
                    json_response(&mut stream, 400, json_error(format!("invalid JSON: {e}")))
                        .await;
                    return Ok(());
                }
            };
            let address = value.get("address").and_then(|v| v.as_str()).unwrap_or("");
            let device_id = value.get("device_id").and_then(|v| v.as_str()).unwrap_or("");
            match connect_worker_impl(&state, address, device_id).await {
                Ok(caps) => json_response(
                    &mut stream,
                    200,
                    serde_json::json!({ "capabilities": caps }),
                )
                .await,
                Err(e) => json_response(&mut stream, 400, json_error(e)).await,
            }
        }
        ("POST", "/api/revoke") => {
            let value: serde_json::Value = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => {
                    json_response(&mut stream, 400, json_error(format!("invalid JSON: {e}")))
                        .await;
                    return Ok(());
                }
            };
            let Some(device_id) = value.get("device_id").and_then(|v| v.as_str()) else {
                json_response(&mut stream, 400, json_error("missing device_id")).await;
                return Ok(());
            };
            match revoke_device_impl(&state, device_id).await {
                Ok(revoked) => json_response(
                    &mut stream,
                    200,
                    serde_json::json!({ "revoked": revoked }),
                )
                .await,
                Err(e) => json_response(&mut stream, 400, json_error(e)).await,
            }
        }
        ("POST", "/api/rename_device") => {
            let value: serde_json::Value = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => {
                    json_response(&mut stream, 400, json_error(format!("invalid JSON: {e}")))
                        .await;
                    return Ok(());
                }
            };
            let Some(device_id) = value.get("device_id").and_then(|v| v.as_str()) else {
                json_response(&mut stream, 400, json_error("missing device_id")).await;
                return Ok(());
            };
            let new_name = value.get("new_name").and_then(|v| v.as_str()).unwrap_or("");
            match state.app().await {
                Ok(app) => match app
                    .rename_paired_device(
                        &tetramesh_core::DeviceId(device_id.to_string()),
                        new_name,
                    )
                    .await
                {
                    Ok(renamed) => json_response(
                        &mut stream,
                        200,
                        serde_json::json!({ "renamed": renamed }),
                    )
                    .await,
                    Err(e) => json_response(&mut stream, 400, json_error(e.to_string())).await,
                },
                Err(e) => json_response(&mut stream, 500, json_error(e.to_string())).await,
            }
        }
        ("GET", "/favicon.ico") => {
            write_response(&mut stream, 404, "text/plain; charset=utf-8", b"not found").await;
        }
        _ => {
            json_response(&mut stream, 404, json_error("not found")).await;
        }
    }
    Ok(())
}

/// LAN-facing HTTP server used only for Wi-Fi pairing. The dashboard UI stays
/// loopback-only; this listener exposes the public pairing payload and accepts
/// a phone pairing key while the pairing window is open (or for a device id
/// that is already trusted).
async fn handle_lan_client(
    mut stream: TcpStream,
    peer: Arc<LanPeer>,
    state: DesktopState,
) -> Result<(), String> {
    let local_ip = stream.local_addr().ok().map(|a| a.ip());
    let req = match read_request(&mut stream).await {
        Ok(req) => req,
        Err(e) => {
            write_response(&mut stream, 400, "text/plain; charset=utf-8", e.as_bytes()).await;
            return Ok(());
        }
    };
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/api/health") => {
            json_response(
                &mut stream,
                200,
                serde_json::json!({ "ok": true, "service": "tetramesh", "role": "peer-helper" }),
            )
            .await;
        }
        ("GET", "/api/pairing_public") => match peer.public_payload_for(local_ip).await {
            Ok(value) => json_response(&mut stream, 200, value).await,
            Err(e) => json_response(&mut stream, 500, json_error(e)).await,
        },
        ("POST", "/api/pair_phone") => {
            let value: serde_json::Value = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => {
                    json_response(&mut stream, 400, json_error(format!("invalid JSON: {e}"))).await;
                    return Ok(());
                }
            };
            let key = value
                .get("key")
                .or_else(|| value.get("qr"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if key.is_empty() {
                json_response(&mut stream, 400, json_error("missing phone pairing key")).await;
                return Ok(());
            }
            let payload = match PairingPayload::from_qr_string(&key) {
                Ok(p) => p,
                Err(e) => {
                    json_response(&mut stream, 400, json_error(format!("invalid pairing key: {e}")))
                        .await;
                    return Ok(());
                }
            };
            let phone_id = payload.device_id.clone();
            let Ok(app) = state.app().await else {
                json_response(&mut stream, 500, json_error("desktop backend unavailable")).await;
                return Ok(());
            };
            let known = app
                .trusted_paired_device_ids()
                .await
                .iter()
                .any(|id| id == &phone_id);
            if !known && !peer.pairing_armed() {
                json_response(
                    &mut stream,
                    403,
                    json_error("pairing window is closed; press Pair Phone on the PC helper"),
                )
                .await;
                return Ok(());
            }
            if let Err(e) = app.pair_device(&key).await {
                json_response(&mut stream, 400, json_error(format!("pairing failed: {e}"))).await;
                return Ok(());
            }
            if let Err(e) = peer.worker_app.pair_peer_qr(&key).await {
                json_response(
                    &mut stream,
                    400,
                    json_error(format!("worker trust update failed: {e}")),
                )
                .await;
                return Ok(());
            }
            let connected = app.is_worker_connected(&phone_id).await;
            let mut connect_scheduled = false;
            if !connected {
                if let Ok(Some(addr)) = payload.socket_addr() {
                    // Connect back asynchronously so the phone's pairing HTTP
                    // request returns immediately instead of timing out while
                    // the PC performs the mutual-TLS/TMP handshake.
                    let app_connect = app.clone();
                    let connect_id = phone_id.clone();
                    tokio::spawn(async move {
                        let _ = tokio::time::timeout(
                            Duration::from_secs(8),
                            app_connect.connect_remote_worker(addr, &connect_id),
                        )
                        .await;
                    });
                    connect_scheduled = true;
                }
            }
            json_response(
                &mut stream,
                200,
                serde_json::json!({
                    "status": "paired",
                    "device_id": payload.device_id.0,
                    "device_name": payload.device_name,
                    "connected": connected,
                    "connect_scheduled": connect_scheduled,
                    "worker_address": peer.worker_addr.to_string(),
                }),
            )
            .await;
        }
        _ => {
            json_response(&mut stream, 404, json_error("not found")).await;
        }
    }
    Ok(())
}

async fn run_lan_http(peer: Arc<LanPeer>, state: DesktopState) {
    loop {
        match TcpListener::bind(("0.0.0.0", peer.http_port)).await {
            Ok(listener) => {
                loop {
                    match listener.accept().await {
                        Ok((stream, _)) => {
                            let peer = peer.clone();
                            let state = state.clone();
                            tokio::spawn(async move {
                                let _ = handle_lan_client(stream, peer, state).await;
                            });
                        }
                        Err(_) => tokio::time::sleep(Duration::from_millis(25)).await,
                    }
                }
            }
            Err(e) => {
                eprintln!(
                    "Wi-Fi pairing listener unavailable on 0.0.0.0:{} ({e}); retrying",
                    peer.http_port
                );
                tokio::time::sleep(Duration::from_secs(3)).await;
            }
        }
    }
}

async fn run_discovery(peer: Arc<LanPeer>) {
    let bind = SocketAddr::from(([0, 0, 0, 0], LAN_DISCOVERY_PORT));
    loop {
        match tokio::net::UdpSocket::bind(bind).await {
            Ok(sock) => {
                let mut buf = [0u8; 256];
                loop {
                    match sock.recv_from(&mut buf).await {
                        Ok((n, from)) => {
                            let text = String::from_utf8_lossy(&buf[..n]);
                            if !text.trim().starts_with("TETRAMESH_DISCOVER") {
                                continue;
                            }
                            let payload = peer.worker_app.pairing_payload(Some(peer.worker_addr)).await;
                            let reply = serde_json::json!({
                                "service": "tetramesh",
                                "role": "pc-helper",
                                "device_id": payload.device_id.0,
                                "device_name": payload.device_name,
                                "http_port": peer.http_port,
                                "worker_port": peer.worker_port,
                                "lan_ip": peer.lan_ip.map(|ip| ip.to_string()),
                                "ips": peer.alt_ips.iter().map(|ip| ip.to_string()).collect::<Vec<_>>(),
                            });
                            let bytes = serde_json::to_vec(&reply).unwrap_or_default();
                            let _ = sock.send_to(&bytes, from).await;
                        }
                        Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
                    }
                }
            }
            Err(e) => {
                eprintln!("Wi-Fi discovery listener unavailable on UDP {LAN_DISCOVERY_PORT} ({e}); retrying");
                tokio::time::sleep(Duration::from_secs(3)).await;
            }
        }
    }
}

#[tokio::main]
async fn main() {
    let cli = parse_args();
    if cli.print_kernel {
        print_kernel_status();
        return;
    }

    let device_id = cli.device_id.clone().unwrap_or_else(default_device_id);
    let device_name = cli
        .device_name
        .clone()
        .unwrap_or_else(|| "TetraMesh Desktop".to_string());
    let state = DesktopState::new();
    let state_path = PathBuf::from(default_state_path());
    let state_dir = state_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let _ = std::fs::create_dir_all(&state_dir);
    let config = TetraMeshConfig {
        device_id: device_id.clone(),
        device_name: Some(device_name.clone()),
        state_path: Some(state_path.to_string_lossy().to_string()),
    };
    let config_json = match serde_json::to_string(&config) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("failed to serialize configuration: {e}");
            std::process::exit(1);
        }
    };
    if let Err(e) = initialize_tetramesh_impl(&state, &config_json).await {
        eprintln!("failed to initialize TetraMesh backend: {e}");
        std::process::exit(1);
    }

    // PC-side TMP worker: same persistent identity + state directory as the
    // desktop coordinator, so one PC pairing key trusts both directions.
    let worker_app = AndroidWorkerApp::new();
    let worker_config = AndroidConfig {
        device_id: device_id.clone(),
        device_name: Some(device_name.clone()),
        shizuku_advanced_consent: false,
        api_level: 0,
        state_dir: Some(state_dir.to_string_lossy().to_string()),
        platform: Some("linux".to_string()),
        platform_version: Some(format!(
            "{} {}",
            std::env::consts::OS,
            std::env::consts::ARCH
        )),
    };
    if let Err(e) = worker_app.initialize(worker_config).await {
        eprintln!("failed to initialize PC peer worker: {e}");
        std::process::exit(1);
    }
    let worker_addr_bind = SocketAddr::from(([0, 0, 0, 0], LAN_WORKER_PORT));
    let _worker_server: WorkerServer = match start_worker_server(worker_app.clone(), worker_addr_bind).await {
        Ok(server) => server,
        Err(first_err) => match start_worker_server(
            worker_app.clone(),
            SocketAddr::from(([0, 0, 0, 0], 0)),
        )
        .await
        {
            Ok(server) => server,
            Err(e) => {
                eprintln!("failed to start PC peer worker ({first_err}; fallback: {e})");
                std::process::exit(1);
            }
        },
    };
    let worker_port = _worker_server.local_addr().port();
    let all_ips = detect_all_ipv4();
    let lan_ip = detect_lan_ip().or_else(|| all_ips.first().copied());
    let advertised_ip = lan_ip.unwrap_or(IpAddr::from([127, 0, 0, 1]));
    let peer = Arc::new(LanPeer {
        worker_app: worker_app.clone(),
        worker_port,
        worker_addr: SocketAddr::new(advertised_ip, worker_port),
        http_port: LAN_HTTP_PORT,
        lan_ip,
        alt_ips: all_ips,
        pairing_window_until: AtomicU64::new(now_unix() + 300),
        peer_boost_count: AtomicU64::new(0),
    });

    let bind_addr = SocketAddr::from(([127, 0, 0, 1], cli.port));
    let listener = match TcpListener::bind(bind_addr).await {
        Ok(l) => l,
        Err(_) if !cli.port_explicit => {
            // Default port busy: fall back to an ephemeral loopback port.
            match TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0))).await {
                Ok(l) => l,
                Err(e) => {
                    eprintln!("failed to bind localhost listener: {e}");
                    std::process::exit(1);
                }
            }
        }
        Err(e) => {
            eprintln!("failed to bind {bind_addr}: {e}");
            std::process::exit(1);
        }
    };
    let addr = match listener.local_addr() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("failed to determine listener address: {e}");
            std::process::exit(1);
        }
    };
    let token = uuid::Uuid::new_v4().simple().to_string();
    let peer_token = uuid::Uuid::new_v4().simple().to_string();
    let url = format!("http://{addr}/?token={token}");

    println!("TetraMesh × TetraKernel — Dashboard");
    println!("  device: {device_name} ({device_id})");
    println!("  local dashboard: {url}");
    println!("  security: dashboard loopback-only, per-launch token required");
    println!(
        "  Wi-Fi sharing: PC worker {} · pairing HTTP :{} · discovery UDP :{} (pairing open 5 min)",
        peer.worker_addr, peer.http_port, LAN_DISCOVERY_PORT
    );
    if let Some(kernel) = tetramesh_runtime::TetraKernel::load_optional() {
        println!(
            "  TetraKernel: {} ({})",
            kernel.version(),
            kernel.library_path().display()
        );
    } else if tetramesh_runtime::is_tetrakernel_disabled() {
        println!("  TetraKernel: disabled by kill-switch (software fallback)");
    } else {
        println!("  TetraKernel: not loaded (software fallback)");
    }
    println!("  press Ctrl+C to stop");
    let _ = std::io::stdout().flush();

    if !cli.no_browser {
        open_browser(&url);
    }

    // Wi-Fi pairing + discovery listeners (LAN-facing, pairing-gated).
    {
        let lan_peer = peer.clone();
        let lan_state = state.clone();
        tokio::spawn(async move { run_lan_http(lan_peer, lan_state).await });
    }
    {
        let discovery_peer = peer.clone();
        tokio::spawn(async move { run_discovery(discovery_peer).await });
    }

    // Automatic USB pairing/connection + trusted-peer reconnect + periodic
    // two-way boost: when an authorized ADB device is attached, bridge both
    // loopback pairing endpoints and connect the worker without manual steps.
    // Trusted peers with known endpoints are retried while sharing is enabled.
    let auto_state = state.clone();
    let auto_peer = peer.clone();
    let launcher_port = addr.port();
    tokio::spawn(async move {
        let mut tick: u64 = 0;
        let mut last_workers: u32 = 0;
        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;
            tick += 1;
            let _ = usb_auto_tick(&auto_state, launcher_port, Some(auto_peer.worker_app.clone())).await;
            if let Ok(app) = auto_state.app().await {
                if tick.is_multiple_of(5) {
                    let _ = app.reconnect_trusted_peers().await;
                }
                // Bounded remote telemetry update on the same 2s cadence
                // (skipped automatically while sharing is paused or a worker
                // channel is busy with a job).
                let _ = app.poll_remote_telemetry().await;
                // Automatic two-way boost: run immediately when a phone first
                // connects (USB or Wi-Fi), then every 30s while sharing is on.
                let workers_connected = app.dashboard_state().await.session.workers_connected;
                let new_worker = workers_connected > last_workers;
                if app.is_sharing_enabled().await
                    && workers_connected > 0
                    && (new_worker || tick.is_multiple_of(15))
                {
                    let _ = tokio::time::timeout(Duration::from_secs(20), app.boost_both()).await;
                }
                last_workers = workers_connected;
            }
        }
    });

    loop {
        match listener.accept().await {
            Ok((stream, _peer)) => {
                let state = state.clone();
                let token = token.clone();
                let peer_token = peer_token.clone();
                let lan_peer = Some(peer.clone());
                tokio::spawn(async move {
                    let _ = handle_client(stream, state, token, peer_token, lan_peer).await;
                });
            }
            Err(e) => {
                eprintln!("accept error: {e}");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    }
}

fn adb_devices() -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Ok(output) = std::process::Command::new("adb").arg("devices").output() {
        if output.status.success() {
            for line in String::from_utf8_lossy(&output.stdout).lines().skip(1) {
                let line = line.trim();
                if line.is_empty() || line.starts_with('*') {
                    continue;
                }
                let mut parts = line.split_whitespace();
                if let (Some(serial), Some(state)) = (parts.next(), parts.next()) {
                    out.push((serial.to_string(), state.to_string()));
                }
            }
        }
    }
    out
}

fn http_get_loopback(port: u16, path: &str, timeout_ms: u64) -> Option<String> {
    use std::io::{Read, Write};
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let timeout = Duration::from_millis(timeout_ms);
    let mut stream = std::net::TcpStream::connect_timeout(&addr, timeout).ok()?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let request = format!("GET {path} HTTP/1.0\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).ok()?;
    let mut response = String::new();
    stream.read_to_string(&mut response).ok()?;
    let (head, body) = response.split_once("\r\n\r\n")?;
    if !head.starts_with("HTTP/1.1 200") && !head.starts_with("HTTP/1.0 200") {
        return None;
    }
    Some(body.to_string())
}

async fn usb_auto_tick(
    state: &DesktopState,
    launcher_port: u16,
    peer_worker: Option<Arc<AndroidWorkerApp>>,
) {
    let devices = tokio::task::spawn_blocking(adb_devices)
        .await
        .unwrap_or_default();
    if devices.is_empty() {
        return;
    }
    let Ok(app) = state.app().await else {
        return;
    };
    if !app.is_sharing_enabled().await {
        return;
    }
    for (serial, device_state) in devices {
        if device_state != "device" {
            continue;
        }
        let serial_for_cmd = serial.clone();
        let _ = tokio::task::spawn_blocking(move || {
            let adb = |args: &[&str]| {
                std::process::Command::new("adb")
                    .arg("-s")
                    .arg(&serial_for_cmd)
                    .args(args)
                    .output()
            };
            // Launch the app if it is not already running so its listener and
            // pairing HTTP endpoint come up automatically on plug-in.
            let running = adb(&["shell", "pidof", "com.romainlabs.tetramesh"])
                .map(|o| o.status.success() && !String::from_utf8_lossy(&o.stdout).trim().is_empty())
                .unwrap_or(false);
            if !running {
                let _ = adb(&[
                    "shell",
                    "am",
                    "start",
                    "-n",
                    "com.romainlabs.tetramesh/.MainActivity",
                ]);
            }
            // Bridge device loopback -> host launcher (phone fetches desktop QR)
            // and host loopback -> device (desktop fetches phone QR + TMP worker).
            let _ = adb(&[
                "reverse",
                "tcp:15557",
                &format!("tcp:{launcher_port}"),
            ]);
            let _ = adb(&["forward", "tcp:15556", "tcp:15556"]);
            let _ = adb(&["forward", "tcp:15555", "tcp:15555"]);
        })
        .await;

        // Fetch the phone's pairing payload through the ADB forward and pin it.
        let pairing_body = tokio::task::spawn_blocking(|| {
            http_get_loopback(15556, "/pairing", 900)
        })
        .await
        .ok()
        .flatten();
        let Some(body) = pairing_body else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&body) else {
            continue;
        };
        let qr = value.get("qr").and_then(|v| v.as_str()).unwrap_or("");
        let device_id = value.get("device_id").and_then(|v| v.as_str()).unwrap_or("");
        if qr.is_empty() || device_id.is_empty() {
            continue;
        }
        let _ = app.pair_device(qr).await;
        if let Some(worker) = &peer_worker {
            let _ = worker.pair_peer_qr(qr).await;
        }
        let worker_id = tetramesh_core::DeviceId(device_id.to_string());
        if !app.is_worker_connected(&worker_id).await {
            // USB ADB-forward path: marks the transport as USB and re-asserts
            // `adb forward tcp:15555 tcp:15555` before the mutual-TLS TMP
            // handshake. Bounded by a timeout so a stalled peer cannot block
            // the auto-connect loop.
            let connect = app.connect_remote_worker_usb(
                15555,
                15555,
                std::path::Path::new("adb"),
                Some(&serial),
                &worker_id,
            );
            let _ = tokio::time::timeout(Duration::from_secs(8), connect).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_parsing_decodes_percent_and_plus() {
        let q = parse_query("token=abc%2F123&name=hello+world");
        assert_eq!(q.get("token").map(String::as_str), Some("abc/123"));
        assert_eq!(q.get("name").map(String::as_str), Some("hello world"));
    }

    #[test]
    fn token_comparison_is_exact() {
        assert!(constant_time_eq(b"abc123", b"abc123"));
        assert!(!constant_time_eq(b"abc123", b"abc124"));
        assert!(!constant_time_eq(b"abc", b"abcd"));
    }

    #[test]
    fn request_head_parsing() {
        let head = b"GET /api/state?token=xyz HTTP/1.1\r\nHost: localhost\r\nX-Tetramesh-Token: abc";
        let (method, target, headers) = parse_request_head(head).unwrap();
        assert_eq!(method, "GET");
        assert!(target.starts_with("/api/state"));
        assert_eq!(
            headers.get("x-tetramesh-token").map(String::as_str),
            Some("abc")
        );
    }
}
