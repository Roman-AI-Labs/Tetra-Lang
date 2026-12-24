# TetraMesh — Agent Progress

_Last updated: 2026-12-23_

## Repository Audit (baseline)

- Workspace: `crates/tetramesh-{core,transport,scheduler,runtime,android,desktop}`, plus `desktop/` Tauri frontend and `android/` Kotlin app.
- Baseline build: `cargo build --workspace` — **PASS** (clean).
- Baseline tests: `cargo test --workspace` — **PASS** (core 0, transport 25, scheduler 33, runtime 22, android 38, desktop 10 — exact counts captured in test output).
- Baseline clippy: `cargo clippy --workspace --all-targets` — **WARNINGS** (6 warnings):
  - `transport/src/usb.rs` needless borrow in `teardown_adb_forward`.
  - `scheduler/src/scheduler.rs` unused test import `WorkerId`.
  - `android/src/app.rs` manual `is_multiple_of`.
  - `android/src/resources.rs` collapsible if.
  - `android/src/shizuku.rs` identical if/else branches.
- `cargo-audit` is **not installed** in this environment (cannot install packages without approval) — see `AGENT_BLOCKERS.md`.
- `Tetra_Mesh__Architecture.md` currently contains Sections 01–41 + Revision History; Sections 42–46 are referenced by the TOC but absent from the file. M8 acceptance criteria are taken from the Revision 2.7/2.8 entries.

## M8 — End-to-End MVP (implemented; hardware/audit items blocked)

Revision 2.8 outstanding list (verbatim criteria):
1. Two-device USB QR-pairing flow that calls `DeviceIdentity::generate` + `TrustStore::pin` and exchanges the fingerprint via the QR payload.
2. Desktop ↔ worker remote dispatch wiring (`DesktopApp::submit_job` currently local-only; `upsert_remote_resource` is a placeholder).
3. Transport/call-site migration to the new `TlsConfig::new(cert, key, &trust_store)` signature.
4. Remaining clippy warnings (workspace clippy-clean).
5. Clean `cargo audit` (blocked: tool not installed).
6. Full two-device matrix-multiply path verified end-to-end (physical device blocked; verified via real-TLS loopback desktop↔Android-worker harness).

### Completed implementation

- [x] Implemented all 12 MVP allowlisted operations in `tetramesh-runtime::executor` (`matrix_mul`, `matrix_add`, `vector_dot`, `vector_norm`, `blake3`, `sha256_batch` added to existing sha256/checksum/gzip/zlib) with deterministic little-endian formats, input validation, and tests.
- [x] Added `tetramesh-transport/src/pairing.rs`: `PairingPayload` QR serialisation/parsing, base64 certificate DER, fingerprint verification, `TrustStore::pin`, endpoint parsing; tests for round-trip, tamper rejection, invalid base64/version.
- [x] Added real mutual-TLS session support in `tetramesh-transport`:
  - [x] `tls.rs`: exact-pin rustls `ServerCertVerifier`/`ClientCertVerifier` (SHA-256 fingerprint match, no CA hierarchy; TLS 1.3 handshake signatures still verified by rustls defaults), ALPN `tmp/1.0`.
  - [x] `session.rs`: `connect_tls`, `accept_tls`, `accept_tls_stream`, `TmpChannel` (framed TMP MessagePack over split TLS stream, sequence numbers, request/reply).
  - [x] Tests: mutual-TLS TMP round-trip; unpinned client rejected by server.
- [x] Wired desktop `DesktopApp`:
  - [x] Generates `DeviceIdentity` on initialize; owns `TrustStore` and pairing records.
  - [x] `pairing_payload`, `pair_device`, `pair_and_connect_worker`, `connect_remote_worker` (Wi-Fi/TCP), `connect_remote_worker_usb` (`adb forward` then same TLS/TMP path).
  - [x] TMP Hello/Ack + capability negotiation; registers worker with `PhaseLinkScheduler`.
  - [x] Remote dispatch path in `submit_job`: scheduler decision → local baseline timing → `JobSubmit`/`JobAccept`/`JobResult` → BLAKE3 checksum verification + deterministic output comparison → independently measured `speedup = local_wall_ms / distributed_wall_ms` → history/phase/telemetry updates.
  - [x] `upsert_remote_resource` now stores snapshots; dashboard connection/transport/resource/session panels reflect paired/connected workers.
  - [x] Tauri commands + TS wrappers for pairing payload, pair device, connect worker.
