//! Host-side Wi-Fi peer test client.
//!
//! Runs the same `AndroidWorkerApp` code the APK uses as both a TMP worker and
//! a coordinator. It discovers/pairs with a running PC helper over LAN HTTP,
//! submits a job phone -> PC, then keeps its worker listener up so the PC can
//! dispatch a job PC -> phone.
//!
//! Usage:
//!   cargo run -p tetramesh-android --example peer_client -- \
//!     <pc_http_base> <state_dir> <bind_ip:port> [hold_secs]

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use tetramesh::{boost_peer, start_worker_server, AndroidConfig, AndroidWorkerApp};

fn http(base: &str, method: &str, path: &str, body: Option<&str>) -> Result<String, String> {
    let without_scheme = base.trim_start_matches("http://");
    let (host_port, _) = without_scheme.split_once('/').unwrap_or((without_scheme, ""));
    let mut stream = TcpStream::connect(host_port).map_err(|e| format!("connect {host_port}: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));
    let body = body.unwrap_or("");
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host_port}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("write request: {e}"))?;
    let mut raw = String::new();
    stream
        .read_to_string(&mut raw)
        .map_err(|e| format!("read response: {e}"))?;
    let (head, body) = raw
        .split_once("\r\n\r\n")
        .ok_or_else(|| "malformed HTTP response".to_string())?;
    let status = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    if !(200..300).contains(&status) {
        return Err(format!("HTTP {status}: {body}"));
    }
    Ok(body.to_string())
}

fn local_ip() -> String {
    let sock = std::net::UdpSocket::bind("0.0.0.0:0").expect("udp bind");
    let _ = sock.connect("192.168.1.1:80");
    sock.local_addr()
        .map(|a| a.ip().to_string())
        .unwrap_or_else(|_| "127.0.0.1".to_string())
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 3 {
        eprintln!("usage: peer_client <pc_http_base> <state_dir> <bind_ip:port> [hold_secs]");
        std::process::exit(2);
    }
    let pc_http = args[0].trim_end_matches('/').to_string();
    let state_dir = args[1].clone();
    let bind_addr: SocketAddr = args[2].parse().expect("bind addr");
    let hold_secs: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(70);

    let public = http(&pc_http, "GET", "/api/pairing_public", None).expect("PC pairing_public");
    let pub_json: serde_json::Value = serde_json::from_str(&public).expect("pairing json");
    let pc_key = pub_json["key"].as_str().expect("pc key").to_string();
    let pc_id = pub_json["device_id"].as_str().expect("pc id").to_string();
    let pc_worker = pub_json["worker_address"].as_str().expect("pc worker").to_string();
    println!("PC_DEVICE={pc_id} PC_WORKER={pc_worker}");

    let worker = AndroidWorkerApp::new();
    worker
        .initialize(AndroidConfig {
            device_id: "phone-wifi-test-001".to_string(),
            device_name: Some("SM-S901W Wi-Fi test".to_string()),
            state_dir: Some(state_dir),
            platform: Some("android".to_string()),
            platform_version: Some("Android API 36".to_string()),
            api_level: 36,
            ..Default::default()
        })
        .await
        .expect("init phone worker");
    worker.pair_peer_qr(&pc_key).await.expect("pin PC cert");

    let server = start_worker_server(worker.clone(), bind_addr)
        .await
        .expect("start phone worker listener");
    let listen = server.local_addr();
    let advertise_ip = std::env::var("PHONE_ADVERTISE_IP").unwrap_or_else(|_| local_ip());
    let advertised = SocketAddr::new(advertise_ip.parse().unwrap(), listen.port());
    let phone_payload = worker.pairing_payload(Some(advertised)).await;
    let phone_key = phone_payload.to_pairing_key().expect("phone pairing key");
    let body = serde_json::json!({ "key": phone_key }).to_string();
    let pair_resp = http(&pc_http, "POST", "/api/pair_phone", Some(&body)).expect("pair_phone");
    println!("PAIR_RESPONSE={pair_resp}");

    let pc_result = boost_peer(&worker, &pc_worker, &pc_id)
        .await
        .expect("phone -> PC boost");
    println!(
        "PHONE_TO_PC={}",
        serde_json::to_string(&pc_result).unwrap_or_default()
    );

    // Also verify a non-warmup job (BLAKE3 of a known payload) phone -> PC.
    let input = b"tetramesh-shared-resources-wifi-both-ways".to_vec();
    let hash_result = tetramesh::submit_peer_job(&worker, &pc_worker, &pc_id, "blake3", &input)
        .await
        .expect("phone -> PC blake3");
    let out_bytes = tetramesh::app::base64_decode(&hash_result.output_base64).unwrap_or_default();
    let expected = tetramesh_runtime::blake3_hash(&input);
    println!(
        "PHONE_TO_PC_BLAKE3 verified={} matches_local={} output_bytes={} wall_ms={:.1}",
        hash_result.verified,
        out_bytes == expected,
        out_bytes.len(),
        hash_result.wall_ms
    );

    println!("PHONE_LISTENING={advertised}");
    println!("PHONE_READY");
    // Keep the worker listener alive so the PC coordinator can connect and
    // dispatch PC -> phone jobs; print periodic local job counters.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(hold_secs);
    let mut last_completed = 0u64;
    while tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let status = worker.status().await;
        if status.jobs_completed != last_completed {
            last_completed = status.jobs_completed;
            println!("PC_TO_PHONE_JOBS_COMPLETED={last_completed}");
        }
    }
    let _ = server.shutdown().await;
    println!("DONE");
}
