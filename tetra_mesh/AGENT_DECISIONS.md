# TetraMesh — Agent Decisions

_Last updated: 2026-12-23_

## ADR-M8-01: Binary formats for linear-algebra operations

The MVP operations operate on raw input buffers (no filesystem/network, Section 36.5). We define deterministic little-endian formats:

- `matrix_mul`: `[rows: u32 LE][inner: u32 LE][cols: u32 LE][A: rows*inner f64 LE][B: inner*cols f64 LE]` → `[C: rows*cols f64 LE]`.
- `matrix_add`: `[rows: u32 LE][cols: u32 LE][A: rows*cols f64 LE][B: rows*cols f64 LE]` → `[C: rows*cols f64 LE]`.
- `vector_dot`: `[len: u32 LE][a: len f64 LE][b: len f64 LE]` → `[scalar f64 LE]`.
- `vector_norm`: `[len: u32 LE][v: len f64 LE]` → `[norm f64 LE]`.
- `sha256_batch`: repeated `[len: u32 LE][bytes]` records → concatenated 32-byte SHA-256 digests.
- `blake3`: raw bytes → 32-byte BLAKE3 digest.

All operations enforce the executor's input-size ceiling and validate exact input length (reject malformed input with `JobError::InvalidInput`).

## ADR-M8-02: QR pairing payload carries the full certificate DER

Section 31.2 requires the QR to contain device ID, certificate fingerprint, optional IP, port. Because pinning requires the actual self-signed certificate (no CA, Section 36.3), the QR payload also carries the certificate DER (base64). On scan, the fingerprint is recomputed from the DER and must match the advertised fingerprint; then the certificate is pinned in `TrustStore`. This keeps pairing self-contained and tamper-evident.

## ADR-M8-03: Reuse TMP over TLS for remote dispatch

Remote dispatch uses the existing TMP message vocabulary (`Hello`/`HelloAck`, `CapabilitiesRequest`/`Response`, `JobSubmit`/`JobAccept`/`JobResult`/`JobReject`, `Heartbeat`/`Ack`, `Goodbye`, `Error`) over length-prefixed MessagePack frames on a TLS 1.3 mutually-authenticated stream. No new transport protocol is invented. Both USB (ADB forward = localhost TCP) and Wi-Fi use the same `TmpClient`/`TmpServer` channel.

## ADR-M8-04: Worker network role lives in the Android crate, coordinator in desktop

`AndroidWorkerApp` gains an identity, trust store, pairing methods, and a TLS/TMP listener that reuses its existing allowlist + resource guards + executor. `DesktopApp` gains an identity, trust store, pairing methods, and a remote worker client that registers negotiated capabilities with `PhaseLinkScheduler` and dispatches jobs.

## ADR-M8-05: Measured speedup only

When a job executes remotely, the coordinator also measures a local reference execution of the same operation+input on the same machine and computes `speedup = local_wall_time / distributed_wall_time` from independently measured wall-clock timestamps (Section 1.6, 38.7). No estimate is recorded as a measurement. Local-only jobs continue to report speedup 1.0 (same measured baseline).

## ADR-M8-06: Explicit execution mode is carried in scheduler queue entry

The core `Job` model is left unchanged to avoid a wire/API break. `PhaseLinkScheduler::submit_job_with_mode(job, mode)` stores the mode alongside the queue entry; `submit_job` remains `Auto`. `DesktopApp::submit_job` uses the form's `execution_mode`.

## ADR-M8-07: Physical-device E2E verified through real-TLS loopback harness

No Android device/ADB/NDK is present in this environment. We implement the complete path and verify it end-to-end with a host-side integration test running the real desktop coordinator and the real Android worker backend over real rustls mutual-TLS on localhost. Physical-device execution remains a documented blocker.

## ADR-M8-08: Exact-pin rustls verifiers instead of CA chain validation