- [x] Wired Android worker:
  - [x] Identity/trust store + `pairing_payload`, `pair_peer_qr`, `tls_config`, measured capabilities (procfs memory/CPU), `run_job` shared execution path.
  - [x] `network.rs` TLS/TMP listener: Hello/Ack, Authenticate/Ack, CapabilitiesRequest/Response, JobSubmit → JobAccept → JobResult/JobReject, Heartbeat/Ack, ResourceRequest/Response, Goodbye; TLS config built per connection so newly paired peers are trusted live.
  - [x] JNI bridge + Kotlin bridge methods for listener start/stop, pairing payload, pair peer QR.
- [x] Scheduler honours explicit `ExecutionMode` via `submit_job_with_mode` (desktop passes form mode; `submit_job` defaults Auto).
- [x] USB transport: configurable ADB serial, no placeholder serial when unset, real connection health membership.
- [x] E2E integration test (`crates/tetramesh-desktop/tests/e2e_remote.rs`): two-way QR pairing, real mutual TLS on localhost, capability negotiation, `matrix_mul` remote dispatch, checksum verification, measured speedup, dashboard state; unpinned desktop rejection test.
- [x] Workspace clippy clean: `cargo clippy --workspace --all-targets` — no warnings.
- [x] Full workspace tests: `cargo test --workspace` — **PASS**: transport 34, runtime 27, scheduler 34, android 39, desktop 27 + e2e 2 = **163 passed, 0 failed**.

### Remaining blockers

- [ ] Physical Android device / ADB / Android SDK-NDK: real two-device USB run and on-device Gradle/NDK build cannot be executed here (see `AGENT_BLOCKERS.md`).
- [ ] `cargo audit`: tool not installed and package installation requires approval (see `AGENT_BLOCKERS.md`).
- [ ] Desktop frontend TypeScript/Vite build not run: `desktop/node_modules` absent and installing packages requires approval.

## M9 — Security Hardening (implemented)

- [x] TMP replay protection: `TmpChannel::receive` validates protocol version, recipient, session id, and monotonic sequence numbers (rejects replay/duplicate/gap); server adopts coordinator session id on initial Hello; tests cover all rejections.
- [x] MessagePack hardening: max encoded/decoded message size (64 MiB), bounded zlib inflation with explicit limit (zip-bomb rejection), empty/oversized rejection, arbitrary-byte decode never-panics test, malformed TLS frame rejection test.
- [x] Pairing validation: QR parser rejects empty device id/certificate and port-0 endpoints; desktop `revoke_device` removes pinned cert, marks pairing revoked, drops live worker/session, deregisters from scheduler; E2E revocation test.
- [x] Resource limits: worker enforces per-job memory/output/CPU budgets on network `JobSubmit`; desktop sets budgets from registry profiles and rejects oversized worker results; `ResourceBudgetManager::check_cpu_time` added + tested.
- [x] Worker auth: mutual-TLS exact-pin verified (unpinned peers rejected); E2E covers unpinned desktop rejection; session binding tests added.
- [ ] `cargo-audit` unavailable (blocker); dependency versions reviewed manually via lock/tree; audit deferred.

## M10 — Advanced Workloads (implemented)

- [x] Added 7 new allowlisted deterministic operations in `tetramesh-runtime::executor`: `tensor_reshape`, `tensor_slice`, `normalize_minmax`, `normalize_zscore`, `tensor_normalize`, `image_resize`, `image_filter`.
- [x] Added matching entries (mvp=false) to compiled-in `resources/workload_registry.json` (19 operations total); registry integrity hash computed dynamically.
- [x] Enforced input/memory/output/CPU budgets; non-finite inputs rejected; deterministic nearest-neighbour resize, grayscale/invert/box-blur filters.
- [x] Unit tests for tensor reshape/slice, normalization determinism/NaN rejection, image resize/filter, allowlist completeness, registry loading.

## M11 — TetraKernel Integration (implemented)

- [x] Added `tetramesh-runtime/src/tetrakernel.rs`: optional dynamic loading (`dlopen` on Unix, software fallback elsewhere), `TK_DISABLE`/`TK_ENABLE` kill-switch, expected version `0.1.0` and tuple check, telemetry ABI probe, arena probe, AVX2 detection, safe wrappers for arena/ring/memo/coalesce/batch/telemetry, owning `TkRingHandle` with detach-on-drop, all unsafe blocks documented.
- [x] Verified against the unmodified `tetra_kernel/build/libtetrakernel.so` (load, telemetry, batch copy/xor, arena init/fini, memo store/lookup/clear, ring create/push/pop when `/dev/shm` permits).
- [x] Executor integration: `WorkloadExecutor::with_tetrakernel` / `with_auto_tetrakernel`, content-addressed BLAKE3-keyed deterministic memoisation on memo hit, silent software fallback on any error; desktop and Android initialize with auto-detected kernel.
- [x] Android capabilities now report `tetrakernel_available`, `tetrakernel_version`, CPUID-gated `avx2_support`.
- [x] Unit tests cover real library load/FFI wrappers and memoisation/fallback equivalence.

