/// bench_compute.rs — Compute & Parallel Execution Benchmark (Rust)
///
/// Matches C benchmark: matrix multiplication (64x64), prime sieve,
/// cellular automaton state evolution.

use std::time::Instant;
use std::hint::black_box;

const MATRIX_N: usize = 64;
const SIEVE_LIMIT: usize = 1_000_000;
const STATE_SIZE: usize = 4096;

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

type Matrix = [[f64; MATRIX_N]; MATRIX_N];

fn mat_mul_naive(a: &Matrix, b: &Matrix) -> Matrix {
    let mut c = [[0.0f64; MATRIX_N]; MATRIX_N];
    for i in 0..MATRIX_N {
        for j in 0..MATRIX_N {
            let mut sum = 0.0;
            for k in 0..MATRIX_N {
                sum += a[i][k] * b[k][j];
            }
            c[i][j] = sum;
        }
    }
    c
}

fn mat_mul_tiled(a: &Matrix, b: &Matrix) -> Matrix {
    const TILE: usize = 16;
    let mut c = [[0.0f64; MATRIX_N]; MATRIX_N];
    for i in (0..MATRIX_N).step_by(TILE) {
        for j in (0..MATRIX_N).step_by(TILE) {
            for k in (0..MATRIX_N).step_by(TILE) {
                let imax = (i + TILE).min(MATRIX_N);
                let jmax = (j + TILE).min(MATRIX_N);
                let kmax = (k + TILE).min(MATRIX_N);
                for ii in i..imax {
                    for jj in j..jmax {
                        let mut sum = c[ii][jj];
                        for kk in k..kmax {
                            sum += a[ii][kk] * b[kk][jj];
                        }
                        c[ii][jj] = sum;
                    }
                }
            }
        }
    }
    c
}

fn sieve_primes(limit: usize) -> usize {
    let mut is_prime = vec![true; limit + 1];
    is_prime[0] = false;
    is_prime[1] = false;
    for i in 2..=(limit as f64).sqrt() as usize {
        if is_prime[i] {
            let mut j = i * i;
            while j <= limit {
                is_prime[j] = false;
                j += i;
            }
        }
    }
    is_prime.iter().filter(|&&b| b).count()
}

fn evolve_rule110(state: &mut [u8], steps: usize) {
    let mut next = vec![0u8; STATE_SIZE];
    for _ in 0..steps {
        for i in 0..STATE_SIZE {
            let left = state[(i + STATE_SIZE - 1) % STATE_SIZE];
            let center = state[i];
            let right = state[(i + 1) % STATE_SIZE];
            next[i] = (left & center & !right) | (!left & center & right) | (!left & !center & right);
        }
        state.copy_from_slice(&next);
    }
}

fn main() {
    const WARMUP: u64 = 5;
    const ITERS: u64 = 50;

    println!("=== Rust Benchmark: Compute & Parallel Execution ===\n");

    let mut results = Vec::new();

    // 1. Matrix multiplication (naive)
    {
        let a: Matrix = std::array::from_fn(|i| std::array::from_fn(|j| (i * MATRIX_N + j) as f64 * 0.01));
        let b: Matrix = std::array::from_fn(|i| std::array::from_fn(|j| (j * MATRIX_N + i) as f64 * 0.01));

        results.push(run_bench(
            "matmul_64x64_naive",
            || { let _c = mat_mul_naive(&a, &b); black_box(_c[0][0]); },
            WARMUP, ITERS,
        ));
    }

    // 2. Matrix multiplication (tiled)
    {
        let a: Matrix = std::array::from_fn(|i| std::array::from_fn(|j| (i * MATRIX_N + j) as f64 * 0.01));
        let b: Matrix = std::array::from_fn(|i| std::array::from_fn(|j| (j * MATRIX_N + i) as f64 * 0.01));

        results.push(run_bench(
            "matmul_64x64_tiled",
            || { let _c = mat_mul_tiled(&a, &b); black_box(_c[0][0]); },
            WARMUP, ITERS,
        ));
    }

    // 3. Prime sieve
    {
        let mut last_count = 0usize;
        results.push(run_bench(
            "prime_sieve_1M",
            || { last_count = sieve_primes(SIEVE_LIMIT); black_box(last_count); },
            WARMUP, ITERS,
        ));
        println!("  (primes up to {}: {})", SIEVE_LIMIT, last_count);
    }

    // 4. State evolution (cellular automaton)
    {
        let mut state: Vec<u8> = (0..STATE_SIZE).map(|i| if i % 3 == 0 { 1 } else { 0 }).collect();

        results.push(run_bench(
            "state_evolve_ca_rule110",
            || {
                evolve_rule110(&mut state, 100);
                black_box(state[0]);
            },
            WARMUP, ITERS,
        ));
    }

    // Print results
    for r in &results {
        let secs = r.elapsed.as_secs_f64();
        let throughput = r.iterations as f64 / secs;
        println!(
            "  {:<30}: {:>8.3} s, {:>10.0} iter/s",
            r.name, secs, throughput
        );
    }

    // JSON output
    println!("\n---JSON-START---");
    let json_items: Vec<String> = results.iter().map(|r| {
        format!(
            r#"{{"benchmark":"compute","variant":"{}","language":"Rust","elapsed_sec":{:.6},"iterations":{},"throughput_ops_per_sec":{:.0}}}"#,
            r.name, r.elapsed.as_secs_f64(), r.iterations,
            r.iterations as f64 / r.elapsed.as_secs_f64()
        )
    }).collect();
    println!("[{}]", json_items.join(","));
    println!("---JSON-END---");
}