Pinned peers are self-signed end-entity certificates (`rcgen` default non-CA), so `RootCertStore`/`AllowAnyAuthenticatedClient` chain validation is semantically wrong and rejects valid pinned peers. We enable rustls `dangerous_configuration` to supply custom `ServerCertVerifier`/`ClientCertVerifier` implementations that accept only exact SHA-256 fingerprint matches against the pinned trust store. TLS 1.3 handshake signature verification still uses rustls' default signature checks; no security check is disabled.

## ADR-M8-09: TMP `AuthenticateAck` signature field

Mutual TLS certificate pinning already authenticates the peer before any TMP message. The worker's `AuthenticateAck`/`CapabilitiesResponse` `signature` field currently carries this device's certificate fingerprint bytes for audit/correlation rather than a separate Ed25519 TMP signature. A dedicated TMP nonce signature can be added later without changing the wire format.

## ADR-M8-10: Remote resource fields stay Option where unmeasured

`RemoteResourceSnapshot::cpu_available_pct` and `network_throughput_bytes_s` were changed to `Option<T>` (TS `number | null`) so the dashboard renders `Unknown` until a real measurement exists (Section 26.2 rule 1). Memory availability and RTT come from real worker capability samples and a measured capability round-trip.

## ADR-M9-01: TMP replay protection via monotonic sequence binding

`TmpChannel::receive` enforces TMP version 1, recipient = local device, session id = channel session, and `sequence_number == expected` (incrementing). Replayed/duplicate or gap sequences return `TransportError::ProtocolError` and the connection is closed. Initial server-side Hello is allowed to establish the coordinator session id before binding checks. No retransmission/ack window is implemented yet; retries would require an explicit sequence ack design.

## ADR-M9-02: Bounded decompression and message size

Codec rejects encoded/decoded payloads over 64 MiB and inflates zlib with `Read::take(MAX_DECOMPRESSED_BYTES + 1)` to detect zip bombs without unbounded allocation. `decompress_then_decode_with_limit` allows testing tighter limits.

## ADR-M9-03: Budget enforcement at worker boundary

Worker `run_job_with_budget` rejects input exceeding `resource_budget.memory_bytes`, CPU elapsed exceeding `cpu_time_ms`, and output exceeding `output_size_bytes`. Desktop derives budgets from the workload registry profile and re-checks result size.

## ADR-M10-01: M10 operation binary formats

- `tensor_reshape`: `[old_rank u32][old_dims u32...][new_rank u32][new_dims u32...][f64 data]` → `[new_rank u32][new_dims...][f64 data]`; element counts must match.
- `tensor_slice`: `[rank u32][dims...][starts...][ends(exclusive)...][f64 data]` → `[rank u32][out_dims...][f64 data]`; row-major hyper-rectangle.
- `normalize_minmax` / `normalize_zscore` / `tensor_normalize`: `[len u32][f64 data]` → same; constant/zero-norm inputs map to zeros; non-finite inputs rejected.
- `image_resize`: `[src_w,src_h,dst_w,dst_h,channels u32][pixels]` → `[dst_w,dst_h,channels u32][pixels]`; nearest-neighbour integer mapping.
- `image_filter`: `[width,height,channels,filter_id u32][pixels]` → `[width,height,channels u32][pixels]`; filter 0 grayscale (luma `(77r+150g+29b)/256`), 1 invert, 2 3×3 box blur with clamped edges.

## ADR-M11-01: TetraKernel dynamic loading via libc dlopen

The sibling `tetra_kernel` C ABI (header inspected) differs from the architecture's illustrative pseudo-API: actual exports are `tk_arena_init/fini/telemetry`, `tk_ring_create/attach/detach/push/pop/telemetry`, `tk_memo_*`, `tk_coalesce_*`, `tk_batch_copy`, `tk_batch_xor_transform`, `tk_has_avx2`, `tk_telemetry_snapshot`, `tk_version`, `tk_version_tuple`. We bind exactly those symbols with `#[repr(C)]` telemetry structs and use `dlopen/dlsym/dlclose` via cached `libc` rather than adding an uncached crate. Kill-switch is checked before load; version `0.1.0` and telemetry snapshot are validated; failures always fall back to software. Executor memoisation uses a BLAKE3 content key (operation + NUL + input) and silently falls back on any error.