## M12 — Advanced PhaseLink Dashboard (implemented)

- [x] Real local resource telemetry (`tetramesh-desktop/src/telemetry.rs`): Linux `/proc/stat` system CPU delta, `/proc/self/stat` process CPU, `/proc/meminfo` available memory, `/proc/self/status` RSS, `/proc/net/dev` RX/TX rates; parser unit tests; dashboard uses measured values and real core-count slot grid.
- [x] Recovery history: dashboard state `recovery_history: Vec<RecoveryHistoryEntry>` populated from `RecoveryManager` classification/strategy/outcome on job failure; new React `RecoveryHistory` panel; local success resets recovery state.
- [x] Connection management: Tauri `revoke_device` command + TS wrapper + Revoke button in ConnectionControl pairing history; pairing records expose full device id for command while UI shows truncated id only.
- [x] Workload management: submission form supports text or data-URI (base64) inputs; job rows carry requested execution mode.
- [x] Responsive CSS: single-column grid/form and stacked headline under 720px; scrollable tables.
- [x] Phase Explorer reports live `fold_handles_active` from Tetra-Lang phase-bound handles.

## Genuine Tetra-Lang Integration (Objective A/B — implemented)

- [x] `resources/tetramesh_tetra_phase.tetra` uses the compiler-supported phase subset (`phase_transition`, `phase_get`, `phase_write`, `phase_read`, `fold_scalar`, `unfold_scalar`, `folded_observe`, labeled `superpose`).
- [x] `crates/tetramesh-core/build.rs` runs the unmodified Tetra-Lang compiler (`Parser` → `TypeChecker` → `CodeGenerator`) as a build dependency; generated Rust included in `tetramesh-core::tetra_lang`.
- [x] `TetraPhaseRuntime` checked wrappers: phase transitions/current, phase-local memory, phase-bound `fold_u64_bits`/`unfold_u64_bits` with explicit `PhaseMismatch`, labeled superpose phase-sum/id checks, `job_phase_key`.
- [x] Wired into desktop remote job dispatch (phase-bound handle bound to phase 5, verified in bound phase, counted in Phase Explorer, removed on terminal state) and Android worker `JobSubmit` verification before execution.
- [x] Architecture updated by insertion only: Section 4.8 added and Revision 2.10 history entry; backup files preserved (`Tetra_Mesh__Architecture.md.backup-pre-tetra-integration`, `.backup-pre-m12-docs`).

## Architecture documentation repair (Revision 2.11)

- [x] Restored missing Sections 42–46 (Development Milestones, Future Research, ADRs, Document Validation, Open Questions & Risk Register) to `parts/15_roadmap_risk.md` and regenerated `Tetra_Mesh__Architecture.md` from `parts/` (verified original content subsequence intact; backups `*.backup-pre-sections-42-46`).

## M13 — AI Preprocessing Workloads (implemented, Revision 2.12)

- [x] `image_to_tensor`: HWC image bytes → CHW f64 tensor `[rank=3][C][H][W][f64...]`, scaled `byte/255.0`; validation and determinism tests.
- [x] `tokenize_text`: `[mode u32][text]`; mode 0 whitespace tokens, mode 1 deterministic byte-pair merges; output `[count u32][len u32][bytes]...`; tests.
- [x] Registry entries + resource profiles added; allowlist counts updated.

## M14 — Adaptive Scheduling, Transport & Augmentation (implemented, Revision 2.12)

- [x] `augment_image`: horizontal/vertical flip, 180°/90° clockwise rotation, crop; tests.
- [x] `batch_pad`: finite f64 variable-length sequence padding to dense batch; tests.
- [x] `tetramesh-scheduler/src/adaptive.rs`: bounded measured-outcome EMA model (local per operation, remote per operation+worker), blend into static estimates; failures update worker reliability but not timing EMA; scheduler record/estimate/clear APIs; desktop records measured local/remote outcomes; adaptive placement test proves measured-faster worker is preferred.
- [x] `tetramesh-transport/src/transport.rs`: ordered transport selection, bounded failover with history, health checks/missed heartbeat threshold; mock transport tests; desktop transport panel reports policy, standby when available, and failover history.
- [x] Fixed pre-existing TetraKernel memo-cache test race with a test-only mutex.

