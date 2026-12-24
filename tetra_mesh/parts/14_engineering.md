## 38. Performance Benchmarking

### 38.1 Benchmarking Philosophy

All performance claims MUST be backed by measured benchmarks. No synthetic estimates are presented as measurements. The benchmarking suite measures wall-clock time, CPU time, memory usage, and transfer throughput on real workloads.

### 38.2 Benchmark Categories

```rust
enum BenchmarkCategory {
    Microbenchmark,     // Single operation (matrix_mul, sha256, etc.)
    TransportBenchmark, // USB vs Wi-Fi throughput and latency
    E2EBenchmark,       // Full submit → execute → verify cycle
    ScalingBenchmark,   // 1, 2, 4, 8 workers
    StressBenchmark,    // Sustained load over 1+ hours
    RegressionBenchmark, // Comparison against previous version
}
```

### 38.3 Benchmark Definitions

| Benchmark | Measures | Min Sample | Target |
|-----------|----------|------------|--------|
| `bm_matrix_mul_1024` | 1024×1024 matrix multiply wall time | 50 iterations | — |
| `bm_sha256_1mb` | SHA-256 of 1 MB data | 100 iterations | — |
| `bm_zlib_compress_10mb` | zlib compress of 10 MB data | 30 iterations | — |
| `bm_usb_rtt` | USB ADB forward round-trip time | 1000 pings | < 2ms mean |
| `bm_wifi_rtt` | Wi-Fi direct round-trip time | 1000 pings | < 5ms mean |
| `bm_usb_throughput` | USB bulk transfer 100 MB | 5 runs | > 25 MB/s |
| `bm_wifi_throughput` | Wi-Fi bulk transfer 100 MB | 5 runs | > 80 MB/s |
| `bm_job_dispatch_null` | End-to-end null operation dispatch | 100 iterations | < 50ms |
| `bm_4_workers_parallel` | 4 workers, 40 parallel jobs | 5 runs | — |
| `bm_8_workers_parallel` | 8 workers, 80 parallel jobs | 5 runs | — |
| `bm_sustained_1hr` | Continuous job dispatch for 1 hour | 1 run | No memory leak |
| `bm_failover_usb_wifi` | USB disconnect → Wi-Fi failover time | 30 iterations | < 5s |
| `bm_failover_wifi_usb` | Wi-Fi disconnect → USB failover time | 30 iterations | < 5s |

### 38.4 Benchmark Harness

```rust
#[cfg(bench)]
mod benches {
    use criterion::{Criterion, BenchmarkId};
    use tetramesh_bench::*;

    fn bench_matrix_multiply(c: &mut Criterion) {
        let mut group = c.benchmark_group("matrix_mul");
        for size in [256, 512, 1024].iter() {
            group.bench_with_input(BenchmarkId::new("local", size), size, |b, &s| {
                let (a, b) = generate_matrices(s);
                b.iter(|| local_matrix_multiply(&a, &b));
            });
        }
        group.finish();
    }

    criterion_group!(benches, bench_matrix_multiply);
    criterion_main!(benches);
}
```

### 38.5 Benchmark Environment Requirements

- **Hardware documented:** CPU model, cores, frequency, RAM for both devices.
- **Software versions:** TetraMesh version, OS version, ADB version, rustc version.
- **Network conditions:** Wi-Fi RSSI, channel, and observed interference for Wi-Fi benchmarks.
- **Thermal state:** Both devices at normal temperature at start.
- **Reproducibility:** All benchmarks are scripted and runnable via `cargo bench` and a shell script for transport benchmarks.

### 38.6 Performance Regression Detection

CI pipeline includes:
- Run all microbenchmarks on each PR.
- Compare against `main` branch baseline.
- Flag regression if any benchmark degrades > 5%.
- Block merge if any benchmark degrades > 10%.

### 38.7 Speedup Validation

The speedup metric is validated by independent measurement, not self-reported:

```
assert_eq!(
    measured_speedup,
    local_wall_time / distributed_wall_time,
    "Speedup must be computed from independently measured timestamps"
);
```

### 38.8 Distributed Benchmark Methodology and Physical Results (Revision 2.23)

`DesktopApp::run_benchmark(matrix_size, runs)` provides a reproducible
local/remote/combined benchmark using the existing `matrix_mul` workload and
scheduler/transport interfaces:

- **Identical work and verification:** each run generates a deterministic
  seeded `matrix_mul` input (fresh seed per run to avoid content-addressed
  memo-cache hits). Local mode executes the full matrix locally; remote mode
  dispatches the full matrix to a scheduler-selected Android worker through
  mutual TLS/TMP; combined mode splits output rows evenly (local top half,
  remote bottom half, concurrently), verifies both half checksums and
  phase-bound handles, and compares the assembled output bit-for-bit with the
  local full result. Every sample records whether remote checksum and combined
  match succeeded.
- **Measurement separation:** local and combined local-half timings use the
  deterministic software `WorkloadExecutor` without memoisation. Remote mode
  reports remote wall-clock time (dispatch + worker execution + result
  transfer) separately from worker execution time (session delta) and local
  baseline time; remote dispatch/transfer overhead is `remote_wall −
  worker_exec`. Combined mode reports total wall, local-half execution,
  remote-half wall/worker execution, verification time, and orchestration
  overhead `max(0, total_wall − max(local_half, remote_half_wall))`. Medians
  are computed over repeated runs. No values are estimated or fabricated.
- **Physical measured results (SM-S901W over USB, 512×512, 3 runs, median,
  final APK):**

  | Metric | Measured |
  |--------|---------:|
  | Local execution | 44.97 ms |
  | Remote wall | 342.00 ms |
  | Remote worker execution | 44.00 ms |
  | Remote dispatch/transfer overhead | 298.00 ms |
  | Combined total wall | 241.51 ms |
  | Combined local half execution | 28.88 ms |
  | Combined remote half wall | 240.13 ms |
  | Combined remote worker execution | 37.00 ms |
  | Combined verification | 2.48 ms |
  | Combined orchestration overhead | 1.38 ms |
  | Remote speedup (local/remote) | 0.131× |
  | Combined speedup (local/combined) | 0.186× |
  | Remote checksum verified | true (all runs) |
  | Combined matches local | true (all runs) |

- **Interpretation:** for this workload/transport/device, USB/TMP serialization,
  transfer and remote execution overhead dominated; the platform demonstrated
  correct distributed computation and verification but **no acceleration** for
  512×512 `matrix_mul`. Combined execution was faster than remote-only because
  half the rows ran locally concurrently, but still slower than local-only.
  Host load/thermal variation affects absolute timings (an earlier validation
  run measured local/remote/combined 178.32/781.00/461.17 ms); do not compare
  these numbers as a controlled speedup claim.
- **Reproduction:** `scripts/validate_physical_device.py` verifies target
  identity/package/native APK, compares telemetry with Android diagnostics,
  runs the benchmark through the launcher, and writes a JSON report.

---

## 39. Testing Strategy

### 39.1 Testing Pyramid

```
         ┌──────┐
         │ E2E  │   ~20 tests — Real devices, USB + Wi-Fi
         ├──────┤
         │ Integ│   ~60 tests — Cross-module, mock transport
         ├──────┤
         │ Unit │   ~200 tests — Per-module, pure functions
         ├──────┤
         │ Lint │   clippy, rustfmt, cargo-audit, cargo-deny
         └──────┘
```

### 39.2 Unit Tests

```rust
// tests/unit/scheduler_cost_model.rs
#[test]
fn test_speedup_computation_remote_faster() {
    let local = SchedulingInput { estimated_local_execution_ms: 100.0, ..default() };
    let remote = SchedulingInput { estimated_remote_execution_ms: 20.0, network_latency_ms: 2.0, ..default() };
    let decision = schedule(&job, &local, &remote);
    assert_eq!(decision, SchedulingDecision::RemoteRecommended);
    assert!(compute_speedup(&local, &remote) > 1.2);
}

#[test]
fn test_speedup_computation_local_faster() {
    let local = SchedulingInput { estimated_local_execution_ms: 10.0, ..default() };
    let remote = SchedulingInput { estimated_remote_execution_ms: 100.0, network_latency_ms: 50.0, ..default() };
    let decision = schedule(&job, &local, &remote);
    assert_eq!(decision, SchedulingDecision::LocalOnly);
}
```

Areas requiring comprehensive unit tests:
- Phase transition validation (all valid/invalid transitions)
- Fold/unfold with correct/incorrect phase
- TMP message serialisation round-trip
- Capability negotiation parsing
- Job state machine transitions
- Cost model computation
- Resource budget enforcement
- Retry backoff calculation

### 39.3 Integration Tests

