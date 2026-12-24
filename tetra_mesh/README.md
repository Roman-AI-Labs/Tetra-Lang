# TetraMesh

A secure, bidirectional distributed computing platform connecting PC (Windows/Linux) and Android devices over USB/Wi-Fi.

## Overview

TetraMesh enables secure distributed computing between your desktop and mobile devices. Using genuine Tetra-Lang phase capabilities, it intelligently distributes computational workloads with real-time visualization via the premium PhaseLink dashboard.

> **Status: Under Construction.** TetraMesh is an active research/engineering project and is **open to collaborations** — contributions, device testing, and research partnerships are welcome.

## Screenshots

### Desktop version

![TetraKernel × TetraMesh Elite Dashboard](elitedash.png)

### Desktop browser dashboard

![TetraMesh × TetraKernel Desktop Browser Dashboard](TetraMesh-TetraKernel.png)

## Features

- **Secure Communication**: TLS 1.3 mutual authentication with certificate pinning
- **Bidirectional Compute**: Dispatch jobs from either device to the other
- **Multiple Transport Options**: USB (ADB forward) and Wi-Fi connectivity
- **Intelligent Scheduling**: Automatic workload distribution based on performance modeling
- **Phase-Based Orchestration**: Using Tetra-Lang's phase system as execution abstraction
- **Resource Visualization**: Real-time dashboard showing available and utilized resources
- **Workload Allowlist**: Explicit job definitions - no arbitrary code execution
- **Distributed Recovery**: Automatic failover and retry mechanisms

## Architecture

TetraMesh is organized into 6 layers:

1. **Layer A**: Tetra Phase Orchestration
2. **Layer B**: Distributed Workload Scheduler
3. **Layer C**: Secure Communication Fabric
4. **Layer D**: Cross-Platform Native Runtime
5. **Layer E**: Permission and Security Broker
6. **Layer F**: Telemetry and User Interface

## Supported Operations (compiled-in allowlist)

- Matrix multiplication and addition; vector dot product and norm
- Cryptographic hashing (SHA-256, batch SHA-256, BLAKE3) and checksum verification
- Compression/decompression (zlib, gzip)
- Image processing (resize, filter, image-to-tensor, deterministic augmentation)
- AI/ML preprocessing (tensor reshape/slice, min-max/z-score/L2 normalisation, text tokenisation, batch padding)

All operations are deterministic, validated, resource-budgeted, and defined in
`resources/workload_registry.json` (23 operations).

## Security

- No root requirement on any platform
- No cloud dependency for basic operation
- TLS 1.3 with mutual authentication for all network transport
- ADB authorization is explicit, user-initiated, and auditable
- Optional Shizuku integration for enhanced telemetry (never required)

## Performance Objectives

- USB throughput: ≥ 80% of ADB forward theoretical bandwidth
- Wi-Fi latency overhead: < 5ms added by protocol framing
- Job dispatch latency: < 50ms end-to-end for a null operation
- Resource overhead: Desktop < 200 MB idle; Android native worker < 128 MB

## Development

### Prerequisites

- Rust 1.76+
- Android NDK r26+ (for Android builds)
- ADB (for USB transport)

### Building

```bash
# Build all crates
cargo build

# Build release version
cargo build --release

# Run tests
cargo test

# Generate workload registry
cargo run --bin generate-registry
```

## Project Structure

```
tetra_mesh/
├── crates/
│   ├── tetramesh-core/       # Core models, phase engine, Tetra-Lang integration
│   ├── tetramesh-transport/  # Transports, TMP protocol, mutual TLS, pairing
│   ├── tetramesh-scheduler/  # PhaseLink scheduler, adaptive model, capabilities
│   ├── tetramesh-runtime/    # Deterministic workload executor, TetraKernel bridge
│   ├── tetramesh-android/    # Android worker backend, JNI, Shizuku
│   ├── tetramesh-desktop/    # Tauri backend, PhaseLink dashboard model
│   ├── tetramesh-bench/      # Measured benchmark harness (Section 38)
│   └── tetramesh-fuzz/       # Deterministic fuzz/property corpus (Section 39.5)
├── resources/
│   ├── workload_registry.json
│   └── tetramesh_tetra_phase.tetra  # Compiled at build time by the Tetra-Lang compiler
├── android/                  # Android Kotlin application
├── desktop/                  # Tauri + React/TypeScript frontend
├── docs/                     # Benchmarks and setup notes
├── scripts/                  # Benchmark, E2E, pairing, architecture and Tetra verification helpers
└── Tetra_Mesh__Architecture.md
```

## Desktop Integration (TetraKernel × TetraMesh)

Install the user-level desktop launcher, icon, and entries (no sudo required):

```bash
scripts/install_desktop_integration.sh
```