## M15 — Multi-Device Expansion (implemented, Revision 2.13)

- [x] Scheduler candidate scoring (`CandidateWorker`, `MultiWorkerSchedulingDecision`) with weighted score; `SchedulingDecision` exposes candidate list + reason.
- [x] Distribution strategies: `BestWorker` (default), `RoundRobin`, `LeastLoaded`, `DataLocal`, `Custom` callback; deterministic candidate ordering; tests for each.
- [x] Max 8 active workers by default (`try_register_worker`, `with_max_workers`, `active_count`); deregistered workers free slots; desktop rejects over-limit connection before mutating state.
- [x] Desktop cluster dashboard: per-worker `cpu_cores`, `SessionStats` aggregate cluster stats (cores, memory, active jobs, throughput; None when unmeasured); TS types + MainDashboard/ResourceMonitor updated.
- [x] Real-TLS two-worker E2E test (`desktop_distributes_jobs_across_two_android_workers`) with round-robin dispatch and dashboard assertions.

## M16 — Release Hardening (implemented host-side; environment gates blocked, Revision 2.13)

- [x] `crates/tetramesh-bench`: measured benchmark harness for matrix_mul_1024, sha256_1mb, zlib_compress_10mb, TMP roundtrip, Tetra-Lang phase fold/unfold; CLI `--quick`/`--iterations N`; release smoke run recorded in `docs/benchmarks.md` (1-iteration smoke only).
- [x] `crates/tetramesh-fuzz`: deterministic corpus + property tests for TMP/capability/job/frame/registry decoders; 10,000-iteration run passed.
- [x] Scripts: `run_benchmarks.sh`, `run_e2e_tests.sh`, `adb_forward_setup.sh`, `pair_devices.sh`.
- [x] CI workflow `.github/workflows/ci.yml` (Linux/Windows tests, fuzz/bench smoke, clippy, cargo-audit, Android NDK/Gradle, desktop bundle) and README update.
- [ ] Blocked environment gates remain: physical device/ADB, Android SDK/NDK/Gradle, desktop npm build, cargo-audit, full min-sample benchmark suite on target hardware.

## Tetra-Lang modification proposals (accepted and applied, Revision 2.16)

- Reviewer accepted proposals in `docs/proposals/tetra_lang_modifications.md` (mirror `/tmp/opencode/tetra_lang_modifications.md`). P1–P6 applied in sibling `tetra` repo after backup to `/tmp/opencode/tetra_pre_apply_backup/`:
  - P1 self-contained `transition` declarations (persist target phase + debug source assertion)
  - P2 consistent inline phase codegen (`phase_id_expr`, `MvFolded<T>`, `jump`/`continue`/`assert_phase`/`current_phase`/`->@Phase`)
  - P3 per-generator `sincos_emitted` (removed `static mut` UB)
  - P4 `RuntimeMode::{Embedded,External}` + `phase_runtime_source()`
  - P5 `phase_has`/`phase_clear`/`phase_reset` builtins + runtime helpers
  - P6 standalone `rustc` compile tests (41 generator tests pass) + `for (item in collection)` parser fix
- P7 diagnostics deferred (optional).
- TetraMesh `.tetra` kernel now declares all 18 lifecycle transitions; `DesktopApp::advance_phase` executes generated transition declarations; Android clears phase-5 job slot; core tests (5) cover all edges + clear/reset/has.
- Pre-existing unrelated Tetra runtime/security/static-analysis test failures (9) documented in `AGENT_BLOCKERS.md`, not caused by these changes.

## Desktop integration (installed, Revision 2.16)

- Added pure-Rust `tetramesh-launcher` local dashboard server (127.0.0.1-only, per-launch token, embedded PhaseLink UI, full backend command coverage) + `TetrakernelStatus` in dashboard model.
- TetraKernel discovery extended to `TK_LIB_PATH` and `~/.local/lib/libtetrakernel.so`; `TetraKernel::library_path()` exposed; ABI layout test against read-only header.
- Generated TetraMesh × TetraKernel icon (`scripts/generate_tetramesh_icon.py`); replaced 1x1 Tauri placeholder icon.
- Installed user-level: `~/.local/lib/tetramesh/tetramesh-launcher`, `~/.local/bin/tetramesh` wrapper (sources `~/.local/etc/tetrakernel/env.conf`), `~/.local/share/icons/tetramesh.png` + hicolor sizes, `~/Desktop/TetraMesh.desktop`, `~/.local/share/applications/tetramesh.desktop`.
- Verified: `desktop-file-validate` passes; launcher loads TetraKernel 0.1.0 from `~/.local/lib/libtetrakernel.so`, serves token-gated API, submits `blake3` job with verified checksum, returns pairing payload.