```rust
// tests/integration/transport_mock.rs
#[tokio::test]
async fn test_job_dispatch_over_mock_transport() {
    let transport = MockTransport::new();
    let coordinator = TestHarness::coordinator_with_transport(transport.clone());
    let worker = TestHarness::worker_with_transport(transport.clone());

    let job = JobBuilder::new().operation("matrix_mul").build();
    let result = coordinator.submit(job).await.unwrap();

    assert_eq!(result.status, JobStatus::Completed);
    assert!(result.speedup >= 0.0);
}
```

Integration test areas:
- Coordinator ↔ Worker job lifecycle (mock transport)
- Multi-worker round-robin distribution
- Transport failover (mock disconnection)
- Certificate pinning and verification
- Session establishment and teardown
- Phase lifecycle end-to-end
- Recovery on simulated worker crash
- Capability negotiation with mismatched versions

### 39.4 End-to-End Tests

E2E tests run on real hardware:
- Desktop (Linux or Windows) + Android device connected via USB
- Desktop + Android device connected via Wi-Fi
- Two desktops connected via Wi-Fi

E2E test scenarios:
1. Pair two devices → run matrix multiply → verify result.
2. USB disconnect during job → Wi-Fi failover → job completes.
3. Submit 10 parallel jobs → verify all complete with correct results.
4. Battery simulation (mock low battery) → verify jobs rejected.
5. Shizuku mode transitions on Android device.

E2E tests require a physical test bench and are NOT part of CI. They are run manually before each release.

### 39.5 Fuzz Testing

```rust
// fuzz/fuzz_targets/tmp_message_deserialize.rs
fuzz_target!(|data: &[u8]| {
    // Must never panic on arbitrary input
    let _ = TmpMessage::deserialize(data);
});
```

Fuzz targets:
- TMP message deserialisation
- Capability response parsing
- Job payload deserialisation
- Configuration file parsing

### 39.6 Test Infrastructure

```rust
struct TestHarness {
    runtime: TetraMeshRuntime,
    mock_transport: MockTransport,
    test_registry: WorkloadRegistry,
    clock: MockClock,
}

impl TestHarness {
    fn coordinator() -> Self { /* ... */ }
    fn worker() -> Self { /* ... */ }
    fn coordinator_with_transport(t: MockTransport) -> Self { /* ... */ }
    fn worker_with_transport(t: MockTransport) -> Self { /* ... */ }
}
```

---

## 40. Build System

### 40.1 Build Toolchain

| Component | Tool | Notes |
|-----------|------|-------|
| Rust compilation | `cargo` (Rust 1.76+) | Workspace with multiple crates |
| Android NDK | `cargo-ndk` + Android NDK r26+ | Cross-compile to ARM64 |
| Android app | Gradle 8.x + AGP 8.x | Kotlin 1.9+, Jetpack Compose |
| Desktop shell | Tauri CLI 2.x | Bundles frontend + Rust backend |
| Frontend | Vite + TypeScript | React 18, D3.js 7 |
| CI | GitHub Actions | Linux, Windows, Android build matrix |
| Code generation | Tetra compiler (`tetra_c`) | Builds Rust from `.tetra` sources |

### 40.2 Cargo Workspace Structure

```toml
[workspace]
members = [
    "crates/tetramesh-core",       # Phase engine, data models, types
    "crates/tetramesh-scheduler",   # PhaseLink scheduler, cost model
    "crates/tetramesh-transport",   # Transport manager, TMP protocol, TLS
    "crates/tetramesh-runtime",     # Native runtime, workload execution
    "crates/tetramesh-android",     # JNI bindings for Android
    "crates/tetramesh-desktop",     # Tauri integration
    "crates/tetramesh-bench",       # Benchmark harness
    "crates/tetramesh-fuzz",        # Fuzz targets
]
```

### 40.3 Build Targets

| Target | Triple | Output |
|--------|--------|--------|
| Linux x86_64 | `x86_64-unknown-linux-gnu` | ELF + `.deb` / AppImage |
| Windows x86_64 | `x86_64-pc-windows-msvc` | EXE + `.msi` |
| Android ARM64 | `aarch64-linux-android` | `libtetramesh.so` + APK/AAB |

### 40.4 Build Commands