## ADR-M12-01: Procfs telemetry, honest fallback

Local desktop telemetry reads real Linux procfs counters and computes deltas between samples; non-Linux platforms report zero/unmeasured rather than fabricating values. CPU core slots reflect actual available parallelism (clamped 1..16); job slots scale with cores (4..8).

## ADR-M12-02: Recovery history mapping

Dashboard `RecoveryHistoryEntry` is derived from the runtime `RecoveryManager::handle_failure` audit entry (class/source/strategy/outcome), bounded to 100 entries, newest first. Failure reasons are mapped to `JobError` variants for classification; success calls `RecoveryManager::record_success`.

## ADR-TETRA-01: Genuine Tetra-Lang compiler integration at build time

`resources/tetramesh_tetra_phase.tetra` is compiled by the unmodified sibling `tetra` crate (path build-dependency) in `tetramesh-core/build.rs`; generated Rust is stripped of crate-level inner attributes and included inside `tetra_lang::generated` with public wrappers appended. Only the compiler-supported green subset is used (phase builtins, fold_scalar/unfold_scalar/folded_observe, labeled superpose); generated code is self-contained and thread-local. `TetraPhaseRuntime` maps phases 0–9 and enforces phase-bound unfold via explicit `PhaseMismatch`. Fold is opaque XOR mixing, not encryption; TLS remains the security boundary. Desktop and Android both exercise the generated code in real job flow. Architecture updated by insertion only (Section 4.8 + Revision 2.10) with backups retained.

## ADR-M8-11: Worker TLS config built per accepted connection

`start_worker_server` rebuilds `TlsConfig` from the worker's current identity/trust store for each accepted connection. Pairing a new coordinator takes effect immediately without restarting the listener; unpaired clients are rejected at the TLS handshake.

## ADR-M13-01: AI preprocessing binary formats

- `image_to_tensor`: input `[w u32][h u32][channels u32][HWC pixels]`; output `[rank=3 u32][channels u32][height u32][width u32][f64 CHW data]` with each byte scaled as `byte / 255.0`.
- `tokenize_text`: input `[mode u32][text bytes]`; mode 0 splits on ASCII whitespace, mode 1 performs deterministic byte-pair merges (most frequent pair, lexicographic tie-break, max 64 merges); output `[count u32][len u32][bytes]...`.

## ADR-M14-01: Augmentation and padding formats

- `augment_image`: input `[w,h,c,op,p0,p1,p2,p3 u32][pixels]` (32-byte header); ops 0=hflip, 1=vflip, 2=rot180, 3=rot90-cw, 4=crop(x,y,w,h); output `[out_w,out_h,channels u32][pixels]`.
- `batch_pad`: input `[batch,max_len u32][pad f64][len u32][f64...]...`; output `[batch,max_len u32][f64 batch*max_len]` left-aligned, right-padded; non-finite values rejected.

## ADR-M14-02: Adaptive placement uses measured outcomes only

`PerformanceModel` stores EMA wall-clock times from completed jobs keyed by operation (local) and operation+worker (remote). Static registry estimates are blended with observed samples using weight `samples / (samples + 3)`; with no samples the static estimate is unchanged. Failed remote jobs update worker reliability via the WorkerRegistry but do not update the timing EMA. Entry count is bounded (512) with deterministic oldest-entry eviction. No estimates are fabricated.

## ADR-M14-03: Transport manager failover semantics

`TransportManager::connect` tries transports in configured preference order and records initial/fallback events. `failover` skips the failed transport, is disabled when `fallback_enabled=false`, and is bounded by `max_failover_attempts` (attempts counted on initiation; reset on successful `connect`). Health checks track missed heartbeats with a threshold of 3 and reset on healthy heartbeat; heartbeat interval 5s and timeout 15s match Section 32.4.

## ADR-M15-01: Multi-worker candidate scoring and distribution strategies

