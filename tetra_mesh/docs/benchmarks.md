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

## Extended host benchmark (2026-12-23)

Environment: Linux x86_64, 8 logical CPUs, release build.

Command:

```bash
cargo run --release -p tetramesh-bench -- --iterations 5
```

Measured output:

| Benchmark | Iterations | min_ms | mean_ms | max_ms |
|-----------|-----------:|-------:|--------:|-------:|
| `bm_matrix_mul_1024` | 5 | 831.4798 | 867.7078 | 895.6425 |
| `bm_matrix_mul_512` | 5 | 72.4612 | 78.9969 | 83.5997 |
| `bm_tmp_job_512_encode` | 5 | 20.0107 | 21.2819 | 23.1807 |
| `bm_tmp_job_512_decode` | 5 | 30.3930 | 31.3117 | 33.3685 |
| `bm_sha256_1mb` | 5 | 6.5437 | 7.1580 | 9.2313 |
| `bm_zlib_compress_10mb` | 5 | 31.4020 | 33.1466 | 35.0201 |
| `bm_tmp_roundtrip` | 5 | 0.0017 | 0.0056 | 0.0204 |
| `bm_tetra_phase_fold_unfold` | 5 | 0.0000 | 0.0000 | 0.0001 |

`bm_tmp_job_512_encode`/`decode` measure a real `JobSubmit` carrying a
512×512 `matrix_mul` input (4,194,316 bytes input; 4,362,924-byte encoded
MessagePack). The codec now serializes the message body by reference instead of
cloning the multi-megabyte input buffer, and `FrameWriter::write_frame` writes
the 4-byte length prefix and payload directly without a second copy.

## Remote loopback breakdown (2026-12-23)

Real desktop coordinator ↔ real Android worker backend over mutual TLS on
localhost, release build. Run with `TK_DISABLE=1` so the same-process loopback
worker does not hit the shared TetraKernel memo cache (otherwise a memo hit
reports `worker_exec_ms=0`; that is a same-process test artifact, not a device
measurement).

```bash
TK_DISABLE=1 cargo run --release -p tetramesh-desktop --example remote_bench
```

Measured output (2026-12-23):

| Case | Input bytes | Local median | TMP encode | TMP decode | Worker exec | Remote wall | Dispatch/transport/verify overhead | Speedup | Checksum |
|------|------------:|-------------:|-----------:|-----------:|------------:|------------:|-----------------------------------:|--------:|----------|
| `matrix_mul_512` | 4,194,316 | 41.326 ms | 12.875 ms | 17.450 ms | 37 ms | 103 ms | 66 ms | 0.382× | verified |
| `sha256_1mb` | 1,048,576 | 6.816 ms | 2.979 ms | 4.601 ms | 6 ms | 16 ms | 10 ms | 0.298× | verified |

BLAKE3 result verification measured separately: **0.4888 ms** for 2 MiB and
**0.0001 ms** for 32 B. The overhead includes TLS/TCP loopback transfer,
serialization, dispatch, result transfer and verification.

## Real phone worker measurements (2026-12-23, SM-S901W over USB)

Environment: Samsung SM-S901W, Android 16, arm64-v8a, connected over USB/ADB
to the ThinkPad T490; desktop Simple Mode reported **SM-S901W · USB · Ready ·
Trusted**, **14 combined cores**, **~15.4 GB combined available memory**, and
**~6.0 ms measured RTT**.

| Workload | Mode | Worker | Worker/remote wall | End-to-end submit | Measured speedup | Checksum |
|----------|------|--------|-------------------:|------------------:|-----------------:|----------|
| `matrix_mul` 64×64 | RemoteOnly | SM-S901W | 39 ms | ~66 ms | 0.0046× | verified |
| `matrix_mul` 256×256 | RemoteOnly | SM-S901W | 105 ms | 151.2 ms | 0.0581× | verified |
| `matrix_mul` 512×512 | RemoteOnly | SM-S901W | 183 ms | 284.4 ms | 0.2477× | verified |
| `sha256` 1 MiB | RemoteOnly | SM-S901W | 48 ms | 67.8 ms | 0.0961× | verified |