```bash
# Desktop (Linux)
cargo build --release --bin tetramesh-desktop

# Desktop (Windows, cross-compiled)
cargo build --release --target x86_64-pc-windows-msvc --bin tetramesh-desktop

# Android
cargo ndk -t arm64-v8a -o android/app/src/main/jniLibs build --release
cd android && ./gradlew assembleRelease

# Tauri desktop app
cd desktop && cargo tauri build

# Run tests
cargo test --workspace

# Run benchmarks
cargo bench --workspace

# Run fuzz
cargo fuzz run tmp_message_deserialize
```

### 40.5 CI Pipeline

```yaml
# .github/workflows/ci.yml (conceptual)
jobs:
  lint:
    runs-on: ubuntu-latest
    steps:
      - run: cargo fmt --check
      - run: cargo clippy -- -D warnings
      - run: cargo audit
      - run: cargo deny check

  test-linux:
    runs-on: ubuntu-latest
    steps:
      - run: cargo test --workspace

  test-windows:
    runs-on: windows-latest
    steps:
      - run: cargo test --workspace

  benchmark:
    runs-on: ubuntu-latest
    steps:
      - run: cargo bench --workspace
      - run: compare_against_baseline.sh

  build-android:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/setup-ndk@v1
      - run: cargo ndk -t arm64-v8a build --release
      - run: cd android && ./gradlew assembleRelease

  build-desktop:
    strategy:
      matrix:
        os: [ubuntu-latest, windows-latest]
    steps:
      - run: cargo build --release
```

### 40.6 Dependency Management

- **Rust dependencies:** Locked via `Cargo.lock` (committed to VCS for reproducible builds).
- **Auditing:** `cargo audit` on every CI run; `cargo deny` for license compliance.
- **Policy:** Prefer pure-Rust dependencies. Avoid `-sys` crates except for well-audited system bindings (openssl → rustls, libz → flate2).
- **Supply chain:** All dependencies pinned to exact versions. No `*` version specifiers.

---

## 41. Repository Structure

### 41.1 Top-Level Layout

