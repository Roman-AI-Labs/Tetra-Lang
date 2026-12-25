# Benchmark Methodology

## Existing suite

- `benchmarks/benchmark.sh` builds and runs C, Rust, and Tetra workloads and
  renders a side-by-side table. On noexec filesystems (Android `/sdcard`) it
  stages builds under `${TMPDIR:-/tmp}`.
- Comparable workloads: `4d_math`, `compute`, `serialization`, `relay`.
- Tetra-only categories: `phase` and `native` (`benchmarks/native_benchmark.tetra`).
- Every benchmark emits `---JSON-START---`/`---JSON-END---` JSON records with
  `benchmark`, `variant`, `language`, `elapsed_sec`, `iterations`, and
  `throughput_ops_per_sec`.

## Standalone native benchmark

`benchmarks/native_benchmark.tetra` can be run directly:

```bash
cd benchmarks
tetra native_benchmark.tetra
```

It prints per-variant iter/s and a checksum; the Rust and LLVM backends produce
matching checksums, which guards against dead-code elimination and verifies
cross-backend correctness. It also remains wired into `benchmark.sh` as the
`native` category.

## Repeated runs and statistics

`benchmarks/repeated_benchmark.py` runs the suite N times, collects median, mean,
standard deviation, min/max, per-run summaries, and environment metadata
(compilers, CPU, memory, git commit, build flags). It supports `--baseline`
(with an optional path; omitted means `<out-dir>/stats.json`), `--threshold`,
and `--fail-on-regression` for CI-style regression gates.

## Fairness / correctness rules

- Equivalent algorithms and input sizes for comparable C/Rust/Tetra workloads.
- Optimization settings recorded in report metadata (`gcc -O2`; Rust/Tetra
  release builds; Tetra benchmark crates `opt-level=3`, `lto=fat`,
  `codegen-units=1`, `target-cpu=native` by default).
- `benchmark.sh` automatically retries Tetra crate builds/runs with portable
  (empty) `RUSTFLAGS` if the native-tuned build or binary fails; override the
  primary flags with `TETRA_BENCH_RUSTFLAGS` (empty forces portable). Harness
  generation uses Python 3 when available (`pkg install python` on Termux) and
  falls back to a built-in shell/awk generator otherwise
  (`TETRA_BENCH_DISABLE_PYTHON=1` forces the fallback for testing). Failures are
  reported in the dashboard and saved under `<out-dir>/logs/` instead of
  aborting the run silently.
- Every benchmark result is a measurement, not a claim of superiority; no
  performance improvement is asserted without before/after data.
- Memory: repeated-run reports record peak child RSS per run; per-workload
  allocation profiling is not yet implemented.
- Compilation time and binary size measurement are not yet part of the automated
  report.
