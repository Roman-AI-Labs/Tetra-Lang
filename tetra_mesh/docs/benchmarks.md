# TetraMesh Benchmarks (Section 38)

All values below are **measured** wall-clock times from the host benchmark
harness in `crates/tetramesh-bench` (no synthetic estimates).

## Harness

```bash
# Full minimum-sample suite (Section 38.3)
scripts/run_benchmarks.sh

# Quick single-iteration smoke measurement
scripts/run_benchmarks.sh --quick

# Cap iterations for all benchmarks
scripts/run_benchmarks.sh --iterations 5
```

Benchmarks included:

- `bm_matrix_mul_1024` — 1024×1024 f64 matrix multiply through the compiled-in
  workload executor (`matrix_mul`).
- `bm_sha256_1mb` — SHA-256 of 1 MiB.
- `bm_zlib_compress_10mb` — zlib compression of 10 MiB.
- `bm_tmp_roundtrip` — TMP MessagePack encode + decode of a Heartbeat message.
- `bm_tetra_phase_fold_unfold` — genuine Tetra-Lang generated phase-bound
  fold/unfold round trip.

## Measured smoke run (2026-12-22)

Environment: Linux x86_64, 8 logical CPUs, release build.

Command:

```bash
cargo run --release -p tetramesh-bench -- --quick
```

Output:

| Benchmark | Iterations | min_ms | mean_ms | max_ms |
|-----------|-----------:|-------:|--------:|-------:|
| `bm_matrix_mul_1024` | 1 | 766.4090 | 766.4090 | 766.4090 |
| `bm_sha256_1mb` | 1 | 6.0138 | 6.0138 | 6.0138 |
| `bm_zlib_compress_10mb` | 1 | 25.2966 | 25.2966 | 25.2966 |
| `bm_tmp_roundtrip` | 1 | 0.0217 | 0.0217 | 0.0217 |
| `bm_tetra_phase_fold_unfold` | 1 | 0.0001 | 0.0001 | 0.0001 |

> Note: `--quick` caps every benchmark at 1 iteration. This is a measured smoke
> result, not the full minimum-sample suite required by Section 38.3.

## Full minimum-sample suite (2026-12-22)

Environment: Linux x86_64, 8 logical CPUs, release build.

Command:

```bash
cargo run --release -p tetramesh-bench
```

Measured output:

| Benchmark | Iterations | min_ms | mean_ms | max_ms |
|-----------|-----------:|-------:|--------:|-------:|
| `bm_matrix_mul_1024` | 50 | 580.8970 | 764.5341 | 2044.3441 |
| `bm_sha256_1mb` | 100 | 4.1188 | 4.4126 | 5.7101 |
| `bm_zlib_compress_10mb` | 30 | 19.3254 | 21.0209 | 23.9666 |
| `bm_tmp_roundtrip` | 1000 | 0.0011 | 0.0012 | 0.0241 |
| `bm_tetra_phase_fold_unfold` | 10000 | 0.0000 | 0.0000 | 0.0167 |

> These are host measurements on the development machine, not target-hardware
> release measurements. Transport throughput/latency benchmarks (USB/Wi-Fi) and
> physical-device E2E benchmarks remain hardware-gated.

## Fuzz / property corpus

```bash
cargo run -p tetramesh-fuzz -- 10000
```

Measured result: `10000 deterministic corpus iterations completed without panic`
(targets: TMP message decode, capability response parse, job payload decode,
frame length validation, registry JSON parse).
