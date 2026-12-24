# Ollama / llama.cpp Investigation and Integration Proposal

_Date: 2026-12-23_

## Environment observed

- Ollama version: **0.40.16** (`/usr/local/bin/ollama`), system service running
  as user `ollama` on `127.0.0.1:11434` (left untouched).
- Model: `gemma2:2b` (`/usr/share/ollama/.ollama/models`, 1.6 GB).
- llama.cpp components present in `/usr/local/lib/ollama/`:
  - `libllama.so.0.9.0`, `libllama-common.so.0.9.0`
  - `libggml.so.0.29.0`, `libggml-base.so.0.29.0`
  - CPU kernel libraries: `libggml-cpu-haswell.so`, `libggml-cpu-skylakex.so`,
    `libggml-cpu-zen4.so`, etc.
  - `llama-server` and `llama-quantize` binaries.
- CPU inference selected; integrated Intel UHD Graphics Vulkan device was
  dropped by Ollama (`dropping integrated GPU`), so inference runs on CPU
  (~4 cores observed at ~399% CPU).
- No standalone `llama-cli` binary was found on PATH; the llama.cpp libraries
  are embedded in the Ollama installation.

## Measured baseline (see docs/benchmarks.md for full details)

- 5 warm runs, deterministic prompt (`List the numbers 1 through 20 separated
  by spaces.`, temp 0, seed 42, num_predict 48, keep_alive 10m):
  median **5525.7 ms**, **9.16 tok/s**, prompt eval **280.6 ms**, generation
  **5239.4 ms**, peak RSS **~2.03 GiB**, ~**399% CPU**.
- Earlier short-prompt run: cold 4041.7 ms (3319.2 ms model load, 16.09 tok/s),
  warm 450.6 ms (15.46 tok/s).

## TetraKernel API audit

`libtetrakernel.so` exports only `tk_*` C APIs:

- arena: `tk_arena_init/fini/telemetry`
- ring: `tk_ring_create/attach/detach/push/pop/telemetry`
- memo: `tk_memo_lookup/store/clear/set_enabled/telemetry`
- coalesce/batch: `tk_coalesce_write/flush`, `tk_batch_copy`,
  `tk_batch_xor_transform`
- utility: `tk_has_avx2`, `tk_telemetry_snapshot`, `tk_version`,
  `tk_version_tuple`

There are no allocator, memory-copy, threading, or ggml kernel interposition
hooks. Loading the library into Ollama/llama.cpp via `LD_PRELOAD` therefore
does not change inference kernels or measured throughput. `tkd`'s
"INJECTED PROCESSES" table is telemetry/monitoring only and was relabeled
accordingly in the PyQt UI.

## Implemented isolated adapter

`crates/tetramesh-desktop/src/ollama.rs`:

- Probes the public HTTP API (`GET /api/tags`).
- Sends a minimal deterministic `/api/generate` request with `keep_alive` to
  pre-load the configured model (`gemma2:2b` by default).
- Returns measured load/total/eval timing from Ollama's response metadata.
- Integrated as an optional step in `Boost Both`; no system service, model
  files, or TetraKernel internals are modified.
- Controlled by `TETRAMESH_OLLAMA_ENDPOINT`, `TETRAMESH_OLLAMA_MODEL`,
  `TETRAMESH_OLLAMA_KEEP_ALIVE`.

Measured effect: model load latency for subsequent prompts is avoided
(cold load ~3319 ms → warm ~1 ms), while generation throughput remains
Ollama's own CPU inference speed (9.16 tok/s in the 48-token benchmark).

## Sequential A/B and CPU tuning results (2026-12-23)

- A/B alternating sequential test (A = direct Ollama API, B = TetraMesh
  `/api/ollama/generate` with TetraKernel 0.1.0 loaded), 5 runs each:
  median A **8.246 tok/s** (range 6.02–13.00), median B **8.636 tok/s**
  (range 8.47–12.12), ratio 1.047×, paired differences mixed. The difference
  is within run-to-run variability; **no inference acceleration from
  TetraKernel/TetraMesh is demonstrated**.
- CPU thread sweep (`num_thread` 1/2/4/6/8): 4.26 / 7.00 / 9.72 / 9.76 /
  6.13 tok/s. 4–6 threads are tied near optimal; 8 threads (hyperthreading)
  is ~37% slower. `num_batch` 128/256/512: 8.87 / 9.05 / 8.77 tok/s (small,
  within noise). Default Ollama (4 threads) is already near-optimal.
- Android feasibility (SM-S901W): arm64-v8a, ~2.23 GB available RAM; Termux
  and AnythingLLM installed, but no Ollama/llama.cpp runtime, no `gemma2:2b`
  model file, and no authenticated inference endpoint. TetraMesh Android
  worker only executes deterministic allowlisted operations. Android
  inference and distributed inference were not simulated or claimed.
- Full details are recorded in `docs/benchmarks.md`.

## Distributed inference analysis

Two distinct problems:

- **A. Routing complete inference requests to independent workers.** Feasible
  with an HTTP coordinator/proxy in front of multiple Ollama-compatible
  endpoints (local + remote PCs with Ollama/llama.cpp). The Android phone
  cannot currently participate because it has no Ollama/llama.cpp runtime or
  `gemma2:2b` model installed. Implementing routing requires: endpoint registry,
  health/RTT checks, queueing, timeout/retry, and honest per-worker tok/s
  accounting. Not simulated as Android inference.
- **B. Splitting one inference computation across devices.** Requires
  llama.cpp/ggml distributed tensor/pipeline parallelism or model sharding and
  low-latency interconnects; out of scope for the current TMP job protocol and
  not implemented.