## PyQt6 TetraKernel dashboard integration (installed, Revision 2.17)

- Patched installed PyQt6 `tkd` (`~/.local/bin/tkd`) with `scripts/integrate_tkd_tetramesh.py` (backup `~/.local/bin/tkd.backup-pre-tetramesh`): `TetraMeshClient`, live TetraMesh × TetraKernel PhaseLink panel (status, operation/input/mode, submit job, open PhaseLink), tray action, mesh-overlay claw-T icon, updated titles.
- Restarted tkd; verified window `TetraKernel × TetraMesh Elite Dashboard` live, integrated client starts launcher, reads state, submits `blake3` job with verified checksum.
- No sudo needed; TetraKernel source repo unchanged.

## Architecture document (completed, Revision 2.17)

- Repaired corrupted heading `## 3zemark8. Performance Benchmarking` → `## 38. Performance Benchmarking`.
- Added Section 4.9 (accepted Tetra-Lang improvements), 23.7 (TetraKernel discovery/status), 25.6 (local launcher/desktop integration), 42.5–42.7 (dependency graph, status matrix, DoD), 43.1–43.2 (research evaluation/entry conditions), expanded ADR table, 45.6–45.8 (validation procedure/record/traceability), Q9–Q10, R13–R15, Revision 2.16.
- Added `scripts/validate_architecture.py`; validation passes: 17 parts, 46 numbered sections, 46 TOC anchors, revisions 2.1–2.17 present, parts concat byte-identical to master.
- Diff vs pre-edit backup: +275 lines, 1 changed line (corrupted heading repair), all original content preserved; Revision 2.17 adds Section 25.7 additively. Backups: `Tetra_Mesh__Architecture.md.backup-pre-m2.16`, `Tetra_Mesh__Architecture.md.backup-pre-m2.17`, `/tmp/opencode/parts_backup_pre_m2.16/`.

## TetraMesh Android APK & QR/autopilot integration (Revision 2.18)

- Android app label **TetraMesh**, version 0.2.0, bundles `libtetramesh.so` (Rust JNI worker) + `libtetrakernel.so` (TetraKernel ARM64) + `io.tetrakernel.NativeBridge`.
- Added auto-listener on `0.0.0.0:15555` (fallback ephemeral), pairing payload/QR generation (ZXing), camera QR scanning (zxing-android-embedded; CAMERA explicitly approved), pairing key paste, USB prompt, Wi-Fi/Bluetooth auto-setup (BLE advertise/scan; BLE data transport pending).
- Added `BoostManager` automatic TetraKernel warmup, autopilot/boost toggles, advanced target-app selector and Boost launch; no cross-process injection (honest allowlist boundary).
- Desktop launcher: QR rendering (`qrcode.js`), browser camera scan (`jsQR.js`), `/api/pair_connect`, `/api/usb_devices`, `/api/usb_connect`, IP+key pairing, USB auto-detect; PyQt6 dashboard QR/pair/USB controls.
- Built `android/app/build/outputs/apk/debug/TetraMesh-debug.apk` (21 MiB, v2 signed, arm64-v8a) and sideloaded via ADB to connected Samsung device; worker service running, listener on port 15555, all runtime permissions granted via ADB including `moe.shizuku.manager.permission.API_V23`.
- Architecture updated additively (Sections 20.6, 25.8; Revision 2.18) with backup `Tetra_Mesh__Architecture.md.backup-pre-m2.18`; validation passes.

## Current verification (Revision 2.18)

- `cargo build --workspace` — clean.
- `cargo test --workspace` — **219 passed, 0 failed** (transport 45, runtime 40, scheduler 46, android 40, desktop 33 + launcher 3 + E2E 4, core 5, fuzz 3, bench 0).
- `cargo clippy --workspace --all-targets` — all TetraMesh workspace crates clean.
- `cargo build --workspace --release` — clean.
- `cargo run -q -p tetramesh-fuzz -- 10000` — 10,000 deterministic corpus iterations completed without panic.
- `cargo run --release -q -p tetramesh-bench` — full minimum-sample host suite recorded in `docs/benchmarks.md`.
- `python3 scripts/validate_architecture.py` — OK.
- Tetra compiler/codegen tests: 41 generator tests pass (including standalone `rustc` compile tests).
- Remaining blockers unchanged: physical Android device/ADB/NDK; `cargo-audit` not installed; `desktop/node_modules` absent (Tauri bundle build); Android Gradle not run; target-hardware transport benchmarks.

