# TetraMesh — Agent Blockers

_Last updated: 2026-12-23_

## Active blockers

1. **Physical Android device disconnected during final verification**
   - Earlier in Revision 2.20 the Samsung device (`R3CT30DW0YE`) was connected and successfully used for USB auto-connect (`workers_connected=1`, transport `usb`), connected banner/rename, phone→laptop boost, before/after benchmarks, Select all (143 apps), profile selection, and `RemoteOnly` remote job execution with checksum verification.
   - The device then disconnected from USB (`dmesg: usb 2-4: USB disconnect`; `adb devices` empty). The final rebuilt APK (`android/app/build/outputs/apk/debug/TetraMesh-debug.apk`, 21 MiB, includes UI reorder + benchmark stability + 360px PyQt QR) has not been reinstalled/retested on device. Awaiting phone reconnection; run `adb install -r android/app/build/outputs/apk/debug/TetraMesh-debug.apk` and smoke-test.
   - Mitigation: host Rust tests, Gradle assembleDebug, ZXing QR decode, desktop boost/peer_boost API tests, and PyQt compile checks all pass.

2. **`cargo-audit` not installed**
   - `which cargo-audit` fails; policy forbids installing packages without user approval.
   - Mitigation: workspace build/test/clippy gates run; dependency audit deferred until tool available or user approves installation.

3. **Desktop frontend build not run**
   - `desktop/node_modules` is absent; `npm install` would require package installation (not approved).
   - Mitigation: TypeScript mirror updated and reviewed; pure-Rust loopback launcher verified in prior session; run `npm install && npm run build` when dependencies are available.

4. **Clean Android Gradle/NDK rebuild (resolved)**
   - Android SDK/NDK/JDK/Gradle are present under `/home/daniel/android-dev/` (JDK 17, SDK 34, NDK 26.1.10909125, Gradle 8.10.2). `./gradlew assembleDebug --no-daemon` builds successfully; final APK `android/app/build/outputs/apk/debug/TetraMesh-debug.apk` is 21 MiB, v2 signed, `com.romainlabs.tetramesh` versionCode 2 / versionName 0.2.0, label `TetraMesh`, arm64-v8a, includes `libtetramesh.so` and `libtetrakernel.so`, SHA-256 `32ec922c6f2fcfe136733f6c9477f08ecc1c714515c7d6dfb85937d5440b92a1`.
   - Remaining hardware gate: final APK was not reinstalled after the device disconnected; install/retest when phone reconnects.

## Documentation gap (resolved)

- `Tetra_Mesh__Architecture.md` and `parts/15_roadmap_risk.md` now contain Sections 42–46 (Development Milestones, Future Research, ADRs, Document Validation, Risk Register), reconstructed from revision history and in-document references and added by insertion only (Revision 2.11). Pre-edit backups retained: `Tetra_Mesh__Architecture.md.backup-pre-sections-42-46`, `parts/15_roadmap_risk.md.backup-pre-sections-42-46`, plus earlier backups (`*.backup-pre-tetra-integration`, `*.backup-pre-m12-docs`, `*.backup-pre-m13-m14`).

## Pre-existing Tetra-Lang test failures (unrelated to TetraMesh changes)

- After applying accepted P1–P6 compiler changes, Tetra compiler/codegen tests pass (41 generator tests incl. standalone `rustc` compile tests). The wider Tetra `cargo test` still has 9 pre-existing unrelated failures:
  - `runtime::folding::tests::{test_adaptive_padding, test_crypto_secure_folding, test_padding_strategies}`
  - `runtime::profiling::tests::test_object_pool`
  - `runtime::test_memory::tests::{test_inter_phase_pointer, test_thread_safety_of_shared_regions}`
  - `security::key_management_review::tests::test_key_rotation_audit_old_key`
  - `static_analysis::tests::{test_hardcoded_key_detection, test_security_report_generation}`
- These files were not modified by the accepted changes; backups of edited Tetra files are in `/tmp/opencode/tetra_pre_apply_backup/`. They are tracked for future Tetra cleanup, not claimed fixed.

## Android build status (resolved partially)

