# TetraMesh Development Checkpoint

_Last updated: 2026-12-23_

## Current task
TetraMesh real acceleration engine: reproducible benchmarks, large remote workload verification, TMP serialization optimization, scheduler measured-RTT routing, Ollama/llama.cpp audit, and isolated Ollama warm/keep-alive adapter.

## Completed in this session
- **TMP serialization optimization**: `crates/tetramesh-transport/src/tmp/codec.rs` now serializes message bodies by reference (no multi-MiB body clone); `framing.rs` writes length prefix + payload directly (no combined copy). Added large 4 MiB JobSubmit roundtrip and framing tests.
- **Large remote workload verification**: added `desktop_dispatches_large_512_matrix_mul_to_android_worker` e2e test; verified 256×256 and 512×512 remote jobs on SM-S901W (512 worker wall 183 ms, checksum verified). Earlier "timeout" was an O(n²) benchmark-client bytes concatenation bug, not TetraMesh.
- **Scheduler**: measured worker RTT is recorded on connect and fed into cost model (`network_latency_ms` now affects remote cost); added latency recommendation test.
- **Benchmark harness**:
  - Extended `crates/tetramesh-bench` with `bm_matrix_mul_512`, `bm_tmp_job_512_encode`, `bm_tmp_job_512_decode`.
  - Added `crates/tetramesh-desktop/examples/remote_bench.rs` (real mutual-TLS loopback breakdown).
  - Added `scripts/benchmark_suite.py` (remote phone + deterministic multi-run Ollama benchmark with RSS/CPU sampling).
  - Recorded measured results in `docs/benchmarks.md`.
- **Ollama/llama.cpp investigation**: documented in `docs/ollama_integration.md`; isolated HTTP warm/keep-alive adapter added in `crates/tetramesh-desktop/src/ollama.rs` with mock-server tests and integrated into `Boost Both` (no system Ollama/service/model changes; no TetraKernel modifications).
- **Android APK Simple Mode** (earlier this session): Simple Mode home, 3 honest transport toggles, Auto-Boost Phone/PC, Advanced drawer, honest benchmark labels; built and installed on SM-S901W (signing cert unchanged: `4552909c9c3f88c4ab588a17cd63652ff5e8889a4da4af9de71e49814e6800d9`).
- **Desktop Simple Mode** (earlier this session): Simple Mode launcher UI, master Auto-Boost & Share / Pause Sharing, Boost Both, persisted trusted pairings, warmup honesty labels, Tauri React Simple Mode, PyQt telemetry relabeling.

## Latest verification (phone reconnected, 2026-12-23)
- SM-S901W reconnected over USB; Simple Mode reported 14 cores, ~13.6 GiB available, RTT 52.13 ms.
- Remote 512×512 matrix_mul: worker exec 53 ms, remote wall 363 ms, overhead 310 ms, speedup 0.1695×, checksum verified.
- Remote SHA-256 1 MiB: worker exec 3 ms, remote wall 50 ms, speedup 0.1064×, checksum verified.
- Auto 64×64 matrix_mul stayed local (speedup 1.0×).
- Boost Both: desktop 1.21× local transform timing only; Ollama warm load 0.6 ms/total 1053.1 ms/14.4 tok/s; phone warmed 44.9 ms.
- Ollama 5-run median: 6398.0 ms wall, 7.98 tok/s, peak RSS ~2.03 GiB, ~398% CPU.
- Results appended to `docs/benchmarks.md`.

## AI inference optimization + Tetra benchmark audit (latest, 2026-12-23)
- Sequential alternating A/B (`scripts/benchmark_inference.py`): A direct Ollama median 8.246 tok/s, B via TetraMesh adapter with TetraKernel median 8.636 tok/s; variability 6.02–13.00 vs 8.47–12.12 tok/s; paired diffs mixed; **no proven TetraKernel inference speedup** (adapter is HTTP/warmup only).
- CPU thread sweep: 1=4.26, 2=7.00, 4=9.72, 6=9.76, 8=6.13 tok/s; 4–6 threads optimal, 8 threads slower. Batch 128/256/512 = 8.87/9.05/8.77 tok/s (within noise).
- Added authenticated `/api/ollama/generate` passthrough + `ollama::generate_model` with mock test; installed updated desktop launcher.
- Android feasibility: SM-S901W arm64, ~2.23 GB available; Termux/AnythingLLM present, no Ollama/llama.cpp runtime/model/authenticated inference endpoint; not simulated.
- Tetra benchmark audit (`docs/tetra_benchmark_audit.md`): most Tetra vs C/Rust variants are non-equivalent work and use different flags/iterations; controlled reproduction and compiler-elimination artifacts documented. Verified useful optimization: blocked/tiled matrix_mul integrated in `tetramesh-runtime/src/executor.rs` (bit-identical test; isolated 1024×1024 microbench ~2.42×; bench mean 430.75 ms vs prior 867.71 ms under varying host load).
- No Tetra-Lang or TetraKernel internals modified; original Tetra benchmark results untouched.