## Native Tetra-Lang Integration Appendix & Verification (Revision 2.19, 2026-12-23)

- [x] Created verified timestamped architecture backup under `docs/architecture_backups/` before editing:
  - `Tetra_Mesh__Architecture.backup_20261223_080513.md` — 4,941 lines, 251,233 bytes, SHA-256 `5bbd88c4e9ed296857b5f829c1771793a14df17ba7a2affedec581c0e9521404` (verified identical to pre-edit master).
  - All `parts/*.md` copied to `docs/architecture_backups/parts_20261223_080513/`; section/ADR/revision inventories recorded alongside.
- [x] Added **Appendix A — NATIVE TETRA-LANG INTEGRATION** (A.1–A.16) to `parts/15_roadmap_risk.md` covering integration overview, verified compiler capability table (VERIFIED/PARTIAL/UNSUPPORTED), actual Tetra source, compiler invocation, generated Rust integration, phase orchestration, fold/unfold, superpose, runtime interfaces, compatibility, security, measured performance, Rust fallback, integration tests, known limitations, and remaining research questions.
- [x] Added **ADR-013: Native Tetra-Lang Integration Strategy** to Section 44 (verified ADR-013 absent beforehand); preserved all existing ADRs.
- [x] Added Revision 2.19 entry and Section 45.9 validation record; updated header/footer revision metadata from 2.10 to 2.19. Regenerated `Tetra_Mesh__Architecture.md` from `parts/` (5,323 lines, 276,768 bytes, SHA-256 `369b669dadf9b52a5478c8191a1759a96d110fd8450c4430b9c739cbe93ef6c2`).
- [x] Preservation check vs pre-edit backup: only 2 replaced lines (the two revision metadata lines); all other changes are insertions; all 46 numbered sections, 22 Mermaid fences, 37→38 ADR rows, and 19→20 revision headings preserved.
- [x] Added `scripts/verify_tetra_integration.sh` (reproducible `tetra_c` → generated Rust → `rustc` → assertion harness; sibling Tetra source treated read-only via temporary `CARGO_TARGET_DIR`). Verified output: `Compiled .../resources/tetramesh_tetra_phase.tetra -> ...` and `TETRA_VERIFY_OK`.
- [x] Audited compiler capabilities with `tetra_c` on minimal sources: `transition`, `fold`/`unfold` generic, `fold_scalar`/`unfold_scalar`/`folded_observe`, labeled `superpose`, `current_phase()` (u32), phase builtins, `jump@Phase` compile; `assert_phase` source syntax unsupported; `Phase(n..m)` range only partially supported (labeled superpose start-phase only; rejected in signatures); `struct@Phase(0)` emits external `tetra_rt` references and does not compile standalone.
- [x] Updated `scripts/validate_architecture.py` to check Appendix A, A.1–A.16, ADR-013, Revision 2.19, revision metadata, and appendix TOC anchor; `python3 scripts/validate_architecture.py` passes (17 parts, 46 numbered sections, 46 numbered TOC anchors + appendix, revisions 2.1–2.19).
- [x] Verification this revision: `cargo test --workspace` — **221 passed, 0 failed** (core 5, transport 47, runtime 40, scheduler 46, android 40, desktop 33 + launcher 3 + E2E 4, fuzz 3, bench 0); `cargo clippy --workspace --all-targets` — TetraMesh crates clean (sibling Tetra emits pre-existing warnings); `scripts/verify_tetra_integration.sh` — pass; `python3 scripts/validate_architecture.py` — pass; `cargo run -p tetramesh-fuzz -- 10000` — 10,000 corpus iterations without panic.
- [x] No Tetra-Lang or TetraKernel source files were modified in this revision. Remaining blockers: two-device hardware E2E / target-hardware benchmarks, clean Android Gradle rebuild, desktop npm/Tauri bundle, `cargo-audit` (see `AGENT_BLOCKERS.md`).

## Revision 2.20 — USB Auto-Connect, Rename, QR Reliability, Laptop Boost, Select-All and Benchmarks (2026-12-23)