Admissible healthy workers are evaluated into `CandidateWorker` entries sorted by worker id; `score = speedup * 0.5 + capability_score * 0.3 + trust_score * 0.2` (trust = WorkerRegistry reliability). `BestWorker` picks highest score (tie-break speedup then lexicographically smallest id). `RoundRobin` cycles the sorted candidate list; `LeastLoaded` minimizes active_jobs (tie-break score); `DataLocal` prefers `job.assigned_worker`; `Custom` invokes a caller callback with fallback to BestWorker. Default max active workers is 8 (Section 34.3); `try_register_worker` rejects new workers beyond the limit and deregistration frees slots.

## ADR-M16-01: Host benchmark/fuzz harness without new external tools

`tetramesh-bench` uses only existing workspace dependencies and measures wall-clock times with `std::time::Instant`; `--quick` caps iterations at 1 and results are explicitly labelled smoke measurements (not full Section 38.3 min-sample suites). `tetramesh-fuzz` provides pure decoder target functions and a deterministic xorshift corpus instead of installing libfuzzer/cargo-fuzz. CI installs cargo-audit/NDK/tauri only in CI jobs; local environment gates remain blockers.

## ADR-TETRA-02: Accepted Tetra-Lang compiler improvements (P1–P6)

After explicit reviewer acceptance, applied targeted changes in the sibling `tetra` repo (backups in `/tmp/opencode/tetra_pre_apply_backup/`): self-contained transition declarations persist target phase with debug source assertion; remaining phase constructs lower to inline `mv_phase_*` helpers (`MvFolded<T>` for generic fold/unfold); `sincos_emitted` is per-generator; `RuntimeMode::{Embedded,External}` + `phase_runtime_source()`; `phase_has`/`phase_clear`/`phase_reset` builtins; standalone `rustc` compile tests and `for (item in collection)` parser fix. P7 diagnostics deferred.

## ADR-TETRA-03: TetraMesh lifecycle transitions use generated Tetra-Lang declarations

`resources/tetramesh_tetra_phase.tetra` declares all 18 validated lifecycle transitions. `DesktopApp::advance_phase` validates with the Rust phase engine then calls `TetraPhaseRuntime::apply_lifecycle_transition` (which syncs source phase and invokes the generated transition function), with direct `enter_phase` fallback only if an edge is undeclared. Android worker clears phase-5 local slot after verification.

## ADR-TETRAKERNEL-01: Installed TetraKernel discovery and status

`default_library_paths` checks `TETRAMESH_TETRAKERNEL_PATH`, `TK_LIB_PATH`, `~/.tetramesh`, `~/.local/lib/libtetrakernel.so`, `~/.local/share/tetramesh`, `/data/local/tmp`, and cwd. `TetraKernel::library_path()` is exposed and dashboard `TetrakernelStatus` reports availability/version/path/features/kill-switch. No TetraKernel source was modified.

## ADR-DESKTOP-01: Pure-Rust local launcher fallback + desktop integration

Because Tauri/WebKit/npm are unavailable on this host, `tetramesh-launcher` serves an embedded PhaseLink dashboard on `127.0.0.1` with a random per-launch token (constant-time compare), bounded requests, and the same pure-Rust backend commands. `scripts/install_desktop_integration.sh` installs user-level binary/wrapper/icon/desktop entries; wrapper sources `~/.local/etc/tetrakernel/env.conf`. Tauri remains primary when its toolchain is available.

## ADR-PYQT-01: Integrate TetraMesh into the installed PyQt6 TetraKernel app

`scripts/integrate_tkd_tetramesh.py` patches user-level `~/.local/bin/tkd` (backup retained) to add `TetraMeshClient`, a live TetraMesh × TetraKernel dashboard panel, tray action, and mesh-overlay icon. The PyQt app owns the launcher subprocess and terminates it on quit; no sudo or TetraKernel source changes are required.

## ADR-ANDROID-01: TetraMesh Android APK with integrated TetraKernel, QR/key/USB pairing, autopilot