## Tests executed (current)
- `cargo test -p tetramesh-transport -p tetramesh-scheduler -j 4` — PASS (47 + 49).
- `cargo test -p tetramesh-desktop -j 4` — PASS (38 unit + 3 launcher + 5 e2e).
- `cargo clippy -p tetramesh-transport -p tetramesh-scheduler -p tetramesh-desktop -p tetramesh-bench --all-targets -j 4 -- -D warnings` — PASS (TetraMesh crates clean; sibling `tetra` emits pre-existing warnings).
- `cargo run --release -p tetramesh-bench -- --iterations 5` — PASS (results in `docs/benchmarks.md`).
- `TK_DISABLE=1 cargo run --release -p tetramesh-desktop --example remote_bench` — PASS.
- `python3 scripts/benchmark_suite.py --ollama-runs 5` — PASS (results in `docs/benchmarks.md`).
- Full workspace test re-run pending after final doc updates.

## Known limitations / blockers
- Phone disconnected by user during session; device-dependent tests require reconnecting SM-S901W over USB.
- Ollama inference is not accelerated by TetraKernel today: no ggml/memcpy hooks; Android has no Ollama/llama.cpp runtime/model for distributed inference. Do not claim phone/Ollama acceleration.
- `cargo-audit` not installed; desktop npm/Tauri bundle not built (no node_modules).
- No TetraKernel internals were modified.

## Next planned task
- Reconnect SM-S901W and re-run `scripts/benchmark_suite.py --remote` for fresh device baseline.
- If approved, implement independent Ollama request routing (multiple Ollama endpoints) and/or focused llama.cpp/TetraKernel integration proposal.

---

## Remote CPU/resource monitoring (implemented, 2026-12-23, Architecture Revision 2.22)

### Implemented
- **Telemetry protocol (TMP):** extended `ResourceMetrics` with optional, backward-compatible (`#[serde(default)]`) fields: aggregate/per-core CPU %, total/available/utilisation memory, network RX/TX rates, battery, thermal state, temperature °C, active/completed/failed jobs, cumulative execution time. Missing fields decode as `None`/empty; no fabrication.
- **Android sampler (`crates/tetramesh-android/src/telemetry.rs`):** permission-free `/proc/stat` aggregate/per-core delta utilisation, `/proc/meminfo`, `/proc/net/dev`, best-effort `/sys/class/thermal/thermal_zone*/temp`, plus Kotlin public `ACTION_BATTERY_CHANGED` battery temperature fallback (`ResourceReading.temperature_c`). No root, no Shizuku, no new permissions; restricted sources report unavailable honestly.
- **Coordinator (`crates/tetramesh-desktop/src/remote_telemetry.rs`, `app.rs`):**
  - connect automatically requests `ResourceRequest` after capability exchange;
  - bounded polling every 2 s (`REMOTE_TELEMETRY_INTERVAL_MS`) with 1.5 s timeout, skipped for busy channels and paused sharing; wired into launcher loop and Tauri `telemetry_poll_loop`;
  - sanitises/clamps all telemetry (finite percentages 0–100, per-core ≤256, memory reconciliation, rates ≥0 finite, battery ≤100, temperature −40..150 °C);
  - per-device snapshot tracks device name/id, transport, online/worker status, arch, reported logical CPUs, aggregate/per-core CPU, memory total/available/utilisation, current/completed jobs, worker execution time, RTT, measured throughput, temperature, battery/thermal, reliability;
  - disconnect/transport failure marks offline, deregisters scheduler worker, clears active CPU graphs, preserves historical counters/memory, recomputes cluster totals; reconnect restores online and preserves history; worker disappearance during a job marks offline;
  - `ClusterSummary` separates local logical CPUs, remote logical CPUs, total reported cluster resources, connected devices, available worker capacity, active distributed jobs, local/remote/total memory;
  - WorkerServer shutdown aborts active connection tasks so disappearance is realistic.