This installs `~/.local/bin/tetramesh`, `~/.local/lib/tetramesh/tetramesh-launcher`,
a TetraMesh × TetraKernel icon under `~/.local/share/icons/`, and desktop entries
at `~/Desktop/TetraMesh.desktop` and `~/.local/share/applications/tetramesh.desktop`.
The wrapper sources `~/.local/etc/tetrakernel/env.conf` when present so the
installed `libtetrakernel.so` and kill-switch settings are honored.

The launcher serves the PhaseLink dashboard on loopback only with a random
per-launch token and supports `--no-browser`, `--port`, and `--print-kernel`.
See `docs/desktop_integration.md` for details and uninstall steps.

## Latest Updates (Specs)

### Update 2 — Remote Telemetry & Monitoring

#### Remote telemetry protocol (TMP)

- Extended TMP `ResourceMetrics` (`crates/tetramesh-transport/src/tmp/messages.rs`) with optional, backward-compatible fields:
  - aggregate and per-core CPU %
  - memory total / available / utilisation %
  - network RX/TX rates
  - battery, thermal state, temperature °C
  - active / completed / failed jobs
  - cumulative worker execution time
- Missing fields decode as `None`/empty and are never fabricated.

#### Android worker

- Added permission-free sampler (`crates/tetramesh-android/src/telemetry.rs`):
  - `/proc/stat` aggregate and per-core delta CPU utilisation
  - `/proc/meminfo`
  - `/proc/net/dev`
  - best-effort `/sys/class/thermal/thermal_zone*/temp`
- Added public Android battery-temperature broadcast fallback in Kotlin `ResourceProtectionManager` (`ResourceReading.temperature_c`).
- No root, no Shizuku requirement, no new Android permissions.
- Unavailable/restricted sources remain `Unknown` / `Unavailable`.
- Cross-built arm64 `libtetramesh.so` with NDK 26.1 and rebuilt `TetraMesh-debug.apk` (24,179,503 bytes, SHA-256 `2156290177773093def87bce22e51cb2fe8579a0e03e851d2b921e4b6898898e`).

#### Desktop coordinator

- Added `crates/tetramesh-desktop/src/remote_telemetry.rs` for sanitisation/bounds:
  - finite percentage clamping 0–100
  - per-core limit 256
  - memory reconciliation
  - temperature −40..150 °C
  - invalid rates/battery rejected
- Connect now automatically requests telemetry after capability exchange.
- Bounded polling every 2 s with 1.5 s timeout; skips busy channels and paused sharing; wired into launcher and Tauri loop.
- Disconnect/transport failure:
  - marks worker offline
  - deregisters from scheduler
  - removes active CPU/per-core graphs
  - preserves historical counters/memory
  - recomputes cluster totals from online workers only
- Reconnect restores online state and preserves history.
- Worker disappearance during an active job marks it offline.
- Added `ClusterSummary` separating local CPUs, remote CPUs, total reported cluster resources, connected devices, available capacity, active distributed jobs, and local/remote/total memory.
- Updated `WorkerServer::shutdown` to abort active connections so worker disappearance is realistic.

#### Desktop UI

- Embedded launcher UI and React mirror now include **TETRAMESH REMOTE RESOURCES** with:
  - **LOCAL RESOURCES**
  - **REMOTE RESOURCES** — per-device name/id, transport, status, arch, logical CPU count, aggregate/per-core bars, memory available/total/utilisation, current/completed jobs, worker execution time, RTT, measured throughput, temperature, battery/thermal, reliability
  - **CLUSTER SUMMARY**
- Offline devices retain historical cards but active utilisation graphs are removed.
- Preserved Simple Mode and all existing controls.
- Added optional pure-Rust tray model (`TrayStatus` / `TrayMenu::from_status`) with sharing status, worker count, active remote jobs, connection status, and Open/Pause/Resume actions.

#### Documentation & verification (Update 2)

- Updated `docs/development_checkpoint.md`.
- Updated architecture to Revision 2.22: Section 29.6 remote monitoring, Section 25.11 desktop monitoring/tray, Section 14.3 telemetry note, ADR-MONITOR-01, Section 45.11 validation record, Revision 2.22 history.
- `cargo test --workspace -j 4 --no-fail-fast` — 271 passed, 0 failed.
- `cargo clippy --workspace --all-targets -j 4 -- -D warnings` — TetraMesh crates clean; sibling `tetra` emits pre-existing warnings.
- `cargo build --workspace --release -j 4` — passed.
- Embedded UI JS syntax check, headless Chrome DOM smoke, launcher `/api/state` smoke, Android arm64 Rust build, Android Gradle `assembleDebug --no-daemon`, and architecture validation — passed.

### Update 3 — Physical Android Validation, Bug Fixes & Ollama Findings

#### Physical Android validation (Samsung SM-S901W)