## Multi-endpoint request routing (implemented, 2026-12-23)

`crates/tetramesh-desktop/src/ollama_router.rs` implements an isolated
multi-endpoint router for **complete** inference requests across
Ollama-compatible HTTP endpoints. It does not shard models, split a single
inference computation, accelerate inference kernels, or modify TetraKernel,
the system Ollama service, model files, or the Android runtime.

### Configuration

- `TETRAMESH_OLLAMA_ENDPOINTS` — comma-separated `name=url` or `url` entries
  (defaults to `TETRAMESH_OLLAMA_ENDPOINT` or `http://127.0.0.1:11434`,
  registered as `local`). Duplicate URLs are ignored (first wins).
- `TETRAMESH_OLLAMA_ROUTING` — `latency` (default; healthy endpoints sorted by
  measured probe RTT), `round_robin`, or `ordered`.
- `TETRAMESH_OLLAMA_MAX_CONCURRENCY` — per-endpoint in-flight limit (default 1,
  clamped 1..64).
- `TETRAMESH_OLLAMA_QUEUE_TIMEOUT_SECS` — bounded wait for a busy endpoint
  concurrency slot (default 30 s, clamped 1..3600).
- `TETRAMESH_OLLAMA_ATTEMPT_TIMEOUT_SECS` — per-endpoint generation timeout
  (default 300 s, clamped 1..3600).
- `TETRAMESH_OLLAMA_CONNECT_TIMEOUT_MS` — TCP connect timeout (default 500 ms,
  clamped 50..10000).
- `TETRAMESH_OLLAMA_PROBE_TTL_MS` — health/RTT cache lifetime (default 10 s,
  clamped 100..300000).

### Behavior and measured accounting

- Health and RTT are measured with `GET /api/tags` and cached for the probe
  TTL. Endpoints that fail generation are marked unhealthy; each configured
  endpoint is attempted at most once per request with a bounded timeout.
- Idle healthy endpoints are preferred; concurrent requests queue per endpoint
  on a bounded condvar wait before the attempt is recorded as timed out.
- Per-endpoint `attempts`, `successes`, `failures`, `eval_tokens`, and
  `eval_duration_ms` are updated only from real attempts and Ollama response
  metadata. `measured_tokens_per_sec` is derived from those sums and stays
  `null` until positive measured samples exist; queue timeouts and errors are
  recorded, never reported as speedups.
- Token-gated launcher endpoints:
  - `GET /api/ollama/endpoints` — cached endpoint status/stats and routing mode.
  - `POST /api/ollama/probe` — measured probe of every configured endpoint.
  - `POST /api/ollama/generate` — routes the request; the Ollama response is
    augmented with `tetramesh_route` (chosen endpoint, attempts, measured wall
    time and measured tok/s).
- The embedded PhaseLink dashboard Advanced panel lists endpoint health/RTT,
  measured tok/s and success/attempt counts, with a **Probe endpoints** button.

### Verification

Isolated module test run (the exact `ollama.rs` + `ollama_router.rs` sources):
**14 passed, 0 failed** — 10 router tests (registry parsing/fallback, measured
probe RTT/health, fastest-endpoint routing, HTTP-error failover, timeout
failover, all-endpoints-failed error, round-robin rotation, per-endpoint queue
serialization, no fabricated eval metadata) plus the 4 existing adapter tests.
No multi-endpoint real inference benchmark is claimed; only loopback mock
servers were exercised for routing tests.

## Focused TetraKernel modification proposal (not applied)

If real kernel-level inference acceleration is later desired, it requires a
separate approved change. Candidate approach:

1. **Exact files requiring modification**
   - TetraKernel source tree (desktop C source is not present under
     `Tetra/tetra_kernel` in this workspace; only Android source/images are):
     `include/tetrakernel.h`, `src/tetrakernel.c`, and a new isolated
     `src/tetrakernel_ggml.c` (or a separate shim library outside TetraKernel).
   - TetraMesh wrapper: `crates/tetramesh-runtime/src/tetrakernel.rs` if new
     ABI symbols are added.
2. **Expected benefit**
   - Potentially measurable acceleration only if a real ggml/llama.cpp hot path
     is replaced (e.g., batch copy/XOR or memory pooling). Current evidence
     does not predict a speedup; must be benchmarked before claiming one.
3. **Technical mechanism**
   - Build a separate ggml backend/kernel adapter or a narrowly scoped
     interposition shim that calls TetraKernel primitives for a profiled
     bottleneck (candidate: temporary buffer allocation/reuse or batch copy).
     Prefer an isolated adapter over editing Ollama binaries.
4. **Compatibility risks**
   - ABI/version changes require updating `EXPECTED_TETRAKERNEL_VERSION`;
     mismatch could break existing TetraMesh kernel integration. Interposing
     allocator/memory functions risks crashes/corruption in Ollama/Go/ggml.
   - System Ollama runs as a different user/service; do not modify it without
     explicit approval.
5. **Required tests**
   - Unit/ABI tests for any new symbols; kill-switch (`TK_DISABLE=1`,
     `TK_ENABLE=0`) fallback; isolated benchmark vs baseline with identical
     model/prompt/threads; checksum/response correctness; repeated warm runs;
     no regression in TetraMesh allowlisted workloads.
6. **Rollback procedure**
   - Keep backup of modified files; revert the isolated adapter and any ABI
     changes; rebuild/install previous `libtetrakernel.so`; verify
     `--print-kernel` and existing TetraMesh tests. No changes were made in
     this session, so rollback is currently a no-op.