- **UI:**
  - embedded launcher Simple Mode + Advanced and React mirror add **TETRAMESH REMOTE RESOURCES** with **LOCAL RESOURCES / REMOTE RESOURCES / CLUSTER SUMMARY**; per-device aggregate/per-core bars, memory/job/RTT/throughput/temperature fields; offline cards remove active graphs; existing Simple Mode/controls preserved;
  - optional pure-Rust tray model (`TrayStatus`/`TrayMenu::from_status`) shows sharing/workers/active remote jobs/connection status and Open/Pause/Resume actions; no new dependencies and no interference with other tray apps;
  - rebuilt release launcher installed to `~/.local/lib/tetramesh/tetramesh-launcher` (3,901,248 bytes) so the installed `tetramesh` wrapper serves the new panel.
- **Android build:** Kotlin DTO + `ResourceProtectionManager` battery-temperature broadcast added; arm64 `libtetramesh.so` cross-built with NDK 26.1 (`jni-bridge`), `TetraMesh-debug.apk` rebuilt (24,179,503 bytes, SHA-256 `2156290177773093def87bce22e51cb2fe8579a0e03e851d2b921e4b6898898e`).
- **Architecture:** Section 29.6 (protocol, CPU calculation, sampling interval, Android limitations, UI, security, tests), Section 25.11, Section 14.3 telemetry note, ADR-MONITOR-01, Section 45.11, Revision 2.22; backup `docs/architecture_backups/Tetra_Mesh__Architecture.backup_20261223_132844.md` (SHA-256 `13264b09aa01a0e5c1324890b2e0eafcc9dad0ee2102c39f746b1e6d27a2c5be`); `validate_architecture.py` passes.

### Verification (executed)
- `cargo test --workspace -j 4 --no-fail-fast` — **271 passed, 0 failed** (transport 51, runtime 41, scheduler 47, android 51, desktop 59 + launcher 3 + E2E 11, core 5, fuzz 3).
- New coverage: trusted telemetry + CPU/memory bounds, unknown/unpaired worker rejection, disconnection, reconnection, multiple workers, sharing paused/resumed, disappearance during active jobs, Android parser/sampler bounds, coordinator missing/invalid telemetry, tray status/actions.
- `cargo clippy --workspace --all-targets -j 4 -- -D warnings` — TetraMesh crates clean (sibling `tetra` emits pre-existing warnings).
- `cargo build --workspace --release -j 4` — PASS.
- Embedded UI: Node `--check` on extracted JS PASS; headless Chrome DOM smoke rendered TETRAMESH REMOTE RESOURCES / LOCAL RESOURCES / REMOTE RESOURCES / CLUSTER SUMMARY; launcher `/api/state` returned cluster summary.
- Android: `cargo build -p tetramesh-android --target aarch64-linux-android --release --features jni-bridge` PASS; `./gradlew assembleDebug --no-daemon` PASS.

### Pending / limitations
- **Physical SM-S901W telemetry verification pending:** `adb devices` empty throughout this revision; live on-device per-core CPU/temperature/memory/APK smoke remains pending reconnection. No fabricated device results claimed.
- Android/SELinux may restrict `/proc/stat`, `/proc/net/dev`, or thermal sysfs on some devices; UI honestly shows `Unknown`/`Unavailable` and aggregate-only when per-core is unavailable.
- No Linux kernel, `/proc/cpuinfo`, CPU hotplug, TetraKernel internals, or Tetra-Lang compiler internals modified; no Linux-local representation of remote CPU cores.

## Continuation update (2026-12-23, later)

### Implemented in this continuation
- **Independent multi-endpoint Ollama request routing** (complete requests only; no model sharding, no kernel acceleration, no TetraKernel/Ollama-service/Android changes):
  - `crates/tetramesh-desktop/src/ollama_router.rs`: env endpoint registry, measured `/api/tags` health/RTT with TTL cache, `latency`/`round_robin`/`ordered` routing, bounded per-endpoint concurrency queue, bounded connect/attempt timeout + failover, measured per-endpoint tok/s accounting.
  - Launcher token-gated endpoints: `GET /api/ollama/endpoints`, `POST /api/ollama/probe`, routed `POST /api/ollama/generate` (adds `tetramesh_route` metadata); embedded Advanced panel shows endpoint health/RTT/tok/s + Probe button.
  - 10 router mock-server tests + 4 existing adapter tests (14 pass in isolated module run); live launcher smoke `ROUTER_SMOKE_OK`; no system Ollama/network calls in tests (mock loopback servers only).
- **Architecture Revision 2.21**: Section 25.10, ADR-OLLAMA-01, Section 45.10, backup `docs/architecture_backups/Tetra_Mesh__Architecture.backup_20261223_125855.md` (SHA-256 `46344887e1b4891a0c5da7ce090c9be2854345dc09ab017f7c69cc56d8f6a4ad`), `validate_architecture.py` passes.