Notes:
- The earlier reported 512×512 timeout was traced to the benchmark client
  constructing the 4 MiB input with repeated `bytes += ...` (O(n²) copying),
  not to TetraMesh. With efficient input construction the 512×512 job completes
  and verifies; a 512×512 mutual-TLS loopback regression test was added.
- `Boost Both` measured desktop warmup `1.19× (local transform timing only)` and
  phone worker warmup in **11.3 ms**.
- The phone was disconnected after these measurements; re-run the harness after
  reconnecting before treating them as a fresh device baseline.

## Ollama / llama.cpp baseline (2026-12-23)

Environment: Ollama **0.40.16**, model **`gemma2:2b`**, Linux x86_64 CPU
backend (no discrete GPU VRAM; Ollama dropped the integrated Vulkan device),
system Ollama service preserved on port `11434`.

Reproducible command:

```bash
python3 scripts/benchmark_suite.py --ollama-runs 5 \
  --json-out /tmp/opencode/ollama_bench.json
```

Deterministic settings: prompt `"List the numbers 1 through 20 separated by
spaces."`, `temperature=0`, `seed=42`, `num_predict=48`, `keep_alive=10m`.
One warmup request was run before the 5 measured warm runs (cold and warm
runs are not compared as equivalent).

| Metric (median of 5 warm runs) | Measured value |
|--------------------------------|---------------:|
| Wall-clock latency | **5525.7 ms** |
| Ollama total duration | **5523.6 ms** |
| Model load duration | **0.94 ms** (already warm) |
| Prompt evaluation | **280.6 ms** |
| Generation duration | **5239.4 ms** |
| Eval tokens | **48** |
| Tokens/sec | **9.16 tok/s** |
| Peak observed RSS | **2,184,351,744 bytes (~2.03 GiB)** |
| Observed CPU utilisation | **~399% (~4 cores)** |

Earlier short-prompt baseline (`"Reply with exactly one word: OK"`, 4 tokens):
cold **4041.7 ms** total (**3319.2 ms** model load, **16.09 tok/s**), warm
**450.6 ms** total (**15.46 tok/s**). These short-prompt figures are kept as a
separate reference; they are not mixed with the longer 48-token benchmark.

### What TetraKernel currently does (and does not do) for inference

- `/usr/local/lib/ollama/` contains `libllama.so.0.9.0`, `libggml*.so` and
  `libggml-cpu-*.so` kernels; `/usr/local/lib/ollama/llama-server` exists.
  Inference runs in Ollama's own process/runner using the CPU backend.
- `libtetrakernel.so` exports only `tk_*` APIs (`tk_arena_*`, `tk_ring_*`,
  `tk_memo_*`, `tk_coalesce_*`, `tk_batch_copy`, `tk_batch_xor_transform`,
  `tk_telemetry_snapshot`, `tk_version*`). It has **no** `malloc`/`memcpy`/
  `ggml` interposition hooks, so `LD_PRELOAD` alone does **not** accelerate
  Ollama or llama.cpp. No TetraKernel files were modified.
- Isolated adapter added: `crates/tetramesh-desktop/src/ollama.rs` (HTTP only,
  no system-service changes) probes the public Ollama API and can pre-load the
  model with `keep_alive` during `Boost Both`. This reduces subsequent
  **model-load** latency (cold ~3.3 s → warm ~1 ms in the measured runs), but
  it is a warmup/latency improvement, not a kernel-level inference speedup.
- See `docs/ollama_integration.md` for the execution-path audit, distributed
  inference analysis, and the focused modification proposal if deeper
  integration is later approved.

## Reconnected SM-S901W run (2026-12-23, later)

Phone reconnected over USB; updated Simple Mode launcher registered
**SM-S901W · USB · Ready · Trusted**, **14 combined cores**,
**14,645,620,736 bytes** combined available memory, measured control RTT
**52.13 ms**, warmup **1.03× (baseline)**.

