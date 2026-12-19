/// bench_serialization.rs — Serialization & Payload Encoding Benchmark (Rust)
///
/// Matches C benchmark: binary roundtrip, xor encoding, checksum, combined.

use std::time::Instant;
use std::hint::black_box;

const RECORD_COUNT: usize = 10000;
const PAYLOAD_SIZE: usize = 256;

#[derive(Debug, Clone)]
struct Record {
    id: u64,
    x: f64, y: f64, z: f64, w: f64,
    flags: u32,
    label: [u8; 32],
    payload: [u8; PAYLOAD_SIZE],
}

fn init_record(i: usize) -> Record {
    let mut label = [0u8; 32];
    let label_str = format!("record_{:08}", i);
    let lb = label_str.as_bytes();
    let len = lb.len().min(31);
    label[..len].copy_from_slice(&lb[..len]);

    let mut payload = [0u8; PAYLOAD_SIZE];
    for j in 0..PAYLOAD_SIZE {
        payload[j] = ((i + j * 7) % 256) as u8;
    }

    Record {
        id: (i as u64) * 1000 + 42,
        x: (i as f64 * 0.1).sin(),
        y: (i as f64 * 0.13).cos(),
        z: (i as f64 * 0.07 + 1.0).sin(),
        w: (i as f64 * 0.11 + 2.0).cos(),
        flags: (i % 256) as u32,
        label,
        payload,
    }
}

/// Binary serialization (pack to Vec<u8>)
fn serialize_record(r: &Record) -> Vec<u8> {
    let mut buf = Vec::with_capacity(256 + 32);
    buf.extend_from_slice(&r.id.to_le_bytes());
    buf.extend_from_slice(&r.x.to_le_bytes());
    buf.extend_from_slice(&r.y.to_le_bytes());
    buf.extend_from_slice(&r.z.to_le_bytes());
    buf.extend_from_slice(&r.w.to_le_bytes());
    buf.extend_from_slice(&r.flags.to_le_bytes());
    buf.extend_from_slice(&r.label);
    buf.extend_from_slice(&r.payload);
    buf
}

fn deserialize_record(buf: &[u8]) -> Record {
    let mut off = 0;
    let id = u64::from_le_bytes(buf[off..off+8].try_into().unwrap()); off += 8;
    let x = f64::from_le_bytes(buf[off..off+8].try_into().unwrap()); off += 8;
    let y = f64::from_le_bytes(buf[off..off+8].try_into().unwrap()); off += 8;
    let z = f64::from_le_bytes(buf[off..off+8].try_into().unwrap()); off += 8;
    let w = f64::from_le_bytes(buf[off..off+8].try_into().unwrap()); off += 8;
    let flags = u32::from_le_bytes(buf[off..off+4].try_into().unwrap()); off += 4;
    let mut label = [0u8; 32];
    label.copy_from_slice(&buf[off..off+32]); off += 32;
    let mut payload = [0u8; PAYLOAD_SIZE];
    payload.copy_from_slice(&buf[off..off+PAYLOAD_SIZE]);

    Record { id, x, y, z, w, flags, label, payload }
}

fn xor_encode(data: &mut [u8], key: u8) {
    for byte in data.iter_mut() { *byte ^= key; }
}

fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

struct BenchResult {
    name: &'static str,
    elapsed: std::time::Duration,
    iterations: u64,
}