### Verification executed in this continuation
- `cargo test --workspace -j 4` — **PASS, 271 passed, 0 failed** (transport 51, runtime 41, scheduler 47, android 51, desktop 59 + launcher 3 + E2E 11, core 5, fuzz 3).
- `cargo clippy -p tetramesh-transport -p tetramesh-scheduler -p tetramesh-desktop -p tetramesh-bench --all-targets -j 4 -- -D warnings` — TetraMesh crates clean (sibling `tetra` emits pre-existing warnings).
- `cargo run -q -p tetramesh-fuzz -- 10000` — 10,000 deterministic corpus iterations completed without panic.
- `TK_DISABLE=1 cargo run --release -p tetramesh-desktop --example remote_bench` — real mutual-TLS loopback `matrix_mul_512` and `sha256_1mb` completed with checksums verified (`matrix_mul_512` local median 55.607 ms, worker exec 55 ms, remote wall 130 ms, speedup 0.440×; `sha256_1mb` local median 5.640 ms, worker exec 5 ms, remote wall 15 ms, speedup 0.382×).
- `python3 scripts/validate_architecture.py` — PASS (Revision 2.21).
- `node --check` on extracted launcher UI script — PASS.

### Device status
- Samsung SM-S901W (`R3CT30DW0YE`) was connected at session start (ADB forwards `tcp:15555/15556`, reverse `tcp:15557`, installed `com.romainlabs.tetramesh` 0.2.0), then physically disconnected (`dmesg: usb 1-5: USB disconnect`; `adb devices` empty). Fresh on-device `scripts/benchmark_suite.py --remote` baseline and final APK sideload/smoke remain pending USB reconnection. No on-device claims are made for this continuation beyond host E2E/mock verification.
- Another agent concurrently added richer remote resource telemetry in transport/android/desktop; its changes were preserved and the workspace verification above was run after those changes compiled.

---

## Physical SM-S901W validation, combined benchmark and recovery (2026-12-23, Architecture Revision 2.23)

### Implemented
- **Combined distributed execution** (`crates/tetramesh-desktop/src/combined.rs`, `DesktopApp::submit_combined_job`): deterministic row-split `matrix_mul` (top half local, bottom half Android concurrently); uses existing scheduler/transport/executor; verifies half checksums + Tetra-Lang phase handle; assembles full output and compares bit-for-bit with local reference. Launcher endpoint `POST /api/submit_combined`.
- **Reproducible benchmark** (`DesktopApp::run_benchmark`, `BenchmarkReport`/`BenchmarkSample` in dashboard state): fresh deterministic seeded input per run (avoids memo-cache hits); local, remote (existing scheduler/TLS/TMP path), and combined modes; 3-run medians; separate local/remote/worker-exec/dispatch-transfer/verification/orchestration times; honest speedups; checksum + bit-identical verification; worker telemetry snapshot + timestamp. Launcher `GET/POST /api/benchmark`; Simple Mode + React `BenchmarkPanel` display active/completed/failed jobs, execution times, speedups, overheads, worker state, utilisation, timestamp.
- **Android 16 restricted-procfs fallbacks:** `/proc/stat` and `/proc/net/dev` are SELinux-denied to apps on SM-S901W. Added permission-free cpuidle-sysfs idle-delta per-core/aggregate CPU sampling (`crates/tetramesh-android/src/telemetry.rs`), TrafficStats cumulative network RX/TX fallback (preserved concurrent addition), and online CPU count from `/sys/devices/system/cpu/online` (8 logical CPUs). Snapshot now carries worker network RX/TX rates.
- **Scheduler live telemetry:** `update_worker_telemetry` updates capability snapshot thermal/battery/memory so thermal/battery/memory admission checks use current telemetry; cluster available capacity excludes throttled workers.
- **Automated physical validation script** `scripts/validate_physical_device.py`: confirms target serial/model before checks, verifies package/APK hash/arm64 native lib/worker service/listener, compares telemetry with Android memory/battery/thermal/online-CPU/proc diagnostics, runs benchmark via launcher, writes JSON report.
- **Failure/recovery tests:** combined/benchmark E2E, thermal-constrained capacity removal + explicit failure + recovery, disconnect-before-dispatch, mock worker drop after JobAccept, telemetry timeout/stops-responding offline handling, plus existing disconnect/reconnect/multi-worker tests. Mock-server tests are explicitly simulation-based; real-TLS tests use Android worker backend.