Command:

```bash
TETRAMESH_LAUNCHER_URL="http://127.0.0.1:<port>/?token=<token>" \
  python3 scripts/benchmark_suite.py --remote --ollama-runs 5
```

| Workload | Mode | Worker | Worker exec | Remote wall | Dispatch/transport/verify overhead | Submit wall | Speedup | Checksum |
|----------|------|--------|------------:|------------:|-----------------------------------:|------------:|--------:|----------|
| `matrix_mul` 512×512 | RemoteOnly | SM-S901W | 53 ms | 363 ms | 310 ms | 482.6 ms | 0.1695× | verified |
| `sha256` 1 MiB | RemoteOnly | SM-S901W | 3 ms | 50 ms | 47 ms | 68.0 ms | 0.1064× | verified |
| `matrix_mul` 64×64 | Auto | local | — | — | — | 2.1 ms | 1.0× | verified |

`Boost Both` on the same run:
- Desktop: `Warmup: 1.21× (local transform timing only) · 1 MiB transform 1.37 ms → 1.13 ms`.
- Ollama `gemma2:2b`: `load 0.6 ms · total 1053.1 ms · 14.4 tok/s` (warm/keep-alive).
- Phone worker: warmed in **44.9 ms**.

Ollama 5-run warm benchmark on this run (same deterministic settings):
median wall **6398.0 ms**, total **6395.7 ms**, load **0.97 ms**, prompt eval
**282.2 ms**, generation **6015.7 ms**, **48 tokens**, **7.98 tok/s**, peak RSS
**2,184,028,160 bytes**, CPU **397.9%**. Host load/thermal variation changed
generation throughput versus the earlier 9.16 tok/s run; both are recorded.

## AI inference optimization: sequential A/B + CPU tuning (2026-12-23)

Environment: Ollama **0.40.16**, `gemma2:2b` (2.6B, Q4_0, context length 8192,
runner `llamacpp`, CPU-only, running context 4096), Intel Core i5-8365U
(4 cores / 8 logical threads), 16 GB RAM, governor `powersave`, host load
~1.98, observed thermal sensors 40–70°C. Model was warmed before all tests;
all requests were strictly sequential (no overlap).

Command:

```bash
python3 scripts/benchmark_inference.py --launcher-url "$URL" \
  --ab-runs 5 --thread-runs 3 --batch-sweep 128,256,512
```

Test A = direct Ollama API (TetraMesh/TetraKernel not in request path).
Test B = same request through TetraMesh launcher `/api/ollama/generate` with
TetraKernel 0.1.0 loaded (`arena`, `ring`, `memo`, `batch_ops`; kill-switch
inactive). Alternating order: A→B, B→A, A→B, B→A, A→B.

| Test | Median tok/s | Median wall | Median eval | Median prompt eval | Peak RSS | CPU |
|------|-------------:|------------:|------------:|-------------------:|---------:|----:|
| A baseline | 8.246 | 6125.7 ms | 5821.1 ms | 298.2 ms | 2.189 GB | 402% |
| B TetraMesh/TetraKernel path | 8.636 | 5865.3 ms | 5557.9 ms | 278.1 ms | 2.190 GB | 403% |

- Reported B/A median ratio: **1.047×**, but run-to-run variability was much
  larger (A range 6.02–13.00 tok/s, stdev 2.74; B range 8.47–12.12 tok/s,
  stdev 1.55); paired differences B−A were mixed
  (`[-0.878, +2.919, +2.453, +0.390, -0.366]`, median +0.390 tok/s).
- **Conclusion: no evidence of inference acceleration from TetraKernel/TetraMesh
  integration.** The current integration is an HTTP adapter plus model
  warm/keep-alive; it has no ggml/compute-kernel hooks. The small difference is
  within normal variability.

### CPU thread sweep (same model/prompt/seed/tokens, warm model)