- [x] **QR scanning reliability:** desktop `qrcode.js` now uses ECC L, `margin=16px` (4-module quiet zone), 420px box, `shape-rendering=crispEdges`; Android `QrUtil` uses ECC L, `MARGIN=4`, 1024px, 300dp display; PyQt uses ECC L, border 4, 360px; Android scan is QR-only (`ScanOptions.QR_CODE`). Verified desktop and phone payloads decode with ZXing core (`DecodeQr` harness) and desktop browser-rendered SVG screenshot decoded successfully (730 chars). Note: OpenCV `QRCodeDetector` failed on the dense desktop QR while ZXing (the phone's scanner engine) succeeded.
- [x] **Automatic USB pairing/connect fixed:** desktop launcher auto-tick every 2s runs `adb reverse tcp:15557 → launcher_port` and `adb forward tcp:15555/15556`, starts the Android app if needed, fetches `/pairing` from phone loopback 15556, pins and connects over USB with an 8s timeout. Phone `UsbAutoConnector` uses a raw loopback HTTP/1.0 socket (no cleartext/OkHttp keep-alive failures; `network_security_config` permits loopback only) and re-pins on certificate fingerprint change (desktop identities are per-launch). Verified on physical Samsung: `workers_connected=1`, peer `SM-S901W` transport `usb`, active transport `usb healthy`, remote resources reported.
- [x] **Connected device banner + rename:** Android green banner "Connected to `<alias>`" with transport/id and rename (persisted `tetramesh_peer` alias); desktop banner "Connected to `<name>`" with rename (`/api/rename_device`); PyQt connected label + rename controls. Verified phone UI rename to `MyDeskPeer` and desktop API rename to `Work Laptop`.
- [x] **Mega boost UI:** Android Boost card now has **Select all applications (143)**, **Clear**, **Select all profiles (4)**, accessible running processes list, per-profile checkboxes (worker/AI-Ollama/terminal-VSCode/browser-media), **Boost now**, **Benchmark before/after**, **Autopilot (auto-boost)** (autoTick now honours autoMode), and per-app Boost launch. Selection persisted; `applyBoost` summary includes profiles and app count.
- [x] **Before/after benchmarks:** Android `BoostManager.runBenchmark` measures TetraKernel arena ops (8,192 ops, best of 5, JNI warmup) before/after boost; desktop `/api/boost` runs arena phase 42 + ring warmup and 1 MiB `batch_xor_transform` before/after. Verified phone benchmark result and desktop boost JSON (`arena: true`, `ring: true` after phase fix) — both endpoints report real measured values.
- [x] **Phone boosts laptop:** desktop `/api/pairing_public` returns per-launch scoped `control_token`; `/api/peer_boost` requires `X-Tetramesh-Peer-Token` and runs only fixed allowlisted warmup/benchmark. Android `LaptopBoostManager` posts over ADB reverse with token retry on 403; UI **Boost Connected Laptop** card shows USB tunnel readiness and result. Verified on device: "Laptop boosted · TetraKernel 0.1.0 warmed in 0.26 ms · 1 MiB transform 4.12 ms → 4.13 ms (1.00×)".
- [x] **Desktop/PyQt:** PyQt panel adds **BOOST DESKTOP + BENCHMARK** and `boost_benchmark` client method; desktop dashboard adds boost+benchmark button; QR size 420px; remote job dispatch verified `RemoteOnly` to phone worker with checksum verified.
- [x] **Builds/tests:** Android `assembleDebug` succeeded (Gradle 8.10.2; cleared a corrupted transform-cache directory caused by an unrelated host filesystem kernel oops); `TetraMesh-debug.apk` 21 MiB rebuilt; `cargo test --workspace` all green (47 transport, 40 runtime, 46 scheduler, 40 android, 33 desktop + 3 launcher + 4 E2E, core 5, fuzz 3); clippy clean for TetraMesh crates. Architecture Revision 2.20 Section 25.9 added with backup `Tetra_Mesh__Architecture.md.backup-pre-m2.20`; `validate_architecture.py` passes.
- [ ] Final APK UI reorder + benchmark stability changes built but not yet reinstalled/on-device retested: the Samsung device disconnected from USB (`adb devices` empty) after earlier successful on-device tests. Awaiting phone reconnection for final sideload + smoke test.

## Continuation — Recovery Verification + Multi-Endpoint Ollama Routing (Revision 2.21, 2026-12-23)

### Recovery context and verification

- [x] Recovered project state from `docs/development_checkpoint.md`, `AGENT_PROGRESS.md`, `AGENT_BLOCKERS.md`, `AGENT_DECISIONS.md`, `docs/benchmarks.md`, `docs/ollama_integration.md`, `docs/tetra_benchmark_audit.md`, and `Tetra_Mesh__Architecture.md` (Revision 2.20 at recovery).
- [x] Confirmed `tetra_mesh` is untracked under the parent `/home/daniel/Desktop/Code` Git repo (no separate repository history for this tree); no Git reset/rewrite/commit performed.
- [x] Verified host-side reported functionality:
  - Mutual TLS + TMP loopback remote dispatch via `TK_DISABLE=1 cargo run --release -p tetramesh-desktop --example remote_bench` — `matrix_mul_512` and `sha256_1mb` completed with `verified=Some(true)`; measured speedups 0.440× / 0.382× (remote loopback overhead, not a speedup claim).
  - Remote matrix multiplication / SHA-256 / checksum verification / multi-worker scheduling covered by real-TLS E2E tests (`desktop_dispatches_matrix_mul_to_android_worker`, `desktop_dispatches_large_512_matrix_mul_to_android_worker`, `desktop_distributes_jobs_across_two_android_workers`).
  - Physical-device status at session start: `adb devices` showed Samsung `R3CT30DW0YE` connected, ADB forwards `tcp:15555/15556` and reverse `tcp:15557` active, installed `com.romainlabs.tetramesh` 0.2.0. The device physically disconnected (`dmesg: usb 1-5: USB disconnect`; `adb devices` empty) mid-session, so fresh on-device benchmark/APK reinstall remain pending reconnection.
- [x] No Tetra-Lang or TetraKernel source files modified; no README.md modified; no privileged/system changes.

### Implemented: multi-endpoint Ollama request routing

- [x] Added `crates/tetramesh-desktop/src/ollama_router.rs`:
  - env-configured endpoint registry (`TETRAMESH_OLLAMA_ENDPOINTS`, fallback `TETRAMESH_OLLAMA_ENDPOINT`/local default, `name=url` or `url`, duplicate suppression);
  - measured `GET /api/tags` health/RTT probes with TTL cache;
  - deterministic `latency` (default), `round_robin`, and `ordered` routing over healthy endpoints with idle-endpoint preference;
  - bounded per-endpoint concurrency queue (`TETRAMESH_OLLAMA_MAX_CONCURRENCY` default 1, bounded condvar wait);
  - bounded connect/attempt timeout and failover to the next endpoint (each endpoint attempted at most once per request);
  - honest per-endpoint accounting (`attempts`/`successes`/`failures`, cumulative `eval_tokens`/`eval_duration_ms`, computed `measured_tokens_per_sec` only when positive measured samples exist; unmeasured values stay `null`).
- [x] Wired `tetramesh-desktop`: `DesktopState` owns a shared `OllamaRouter`; launcher adds token-gated `GET /api/ollama/endpoints`, `POST /api/ollama/probe`, and routes `POST /api/ollama/generate` (Ollama response augmented with `tetramesh_route` metadata). Embedded Advanced dashboard shows endpoint health/RTT/measured tok/s with a **Probe endpoints** button.
- [x] Added 10 router mock-server tests (registry parse/fallback, probe RTT/unreachable, fastest routing, HTTP-error failover, timeout failover, all-failed error, round-robin rotation, per-endpoint queue serialization, no fabricated eval metadata) plus existing 4 adapter tests.
- [x] Verified: isolated module test run **14 passed, 0 failed**; live launcher smoke with two mock endpoints returned **`ROUTER_SMOKE_OK`** (latency chose fast endpoint, RTT 81.07 ms vs 1.17 ms, measured 12.0 tok/s, stats updated); full workspace tests **271 passed, 0 failed**; TetraMesh crate clippy clean; fuzz 10,000 iterations without panic; `python3 scripts/validate_architecture.py` passes (Revision 2.21).
- [x] Architecture updated additively: Section 25.10, ADR-OLLAMA-01, Section 45.10, Revision 2.21, header/footer revision metadata; backup `docs/architecture_backups/Tetra_Mesh__Architecture.backup_20261223_125855.md` (SHA-256 `46344887e1b4891a0c5da7ce090c9be2854345dc09ab017f7c69cc56d8f6a4ad`) and `docs/architecture_backups/parts_20261223_125855/`.
- [ ] Fresh SM-S901W on-device baseline (`scripts/benchmark_suite.py --remote`) and final APK sideload/smoke remain pending physical USB reconnection.
- Note: another agent was concurrently adding richer remote resource telemetry in transport/android/desktop during this continuation; its edits were preserved, and full workspace verification above was run after its changes compiled.