### Physical validation executed (SM-S901W `R3CT30DW0YE`, Android 16, arm64-v8a, USB)
- Target identity confirmed before install: Samsung SM-S901W, serial `R3CT30DW0YE`, device `r0q`, Android 16/SDK 36, arm64-v8a. Final rebuilt APK SHA-256 `cb7cfba242f3e1811bbcc18b05aff12b5b4e8c9d6750c168022e8485535e58fe` installed; installed package hash matched; worker service/pid/listener 15555 verified; native arm64 library present and TMP/TLS handshake/telemetry/jobs succeeded.
- Live telemetry (final APK): 8 logical CPUs; aggregate CPU 20.17% (cpuidle fallback; shell `/proc/stat` 5.75% at a different sample instant), 8 per-core values within 0–100%; MemTotal 7,571,677,184 B exact match `/proc/meminfo`; MemAvailable 2,260,930,560 B vs Android 2,260,901,888 B; memory utilisation 70.14%; battery 95% matched `dumpsys battery`; temperature 31.128 °C matched `thermal_zone0`; thermal state Normal; network RX/TX ~3,737/3,871 B/s via TrafficStats; RTT ~50 ms; cluster 8 local + 8 remote = 16 reported CPUs, 1 device, capacity 1.
- Distributed benchmark 512×512, 3-run median (final APK): local **44.97 ms**, remote wall **342.00 ms** (worker exec **44.00 ms**, dispatch/transfer overhead **298.00 ms**), combined **241.51 ms** (local half 28.88 ms, remote half wall 240.13 ms, worker exec 37.00 ms, verification 2.48 ms, orchestration overhead 1.38 ms); speedups remote **0.131×**, combined **0.186×**; remote checksum verified true and combined matched local bit-for-bit on all 3 runs. No acceleration claimed; USB/TMP overhead dominated. Earlier validation session measured 178.32/781.00/461.17 ms due to host-load variation; absolute timings are session-specific.
- Physical disconnect/recovery (final APK): `am force-stop` observed offline at ~0.26 s (CPU/per-core cleared, workers_connected 0, cluster remote devices/capacity 0, historical completed_jobs preserved 6), automatic reconnect at ~2.80 s restoring online/CPU/per-core/capacity with completed_jobs preserved 6.
- Reports: `/tmp/opencode/physical_validation_512.json`, `/tmp/opencode/physical_disconnect_recovery.json`, log `/tmp/opencode/physical_validation_512.log`.

### Verification executed
- `cargo test --workspace -j 4 --no-fail-fast` — **285 passed, 0 failed** (transport 51, runtime 41, scheduler 47, android 56, desktop 62 + launcher 3 + E2E 17, core 5, fuzz 3).
- `cargo clippy --workspace --all-targets -j 4 -- -D warnings` — TetraMesh crates clean (sibling `tetra` pre-existing warnings).
- `cargo build --workspace --release -j 4` — PASS.
- Android: arm64 `cargo build -p tetramesh-android --target aarch64-linux-android --release --features jni-bridge` PASS; `./gradlew assembleDebug --no-daemon` PASS; APK installed on confirmed target.
- Embedded UI JS `node --check` PASS; Python validation script `py_compile` PASS; live physical validation `PHYSICAL_VALIDATION_OK`.
- React/Tauri frontend bundle NOT built: `desktop/node_modules` absent (reported limitation; React mirror updated but not compiled/bundled).

### Architecture & docs
- Architecture **Revision 2.23**: Sections 25.12, 29.7, 38.8, ADR-DIST-01, Section 45.12, revision metadata; backup `docs/architecture_backups/Tetra_Mesh__Architecture.backup_20261223_165521.md` (SHA-256 `f72c7236b167394a9a6e9dbd3d1f54c526718533cb0f101ad904868d2dfd37d6`); `python3 scripts/validate_architecture.py` PASS.
- `docs/benchmarks.md` appended with measured physical telemetry comparison, benchmark table, and disconnect/recovery observations.

### Remaining limitations
- Android 16 denies `/proc/stat` and `/proc/net/dev` to apps; cpuidle CPU fallback is approximate (can differ from kernel `/proc/stat` interval/source) and TrafficStats totals differ from per-interface `/proc/net/dev`. Values are honestly labelled/measured, not fabricated.
- Benchmark results are host/device/transport-specific; no controlled acceleration claim; no Linux kernel, `/proc/cpuinfo`, CPU hotplug, TetraKernel internals, or Tetra-Lang compiler internals modified.
- React/Tauri bundle unverified due missing npm dependencies.
- No commit or push performed.
