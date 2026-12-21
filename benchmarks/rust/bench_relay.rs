///
/// Multi-stage message passing across simulated phases.
/// Inspired by phase_relay.tetra: message creation, folding, processing,
/// relay, entropy tracking, and delivery.

use std::time::Instant;
use std::hint::black_box;

const MAX_HOPS: usize = 8;
const MAX_PAYLOAD: usize = 256;
const NUM_MESSAGES: usize = 1000;
const BATCH_SIZE: usize = 10;

#[derive(Debug, Clone)]
struct Message {
    id: u64,
    payload: Vec<u8>,
    sender_id: u64,
    timestamp: u64,
    hop_count: usize,
    phase_ids: [u32; MAX_HOPS],
    entropy_added: [f64; MAX_HOPS],
}

#[derive(Debug, Clone)]
struct EntropyTracker {
    current_entropy: f64,
    max_entropy: f64,
}

/// Simple XOR "fold"
fn fold_data(data: &mut [u8], phase_id: u32) {
    for (i, byte) in data.iter_mut().enumerate() {
        *byte ^= (phase_id as u8).wrapping_add(i as u8);
    }
}

fn create_message(id: u64, payload: &[u8]) -> Message {
    let mut msg = Message {
        id,
        payload: payload.to_vec(),
        sender_id: 1,
        timestamp: 0,
        hop_count: 0,
        phase_ids: [0; MAX_HOPS],
        entropy_added: [0.0; MAX_HOPS],
    };
    msg.payload.resize(MAX_PAYLOAD, 0);
    msg
}

fn stage_fold_phase1(msg: &mut Message) {
    if msg.hop_count >= MAX_HOPS { return; }
    fold_data(&mut msg.payload, 1);
    msg.phase_ids[msg.hop_count] = 1;
    msg.entropy_added[msg.hop_count] = 2.5;
    msg.hop_count += 1;
}

fn stage_process_phase1(msg: &mut Message) {
    for byte in msg.payload.iter_mut() {
        *byte = byte.wrapping_mul(7).wrapping_add(3);
    }
    if msg.hop_count >= MAX_HOPS { return; }
    msg.phase_ids[msg.hop_count] = 1;
    msg.entropy_added[msg.hop_count] = 1.8;
    msg.hop_count += 1;
}

fn stage_relay_phase2(msg: &mut Message) {
    fold_data(&mut msg.payload, 2);
    if msg.hop_count >= MAX_HOPS { return; }
    msg.phase_ids[msg.hop_count] = 2;
    msg.entropy_added[msg.hop_count] = 3.1;
    msg.hop_count += 1;
}

fn stage_finalize_phase3(msg: &mut Message, tracker: &mut EntropyTracker) -> bool {
    let total: f64 = msg.entropy_added[..msg.hop_count].iter().sum();
    tracker.current_entropy += total;
    if tracker.current_entropy > tracker.max_entropy {
        return false;
    }
    // Reverse folds
    for i in (0..msg.hop_count).rev() {
        fold_data(&mut msg.payload, msg.phase_ids[i]);
    }
    true
}

fn relay_message(msg: &mut Message, tracker: &mut EntropyTracker) -> bool {
    stage_fold_phase1(msg);
    stage_process_phase1(msg);
    stage_relay_phase2(msg);
    stage_finalize_phase3(msg, tracker)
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
    const WARMUP: u64 = 50;
    const ITERS: u64 = 500;
    const TEST_PAYLOAD: &[u8] = b"This is a secret relay message for phase network";

    println!("=== Rust Benchmark: End-to-End Pipeline / Relay Workload ===");
    println!("Messages: {}, Payload: {} bytes\n", NUM_MESSAGES, TEST_PAYLOAD.len());

    let mut results = Vec::new();

    // Pre-create messages
    let msgs: Vec<Message> = (0..NUM_MESSAGES)
        .map(|i| create_message(i as u64, TEST_PAYLOAD))
        .collect();

    // 1. Individual message relay
    results.push(run_bench(
        "single_relay_pipeline",
        || {
            let mut tracker = EntropyTracker { current_entropy: 0.0, max_entropy: 100.0 };
            let mut successes = 0u64;
            let mut msgs_copy = msgs.clone();
            for msg in &mut msgs_copy {
                if relay_message(msg, &mut tracker) {
                    successes += 1;
                }
            }
            black_box(successes);
        },
        WARMUP, ITERS,
    ));

    // 2. Batch relay (process BATCH_SIZE copies)
    results.push(run_bench(
        "batched_relay_pipeline",
        || {
            let mut tracker = EntropyTracker { current_entropy: 0.0, max_entropy: 1000.0 };
            let mut successes = 0u64;
            for _ in 0..BATCH_SIZE {
                let mut msgs_copy = msgs.clone();
                for msg in &mut msgs_copy {
                    if relay_message(msg, &mut tracker) {
                        successes += 1;
                    }
                }
            }
            black_box(successes);
        },
        WARMUP, ITERS,
    ));

    // 3. Entropy tracking
    results.push(run_bench(
        "entropy_tracking",
        || {
            let mut total = 0.0f64;
            for msg in &msgs {
                for h in 0..msg.hop_count {
                    total += msg.entropy_added[h];
                }
            }
            black_box(total);
        },
        WARMUP, ITERS,
    ));

    // 4. Full lifecycle
    results.push(run_bench(
        "full_lifecycle_relay",
        || {
            let mut tracker = EntropyTracker { current_entropy: 0.0, max_entropy: 10000.0 };
            let mut final_checksum = 0u32;
            for j in 0..NUM_MESSAGES {
                let mut m = create_message((j as u64) * 1000, TEST_PAYLOAD);
                relay_message(&mut m, &mut tracker);
                final_checksum = final_checksum.wrapping_mul(31).wrapping_add(m.payload[0] as u32);
            }
            black_box(final_checksum);
        },
        WARMUP, ITERS,
    ));

    // Print results
    for r in &results {
        let secs = r.elapsed.as_secs_f64();
        let throughput = r.iterations as f64 / secs;
        println!(
            "  {:<30}: {:>8.3} s, {:>10.0} iter/s, {:>10.2} K msg/s",
            r.name, secs, throughput, throughput * NUM_MESSAGES as f64 / 1000.0
        );
    }

    // JSON output
    println!("\n---JSON-START---");
    let json_items: Vec<String> = results.iter().map(|r| {
        format!(
            "{{\"benchmark\":\"relay\",\"variant\":\"{}\",\"language\":\"Rust\",\
             \"elapsed_sec\":{:.6},\"iterations\":{},\"throughput_ops_per_sec\":{:.0},\
             \"message_count\":{}}}",
            r.name, r.elapsed.as_secs_f64(), r.iterations,
            r.iterations as f64 / r.elapsed.as_secs_f64(),
            NUM_MESSAGES
        )
    }).collect();
    println!("[{}]", json_items.join(","));
    println!("---JSON-END---");
}