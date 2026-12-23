# TetraMesh

A secure, bidirectional distributed computing platform connecting PC (Windows/Linux) and Android devices over USB/Wi-Fi.

## Overview

TetraMesh enables secure distributed computing between your desktop and mobile devices. Using genuine Tetra-Lang phase capabilities, it intelligently distributes computational workloads with real-time visualization via the premium PhaseLink dashboard.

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

## Roadmap

- **M1-M8**: MVP with basic two-device compute over USB/Wi-Fi
- **M9-M12**: Security hardening, advanced workloads, TetraKernel, dashboard, genuine Tetra-Lang integration
- **M13-M14**: AI preprocessing, augmentation/batching, adaptive scheduling and transport
- **M15**: Multi-device expansion (star topology, distribution strategies)
- **M16**: Release hardening, benchmark/fuzz harness, CI, packaging (hardware/audit gates documented in `AGENT_BLOCKERS.md`)

## License

TetraMesh is licensed under the MIT License. See LICENSE file for details.