```
tetra_mesh/
├── Tetra_Mesh__Architecture.md    # THIS DOCUMENT (concatenated from parts/)
├── parts/                          # Architecture document part files
│   ├── 00_directive.md
│   ├── 00_header_toc.md
│   └── 01_*.md ... 15_*.md
│
├── crates/                         # Rust workspace crates
│   ├── tetramesh-core/
│   │   ├── src/
│   │   │   ├── phase/             # Phase engine (Layer A)
│   │   │   ├── models/            # Data models (Section 35)
│   │   │   ├── protocol/          # TMP types (Section 14)
│   │   │   └── lib.rs
│   │   └── Cargo.toml
│   │
│   ├── tetramesh-scheduler/
│   │   ├── src/
│   │   │   ├── scheduler.rs       # PhaseLink scheduler (Section 06)
│   │   │   ├── cost_model.rs
│   │   │   ├── capability.rs      # Capability broker (Section 07)
│   │   │   ├── workload.rs        # Workload registry (Section 08)
│   │   │   └── lib.rs
│   │   └── Cargo.toml
│   │
│   ├── tetramesh-transport/
│   │   ├── src/
│   │   │   ├── manager.rs         # Transport manager (Section 10)
│   │   │   ├── usb.rs             # USB transport (Section 11)
│   │   │   ├── wifi.rs            # Wi-Fi transport (Section 12)
│   │   │   ├── tmp/               # TMP protocol (Section 14)
│   │   │   │   ├── codec.rs       # Serialisation
│   │   │   │   ├── framing.rs     # Length-prefixed framing
│   │   │   │   └── messages.rs    # Message types
│   │   │   ├── tls.rs             # TLS 1.3 wrapper
│   │   │   └── lib.rs
│   │   └── Cargo.toml
│   │
│   ├── tetramesh-runtime/
│   │   ├── src/
│   │   │   ├── executor.rs        # Workload execution (Layer D)
│   │   │   ├── security.rs        # Security broker (Layer E)
│   │   │   ├── resources.rs       # Resource budget management
│   │   │   ├── recovery.rs        # Recovery manager (Section 33)
│   │   │   ├── audit.rs           # Audit trail
│   │   │   └── lib.rs
│   │   └── Cargo.toml
│   │
│   ├── tetramesh-android/
│   │   ├── src/
│   │   │   ├── jni_bridge.rs      # JNI entry points (Section 21)
│   │   │   ├── shizuku.rs         # Shizuku integration (Sections 15-19)
│   │   │   └── lib.rs
│   │   └── Cargo.toml
│   │
│   ├── tetramesh-desktop/
│   │   ├── src/
│   │   │   ├── tauri_commands.rs  # Tauri command handlers
│   │   │   ├── tray.rs            # System tray integration
│   │   │   └── main.rs
│   │   ├── src-tauri/             # Tauri configuration
│   │   └── Cargo.toml
│   │
│   ├── tetramesh-bench/
│   │   ├── benches/
│   │   └── Cargo.toml
│   │
│   └── tetramesh-fuzz/
│       ├── fuzz_targets/
│       └── Cargo.toml
│
├── android/                        # Android application
│   ├── app/
│   │   ├── src/main/
│   │   │   ├── java/com/romainlabs/tetramesh/
│   │   │   │   ├── MainActivity.kt
│   │   │   │   ├── TetraMeshBridge.kt       # JNI bridge class
│   │   │   │   ├── TetraMeshWorkerService.kt # Foreground service
│   │   │   │   ├── ui/
│   │   │   │   │   ├── dashboard/            # PhaseLink Dashboard (Sections 26-31)
│   │   │   │   │   ├── permissions/          # Permission Centre (Section 20)
│   │   │   │   │   ├── settings/
│   │   │   │   │   └── theme/
│   │   │   │   ├── shizuku/
│   │   │   │   │   ├── PermissionBridge.kt   # Shizuku bridge (Section 15)
│   │   │   │   │   └── ShizukuService.kt
│   │   │   │   └── resources/
│   │   │   │       └── ResourceProtectionManager.kt (Section 22)
│   │   │   ├── jniLibs/
│   │   │   │   └── arm64-v8a/
│   │   │   │       └── libtetramesh.so
│   │   │   └── AndroidManifest.xml
│   │   └── build.gradle.kts
│   ├── build.gradle.kts
│   └── settings.gradle.kts
│
├── desktop/                        # Tauri desktop application
│   ├── src/                        # React + TypeScript frontend
│   │   ├── components/
│   │   │   ├── PhaseExplorer.tsx
│   │   │   ├── ResourceMonitor.tsx
│   │   │   ├── WorkloadControl.tsx
│   │   │   ├── ConnectionControl.tsx
│   │   │   ├── AdaptiveTransport.tsx
│   │   │   └── MainDashboard.tsx
│   │   ├── hooks/
│   │   ├── lib/
│   │   ├── App.tsx
│   │   └── main.tsx
│   ├── src-tauri/
│   │   ├── Cargo.toml
│   │   ├── tauri.conf.json
│   │   └── icons/
│   ├── package.json
│   ├── tsconfig.json
│   └── vite.config.ts
│
├── resources/
│   ├── workload_registry.json       # Compiled workload definitions
│   ├── pairing_qr_template.svg
│   └── icons/
│
├── scripts/
│   ├── pair_devices.sh
│   ├── run_benchmarks.sh
│   ├── run_e2e_tests.sh
│   └── adb_forward_setup.sh
│
├── docs/
│   ├── adr/                         # Architecture Decision Records
│   │   ├── ADR-001_layer_separation.md
│   │   ├── ADR-002_tls_mutual_auth.md
│   │   └── ...
│   ├── api/
│   │   └── tmp_protocol_spec.md
│   └── setup/
│       ├── android_setup.md
│       ├── linux_setup.md
│       └── windows_setup.md
│
├── Cargo.toml                       # Workspace root
├── Cargo.lock
├── rust-toolchain.toml
├── .github/
│   └── workflows/
│       ├── ci.yml
│       └── release.yml
├── .cargo/
│   └── config.toml
├── .gitignore
├── LICENSE
└── README.md
```

### 41.3 Naming Conventions

- **Rust modules:** `snake_case` files, `snake_case` directories.
- **Kotlin classes:** `PascalCase`.
- **TypeScript components:** `PascalCase.tsx`.
- **Test files:** `*_test.rs` (unit), `tests/*.rs` (integration).
- **Benchmarks:** `benches/*.rs`.
- **Architecture parts:** `NN_descriptive_name.md` where NN is zero-padded section number.

### 41.4 Git Strategy

- **Main branch:** `main` — stable, release-ready.
- **Development:** `develop` — integration branch.
- **Feature branches:** `feature/NNN-description` where NNN is the GitHub issue number.
- **Commit convention:** Conventional Commits (`feat:`, `fix:`, `docs:`, `test:`, `bench:`, `refactor:`).
- **PR requirements:** CI passes, code review, no clippy warnings, test coverage maintained.

---