The APK is branded TetraMesh (`com.romainlabs.tetramesh`, v0.2.0) and bundles both `libtetramesh.so` and `libtetrakernel.so`. Pairing supports QR (display/scan with approved CAMERA permission), IP + pairing key/QR payload, and USB ADB auto-forward; Android auto-starts the listener on 15555 and shows a USB prompt to set up Wi-Fi/Bluetooth (BLE presence; BLE data transport remains pending). `BoostManager` applies TetraKernel warmup automatically and offers an advanced launchable-app selector; no cross-process injection or arbitrary code execution is performed (Architecture Sections 9.6, 15.4, 20.3 preserved).

## ADR-013: Native Tetra-Lang Integration Strategy

**Decision:** Compile `resources/tetramesh_tetra_phase.tetra` at build time through the Tetra-Lang compiler (`Parser::parse_program` → `TypeChecker::check_program` → `CodeGenerator::generate`) in `tetramesh-core/build.rs`, include the generated Rust in `tetramesh_core::tetra_lang`, expose only checked `TetraPhaseRuntime` wrappers, and use generated lifecycle transitions, phase-local memory, phase-bound fold/unfold handles, and labeled superpose from desktop/Android job flows. Keep Rust as the authoritative lifecycle validator and the implementation for TLS 1.3, transport, scheduling, workload execution, budgets, JNI, and UI; keep Rust fallbacks in place.

**Reasons:** The compiler-supported phase subset provides genuine lifecycle/fold/superpose semantics for TetraMesh's software orchestration model without rewriting working Rust systems. A narrow, build-time, repository-controlled `.tetra` source keeps the integration reproducible and auditable, while checked wrappers convert raw phase IDs into explicit `Phase` values and `FoldError::PhaseMismatch` diagnostics. Generated code is clearly separated in `OUT_DIR` and never hand-edited.

**Alternatives considered:** (a) Implementing the phase/fold/superpose logic purely in Rust — rejected because it would not exercise genuine Tetra-Lang compiler features; (b) rewriting runtime/transport/scheduler in Tetra — rejected because those require mature Rust/TLS/Android libraries and would regress reliability; (c) calling unsupported compiler syntax (`assert_phase` source form, runtime `Phase(n..m)` ranges, external `tetra_rt` type annotations) — rejected because the current compiler rejects or only partially supports them; (d) modifying Tetra-Lang again in this revision — rejected because the directive treats Tetra-Lang as read-only (prior accepted P1–P6 changes are documented in Revision 2.16 and left intact).

**Compatibility considerations:** Requires the sibling `tetra` crate at `../../..` as a Cargo build dependency and its current compiler API; generated code uses the embedded self-contained thread-local runtime; phase IDs 0–9 map to `tetramesh_core::Phase`; `phase_get()` is `u64` while `current_phase()` is `u32`; Android cross-compilation uses the same `build.rs`. Compiler drift is tracked as Risk R14. `scripts/verify_tetra_integration.sh` builds `tetra_c` in a temporary target directory so verification does not modify Tetra-Lang source.

**Security implications:** Generated fold/unfold is opaque phase-bound mixing, **not encryption**; TLS 1.3 mutual authentication and certificate pinning remain the confidentiality/integrity boundary. Phase-local state is thread-local application state, not a sandbox or hardware isolation. Only the repository-controlled `.tetra` file is compiled; no arbitrary code execution or workload allowlist changes are introduced. Generated-code warning allowances are scoped to the generated module.

**Verification:** `scripts/verify_tetra_integration.sh` compiles via `tetra_c`, compiles generated Rust with `rustc`, executes an assertion harness (`TETRA_VERIFY_OK`); `cargo test -p tetramesh-core` passes 5 tests including all 18 lifecycle edges and wrong-phase unfold rejection; `cargo test --workspace` passes 221 tests; architecture Appendix A and Section 45.9 record the verified capability table and limitations.

## ADR-ANDROID-02: USB auto-pairing, loopback control token, select-all targets and benchmarks