| `num_thread` | Median tok/s | Median wall | Median eval | CPU |
|-------------:|-------------:|------------:|------------:|----:|
| 1 | 4.257 | 11913.9 ms | 11276.0 ms | 100% |
| 2 | 7.001 | 7290.5 ms | 6856.1 ms | 201% |
| 4 | 9.717 | 5176.7 ms | 4939.7 ms | 403% |
| 6 | **9.759** | 5178.8 ms | 4918.6 ms | 597% |
| 8 | 6.127 | 8330.4 ms | 7834.2 ms | 725% |

- 4 and 6 threads are effectively tied (0.4% difference, within noise);
  8 threads (hyperthreading) is ~37% slower than 4–6; 1–2 threads are much
  slower. Default Ollama (4 threads observed) is already near-optimal on this
  CPU. No global CPU/Ollama configuration was changed.

### Batch sweep (`num_thread=6`, 3 runs each)

| `num_batch` | Median tok/s | Median wall |
|------------:|-------------:|------------:|
| 128 | 8.872 | 5697.1 ms |
| 256 | **9.053** | 5583.2 ms |
| 512 | 8.767 | 5834.1 ms |

Batch effects are small (~3% range) and not clearly above run-to-run
variability.

### Android inference feasibility (SM-S901W)

- Device: SM-S901W, arm64-v8a, MemTotal 7,394,216 kB, MemAvailable ~2.23 GB.
- Packages found: `com.termux`, `com.anythingllm`; no Ollama/llama.cpp runtime,
  no `gemma2:2b` model file, no authenticated inference endpoint found.
- TetraMesh Android worker supports only the compiled-in deterministic
  allowlisted operations; it cannot perform LLM inference.
- Missing requirements for Android inference: compatible arm64 inference
  runtime (e.g. llama.cpp/Ollama build), model file (~1.9 GB) with storage/RAM
  headroom, and an authenticated network inference endpoint. No models or
  runtimes were downloaded or installed; distributed inference on Android was
  not simulated or claimed.

## Recovery verification run (2026-12-23, later continuation)

Host-side verification only; the physical SM-S901W disconnected during the
session before a fresh device baseline could be re-run. Host load was affected
by unrelated concurrent work, so treat these as fresh measured loopback
samples, not a controlled comparison with earlier rows.

Command:

```bash
TK_DISABLE=1 cargo run --release -p tetramesh-desktop --example remote_bench
```

Measured output:

| Case | Input bytes | Local median | TMP encode | TMP decode | Worker exec | Remote wall | Dispatch/transport/verify overhead | Speedup | Checksum |
|------|------------:|-------------:|-----------:|-----------:|------------:|------------:|-----------------------------------:|--------:|----------|
| `matrix_mul_512` | 4,194,316 | 55.607 ms | 16.875 ms | 16.466 ms | 55 ms | 130 ms | 75 ms | 0.440× | verified |
| `sha256_1mb` | 1,048,576 | 5.640 ms | 3.678 ms | 4.267 ms | 5 ms | 15 ms | 10 ms | 0.382× | verified |

BLAKE3 verification measured 0.6331 ms for the 2 MiB matrix result and
0.0001 ms for the 32 B hash result. Multi-endpoint Ollama routing was verified
with loopback mock HTTP servers only (no real inference benchmark claimed).

## Physical SM-S901W validation and distributed benchmark (2026-12-23, Revision 2.23)

Physical device attached and authorized: Samsung **SM-S901W**, serial
`R3CT30DW0YE`, Android 16 (SDK 36), arm64-v8a, USB/ADB. Target identity was
confirmed before installing the rebuilt APK (final SHA-256
`cb7cfba242f3e1811bbcc18b05aff12b5b4e8c9d6750c168022e8485535e58fe`, matched
installed package hash; versionName 0.2.0, versionCode 2; arm64 native library
present; worker service/pid/listener 15555 running).

### Live telemetry comparison