- Android SDK/NDK/JDK/Gradle are present at `/home/daniel/android-dev/` (JDK 17, SDK 34/36, NDK 26.1.10909125, cached Gradle 8.10.2). APK builds successfully: `android/app/build/outputs/apk/debug/TetraMesh-debug.apk` (21 MiB, v2 signed, arm64-v8a, libtetramesh.so + libtetrakernel.so) and was sideloaded to a physical Samsung device (serial `R3CT30DW0YE`).
- Bluetooth data transport (BLE GATT) remains a separate milestone; BLE advertising/scanning + setup prompt are implemented and status is reported honestly.
- Cross-app process injection/boosting requires root or Shizuku privileged capabilities and is intentionally not performed; TetraKernel autopilot warms the worker and launches/selects target app profiles. Select-all applications, select-all workload profiles, autopilot, phone→laptop fixed warmup/benchmark, and before/after benchmarks are implemented and were verified on device before disconnect.
- Desktop launcher boost+benchmark verified via `/api/boost` and `/api/peer_boost`; ZXing core decoded both desktop and phone QR payloads and a Chrome-rendered desktop QR screenshot.
- A host kernel/filesystem oops corrupted a Gradle transform-cache directory (`~/.gradle/caches/8.10.2/transforms`); the cache was moved aside and Gradle rebuilt cleanly. This was an environment issue, not a project build failure.

## Notes on verification scope

- The sibling Tetra-Lang path dependency emits its own pre-existing compiler warnings while building `tetramesh-core`'s build script; TetraMesh workspace crates themselves are clippy-clean.
- Desktop TypeScript changes were reviewed manually because `node_modules` is absent; `npm install && npm run build` (Tauri bundle) still needs to be run in an environment where package installation is allowed. A pure-Rust local launcher fallback is installed and verified for viewing the dashboard now (`~/.local/bin/tetramesh`, `~/Desktop/TetraMesh.desktop`).
- `cargo fmt --check` is not yet clean across pre-existing workspace files; formatting was not mass-applied to avoid unrelated churn. CI currently gates build/test/clippy/fuzz/bench/audit/Android/desktop packaging.
- Benchmark results in `docs/benchmarks.md` include both a 1-iteration smoke run and the full Section 38.3 minimum-sample suite measured on the development host; target-hardware release benchmarks and USB/Wi-Fi transport benchmarks remain hardware-gated.
- Architecture document completed/validated at Revision 2.20; Section 25.9 (USB auto-connect, rename, QR reliability, laptop boost, select-all, benchmarks) and ADR-ANDROID-02 added. Pre-edit backup retained at `Tetra_Mesh__Architecture.md.backup-pre-m2.20` plus `/tmp/opencode/parts_backup_pre_m2.20/`; earlier Revision 2.19 backup retained at `docs/architecture_backups/Tetra_Mesh__Architecture.backup_20261223_080513.md`; earlier backups retained (`*.backup-pre-m2.16`, `/tmp/opencode/parts_backup_pre-m2.16/`).

## Continuation blockers (2026-12-23, later)

- **SM-S901W USB disconnect again:** the device (`R3CT30DW0YE`) was attached at continuation start (ADB forwards `tcp:15555/15556`, reverse `tcp:15557`, installed TetraMesh 0.2.0) and then physically disconnected (`dmesg: usb 1-5: USB disconnect`; `adb devices` empty). Fresh on-device `scripts/benchmark_suite.py --remote` baseline and final APK sideload/smoke remain pending reconnection. Host real-TLS E2E and loopback `remote_bench` passed.
- **No new environment blockers:** `cargo-audit` still unavailable; desktop npm/Tauri bundle still not built; these remain recorded above.
- **Multi-endpoint Ollama routing scope:** only complete-request HTTP routing was implemented and tested against mock loopback servers; no model sharding, kernel acceleration, system Ollama changes, TetraKernel changes, or Android inference. Real multi-endpoint inference performance is not claimed.
- **Architecture Revision 2.21:** updated additively (Section 25.10, ADR-OLLAMA-01, Section 45.10, revision metadata) with backup `docs/architecture_backups/Tetra_Mesh__Architecture.backup_20261223_125855.md`; `python3 scripts/validate_architecture.py` passes.