The Android app and desktop launcher complete USB pairing automatically over an authorized ADB connection: desktop maps `adb reverse tcp:15557 → launcher_port` and `adb forward tcp:15555/15556`, while the phone polls the desktop's public pairing envelope on loopback 15557 and re-pins whenever the desktop certificate fingerprint changes (desktop identities are per-launch). Loopback cleartext is restricted by `network_security_config.xml` to `127.0.0.1`/`localhost`; the phone uses a raw HTTP/1.0 socket to avoid OkHttp keep-alive failures. `/api/pairing_public` includes a per-launch `control_token` scoped solely to `POST /api/peer_boost`, which performs only the fixed allowlisted TetraKernel warmup + 1 MiB benchmark (no arbitrary commands, no remote code execution). QR codes use ECC L with a 4-module quiet zone and larger displays. Boost targets unify launchable applications (Select all/Clear), accessible running processes, and four allowlisted workload profiles (worker, AI/Ollama, terminal/VSCode, browser/media); autopilot respects its toggle. Benchmarks measure deterministic TetraKernel arena ops (phone) and 1 MiB transform (laptop) before/after boost; cross-process app injection remains explicitly out of scope without root/Shizuku.

## ADR-OLLAMA-01: Multi-endpoint complete-request Ollama routing

**Decision:** Add an isolated `tetramesh-desktop::ollama_router` module that routes **complete** Ollama `/api/generate` requests across an environment-configured registry of Ollama-compatible endpoints (`TETRAMESH_OLLAMA_ENDPOINTS` as comma-separated `name=url`/`url`, falling back to `TETRAMESH_OLLAMA_ENDPOINT` or `http://127.0.0.1:11434` as `local`). Endpoint health and RTT are measured with `GET /api/tags` and cached for a TTL; routing strategies are `latency` (default), `round_robin`, and `ordered`, preferring idle healthy endpoints. Each endpoint enforces a bounded concurrency slot queue (`TETRAMESH_OLLAMA_MAX_CONCURRENCY`, default 1; bounded condvar wait `TETRAMESH_OLLAMA_QUEUE_TIMEOUT_SECS`, default 30 s). Each endpoint is attempted at most once per request with bounded connect/attempt timeouts; failures mark the endpoint unhealthy and fail over to the next candidate. Per-endpoint stats record attempts/successes/failures and cumulative `eval_tokens`/`eval_duration_ms` from Ollama response metadata; `measured_tokens_per_sec` is computed only from positive measured samples and otherwise stays `null`. The launcher exposes token-gated `GET /api/ollama/endpoints`, `POST /api/ollama/probe`, and routed `POST /api/ollama/generate` (response includes `tetramesh_route` metadata); the embedded dashboard shows endpoint status/stats with a probe button.

**Reasons:** The existing adapter only warmed a single endpoint; routing complete requests to independent local/remote Ollama-compatible endpoints is feasible without touching inference kernels, TetraKernel, system Ollama, model files, or Android. Measured RTT/health and per-endpoint accounting keep placement honest and observable; unmeasured values remain `null`.

**Alternatives considered:** (a) Model/tensor sharding or llama.cpp distributed inference — out of scope for the current TMP job protocol and not implemented; (b) modifying TetraKernel/Ollama via interposition — requires separate approval and has no demonstrated kernel hook; (c) claiming Android inference — Android has no Ollama/llama.cpp runtime or model installed and remains unsupported.

**Security/compatibility:** Endpoints are operator-configured environment values; no arbitrary remote code execution or service changes are introduced. The launcher API remains loopback-only and per-launch-token gated. Existing `TETRAMESH_OLLAMA_ENDPOINT` and `ollama::warm_default_if_available` behavior are preserved for Boost Both. No TetraKernel, Tetra-Lang, system Ollama, or Android runtime files were modified.

**Verification:** 10 router tests (mock HTTP servers) + 4 existing adapter tests = 14 passed in isolated module run; live launcher smoke with two mock endpoints returned `ROUTER_SMOKE_OK`; full workspace tests 271 passed; clippy clean; architecture Section 25.10 / Section 45.10 / Revision 2.21 recorded with backup.