Android 16 denies `/proc/stat` and `/proc/net/dev` to untrusted apps, so the
worker used permission-free cpuidle-sysfs CPU deltas and Android `TrafficStats`
network deltas (both honestly reported; no root/Shizuku/new permissions).

| Metric | Coordinator (worker) | Android diagnostic |
|--------|---------------------:|-------------------:|
| Logical CPUs | 8 | `/sys/.../online` = `0-7` (8) |
| MemTotal | 7,571,677,184 B | 7,571,677,184 B (`/proc/meminfo`) |
| MemAvailable | 2,260,930,560 B | 2,260,901,888 B (sample instant differs) |
| Memory utilisation | 70.14% | — |
| Battery | 95% | `dumpsys battery` level 95 |
| Temperature | 31.128 °C | `thermal_zone0` 31.128 °C (battery 27.4 °C) |
| Thermal state | Normal | — |
| Aggregate CPU | 20.17% (cpuidle) | 5.75% (`/proc/stat` 1 s sample) |
| Per-core CPU | 8 values, 0–100% | 8 values, 0–100% (`/proc/stat`) |
| Network RX/TX | ~3,737 / ~3,871 B/s (TrafficStats) | 0 / 0 B/s (`/proc/net/dev` different instant) |
| RTT | ~50 ms | — |
| Cluster summary | 8 local + 8 remote = 16 total reported CPUs, 1 connected device, capacity 1 | — |

The cpuidle fallback is an idle-residency approximation and differs from a
short `/proc/stat` shell sample due to source/interval differences; both were
bounded and reported side-by-side. This is not presented as an exact match.

### Distributed benchmark (512×512 `matrix_mul`, 3 runs, median)

Command:

```bash
python3 scripts/validate_physical_device.py \
  --serial R3CT30DW0YE --model SM-S901W \
  --launcher-url "http://127.0.0.1:38421/?token=..." \
  --runs 3 --matrix-size 512 \
  --json-out /tmp/opencode/physical_validation_512.json
```

| Metric | Measured (final APK) |
|--------|---------:|
| Local execution (software, no memo) | 44.97 ms |
| Remote wall (USB/TMP) | 342.00 ms |
| Remote worker execution | 44.00 ms |
| Remote dispatch/transfer overhead | 298.00 ms |
| Combined local+remote wall | 241.51 ms |
| Combined local-half execution | 28.88 ms |
| Combined remote-half wall | 240.13 ms |
| Combined remote-half worker execution | 37.00 ms |
| Combined verification | 2.48 ms |
| Combined orchestration overhead | 1.38 ms |
| Remote speedup (local/remote) | 0.131× |
| Combined speedup (local/combined) | 0.186× |
| Remote checksum verified | true (all 3 runs) |
| Combined matches local bit-for-bit | true (all 3 runs) |

Combined execution used the existing scheduler/transport and split rows evenly
(local top half, remote bottom half concurrently). For this workload/transport,
communication and remote execution overhead dominated; **no acceleration is
claimed** for 512×512 `matrix_mul`. Combined was faster than remote-only but
slower than local-only. Host load/thermal variation affects absolute timings;
an earlier validation session measured local/remote/combined
178.32/781.00/461.17 ms (same workload and APK lineage), so absolute values are
session-specific.

### Physical disconnect and recovery

Force-stopping the Android app (`am force-stop com.romainlabs.tetramesh`) while
connected produced the following observed launcher state transitions:

- Before: online, ready, CPU/per-core present, completed_jobs 6, cluster remote
  devices 1, capacity 1.
- ~0.26 s: offline, CPU null, per-core graph cleared, workers_connected 0,
  cluster remote devices 0, capacity 0, historical completed_jobs preserved 6.
- ~2.80 s: automatically reconnected/online, ready, CPU/per-core restored,
  cluster remote devices 1, capacity 1, completed_jobs preserved 6.

Raw reports: `/tmp/opencode/physical_validation_512.json`,
`/tmp/opencode/physical_disconnect_recovery.json`.