- Confirmed target device: serial `R3CT30DW0YE`, model SM-S901W, Android 16, arm64-v8a.
- Verified installed APK hash matched the local build and native libraries loaded from the APK (`libtetramesh.so`, `libtetrakernel.so`).
- Verified live coordinator ↔ worker connection over USB/ADB, telemetry exchange, memory, battery, thermal, temperature, network rates, and per-core/aggregate CPU telemetry (using the cpuidle fallback for restricted `/proc/stat`).
- Distributed `matrix_mul` 512×512 benchmark ran on the real device with checksum verification. Measured example from the validation run:
  - Local median: 178.3 ms
  - Remote median: 781 ms
  - Combined local+remote median: 461.2 ms
  - Combined output matched local bit-for-bit; both remote and combined were slower than local on this workload, so no speedup was claimed.

#### Confirmed bugs fixed

- Android resource updates were being dropped: `ShizukuMode` was serialized as Debug text (`"Unavailable"`) while Kotlin sent/expected snake_case (`"unavailable"`), causing `ResourceReading` deserialization to fail. Fixed with `as_wire_str()` and updated status/update paths, restoring battery/thermal/temperature/guard updates on device.
- Network telemetry unavailable on Android 16: `/proc/net/dev` is denied to apps. Added a permission-free `TrafficStats` fallback (device-wide, then app-UID counters) in `ResourceProtectionManager`, with cumulative-counter rate calculation in the Rust worker.
- Worker resource guards ignored live state: `is_charging`, `battery_saver_mode`, and `thermal_headroom` were not persisted into job admission. Fixed so charging devices below the battery floor are not rejected and Shizuku thermal headroom is honored.
- Thermal/memory CPU-bound rejection was ineffective: `admit_job` returned `Degraded`, whose `accepts_jobs()` is true, so throttled CPU jobs still ran. Added `ResourceVerdict::Rejected` with `accepts_jobs() == false` and updated tests.
- Added regression tests for the wire-format fix, network rate fallback, charging low-battery admission, and persisted saver/thermal state.

#### Ollama findings

- Fresh baseline measured on the existing system service: 9.297 tok/s median, 5454 ms wall, 399.5% CPU, ~2.19 GB RSS (5 warm runs, deterministic prompt/settings).
- Profiled the actual path: Ollama 0.40.16, gemma2:2b Q4_0, CPU backend `libggml-cpu-haswell.so`, 4 threads, 4096 context, flash attention auto, 25 W long-term CPU power limit.
- Host power/thermal/load variation is large — first burst runs reach ~12.3 tok/s, then sustained runs settle around ~8.8–9.2 tok/s.
- Isolated experiments:
  - `OLLAMA_FLASH_ATTENTION=1`: ~8.87 tok/s sustained — neutral.
  - `OLLAMA_KV_CACHE_TYPE=q8_0`: ~8.86 tok/s, RSS reduced ~200 MB — memory win only.
  - `OLLAMA_IGPU_ENABLE=1` (UHD 620 Vulkan): ~4.4 tok/s — significantly worse.
  - `num_ctx=512`: ~9.0 tok/s, RSS reduced ~390 MB — memory win only.
  - `num_thread=6`: ~9.17 vs ~8.97 tok/s in one comparison (~2%, noisy), not close to the 15% target.
  - Pinning to physical cores: no improvement.
- No genuine ≥15% generation speedup was achieved or claimed. TetraKernel has no ggml/inference hooks, and no TetraKernel or system Ollama changes were made.

#### Preserved concurrent work & notes (Update 3)

- Existing concurrent/uncommitted work preserved: combined local+remote execution, benchmark dashboard panel/API, scheduler live telemetry updates, cpuidle CPU fallback, remote network fields, mock-worker reliability tests, and `scripts/validate_physical_device.py`.
- Pending at the time of Update 3: rebuild/reinstall the Android APK with the latest guard/verdict fixes; re-run workspace tests, clippy, release build, Android build, architecture validation, and physical validation once the device is available; update `docs/benchmarks.md`, `docs/ollama_integration.md`, `docs/development_checkpoint.md`, and the architecture document with the fresh Ollama baseline, profiling evidence, bug fixes, and final test results.

## Roadmap

- **M1-M8**: MVP with basic two-device compute over USB/Wi-Fi
- **M9-M12**: Security hardening, advanced workloads, TetraKernel, dashboard, genuine Tetra-Lang integration
- **M13-M14**: AI preprocessing, augmentation/batching, adaptive scheduling and transport
- **M15**: Multi-device expansion (star topology, distribution strategies)
- **M16**: Release hardening, benchmark/fuzz harness, CI, packaging (hardware/audit gates documented in `AGENT_BLOCKERS.md`)

## License

TetraMesh is licensed under the MIT License. See LICENSE file for details.