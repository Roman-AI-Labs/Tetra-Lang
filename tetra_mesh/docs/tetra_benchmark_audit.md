# Tetra-Lang Benchmark Audit and TetraMesh Integration

_Date: 2026-12-23_

## Scope

Inspected `/home/daniel/Desktop/Code/Tetra/benchmarks/benchmark.sh`,
C/Rust/Tetra benchmark sources, generated Rust in `results_live/`,
`fixup_tetra_gen.py`, `benchmarks/c/Makefile`, `benchmarks/rust/Cargo.toml`,
and the existing `results_live/summary.json`. Original results were not
modified; reproduction used separate `/tmp/opencode/` output directories.

## Key finding: reported language speedups are not equivalent-work comparisons

| Benchmark | Tetra implementation | C / Rust implementation | Verdict |
|-----------|----------------------|-------------------------|---------|
| `matmul_64x64_naive` | u64 `mat_a`/`mat_b` arithmetic, scalar sum only | 64×64 f64 matrices, full matrix output | Not equivalent |
| `matmul_64x64_tiled` | u64 arithmetic, tile 8 | f64 matrices, tile 16 | Not equivalent |
| `prime_sieve_1M` | trial division only up to 5,000 | full sieve to 1,000,000 | Not equivalent (Tetra does far less work) |
| `state_evolve_ca_rule110` | 64-bit integer bitfield evolution | 4096-byte array evolution | Not equivalent |
| `4d_math` | Taylor `sin`/`cos` polynomials; simplified normalize/cross/multivector; 50 iterations | libm `sin`/`cos`/`sqrt`, real 4D operations; 1000 iterations | Not equivalent |
| `serialization` | computes bytes arithmetically; skips record fields/labels/allocations; 50 iterations | serializes/deserializes records, labels, 256-byte payloads, Vec/allocations; 1000 iterations | Not equivalent |
| `relay` | arithmetic per-message simulation; `batched` does 1000 messages total | message structs/copies; C/Rust `batched` does `BATCH_SIZE=10 × 1000` messages (10× more) | Not equivalent |
| `phase` | Tetra-only | no C/Rust counterparts | No cross-language comparison |

Additional methodology issues:
- **Build flags differ**: C is compiled with `-O2` (no native/LTO); Rust
  benchmarks use default release; Tetra generated crates use
  `opt-level=3`, `lto=fat`, `codegen-units=1`, `panic=abort`,
  `overflow-checks=false`, `debug-assertions=false`, and
  `RUSTFLAGS="-C target-cpu=native -C llvm-args=-enable-dfa-jump-thread"`.
- **Iteration counts differ** (Tetra harness uses 50 iterations for most
  suites vs 500/1000 in C/Rust); `throughput_ops_per_sec` is
  `iterations / elapsed`, not work-normalized.
- **No cross-language output verification**: no shared checksum/correctness
  assertion is emitted by the benchmark binaries.
- **Dead-code elimination / measurement artifacts**: with equivalent
  aggressive flags (`-O3 -march=native -flto` for C; native+fat-LTO for Rust),
  C `matmul_64x64_naive` reported ~893M ops/s and `xor_payload_encode`
  ~812k ops/s because the compiler eliminated unused results; Rust
  `xor_payload_encode` also jumped to ~407k ops/s. These are artifacts, not
  algorithmic wins.

## Reproduction (separate output, original untouched)

```bash
# Full original suite into a separate directory
bash /home/daniel/Desktop/Code/Tetra/benchmarks/benchmark.sh --no-color \
  --out-dir /tmp/opencode/tetra_bench_repro_112605
```

Reproduced full-suite output (`/tmp/opencode/tetra_bench_repro_112605/summary.json`):
Tetra wins 14 of 22 displayed workloads, but the audit above shows these are
not equivalent computational work (and compiler flags differ). A controlled
3-run reproduction with equivalent aggressive flags was stored separately in
`/tmp/opencode/tetra_controlled_113153`; medians varied substantially and
compiler-elimination artifacts appeared (e.g. C naive matmul and XOR
measurements), confirming the original comparisons cannot be used as
acceleration evidence.

## Useful optimisation identified and integrated

### Blocked/tiled matrix multiplication (from `matmul_64x64_tiled`)

Isolated microbenchmark (`rustc -C opt-level=3 -C target-cpu=native`,
same process, identical inputs):

| Matrix size | Naive | Tiled block=256 | Speedup |
|------------:|------:|----------------:|--------:|
| 256×256 | 2.84 ms | 2.77 ms (block 128) | ~1.0× |
| 512×512 | 25.34 ms | 25.90 ms | ~0.98× (no gain) |
| 1024×1024 | 561.69 ms | 232.10 ms | **~2.42×** |

The tiled implementation preserves the exact ascending-k accumulation order
and was verified bit-identical to naive output (`assert_eq!`).

Integrated into `crates/tetramesh-runtime/src/executor.rs`:
- `matrix_mul` uses a blocked i-k-j kernel with block 256 when the largest
  dimension is ≥ 768; smaller matrices keep the existing path.
- Added `test_blocked_matrix_mul_is_bit_identical_to_naive`.
- Release `tetramesh-bench` run after integration measured
  `bm_matrix_mul_1024` mean **430.75 ms** (previous run mean 867.71 ms; host
  load/frequency varied, so the controlled same-process microbenchmark above
  is the primary evidence).

## Techniques not integrated (insufficient evidence / not relevant)

- **Batched relay pipeline**: Tetra's batched variant does 1× work while
  C/Rust do 10×; no valid evidence for batch gains. TetraMesh TMP framing
  remains unchanged beyond the previously verified copy reductions.
- **Combined encode+checksum+serialize**: Tetra variant skips real record
  serialization/allocations; not equivalent. TetraMesh TMP encoding already
  avoids body clones and framing copies (measured and tested previously).
- **4D Taylor math**: TetraMesh has no 4D vector workload; not applicable.
- **`target-cpu=native` / LTO**: workspace release already uses LTO and
  codegen-units=1; `target-cpu=native` is host-specific and was not added
  globally. It can be supplied locally via `RUSTFLAGS` for benchmarking.
- **Genuine Tetra-Lang integration**: TetraMesh already compiles
  `resources/tetramesh_tetra_phase.tetra` through the unmodified compiler at
  build time (`crates/tetramesh-core/build.rs`) and preserves generated phase
  semantics. The verified optimization is a Rust numeric kernel, so no
  unnecessary `.tetra` duplication was added.

## Conclusion

The Tetra benchmark suite demonstrates compiler/code-generation and workload
shape differences, not validated equivalent-work speedups. The only technique
with a reproducible, equivalent-work benefit for TetraMesh is blocked matrix
multiplication, now integrated with bit-identical output and tests. No
Tetra-Lang or TetraKernel internals were modified.