fn run_bench<F>(name: &'static str, mut f: F, warmup: u64, iters: u64) -> BenchResult
where
    F: FnMut(),
{
    for _ in 0..warmup { f(); }
    let start = Instant::now();
    for _ in 0..iters { f(); }
    let elapsed = start.elapsed();
    BenchResult { name, elapsed, iterations: iters }
}

fn main() {
    let quick = std::env::args().any(|a| a == "--quick");
    let warmup: u64 = if quick { 3 } else { 100 };
    let iters: u64 = if quick { 20 } else { 1000 };

    let records: Vec<Record> = (0..RECORD_COUNT).map(init_record).collect();

    println!("=== Rust Benchmark: Serialization & Payload Encoding ===");
    println!("Records: {}, Payload size: {} bytes, Iterations: {}\n", RECORD_COUNT, PAYLOAD_SIZE, iters);

    let mut results = Vec::new();

    // 1. Binary roundtrip
    results.push(run_bench(
        "binary_roundtrip",
        || {
            let mut check = 0u64;
            let mut buf = Vec::with_capacity(4096);
            for r in &records {
                buf.clear();
                buf.extend_from_slice(&r.id.to_le_bytes());
                buf.extend_from_slice(&r.x.to_le_bytes());
                buf.extend_from_slice(&r.y.to_le_bytes());
                buf.extend_from_slice(&r.z.to_le_bytes());
                buf.extend_from_slice(&r.w.to_le_bytes());
                buf.extend_from_slice(&r.flags.to_le_bytes());
                buf.extend_from_slice(&r.label);
                buf.extend_from_slice(&r.payload);
                // Deserialize
                let r2 = deserialize_record(&buf);
                check += r2.id;
            }
            black_box(check);
        },
        warmup, iters,
    ));

    // 2. XOR payload encoding/decoding
    {
        let mut enc_records: Vec<Record> = records.clone();
        results.push(run_bench(
            "xor_payload_encode",
            || {
                for r in &mut enc_records {
                    xor_encode(&mut r.payload, 0xA5);
                    xor_encode(&mut r.payload, 0xA5);
                }
                black_box(enc_records[0].payload[0]);
            },
            warmup, iters,
        ));
    }

    // 3. Checksum
    results.push(run_bench(
        "adler32_checksum",
        || {
            let mut sum = 0u32;
            for r in &records {
                sum += adler32(&r.payload);
            }
            black_box(sum);
        },
        warmup, iters,
    ));

    // 4. Combined encode+checksum+serialize
    {
        let mut enc_records: Vec<Record> = records.clone();
        results.push(run_bench(
            "combined_encode_checksum_serialize",
            || {
                let mut check = 0u64;
                let mut buf = Vec::with_capacity(4096);
                for r in &mut enc_records {
                    xor_encode(&mut r.payload, 0xA5);
                    let ck = adler32(&r.payload);
                    buf.clear();
                    buf.extend_from_slice(&ck.to_le_bytes());
                    buf.extend_from_slice(&r.id.to_le_bytes());
                    buf.extend_from_slice(&r.x.to_le_bytes());
                    buf.extend_from_slice(&r.y.to_le_bytes());
                    buf.extend_from_slice(&r.z.to_le_bytes());
                    buf.extend_from_slice(&r.w.to_le_bytes());
                    buf.extend_from_slice(&r.flags.to_le_bytes());
                    buf.extend_from_slice(&r.label);
                    buf.extend_from_slice(&r.payload);
                    check += buf.len() as u64 + ck as u64;
                }
                black_box(check);
            },
            warmup, iters,
        ));
    }

    // Print results
    for r in &results {
        let secs = r.elapsed.as_secs_f64();
        let throughput = r.iterations as f64 / secs;
        println!(
            "  {:<40}: {:>8.3} s, {:>10.0} iter/s, {:>10.2} M records/s",
            r.name, secs, throughput, throughput * RECORD_COUNT as f64 / 1e6
        );
    }

    // JSON output
    println!("\n---JSON-START---");
    let json_items: Vec<String> = results.iter().map(|r| {
        format!(
            r#"{{"benchmark":"serialization","variant":"{}","language":"Rust","elapsed_sec":{:.6},"iterations":{},"throughput_ops_per_sec":{:.0},"record_count":{},"payload_size":{}}}"#,
            r.name, r.elapsed.as_secs_f64(), r.iterations,
            r.iterations as f64 / r.elapsed.as_secs_f64(),
            RECORD_COUNT, PAYLOAD_SIZE
        )
    }).collect();
    println!("[{}]", json_items.join(","));
    println!("---JSON-END---");
}